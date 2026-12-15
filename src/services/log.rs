//! Small append-only log file for diagnosing silent failures.
//! Never log message contents, clipboard data, file names or other personal data.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const LOG_NAME: &str = "skar.log";
const PREVIOUS_LOG_NAME: &str = "skar.previous.log";
const MAX_LOG_BYTES: u64 = 512 * 1024;

/// The last few errors, so something that keeps failing doesn't fill the log.
static RECENT: Mutex<Vec<(String, Instant)>> = Mutex::new(Vec::new());
const REPEAT_AFTER: Duration = Duration::from_secs(60 * 60);

static WRITE_LOCK: Mutex<()> = Mutex::new(());

pub fn init() {
    let path = log_path();
    append_locked(
        &path,
        "INFO",
        &format!("Skar {} on {}", env!("CARGO_PKG_VERSION"), std::env::consts::OS),
    );

    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = if let Some(text) = info.payload().downcast_ref::<&str>() {
            (*text).to_owned()
        } else if let Some(text) = info.payload().downcast_ref::<String>() {
            text.clone()
        } else {
            "non-string panic".to_owned()
        };
        let location = info
            .location()
            .map(|loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column()))
            .unwrap_or_else(|| "unknown location".to_owned());
        let backtrace = std::backtrace::Backtrace::force_capture();
        // A panic can happen while another thread holds the lock; skip the file write
        // instead of deadlocking, then let the previous hook print the panic.
        if let Ok(_guard) = WRITE_LOCK.try_lock() {
            let mut text = format_line(
                &timestamp(),
                "ERROR",
                &format!("panic: {message} at {location}"),
            );
            text.push_str(&format!("{backtrace}\n"));
            let _ = append_text(&path, &text);
        }
        previous(info);
    }));
}

pub fn error(message: impl AsRef<str>) {
    if cfg!(test) {
        return;
    }
    let message = message.as_ref();
    let mut recent = RECENT.lock().unwrap_or_else(|p| p.into_inner());
    if is_repeat(&mut recent, message, Instant::now()) {
        return;
    }
    drop(recent);
    append_locked(&log_path(), "ERROR", message);
}

fn is_repeat(recent: &mut Vec<(String, Instant)>, message: &str, now: Instant) -> bool {
    recent.retain(|(_, at)| now.duration_since(*at) < REPEAT_AFTER);
    if recent.iter().any(|(text, _)| text == message) {
        return true;
    }
    if recent.len() >= 32 {
        recent.remove(0);
    }
    recent.push((message.to_owned(), now));
    false
}

pub fn files() -> Vec<PathBuf> {
    let dir = crate::config::cache_dir();
    [dir.join(LOG_NAME), dir.join(PREVIOUS_LOG_NAME)]
        .into_iter()
        .filter(|path| path.is_file())
        .collect()
}

fn log_path() -> PathBuf {
    crate::config::cache_dir().join(LOG_NAME)
}

fn timestamp() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

fn flatten_newlines(message: &str) -> String {
    message
        .replace("\r\n", " ")
        .replace(['\r', '\n'], " ")
}

fn format_line(timestamp: &str, level: &str, message: &str) -> String {
    format!("{timestamp} {level} {}\n", flatten_newlines(message))
}

fn append_locked(path: &Path, level: &str, message: &str) {
    let _guard = WRITE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    rotate_if_needed(path, MAX_LOG_BYTES);
    let line = format_line(&timestamp(), level, message);
    let _ = append_text(path, &line);
}

fn append_text(path: &Path, text: &str) -> std::io::Result<()> {
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(text.as_bytes())
}

fn rotate_if_needed(path: &Path, max_bytes: u64) -> bool {
    let size = fs::metadata(path).map(|meta| meta.len()).unwrap_or(0);
    if size <= max_bytes {
        return false;
    }
    let previous = path.with_file_name(PREVIOUS_LOG_NAME);
    if fs::rename(path, &previous).is_err() {
        let _ = fs::remove_file(&previous);
        let _ = fs::rename(path, &previous);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_errors_are_logged_once_an_hour() {
        let (mut recent, now) = (Vec::new(), Instant::now());
        assert!(!is_repeat(&mut recent, "offline", now));
        assert!(is_repeat(&mut recent, "offline", now + Duration::from_secs(15)));
        assert!(!is_repeat(&mut recent, "other", now));
        assert!(!is_repeat(&mut recent, "offline", now + REPEAT_AFTER));
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "skar-log-test-{}-{}",
            name,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn formats_one_line_entries_and_flattens_newlines() {
        let line = format_line("2026-01-02 03:04:05", "ERROR", "one\ntwo\r\nthree\rfour");
        assert_eq!(line, "2026-01-02 03:04:05 ERROR one two three four\n");
    }

    #[test]
    fn rotates_large_logs_and_replaces_the_previous_one() {
        let dir = temp_dir("rotate");
        let path = dir.join(LOG_NAME);
        fs::write(&path, b"small").unwrap();
        assert!(!rotate_if_needed(&path, 10));

        fs::write(&path, b"01234567890").unwrap();
        assert!(rotate_if_needed(&path, 10));
        assert!(!path.exists());
        assert_eq!(fs::read(dir.join(PREVIOUS_LOG_NAME)).unwrap(), b"01234567890");

        fs::write(&path, b"new large log").unwrap();
        assert!(rotate_if_needed(&path, 10));
        assert_eq!(fs::read(dir.join(PREVIOUS_LOG_NAME)).unwrap(), b"new large log");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn appends_without_creating_extra_lines() {
        let dir = temp_dir("append");
        let path = dir.join(LOG_NAME);
        append_locked(&path, "INFO", "first\nline");
        append_locked(&path, "ERROR", "second");
        let text = fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with(" INFO first line"));
        assert!(lines[1].ends_with(" ERROR second"));
        let _ = fs::remove_dir_all(&dir);
    }
}
