use crate::config::{AppConfig, HudShape};
use crate::hud::icons::{paint_icon, Icon};
use crate::hud::widgets;
use crate::state::SharedState;
use crate::theme::{rich_medium, rich_semibold, ThemePalette};
use egui::{
    Align, Color32, CornerRadius, Frame, Layout, Pos2, Rect, Response, RichText, Sense, Stroke, Ui,
    Vec2,
};
use std::time::Instant;

pub(super) const ACCENT: Color32 = Color32::from_rgb(35, 131, 226);

#[cfg(test)]
thread_local! {
    static RECORDED_IDS: std::cell::RefCell<std::collections::HashSet<&'static str>> =
        std::cell::RefCell::new(std::collections::HashSet::new());
}

#[cfg(test)]
pub(super) fn clear_recorded_ids() {
    RECORDED_IDS.with(|ids| ids.borrow_mut().clear());
}

#[cfg(test)]
pub(super) fn take_recorded_ids() -> std::collections::HashSet<&'static str> {
    RECORDED_IDS.with(|ids| std::mem::take(&mut *ids.borrow_mut()))
}

#[inline]
pub(super) fn record_id(id: &'static str) {
    #[cfg(test)]
    RECORDED_IDS.with(|ids| {
        ids.borrow_mut().insert(id);
    });
    #[cfg(not(test))]
    let _ = id;
}

#[derive(Clone, Copy)]
pub(super) struct SettingsPalette {
    pub(super) sidebar_bg: Color32,
    pub(super) canvas_bg: Color32,
    pub(super) hover: Color32,
    pub(super) active_nav: Color32,
    pub(super) input_bg: Color32,
    pub(super) hairline: Color32,
    pub(super) outer_border: Color32,
    pub(super) text_primary: Color32,
    pub(super) text_secondary: Color32,
    pub(super) text_muted: Color32,
    pub(super) accent: Color32,
    pub(super) danger: Color32,
    pub(super) is_light: bool,
}

impl SettingsPalette {
    pub(super) fn from_light(is_light: bool) -> Self {
        if is_light {
            Self {
                sidebar_bg: Color32::from_rgb(255, 255, 255),
                canvas_bg: Color32::from_rgb(243, 243, 241),
                hover: Color32::from_rgb(235, 235, 232),
                active_nav: Color32::from_rgb(226, 226, 222),
                input_bg: Color32::from_rgb(246, 246, 244),
                hairline: Color32::from_rgb(226, 226, 222),
                outer_border: Color32::from_rgb(202, 202, 198),
                text_primary: Color32::from_rgb(18, 18, 18),
                text_secondary: Color32::from_rgb(84, 83, 80),
                text_muted: Color32::from_rgb(107, 106, 102),
                accent: Color32::from_rgb(24, 118, 210),
                danger: Color32::from_rgb(206, 34, 52),
                is_light: true,
            }
        } else {
            Self {
                sidebar_bg: Color32::from_rgb(32, 32, 32),
                canvas_bg: Color32::from_rgb(25, 25, 25),
                hover: Color32::from_rgb(42, 42, 42),
                active_nav: Color32::from_rgb(48, 48, 48),
                input_bg: Color32::from_rgb(38, 38, 38),
                hairline: Color32::from_rgb(46, 46, 46),
                outer_border: Color32::from_rgb(52, 52, 52),
                text_primary: Color32::from_rgb(239, 239, 239),
                text_secondary: Color32::from_rgb(155, 155, 155),
                text_muted: Color32::from_rgb(142, 142, 142),
                accent: ACCENT,
                danger: Color32::from_rgb(229, 83, 75),
                is_light: false,
            }
        }
    }

    pub(super) fn theme_palette(&self) -> ThemePalette {
        ThemePalette {
            bg: self.canvas_bg,
            surface: self.sidebar_bg,
            surface_hover: self.hover,
            tab_active_bg: self.active_nav,
            input_bg: self.input_bg,
            toggle_off: if self.is_light {
                Color32::from_rgb(148, 148, 143)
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
            success: if self.is_light {
                Color32::from_rgb(24, 158, 76)
            } else {
                Color32::from_rgb(48, 209, 88)
            },
            warning: if self.is_light {
                Color32::from_rgb(214, 128, 12)
            } else {
                Color32::from_rgb(255, 159, 10)
            },
            is_light: self.is_light,
        }
    }
}

pub(super) fn apply_settings_visuals(ctx: &egui::Context, pal: &SettingsPalette) {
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
        // Long pages keep a faint bar, so it's clear there's more below.
        style.spacing.scroll.dormant_handle_opacity = 0.35;
        style.spacing.item_spacing = Vec2::new(6.0, 4.0);
        style.spacing.button_padding = Vec2::new(8.0, 4.0);
    });
}

