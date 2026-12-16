use super::layout::*;
use crate::config::{WidgetConfig, WidgetKind, WorldClock};
use crate::hud::icons::{paint_icon, Icon};
use crate::hud::widgets;
use crate::services::weather;
use crate::state::{AppStateHandle, FocusPhase, SharedState};
use crate::theme::rich_medium;
use crate::theme::rich_semibold;
use egui::{Pos2, 
    Align, Color32, CornerRadius, Frame, Layout, Rect, Response, RichText, Sense, Stroke, Ui, Vec2,
};
use std::net::IpAddr;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Instant;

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

#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    ui: &mut Ui,
    st: &mut SharedState,
    state_handle: &AppStateHandle,
    city_draft: &mut String,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
    widgets_ui: &mut WidgetsUi,
) {
    page_header_with_tab(
        ui,
        st,
        pal,
        highlight,
        "Widgets",
        "tab_widgets",
        |tabs| &mut tabs.widgets,
    );

    group(ui, pal, highlight, Some("Dashboard"), |g, ui| {
        g.custom(ui, |ui| {
            record_id("widget_layout");
            let before = ui.available_rect_before_wrap();
            if draw_widget_layout(ui, pal, &mut st.config.widgets.layout, widgets_ui) {
                st.config.save();
            }
            let bottom = Pos2::new(before.max.x, ui.next_widget_position().y);
            let used = Rect::from_min_max(before.min, bottom);
            check_highlight(ui, pal, used, highlight, "widget_layout");
        });
    });

    group(ui, pal, highlight, Some("Weather"), |g, ui| {
        let mut submit_weather = false;
        g.row(
            ui,
            "weather_city",
            "Weather location",
            Some("City or region for live conditions"),
            |ui| {
                if widgets::pill_button(
                    ui,
                    "Save & Refresh",
                    pal.text_primary,
                    pal.canvas_bg,
                    &pal.theme_palette(),
                )
                .clicked()
                {
                    submit_weather = true;
                }
                let resp = widgets::sleek_input(
                    ui,
                    city_draft,
                    "City or region",
                    180.0,
                    &pal.theme_palette(),
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    submit_weather = true;
                }
            },
        );

        if submit_weather {
            st.config.weather_city = city_draft.trim().to_string();
            st.config.save();
            weather::refresh_weather_now(state_handle.clone());
            let status = if st.config.weather_city.is_empty() {
                "Updating weather using IP location".to_string()
            } else {
                format!("Updating weather for {}", st.config.weather_city)
            };
            st.set_status(status);
        }

        let temp_text = match st.weather.temp_c {
            Some(temp) if st.config.weather_fahrenheit => {
                format!("{:.0}°F", temp * 9.0 / 5.0 + 32.0)
            }
            Some(temp) => format!("{:.0}°C", temp),
            None => "--".to_string(),
        };
        let current_line = if st.weather.city.trim().is_empty() {
            "Waiting for weather data...".to_string()
        } else {
            format!(
                "Current: {} · {} · {}",
                st.weather.city, st.weather.condition, temp_text
            )
        };
        g.note(ui, |ui| {
            ui.label(
                RichText::new(current_line)
                    .size(11.5)
                    .color(pal.text_secondary),
            );
        });

        if g.toggle(
            ui,
            "weather_fahrenheit",
            &mut st.config.weather_fahrenheit,
            "Use Fahrenheit (°F)",
            None,
        ) {
            st.config.save();
        }
    });

    group(ui, pal, highlight, Some("Clocks"), |g, ui| {
        draw_world_clocks(g, ui, st, pal, widgets_ui);
    });

    group(ui, pal, highlight, Some("Calendars"), |g, ui| {
        draw_calendars(g, ui, st, pal, widgets_ui);
    });

    group(ui, pal, highlight, Some("Focus timer"), |g, ui| {
        g.row(ui, "focus_presets", "Focus timer presets", None, |ui| {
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
        });
    });

    group(ui, pal, highlight, Some("Network"), |g, ui| {
        draw_ping_target(g, ui, st, pal, &mut widgets_ui.ping_draft);
    });

    group(ui, pal, highlight, Some("Hardware"), |g, ui| {
        let cpu_name = if st.perf.cpu_name.trim().is_empty() {
            "Detecting...".to_string()
        } else {
            st.perf.cpu_name.clone()
        };
        g.value(ui, "perf_cpu", "CPU", &cpu_name);

        let gpu_name = if st.perf.gpu.name.trim().is_empty() {
            "Detecting...".to_string()
        } else {
            st.perf.gpu.name.clone()
        };
        g.value(ui, "perf_gpu", "GPU", &gpu_name);
    });
}

