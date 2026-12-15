//! Builds a privacy-conscious diagnostic report zip in the cache folder.

use crate::config::AppConfig;
use serde_json::Value;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const MAX_REPORTS: usize = 5;
const ALLOWED_STRING_PATHS: &[&str] = &[
    "theme",
    "shape",
    "placement",
    "pastel_palette",
    "compact_left",
    "compact_right",
    "compact_media_right",
    "compact_media_text",
    "alt_tab",
    "display_mode",
];

struct Identity {
    home: Option<String>,
    user: Option<String>,
    host: Option<String>,
}

impl Identity {
    fn current() -> Self {
        let filled = |value: String| (!value.trim().is_empty()).then_some(value);
        let env = |name: &str| std::env::var(name).ok().and_then(filled);
        let home_dir = dirs::home_dir();
        let home = home_dir
            .as_ref()
            .and_then(|path| filled(path.to_string_lossy().into_owned()));
        let user = env("USER").or_else(|| env("USERNAME")).or_else(|| {
            let name = home_dir.as_ref()?.file_name()?;
            filled(name.to_string_lossy().into_owned())
        });
        let host = sysinfo::System::host_name()
            .and_then(filled)
            .or_else(|| env("HOSTNAME"))
            .or_else(|| env("COMPUTERNAME"));
        Self { home, user, host }
    }

    fn sanitize(&self, text: &str) -> String {
        let mut out = text.to_owned();
        // The home folder first, because it usually contains the user name.
        if let Some(home) = self.home.as_deref().filter(|home| home.len() > 1) {
            out = replace_name(&out, home, "~");
            out = replace_name(&out, &home.replace('\\', "/"), "~");
        }
        // The computer's name often contains the user name, so it goes before it.
        if let Some(host) = &self.host {
            out = replace_name(&out, host, "<host>");
        }
        if let Some(user) = &self.user {
            out = replace_name(&out, user, "<user>");
        }
        out
    }
}

/// Replaces `name` in any case where it stands alone, so a short name like "al" doesn't
/// break up other words.
fn replace_name(text: &str, name: &str, with: &str) -> String {
    let (lower, needle) = (text.to_ascii_lowercase(), name.to_ascii_lowercase());
    let inside_word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    for (start, _) in lower.match_indices(&needle) {
        let end = start + needle.len();
        if inside_word(text[..start].chars().next_back())
            || inside_word(text[end..].chars().next())
        {
            continue;
        }
        out.push_str(&text[done..start]);
        out.push_str(with);
        done = end;
    }
    out.push_str(&text[done..]);
    out
}

pub fn create(config: &AppConfig) -> Result<PathBuf, String> {
    let dir = crate::config::cache_dir().join("reports");
    create_report(&dir, config, &super::log::files())
}

fn create_report(
    reports_dir: &Path,
    config: &AppConfig,
    log_files: &[PathBuf],
) -> Result<PathBuf, String> {
    fs::create_dir_all(reports_dir).map_err(|err| format!("Couldn't create reports folder: {err}"))?;
    let timestamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let path = reports_dir.join(format!("skar-report-{timestamp}.zip"));

    let identity = Identity::current();
    let system = identity.sanitize(&build_system_text());
    let settings = redacted_settings(config);
    let logs: Vec<(String, String)> = log_files
        .iter()
        .filter_map(|log_path| {
            let name = log_path.file_name()?.to_str()?.to_owned();
            let bytes = fs::read(log_path).unwrap_or_default();
            let text = String::from_utf8_lossy(&bytes);
            Some((name, identity.sanitize(&text)))
        })
        .collect();

    let result = write_zip(&path, &logs, &system, &settings);
    if let Err(err) = result {
        let _ = fs::remove_file(&path);
        return Err(err);
    }
    prune_reports(reports_dir, MAX_REPORTS);
    Ok(path)
}

