use crate::hud::icons::{paint_icon, Icon};
use crate::hud::{shelf_tab, widgets};
use crate::platform::{self, MonitorGeometry};
use crate::services::recorder::{self, Phase};
use crate::state::{AppStateHandle, SharedState};
use crate::theme::{font_mono, rich_medium, rich_semibold, ThemePalette};
use egui::{RichText, ScrollArea, Sense, Ui, Vec2};
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub const PANEL_HEIGHT: f32 = 208.0;

pub fn draw_recording_tab(
    ui: &mut Ui,
    st: &mut SharedState,
    state_handle: &AppStateHandle,
    monitor: MonitorGeometry,
    pal: &ThemePalette,
) {
    if !cfg!(test) {
        let refresh_id = egui::Id::new("recording_tab_last_refresh");
        let now_secs = ui.input(|i| i.time);
        let last: Option<f64> = ui.data(|d| d.get_temp(refresh_id));
        if last.is_none_or(|t| now_secs - t >= 3.0) {
            ui.data_mut(|d| d.insert_temp(refresh_id, now_secs));
            recorder::refresh(state_handle);
        }
    }

    let phase = st.recording.phase;
    let active = st.recording.active();

    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), 22.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;

            let can_click = matches!(phase, Phase::Idle | Phase::Recording);
            let (btn_icon, btn_tip) = match phase {
                Phase::Recording => (Icon::Stop, "Stop and save"),
                Phase::Idle | Phase::Starting | Phase::Saving => (Icon::Record, "Record screen"),
            };

            let clicked = ui
                .add_enabled_ui(can_click, |ui| {
                    widgets::icon_btn(ui, btn_icon, 20.0, pal.surface_hover, pal.danger, btn_tip)
                        .clicked()
                })
                .inner;

            if clicked && !cfg!(test) {
                match phase {
                    Phase::Idle => recorder::start(
                        state_handle,
                        recorder::Options {
                            area: monitor,
                            system_sound: st.config.record_system_sound,
                            microphone: st.config.record_microphone,
                        },
                    ),
                    Phase::Recording => recorder::stop(state_handle),
                    Phase::Starting | Phase::Saving => {}
                }
            }

            if active {
                let secs = st.recording.elapsed(Instant::now()).as_secs();
                ui.label(
                    RichText::new(format!("{:02}:{:02}", secs / 60, secs % 60))
                        .font(font_mono(11.5))
                        .color(pal.text_primary),
                );
                ui.ctx().request_repaint_after(Duration::from_millis(250));
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;

                if widgets::icon_btn(
                    ui,
                    Icon::Folder,
                    20.0,
                    pal.surface_hover,
                    pal.text_secondary,
                    "Open recordings folder",
                )
                .clicked()
                {
                    platform::open_path_or_url(&recorder::folder(&st.config.recording_folder).display().to_string());
                }

                #[cfg(target_os = "linux")]
                ui.add_enabled_ui(!active, |ui| {
                    let mic_on = st.config.record_microphone;
                    let (mic_icon, mic_bg, mic_fg, mic_tip) = if mic_on {
                        (Icon::Mic, pal.accent_soft, pal.accent, "Microphone: on")
                    } else {
                        (Icon::MicOff, pal.surface_hover, pal.text_secondary, "Microphone: off")
                    };
                    if widgets::icon_btn(ui, mic_icon, 20.0, mic_bg, mic_fg, mic_tip).clicked() {
                        st.config.record_microphone = !mic_on;
                        st.config.save();
                    }

                    let sys_on = st.config.record_system_sound;
                    let (sys_icon, sys_bg, sys_fg, sys_tip) = if sys_on {
                        (Icon::Volume, pal.accent_soft, pal.accent, "System sound: on")
                    } else {
                        (
                            Icon::VolumeMuted,
                            pal.surface_hover,
                            pal.text_secondary,
                            "System sound: off",
                        )
                    };
                    if widgets::icon_btn(ui, sys_icon, 20.0, sys_bg, sys_fg, sys_tip).clicked() {
                        st.config.record_system_sound = !sys_on;
                        st.config.save();
                    }
                });
            });
        },
    );

    if let Some(err) = &st.recording.error {
        ui.add_space(3.0);
        ui.add(egui::Label::new(rich_medium(err, 10.5, pal.danger)).truncate());
    }

    ui.add_space(5.0);

    if st.recording.ffmpeg_found == Some(false) {
        ui.add_space(36.0);
        ui.vertical_centered(|ui| {
            ui.label(rich_semibold(
                "Install ffmpeg to record",
                12.0,
                pal.text_secondary,
            ));
        });
        return;
    }

    if st.recording.files.is_empty() {
        ui.add_space(36.0);
        ui.vertical_centered(|ui| {
            ui.label(rich_medium("No recordings yet", 12.0, pal.text_secondary));
        });
        return;
    }

    let mut add_to_shelf: Option<PathBuf> = None;

    ScrollArea::vertical()
        .max_height(132.0)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for file in &st.recording.files {
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), 24.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                        paint_icon(
                            ui.painter(),
                            Icon::Film,
                            icon_rect.center(),
                            12.5,
                            pal.text_secondary,
                        );

                        let name_w = (ui.available_width() - 96.0).max(40.0);
                        ui.allocate_ui(Vec2::new(name_w, 20.0), |ui| {
                            ui.add(
                                egui::Label::new(rich_medium(&file.name, 11.0, pal.text_primary))
                                    .truncate(),
                            );
                        });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;

                            if widgets::icon_btn(
                                ui,
                                Icon::Folder,
                                18.0,
                                pal.surface_hover,
                                pal.text_secondary,
                                "Add to shelf",
                            )
                            .clicked()
                            {
                                add_to_shelf = Some(file.path.clone());
                            }

                            if widgets::icon_btn(
                                ui,
                                Icon::External,
                                18.0,
                                pal.surface_hover,
                                pal.text_secondary,
                                "Open recording",
                            )
                            .clicked()
                            {
                                platform::open_path_or_url(&file.path.display().to_string());
                            }

                            ui.label(rich_medium(
                                widgets::fmt_size(file.size_bytes),
                                10.0,
                                pal.text_secondary,
                            ));
                        });
                    },
                );
            }
        });

    if let Some(path) = add_to_shelf {
        shelf_tab::add_paths_to_shelf(st, vec![path]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;
    use crate::services::recorder::RecordedFile;
    use egui::{Pos2, Rect, Shape};
    use std::sync::{Arc, Mutex};
    use std::time::SystemTime;

    fn run_tab(st_init: impl FnOnce(&mut SharedState)) -> Vec<egui::epaint::ClippedShape> {
        let ctx = egui::Context::default();
        crate::install_modern_fonts(&ctx);
        let config = AppConfig::default();
        let pal =
            ThemePalette::from_config(config.theme, config.pastel_palette, &config.custom_theme);
        let state = Arc::new(Mutex::new(SharedState::new(config)));
        {
            let mut st = state.lock().unwrap();
            st_init(&mut st);
        }
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(404.0, 180.0))),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut st = state.lock().unwrap();
                draw_recording_tab(ui, &mut st, &state, MonitorGeometry::default(), &pal);
            });
        });
        out.shapes
    }

    fn has_label(shapes: &[egui::epaint::ClippedShape], text: &str) -> bool {
        shapes.iter().any(|s| match &s.shape {
            Shape::Text(t) => t.galley.text() == text,
            _ => false,
        })
    }

    #[test]
    fn draws_idle_empty_and_with_two_files() {
        let empty_shapes = run_tab(|_| {});
        assert!(has_label(&empty_shapes, "No recordings yet"));

        let file_shapes = run_tab(|st| {
            st.recording.files = vec![
                RecordedFile {
                    path: PathBuf::from("/tmp/Skar_2026-12-15_14-00-00.mp4"),
                    name: "Skar_2026-12-15_14-00-00.mp4".into(),
                    size_bytes: 2 * 1024 * 1024,
                    modified: SystemTime::UNIX_EPOCH,
                },
                RecordedFile {
                    path: PathBuf::from("/tmp/Skar_2026-12-15_13-00-00.mp4"),
                    name: "Skar_2026-12-15_13-00-00.mp4".into(),
                    size_bytes: 512 * 1024,
                    modified: SystemTime::UNIX_EPOCH,
                },
            ];
        });
        assert!(has_label(&file_shapes, "Skar_2026-12-15_14-00-00.mp4"));
        assert!(has_label(&file_shapes, "Skar_2026-12-15_13-00-00.mp4"));
    }
}