enum WidgetLayoutChange {
    Add(WidgetKind),
    Remove(usize),
}

fn draw_widget_layout(
    ui: &mut Ui,
    pal: &SettingsPalette,
    layout: &mut Vec<WidgetKind>,
    widgets_ui: &mut WidgetsUi,
) -> bool {
    let mut change = None;
    let mut rows: Vec<(WidgetKind, Rect)> = Vec::new();
    let mut drag_started = None;
    let mut drag_stopped = false;
    ui.columns(2, |cols| {
        widget_column(&mut cols[0], pal, "On dashboard", |ui| {
            if layout.is_empty() {
                ui.label(rich_medium(
                    crate::i18n::ui("Choose a widget to add it"),
                    11.5,
                    pal.text_secondary,
                ));
            }
            for (index, &kind) in layout.iter().enumerate() {
                let dragged = widgets_ui.dragging == Some(kind);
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
                                    ui.label(rich_medium(kind.label(), 12.0, pal.text_primary));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let handle = drag_handle(ui, pal, dragged);
                                        if handle.drag_started() {
                                            drag_started = Some(kind);
                                        }
                                        drag_stopped |= handle.drag_stopped();
                                        if mini_icon_button(ui, Icon::Close, 18.0, pal.text_secondary)
                                            .on_hover_text(crate::i18n::ui("Remove"))
                                            .clicked()
                                        {
                                            change = Some(WidgetLayoutChange::Remove(index));
                                        }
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
                ui.label(rich_medium(crate::i18n::ui("All widgets added"), 11.5, pal.text_secondary));
            }
            for kind in WidgetKind::ALL
                .into_iter()
                .filter(|kind| !layout.contains(kind))
            {
                if add_row(ui, pal, kind.label()).clicked() {
                    change = Some(WidgetLayoutChange::Add(kind));
                }
            }
        });
    });

    if let Some(kind) = drag_started {
        widgets_ui.dragging = Some(kind);
        widgets_ui.drag_moved = false;
    }
    let mut moved = false;
    if let Some(dragging) = widgets_ui.dragging {
        let pointer_y = ui.input(|input| input.pointer.interact_pos()).map(|pos| pos.y);
        if let Some(pointer_y) = pointer_y {
            if let Some(from) = layout.iter().position(|&kind| kind == dragging) {
                let rects: Vec<Rect> = rows.iter().map(|(_, rect)| *rect).collect();
                let to = drop_index(&rects, from, pointer_y);
                if to != from {
                    let kind = layout.remove(from);
                    layout.insert(to, kind);
                    widgets_ui.drag_moved = true;
                }
            }
        }
        let pointer_down = ui.input(|input| input.pointer.any_down());
        if drag_stopped || !pointer_down {
            widgets_ui.dragging = None;
            moved = widgets_ui.drag_moved;
            widgets_ui.drag_moved = false;
        }
        if widgets_ui.dragging.is_some() {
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
    let response = response.on_hover_text(crate::i18n::ui("Drag to reorder"));
    if dragging {
        response.on_hover_cursor(egui::CursorIcon::Grabbing)
    } else {
        response.on_hover_cursor(egui::CursorIcon::Grab)
    }
}

/// A widget that can be added by clicking anywhere on its row.
fn add_row(ui: &mut Ui, pal: &SettingsPalette, label: &str) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 20.0), Sense::click());
    let color = if resp.hovered() {
        ui.painter().rect_filled(rect, 5.0, pal.hover);
        pal.text_primary
    } else {
        pal.text_secondary
    };
    ui.painter().text(
        Pos2::new(rect.min.x + 4.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        crate::theme::font_medium(12.0),
        pal.text_primary,
    );
    let plus = Pos2::new(rect.max.x - 10.0, rect.center().y);
    paint_icon(ui.painter(), Icon::Plus, plus, 12.0, color);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn widget_column(
    ui: &mut Ui,
    pal: &SettingsPalette,
    title: &str,
    contents: impl FnOnce(&mut Ui),
) {
    Frame::new()
        .fill(pal.canvas_bg)
        .stroke(Stroke::new(1.0_f32, pal.hairline))
        .corner_radius(8)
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
    g: &mut Group<'_>,
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    draft: &mut Option<String>,
) {
    let current = st.config.widgets.ping_target;
    let draft = draft.get_or_insert_with(|| current.to_string());
    let mut apply = None;
    g.row(ui, "ping_target", "Ping target", None, |ui| {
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
    g.note(ui, |ui| {
        if draft.trim().parse::<IpAddr>().is_err() {
            ui.label(rich_medium(
                crate::i18n::ui("Enter a valid IPv4 or IPv6 address."),
                11.5,
                pal.danger,
            ));
        } else {
            ui.label(rich_medium(
                crate::i18n::ui("One probe about every 2 seconds while the Ping card is visible."),
                11.5,
                pal.text_secondary,
            ));
        }
    });
}

fn draw_world_clocks(
    g: &mut Group<'_>,
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    widgets_ui: &mut WidgetsUi,
) {
    let theme = pal.theme_palette();
    if let Some(receiver) = &widgets_ui.world_lookup {
        let result = match receiver.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("Couldn't look up this city")),
        };
        if let Some(result) = result {
            widgets_ui.world_lookup = None;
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
                    widgets_ui.world_clock_draft.clear();
                    widgets_ui.world_error = None;
                }
                Err(error) => widgets_ui.world_error = Some(error.to_owned()),
            }
        }
    }

    let at_max = st.config.widgets.world_clocks.len() >= WidgetConfig::MAX_WORLD_CLOCKS;
    let busy = widgets_ui.world_lookup.is_some();
    let mut add = false;
    g.row(
        ui,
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
                                &mut widgets_ui.world_clock_draft,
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
        let query = widgets_ui.world_clock_draft.trim().to_owned();
        if !query.is_empty() {
            let (tx, rx) = mpsc::channel();
            let ctx = ui.ctx().clone();
            widgets_ui.world_lookup = Some(rx);
            widgets_ui.world_error = None;
            std::thread::spawn(move || {
                let _ = tx.send(crate::services::world_clock::find(&query));
                ctx.request_repaint();
            });
        }
    }

    if widgets_ui.world_lookup.is_some() {
        g.note(ui, |ui| {
            ui.label(rich_medium(crate::i18n::ui("Looking up…"), 11.5, pal.text_secondary));
        });
    } else if let Some(error) = &widgets_ui.world_error {
        g.note(ui, |ui| {
            ui.label(rich_medium(error, 11.5, pal.danger));
        });
    }

    let mut remove = None;
    for (index, clock) in st.config.widgets.world_clocks.iter().enumerate() {
        g.custom(ui, |ui| {
            ui.push_id(("world_clock", index), |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::Label::new(rich_medium(&clock.label, 12.0, pal.text_primary))
                            .truncate(),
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
        });
    }
    if let Some(index) = remove {
        st.config.widgets.world_clocks.remove(index);
        st.config.save();
    }
}

