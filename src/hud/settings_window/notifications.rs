use super::layout::*;
use crate::config::InGameReminder;
use crate::hud::icons::Icon;
use crate::hud::widgets;
use crate::state::SharedState;
use crate::theme::rich_medium;
use egui::{Align, Layout, Ui};
use std::time::Instant;

pub(super) fn draw(
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    reminder_title: &mut String,
    reminder_interval: &mut String,
) {
    page_header_with_tab(
        ui,
        st,
        pal,
        highlight,
        "Notifications",
        "tab_notifications",
        |tabs| &mut tabs.notifications,
    );

    group(ui, pal, highlight, None, |g, ui| {
        let mut dnd = st.config.dnd_enabled;
        if g.toggle(
            ui,
            "dnd",
            &mut dnd,
            "Do Not Disturb",
            Some("Silence all Skar banners, including urgent alerts and reminders"),
        ) {
            st.set_dnd(dnd);
            st.config.save();
        }

        let history = format!(
            "{} stored ({} unread)",
            st.notifications.len(),
            st.unread_notifications
        );
        let mut clear_all = false;
        let any_stored = !st.notifications.is_empty();
        g.row(
            ui,
            "notification_history",
            "Notification history",
            Some(history.as_str()),
            |ui| {
                if !any_stored {
                    ui.disable();
                }
                clear_all = widgets::pill_button(
                    ui,
                    "Clear all",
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
    });

    group(ui, pal, highlight, Some("Reminders"), |g, ui| {
        let theme = pal.theme_palette();
        let mut add = false;
        g.row(
            ui,
            "in_game_reminders",
            "Add reminder",
            Some("Repeat at a set interval"),
            |ui| {
                add = widgets::pill_button(ui, "Add", pal.active_nav, pal.text_primary, &theme)
                    .clicked();
                let minutes = widgets::sleek_input(ui, reminder_interval, "30m", 48.0, &theme);
                let name = widgets::sleek_input(ui, reminder_title, "Reminder title", 136.0, &theme);
                add |= (minutes.lost_focus() || name.lost_focus())
                    && ui.input(|input| input.key_pressed(egui::Key::Enter));
            },
        );

        let mut changed = false;
        if add {
            if reminder_title.trim().is_empty() {
                st.set_status(crate::i18n::ui("Enter a reminder title first"));
            } else if let Some(interval_minutes) = parse_minutes(reminder_interval) {
                st.config.reminders.push(InGameReminder {
                    id: format!("rem-{}", chrono::Local::now().timestamp_millis()),
                    title: reminder_title.trim().to_owned(),
                    interval_minutes,
                    enabled: true,
                });
                reminder_title.clear();
                reminder_interval.clear();
                changed = true;
            } else {
                st.set_status(crate::i18n::ui("Enter an interval like 30m or 2h"));
            }
        }

        let mut remove = None;
        for (index, reminder) in st.config.reminders.iter_mut().enumerate() {
            g.custom(ui, |ui| {
                ui.push_id(&reminder.id, |ui| {
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if widgets::icon_btn(
                                ui,
                                Icon::Trash,
                                20.0,
                                pal.hover,
                                pal.text_secondary,
                                "Remove reminder",
                            )
                            .clicked()
                            {
                                remove = Some(index);
                            }
                            changed |=
                                widgets::ios_switch(ui, &mut reminder.enabled, &theme).changed();
                            ui.label(rich_medium(
                                format!("{} min", reminder.interval_minutes),
                                11.0,
                                pal.text_secondary,
                            ));
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                ui.add(
                                    egui::Label::new(rich_medium(
                                        &reminder.title,
                                        12.0,
                                        pal.text_primary,
                                    ))
                                    .truncate(),
                                );
                            });
                        });
                    });
                });
            });
        }
        if let Some(index) = remove {
            st.config.reminders.remove(index);
            changed = true;
        }
        if changed {
            st.config.save();
        }
    });
}

/// Reads `45`, `30m`, `2h` or `1h 30m`. Blank means the 30 minutes shown as the hint.
fn parse_minutes(text: &str) -> Option<u32> {
    let text: String = text.to_lowercase().split_whitespace().collect();
    if text.is_empty() {
        return Some(30);
    }
    let (hours, minutes) = text.split_once('h').unwrap_or(("0", &text));
    let minutes = match minutes.strip_suffix('m').unwrap_or(minutes) {
        "" if text.contains('h') => 0,
        minutes => minutes.parse::<u32>().ok()?,
    };
    let total = hours.parse::<u32>().ok()?.checked_mul(60)?.checked_add(minutes)?;
    (total > 0).then_some(total)
}

#[cfg(test)]
mod tests {
    use super::parse_minutes;

    #[test]
    fn reads_reminder_intervals() {
        for (text, minutes) in [
            ("", Some(30)),
            ("45", Some(45)),
            ("30m", Some(30)),
            ("2h", Some(120)),
            ("1h 30m", Some(90)),
            ("0", None),
            ("m", None),
            ("soon", None),
        ] {
            assert_eq!(parse_minutes(text), minutes, "{text}");
        }
    }
}
