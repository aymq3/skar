use crate::config::{AppConfig, EnabledTabs};
use crate::hud::icons::{paint_icon, Icon};
use crate::platform;
use crate::state::{AppStateHandle, SharedState};
use crate::theme::{font_medium, font_semibold, rich_medium};
use egui::{
    Align, Align2, Color32, CornerRadius, Frame, Id, LayerId, Layout, Order, Pos2, Rect, Response,
    RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, ViewportBuilder, ViewportCommand,
    ViewportId,
};
use crate::i18n::t;
use std::time::Instant;

mod agent_hooks;
mod bar;
mod capture;
mod command_settings;
mod controls;
mod files;
mod help;
mod layout;
mod look;
mod media;
mod notifications;
mod opening;
mod position;
mod search;
mod setup;
#[cfg(any(windows, target_os = "linux"))]
mod shortcut;
mod system;
mod widgets;

use layout::{
    apply_settings_visuals, hairline, mini_icon_button, SettingsPalette,
};
use search::{search_settings, visible_row, SettingMeta};

const SIDEBAR_WIDTH: f32 = 200.0;
const SIDEBAR_FOOTER_HEIGHT: f32 = 42.0;

const GENERAL_SECTIONS: &[SettingsSection] = &[
    SettingsSection::Look,
    SettingsSection::Position,
    SettingsSection::Bar,
    SettingsSection::Tabs,
    SettingsSection::Opening,
    SettingsSection::System,
];

const FEATURE_SECTIONS: &[SettingsSection] = &[
    SettingsSection::Media,
    SettingsSection::Controls,
    SettingsSection::Capture,
    SettingsSection::Files,
    SettingsSection::Widgets,
    SettingsSection::Commands,
    SettingsSection::Agents,
    SettingsSection::Notifications,
];

#[derive(Default, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum SettingsSection {
    #[default]
    Look,
    Position,
    Bar,
    Tabs,
    Opening,
    System,
    Media,
    Controls,
    Capture,
    Files,
    Widgets,
    Commands,
    Agents,
    Notifications,
}

impl SettingsSection {
    fn label(self) -> std::borrow::Cow<'static, str> {
        crate::i18n::paint_translation(self.search_label())
    }

    fn search_label(self) -> std::borrow::Cow<'static, str> {
        match self {
            Self::Look => rust_i18n::t!("settings.look"),
            Self::Position => rust_i18n::t!("settings.position"),
            Self::Tabs => rust_i18n::t!("settings.tabs"),
            Self::Bar => rust_i18n::t!("settings.bar"),
            Self::Opening => rust_i18n::t!("settings.opening"),
            Self::System => rust_i18n::t!("settings.system"),
            Self::Media => rust_i18n::t!("settings.media"),
            Self::Controls => rust_i18n::t!("settings.controls"),
            Self::Capture => rust_i18n::t!("settings.capture"),
            Self::Files => rust_i18n::t!("settings.files"),
            Self::Widgets => rust_i18n::t!("settings.widgets"),
            Self::Commands => rust_i18n::t!("settings.commands"),
            Self::Agents => rust_i18n::t!("settings.agents"),
            Self::Notifications => rust_i18n::t!("settings.notifications"),
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Look => Icon::Palette,
            Self::Position => Icon::Monitor,
            Self::Tabs => Icon::Grid,
            Self::Bar => Icon::Notch,
            Self::Opening => Icon::AppWindow,
            Self::System => Icon::Settings,
            Self::Media => Icon::Music,
            Self::Controls => Icon::Controls,
            Self::Capture => Icon::Video,
            Self::Files => Icon::Folder,
            Self::Widgets => Icon::Dashboard,
            Self::Commands => Icon::Rocket,
            Self::Agents => Icon::Terminal,
            Self::Notifications => Icon::Bell,
        }
    }

    fn tab_enabled(self, tabs: &EnabledTabs) -> bool {
        match self {
            Self::Media => tabs.media,
            Self::Controls => tabs.controls,
            Self::Files => tabs.shelf || tabs.downloads || tabs.clipboard,
            Self::Widgets => tabs.widgets,
            Self::Agents => tabs.agents,
            Self::Notifications => tabs.notifications,
            _ => true,
        }
    }
}

