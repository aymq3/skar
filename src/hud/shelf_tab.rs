use crate::hud::icons::{paint_icon, Icon};
use crate::hud::widgets;
use crate::platform;
use crate::services::wifi_share;
use crate::state::{AppStateHandle, SharedState, ShelfFile};
use crate::theme::{font_medium, ThemePalette};
use chrono::Local;
use egui::{Color32, CornerRadius, Pos2, Rect, RichText, ScrollArea, Stroke, StrokeKind, Ui, Vec2};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

const DROP_TARGET_HEIGHT: f32 = 130.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropTarget {
    Shelf,
    Phone,
}

pub fn pick_drop_target(shelf_rect: Rect, phone_rect: Rect, pointer: Option<Pos2>) -> DropTarget {
    match pointer {
        Some(pos) if phone_rect.contains(pos) && !shelf_rect.contains(pos) => DropTarget::Phone,
        _ => DropTarget::Shelf,
    }
}

/// Converts the OS cursor position (physical screen pixels) into window-local points.
pub fn cursor_pos_in_window(ctx: &egui::Context) -> Option<Pos2> {
    let (cx, cy) = platform::get_cursor_pos()?;
    let inner_rect = ctx.input(|i| i.viewport().inner_rect)?;
    let ppp = ctx.pixels_per_point().max(0.5);
    Some(Pos2::new(
        cx as f32 / ppp - inner_rect.min.x,
        cy as f32 / ppp - inner_rect.min.y,
    ))
}

static NEXT_SHELF_ID: AtomicU64 = AtomicU64::new(1);

pub fn add_paths_to_shelf(st: &mut SharedState, paths: Vec<PathBuf>) {
    for path in paths {
        if st.shelf_files.iter().any(|f| f.path == path) {
            continue;
        }
        let size_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        let seq = NEXT_SHELF_ID.fetch_add(1, Ordering::Relaxed);
        st.shelf_files.insert(
            0,
            ShelfFile {
                id: format!("f-{}-{}", Local::now().timestamp_millis(), seq),
                path,
                name,
                size_bytes,
                from_phone: false,
                added_at: Local::now(),
            },
        );
    }
}

