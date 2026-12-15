use crate::config::{
    AppConfig, DisplayMode, EnabledTabs, HudShape, InGameReminder, MediaRightSlot, MediaText, NotchSlot, PastelPalette,
    ThemeKind, WidgetKind,
};
use crate::hud::icons::{paint_icon, Icon};
use crate::hud::{access, widgets};
use crate::platform;
use crate::services::{lyrics, weather};
use crate::state::{AppStateHandle, FocusPhase, SharedState};
use crate::theme::{font_medium, font_semibold, rich_medium, rich_semibold, ThemePalette};
use egui::{
    Align, Align2, Color32, CornerRadius, Frame, Id, LayerId, Layout, Order, Pos2, Rect, Response,
    RichText, Sense, Stroke, StrokeKind, Ui, Vec2, ViewportBuilder, ViewportCommand, ViewportId,
};
use std::net::IpAddr;
use std::time::Instant;

const SIDEBAR_WIDTH: f32 = 216.0;
const SIDEBAR_FOOTER_HEIGHT: f32 = 112.0;
const ACCENT: Color32 = Color32::from_rgb(35, 131, 226);

#[cfg(target_os = "windows")]
const SHORTCUT_LABEL: &str = "Start Menu Shortcut";
#[cfg(not(target_os = "windows"))]
const SHORTCUT_LABEL: &str = "Application Menu Shortcut";

const PREFERENCE_SECTIONS: &[SettingsSection] =
    &[SettingsSection::Appearance, SettingsSection::Behavior];
const MODULE_SECTIONS: &[SettingsSection] = &[
    SettingsSection::Tabs,
    SettingsSection::Agents,
    SettingsSection::Commands,
    SettingsSection::MediaWeather,
    SettingsSection::PerfFocus,
];
const SYSTEM_SECTIONS: &[SettingsSection] = &[SettingsSection::NotificationsShortcuts];

#[derive(Default, Clone, Copy, PartialEq, Eq, Hash)]
enum SettingsSection {
    #[default]
    Appearance,
    Behavior,
    Tabs,
    Agents,
    Commands,
    MediaWeather,
    PerfFocus,
    NotificationsShortcuts,
}

impl SettingsSection {
    fn label(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Behavior => "Behavior",
            Self::Tabs => "Tabs",
            Self::Agents => "Agent Connections",
            Self::Commands => "Command Palette",
            Self::MediaWeather => "Media & Weather",
            Self::PerfFocus => "Widgets & Reminders",
            Self::NotificationsShortcuts => "Notifications & Shortcuts",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Appearance => Icon::Palette,
            Self::Behavior => Icon::Sliders,
            Self::Tabs => Icon::Grid,
            Self::Agents => Icon::Terminal,
            Self::Commands => Icon::Search,
            Self::MediaWeather => Icon::Music,
            Self::PerfFocus => Icon::Dashboard,
            Self::NotificationsShortcuts => Icon::Bell,
        }
    }

    fn group(self) -> &'static str {
        match self {
            Self::Appearance | Self::Behavior => "Preferences",
            Self::Tabs
            | Self::Agents
            | Self::Commands
            | Self::MediaWeather
            | Self::PerfFocus => "Modules",
            Self::NotificationsShortcuts => "System",
        }
    }
}

struct SettingMeta {
    id: &'static str,
    title: &'static str,
    section: SettingsSection,
    keywords: &'static str,
}

