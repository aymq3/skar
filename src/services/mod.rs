pub mod agents;
pub mod art;
#[cfg(target_os = "linux")]
pub mod browser_tabs;
mod browser_playback;
pub mod calendar;
pub mod clipboard;
pub mod dependencies;
pub mod downloads;
pub mod focus;
pub mod log;
pub mod lyrics;
pub mod report;
pub mod perf;
pub mod recorder;
pub mod spectrum;
pub mod system_controls;
pub mod weather;
pub mod wifi_share;
pub mod world_clock;

use crate::config::{HudShape, ThemeKind};
use crate::platform::{self, PlatformEvent};
use crate::state::AppStateHandle;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

static UI_CONTEXT: std::sync::OnceLock<egui::Context> = std::sync::OnceLock::new();

/// Lets background services redraw the HUD at once instead of at its next idle tick.
pub fn set_ui_context(ctx: egui::Context) {
    let _ = UI_CONTEXT.set(ctx);
}

fn wake_ui() {
    if let Some(ctx) = UI_CONTEXT.get() {
        ctx.request_repaint();
    }
}

static PENDING_NOTICES: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

pub(crate) fn queue_notice(title: impl Into<String>, body: impl Into<String>) {
    if let Ok(mut q) = PENDING_NOTICES.lock() {
        q.push((title.into(), body.into()));
    }
}

/// Builds a `ureq::Agent` with `native-tls` explicitly attached (required in `ureq` 2.x
/// when `default-features = false` so HTTPS works for Weather, Lyrics, and Album Art!).
pub fn https_agent(timeout_secs: u64) -> ureq::Agent {
    let mut b = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent("Skar/0.1 (https://github.com/skar)");
    if let Ok(tls) = native_tls::TlsConnector::new() {
        b = b.tls_connector(Arc::new(tls));
    }
    b.build()
}

/// Reads one small HTTP/1.1 request (head and `Content-Length` body) from a local
/// bridge connection. A single `read` can return the head before the body arrives.
pub(crate) fn read_http_request(stream: &mut impl std::io::Read, max: usize) -> Option<(String, String)> {
    let mut data = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(i) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        if data.len() >= max {
            return None;
        }
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            if data.is_empty() {
                return None;
            }
            break data.len();
        }
        data.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&data[..head_end]).into_owned();
    let length = head
        .lines()
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.trim().parse::<usize>().ok())
        .unwrap_or(0)
        .min(max);
    let body_start = (head_end + 4).min(data.len());
    let mut body = data[body_start..].to_vec();
    while body.len() < length {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(length);
    Some((head, String::from_utf8_lossy(&body).into_owned()))
}

