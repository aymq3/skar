use crate::config::{
    EnabledTabs, HudShape, InGameReminder, MediaRightSlot, NotchSlot, PastelPalette, ThemeKind,
    WidgetKind,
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
const ACCENT: Color32 = Color32::from_rgb(35, 131, 226);

#[cfg(target_os = "windows")]
const SHORTCUT_LABEL: &str = "Start Menu Shortcut";
#[cfg(not(target_os = "windows"))]
const SHORTCUT_LABEL: &str = "Application Menu Shortcut";

const PREFERENCE_SECTIONS: &[SettingsSection] =
    &[SettingsSection::Appearance, SettingsSection::Behavior];
const MODULE_SECTIONS: &[SettingsSection] = &[
    SettingsSection::Tabs,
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
            Self::Commands => Icon::Search,
            Self::MediaWeather => Icon::Music,
            Self::PerfFocus => Icon::Dashboard,
            Self::NotificationsShortcuts => Icon::Bell,
        }
    }

    fn group(self) -> &'static str {
        match self {
            Self::Appearance | Self::Behavior => "Preferences",
            Self::Tabs | Self::Commands | Self::MediaWeather | Self::PerfFocus => "Modules",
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
        title: "Command Palette",
        section: SettingsSection::Commands,
        keywords: "command palette launcher hotkey search files apps clipboard snippets emoji calculator windows tabs desktops fonts audio volume scripts dictation ai chat ollama quicklinks",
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
    #[cfg(target_os = "windows")]
    SettingMeta {
        id: "alt_tab",
        title: "Alt+Tab (WIP)",
        section: SettingsSection::Behavior,
        keywords: "windows task switcher alt tab ring fan flip 3d",
    },
    #[cfg(target_os = "windows")]
    SettingMeta {
        id: "interface_sounds",
        title: "Interface sounds",
        section: SettingsSection::Behavior,
        keywords: "audio sound feedback click chime",
    },
    #[cfg(target_os = "windows")]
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
        id: "tab_agents",
        title: "AI Agents",
        section: SettingsSection::Tabs,
        keywords: "ai agents claude codex gemini opencode aider cursor windsurf copilot cline goose t3code antigravity agy harness status tab module",
    },
    SettingMeta {
        id: "tab_notifications",
        title: "Notifications",
        section: SettingsSection::Tabs,
        keywords: "notifications alerts os feed tab module",
    },
    #[cfg(target_os = "windows")]
    SettingMeta {
        id: "tab_identify_song",
        title: "Identify song",
        section: SettingsSection::Tabs,
        keywords: "identify song recognize music audd playback fingerprint tab module",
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
        id: "widget_layout",
        title: "Dashboard widgets",
        section: SettingsSection::PerfFocus,
        keywords: "customize add remove reorder arrange widget cards dashboard clock calculator",
    },
    SettingMeta {
        id: "ping_target",
        title: "Ping target",
        section: SettingsSection::PerfFocus,
        keywords: "ping ip address ipv4 ipv6 latency jitter packet loss",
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
    city_draft: String,
    city_initialized: bool,
    slider_dirty: bool,
    highlight_key: Option<(&'static str, Instant)>,
    reminder_title: String,
    reminder_interval: String,
    ping_draft: Option<String>,
}

mod command_settings;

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
        if !self.open {
            return;
        }

        let viewport_id = ViewportId::from_hash_of("skar_settings_window");
        let ppp = ctx.pixels_per_point().max(0.5);
        let win_w = 780.0_f32;
        let win_h = 560.0_f32;
        let pos_x = (mon.x as f32 / ppp) + ((mon.width as f32 / ppp) - win_w) * 0.5;
        let pos_y = (mon.y as f32 / ppp) + ((mon.height as f32 / ppp) - win_h) * 0.5;
        let (iw, ih, irgba) = crate::hud::icons::app_icon_rgba();
        let builder = ViewportBuilder::default()
            .with_title("Skar Settings")
            .with_icon(std::sync::Arc::new(egui::IconData {
                rgba: irgba,
                width: iw,
                height: ih,
            }))
            .with_inner_size([win_w, win_h])
            .with_min_inner_size([640.0, 440.0])
            .with_position(Pos2::new(pos_x, pos_y))
            .with_decorations(false)
            .with_transparent(false)
            .with_resizable(true);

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

                    draw_search_bar(ui, vctx, &pal, &mut self.search_query);

                    let query = self.search_query.trim().to_lowercase();
                    if query.is_empty() {
                        if let Some(section) = draw_navigation(ui, &pal, self.section) {
                            self.section = section;
                        }
                    } else {
                        self.draw_search_results(ui, vctx, &pal, &query);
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
                                        SettingsSection::Appearance => draw_appearance(
                                            ui,
                                            &mut st,
                                            &mut self.slider_dirty,
                                            &pal,
                                            highlight,
                                        ),
                                        SettingsSection::Behavior => {
                                            draw_behavior(ui, &mut st, &pal, highlight);
                                        }
                                        SettingsSection::Commands => self.commands.draw(ui,&mut st,&pal,highlight),
                                        SettingsSection::Tabs => {
                                            draw_tabs(ui, &mut st, &pal, highlight);
                                        }
                                        SettingsSection::MediaWeather => draw_media_weather(
                                            ui,
                                            &mut st,
                                            state,
                                            &mut self.city_draft,
                                            &mut self.slider_dirty,
                                            &pal,
                                            highlight,
                                        ),
                                        SettingsSection::PerfFocus => {
                                            draw_widget_settings(
                                                ui,
                                                &mut st,
                                                &pal,
                                                highlight,
                                                &mut self.ping_draft,
                                            );
                                            draw_reminders(
                                                ui,
                                                &mut st,
                                                &pal,
                                                highlight,
                                                &mut self.reminder_title,
                                                &mut self.reminder_interval,
                                            );
                                        }
                                        SettingsSection::NotificationsShortcuts => {
                                            draw_notifications(ui, &mut st, &pal, highlight);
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
        });

        if !keep_open {
            self.open = false;
        }
    }

    fn jump_to(&mut self, meta: &SettingMeta) {
        self.section = meta.section;
        self.highlight_key = Some((meta.id, Instant::now()));
        self.search_query.clear();
    }

    fn draw_search_results(
        &mut self,
        ui: &mut Ui,
        ctx: &egui::Context,
        pal: &SettingsPalette,
        query: &str,
    ) {
        let matches: Vec<&'static SettingMeta> = SEARCH_INDEX
            .iter()
            .filter(|meta| meta_matches(meta, query))
            .collect();

        ui.add_space(10.0);
        if matches.is_empty() {
            ui.label(
                RichText::new("No settings found")
                    .size(12.0)
                    .color(pal.text_muted),
            );
            return;
        }

        let mut jump = None;
        for meta in &matches {
            if search_result_row(ui, pal, meta) {
                jump = Some(*meta);
            }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            jump = Some(matches[0]);
        }
        if let Some(meta) = jump {
            self.jump_to(meta);
        }
    }
}