static SEARCH_INDEX: &[SettingMeta] = &[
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
    SettingMeta {
        id: "cmd_pause",
        title: "Pause clipboard history",
        section: SettingsSection::Commands,
        keywords: "command palette clipboard history pause capture",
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
        title: "Volume key presses per step",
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
        id: "cmd_clip_limit",
        title: "Unpinned clipboard items",
        section: SettingsSection::Commands,
        keywords: "command palette clipboard limit items history",
    },
    SettingMeta {
        id: "cmd_rootfiles",
        title: "Show files in main search",
        section: SettingsSection::Commands,
        keywords: "command palette files root main search",
    },
    SettingMeta {
        id: "theme",
        title: "Theme",
        section: SettingsSection::Appearance,
        keywords: "theme appearance color dark light black liquid glass midnight nord sakura pastel custom preview",
    },
    SettingMeta {
        id: "pastel_palette",
        title: "Pastel palette",
        section: SettingsSection::Appearance,
        keywords: "pastel palette lavender peach mint sky",
    },
    SettingMeta {
        id: "glass_frost",
        title: "Glass frost",
        section: SettingsSection::Appearance,
        keywords: "liquid glass frost blur intensity",
    },
    SettingMeta {
        id: "glass_opacity",
        title: "Glass tint opacity",
        section: SettingsSection::Appearance,
        keywords: "liquid glass tint opacity scrim density",
    },
    SettingMeta {
        id: "custom_colors",
        title: "Custom colors",
        section: SettingsSection::Appearance,
        keywords: "custom colors background surface accent primary text secondary",
    },
    SettingMeta {
        id: "custom_light",
        title: "Light background mode",
        section: SettingsSection::Appearance,
        keywords: "custom light background mode contrast",
    },
    SettingMeta {
        id: "shape",
        title: "Shape",
        section: SettingsSection::Appearance,
        keywords: "shape notch floating island",
    },
    SettingMeta {
        id: "top_margin",
        title: "Top margin",
        section: SettingsSection::Appearance,
        keywords: "top margin offset spacing floating island",
    },
    SettingMeta {
        id: "display_mode",
        title: "Display",
        section: SettingsSection::Appearance,
        keywords: "display monitor screen primary follow cursor multi-monitor",
    },
    SettingMeta {
        id: "idle_width",
        title: "Idle width",
        section: SettingsSection::Appearance,
        keywords: "idle width collapsed bar size px",
    },
    SettingMeta {
        id: "idle_height",
        title: "Idle height",
        section: SettingsSection::Appearance,
        keywords: "idle height collapsed bar size px",
    },
    SettingMeta {
        id: "compact_left",
        title: "Left slot",
        section: SettingsSection::Appearance,
        keywords: "left slot time date weather battery off collapsed bar",
    },
    SettingMeta {
        id: "compact_right",
        title: "Right slot",
        section: SettingsSection::Appearance,
        keywords: "right slot time date weather battery off collapsed bar",
    },
    SettingMeta {
        id: "us_date_format",
        title: "American date format",
        section: SettingsSection::Appearance,
        keywords: "american date format us month day",
    },
    SettingMeta {
        id: "hover_expand",
        title: "Hover to expand",
        section: SettingsSection::Behavior,
        keywords: "hover expand interaction auto",
    },
    SettingMeta {
        id: "open_on_click_only",
        title: "Open on click only",
        section: SettingsSection::Behavior,
        keywords: "open click only hover disable expand",
    },
    SettingMeta {
        id: "hover_delay_ms",
        title: "Hover delay",
        section: SettingsSection::Behavior,
        keywords: "hover delay dwell ms milliseconds open expand",
    },
    SettingMeta {
        id: "double_click_hides",
        title: "Double-click to hide",
        section: SettingsSection::Behavior,
        keywords: "double click hide toggle hud tray",
    },
    SettingMeta {
        id: "pin_open",
        title: "Pin expanded",
        section: SettingsSection::Behavior,
        keywords: "pin expanded keep open",
    },
    SettingMeta {
        id: "reduce_motion",
        title: "Reduce motion",
        section: SettingsSection::Behavior,
        keywords: "motion animation transition fade accessibility",
    },
    SettingMeta {
        id: "osd_enabled",
        title: "Volume & brightness OSD",
        section: SettingsSection::Behavior,
        keywords: "osd volume mute brightness indicator notch overlay",
    },
    SettingMeta {
        id: "hide_system_osd",
        title: "Hide system pop-up",
        section: SettingsSection::Behavior,
        keywords: "osd volume brightness system popup flyout notification xfce windows disable",
    },
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    SettingMeta {
        id: "alt_tab",
        title: "Alt+Tab switcher",
        section: SettingsSection::Behavior,
        keywords: "windows task switcher alt tab ring fan flip 3d experimental wip",
    },
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    SettingMeta {
        id: "interface_sounds",
        title: "Interface sounds",
        section: SettingsSection::Behavior,
        keywords: "audio sound feedback click chime",
    },
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    SettingMeta {
        id: "controller_haptics",
        title: "Controller vibration",
        section: SettingsSection::Behavior,
        keywords: "haptics controller gamepad vibration xinput feedback",
    },
    SettingMeta {
        id: "fullscreen_overlay",
        title: "Always on top",
        section: SettingsSection::Behavior,
        keywords: "always on top fullscreen overlay float",
    },
    SettingMeta {
        id: "hide_function_key",
        title: "Hold to hide",
        section: SettingsSection::Behavior,
        keywords: "always on top hide shortcut keybind hotkey F8 temporary",
    },
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    SettingMeta {
        id: "capture_shortcut",
        title: "Screen capture shortcut",
        section: SettingsSection::Behavior,
        keywords: "screenshot capture print screen shortcut hotkey keybind",
    },
    SettingMeta {
        id: "capture_save_without_asking",
        title: "Save screenshots without asking",
        section: SettingsSection::Behavior,
        keywords: "screenshot capture save auto",
    },
    SettingMeta {
        id: "capture_folder",
        title: "Screenshot folder",
        section: SettingsSection::Behavior,
        keywords: "screenshot capture folder directory path",
    },
    SettingMeta {
        id: "recording_folder",
        title: "Recordings folder",
        section: SettingsSection::Behavior,
        keywords: "recording record screen video save folder directory path location",
    },
    SettingMeta {
        id: "browser_auto_hide",
        title: "Hide over maximized browsers",
        section: SettingsSection::Behavior,
        keywords: "always on top browser tabs chrome firefox edge hover delay slim bar",
    },
    SettingMeta {
        id: "browser_bar_length",
        title: "Bar length",
        section: SettingsSection::Behavior,
        keywords: "browser slim strip notch width size",
    },
    SettingMeta {
        id: "browser_bar_color",
        title: "Bar color",
        section: SettingsSection::Behavior,
        keywords: "browser slim strip notch colour accent",
    },
    SettingMeta {
        id: "browser_hover_seconds",
        title: "Reveal delay",
        section: SettingsSection::Behavior,
        keywords: "browser slim bar hover seconds wait timer",
    },
    SettingMeta {
        id: "autostart",
        title: "Launch on login",
        section: SettingsSection::Behavior,
        keywords: "launch login autostart startup boot",
    },
    SettingMeta {
        id: "shortcut_install",
        title: SHORTCUT_LABEL,
        section: SettingsSection::Behavior,
        keywords: "shortcut install start menu application menu launcher",
    },
    SettingMeta {
        id: "tab_media",
        title: "Media",
        section: SettingsSection::Tabs,
        keywords: "media now playing album art lyrics tab module",
    },
    SettingMeta {
        id: "tab_controls",
        title: "Controls",
        section: SettingsSection::Tabs,
        keywords: "controls volume brightness wifi bluetooth dark mode keep awake screen off tab module",
    },
    SettingMeta {
        id: "tab_shelf",
        title: "File Shelf",
        section: SettingsSection::Tabs,
        keywords: "file shelf drag drop tray wifi qr tab module",
    },
    SettingMeta {
        id: "tab_clipboard",
        title: "Clipboard",
        section: SettingsSection::Tabs,
        keywords: "clipboard history pinning tab module",
    },
    SettingMeta {
        id: "tab_widgets",
        title: "Widgets",
        section: SettingsSection::Tabs,
        keywords: "widgets performance perf telemetry focus weather timer clock calculator ping tab module",
    },
    SettingMeta {
        id: "tab_launcher",
        title: "Launcher",
        section: SettingsSection::Tabs,
        keywords: "launcher apps shortcuts system actions tab module",
    },
    SettingMeta {
        id: "tab_downloads",
        title: "Downloads",
        section: SettingsSection::Tabs,
        keywords: "downloads browser files tab module",
    },
    SettingMeta {
        id: "tab_recording",
        title: "Recording",
        section: SettingsSection::Tabs,
        keywords: "recording record screen video capture ffmpeg tab module",
    },
    SettingMeta {
        id: "tab_agents",
        title: "AI Agents",
        section: SettingsSection::Tabs,
        keywords: "ai agents claude codex gemini opencode aider grok cursor windsurf copilot cline goose t3code antigravity agy harness status tab module",
    },
    SettingMeta {
        id: "agent_hooks",
        title: "Agent connections",
        section: SettingsSection::Agents,
        keywords: "connect disconnect hooks ai agents claude code antigravity agy codex grok cursor copilot gemini status",
    },
    SettingMeta {
        id: "tab_notifications",
        title: "Notifications",
        section: SettingsSection::Tabs,
        keywords: "notifications alerts os feed tab module",
    },
    SettingMeta {
        id: "weather_city",
        title: "Weather location",
        section: SettingsSection::MediaWeather,
        keywords: "weather location city region forecast conditions",
    },
    SettingMeta {
        id: "weather_fahrenheit",
        title: "Use Fahrenheit (°F)",
        section: SettingsSection::MediaWeather,
        keywords: "fahrenheit celsius weather temperature units",
    },
    SettingMeta {
        id: "media_ambient_color",
        title: "Dynamic colors from album art",
        section: SettingsSection::MediaWeather,
        keywords: "dynamic colors album art ambient tint media",
    },
    SettingMeta {
        id: "media_blur_pct",
        title: "Backdrop blur",
        section: SettingsSection::MediaWeather,
        keywords: "backdrop blur media album art",
    },
    SettingMeta {
        id: "show_lyrics",
        title: "Show synced lyrics",
        section: SettingsSection::MediaWeather,
        keywords: "lyrics synced music media",
    },
    SettingMeta {
        id: "compact_media_right",
        title: "Playing right slot",
        section: SettingsSection::MediaWeather,
        keywords: "playing right slot eq time date temp battery off visualizer",
    },
    SettingMeta {
        id: "compact_media_text",
        title: "Playing text",
        section: SettingsSection::MediaWeather,
        keywords: "playing text title lyrics collapsed notch karaoke words",
    },
    SettingMeta {
        id: "compact_lyrics_words",
        title: "Words at a time",
        section: SettingsSection::MediaWeather,
        keywords: "lyrics words group collapsed notch",
    },
    SettingMeta {
        id: "media_player_filter",
        title: "Hidden players",
        section: SettingsSection::MediaWeather,
        keywords: "hidden players filter ignore mute block media app browser",
    },
    SettingMeta {
        id: "widget_layout",
        title: "Dashboard widgets",
        section: SettingsSection::PerfFocus,
        keywords: "customize add remove reorder arrange widget cards dashboard clock calculator calendar disks network timer drag",
    },
    SettingMeta {
        id: "ping_target",
        title: "Ping target",
        section: SettingsSection::PerfFocus,
        keywords: "ping ip address ipv4 ipv6 latency jitter packet loss",
    },
    SettingMeta {
        id: "world_clocks",
        title: "World clock cities",
        section: SettingsSection::PerfFocus,
        keywords: "city timezone time zone utc offset",
    },
    SettingMeta {
        id: "calendars",
        title: "Calendars",
        section: SettingsSection::PerfFocus,
        keywords: "ics ical webcal events google outlook agenda month",
    },
    SettingMeta {
        id: "show_perf_strip",
        title: "Show telemetry strip in collapsed bar",
        section: SettingsSection::PerfFocus,
        keywords: "telemetry strip collapsed bar fps cpu gpu ram performance",
    },
    SettingMeta {
        id: "perf_cpu",
        title: "CPU",
        section: SettingsSection::PerfFocus,
        keywords: "cpu processor hardware telemetry",
    },
    SettingMeta {
        id: "perf_gpu",
        title: "GPU",
        section: SettingsSection::PerfFocus,
        keywords: "gpu graphics card hardware telemetry",
    },
    SettingMeta {
        id: "focus_presets",
        title: "Focus timer presets",
        section: SettingsSection::PerfFocus,
        keywords: "focus timer presets pomodoro classic deep sprint",
    },
    SettingMeta {
        id: "in_game_reminders",
        title: "In-game reminders",
        section: SettingsSection::PerfFocus,
        keywords: "reminders recurring repeating hydrate posture gaming intervals",
    },
    SettingMeta {
        id: "dnd",
        title: "Do Not Disturb",
        section: SettingsSection::NotificationsShortcuts,
        keywords: "do not disturb dnd notifications mute",
    },
    SettingMeta {
        id: "notification_history",
        title: "Notification history",
        section: SettingsSection::NotificationsShortcuts,
        keywords: "notification history stored unread clear all",
    },
    SettingMeta {
        id: "mic_shortcut",
        title: "Toggle system microphone mute",
        section: SettingsSection::NotificationsShortcuts,
        keywords: "microphone mic mute shortcut ctrl alt m",
    },
];

