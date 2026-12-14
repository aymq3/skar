use crate::hud::icons::Icon;
use crate::hud::widgets;
use crate::platform;
use crate::services::wifi_share;
use crate::state::{AppStateHandle, SharedState, ShelfFile};
use crate::theme::ThemePalette;
use chrono::Local;
use egui::{Color32, CornerRadius, Pos2, Rect, RichText, ScrollArea, Stroke, Ui, Vec2};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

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
) {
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
                                RichText::new("Drop files here")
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
                                            RichText::new(fmt_size(file.size_bytes))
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
                            st.set_status("Copied URL");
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
                            RichText::new("Phone Transfer")
                                .size(12.0)
                                .strong()
                                .color(pal.text_primary),
                        );
                        ui.label(
                            RichText::new("Tap QR icon · zero app needed")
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

fn fmt_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1}M", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0}K", bytes as f64 / 1024.0)
    } else {
        format!("{}B", bytes)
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
