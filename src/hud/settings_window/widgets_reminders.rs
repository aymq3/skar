use super::*;

pub(super) fn draw(
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    ping_draft: &mut Option<String>,
    reminder_title: &mut String,
    reminder_interval: &mut String,
) {
    draw_widget_settings(ui, st, pal, highlight, ping_draft);
    draw_reminders(ui, st, pal, highlight, reminder_title, reminder_interval);
}

fn draw_widget_settings(
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    ping_draft: &mut Option<String>,
) {
    page_header(
        ui,
        pal,
        "Widgets & Reminders",
        "Customize the dashboard and configure its widgets.",
    );

    let heading = ui.label(rich_semibold("Dashboard widgets", 12.5, pal.text_primary));
    if is_highlighted(highlight, "widget_layout") {
        if should_scroll_highlight(highlight, "widget_layout") {
            heading.scroll_to_me(Some(Align::Min));
        }
        paint_highlight(ui, pal, heading.rect, highlight);
    }
    ui.add_space(6.0);
    if draw_widget_layout(ui, pal, &mut st.config.widgets.layout) {
        st.config.save();
    }
    ui.add_space(12.0);
    draw_ping_target(ui, st, pal, highlight, ping_draft);
    ui.add_space(18.0);
    subsection_header(ui, pal, "Telemetry & Hardware");

    if toggle_row(
        ui,
        pal,
        highlight,
        "show_perf_strip",
        &mut st.config.show_perf_strip_in_compact,
        "Show telemetry strip in collapsed bar",
        Some("Live FPS, CPU, GPU, and RAM"),
    ) {
        st.config.save();
    }

    let cpu_name = if st.perf.cpu_name.trim().is_empty() {
        "Detecting...".to_string()
    } else {
        st.perf.cpu_name.clone()
    };
    value_row(ui, pal, highlight, "perf_cpu", "CPU", &cpu_name);

    let gpu_name = if st.perf.gpu.name.trim().is_empty() {
        "Detecting...".to_string()
    } else {
        st.perf.gpu.name.clone()
    };
    value_row(ui, pal, highlight, "perf_gpu", "GPU", &gpu_name);

    ui.add_space(6.0);
    subsection_header(ui, pal, "Focus Timer");

    setting_row(
        ui,
        pal,
        highlight,
        "focus_presets",
        "Focus timer presets",
        None,
        |ui| {
            let presets = [
                ("25 / 5 Classic", 25_u32, 5_u32),
                ("50 / 10 Deep", 50_u32, 10_u32),
                ("15 / 3 Sprint", 15_u32, 3_u32),
            ];
            for (label, work, brk) in presets.into_iter().rev() {
                let active =
                    st.config.focus_work_mins == work && st.config.focus_short_break_mins == brk;
                let bg = if active { pal.text_primary } else { pal.hover };
                let fg = if active {
                    pal.canvas_bg
                } else {
                    pal.text_primary
                };
                if widgets::pill_button(ui, label, bg, fg, &pal.theme_palette()).clicked() {
                    st.config.focus_work_mins = work;
                    st.config.focus_short_break_mins = brk;
                    st.config.save();
                    st.focus.phase = FocusPhase::Work;
                    st.focus.total_secs = work * 60;
                    st.focus.remaining_secs = work * 60;
                    st.focus.running = false;
                    st.set_status(format!("Focus preset set to {work}/{brk} min"));
                }
            }
        },
    );
}

enum WidgetLayoutChange {
    Add(WidgetKind),
    Remove(usize),
    Move(usize, usize),
}

fn draw_widget_layout(ui: &mut Ui, pal: &SettingsPalette, layout: &mut Vec<WidgetKind>) -> bool {
    let mut change = None;
    ui.columns(2, |cols| {
        widget_column(&mut cols[0], pal, "On dashboard", |ui| {
            if layout.is_empty() {
                ui.label(rich_medium(
                    "Choose a widget to add it",
                    11.5,
                    pal.text_secondary,
                ));
            }
            for (index, &kind) in layout.iter().enumerate() {
                ui.push_id(kind, |ui| {
                    ui.horizontal(|ui| {
                        let mut selected = true;
                        if ui.checkbox(&mut selected, kind.label()).changed() {
                            change = Some(WidgetLayoutChange::Remove(index));
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add_enabled(index + 1 < layout.len(), egui::Button::new("↓"))
                                .on_hover_text("Move later")
                                .clicked()
                            {
                                change = Some(WidgetLayoutChange::Move(index, index + 1));
                            }
                            if ui
                                .add_enabled(index > 0, egui::Button::new("↑"))
                                .on_hover_text("Move earlier")
                                .clicked()
                            {
                                change = Some(WidgetLayoutChange::Move(
                                    index,
                                    index.saturating_sub(1),
                                ));
                            }
                        });
                    });
                });
            }
        });
        widget_column(&mut cols[1], pal, "Available", |ui| {
            if layout.len() == WidgetKind::ALL.len() {
                ui.label(rich_medium("All widgets added", 11.5, pal.text_secondary));
            }
            for kind in WidgetKind::ALL
                .into_iter()
                .filter(|kind| !layout.contains(kind))
            {
                let mut selected = false;
                if ui.checkbox(&mut selected, kind.label()).changed() {
                    change = Some(WidgetLayoutChange::Add(kind));
                }
            }
        });
    });

    match change {
        Some(WidgetLayoutChange::Add(kind)) => layout.push(kind),
        Some(WidgetLayoutChange::Remove(index)) => {
            layout.remove(index);
        }
        Some(WidgetLayoutChange::Move(from, to)) => layout.swap(from, to),
        None => return false,
    }
    true
}