fn meta_matches(meta: &SettingMeta, query: &str) -> bool {
    meta.title.to_lowercase().contains(query)
        || meta.keywords.contains(query)
        || meta.section.label().to_lowercase().contains(query)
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

fn paint_highlight(ui: &Ui, pal: &SettingsPalette, rect: Rect) {
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(8),
        Color32::from_rgba_unmultiplied(35, 131, 226, 24),
    );
    let bar = Rect::from_min_max(
        Pos2::new(rect.min.x, rect.min.y + 5.0),
        Pos2::new(rect.min.x + 2.5, rect.max.y - 5.0),
    );
    ui.painter()
        .rect_filled(bar, CornerRadius::same(2), pal.accent);
    ui.ctx().request_repaint();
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
    let height = if description.is_some() { 48.0 } else { 36.0 };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    if is_highlighted(highlight, id) {
        paint_highlight(ui, pal, rect);
    }

    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect)
            .id_salt(("setting_row", id)),
        |ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(rect.width(), height),
                Layout::left_to_right(Align::Center),
                |ui| {
                    if let Some(desc) = description {
                        ui.vertical(|ui| {
                            ui.add_space(5.0);
                            ui.set_max_width(295.0);
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(rich_medium(title, 13.0, pal.text_primary));
                            ui.label(RichText::new(desc).size(11.5).color(pal.text_secondary));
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
    setting_row(ui, pal, highlight, id, title, description, |ui| {
        changed = widgets::ios_switch(ui, value, &pal.theme_palette()).changed();
    });
    changed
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

fn search_result_row(ui: &mut Ui, pal: &SettingsPalette, meta: &SettingMeta) -> bool {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), pal.hover);
    }
    ui.painter().text(
        Pos2::new(rect.min.x + 10.0, rect.center().y - 7.0),
        Align2::LEFT_CENTER,
        meta.title,
        font_medium(12.0),
        pal.text_primary,
    );
    ui.painter().text(
        Pos2::new(rect.min.x + 10.0, rect.center().y + 7.0),
        Align2::LEFT_CENTER,
        format!("in {}", meta.section.label()),
        font_medium(10.0),
        pal.text_muted,
    );
    resp.clicked()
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

fn draw_appearance(
    ui: &mut Ui,
    st: &mut SharedState,
    slider_dirty: &mut bool,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
) {
    page_header(
        ui,
        pal,
        "Appearance",
        "Personalize how Skar looks and feels.",
    );
    subsection_header(ui, pal, "Theme");

    if let Some(theme) = draw_theme_grid(ui, st, pal, highlight) {
        st.config.theme = theme;
        st.style_dirty = true;
        st.config.save();
    }

    if st.config.theme == ThemeKind::Pastel {
        let current = st.config.pastel_palette;
        let mut picked = None;
        setting_row(
            ui,
            pal,
            highlight,
            "pastel_palette",
            "Pastel palette",
            None,
            |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                for (option, rgb) in [
                    (PastelPalette::Lavender, (196_u8, 181_u8, 253_u8)),
                    (PastelPalette::Peach, (253_u8, 186_u8, 154_u8)),
                    (PastelPalette::Mint, (134_u8, 239_u8, 192_u8)),
                    (PastelPalette::Sky, (147_u8, 197_u8, 253_u8)),
                ] {
                    let active = current == option;
                    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                    ui.painter().circle_filled(
                        rect.center(),
                        8.5,
                        Color32::from_rgb(rgb.0, rgb.1, rgb.2),
                    );
                    if active {
                        ui.painter().circle_stroke(
                            rect.center(),
                            10.5,
                            Stroke::new(1.8_f32, pal.text_primary),
                        );
                    }
                    if resp.on_hover_text(option.label()).clicked() {
                        picked = Some(option);
                    }
                }
            },
        );
        if let Some(option) = picked {
            st.config.pastel_palette = option;
            st.style_dirty = true;
            st.config.save();
        }
    }

    if st.config.theme == ThemeKind::LiquidGlass {
        let (_, commit_f) = slider_row(
            ui,
            pal,
            highlight,
            "glass_frost",
            "Glass frost",
            Some("Blur intensity behind the glass surface"),
            &mut st.config.glass_frost_pct,
            0.0,
            100.0,
            "%",
            slider_dirty,
        );
        if commit_f {
            st.config.save();
        }
        let (_, commit_o) = slider_row(
            ui,
            pal,
            highlight,
            "glass_opacity",
            "Glass tint opacity",
            Some("Dark scrim density for text readability"),
            &mut st.config.glass_opacity_pct,
            0.0,
            100.0,
            "%",
            slider_dirty,
        );
        if commit_o {
            st.config.save();
        }
    }

    if st.config.theme == ThemeKind::Custom {
        draw_custom_colors(ui, st, pal, highlight);
        if toggle_row(
            ui,
            pal,
            highlight,
            "custom_light",
            &mut st.config.custom_theme.is_light,
            "Light background mode",
            Some("Adjust border contrast for light backgrounds"),
        ) {
            st.style_dirty = true;
            st.config.save();
        }
    }

    ui.add_space(6.0);
    subsection_header(ui, pal, "Shape");
    let mut shape_changed = false;
    setting_row(
        ui,
        pal,
        highlight,
        "shape",
        "Shape",
        Some("Notch or a floating island"),
        |ui| {
            let items = [
                (HudShape::Notch, "Notch"),
                (HudShape::FloatingIsland, "Floating Island"),
            ];
            shape_changed = widgets::segmented_control(
                ui,
                "seg_shape",
                &mut st.config.shape,
                &items,
                &pal.theme_palette(),
            );
        },
    );
    if shape_changed {
        st.style_dirty = true;
        st.config.save();
    }
    if st.config.shape == HudShape::FloatingIsland {
        let (changed, commit) = slider_row(
            ui,
            pal,
            highlight,
            "top_margin",
            "Top margin",
            None,
            &mut st.config.top_offset_px,
            4.0,
            36.0,
            " px",
            slider_dirty,
        );
        if changed {
            st.style_dirty = true;
        }
        if commit {
            st.config.save();
        }
    }

    ui.add_space(6.0);
    subsection_header(ui, pal, "Collapsed Bar");
    let (_, commit_w) = slider_row(
        ui,
        pal,
        highlight,
        "idle_width",
        "Idle width",
        None,
        &mut st.config.compact_width_px,
        150.0,
        360.0,
        " px",
        slider_dirty,
    );
    if commit_w {
        st.config.save();
    }
    let (_, commit_h) = slider_row(
        ui,
        pal,
        highlight,
        "idle_height",
        "Idle height",
        None,
        &mut st.config.compact_height_px,
        22.0,
        44.0,
        " px",
        slider_dirty,
    );
    if commit_h {
        st.config.save();
    }
    let slot_items = NotchSlot::ALL.map(|slot| (slot, slot.label()));
    let mut slots_changed = false;
    setting_row(
        ui,
        pal,
        highlight,
        "compact_left",
        "Left slot",
        None,
        |ui| {
            slots_changed |= widgets::segmented_control(
                ui,
                "seg_left_slot",
                &mut st.config.compact_left,
                &slot_items,
                &pal.theme_palette(),
            );
        },
    );
    setting_row(
        ui,
        pal,
        highlight,
        "compact_right",
        "Right slot",
        None,
        |ui| {
            slots_changed |= widgets::segmented_control(
                ui,
                "seg_right_slot",
                &mut st.config.compact_right,
                &slot_items,
                &pal.theme_palette(),
            );
        },
    );
    if slots_changed {
        st.config.save();
    }
    if toggle_row(
        ui,
        pal,
        highlight,
        "us_date_format",
        &mut st.config.us_date_format,
        "American date format",
        Some("Show Dec 7 instead of 7 Dec"),
    ) {
        st.config.save();
    }
}

fn draw_theme_grid(
    ui: &mut Ui,
    st: &SharedState,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
) -> Option<ThemeKind> {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(494.0, 150.0), Sense::hover());
    if is_highlighted(highlight, "theme") {
        paint_highlight(ui, pal, rect);
    }

    let mut clicked = None;
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect)
            .id_salt("theme_preview_grid"),
        |ui| {
            for (row_idx, chunk) in ThemeKind::ALL.chunks(4).enumerate() {
                if row_idx > 0 {
                    ui.add_space(10.0);
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    for &theme in chunk {
                        if draw_theme_card(ui, theme, st.config.theme == theme, st, pal) {
                            clicked = Some(theme);
                        }
                    }
                });
            }
        },
    );
    clicked
}

