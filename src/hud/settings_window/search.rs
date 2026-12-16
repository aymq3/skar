use super::SettingsSection;
use crate::config::{AppConfig, HudShape, ThemeKind};

#[cfg(target_os = "windows")]
const SHORTCUT_LABEL: &str = "Start menu shortcut";
#[cfg(not(target_os = "windows"))]
const SHORTCUT_LABEL: &str = "Application menu shortcut";

pub(super) struct SettingMeta {
    pub(super) id: &'static str,
    pub(super) title: &'static str,
    pub(super) section: SettingsSection,
    pub(super) keywords: &'static str,
}

pub(super) static SEARCH_INDEX: &[SettingMeta] = &[
    // Look ("Appearance")
    SettingMeta {
        id: "theme",
        title: "Theme",
        section: SettingsSection::Look,
        keywords: "theme appearance color dark light black liquid glass midnight nord sakura pastel custom preview",
    },
    SettingMeta {
        id: "pastel_palette",
        title: "Pastel palette",
        section: SettingsSection::Look,
        keywords: "pastel palette lavender peach mint sky",
    },
    SettingMeta {
        id: "glass_frost",
        title: "Glass frost",
        section: SettingsSection::Look,
        keywords: "liquid glass frost blur intensity",
    },
    SettingMeta {
        id: "glass_opacity",
        title: "Glass tint opacity",
        section: SettingsSection::Look,
        keywords: "liquid glass tint opacity scrim density",
    },
    SettingMeta {
        id: "custom_colors",
        title: "Custom colors",
        section: SettingsSection::Look,
        keywords: "custom colors background surface accent primary text secondary",
    },
    SettingMeta {
        id: "custom_light",
        title: "Light background mode",
        section: SettingsSection::Look,
        keywords: "custom light background mode contrast",
    },
    SettingMeta {
        id: "settings_light",
        title: "Color mode",
        section: SettingsSection::Look,
        keywords: "settings window appearance light dark mode theme",
    },
    SettingMeta {
        id: "reduce_motion",
        title: "Reduce motion",
        section: SettingsSection::Look,
        keywords: "motion animation transition fade accessibility",
    },
    // Position ("Position & size")
    SettingMeta {
        id: "placement",
        title: "Placement",
        section: SettingsSection::Position,
        keywords: "placement position edge corner top bottom left right screen",
    },
    SettingMeta {
        id: "shape",
        title: "Shape",
        section: SettingsSection::Position,
        keywords: "shape notch floating island",
    },
    SettingMeta {
        id: "top_margin",
        title: "Edge margin",
        section: SettingsSection::Position,
        keywords: "edge top margin offset spacing floating island",
    },
    SettingMeta {
        id: "display_mode",
        title: "Display",
        section: SettingsSection::Position,
        keywords: "display monitor screen primary follow cursor all monitors multi-monitor",
    },
    SettingMeta {
        id: "idle_width",
        title: "Length",
        section: SettingsSection::Position,
        keywords: "idle width length collapsed bar size px",
    },
    SettingMeta {
        id: "idle_height",
        title: "Thickness",
        section: SettingsSection::Position,
        keywords: "idle height thickness collapsed bar size px",
    },
    // Bar ("Collapsed bar")
    SettingMeta {
        id: "compact_left",
        title: "Left slot",
        section: SettingsSection::Bar,
        keywords: "left slot time date weather battery off collapsed bar",
    },
    SettingMeta {
        id: "compact_right",
        title: "Right slot",
        section: SettingsSection::Bar,
        keywords: "right slot time date weather battery off collapsed bar",
    },
    SettingMeta {
        id: "us_date_format",
        title: "American date format",
        section: SettingsSection::Bar,
        keywords: "american date format us month day",
    },
    SettingMeta {
        id: "compact_media_text",
        title: "Playing text",
        section: SettingsSection::Bar,
        keywords: "playing text title lyrics collapsed notch karaoke words",
    },
    SettingMeta {
        id: "compact_lyrics_words",
        title: "Words at a time",
        section: SettingsSection::Bar,
        keywords: "lyrics words group collapsed notch",
    },
    SettingMeta {
        id: "compact_media_right",
        title: "Playing right slot",
        section: SettingsSection::Bar,
        keywords: "playing right slot eq time date temp battery off visualizer",
    },
    SettingMeta {
        id: "show_perf_strip",
        title: "Show telemetry strip in collapsed bar",
        section: SettingsSection::Bar,
        keywords: "telemetry strip collapsed bar fps cpu gpu ram performance system stats",
    },
    // Opening ("Opening & hiding")
    SettingMeta {
        id: "hover_expand",
        title: "Open on",
        section: SettingsSection::Opening,
        keywords: "hover expand interaction auto click only open",
    },
    SettingMeta {
        id: "hover_delay_ms",
        title: "Hover delay",
        section: SettingsSection::Opening,
        keywords: "hover delay dwell ms milliseconds open expand",
    },
    SettingMeta {
        id: "pin_open",
        title: "Pin expanded",
        section: SettingsSection::Opening,
        keywords: "pin expanded keep open",
    },
    SettingMeta {
        id: "fullscreen_overlay",
        title: "Always on top",
        section: SettingsSection::Opening,
        keywords: "always on top fullscreen overlay float",
    },
    SettingMeta {
        id: "hide_function_key",
        title: "Hold to hide",
        section: SettingsSection::Opening,
        keywords: "always on top hide shortcut keybind hotkey F8 temporary",
    },
    SettingMeta {
        id: "double_click_hides",
        title: "Double-click to hide",
        section: SettingsSection::Opening,
        keywords: "double click hide toggle hud tray",
    },
    SettingMeta {
        id: "browser_auto_hide",
        title: "Hide over maximized browsers",
        section: SettingsSection::Opening,
        keywords: "always on top browser tabs chrome firefox edge hover delay slim bar",
    },
    SettingMeta {
        id: "browser_bar_length",
        title: "Bar length",
        section: SettingsSection::Opening,
        keywords: "browser slim strip notch width size",
    },
    SettingMeta {
        id: "browser_bar_color",
        title: "Bar color",
        section: SettingsSection::Opening,
        keywords: "browser slim strip notch colour accent",
    },
    SettingMeta {
        id: "browser_hover_seconds",
        title: "Reveal delay",
        section: SettingsSection::Opening,
        keywords: "browser slim bar hover seconds wait timer",
    },
    // System ("System")
    SettingMeta {
        id: "language",
        title: "App language",
        section: SettingsSection::System,
        keywords: "language locale español 中文 deutsch 日本語 français português العربية русский हिन्दी english",
    },
    SettingMeta {
        id: "autostart",
        title: "Launch on login",
        section: SettingsSection::System,
        keywords: "launch login autostart startup boot",
    },
    SettingMeta {
        id: "report_problem",
        title: "Report a problem",
        section: SettingsSection::System,
        keywords: "help report problem bug logs zip diagnostics support",
    },
    SettingMeta {
        id: "run_setup",
        title: "Run setup again",
        section: SettingsSection::System,
        keywords: "help setup wizard first run welcome onboarding",
    },
    #[cfg(target_os = "linux")]
    SettingMeta {
        id: "linux_tools",
        title: "Linux tools",
        section: SettingsSection::System,
        keywords: "help dependencies missing packages install playerctl xdotool wmctrl ffmpeg tesseract",
    },
    SettingMeta {
        id: "shortcut_install",
        title: SHORTCUT_LABEL,
        section: SettingsSection::System,
        keywords: "shortcut install start menu application menu launcher",
    },
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    SettingMeta {
        id: "interface_sounds",
        title: "Interface sounds",
        section: SettingsSection::System,
        keywords: "audio sound feedback click chime",
    },
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    SettingMeta {
        id: "controller_haptics",
        title: "Controller vibration",
        section: SettingsSection::System,
        keywords: "haptics controller gamepad vibration xinput feedback",
    },
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    SettingMeta {
        id: "alt_tab",
        title: "Alt+Tab switcher",
        section: SettingsSection::System,
        keywords: "windows task switcher alt tab ring fan flip 3d experimental wip",
    },
    // Media ("Media")
    SettingMeta {
        id: "tab_media",
        title: "Media",
        section: SettingsSection::Media,
        keywords: "media now playing album art lyrics tab module",
    },
    SettingMeta {
        id: "media_ambient_color",
        title: "Dynamic colors from album art",
        section: SettingsSection::Media,
        keywords: "dynamic colors album art ambient tint media",
    },
    SettingMeta {
        id: "media_blur_pct",
        title: "Backdrop blur",
        section: SettingsSection::Media,
        keywords: "backdrop blur media album art",
    },
    SettingMeta {
        id: "show_lyrics",
        title: "Show synced lyrics",
        section: SettingsSection::Media,
        keywords: "lyrics synced music media",
    },
    SettingMeta {
        id: "media_player_filter",
        title: "Hidden players",
        section: SettingsSection::Media,
        keywords: "hidden players filter ignore mute block media app browser",
    },
    // Controls ("Controls")
    SettingMeta {
        id: "tab_controls",
        title: "Controls",
        section: SettingsSection::Controls,
        keywords: "controls volume brightness wifi bluetooth dark mode keep awake screen off tab module",
    },
    SettingMeta {
        id: "osd_enabled",
        title: "Volume & brightness OSD",
        section: SettingsSection::Controls,
        keywords: "osd volume mute brightness indicator notch overlay",
    },
    SettingMeta {
        id: "hide_system_osd",
        title: "Hide system pop-up",
        section: SettingsSection::Controls,
        keywords: "osd volume brightness system popup flyout notification xfce windows disable",
    },
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    SettingMeta {
        id: "mic_shortcut",
        title: "Mute shortcut",
        section: SettingsSection::Controls,
        keywords: "microphone mic mute toggle shortcut hotkey keybind ctrl alt m",
    },
    // Capture ("Capture & recording")
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    SettingMeta {
        id: "capture_shortcut",
        title: "Screen capture shortcut",
        section: SettingsSection::Capture,
        keywords: "screenshot capture print screen shortcut hotkey keybind",
    },
    SettingMeta {
        id: "capture_save_without_asking",
        title: "Save screenshots without asking",
        section: SettingsSection::Capture,
        keywords: "screenshot capture save auto",
    },
    SettingMeta {
        id: "capture_folder",
        title: "Screenshot folder",
        section: SettingsSection::Capture,
        keywords: "screenshot capture folder directory path",
    },
    SettingMeta {
        id: "tab_recording",
        title: "Recording tab",
        section: SettingsSection::Capture,
        keywords: "recording record screen video capture ffmpeg tab module",
    },
    SettingMeta {
        id: "recording_folder",
        title: "Recordings folder",
        section: SettingsSection::Capture,
        keywords: "recording record screen video save folder directory path location",
    },
    SettingMeta {
        id: "record_system_sound",
        title: "Record system sound",
        section: SettingsSection::Capture,
        keywords: "recording audio system sound desktop wasapi windows pipewire pulseaudio linux",
    },
    SettingMeta {
        id: "record_microphone",
        title: "Record microphone",
        section: SettingsSection::Capture,
        keywords: "recording audio microphone mic voice windows linux",
    },
    // Files ("Files & clipboard")
    SettingMeta {
        id: "tab_shelf",
        title: "File shelf tab",
        section: SettingsSection::Files,
        keywords: "file shelf drag drop tray wifi qr tab module",
    },
    SettingMeta {
        id: "tab_downloads",
        title: "Downloads tab",
        section: SettingsSection::Files,
        keywords: "downloads browser files tab module",
    },
    SettingMeta {
        id: "tab_clipboard",
        title: "Clipboard tab",
        section: SettingsSection::Files,
        keywords: "clipboard history pinning tab module",
    },
    SettingMeta {
        id: "cmd_pause",
        title: "Pause history",
        section: SettingsSection::Files,
        keywords: "command palette clipboard history pause capture",
    },
    SettingMeta {
        id: "cmd_clip_limit",
        title: "Unpinned clipboard items",
        section: SettingsSection::Files,
        keywords: "command palette clipboard limit items history",
    },
    // Widgets ("Widgets")
    SettingMeta {
        id: "tab_widgets",
        title: "Widgets",
        section: SettingsSection::Widgets,
        keywords: "widgets performance perf telemetry focus weather timer clock calculator ping tab module",
    },
    SettingMeta {
        id: "widget_layout",
        title: "Dashboard widgets",
        section: SettingsSection::Widgets,
        keywords: "customize add remove reorder arrange widget cards dashboard clock calculator calendar disks network timer drag",
    },
    SettingMeta {
        id: "weather_city",
        title: "Weather location",
        section: SettingsSection::Widgets,
        keywords: "weather location city region forecast conditions",
    },
    SettingMeta {
        id: "weather_fahrenheit",
        title: "Use Fahrenheit (°F)",
        section: SettingsSection::Widgets,
        keywords: "fahrenheit celsius weather temperature units",
    },
    SettingMeta {
        id: "world_clocks",
        title: "World clock cities",
        section: SettingsSection::Widgets,
        keywords: "city timezone time zone utc offset",
    },
    SettingMeta {
        id: "calendars",
        title: "Calendars",
        section: SettingsSection::Widgets,
        keywords: "ics ical webcal events google outlook agenda month",
    },
    SettingMeta {
        id: "focus_presets",
        title: "Focus timer presets",
        section: SettingsSection::Widgets,
        keywords: "focus timer presets pomodoro classic deep sprint",
    },
    SettingMeta {
        id: "ping_target",
        title: "Ping target",
        section: SettingsSection::Widgets,
        keywords: "ping ip address ipv4 ipv6 latency jitter packet loss",
    },
    SettingMeta {
        id: "perf_cpu",
        title: "CPU",
        section: SettingsSection::Widgets,
        keywords: "cpu processor hardware telemetry",
    },
    SettingMeta {
        id: "perf_gpu",
        title: "GPU",
        section: SettingsSection::Widgets,
        keywords: "gpu graphics card hardware telemetry",
    },
    // Tabs
    SettingMeta {
        id: "hud_tabs",
        title: "Tabs",
        section: SettingsSection::Tabs,
        keywords: "show hide enable disable hud tabs media controls shelf clipboard widgets downloads recording agents notifications",
    },
    SettingMeta {
        id: "commands",
        title: "Open palette",
        section: SettingsSection::Commands,
        keywords: "command palette launcher hotkey search files apps clipboard snippets emoji calculator windows tabs desktops fonts audio volume scripts dictation ai chat ollama quicklinks",
    },
    SettingMeta {
        id: "cmd_dense",
        title: "Compact rows",
        section: SettingsSection::Commands,
        keywords: "command palette compact dense rows spacing",
    },
    SettingMeta {
        id: "cmd_blur",
        title: "Dismiss when focus changes",
        section: SettingsSection::Commands,
        keywords: "command palette close blur focus dismiss",
    },
    SettingMeta {
        id: "cmd_math",
        title: "Remember copied calculations",
        section: SettingsSection::Commands,
        keywords: "command palette calculator math history copied",
    },
    SettingMeta {
        id: "cmd_fuzzy",
        title: "Fuzzy matching",
        section: SettingsSection::Commands,
        keywords: "command palette fuzzy search matching initials",
    },
    #[cfg(any(windows, target_os = "linux"))]
    SettingMeta {
        id: "cmd_paste",
        title: "Paste into previous app",
        section: SettingsSection::Commands,
        keywords: "command palette paste snippets emoji clips dictation",
    },
    SettingMeta {
        id: "cmd_rows",
        title: "Visible results",
        section: SettingsSection::Commands,
        keywords: "command palette visible results rows count",
    },
    SettingMeta {
        id: "cmd_volume",
        title: "Volume command step",
        section: SettingsSection::Commands,
        keywords: "command palette volume step audio",
    },
    SettingMeta {
        id: "cmd_precision",
        title: "Calculator decimal places",
        section: SettingsSection::Commands,
        keywords: "command palette calculator precision decimal places",
    },
    SettingMeta {
        id: "cmd_depth",
        title: "Subfolder depth",
        section: SettingsSection::Commands,
        keywords: "command palette file search subfolder depth",
    },
    SettingMeta {
        id: "cmd_rootfiles",
        title: "Show files in main search",
        section: SettingsSection::Commands,
        keywords: "command palette files root main search",
    },
    // Agents ("AI agents")
    SettingMeta {
        id: "tab_agents",
        title: "AI agents",
        section: SettingsSection::Agents,
        keywords: "ai agents claude codex gemini opencode aider grok cursor windsurf copilot cline goose t3code antigravity agy harness status tab module",
    },
    SettingMeta {
        id: "agent_hooks",
        title: "Agent connections",
        section: SettingsSection::Agents,
        keywords: "connect disconnect hooks ai agents claude code antigravity agy codex grok cursor copilot gemini status",
    },
    // Notifications ("Notifications")
    SettingMeta {
        id: "tab_notifications",
        title: "Notifications",
        section: SettingsSection::Notifications,
        keywords: "notifications alerts os feed tab module",
    },
    SettingMeta {
        id: "dnd",
        title: "Do Not Disturb",
        section: SettingsSection::Notifications,
        keywords: "do not disturb dnd notifications mute",
    },
    SettingMeta {
        id: "notification_history",
        title: "Notification history",
        section: SettingsSection::Notifications,
        keywords: "notification history stored unread clear all",
    },
    SettingMeta {
        id: "in_game_reminders",
        title: "Add reminder",
        section: SettingsSection::Notifications,
        keywords: "reminders recurring repeating hydrate posture gaming intervals",
    },
];