fn draw_calendars(
    g: &mut Group<'_>,
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    widgets_ui: &mut WidgetsUi,
) {
    let theme = pal.theme_palette();
    let mut add = false;
    if let Some(receiver) = &widgets_ui.calendar_pick {
        let result = match receiver.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("File picker did not finish")),
        };
        if let Some(result) = result {
            widgets_ui.calendar_pick = None;
            match result {
                Ok(Some(path)) => {
                    widgets_ui.calendar_draft = path;
                    widgets_ui.calendar_error = None;
                    add = true;
                }
                Ok(None) => {}
                Err(error) => widgets_ui.calendar_error = Some(error.to_owned()),
            }
        }
    }

    let picking = widgets_ui.calendar_pick.is_some();
    let mut choose = false;
    g.row(
        ui,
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
                        &mut widgets_ui.calendar_draft,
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
        widgets_ui.calendar_pick = Some(rx);
        widgets_ui.calendar_error = None;
        std::thread::spawn(move || {
            let _ = tx.send(pick_calendar());
            ctx.request_repaint();
        });
    }

    if add {
        let source = widgets_ui.calendar_draft.trim().to_owned();
        if !source.is_empty() && !st.config.widgets.calendars.contains(&source) {
            st.config.widgets.calendars.push(source);
            widgets_ui.calendar_draft.clear();
            widgets_ui.calendar_error = None;
            st.config.save();
            crate::services::calendar::refresh_now();
        }
    }

    if let Some(error) = &widgets_ui.calendar_error {
        g.note(ui, |ui| {
            ui.label(rich_medium(error, 11.5, pal.danger));
        });
    }

    let mut remove = None;
    for (index, source) in st.config.widgets.calendars.iter().enumerate() {
        g.custom(ui, |ui| {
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

#[cfg(test)]
mod tests {
    use super::{calendar_name, drop_index};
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
}