#[derive(Default)]
pub struct SettingsWindowState {
    commands: command_settings::Editor,
    pub open: bool,
    section: SettingsSection,
    search_query: String,
    /// The highlighted search result.
    search_selected: usize,
    /// A text field was focused in the last frame, so Esc belongs to it.
    typing: bool,
    city_draft: String,
    city_initialized: bool,
    position_initialized: bool,
    slider_dirty: bool,
    highlight_key: Option<(&'static str, Instant)>,
    reminder_title: String,
    reminder_interval: String,
    widgets_ui: widgets_reminders::WidgetsUi,
    capture_ui: behavior::CaptureUi,
    agent_hooks: agent_hooks::AgentHooksUi,
    wayland_banner_dismissed: bool,
    monitors: Vec<platform::MonitorInfo>,
    monitors_refreshed_at: Option<Instant>,
}

mod agent_hooks;
mod appearance;
mod behavior;
mod command_settings;
mod media_weather;
mod notifications;
mod tabs;
mod widgets_reminders;

impl SettingsWindowState {
    pub fn open_commands(&mut self) {
        self.open = true;
        self.section = SettingsSection::Commands;
        self.search_query.clear();
    }
    pub fn open_widgets(&mut self) {
        self.open = true;
        self.section = SettingsSection::PerfFocus;
        self.search_query.clear();
        self.highlight_key = Some(("widget_layout", Instant::now()));
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        state: &AppStateHandle,
        mon: crate::platform::MonitorGeometry,
    ) {
        if !self.open || self.section != SettingsSection::Behavior {
            self.capture_ui.stop_recording();
        }
        if !self.open {
            self.position_initialized = false;
            return;
        }
        if self
            .monitors_refreshed_at
            .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(2))
        {
            self.monitors = platform::list_monitors();
            self.monitors_refreshed_at = Some(Instant::now());
        }

        let viewport_id = ViewportId::from_hash_of("skar_settings_window");
        let ppp = ctx.pixels_per_point().max(0.5);
        let win_w = 780.0_f32;
        let win_h = 590.0_f32;
        let pos_x = (mon.x as f32 / ppp) + ((mon.width as f32 / ppp) - win_w) * 0.5;
        let pos_y = (mon.y as f32 / ppp) + ((mon.height as f32 / ppp) - win_h) * 0.5;
        let (iw, ih, irgba) = crate::hud::icons::app_icon_rgba();
        let mut builder = ViewportBuilder::default()
            .with_title("Skar Settings")
            .with_icon(std::sync::Arc::new(egui::IconData {
                rgba: irgba,
                width: iw,
                height: ih,
            }))
            .with_inner_size([win_w, win_h])
            .with_min_inner_size([640.0, 440.0])
            .with_decorations(false)
            .with_transparent(false)
            .with_resizable(true);
        if !self.position_initialized {
            builder = builder.with_position(Pos2::new(pos_x, pos_y));
            self.position_initialized = true;
        }

