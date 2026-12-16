use crate::hud::icons::{paint_icon, Icon};
use crate::theme::{font_medium, ThemePalette};
use egui::{
    Align2, Color32, CornerRadius, FontId, Pos2, Rect, Response, RichText, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2,
};
use std::collections::VecDeque;

/// Elevated card (borderless on OLED Black, crisp 1px rim on Liquid Glass & Pastel)
pub fn glass_card<R>(
    ui: &mut Ui,
    pal: &ThemePalette,
    margin: f32,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let mut frame = egui::Frame::new()
        .fill(pal.surface)
        .corner_radius(CornerRadius::same(11))
        .inner_margin(margin);
    if pal.card_border != Color32::TRANSPARENT {
        frame = frame.stroke(Stroke::new(1.0_f32, pal.card_border));
    }
    if pal.is_light {
        frame = frame.shadow(egui::epaint::Shadow {
            offset: [0, 2],
            blur: 8,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(0, 0, 0, 18),
        });
    }
    frame.show(ui, add_contents)
}

/// Core iOS pill switch (with smooth animation, track rim, knob shadow & press squash)
pub fn ios_switch(ui: &mut Ui, value: &mut bool, pal: &ThemePalette) -> Response {
    let desired_size = Vec2::new(32.0, 18.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }

    let how_on = ui.ctx().animate_bool_responsive(response.id, *value);
    let track_color = lerp_color(pal.toggle_off, pal.success, how_on);
    let radius = rect.height() * 0.5;
    let p = ui.painter();

    p.rect_filled(rect, radius, track_color);
    p.rect_stroke(
        rect,
        radius,
        Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(0, 0, 0, if pal.is_light { 16 } else { 32 }),
        ),
        StrokeKind::Inside,
    );

    let knob_r = radius - 2.2;
    let knob_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
    let knob_c = Pos2::new(knob_x, rect.center().y);
    // Subtle knob drop shadow
    p.circle_filled(
        Pos2::new(knob_c.x, knob_c.y + 1.0),
        knob_r,
        Color32::from_rgba_unmultiplied(0, 0, 0, 42),
    );
    let press_k = if response.is_pointer_button_down_on() {
        0.92
    } else {
        1.0
    };
    p.circle_filled(knob_c, knob_r * press_k, Color32::WHITE);
    response
}

/// Compact inline iOS toggle (switch + label)
#[allow(dead_code)]
pub fn ios_toggle(ui: &mut Ui, value: &mut bool, label: &str, pal: &ThemePalette) -> Response {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 7.0;
        let mut response = ios_switch(ui, value, pal);
        if !label.is_empty() {
            let lbl_resp = ui.add(
                egui::Label::new(
                    RichText::new(crate::i18n::ui(label))
                        .size(11.5)
                        .color(pal.text_primary),
                )
                .sense(Sense::click()),
            );
            if lbl_resp.clicked() {
                *value = !*value;
                response.mark_changed();
            }
        }
        response
    })
    .inner
}

/// Apple / iOS Settings grouped row: label (+ optional helper text) on left, switch right-aligned
#[allow(dead_code)]
pub fn settings_toggle_row(
    ui: &mut Ui,
    value: &mut bool,
    label: &str,
    subtitle: Option<&str>,
    pal: &ThemePalette,
) -> Response {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new(crate::i18n::ui(label))
                    .font(font_medium(12.5))
                    .color(pal.text_primary),
            );
            if let Some(sub) = subtitle {
                ui.label(RichText::new(crate::i18n::ui(sub)).size(11.0).color(pal.text_secondary));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ios_switch(ui, value, pal)
        })
        .inner
    })
    .inner
}