fn draw_theme_card(
    ui: &mut Ui,
    theme: ThemeKind,
    active: bool,
    st: &SharedState,
    pal: &SettingsPalette,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(116.0, 70.0), Sense::click());
    let painter = ui.painter();

    painter.rect_filled(rect, CornerRadius::same(8), pal.sidebar_bg);
    let desktop = Rect::from_min_max(rect.min, Pos2::new(rect.max.x, rect.min.y + 44.0));
    painter.rect_filled(
        desktop,
        CornerRadius {
            nw: 8,
            ne: 8,
            sw: 0,
            se: 0,
        },
        if pal.is_light {
            Color32::from_rgb(236, 236, 240)
        } else {
            Color32::from_rgb(42, 42, 46)
        },
    );

    let tpal = ThemePalette::from_config(theme, st.config.pastel_palette, &st.config.custom_theme);
    let notch = Rect::from_center_size(
        Pos2::new(rect.center().x, rect.min.y + 22.0),
        Vec2::new(58.0, 16.0),
    );
    let notch_radius = CornerRadius::same(6);
    let notch_fill = if theme == ThemeKind::LiquidGlass {
        Color32::from_rgba_unmultiplied(28, 28, 32, 200)
    } else {
        tpal.bg
    };
    painter.rect_filled(notch, notch_radius, notch_fill);
    if theme == ThemeKind::LiquidGlass {
        painter.rect_stroke(
            notch,
            notch_radius,
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 90)),
            StrokeKind::Inside,
        );
    }

    painter.circle_filled(
        Pos2::new(notch.min.x + 9.0, notch.center().y),
        4.5,
        tpal.accent,
    );
    let bar_y = notch.center().y - 2.0;
    painter.rect_filled(
        Rect::from_min_size(Pos2::new(notch.min.x + 20.0, bar_y), Vec2::new(14.0, 4.0)),
        CornerRadius::same(2),
        tpal.surface,
    );
    painter.rect_filled(
        Rect::from_min_size(Pos2::new(notch.min.x + 38.0, bar_y), Vec2::new(14.0, 4.0)),
        CornerRadius::same(2),
        tpal.text_primary,
    );

    painter.text(
        Pos2::new(rect.center().x, rect.min.y + 57.0),
        Align2::CENTER_CENTER,
        theme.label(),
        font_medium(11.5),
        pal.text_primary,
    );

    let stroke = if active {
        Stroke::new(2.0_f32, pal.accent)
    } else if resp.hovered() {
        Stroke::new(1.0_f32, pal.text_muted)
    } else {
        Stroke::new(1.0_f32, pal.hairline)
    };
    let stroke_rect = if active {
        rect.shrink(1.0)
    } else {
        rect.shrink(0.5)
    };
    painter.rect_stroke(
        stroke_rect,
        CornerRadius::same(8),
        stroke,
        StrokeKind::Inside,
    );
    resp.clicked()
}

