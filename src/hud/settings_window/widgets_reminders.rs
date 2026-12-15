use super::*;
use crate::config::{WidgetConfig, WorldClock};
use std::sync::mpsc::{self, Receiver, TryRecvError};

/// Drafts and background work for the widgets page, kept across frames.
#[derive(Default)]
pub(super) struct WidgetsUi {
    ping_draft: Option<String>,
    world_clock_draft: String,
    world_lookup: Option<Receiver<Result<WorldClock, &'static str>>>,
    world_error: Option<String>,
    calendar_draft: String,
    calendar_pick: Option<Receiver<Result<Option<String>, &'static str>>>,
    calendar_error: Option<String>,
    dragging: Option<WidgetKind>,
    drag_moved: bool,
}

pub(super) fn draw(
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    reminder_title: &mut String,
    reminder_interval: &mut String,
    widgets: &mut WidgetsUi,
) {
    draw_widget_settings(ui, st, pal, highlight, widgets);
    draw_reminders(ui, st, pal, highlight, reminder_title, reminder_interval);
}

fn draw_widget_settings(
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    widgets: &mut WidgetsUi,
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
    if draw_widget_layout(ui, pal, &mut st.config.widgets.layout, widgets) {
        st.config.save();
    }
    ui.add_space(12.0);
    draw_ping_target(ui, st, pal, highlight, &mut widgets.ping_draft);
    ui.add_space(18.0);
    draw_world_clocks(ui, st, pal, highlight, widgets);
    ui.add_space(18.0);
    draw_calendars(ui, st, pal, highlight, widgets);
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
}

fn draw_widget_layout(
    ui: &mut Ui,
    pal: &SettingsPalette,
    layout: &mut Vec<WidgetKind>,
    widgets: &mut WidgetsUi,
) -> bool {
    let mut change = None;
    let mut rows: Vec<(WidgetKind, Rect)> = Vec::new();
    let mut drag_started = None;
    let mut drag_stopped = false;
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
                let dragged = widgets.dragging == Some(kind);
                let fill = if dragged {
                    pal.hover
                } else {
                    Color32::TRANSPARENT
                };
                let rect = ui
                    .push_id(kind, |ui| {
                        Frame::new()
                            .fill(fill)
                            .corner_radius(CornerRadius::same(5))
                            .inner_margin(egui::Margin::symmetric(4, 1))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let mut selected = true;
                                    if ui.checkbox(&mut selected, kind.label()).changed() {
                                        change = Some(WidgetLayoutChange::Remove(index));
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let handle = drag_handle(ui, pal, dragged);
                                        if handle.drag_started() {
                                            drag_started = Some(kind);
                                        }
                                        drag_stopped |= handle.drag_stopped();
                                    });
                                });
                            })
                            .response
                            .rect
                    })
                    .inner;
                rows.push((kind, rect));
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

    if let Some(kind) = drag_started {
        widgets.dragging = Some(kind);
        widgets.drag_moved = false;
    }
    let mut moved = false;
    if let Some(dragging) = widgets.dragging {
        let pointer_y = ui.input(|input| input.pointer.interact_pos()).map(|pos| pos.y);
        if let Some(pointer_y) = pointer_y {
            if let Some(from) = layout.iter().position(|&kind| kind == dragging) {
                let rects: Vec<Rect> = rows.iter().map(|(_, rect)| *rect).collect();
                let to = drop_index(&rects, from, pointer_y);
                if to != from {
                    let kind = layout.remove(from);
                    layout.insert(to, kind);
                    widgets.drag_moved = true;
                }
            }
        }
        let pointer_down = ui.input(|input| input.pointer.any_down());
        if drag_stopped || !pointer_down {
            widgets.dragging = None;
            moved = widgets.drag_moved;
            widgets.drag_moved = false;
        }
        if widgets.dragging.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
    }

    let changed = match change {
        Some(WidgetLayoutChange::Add(kind)) => {
            layout.push(kind);
            true
        }
        Some(WidgetLayoutChange::Remove(index)) => {
            layout.remove(index);
            true
        }
        None => false,
    };
    changed || moved
}

/// The row index a dragged row should take when the pointer is at `pointer_y`.
fn drop_index(rows: &[Rect], from: usize, pointer_y: f32) -> usize {
    rows.iter()
        .enumerate()
        .filter(|(index, rect)| *index != from && rect.center().y < pointer_y)
        .count()
}

