use super::actions::QrAction;
use super::annotate::{AnnotationState, PALETTE, Tool};
use super::desktop;
use crate::hud::icons::{Icon, paint_icon};
use std::sync::atomic::{AtomicBool, Ordering};
use egui::{
    Align2, Area, Color32, Context, CornerRadius, Frame, Id, Margin, Order, Pos2, Rect, Response,
    RichText, Sense, Stroke, Ui, Vec2,
};

fn toast_bg() -> Color32 {
    Color32::from_rgba_unmultiplied(20, 20, 20, 217)
}

/// Follows Settings → Appearance light/dark mode (`settings_light_mode`).
static LIGHT: AtomicBool = AtomicBool::new(false);

pub fn set_light(light: bool) {
    LIGHT.store(light, Ordering::Relaxed);
}

/// Picks the light (Lightshot) or dark shade of a toolbar colour.
fn shade(light: [u8; 3], dark: [u8; 3]) -> Color32 {
    let [r, g, b] = if LIGHT.load(Ordering::Relaxed) { light } else { dark };
    Color32::from_rgb(r, g, b)
}

fn strip_bg() -> Color32 {
    shade([0xF4, 0xF4, 0xF4], [0x2B, 0x2D, 0x30])
}
fn strip_border() -> Color32 {
    shade([0xC8, 0xC8, 0xC8], [0x46, 0x49, 0x4D])
}
fn icon_color() -> Color32 {
    shade([0x33, 0x33, 0x33], [0xE6, 0xE6, 0xE6])
}
fn icon_disabled() -> Color32 {
    shade([0x99, 0x99, 0x99], [0x6E, 0x72, 0x76])
}
fn hover_bg() -> Color32 {
    shade([0xE2, 0xE2, 0xE2], [0x3B, 0x3E, 0x42])
}
fn active_bg() -> Color32 {
    shade([0xD6, 0xE9, 0xFF], [0x1F, 0x3A, 0x5C])
}
fn active_icon() -> Color32 {
    shade([0x4A, 0x90, 0xE2], [0x7A, 0xB8, 0xFF])
}
fn swatch_outline() -> Color32 {
    shade([0x88, 0x88, 0x88], [0x9A, 0x9E, 0xA2])
}

const BTN_SIZE: f32 = 26.0;
const ICON_SIZE: f32 = 15.0;
const STRIP_PAD: i8 = 3;
const STRIP_GAP: f32 = 2.0;
const STRIP_RADIUS: u8 = 4;
const EDGE_GAP: f32 = 8.0;
const SCREEN_MARGIN: f32 = 8.0;

pub enum ToolbarAction {
    Search,
    CopyText,
    Translate,
    OpenQrLink(String),
    CopyQrWifi(String),
    CopyQrText(String),
    CopyImage,
    Save,
    Close,
}

fn strip_frame() -> Frame {
    Frame::NONE
        .fill(strip_bg())
        .stroke(Stroke::new(1.0_f32, strip_border()))
        .corner_radius(CornerRadius::same(STRIP_RADIUS))
        .inner_margin(Margin::same(STRIP_PAD))
        .shadow(egui::epaint::Shadow {
            offset: [0, 2],
            blur: 6,
            spread: 0,
            color: Color32::from_black_alpha(45),
        })
}

fn strip_icon_btn(ui: &mut Ui, icon: Icon, active: bool, tooltip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(BTN_SIZE), Sense::click());
    let enabled = ui.is_enabled();
    let bg = if active {
        active_bg()
    } else if resp.hovered() && enabled {
        hover_bg()
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, 3.0, bg);
    }
    let fg = if !enabled {
        icon_disabled()
    } else if active {
        active_icon()
    } else {
        icon_color()
    };
    paint_icon(ui.painter(), icon, rect.center(), ICON_SIZE, fg);
    resp.on_hover_text(tooltip)
}

fn strip_separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(4.0, BTN_SIZE), Sense::hover());
    let x = rect.center().x;
    ui.painter().line_segment(
        [
            Pos2::new(x, rect.top() + 4.0),
            Pos2::new(x, rect.bottom() - 4.0),
        ],
        Stroke::new(1.0_f32, strip_border()),
    );
}