fn draw_custom_colors(
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 62.0), Sense::hover());
    if is_highlighted(highlight, "custom_colors") {
        paint_highlight(ui, pal, rect);
    }

    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect)
            .id_salt("custom_colors_block"),
        |ui| {
            ui.label(
                RichText::new("Custom colors")
                    .size(12.0)
                    .color(pal.text_secondary),
            );
            ui.add_space(6.0);
            let mut changed = false;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(12.0, 4.0);
                changed |= custom_swatch(ui, pal, "Background", &mut st.config.custom_theme.bg);
                changed |= custom_swatch(ui, pal, "Surface", &mut st.config.custom_theme.surface);
                changed |= custom_swatch(ui, pal, "Accent", &mut st.config.custom_theme.accent);
                changed |= custom_swatch(
                    ui,
                    pal,
                    "Primary Text",
                    &mut st.config.custom_theme.text_primary,
                );
                changed |= custom_swatch(
                    ui,
                    pal,
                    "Secondary Text",
                    &mut st.config.custom_theme.text_secondary,
                );
            });
            if changed {
                st.style_dirty = true;
                st.config.save();
            }
        },
    );
}

fn custom_swatch(ui: &mut Ui, pal: &SettingsPalette, label: &str, color: &mut [u8; 3]) -> bool {
    let mut changed = false;
    ui.vertical(|ui| {
        changed = ui.color_edit_button_srgb(color).changed();
        ui.label(RichText::new(label).size(10.0).color(pal.text_muted));
    });
    changed
}

fn draw_behavior(
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
) {
    page_header(
        ui,
        pal,
        "Behavior",
        "Control how the HUD responds and starts with your system.",
    );
    subsection_header(ui, pal, "Interaction");

    #[cfg(windows)]
    {
        use crate::config::SwitchStyle::*;
        let style = &mut st.config.alt_tab;
        let old = *style;
        setting_row(ui, pal, highlight, "alt_tab", "Alt+Tab (WIP)",
            Some("Choose a style to enable Skar’s switcher."), |ui| {
                let label = |s| match s {
                    Windows => "Windows default", Ring => "Ring", Fan => "Fan", Flip3D => "Flip 3D",
                };
                egui::ComboBox::from_id_salt("alt_tab_style")
                    .selected_text(label(*style))
                    .width(140.0)
                    .show_ui(ui, |ui| {
                        for s in [Windows, Ring, Fan, Flip3D] {
                            ui.selectable_value(style, s, label(s));
                        }
                    });
            });
        if old != *style {
            st.config.save();
        }
    }

    if toggle_row(
        ui,
        pal,
        highlight,
        "hover_expand",
        &mut st.config.hover_expand,
        "Hover to expand",
        Some("Expand after hovering briefly"),
    ) {
        st.config.save();
    }
    if toggle_row(
        ui,
        pal,
        highlight,
        "pin_open",
        &mut st.config.pin_open,
        "Pin expanded",
        None,
    ) {
        st.config.save();
    }
    if toggle_row(
        ui,
        pal,
        highlight,
        "fullscreen_overlay",
        &mut st.config.fullscreen_overlay_mode,
        "Always on top",
        Some("Float above fullscreen windows"),
    ) {
        st.style_dirty = true;
        st.config.save();
    }
    ui.add_enabled_ui(st.config.fullscreen_overlay_mode, |ui| {
        let key = &mut st.config.hide_function_key;
        let old = *key;
        setting_row(ui, pal, highlight, "hide_function_key", "Hold to hide",
            Some("Release to bring Skar back"), |ui| {
                let label = |n| if (1..=12).contains(&n) { format!("F{n}") } else { "Off".to_owned() };
                egui::ComboBox::from_id_salt("hide_key")
                    .selected_text(label(*key))
                    .width(76.0)
                    .show_ui(ui, |ui| {
                        for n in 0..=12 {
                            ui.selectable_value(key, n, label(n));
                        }
                    });
            });
        if old != *key {
            st.config.save();
        }
        if toggle_row(
            ui, pal, highlight, "browser_auto_hide",
            &mut st.config.browser_auto_hide, "Hide over maximized browsers",
            Some("Hover directly over the slim bar to open"),
        ) {
            st.config.save();
        }
        if st.config.browser_auto_hide {
            let cfg = &mut st.config;
            let mut changed = false;
            setting_row(ui, pal, highlight, "browser_bar_length", "Bar length", None, |ui| {
                ui.spacing_mut().slider_width = 140.0;
                changed |= ui.add(egui::Slider::new(&mut cfg.browser_bar_length, access::LENGTH)
                    .fixed_decimals(0).suffix(" px")).changed();
            });
            let accent = ThemePalette::from_config(cfg.theme, cfg.pastel_palette, &cfg.custom_theme).accent;
            let mut rgb = cfg.browser_bar_color.unwrap_or([accent.r(), accent.g(), accent.b()]);
            setting_row(ui, pal, highlight, "browser_bar_color", "Bar color", None, |ui| {
                if ui.color_edit_button_srgb(&mut rgb).changed() {
                    cfg.browser_bar_color = Some(rgb);
                    changed = true;
                }
                if ui.selectable_label(cfg.browser_bar_color.is_none(), "Theme accent").clicked() {
                    cfg.browser_bar_color = None;
                    changed = true;
                }
            });
            setting_row(ui, pal, highlight, "browser_hover_seconds", "Reveal delay", None, |ui| {
                ui.spacing_mut().slider_width = 140.0;
                changed |= ui.add(egui::Slider::new(&mut cfg.browser_hover_seconds, access::DELAY)
                    .step_by(0.05).fixed_decimals(2).suffix(" s")).changed();
            });
            let (preview, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::hover());
            let color = cfg.browser_bar_color.map(|[r,g,b]| Color32::from_rgb(r,g,b)).unwrap_or(accent);
            access::paint_bar(ui.painter(), preview.center(), cfg.browser_bar_length.min(preview.width()), color);
            if changed {
                cfg.save();
            }
        }
    });
    if toggle_row(
        ui,
        pal,
        highlight,
        "reduce_motion",
        &mut st.config.reduce_motion,
        "Reduce motion",
        Some("Skip HUD expand, tab, and status transitions"),
    ) {
        st.config.save();
    }

    #[cfg(target_os = "windows")]
    {
        ui.add_space(6.0);
        subsection_header(ui, pal, "Feedback");
        let sound_changed = toggle_row(
            ui,
            pal,
            highlight,
            "interface_sounds",
            &mut st.config.interface_sounds,
            "Interface sounds",
            Some("Play a short sound for toolbar actions"),
        );
        let haptics_changed = toggle_row(
            ui,
            pal,
            highlight,
            "controller_haptics",
            &mut st.config.controller_haptics,
            "Controller vibration",
            Some("Pulse the first connected XInput controller on toolbar actions"),
        );
        if sound_changed || haptics_changed {
            st.config.save();
        }
    }

    ui.add_space(6.0);
    subsection_header(ui, pal, "System Integration");

    let mut desired_autostart = st.config.autostart_enabled;
    let mut autostart_toggled = false;
    setting_row(
        ui,
        pal,
        highlight,
        "autostart",
        "Launch on login",
        Some("Start with your system"),
        |ui| {
            autostart_toggled =
                widgets::ios_switch(ui, &mut desired_autostart, &pal.theme_palette()).changed();
        },
    );
    if autostart_toggled {
        match platform::set_autostart(desired_autostart) {
            Ok(msg) => {
                st.config.autostart_enabled = desired_autostart;
                st.config.save();
                st.set_status(msg);
            }
            Err(err) => st.set_status(err),
        }
    }

    let mut install_shortcut = false;
    setting_row(
        ui,
        pal,
        highlight,
        "shortcut_install",
        SHORTCUT_LABEL,
        Some("Add a launcher entry"),
        |ui| {
            install_shortcut = widgets::pill_button(
                ui,
                "Install",
                pal.text_primary,
                pal.canvas_bg,
                &pal.theme_palette(),
            )
            .clicked();
        },
    );
    if install_shortcut {
        match platform::install_app_menu_shortcut() {
            Ok(msg) => st.set_status(msg),
            Err(err) => st.set_status(err),
        }
    }
}