        let mut keep_open = true;
        ctx.show_viewport_immediate(viewport_id, builder, |vctx, _class| {
            if vctx.input(|i| i.viewport().close_requested()) {
                keep_open = false;
                return;
            }

            let Ok(mut st) = state.lock() else {
                return;
            };
            if !self.city_initialized {
                self.city_draft = st.config.weather_city.clone();
                self.city_initialized = true;
            }

            let is_light = st.config.settings_light_mode;
            let pal = SettingsPalette::from_light(is_light);
            apply_settings_visuals(vctx, &pal);

            let esc_is_free = !self.typing
                && self.search_query.is_empty()
                && !self.capture_ui.is_recording()
                && !vctx.memory(|memory| memory.any_popup_open());
            if vctx.input(|i| {
                (esc_is_free && i.key_pressed(egui::Key::Escape))
                    || (i.modifiers.command && i.key_pressed(egui::Key::W))
            }) {
                keep_open = false;
            }

            egui::SidePanel::left("settings_sidebar")
                .resizable(false)
                .exact_width(SIDEBAR_WIDTH)
                .frame(
                    Frame::NONE
                        .fill(pal.sidebar_bg)
                        .inner_margin(egui::Margin::symmetric(10, 12)),
                )
                .show(vctx, |ui| {
                    let (workspace_rect, workspace_resp) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::drag());
                    if workspace_resp.drag_started() {
                        vctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                    paint_workspace_header(ui, &pal, workspace_rect);

                    let before = self.search_query.clone();
                    draw_search_bar(ui, vctx, &pal, &mut self.search_query);
                    if self.search_query != before {
                        self.search_selected = 0;
                    }

                    let query = self.search_query.trim().to_lowercase();
                    if query.is_empty() {
                        if let Some(section) = draw_navigation(ui, &pal, self.section) {
                            self.section = section;
                        }
                    } else {
                        self.draw_search_results(ui, vctx, &pal, &query, &st.config);
                    }

                    draw_sidebar_footer(ui, &pal, &mut st, &mut keep_open);
                });

            let section = self.section;
            let highlight = self.highlight_key;
            egui::CentralPanel::default()
                .frame(Frame::NONE.fill(pal.canvas_bg).inner_margin(egui::Margin {
                    left: 28,
                    right: 12,
                    top: 8,
                    bottom: 16,
                }))
                .show(vctx, |ui| {
                    let panel_rect = ui.max_rect();
                    draw_central_top_strip(ui, vctx, &pal, section, &mut keep_open);

                    egui::ScrollArea::vertical()
                        .id_salt(("settings_scroll", section))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            Frame::NONE
                                .inner_margin(egui::Margin {
                                    left: 0,
                                    right: 16,
                                    top: 0,
                                    bottom: 0,
                                })
                                .show(ui, |ui| {
                                    ui.set_max_width(ui.available_width().min(500.0));
                                    match section {
                                        SettingsSection::Appearance => appearance::draw(
                                            ui,
                                            &mut st,
                                            &mut self.slider_dirty,
                                            &pal,
                                            highlight,
                                            &self.monitors,
                                        ),
                                        SettingsSection::Behavior => {
                                            behavior::draw(
                                                ui,
                                                &mut st,
                                                &mut self.capture_ui,
                                                &mut self.slider_dirty,
                                                &mut self.wayland_banner_dismissed,
                                                &pal,
                                                highlight,
                                            );
                                        }
                                        SettingsSection::Commands => {
                                            self.commands.draw(
                                                ui,
                                                &mut st,
                                                &mut self.slider_dirty,
                                                &pal,
                                                highlight,
                                            );
                                        }
                                        SettingsSection::Tabs => {
                                            tabs::draw(ui, &mut st, &pal, highlight);
                                        }
                                        SettingsSection::Agents => {
                                            self.agent_hooks.draw(ui, &pal, highlight);
                                        }
                                        SettingsSection::MediaWeather => media_weather::draw(
                                            ui,
                                            &mut st,
                                            state,
                                            &mut self.city_draft,
                                            &mut self.slider_dirty,
                                            &pal,
                                            highlight,
                                        ),
                                        SettingsSection::PerfFocus => {
                                            widgets_reminders::draw(
                                                ui,
                                                &mut st,
                                                &pal,
                                                highlight,
                                                &mut self.reminder_title,
                                                &mut self.reminder_interval,
                                                &mut self.widgets_ui,
                                            );
                                        }
                                        SettingsSection::NotificationsShortcuts => {
                                            notifications::draw(ui, &mut st, &pal, highlight);
                                        }
                                    }
                                });
                        });

                    draw_status_toast(ui, &pal, &st, panel_rect);
                });

            let full = vctx.screen_rect();
            let chrome = vctx.layer_painter(LayerId::new(
                Order::Foreground,
                Id::new("settings_window_chrome"),
            ));
            chrome.rect_stroke(
                full.shrink(0.5),
                CornerRadius::ZERO,
                Stroke::new(1.0_f32, pal.outer_border),
                StrokeKind::Inside,
            );
            chrome.line_segment(
                [
                    Pos2::new(SIDEBAR_WIDTH - 0.5, 0.0),
                    Pos2::new(SIDEBAR_WIDTH - 0.5, full.max.y),
                ],
                Stroke::new(1.0_f32, pal.hairline),
            );

            self.typing = vctx.memory(|memory| memory.focused().is_some());
            // Dragging a slider changes it every frame; write the file once, at the end.
            if self.slider_dirty && (!keep_open || !vctx.input(|i| i.pointer.any_down())) {
                self.slider_dirty = false;
                st.config.save();
            }
        });

        if !keep_open {
            self.open = false;
            self.position_initialized = false;
        }
    }

    fn jump_to(&mut self, meta: &SettingMeta, config: &AppConfig) {
        self.section = meta.section;
        if meta.section == SettingsSection::Commands {
            self.commands.open_general();
        }
        self.highlight_key = Some((visible_row(meta.id, config), Instant::now()));
        self.search_query.clear();
    }

    fn draw_search_results(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        pal: &SettingsPalette,
        query: &str,
        config: &AppConfig,
    ) {
        let matches = search_settings(query);

        ui.add_space(10.0);
        if matches.is_empty() {
            ui.label(
                RichText::new("No settings found")
                    .size(12.0)
                    .color(pal.text_muted),
            );
            return;
        }

        let step = ctx.input(|i| {
            i.num_presses(egui::Key::ArrowDown) as isize - i.num_presses(egui::Key::ArrowUp) as isize
        });
        self.search_selected = self
            .search_selected
            .saturating_add_signed(step)
            .min(matches.len() - 1);

        let mut jump = None;
        egui::ScrollArea::vertical()
            .id_salt("settings_search_results")
            .max_height((ui.available_height() - SIDEBAR_FOOTER_HEIGHT).max(72.0))
            .show(ui, |ui| {
                for (index, meta) in matches.iter().enumerate() {
                    let selected = index == self.search_selected;
                    let resp = search_result_row(ui, pal, meta, selected);
                    if selected && step != 0 {
                        resp.scroll_to_me(None);
                    }
                    if resp.clicked() {
                        jump = Some(*meta);
                    }
                }
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            jump = Some(matches[self.search_selected]);
        }
        if let Some(meta) = jump {
            self.jump_to(meta, config);
        }
    }
}