fn drag_handle(ui: &mut Ui, pal: &SettingsPalette, dragging: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::drag());
    let color = if dragging || response.hovered() {
        pal.text_primary
    } else {
        pal.text_secondary
    };
    paint_icon(ui.painter(), Icon::Grip, rect.center(), 11.0, color);
    let response = response.on_hover_text("Drag to reorder");
    if dragging {
        response.on_hover_cursor(egui::CursorIcon::Grabbing)
    } else {
        response.on_hover_cursor(egui::CursorIcon::Grab)
    }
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

fn draw_world_clocks(
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    widgets: &mut WidgetsUi,
) {
    let theme = pal.theme_palette();
    if let Some(receiver) = &widgets.world_lookup {
        let result = match receiver.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("Couldn't look up this city")),
        };
        if let Some(result) = result {
            widgets.world_lookup = None;
            match result {
                Ok(clock) => {
                    let duplicate = st
                        .config
                        .widgets
                        .world_clocks
                        .iter()
                        .any(|known| known.label == clock.label && known.zone == clock.zone);
                    if !duplicate
                        && st.config.widgets.world_clocks.len() < WidgetConfig::MAX_WORLD_CLOCKS
                    {
                        st.config.widgets.world_clocks.push(clock);
                        st.config.save();
                    }
                    widgets.world_clock_draft.clear();
                    widgets.world_error = None;
                }
                Err(error) => widgets.world_error = Some(error.to_owned()),
            }
        }
    }

    let at_max = st.config.widgets.world_clocks.len() >= WidgetConfig::MAX_WORLD_CLOCKS;
    let busy = widgets.world_lookup.is_some();
    let mut add = false;
    setting_row(
        ui,
        pal,
        highlight,
        "world_clocks",
        "World clock cities",
        Some("Up to four cities or UTC offsets"),
        |ui| {
            let (input, clicked) = ui
                .add_enabled_ui(!at_max && !busy, |ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(204.0, 24.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            let input = widgets::sleek_input(
                                ui,
                                &mut widgets.world_clock_draft,
                                "City or UTC+2",
                                150.0,
                                &theme,
                            );
                            let clicked = widgets::pill_button(
                                ui,
                                "Add",
                                pal.active_nav,
                                pal.text_primary,
                                &theme,
                            )
                            .clicked();
                            (input, clicked)
                        },
                    )
                    .inner
                })
                .inner;
            let entered =
                input.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            add = !at_max && !busy && (clicked || entered);
        },
    );

    if add {
        let query = widgets.world_clock_draft.trim().to_owned();
        if !query.is_empty() {
            let (tx, rx) = mpsc::channel();
            let ctx = ui.ctx().clone();
            widgets.world_lookup = Some(rx);
            widgets.world_error = None;
            std::thread::spawn(move || {
                let _ = tx.send(crate::services::world_clock::find(&query));
                ctx.request_repaint();
            });
        }
    }

    if widgets.world_lookup.is_some() {
        ui.label(rich_medium("Looking up…", 11.5, pal.text_secondary));
    } else if let Some(error) = &widgets.world_error {
        ui.label(rich_medium(error, 11.5, pal.danger));
    }

    let mut remove = None;
    for (index, clock) in st.config.widgets.world_clocks.iter().enumerate() {
        ui.push_id(("world_clock", index), |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    egui::Label::new(rich_medium(&clock.label, 12.0, pal.text_primary)).truncate(),
                );
                ui.label(rich_medium(&clock.zone, 11.0, pal.text_secondary));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::icon_btn(
                        ui,
                        Icon::Trash,
                        20.0,
                        pal.hover,
                        pal.text_secondary,
                        "Remove city",
                    )
                    .clicked()
                    {
                        remove = Some(index);
                    }
                });
            });
        });
    }
    if let Some(index) = remove {
        st.config.widgets.world_clocks.remove(index);
        st.config.save();
    }
}

