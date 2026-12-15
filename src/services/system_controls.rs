use crate::platform;
use crate::state::{AppStateHandle, SharedState};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

/// How long Skar's own slider changes keep the notch pop-up quiet.
const OSD_SUPPRESS: Duration = Duration::from_millis(1200);

struct KeepAwakeGuard {
    #[cfg(windows)]
    _stop: std::sync::mpsc::Sender<()>,
    #[cfg(target_os = "linux")]
    child: std::process::Child,
}

impl Drop for KeepAwakeGuard {
    fn drop(&mut self) {
        #[cfg(target_os = "linux")]
        {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

static KEEP_AWAKE: Mutex<Option<KeepAwakeGuard>> = Mutex::new(None);

pub fn spawn_system_controls_service(state: AppStateHandle) {
    let vol_state = state.clone();
    thread::Builder::new()
        .name("system-controls-vol".into())
        .spawn(move || {
            refresh_volume(&vol_state);
            platform::watch_volume_events(|| {
                refresh_volume(&vol_state);
            });
        })
        .ok();

    thread::Builder::new()
        .name("system-controls-poll".into())
        .spawn(move || {
            let mut tick: u64 = 0;
            loop {
                sync_system_osd(&state);
                refresh_brightness(&state);
                if tick.is_multiple_of(33) {
                    refresh_audio_outputs(&state);
                    refresh_wifi(&state);
                    refresh_bluetooth(&state);
                    refresh_dark_mode(&state);
                }
                tick = tick.wrapping_add(1);
                // Brightness is two tiny sysfs reads; everything else runs every ~10 s.
                thread::sleep(Duration::from_millis(300));
            }
        })
        .ok();
}

/// Set when Skar is quitting, so the poller cannot hide the pop-ups again.
static QUITTING: AtomicBool = AtomicBool::new(false);
/// Whether the desktop's pop-ups are hidden right now. Held while changing them.
static SYSTEM_OSD_HIDDEN: Mutex<Option<bool>> = Mutex::new(None);

/// Hides or brings back the desktop's own volume/brightness pop-up to match the settings.
/// It only hides while Skar's own is on, so there is always one of them.
fn sync_system_osd(state: &AppStateHandle) {
    let mut hidden = SYSTEM_OSD_HIDDEN.lock().unwrap_or_else(|e| e.into_inner());
    let want = !QUITTING.load(Ordering::Acquire)
        && state
            .lock()
            .is_ok_and(|st| st.config.hide_system_osd && st.config.osd_enabled)
        && platform::can_hide_system_osd();
    if *hidden == Some(want) {
        return;
    }
    *hidden = Some(want);
    #[cfg(target_os = "windows")]
    platform::system_osd_windows::set_hidden(want);
    #[cfg(target_os = "linux")]
    {
        let Ok(before) = state.lock().map(|st| st.config.system_osd_changes.clone()) else {
            return;
        };
        let mut changes = before.clone();
        if want {
            platform::system_osd_linux::hide(&mut changes);
        } else {
            platform::system_osd_linux::restore(&mut changes);
        }
        if changes != before {
            if let Ok(mut st) = state.lock() {
                st.config.system_osd_changes = changes;
                st.config.save();
            }
        }
    }
}

/// Brings the desktop's own pop-ups back before Skar exits.
pub fn release_system_osd(state: &AppStateHandle) {
    QUITTING.store(true, Ordering::Release);
    sync_system_osd(state);
}

fn refresh_volume(state: &AppStateHandle) {
    let Some((vol, muted)) = platform::speaker_volume(None, false) else {
        return;
    };
    let now = Instant::now();
    if let Ok(mut st) = state.lock() {
        let osd_enabled = st.config.osd_enabled;
        st.controls.apply_volume_reading(vol, muted, osd_enabled, now);
        if st.controls.osd.is_some_and(|osd| osd.started_at == now) {
            super::wake_ui();
        }
    }
}

fn refresh_brightness(state: &AppStateHandle) {
    let brightness = platform::read_brightness();
    let now = Instant::now();
    if let Ok(mut st) = state.lock() {
        let osd_enabled = st.config.osd_enabled;
        st.controls
            .apply_brightness_reading(brightness, osd_enabled, now);
        if st.controls.osd.is_some_and(|osd| osd.started_at == now) {
            super::wake_ui();
        }
    }
}

fn refresh_audio_outputs(state: &AppStateHandle) {
    let outputs = platform::list_audio_outputs();
    if let Ok(mut st) = state.lock() {
        st.controls.audio_outputs = outputs;
    }
}

fn refresh_wifi(state: &AppStateHandle) {
    let (enabled, ssid) = platform::read_wifi();
    if let Ok(mut st) = state.lock() {
        st.controls.wifi_enabled = enabled;
        st.controls.wifi_ssid = ssid;
    }
}

fn refresh_bluetooth(state: &AppStateHandle) {
    let (powered, devices) = platform::read_bluetooth();
    let now = Instant::now();
    if let Ok(mut st) = state.lock() {
        let osd_enabled = st.config.osd_enabled;
        st.controls
            .apply_bluetooth_reading(powered, devices, osd_enabled, now);
        if st.controls.osd.is_some_and(|osd| osd.started_at == now) {
            super::wake_ui();
        }
    }
}

fn refresh_dark_mode(state: &AppStateHandle) {
    let dark = platform::read_dark_mode();
    if let Ok(mut st) = state.lock() {
        st.controls.dark_mode = dark;
    }
}

// The UI draws while it holds the `SharedState` lock, so the commands below take the state
// the caller already locked. They must never call `state.lock()` on the calling thread:
// the mutex is not re-entrant and doing so freezes the whole app. Only the background
// closures may lock.

/// Runs a system command off the UI thread. Tests never touch the real system.
fn run_in_background(job: impl FnOnce() + Send + 'static) {
    if cfg!(test) {
        return;
    }
    thread::spawn(job);
}

/// Sends slider values in order, skipping to the newest when the system lags behind a drag.
struct LatestValue {
    /// (value waiting to be sent, whether a worker is running)
    slot: Mutex<(Option<u8>, bool)>,
}

impl LatestValue {
    const fn new() -> Self {
        Self { slot: Mutex::new((None, false)) }
    }

    /// Queues `value`. Returns true when the caller must start a worker.
    fn push(&self, value: u8) -> bool {
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        slot.0 = Some(value);
        !std::mem::replace(&mut slot.1, true)
    }

    /// Takes the newest value, or marks the worker as finished.
    fn next(&self) -> Option<u8> {
        let mut slot = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        let value = slot.0.take();
        slot.1 = value.is_some();
        value
    }
}

static VOLUME_QUEUE: LatestValue = LatestValue::new();
static BRIGHTNESS_QUEUE: LatestValue = LatestValue::new();

pub fn set_volume(st: &mut SharedState, pct: u8) {
    let pct = pct.min(100);
    st.controls.volume = pct;
    st.controls.suppress_volume_osd_until = Some(Instant::now() + OSD_SUPPRESS);
    if VOLUME_QUEUE.push(pct) {
        run_in_background(|| {
            while let Some(pct) = VOLUME_QUEUE.next() {
                let _ = platform::speaker_volume(Some(pct), false);
            }
        });
    }
}

pub fn toggle_mute(st: &mut SharedState, state: &AppStateHandle) {
    st.controls.muted = !st.controls.muted;
    st.controls.suppress_volume_osd_until = Some(Instant::now() + OSD_SUPPRESS);
    let state = state.clone();
    run_in_background(move || {
        let _ = platform::speaker_volume(None, true);
        refresh_volume(&state);
    });
}

pub fn set_brightness(st: &mut SharedState, pct: u8) {
    // 0 turns some panels fully black, leaving no way to see the slider.
    let pct = pct.clamp(3, 100);
    if st.controls.brightness.is_some() {
        st.controls.brightness = Some(pct);
    }
    st.controls.suppress_brightness_osd_until = Some(Instant::now() + OSD_SUPPRESS);
    if BRIGHTNESS_QUEUE.push(pct) {
        run_in_background(|| {
            while let Some(pct) = BRIGHTNESS_QUEUE.next() {
                let _ = platform::set_brightness(pct);
            }
        });
    }
}

pub fn toggle_wifi(st: &mut SharedState, state: &AppStateHandle) {
    let enabled = !st.controls.wifi_enabled;
    st.controls.wifi_enabled = enabled;
    if !enabled {
        st.controls.wifi_ssid = None;
    }
    let state = state.clone();
    run_in_background(move || {
        let _ = platform::set_wifi(enabled);
        refresh_wifi(&state);
    });
}

pub fn toggle_bluetooth(st: &mut SharedState, state: &AppStateHandle) {
    let powered = !st.controls.bluetooth_powered;
    st.controls.bluetooth_powered = powered;
    if !powered {
        st.controls.bluetooth_devices.clear();
    }
    let state = state.clone();
    run_in_background(move || {
        let _ = platform::set_bluetooth(powered);
        refresh_bluetooth(&state);
    });
}

pub fn set_default_output(state: &AppStateHandle, id: String) {
    let state = state.clone();
    run_in_background(move || {
        if platform::set_default_audio_output(&id) {
            refresh_audio_outputs(&state);
            refresh_volume(&state);
        }
    });
}

pub fn toggle_keep_awake(st: &mut SharedState) {
    st.controls.keep_awake = if st.controls.keep_awake {
        stop_keep_awake();
        false
    } else {
        start_keep_awake()
    };
}

fn start_keep_awake() -> bool {
    if cfg!(test) {
        return true;
    }
    let mut guard = KEEP_AWAKE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        #[cfg(target_os = "linux")]
        {
            *guard = std::process::Command::new("systemd-inhibit")
                .args(["--what=idle:sleep", "--who=Skar", "--why=Keep awake", "sleep", "infinity"])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .ok()
                .map(|child| KeepAwakeGuard { child });
        }
        #[cfg(not(target_os = "linux"))]
        {
            use windows::Win32::System::Power::*;
            let (stop, wait) = std::sync::mpsc::channel();
            let (ready, started) = std::sync::mpsc::channel();
            thread::spawn(move || unsafe {
                let ok = SetThreadExecutionState(
                    ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED,
                )
                .0 != 0;
                let _ = ready.send(ok);
                if ok {
                    let _ = wait.recv();
                    SetThreadExecutionState(ES_CONTINUOUS);
                }
            });
            if started.recv() == Ok(true) {
                *guard = Some(KeepAwakeGuard { _stop: stop });
            }
        }
    }
    guard.is_some()
}

pub fn stop_keep_awake() {
    if let Ok(mut guard) = KEEP_AWAKE.lock() {
        *guard = None;
    }
}

pub fn turn_screen_off() {
    run_in_background(|| {
        thread::sleep(Duration::from_millis(500));
        let _ = platform::turn_screen_off();
    });
}

pub fn toggle_dark_mode(st: &mut SharedState, state: &AppStateHandle) {
    let Some(current) = st.controls.dark_mode else {
        return;
    };
    let next = !current;
    st.controls.dark_mode = Some(next);
    let state = state.clone();
    run_in_background(move || {
        let _ = platform::set_dark_mode(next);
        refresh_dark_mode(&state);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latest_value_skips_stale_slider_positions() {
        let q = LatestValue::new();
        assert!(q.push(10), "first value starts a worker");
        assert!(!q.push(20) && !q.push(30), "a running worker is reused");
        assert_eq!(q.next(), Some(30));
        assert_eq!(q.next(), None);
        assert!(q.push(40), "a finished worker is restarted");
    }
}
