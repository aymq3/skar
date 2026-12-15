//! Screen recording through `ffmpeg`. Everything public here returns at once and never takes the
//! state lock, so drawing code can call it. A worker thread does the work.

#[cfg(windows)]
mod windows_capture;
#[cfg(bundled_ffmpeg)]
mod bundled;
use crate::platform::{self, MonitorGeometry};
use crate::state::AppStateHandle;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Idle,
    Starting,
    Recording,
    Saving,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RecordedFile {
    pub path: PathBuf,
    pub name: String,
    pub size_bytes: u64,
    pub modified: SystemTime,
}

#[derive(Debug, Clone, Default)]
pub struct RecordingState {
    pub phase: Phase,
    /// When the recording began.
    pub running_since: Option<Instant>,
    /// Finished recordings, newest first.
    pub files: Vec<RecordedFile>,
    /// Short text for the user when the last recording failed or can't start.
    pub error: Option<String>,
    /// Whether `ffmpeg` was found. `None` until the first check.
    pub ffmpeg_found: Option<bool>,
}

impl RecordingState {
    /// A recording is starting, under way, or being saved.
    pub fn active(&self) -> bool {
        self.phase != Phase::Idle
    }

    pub fn elapsed(&self, now: Instant) -> Duration {
        self.running_since
            .map_or(Duration::ZERO, |since| now.saturating_duration_since(since))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    /// The area to record, in physical pixels.
    pub area: MonitorGeometry,
    pub system_sound: bool,
    pub microphone: bool,
}

enum Cmd {
    Start {
        state: AppStateHandle,
        options: Options,
    },
    Stop {
        state: AppStateHandle,
    },
    Refresh {
        state: AppStateHandle,
    },
    Finish {
        reply: Sender<()>,
    },
}

static WORKER: OnceLock<Sender<Cmd>> = OnceLock::new();
static ACTIVE: AtomicBool = AtomicBool::new(false);

fn worker_tx() -> &'static Sender<Cmd> {
    WORKER.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        let _ = thread::Builder::new()
            .name("skar-recorder".into())
            .spawn(move || worker_loop(rx));
        tx
    })
}

pub fn start(state: &AppStateHandle, options: Options) {
    let _ = worker_tx().send(Cmd::Start {
        state: state.clone(),
        options,
    });
}

pub fn stop(state: &AppStateHandle) {
    let _ = worker_tx().send(Cmd::Stop {
        state: state.clone(),
    });
}

/// Checks for `ffmpeg` and reads the list of finished recordings.
pub fn refresh(state: &AppStateHandle) {
    let _ = worker_tx().send(Cmd::Refresh {
        state: state.clone(),
    });
}

/// Saves a running recording before Skar exits. The one function that waits, for a few seconds
/// at most. Must not be called while the state is locked.
pub fn finish_before_exit() {
    let Some(tx) = WORKER.get() else {
        return;
    };
    if !ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let (reply_tx, reply_rx) = mpsc::channel();
    if tx.send(Cmd::Finish { reply: reply_tx }).is_ok() {
        let _ = reply_rx.recv_timeout(Duration::from_secs(6));
    }
}

/// Where recordings are saved. `chosen` is the setting, empty when unset.
pub fn folder(chosen: &str) -> PathBuf {
    match chosen.trim() {
        "" => default_folder(),
        folder => PathBuf::from(folder),
    }
}

/// The folder from the settings. Takes the state lock, so only the worker may call this.
fn chosen_folder(state: &AppStateHandle) -> PathBuf {
    let chosen = state
        .lock()
        .map(|st| st.config.recording_folder.clone())
        .unwrap_or_default();
    folder(&chosen)
}