pub(super) fn is_highlighted(highlight: Option<(&'static str, Instant)>, id: &str) -> bool {
    match highlight {
        Some((key, at)) => key == id && at.elapsed().as_secs_f32() < 1.6,
        None => false,
    }
}

pub(super) fn should_scroll_highlight(highlight: Option<(&'static str, Instant)>, id: &str) -> bool {
    match highlight {
        Some((key, at)) => key == id && at.elapsed().as_secs_f32() < 0.08,
        None => false,
    }
}

pub(super) fn paint_highlight(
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

pub(super) fn check_highlight(
    ui: &Ui,
    pal: &SettingsPalette,
    rect: Rect,
    highlight: Option<(&'static str, Instant)>,
    id: &str,
) {
    if is_highlighted(highlight, id) {
        if should_scroll_highlight(highlight, id) {
            ui.scroll_to_rect(rect, Some(Align::Center));
        }
        paint_highlight(ui, pal, rect, highlight);
    }
}

pub(super) fn hairline(ui: &mut Ui, pal: &SettingsPalette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        Stroke::new(1.0_f32, pal.hairline),
    );
}

pub(super) fn page_header(ui: &mut Ui, pal: &SettingsPalette, title: &str) {
    ui.label(rich_semibold(crate::i18n::ui(title), 20.0, pal.text_primary));
    ui.add_space(16.0);
}

pub(super) fn page_header_with_tab(
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    title: &str,
    tab_id: &'static str,
    enabled: fn(&mut crate::config::EnabledTabs) -> &mut bool,
) {
    record_id(tab_id);
    let resp = ui.horizontal(|ui| {
        ui.label(rich_semibold(crate::i18n::ui(title), 20.0, pal.text_primary));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let flag = enabled(&mut st.config.enabled_tabs);
            if widgets::ios_switch(ui, flag, &pal.theme_palette())
                .on_hover_text("Show this tab in the HUD")
                .changed()
            {
                st.config.save();
            }
            ui.label(RichText::new(crate::i18n::ui("Show in HUD")).size(11.5).color(pal.text_secondary));
        });
    });
    check_highlight(ui, pal, resp.response.rect.expand(4.0), highlight, tab_id);
    ui.add_space(16.0);
}

pub(super) struct Group<'a> {
    pal: &'a SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    first: bool,
}

impl<'a> Group<'a> {
    fn before_row(&mut self, ui: &mut Ui) {
        if self.first {
            self.first = false;
        } else {
            hairline(ui, self.pal);
        }
    }

    pub(super) fn row(
        &mut self,
        ui: &mut Ui,
        id: &'static str,
        title: &str,
        description: Option<&str>,
        add_control: impl FnOnce(&mut Ui),
    ) {
        self.before_row(ui);
        setting_row_inner(
            ui,
            self.pal,
            self.highlight,
            id,
            title,
            None,
            description,
            Sense::hover(),
            add_control,
        );
    }

    pub(super) fn row_tagged(
        &mut self,
        ui: &mut Ui,
        id: &'static str,
        title: &str,
        tag: Option<&str>,
        description: Option<&str>,
        add_control: impl FnOnce(&mut Ui),
    ) {
        self.before_row(ui);
        setting_row_inner(
            ui,
            self.pal,
            self.highlight,
            id,
            title,
            tag,
            description,
            Sense::hover(),
            add_control,
        );
    }