pub fn draw_display_picker(
    ctx: &Context,
    displays: &[desktop::Snapshot],
    current: &mut usize,
    enabled: bool,
) {
    if displays.len() <= 1 {
        return;
    }
    Area::new(Id::new("screen-search-display-picker"))
        .anchor(Align2::CENTER_TOP, [0.0, 12.0])
        .order(Order::Foreground)
        .show(ctx, |ui| {
            ui.add_enabled_ui(enabled, |ui| {
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
                let popup_id = Id::new("screen-search-display-popup");
                let open = ui.memory(|m| m.is_popup_open(popup_id));
                let bg = if open {
                    active_bg()
                } else if resp.hovered() && ui.is_enabled() {
                    hover_bg()
                } else {
                    strip_bg()
                };
                ui.painter().circle_filled(rect.center(), 16.0, bg);
                ui.painter().circle_stroke(
                    rect.center(),
                    16.0,
                    Stroke::new(1.0_f32, strip_border()),
                );
                let fg = if open { active_icon() } else { icon_color() };
                paint_icon(ui.painter(), Icon::Monitor, rect.center(), 15.0, fg);
                let resp = resp.on_hover_text(crate::i18n::ui("Switch display"));
                if resp.clicked() {
                    ui.memory_mut(|m| m.toggle_popup(popup_id));
                }
                egui::popup_below_widget(
                    ui,
                    popup_id,
                    &resp,
                    egui::PopupCloseBehavior::CloseOnClick,
                    |ui| {
                        ui.set_min_width(170.0);
                        for (index, display) in displays.iter().enumerate() {
                            let label = format!(
                                "Display {} · {} × {}",
                                index + 1,
                                display.bounds.width,
                                display.bounds.height,
                            );
                            if ui.selectable_label(*current == index, label).clicked() {
                                *current = index;
                            }
                        }
                    },
                );
            });
        });
}

#[allow(clippy::too_many_arguments)]
pub fn draw_selection_toolbars(
    ctx: &Context,
    sel_rect: Rect,
    screen: Rect,
    annotations: &mut AnnotationState,
    codes: &[QrAction],
    lens_fallback: bool,
    translation_copied: bool,
    status: &str,
    busy: bool,
) -> Option<ToolbarAction> {
    let v_size_id = Id::new("screen-search-vstrip-size");
    let h_size_id = Id::new("screen-search-hstrip-size");
    let v_est = ctx
        .data(|d| d.get_temp::<Vec2>(v_size_id))
        .unwrap_or_else(|| Vec2::new(32.0, 172.0));
    let h_est = ctx
        .data(|d| d.get_temp::<Vec2>(h_size_id))
        .unwrap_or_else(|| Vec2::new(if codes.is_empty() { 184.0 } else { 212.0 }, 32.0));

    let (v_pos, h_pos) = compute_strip_positions(sel_rect, screen, v_est, h_est);
    let enabled = !busy;

    let v_resp = Area::new(Id::new("screen-search-vstrip"))
        .fixed_pos(v_pos)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            strip_frame().show(ui, |ui| {
                ui.add_enabled_ui(enabled, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(STRIP_GAP);
                    for (tool, icon, tip) in [
                        (Tool::Pen, Icon::Pen, "Pen"),
                        (Tool::Arrow, Icon::Arrow, "Arrow"),
                        (Tool::Rect, Icon::Rectangle, "Rectangle"),
                        (Tool::Text, Icon::Text, "Text"),
                    ] {
                        let active = annotations.tool == tool;
                        if strip_icon_btn(ui, icon, active, tip).clicked() {
                            annotations.toggle_tool(tool);
                        }
                    }

                    draw_color_button(ui, annotations);

                    if strip_icon_btn(ui, Icon::Undo, false, "Undo  Ctrl+Z").clicked() {
                        annotations.undo();
                    }
                });
            });
        });
    ctx.data_mut(|d| d.insert_temp(v_size_id, v_resp.response.rect.size()));

    let mut action = None;
    let h_resp = Area::new(Id::new("screen-search-hstrip"))
        .fixed_pos(h_pos)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            strip_frame().show(ui, |ui| {
                ui.add_enabled_ui(enabled, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::splat(STRIP_GAP);
                        let search_tip = if lens_fallback {
                            "Copy & open Google Images"
                        } else {
                            "Search with Google"
                        };
                        if strip_icon_btn(ui, Icon::ScanSearch, false, search_tip).clicked() {
                            action = Some(ToolbarAction::Search);
                        }

                        if strip_icon_btn(ui, Icon::TextScan, false, "Copy text  Ctrl+Shift+C")
                            .clicked()
                        {
                            action = Some(ToolbarAction::CopyText);
                        }

                        let translate_tip = if translation_copied {
                            "Open Google Translate"
                        } else {
                            "Translate"
                        };
                        if strip_icon_btn(ui, Icon::Globe, false, translate_tip).clicked() {
                            action = Some(ToolbarAction::Translate);
                        }

                        if !codes.is_empty() {
                            if let Some(qr_act) = draw_qr_button(ui, codes) {
                                action = Some(qr_act);
                            }
                        }

                        strip_separator(ui);

                        if strip_icon_btn(ui, Icon::Copy, false, "Copy  Ctrl+C").clicked() {
                            action = Some(ToolbarAction::CopyImage);
                        }
                        if strip_icon_btn(ui, Icon::Save, false, "Save  Ctrl+S").clicked() {
                            action = Some(ToolbarAction::Save);
                        }
                        if strip_icon_btn(ui, Icon::Close, false, "Close  Esc").clicked() {
                            action = Some(ToolbarAction::Close);
                        }
                    });
                });
            });
        });
    let h_rect = h_resp.response.rect;
    ctx.data_mut(|d| d.insert_temp(h_size_id, h_rect.size()));

    if !status.is_empty() {
        draw_toast_near(ctx, h_rect, screen, status, busy);
    }

    action
}