pub struct SettingsWindowState {
    commands: command_settings::Editor,
    pub open: bool,
    section: SettingsSection,
    displayed_section: SettingsSection,
    section_changed_at: Instant,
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
    widgets_ui: widgets::WidgetsUi,
    capture_ui: capture::CaptureUi,
    #[cfg(any(windows, target_os = "linux"))]
    shortcut_ui: shortcut::ShortcutUi,
    agent_hooks: agent_hooks::AgentHooksUi,
    wayland_banner_dismissed: bool,
    help: help::HelpUi,
    /// First-run setup, shown in place of the pages.
    setup: Option<setup::Setup>,
    monitors: Vec<platform::MonitorInfo>,
    monitors_refreshed_at: Option<Instant>,
}

impl Default for SettingsWindowState {
    fn default() -> Self {
        Self {
            commands: command_settings::Editor::default(),
            open: false,
            section: SettingsSection::default(),
            displayed_section: SettingsSection::default(),
            section_changed_at: Instant::now(),
            search_query: String::new(),
            search_selected: 0,
            typing: false,
            city_draft: String::new(),
            city_initialized: false,
            position_initialized: false,
            slider_dirty: false,
            highlight_key: None,
            reminder_title: String::new(),
            reminder_interval: String::new(),
            widgets_ui: widgets::WidgetsUi::default(),
            capture_ui: capture::CaptureUi::default(),
            #[cfg(any(windows, target_os = "linux"))]
            shortcut_ui: Default::default(),
            agent_hooks: agent_hooks::AgentHooksUi::default(),
            wayland_banner_dismissed: false,
            help: help::HelpUi::default(),
            setup: None,
            monitors: Vec::new(),
            monitors_refreshed_at: None,
        }
    }
}

impl SettingsWindowState {
    /// Opens the setup pages on the very first start.
    pub fn new(config: &AppConfig) -> Self {
        Self {
            open: !config.setup_done,
            setup: (!config.setup_done).then(setup::Setup::default),
            ..Self::default()
        }
    }

    /// The HUD's settings button.
    pub fn toggle(&mut self, config: &mut AppConfig) {
        self.open = !self.open;
        if !self.open {
            self.finish_setup(config);
        }
    }

    /// Closing setup counts as finishing it; it can be run again from System.
    fn finish_setup(&mut self, config: &mut AppConfig) {
        if self.setup.take().is_some() && !config.setup_done {
            config.setup_done = true;
            config.save();
        }
    }

    pub fn open_commands(&mut self) {
        self.open = true;
        self.setup = None;
        self.section = SettingsSection::Commands;
        self.search_query.clear();
    }

    pub fn open_widgets(&mut self) {
        self.open = true;
        self.setup = None;
        self.section = SettingsSection::Widgets;
        self.search_query.clear();
        self.highlight_key = Some(("widget_layout", Instant::now()));
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        state: &AppStateHandle,
        mon: crate::platform::MonitorGeometry,
    ) {
        #[cfg(any(windows, target_os = "linux"))]
        if !self.open || self.section != self.displayed_section {
            self.shortcut_ui.stop();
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
        let (win_w, win_h) = if self.setup.is_some() {
            (640.0_f32, 480.0_f32)
        } else {
            (860.0, 640.0)
        };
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
            .with_min_inner_size([640.0, 460.0])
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

            #[cfg(any(windows, target_os = "linux"))]
            let recording = self.shortcut_ui.is_recording();
            #[cfg(not(any(windows, target_os = "linux")))]
            let recording = false;
            let esc_is_free = !self.typing
                && self.search_query.is_empty()
                && !recording
                && !vctx.memory(|memory| memory.any_popup_open());
            if vctx.input(|i| {
                (esc_is_free && i.key_pressed(egui::Key::Escape))
                    || (i.modifiers.command && i.key_pressed(egui::Key::W))
            }) {
                keep_open = false;
            }

            if let Some(setup) = &mut self.setup {
                let mut finished = false;
                egui::CentralPanel::default()
                    .frame(Frame::NONE.fill(pal.canvas_bg).inner_margin(egui::Margin {
                        left: 28,
                        right: 12,
                        top: 6,
                        bottom: 16,
                    }))
                    .show(vctx, |ui| {
                        let panel_rect = ui.max_rect();
                        draw_central_top_strip(ui, vctx, &pal, &mut keep_open);
                        finished = setup.draw(ui, &mut st, &mut self.help, &pal);
                        // Above the row of dots and buttons.
                        let above = Rect::from_min_max(
                            panel_rect.min,
                            panel_rect.max - Vec2::new(0.0, setup::FOOTER),
                        );
                        draw_status_toast(ui, &pal, &st, above);
                    });
                paint_window_border(vctx, &pal);
                if finished {
                    // The first time there's nothing to go back to.
                    keep_open = st.config.setup_done;
                    self.finish_setup(&mut st.config);
                }
                return;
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
                        if let Some(section) = draw_navigation(
                            ui,
                            &pal,
                            self.section,
                            &st.config.enabled_tabs,
                            st.config.reduce_motion,
                        ) {
                            self.section = section;
                        }
                    } else {
                        self.draw_search_results(ui, vctx, &pal, &query, &st.config);
                    }

                    draw_sidebar_footer(ui, &pal, &mut st, &mut keep_open);
                });