/// Settings that contain every word of `query`, the closest titles first.
fn search_settings(query: &str) -> Vec<&'static SettingMeta> {
    let words: Vec<&str> = query.split_whitespace().collect();
    let mut matches: Vec<(u8, &'static SettingMeta)> = SEARCH_INDEX
        .iter()
        .filter_map(|meta| {
            let title = meta.title.to_lowercase();
            let section = meta.section.label().to_lowercase();
            let found = words.iter().all(|word| {
                title.contains(word) || meta.keywords.to_lowercase().contains(word) || section.contains(word)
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
fn visible_row(id: &'static str, config: &AppConfig) -> &'static str {
    let (shown, parent) = match id {
        "pastel_palette" => (config.theme == ThemeKind::Pastel, "theme"),
        "glass_frost" | "glass_opacity" => (config.theme == ThemeKind::LiquidGlass, "theme"),
        "custom_colors" | "custom_light" => (config.theme == ThemeKind::Custom, "theme"),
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
    if shown { id } else { parent }
}

#[derive(Clone, Copy)]
struct SettingsPalette {
    sidebar_bg: Color32,
    canvas_bg: Color32,
    hover: Color32,
    active_nav: Color32,
    input_bg: Color32,
    hairline: Color32,
    outer_border: Color32,
    text_primary: Color32,
    text_secondary: Color32,
    text_muted: Color32,
    accent: Color32,
    success: Color32,
    danger: Color32,
    is_light: bool,
}

impl SettingsPalette {
    fn from_light(is_light: bool) -> Self {
        if is_light {
            Self {
                sidebar_bg: Color32::from_rgb(244, 244, 242),
                canvas_bg: Color32::from_rgb(255, 255, 255),
                hover: Color32::from_rgb(233, 233, 230),
                active_nav: Color32::from_rgb(223, 223, 219),
                input_bg: Color32::from_rgb(255, 255, 255),
                hairline: Color32::from_rgb(214, 214, 210),
                outer_border: Color32::from_rgb(196, 196, 192),
                text_primary: Color32::from_rgb(18, 18, 18),
                text_secondary: Color32::from_rgb(84, 83, 80),
                text_muted: Color32::from_rgb(116, 115, 111),
                accent: Color32::from_rgb(24, 118, 210),
                success: Color32::from_rgb(24, 158, 76),
                danger: Color32::from_rgb(206, 34, 52),
                is_light: true,
            }
        } else {
            Self {
                sidebar_bg: Color32::from_rgb(32, 32, 32),
                canvas_bg: Color32::from_rgb(25, 25, 25),
                hover: Color32::from_rgb(42, 42, 42),
                active_nav: Color32::from_rgb(48, 48, 48),
                input_bg: Color32::from_rgb(35, 35, 35),
                hairline: Color32::from_rgb(46, 46, 46),
                outer_border: Color32::from_rgb(52, 52, 52),
                text_primary: Color32::from_rgb(239, 239, 239),
                text_secondary: Color32::from_rgb(155, 155, 155),
                text_muted: Color32::from_rgb(110, 110, 110),
                accent: ACCENT,
                success: Color32::from_rgb(48, 209, 88),
                danger: Color32::from_rgb(229, 83, 75),
                is_light: false,
            }
        }
    }

    fn theme_palette(&self) -> ThemePalette {
        ThemePalette {
            bg: self.canvas_bg,
            surface: self.sidebar_bg,
            surface_hover: self.hover,
            tab_active_bg: self.active_nav,
            input_bg: self.input_bg,
            toggle_off: if self.is_light {
                Color32::from_rgb(190, 190, 186)
            } else {
                Color32::from_rgb(58, 58, 58)
            },
            border: self.hairline,
            card_border: self.hairline,
            text_primary: self.text_primary,
            text_secondary: self.text_secondary,
            accent: self.accent,
            accent_soft: Color32::from_rgba_unmultiplied(
                self.accent.r(),
                self.accent.g(),
                self.accent.b(),
                56,
            ),
            danger: self.danger,
            success: self.success,
            warning: if self.is_light {
                Color32::from_rgb(214, 128, 12)
            } else {
                Color32::from_rgb(255, 159, 10)
            },
            is_light: self.is_light,
        }
    }
}

fn apply_settings_visuals(ctx: &egui::Context, pal: &SettingsPalette) {
    let mut visuals = if pal.is_light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    visuals.panel_fill = pal.canvas_bg;
    visuals.window_fill = pal.sidebar_bg;
    visuals.window_stroke = Stroke::new(1.0_f32, pal.hairline);
    visuals.extreme_bg_color = pal.input_bg;
    visuals.override_text_color = Some(pal.text_primary);
    visuals.slider_trailing_fill = true;
    visuals.selection.bg_fill =
        Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), 60);
    visuals.selection.stroke = Stroke::NONE;

    visuals.widgets.inactive.bg_fill = pal.hover;
    visuals.widgets.inactive.weak_bg_fill = pal.hover;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, pal.hairline);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, pal.text_secondary);
    visuals.widgets.hovered.bg_fill = pal.active_nav;
    visuals.widgets.hovered.weak_bg_fill = pal.active_nav;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, pal.hairline);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, pal.text_primary);
    visuals.widgets.active.bg_fill = pal.active_nav;
    visuals.widgets.active.weak_bg_fill = pal.active_nav;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, pal.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, pal.text_primary);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);
    visuals.widgets.open.corner_radius = CornerRadius::same(6);

    ctx.set_visuals(visuals);
    ctx.style_mut(|style| {
        style.spacing.scroll.bar_width = 4.0;
        style.spacing.item_spacing = Vec2::new(6.0, 4.0);
        style.spacing.button_padding = Vec2::new(8.0, 4.0);
    });
}