    pub(super) fn toggle(
        &mut self,
        ui: &mut Ui,
        id: &'static str,
        value: &mut bool,
        title: &str,
        description: Option<&str>,
    ) -> bool {
        self.before_row(ui);
        let mut changed = false;
        let row = setting_row_inner(
            ui,
            self.pal,
            self.highlight,
            id,
            title,
            None,
            description,
            Sense::click(),
            |ui| {
                changed = widgets::ios_switch(ui, value, &self.pal.theme_palette()).changed();
            },
        );
        changed | toggled_by_row(row, value)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn slider(
        &mut self,
        ui: &mut Ui,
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
        let pal = self.pal;
        self.row(ui, id, title, description, |ui| {
            let resp = slider(
                ui,
                pal,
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

    pub(super) fn value(&mut self, ui: &mut Ui, id: &'static str, title: &str, value: &str) {
        let pal = self.pal;
        self.row(ui, id, title, None, |ui| {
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

    /// Custom row with a leading hairline when not first.
    pub(super) fn custom(&mut self, ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
        self.before_row(ui);
        ui.add_space(6.0);
        add_contents(ui);
        ui.add_space(6.0);
    }

    /// Supplementary block below the preceding row without a hairline.
    pub(super) fn note(&mut self, ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
        add_contents(ui);
        ui.add_space(4.0);
    }
}

pub(super) fn group(
    ui: &mut Ui,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    title: Option<&str>,
    add_contents: impl FnOnce(&mut Group<'_>, &mut Ui),
) {
    if let Some(title) = title {
        ui.label(rich_semibold(crate::i18n::ui(title), 11.5, pal.text_secondary));
        ui.add_space(6.0);
    }
    Frame::NONE
        .fill(pal.sidebar_bg)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(14, 4))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let mut grp = Group {
                pal,
                highlight,
                first: true,
            };
            add_contents(&mut grp, ui);
        });
    ui.add_space(14.0);
}

fn draw_title_and_tag(
    ui: &mut Ui,
    pal: &SettingsPalette,
    title: &str,
    tag: Option<&str>,
    max_w: f32,
) {
    if let Some(tag) = tag {
        ui.horizontal(|ui| {
            ui.set_max_width(max_w);
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.add(egui::Label::new(rich_medium(crate::i18n::ui(title), 13.0, pal.text_primary)).truncate());
            ui.label(RichText::new(tag).size(10.5).color(pal.text_muted));
        });
    } else {
        ui.add(egui::Label::new(rich_medium(crate::i18n::ui(title), 13.0, pal.text_primary)).truncate());
    }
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
    record_id(id);
    let min_h = if description.is_some() { 48.0 } else { 36.0 };
    let avail_w = ui.available_width();
    let row_pos = ui.next_widget_position();
    let row = ui.interact(
        Rect::from_min_size(row_pos, Vec2::new(avail_w, min_h)),
        ui.id().with(("row_hit", id)),
        sense,
    );

    let inner = ui.allocate_ui_with_layout(
        Vec2::new(avail_w, min_h),
        Layout::right_to_left(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.push_id(("ctrl", id), |ui| {
                add_control(ui);
            });
            let left_w = ui.available_width().max(40.0);
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, min_h),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_max_width(left_w);
                    ui.style_mut().interaction.selectable_labels = !sense.senses_click();
                    if let Some(desc) = description {
                        ui.vertical(|ui| {
                            ui.set_max_width(left_w);
                            ui.add_space(4.0);
                            ui.spacing_mut().item_spacing.y = 2.0;
                            draw_title_and_tag(ui, pal, title, tag, left_w);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(crate::i18n::ui(desc)).size(11.5).color(pal.text_secondary),
                                )
                                .wrap(),
                            );
                            ui.add_space(4.0);
                        });
                    } else {
                        draw_title_and_tag(ui, pal, title, tag, left_w);
                    }
                },
            );
        },
    );

    // Keep up with the keyboard on long pages.
    if ui.input(|i| i.key_pressed(egui::Key::Tab)) {
        let focused = ui.memory(|m| m.focused()).and_then(|id| ui.ctx().read_response(id));
        if focused.is_some_and(|resp| inner.response.rect.contains(resp.rect.center())) {
            ui.scroll_to_rect(inner.response.rect, None);
        }
    }

    check_highlight(ui, pal, inner.response.rect, highlight, id);
    row
}

fn toggled_by_row(row: Response, value: &mut bool) -> bool {
    let clicked = row.clicked();
    if clicked {
        *value = !*value;
        row.ctx.request_repaint();
    }
    if row.enabled() {
        row.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    clicked
}

pub(super) fn defaults() -> &'static AppConfig {
    static DEFAULTS: std::sync::OnceLock<AppConfig> = std::sync::OnceLock::new();
    DEFAULTS.get_or_init(AppConfig::default)
}

pub(super) fn reset_button<T: PartialEq>(
    ui: &mut Ui,
    pal: &SettingsPalette,
    value: &mut T,
    default: T,
) -> bool {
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

/// A slider in the page's style. Add its reset button after it, so it doesn't move.
pub(super) fn slider(ui: &mut Ui, pal: &SettingsPalette, slider: egui::Slider<'_>) -> Response {
    ui.scope(|ui| {
        ui.spacing_mut().slider_width = 120.0;
        ui.visuals_mut().selection.bg_fill = pal.accent;
        ui.add(slider)
    })
    .inner
}

pub(super) fn mini_icon_button(ui: &mut Ui, icon: Icon, size: f32, color: Color32) -> Response {
    let (rect, resp) = widgets::hit_area(ui, Vec2::splat(size));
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

pub(super) fn shape_control(ui: &mut Ui, st: &mut SharedState, pal: &SettingsPalette) -> bool {
    let items = [
        (HudShape::Notch, "Notch"),
        (HudShape::FloatingIsland, "Floating Island"),
    ];
    let changed = widgets::segmented_control(
        ui,
        "seg_shape",
        &mut st.config.shape,
        &items,
        &pal.theme_palette(),
    );
    if changed {
        st.style_dirty = true;
        st.config.save();
    }
    changed
}
