use super::*;

pub(super) fn draw(
    ui: &mut Ui,
    st: &mut SharedState,
    slider_dirty: &mut bool,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    monitors: &[platform::MonitorInfo],
) {
    page_header(
        ui,
        pal,
        "Appearance",
        "Personalize how Skar looks and feels.",
    );
    subsection_header(ui, pal, "Theme");

    if let Some(theme) = draw_theme_grid(ui, st, pal, highlight) {
        st.config.theme = theme;
        st.style_dirty = true;
        st.config.save();
    }

    if st.config.theme == ThemeKind::Pastel {
        let current = st.config.pastel_palette;
        let mut picked = None;
        setting_row(
            ui,
            pal,
            highlight,
            "pastel_palette",
            "Pastel palette",
            None,
            |ui| {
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
                    if resp.on_hover_text(option.label()).clicked() {
                        picked = Some(option);
                    }
                }
            },
        );
        if let Some(option) = picked {
            st.config.pastel_palette = option;
            st.style_dirty = true;
            st.config.save();
        }
    }

    if st.config.theme == ThemeKind::LiquidGlass {
        let (changed_f, commit_f) = slider_row(
            ui,
            pal,
            highlight,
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
        let (changed_o, commit_o) = slider_row(
            ui,
            pal,
            highlight,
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
        draw_custom_colors(ui, st, slider_dirty, pal, highlight);
        if toggle_row(
            ui,
            pal,
            highlight,
            "custom_light",
            &mut st.config.custom_theme.is_light,
            "Light background mode",
            Some("Adjust border contrast for light backgrounds"),
        ) {
            st.style_dirty = true;
            st.config.save();
        }
    }

    ui.add_space(6.0);
    subsection_header(ui, pal, "Shape");
    let mut shape_changed = false;
    setting_row(
        ui,
        pal,
        highlight,
        "shape",
        "Shape",
        Some("Notch or a floating island"),
        |ui| {
            let items = [
                (HudShape::Notch, "Notch"),
                (HudShape::FloatingIsland, "Floating Island"),
            ];
            shape_changed = widgets::segmented_control(
                ui,
                "seg_shape",
                &mut st.config.shape,
                &items,
                &pal.theme_palette(),
            );
        },
    );
    if shape_changed {
        st.style_dirty = true;
        st.config.save();
    }
    if st.config.shape == HudShape::FloatingIsland {
        let (changed, commit) = slider_row(
            ui,
            pal,
            highlight,
            "top_margin",
            "Top margin",
            None,
            &mut st.config.top_offset_px,
            defaults().top_offset_px,
            4.0,
            36.0,
            " px",
            slider_dirty,
        );
        if changed {
            st.style_dirty = true;
        }
        if commit {
            st.config.save();
        }
    }

    ui.add_space(6.0);
    subsection_header(ui, pal, "Display");
    draw_display_picker(ui, st, pal, highlight, monitors);

    ui.add_space(6.0);
    subsection_header(ui, pal, "Collapsed Bar");
    let (changed_w, commit_w) = slider_row(
        ui,
        pal,
        highlight,
        "idle_width",
        "Idle width",
        None,
        &mut st.config.compact_width_px,
            defaults().compact_width_px,
        150.0,
        360.0,
        " px",
        slider_dirty,
    );
    if changed_w {
        st.style_dirty = true;
    }
    if commit_w {
        st.config.save();
    }
    let (changed_h, commit_h) = slider_row(
        ui,
        pal,
        highlight,
        "idle_height",
        "Idle height",
        None,
        &mut st.config.compact_height_px,
            defaults().compact_height_px,
        22.0,
        44.0,
        " px",
        slider_dirty,
    );
    if changed_h {
        st.style_dirty = true;
    }
    if commit_h {
        st.config.save();
    }
    let slot_items = NotchSlot::ALL.map(|slot| (slot, slot.label()));
    let mut slots_changed = false;
    setting_row(
        ui,
        pal,
        highlight,
        "compact_left",
        "Left slot",
        None,
        |ui| {
            slots_changed |= widgets::segmented_control(
                ui,
                "seg_left_slot",
                &mut st.config.compact_left,
                &slot_items,
                &pal.theme_palette(),
            );
        },
    );
    setting_row(
        ui,
        pal,
        highlight,
        "compact_right",
        "Right slot",
        None,
        |ui| {
            slots_changed |= widgets::segmented_control(
                ui,
                "seg_right_slot",
                &mut st.config.compact_right,
                &slot_items,
                &pal.theme_palette(),
            );
        },
    );
    if slots_changed {
        st.config.save();
    }
    if toggle_row(
        ui,
        pal,
        highlight,
        "us_date_format",
        &mut st.config.us_date_format,
        "American date format",
        Some("Show Dec 7 instead of 7 Dec"),
    ) {
        st.config.save();
    }
}

fn draw_display_picker(
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    monitors: &[platform::MonitorInfo],
) {
    let mut changed = false;
    setting_row(
        ui,
        pal,
        highlight,
        "display_mode",
        "Display",
        Some("Choose which monitor hosts the HUD"),
        |ui| {
            let modes = [
                (DisplayMode::FollowCursor, "Follow cursor"),
                (DisplayMode::Primary, "Primary"),
            ];
            for (mode, label) in modes {
                let selected = st.config.display_mode == mode;
                let fill = if selected {
                    pal.accent
                } else {
                    pal.hover
                };
                let text_col = if selected {
                    Color32::WHITE
                } else {
                    pal.text_primary
                };
                let resp = ui.add(
                    egui::Button::new(RichText::new(label).size(11.5).color(text_col))
                        .fill(fill)
                        .stroke(Stroke::new(
                            1.0_f32,
                            if selected {
                                pal.accent
                            } else {
                                pal.outer_border
                            },
                        ))
                        .corner_radius(CornerRadius::same(6)),
                );
                if resp.clicked() && !selected {
                    st.config.display_mode = mode;
                    changed = true;
                }
            }
        },
    );

    if !monitors.is_empty() {
        let (canvas_rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 84.0), Sense::hover());
        ui.painter().rect_filled(
            canvas_rect,
            CornerRadius::same(8),
            pal.sidebar_bg,
        );
        ui.painter().rect_stroke(
            canvas_rect,
            CornerRadius::same(8),
            Stroke::new(1.0_f32, pal.hairline),
            StrokeKind::Inside,
        );

        let min_x = monitors.iter().map(|m| m.geometry.x).min().unwrap_or(0) as f32;
        let min_y = monitors.iter().map(|m| m.geometry.y).min().unwrap_or(0) as f32;
        let max_x = monitors
            .iter()
            .map(|m| m.geometry.x + m.geometry.width)
            .max()
            .unwrap_or(1920) as f32;
        let max_y = monitors
            .iter()
            .map(|m| m.geometry.y + m.geometry.height)
            .max()
            .unwrap_or(1080) as f32;

        let total_w = (max_x - min_x).max(1.0);
        let total_h = (max_y - min_y).max(1.0);
        let pad = 10.0;
        let avail_w = (canvas_rect.width() - pad * 2.0).max(20.0);
        let avail_h = (canvas_rect.height() - pad * 2.0).max(20.0);
        let scale = (avail_w / total_w).min(avail_h / total_h);
        let scaled_w = total_w * scale;
        let scaled_h = total_h * scale;
        let origin = Pos2::new(
            canvas_rect.center().x - scaled_w * 0.5,
            canvas_rect.center().y - scaled_h * 0.5,
        );

        for m in monitors {
            let g = m.geometry;
            let raw_rect = Rect::from_min_max(
                Pos2::new(
                    origin.x + (g.x as f32 - min_x) * scale,
                    origin.y + (g.y as f32 - min_y) * scale,
                ),
                Pos2::new(
                    origin.x + (g.x as f32 + g.width as f32 - min_x) * scale,
                    origin.y + (g.y as f32 + g.height as f32 - min_y) * scale,
                ),
            );
            let card_rect = raw_rect.shrink(1.5);
            if card_rect.width() < 4.0 || card_rect.height() < 4.0 {
                continue;
            }
            let resp = ui.interact(
                card_rect,
                ui.id().with(("display_card", &m.name, g.x, g.y)),
                Sense::click(),
            );
            let selected = st.config.display_mode == DisplayMode::Named(m.name.clone());
            let fill = if selected {
                pal.accent.gamma_multiply(0.18)
            } else if resp.hovered() {
                pal.hover
            } else {
                pal.canvas_bg
            };
            let stroke = if selected {
                Stroke::new(2.0_f32, pal.accent)
            } else {
                Stroke::new(1.0_f32, pal.outer_border)
            };
            ui.painter()
                .rect_filled(card_rect, CornerRadius::same(5), fill);
            ui.painter()
                .rect_stroke(card_rect, CornerRadius::same(5), stroke, StrokeKind::Inside);

            let label_col = if selected {
                pal.accent
            } else {
                pal.text_primary
            };
            ui.painter().text(
                card_rect.center(),
                Align2::CENTER_CENTER,
                &m.name,
                font_medium(10.5),
                label_col,
            );

            let tip = if m.primary {
                format!("{} ({}×{}) • Primary", m.name, g.width, g.height)
            } else {
                format!("{} ({}×{})", m.name, g.width, g.height)
            };
            if resp.on_hover_text(tip).clicked() {
                st.config.display_mode = DisplayMode::Named(m.name.clone());
                changed = true;
            }
        }
        ui.add_space(4.0);
    }

    if changed {
        st.config.save();
    }
}

