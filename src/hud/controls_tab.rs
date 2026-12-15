use crate::hud::icons::{paint_icon, Icon};
use crate::services::system_controls;
use crate::state::{AppStateHandle, SharedState};
use crate::theme::{rich_medium, ThemePalette};
use egui::{Color32, CornerRadius, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::time::{Duration, Instant};

const SLIDER_THROTTLE: Duration = Duration::from_millis(80);

#[derive(Default)]
pub struct ControlsUiState {
    /// Slider positions while dragging, so background readings cannot move the thumb.
    vol_drag: Option<u8>,
    bright_drag: Option<u8>,
    last_vol_sent: Option<Instant>,
    last_bright_sent: Option<Instant>,
}

pub fn draw_controls_tab(
    ui: &mut Ui,
    st: &mut SharedState,
    state_handle: &AppStateHandle,
    ui_state: &mut ControlsUiState,
    pal: &ThemePalette,
) {
    ui.add_space(4.0);

    // 1. Volume slider row
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let vol_icon = if st.controls.muted {
            Icon::VolumeMuted
        } else {
            Icon::Volume
        };
        let vol_col = if st.controls.muted {
            pal.danger
        } else {
            pal.text_primary
        };
        let mute_tip = if st.controls.muted { "Unmute" } else { "Mute" };
        if icon_glyph_button(ui, vol_icon, 22.0, vol_col, pal, mute_tip).clicked() {
            system_controls::toggle_mute(st, state_handle);
        }

        let mut vol = ui_state.vol_drag.unwrap_or(st.controls.volume);
        let vol_tip = if st.controls.muted {
            format!("Volume: {}% (Muted)", vol)
        } else {
            format!("Volume: {}%", vol)
        };
        let fill_col = if st.controls.muted {
            pal.text_secondary
        } else {
            pal.accent
        };
        let resp = slim_slider(ui, &mut vol, fill_col, pal, &vol_tip);
        ui_state.vol_drag = resp.dragged().then_some(vol);
        if resp.changed() {
            st.controls.volume = vol;
            if ui_state
                .last_vol_sent
                .is_none_or(|t| t.elapsed() >= SLIDER_THROTTLE)
            {
                system_controls::set_volume(st, vol);
                ui_state.last_vol_sent = Some(Instant::now());
            }
        }
        if resp.drag_stopped() || resp.clicked() {
            system_controls::set_volume(st, vol);
            ui_state.last_vol_sent = Some(Instant::now());
        }
    });

    // 2. Brightness slider row (hidden when brightness is None)
    if let Some(current) = st.controls.brightness {
        let mut bright = ui_state.bright_drag.unwrap_or(current);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let (icon_rect, icon_resp) =
                ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
            paint_icon(
                ui.painter(),
                Icon::Sun,
                icon_rect.center(),
                13.5,
                pal.text_primary,
            );
            icon_resp.on_hover_text("Brightness");

            let tip = format!("Brightness: {}%", bright);
            let resp = slim_slider(
                ui,
                &mut bright,
                pal.accent,
                pal,
                &tip,
            );
            ui_state.bright_drag = resp.dragged().then_some(bright);
            if resp.changed() {
                st.controls.brightness = Some(bright);
                if ui_state
                    .last_bright_sent
                    .is_none_or(|t| t.elapsed() >= SLIDER_THROTTLE)
                {
                    system_controls::set_brightness(st, bright);
                    ui_state.last_bright_sent = Some(Instant::now());
                }
            }
            if resp.drag_stopped() || resp.clicked() {
                system_controls::set_brightness(st, bright);
                ui_state.last_bright_sent = Some(Instant::now());
            }
        });
    }

    ui.add_space(10.0);

    // 3. Icon-only quick toggle tiles + audio output popup button
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);

        // Wi-Fi
        let wifi_on = st.controls.wifi_enabled;
        let wifi_icon = if wifi_on { Icon::Wifi } else { Icon::WifiOff };
        let wifi_tip = if wifi_on {
            match &st.controls.wifi_ssid {
                Some(ssid) => format!("Wi-Fi: {ssid}"),
                None => "Wi-Fi: On".to_string(),
            }
        } else {
            "Wi-Fi: Off".to_string()
        };
        if icon_tile(ui, wifi_icon, wifi_on, pal, &wifi_tip).clicked() {
            system_controls::toggle_wifi(st, state_handle);
        }

        // Bluetooth
        let bt_on = st.controls.bluetooth_powered;
        let bt_tip = if bt_on {
            let count = st.controls.bluetooth_devices.len();
            if count > 0 {
                format!("Bluetooth: {count} connected")
            } else {
                "Bluetooth: On".to_string()
            }
        } else {
            "Bluetooth: Off".to_string()
        };
        if icon_tile(ui, Icon::Bluetooth, bt_on, pal, &bt_tip).clicked() {
            system_controls::toggle_bluetooth(st, state_handle);
        }

        // Do Not Disturb
        let dnd_on = st.config.dnd_enabled;
        let dnd_tip = if dnd_on {
            "Do Not Disturb: On"
        } else {
            "Do Not Disturb: Off"
        };
        if icon_tile(ui, Icon::Bell, dnd_on, pal, dnd_tip).clicked() {
            st.config.dnd_enabled = !dnd_on;
            st.config.save();
        }

        // Mic mute
        let mic_muted = st.mic_call.mic_muted;
        let mic_icon = if mic_muted { Icon::MicOff } else { Icon::Mic };
        let mic_tip = if mic_muted {
            "Microphone: Muted"
        } else {
            "Microphone: Active"
        };
        if icon_tile(ui, mic_icon, mic_muted, pal, mic_tip).clicked() {
            system_controls::toggle_mic_mute(state_handle);
        }

        // Keep awake
        let awake_on = st.controls.keep_awake;
        let awake_tip = if awake_on {
            "Keep awake: On"
        } else {
            "Keep awake: Off"
        };
        if icon_tile(ui, Icon::Coffee, awake_on, pal, awake_tip).clicked() {
            system_controls::toggle_keep_awake(st);
        }

        // Screen off
        if icon_tile(ui, Icon::MonitorOff, false, pal, "Turn screen off").clicked() {
            system_controls::turn_screen_off();
        }

        // Dark mode (hidden when unavailable)
        if let Some(dark_on) = st.controls.dark_mode {
            let dark_tip = if dark_on {
                "Dark mode: On"
            } else {
                "Dark mode: Off"
            };
            if icon_tile(ui, Icon::Moon, dark_on, pal, dark_tip).clicked() {
                system_controls::toggle_dark_mode(st, state_handle);
            }
        }

        // Audio output selector (hidden when <= 1 output)
        if st.controls.audio_outputs.len() > 1 {
            let popup_id = ui.make_persistent_id("controls_audio_output_popup");
            let is_open = ui.memory(|m| m.is_popup_open(popup_id));
            let resp = icon_tile(ui, Icon::Volume, is_open, pal, "Audio output");
            if resp.clicked() {
                ui.memory_mut(|m| m.toggle_popup(popup_id));
            }
            egui::popup_below_widget(
                ui,
                popup_id,
                &resp,
                egui::PopupCloseBehavior::CloseOnClick,
                |ui| {
                    ui.set_min_width(190.0);
                    ui.set_max_width(280.0);
                    for out in &st.controls.audio_outputs {
                        let label = if out.is_default {
                            format!("✓  {}", out.description)
                        } else {
                            format!("    {}", out.description)
                        };
                        if ui.selectable_label(out.is_default, label).clicked() {
                            system_controls::set_default_output(state_handle, out.id.clone());
                        }
                    }
                },
            );
        }
    });

    // 4. Connected Bluetooth devices (hidden when none)
    if !st.controls.bluetooth_devices.is_empty() {
        ui.add_space(8.0);
        egui::ScrollArea::vertical()
            .max_height(52.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                for dev in &st.controls.bluetooth_devices {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let dev_icon = if dev.icon.as_deref().is_some_and(|i| {
                            let lower = i.to_ascii_lowercase();
                            lower.contains("headphone")
                                || lower.contains("headset")
                                || lower.contains("audio")
                        }) {
                            Icon::Headphones
                        } else {
                            Icon::Bluetooth
                        };
                        let (ir, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                        paint_icon(ui.painter(), dev_icon, ir.center(), 12.0, pal.accent);

                        let name_w = (ui.available_width() - 54.0).max(60.0);
                        ui.allocate_ui(Vec2::new(name_w, 16.0), |ui| {
                            ui.add(
                                egui::Label::new(rich_medium(&dev.name, 11.5, pal.text_primary))
                                    .truncate(),
                            );
                        });

                        if let Some(pct) = dev.battery_pct {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    let col = if pct <= 20 {
                                        pal.danger
                                    } else {
                                        pal.text_secondary
                                    };
                                    ui.label(
                                        RichText::new(format!("{pct}%"))
                                            .size(11.0)
                                            .monospace()
                                            .color(col),
                                    );
                                    let (br, _) =
                                        ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                                    paint_icon(
                                        ui.painter(),
                                        Icon::Battery(pct),
                                        br.center(),
                                        12.0,
                                        col,
                                    );
                                },
                            );
                        }
                    });
                }
            });
    }
}