fn is_highlighted(highlight: Option<(&'static str, Instant)>, id: &str) -> bool {
    match highlight {
        Some((key, at)) => key == id && at.elapsed().as_secs_f32() < 1.6,
        None => false,
    }
}

fn should_scroll_highlight(highlight: Option<(&'static str, Instant)>, id: &str) -> bool {
    match highlight {
        Some((key, at)) => key == id && at.elapsed().as_secs_f32() < 0.08,
        None => false,
    }
}

fn paint_highlight(
    ui: &Ui,
    pal: &SettingsPalette,
    rect: Rect,
    highlight: Option<(&'static str, Instant)>,
) {
    let fade = highlight
        .map(|(_, at)| (1.0 - at.elapsed().as_secs_f32() / 1.6).clamp(0.0, 1.0))
        .unwrap_or(1.0);
    let fill_alpha = (24.0 * fade).round() as u8;
    let bar_alpha = (255.0 * fade).round() as u8;
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(8),
        Color32::from_rgba_unmultiplied(35, 131, 226, fill_alpha),
    );
    let bar = Rect::from_min_max(
        Pos2::new(rect.min.x, rect.min.y + 5.0),
        Pos2::new(rect.min.x + 2.5, rect.max.y - 5.0),
    );
    ui.painter().rect_filled(
        bar,
        CornerRadius::same(2),
        Color32::from_rgba_unmultiplied(pal.accent.r(), pal.accent.g(), pal.accent.b(), bar_alpha),
    );
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(33));
}

fn hairline(ui: &mut Ui, pal: &SettingsPalette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        Stroke::new(1.0_f32, pal.hairline),
    );
}

fn page_header(ui: &mut Ui, pal: &SettingsPalette, title: &str, subtitle: &str) {
    ui.label(rich_semibold(title, 20.0, pal.text_primary));
    ui.add_space(4.0);
    ui.label(RichText::new(subtitle).size(12.0).color(pal.text_secondary));
    ui.add_space(18.0);
}

fn subsection_header(ui: &mut Ui, pal: &SettingsPalette, title: &str) {
    ui.label(rich_semibold(title, 12.5, pal.text_primary));
    ui.add_space(6.0);
    hairline(ui, pal);
    ui.add_space(10.0);
}

fn setting_row(
    ui: &mut Ui,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    id: &'static str,
    title: &str,
    description: Option<&str>,
    add_control: impl FnOnce(&mut Ui),
) {
    setting_row_inner(
        ui, pal, highlight, id, title, None, description, Sense::hover(), add_control,
    );
}

#[allow(clippy::too_many_arguments)]
fn setting_row_tagged(
    ui: &mut Ui,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    id: &'static str,
    title: &str,
    tag: Option<&str>,
    description: Option<&str>,
    add_control: impl FnOnce(&mut Ui),
) {
    setting_row_inner(
        ui, pal, highlight, id, title, tag, description, Sense::hover(), add_control,
    );
}

#[allow(clippy::too_many_arguments)]
fn setting_row_inner(
    ui: &mut Ui,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    id: &'static str,
    title: &str,
    tag: Option<&str>,
    description: Option<&str>,
    sense: Sense,
    add_control: impl FnOnce(&mut Ui),
) -> Response {
    let height = if description.is_some() { 48.0 } else { 36.0 };
    let (rect, row) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), sense);
    if is_highlighted(highlight, id) {
        if should_scroll_highlight(highlight, id) {
            ui.scroll_to_rect(rect, Some(Align::Center));
        }
        paint_highlight(ui, pal, rect, highlight);
    }

    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect)
            .id_salt(("setting_row", id)),
        |ui| {
            // Selectable text would swallow clicks meant for the row.
            ui.style_mut().interaction.selectable_labels = !sense.senses_click();
            ui.allocate_ui_with_layout(
                Vec2::new(rect.width(), height),
                Layout::left_to_right(Align::Center),
                |ui| {
                    if let Some(desc) = description {
                        ui.vertical(|ui| {
                            ui.add_space(5.0);
                            ui.set_max_width(295.0);
                            ui.spacing_mut().item_spacing.y = 2.0;
                            if let Some(tag) = tag {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    ui.label(rich_medium(title, 13.0, pal.text_primary));
                                    ui.label(RichText::new(tag).size(10.5).color(pal.text_muted));
                                });
                            } else {
                                ui.label(rich_medium(title, 13.0, pal.text_primary));
                            }
                            ui.label(RichText::new(desc).size(11.5).color(pal.text_secondary));
                        });
                    } else if let Some(tag) = tag {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(rich_medium(title, 13.0, pal.text_primary));
                            ui.label(RichText::new(tag).size(10.5).color(pal.text_muted));
                        });
                    } else {
                        ui.label(rich_medium(title, 13.0, pal.text_primary));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        add_control(ui);
                    });
                },
            );
        },
    );
    ui.add_space(4.0);
    row
}

fn toggle_row(
    ui: &mut Ui,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    id: &'static str,
    value: &mut bool,
    title: &str,
    description: Option<&str>,
) -> bool {
    let mut changed = false;
    let click = Sense::click();
    let row = setting_row_inner(ui, pal, highlight, id, title, None, description, click, |ui| {
        changed = widgets::ios_switch(ui, value, &pal.theme_palette()).changed();
    });
    changed | toggled_by_row(row, value)
}

/// The whole row works as the switch, not just the small control at its end.
fn toggled_by_row(row: Response, value: &mut bool) -> bool {
    let clicked = row.clicked();
    if clicked {
        *value = !*value;
        row.ctx.request_repaint();
    }
    row.on_hover_cursor(egui::CursorIcon::PointingHand);
    clicked
}

fn defaults() -> &'static AppConfig {
    static DEFAULTS: std::sync::OnceLock<AppConfig> = std::sync::OnceLock::new();
    DEFAULTS.get_or_init(AppConfig::default)
}

/// A small button that appears once a value differs from its default.
fn reset_button<T: PartialEq>(ui: &mut Ui, pal: &SettingsPalette, value: &mut T, default: T) -> bool {
    let reset = *value != default
        && widgets::icon_btn(
            ui,
            Icon::Undo,
            20.0,
            Color32::TRANSPARENT,
            pal.text_secondary,
            "Reset to default",
        )
        .clicked();
    if reset {
        *value = default;
    }
    reset
}