/// Hairline row separator inside Settings cards
#[allow(dead_code)]
pub fn row_divider(ui: &mut Ui, pal: &ThemePalette) {
    ui.add_space(6.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    let col = if pal.is_light {
        Color32::from_rgba_unmultiplied(0, 0, 0, 14)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 16)
    };
    ui.painter()
        .line_segment([rect.left_center(), rect.right_center()], Stroke::new(1.0_f32, col));
    ui.add_space(6.0);
}

/// Joined Apple-style segmented control with smooth animated sliding thumb
pub fn segmented_control<T: Copy + PartialEq>(
    ui: &mut Ui,
    id_salt: &str,
    current: &mut T,
    items: &[(T, &str)],
    pal: &ThemePalette,
) -> bool {
    let mut changed = false;
    let count = items.len().max(1);
    let font = font_medium(11.5);
    let mut max_item_w = 46.0_f32;
    for (_, lbl) in items {
        let g = ui
            .painter()
            .layout_no_wrap(crate::i18n::ui(lbl).to_string(), font.clone(), pal.text_primary);
        max_item_w = max_item_w.max(g.size().x + 18.0);
    }
    let total_w = (max_item_w * count as f32 + 4.0).min(ui.available_width());
    let item_w = (total_w - 4.0) / count as f32;
    let h = 28.0_f32;

    let (track_rect, _) = ui.allocate_exact_size(Vec2::new(total_w, h), Sense::hover());
    let track_bg = if pal.is_light {
        Color32::from_rgba_unmultiplied(0, 0, 0, 12)
    } else {
        // Premultiplied: the unmultiplied conversion turns a faint white into mid grey.
        Color32::from_rgba_premultiplied(18, 18, 18, 18)
    };
    ui.painter()
        .rect_filled(track_rect, CornerRadius::same(9), track_bg);

    let active_idx = items
        .iter()
        .position(|(v, _)| *v == *current)
        .unwrap_or(0);
    let anim_idx = ui
        .ctx()
        .animate_value_with_time(ui.id().with(id_salt), active_idx as f32, 0.14);

    // Animated sliding thumb (crisp high-contrast monochrome)
    let thumb_rect = Rect::from_min_size(
        Pos2::new(track_rect.min.x + 2.0 + anim_idx * item_w, track_rect.min.y + 2.0),
        Vec2::new(item_w, h - 4.0),
    );
    let thumb_fill = pal.text_primary;
    let active_text_col = if pal.is_light {
        Color32::WHITE
    } else {
        Color32::BLACK
    };
    ui.painter()
        .rect_filled(thumb_rect, CornerRadius::same(7), thumb_fill);

    for (idx, (val, lbl)) in items.iter().enumerate() {
        let seg_rect = Rect::from_min_size(
            Pos2::new(track_rect.min.x + 2.0 + idx as f32 * item_w, track_rect.min.y + 2.0),
            Vec2::new(item_w, h - 4.0),
        );
        let resp = ui.interact(seg_rect, ui.id().with((id_salt, idx)), Sense::click());
        let is_active = *val == *current;
        let text_col = if is_active {
            active_text_col
        } else if resp.hovered() {
            pal.text_primary
        } else {
            pal.text_secondary
        };
        ui.painter().text(
            seg_rect.center(),
            Align2::CENTER_CENTER,
            crate::i18n::ui(lbl),
            font.clone(),
            text_col,
        );
        if resp.clicked() && !is_active {
            *current = *val;
            changed = true;
        }
    }
    changed
}

/// The smallest area a button can be clicked in.
pub const MIN_HIT: f32 = 24.0;

/// Space for a button of `size`. Small ones can be clicked a little outside what's drawn.
pub fn hit_area(ui: &mut Ui, size: Vec2) -> (Rect, Response) {
    let (rect, space) = ui.allocate_exact_size(size, Sense::hover());
    let around = (Vec2::splat(MIN_HIT) - size).max(Vec2::ZERO) * 0.5;
    let mut resp = ui.interact(rect.expand2(around), space.id.with("hit"), Sense::click());
    resp.rect = rect;
    (rect, resp)
}

