use super::*;

pub(super) fn draw(
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
) {
    page_header(
        ui,
        pal,
        "Notifications & Shortcuts",
        "Do Not Disturb, history, and system controls.",
    );
    subsection_header(ui, pal, "Notifications");

    if toggle_row(
        ui,
        pal,
        highlight,
        "dnd",
        &mut st.config.dnd_enabled,
        "Do Not Disturb",
        Some("Silence popup toasts"),
    ) {
        st.config.save();
    }

    let history = format!(
        "{} stored ({} unread)",
        st.notifications.len(),
        st.unread_notifications
    );
    let mut clear_all = false;
    let any_stored = !st.notifications.is_empty();
    setting_row(
        ui,
        pal,
        highlight,
        "notification_history",
        "Notification history",
        Some(history.as_str()),
        |ui| {
            if !any_stored {
                ui.disable();
            }
            clear_all = widgets::pill_button(
                ui,
                "Clear All",
                pal.hover,
                pal.text_primary,
                &pal.theme_palette(),
            )
            .clicked();
        },
    );
    if clear_all {
        st.notifications.clear();
        st.unread_notifications = 0;
        st.active_toast = None;
    }

    ui.add_space(6.0);
    subsection_header(ui, pal, "Shortcuts");
    setting_row(
        ui,
        pal,
        highlight,
        "mic_shortcut",
        "Toggle system microphone mute",
        Some("Global mute shortcut"),
        |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for part in ["M", "+", "Alt", "+", "Ctrl"] {
                if part == "+" {
                    ui.label(RichText::new(part).size(10.5).color(pal.text_muted));
                } else {
                    keycap(ui, pal, part);
                }
            }
        },
    );
}

fn keycap(ui: &mut Ui, pal: &SettingsPalette, label: &str) {
    Frame::NONE
        .fill(pal.hover)
        .corner_radius(CornerRadius::same(5))
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(
                RichText::new(label)
                    .size(10.5)
                    .monospace()
                    .color(pal.text_primary),
            );
        });
}