#[allow(clippy::too_many_arguments)]
fn slider_row(
    ui: &mut Ui,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    id: &'static str,
    title: &str,
    description: Option<&str>,
    value: &mut f32,
    default: f32,
    min: f32,
    max: f32,
    suffix: &str,
    dirty: &mut bool,
) -> (bool, bool) {
    let mut changed = false;
    let mut commit = false;
    setting_row(ui, pal, highlight, id, title, description, |ui| {
        ui.spacing_mut().slider_width = 120.0;
        let resp = ui.add(
            egui::Slider::new(value, min..=max)
                .suffix(suffix)
                .fixed_decimals(0),
        );
        if resp.changed() {
            *dirty = true;
            changed = true;
        }
        if *dirty && (resp.drag_stopped() || resp.lost_focus()) {
            *dirty = false;
            commit = true;
        }
        if reset_button(ui, pal, value, default) {
            changed = true;
            commit = true;
        }
    });
    (changed, commit)
}

fn paint_workspace_header(ui: &Ui, pal: &SettingsPalette, rect: Rect) {
    let badge = Rect::from_center_size(
        Pos2::new(rect.min.x + 10.0, rect.center().y),
        Vec2::splat(20.0),
    );
    ui.painter()
        .rect_filled(badge, CornerRadius::same(5), pal.text_primary);
    paint_icon(
        ui.painter(),
        Icon::Notch,
        badge.center(),
        11.0,
        pal.canvas_bg,
    );

    let painter = ui.painter();
    painter.text(
        Pos2::new(rect.min.x + 28.0, rect.center().y),
        Align2::LEFT_CENTER,
        "Skar",
        font_semibold(13.0),
        pal.text_primary,
    );
    let title_width = painter
        .layout_no_wrap("Skar".to_owned(), font_semibold(13.0), pal.text_primary)
        .size()
        .x;
    painter.text(
        Pos2::new(rect.min.x + 34.0 + title_width, rect.center().y + 1.0),
        Align2::LEFT_CENTER,
        format!("v{}", env!("CARGO_PKG_VERSION")),
        font_medium(10.0),
        pal.text_muted,
    );
}

fn draw_search_bar(ui: &mut Ui, ctx: &egui::Context, pal: &SettingsPalette, query: &mut String) {
    let id = ui.id().with("settings_search_input");
    if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::F)) {
        ctx.memory_mut(|memory| memory.request_focus(id));
    }
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        query.clear();
    }
    let focused = ctx.memory(|memory| memory.has_focus(id));
    let border = if focused { pal.accent } else { pal.hairline };

    ui.add_space(12.0);
    Frame::NONE
        .fill(pal.input_bg)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(7, 4))
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), 20.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                    paint_icon(
                        ui.painter(),
                        Icon::Search,
                        icon_rect.center(),
                        12.0,
                        pal.text_muted,
                    );
                    let desired = (ui.available_width() - 58.0).max(48.0);
                    ui.add(
                        egui::TextEdit::singleline(query)
                            .id(id)
                            .hint_text(
                                RichText::new("Search settings...")
                                    .size(12.0)
                                    .color(pal.text_muted),
                            )
                            .font(egui::FontId::proportional(12.0))
                            .frame(false)
                            .desired_width(desired),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if query.is_empty() {
                            ui.label(
                                RichText::new("Ctrl+F")
                                    .size(9.5)
                                    .monospace()
                                    .color(pal.text_muted),
                            );
                        } else if mini_icon_button(ui, Icon::Close, 14.0, pal.text_secondary)
                            .clicked()
                        {
                            query.clear();
                        }
                    });
                },
            );
        });
}

fn draw_navigation(
    ui: &mut Ui,
    pal: &SettingsPalette,
    current: SettingsSection,
) -> Option<SettingsSection> {
    let groups: [(&str, &[SettingsSection]); 3] = [
        ("PREFERENCES", PREFERENCE_SECTIONS),
        ("MODULES", MODULE_SECTIONS),
        ("SYSTEM", SYSTEM_SECTIONS),
    ];

    let mut selected = None;
    // Short windows can't fit every section above the footer.
    egui::ScrollArea::vertical()
        .id_salt("settings_navigation")
        .max_height((ui.available_height() - SIDEBAR_FOOTER_HEIGHT).max(72.0))
        .show(ui, |ui| {
            for (group_label, sections) in groups {
                ui.add_space(12.0);
                ui.label(
                    RichText::new(group_label)
                        .font(font_semibold(9.5))
                        .color(pal.text_muted),
                );
                ui.add_space(4.0);
                for &section in sections {
                    if nav_row(ui, pal, section, current == section) {
                        selected = Some(section);
                    }
                    ui.add_space(1.0);
                }
            }
        });
    selected
}

fn nav_row(ui: &mut Ui, pal: &SettingsPalette, section: SettingsSection, active: bool) -> bool {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 29.0), Sense::click());
    if active {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), pal.active_nav);
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), pal.hover);
    }

    let fg = if active || resp.hovered() {
        pal.text_primary
    } else {
        pal.text_secondary
    };
    paint_icon(
        ui.painter(),
        section.icon(),
        Pos2::new(rect.min.x + 18.5, rect.center().y),
        13.0,
        fg,
    );
    ui.painter().text(
        Pos2::new(rect.min.x + 30.0, rect.center().y),
        Align2::LEFT_CENTER,
        section.label(),
        font_medium(12.5),
        fg,
    );
    resp.clicked()
}

fn search_result_row(
    ui: &mut Ui,
    pal: &SettingsPalette,
    meta: &SettingMeta,
    selected: bool,
) -> Response {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
    if selected || resp.hovered() {
        let fill = if selected { pal.active_nav } else { pal.hover };
        ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
    }
    let title = egui::WidgetText::from(rich_medium(meta.title, 12.0, pal.text_primary)).into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        rect.width() - 20.0,
        egui::TextStyle::Body,
    );
    let title_pos = Pos2::new(rect.min.x + 10.0, rect.center().y - 7.0 - title.size().y * 0.5);
    ui.painter().galley(title_pos, title, pal.text_primary);
    ui.painter().text(
        Pos2::new(rect.min.x + 10.0, rect.center().y + 7.0),
        Align2::LEFT_CENTER,
        format!("in {}", meta.section.label()),
        font_medium(10.0),
        pal.text_muted,
    );
    resp
}

fn mini_icon_button(ui: &mut Ui, icon: Icon, size: f32, color: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(4),
            ui.visuals().widgets.hovered.weak_bg_fill,
        );
    }
    paint_icon(ui.painter(), icon, rect.center(), size * 0.62, color);
    resp
}

