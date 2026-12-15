use crate::config::{HudShape, ThemeKind};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::mpsc::Sender;

#[cfg(target_os = "linux")]
pub mod controls_linux;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "linux")]
pub mod mpris_linux;
#[cfg(target_os = "linux")]
pub mod notify_linux;
#[cfg(target_os = "linux")]
pub mod system_osd_linux;
#[cfg(target_os = "windows")]
pub mod system_osd_windows;
mod browser;
#[cfg(target_os = "windows")]
pub mod windows;
#[cfg(windows)]
mod controls_windows;
#[cfg(windows)]
pub(crate) mod telemetry_windows;
#[cfg(target_os = "windows")]
pub mod feedback;
#[cfg(target_os = "linux")]
#[path = "feedback_linux.rs"]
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
    #[allow(dead_code)]
    pub desktop_entry: Option<String>,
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
                "max.com",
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

static EVENTS: std::sync::OnceLock<Sender<PlatformEvent>> = std::sync::OnceLock::new();

/// The global mic shortcut. It's handled off the UI thread, so it works while the HUD sleeps.
#[cfg(any(windows, target_os = "linux"))]
pub(crate) fn mic_shortcut_pressed() {
    if let Some(tx) = EVENTS.get() {
        let _ = tx.send(PlatformEvent::GlobalMicMuteTriggered);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NotificationEntry {
    pub id: u64,
    pub app_name: String,
    pub title: String,
    pub body: String,
    pub timestamp: DateTime<Local>,
    pub is_urgent: bool,
    pub desktop_entry: Option<String>,
    #[serde(skip)]
    pub icon_rgba: Option<(u32, u32, Vec<u8>)>,
    pub app_icon: String,
    pub replaces_key: Option<String>,
    /// The desktop's own volume/brightness pop-up, not a real message.
    #[serde(skip)]
    pub is_level_popup: bool,
}

impl Default for NotificationEntry {
    fn default() -> Self {
        Self {
            id: 0,
            app_name: String::new(),
            title: String::new(),
            body: String::new(),
            timestamp: Local::now(),
            is_urgent: false,
            desktop_entry: None,
            icon_rgba: None,
            app_icon: String::new(),
            replaces_key: None,
            is_level_popup: false,
        }
    }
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorGeometry {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonitorInfo {
    pub name: String,
    pub geometry: MonitorGeometry,
    pub primary: bool,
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
    ShowDesktop,
    OpenTaskManager,
    OpenSystemSettings,
}

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum PlatformEvent {
    GlobalMicMuteTriggered,
    NotificationReceived(NotificationEntry),
    TrayToggleHud,
    TrayToggleShape,
    TrayCycleTheme,
    TrayToggleMicMute,
    TrayCaptureScreen,
    TrayOpenSettings,
    TrayQuit,
}

pub fn list_monitors() -> Vec<MonitorInfo> {
    #[cfg(target_os = "linux")]
    {
        linux::list_monitors()
    }
    #[cfg(target_os = "windows")]
    {
        windows::list_monitors()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        vec![MonitorInfo {
            name: "Default".to_owned(),
            geometry: MonitorGeometry::default(),
            primary: true,
        }]
    }
}

pub fn pick_monitor(
    mode: &crate::config::DisplayMode,
    monitors: &[MonitorInfo],
    cursor: Option<(i32, i32)>,
) -> MonitorGeometry {
    use crate::config::DisplayMode;

    let primary_or_first = || {
        monitors
            .iter()
            .find(|m| m.primary)
            .or_else(|| monitors.first())
            .map(|m| m.geometry)
            .unwrap_or_default()
    };

    match mode {
        DisplayMode::Primary => primary_or_first(),
        DisplayMode::Named(name) => monitors
            .iter()
            .find(|m| m.name == *name)
            .map(|m| m.geometry)
            .unwrap_or_else(primary_or_first),
        DisplayMode::FollowCursor | DisplayMode::All => cursor
            .and_then(|(cx, cy)| {
                monitors.iter().find(|m| {
                    let g = m.geometry;
                    cx >= g.x && cx < g.x + g.width && cy >= g.y && cy < g.y + g.height
                })
            })
            .map(|m| m.geometry)
            .unwrap_or_else(primary_or_first),
    }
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
    let _ = EVENTS.set(event_tx.clone());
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

/// The part of `monitor` that panels and the taskbar leave free.
pub fn work_area(monitor: MonitorGeometry) -> MonitorGeometry {
    #[cfg(target_os = "linux")]
    {
        linux::work_area(monitor)
    }
    #[cfg(target_os = "windows")]
    {
        windows::work_area(monitor)
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        monitor
    }
}

/// Clip to the actual panel even if the compositor ignores viewport alpha.
pub fn set_palette_clip(title: &str, rect: [i32; 4], radius: i32) -> bool {
    #[cfg(windows)]
    { windows::set_palette_clip(title, rect, radius) }
    #[cfg(target_os = "linux")]
    { linux::set_palette_clip(title, rect, radius) }
    #[cfg(not(any(windows, target_os = "linux")))]
    { let _ = (title, rect, radius); true }
}

/// Shows only `clip` of a window, and lets clicks outside `input` through where the
/// platform can tell the two apart. Both are `[left, top, right, bottom]` in pixels.
pub fn set_window_clip(title: &str, clip: [i32; 4], input: [i32; 4]) -> bool {
    #[cfg(target_os = "linux")]
    {
        linux::set_window_clip(title, clip, input)
    }
    #[cfg(target_os = "windows")]
    {
        let _ = input;
        windows::set_window_clip(title, clip)
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = (title, clip, input);
        true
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
    #[cfg(target_os = "windows")]
    {
        windows::get_window_client_origin(title)
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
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

// Keep controls, album art and lyric polling on the same playing session.
static LYRIC_TRACK: std::sync::Mutex<Option<(String, String)>> = std::sync::Mutex::new(None);

pub fn follow_lyrics(info: &MediaInfo, enabled: bool) {
    if let Ok(mut track) = LYRIC_TRACK.lock() {
        *track = (enabled && info.status == PlaybackStatus::Playing && info.has_track())
            .then(|| (info.player_name.clone(), info.track_key()));
    }
}

struct MediaChoice<T> {
    preferred: Option<(String, String)>,
    best: Option<(T, MediaInfo)>,
}

impl<T> MediaChoice<T> {
    fn new() -> Self {
        Self {
            preferred: LYRIC_TRACK.lock().ok().and_then(|track| track.clone()),
            best: None,
        }
    }

    /// Stop enumerating only when another player cannot outrank this one.
    fn consider(&mut self, session: T, info: MediaInfo) -> bool {
        if is_media_player_filtered(&info.player_name) || !info.is_meaningful_media() {
            return false;
        }
        let playing = info.status == PlaybackStatus::Playing;
        let definitive = playing && self.preferred.as_ref().is_none_or(|(player, key)| {
            *player == info.player_name && *key == info.track_key()
        });
        if definitive || self.best.as_ref().is_none_or(|(_, prior)| {
            playing && prior.status != PlaybackStatus::Playing
        }) {
            self.best = Some((session, info));
        }
        definitive
    }
}

static MEDIA_PLAYER_FILTER: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Updates the list of player names (case-insensitive) hidden from media queries.
pub fn set_media_filter(filter: Vec<String>) {
    if let Ok(mut guard) = MEDIA_PLAYER_FILTER.lock() {
        *guard = filter;
    }
}

/// Returns `true` if `player_name` matches any entry in the active media filter.
pub fn is_media_player_filtered(player_name: &str) -> bool {
    let needle = player_name.trim();
    if needle.is_empty() {
        return false;
    }
    MEDIA_PLAYER_FILTER
        .lock()
        .map(|list| list.iter().any(|f| f.trim().eq_ignore_ascii_case(needle)))
        .unwrap_or(false)
}

pub fn wait_for_media_change(timeout: std::time::Duration) {
    #[cfg(target_os = "linux")]
    {
        linux::wait_for_media_change(timeout);
    }
    #[cfg(not(target_os = "linux"))]
    {
        windows::wait_for_media_change(timeout);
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

/// Current speaker volume and mute state, after optionally setting the level or toggling mute.
pub fn speaker_volume(set: Option<u8>, toggle: bool) -> Option<(u8, bool)> {
    #[cfg(target_os = "linux")]
    {
        linux::speaker_volume(set, toggle)
    }
    #[cfg(target_os = "windows")]
    {
        windows::speaker_volume(set, toggle)
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = (set, toggle);
        None
    }
}

#[allow(dead_code)]
pub fn watch_volume_events(on_event: impl FnMut()) {
    #[cfg(target_os = "linux")]
    {
        controls_linux::watch_volume_events(on_event);
    }
    #[cfg(windows)]
    {
        controls_windows::watch_volume_events(on_event);
    }
}

#[allow(dead_code)]
pub fn list_audio_outputs() -> Vec<crate::state::AudioOutput> {
    #[cfg(target_os = "linux")]
    {
        controls_linux::list_audio_outputs()
    }
    #[cfg(windows)]
    {
        controls_windows::list_audio_outputs()
    }
}

#[allow(dead_code)]
pub fn set_default_audio_output(id: &str) -> bool {
    #[cfg(target_os = "linux")]
    {
        controls_linux::set_default_audio_output(id)
    }
    #[cfg(windows)]
    {
        controls_windows::set_default_audio_output(id)
    }
}

#[allow(dead_code)]
pub fn read_brightness() -> Option<u8> {
    #[cfg(target_os = "linux")]
    {
        controls_linux::read_brightness()
    }
    #[cfg(not(target_os = "linux"))]
    {
        windows::read_brightness()
    }
}

#[allow(dead_code)]
pub fn set_brightness(pct: u8) -> bool {
    #[cfg(target_os = "linux")]
    {
        controls_linux::set_brightness(pct)
    }
    #[cfg(not(target_os = "linux"))]
    {
        windows::set_brightness(pct)
    }
}

/// Whether this desktop lets Skar hide its own volume/brightness pop-up.
pub fn can_hide_system_osd() -> bool {
    #[cfg(target_os = "linux")]
    {
        system_osd_linux::supported()
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

#[allow(dead_code)]
pub fn read_wifi() -> (bool, Option<String>) {
    #[cfg(target_os = "linux")]
    {
        controls_linux::read_wifi()
    }
    #[cfg(windows)]
    {
        controls_windows::read_wifi()
    }
}

#[allow(dead_code)]
pub fn set_wifi(enabled: bool) -> bool {
    #[cfg(target_os = "linux")]
    {
        controls_linux::set_wifi(enabled)
    }
    #[cfg(windows)]
    {
        controls_windows::set_wifi(enabled)
    }
}

#[allow(dead_code)]
pub fn read_bluetooth() -> (bool, Vec<crate::state::BluetoothDevice>) {
    #[cfg(target_os = "linux")]
    {
        controls_linux::read_bluetooth()
    }
    #[cfg(windows)]
    {
        controls_windows::read_bluetooth()
    }
}

#[allow(dead_code)]
pub fn set_bluetooth(powered: bool) -> bool {
    #[cfg(target_os = "linux")]
    {
        controls_linux::set_bluetooth(powered)
    }
    #[cfg(windows)]
    {
        controls_windows::set_bluetooth(powered)
    }
}

#[allow(dead_code)]
pub fn turn_screen_off() -> bool {
    #[cfg(target_os = "linux")]
    {
        controls_linux::turn_screen_off()
    }
    #[cfg(windows)]
    {
        controls_windows::turn_screen_off()
    }
}

#[allow(dead_code)]
pub fn read_dark_mode() -> Option<bool> {
    #[cfg(target_os = "linux")]
    {
        controls_linux::read_dark_mode()
    }
    #[cfg(windows)]
    {
        controls_windows::read_dark_mode()
    }
}

#[allow(dead_code)]
pub fn set_dark_mode(dark: bool) -> bool {
    #[cfg(target_os = "linux")]
    {
        controls_linux::set_dark_mode(dark)
    }
    #[cfg(windows)]
    {
        controls_windows::set_dark_mode(dark)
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

/// Returns `true` when running inside a Wayland session (detected once per process).
pub fn is_wayland_session() -> bool {
    #[cfg(target_os = "linux")]
    {
        static IS_WAYLAND: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *IS_WAYLAND.get_or_init(|| {
            let session_type = std::env::var("XDG_SESSION_TYPE").ok();
            let wayland_display = std::env::var("WAYLAND_DISPLAY").ok();
            detect_wayland_session(session_type.as_deref(), wayland_display.as_deref())
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

#[cfg(any(target_os = "linux", test))]
fn detect_wayland_session(session_type: Option<&str>, wayland_display: Option<&str>) -> bool {
    if let Some(session) = session_type.map(str::trim).filter(|s| !s.is_empty()) {
        return session.eq_ignore_ascii_case("wayland");
    }
    wayland_display.is_some_and(|d| !d.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::DisplayMode;

    #[test]
    fn lyrics_follow_the_playing_song_across_interruptions() {
        use PlaybackStatus::{Paused, Playing};
        let media = |title: &str, status| MediaInfo {
            title: title.into(),
            player_name: "Browser".into(),
            status,
            ..Default::default()
        };
        let song = media("Song", Playing);
        for (video, music, expected) in [
            (Playing, Playing, "Song"),
            (Paused, Playing, "Song"),
            (Playing, Paused, "Video"),
            (Paused, Paused, "Video"),
        ] {
            let mut choice = MediaChoice {
                preferred: Some((song.player_name.clone(), song.track_key())),
                best: None,
            };
            assert!(!choice.consider(1, media("Video", video)));
            choice.consider(2, media("Song", music));
            assert_eq!(choice.best.unwrap().1.title, expected);
        }
    }

    fn sample_monitors() -> Vec<MonitorInfo> {
        vec![
            MonitorInfo {
                name: "DP-1".to_owned(),
                geometry: MonitorGeometry {
                    x: -1920,
                    y: 0,
                    width: 1920,
                    height: 1080,
                },
                primary: false,
            },
            MonitorInfo {
                name: "eDP-1".to_owned(),
                geometry: MonitorGeometry {
                    x: 0,
                    y: 0,
                    width: 2560,
                    height: 1440,
                },
                primary: true,
            },
            MonitorInfo {
                name: "HDMI-1".to_owned(),
                geometry: MonitorGeometry {
                    x: 2560,
                    y: 180,
                    width: 1920,
                    height: 1080,
                },
                primary: false,
            },
        ]
    }

    #[test]
    fn pick_monitor_primary_and_fallback() {
        let monitors = sample_monitors();
        assert_eq!(
            pick_monitor(&DisplayMode::Primary, &monitors, None),
            monitors[1].geometry
        );

        let no_primary: Vec<MonitorInfo> = monitors
            .iter()
            .map(|m| MonitorInfo {
                primary: false,
                ..m.clone()
            })
            .collect();
        assert_eq!(
            pick_monitor(&DisplayMode::Primary, &no_primary, None),
            no_primary[0].geometry
        );
        assert_eq!(
            pick_monitor(&DisplayMode::Primary, &[], None),
            MonitorGeometry::default()
        );
    }

    #[test]
    fn pick_monitor_named_connected_and_disconnected() {
        let monitors = sample_monitors();
        assert_eq!(
            pick_monitor(&DisplayMode::Named("HDMI-1".to_owned()), &monitors, None),
            monitors[2].geometry
        );
        assert_eq!(
            pick_monitor(&DisplayMode::Named("DP-9".to_owned()), &monitors, None),
            monitors[1].geometry
        );
    }

    #[test]
    fn pick_monitor_follow_cursor() {
        let monitors = sample_monitors();
        assert_eq!(
            pick_monitor(&DisplayMode::FollowCursor, &monitors, Some((-500, 400))),
            monitors[0].geometry
        );
        assert_eq!(
            pick_monitor(&DisplayMode::FollowCursor, &monitors, Some((0, 0))),
            monitors[1].geometry
        );
        assert_eq!(
            pick_monitor(&DisplayMode::FollowCursor, &monitors, Some((2560, 500))),
            monitors[2].geometry
        );
        assert_eq!(
            pick_monitor(&DisplayMode::FollowCursor, &monitors, Some((9000, 9000))),
            monitors[1].geometry
        );
        assert_eq!(
            pick_monitor(&DisplayMode::FollowCursor, &monitors, None),
            monitors[1].geometry
        );
    }

    #[test]
    fn wayland_session_detection_prefers_xdg_session_type() {
        assert!(detect_wayland_session(Some("wayland"), None));
        assert!(detect_wayland_session(Some("Wayland"), Some("wayland-0")));
        assert!(!detect_wayland_session(Some("x11"), Some("wayland-0")));
        assert!(!detect_wayland_session(Some("x11"), None));
        assert!(detect_wayland_session(None, Some("wayland-0")));
        assert!(detect_wayland_session(Some(""), Some("wayland-0")));
        assert!(!detect_wayland_session(None, None));
        assert!(!detect_wayland_session(None, Some("")));
    }
}
