use crate::config::AppConfig;
use crate::platform::{BatteryInfo, GpuTelemetry, MediaInfo, NotificationEntry, PlaybackStatus};
use crate::i18n::t;
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HudTab {
    Media,
    Controls,
    Shelf,
    Clipboard,
    Widgets,
    Downloads,
    Recording,
    Agents,
    Notifications,
    Settings,
}

impl HudTab {
    pub const ALL: [HudTab; 10] = [
        HudTab::Media,
        HudTab::Controls,
        HudTab::Shelf,
        HudTab::Clipboard,
        HudTab::Widgets,
        HudTab::Downloads,
        HudTab::Recording,
        HudTab::Agents,
        HudTab::Notifications,
        HudTab::Settings,
    ];

    pub fn label(self) -> std::borrow::Cow<'static, str> {
        match self {
            HudTab::Media => t!("hud.tabs.media"),
            HudTab::Controls => t!("hud.tabs.controls"),
            HudTab::Shelf => t!("hud.tabs.shelf"),
            HudTab::Clipboard => t!("hud.tabs.clipboard"),
            HudTab::Widgets => t!("hud.tabs.widgets"),
            HudTab::Downloads => t!("hud.tabs.downloads"),
            HudTab::Recording => t!("hud.tabs.recording"),
            HudTab::Agents => t!("hud.tabs.agents"),
            HudTab::Notifications => t!("hud.tabs.notifications"),
            HudTab::Settings => t!("hud.tabs.settings"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct LyricLine {
    pub time_secs: f64,
    pub text: String,
    /// When each word of `text` starts. Empty unless the lyrics have word-by-word timing.
    pub word_times: Vec<f64>,
    /// When the last word ends, if the lyrics say so.
    pub end_secs: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct LyricsState {
    pub track_key: String,
    pub duration_secs: Option<f64>,
    pub loading: bool,
    pub synced_lines: Vec<LyricLine>,
    pub plain_lyrics: Option<String>,
    pub status_msg: String,
}

impl LyricsState {
    /// Lines change this much early, so they can be read as they are sung.
    pub const LEAD_SECS: f64 = 0.15;

    pub fn active_line_index(&self, pos_secs: f64) -> Option<usize> {
        if self.synced_lines.is_empty() {
            return None;
        }
        let mut idx = None;
        for (i, line) in self.synced_lines.iter().enumerate() {
            if line.time_secs <= pos_secs + Self::LEAD_SECS {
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
    /// Why sharing failed or may not work; shown in the shelf until the next start.
    pub error: Option<String>,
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
    pub ram_history: VecDeque<f32>,
    pub network_rx_bps: f64,
    pub network_tx_bps: f64,
    /// Bits per second, newest last.
    pub network_rx_history: VecDeque<f32>,
    pub network_tx_history: VecDeque<f32>,
    /// Only filled while the Disks widget is on the dashboard.
    pub disks: Vec<DiskUsage>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DiskUsage {
    pub name: String,
    pub used_bytes: u64,
    pub total_bytes: u64,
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
            ram_history: VecDeque::with_capacity(48),
            network_rx_bps: 0.0,
            network_tx_bps: 0.0,
            network_rx_history: VecDeque::with_capacity(48),
            network_tx_history: VecDeque::with_capacity(48),
            disks: Vec::new(),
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

/// The Timer widget: a plain countdown, separate from the focus timer.
#[derive(Debug, Clone, Default)]
pub struct Countdown {
    /// The full length, for the progress bar.
    pub total: Duration,
    /// Time left while paused. Ignored while running.
    pub paused_left: Duration,
    /// When it finishes; `None` while paused or not set.
    pub ends_at: Option<Instant>,
}

impl Countdown {
    const MAX_DURATION: Duration = Duration::from_secs(24 * 60 * 60);

    pub fn running(&self) -> bool {
        self.ends_at.is_some()
    }

    pub fn left(&self, now: Instant) -> Duration {
        match self.ends_at {
            Some(end) => end.saturating_duration_since(now),
            None => self.paused_left,
        }
    }

    pub fn progress(&self, now: Instant) -> f32 {
        if self.total.is_zero() {
            return 0.0;
        }
        (1.0 - self.left(now).as_secs_f32() / self.total.as_secs_f32()).clamp(0.0, 1.0)
    }

    pub fn add(&mut self, delta: Duration, now: Instant) {
        if let Some(end) = self.ends_at {
            let current = end.saturating_duration_since(now);
            let new_left = current.saturating_add(delta).min(Self::MAX_DURATION);
            self.ends_at = Some(now + new_left);
            if current.is_zero() {
                self.total = new_left;
            } else {
                let added = new_left.saturating_sub(current);
                self.total = self.total.saturating_add(added).min(Self::MAX_DURATION);
            }
        } else {
            let current = self.paused_left;
            let new_left = current.saturating_add(delta).min(Self::MAX_DURATION);
            self.paused_left = new_left;
            if current.is_zero() {
                self.total = new_left;
            } else {
                let added = new_left.saturating_sub(current);
                self.total = self.total.saturating_add(added).min(Self::MAX_DURATION);
            }
        }
    }

    pub fn toggle(&mut self, now: Instant) {
        if let Some(end) = self.ends_at {
            self.paused_left = end.saturating_duration_since(now);
            self.ends_at = None;
        } else if !self.paused_left.is_zero() {
            self.ends_at = Some(now + self.paused_left);
        }
    }

    pub fn reset(&mut self) {
        self.total = Duration::ZERO;
        self.paused_left = Duration::ZERO;
        self.ends_at = None;
    }

    pub fn take_finished(&mut self, now: Instant) -> bool {
        if self.ends_at.is_some_and(|end| now >= end) {
            self.reset();
            true
        } else {
            false
        }
    }

    pub fn format(&self, now: Instant) -> String {
        let left = self.left(now);
        // Round up so a fresh 5 min timer shows 05:00 and 00:00 only appears when finished.
        let secs = if left.is_zero() {
            0
        } else {
            left.as_secs() + u64::from(left.subsec_nanos() > 0)
        };
        let hours = secs / 3600;
        let mins = (secs % 3600) / 60;
        let rem_secs = secs % 60;
        if hours > 0 {
            format!("{hours}:{mins:02}:{rem_secs:02}")
        } else {
            format!("{mins:02}:{rem_secs:02}")
        }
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioOutput {
    pub id: String,
    pub description: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BluetoothDevice {
    pub name: String,
    pub icon: Option<String>,
    pub battery_pct: Option<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OsdKind {
    Volume,
    Brightness,
    BluetoothConnected,
    BluetoothDisconnected,
}

#[derive(Debug, Clone, Copy)]
pub struct ControlsOsd {
    pub kind: OsdKind,
    pub value: u8,
    pub muted: bool,
    pub battery_pct: Option<u8>,
    /// Last change; the pop-up closes `VISIBLE_SECS` after this.
    pub started_at: Instant,
    /// When the opening animation began. Further changes keep it, so holding a volume key
    /// leaves the notch open instead of replaying the animation on every step.
    pub opened_at: Instant,
}

impl ControlsOsd {
    pub const VISIBLE_SECS: f32 = 1.50;
    const OPEN_SECS: f32 = 0.14;
    const CLOSE_SECS: f32 = 0.25;

    pub fn age(&self, now: Instant) -> f32 {
        now.saturating_duration_since(self.started_at).as_secs_f32()
    }

    /// Linear openness: 0 closed, 1 fully open.
    fn openness(&self, now: Instant) -> f32 {
        let open = now.saturating_duration_since(self.opened_at).as_secs_f32() / Self::OPEN_SECS;
        let close = (Self::VISIBLE_SECS - self.age(now)) / Self::CLOSE_SECS;
        open.min(close).clamp(0.0, 1.0)
    }

    pub fn eased(&self, now: Instant) -> f32 {
        1.0 - (1.0 - self.openness(now)).powi(3)
    }

    pub fn is_animating(&self, now: Instant) -> bool {
        self.openness(now) < 1.0
    }

    /// Seconds until the closing animation starts.
    pub fn closes_in(&self, now: Instant) -> f32 {
        (Self::VISIBLE_SECS - Self::CLOSE_SECS - self.age(now)).max(0.01)
    }
}

#[derive(Debug, Clone, Default)]
pub struct ControlsState {
    pub volume: u8,
    pub muted: bool,
    pub brightness: Option<u8>,
    pub wifi_enabled: bool,
    pub wifi_ssid: Option<String>,
    pub bluetooth_powered: bool,
    pub audio_outputs: Vec<AudioOutput>,
    pub bluetooth_devices: Vec<BluetoothDevice>,
    pub keep_awake: bool,
    pub dark_mode: Option<bool>,
    pub osd: Option<ControlsOsd>,
    pub(crate) volume_initialized: bool,
    pub(crate) brightness_initialized: bool,
    pub(crate) bluetooth_initialized: bool,
    pub(crate) suppress_volume_osd_until: Option<Instant>,
    pub(crate) suppress_brightness_osd_until: Option<Instant>,
}

impl ControlsState {
    /// Opens the pop-up, or updates and extends the one already showing.
    fn show_osd(
        &mut self,
        kind: OsdKind,
        value: u8,
        muted: bool,
        battery_pct: Option<u8>,
        now: Instant,
    ) {
        // Continue from the current openness, so one caught mid-close reopens without a jump.
        let open = self.osd.map_or(0.0, |osd| osd.openness(now));
        let opened_at = now
            .checked_sub(Duration::from_secs_f32(open * ControlsOsd::OPEN_SECS))
            .unwrap_or(now);
        self.osd = Some(ControlsOsd {
            kind,
            value,
            muted,
            battery_pct,
            started_at: now,
            opened_at,
        });
    }

    pub fn apply_volume_reading(
        &mut self,
        volume: u8,
        muted: bool,
        osd_enabled: bool,
        now: Instant,
    ) {
        if !self.volume_initialized {
            self.volume = volume;
            self.muted = muted;
            self.volume_initialized = true;
            return;
        }
        if self.volume != volume || self.muted != muted {
            self.volume = volume;
            self.muted = muted;
            if osd_enabled && self.suppress_volume_osd_until.is_none_or(|until| now >= until) {
                self.show_osd(OsdKind::Volume, volume, muted, None, now);
            }
        }
    }

    pub fn apply_brightness_reading(
        &mut self,
        brightness: Option<u8>,
        osd_enabled: bool,
        now: Instant,
    ) {
        if !self.brightness_initialized {
            self.brightness = brightness;
            self.brightness_initialized = true;
            return;
        }
        if self.brightness != brightness {
            self.brightness = brightness;
            if let Some(val) = brightness {
                if osd_enabled
                    && self
                        .suppress_brightness_osd_until
                        .is_none_or(|until| now >= until)
                {
                    self.show_osd(OsdKind::Brightness, val, false, None, now);
                }
            }
        }
    }

    pub fn apply_bluetooth_reading(
        &mut self,
        powered: bool,
        devices: Vec<BluetoothDevice>,
        osd_enabled: bool,
        now: Instant,
    ) {
        if !self.bluetooth_initialized {
            self.bluetooth_powered = powered;
            self.bluetooth_devices = devices;
            self.bluetooth_initialized = true;
            return;
        }
        if osd_enabled {
            let connected = devices
                .iter()
                .find(|d| !self.bluetooth_devices.iter().any(|prev| prev.name == d.name));
            if let Some(dev) = connected {
                self.show_osd(OsdKind::BluetoothConnected, dev.battery_pct.unwrap_or(0), false, dev.battery_pct, now);
            } else {
                let disconnected = self
                    .bluetooth_devices
                    .iter()
                    .any(|prev| !devices.iter().any(|d| d.name == prev.name));
                if disconnected {
                    self.show_osd(OsdKind::BluetoothDisconnected, 0, false, None, now);
                }
            }
        }
        self.bluetooth_powered = powered;
        self.bluetooth_devices = devices;
    }
}

pub struct SharedState {
    pub config: AppConfig,
    pub media: MediaInfo,
    pub seen_players: Vec<String>,
    media_position_at: Instant,
    media_poll_missing_since: Option<Instant>,
    media_near_start: bool,
    pending_media_seek: Option<(f64, Instant)>,
    pub album_art: AlbumArtState,
    pub lyrics: LyricsState,
    pub countdown: Countdown,
    pub recording: crate::services::recorder::RecordingState,
    pub calendar: crate::services::calendar::CalendarState,
    /// The clock in the collapsed notch was clicked; open the month view.
    pub calendar_requested: bool,
    pub shelf_files: Vec<ShelfFile>,
    pub downloads: Vec<crate::services::downloads::DownloadItem>,
    pub agents: Vec<crate::services::agents::AgentEntry>,
    pub wifi_share: WifiShareState,
    pub clipboard: Vec<ClipboardItem>,
    pub mic_call: MicCallState,
    pub perf: PerfState,
    pub weather: WeatherState,
    pub battery: BatteryInfo,
    pub controls: ControlsState,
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
    pub command_requested: bool,
    #[cfg(any(windows, target_os = "linux"))]
    pub command_shortcut_busy: bool,
    pub capture_requested: bool,
    pub capture_shortcut_busy: bool,
    pub mic_shortcut_busy: bool,
    pub style_dirty: bool,
}

impl SharedState {
    pub fn new(config: AppConfig) -> Self {
        let work_mins = config.focus_work_mins;
        Self {
            config,
            media: MediaInfo::default(),
            seen_players: Vec::new(),
            media_position_at: Instant::now(),
            media_poll_missing_since: None,
            media_near_start: false,
            pending_media_seek: None,
            album_art: AlbumArtState::default(),
            lyrics: LyricsState::default(),
            countdown: Countdown::default(),
            recording: Default::default(),
            calendar: Default::default(),
            calendar_requested: false,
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
            controls: ControlsState::default(),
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
            command_requested: false,
            #[cfg(any(windows, target_os = "linux"))]
            command_shortcut_busy: false,
            capture_requested: false,
            capture_shortcut_busy: false,
            mic_shortcut_busy: false,
            style_dirty: false,
        }
    }

    pub fn set_dnd(&mut self, enabled: bool) {
        self.config.dnd_enabled = enabled;
        if enabled {
            self.active_toast = None;
        }
    }

    pub fn push_notification(
        &mut self,
        app: impl Into<String>,
        title: impl Into<String>,
        body: impl Into<String>,
        is_urgent: bool,
        is_reminder: bool,
    ) {
        self.push_notification_entry(
            NotificationEntry {
                app_name: app.into(),
                title: title.into(),
                body: body.into(),
                timestamp: Local::now(),
                is_urgent,
                ..Default::default()
            },
            is_reminder,
        );
    }

    pub fn push_notification_entry(&mut self, mut entry: NotificationEntry, is_reminder: bool) {
        if entry.id == 0 {
            entry.id = self.next_notif_id;
            self.next_notif_id += 1;
        }
        let replaced = if let Some(ref key) = entry.replaces_key {
            let before = self.notifications.len();
            self.notifications
                .retain(|n| n.replaces_key.as_deref() != Some(key.as_str()));
            self.notifications.len() != before
        } else {
            false
        };

        let app_s = entry.app_name.clone();
        let title_s = entry.title.clone();
        let body_s = entry.body.clone();

        self.notifications.insert(0, entry);
        if self.notifications.len() > 60 {
            self.notifications.truncate(60);
        }
        if !replaced && self.config.enabled_tabs.notifications {
            self.unread_notifications += 1;
        }

        if !self.config.dnd_enabled && (self.config.enabled_tabs.notifications || is_reminder)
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

    pub fn media_position_secs(&self) -> f64 {
        let mut position = self.media.position_secs;
        if self.media.has_track() && self.media.status == PlaybackStatus::Playing {
            position += self.media_position_at.elapsed().as_secs_f64();
        }
        if self.media.duration_secs > 0.5 {
            position = position.min(self.media.duration_secs);
        }
        position.max(0.0)
    }

    fn set_media_position(&mut self, position: f64) {
        self.media.position_secs = position;
        self.media_position_at = Instant::now();
    }

    pub fn start_media_seek(&mut self, target: f64) {
        self.set_media_position(target);
        self.pending_media_seek = Some((target, self.media_position_at));
    }

    pub fn apply_media_sample(
        &mut self,
        mut info: MediaInfo,
        sampled_at: Instant,
        previous_raw: f64,
    ) -> bool {
        // The OS can briefly lose the current session when tabs change focus.
        if !info.has_track() && self.media.has_track() {
            let missing_since = *self.media_poll_missing_since.get_or_insert(sampled_at);
            if sampled_at.saturating_duration_since(missing_since) < Duration::from_secs(3) {
                return false;
            }
        }
        self.media_poll_missing_since = None;
        let same_track = info.has_track()
            && info.player_name == self.media.player_name
            && info.track_key() == self.media.track_key();
        let raw = info.position_secs;
        let elapsed = if info.status == PlaybackStatus::Playing {
            sampled_at.elapsed().as_secs_f64()
        } else {
            0.0
        };
        let mut position = raw + elapsed;
        let expected = self.media_position_secs();
        let missing_timeline = same_track && info.timeline_missing;
        if missing_timeline && info.duration_secs <= 0.5 {
            info.duration_secs = self.media.duration_secs;
        }
        // A single zero anchor can appear to advance indefinitely after extrapolation.
        // Only a new player-supplied position can confirm that the player really restarted.
        let reported = info.timeline_anchor.map_or(raw, |anchor| anchor.position_secs);
        let near_start = same_track
            && !info.timeline_missing
            && reported <= 3.0
            && position + 2.0 < expected;
        let restart_confirmed = match (self.media.timeline_anchor, info.timeline_anchor) {
            (Some(old), Some(new)) => {
                new.updated_ticks > old.updated_ticks
                    && (new.position_secs > old.position_secs + 0.08
                        || info.status == PlaybackStatus::Paused)
            }
            (None, None) => info.status != PlaybackStatus::Playing || raw > previous_raw + 0.08,
            _ => false,
        };
        let wrapped_at_end = self.media.duration_secs > 0.5
            && expected >= self.media.duration_secs - 1.0
            && info.duration_secs > 0.5
            && info.timeline_anchor != self.media.timeline_anchor;
        let transient_start = near_start
            && !wrapped_at_end
            && !(self.media_near_start && restart_confirmed);
        self.media_near_start = near_start;
        if let Some((target, requested_at)) = self.pending_media_seek {
            let age = requested_at.elapsed();
            // Some sessions briefly report zero or the old position while seeking.
            let arrived = !info.timeline_missing && sampled_at >= requested_at
                && position >= target - 1.0
                && position <= expected.max(target) + 1.5;
            if same_track && !arrived
                && (missing_timeline || transient_start || age < Duration::from_secs(5))
            {
                position = expected;
            }
            if !same_track || arrived || age >= Duration::from_secs(5) {
                self.pending_media_seek = None;
            }
        } else if missing_timeline || transient_start {
            position = expected;
        } else if !near_start
            && same_track
            && info.status == PlaybackStatus::Playing
            && self.media.status == PlaybackStatus::Playing
            && (raw - previous_raw).abs() < 0.08
        {
            position = expected.max(raw);
        }
        self.media = info;
        self.set_media_position(position);
        true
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
    fn playback_clock_advances_without_a_hud_frame_and_stops_when_paused() {
        use crate::platform::PlaybackStatus;
        use std::time::Duration;

        let mut st = SharedState::new(AppConfig::default());
        st.media.title = "Pleaser".into();
        st.media.status = PlaybackStatus::Playing;
        st.set_media_position(43.0);
        st.media_position_at -= Duration::from_secs(8);
        assert!(st.media_position_secs() >= 51.0);
        assert_eq!(st.media.position_secs, 43.0);
        st.media.duration_secs = 49.0;
        assert_eq!(st.media_position_secs(), 49.0);
        st.media.status = PlaybackStatus::Paused;
        assert_eq!(st.media_position_secs(), 43.0);
    }

    #[test]
    fn seek_keeps_requested_position_through_a_zero_timeline_sample() {
        let mut st = SharedState::new(AppConfig::default());
        st.media.title = "Pleaser".into();
        st.media.player_name = "Browser".into();
        st.media.status = PlaybackStatus::Playing;
        st.set_media_position(43.0);
        let mut sample = st.media.clone();
        let before_seek = Instant::now();
        st.start_media_seek(92.0);
        st.apply_media_sample(sample.clone(), before_seek, 43.0);
        assert!(st.media_position_secs() >= 92.0);

        sample.position_secs = 0.0;
        st.apply_media_sample(sample.clone(), Instant::now(), 43.0);
        assert!(st.media_position_secs() >= 92.0);
        assert!(st.pending_media_seek.is_some());

        sample.position_secs = 92.5;
        st.apply_media_sample(sample.clone(), Instant::now(), 0.0);
        assert!(st.media_position_secs() >= 92.5);
        assert!(st.pending_media_seek.is_none());

        st.start_media_seek(0.0);
        sample.position_secs = 0.0;
        sample.status = PlaybackStatus::Paused;
        st.apply_media_sample(sample, Instant::now(), 92.5);
        assert_eq!(st.media_position_secs(), 0.0);
        assert!(st.pending_media_seek.is_none());
    }

    #[test]
    fn new_track_cancels_pending_seek() {
        let mut st = SharedState::new(AppConfig::default());
        st.media.title = "Pleaser".into();
        st.start_media_seek(92.0);

        let next = MediaInfo {
            title: "Next track".into(),
            ..Default::default()
        };
        st.apply_media_sample(next, Instant::now(), 43.0);
        assert!(st.pending_media_seek.is_none());
        assert_eq!(st.media_position_secs(), 0.0);
    }

    #[test]
    fn playback_ignores_a_missing_timeline_or_one_near_zero_sample() {
        let mut st = SharedState::new(AppConfig::default());
        st.media = MediaInfo {
            title: "Pleaser".into(),
            status: PlaybackStatus::Playing,
            position_secs: 43.0,
            duration_secs: 188.0,
            ..Default::default()
        };
        let mut sample = st.media.clone();
        sample.position_secs = 0.0;
        sample.duration_secs = 0.0;
        sample.timeline_missing = true;
        for _ in 0..3 {
            assert!(st.apply_media_sample(sample.clone(), Instant::now(), 0.0));
            assert!(st.media_position_secs() >= 43.0);
            assert_eq!(st.media.duration_secs, 188.0);
        }

        sample.timeline_missing = false;
        for _ in 0..3 {
            assert!(st.apply_media_sample(sample.clone(), Instant::now(), 0.0));
            assert!(st.media_position_secs() >= 43.0);
        }

        // A genuine external restart supplies another near-start reading next poll.
        sample.position_secs = 1.0;
        assert!(st.apply_media_sample(sample, Instant::now(), 0.0));
        assert!((1.0..1.1).contains(&st.media_position_secs()));
    }

    #[test]
    fn playback_keeps_the_track_through_a_brief_session_gap() {
        let mut st = SharedState::new(AppConfig::default());
        st.media = MediaInfo {
            title: "Pleaser".into(),
            status: PlaybackStatus::Playing,
            position_secs: 43.0,
            ..Default::default()
        };
        let first = Instant::now();
        assert!(!st.apply_media_sample(MediaInfo::default(), first, 43.0));
        assert!(!st.apply_media_sample(MediaInfo::default(), first + Duration::from_secs(2), 43.0));
        assert_eq!(st.media.title, "Pleaser");
        assert!(st.media_position_secs() >= 43.0);
        assert!(st.apply_media_sample(MediaInfo::default(), first + Duration::from_secs(3), 43.0));
        assert!(!st.media.has_track());
    }

    #[test]
    fn old_zero_anchor_stays_rejected_as_its_projected_time_grows() {
        use crate::platform::TimelineAnchor;

        let mut st = SharedState::new(AppConfig::default());
        st.media = MediaInfo {
            title: "Playing track".into(),
            status: PlaybackStatus::Playing,
            position_secs: 80.0,
            ..Default::default()
        };
        let mut sample = st.media.clone();
        sample.timeline_anchor = Some(TimelineAnchor { position_secs: 0.0, updated_ticks: 100 });
        for projected in [0.0, 1.0, 4.0, 20.0] {
            sample.position_secs = projected;
            assert!(st.apply_media_sample(sample.clone(), Instant::now(), projected - 1.0));
            assert!(st.media_position_secs() >= 80.0);
        }

        sample.timeline_anchor = Some(TimelineAnchor { position_secs: 2.0, updated_ticks: 200 });
        sample.position_secs = 2.0;
        assert!(st.apply_media_sample(sample, Instant::now(), 20.0));
        assert!((2.0..3.0).contains(&st.media_position_secs()));
    }

    #[test]
    fn lyrics_active_line_lookup() {
        let state = LyricsState {
            synced_lines: vec![
                LyricLine { time_secs: 5.0, text: "A".into(), word_times: Vec::new(), end_secs: None },
                LyricLine { time_secs: 10.0, text: "B".into(), word_times: Vec::new(), end_secs: None },
                LyricLine { time_secs: 20.0, text: "C".into(), word_times: Vec::new(), end_secs: None },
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
    fn dnd_clears_existing_toast_and_silences_all_banners_until_disabled() {
        let mut st = SharedState::new(AppConfig::default());
        st.push_notification("Chat", "Already visible", "", false, false);
        assert!(st.active_toast.is_some());
        st.set_dnd(true);
        assert!(st.active_toast.is_none());
        st.push_notification("Chat", "Hello", "Normal", false, false);
        assert!(st.active_toast.is_none());
        st.push_notification("Chat", "Urgent", "", true, false);
        assert!(st.active_toast.is_none());
        st.push_notification("In-Game Reminder", "Hydrate", "Every 30m", false, true);
        assert!(st.active_toast.is_none());
        assert_eq!(st.notifications.len(), 4);
        assert_eq!(st.unread_notifications, 4);
        st.set_dnd(false);
        st.push_notification("In-Game Reminder", "Hydrate", "Every 30m", false, true);
        assert!(st.active_toast.is_some());
        assert!(st.active_toast.as_ref().unwrap().is_reminder);
    }

    #[test]
    fn push_notification_entry_replaces_by_replaces_key() {
        let mut st = SharedState::new(AppConfig::default());
        st.push_notification_entry(
            NotificationEntry {
                id: 100,
                app_name: "Spotify".into(),
                title: "Track 1".into(),
                replaces_key: Some("Spotify:42".into()),
                ..Default::default()
            },
            false,
        );
        st.push_notification_entry(
            NotificationEntry {
                id: 101,
                app_name: "Spotify".into(),
                title: "Track 2".into(),
                replaces_key: Some("Spotify:42".into()),
                ..Default::default()
            },
            false,
        );
        assert_eq!(st.notifications.len(), 1);
        assert_eq!(st.notifications[0].title, "Track 2");
        assert_eq!(st.notifications[0].id, 101);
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
        use crate::config::{HudPlacement, HudShape, PastelPalette, ThemeKind};
        use crate::hud::placement::Edges;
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
        let notch_cr = ThemePalette::corner_radius_eased(Edges::of(HudPlacement::Top, HudShape::Notch), 0.0);
        assert_eq!(notch_cr.nw, 0);
        assert_eq!(notch_cr.ne, 0);
        assert!(notch_cr.sw > 0 && notch_cr.se > 0);
        let island_cr = ThemePalette::corner_radius_eased(Edges::default(), 1.0);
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

    #[test]
    fn holding_a_volume_key_keeps_the_popup_open_without_replaying_it() {
        let ms = Duration::from_millis;
        let mut c = ControlsState::default();
        let t0 = Instant::now();
        c.apply_volume_reading(20, false, true, t0);
        let start = t0 + ms(100);
        c.apply_volume_reading(21, false, true, start);
        assert_eq!(c.osd.unwrap().eased(start), 0.0, "first change opens from closed");

        // A step every 50 ms for 3 s, twice as long as the pop-up normally lasts.
        let mut now = start;
        for step in 1..=60u8 {
            now = start + ms(50 * step as u64);
            let before = c.osd.unwrap().eased(now);
            c.apply_volume_reading(21 + step, false, true, now);
            let after = c.osd.unwrap().eased(now);
            assert!((after - before).abs() < 0.01, "jumped {before} -> {after} at step {step}");
            assert!(step < 3 || after == 1.0, "must stay fully open while held");
        }
        assert!(c.osd.unwrap().eased(now + ms(1200)) == 1.0);

        // A change while it is closing reopens from where it is.
        let closing = now + ms(1400);
        let before = c.osd.unwrap().eased(closing);
        assert!(before > 0.0 && before < 1.0);
        c.apply_volume_reading(5, false, true, closing);
        assert!((c.osd.unwrap().eased(closing) - before).abs() < 0.01);
        assert_eq!(c.osd.unwrap().eased(closing + ms(140)), 1.0);

        // Once it has closed, the next change opens it again from the start.
        let later = closing + ms(2000);
        c.apply_volume_reading(6, false, true, later);
        assert_eq!(c.osd.unwrap().eased(later), 0.0);
    }

    #[test]
    fn controls_osd_skips_initial_and_suppressed_readings() {
        let mut c = ControlsState::default();
        let t0 = Instant::now();

        // First readings must not trigger OSD.
        c.apply_volume_reading(45, false, true, t0);
        assert!(c.osd.is_none());
        c.apply_brightness_reading(Some(70), true, t0);
        assert!(c.osd.is_none());

        // Unchanged reading does not trigger OSD.
        c.apply_volume_reading(45, false, true, t0 + Duration::from_secs(1));
        assert!(c.osd.is_none());

        // External volume change triggers OSD.
        c.apply_volume_reading(55, false, true, t0 + Duration::from_secs(2));
        let osd = c.osd.expect("volume OSD expected");
        assert_eq!(osd.kind, OsdKind::Volume);
        assert_eq!(osd.value, 55);
        assert!(!osd.muted);

        // Suppressed brightness change does not overwrite OSD.
        c.osd = None;
        c.suppress_brightness_osd_until = Some(t0 + Duration::from_secs(5));
        c.apply_brightness_reading(Some(80), true, t0 + Duration::from_secs(3));
        assert!(c.osd.is_none());

        // External brightness change after suppression window triggers OSD.
        c.apply_brightness_reading(Some(90), true, t0 + Duration::from_secs(6));
        let osd = c.osd.expect("brightness OSD expected");
        assert_eq!(osd.kind, OsdKind::Brightness);
        assert_eq!(osd.value, 90);

        // Disabled OSD does not trigger.
        c.osd = None;
        c.apply_volume_reading(60, true, false, t0 + Duration::from_secs(7));
        assert!(c.osd.is_none());
    }

    #[test]
    fn countdown_add_toggle_reset_finish_and_format() {
        let t0 = Instant::now();
        let mut cd = Countdown::default();
        assert!(!cd.running());
        assert_eq!(cd.left(t0), Duration::ZERO);
        assert_eq!(cd.format(t0), "00:00");

        // Toggle with nothing set does nothing.
        cd.toggle(t0);
        assert!(!cd.running());

        // Add 5 min while paused.
        cd.add(Duration::from_secs(5 * 60), t0);
        assert!(!cd.running());
        assert_eq!(cd.total, Duration::from_secs(300));
        assert_eq!(cd.left(t0), Duration::from_secs(300));
        assert_eq!(cd.format(t0), "05:00");

        // Start, advance 100 ms: rounds up to 05:00.
        cd.toggle(t0);
        assert!(cd.running());
        let t1 = t0 + Duration::from_millis(100);
        assert_eq!(cd.format(t1), "05:00");
        let t2 = t0 + Duration::from_secs(1);
        assert_eq!(cd.format(t2), "04:59");

        // Add 1 min while running: grows both left and total.
        cd.add(Duration::from_secs(60), t2);
        assert_eq!(cd.left(t2), Duration::from_secs(359));
        assert_eq!(cd.total, Duration::from_secs(360));
        assert_eq!(cd.format(t2), "05:59");

        // Pause and resume.
        cd.toggle(t2);
        assert!(!cd.running());
        let t3 = t2 + Duration::from_secs(30);
        assert_eq!(cd.left(t3), Duration::from_secs(359));
        cd.toggle(t3);
        assert!(cd.running());

        // Finish and take_finished returns true once.
        let t_done = t3 + Duration::from_secs(359);
        assert!(!cd.take_finished(t3 + Duration::from_secs(358)));
        assert!(cd.take_finished(t_done));
        assert!(!cd.take_finished(t_done));
        assert!(!cd.running());
        assert_eq!(cd.format(t_done), "00:00");
        assert_eq!(cd.total, Duration::ZERO);

        // Max 24 h cap and H:MM:SS formatting.
        cd.add(Duration::from_secs(25 * 3600), t_done);
        assert_eq!(cd.left(t_done), Duration::from_secs(24 * 3600));
        assert_eq!(cd.format(t_done), "24:00:00");

        cd.reset();
        assert_eq!(cd.left(t_done), Duration::ZERO);
        assert_eq!(cd.total, Duration::ZERO);
    }
}