/// Settings that contain every word of `query`, the closest titles first.
pub(super) fn search_settings(query: &str) -> Vec<&'static SettingMeta> {
    let words: Vec<&str> = query.split_whitespace().collect();
    let mut matches: Vec<(u8, &'static SettingMeta)> = SEARCH_INDEX
        .iter()
        .filter_map(|meta| {
            let title = crate::i18n::translated(meta.title).to_lowercase();
            let section = meta.section.search_label().to_lowercase();
            let found = words.iter().all(|word| {
                title.contains(word)
                    || meta.title.to_lowercase().contains(word)
                    || meta.keywords.to_lowercase().contains(word)
                    || section.contains(word)
            });
            let rank = if title.starts_with(query) {
                0
            } else if words.iter().all(|word| title.contains(word)) {
                1
            } else {
                2
            };
            found.then_some((rank, meta))
        })
        .collect();
    matches.sort_by_key(|(rank, _)| *rank);
    matches.into_iter().map(|(_, meta)| meta).collect()
}

/// Some rows only show while another setting is on; search then leads to that setting.
pub(super) fn visible_row(id: &'static str, config: &AppConfig) -> &'static str {
    let (shown, parent) = match id {
        "pastel_palette" => (config.theme == ThemeKind::Pastel, "theme"),
        "glass_frost" | "glass_opacity" => (config.theme == ThemeKind::LiquidGlass, "theme"),
        "custom_colors" | "custom_light" => (config.theme == ThemeKind::Custom, "theme"),
        "hover_delay_ms" => (
            config.hover_expand && !config.open_on_click_only,
            "hover_expand",
        ),
        "top_margin" => (config.shape == HudShape::FloatingIsland, "shape"),
        "browser_bar_length" | "browser_bar_color" | "browser_hover_seconds" => {
            (config.browser_auto_hide, "browser_auto_hide")
        }
        "media_blur_pct" => (config.media_ambient_color, "media_ambient_color"),
        "compact_lyrics_words" => (
            config.compact_media_text == crate::config::MediaText::Lyrics,
            "compact_media_text",
        ),
        _ => (true, id),
    };
    if shown {
        id
    } else {
        parent
    }
}

#[cfg(test)]
mod tests {
    use super::{search_settings, visible_row, AppConfig, HudShape, SEARCH_INDEX};
    use std::collections::HashSet;

    #[test]
    fn search_matches_every_word_and_puts_titles_first() {
        let ids = |query| -> Vec<&str> { search_settings(query).iter().map(|m| m.id).collect() };
        assert!(ids("bar browser color").contains(&"browser_bar_color"));
        assert_eq!(ids("theme")[0], "theme");
        assert_eq!(ids("hover delay")[0], "hover_delay_ms");
        assert!(ids("hover zzz").is_empty());
    }

    #[test]
    fn search_leads_to_the_setting_that_reveals_a_hidden_row() {
        let mut config = AppConfig::default();
        assert_eq!(visible_row("top_margin", &config), "shape");
        config.shape = HudShape::FloatingIsland;
        assert_eq!(visible_row("top_margin", &config), "top_margin");
        assert_eq!(visible_row("dnd", &config), "dnd");
    }

    #[test]
    fn search_index_covers_all_setting_rows_without_duplicates() {
        let mut seen = HashSet::new();
        for meta in SEARCH_INDEX {
            assert!(
                seen.insert(meta.id),
                "duplicate SEARCH_INDEX id: {}",
                meta.id
            );
        }

        const SETTING_KEYS: &[&str] = &[
            // Look
            "theme",
            "pastel_palette",
            "glass_frost",
            "glass_opacity",
            "custom_colors",
            "custom_light",
            "settings_light",
            "reduce_motion",
            // Position
            "placement",
            "shape",
            "top_margin",
            "display_mode",
            "idle_width",
            "idle_height",
            // Bar
            "compact_left",
            "compact_right",
            "us_date_format",
            "compact_media_text",
            "compact_lyrics_words",
            "compact_media_right",
            "show_perf_strip",
            // Opening
            "hover_expand",
            "hover_delay_ms",
            "pin_open",
            "fullscreen_overlay",
            "hide_function_key",
            "double_click_hides",
            "browser_auto_hide",
            "browser_bar_length",
            "browser_bar_color",
            "browser_hover_seconds",
            // System
            "language",
            "autostart",
            "shortcut_install",
            "report_problem",
            "run_setup",
            #[cfg(target_os = "linux")]
            "linux_tools",
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            "interface_sounds",
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            "controller_haptics",
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            "alt_tab",
            // Media
            "tab_media",
            "media_ambient_color",
            "media_blur_pct",
            "show_lyrics",
            "media_player_filter",
            // Controls
            "tab_controls",
            "osd_enabled",
            "hide_system_osd",
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            "mic_shortcut",
            // Capture
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            "capture_shortcut",
            "capture_save_without_asking",
            "capture_folder",
            "tab_recording",
            "recording_folder",
            "record_system_sound",
            "record_microphone",
            // Files
            "tab_shelf",
            "tab_downloads",
            // Clipboard
            "tab_clipboard",
            "cmd_pause",
            "cmd_clip_limit",
            // Widgets
            "tab_widgets",
            "widget_layout",
            "weather_city",
            "weather_fahrenheit",
            "world_clocks",
            "calendars",
            "focus_presets",
            "ping_target",
            "perf_cpu",
            "perf_gpu",
            // Commands
            "hud_tabs",
            "commands",
            "cmd_dense",
            "cmd_blur",
            "cmd_math",
            "cmd_fuzzy",
            #[cfg(any(windows, target_os = "linux"))]
            "cmd_paste",
            "cmd_rows",
            "cmd_volume",
            "cmd_precision",
            "cmd_depth",
            "cmd_rootfiles",
            // Agents
            "tab_agents",
            "agent_hooks",
            // Notifications
            "tab_notifications",
            "dnd",
            "notification_history",
            "in_game_reminders",
        ];

        for key in SETTING_KEYS {
            assert!(
                SEARCH_INDEX.iter().any(|meta| meta.id == *key),
                "missing SEARCH_INDEX entry for setting key: {key}"
            );
        }
    }
}
