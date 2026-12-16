use crate::config::WorldClock;
use crate::hud::{icons::Icon, widgets};
use crate::services::world_clock::{format_utc_offset, time_in};
use crate::state::{Countdown, DiskUsage, PerfState};
use crate::theme::{
    font_medium, font_mono, font_semibold, rich_medium, rich_semibold, ThemePalette,
};
use chrono::{DateTime, FixedOffset, Local, Timelike, Utc};
use egui::{text::TextWrapping, Align, Layout, Pos2, Rect, Sense, Ui, Vec2};
use std::time::{Duration, Instant};

pub(super) fn world_clock(ui: &mut Ui, pal: &ThemePalette, clocks: &[WorldClock]) {
    let utc_now = Utc::now();
    let local_date = Local::now().date_naive();
    let mut resolved: Vec<(&str, DateTime<FixedOffset>)> = clocks
        .iter()
        .filter_map(|clock| Some((clock.label.as_str(), time_in(&clock.zone, utc_now)?)))
        .take(4)
        .collect();
    if resolved.is_empty() {
        resolved.push(("UTC", utc_now.fixed_offset()));
    }

    if resolved.len() == 1 {
        let (label, dt) = resolved[0];
        let day_diff = dt.date_naive().signed_duration_since(local_date).num_days();
        let offset = format_utc_offset(dt.offset().local_minus_utc() / 60);
        ui.label(rich_medium(crate::i18n::ui("World clock"), 11.0, pal.text_secondary));
        ui.label(rich_semibold(
            dt.format("%H:%M").to_string(),
            30.0,
            pal.text_primary,
        ));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let max_label_w = if day_diff != 0 {
                (ui.available_width() - 26.0).max(20.0)
            } else {
                ui.available_width()
            };
            ui.allocate_ui(Vec2::new(max_label_w, 14.0), |ui| {
                ui.add(egui::Label::new(rich_medium(label, 11.0, pal.text_secondary)).truncate())
                    .on_hover_text(format!("{label}\n{offset}"));
            });
            if day_diff != 0 {
                ui.label(rich_medium(format!("{day_diff:+}d"), 11.0, pal.accent));
            }
        });
    } else {
        ui.spacing_mut().item_spacing.y = 4.0;
        let col_w = (ui.available_width() - 6.0).max(40.0) / 2.0;
        for row in resolved.chunks(2) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for &(label, dt) in row {
                    let day_diff = dt.date_naive().signed_duration_since(local_date).num_days();
                    let offset = format_utc_offset(dt.offset().local_minus_utc() / 60);
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(col_w, 37.0), Sense::hover());
                    let painter = ui.painter();
                    painter.text(
                        rect.left_top(),
                        egui::Align2::LEFT_TOP,
                        dt.format("%H:%M").to_string(),
                        font_semibold(17.0),
                        pal.text_primary,
                    );

                    let badge_text = (day_diff != 0).then(|| format!("{day_diff:+}d"));
                    let badge_w = badge_text.as_ref().map_or(0.0, |text| {
                        let galley =
                            painter.layout_no_wrap(text.clone(), font_medium(10.0), pal.accent);
                        painter.galley(
                            Pos2::new(rect.right() - galley.size().x, rect.top() + 22.0),
                            galley.clone(),
                            pal.accent,
                        );
                        galley.size().x + 4.0
                    });

                    let mut label_job = egui::text::LayoutJob::simple_singleline(
                        label.to_owned(),
                        font_medium(10.0),
                        pal.text_secondary,
                    );
                    label_job.wrap = TextWrapping::truncate_at_width((col_w - badge_w).max(16.0));
                    let label_galley = painter.layout_job(label_job);
                    painter.galley(
                        Pos2::new(rect.left(), rect.top() + 22.0),
                        label_galley,
                        pal.text_secondary,
                    );

                    resp.on_hover_text(format!("{label}\n{offset}"));
                }
            });
        }
    }

    let past_nanos = u64::from(utc_now.second().min(59)) * 1_000_000_000
        + u64::from(utc_now.nanosecond().min(999_999_999));
    let until_next_min =
        Duration::from_nanos(60_000_000_000u64.saturating_sub(past_nanos).max(1_000_000));
    ui.ctx().request_repaint_after(until_next_min);
}

