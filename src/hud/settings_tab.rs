use crate::config::{HudShape, PastelPalette, ThemeKind};
use crate::hud::icons::Icon;
use crate::hud::widgets;
use crate::platform;
use crate::state::SharedState;
use crate::theme::ThemePalette;
use egui::{Color32, RichText, Ui, Vec2};

pub fn draw_settings_tab(ui: &mut Ui, st: &mut SharedState, pal: &ThemePalette) {
    ui.columns(2, |cols| {
        // Left: Visual Theme Swatches + Notch / Island Shape icons
        cols[0].vertical(|ui| {
            widgets::glass_card(ui, pal, 8.0, |ui| {
                ui.set_min_height(114.0);
                ui.label(
                    RichText::new("THEME")
                        .size(9.5)
                        .strong()
                        .color(pal.text_secondary),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                    for theme in ThemeKind::ALL {
                        let active = st.config.theme == theme;
                        let lbl = match theme {
                            ThemeKind::Black => "Black",
                            ThemeKind::LiquidGlass => "Glass",
                            ThemeKind::Midnight => "Midnight",
                            ThemeKind::Nord => "Nord",
                            ThemeKind::Sakura => "Sakura",
                            ThemeKind::Pastel => "Pastel",
                            ThemeKind::Custom => "Custom",
                        };
                        if widgets::pill_button(
                            ui,
                            lbl,
                            if active { pal.tab_active_bg } else { pal.surface_hover },
                            if active { pal.text_primary } else { pal.text_secondary },
                            pal,
                        )
                        .clicked()
                        {
                            st.config.theme = theme;
                            st.style_dirty = true;
                            st.config.save();
                        }
                    }
                });

                if st.config.theme == ThemeKind::Pastel {
                    ui.add_space(5.0);
                    ui.horizontal(|ui| {
                        for (p, swatch) in [
                            (PastelPalette::Lavender, Color32::from_rgb(196, 181, 253)),
                            (PastelPalette::Peach, Color32::from_rgb(253, 186, 154)),
                            (PastelPalette::Mint, Color32::from_rgb(134, 239, 192)),
                            (PastelPalette::Sky, Color32::from_rgb(147, 197, 253)),
                        ] {
                            let (r, resp) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::click());
                            ui.painter().circle_filled(r.center(), 6.5, swatch);
                            if st.config.pastel_palette == p {
                                ui.painter().circle_stroke(
                                    r.center(),
                                    7.5,
                                    egui::Stroke::new(1.5_f32, pal.text_primary),
                                );
                            }
                            if resp.on_hover_text(p.label()).clicked() {
                                st.config.pastel_palette = p;
                                st.config.save();
                            }
                        }
                    });
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("SHAPE")
                            .size(9.5)
                            .strong()
                            .color(pal.text_secondary),
                    );
                    ui.add_space(6.0);
                    for (shape, icon) in [
                        (HudShape::Notch, Icon::Notch),
                        (HudShape::FloatingIsland, Icon::Island),
                    ] {
                        let active = st.config.shape == shape;
                        if widgets::icon_btn(
                            ui,
                            icon,
                            24.0,
                            if active { pal.tab_active_bg } else { pal.surface_hover },
                            if active { pal.text_primary } else { pal.text_secondary },
                            shape.label(),
                        )
                        .clicked()
                        {
                            st.config.shape = shape;
                            st.style_dirty = true;
                            st.config.save();
                        }
                    }
                });
            });
        });

        // Right: Behavior toggles + OS integration
        cols[1].vertical(|ui| {
            widgets::glass_card(ui, pal, 8.0, |ui| {
                ui.set_min_height(114.0);
                if widgets::ios_toggle(ui, &mut st.config.hover_expand, "Hover expand", pal)
                    .changed()
                {
                    st.config.save();
                }
                ui.add_space(4.0);
                if widgets::ios_toggle(
                    ui,
                    &mut st.config.fullscreen_overlay_mode,
                    "Always on top",
                    pal,
                )
                .changed()
                {
                    st.style_dirty = true;
                    st.config.save();
                }
                ui.add_space(4.0);
                let mut autostart = st.config.autostart_enabled;
                if widgets::ios_toggle(ui, &mut autostart, "Launch on login", pal).changed() {
                    match platform::set_autostart(autostart) {
                        Ok(msg) => {
                            st.config.autostart_enabled = autostart;
                            st.config.save();
                            st.set_status(msg);
                        }
                        Err(e) => st.set_status(e),
                    }
                }

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let shortcut_lbl = if cfg!(target_os = "windows") {
                        "Add to Start"
                    } else {
                        "Add to Menu"
                    };
                    if widgets::pill_button(ui, shortcut_lbl, pal.accent_soft, pal.accent, pal)
                        .clicked()
                    {
                        match platform::install_app_menu_shortcut() {
                            Ok(msg) => st.set_status(msg),
                            Err(e) => st.set_status(e),
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::icon_btn(
                            ui,
                            Icon::Power,
                            24.0,
                            Color32::from_rgba_unmultiplied(
                                pal.danger.r(),
                                pal.danger.g(),
                                pal.danger.b(),
                                34,
                            ),
                            pal.danger,
                            "Quit Skar",
                        )
                        .clicked()
                        {
                            st.quit_requested = true;
                        }
                    });
                });
            });
        });
    });
}