fn draw_calendars(
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    widgets: &mut WidgetsUi,
) {
    let theme = pal.theme_palette();
    let mut add = false;
    if let Some(receiver) = &widgets.calendar_pick {
        let result = match receiver.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("File picker did not finish")),
        };
        if let Some(result) = result {
            widgets.calendar_pick = None;
            match result {
                Ok(Some(path)) => {
                    widgets.calendar_draft = path;
                    widgets.calendar_error = None;
                    add = true;
                }
                Ok(None) => {}
                Err(error) => widgets.calendar_error = Some(error.to_owned()),
            }
        }
    }

    let picking = widgets.calendar_pick.is_some();
    let mut choose = false;
    setting_row(
        ui,
        pal,
        highlight,
        "calendars",
        "Calendars",
        Some("ICS file or web address"),
        |ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(242.0, 24.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    let input = widgets::sleek_input(
                        ui,
                        &mut widgets.calendar_draft,
                        "https://… or file path",
                        160.0,
                        &theme,
                    );
                    choose = ui
                        .add_enabled_ui(!picking, |ui| {
                            widgets::icon_btn(
                                ui,
                                Icon::Folder,
                                20.0,
                                pal.hover,
                                pal.text_secondary,
                                "Choose file",
                            )
                        })
                        .inner
                        .clicked();
                    let clicked = widgets::pill_button(
                        ui,
                        "Add",
                        pal.active_nav,
                        pal.text_primary,
                        &theme,
                    )
                    .clicked();
                    add |= clicked
                        || (input.lost_focus()
                            && ui.input(|input| input.key_pressed(egui::Key::Enter)));
                },
            );
        },
    );

    if choose {
        let (tx, rx) = mpsc::channel();
        let ctx = ui.ctx().clone();
        widgets.calendar_pick = Some(rx);
        widgets.calendar_error = None;
        std::thread::spawn(move || {
            let _ = tx.send(pick_calendar());
            ctx.request_repaint();
        });
    }

    if add {
        let source = widgets.calendar_draft.trim().to_owned();
        if !source.is_empty() && !st.config.widgets.calendars.contains(&source) {
            st.config.widgets.calendars.push(source);
            widgets.calendar_draft.clear();
            widgets.calendar_error = None;
            st.config.save();
            crate::services::calendar::refresh_now();
        }
    }

    if let Some(error) = &widgets.calendar_error {
        ui.label(rich_medium(error, 11.5, pal.danger));
    }

    let mut remove = None;
    for (index, source) in st.config.widgets.calendars.iter().enumerate() {
        ui.push_id(("calendar", index), |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    egui::Label::new(rich_medium(calendar_name(source), 12.0, pal.text_primary))
                        .truncate(),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::icon_btn(
                        ui,
                        Icon::Trash,
                        20.0,
                        pal.hover,
                        pal.text_secondary,
                        "Remove calendar",
                    )
                    .clicked()
                    {
                        remove = Some(index);
                    }
                });
            });
            if let Some(error) = st.calendar.errors.get(source) {
                ui.label(rich_medium(*error, 11.0, pal.danger));
            }
        });
    }
    if let Some(index) = remove {
        st.config.widgets.calendars.remove(index);
        st.config.save();
        crate::services::calendar::refresh_now();
    }
}

/// A calendar's name for the list: its file name, or only a web address's host.
fn calendar_name(source: &str) -> String {
    let Some(url) = crate::services::calendar::web_address(source) else {
        let path = source.strip_prefix("file://").unwrap_or(source);
        return std::path::Path::new(path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(path)
            .to_owned();
    };
    let rest = url.split_once("://").map_or(url.as_str(), |(_, rest)| rest);
    let authority = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or(rest)
        .rsplit('@')
        .next()
        .unwrap_or(rest);
    authority.split(':').next().unwrap_or(authority).to_owned()
}

fn pick_calendar() -> Result<Option<String>, &'static str> {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("Calendars", &["ics"])
        .pick_file()
    else {
        return Ok(None);
    };
    path.into_os_string()
        .into_string()
        .map(Some)
        .map_err(|_| "Calendar path is not valid Unicode")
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
    use super::{calendar_name, drop_index, parse_minutes};
    use egui::{Pos2, Rect, Vec2};

    #[test]
    fn drop_index_follows_the_pointer_past_row_middles() {
        let row = |y: f32| Rect::from_min_size(Pos2::new(0.0, y), Vec2::new(100.0, 20.0));
        let rows = [row(0.0), row(20.0), row(40.0), row(60.0)];
        assert_eq!(drop_index(&rows, 0, 5.0), 0);
        assert_eq!(drop_index(&rows, 0, 35.0), 1);
        assert_eq!(drop_index(&rows, 0, 75.0), 3);
        assert_eq!(drop_index(&rows, 3, 5.0), 0);
        assert_eq!(drop_index(&rows, 3, 45.0), 2);
    }

    #[test]
    fn names_calendars_by_file_or_host() {
        assert_eq!(calendar_name("/home/me/birthdays.ics"), "birthdays.ics");
        assert_eq!(calendar_name("file:///home/me/work.ics"), "work.ics");
        assert_eq!(
            calendar_name("https://calendar.google.com/calendar/ical/secret-key/basic.ics"),
            "calendar.google.com"
        );
        assert_eq!(
            calendar_name("webcal://example.com/feeds/private-123.ics"),
            "example.com"
        );
        assert_eq!(
            calendar_name("https://user:pass@example.com:8443/a.ics"),
            "example.com"
        );
    }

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