pub(super) fn disks(ui: &mut Ui, pal: &ThemePalette, disks: &[DiskUsage]) {
    if disks.is_empty() {
        ui.label(rich_medium(crate::i18n::ui("Reading disks…"), 11.0, pal.text_secondary));
        return;
    }

    ui.spacing_mut().item_spacing.y = 5.0;
    for disk in disks.iter().take(3) {
        let (rect, resp) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::hover());
        let painter = ui.painter();
        let free_bytes = disk.total_bytes.saturating_sub(disk.used_bytes);
        let free_text = format!("{} free", format_bytes(free_bytes));
        let free_galley =
            painter.layout_no_wrap(free_text, font_medium(10.5), pal.text_secondary);
        painter.galley(
            Pos2::new(rect.right() - free_galley.size().x, rect.top()),
            free_galley.clone(),
            pal.text_secondary,
        );

        let mut name_job = egui::text::LayoutJob::simple_singleline(
            disk.name.clone(),
            font_semibold(11.0),
            pal.text_primary,
        );
        name_job.wrap =
            TextWrapping::truncate_at_width((rect.width() - free_galley.size().x - 8.0).max(20.0));
        let name_galley = painter.layout_job(name_job);
        painter.galley(rect.left_top(), name_galley, pal.text_primary);

        let frac = if disk.total_bytes > 0 {
            (disk.used_bytes as f32 / disk.total_bytes as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let bar_rect = Rect::from_min_size(
            Pos2::new(rect.left(), rect.bottom() - 4.0),
            Vec2::new(rect.width(), 4.0),
        );
        painter.rect_filled(bar_rect, 2.0, pal.toggle_off);
        if frac > 0.0 {
            let fill_col = if frac > 0.9 { pal.danger } else { pal.accent };
            let fill_w = (bar_rect.width() * frac).max(4.0).min(bar_rect.width());
            painter.rect_filled(
                Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, 4.0)),
                2.0,
                fill_col,
            );
        }

        resp.on_hover_text(format!(
            "{} / {}",
            format_bytes(disk.used_bytes),
            format_bytes(disk.total_bytes)
        ));
    }
}

fn format_bytes(bytes: u64) -> String {
    let val = bytes as f64;
    if val >= 1e12 {
        format!("{:.1} TB", val / 1e12)
    } else if val >= 1e9 {
        let gb = val / 1e9;
        if gb >= 100.0 {
            format!("{gb:.0} GB")
        } else {
            format!("{gb:.1} GB")
        }
    } else if val >= 1e6 {
        format!("{:.0} MB", val / 1e6)
    } else {
        format!("{bytes} B")
    }
}

pub(super) fn network(ui: &mut Ui, pal: &ThemePalette, perf: &PerfState) {
    ui.spacing_mut().item_spacing.y = 3.0;
    ui.label(rich_semibold(crate::i18n::ui("Network"), 12.0, pal.text_primary));
    let (graph, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::hover());
    let max_bps = perf
        .network_rx_history
        .iter()
        .chain(perf.network_tx_history.iter())
        .copied()
        .fold(100_000.0_f32, f32::max);
    widgets::area_sparkline(
        ui.painter(),
        graph,
        &perf.network_tx_history,
        max_bps,
        pal.text_secondary,
    );
    widgets::area_sparkline(
        ui.painter(),
        graph,
        &perf.network_rx_history,
        max_bps,
        pal.accent,
    );

    ui.horizontal(|ui| {
        ui.label(rich_medium(
            format!("↓ {}", super::system::bitrate(perf.network_rx_bps)),
            10.5,
            pal.accent,
        ));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(rich_medium(
                format!("↑ {}", super::system::bitrate(perf.network_tx_bps)),
                10.5,
                pal.text_secondary,
            ));
        });
    });
}