fn write_zip(
    path: &Path,
    logs: &[(String, String)],
    system: &str,
    settings: &str,
) -> Result<(), String> {
    let file = File::create(path).map_err(|err| format!("Couldn't create report: {err}"))?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, text) in logs {
        zip.start_file(name.as_str(), options)
            .map_err(|err| format!("Couldn't write report: {err}"))?;
        zip.write_all(text.as_bytes())
            .map_err(|err| format!("Couldn't write report: {err}"))?;
    }
    for (name, text) in [("system.txt", system), ("settings.json", settings)] {
        zip.start_file(name, options)
            .map_err(|err| format!("Couldn't write report: {err}"))?;
        zip.write_all(text.as_bytes())
            .map_err(|err| format!("Couldn't write report: {err}"))?;
    }
    zip.finish()
        .map_err(|err| format!("Couldn't finish report: {err}"))?;
    Ok(())
}

fn prune_reports(dir: &Path, keep: usize) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.starts_with("skar-report-") && name.ends_with(".zip"))
        .collect();
    names.sort();
    let remove_count = names.len().saturating_sub(keep);
    for name in names.into_iter().take(remove_count) {
        let _ = fs::remove_file(dir.join(name));
    }
}

fn env_or_unset(name: &str) -> String {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "unset".to_owned())
}

fn describe_os() -> String {
    let name = sysinfo::System::name().filter(|value| !value.trim().is_empty());
    let version = sysinfo::System::long_os_version()
        .or_else(sysinfo::System::os_version)
        .filter(|value| !value.trim().is_empty());
    match (name, version) {
        (Some(name), Some(version)) if version.contains(&name) => version,
        (Some(name), Some(version)) => format!("{name} {version}"),
        (Some(name), None) => name,
        (None, Some(version)) => version,
        (None, None) => std::env::consts::OS.to_owned(),
    }
}

fn build_system_text() -> String {
    use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};

    let mut out = String::new();
    out.push_str(&format!("Skar version: {}\n", env!("CARGO_PKG_VERSION")));
    out.push_str(&format!("OS: {}\n", describe_os()));
    out.push_str(&format!(
        "Kernel: {}\n",
        System::kernel_version().unwrap_or_else(|| "unknown".to_owned())
    ));
    out.push_str(&format!("Architecture: {}\n", System::cpu_arch()));
    out.push_str(&format!("XDG_CURRENT_DESKTOP: {}\n", env_or_unset("XDG_CURRENT_DESKTOP")));
    out.push_str(&format!("XDG_SESSION_TYPE: {}\n", env_or_unset("XDG_SESSION_TYPE")));
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|value| !value.is_empty());
    out.push_str(&format!("WAYLAND_DISPLAY set: {}\n", if wayland { "yes" } else { "no" }));

    let system = System::new_with_specifics(
        RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::nothing())
            .with_memory(MemoryRefreshKind::nothing().with_ram()),
    );
    let cpu_brand = system
        .cpus()
        .first()
        .map(|cpu| cpu.brand().trim().to_owned())
        .filter(|brand| !brand.is_empty())
        .unwrap_or_else(|| "unknown".to_owned());
    let threads = system.cpus().len();
    let cores = system
        .physical_core_count()
        .map(|count| format!("{count} cores, "))
        .unwrap_or_default();
    out.push_str(&format!("CPU: {cpu_brand} ({cores}{threads} threads)\n"));
    let total_memory = system.total_memory();
    if total_memory > 0 {
        out.push_str(&format!(
            "Memory: {:.1} GiB\n",
            total_memory as f64 / (1024.0 * 1024.0 * 1024.0)
        ));
    }
    let gpu = crate::platform::query_gpu_telemetry().name;
    let gpu = gpu.trim();
    if !gpu.is_empty() {
        out.push_str(&format!("GPU: {gpu}\n"));
    }

    let monitors = crate::platform::list_monitors();
    if monitors.is_empty() {
        out.push_str("Monitors: none\n");
    } else {
        out.push_str("Monitors:\n");
        for monitor in monitors {
            let geometry = monitor.geometry;
            out.push_str(&format!(
                "- {}: {}x{} at {},{} ({})\n",
                monitor.name,
                geometry.width,
                geometry.height,
                geometry.x,
                geometry.y,
                if monitor.primary { "primary" } else { "secondary" }
            ));
        }
    }

    let tools = super::dependencies::check();
    if tools.is_empty() {
        out.push_str("Dependencies: none\n");
    } else {
        out.push_str("Dependencies:\n");
        for tool in tools {
            let state = if tool.installed {
                "installed"
            } else if tool.needed {
                "missing (needed)"
            } else {
                "missing"
            };
            out.push_str(&format!("- {}: {} - {}\n", tool.name, state, tool.purpose));
        }
    }
    out
}