pub fn draw_shelf_tab(
    ui: &mut Ui,
    st: &mut SharedState,
    state_handle: &AppStateHandle,
    pal: &ThemePalette,
    is_dragging_files: bool,
) -> Option<(Rect, Rect)> {
    if is_dragging_files {
        let pointer = cursor_pos_in_window(ui.ctx());
        return Some(draw_drop_targets(ui, pal, pointer));
    }
    ui.columns(2, |cols| {
        // Left: Compact Drag-and-Drop File Shelf
        cols[0].vertical(|ui| {
            let border_col = if is_dragging_files {
                pal.accent
            } else {
                pal.card_border
            };
            egui::Frame::new()
                .fill(if is_dragging_files {
                    pal.accent_soft
                } else {
                    pal.surface
                })
                .stroke(Stroke::new(
                    if is_dragging_files { 1.4_f32 } else { 0.6_f32 },
                    border_col,
                ))
                .corner_radius(CornerRadius::same(13))
                .inner_margin(8.0)
                .show(ui, |ui| {
                    ui.set_min_height(114.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("SHELF · {}", st.shelf_files.len()))
                                .size(9.5)
                                .strong()
                                .color(pal.text_secondary),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if !st.shelf_files.is_empty()
                                && widgets::icon_btn(
                                    ui,
                                    Icon::Close,
                                    18.0,
                                    pal.surface_hover,
                                    pal.text_secondary,
                                    "Clear shelf",
                                )
                                .clicked()
                            {
                                st.shelf_files.clear();
                            }
                            if widgets::icon_btn(
                                ui,
                                Icon::Plus,
                                18.0,
                                pal.accent_soft,
                                pal.accent,
                                "Add files",
                            )
                            .clicked()
                            {
                                let state_bg = state_handle.clone();
                                std::thread::spawn(move || {
                                    if let Some(files) = rfd::FileDialog::new().pick_files() {
                                        if let Ok(mut st) = state_bg.lock() {
                                            add_paths_to_shelf(&mut st, files);
                                        }
                                    }
                                });
                            }
                        });
                    });
                    ui.add_space(4.0);

                    if st.shelf_files.is_empty() {
                        ui.add_space(28.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(crate::i18n::ui("Drop files here"))
                                    .size(12.0)
                                    .strong()
                                    .color(pal.text_primary),
                            );
                            ui.label(
                                RichText::new("or beam via Wi-Fi QR")
                                    .size(10.0)
                                    .color(pal.text_secondary),
                            );
                        });
                    } else {
                        let mut remove_idx = None;
                        ScrollArea::vertical()
                            .max_height(114.0)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for (idx, file) in st.shelf_files.iter().enumerate() {
                                    let (ext_lbl, ext_bg, ext_fg) = ext_badge(&file.name, pal);
                                    ui.horizontal(|ui| {
                                        egui::Frame::new()
                                            .fill(ext_bg)
                                            .corner_radius(CornerRadius::same(4))
                                            .inner_margin(egui::Margin::symmetric(4, 1))
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new(&ext_lbl)
                                                        .size(8.0)
                                                        .strong()
                                                        .color(ext_fg),
                                                );
                                            });
                                        ui.label(
                                            RichText::new(truncate(&file.name, 16))
                                                .size(10.5)
                                                .color(pal.text_primary),
                                        );
                                        ui.label(
                                            RichText::new(widgets::fmt_size(file.size_bytes))
                                                .size(9.5)
                                                .color(pal.text_secondary),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if widgets::icon_btn(
                                                    ui,
                                                    Icon::Close,
                                                    16.0,
                                                    Color32::TRANSPARENT,
                                                    pal.text_secondary,
                                                    "Remove",
                                                )
                                                .clicked()
                                                {
                                                    remove_idx = Some(idx);
                                                }
                                                if widgets::icon_btn(
                                                    ui,
                                                    Icon::External,
                                                    16.0,
                                                    Color32::TRANSPARENT,
                                                    pal.text_secondary,
                                                    "Open",
                                                )
                                                .clicked()
                                                {
                                                    platform::open_path_or_url(
                                                        &file.path.display().to_string(),
                                                    );
                                                }
                                            },
                                        );
                                    });
                                }
                            });
                        if let Some(i) = remove_idx {
                            st.shelf_files.remove(i);
                        }
                    }
                });
        });

        // Right: Zero-app Wi-Fi QR Transfer
        cols[1].vertical(|ui| {
            widgets::glass_card(ui, pal, 8.0, |ui| {
                ui.set_min_height(114.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("WI-FI QR")
                            .size(9.5)
                            .strong()
                            .color(pal.text_secondary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let running = st.wifi_share.running;
                        if running
                            && widgets::icon_btn(
                                ui,
                                Icon::Copy,
                                18.0,
                                pal.surface_hover,
                                pal.text_secondary,
                                "Copy LAN URL",
                            )
                            .clicked()
                        {
                            ui.ctx().copy_text(st.wifi_share.url.clone());
                            st.set_status(crate::i18n::ui("Copied URL"));
                        }
                        let (bg, fg, tip) = if running {
                            (
                                Color32::from_rgba_unmultiplied(
                                    pal.danger.r(),
                                    pal.danger.g(),
                                    pal.danger.b(),
                                    34,
                                ),
                                pal.danger,
                                "Stop Wi-Fi QR server",
                            )
                        } else {
                            (pal.accent_soft, pal.accent, "Start Wi-Fi QR server")
                        };
                        if widgets::icon_btn(ui, Icon::Qr, 18.0, bg, fg, tip).clicked() {
                            if running {
                                let sh = state_handle.clone();
                                std::thread::spawn(move || wifi_share::stop_wifi_server(&sh));
                            } else {
                                let sh = state_handle.clone();
                                std::thread::spawn(move || wifi_share::start_wifi_server(sh));
                            }
                        }
                    });
                });

                ui.add_space(4.0);

                if st.wifi_share.running && st.wifi_share.qr_width > 0 {
                    ui.vertical_centered(|ui| {
                        draw_qr_code(
                            ui,
                            st.wifi_share.qr_width,
                            &st.wifi_share.qr_modules,
                            82.0,
                        );
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(format!("{}:{}", st.wifi_share.lan_ip, st.wifi_share.port))
                                .size(9.5)
                                .monospace()
                                .color(pal.text_secondary),
                        );
                        if let Some(error) = &st.wifi_share.error {
                            ui.label(RichText::new(error).size(9.5).color(pal.warning));
                        }
                    });
                } else {
                    ui.add_space(26.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(crate::i18n::ui("Phone Transfer"))
                                .size(12.0)
                                .strong()
                                .color(pal.text_primary),
                        );
                        ui.label(
                            RichText::new(crate::i18n::ui("Tap QR icon · zero app needed"))
                                .size(10.0)
                                .color(pal.text_secondary),
                        );
                        if let Some(error) = &st.wifi_share.error {
                            ui.label(RichText::new(error).size(10.0).color(pal.danger));
                        }
                    });
                }
            });
        });
    });
    None
}

