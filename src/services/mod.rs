pub mod agents;
pub mod art;
mod browser_playback;
pub mod clipboard;
pub mod downloads;
pub mod focus;
pub mod lyrics;
pub mod perf;
pub mod song_identification;
pub mod weather;
pub mod wifi_share;

use crate::config::{HudShape, ThemeKind};
use crate::platform::{self, PlatformEvent};
use crate::state::AppStateHandle;
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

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

pub fn start_all(state: AppStateHandle) {
    let (tx, rx) = mpsc::channel::<PlatformEvent>();
    platform::start_platform_services(tx);

    // Platform event handler (hotkey Ctrl+Alt+M, desktop notifications, system tray)
    let ev_state = state.clone();
    thread::Builder::new()
        .name("platform-events".into())
        .spawn(move || {
            while let Ok(ev) = rx.recv() {
                match ev {
                    PlatformEvent::GlobalMicMuteTriggered | PlatformEvent::TrayToggleMicMute => {
                        let new_muted = platform::toggle_mic_mute();
                        if let Ok(mut st) = ev_state.lock() {
                            let muted = match new_muted {
                                Some(m) => {
                                    st.mic_call.mic_available = true;
                                    m
                                }
                                None => !st.mic_call.mic_muted,
                            };
                            st.mic_call.mic_muted = muted;
                            st.push_notification(
                                "Microphone",
                                if muted { "Mic Muted" } else { "Mic Live" },
                                "Global shortcut Ctrl+Alt+M",
                                false,
                                false,
                            );
                        }
                    }
                    PlatformEvent::NotificationReceived(entry) => {
                        if let Ok(mut st) = ev_state.lock() {
                            agents::notify_from_os_notification(
                                &mut st,
                                &entry.app_name,
                                &entry.title,
                                &entry.body,
                            );
                            st.push_notification(
                                entry.app_name,
                                entry.title,
                                entry.body,
                                entry.is_urgent,
                                false,
                            );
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
            let mut tick = 0u64;
            loop {
                let mut info = platform::query_media_info();
                browser_playback::apply_if_fresh(&mut info);
                let sampled_at = std::time::Instant::now();
                let raw_pos = info.position_secs;

                let mic_opt = if tick.is_multiple_of(4) {
                    platform::get_mic_muted()
                } else {
                    None
                };
                let battery_opt = if tick.is_multiple_of(20) {
                    Some(platform::query_battery_info())
                } else {
                    None
                };
                tick = tick.wrapping_add(1);

                // Commit st.media FIRST so fast local album-art/lyrics threads never race st.media.track_key()!
                let mut art_missing = false;
                let mut want_lyrics = true;
                if let Ok(mut st) = media_state.lock() {
                    if st.apply_media_sample(info.clone(), sampled_at, last_raw_pos) {
                        last_raw_pos = raw_pos;
                    } else {
                        info = st.media.clone();
                    }
                    if let Some(m) = mic_opt {
                        st.mic_call.mic_muted = m;
                        st.mic_call.mic_available = true;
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
                    want_lyrics = st.config.show_lyrics;
                }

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
                    );
                } else if !info.has_track() {
                    last_art_url = None;
                    art_retry_count = 0;
                    art_retry_ticks = 0;
                }

                thread::sleep(Duration::from_millis(1000));
            }
        })
        .ok();

    clipboard::spawn_clipboard_watcher(state.clone());
    downloads::spawn_downloads_service(state.clone());
    agents::spawn_agents_service(state.clone());
    perf::spawn_perf_service(state.clone());
    weather::spawn_weather_service(state.clone());
    focus::spawn_focus_service(state);
}