fn chrome_button(
    ui: &mut Ui,
    rect: Rect,
    icon: Icon,
    pal: &SettingsPalette,
    tooltip: &str,
) -> Response {
    let resp = ui.interact(rect, ui.id().with(("chrome", tooltip)), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), pal.hover);
    }
    paint_icon(
        ui.painter(),
        icon,
        rect.center(),
        13.0,
        if resp.hovered() {
            pal.text_primary
        } else {
            pal.text_secondary
        },
    );
    resp.on_hover_text(tooltip)
}

fn draw_central_top_strip(
    ui: &mut Ui,
    ctx: &egui::Context,
    pal: &SettingsPalette,
    section: SettingsSection,
    keep_open: &mut bool,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::hover());
    let drag_rect = Rect::from_min_max(
        rect.min,
        Pos2::new((rect.max.x - 76.0).max(rect.min.x), rect.max.y),
    );
    let drag = ui.interact(drag_rect, ui.id().with("central_drag"), Sense::drag());
    if drag.drag_started() {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }

    ui.painter().text(
        Pos2::new(rect.min.x, rect.center().y),
        Align2::LEFT_CENTER,
        format!("{}  /  {}", section.group(), section.label()),
        font_medium(11.5),
        pal.text_muted,
    );

    let close_rect = Rect::from_min_size(
        Pos2::new(rect.max.x - 24.0, rect.center().y - 12.0),
        Vec2::splat(24.0),
    );
    let minimize_rect = Rect::from_min_size(
        Pos2::new(close_rect.min.x - 28.0, close_rect.min.y),
        Vec2::splat(24.0),
    );
    if chrome_button(ui, minimize_rect, Icon::Minimize, pal, "Minimize").clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
    }
    if chrome_button(ui, close_rect, Icon::Close, pal, "Close").clicked() {
        *keep_open = false;
    }
}

fn draw_sidebar_footer(
    ui: &mut Ui,
    pal: &SettingsPalette,
    st: &mut SharedState,
    keep_open: &mut bool,
) {
    ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
        let (quit_rect, quit_resp) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::click());
        if quit_resp.hovered() {
            ui.painter().rect_filled(
                quit_rect,
                CornerRadius::same(6),
                Color32::from_rgba_unmultiplied(pal.danger.r(), pal.danger.g(), pal.danger.b(), 22),
            );
        }
        paint_icon(
            ui.painter(),
            Icon::Power,
            Pos2::new(quit_rect.min.x + 18.5, quit_rect.center().y),
            13.0,
            pal.danger,
        );
        ui.painter().text(
            Pos2::new(quit_rect.min.x + 30.0, quit_rect.center().y),
            Align2::LEFT_CENTER,
            "Quit Skar",
            font_medium(12.5),
            pal.danger,
        );
        if quit_resp.clicked() {
            st.quit_requested = true;
            *keep_open = false;
        }

        ui.add_space(4.0);
        let (status_rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
        ui.painter().circle_filled(
            Pos2::new(status_rect.min.x + 7.0, status_rect.center().y),
            3.0,
            pal.success,
        );
        ui.painter().text(
            Pos2::new(status_rect.min.x + 16.0, status_rect.center().y),
            Align2::LEFT_CENTER,
            "Active · Native GPU",
            font_medium(11.0),
            pal.text_muted,
        );

        ui.add_space(6.0);
        let tpal = pal.theme_palette();
        if widgets::segmented_control(
            ui,
            "settings_dark_light_mode",
            &mut st.config.settings_light_mode,
            &[(false, "Dark"), (true, "Light")],
            &tpal,
        ) {
            st.config.save();
        }

        ui.add_space(6.0);
        hairline(ui, pal);
    });
}

fn draw_status_toast(ui: &Ui, pal: &SettingsPalette, st: &SharedState, panel_rect: Rect) {
    let Some((msg, _)) = &st.status_message else {
        return;
    };
    let font = font_medium(11.5);
    let galley = ui
        .painter()
        .layout_no_wrap(msg.clone(), font.clone(), pal.canvas_bg);
    let pill_size = galley.size() + Vec2::new(24.0, 12.0);
    let rect = Rect::from_center_size(
        Pos2::new(panel_rect.center().x, panel_rect.max.y - 14.0),
        pill_size,
    );
    ui.painter()
        .rect_filled(rect, CornerRadius::same(9), pal.text_primary);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        msg.as_str(),
        font,
        pal.canvas_bg,
    );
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
            // Appearance
            "theme",
            "pastel_palette",
            "glass_frost",
            "glass_opacity",
            "custom_colors",
            "custom_light",
            "shape",
            "top_margin",
            "display_mode",
            "idle_width",
            "idle_height",
            "compact_left",
            "compact_right",
            "us_date_format",
            // Behavior
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            "capture_shortcut",
            "capture_save_without_asking",
            "capture_folder",
            "recording_folder",
            "hover_expand",
            "open_on_click_only",
            "hover_delay_ms",
            "double_click_hides",
            "pin_open",
            "fullscreen_overlay",
            "hide_function_key",
            "browser_auto_hide",
            "browser_bar_length",
            "browser_bar_color",
            "browser_hover_seconds",
            "reduce_motion",
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            "interface_sounds",
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            "controller_haptics",
            "autostart",
            "shortcut_install",
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            "alt_tab",
            // Tabs
            "tab_media",
            "tab_controls",
            "tab_shelf",
            "tab_clipboard",
            "tab_widgets",
            "tab_launcher",
            "tab_downloads",
            "tab_recording",
            "tab_agents",
            "agent_hooks",
            "tab_notifications",
            // Command Palette
            "commands",
            "cmd_dense",
            "cmd_blur",
            "cmd_math",
            "cmd_fuzzy",
            "cmd_pause",
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            "cmd_paste",
            "cmd_rows",
            "cmd_volume",
            "cmd_precision",
            "cmd_depth",
            "cmd_clip_limit",
            "cmd_rootfiles",
            // Media & Weather
            "weather_city",
            "weather_fahrenheit",
            "media_ambient_color",
            "media_blur_pct",
            "show_lyrics",
            "compact_media_right",
            "compact_media_text",
            "compact_lyrics_words",
            "media_player_filter",
            // Widgets & Reminders
            "widget_layout",
            "ping_target",
            "world_clocks",
            "calendars",
            "show_perf_strip",
            "perf_cpu",
            "perf_gpu",
            "focus_presets",
            "in_game_reminders",
            // Notifications & Shortcuts
            "dnd",
            "notification_history",
            "mic_shortcut",
        ];

        for key in SETTING_KEYS {
            assert!(
                SEARCH_INDEX.iter().any(|meta| meta.id == *key),
                "missing SEARCH_INDEX entry for setting key: {key}"
            );
        }
    }
}
