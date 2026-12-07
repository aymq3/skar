use serde::{Deserialize, Serialize};
use std::fs;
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
            MediaRightSlot::Weather => "Temp",
            MediaRightSlot::Battery => "Bat",
            MediaRightSlot::Off => "Off",
        }
    }
}

fn default_media_right() -> MediaRightSlot {
    MediaRightSlot::Visualizer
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct EnabledTabs {
    #[serde(default = "default_true")]
    pub media: bool,
    #[serde(default = "default_true")]
    pub shelf: bool,
    #[serde(default = "default_true")]
    pub clipboard: bool,
    #[serde(default = "default_true")]
    pub perf: bool,
    #[serde(default = "default_true")]
    pub focus: bool,
    #[serde(default = "default_true")]
    pub launcher: bool,
    #[serde(default = "default_true")]
    pub downloads: bool,
    #[serde(default = "default_true")]
    pub agents: bool,
    #[serde(default = "default_true")]
    pub notifications: bool,
}

impl Default for EnabledTabs {
    fn default() -> Self {
        Self {
            media: true,
            shelf: true,
            clipboard: true,
            perf: true,
            focus: true,
            launcher: true,
            downloads: true,
            agents: true,
            notifications: true,
        }
    }
}

impl EnabledTabs {
    pub fn is_enabled(&self, tab: crate::state::HudTab) -> bool {
        match tab {
            crate::state::HudTab::Media => self.media,
            crate::state::HudTab::Shelf => self.shelf,
            crate::state::HudTab::Clipboard => self.clipboard,
            crate::state::HudTab::Perf => self.perf,
            crate::state::HudTab::Focus => self.focus,
            crate::state::HudTab::Launcher => self.launcher,
            crate::state::HudTab::Downloads => self.downloads,
            crate::state::HudTab::Agents => self.agents,
            crate::state::HudTab::Notifications => self.notifications,
            crate::state::HudTab::Settings => false,
        }
    }

    pub fn first_enabled(&self) -> Option<crate::state::HudTab> {
        [
            crate::state::HudTab::Media,
            crate::state::HudTab::Shelf,
            crate::state::HudTab::Clipboard,
            crate::state::HudTab::Perf,
            crate::state::HudTab::Focus,
            crate::state::HudTab::Launcher,
            crate::state::HudTab::Downloads,
            crate::state::HudTab::Agents,
            crate::state::HudTab::Notifications,
        ]
        .into_iter()
        .find(|&t| self.is_enabled(t))
    }

    pub fn all_enabled(&self) -> bool {
        self.enabled_count() == 9
    }

    pub fn enabled_count(&self) -> usize {
        [
            self.media,
            self.shelf,
            self.clipboard,
            self.perf,
            self.focus,
            self.launcher,
            self.downloads,
            self.agents,
            self.notifications,
        ]
        .into_iter()
        .filter(|&b| b)
        .count()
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub theme: ThemeKind,
    pub pastel_palette: PastelPalette,
    #[serde(default)]
    pub custom_theme: CustomThemeColors,
    pub shape: HudShape,
    pub hover_expand: bool,
    pub pin_open: bool,
    pub show_perf_strip_in_compact: bool,
    pub fullscreen_overlay_mode: bool,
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
    #[serde(default)]
    pub us_date_format: bool,
    #[serde(default = "default_true")]
    pub media_ambient_color: bool,
    #[serde(default = "default_media_blur_pct")]
    pub media_blur_pct: f32,
    #[serde(default = "default_true")]
    pub show_lyrics: bool,
    #[serde(default)]
    pub settings_light_mode: bool,
    #[serde(default)]
    pub enabled_tabs: EnabledTabs,
    pub launchers: Vec<AppLauncherItem>,
    pub reminders: Vec<InGameReminder>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: ThemeKind::Black,
            pastel_palette: PastelPalette::Lavender,
            custom_theme: CustomThemeColors::default(),
            shape: HudShape::Notch,
            hover_expand: true,
            pin_open: false,
            show_perf_strip_in_compact: false,
            fullscreen_overlay_mode: true,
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
            us_date_format: false,
            media_ambient_color: true,
            media_blur_pct: 80.0,
            show_lyrics: true,
            settings_light_mode: false,
            enabled_tabs: EnabledTabs::default(),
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
    pub fn load() -> Self {
        let path = config_path();
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(cfg) = serde_json::from_str::<AppConfig>(&raw) {
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        let path = config_path();
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }
}