fn draw_drop_targets(ui: &mut Ui, pal: &ThemePalette, pointer: Option<Pos2>) -> (Rect, Rect) {
    let mut shelf_rect = Rect::NOTHING;
    let mut phone_rect = Rect::NOTHING;
    ui.columns(2, |cols| {
        shelf_rect = cols[0]
            .allocate_exact_size(
                Vec2::new(cols[0].available_width(), DROP_TARGET_HEIGHT),
                egui::Sense::hover(),
            )
            .0;
        phone_rect = cols[1]
            .allocate_exact_size(
                Vec2::new(cols[1].available_width(), DROP_TARGET_HEIGHT),
                egui::Sense::hover(),
            )
            .0;
    });

    let hovered = pointer.and_then(|pos| {
        if phone_rect.contains(pos) && !shelf_rect.contains(pos) {
            Some(DropTarget::Phone)
        } else if shelf_rect.contains(pos) {
            Some(DropTarget::Shelf)
        } else {
            None
        }
    });

    for (rect, icon, label, is_hovered) in [
        (
            shelf_rect,
            Icon::Folder,
            "Keep in shelf",
            hovered == Some(DropTarget::Shelf),
        ),
        (
            phone_rect,
            Icon::Smartphone,
            "Send to phone",
            hovered == Some(DropTarget::Phone),
        ),
    ] {
        let (fill, stroke, icon_color) = if is_hovered {
            (pal.accent_soft, Stroke::new(1.4_f32, pal.accent), pal.accent)
        } else {
            (pal.surface, Stroke::new(1.0_f32, pal.card_border), pal.text_secondary)
        };
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(13), fill);
        p.rect_stroke(rect, CornerRadius::same(13), stroke, StrokeKind::Inside);

        let galley = p.layout_no_wrap(label.to_owned(), font_medium(11.5), pal.text_primary);
        let icon_size = 22.0;
        let gap = 8.0;
        let total_h = icon_size + gap + galley.size().y;
        let top_y = rect.center().y - total_h * 0.5;
        paint_icon(
            p,
            icon,
            Pos2::new(rect.center().x, top_y + icon_size * 0.5),
            icon_size,
            icon_color,
        );
        p.galley(
            Pos2::new(rect.center().x - galley.size().x * 0.5, top_y + icon_size + gap),
            galley,
            pal.text_primary,
        );
    }

    (shelf_rect, phone_rect)
}