fn draw_tabs(
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
) {
    ui.horizontal(|ui| {
        ui.label(rich_semibold("Tabs", 20.0, pal.text_primary));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !st.config.enabled_tabs.all_enabled()
                && widgets::pill_button(
                    ui,
                    "Enable all",
                    pal.active_nav,
                    pal.text_primary,
                    &pal.theme_palette(),
                )
                .clicked()
            {
                st.config.enabled_tabs = EnabledTabs::default();
                st.config.save();
            }
            ui.label(
                RichText::new(format!(
                    "{}/{} active",
                    st.config.enabled_tabs.enabled_count(),
                    EnabledTabs::COUNT
                ))
                .size(11.5)
                .color(pal.text_muted),
            );
        });
    });
    ui.add_space(4.0);
    ui.label(
        RichText::new("Choose which modules appear in the HUD.")
            .size(12.0)
            .color(pal.text_secondary),
    );
    ui.add_space(18.0);

    let mut changed = false;
    changed |= tab_row(
        ui,
        pal,
        highlight,
        "tab_media",
        Icon::Music,
        "Media",
        "Now Playing controls, album art & synced lyrics",
        &mut st.config.enabled_tabs.media,
    );
    hairline(ui, pal);
    changed |= tab_row(
        ui,
        pal,
        highlight,
        "tab_shelf",
        Icon::Folder,
        "File Shelf",
        "Drag-and-drop file tray & Wi-Fi QR sharing",
        &mut st.config.enabled_tabs.shelf,
    );
    hairline(ui, pal);
    changed |= tab_row(
        ui,
        pal,
        highlight,
        "tab_clipboard",
        Icon::Clipboard,
        "Clipboard",
        "Searchable clipboard history with pinning",
        &mut st.config.enabled_tabs.clipboard,
    );
    hairline(ui, pal);
    changed |= tab_row(
        ui,
        pal,
        highlight,
        "tab_widgets",
        Icon::Dashboard,
        "Widgets",
        "Customizable dashboard for clocks, timers, system stats and more",
        &mut st.config.enabled_tabs.widgets,
    );
    hairline(ui, pal);
    changed |= tab_row(
        ui,
        pal,
        highlight,
        "tab_launcher",
        Icon::Grid,
        "Launcher",
        "Quick system actions & custom app shortcuts",
        &mut st.config.enabled_tabs.launcher,
    );
    hairline(ui, pal);
    changed |= tab_row(
        ui,
        pal,
        highlight,
        "tab_downloads",
        Icon::Download,
        "Downloads",
        "Live browser downloads & recent files",
        &mut st.config.enabled_tabs.downloads,
    );
    hairline(ui, pal);
    changed |= tab_row(
        ui,
        pal,
        highlight,
        "tab_agents",
        Icon::Terminal,
        "AI Agents",
        "Live status for Claude Code, Codex, Gemini, Antigravity, T3 Code & more",
        &mut st.config.enabled_tabs.agents,
    );
    hairline(ui, pal);
    changed |= tab_row(
        ui,
        pal,
        highlight,
        "tab_notifications",
        Icon::Bell,
        "Notifications",
        "OS notification feed & reminder alerts",
        &mut st.config.enabled_tabs.notifications,
    );
    #[cfg(target_os = "windows")]
    {
        hairline(ui, pal);
        changed |= tab_row(
            ui,
            pal,
            highlight,
            "tab_identify_song",
            Icon::AudioWaveform,
            "Identify song",
            "Recognize songs playing on this PC and view recent matches",
            &mut st.config.enabled_tabs.identify_song,
        );
    }

    if changed {
        st.config.save();
    }
}