fn draw_color_button(ui: &mut Ui, annotations: &mut AnnotationState) {
    let popup_id = Id::new("screen-search-color-popup");
    let open = ui.memory(|m| m.is_popup_open(popup_id));
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(BTN_SIZE), Sense::click());
    let bg = if open {
        active_bg()
    } else if resp.hovered() && ui.is_enabled() {
        hover_bg()
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, 3.0, bg);
    }
    let rgba = annotations.current_color();
    let current = Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], rgba[3]);
    ui.painter().circle_filled(rect.center(), 7.0, current);
    ui.painter().circle_stroke(
        rect.center(),
        7.0,
        Stroke::new(1.0_f32, swatch_outline()),
    );
    let resp = resp.on_hover_text(crate::i18n::ui("Color"));
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
    }

    egui::popup_below_widget(
        ui,
        popup_id,
        &resp,
        egui::PopupCloseBehavior::CloseOnClick,
        |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(4.0);
                for (index, (c, name)) in PALETTE.iter().enumerate() {
                    let color = Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]);
                    let (c_rect, c_resp) =
                        ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                    ui.painter().circle_filled(c_rect.center(), 7.5, color);
                    let border = if annotations.color_index == index {
                        Stroke::new(2.0_f32, active_icon())
                    } else {
                        Stroke::new(1.0_f32, swatch_outline())
                    };
                    ui.painter().circle_stroke(c_rect.center(), 7.5, border);
                    if c_resp.on_hover_text(*name).clicked() {
                        annotations.set_color(index);
                    }
                }
            });
        },
    );
}

fn draw_qr_button(ui: &mut Ui, codes: &[QrAction]) -> Option<ToolbarAction> {
    let popup_id = Id::new("screen-search-qr-popup");
    let open = ui.memory(|m| m.is_popup_open(popup_id));
    let resp = strip_icon_btn(ui, Icon::Qr, open, "QR codes");
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
    }
    let mut chosen = None;
    egui::popup_below_widget(
        ui,
        popup_id,
        &resp,
        egui::PopupCloseBehavior::CloseOnClick,
        |ui| {
            ui.set_min_width(150.0);
            for code in codes {
                match code {
                    QrAction::OpenLink(url) => {
                        if ui.button(crate::i18n::ui("Open QR link")).on_hover_text(url).clicked() {
                            chosen = Some(ToolbarAction::OpenQrLink(url.clone()));
                        }
                    }
                    QrAction::CopyWifiPassword { network, password } => {
                        if ui
                            .button(crate::i18n::ui("Copy Wi-Fi password"))
                            .on_hover_text(network)
                            .clicked()
                        {
                            chosen = Some(ToolbarAction::CopyQrWifi(password.clone()));
                        }
                    }
                    QrAction::CopyText(text) => {
                        if ui.button(crate::i18n::ui("Copy QR text")).clicked() {
                            chosen = Some(ToolbarAction::CopyQrText(text.clone()));
                        }
                    }
                }
            }
        },
    );
    chosen
}

