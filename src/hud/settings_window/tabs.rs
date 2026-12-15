use super::*;

pub(super) fn draw(
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
) {
    ui.horizontal(|ui| {
        ui.label(rich_semibold("Tabs", 20.0, pal.text_primary));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !st.config.enabled_tabs.all_enabled()
                && widgets::pill_button(
                    ui,
                    "Enable all",
                    pal.active_nav,
                    pal.text_primary,
                    &pal.theme_palette(),
                )
                .clicked()
            {
                st.config.enabled_tabs = EnabledTabs::default();
                st.config.save();
            }
            ui.label(
                RichText::new(format!(
                    "{}/{} active",
                    st.config.enabled_tabs.enabled_count(),
                    EnabledTabs::COUNT
                ))
                .size(11.5)
                .color(pal.text_muted),
            );
        });
    });
    ui.add_space(4.0);
    ui.label(
        RichText::new("Choose which modules appear in the HUD.")
            .size(12.0)
            .color(pal.text_secondary),
    );
    ui.add_space(18.0);

    let mut changed = false;
    changed |= tab_row(
        ui,
        pal,
        highlight,
        "tab_media",
        Icon::Music,
        "Media",
        "Now Playing controls, album art & synced lyrics",
        &mut st.config.enabled_tabs.media,
    );
    hairline(ui, pal);
    changed |= tab_row(
        ui,
        pal,
        highlight,
        "tab_controls",
        Icon::Controls,
        "Controls",
        "Volume, brightness, Wi-Fi, Bluetooth & quick toggles",
        &mut st.config.enabled_tabs.controls,
    );
    hairline(ui, pal);
    changed |= tab_row(
        ui,
        pal,
        highlight,
        "tab_shelf",
        Icon::Folder,
        "File Shelf",
        "Drag-and-drop file tray & Wi-Fi QR sharing",
        &mut st.config.enabled_tabs.shelf,
    );
    hairline(ui, pal);
    changed |= tab_row(
        ui,
        pal,
        highlight,
        "tab_clipboard",
        Icon::Clipboard,
        "Clipboard",
        "Searchable clipboard history with pinning",
        &mut st.config.enabled_tabs.clipboard,
    );
    hairline(ui, pal);
    changed |= tab_row(
        ui,
        pal,
        highlight,
        "tab_widgets",
        Icon::Dashboard,
        "Widgets",
        "Customizable dashboard for clocks, timers, system stats and more",
        &mut st.config.enabled_tabs.widgets,
    );
    hairline(ui, pal);
    changed |= tab_row(
        ui,
        pal,
        highlight,
        "tab_launcher",
        Icon::Rocket,
        "Launcher",
        "Quick system actions & custom app shortcuts",
        &mut st.config.enabled_tabs.launcher,
    );
    hairline(ui, pal);
    changed |= tab_row(
        ui,
        pal,
        highlight,
        "tab_downloads",
        Icon::Download,
        "Downloads",
        "Live browser downloads & recent files",
        &mut st.config.enabled_tabs.downloads,
    );
    hairline(ui, pal);
    changed |= tab_row(
        ui,
        pal,
        highlight,
        "tab_recording",
        Icon::Video,
        "Recording",
        "Record the screen with sound",
        &mut st.config.enabled_tabs.recording,
    );
    hairline(ui, pal);
    changed |= tab_row(
        ui,
        pal,
        highlight,
        "tab_agents",
        Icon::Terminal,
        "AI Agents",
        "Live status for Claude Code, Codex, Grok Build, OpenCode & more",
        &mut st.config.enabled_tabs.agents,
    );
    hairline(ui, pal);
    changed |= tab_row(
        ui,
        pal,
        highlight,
        "tab_notifications",
        Icon::Bell,
        "Notifications",
        "OS notification feed & reminder alerts",
        &mut st.config.enabled_tabs.notifications,
    );

    if changed {
        st.config.save();
    }
}

#[allow(clippy::too_many_arguments)]
fn tab_row(
    ui: &mut Ui,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    id: &'static str,
    icon: Icon,
    title: &str,
    subtitle: &str,
    value: &mut bool,
) -> bool {
    let (rect, row) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::click());
    if is_highlighted(highlight, id) {
        if should_scroll_highlight(highlight, id) {
            ui.scroll_to_rect(rect, Some(Align::Center));
        }
        paint_highlight(ui, pal, rect, highlight);
    }

    let mut changed = false;
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect)
            .id_salt(("tab_row", id)),
        |ui| {
            ui.style_mut().interaction.selectable_labels = false;
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.horizontal_centered(|ui| {
                let (badge, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                let painter = ui.painter();
                painter.rect_filled(badge, CornerRadius::same(6), pal.hover);
                painter.rect_stroke(
                    badge,
                    CornerRadius::same(6),
                    Stroke::new(1.0_f32, pal.hairline),
                    StrokeKind::Inside,
                );
                paint_icon(
                    painter,
                    icon,
                    badge.center(),
                    13.0,
                    if *value { pal.accent } else { pal.text_muted },
                );

                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(rich_medium(title, 13.0, pal.text_primary));
                    ui.label(RichText::new(subtitle).size(11.5).color(pal.text_secondary));
                });

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    changed = widgets::ios_switch(ui, value, &pal.theme_palette()).changed();
                });
            });
        },
    );
    changed | toggled_by_row(row, value)
}