#[allow(clippy::too_many_arguments)]
fn tab_row(
    ui: &mut Ui,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    id: &'static str,
    icon: Icon,
    title: &str,
    subtitle: &str,
    value: &mut bool,
) -> bool {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::hover());
    if is_highlighted(highlight, id) {
        paint_highlight(ui, pal, rect);
    }

    let mut changed = false;
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect)
            .id_salt(("tab_row", id)),
        |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.horizontal_centered(|ui| {
                let (badge, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                let painter = ui.painter();
                painter.rect_filled(badge, CornerRadius::same(6), pal.hover);
                painter.rect_stroke(
                    badge,
                    CornerRadius::same(6),
                    Stroke::new(1.0_f32, pal.hairline),
                    StrokeKind::Inside,
                );
                paint_icon(
                    painter,
                    icon,
                    badge.center(),
                    13.0,
                    if *value { pal.accent } else { pal.text_muted },
                );

                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(rich_medium(title, 13.0, pal.text_primary));
                    ui.label(RichText::new(subtitle).size(11.5).color(pal.text_secondary));
                });

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    changed = widgets::ios_switch(ui, value, &pal.theme_palette()).changed();
                });
            });
        },
    );
    changed
}

#[allow(clippy::too_many_arguments)]
fn draw_media_weather(
    ui: &mut Ui,
    st: &mut SharedState,
    state_handle: &AppStateHandle,
    city_draft: &mut String,
    slider_dirty: &mut bool,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
) {
    page_header(
        ui,
        pal,
        "Media & Weather",
        "Now playing, lyrics, and live conditions.",
    );
    subsection_header(ui, pal, "Weather");

    let mut submit_weather = false;
    setting_row(
        ui,
        pal,
        highlight,
        "weather_city",
        "Weather location",
        Some("City or region for live conditions"),
        |ui| {
            let resp = widgets::sleek_input(
                ui,
                city_draft,
                "City or region",
                220.0,
                &pal.theme_palette(),
            );
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                submit_weather = true;
            }
            if widgets::pill_button(
                ui,
                "Save & Refresh",
                pal.text_primary,
                pal.canvas_bg,
                &pal.theme_palette(),
            )
            .clicked()
            {
                submit_weather = true;
            }
        },
    );

    if submit_weather && !city_draft.trim().is_empty() {
        st.config.weather_city = city_draft.trim().to_string();
        st.config.save();
        weather::refresh_weather_now(state_handle.clone());
        st.set_status(format!("Updating weather for {}", st.config.weather_city));
    }

    let temp_text = match st.weather.temp_c {
        Some(temp) if st.config.weather_fahrenheit => {
            format!("{:.0}°F", temp * 9.0 / 5.0 + 32.0)
        }
        Some(temp) => format!("{:.0}°C", temp),
        None => "--".to_string(),
    };
    let current_line = if st.weather.city.trim().is_empty() {
        "Waiting for weather data...".to_string()
    } else {
        format!(
            "Current: {} · {} · {}",
            st.weather.city, st.weather.condition, temp_text
        )
    };
    ui.label(
        RichText::new(current_line)
            .size(11.5)
            .color(pal.text_secondary),
    );

    if toggle_row(
        ui,
        pal,
        highlight,
        "weather_fahrenheit",
        &mut st.config.weather_fahrenheit,
        "Use Fahrenheit (°F)",
        None,
    ) {
        st.config.save();
    }

    ui.add_space(6.0);
    subsection_header(ui, pal, "Now Playing");

    if toggle_row(
        ui,
        pal,
        highlight,
        "media_ambient_color",
        &mut st.config.media_ambient_color,
        "Dynamic colors from album art",
        Some("Tint the HUD from album art"),
    ) {
        st.config.save();
    }

    if st.config.media_ambient_color {
        let (_, commit) = slider_row(
            ui,
            pal,
            highlight,
            "media_blur_pct",
            "Backdrop blur",
            None,
            &mut st.config.media_blur_pct,
            0.0,
            100.0,
            "%",
            slider_dirty,
        );
        if commit {
            st.config.save();
        }
    }

    if toggle_row(
        ui,
        pal,
        highlight,
        "show_lyrics",
        &mut st.config.show_lyrics,
        "Show synced lyrics",
        Some("Live lyrics beside Now Playing"),
    ) {
        st.config.save();
        if st.config.show_lyrics && st.media.has_track() {
            lyrics::fetch_lyrics_async(
                state_handle.clone(),
                st.media.artist.clone(),
                st.media.title.clone(),
                st.media.track_key(),
            );
        }
    }

    let media_slots = [
        (
            MediaRightSlot::Visualizer,
            MediaRightSlot::Visualizer.label(),
        ),
        (MediaRightSlot::Time, MediaRightSlot::Time.label()),
        (MediaRightSlot::Date, MediaRightSlot::Date.label()),
        (MediaRightSlot::Weather, MediaRightSlot::Weather.label()),
        (MediaRightSlot::Battery, MediaRightSlot::Battery.label()),
        (MediaRightSlot::Off, MediaRightSlot::Off.label()),
    ];
    let mut slot_changed = false;
    setting_row(
        ui,
        pal,
        highlight,
        "compact_media_right",
        "Playing right slot",
        Some("Replaces the EQ visualizer"),
        |ui| {
            slot_changed = widgets::segmented_control(
                ui,
                "seg_media_right_slot",
                &mut st.config.compact_media_right,
                &media_slots,
                &pal.theme_palette(),
            );
        },
    );
    if slot_changed {
        st.config.save();
    }
}