fn slim_slider(
    ui: &mut Ui,
    value: &mut u8,
    fill_col: Color32,
    pal: &ThemePalette,
    tooltip: &str,
) -> Response {
    let w = ui.available_width().max(60.0);
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(w, 18.0), Sense::click_and_drag());
    let track = Rect::from_center_size(rect.center(), Vec2::new(w, 5.0));

    if (resp.dragged() || resp.clicked()) && track.width() > 0.0 {
        if let Some(pos) = resp.interact_pointer_pos() {
            let frac = ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0);
            let next = (frac * 100.0).round() as u8;
            if next != *value {
                *value = next;
                resp.mark_changed();
            }
        }
    }

    let frac = (*value as f32 / 100.0).clamp(0.0, 1.0);
    let p = ui.painter();
    p.rect_filled(track, 2.5, pal.toggle_off);
    if frac > 0.005 {
        let fill_w = (track.width() * frac).max(5.0);
        let fill_rect = Rect::from_min_size(track.min, Vec2::new(fill_w, track.height()));
        p.rect_filled(fill_rect, 2.5, fill_col);
    }

    let thumb_x = track.left() + track.width() * frac;
    let thumb_c = Pos2::new(thumb_x, track.center().y);
    let thumb_r = if resp.hovered() || resp.dragged() {
        6.2
    } else {
        5.2
    };
    p.circle_filled(
        Pos2::new(thumb_c.x, thumb_c.y + 0.8),
        thumb_r,
        Color32::from_rgba_unmultiplied(0, 0, 0, 48),
    );
    p.circle_filled(thumb_c, thumb_r, Color32::WHITE);

    resp.on_hover_text(tooltip)
}

