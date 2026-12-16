use super::layout::*;
use crate::config::{PastelPalette, ThemeKind};
use crate::hud::widgets;
use crate::state::SharedState;
use crate::theme::{font_medium, ThemePalette};
use egui::{
    Align2, Color32, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2,
};
use std::time::Instant;

pub(super) fn draw(
    ui: &mut Ui,
    st: &mut SharedState,
    slider_dirty: &mut bool,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
) {
    page_header(ui, pal, "Appearance");

    group(ui, pal, highlight, Some("Theme"), |g, ui| {
        g.custom(ui, |ui| {
            record_id("theme");
            let grid_rect = ui.available_rect_before_wrap();
            if let Some(theme) = theme_grid(ui, st, pal, &ThemeKind::ALL, 4) {
                st.config.theme = theme;
                st.style_dirty = true;
                st.config.save();
            }
            let used = Rect::from_min_size(grid_rect.min, Vec2::new(ui.available_width(), 150.0));
            check_highlight(ui, pal, used, highlight, "theme");
        });

        if st.config.theme == ThemeKind::Pastel {
            let current = st.config.pastel_palette;
            let mut picked = None;
            g.row(ui, "pastel_palette", "Pastel palette", None, |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                for (option, rgb) in [
                    (PastelPalette::Lavender, (196_u8, 181_u8, 253_u8)),
                    (PastelPalette::Peach, (253_u8, 186_u8, 154_u8)),
                    (PastelPalette::Mint, (134_u8, 239_u8, 192_u8)),
                    (PastelPalette::Sky, (147_u8, 197_u8, 253_u8)),
                ] {
                    let active = current == option;
                    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                    ui.painter().circle_filled(
                        rect.center(),
                        8.5,
                        Color32::from_rgb(rgb.0, rgb.1, rgb.2),
                    );
                    if active {
                        ui.painter().circle_stroke(
                            rect.center(),
                            10.5,
                            Stroke::new(1.8_f32, pal.text_primary),
                        );
                    }
                    if resp.on_hover_text(crate::i18n::ui(option.label())).clicked() {
                        picked = Some(option);
                    }
                }
            });
            if let Some(option) = picked {
                st.config.pastel_palette = option;
                st.style_dirty = true;
                st.config.save();
            }
        }

        if st.config.theme == ThemeKind::LiquidGlass {
            let (changed_f, commit_f) = g.slider(
                ui,
                "glass_frost",
                "Glass frost",
                Some("Blur intensity behind the glass surface"),
                &mut st.config.glass_frost_pct,
                defaults().glass_frost_pct,
                0.0,
                100.0,
                "%",
                slider_dirty,
            );
            if changed_f {
                st.style_dirty = true;
            }
            if commit_f {
                st.config.save();
            }
            let (changed_o, commit_o) = g.slider(
                ui,
                "glass_opacity",
                "Glass tint opacity",
                Some("Dark scrim density for text readability"),
                &mut st.config.glass_opacity_pct,
                defaults().glass_opacity_pct,
                0.0,
                100.0,
                "%",
                slider_dirty,
            );
            if changed_o {
                st.style_dirty = true;
            }
            if commit_o {
                st.config.save();
            }
        }

        if st.config.theme == ThemeKind::Custom {
            g.custom(ui, |ui| {
                record_id("custom_colors");
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 58.0), Sense::hover());
                check_highlight(ui, pal, rect, highlight, "custom_colors");

                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(rect)
                        .id_salt("custom_colors_block"),
                    |ui| {
                        ui.label(
                            RichText::new(crate::i18n::ui("Custom colors"))
                                .size(12.0)
                                .color(pal.text_secondary),
                        );
                        ui.add_space(6.0);
                        let mut changed = false;
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(12.0, 4.0);
                            changed |=
                                custom_swatch(ui, pal, "Background", &mut st.config.custom_theme.bg);
                            changed |= custom_swatch(
                                ui,
                                pal,
                                "Surface",
                                &mut st.config.custom_theme.surface,
                            );
                            changed |= custom_swatch(
                                ui,
                                pal,
                                "Accent",
                                &mut st.config.custom_theme.accent,
                            );
                            changed |= custom_swatch(
                                ui,
                                pal,
                                "Primary Text",
                                &mut st.config.custom_theme.text_primary,
                            );
                            changed |= custom_swatch(
                                ui,
                                pal,
                                "Secondary Text",
                                &mut st.config.custom_theme.text_secondary,
                            );
                        });
                        if changed {
                            st.style_dirty = true;
                            *slider_dirty = true;
                        }
                    },
                );
            });
            if g.toggle(
                ui,
                "custom_light",
                &mut st.config.custom_theme.is_light,
                "Light background mode",
                Some("Adjust border contrast for light backgrounds"),
            ) {
                st.style_dirty = true;
                st.config.save();
            }
        }
    });

    group(ui, pal, highlight, Some("Settings window"), |g, ui| {
        g.row(ui, "settings_light", "Color mode", None, |ui| {
            let tpal = pal.theme_palette();
            if widgets::segmented_control(
                ui,
                "settings_dark_light_mode",
                &mut st.config.settings_light_mode,
                &[(false, "Dark"), (true, "Light")],
                &tpal,
            ) {
                st.config.save();
            }
        });
    });

    group(ui, pal, highlight, Some("Motion"), |g, ui| {
        if g.toggle(
            ui,
            "reduce_motion",
            &mut st.config.reduce_motion,
            "Reduce motion",
            Some("Skip HUD expand, tab, and status transitions"),
        ) {
            st.config.save();
        }
    });
}

