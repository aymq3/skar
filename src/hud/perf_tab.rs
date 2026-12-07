use crate::config::InGameReminder;
use crate::hud::icons::Icon;
use crate::hud::widgets;
use crate::state::SharedState;
use crate::theme::ThemePalette;
use chrono::Local;
use egui::{Color32, CornerRadius, RichText, ScrollArea, Ui, Vec2};
use std::collections::VecDeque;

#[derive(Default)]
pub struct PerfUiState {
    pub new_title: String,
    pub new_interval: String,
}

pub fn draw_perf_tab(
    ui: &mut Ui,
    st: &mut SharedState,
    ui_state: &mut PerfUiState,
    pal: &ThemePalette,
) {
    // Sleek 4-column telemetry strip: neutral by default, semantic colors ONLY on thresholds!
    let fps_ceil = st
        .perf
        .fps_history
        .iter()
        .copied()
        .fold(60.0_f32, f32::max)
        .max(60.0);
    let fps_col = if st.perf.fps < 30.0 {
        pal.danger
    } else if st.perf.fps < 50.0 {
        pal.warning
    } else {
        pal.text_primary
    };
    let cpu_col = if st.perf.cpu_pct >= 90.0 || st.perf.cpu_temp_c.is_some_and(|t| t >= 88.0) {
        pal.danger
    } else if st.perf.cpu_pct >= 75.0 || st.perf.cpu_temp_c.is_some_and(|t| t >= 75.0) {
        pal.warning
    } else {
        pal.text_primary
    };
    let gpu_u_num = st.perf.gpu.usage_pct.unwrap_or(0.0);
    let gpu_col = if gpu_u_num >= 92.0 || st.perf.gpu.temp_c.is_some_and(|t| t >= 86.0) {
        pal.danger
    } else if gpu_u_num >= 80.0 || st.perf.gpu.temp_c.is_some_and(|t| t >= 75.0) {
        pal.warning
    } else {
        pal.text_primary
    };
    let ram_frac = if st.perf.ram_total_gb > 0.1 {
        (st.perf.ram_used_gb / st.perf.ram_total_gb).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let ram_col = if ram_frac >= 0.90 {
        pal.danger
    } else if ram_frac >= 0.78 {
        pal.warning
    } else {
        pal.text_primary
    };

    ui.columns(4, |cols| {
        draw_mini_metric(
            &mut cols[0],
            pal,
            "FPS",
            &format!("{:.0}", st.perf.fps),
            fps_col,
            Some((&st.perf.fps_history, fps_ceil)),
            None,
        );
        let cpu_lbl = st
            .perf
            .cpu_temp_c
            .map(|t| format!("CPU {:.0}°C", t))
            .unwrap_or_else(|| "CPU".into());
        draw_mini_metric(
            &mut cols[1],
            pal,
            &cpu_lbl,
            &format!("{:.0}%", st.perf.cpu_pct),
            cpu_col,
            Some((&st.perf.cpu_history, 100.0)),
            None,
        );
        let gpu_val = st
            .perf
            .gpu
            .usage_pct
            .map(|v| format!("{:.0}%", v))
            .unwrap_or_else(|| "--".into());
        let gpu_lbl = st
            .perf
            .gpu
            .temp_c
            .map(|t| format!("GPU {:.0}°C", t))
            .unwrap_or_else(|| "GPU".into());
        draw_mini_metric(
            &mut cols[2],
            pal,
            &gpu_lbl,
            &gpu_val,
            gpu_col,
            Some((&st.perf.gpu_history, 100.0)),
            None,
        );
        draw_mini_metric(
            &mut cols[3],
            pal,
            "RAM",
            &format!("{:.1}G", st.perf.ram_used_gb),
            ram_col,
            None,
            Some(ram_frac),
        );
    });

    // Detected hardware summary line (CPU · GPU)
    if !st.perf.cpu_name.is_empty() || !st.perf.gpu.name.is_empty() {
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            let hw = format!("{}  ·  {}", st.perf.cpu_name, st.perf.gpu.name);
            ui.label(RichText::new(hw).size(9.0).color(pal.text_secondary));
        });
    }

    ui.add_space(3.0);

    // In-Game Reminders bar (settings live in the dedicated Settings window)
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), 24.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.label(
                RichText::new("IN-GAME REMINDERS")
                    .size(9.0)
                    .strong()
                    .color(pal.text_secondary),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let add_clicked = widgets::icon_btn(
                    ui,
                    Icon::Plus,
                    22.0,
                    pal.accent_soft,
                    pal.accent,
                    "Add reminder",
                )
                .clicked();
                let int_resp =
                    widgets::sleek_input(ui, &mut ui_state.new_interval, "30m", 38.0, pal);
                let title_resp =
                    widgets::sleek_input(ui, &mut ui_state.new_title, "Add reminder...", 126.0, pal);
                let enter_pressed = (title_resp.lost_focus() || int_resp.lost_focus())
                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if add_clicked || enter_pressed {
                    let t = ui_state.new_title.trim();
                    if t.is_empty() {
                        if add_clicked {
                            st.set_status("Enter a reminder title first");
                        }
                    } else {
                        let mins = ui_state
                            .new_interval
                            .trim()
                            .trim_end_matches('m')
                            .parse::<u32>()
                            .unwrap_or(30)
                            .max(1);
                        st.config.reminders.push(InGameReminder {
                            id: format!("rem-{}", Local::now().timestamp_millis()),
                            title: t.to_string(),
                            interval_minutes: mins,
                            enabled: true,
                        });
                        ui_state.new_title.clear();
                        ui_state.new_interval.clear();
                        st.config.save();
                    }
                }
            });
        },
    );

    ui.add_space(4.0);

    // Compact reminders list
    let mut delete_idx = None;
    let mut changed = false;
    ScrollArea::vertical()
        .max_height(68.0)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (idx, rem) in st.config.reminders.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    if widgets::ios_toggle(ui, &mut rem.enabled, "", pal).changed() {
                        changed = true;
                    }
                    ui.label(
                        RichText::new(&rem.title)
                            .size(11.0)
                            .color(if rem.enabled {
                                pal.text_primary
                            } else {
                                pal.text_secondary
                            }),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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
                            delete_idx = Some(idx);
                        }
                        ui.label(
                            RichText::new(format!("{}m", rem.interval_minutes))
                                .size(10.0)
                                .color(pal.text_secondary),
                        );
                    });
                });
            }
        });
    if let Some(i) = delete_idx {
        st.config.reminders.remove(i);
        changed = true;
    }
    if changed {
        st.config.save();
    }
}

fn draw_mini_metric(
    ui: &mut Ui,
    pal: &ThemePalette,
    label: &str,
    value: &str,
    color: Color32,
    history: Option<(&VecDeque<f32>, f32)>,
    bar_frac: Option<f32>,
) {
    widgets::glass_card(ui, pal, 7.0, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(label).size(9.5).color(pal.text_secondary));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(value).size(13.5).strong().color(pal.text_primary));
            });
        });
        ui.add_space(3.0);
        if let Some((data, max_val)) = history {
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 16.0), egui::Sense::hover());
            widgets::area_sparkline(ui.painter(), rect, data, max_val, color);
        } else if let Some(frac) = bar_frac {
            ui.add_space(6.0);
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 4.5), egui::Sense::hover());
            ui.painter()
                .rect_filled(rect, CornerRadius::same(2), pal.toggle_off);
            let fill = egui::Rect::from_min_size(
                rect.min,
                Vec2::new((rect.width() * frac).max(3.0), rect.height()),
            );
            ui.painter().rect_filled(fill, CornerRadius::same(2), color);
            ui.add_space(5.5);
        }
    });
}