fn default_folder() -> PathBuf {
    dirs::video_dir()
        .map(|videos| videos.join("Recordings"))
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub(crate) fn build_ffmpeg_args(options: &Options, display: &str, output: &Path) -> Vec<String> {
    build_ffmpeg_args_for(options, display, output, cfg!(target_os = "windows"))
}

fn build_ffmpeg_args_for(
    options: &Options,
    display: &str,
    output: &Path,
    is_windows: bool,
) -> Vec<String> {
    let width = (options.area.width.max(2) & !1).max(2);
    let height = (options.area.height.max(2) & !1).max(2);
    let size = format!("{width}x{height}");
    let x = options.area.x;
    let y = options.area.y;

    let mut args = vec![
        "-hide_banner".to_owned(),
        "-loglevel".to_owned(),
        "error".to_owned(),
        "-y".to_owned(),
    ];
    // FFmpeg 9 accepts thread_queue_size only on the muxer. Windows uses
    // gdigrab plus a clocked PCM pipe and needs no input queue override.
    if !is_windows {
        args.extend(["-thread_queue_size", "512"].map(String::from));
    }
    args.extend([
        "-analyzeduration".to_owned(),
        "0".to_owned(),
        "-probesize".to_owned(),
        "32".to_owned(),
    ]);

    if is_windows {
        args.extend([
            "-f".to_owned(),
            "gdigrab".to_owned(),
            "-framerate".to_owned(),
            "30".to_owned(),
            "-offset_x".to_owned(),
            x.to_string(),
            "-offset_y".to_owned(),
            y.to_string(),
            "-video_size".to_owned(),
            size,
            "-i".to_owned(),
            "desktop".to_owned(),
        ]);
        if options.system_sound || options.microphone {
            args.extend(
                [
                    "-probesize",
                    "32",
                    "-analyzeduration",
                    "0",
                    "-f",
                    "s16le",
                    "-ar",
                    "48000",
                    "-ac",
                    "2",
                    "-i",
                    "pipe:0",
                    "-shortest",
                    "-c:a",
                    "aac",
                    "-b:a",
                    "160k",
                ]
                .map(String::from),
            );
        }
    } else {
        args.extend([
            "-f".to_owned(),
            "x11grab".to_owned(),
            "-framerate".to_owned(),
            "30".to_owned(),
            "-video_size".to_owned(),
            size,
            "-i".to_owned(),
            format!("{display}+{x},{y}"),
        ]);
        if options.system_sound {
            args.extend([
                "-thread_queue_size".to_owned(),
                "512".to_owned(),
                "-analyzeduration".to_owned(),
                "0".to_owned(),
                "-probesize".to_owned(),
                "32".to_owned(),
                "-f".to_owned(),
                "pulse".to_owned(),
                "-i".to_owned(),
                "@DEFAULT_MONITOR@".to_owned(),
            ]);
        }
        if options.microphone {
            args.extend([
                "-thread_queue_size".to_owned(),
                "512".to_owned(),
                "-analyzeduration".to_owned(),
                "0".to_owned(),
                "-probesize".to_owned(),
                "32".to_owned(),
                "-f".to_owned(),
                "pulse".to_owned(),
                "-i".to_owned(),
                "@DEFAULT_SOURCE@".to_owned(),
            ]);
        }
    }

    args.extend([
        "-c:v".to_owned(),
        "libx264".to_owned(),
        "-preset".to_owned(),
        "ultrafast".to_owned(),
        "-crf".to_owned(),
        "23".to_owned(),
        "-pix_fmt".to_owned(),
        "yuv420p".to_owned(),
        // One thread keeps up and takes about half the CPU of the default.
        "-threads".to_owned(),
        "1".to_owned(),
        // Without a fixed rate ffmpeg guesses, and mixing two sounds came out near 10 fps.
        "-r".to_owned(),
        "30".to_owned(),
    ]);

    if !is_windows {
        if options.system_sound && options.microphone {
            args.extend([
                "-filter_complex".to_owned(),
                "[1:a][2:a]amix=inputs=2:duration=longest:normalize=0[a]".to_owned(),
                "-map".to_owned(),
                "0:v".to_owned(),
                "-map".to_owned(),
                "[a]".to_owned(),
                "-c:a".to_owned(),
                "aac".to_owned(),
                "-b:a".to_owned(),
                "160k".to_owned(),
            ]);
        } else if options.system_sound || options.microphone {
            args.extend([
                "-c:a".to_owned(),
                "aac".to_owned(),
                "-b:a".to_owned(),
                "160k".to_owned(),
            ]);
        }
    }

    args.extend([
        "-movflags".to_owned(),
        "+frag_keyframe+empty_moov".to_owned(),
        output.to_string_lossy().into_owned(),
    ]);

    args
}

struct ActiveJob {
    #[cfg(windows)]
    capture: windows_capture::Capture,
    state: AppStateHandle,
    child: Child,
    output_path: PathBuf,
    phase: Phase,
    started_at: Instant,
}

fn worker_loop(rx: Receiver<Cmd>) {
    let mut active: Option<ActiveJob> = None;
    let mut ffmpeg_found: Option<bool> = None;

    loop {
        if let Some(job) = active.as_mut() {
            let timeout = match job.phase {
                Phase::Starting => {
                    let elapsed = job.started_at.elapsed();
                    Duration::from_millis(400)
                        .saturating_sub(elapsed)
                        .min(Duration::from_millis(50))
                }
                _ => Duration::from_millis(500),
            };

            match rx.recv_timeout(timeout) {
                Ok(Cmd::Start { .. }) => {}
                Ok(Cmd::Stop { state }) => {
                    let job = active.take().expect("active job present");
                    stop_job(job, &state);
                    let files = read_recorded_files(&chosen_folder(&state));
                    update_state(&state, |r| {
                        r.files = files;
                    });
                    continue;
                }
                Ok(Cmd::Finish { reply }) => {
                    let job = active.take().expect("active job present");
                    let state = job.state.clone();
                    stop_job(job, &state);
                    let _ = reply.send(());
                    continue;
                }
                Ok(Cmd::Refresh { state }) => {
                    run_refresh(&state, &mut ffmpeg_found, Some(&job.output_path));
                    continue;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    let job = active.take().expect("active job present");
                    let state = job.state.clone();
                    stop_job(job, &state);
                    break;
                }
            }

            // Check child liveness after waiting.
            if let Some(job) = active.as_mut() {
                match job.child.try_wait() {
                    Ok(None) => {
                        if job.phase == Phase::Starting
                            && job.started_at.elapsed() >= Duration::from_millis(400)
                        {
                            let now = Instant::now();
                            job.phase = Phase::Recording;
                            update_state(&job.state, |r| {
                                r.phase = Phase::Recording;
                                r.running_since = Some(now);
                            });
                        }
                    }
                    Ok(Some(_)) | Err(_) => {
                        let job = active.take().expect("active job present");
                        handle_unexpected_exit(job);
                    }
                }
            }
        } else {
            match rx.recv() {
                Ok(Cmd::Start { state, options }) => {
                    active = start_job(state, options, &mut ffmpeg_found);
                }
                Ok(Cmd::Stop { .. }) => {}
                Ok(Cmd::Refresh { state }) => {
                    run_refresh(&state, &mut ffmpeg_found, None);
                }
                Ok(Cmd::Finish { reply }) => {
                    let _ = reply.send(());
                }
                Err(_) => break,
            }
        }
    }
}

fn start_job(
    state: AppStateHandle,
    options: Options,
    ffmpeg_found: &mut Option<bool>,
) -> Option<ActiveJob> {
    ACTIVE.store(true, Ordering::Release);
    update_state(&state, |r| {
        r.phase = Phase::Starting;
        r.running_since = None;
        r.error = None;
    });

    if platform::is_wayland_session() {
        ACTIVE.store(false, Ordering::Release);
        update_state(&state, |r| {
            r.phase = Phase::Idle;
            r.error = Some("Recording needs an X11 session for now".into());
        });
        return None;
    }

    let dir = chosen_folder(&state);
    if let Err(err) = std::fs::create_dir_all(&dir) {
        ACTIVE.store(false, Ordering::Release);
        update_state(&state, |r| {
            r.phase = Phase::Idle;
            r.error = Some(format!("Can't create folder: {err}"));
        });
        return None;
    }

    let filename = chrono::Local::now()
        .format("Skar_%Y-%m-%d_%H-%M-%S.mp4")
        .to_string();
    let output_path = dir.join(filename);
    let display = std::env::var("DISPLAY")
        .ok()
        .filter(|d| !d.trim().is_empty())
        .unwrap_or_else(|| ":0".to_owned());
    let args = build_ffmpeg_args(&options, &display, &output_path);

    let child = ffmpeg_command().and_then(|mut command| {
        command
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        configure_child_process(&mut command);
        command.spawn()
    });
    let child = match child {
        Ok(child) => child,
        Err(err) => {
            crate::services::log::error(format!(
                "recorder: ffmpeg failed to start: {:?}",
                err.kind()
            ));
            if err.kind() == io::ErrorKind::NotFound {
                *ffmpeg_found = Some(false);
            }
            ACTIVE.store(false, Ordering::Release);
            update_state(&state, |r| {
                r.phase = Phase::Idle;
                if err.kind() == io::ErrorKind::NotFound {
                    r.ffmpeg_found = Some(false);
                }
                r.error = Some(format!("Cannot start FFmpeg: {err}"));
            });
            return None;
        }
    };

    #[cfg(windows)]
    let (child, capture) = {
        let mut child = child;
        match windows_capture::Capture::attach(&mut child, options.system_sound, options.microphone)
        {
            Ok(capture) => (child, capture),
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                remove_if_empty(&output_path);
                ACTIVE.store(false, Ordering::Release);
                update_state(&state, |r| {
                    r.phase = Phase::Idle;
                    r.error = Some(format!("Recording unavailable: {err}"));
                });
                return None;
            }
        }
    };
    *ffmpeg_found = Some(true);
    Some(ActiveJob {
        #[cfg(windows)]
        capture,
        state,
        child,
        output_path,
        phase: Phase::Starting,
        started_at: Instant::now(),
    })
}