pub(super) fn theme_grid(
    ui: &mut Ui,
    st: &SharedState,
    pal: &SettingsPalette,
    themes: &[ThemeKind],
    columns: usize,
) -> Option<ThemeKind> {
    const GAP: f32 = 10.0;
    let width = (ui.available_width() - GAP * (columns - 1) as f32) / columns as f32;
    let mut clicked = None;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        for chunk in themes.chunks(columns) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                for &theme in chunk {
                    if draw_theme_card(ui, width, theme, st.config.theme == theme, st, pal) {
                        clicked = Some(theme);
                    }
                }
            });
        }
    });
    clicked
}

fn draw_theme_card(
    ui: &mut Ui,
    width: f32,
    theme: ThemeKind,
    active: bool,
    st: &SharedState,
    pal: &SettingsPalette,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 70.0), Sense::click());
    let painter = ui.painter();

    painter.rect_filled(rect, CornerRadius::same(8), pal.canvas_bg);
    let desktop = Rect::from_min_max(rect.min, Pos2::new(rect.max.x, rect.min.y + 44.0));
    painter.rect_filled(
        desktop,
        CornerRadius {
            nw: 8,
            ne: 8,
            sw: 0,
            se: 0,
        },
        if pal.is_light {
            Color32::from_rgb(232, 232, 236)
        } else {
            Color32::from_rgb(42, 42, 46)
        },
    );

    let tpal = ThemePalette::from_config(theme, st.config.pastel_palette, &st.config.custom_theme);
    let notch = Rect::from_center_size(
        Pos2::new(rect.center().x, rect.min.y + 22.0),
        Vec2::new(58.0, 16.0),
    );
    let notch_radius = CornerRadius::same(6);
    let notch_fill = if theme == ThemeKind::LiquidGlass {
        Color32::from_rgba_unmultiplied(28, 28, 32, 200)
    } else {
        tpal.bg
    };
    painter.rect_filled(notch, notch_radius, notch_fill);
    if theme == ThemeKind::LiquidGlass {
        painter.rect_stroke(
            notch,
            notch_radius,
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 90)),
            StrokeKind::Inside,
        );
    }

    painter.circle_filled(
        Pos2::new(notch.min.x + 9.0, notch.center().y),
        4.5,
        tpal.accent,
    );
    let bar_y = notch.center().y - 2.0;
    painter.rect_filled(
        Rect::from_min_size(Pos2::new(notch.min.x + 20.0, bar_y), Vec2::new(14.0, 4.0)),
        CornerRadius::same(2),
        tpal.surface,
    );
    painter.rect_filled(
        Rect::from_min_size(Pos2::new(notch.min.x + 38.0, bar_y), Vec2::new(14.0, 4.0)),
        CornerRadius::same(2),
        tpal.text_primary,
    );

    painter.text(
        Pos2::new(rect.center().x, rect.min.y + 57.0),
        Align2::CENTER_CENTER,
        crate::i18n::ui(theme.label()),
        font_medium(11.5),
        pal.text_primary,
    );

    let stroke = if active {
        Stroke::new(2.0_f32, pal.accent)
    } else if resp.hovered() {
        Stroke::new(1.0_f32, pal.text_muted)
    } else {
        Stroke::new(1.0_f32, pal.hairline)
    };
    let stroke_rect = if active {
        rect.shrink(1.0)
    } else {
        rect.shrink(0.5)
    };
    painter.rect_stroke(
        stroke_rect,
        CornerRadius::same(8),
        stroke,
        StrokeKind::Inside,
    );
    resp.clicked()
}

fn custom_swatch(ui: &mut Ui, pal: &SettingsPalette, label: &str, color: &mut [u8; 3]) -> bool {
    let mut changed = false;
    ui.vertical(|ui| {
        changed = ui.color_edit_button_srgb(color).changed();
        ui.label(RichText::new(crate::i18n::ui(label)).size(10.0).color(pal.text_muted));
    });
    changed
}