/// Outlines the focused control while the keyboard is used to move around. Call it last in
/// a window. Text fields show focus themselves.
pub fn paint_focus_ring(ctx: &egui::Context, color: Color32) {
    let by_keyboard = egui::Id::new(("focus_by_keyboard", ctx.viewport_id()));
    let (tabbed, clicked) =
        ctx.input(|i| (i.key_pressed(egui::Key::Tab), i.pointer.any_pressed()));
    if tabbed || clicked {
        ctx.data_mut(|d| d.insert_temp(by_keyboard, tabbed));
    }
    if !ctx.data(|d| d.get_temp(by_keyboard).unwrap_or(false)) {
        return;
    }
    let Some(resp) = ctx
        .memory(|m| m.focused())
        .filter(|id| egui::TextEdit::load_state(ctx, *id).is_none())
        .and_then(|id| ctx.read_response(id))
    else {
        return;
    };
    ctx.layer_painter(resp.layer_id)
        .with_clip_rect(resp.interact_rect.expand(4.0))
        .rect_stroke(
            resp.rect.expand(1.0),
            CornerRadius::same(7),
            Stroke::new(2.0_f32, color),
            egui::StrokeKind::Outside,
        );
}

/// Icon-only HUD tab with filled active pill, smooth hover easing, and pressed feedback
pub fn icon_tab(
    ui: &mut Ui,
    icon: Icon,
    active: bool,
    badge: Option<Color32>,
    tooltip: &str,
    pal: &ThemePalette,
    width: f32,
) -> Response {
    let size = Vec2::new(width, 24.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, ui.is_enabled(), active, tooltip)
    });
    let p = ui.painter();

    let hov_t = ui
        .ctx()
        .animate_bool_responsive(resp.id.with("hov"), resp.hovered());
    let act_t = ui
        .ctx()
        .animate_bool_responsive(resp.id.with("act"), active);
    let press_scale = if resp.is_pointer_button_down_on() {
        0.92
    } else {
        1.0
    };

    let bg = if act_t > 0.01 {
        Color32::from_rgba_unmultiplied(
            pal.tab_active_bg.r(),
            pal.tab_active_bg.g(),
            pal.tab_active_bg.b(),
            (pal.tab_active_bg.a() as f32 * act_t) as u8,
        )
    } else if hov_t > 0.01 {
        Color32::from_rgba_unmultiplied(
            pal.surface.r(),
            pal.surface.g(),
            pal.surface.b(),
            (pal.surface.a() as f32 * hov_t * 0.85) as u8,
        )
    } else {
        Color32::TRANSPARENT
    };

    if bg != Color32::TRANSPARENT {
        let draw_rect = Rect::from_center_size(rect.center(), rect.size() * press_scale);
        p.rect_filled(draw_rect, CornerRadius::same(8), bg);
    }

    let base_fg = lerp_color(pal.text_secondary, pal.text_primary, hov_t.max(act_t));
    paint_icon(p, icon, rect.center(), 12.5 * press_scale, base_fg);

    if let Some(color) = badge {
        p.circle_filled(Pos2::new(rect.max.x - 4.5, rect.min.y + 4.5), 3.0, color);
    }

    resp.on_hover_text(crate::i18n::ui(tooltip))
}

/// File size for lists, such as `1.2 MB`.
pub fn fmt_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let size = bytes as f64;
    if size >= KB * KB * KB {
        format!("{:.1} GB", size / (KB * KB * KB))
    } else if size >= KB * KB {
        format!("{:.1} MB", size / (KB * KB))
    } else if size >= KB {
        format!("{:.0} KB", size / KB)
    } else {
        format!("{bytes} B")
    }
}