fn draw_qr_code(ui: &mut Ui, width: usize, modules: &[bool], size_px: f32) {
    let quiet = 2usize;
    let total = width + quiet * 2;
    let cell = size_px / total as f32;
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size_px), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(9), Color32::WHITE);
    for y in 0..width {
        for x in 0..width {
            if modules.get(y * width + x).copied().unwrap_or(false) {
                let min = Pos2::new(
                    rect.min.x + (x + quiet) as f32 * cell,
                    rect.min.y + (y + quiet) as f32 * cell,
                );
                let r = Rect::from_min_size(min, Vec2::splat(cell + 0.3));
                p.rect_filled(r, 0.0, Color32::BLACK);
            }
        }
    }
}

fn ext_badge(name: &str, pal: &ThemePalette) -> (String, Color32, Color32) {
    let ext = std::path::Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("FILE")
        .to_uppercase();
    let short: String = ext.chars().take(4).collect();
    match short.as_str() {
        "PDF" => (short, Color32::from_rgb(72, 22, 28), Color32::from_rgb(248, 113, 113)),
        "ZIP" | "TAR" | "GZ" | "7Z" | "RAR" => {
            (short, Color32::from_rgb(67, 45, 18), Color32::from_rgb(245, 158, 11))
        }
        "PNG" | "JPG" | "JPEG" | "WEBP" | "GIF" | "SVG" => {
            (short, Color32::from_rgb(20, 58, 32), Color32::from_rgb(34, 197, 94))
        }
        "MP4" | "MKV" | "MOV" | "WEBM" => {
            (short, Color32::from_rgb(48, 24, 72), Color32::from_rgb(192, 132, 252))
        }
        "MP3" | "WAV" | "FLAC" | "OGG" => {
            (short, Color32::from_rgb(70, 22, 52), Color32::from_rgb(244, 114, 182))
        }
        _ => (short, pal.surface_hover, pal.text_secondary),
    }
}

fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;
    use egui::Shape;
    use std::sync::{Arc, Mutex};

    #[test]
    fn pick_drop_target_prefers_phone_only_inside_phone_rect() {
        let shelf = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(180.0, 130.0));
        let phone = Rect::from_min_size(Pos2::new(190.0, 0.0), Vec2::new(180.0, 130.0));

        assert_eq!(pick_drop_target(shelf, phone, Some(Pos2::new(90.0, 65.0))), DropTarget::Shelf);
        assert_eq!(pick_drop_target(shelf, phone, Some(Pos2::new(280.0, 65.0))), DropTarget::Phone);
        assert_eq!(pick_drop_target(shelf, phone, Some(Pos2::new(185.0, 65.0))), DropTarget::Shelf);
        assert_eq!(pick_drop_target(shelf, phone, Some(Pos2::new(400.0, 200.0))), DropTarget::Shelf);
        assert_eq!(pick_drop_target(shelf, phone, None), DropTarget::Shelf);
    }

    #[test]
    fn dragging_files_draws_non_overlapping_drop_targets() {
        let ctx = egui::Context::default();
        crate::install_modern_fonts(&ctx);
        let config = AppConfig::default();
        let pal =
            ThemePalette::from_config(config.theme, config.pastel_palette, &config.custom_theme);
        let state = Arc::new(Mutex::new(SharedState::new(config)));
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(404.0, 160.0))),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut st = state.lock().unwrap();
                draw_shelf_tab(ui, &mut st, &state, &pal, true);
            });
        });

        let find_label = |label: &str| {
            out.shapes.iter().find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == label => {
                    Some(Rect::from_min_size(t.pos, t.galley.size()))
                }
                _ => None,
            })
        };

        let shelf_label = find_label("Keep in shelf").expect("Keep in shelf label should be drawn");
        let phone_label = find_label("Send to phone").expect("Send to phone label should be drawn");
        assert!(!shelf_label.intersects(phone_label));
    }
}