fn draw_theme_grid(
    ui: &mut Ui,
    st: &SharedState,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
) -> Option<ThemeKind> {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(494.0, 150.0), Sense::hover());
    if is_highlighted(highlight, "theme") {
        if should_scroll_highlight(highlight, "theme") {
            ui.scroll_to_rect(rect, Some(Align::Center));
        }
        paint_highlight(ui, pal, rect, highlight);
    }

    let mut clicked = None;
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect)
            .id_salt("theme_preview_grid"),
        |ui| {
            for (row_idx, chunk) in ThemeKind::ALL.chunks(4).enumerate() {
                if row_idx > 0 {
                    ui.add_space(10.0);
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    for &theme in chunk {
                        if draw_theme_card(ui, theme, st.config.theme == theme, st, pal) {
                            clicked = Some(theme);
                        }
                    }
                });
            }
        },
    );
    clicked
}

fn draw_theme_card(
    ui: &mut Ui,
    theme: ThemeKind,
    active: bool,
    st: &SharedState,
    pal: &SettingsPalette,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(116.0, 70.0), Sense::click());
    let painter = ui.painter();

    painter.rect_filled(rect, CornerRadius::same(8), pal.sidebar_bg);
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
            Color32::from_rgb(236, 236, 240)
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
        theme.label(),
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