            if self.displayed_section != self.section {
                self.displayed_section = self.section;
                self.section_changed_at = Instant::now();
            }
            let transition = if st.config.reduce_motion {
                1.0
            } else {
                (self.section_changed_at.elapsed().as_secs_f32() / 0.16).clamp(0.0, 1.0)
            };
            let eased = 1.0 - (1.0 - transition).powi(3);
            if transition < 1.0 {
                vctx.request_repaint();
            }

            let section = self.section;
            let highlight = self.highlight_key;
            egui::CentralPanel::default()
                .frame(Frame::NONE.fill(pal.canvas_bg).inner_margin(egui::Margin {
                    left: 28,
                    right: 12,
                    top: 6,
                    bottom: 16,
                }))
                .show(vctx, |ui| {
                    let panel_rect = ui.max_rect();
                    draw_central_top_strip(ui, vctx, &pal, &mut keep_open);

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
                                    ui.set_max_width(ui.available_width().min(600.0));
                                    let y_offset = (1.0 - eased) * 8.0;
                                    if y_offset > 0.0 {
                                        ui.add_space(y_offset);
                                    }
                                    if eased < 1.0 {
                                        ui.multiply_opacity(eased);
                                    }
                                    self.draw_section(ui, section, &mut st, state, &pal, highlight);
                                });
                        });

                    draw_status_toast(ui, &pal, &st, panel_rect);
                });

            let full = vctx.screen_rect();
            paint_window_border(vctx, &pal).line_segment(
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
            if let Ok(mut st) = state.lock() {
                self.finish_setup(&mut st.config);
                if std::mem::take(&mut self.slider_dirty) {
                    st.config.save();
                }
            }
            self.open = false;
            self.position_initialized = false;
        }
    }

    fn draw_section(
        &mut self,
        ui: &mut Ui,
        section: SettingsSection,
        st: &mut SharedState,
        state: &AppStateHandle,
        pal: &SettingsPalette,
        highlight: Option<(&'static str, Instant)>,
    ) {
        match section {
            SettingsSection::Look => {
                look::draw(ui, st, &mut self.slider_dirty, pal, highlight);
            }
            SettingsSection::Position => {
                position::draw(
                    ui,
                    st,
                    &mut self.slider_dirty,
                    pal,
                    highlight,
                    &self.monitors,
                );
            }
            SettingsSection::Tabs => {
                layout::page_header(ui, pal, "Tabs");
                layout::record_id("hud_tabs");
                ui.label(crate::i18n::ui("Choose which tabs appear in the expanded notch. Select a tab to show or hide it."));
                ui.add_space(12.0);
                setup::tabs(ui, st, pal);
            }
            SettingsSection::Bar => {
                bar::draw(ui, st, state, pal, highlight);
            }
            SettingsSection::Opening => {
                opening::draw(ui, st, &mut self.slider_dirty, pal, highlight);
            }
            SettingsSection::System => {
                if system::draw(
                    ui,
                    st,
                    &mut self.wayland_banner_dismissed,
                    &mut self.help,
                    pal,
                    highlight,
                ) {
                    self.setup = Some(setup::Setup::default());
                    self.search_query.clear();
                    self.typing = false;
                }
            }
            SettingsSection::Media => {
                media::draw(ui, st, state, &mut self.slider_dirty, pal, highlight);
            }
            SettingsSection::Controls => {
                controls::draw(
                    ui,
                    st,
                    #[cfg(any(windows, target_os = "linux"))]
                    &mut self.shortcut_ui,
                    pal,
                    highlight,
                );
            }
            SettingsSection::Capture => {
                capture::draw(
                    ui,
                    st,
                    &mut self.capture_ui,
                    #[cfg(any(windows, target_os = "linux"))]
                    &mut self.shortcut_ui,
                    pal,
                    highlight,
                );
            }
            SettingsSection::Files => {
                files::draw(ui, st, &mut self.slider_dirty, pal, highlight);
            }
            SettingsSection::Widgets => {
                widgets::draw(
                    ui,
                    st,
                    state,
                    &mut self.city_draft,
                    pal,
                    highlight,
                    &mut self.widgets_ui,
                );
            }
            SettingsSection::Commands => {
                self.commands
                    .draw(ui, st, &mut self.slider_dirty, pal, highlight);
            }
            SettingsSection::Agents => {
                self.agent_hooks.draw(ui, st, pal, highlight);
            }
            SettingsSection::Notifications => {
                notifications::draw(
                    ui,
                    st,
                    pal,
                    highlight,
                    &mut self.reminder_title,
                    &mut self.reminder_interval,
                );
            }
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
                RichText::new(crate::i18n::ui("No settings found"))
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

fn paint_window_border(ctx: &egui::Context, pal: &SettingsPalette) -> egui::Painter {
    crate::hud::widgets::paint_focus_ring(ctx, pal.accent);
    let chrome = ctx.layer_painter(LayerId::new(
        Order::Foreground,
        Id::new("settings_window_chrome"),
    ));
    chrome.rect_stroke(
        ctx.screen_rect().shrink(0.5),
        CornerRadius::ZERO,
        Stroke::new(1.0_f32, pal.outer_border),
        StrokeKind::Inside,
    );
    chrome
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

    ui.add_space(10.0);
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
                    let desired = (ui.available_width() - 52.0).max(48.0);
                    ui.add(
                        egui::TextEdit::singleline(query)
                            .id(id)
                            .hint_text(
                                RichText::new(crate::i18n::ui("Search settings"))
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
                                RichText::new(crate::i18n::ui("Ctrl+F"))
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
    tabs: &EnabledTabs,
    reduce_motion: bool,
) -> Option<SettingsSection> {
    let groups = [
        (t!("settings.general"), GENERAL_SECTIONS),
        (t!("settings.features"), FEATURE_SECTIONS),
    ];

    let mut selected = None;
    egui::ScrollArea::vertical()
        .id_salt("settings_navigation")
        .max_height((ui.available_height() - SIDEBAR_FOOTER_HEIGHT).max(72.0))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let nav_top = ui.next_widget_position().y;
            let pill_slot = ui.painter().add(Shape::Noop);
            let mut active_rect: Option<Rect> = None;

            for (group_idx, (group_label, sections)) in groups.iter().enumerate() {
                ui.add_space(if group_idx == 0 { 6.0 } else { 8.0 });
                ui.label(
                    RichText::new(&**group_label)
                        .font(font_semibold(10.0))
                        .color(pal.text_muted),
                );
                ui.add_space(2.0);
                for &section in *sections {
                    let (rect, clicked) = nav_row(
                        ui,
                        pal,
                        section,
                        current == section,
                        section.tab_enabled(tabs),
                    );
                    if current == section {
                        active_rect = Some(rect);
                    }
                    if clicked {
                        selected = Some(section);
                    }
                }
            }

            if let Some(target_rect) = active_rect {
                let target_rel_y = target_rect.min.y - nav_top;
                let anim_rel_y = ui.ctx().animate_value_with_time(
                    Id::new("settings_nav_pill_y"),
                    target_rel_y,
                    if reduce_motion { 0.0 } else { 0.14 },
                );
                let pill_rect = Rect::from_min_size(
                    Pos2::new(target_rect.min.x, nav_top + anim_rel_y),
                    target_rect.size(),
                );
                ui.painter().set(
                    pill_slot,
                    Shape::rect_filled(pill_rect, CornerRadius::same(6), pal.active_nav),
                );
            }
        });
    selected
}

fn nav_row(
    ui: &mut Ui,
    pal: &SettingsPalette,
    section: SettingsSection,
    active: bool,
    enabled: bool,
) -> (Rect, bool) {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::click());
    if !active && resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), pal.hover);
    }

    let fg = if !enabled {
        pal.text_muted
    } else if active || resp.hovered() {
        pal.text_primary
    } else {
        pal.text_secondary
    };
    paint_icon(
        ui.painter(),
        section.icon(),
        Pos2::new(rect.min.x + 17.5, rect.center().y),
        13.0,
        fg,
    );
    let label = section.label();
    let galley = egui::WidgetText::from(egui::RichText::new(label.as_ref()).font(font_medium(12.5)))
        .into_galley(ui, Some(egui::TextWrapMode::Truncate), rect.width() - 35.0, egui::TextStyle::Body);
    if galley.elided {
        resp.clone().on_hover_text(label.as_ref());
    }
    let pos = Pos2::new(rect.min.x + 29.0, rect.center().y - galley.size().y * 0.5);
    ui.painter().galley(pos, galley, fg);
    (rect, resp.clicked())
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
    let title = egui::WidgetText::from(rich_medium(crate::i18n::ui(meta.title), 12.0, pal.text_primary)).into_galley(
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
        meta.section.label(),
        font_medium(10.0),
        pal.text_muted,
    );
    resp
}

