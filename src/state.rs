use crate::config::AppConfig;
use crate::platform::{BatteryInfo, GpuTelemetry, MediaInfo, NotificationEntry};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HudTab {
    Media,
    Shelf,
    Clipboard,
    Perf,
    Focus,
    Launcher,
    Downloads,
    Agents,
    Notifications,
    Settings,
}

impl HudTab {
    #[allow(dead_code)]
    pub const ALL: [HudTab; 10] = [
        HudTab::Media,
        HudTab::Shelf,
        HudTab::Clipboard,
        HudTab::Perf,
        HudTab::Focus,
        HudTab::Launcher,
        HudTab::Downloads,
        HudTab::Agents,
        HudTab::Notifications,
        HudTab::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            HudTab::Media => "Media",
            HudTab::Shelf => "Shelf",
            HudTab::Clipboard => "Clips",
            HudTab::Perf => "Perf",
            HudTab::Focus => "Focus",
            HudTab::Launcher => "Apps",
            HudTab::Downloads => "Downloads",
            HudTab::Agents => "Agents",
            HudTab::Notifications => "Alerts",
            HudTab::Settings => "Style",
        }
    }
}

#[derive(Debug, Clone)]
pub struct LyricLine {
    pub time_secs: f64,
    pub text: String,
}

#[derive(Debug, Clone, Default)]
pub struct LyricsState {
    pub track_key: String,
    pub loading: bool,
    pub synced_lines: Vec<LyricLine>,
    pub plain_lyrics: Option<String>,
    pub status_msg: String,
}