fn stop_job(mut job: ActiveJob, state: &AppStateHandle) {
    update_state(state, |r| {
        r.phase = Phase::Saving;
    });

    #[cfg(windows)]
    job.capture.stop();
    if let Some(mut stdin) = job.child.stdin.take() {
        let _ = stdin.write_all(b"q");
        let _ = stdin.flush();
    }

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match job.child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(50));
            }
            _ => {
                let _ = job.child.kill();
                let _ = job.child.wait();
                break;
            }
        }
    }

    remove_if_empty(&job.output_path);

    ACTIVE.store(false, Ordering::Release);
    update_state(state, |r| {
        r.phase = Phase::Idle;
        r.running_since = None;
    });
}

fn handle_unexpected_exit(mut job: ActiveJob) {
    crate::services::log::error("recorder: ffmpeg stopped unexpectedly");
    let _ = job.child.wait();
    remove_if_empty(&job.output_path);
    let files = read_recorded_files(&chosen_folder(&job.state));

    ACTIVE.store(false, Ordering::Release);
    update_state(&job.state, |r| {
        r.phase = Phase::Idle;
        r.running_since = None;
        r.files = files;
        r.error = Some("Recording stopped unexpectedly".into());
    });
}

fn remove_if_empty(path: &Path) {
    if let Ok(meta) = std::fs::metadata(path) {
        if meta.len() == 0 {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// `unfinished` is the file being recorded now, left out of the list until it is saved.
fn run_refresh(
    state: &AppStateHandle,
    ffmpeg_found: &mut Option<bool>,
    unfinished: Option<&Path>,
) {
    if *ffmpeg_found != Some(true) {
        *ffmpeg_found = Some(probe_ffmpeg());
    }
    let found = *ffmpeg_found;
    let mut files = read_recorded_files(&chosen_folder(state));
    files.retain(|file| Some(file.path.as_path()) != unfinished);
    update_state(state, |r| {
        r.ffmpeg_found = found;
        r.files = files;
    });
}

pub const FFMPEG_UNAVAILABLE: &str = if cfg!(bundled_ffmpeg) {
    "Bundled FFmpeg unavailable. Check local cache permissions."
} else {
    "Install ffmpeg to record"
};

fn ffmpeg_command() -> io::Result<Command> {
    #[cfg(bundled_ffmpeg)]
    {
        bundled::executable().map(Command::new)
    }
    #[cfg(not(bundled_ffmpeg))]
    {
        Ok(Command::new("ffmpeg"))
    }
}

fn probe_ffmpeg() -> bool {
    let Ok(mut command) = ffmpeg_command() else {
        return false;
    };
    command
        .arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.status().is_ok_and(|s| s.success())
}

fn read_recorded_files(dir: &Path) -> Vec<RecordedFile> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_owned) else {
            continue;
        };
        if !name.starts_with("Skar_") || !name.ends_with(".mp4") {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        files.push(RecordedFile {
            path,
            name,
            size_bytes: meta.len(),
            modified,
        });
    }
    files.sort_by(|a, b| {
        b.modified
            .cmp(&a.modified)
            .then_with(|| b.name.cmp(&a.name))
    });
    files.truncate(30);
    files
}

fn update_state(state: &AppStateHandle, f: impl FnOnce(&mut RecordingState)) {
    if let Ok(mut st) = state.lock() {
        f(&mut st.recording);
    }
    super::wake_ui();
}

fn configure_child_process(command: &mut Command) {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        // Ensure ffmpeg dies with Skar if the HUD exits unexpectedly.
        // SAFETY: prctl is async-signal-safe and only affects the child process.
        unsafe {
            command.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                Ok(())
            });
        }
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = command;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_opts(system_sound: bool, microphone: bool) -> Options {
        Options {
            area: MonitorGeometry {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            system_sound,
            microphone,
        }
    }

    #[test]
    fn linux_args_no_sound() {
        let args = build_ffmpeg_args_for(
            &sample_opts(false, false),
            ":0",
            Path::new("/tmp/out.mp4"),
            false,
        );
        assert_eq!(
            args,
            vec![
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-thread_queue_size",
                "512",
                "-analyzeduration",
                "0",
                "-probesize",
                "32",
                "-f",
                "x11grab",
                "-framerate",
                "30",
                "-video_size",
                "1920x1080",
                "-i",
                ":0+0,0",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-crf",
                "23",
                "-pix_fmt",
                "yuv420p",
                "-threads",
                "1",
                "-r",
                "30",
                "-movflags",
                "+frag_keyframe+empty_moov",
                "/tmp/out.mp4",
            ]
        );
    }

    #[test]
    fn linux_args_system_sound_only() {
        let args = build_ffmpeg_args_for(
            &sample_opts(true, false),
            ":1",
            Path::new("/tmp/out.mp4"),
            false,
        );
        assert_eq!(
            args,
            vec![
                "-hide_banner",
                "-loglevel",
                "error",
                "-y",
                "-thread_queue_size",
                "512",
                "-analyzeduration",
                "0",
                "-probesize",
                "32",
                "-f",
                "x11grab",
                "-framerate",
                "30",
                "-video_size",
                "1920x1080",
                "-i",
                ":1+0,0",
                "-thread_queue_size",
                "512",
                "-analyzeduration",
                "0",
                "-probesize",
                "32",
                "-f",
                "pulse",
                "-i",
                "@DEFAULT_MONITOR@",
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-crf",
                "23",
                "-pix_fmt",
                "yuv420p",
                "-threads",
                "1",
                "-r",
                "30",
                "-c:a",
                "aac",
                "-b:a",
                "160k",
                "-movflags",
                "+frag_keyframe+empty_moov",
                "/tmp/out.mp4",
            ]
        );
    }

    #[test]
    fn linux_args_microphone_only() {
        let args = build_ffmpeg_args_for(
            &sample_opts(false, true),
            ":0",
            Path::new("/tmp/out.mp4"),
            false,
        );
        assert!(args.windows(2).any(|w| w == ["-f", "pulse"]));
        assert!(args.windows(2).any(|w| w == ["-i", "@DEFAULT_SOURCE@"]));
        assert!(!args.iter().any(|a| a == "@DEFAULT_MONITOR@"));
        assert!(!args.iter().any(|a| a == "-filter_complex"));
        assert!(args.windows(4).any(|w| w == ["-c:a", "aac", "-b:a", "160k"]));
    }

    #[test]
    fn linux_args_both_sounds() {
        let args = build_ffmpeg_args_for(
            &sample_opts(true, true),
            ":0",
            Path::new("/tmp/out.mp4"),
            false,
        );
        assert!(args.windows(2).any(|w| w == ["-i", "@DEFAULT_MONITOR@"]));
        assert!(args.windows(2).any(|w| w == ["-i", "@DEFAULT_SOURCE@"]));
        assert!(args.windows(6).any(|w| {
            w == [
                "-filter_complex",
                "[1:a][2:a]amix=inputs=2:duration=longest:normalize=0[a]",
                "-map",
                "0:v",
                "-map",
                "[a]",
            ]
        }));
    }

    #[test]
    fn windows_audio_inputs() {
        for (system, mic) in [(false, false), (true, false), (false, true), (true, true)] {
            let args =
                build_ffmpeg_args_for(&sample_opts(system, mic), "", Path::new("out.mp4"), true);
            assert_eq!(
                args.iter().filter(|s| *s == "pipe:0").count(),
                usize::from(system || mic)
            );
            assert_eq!(args.iter().any(|s| s == "-shortest"), system || mic);
            assert!(!args.iter().any(|s| s == "pulse" || s == "-thread_queue_size"));
        }
    }

    #[test]
    fn odd_sizes_and_monitor_offset() {
        let opts = Options {
            area: MonitorGeometry {
                x: 2560,
                y: 180,
                width: 1921,
                height: 1081,
            },
            system_sound: false,
            microphone: false,
        };
        let linux_args = build_ffmpeg_args_for(&opts, ":0", Path::new("/tmp/off.mp4"), false);
        assert!(linux_args.windows(4).any(|w| w == ["-video_size", "1920x1080", "-i", ":0+2560,180"]));

        let win_args = build_ffmpeg_args_for(&opts, ":0", Path::new("out.mp4"), true);
        assert!(win_args.windows(8).any(|w| {
            w == [
                "-offset_x",
                "2560",
                "-offset_y",
                "180",
                "-video_size",
                "1920x1080",
                "-i",
                "desktop",
            ]
        }));
    }

    #[test]
    fn chosen_folder_replaces_the_default() {
        assert_eq!(folder(" /mnt/clips "), PathBuf::from("/mnt/clips"));
        assert_eq!(folder("  "), default_folder());
    }

    #[test]
    fn elapsed_tracks_running_since() {
        let mut st = RecordingState::default();
        let t0 = Instant::now();
        assert_eq!(st.elapsed(t0), Duration::ZERO);

        st.running_since = Some(t0);
        let t1 = t0 + Duration::from_secs(42);
        assert_eq!(st.elapsed(t1), Duration::from_secs(42));
        assert_eq!(st.elapsed(t0 - Duration::from_secs(1)), Duration::ZERO);
    }

    /// Records the real screen. Point `XDG_CONFIG_HOME` at a folder whose `user-dirs.dirs` sends
    /// videos somewhere temporary first.
    #[test]
    #[ignore]
    fn record_real_screen() {
        let state = std::sync::Arc::new(std::sync::Mutex::new(crate::state::SharedState::new(
            crate::config::AppConfig::default(),
        )));
        let seconds = std::env::var("SKAR_TEST_SECONDS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(10);
        start(&state, sample_opts(true, false));
        thread::sleep(Duration::from_secs(seconds));
        let phase = state.lock().unwrap().recording.phase;
        assert_eq!(phase, Phase::Recording);
        let stopping = Instant::now();
        finish_before_exit();
        println!("saved in {:?}, {:?}", stopping.elapsed(), read_recorded_files(&folder("")));
        assert!(!state.lock().unwrap().recording.active());
    }
}
