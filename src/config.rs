use serde::{Deserialize, Serialize};
use std::fs;
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeKind {
    Black,
    #[serde(alias = "Acrylic")]
    LiquidGlass,
    Midnight,
    Nord,
    Sakura,
    Pastel,
    Custom,
}

impl ThemeKind {
    pub const ALL: [ThemeKind; 7] = [
        ThemeKind::Black,
        ThemeKind::LiquidGlass,
        ThemeKind::Midnight,
        ThemeKind::Nord,
        ThemeKind::Sakura,
        ThemeKind::Pastel,
        ThemeKind::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemeKind::Black => "Black",
            ThemeKind::LiquidGlass => "Liquid Glass",
            ThemeKind::Midnight => "Midnight",
            ThemeKind::Nord => "Nord",
            ThemeKind::Sakura => "Sakura",
            ThemeKind::Pastel => "Pastel",
            ThemeKind::Custom => "Custom",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomThemeColors {
    pub bg: [u8; 3],
    pub surface: [u8; 3],
    pub accent: [u8; 3],
    pub text_primary: [u8; 3],
    pub text_secondary: [u8; 3],
    pub is_light: bool,
}

impl Default for CustomThemeColors {
    fn default() -> Self {
        Self {
            bg: [12, 14, 20],
            surface: [26, 30, 42],
            accent: [110, 145, 255],
            text_primary: [246, 248, 255],
            text_secondary: [152, 160, 180],
            is_light: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PastelPalette {
    Lavender,
    Peach,
    Mint,
    Sky,
}

impl PastelPalette {
    #[allow(dead_code)]
    pub const ALL: [PastelPalette; 4] = [
        PastelPalette::Lavender,
        PastelPalette::Peach,
        PastelPalette::Mint,
        PastelPalette::Sky,
    ];

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            PastelPalette::Lavender => "Lavender",
            PastelPalette::Peach => "Peach",
            PastelPalette::Mint => "Mint",
            PastelPalette::Sky => "Sky",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HudShape {
    Notch,
    FloatingIsland,
}

impl HudShape {
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            HudShape::Notch => "Notch",
            HudShape::FloatingIsland => "Floating Island",
        }
    }
}

/// Where on the screen the HUD is attached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum HudPlacement {
    TopLeft,
    #[default]
    Top,
    TopRight,
    Left,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl HudPlacement {
    pub const ALL: [HudPlacement; 8] = [
        HudPlacement::TopLeft,
        HudPlacement::Top,
        HudPlacement::TopRight,
        HudPlacement::Left,
        HudPlacement::Right,
        HudPlacement::BottomLeft,
        HudPlacement::Bottom,
        HudPlacement::BottomRight,
    ];

    pub fn label(self) -> &'static str {
        match self {
            HudPlacement::TopLeft => "Top left",
            HudPlacement::Top => "Top",
            HudPlacement::TopRight => "Top right",
            HudPlacement::Left => "Left",
            HudPlacement::Right => "Right",
            HudPlacement::BottomLeft => "Bottom left",
            HudPlacement::Bottom => "Bottom",
            HudPlacement::BottomRight => "Bottom right",
        }
    }

    /// The collapsed bar runs down the screen instead of across it.
    pub fn is_vertical(self) -> bool {
        matches!(self, HudPlacement::Left | HudPlacement::Right)
    }

    /// Position along each axis: 0 is left or top, 0.5 centered, 1 right or bottom.
    pub fn align(self) -> (f32, f32) {
        match self {
            HudPlacement::TopLeft => (0.0, 0.0),
            HudPlacement::Top => (0.5, 0.0),
            HudPlacement::TopRight => (1.0, 0.0),
            HudPlacement::Left => (0.0, 0.5),
            HudPlacement::Right => (1.0, 0.5),
            HudPlacement::BottomLeft => (0.0, 1.0),
            HudPlacement::Bottom => (0.5, 1.0),
            HudPlacement::BottomRight => (1.0, 1.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotchSlot {
    Time,
    Date,
    Weather,
    Battery,
    Off,
}

#[allow(dead_code)]
impl NotchSlot {
    pub const ALL: [NotchSlot; 5] = [
        NotchSlot::Time,
        NotchSlot::Date,
        NotchSlot::Weather,
        NotchSlot::Battery,
        NotchSlot::Off,
    ];

    pub fn label(self) -> &'static str {
        match self {
            NotchSlot::Time => "Time",
            NotchSlot::Date => "Date",
            NotchSlot::Weather => "Weather",
            NotchSlot::Battery => "Battery",
            NotchSlot::Off => "Off",
        }
    }
}

fn default_compact_left() -> NotchSlot {
    NotchSlot::Time
}

fn default_compact_right() -> NotchSlot {
    NotchSlot::Weather
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaRightSlot {
    Visualizer,
    Time,
    Date,
    Weather,
    Battery,
    Off,
}

impl MediaRightSlot {
    pub fn label(self) -> &'static str {
        match self {
            MediaRightSlot::Visualizer => "EQ",
            MediaRightSlot::Time => "Time",
            MediaRightSlot::Date => "Date",
            MediaRightSlot::Weather => "Weather",
            MediaRightSlot::Battery => "Battery",
            MediaRightSlot::Off => "Off",
        }
    }
}

fn default_media_right() -> MediaRightSlot {
    MediaRightSlot::Visualizer
}

/// What the collapsed notch shows next to the album art while music plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MediaText {
    #[default]
    Title,
    Lyrics,
}

impl MediaText {
    pub fn label(self) -> &'static str {
        match self {
            MediaText::Title => "Title",
            MediaText::Lyrics => "Lyrics",
        }
    }
}

fn default_media_blur_pct() -> f32 {
    80.0
}

fn default_compact_width_px() -> f32 {
    200.0
}

fn default_compact_height_px() -> f32 {
    28.0
}

fn default_glass_frost_pct() -> f32 {
    55.0
}

fn default_glass_opacity_pct() -> f32 {
    35.0
}

fn default_true() -> bool {
    true
}

fn default_hover_delay_ms() -> u32 {
    150
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DisplayMode {
    #[default]
    Primary,
    Named(String),
    FollowCursor,
    /// A collapsed bar on every monitor; the one under the pointer opens.
    All,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "StoredEnabledTabs")]
pub struct EnabledTabs {
    pub media: bool,
    pub controls: bool,
    pub shelf: bool,
    pub clipboard: bool,
    pub widgets: bool,
    pub launcher: bool,
    pub downloads: bool,
    pub recording: bool,
    pub agents: bool,
    pub notifications: bool,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct StoredEnabledTabs {
    media: Option<bool>,
    controls: Option<bool>,
    shelf: Option<bool>,
    clipboard: Option<bool>,
    widgets: Option<bool>,
    perf: Option<bool>,
    focus: Option<bool>,
    launcher: Option<bool>,
    downloads: Option<bool>,
    recording: Option<bool>,
    agents: Option<bool>,
    notifications: Option<bool>,
}

impl From<StoredEnabledTabs> for EnabledTabs {
    fn from(stored: StoredEnabledTabs) -> Self {
        Self {
            media: stored.media.unwrap_or(true),
            controls: stored.controls.unwrap_or(true),
            shelf: stored.shelf.unwrap_or(true),
            clipboard: stored.clipboard.unwrap_or(true),
            widgets: stored
                .widgets
                .unwrap_or_else(|| stored.perf.unwrap_or(true) || stored.focus.unwrap_or(true)),
            launcher: stored.launcher.unwrap_or(true),
            downloads: stored.downloads.unwrap_or(true),
            recording: stored.recording.unwrap_or(true),
            agents: stored.agents.unwrap_or(true),
            notifications: stored.notifications.unwrap_or(true),
        }
    }
}

impl Default for EnabledTabs {
    fn default() -> Self {
        StoredEnabledTabs::default().into()
    }
}

impl EnabledTabs {
    pub fn is_enabled(&self, tab: crate::state::HudTab) -> bool {
        match tab {
            crate::state::HudTab::Media => self.media,
            crate::state::HudTab::Controls => self.controls,
            crate::state::HudTab::Shelf => self.shelf,
            crate::state::HudTab::Clipboard => self.clipboard,
            crate::state::HudTab::Widgets => self.widgets,
            crate::state::HudTab::Launcher => self.launcher,
            crate::state::HudTab::Downloads => self.downloads,
            crate::state::HudTab::Recording => self.recording,
            crate::state::HudTab::Agents => self.agents,
            crate::state::HudTab::Notifications => self.notifications,
            crate::state::HudTab::Settings => false,
        }
    }

    pub fn first_enabled(&self) -> Option<crate::state::HudTab> {
        crate::state::HudTab::ALL
            .into_iter()
            .find(|&tab| self.is_enabled(tab))
    }

    pub fn enabled_count(&self) -> usize {
        crate::state::HudTab::ALL
            .into_iter()
            .filter(|&tab| self.is_enabled(tab))
            .count()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetKind {
    Performance,
    Calculator,
    Ping,
    FocusTimer,
    Clock,
    WorldClock,
    Weather,
    Todo,
    Photos,
    Batteries,
    CallTimer,
    Calendar,
    Disks,
    Network,
    Timer,
}

impl WidgetKind {
    pub const ALL: [Self; 15] = [
        Self::Clock,
        Self::Calendar,
        Self::WorldClock,
        Self::Weather,
        Self::Todo,
        Self::Photos,
        Self::Batteries,
        Self::Timer,
        Self::FocusTimer,
        Self::CallTimer,
        Self::Performance,
        Self::Disks,
        Self::Network,
        Self::Calculator,
        Self::Ping,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Performance => "PC stats",
            Self::Calculator => "Calculator",
            Self::Ping => "Ping",
            Self::FocusTimer => "Focus timer",
            Self::CallTimer => "Call timer",
            Self::Clock => "Clock",
            Self::WorldClock => "World clock",
            Self::Weather => "Weather",
            Self::Todo => "To-do",
            Self::Photos => "Photos",
            Self::Batteries => "Batteries",
            Self::Calendar => "Calendar",
            Self::Disks => "Disks",
            Self::Network => "Network",
            Self::Timer => "Timer",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldClock {
    pub label: String,
    /// `Europe/London` or `UTC+05:30`.
    pub zone: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WidgetTodo {
    pub text: String,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WidgetConfig {
    pub layout: Vec<WidgetKind>,
    pub ping_target: IpAddr,
    /// The single clock older versions had; `migrate` moves it to `world_clocks`.
    #[serde(skip_serializing)]
    world_clock_offset_minutes: i32,
    #[serde(skip_serializing)]
    world_clock_label: String,
    pub world_clocks: Vec<WorldClock>,
    pub todo: Vec<WidgetTodo>,
    pub photo_path: String,
    /// ICS files and web addresses.
    pub calendars: Vec<String>,
}

impl Default for WidgetConfig {
    fn default() -> Self {
        Self {
            layout: vec![
                WidgetKind::Performance,
                WidgetKind::Calculator,
                WidgetKind::Ping,
                WidgetKind::FocusTimer,
            ],
            ping_target: IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)),
            world_clock_offset_minutes: 0,
            world_clock_label: String::new(),
            world_clocks: Vec::new(),
            todo: Vec::new(),
            photo_path: String::new(),
            calendars: Vec::new(),
        }
    }
}

impl WidgetConfig {
    pub const MAX_WORLD_CLOCKS: usize = 4;

    fn migrate(&mut self) {
        let offset = std::mem::take(&mut self.world_clock_offset_minutes);
        let label = std::mem::take(&mut self.world_clock_label);
        if self.world_clocks.is_empty() && (offset != 0 || !label.trim().is_empty()) {
            let zone = crate::services::world_clock::format_utc_offset(offset.clamp(-720, 840));
            let label = Some(label.trim().to_owned()).filter(|l| !l.is_empty());
            self.world_clocks.push(WorldClock {
                label: label.unwrap_or_else(|| zone.clone()),
                zone,
            });
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppLauncherItem {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub command: String,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InGameReminder {
    pub id: String,
    pub title: String,
    pub interval_minutes: u32,
    pub enabled: bool,
}

#[cfg(any(windows, target_os = "linux"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SwitchStyle {
    Windows,
    Ring,
    Fan,
    Flip3D,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    #[cfg(any(windows, target_os = "linux"))]
    pub alt_tab: SwitchStyle,
    pub commands: crate::commands::Preferences,
    pub calculations: Vec<(String,String)>,
    pub theme: ThemeKind,
    pub pastel_palette: PastelPalette,
    #[serde(default)]
    pub custom_theme: CustomThemeColors,
    pub shape: HudShape,
    pub placement: HudPlacement,
    /// False only until first-run setup has been finished or skipped.
    pub setup_done: bool,
    #[serde(default)]
    pub display_mode: DisplayMode,
    pub hover_expand: bool,
    #[serde(default = "default_hover_delay_ms")]
    pub hover_delay_ms: u32,
    #[serde(default)]
    pub open_on_click_only: bool,
    #[serde(default = "default_true")]
    pub double_click_hides: bool,
    pub reduce_motion: bool,
    #[serde(default = "default_true")]
    pub osd_enabled: bool,
    /// Hide the desktop's own volume/brightness pop-up while Skar runs.
    #[serde(default)]
    pub hide_system_osd: bool,
    /// Desktop settings Skar changed for `hide_system_osd`, with their old values.
    #[cfg(target_os = "linux")]
    #[serde(default)]
    pub system_osd_changes: Vec<crate::platform::system_osd_linux::ChangedSetting>,
    pub interface_sounds: bool,
    pub controller_haptics: bool,
    pub pin_open: bool,
    pub show_perf_strip_in_compact: bool,
    pub fullscreen_overlay_mode: bool,
    pub hide_function_key: u8,
    pub capture_shortcut: crate::commands::hotkey::Hotkey,
    pub mic_shortcut: crate::commands::hotkey::Hotkey,
    pub capture_save_without_asking: bool,
    pub capture_folder: String,
    /// Where recordings are saved. Empty for Videos/Recordings.
    pub recording_folder: String,
    pub record_system_sound: bool,
    pub record_microphone: bool,
    pub browser_auto_hide: bool,
    pub browser_bar_length: f32,
    pub browser_bar_color: Option<[u8; 3]>,
    pub browser_hover_seconds: f32,
    pub weather_city: String,
    pub weather_fahrenheit: bool,
    pub focus_work_mins: u32,
    pub focus_short_break_mins: u32,
    pub focus_long_break_mins: u32,
    pub dnd_enabled: bool,
    pub autostart_enabled: bool,
    pub top_offset_px: f32,
    #[serde(default = "default_compact_width_px")]
    pub compact_width_px: f32,
    #[serde(default = "default_compact_height_px")]
    pub compact_height_px: f32,
    #[serde(default = "default_glass_frost_pct")]
    pub glass_frost_pct: f32,
    #[serde(default = "default_glass_opacity_pct")]
    pub glass_opacity_pct: f32,
    #[serde(default = "default_compact_left")]
    pub compact_left: NotchSlot,
    #[serde(default = "default_compact_right")]
    pub compact_right: NotchSlot,
    #[serde(default = "default_media_right")]
    pub compact_media_right: MediaRightSlot,
    pub compact_media_text: MediaText,
    /// Most words shown at once when the collapsed notch shows lyrics.
    pub compact_lyrics_words: u8,
    #[serde(default)]
    pub us_date_format: bool,
    #[serde(default = "default_true")]
    pub media_ambient_color: bool,
    #[serde(default = "default_media_blur_pct")]
    pub media_blur_pct: f32,
    #[serde(default = "default_true")]
    pub show_lyrics: bool,
    /// The Media tab shows only the lyrics, across its full width.
    pub lyrics_only: bool,
    #[serde(default)]
    pub media_player_filter: Vec<String>,
    #[serde(default)]
    pub settings_light_mode: bool,
    #[serde(default)]
    pub enabled_tabs: EnabledTabs,
    pub widgets: WidgetConfig,
    pub launchers: Vec<AppLauncherItem>,
    pub reminders: Vec<InGameReminder>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            commands: Default::default(),
            calculations: Vec::new(),
            theme: ThemeKind::Black,
            pastel_palette: PastelPalette::Lavender,
            custom_theme: CustomThemeColors::default(),
            shape: HudShape::Notch,
            placement: HudPlacement::Top,
            setup_done: true,
            display_mode: DisplayMode::Primary,
            hover_expand: true,
            hover_delay_ms: 150,
            open_on_click_only: false,
            double_click_hides: true,
            reduce_motion: false,
            osd_enabled: true,
            hide_system_osd: false,
            #[cfg(target_os = "linux")]
            system_osd_changes: Vec::new(),
            #[cfg(any(windows, target_os = "linux"))]
            alt_tab: SwitchStyle::Windows,
            interface_sounds: false,
            controller_haptics: false,
            pin_open: false,
            show_perf_strip_in_compact: false,
            fullscreen_overlay_mode: true,
            hide_function_key: 8,
            capture_shortcut: Default::default(),
            mic_shortcut: crate::commands::hotkey::Hotkey::MIC,
            capture_save_without_asking: false,
            capture_folder: String::new(),
            recording_folder: String::new(),
            record_system_sound: true,
            record_microphone: false,
            browser_auto_hide: true,
            browser_bar_length: 200.0,
            browser_bar_color: None,
            browser_hover_seconds: 0.5,
            weather_city: String::new(), // empty = auto-detect via IP
            weather_fahrenheit: false,
            focus_work_mins: 25,
            focus_short_break_mins: 5,
            focus_long_break_mins: 15,
            dnd_enabled: false,
            autostart_enabled: false,
            top_offset_px: 10.0,
            compact_width_px: 200.0,
            compact_height_px: 28.0,
            glass_frost_pct: 55.0,
            glass_opacity_pct: 35.0,
            compact_left: NotchSlot::Time,
            compact_right: NotchSlot::Weather,
            compact_media_right: MediaRightSlot::Visualizer,
            compact_media_text: MediaText::Title,
            compact_lyrics_words: 3,
            us_date_format: false,
            media_ambient_color: true,
            media_blur_pct: 80.0,
            show_lyrics: true,
            lyrics_only: false,
            media_player_filter: Vec::new(),
            settings_light_mode: false,
            enabled_tabs: EnabledTabs::default(),
            widgets: WidgetConfig::default(),
            launchers: default_launchers(),
            reminders: default_reminders(),
        }
    }
}

fn default_launchers() -> Vec<AppLauncherItem> {
    #[cfg(target_os = "windows")]
    {
        vec![
            AppLauncherItem {
                id: "terminal".into(),
                name: "Terminal".into(),
                icon: ">_".into(),
                command: "wt.exe".into(),
                args: vec![],
            },
            AppLauncherItem {
                id: "explorer".into(),
                name: "Files".into(),
                icon: "DIR".into(),
                command: "explorer.exe".into(),
                args: vec![],
            },
            AppLauncherItem {
                id: "browser".into(),
                name: "Browser".into(),
                icon: "WEB".into(),
                command: "msedge.exe".into(),
                args: vec![],
            },
            AppLauncherItem {
                id: "calc".into(),
                name: "Calc".into(),
                icon: "+/-".into(),
                command: "calc.exe".into(),
                args: vec![],
            },
            AppLauncherItem {
                id: "notepad".into(),
                name: "Notes".into(),
                icon: "TXT".into(),
                command: "notepad.exe".into(),
                args: vec![],
            },
            AppLauncherItem {
                id: "taskmgr".into(),
                name: "Task Mgr".into(),
                icon: "SYS".into(),
                command: "taskmgr.exe".into(),
                args: vec![],
            },
        ]
    }
    #[cfg(not(target_os = "windows"))]
    {
        vec![
            AppLauncherItem {
                id: "terminal".into(),
                name: "Terminal".into(),
                icon: ">_".into(),
                command: "x-terminal-emulator".into(),
                args: vec![],
            },
            AppLauncherItem {
                id: "files".into(),
                name: "Files".into(),
                icon: "DIR".into(),
                command: "xdg-open".into(),
                args: vec![".".into()],
            },
            AppLauncherItem {
                id: "browser".into(),
                name: "Browser".into(),
                icon: "WEB".into(),
                command: "xdg-open".into(),
                args: vec!["https://".into()],
            },
            AppLauncherItem {
                id: "calc".into(),
                name: "Calc".into(),
                icon: "+/-".into(),
                command: "gnome-calculator".into(),
                args: vec![],
            },
            AppLauncherItem {
                id: "editor".into(),
                name: "Notes".into(),
                icon: "TXT".into(),
                command: "xed".into(),
                args: vec![],
            },
            AppLauncherItem {
                id: "monitor".into(),
                name: "Monitor".into(),
                icon: "SYS".into(),
                command: "gnome-system-monitor".into(),
                args: vec![],
            },
        ]
    }
}

fn default_reminders() -> Vec<InGameReminder> {
    vec![
        InGameReminder {
            id: "hydrate".into(),
            title: "Hydrate — take a sip of water".into(),
            interval_minutes: 30,
            enabled: true,
        },
        InGameReminder {
            id: "posture".into(),
            title: "Posture check — relax your shoulders".into(),
            interval_minutes: 45,
            enabled: true,
        },
        InGameReminder {
            id: "eyes".into(),
            title: "20-20-20 eye break — look 20ft away for 20s".into(),
            interval_minutes: 20,
            enabled: false,
        },
    ]
}

pub fn data_dir() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("skar");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn cache_dir() -> PathBuf {
    let base = dirs::cache_dir().unwrap_or_else(data_dir);
    let dir = base.join("skar");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn config_path() -> PathBuf {
    data_dir().join("config.json")
}

impl AppConfig {
    /// Whether anything on screen can show lyrics.
    pub fn wants_lyrics(&self) -> bool {
        self.show_lyrics || self.compact_media_text == MediaText::Lyrics
    }

    pub fn load() -> Self {
        match fs::read_to_string(config_path()) {
            Ok(raw) => match serde_json::from_str::<AppConfig>(&raw) {
                Ok(mut cfg) => {
                    cfg.widgets.migrate();
                    cfg
                }
                Err(_) => Self::default(),
            },
            Err(err) => Self {
                setup_done: err.kind() != std::io::ErrorKind::NotFound,
                ..Self::default()
            },
        }
    }

    pub fn save(&self) {
        let path = config_path();
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combines_legacy_tab_settings_and_prefers_an_explicit_widgets_value() {
        for (json, enabled) in [
            (r#"{"perf":false,"focus":false}"#, false),
            (r#"{"perf":true,"focus":false}"#, true),
            (r#"{"perf":false,"focus":true}"#, true),
            (r#"{"perf":false}"#, true),
            (r#"{"widgets":false,"perf":true,"focus":true}"#, false),
            (r#"{"widgets":true,"perf":false,"focus":false}"#, true),
        ] {
            let tabs: EnabledTabs = serde_json::from_str(json).unwrap();
            assert_eq!(tabs.widgets, enabled);
            assert!(tabs.media);
        }
        assert_eq!(EnabledTabs::default().enabled_count(), 10);
    }

    #[test]
    fn always_on_top_access_defaults_and_round_trip() {
        let mut config: AppConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(config.hide_function_key, 8);
        assert!(config.browser_auto_hide);
        assert_eq!(config.browser_bar_length, 200.0);
        assert_eq!(config.browser_bar_color, None);
        assert_eq!(config.browser_hover_seconds, 0.5);
        config.browser_bar_length = 126.0;
        config.browser_bar_color = Some([255, 80, 25]);
        config.browser_hover_seconds = 1.2;
        config.browser_auto_hide = false;
        for key in [0, 9] {
            config.hide_function_key = key;
            let saved = serde_json::to_string(&config).unwrap();
            let restored: AppConfig = serde_json::from_str(&saved).unwrap();
            assert_eq!(restored.hide_function_key, key);
            assert!(!restored.browser_auto_hide);
            assert_eq!(restored.browser_bar_length, 126.0);
            assert_eq!(restored.browser_bar_color, Some([255, 80, 25]));
            assert_eq!(restored.browser_hover_seconds, 1.2);
        }
    }

    #[test]
    fn existing_configs_stay_at_the_top_and_skip_setup() {
        let config: AppConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(config.placement, HudPlacement::Top);
        assert!(config.setup_done);
    }

    #[test]
    fn saves_widget_order_and_allows_an_empty_dashboard() {
        let mut config: AppConfig =
            serde_json::from_str(r#"{"enabled_tabs":{"perf":true,"focus":false}}"#).unwrap();
        assert_eq!(
            config.widgets.layout,
            [
                WidgetKind::Performance,
                WidgetKind::Calculator,
                WidgetKind::Ping,
                WidgetKind::FocusTimer,
            ]
        );
        for layout in [vec![WidgetKind::Todo, WidgetKind::Clock], vec![]] {
            config.widgets.layout = layout;
            let serialized = serde_json::to_string(&config).unwrap();
            let restored: AppConfig = serde_json::from_str(&serialized).unwrap();
            assert_eq!(restored.widgets.layout, config.widgets.layout);
        }
    }

    #[test]
    fn saves_ping_ip_and_defaults_for_existing_widget_configs() {
        let mut config: AppConfig =
            serde_json::from_str(r#"{"widgets":{"layout":["ping"]}}"#).unwrap();
        assert_eq!(config.widgets.ping_target.to_string(), "1.1.1.1");
        config.widgets.ping_target = "2001:db8::1".parse().unwrap();
        let serialized = serde_json::to_string(&config).unwrap();
        let restored: AppConfig = serde_json::from_str(&serialized).unwrap();
        assert_eq!(restored.widgets.ping_target, config.widgets.ping_target);
    }

    #[test]
    fn old_world_clock_moves_to_the_list() {
        let mut old: WidgetConfig = serde_json::from_str(
            r#"{"world_clock_offset_minutes":330,"world_clock_label":"Delhi"}"#,
        )
        .unwrap();
        old.migrate();
        assert_eq!(old.world_clocks[0].label, "Delhi");
        assert_eq!(old.world_clocks[0].zone, "UTC+05:30");
        // Removing it must not bring it back.
        old.world_clocks.clear();
        let mut saved: WidgetConfig =
            serde_json::from_str(&serde_json::to_string(&old).unwrap()).unwrap();
        saved.migrate();
        assert!(saved.world_clocks.is_empty());
    }
}