impl LyricsState {
    pub fn active_line_index(&self, pos_secs: f64) -> Option<usize> {
        if self.synced_lines.is_empty() {
            return None;
        }
        let mut idx = None;
        for (i, line) in self.synced_lines.iter().enumerate() {
            if line.time_secs <= pos_secs + 0.15 {
                idx = Some(i);
            } else {
                break;
            }
        }
        idx
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ShelfFile {
    pub id: String,
    pub path: PathBuf,
    pub name: String,
    pub size_bytes: u64,
    pub from_phone: bool,
    pub added_at: DateTime<Local>,
}

#[derive(Debug, Clone, Default)]
pub struct WifiShareState {
    pub running: bool,
    pub url: String,
    pub lan_ip: String,
    pub port: u16,
    pub qr_width: usize,
    pub qr_modules: Vec<bool>,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClipboardKind {
    Text,
    Link,
    Image,
    Files,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipboardItem {
    pub id: String,
    pub kind: ClipboardKind,
    pub preview: String,
    pub text: Option<String>,
    pub files: Vec<PathBuf>,
    pub image_path: Option<PathBuf>,
    pub image_dims: Option<(u32, u32)>,
    pub pinned: bool,
    pub created_at: DateTime<Local>,
    pub fingerprint: String,
}

#[derive(Debug, Clone, Default)]
pub struct MicCallState {
    pub mic_muted: bool,
    pub mic_available: bool,
    pub call_active: bool,
    pub call_started_at: Option<Instant>,
    pub call_accumulated_secs: u64,
}

impl MicCallState {
    pub fn elapsed_secs(&self) -> u64 {
        let live = if self.call_active {
            self.call_started_at.map(|t| t.elapsed().as_secs()).unwrap_or(0)
        } else {
            0
        };
        self.call_accumulated_secs + live
    }

    pub fn format_timer(&self) -> String {
        let total = self.elapsed_secs();
        let h = total / 3600;
        let m = (total % 3600) / 60;
        let s = total % 60;
        if h > 0 {
            format!("{:02}:{:02}:{:02}", h, m, s)
        } else {
            format!("{:02}:{:02}", m, s)
        }
    }
}

#[derive(Debug, Clone)]
pub struct PerfState {
    pub cpu_name: String,
    pub cpu_pct: f32,
    pub cpu_temp_c: Option<f32>,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub gpu: GpuTelemetry,
    pub fps: f32,
    pub cpu_history: VecDeque<f32>,
    pub gpu_history: VecDeque<f32>,
    pub fps_history: VecDeque<f32>,
}

impl Default for PerfState {
    fn default() -> Self {
        Self {
            cpu_name: String::new(),
            cpu_pct: 0.0,
            cpu_temp_c: None,
            ram_used_gb: 0.0,
            ram_total_gb: 0.0,
            gpu: GpuTelemetry::default(),
            fps: 60.0,
            cpu_history: VecDeque::with_capacity(48),
            gpu_history: VecDeque::with_capacity(48),
            fps_history: VecDeque::with_capacity(48),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct WeatherState {
    pub city: String,
    pub temp_c: Option<f32>,
    pub feels_like_c: Option<f32>,
    pub humidity_pct: Option<u8>,
    pub wind_kph: Option<f32>,
    pub condition: String,
    pub badge_icon: String,
    pub loading: bool,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusPhase {
    Work,
    ShortBreak,
    LongBreak,
}

impl FocusPhase {
    pub fn label(self) -> &'static str {
        match self {
            FocusPhase::Work => "Focus",
            FocusPhase::ShortBreak => "Short Break",
            FocusPhase::LongBreak => "Long Break",
        }
    }
}

#[derive(Debug, Clone)]
pub struct FocusState {
    pub phase: FocusPhase,
    pub running: bool,
    pub total_secs: u32,
    pub remaining_secs: u32,
    pub completed_sessions: u32,
}

impl FocusState {
    pub fn new(work_mins: u32) -> Self {
        let secs = work_mins.max(1) * 60;
        Self {
            phase: FocusPhase::Work,
            running: false,
            total_secs: secs,
            remaining_secs: secs,
            completed_sessions: 0,
        }
    }

    pub fn progress(&self) -> f32 {
        if self.total_secs == 0 {
            return 0.0;
        }
        1.0 - (self.remaining_secs as f32 / self.total_secs as f32)
    }

    pub fn format_remaining(&self) -> String {
        let m = self.remaining_secs / 60;
        let s = self.remaining_secs % 60;
        format!("{:02}:{:02}", m, s)
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ToastBanner {
    pub title: String,
    pub body: String,
    pub tag: String,
    pub is_reminder: bool,
    pub created_at: Instant,
    pub duration_secs: f32,
}

#[derive(Debug, Clone, Default)]
pub struct AlbumArtState {
    pub track_key: String,
    pub rgba: Option<(u32, u32, Vec<u8>)>,
    pub backdrop_src_rgba: Option<(u32, u32, Vec<u8>)>,
    pub blurred_rgba: Option<(u32, u32, Vec<u8>)>,
    pub blur_pct_applied: f32,
    pub primary_rgb: Option<[u8; 3]>,
    pub secondary_rgb: Option<[u8; 3]>,
    pub revision: u64,
}

pub struct SharedState {
    pub config: AppConfig,
    pub media: MediaInfo,
    pub album_art: AlbumArtState,
    pub lyrics: LyricsState,
    pub shelf_files: Vec<ShelfFile>,
    pub downloads: Vec<crate::services::downloads::DownloadItem>,
    pub agents: Vec<crate::services::agents::AgentEntry>,
    pub wifi_share: WifiShareState,
    pub clipboard: Vec<ClipboardItem>,
    pub mic_call: MicCallState,
    pub perf: PerfState,
    pub weather: WeatherState,
    pub battery: BatteryInfo,
    pub focus: FocusState,
    pub notifications: Vec<NotificationEntry>,
    pub unread_notifications: usize,
    pub active_toast: Option<ToastBanner>,
    pub snoozed_reminders: Vec<(Instant, String)>,
    pub status_message: Option<(String, Instant)>,
    pub next_notif_id: u64,
    pub hud_visible: bool,
    pub quit_requested: bool,
    pub settings_open_requested: bool,
    pub style_dirty: bool,
}

impl SharedState {
    pub fn new(config: AppConfig) -> Self {
        let work_mins = config.focus_work_mins;
        Self {
            config,
            media: MediaInfo::default(),
            album_art: AlbumArtState::default(),
            lyrics: LyricsState::default(),
            shelf_files: Vec::new(),
            downloads: Vec::new(),
            agents: Vec::new(),
            wifi_share: WifiShareState::default(),
            clipboard: Vec::new(),
            mic_call: MicCallState::default(),
            perf: PerfState::default(),
            weather: WeatherState {
                condition: "Fetching...".into(),
                badge_icon: "~".into(),
                loading: true,
                ..Default::default()
            },
            battery: BatteryInfo::default(),
            focus: FocusState::new(work_mins),
            notifications: Vec::new(),
            unread_notifications: 0,
            active_toast: None,
            snoozed_reminders: Vec::new(),
            status_message: None,
            next_notif_id: 1,
            hud_visible: true,
            quit_requested: false,
            settings_open_requested: false,
            style_dirty: false,
        }
    }

    pub fn push_notification(&mut self, app: impl Into<String>, title: impl Into<String>, body: impl Into<String>, is_urgent: bool, is_reminder: bool) {
        let app_s = app.into();
        let title_s = title.into();
        let body_s = body.into();
        let id = self.next_notif_id;
        self.next_notif_id += 1;

        self.notifications.insert(
            0,
            NotificationEntry {
                id,
                app_name: app_s.clone(),
                title: title_s.clone(),
                body: body_s.clone(),
                timestamp: Local::now(),
                is_urgent,
            },
        );
        if self.notifications.len() > 60 {
            self.notifications.truncate(60);
        }
        if self.config.enabled_tabs.notifications {
            self.unread_notifications += 1;
        }

        if (self.config.enabled_tabs.notifications || is_reminder)
            && (!self.config.dnd_enabled || is_urgent || is_reminder)
        {
            self.active_toast = Some(ToastBanner {
                title: title_s,
                body: body_s,
                tag: app_s,
                is_reminder,
                created_at: Instant::now(),
                duration_secs: if is_reminder { 10.0 } else { 5.5 },
            });
        }
    }

    pub fn set_status(&mut self, msg: impl Into<String>) {
        self.status_message = Some((msg.into(), Instant::now()));
    }
}

pub type AppStateHandle = Arc<Mutex<SharedState>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lyrics_active_line_lookup() {
        let state = LyricsState {
            synced_lines: vec![
                LyricLine { time_secs: 5.0, text: "A".into() },
                LyricLine { time_secs: 10.0, text: "B".into() },
                LyricLine { time_secs: 20.0, text: "C".into() },
            ],
            ..Default::default()
        };
        assert_eq!(state.active_line_index(1.0), None);
        assert_eq!(state.active_line_index(5.0), Some(0));
        assert_eq!(state.active_line_index(12.3), Some(1));
        assert_eq!(state.active_line_index(25.0), Some(2));
    }

    #[test]
    fn focus_timer_formatting_and_progress() {
        let mut f = FocusState::new(25);
        assert_eq!(f.format_remaining(), "25:00");
        assert!((f.progress() - 0.0).abs() < 0.001);
        f.remaining_secs = 750;
        assert_eq!(f.format_remaining(), "12:30");
        assert!((f.progress() - 0.5).abs() < 0.001);
    }

    #[test]
    fn dnd_suppresses_normal_toast_but_allows_ingame_reminder() {
        let cfg = AppConfig {
            dnd_enabled: true,
            ..Default::default()
        };
        let mut st = SharedState::new(cfg);
        st.push_notification("Chat", "Hello", "Normal", false, false);
        assert!(st.active_toast.is_none());
        assert_eq!(st.notifications.len(), 1);

        st.push_notification("In-Game Reminder", "Hydrate", "Every 30m", false, true);
        assert!(st.active_toast.is_some());
        assert!(st.active_toast.as_ref().unwrap().is_reminder);
    }

    #[test]
    fn call_timer_formats_minutes_and_hours() {
        let mut mc = MicCallState {
            call_accumulated_secs: 125,
            ..Default::default()
        };
        assert_eq!(mc.format_timer(), "02:05");
        mc.call_accumulated_secs = 3661;
        assert_eq!(mc.format_timer(), "01:01:01");
    }

    #[test]
    fn config_roundtrip_and_all_themes_valid() {
        use crate::config::{HudShape, PastelPalette, ThemeKind};
        use crate::theme::ThemePalette;

        let cfg = AppConfig::default();
        let json = serde_json::to_string(&cfg).unwrap();
        let decoded: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.theme, cfg.theme);
        assert_eq!(decoded.shape, cfg.shape);
        assert_eq!(decoded.launchers.len(), cfg.launchers.len());
        assert_eq!(decoded.reminders.len(), cfg.reminders.len());

        let custom = crate::config::CustomThemeColors::default();
        for t in ThemeKind::ALL {
            for p in PastelPalette::ALL {
                let pal = ThemePalette::from_config(t, p, &custom);
                assert_eq!(pal.is_light, t == ThemeKind::Pastel);
            }
        }
        let notch_cr = ThemePalette::corner_radius_eased(HudShape::Notch, 0.0);
        assert_eq!(notch_cr.nw, 0);
        assert_eq!(notch_cr.ne, 0);
        assert!(notch_cr.sw > 0 && notch_cr.se > 0);
        let island_cr = ThemePalette::corner_radius_eased(HudShape::FloatingIsland, 1.0);
        assert!(island_cr.nw > 0 && island_cr.ne > 0 && island_cr.sw > 0 && island_cr.se > 0);
    }

    #[test]
    fn filters_out_discord_and_short_browser_clips() {
        use crate::platform::{MediaInfo, PlaybackStatus};

        let discord = MediaInfo {
            title: "(1) Discord | #general".into(),
            artist: String::new(),
            player_name: "brave".into(),
            status: PlaybackStatus::Playing,
            duration_secs: 11.0,
            ..Default::default()
        };
        assert!(!discord.has_track());

        let song = MediaInfo {
            title: "In My Feelings".into(),
            artist: "Drake".into(),
            player_name: "brave".into(),
            status: PlaybackStatus::Playing,
            duration_secs: 218.0,
            ..Default::default()
        };
        assert!(song.has_track());

        let twitch_live = MediaInfo {
            title: "shroud - Twitch".into(),
            artist: String::new(),
            player_name: "chrome".into(),
            status: PlaybackStatus::Playing,
            duration_secs: 0.0,
            ..Default::default()
        };
        assert!(twitch_live.has_track());

        let kick_live = MediaInfo {
            title: "xQc | Kick".into(),
            artist: String::new(),
            player_name: "msedge".into(),
            status: PlaybackStatus::Playing,
            duration_secs: 0.0,
            ..Default::default()
        };
        assert!(kick_live.has_track());
    }
}
