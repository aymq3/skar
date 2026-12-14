use crate::config::{HudShape, ThemeKind};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::mpsc::Sender;

#[cfg(target_os = "linux")]
pub mod linux;
mod browser;
#[cfg(target_os = "windows")]
pub mod windows;
#[cfg(target_os = "windows")]
pub mod feedback;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaybackStatus {
    Playing,
    Paused,
    #[default]
    Stopped,
}

/// A player's timeline update before Skar projects it forward to the current time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimelineAnchor {
    pub position_secs: f64,
    pub updated_ticks: i64,
}

#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct MediaInfo {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub player_name: String,
    pub status: PlaybackStatus,
    pub position_secs: f64,
    pub timeline_missing: bool,
    pub timeline_anchor: Option<TimelineAnchor>,
    pub duration_secs: f64,
    #[allow(dead_code)]
    pub art_url: Option<String>,
}

impl MediaInfo {
    pub fn has_track(&self) -> bool {
        self.is_meaningful_media()
    }

    /// Filters out browser notification sounds and chat/mail tabs while preserving all
    /// major media & streaming platforms (YouTube, Twitch, Kick, Netflix, Spotify, SoundCloud,
    /// Apple Music, Crunchyroll, Disney+, Prime Video, Vimeo, TikTok, etc.) including live streams.
    pub fn is_meaningful_media(&self) -> bool {
        let title = self.title.trim();
        if title.is_empty() || self.status == PlaybackStatus::Stopped {
            return false;
        }
        let player = self.player_name.to_lowercase();
        let is_browser = [
            "brave",
            "chrome",
            "chromium",
            "firefox",
            "edge",
            "msedge",
            "opera",
            "vivaldi",
            "zen",
            "librewolf",
            "waterfox",
            "arc",
        ]
        .iter()
        .any(|b| player.contains(b));

        if is_browser {
            let combined = format!(
                "{} {} {}",
                title.to_lowercase(),
                self.artist.to_lowercase(),
                self.album.to_lowercase()
            );
            let known_media_site = [
                "youtube",
                "twitch",
                "kick",
                "netflix",
                "spotify",
                "soundcloud",
                "apple music",
                "crunchyroll",
                "disney+",
                "prime video",
                "vimeo",
                "tiktok",
                "bandcamp",
                "tidal",
                "deezer",
                "rumble",
                "bilibili",
                "plex",
                "jellyfin",
                "hulu",
                "max",
                "hbo",
                "peacock",
            ]
            .iter()
            .any(|s| combined.contains(s));

            if known_media_site {
                return true;
            }

            let t_low = title.to_lowercase();
            let noisy_site = [
                "discord",
                "slack",
                "microsoft teams",
                "google meet",
                "whatsapp",
                "telegram",
                "gmail",
                "inbox",
                "calendar",
            ]
            .iter()
            .any(|s| t_low.contains(s));
            if noisy_site {
                return false;
            }
            // Ignore tiny <8s browser UI sound effects / GIFs with no artist metadata
            // (live streams have duration_secs == 0.0 and are always allowed!)
            if self.artist.trim().is_empty() && self.duration_secs > 0.0 && self.duration_secs < 8.0
            {
                return false;
            }
        }
        true
    }

    pub fn track_key(&self) -> String {
        format!("{}::{}", self.artist.trim(), self.title.trim())
    }
}

#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub enum MediaCommand {
    PlayPause,
    Next,
    Previous,
    SeekRelative(f64),
    SeekTo(f64),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationEntry {
    pub id: u64,
    pub app_name: String,
    pub title: String,
    pub body: String,
    pub timestamp: DateTime<Local>,
    pub is_urgent: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct BatteryInfo {
    pub percent: Option<u8>,
    pub charging: bool,
}

#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct GpuTelemetry {
    pub name: String,
    pub usage_pct: Option<f32>,
    pub temp_c: Option<f32>,
    pub vram_used_mb: Option<u32>,
    pub vram_total_mb: Option<u32>,
}

#[derive(Debug, Clone, Copy)]
pub struct MonitorGeometry {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    #[allow(dead_code)]
    pub height: i32,
}