fn redacted_settings(config: &AppConfig) -> String {
    let mut value = serde_json::to_value(config).unwrap_or(Value::Null);
    redact_value(&mut value, "");
    serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".to_owned())
}

fn redact_value(value: &mut Value, path: &str) {
    match value {
        Value::String(text) => {
            if !ALLOWED_STRING_PATHS.contains(&path) && !text.is_empty() {
                *text = "<set>".to_owned();
            }
        }
        Value::Array(items) => {
            if path == "widgets.layout" || path == "commands.disabled" {
                for item in items.iter_mut() {
                    if !item.is_string() {
                        redact_value(item, path);
                    }
                }
            } else {
                *value = Value::Number(serde_json::Number::from(items.len()));
            }
        }
        Value::Object(map) => {
            if path == "commands.keywords" {
                let len = map.len();
                *value = Value::Number(serde_json::Number::from(len));
                return;
            }
            for (key, child) in map.iter_mut() {
                let child_path = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                redact_value(child, &child_path);
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::Entry;
    use crate::config::{AppLauncherItem, WorldClock, WidgetTodo};
    use std::io::Read;
    use zip::ZipArchive;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("skar-report-test-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sanitizes_home_user_and_host_names() {
        let identity = Identity {
            home: Some("/home/alice".to_owned()),
            user: Some("alice".to_owned()),
            host: Some("alice-laptop".to_owned()),
        };
        assert_eq!(
            identity.sanitize("open /home/alice/notes from alice on alice-laptop"),
            "open ~/notes from <user> on <host>"
        );
        assert_eq!(identity.sanitize("Alice met alicea"), "<user> met alicea");
    }

    #[test]
    fn report_redacts_private_settings_values() {
        let mut config = AppConfig {
            weather_city: "PrivateCityName".to_owned(),
            ..Default::default()
        };
        config.widgets.calendars = vec!["https://private-calendar.example/secret.ics".to_owned()];
        config.widgets.todo = vec![WidgetTodo {
            text: "PrivateTodoText".to_owned(),
            done: false,
        }];
        config.commands.entries = vec![Entry {
            name: "PrivateSnippetName".to_owned(),
            value: "PrivateSnippetValue".to_owned(),
            kind: crate::commands::Source::Snippets,
        }];
        config.calculations = vec![("PrivateExpression".to_owned(), "PrivateResult".to_owned())];
        config.widgets.world_clocks = vec![WorldClock {
            label: "PrivateClockLabel".to_owned(),
            zone: "Private/Zone".to_owned(),
        }];
        config.widgets.ping_target = "203.0.113.77".parse().unwrap();
        config.launchers = vec![AppLauncherItem {
            id: "private-launcher-id".to_owned(),
            name: "PrivateLauncherName".to_owned(),
            icon: "PrivateIcon".to_owned(),
            command: "/secret/path --token=PrivateToken".to_owned(),
            args: vec!["PrivateArgument".to_owned()],
        }];
        config
            .commands
            .keywords
            .insert("private-keyword".to_owned(), "PrivateKeywordValue".to_owned());
        config.media_player_filter = vec!["PrivatePlayer".to_owned()];
        config.capture_folder = "/secret/capture/folder".to_owned();
        config.recording_folder = "/secret/recording/folder".to_owned();
        config.commands.folder = "/secret/command/folder".to_owned();
        config.commands.script_dir = "/secret/script/folder".to_owned();
        config.widgets.photo_path = "/secret/photo.jpg".to_owned();

        let dir = temp_dir("redaction");
        let path = create_report(&dir, &config, &[]).unwrap();
        let mut archive = ZipArchive::new(File::open(&path).unwrap()).unwrap();
        let mut entries = Vec::new();
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).unwrap();
            let mut text = String::new();
            entry.read_to_string(&mut text).unwrap();
            entries.push((entry.name().unwrap().into_owned(), text));
        }
        let settings = entries
            .iter()
            .find(|(name, _)| name == "settings.json")
            .map(|(_, text)| text.clone())
            .unwrap();
        let system = entries
            .iter()
            .find(|(name, _)| name == "system.txt")
            .map(|(_, text)| text.clone())
            .unwrap();

        for secret in [
            "PrivateCityName",
            "private-calendar",
            "PrivateTodoText",
            "PrivateSnippetName",
            "PrivateSnippetValue",
            "PrivateExpression",
            "PrivateResult",
            "PrivateClockLabel",
            "Private/Zone",
            "203.0.113.77",
            "private-launcher-id",
            "PrivateLauncherName",
            "PrivateIcon",
            "PrivateToken",
            "PrivateArgument",
            "PrivatePlayer",
            "private-keyword",
            "PrivateKeywordValue",
            "/secret/capture",
            "/secret/recording",
            "/secret/command",
            "/secret/script",
            "/secret/photo",
        ] {
            for (name, text) in &entries {
                assert!(!text.contains(secret), "{name} leaked {secret}");
            }
        }
        let json: Value = serde_json::from_str(&settings).unwrap();
        assert_eq!(json["weather_city"], "<set>");
        assert_eq!(json["widgets"]["calendars"], 1);
        assert_eq!(json["widgets"]["todo"], 1);
        assert_eq!(json["commands"]["entries"], 1);
        assert_eq!(json["calculations"], 1);
        assert_eq!(json["widgets"]["world_clocks"], 1);
        assert_eq!(json["launchers"], 1);
        assert_eq!(json["commands"]["keywords"], 1);
        assert_eq!(json["media_player_filter"], 1);
        assert!(json["theme"].is_string());
        assert!(json["widgets"]["layout"].is_array());
        assert!(json["commands"]["disabled"].is_array());
        assert!(system.contains("Skar version:"));
        assert!(system.contains("Dependencies:"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn display_mode_named_is_redacted_and_other_modes_kept() {
        let mut config = AppConfig::default();
        config.display_mode = crate::config::DisplayMode::Named("PrivateMonitorName".to_owned());
        let settings = redacted_settings(&config);
        assert!(!settings.contains("PrivateMonitorName"));
        assert!(settings.contains("<set>"));

        config.display_mode = crate::config::DisplayMode::FollowCursor;
        let settings = redacted_settings(&config);
        assert!(settings.contains("\"FollowCursor\""));
    }

    #[test]
    fn keeps_only_five_newest_reports() {
        let dir = temp_dir("prune");
        for index in 0..8 {
            fs::write(dir.join(format!("skar-report-20260101-00000{index}.zip")), b"x").unwrap();
        }
        fs::write(dir.join("other.txt"), b"x").unwrap();
        prune_reports(&dir, 5);
        let names = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .collect::<Vec<_>>();
        assert_eq!(names.iter().filter(|name| name.starts_with("skar-report-")).count(), 5);
        assert!(names.contains(&"other.txt".to_owned()));
        assert!(names.contains(&"skar-report-20260101-000007.zip".to_owned()));
        assert!(!names.contains(&"skar-report-20260101-000000.zip".to_owned()));
        let _ = fs::remove_dir_all(&dir);
    }
}
