use super::layout::*;
use crate::hud::{access, widgets};
use crate::state::SharedState;
use crate::theme::ThemePalette;
use egui::{Color32, Sense, Ui, Vec2};
use std::time::Instant;

pub(super) fn draw(
    ui: &mut Ui,
    st: &mut SharedState,
    slider_dirty: &mut bool,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
) {
    page_header(ui, pal, "Opening & hiding");

    group(ui, pal, highlight, Some("Open"), |g, ui| {
        let mut on_hover = st.config.hover_expand && !st.config.open_on_click_only;
        g.row(ui, "hover_expand", "Open on", None, |ui| {
            if widgets::segmented_control(
                ui,
                "seg_open_on",
                &mut on_hover,
                &[(true, "Hover"), (false, "Click")],
                &pal.theme_palette(),
            ) {
                st.config.hover_expand = on_hover;
                st.config.open_on_click_only = !on_hover;
                st.config.save();
            }
        });
        if on_hover {
            let mut delay_ms = st.config.hover_delay_ms as f32;
            let (changed_d, commit_d) = g.slider(
                ui,
                "hover_delay_ms",
                "Hover delay",
                None,
                &mut delay_ms,
                defaults().hover_delay_ms as f32,
                0.0,
                1000.0,
                " ms",
                slider_dirty,
            );
            if changed_d {
                st.config.hover_delay_ms = delay_ms.round().clamp(0.0, 1000.0) as u32;
            }
            if commit_d {
                st.config.save();
            }
        }
        if g.toggle(
            ui,
            "pin_open",
            &mut st.config.pin_open,
            "Pin expanded",
            None,
        ) {
            st.config.save();
        }
    });

    group(ui, pal, highlight, Some("Hide"), |g, ui| {
        if g.toggle(
            ui,
            "fullscreen_overlay",
            &mut st.config.fullscreen_overlay_mode,
            "Always on top",
            Some("Float above fullscreen windows"),
        ) {
            st.style_dirty = true;
            st.config.save();
        }
        ui.add_enabled_ui(st.config.fullscreen_overlay_mode, |ui| {
            let key = &mut st.config.hide_function_key;
            let old = *key;
            g.row(
                ui,
                "hide_function_key",
                "Hold to hide",
                Some("Release to bring Skar back"),
                |ui| {
                    let label = |n| {
                        if (1..=12).contains(&n) {
                            format!("F{n}")
                        } else {
                            "Off".to_owned()
                        }
                    };
                    egui::ComboBox::from_id_salt("hide_key")
                        .selected_text(label(*key))
                        .width(76.0)
                        .show_ui(ui, |ui| {
                            for n in 0..=12 {
                                ui.selectable_value(key, n, label(n));
                            }
                        });
                },
            );
            if old != *key {
                st.config.save();
            }
        });
        if g.toggle(
            ui,
            "double_click_hides",
            &mut st.config.double_click_hides,
            "Double-click to hide",
            Some("Double-click an empty area of the collapsed bar"),
        ) {
            st.config.save();
        }
    });

    group(ui, pal, highlight, Some("Maximized browsers"), |g, ui| {
        ui.add_enabled_ui(st.config.fullscreen_overlay_mode, |ui| {
            if g.toggle(
                ui,
                "browser_auto_hide",
                &mut st.config.browser_auto_hide,
                "Hide over maximized browsers",
                Some("Hover directly over the slim bar to open"),
            ) {
                st.config.save();
            }
            if st.config.browser_auto_hide {
                let cfg = &mut st.config;
                let mut changed = false;
                let (_, save) = g.slider(
                    ui,
                    "browser_bar_length",
                    "Bar length",
                    None,
                    &mut cfg.browser_bar_length,
                    defaults().browser_bar_length,
                    *access::LENGTH.start(),
                    *access::LENGTH.end(),
                    " px",
                    slider_dirty,
                );
                let accent = ThemePalette::from_config(
                    cfg.theme,
                    cfg.pastel_palette,
                    &cfg.custom_theme,
                )
                .accent;
                let mut rgb = cfg
                    .browser_bar_color
                    .unwrap_or([accent.r(), accent.g(), accent.b()]);
                g.row(ui, "browser_bar_color", "Bar color", None, |ui| {
                    if ui.color_edit_button_srgb(&mut rgb).changed() {
                        cfg.browser_bar_color = Some(rgb);
                        changed = true;
                    }
                    if ui
                        .selectable_label(cfg.browser_bar_color.is_none(), "Theme accent")
                        .clicked()
                    {
                        cfg.browser_bar_color = None;
                        changed = true;
                    }
                });
                g.row(ui, "browser_hover_seconds", "Reveal delay", None, |ui| {
                    changed |= slider(
                        ui,
                        pal,
                        egui::Slider::new(&mut cfg.browser_hover_seconds, access::DELAY)
                            .step_by(0.05)
                            .fixed_decimals(2)
                            .suffix(" s"),
                    )
                    .changed();
                    changed |= reset_button(
                        ui,
                        pal,
                        &mut cfg.browser_hover_seconds,
                        defaults().browser_hover_seconds,
                    );
                });
                g.note(ui, |ui| {
                    let (preview, _) =
                        ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::hover());
                    let color = cfg
                        .browser_bar_color
                        .map(|[r, g, b]| Color32::from_rgb(r, g, b))
                        .unwrap_or(accent);
                    access::paint_bar(
                        ui.painter(),
                        preview.center(),
                        cfg.browser_bar_length.min(preview.width()),
                        color,
                    );
                });
                // The color picker changes every frame, so it's saved once the pointer is up.
                *slider_dirty |= changed;
                if save {
                    st.config.save();
                }
            }
        });
    });
}
