use crate::hud::icons::Icon;
use crate::hud::widgets;
use crate::platform;
use crate::services::downloads::{downloads_dir, send_download_action, DownloadItem, DownloadStatus};
use crate::state::SharedState;
use crate::theme::ThemePalette;
use egui::{Color32, RichText, ScrollArea, Sense, Ui, Vec2};
use std::time::Duration;

pub fn draw_downloads_tab(ui: &mut Ui, st: &mut SharedState, pal: &ThemePalette) {
    let total = st.downloads.len();
    let active_count = st
        .downloads
        .iter()
        .filter(|item| item.is_active())
        .count();

    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), 22.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.label(
                RichText::new("ACTIVE DOWNLOADS")
                    .size(9.5)
                    .strong()
                    .color(pal.text_secondary),
            );
            if total > 0 {
                let badge_col = if active_count > 0 { pal.accent } else { pal.warning };
                egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(
                        badge_col.r(),
                        badge_col.g(),
                        badge_col.b(),
                        38,
                    ))
                    .corner_radius(egui::CornerRadius::same(6))
                    .inner_margin(egui::Margin::symmetric(5, 1))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("{total}"))
                                .size(8.5)
                                .strong()
                                .color(badge_col),
                        );
                    });
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::icon_btn(
                    ui,
                    Icon::Folder,
                    20.0,
                    pal.surface_hover,
                    pal.text_secondary,
                    "Open Downloads folder",
                )
                .clicked()
                {
                    platform::open_path_or_url(&downloads_dir().display().to_string());
                }
            });
        },
    );

    ui.add_space(5.0);

    if st.downloads.is_empty() {
        ui.add_space(36.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new("No active downloads")
                    .size(12.5)
                    .strong()
                    .color(pal.text_primary),
            );
            ui.label(
                RichText::new("Ongoing browser downloads appear here")
                    .size(10.5)
                    .color(pal.text_secondary),
            );
        });
        return;
    }

    let now = ui.input(|input| input.time);
    let mut status_msg: Option<String> = None;

    ScrollArea::vertical()
        .max_height(132.0)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for item in st.downloads.iter() {
                widgets::glass_card(ui, pal, 7.0, |ui| {
                    if let Some(msg) = draw_download_row(ui, item, pal, now) {
                        status_msg = Some(msg);
                    }
                });
                ui.add_space(4.0);
            }
        });

    if let Some(msg) = status_msg {
        st.set_status(msg);
    }

    if active_count > 0 {
        ui.ctx().request_repaint_after(Duration::from_millis(90));
    }
}

fn draw_download_row(
    ui: &mut Ui,
    item: &DownloadItem,
    pal: &ThemePalette,
    time: f64,
) -> Option<String> {
    let mut msg = None;
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), 20.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            draw_status_dot(ui, item.status, pal, time);

            ui.label(
                RichText::new(truncate(&item.filename, 24))
                    .size(11.0)
                    .strong()
                    .color(pal.text_primary),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;

                if item.browser_id.is_some()
                    && widgets::icon_btn(
                        ui,
                        Icon::Close,
                        18.0,
                        Color32::TRANSPARENT,
                        pal.text_secondary,
                        "Cancel download",
                    )
                    .clicked()
                {
                    if let Err(e) = send_download_action(item, "cancel") {
                        msg = Some(e.to_string());
                    }
                }

                let (pp_icon, pp_tip, pp_action) = match item.status {
                    DownloadStatus::Active => (Icon::Pause, "Pause download", "pause"),
                    DownloadStatus::Paused => (Icon::Play, "Resume download", "resume"),
                };
                if widgets::icon_btn(
                    ui,
                    pp_icon,
                    18.0,
                    pal.surface_hover,
                    pal.text_primary,
                    pp_tip,
                )
                .clicked()
                {
                    if let Err(e) = send_download_action(item, pp_action) {
                        msg = Some(e.to_string());
                    }
                }

                let size_str = match item.total_bytes {
                    Some(t) => format!("{} / {}", fmt_size(item.size_bytes), fmt_size(t)),
                    None => fmt_size(item.size_bytes),
                };
                let meta = if item.status == DownloadStatus::Paused {
                    format!("Paused · {size_str}")
                } else if item.speed_bps > 0 {
                    format!("{}/s · {size_str}", fmt_size(item.speed_bps))
                } else {
                    format!("{} · {size_str}", item.browser)
                };
                ui.label(RichText::new(meta).size(9.5).color(pal.text_secondary));
            });
        },
    );

    ui.add_space(4.0);
    if let Some(frac) = item.progress() {
        ui.add(
            egui::ProgressBar::new(frac)
                .desired_width(ui.available_width())
                .desired_height(3.0)
                .fill(if item.is_active() { pal.accent } else { pal.warning }),
        );
    } else {
        ui.add(
            egui::ProgressBar::new(if item.is_active() { 0.35 } else { 0.0 })
                .desired_width(ui.available_width())
                .desired_height(3.0)
                .fill(if item.is_active() { pal.accent } else { pal.warning })
                .animate(item.is_active()),
        );
    }
    msg
}

fn draw_status_dot(ui: &mut Ui, status: DownloadStatus, pal: &ThemePalette, time: f64) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
    let painter = ui.painter();
    let center = rect.center();

    match status {
        DownloadStatus::Active => {
            let pulse = ((time * 4.0).sin() as f32 * 0.5 + 0.5).clamp(0.0, 1.0);
            painter.circle_filled(
                center,
                3.0 + pulse * 1.8,
                Color32::from_rgba_unmultiplied(
                    pal.accent.r(),
                    pal.accent.g(),
                    pal.accent.b(),
                    (34.0 + pulse * 50.0) as u8,
                ),
            );
            painter.circle_filled(center, 3.0, pal.accent);
        }
        DownloadStatus::Paused => {
            painter.circle_filled(center, 3.0, pal.warning);
        }
    }
}

fn fmt_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.1}G", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    } else if bytes >= 1024 * 1024 {
        format!("{:.1}M", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0}K", bytes as f64 / 1024.0)
    } else {
        format!("{bytes}B")
    }
}

fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