fn draw_toast_near(ctx: &Context, h_rect: Rect, screen: Rect, status: &str, busy: bool) {
    let toast_size_id = Id::new("screen-search-toast-size");
    let est = ctx
        .data(|d| d.get_temp::<Vec2>(toast_size_id))
        .unwrap_or_else(|| Vec2::new(140.0, 24.0));
    let x = (h_rect.right() - est.x).clamp(
        screen.left() + SCREEN_MARGIN,
        (screen.right() - SCREEN_MARGIN - est.x).max(screen.left() + SCREEN_MARGIN),
    );
    let y = if h_rect.bottom() + 6.0 + est.y <= screen.bottom() - SCREEN_MARGIN {
        h_rect.bottom() + 6.0
    } else if h_rect.top() - 6.0 - est.y >= screen.top() + SCREEN_MARGIN {
        h_rect.top() - 6.0 - est.y
    } else {
        (screen.bottom() - SCREEN_MARGIN - est.y).max(screen.top() + SCREEN_MARGIN)
    };

    let resp = Area::new(Id::new("screen-search-toast"))
        .fixed_pos(Pos2::new(x, y))
        .interactable(false)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            toast_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if busy {
                        ui.add(egui::Spinner::new().size(12.0).color(Color32::WHITE));
                    }
                    ui.label(RichText::new(status).size(12.0).color(Color32::WHITE));
                });
            });
        });
    ctx.data_mut(|d| d.insert_temp(toast_size_id, resp.response.rect.size()));
}

pub fn draw_standalone_toast(ctx: &Context, status: &str, busy: bool) {
    if status.is_empty() {
        return;
    }
    Area::new(Id::new("screen-search-toast-standalone"))
        .anchor(Align2::CENTER_BOTTOM, [0.0, -20.0])
        .interactable(false)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            toast_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if busy {
                        ui.add(egui::Spinner::new().size(12.0).color(Color32::WHITE));
                    }
                    ui.label(RichText::new(status).size(12.0).color(Color32::WHITE));
                });
            });
        });
}

fn toast_frame() -> Frame {
    Frame::NONE
        .fill(toast_bg())
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(10, 4))
}

pub fn paint_size_label(
    painter: &egui::Painter,
    canvas: Rect,
    sel_rect: Option<Rect>,
    cursor: Option<Pos2>,
    w: u32,
    h: u32,
) {
    let label = format!("{w}×{h}");
    let font_id = egui::FontId::proportional(12.0);
    let galley = painter.layout_no_wrap(label, font_id, Color32::WHITE);
    let pad = Vec2::new(6.0, 2.0);
    let box_size = galley.size() + pad * 2.0;

    let (x, y) = if let Some(pos) = cursor {
        let x = (pos.x + 12.0).clamp(
            canvas.left() + 4.0,
            (canvas.right() - box_size.x - 4.0).max(canvas.left() + 4.0),
        );
        let y = (pos.y + 12.0).clamp(
            canvas.top() + 4.0,
            (canvas.bottom() - box_size.y - 4.0).max(canvas.top() + 4.0),
        );
        (x, y)
    } else if let Some(rect) = sel_rect {
        let above_y = rect.top() - box_size.y - 4.0;
        let (raw_x, raw_y) = if above_y >= canvas.top() + 4.0 {
            (rect.left(), above_y)
        } else {
            (rect.left() + 4.0, rect.top() + 4.0)
        };
        let x = raw_x.clamp(
            canvas.left() + 4.0,
            (canvas.right() - box_size.x - 4.0).max(canvas.left() + 4.0),
        );
        let y = raw_y.clamp(
            canvas.top() + 4.0,
            (canvas.bottom() - box_size.y - 4.0).max(canvas.top() + 4.0),
        );
        (x, y)
    } else {
        return;
    };

    let rect = Rect::from_min_size(Pos2::new(x, y), box_size);
    painter.rect_filled(rect, 4.0, toast_bg());
    painter.galley(rect.min + pad, galley, Color32::WHITE);
}

pub fn paint_dashed_rect(painter: &egui::Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.0_f32, color);
    let dash = 4.0_f32;
    let gap = 4.0_f32;
    for (start, end) in [
        (rect.left_top(), rect.right_top()),
        (rect.right_top(), rect.right_bottom()),
        (rect.right_bottom(), rect.left_bottom()),
        (rect.left_bottom(), rect.left_top()),
    ] {
        paint_dashed_segment(painter, start, end, stroke, dash, gap);
    }
}

