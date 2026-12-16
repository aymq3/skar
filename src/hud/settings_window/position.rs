use super::layout::*;
use crate::config::{DisplayMode, HudPlacement, HudShape};
use crate::hud::widgets;
use crate::platform;
use crate::state::SharedState;
use crate::theme::font_medium;
use egui::{
    Align2, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2,
};
use crate::i18n::t;
use std::time::Instant;

pub(super) fn draw(
    ui: &mut Ui,
    st: &mut SharedState,
    slider_dirty: &mut bool,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    monitors: &[platform::MonitorInfo],
) {
    page_header(ui, pal, "Position & size");

    group(ui, pal, highlight, Some("Placement"), |g, ui| {
        g.custom(ui, |ui| {
            record_id("placement");
            let before = ui.available_rect_before_wrap();
            placement_picker(ui, st, pal);
            let used = Rect::from_min_size(before.min, Vec2::new(ui.available_width(), 120.0));
            check_highlight(ui, pal, used, highlight, "placement");
        });

        g.row(ui, "shape", "Shape", None, |ui| {
            shape_control(ui, st, pal);
        });

        if st.config.shape == HudShape::FloatingIsland {
            let (changed, commit) = g.slider(
                ui,
                "top_margin",
                "Edge margin",
                None,
                &mut st.config.top_offset_px,
                defaults().top_offset_px,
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
    });

    group(ui, pal, highlight, Some("Monitor"), |g, ui| {
        let mut changed = false;
        g.row(ui, "display_mode", "Display", None, |ui| {
            // 3 is a monitor picked on the map below.
            let mut items = vec![(0, "Primary"), (1, "Follow cursor")];
            if !platform::is_wayland_session() {
                items.push((2, "All monitors"));
            }
            let before = match &st.config.display_mode {
                DisplayMode::Primary => 0,
                DisplayMode::FollowCursor => 1,
                DisplayMode::All => 2,
                DisplayMode::Named(name) => {
                    items.push((3, name.as_str()));
                    3
                }
            };
            let mut picked = before;
            widgets::segmented_control(
                ui,
                "seg_display",
                &mut picked,
                &items,
                &pal.theme_palette(),
            );
            if picked != before {
                st.config.display_mode = match picked {
                    0 => DisplayMode::Primary,
                    1 => DisplayMode::FollowCursor,
                    _ => DisplayMode::All,
                };
                changed = true;
            }
        });

        if !monitors.is_empty() {
            g.note(ui, |ui| {
                changed |= draw_monitor_map(ui, st, pal, monitors);
            });
        }

        if changed {
            st.config.save();
        }
    });

    group(ui, pal, highlight, Some("Collapsed size"), |g, ui| {
        let (changed_w, commit_w) = g.slider(
            ui,
            "idle_width",
            "Length",
            None,
            &mut st.config.compact_width_px,
            defaults().compact_width_px,
            150.0,
            360.0,
            " px",
            slider_dirty,
        );
        if changed_w {
            st.style_dirty = true;
        }
        if commit_w {
            st.config.save();
        }
        let (changed_h, commit_h) = g.slider(
            ui,
            "idle_height",
            "Thickness",
            None,
            &mut st.config.compact_height_px,
            defaults().compact_height_px,
            22.0,
            44.0,
            " px",
            slider_dirty,
        );
        if changed_h {
            st.style_dirty = true;
        }
        if commit_h {
            st.config.save();
        }
    });
}

pub(super) fn placement_picker(
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
) -> bool {
    let size = Vec2::new(200.0, 112.0);
    let (row_rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), size.y + 8.0), Sense::hover());
    let screen = Rect::from_center_size(row_rect.center(), size);
    // Wayland doesn't let a window choose its place, so Skar stays at the top there.
    let fixed = platform::is_wayland_session();
    let shown = if fixed {
        HudPlacement::Top
    } else {
        st.config.placement
    };
    let painter = ui.painter();

    painter.rect_filled(screen, CornerRadius::same(8), pal.canvas_bg);
    painter.rect_stroke(
        screen,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, pal.outer_border),
        StrokeKind::Inside,
    );

    let mut changed = false;
    for placement in HudPlacement::ALL {
        let (ax, ay) = placement.align();
        let cx = if placement.is_vertical() {
            if ax < 0.5 {
                screen.min.x + 8.0
            } else {
                screen.max.x - 8.0
            }
        } else {
            egui::lerp((screen.min.x + 28.0)..=(screen.max.x - 28.0), ax)
        };
        let cy = if placement.is_vertical() {
            screen.center().y
        } else if ay < 0.5 {
            screen.min.y + 8.0
        } else {
            screen.max.y - 8.0
        };

        let hit_size = if placement.is_vertical() {
            Vec2::new(24.0, 32.0)
        } else {
            Vec2::new(32.0, 22.0)
        };
        let hit_rect = Rect::from_center_size(Pos2::new(cx, cy), hit_size);
        let resp = ui.interact(
            hit_rect,
            ui.id().with(("placement_spot", placement.label())),
            if fixed { Sense::hover() } else { Sense::click() },
        );

        let selected = shown == placement;
        let color = if selected {
            pal.accent
        } else if resp.hovered() && !fixed {
            pal.text_secondary
        } else {
            pal.text_muted.gamma_multiply(0.6)
        };
        let bar_size = if placement.is_vertical() {
            Vec2::new(5.0, 22.0)
        } else {
            Vec2::new(22.0, 5.0)
        };
        let bar_rect = Rect::from_center_size(Pos2::new(cx, cy), bar_size);
        painter.rect_filled(bar_rect, CornerRadius::same(2), color);

        if fixed {
            resp.on_hover_text(t!("settings.wayland_top"));
            continue;
        }
        if resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(crate::i18n::ui(placement.label()))
            .clicked()
            && !selected
        {
            st.config.placement = placement;
            st.style_dirty = true;
            st.config.save();
            changed = true;
        }
    }
    changed
}