fn draw_custom_colors(
    ui: &mut Ui,
    st: &mut SharedState,
    slider_dirty: &mut bool,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 62.0), Sense::hover());
    if is_highlighted(highlight, "custom_colors") {
        if should_scroll_highlight(highlight, "custom_colors") {
            ui.scroll_to_rect(rect, Some(Align::Center));
        }
        paint_highlight(ui, pal, rect, highlight);
    }

    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect)
            .id_salt("custom_colors_block"),
        |ui| {
            ui.label(
                RichText::new("Custom colors")
                    .size(12.0)
                    .color(pal.text_secondary),
            );
            ui.add_space(6.0);
            let mut changed = false;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(12.0, 4.0);
                changed |= custom_swatch(ui, pal, "Background", &mut st.config.custom_theme.bg);
                changed |= custom_swatch(ui, pal, "Surface", &mut st.config.custom_theme.surface);
                changed |= custom_swatch(ui, pal, "Accent", &mut st.config.custom_theme.accent);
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
}

fn custom_swatch(ui: &mut Ui, pal: &SettingsPalette, label: &str, color: &mut [u8; 3]) -> bool {
    let mut changed = false;
    ui.vertical(|ui| {
        changed = ui.color_edit_button_srgb(color).changed();
        ui.label(RichText::new(label).size(10.0).color(pal.text_muted));
    });
    changed
}