pub(super) fn timer(ui: &mut Ui, pal: &ThemePalette, countdown: &mut Countdown) {
    let now = Instant::now();
    ui.spacing_mut().item_spacing = Vec2::new(4.0, 2.0);
    ui.label(rich_semibold(crate::i18n::ui("Timer"), 14.0, pal.text_primary));
    ui.label(
        egui::RichText::new(countdown.format(now))
            .font(font_mono(27.0))
            .color(pal.text_primary),
    );
    ui.horizontal(|ui| {
        let has_time = !countdown.left(now).is_zero();
        ui.add_enabled_ui(has_time, |ui| {
            if super::system::play_pause(ui, countdown.running(), 22.0, pal) {
                countdown.toggle(now);
            }
        });
        if widgets::icon_btn(
            ui,
            Icon::Refresh,
            22.0,
            pal.surface_hover,
            pal.text_secondary,
            "Reset timer",
        )
        .clicked()
        {
            countdown.reset();
        }
        for mins in [1_u64, 5, 15] {
            let tip = if mins == 1 {
                "Add 1 minute".to_string()
            } else {
                format!("Add {mins} minutes")
            };
            if widgets::pill_button(
                ui,
                &format!("+{mins}"),
                pal.surface_hover,
                pal.text_primary,
                pal,
            )
            .on_hover_text(tip)
            .clicked()
            {
                countdown.add(Duration::from_secs(mins * 60), now);
            }
        }
    });

    if countdown.running() {
        ui.ctx().request_repaint_after(Duration::from_secs(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;

    #[test]
    fn meter_cards_fit_the_card_bounds() {
        let ctx = egui::Context::default();
        crate::install_modern_fonts(&ctx);
        let config = AppConfig::default();
        let pal =
            ThemePalette::from_config(config.theme, config.pastel_palette, &config.custom_theme);
        let size = Vec2::new(172.0, 82.0);
        let bounds = Rect::from_min_size(Pos2::ZERO, size);
        let input = egui::RawInput {
            screen_rect: Some(bounds),
            ..Default::default()
        };

        let clocks = vec![
            WorldClock {
                label: "London".into(),
                zone: "Europe/London".into(),
            },
            WorldClock {
                label: "Tokyo".into(),
                zone: "Asia/Tokyo".into(),
            },
            WorldClock {
                label: "New York".into(),
                zone: "America/New_York".into(),
            },
            WorldClock {
                label: "San Francisco".into(),
                zone: "America/Los_Angeles".into(),
            },
        ];
        let disk_list = vec![
            DiskUsage {
                name: "System".into(),
                used_bytes: 180_000_000_000,
                total_bytes: 256_000_000_000,
            },
            DiskUsage {
                name: "games".into(),
                used_bytes: 950_000_000_000,
                total_bytes: 1_000_000_000_000,
            },
            DiskUsage {
                name: "backup".into(),
                used_bytes: 100_000_000_000,
                total_bytes: 500_000_000_000,
            },
        ];
        let mut perf = PerfState {
            network_rx_bps: 12_500_000.0,
            network_tx_bps: 2_400_000.0,
            ..Default::default()
        };
        for i in 0..10 {
            perf.network_rx_history.push_back((i as f32) * 1_000_000.0);
            perf.network_tx_history.push_back((i as f32) * 200_000.0);
        }
        let mut countdown = Countdown::default();
        countdown.add(Duration::from_secs(300), Instant::now());

        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    for card in 0..5 {
                        let mut card_ui =
                            ui.new_child(egui::UiBuilder::new().id_salt(card).max_rect(bounds));
                        match card {
                            0 => world_clock(&mut card_ui, &pal, &[]),
                            1 => world_clock(&mut card_ui, &pal, &clocks),
                            2 => disks(&mut card_ui, &pal, &disk_list),
                            3 => network(&mut card_ui, &pal, &perf),
                            _ => timer(&mut card_ui, &pal, &mut countdown),
                        }
                        assert!(
                            bounds.expand(0.5).contains_rect(card_ui.min_rect()),
                            "card {card} {:?} overflows {bounds:?}",
                            card_ui.min_rect()
                        );
                    }
                });
        });
    }
}