pub fn start_all(state: AppStateHandle) {
    let (tx, rx) = mpsc::channel::<PlatformEvent>();
    platform::start_platform_services(tx);

    // Platform event handler (mic shortcut, desktop notifications, system tray)
    let ev_state = state.clone();
    thread::Builder::new()
        .name("platform-events".into())
        .spawn(move || {
            while let Ok(ev) = rx.recv() {
                match ev {
                    PlatformEvent::GlobalMicMuteTriggered | PlatformEvent::TrayToggleMicMute => {
                        let new_muted = platform::toggle_mic_mute();
                        if let Ok(mut st) = ev_state.lock() {
                            match new_muted {
                                Some(muted) => {
                                    st.mic_call.mic_available = true;
                                    st.mic_call.mic_muted = muted;
                                    st.push_notification(
                                        "Microphone",
                                        if muted { "Mic Muted" } else { "Mic Live" },
                                        "Use the shortcut, the HUD or the tray menu to change it.",
                                        false,
                                        false,
                                    );
                                }
                                // Leave the state alone instead of pretending it toggled.
                                None => st.push_notification(
                                    "Microphone",
                                    "No microphone found",
                                    "Connect a microphone, then try again.",
                                    false,
                                    false,
                                ),
                            }
                        }
                    }
                    PlatformEvent::NotificationReceived(mut entry) => {
                        if let Ok(mut st) = ev_state.lock() {
                            // Skar's own volume/brightness pop-up already shows these.
                            if entry.is_level_popup && st.config.osd_enabled {
                                continue;
                            }
                            agents::notify_from_os_notification(
                                &mut st,
                                &entry.app_name,
                                &entry.title,
                                &entry.body,
                            );
                            // Keep icons, desktop entry and replace key; ids come from state's counter.
                            entry.id = 0;
                            st.push_notification_entry(entry, false);
                        }
                    }
                    PlatformEvent::TrayToggleHud => {
                        if let Ok(mut st) = ev_state.lock() {
                            st.hud_visible = !st.hud_visible;
                        }
                    }
                    PlatformEvent::TrayToggleShape => {
                        if let Ok(mut st) = ev_state.lock() {
                            st.config.shape = match st.config.shape {
                                HudShape::Notch => HudShape::FloatingIsland,
                                HudShape::FloatingIsland => HudShape::Notch,
                            };
                            st.style_dirty = true;
                            st.config.save();
                        }
                    }
                    PlatformEvent::TrayCycleTheme => {
                        if let Ok(mut st) = ev_state.lock() {
                            let idx = ThemeKind::ALL
                                .iter()
                                .position(|t| *t == st.config.theme)
                                .unwrap_or(0);
                            st.config.theme = ThemeKind::ALL[(idx + 1) % ThemeKind::ALL.len()];
                            st.style_dirty = true;
                            st.config.save();
                        }
                    }
                    PlatformEvent::TrayCaptureScreen => {
                        if let Ok(mut st) = ev_state.lock() {
                            st.capture_requested = true;
                        }
                    }
                    PlatformEvent::TrayOpenSettings => {
                        if let Ok(mut st) = ev_state.lock() {
                            st.settings_open_requested = true;
                        }
                    }
                    PlatformEvent::TrayQuit => {
                        if let Ok(mut st) = ev_state.lock() {
                            st.quit_requested = true;
                        }
                    }
                }
            }
        })
        .ok();

    browser_playback::start();
    #[cfg(target_os = "linux")]
    browser_tabs::start();

    // Media & Mic poller
    let media_state = state.clone();
    thread::Builder::new()
        .name("media-mic-poller".into())
        .spawn(move || {
            let mut last_track_key = String::new();
            let mut last_art_url: Option<String> = None;
            let mut last_raw_pos: f64 = -1.0;
            let mut art_retry_count: u8 = 0;
            let mut art_retry_ticks: u8 = 0;
            let mut mic_none_streak: u8 = 0;
            let mut last_mic_check: Option<std::time::Instant> = None;
            let mut last_battery_check: Option<std::time::Instant> = None;
            let mut last_filter: Vec<String> = media_state
                .lock()
                .map(|st| st.config.media_player_filter.clone())
                .unwrap_or_default();
            if !last_filter.is_empty() {
                platform::set_media_filter(last_filter.clone());
            }
            loop {
                let mut info = platform::query_media_info();
                browser_playback::apply_if_fresh(&mut info);
                let sampled_at = std::time::Instant::now();
                let raw_pos = info.position_secs;

                let mic_queried = last_mic_check
                    .map(|t| sampled_at.duration_since(t) >= Duration::from_secs(4))
                    .unwrap_or(true);
                let mic_opt = if mic_queried {
                    last_mic_check = Some(sampled_at);
                    platform::get_mic_muted()
                } else {
                    None
                };
                let battery_opt = if last_battery_check
                    .map(|t| sampled_at.duration_since(t) >= Duration::from_secs(20))
                    .unwrap_or(true)
                {
                    last_battery_check = Some(sampled_at);
                    Some(platform::query_battery_info())
                } else {
                    None
                };

                let pending_notices: Vec<(String, String)> = PENDING_NOTICES
                    .lock()
                    .map(|mut q| std::mem::take(&mut *q))
                    .unwrap_or_default();

                // Commit st.media FIRST so fast local album-art/lyrics threads never race st.media.track_key()!
                let mut art_missing = false;
                let mut want_lyrics = true;
                let mut updated_filter: Option<Vec<String>> = None;
                if let Ok(mut st) = media_state.lock() {
                    if st.config.media_player_filter != last_filter {
                        let next_filter = st.config.media_player_filter.clone();
                        last_filter = next_filter.clone();
                        updated_filter = Some(next_filter);
                    }
                    let player_trimmed = info.player_name.trim();
                    if !player_trimmed.is_empty()
                        && !st
                            .seen_players
                            .iter()
                            .any(|p| p.eq_ignore_ascii_case(player_trimmed))
                    {
                        st.seen_players.push(player_trimmed.to_string());
                    }
                    for (title, body) in pending_notices {
                        st.push_notification("Skar", title, body, false, false);
                    }
                    if st.apply_media_sample(info.clone(), sampled_at, last_raw_pos) {
                        last_raw_pos = raw_pos;
                    } else {
                        info = st.media.clone();
                    }
                    if mic_queried {
                        match mic_opt {
                            Some(m) => {
                                mic_none_streak = 0;
                                st.mic_call.mic_muted = m;
                                st.mic_call.mic_available = true;
                            }
                            None => {
                                mic_none_streak = mic_none_streak.saturating_add(1);
                                if mic_none_streak >= 2 {
                                    st.mic_call.mic_available = false;
                                }
                            }
                        }
                    }
                    if let Some(bat) = battery_opt {
                        st.battery = bat;
                    }
                    if !info.has_track() && info.track_key() != last_track_key {
                        st.album_art.track_key.clear();
                        st.album_art.rgba = None;
                        st.album_art.backdrop_src_rgba = None;
                        st.album_art.blurred_rgba = None;
                        st.album_art.primary_rgb = None;
                        st.album_art.secondary_rgb = None;
                        st.album_art.revision = st.album_art.revision.wrapping_add(1);
                    }
                    art_missing = st.album_art.rgba.is_none();
                    want_lyrics = st.config.wants_lyrics();
                }
                if let Some(filter) = updated_filter {
                    platform::set_media_filter(filter);
                }

                platform::follow_lyrics(&info, want_lyrics);
                let track_key = info.track_key();
                let track_changed = track_key != last_track_key;
                let art_changed = info.art_url != last_art_url;
                if track_changed {
                    last_track_key = track_key.clone();
                    art_retry_count = 0;
                    art_retry_ticks = 0;
                    if info.has_track()
                        && (want_lyrics || (info.duration_secs <= 0.5 && !info.artist.trim().is_empty()))
                    {
                        lyrics::fetch_lyrics_async(
                            media_state.clone(),
                            info.artist.clone(),
                            info.title.clone(),
                            track_key.clone(),
                        );
                    }
                }

                // Re-fetch album art if track changed, if browser resolved artUrl asynchronously,
                // OR retry up to 4 times (~2s apart) when Windows SMTC / browser thumbnail wasn't
                // ready on the very first poll (fixes YouTube / Twitch / Kick thumbnails & colors!).
                let should_retry_art = info.has_track()
                    && art_missing
                    && art_retry_count < 4
                    && {
                        art_retry_ticks = art_retry_ticks.saturating_add(1);
                        art_retry_ticks >= 3
                    };
                if info.has_track() && (track_changed || art_changed || should_retry_art) {
                    if should_retry_art && !track_changed && !art_changed {
                        art_retry_count += 1;
                    }
                    art_retry_ticks = 0;
                    last_art_url = info.art_url.clone();
                    art::fetch_album_art_async(
                        media_state.clone(),
                        info.art_url.clone(),
                        track_key,
                        info.title.clone(),
                        info.artist.clone(),
                        info.album.clone(),
                        info.player_name.clone(),
                        info.desktop_entry.clone(),
                    );
                } else if !info.has_track() {
                    last_art_url = None;
                    art_retry_count = 0;
                    art_retry_ticks = 0;
                }

                platform::wait_for_media_change(Duration::from_millis(1000));
            }
        })
        .ok();

    clipboard::spawn_clipboard_watcher(state.clone());
    downloads::spawn_downloads_service(state.clone());
    agents::spawn_agents_service(state.clone());
    perf::spawn_perf_service(state.clone());
    weather::spawn_weather_service(state.clone());
    system_controls::spawn_system_controls_service(state.clone());
    spectrum::spawn_spectrum_service();
    calendar::spawn_calendar_service(state.clone());
    focus::spawn_focus_service(state);
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_split_http_request() {
        struct Parts(Vec<&'static [u8]>);
        impl std::io::Read for Parts {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                if self.0.is_empty() {
                    return Ok(0);
                }
                let part = self.0.remove(0);
                buf[..part.len()].copy_from_slice(part);
                Ok(part.len())
            }
        }
        let mut stream = Parts(vec![
            b"POST /x HTTP/1.1\r\nContent-Length: 7\r\n\r\n",
            b"{\"a\"",
            b":1}",
        ]);
        let (head, body) = super::read_http_request(&mut stream, 4096).unwrap();
        assert!(head.starts_with("POST /x"));
        assert_eq!(body, "{\"a\":1}");
    }
}