/// Circular vector icon button with smooth hover easing & pressed scale
pub fn icon_btn(
    ui: &mut Ui,
    icon: Icon,
    diameter: f32,
    bg: Color32,
    fg: Color32,
    tooltip: &str,
) -> Response {
    let (rect, resp) = hit_area(ui, Vec2::splat(diameter));
    if !tooltip.is_empty() {
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), tooltip));
    }
    let p = ui.painter();
    let hov_t = ui
        .ctx()
        .animate_bool_responsive(resp.id.with("hov"), resp.hovered());
    let press_scale = if resp.is_pointer_button_down_on() {
        0.92
    } else {
        1.0
    };

    let fill = hover_blend(bg, hov_t);
    if fill != Color32::TRANSPARENT {
        p.circle_filled(rect.center(), diameter * 0.5 * press_scale, fill);
    }
    let icon_fg = if hov_t > 0.01 {
        let lift = if fg.r() < 128 && fg.g() < 128 && fg.b() < 128 {
            Color32::BLACK
        } else {
            Color32::WHITE
        };
        lerp_color(fg, lift, hov_t * 0.45)
    } else {
        fg
    };
    paint_icon(p, icon, rect.center(), diameter * 0.52 * press_scale, icon_fg);
    if tooltip.is_empty() {
        resp
    } else {
        resp.on_hover_text(crate::i18n::ui(tooltip))
    }
}

/// Compact pill text button with smooth hover easing & pressed scale
pub fn pill_button(
    ui: &mut Ui,
    label: &str,
    bg: Color32,
    text_color: Color32,
    _pal: &ThemePalette,
) -> Response {
    let label = crate::i18n::ui(label);
    let font = font_medium(11.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), text_color);
    let size = Vec2::new(galley.size().x + 16.0, 22.0);
    let (rect, resp) = hit_area(ui, size);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label));
    let p = ui.painter();

    let hov_t = ui
        .ctx()
        .animate_bool_responsive(resp.id.with("hov"), resp.hovered());
    let press_scale = if resp.is_pointer_button_down_on() {
        0.95
    } else {
        1.0
    };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * press_scale);
    let fill = hover_blend(bg, hov_t);

    p.rect_filled(draw_rect, CornerRadius::same(10), fill);
    p.text(
        draw_rect.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        text_color,
    );
    resp
}

/// Compact rounded input with visible border & animated accent focus ring
pub fn sleek_input(
    ui: &mut Ui,
    text: &mut String,
    hint: &str,
    width: f32,
    pal: &ThemePalette,
) -> Response {
    // Its own id: the box below takes the next automatic one, and a widget that can't be
    // focused clears the focus of its id.
    let id = ui.next_auto_id().with("edit");
    let was_focused = ui.memory(|m| m.has_focus(id));
    let stroke_col = if was_focused {
        pal.accent
    } else {
        pal.hairline()
    };
    // A fixed height: a frame would fill the whole row in centred layouts.
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width.max(46.0), 26.0), Sense::hover());
    ui.painter().rect(
        rect,
        CornerRadius::same(8),
        pal.input_bg,
        Stroke::new(1.0_f32, stroke_col),
        egui::StrokeKind::Inside,
    );
    let field = rect.shrink2(Vec2::new(9.0, 3.0));
    // A child, because `put` would move the row's cursor back inside the field.
    let mut inner = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(field)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    inner.add(
        egui::TextEdit::singleline(text)
            .id(id)
            .hint_text(
                RichText::new(crate::i18n::ui(hint))
                    .size(11.0)
                    .color(pal.text_secondary.gamma_multiply(0.75)),
            )
            .font(FontId::proportional(11.5))
            .frame(false)
            .margin(egui::Margin::ZERO)
            .vertical_align(egui::Align::Center)
            .desired_width(field.width()),
    )
}