fn icon_glyph_button(
    ui: &mut Ui,
    icon: Icon,
    size: f32,
    color: Color32,
    pal: &ThemePalette,
    tooltip: &str,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), pal.surface_hover);
    }
    paint_icon(ui.painter(), icon, rect.center(), size * 0.62, color);
    resp.on_hover_text(tooltip)
}

fn icon_tile(
    ui: &mut Ui,
    icon: Icon,
    active: bool,
    pal: &ThemePalette,
    tooltip: &str,
) -> Response {
    let size = 34.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let bg = if active {
        if resp.hovered() {
            pal.accent.linear_multiply(0.92)
        } else {
            pal.accent
        }
    } else if resp.hovered() {
        pal.surface_hover
    } else {
        pal.surface
    };
    let fg = if active {
        Color32::WHITE
    } else {
        pal.text_secondary
    };

    ui.painter().rect_filled(rect, CornerRadius::same(9), bg);
    if !active && pal.card_border != Color32::TRANSPARENT {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(9),
            Stroke::new(1.0_f32, pal.card_border),
            StrokeKind::Inside,
        );
    }
    paint_icon(ui.painter(), icon, rect.center(), 15.0, fg);
    resp.on_hover_text(tooltip)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{mpsc, Arc, Mutex};

    /// The HUD draws with the state lock held, so any control that locks it again hangs the
    /// app. Presses everything in the tab under that lock and fails if it never returns.
    #[test]
    fn using_every_control_while_state_is_locked_does_not_deadlock() {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let state: AppStateHandle =
                Arc::new(Mutex::new(SharedState::new(crate::config::AppConfig::default())));
            let ctx = egui::Context::default();
            crate::install_modern_fonts(&ctx);
            let mut ui_state = ControlsUiState::default();
            let mut st = state.lock().unwrap();
            st.controls.volume = 50;
            st.controls.brightness = Some(50);
            st.controls.dark_mode = Some(false);
            let pal = ThemePalette::from_config(
                st.config.theme,
                st.config.pastel_palette,
                &st.config.custom_theme,
            );
            let mut frame = |st: &mut SharedState, events: Vec<egui::Event>| {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(420.0, 200.0))),
                    events,
                    ..Default::default()
                };
                let _ = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                        draw_controls_tab(ui, st, &state, &mut ui_state, &pal);
                    });
                });
            };
            frame(&mut st, vec![]);
            let dnd_before = st.config.dnd_enabled;
            // Mute, both sliders, then each 34 px tile except Do Not Disturb (it saves config).
            let mut points = vec![Pos2::new(11.0, 15.0), Pos2::new(300.0, 15.0), Pos2::new(300.0, 44.0)];
            points.extend([0, 1, 3, 4, 5, 6].map(|i| Pos2::new(17.0 + 42.0 * i as f32, 88.0)));
            for pos in points {
                for pressed in [true, false] {
                    frame(&mut st, vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ]);
                }
            }
            let c = &st.controls;
            tx.send((
                c.muted,
                c.volume != 50,
                c.brightness != Some(50),
                c.wifi_enabled,
                c.bluetooth_powered,
                c.keep_awake,
                c.dark_mode == Some(true),
                st.config.dnd_enabled == dnd_before,
            ))
            .unwrap();
        });
        let hit = rx
            .recv_timeout(Duration::from_secs(10))
            .expect("the Controls tab deadlocked or panicked");
        assert_eq!(hit, (true, true, true, true, true, true, true, true));
    }
}