fn draw_monitor_map(
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    monitors: &[platform::MonitorInfo],
) -> bool {
    let mut changed = false;
    let (canvas_rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 84.0), Sense::hover());
    ui.painter()
        .rect_filled(canvas_rect, CornerRadius::same(8), pal.canvas_bg);
    ui.painter().rect_stroke(
        canvas_rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, pal.hairline),
        StrokeKind::Inside,
    );

    let min_x = monitors.iter().map(|m| m.geometry.x).min().unwrap_or(0) as f32;
    let min_y = monitors.iter().map(|m| m.geometry.y).min().unwrap_or(0) as f32;
    let max_x = monitors
        .iter()
        .map(|m| m.geometry.x + m.geometry.width)
        .max()
        .unwrap_or(1920) as f32;
    let max_y = monitors
        .iter()
        .map(|m| m.geometry.y + m.geometry.height)
        .max()
        .unwrap_or(1080) as f32;

    let total_w = (max_x - min_x).max(1.0);
    let total_h = (max_y - min_y).max(1.0);
    let pad = 10.0;
    let avail_w = (canvas_rect.width() - pad * 2.0).max(20.0);
    let avail_h = (canvas_rect.height() - pad * 2.0).max(20.0);
    let scale = (avail_w / total_w).min(avail_h / total_h);
    let scaled_w = total_w * scale;
    let scaled_h = total_h * scale;
    let origin = Pos2::new(
        canvas_rect.center().x - scaled_w * 0.5,
        canvas_rect.center().y - scaled_h * 0.5,
    );

    for (i, m) in monitors.iter().enumerate() {
        let g = m.geometry;
        // Cloned displays share one place, so they share one card.
        if monitors[..i].iter().any(|other| other.geometry == g) {
            continue;
        }
        let clones = || monitors.iter().filter(|other| other.geometry == g);
        let name = clones()
            .map(|other| other.name.as_str())
            .collect::<Vec<_>>()
            .join(" + ");
        let raw_rect = Rect::from_min_max(
            Pos2::new(
                origin.x + (g.x as f32 - min_x) * scale,
                origin.y + (g.y as f32 - min_y) * scale,
            ),
            Pos2::new(
                origin.x + (g.x as f32 + g.width as f32 - min_x) * scale,
                origin.y + (g.y as f32 + g.height as f32 - min_y) * scale,
            ),
        );
        let card_rect = raw_rect.shrink(1.5);
        if card_rect.width() < 4.0 || card_rect.height() < 4.0 {
            continue;
        }
        let resp = ui.interact(
            card_rect,
            ui.id().with(("display_card", &m.name, g.x, g.y)),
            Sense::click(),
        );
        let selected = matches!(&st.config.display_mode, DisplayMode::Named(named) if clones().any(|other| other.name == *named));
        let fill = if selected {
            pal.accent.gamma_multiply(0.18)
        } else if resp.hovered() {
            pal.hover
        } else {
            pal.sidebar_bg
        };
        let stroke = if selected {
            Stroke::new(2.0_f32, pal.accent)
        } else {
            Stroke::new(1.0_f32, pal.outer_border)
        };
        ui.painter()
            .rect_filled(card_rect, CornerRadius::same(5), fill);
        ui.painter()
            .rect_stroke(card_rect, CornerRadius::same(5), stroke, StrokeKind::Inside);

        let label_col = if selected {
            pal.accent
        } else {
            pal.text_primary
        };
        ui.painter().text(
            card_rect.center(),
            Align2::CENTER_CENTER,
            &name,
            font_medium(10.5),
            label_col,
        );

        let tip = if clones().any(|other| other.primary) {
            format!("{} ({}×{}) • Primary", name, g.width, g.height)
        } else {
            format!("{} ({}×{})", name, g.width, g.height)
        };
        if resp.on_hover_text(tip).clicked() {
            st.config.display_mode = DisplayMode::Named(m.name.clone());
            changed = true;
        }
    }
    changed
}