impl Default for MonitorGeometry {
    fn default() -> Self {
        Self {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemAction {
    OpenStartMenu,
    ShowDesktop,
    OpenTaskManager,
    LockScreen,
    OpenSystemSettings,
}

#[derive(Debug, Clone)]
pub enum PlatformEvent {
    GlobalMicMuteTriggered,
    NotificationReceived(NotificationEntry),
    TrayToggleHud,
    TrayToggleShape,
    TrayCycleTheme,
    TrayToggleMicMute,
    TrayOpenSettings,
    TrayQuit,
}

pub fn get_primary_monitor() -> MonitorGeometry {
    #[cfg(target_os = "linux")]
    {
        linux::get_primary_monitor()
    }
    #[cfg(target_os = "windows")]
    {
        windows::get_primary_monitor()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        MonitorGeometry::default()
    }
}

pub fn get_cursor_pos() -> Option<(i32, i32)> {
    #[cfg(target_os = "linux")]
    {
        linux::get_cursor_pos()
    }
    #[cfg(target_os = "windows")]
    {
        windows::get_cursor_pos()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        None
    }
}

pub fn start_platform_services(event_tx: Sender<PlatformEvent>) {
    #[cfg(target_os = "linux")]
    {
        linux::start_platform_services(event_tx);
    }
    #[cfg(target_os = "windows")]
    {
        windows::start_platform_services(event_tx);
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = event_tx;
    }
}

pub fn configure_hud_window(
    title: &str,
    theme: ThemeKind,
    shape: HudShape,
    fullscreen_overlay: bool,
) {
    #[cfg(target_os = "linux")]
    {
        linux::configure_hud_window(title, theme, shape, fullscreen_overlay);
    }
    #[cfg(target_os = "windows")]
    {
        windows::configure_hud_window(title, theme, shape, fullscreen_overlay);
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = (title, theme, shape, fullscreen_overlay);
    }
}

#[allow(dead_code)]
pub fn set_window_bounds_atomic(title: &str, x: i32, y: i32, w: u32, h: u32) {
    #[cfg(target_os = "linux")]
    {
        linux::set_window_bounds_atomic(title, x, y, w, h);
    }
    #[cfg(target_os = "windows")]
    {
        windows::set_window_bounds_atomic(title, x, y, w, h);
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = (title, x, y, w, h);
    }
}

#[allow(dead_code)]
pub fn get_window_outer_pos(title: &str) -> Option<(i32, i32)> {
    #[cfg(target_os = "linux")]
    {
        linux::get_window_outer_pos(title)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = title;
        None
    }
}

#[allow(dead_code)]
pub fn capture_desktop_backdrop(
    exclude_title: &str,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
) -> Option<(u32, u32, Vec<u8>)> {
    #[cfg(target_os = "linux")]
    {
        linux::capture_desktop_backdrop(exclude_title, x, y, w, h)
    }
    #[cfg(target_os = "windows")]
    {
        let _ = exclude_title;
        windows::capture_desktop_backdrop(x, y, w, h)
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = (exclude_title, x, y, w, h);
        None
    }
}

pub fn query_battery_info() -> BatteryInfo {
    #[cfg(target_os = "linux")]
    {
        linux::query_battery_info()
    }
    #[cfg(target_os = "windows")]
    {
        windows::query_battery_info()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        BatteryInfo::default()
    }
}

pub fn query_media_info() -> MediaInfo {
    #[cfg(target_os = "linux")]
    {
        linux::query_media_info()
    }
    #[cfg(target_os = "windows")]
    {
        windows::query_media_info()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        MediaInfo::default()
    }
}

pub fn send_media_command(cmd: MediaCommand) {
    #[cfg(target_os = "linux")]
    {
        linux::send_media_command(cmd);
    }
    #[cfg(target_os = "windows")]
    {
        windows::send_media_command(cmd);
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = cmd;
    }
}

pub fn fetch_media_art_bytes(art_url: Option<&str>) -> Option<Vec<u8>> {
    #[cfg(target_os = "linux")]
    {
        linux::fetch_media_art_bytes(art_url)
    }
    #[cfg(target_os = "windows")]
    {
        windows::fetch_media_art_bytes(art_url)
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = art_url;
        None
    }
}

pub fn toggle_mic_mute() -> Option<bool> {
    #[cfg(target_os = "linux")]
    {
        linux::toggle_mic_mute()
    }
    #[cfg(target_os = "windows")]
    {
        windows::toggle_mic_mute()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        None
    }
}

pub fn get_mic_muted() -> Option<bool> {
    #[cfg(target_os = "linux")]
    {
        linux::get_mic_muted()
    }
    #[cfg(target_os = "windows")]
    {
        windows::get_mic_muted()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        None
    }
}

pub fn adjust_volume(steps: i32) {
    #[cfg(target_os = "linux")]
    {
        linux::adjust_volume(steps);
    }
    #[cfg(target_os = "windows")]
    {
        windows::adjust_volume(steps);
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = steps;
    }
}

pub fn query_gpu_telemetry() -> GpuTelemetry {
    #[cfg(target_os = "linux")]
    {
        linux::query_gpu_telemetry()
    }
    #[cfg(target_os = "windows")]
    {
        windows::query_gpu_telemetry()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        GpuTelemetry::default()
    }
}

pub fn read_clipboard_files() -> Vec<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        linux::read_clipboard_files()
    }
    #[cfg(target_os = "windows")]
    {
        windows::read_clipboard_files()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Vec::new()
    }
}

pub fn launch_app(command: &str, args: &[String]) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        linux::launch_app(command, args)
    }
    #[cfg(target_os = "windows")]
    {
        windows::launch_app(command, args)
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = (command, args);
        Err("Unsupported platform".into())
    }
}

pub fn open_path_or_url(target: &str) {
    #[cfg(target_os = "linux")]
    {
        linux::open_path_or_url(target);
    }
    #[cfg(target_os = "windows")]
    {
        windows::open_path_or_url(target);
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = target;
    }
}

pub fn perform_system_action(action: SystemAction) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        linux::perform_system_action(action)
    }
    #[cfg(target_os = "windows")]
    {
        windows::perform_system_action(action)
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = action;
        Err("Unsupported platform".into())
    }
}

pub fn set_autostart(enabled: bool) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        linux::set_autostart(enabled)
    }
    #[cfg(target_os = "windows")]
    {
        windows::set_autostart(enabled)
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = enabled;
        Err("Unsupported platform".into())
    }
}

pub fn install_app_menu_shortcut() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    {
        linux::install_app_menu_shortcut()
    }
    #[cfg(target_os = "windows")]
    {
        windows::install_app_menu_shortcut()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Err("Unsupported platform".into())
    }
}