fn draw_widget_settings(
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    ping_draft: &mut Option<String>,
) {
    page_header(
        ui,
        pal,
        "Widgets & Reminders",
        "Customize the dashboard and configure its widgets.",
    );

    let heading = ui.label(rich_semibold("Dashboard widgets", 12.5, pal.text_primary));
    if is_highlighted(highlight, "widget_layout") {
        heading.scroll_to_me(Some(Align::Min));
    }
    ui.add_space(6.0);
    if draw_widget_layout(ui, pal, &mut st.config.widgets.layout) {
        st.config.save();
    }
    ui.add_space(12.0);
    draw_ping_target(ui, st, pal, highlight, ping_draft);
    ui.add_space(18.0);
    subsection_header(ui, pal, "Telemetry & Hardware");

    if toggle_row(
        ui,
        pal,
        highlight,
        "show_perf_strip",
        &mut st.config.show_perf_strip_in_compact,
        "Show telemetry strip in collapsed bar",
        Some("Live FPS, CPU, GPU, and RAM"),
    ) {
        st.config.save();
    }

    let cpu_name = if st.perf.cpu_name.trim().is_empty() {
        "Detecting...".to_string()
    } else {
        st.perf.cpu_name.clone()
    };
    value_row(ui, pal, highlight, "perf_cpu", "CPU", &cpu_name);

    let gpu_name = if st.perf.gpu.name.trim().is_empty() {
        "Detecting...".to_string()
    } else {
        st.perf.gpu.name.clone()
    };
    value_row(ui, pal, highlight, "perf_gpu", "GPU", &gpu_name);

    ui.add_space(6.0);
    subsection_header(ui, pal, "Focus Timer");

    setting_row(
        ui,
        pal,
        highlight,
        "focus_presets",
        "Focus timer presets",
        None,
        |ui| {
            let presets = [
                ("25 / 5 Classic", 25_u32, 5_u32),
                ("50 / 10 Deep", 50_u32, 10_u32),
                ("15 / 3 Sprint", 15_u32, 3_u32),
            ];
            for (label, work, brk) in presets.into_iter().rev() {
                let active =
                    st.config.focus_work_mins == work && st.config.focus_short_break_mins == brk;
                let bg = if active { pal.text_primary } else { pal.hover };
                let fg = if active {
                    pal.canvas_bg
                } else {
                    pal.text_primary
                };
                if widgets::pill_button(ui, label, bg, fg, &pal.theme_palette()).clicked() {
                    st.config.focus_work_mins = work;
                    st.config.focus_short_break_mins = brk;
                    st.config.save();
                    st.focus.phase = FocusPhase::Work;
                    st.focus.total_secs = work * 60;
                    st.focus.remaining_secs = work * 60;
                    st.focus.running = false;
                    st.set_status(format!("Focus preset set to {work}/{brk} min"));
                }
            }
        },
    );
}

enum WidgetLayoutChange {
    Add(WidgetKind),
    Remove(usize),
    Move(usize, usize),
}

fn draw_widget_layout(ui: &mut Ui, pal: &SettingsPalette, layout: &mut Vec<WidgetKind>) -> bool {
    let mut change = None;
    ui.columns(2, |cols| {
        widget_column(&mut cols[0], pal, "On dashboard", |ui| {
            if layout.is_empty() {
                ui.label(rich_medium("Choose a widget to add it", 11.5, pal.text_secondary));
            }
            for (index, &kind) in layout.iter().enumerate() {
                ui.push_id(kind, |ui| {
                    ui.horizontal(|ui| {
                        let mut selected = true;
                        if ui.checkbox(&mut selected, kind.label()).changed() {
                            change = Some(WidgetLayoutChange::Remove(index));
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add_enabled(index + 1 < layout.len(), egui::Button::new("↓"))
                                .on_hover_text("Move later")
                                .clicked()
                            {
                                change = Some(WidgetLayoutChange::Move(index, index + 1));
                            }
                            if ui
                                .add_enabled(index > 0, egui::Button::new("↑"))
                                .on_hover_text("Move earlier")
                                .clicked()
                            {
                                change = Some(WidgetLayoutChange::Move(index, index.saturating_sub(1)));
                            }
                        });
                    });
                });
            }
        });
        widget_column(&mut cols[1], pal, "Available", |ui| {
            if layout.len() == WidgetKind::ALL.len() {
                ui.label(rich_medium("All widgets added", 11.5, pal.text_secondary));
            }
            for kind in WidgetKind::ALL.into_iter().filter(|kind| !layout.contains(kind)) {
                let mut selected = false;
                if ui.checkbox(&mut selected, kind.label()).changed() {
                    change = Some(WidgetLayoutChange::Add(kind));
                }
            }
        });
    });

    match change {
        Some(WidgetLayoutChange::Add(kind)) => layout.push(kind),
        Some(WidgetLayoutChange::Remove(index)) => {
            layout.remove(index);
        }
        Some(WidgetLayoutChange::Move(from, to)) => layout.swap(from, to),
        None => return false,
    }
    true
}

fn widget_column(
    ui: &mut Ui,
    pal: &SettingsPalette,
    title: &str,
    contents: impl FnOnce(&mut Ui),
) {
    Frame::new()
        .fill(pal.sidebar_bg)
        .corner_radius(10)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(176.0);
            ui.label(rich_semibold(title, 11.5, pal.text_secondary));
            ui.add_space(6.0);
            contents(ui);
        });
}

