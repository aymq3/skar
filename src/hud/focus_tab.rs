use crate::hud::icons::{paint_icon, Icon};
use crate::hud::widgets;
use crate::services::weather;
use crate::state::{AppStateHandle, FocusPhase, SharedState};
use crate::theme::ThemePalette;
use egui::{Align2, Color32, FontId, Pos2, RichText, Stroke, Ui, Vec2};
use std::time::Instant;

pub fn draw_focus_tab(
    ui: &mut Ui,
    st: &mut SharedState,
    state_handle: &AppStateHandle,
    pal: &ThemePalette,
) {
    ui.columns(2, |cols| {
        // Left: Sleek Pomodoro Ring with vector Play/Pause & Reset icons
        cols[0].vertical(|ui| {
            widgets::glass_card(ui, pal, 8.0, |ui| {
                ui.set_min_height(114.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let short_lbl = format!("{}m", st.config.focus_short_break_mins);
                    let long_lbl = format!("{}m", st.config.focus_long_break_mins);
                    for (phase, lbl, mins) in [
                        (FocusPhase::Work, "Work", st.config.focus_work_mins),
                        (FocusPhase::ShortBreak, short_lbl.as_str(), st.config.focus_short_break_mins),
                        (FocusPhase::LongBreak, long_lbl.as_str(), st.config.focus_long_break_mins),
                    ] {
                        let active = st.focus.phase == phase;
                        if widgets::pill_button(
                            ui,
                            lbl,
                            if active { pal.tab_active_bg } else { Color32::TRANSPARENT },
                            if active { pal.text_primary } else { pal.text_secondary },
                            pal,
                        )
                        .clicked()
                        {
                            st.focus.phase = phase;
                            st.focus.running = false;
                            st.focus.total_secs = mins.max(1) * 60;
                            st.focus.remaining_secs = st.focus.total_secs;
                        }
                    }
                });

                ui.add_space(6.0);

                ui.horizontal(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(Vec2::splat(78.0), egui::Sense::hover());
                    let p = ui.painter();
                    let center = rect.center();
                    let r = 34.0;
                    p.circle_stroke(center, r, Stroke::new(4.0_f32, pal.toggle_off));
                    let prog = st.focus.progress().clamp(0.0, 1.0);
                    let steps = (prog * 48.0).ceil() as usize;
                    if steps >= 1 {
                        let mut pts = Vec::with_capacity(steps + 1);
                        for i in 0..=steps {
                            let a = -std::f32::consts::FRAC_PI_2
                                + (i as f32 / 48.0) * std::f32::consts::TAU;
                            pts.push(Pos2::new(center.x + a.cos() * r, center.y + a.sin() * r));
                        }
                        p.add(egui::Shape::line(pts, Stroke::new(4.0_f32, pal.accent)));
                    }
                    p.text(
                        center,
                        Align2::CENTER_CENTER,
                        st.focus.format_remaining(),
                        FontId::monospace(15.0),
                        pal.text_primary,
                    );

                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.add_space(12.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(ui.available_width(), 28.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                let icon = if st.focus.running {
                                    Icon::Pause
                                } else {
                                    Icon::Play
                                };
                                if widgets::icon_btn(
                                    ui,
                                    icon,
                                    26.0,
                                    pal.surface_hover,
                                    pal.text_secondary,
                                    if st.focus.running { "Pause" } else { "Start" },
                                )
                                .clicked()
                                {
                                    st.focus.running = !st.focus.running;
                                }
                                if widgets::icon_btn(
                                    ui,
                                    Icon::Refresh,
                                    26.0,
                                    pal.surface_hover,
                                    pal.text_secondary,
                                    "Reset",
                                )
                                .clicked()
                                {
                                    st.focus.running = false;
                                    st.focus.remaining_secs = st.focus.total_secs;
                                }
                            },
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!("{} sessions", st.focus.completed_sessions))
                                .size(9.5)
                                .color(pal.text_secondary),
                        );
                    });
                });
            });
        });

        // Right: Timer (top) + Weather (bottom)
        cols[1].vertical(|ui| {
            widgets::glass_card(ui, pal, 8.0, |ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), 24.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                    let (timer_icon_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                    paint_icon(
                        ui.painter(),
                        Icon::Timer,
                        timer_icon_rect.center(),
                        13.0,
                        pal.text_secondary,
                    );
                    ui.label(
                        RichText::new(st.mic_call.format_timer())
                            .size(14.0)
                            .monospace()
                            .strong()
                            .color(pal.text_primary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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
                            st.mic_call.call_active = false;
                            st.mic_call.call_started_at = None;
                            st.mic_call.call_accumulated_secs = 0;
                        }
                        let c_icon = if st.mic_call.call_active {
                            Icon::Pause
                        } else {
                            Icon::Play
                        };
                        if widgets::icon_btn(
                            ui,
                            c_icon,
                            22.0,
                            pal.surface_hover,
                            pal.text_secondary,
                            if st.mic_call.call_active {
                                "Pause timer"
                            } else {
                                "Start timer"
                            },
                        )
                        .clicked()
                        {
                            if st.mic_call.call_active {
                                st.mic_call.call_accumulated_secs = st.mic_call.elapsed_secs();
                                st.mic_call.call_active = false;
                                st.mic_call.call_started_at = None;
                            } else {
                                st.mic_call.call_active = true;
                                st.mic_call.call_started_at = Some(Instant::now());
                            }
                        }
                    });
                },
                );
            });

            ui.add_space(6.0);

            widgets::glass_card(ui, pal, 8.0, |ui| {
                ui.horizontal(|ui| {
                    if let Some(t_c) = st.weather.temp_c {
                        let temp_disp = if st.config.weather_fahrenheit {
                            format!("{:.0}°F", t_c * 9.0 / 5.0 + 32.0)
                        } else {
                            format!("{:.0}°C", t_c)
                        };
                        ui.label(
                            RichText::new(temp_disp)
                                .size(19.0)
                                .strong()
                                .color(pal.text_primary),
                        );
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(&st.weather.city)
                                    .size(11.0)
                                    .strong()
                                    .color(pal.text_primary),
                            );
                            ui.label(
                                RichText::new(&st.weather.condition)
                                    .size(9.5)
                                    .color(pal.text_secondary),
                            );
                        });
                    } else {
                        ui.label(
                            RichText::new(&st.weather.condition)
                                .size(11.0)
                                .color(pal.text_secondary),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::icon_btn(
                            ui,
                            Icon::Refresh,
                            20.0,
                            pal.surface_hover,
                            pal.text_secondary,
                            "Refresh weather",
                        )
                        .clicked()
                        {
                            weather::refresh_weather_now(state_handle.clone());
                        }
                    });
                });
                if let (Some(feels), Some(hum)) = (st.weather.feels_like_c, st.weather.humidity_pct) {
                    ui.add_space(4.0);
                    let feels_disp = if st.config.weather_fahrenheit {
                        format!("{:.0}°F", feels * 9.0 / 5.0 + 32.0)
                    } else {
                        format!("{:.0}°C", feels)
                    };
                    ui.label(
                        RichText::new(format!("Feels {} · Humidity {}%", feels_disp, hum))
                            .size(9.5)
                            .color(pal.text_secondary),
                    );
                }
            });
        });
    });
}
