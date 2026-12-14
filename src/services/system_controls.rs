use crate::platform;
use crate::state::AppStateHandle;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

struct KeepAwakeGuard {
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
                refresh_brightness(&state);
                if tick.is_multiple_of(5) {
                    refresh_audio_outputs(&state);
                    refresh_wifi(&state);
                    refresh_bluetooth(&state);
                    refresh_dark_mode(&state);
                }
                tick = tick.wrapping_add(1);
                thread::sleep(Duration::from_secs(2));
            }
        })
        .ok();
}

fn refresh_volume(state: &AppStateHandle) {
    let Some((vol, muted)) = platform::speaker_volume(None, false) else {
        return;
    };
    let now = Instant::now();
    if let Ok(mut st) = state.lock() {
        let osd_enabled = st.config.osd_enabled;
        st.controls.apply_volume_reading(vol, muted, osd_enabled, now);
    }
}

fn refresh_brightness(state: &AppStateHandle) {
    let brightness = platform::read_brightness();
    let now = Instant::now();
    if let Ok(mut st) = state.lock() {
        let osd_enabled = st.config.osd_enabled;
        st.controls
            .apply_brightness_reading(brightness, osd_enabled, now);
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
    }
}

fn refresh_dark_mode(state: &AppStateHandle) {
    let dark = platform::read_dark_mode();
    if let Ok(mut st) = state.lock() {
        st.controls.dark_mode = dark;
    }
}

#[allow(dead_code)]
pub fn set_volume(state: &AppStateHandle, pct: u8) {
    let pct = pct.min(100);
    if let Ok(mut st) = state.lock() {
        st.controls.volume = pct;
        st.controls.suppress_volume_osd_until = Some(Instant::now() + Duration::from_millis(1200));
    }
    let state = state.clone();
    thread::spawn(move || {
        if let Some((vol, muted)) = platform::speaker_volume(Some(pct), false) {
            if let Ok(mut st) = state.lock() {
                st.controls.volume = vol;
                st.controls.muted = muted;
                st.controls.volume_initialized = true;
            }
        }
    });
}

#[allow(dead_code)]
pub fn toggle_mute(state: &AppStateHandle) {
    if let Ok(mut st) = state.lock() {
        st.controls.muted = !st.controls.muted;
        st.controls.suppress_volume_osd_until = Some(Instant::now() + Duration::from_millis(1200));
    }
    let state = state.clone();
    thread::spawn(move || {
        if let Some((vol, muted)) = platform::speaker_volume(None, true) {
            if let Ok(mut st) = state.lock() {
                st.controls.volume = vol;
                st.controls.muted = muted;
                st.controls.volume_initialized = true;
            }
        }
    });
}

#[allow(dead_code)]
pub fn set_brightness(state: &AppStateHandle, pct: u8) {
    let pct = pct.min(100);
    if let Ok(mut st) = state.lock() {
        if st.controls.brightness.is_some() {
            st.controls.brightness = Some(pct);
        }
        st.controls.suppress_brightness_osd_until =
            Some(Instant::now() + Duration::from_millis(1200));
    }
    let state = state.clone();
    thread::spawn(move || {
        if platform::set_brightness(pct) {
            refresh_brightness(&state);
        }
    });
}

#[allow(dead_code)]
pub fn set_wifi(state: &AppStateHandle, enabled: bool) {
    if let Ok(mut st) = state.lock() {
        st.controls.wifi_enabled = enabled;
        if !enabled {
            st.controls.wifi_ssid = None;
        }
    }
    let state = state.clone();
    thread::spawn(move || {
        let _ = platform::set_wifi(enabled);
        refresh_wifi(&state);
    });
}

#[allow(dead_code)]
pub fn set_bluetooth(state: &AppStateHandle, powered: bool) {
    if let Ok(mut st) = state.lock() {
        st.controls.bluetooth_powered = powered;
        if !powered {
            st.controls.bluetooth_devices.clear();
        }
    }
    let state = state.clone();
    thread::spawn(move || {
        let _ = platform::set_bluetooth(powered);
        refresh_bluetooth(&state);
    });
}

#[allow(dead_code)]
pub fn set_default_output(state: &AppStateHandle, id: String) {
    let state = state.clone();
    thread::spawn(move || {
        if platform::set_default_audio_output(&id) {
            refresh_audio_outputs(&state);
            refresh_volume(&state);
        }
    });
}

#[allow(dead_code)]
pub fn set_keep_awake(state: &AppStateHandle, enabled: bool) {
    let active = if enabled {
        let mut guard = KEEP_AWAKE.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_none() {
            #[cfg(target_os = "linux")]
            {
                if let Ok(child) = std::process::Command::new("systemd-inhibit")
                    .args([
                        "--what=idle:sleep",
                        "--who=Skar",
                        "--why=Keep awake",
                        "sleep",
                        "infinity",
                    ])
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                {
                    *guard = Some(KeepAwakeGuard { child });
                }
            }
            #[cfg(not(target_os = "linux"))]
            {
                // TODO(windows): SetThreadExecutionState(ES_CONTINUOUS|ES_SYSTEM_REQUIRED|ES_DISPLAY_REQUIRED) on a dedicated thread.
                *guard = Some(KeepAwakeGuard {});
            }
        }
        guard.is_some()
    } else {
        stop_keep_awake();
        false
    };
    if let Ok(mut st) = state.lock() {
        st.controls.keep_awake = active;
    }
}

#[allow(dead_code)]
pub fn toggle_keep_awake(state: &AppStateHandle) {
    let current = state.lock().map(|st| st.controls.keep_awake).unwrap_or(false);
    set_keep_awake(state, !current);
}

pub fn stop_keep_awake() {
    if let Ok(mut guard) = KEEP_AWAKE.lock() {
        *guard = None;
    }
}

#[allow(dead_code)]
pub fn turn_screen_off() {
    thread::spawn(|| {
        thread::sleep(Duration::from_millis(500));
        let _ = platform::turn_screen_off();
    });
}

#[allow(dead_code)]
pub fn toggle_dark_mode(state: &AppStateHandle) {
    let next = {
        let Ok(mut st) = state.lock() else {
            return;
        };
        let Some(current) = st.controls.dark_mode else {
            return;
        };
        let target = !current;
        st.controls.dark_mode = Some(target);
        target
    };
    let state = state.clone();
    thread::spawn(move || {
        let _ = platform::set_dark_mode(next);
        refresh_dark_mode(&state);
    });
}

#[allow(dead_code)]
pub fn toggle_mic_mute(state: &AppStateHandle) {
    let state = state.clone();
    thread::spawn(move || {
        if let Some(muted) = platform::toggle_mic_mute() {
            if let Ok(mut st) = state.lock() {
                st.mic_call.mic_muted = muted;
            }
        }
    });
}