fn draw_ping_target(
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    draft: &mut Option<String>,
) {
    let current = st.config.widgets.ping_target;
    let draft = draft.get_or_insert_with(|| current.to_string());
    let mut apply = None;
    setting_row(ui, pal, highlight, "ping_target", "Ping target", None, |ui| {
        ui.allocate_ui_with_layout(Vec2::new(218.0, 24.0), Layout::left_to_right(Align::Center), |ui| {
            let input = widgets::sleek_input(ui, draft, "IPv4 or IPv6", 157.0, &pal.theme_palette());
            let parsed = draft.trim().parse::<IpAddr>().ok();
            let submit = ui
                .add_enabled(parsed.is_some_and(|ip| ip != current), egui::Button::new("Save"))
                .clicked()
                || (input.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)));
            if submit {
                apply = parsed;
            }
        });
    });
    if let Some(ip) = apply {
        *draft = ip.to_string();
        if ip != current {
            st.config.widgets.ping_target = ip;
            st.config.save();
        }
    }
    if draft.trim().parse::<IpAddr>().is_err() {
        ui.label(rich_medium("Enter a valid IPv4 or IPv6 address.", 11.5, pal.danger));
    } else {
        ui.label(rich_medium(
            "One probe about every 2 seconds while the Ping card is visible.",
            11.5,
            pal.text_secondary,
        ));
    }
}

fn draw_reminders(
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    title: &mut String,
    interval: &mut String,
) {
    ui.add_space(6.0);
    subsection_header(ui, pal, "In-Game Reminders");
    let theme = pal.theme_palette();
    let mut add = false;
    setting_row(
        ui,
        pal,
        highlight,
        "in_game_reminders",
        "Add reminder",
        Some("Repeat at a set interval"),
        |ui| {
            add = widgets::pill_button(ui, "Add", pal.active_nav, pal.text_primary, &theme).clicked();
            let minutes = widgets::sleek_input(ui, interval, "30m", 48.0, &theme);
            let name = widgets::sleek_input(ui, title, "Reminder title", 144.0, &theme);
            add |= (minutes.lost_focus() || name.lost_focus())
                && ui.input(|input| input.key_pressed(egui::Key::Enter));
        },
    );

    let mut changed = false;
    if add {
        if title.trim().is_empty() {
            st.set_status("Enter a reminder title first");
        } else {
            st.config.reminders.push(InGameReminder {
                id: format!("rem-{}", chrono::Local::now().timestamp_millis()),
                title: title.trim().to_owned(),
                interval_minutes: interval.trim().trim_end_matches('m').parse::<u32>().unwrap_or(30).max(1),
                enabled: true,
            });
            title.clear();
            interval.clear();
            changed = true;
        }
    }

    let mut remove = None;
    for (index, reminder) in st.config.reminders.iter_mut().enumerate() {
        ui.push_id(&reminder.id, |ui| {
            ui.horizontal(|ui| {
                changed |= widgets::ios_switch(ui, &mut reminder.enabled, &theme).changed();
                ui.add(
                    egui::Label::new(rich_medium(&reminder.title, 12.0, pal.text_primary))
                        .truncate(),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::icon_btn(
                        ui,
                        Icon::Trash,
                        20.0,
                        pal.hover,
                        pal.text_secondary,
                        "Remove reminder",
                    )
                    .clicked()
                    {
                        remove = Some(index);
                    }
                    ui.label(rich_medium(
                        format!("{} min", reminder.interval_minutes),
                        11.0,
                        pal.text_secondary,
                    ));
                });
            });
        });
    }
    if let Some(index) = remove {
        st.config.reminders.remove(index);
        changed = true;
    }
    if changed {
        st.config.save();
    }
}

fn value_row(
    ui: &mut Ui,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    id: &'static str,
    title: &str,
    value: &str,
) {
    setting_row(ui, pal, highlight, id, title, None, |ui| {
        ui.add(
            egui::Label::new(
                RichText::new(value)
                    .size(11.5)
                    .monospace()
                    .color(pal.text_secondary),
            )
            .truncate(),
        );
    });
}

fn draw_notifications(
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
) {
    page_header(
        ui,
        pal,
        "Notifications & Shortcuts",
        "Do Not Disturb, history, and system controls.",
    );
    subsection_header(ui, pal, "Notifications");

    if toggle_row(
        ui,
        pal,
        highlight,
        "dnd",
        &mut st.config.dnd_enabled,
        "Do Not Disturb",
        Some("Silence popup toasts"),
    ) {
        st.config.save();
    }

    let history = format!(
        "{} stored ({} unread)",
        st.notifications.len(),
        st.unread_notifications
    );
    let mut clear_all = false;
    setting_row(
        ui,
        pal,
        highlight,
        "notification_history",
        "Notification history",
        Some(history.as_str()),
        |ui| {
            clear_all = widgets::pill_button(
                ui,
                "Clear All",
                pal.hover,
                pal.text_primary,
                &pal.theme_palette(),
            )
            .clicked();
        },
    );
    if clear_all {
        st.notifications.clear();
        st.unread_notifications = 0;
        st.active_toast = None;
    }

    ui.add_space(6.0);
    subsection_header(ui, pal, "Shortcuts");
    setting_row(
        ui,
        pal,
        highlight,
        "mic_shortcut",
        "Toggle system microphone mute",
        Some("Global mute shortcut"),
        |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for part in ["M", "+", "Alt", "+", "Ctrl"] {
                if part == "+" {
                    ui.label(RichText::new(part).size(10.5).color(pal.text_muted));
                } else {
                    keycap(ui, pal, part);
                }
            }
        },
    );
}

fn keycap(ui: &mut Ui, pal: &SettingsPalette, label: &str) {
    Frame::NONE
        .fill(pal.hover)
        .corner_radius(CornerRadius::same(5))
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(
                RichText::new(label)
                    .size(10.5)
                    .monospace()
                    .color(pal.text_primary),
            );
        });
}