fn chrome_button(
    ui: &mut Ui,
    rect: Rect,
    icon: Icon,
    color: Color32,
    pal: &SettingsPalette,
    tooltip: &str,
) -> Response {
    let resp = ui.interact(rect, ui.id().with(("chrome", tooltip)), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), pal.hover);
    }
    paint_icon(ui.painter(), icon, rect.center(), 13.0, color);
    resp.on_hover_text(crate::i18n::ui(tooltip))
}

fn draw_central_top_strip(
    ui: &mut Ui,
    ctx: &egui::Context,
    pal: &SettingsPalette,
    keep_open: &mut bool,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::hover());
    let drag_rect = Rect::from_min_max(
        rect.min,
        Pos2::new((rect.max.x - 64.0).max(rect.min.x), rect.max.y),
    );
    let drag = ui.interact(drag_rect, ui.id().with("central_drag"), Sense::drag());
    if drag.drag_started() {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }

    let close_rect = Rect::from_min_size(
        Pos2::new(rect.max.x - 24.0, rect.center().y - 12.0),
        Vec2::splat(24.0),
    );
    let minimize_rect = Rect::from_min_size(
        Pos2::new(close_rect.min.x - 28.0, close_rect.min.y),
        Vec2::splat(24.0),
    );
    let min_col = if ui.rect_contains_pointer(minimize_rect) {
        pal.text_primary
    } else {
        pal.text_secondary
    };
    let close_col = if ui.rect_contains_pointer(close_rect) {
        pal.text_primary
    } else {
        pal.text_secondary
    };
    if chrome_button(ui, minimize_rect, Icon::Minimize, min_col, pal, "Minimize").clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
    }
    if chrome_button(ui, close_rect, Icon::Close, close_col, pal, "Close").clicked() {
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
        let (row_rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::hover());

        let quit_rect = Rect::from_min_size(
            Pos2::new(row_rect.max.x - 26.0, row_rect.center().y - 13.0),
            Vec2::splat(26.0),
        );
        let quit_resp = ui.interact(quit_rect, ui.id().with("footer_quit"), Sense::click());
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
            quit_rect.center(),
            13.0,
            pal.danger,
        );
        if quit_resp.on_hover_text(crate::i18n::ui("Quit Skar")).clicked() {
            st.quit_requested = true;
            *keep_open = false;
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
    use super::search::SEARCH_INDEX;
    use super::*;
    use crate::config::{HudShape, MediaText, ThemeKind};
    use std::collections::HashSet;
    use std::sync::{Arc, Mutex};

    #[test]
    #[ignore = "changes the process-wide locale; run on its own"]
    fn switch_all_languages_and_draw_settings() {
        let ctx = egui::Context::default();
        crate::install_modern_fonts(&ctx);
        let handle = Arc::new(Mutex::new(SharedState::new(AppConfig::default())));
        let mut win = SettingsWindowState::default();
        let pal = SettingsPalette::from_light(false);
        for &(code, _) in &crate::i18n::LANGUAGES[1..] {
            crate::i18n::init(code);
            let title = crate::i18n::translated("App language");
            assert_eq!(title == "App language", code == "en");
            assert_eq!(search_settings(&title.to_lowercase())[0].id, "language");
            assert_eq!(SettingsSection::Media.label(), crate::i18n::ui("Media"));
            for &section in GENERAL_SECTIONS.iter().chain(FEATURE_SECTIONS) {
                let raw = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(860.0, 640.0))),
                    ..Default::default()
                };
                let output = ctx.run(raw, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let mut st = handle.lock().unwrap();
                        st.config.language = code.to_owned();
                        win.draw_section(ui, section, &mut st, &handle, &pal, None);
                    });
                });
                assert!(!ctx.tessellate(output.shapes, output.pixels_per_point).is_empty());
            }
        }
        crate::i18n::init("en");
    }

    #[test]
    fn every_search_index_id_is_drawn_on_its_page_in_light_and_dark() {
        let all_sections: Vec<SettingsSection> = GENERAL_SECTIONS
            .iter()
            .chain(FEATURE_SECTIONS.iter())
            .copied()
            .collect();

        for light in [false, true] {
            let mut drawn_by_section: std::collections::HashMap<
                SettingsSection,
                HashSet<&'static str>,
            > = std::collections::HashMap::new();

            for &section in &all_sections {
                // Draw multiple configs to reveal every conditional row (e.g. Pastel, LiquidGlass,
                // Custom, FloatingIsland, browser_auto_hide, media_ambient_color, Lyrics).
                let configs = [
                    (ThemeKind::Pastel, HudShape::FloatingIsland, MediaText::Lyrics, true),
                    (ThemeKind::LiquidGlass, HudShape::Notch, MediaText::Title, false),
                    (ThemeKind::Custom, HudShape::Notch, MediaText::Title, true),
                ];

                let mut section_ids = HashSet::new();
                for (theme, shape, media_text, bools) in configs {
                    let mut shared = SharedState::new(AppConfig::default());
                    shared.config.settings_light_mode = light;
                    shared.config.theme = theme;
                    shared.config.shape = shape;
                    shared.config.compact_media_text = media_text;
                    shared.config.browser_auto_hide = bools;
                    shared.config.media_ambient_color = bools;
                    shared.config.fullscreen_overlay_mode = true;

                    let handle: AppStateHandle = Arc::new(Mutex::new(shared));
                    let mut win = SettingsWindowState {
                        open: true,
                        section,
                        displayed_section: section,
                        ..Default::default()
                    };

                    let ctx = egui::Context::default();
                    crate::install_modern_fonts(&ctx);
                    let pal = SettingsPalette::from_light(light);
                    apply_settings_visuals(&ctx, &pal);

                    let raw = egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(
                            Pos2::ZERO,
                            Vec2::new(860.0, 640.0),
                        )),
                        ..Default::default()
                    };

                    layout::clear_recorded_ids();
                    let _ = ctx.run(raw, |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            let mut st = handle.lock().unwrap();
                            win.draw_section(ui, section, &mut st, &handle, &pal, None);
                        });
                    });
                    section_ids.extend(layout::take_recorded_ids());
                }
                drawn_by_section.insert(section, section_ids);
            }

            for meta in SEARCH_INDEX {
                let ids = drawn_by_section
                    .get(&meta.section)
                    .unwrap_or_else(|| panic!("no drawn ids for section {:?}", meta.section));
                assert!(
                    ids.contains(meta.id),
                    "SEARCH_INDEX id {:?} was not drawn on section {:?} (light={})",
                    meta.id,
                    meta.section,
                    light
                );
            }
        }
    }
}