fn paint_dashed_segment(
    painter: &egui::Painter,
    start: Pos2,
    end: Pos2,
    stroke: Stroke,
    dash: f32,
    gap: f32,
) {
    let delta = end - start;
    let len = delta.length();
    if len <= 0.0 {
        return;
    }
    let dir = delta / len;
    let mut dist = 0.0;
    while dist < len {
        let seg_end = (dist + dash).min(len);
        painter.line_segment([start + dir * dist, start + dir * seg_end], stroke);
        dist += dash + gap;
    }
}

pub fn compute_strip_positions(
    sel_rect: Rect,
    screen: Rect,
    v_size: Vec2,
    h_size: Vec2,
) -> (Pos2, Pos2) {
    let clamp_x = |x: f32, w: f32| {
        x.clamp(
            screen.left() + SCREEN_MARGIN,
            (screen.right() - SCREEN_MARGIN - w).max(screen.left() + SCREEN_MARGIN),
        )
    };
    let clamp_y = |y: f32, h: f32| {
        y.clamp(
            screen.top() + SCREEN_MARGIN,
            (screen.bottom() - SCREEN_MARGIN - h).max(screen.top() + SCREEN_MARGIN),
        )
    };

    let vx = if sel_rect.right() + EDGE_GAP + v_size.x <= screen.right() - SCREEN_MARGIN {
        sel_rect.right() + EDGE_GAP
    } else if sel_rect.left() - EDGE_GAP - v_size.x >= screen.left() + SCREEN_MARGIN {
        sel_rect.left() - EDGE_GAP - v_size.x
    } else {
        sel_rect.right() - EDGE_GAP - v_size.x
    };
    let mut v_pos = Pos2::new(clamp_x(vx, v_size.x), clamp_y(sel_rect.top(), v_size.y));

    let hx = sel_rect.right() - h_size.x;
    let hy = if sel_rect.bottom() + EDGE_GAP + h_size.y <= screen.bottom() - SCREEN_MARGIN {
        sel_rect.bottom() + EDGE_GAP
    } else if sel_rect.top() - EDGE_GAP - h_size.y >= screen.top() + SCREEN_MARGIN {
        sel_rect.top() - EDGE_GAP - h_size.y
    } else {
        sel_rect.bottom() - EDGE_GAP - h_size.y
    };
    let mut h_pos = Pos2::new(clamp_x(hx, h_size.x), clamp_y(hy, h_size.y));

    let v_rect = Rect::from_min_size(v_pos, v_size);
    let h_rect = Rect::from_min_size(h_pos, h_size);
    if h_rect.intersects(v_rect) {
        let left_x = v_rect.left() - 6.0 - h_size.x;
        if left_x >= screen.left() + SCREEN_MARGIN {
            h_pos.x = left_x;
        } else {
            let up_y = h_rect.top() - 6.0 - v_size.y;
            if up_y >= screen.top() + SCREEN_MARGIN {
                v_pos.y = up_y;
            } else {
                let down_y = h_rect.bottom() + 6.0;
                if down_y + v_size.y <= screen.bottom() - SCREEN_MARGIN {
                    v_pos.y = down_y;
                } else {
                    h_pos.x = clamp_x(left_x, h_size.x);
                }
            }
        }
    }

    (v_pos, h_pos)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_never_overlap_even_for_fullscreen_selection() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1920.0, 1080.0));
        let sel = screen;
        let v_size = Vec2::new(32.0, 172.0);
        let h_size = Vec2::new(212.0, 32.0);
        let (v_pos, h_pos) = compute_strip_positions(sel, screen, v_size, h_size);
        let v_rect = Rect::from_min_size(v_pos, v_size);
        let h_rect = Rect::from_min_size(h_pos, h_size);
        assert!(screen.contains_rect(v_rect));
        assert!(screen.contains_rect(h_rect));
        assert!(!v_rect.intersects(h_rect));
    }

    #[test]
    fn strips_prefer_right_and_bottom_when_room_exists() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1920.0, 1080.0));
        let sel = Rect::from_min_size(Pos2::new(200.0, 200.0), Vec2::new(500.0, 400.0));
        let v_size = Vec2::new(32.0, 172.0);
        let h_size = Vec2::new(184.0, 32.0);
        let (v_pos, h_pos) = compute_strip_positions(sel, screen, v_size, h_size);
        assert_eq!(v_pos, Pos2::new(sel.right() + 8.0, sel.top()));
        assert_eq!(h_pos, Pos2::new(sel.right() - h_size.x, sel.bottom() + 8.0));
    }
}