/// Smooth sparkline with soft translucent area fill underneath
pub fn area_sparkline(
    painter: &egui::Painter,
    rect: Rect,
    data: &VecDeque<f32>,
    max_val: f32,
    color: Color32,
) {
    let n = data.len();
    if n < 2 {
        painter.line_segment(
            [
                Pos2::new(rect.min.x, rect.max.y - 1.5),
                Pos2::new(rect.max.x, rect.max.y - 1.5),
            ],
            Stroke::new(1.1_f32, color.gamma_multiply(0.35)),
        );
        return;
    }

    let mut pts = Vec::with_capacity(n);
    for (i, &val) in data.iter().enumerate() {
        let x = rect.min.x + (i as f32 / (n - 1) as f32) * rect.width();
        let norm = (val / max_val.max(1.0)).clamp(0.0, 1.0);
        let y = rect.max.y - 1.5 - norm * (rect.height() - 3.0);
        pts.push(Pos2::new(x, y));
    }

    let area_col = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 26);
    let mut mesh = egui::Mesh::default();
    for (i, &top) in pts.iter().enumerate() {
        let bot = Pos2::new(top.x, rect.max.y);
        mesh.colored_vertex(top, area_col);
        mesh.colored_vertex(bot, Color32::TRANSPARENT);
        if i + 1 < n {
            let base = (i * 2) as u32;
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base + 1, base + 3, base + 2);
        }
    }
    painter.add(Shape::mesh(mesh));
    painter.add(Shape::line(pts, Stroke::new(1.5_f32, color)));
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgba_unmultiplied(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8,
        (a.a() as f32 + (b.a() as f32 - a.a() as f32) * t) as u8,
    )
}

/// Theme-safe hover tint that works cleanly on TRANSPARENT, dark, and bright white surfaces
fn hover_blend(c: Color32, hov_t: f32) -> Color32 {
    if hov_t <= 0.01 {
        return c;
    }
    if c == Color32::TRANSPARENT {
        return Color32::from_rgba_unmultiplied(128, 128, 136, (30.0 * hov_t) as u8);
    }
    let lum = 0.2126 * c.r() as f32 + 0.7152 * c.g() as f32 + 0.0722 * c.b() as f32;
    if lum > 220.0 {
        // Light surface (e.g. Pastel white): gently darken on hover so hover is visible!
        let sub = (14.0 * hov_t) as u8;
        Color32::from_rgba_unmultiplied(
            c.r().saturating_sub(sub),
            c.g().saturating_sub(sub),
            c.b().saturating_sub(sub),
            c.a(),
        )
    } else {
        let add = (22.0 * hov_t) as u8;
        Color32::from_rgba_unmultiplied(
            c.r().saturating_add(add),
            c.g().saturating_add(add),
            c.b().saturating_add(add),
            c.a().saturating_add((26.0 * hov_t) as u8),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::fmt_size;

    #[test]
    fn sizes_show_the_whole_unit() {
        assert_eq!(fmt_size(36), "36 B");
        assert_eq!(fmt_size(2048), "2 KB");
        assert_eq!(fmt_size(1_258_291), "1.2 MB");
        assert_eq!(fmt_size(3 << 30), "3.0 GB");
    }
}

#[cfg(test)]
mod input_tests {
    use super::*;

    #[test]
    fn a_clicked_input_keeps_focus_and_takes_text() {
        let ctx = egui::Context::default();
        crate::install_modern_fonts(&ctx);
        let config = crate::config::AppConfig::default();
        let pal =
            ThemePalette::from_config(config.theme, config.pastel_palette, &config.custom_theme);
        let mut text = String::new();
        let at = egui::pos2(30.0, 20.0);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let frames = [
            vec![egui::Event::PointerMoved(at)],
            vec![button(true)],
            vec![button(false)],
            vec![],
            vec![egui::Event::Text("ab".into())],
            vec![egui::Event::Text("c".into())],
        ];
        for events in frames {
            let input = egui::RawInput { events, ..Default::default() };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    sleek_input(ui, &mut text, "Name", 120.0, &pal);
                });
            });
        }
        assert_eq!(text, "abc");
    }
}