fn widget_column(
    ui: &mut Ui,
    pal: &SettingsPalette,
    title: &str,
    contents: impl FnOnce(&mut Ui),
) {
    Frame::new()
        .fill(pal.sidebar_bg)
        .corner_radius(10)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(176.0);
            ui.label(rich_semibold(title, 11.5, pal.text_secondary));
            ui.add_space(6.0);
            contents(ui);
        });
}

fn draw_ping_target(
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    draft: &mut Option<String>,
) {
    let current = st.config.widgets.ping_target;
    let draft = draft.get_or_insert_with(|| current.to_string());
    let mut apply = None;
    setting_row(ui, pal, highlight, "ping_target", "Ping target", None, |ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(218.0, 24.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                let input =
                    widgets::sleek_input(ui, draft, "IPv4 or IPv6", 157.0, &pal.theme_palette());
                let parsed = draft.trim().parse::<IpAddr>().ok();
                let submit = ui
                    .add_enabled(
                        parsed.is_some_and(|ip| ip != current),
                        egui::Button::new("Save"),
                    )
                    .clicked()
                    || (input.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)));
                if submit {
                    apply = parsed;
                }
            },
        );
    });
    if let Some(ip) = apply {
        *draft = ip.to_string();
        if ip != current {
            st.config.widgets.ping_target = ip;
            st.config.save();
        }
    }
    if draft.trim().parse::<IpAddr>().is_err() {
        ui.label(rich_medium(
            "Enter a valid IPv4 or IPv6 address.",
            11.5,
            pal.danger,
        ));
    } else {
        ui.label(rich_medium(
            "One probe about every 2 seconds while the Ping card is visible.",
            11.5,
            pal.text_secondary,
        ));
    }
}

fn draw_reminders(
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    title: &mut String,
    interval: &mut String,
) {
    ui.add_space(6.0);
    subsection_header(ui, pal, "In-Game Reminders");
    let theme = pal.theme_palette();
    let mut add = false;
    setting_row(
        ui,
        pal,
        highlight,
        "in_game_reminders",
        "Add reminder",
        Some("Repeat at a set interval"),
        |ui| {
            add = widgets::pill_button(ui, "Add", pal.active_nav, pal.text_primary, &theme)
                .clicked();
            let minutes = widgets::sleek_input(ui, interval, "30m", 48.0, &theme);
            let name = widgets::sleek_input(ui, title, "Reminder title", 144.0, &theme);
            add |= (minutes.lost_focus() || name.lost_focus())
                && ui.input(|input| input.key_pressed(egui::Key::Enter));
        },
    );

    let mut changed = false;
    if add {
        if title.trim().is_empty() {
            st.set_status("Enter a reminder title first");
        } else if let Some(interval_minutes) = parse_minutes(interval) {
            st.config.reminders.push(InGameReminder {
                id: format!("rem-{}", chrono::Local::now().timestamp_millis()),
                title: title.trim().to_owned(),
                interval_minutes,
                enabled: true,
            });
            title.clear();
            interval.clear();
            changed = true;
        } else {
            st.set_status("Enter an interval like 30m or 2h");
        }
    }

    let mut remove = None;
    for (index, reminder) in st.config.reminders.iter_mut().enumerate() {
        ui.push_id(&reminder.id, |ui| {
            ui.horizontal(|ui| {
                changed |= widgets::ios_switch(ui, &mut reminder.enabled, &theme).changed();
                ui.add(
                    egui::Label::new(rich_medium(&reminder.title, 12.0, pal.text_primary))
                        .truncate(),
                );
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
                    ui.label(rich_medium(
                        format!("{} min", reminder.interval_minutes),
                        11.0,
                        pal.text_secondary,
                    ));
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

fn value_row(
    ui: &mut Ui,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    id: &'static str,
    title: &str,
    value: &str,
) {
    setting_row(ui, pal, highlight, id, title, None, |ui| {
        ui.add(
            egui::Label::new(
                RichText::new(value)
                    .size(11.5)
                    .monospace()
                    .color(pal.text_secondary),
            )
            .truncate(),
        );
    });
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
