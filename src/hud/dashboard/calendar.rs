use crate::hud::icons::Icon;
use crate::hud::widgets;
use crate::services::calendar::{first_shown_day, CalendarEvent, CalendarState};
use crate::theme::{font_medium, rich_medium, rich_semibold, ThemePalette};
use chrono::{Datelike, Days, Local, Months, NaiveDate};
use egui::{pos2, vec2, Align, Align2, Color32, Key, Label, Layout, Rect, ScrollArea, Sense, Ui};

pub(super) struct MonthView {
    pub month: NaiveDate,
    pub selected: NaiveDate,
}

impl MonthView {
    pub(super) fn new(today: NaiveDate) -> Self {
        Self {
            month: today.with_day(1).unwrap_or(today),
            selected: today,
        }
    }

    pub(super) fn draw(
        &mut self,
        ui: &mut Ui,
        pal: &ThemePalette,
        calendar: &CalendarState,
        us_date_format: bool,
    ) -> bool {
        let today = Local::now().date_naive();
        if !ui.ctx().wants_keyboard_input() {
            let (left, right) = ui.input(|i| {
                (
                    i.key_pressed(Key::ArrowLeft),
                    i.key_pressed(Key::ArrowRight),
                )
            });
            if left {
                if let Some(d) = self.selected.checked_sub_days(Days::new(1)) {
                    self.selected = d;
                    self.month = d.with_day(1).unwrap_or(d);
                }
            } else if right {
                if let Some(d) = self.selected.checked_add_days(Days::new(1)) {
                    self.selected = d;
                    self.month = d.with_day(1).unwrap_or(d);
                }
            }
        }

        let mut closed = false;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;

            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 20.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.label(rich_semibold(
                        self.month.format("%B %Y").to_string(),
                        13.0,
                        pal.text_primary,
                    ));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if widgets::icon_btn(
                            ui,
                            Icon::Close,
                            18.0,
                            pal.surface_hover,
                            pal.text_secondary,
                            "Back to widgets",
                        )
                        .clicked()
                        {
                            closed = true;
                        }
                        if widgets::icon_btn(
                            ui,
                            Icon::ChevronRight,
                            18.0,
                            pal.surface_hover,
                            pal.text_secondary,
                            "Next month",
                        )
                        .clicked()
                        {
                            (self.month, self.selected) =
                                shift_month(self.month, self.selected, 1);
                        }
                        if widgets::icon_btn(
                            ui,
                            Icon::Calendar,
                            18.0,
                            pal.surface_hover,
                            pal.text_secondary,
                            "Today",
                        )
                        .clicked()
                        {
                            self.month = today.with_day(1).unwrap_or(today);
                            self.selected = today;
                        }
                        if widgets::icon_btn(
                            ui,
                            Icon::ChevronLeft,
                            18.0,
                            pal.surface_hover,
                            pal.text_secondary,
                            "Previous month",
                        )
                        .clicked()
                        {
                            (self.month, self.selected) =
                                shift_month(self.month, self.selected, -1);
                        }
                    });
                },
            );

            ui.add_space(4.0);

            let body_h = (super::GRID_HEIGHT - 24.0).min(ui.available_height()).max(0.0);
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), body_h),
                Layout::left_to_right(Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    self.draw_grid(ui, pal, calendar, us_date_format, today, body_h);
                    ui.add_space(10.0);
                    self.draw_day_events(ui, pal, calendar, body_h);
                },
            );
        });

        closed
    }

    fn draw_grid(
        &mut self,
        ui: &mut Ui,
        pal: &ThemePalette,
        calendar: &CalendarState,
        us_date_format: bool,
        today: NaiveDate,
        height: f32,
    ) {
        const WEEKDAYS_MON: [&str; 7] = ["M", "T", "W", "T", "F", "S", "S"];
        const WEEKDAYS_SUN: [&str; 7] = ["S", "M", "T", "W", "T", "F", "S"];
        const CELL_W: f32 = 32.0;
        const CELL_H: f32 = 26.0;
        const GRID_W: f32 = CELL_W * 7.0;

        ui.allocate_ui_with_layout(
            vec2(GRID_W, height),
            Layout::top_down(Align::Min),
            |ui| {
                let initials = if us_date_format {
                    WEEKDAYS_SUN
                } else {
                    WEEKDAYS_MON
                };
                let (hdr_rect, _) = ui.allocate_exact_size(vec2(GRID_W, 16.0), Sense::hover());
                for (col, label) in initials.iter().enumerate() {
                    let x = hdr_rect.min.x + col as f32 * CELL_W + CELL_W * 0.5;
                    ui.painter().text(
                        pos2(x, hdr_rect.center().y),
                        Align2::CENTER_CENTER,
                        *label,
                        font_medium(10.0),
                        pal.text_secondary,
                    );
                }

                ui.add_space(2.0);

                let (grid_rect, _) =
                    ui.allocate_exact_size(vec2(GRID_W, 6.0 * CELL_H), Sense::hover());

                // Accumulate wheel delta per pointer hover so one notch (or flick) moves one month.
                if ui.rect_contains_pointer(grid_rect) {
                    let delta_y = ui.input(|i| i.raw_scroll_delta.y);
                    let scroll_id = ui.id().with("month_scroll");
                    let mut accum: f32 = ui.data(|d| d.get_temp(scroll_id)).unwrap_or(0.0);
                    if delta_y == 0.0 {
                        accum = 0.0;
                    } else {
                        accum += delta_y;
                        if accum >= 24.0 {
                            (self.month, self.selected) =
                                shift_month(self.month, self.selected, -1);
                            accum = 0.0;
                        } else if accum <= -24.0 {
                            (self.month, self.selected) =
                                shift_month(self.month, self.selected, 1);
                            accum = 0.0;
                        }
                    }
                    ui.data_mut(|d| d.insert_temp(scroll_id, accum));
                }

                let first = first_shown_day(self.month, us_date_format);
                for row in 0..6 {
                    for col in 0..7 {
                        let Some(day) = first.checked_add_days(Days::new((row * 7 + col) as u64))
                        else {
                            continue;
                        };
                        let cell_rect = Rect::from_min_size(
                            pos2(
                                grid_rect.min.x + col as f32 * CELL_W,
                                grid_rect.min.y + row as f32 * CELL_H,
                            ),
                            vec2(CELL_W, CELL_H),
                        );
                        let resp = ui.interact(
                            cell_rect,
                            ui.id().with(("cal_cell", row, col)),
                            Sense::click(),
                        );
                        if resp.clicked() {
                            self.selected = day;
                            if day.month() != self.month.month() || day.year() != self.month.year()
                            {
                                self.month = day.with_day(1).unwrap_or(day);
                            }
                        }

                        let is_selected = day == self.selected;
                        let is_today = day == today;
                        let in_month =
                            day.month() == self.month.month() && day.year() == self.month.year();
                        let has_events = !calendar.on(day).is_empty();
                        let painter = ui.painter();

                        if is_selected {
                            painter.rect_filled(cell_rect.shrink(1.0), 6.0, pal.surface_hover);
                        } else if resp.hovered() {
                            painter.rect_filled(
                                cell_rect.shrink(1.0),
                                6.0,
                                pal.surface_hover.gamma_multiply(0.5),
                            );
                        }

                        let num_center = pos2(cell_rect.center().x, cell_rect.top() + 10.5);
                        let text_col = if is_today {
                            painter.circle_filled(num_center, 9.0, pal.accent);
                            contrast_text(pal.accent)
                        } else if in_month {
                            pal.text_primary
                        } else {
                            pal.text_secondary.gamma_multiply(0.45)
                        };
                        painter.text(
                            num_center,
                            Align2::CENTER_CENTER,
                            day.day().to_string(),
                            font_medium(11.0),
                            text_col,
                        );

                        if has_events {
                            painter.circle_filled(
                                pos2(cell_rect.center().x, cell_rect.bottom() - 3.5),
                                1.8,
                                pal.accent,
                            );
                        }
                    }
                }
            },
        );
    }

    fn draw_day_events(
        &self,
        ui: &mut Ui,
        pal: &ThemePalette,
        calendar: &CalendarState,
        height: f32,
    ) {
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), height),
            Layout::top_down(Align::Min),
            |ui| {
                ui.label(rich_semibold(
                    self.selected.format("%A %-d %B").to_string(),
                    12.0,
                    pal.text_primary,
                ));
                ui.add_space(6.0);

                let events = calendar.on(self.selected);
                ScrollArea::vertical()
                    .id_salt("month_day_events")
                    .max_height(ui.available_height())
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if events.is_empty() {
                            ui.label(rich_medium(crate::i18n::ui("No events"), 11.0, pal.text_secondary));
                            return;
                        }
                        ui.spacing_mut().item_spacing.y = 6.0;
                        for (idx, event) in events.iter().enumerate() {
                            let row = ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.add(
                                    Label::new(rich_medium(&event.title, 11.5, pal.text_primary))
                                        .truncate(),
                                );
                                ui.label(rich_medium(
                                    event_time_range(event),
                                    10.0,
                                    pal.text_secondary,
                                ));
                            });
                            if !event.location.is_empty() {
                                ui.interact(
                                    row.response.rect,
                                    ui.id().with(("month_ev", idx)),
                                    Sense::hover(),
                                )
                                .on_hover_text(&event.location);
                            }
                        }
                    });
            },
        );
    }
}

pub(super) fn card(
    ui: &mut Ui,
    pal: &ThemePalette,
    calendar: &CalendarState,
    us_date_format: bool,
) {
    let now = Local::now().naive_local();
    let today = now.date();
    ui.label(rich_semibold(
        format_card_today(today, us_date_format),
        12.0,
        pal.text_primary,
    ));

    let upcoming = calendar.upcoming(now, 3);
    if upcoming.is_empty() {
        ui.add_space(4.0);
        ui.label(rich_medium(crate::i18n::ui("Nothing coming up"), 11.0, pal.text_secondary));
        return;
    }

    for (idx, (day, event)) in upcoming.iter().enumerate() {
        let row = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(rich_medium(
                upcoming_day_label(*day, event, today),
                11.0,
                pal.text_secondary,
            ));
            ui.add(Label::new(rich_medium(&event.title, 11.0, pal.text_primary)).truncate());
        });
        ui.interact(
            row.response.rect,
            ui.id().with(("cal_card_row", idx)),
            Sense::hover(),
        )
        .on_hover_text(event_hover_text(event));
    }
}

fn format_card_today(today: NaiveDate, us_date_format: bool) -> String {
    let fmt = if us_date_format {
        "%a, %b %-d"
    } else {
        "%a %-d %b"
    };
    today.format(fmt).to_string()
}

fn upcoming_day_label(day: NaiveDate, event: &CalendarEvent, today: NaiveDate) -> String {
    if day > today {
        if (day - today).num_days() <= 6 {
            day.format("%a").to_string()
        } else {
            day.format("%-d %b").to_string()
        }
    } else if event.all_day {
        "Today".to_string()
    } else {
        event.start.format("%H:%M").to_string()
    }
}

fn event_time_range(event: &CalendarEvent) -> String {
    if event.all_day {
        "All day".to_string()
    } else if event.end > event.start {
        format!(
            "{} – {}",
            event.start.format("%H:%M"),
            event.end.format("%H:%M")
        )
    } else {
        event.start.format("%H:%M").to_string()
    }
}

fn event_hover_text(event: &CalendarEvent) -> String {
    let time = event_time_range(event);
    if event.location.is_empty() {
        format!("{}\n{time}", event.title)
    } else {
        format!("{}\n{time}\n{}", event.title, event.location)
    }
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let next = if month == 12 {
        year.checked_add(1)
            .and_then(|y| NaiveDate::from_ymd_opt(y, 1, 1))
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
    };
    next.and_then(|d| d.pred_opt()).map_or(31, |d| d.day())
}

fn shift_month(month: NaiveDate, selected: NaiveDate, delta: i32) -> (NaiveDate, NaiveDate) {
    let base = month.with_day(1).unwrap_or(month);
    let shifted = if delta >= 0 {
        base.checked_add_months(Months::new(delta as u32))
    } else {
        base.checked_sub_months(Months::new(delta.unsigned_abs()))
    };
    let Some(new_month) = shifted else {
        return (month, selected);
    };
    let max_day = days_in_month(new_month.year(), new_month.month());
    let new_selected = NaiveDate::from_ymd_opt(
        new_month.year(),
        new_month.month(),
        selected.day().min(max_day),
    )
    .unwrap_or(new_month);
    (new_month, new_selected)
}

fn contrast_text(bg: Color32) -> Color32 {
    let luma = 0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32;
    if luma > 160.0 {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{CustomThemeColors, PastelPalette, ThemeKind};
    use chrono::NaiveTime;
    use egui::{Event, PointerButton, Pos2, Shape};

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn event(title: &str, start: (i32, u32, u32, u32, u32), end: (i32, u32, u32, u32, u32), all_day: bool) -> CalendarEvent {
        let s = d(start.0, start.1, start.2).and_time(NaiveTime::from_hms_opt(start.3, start.4, 0).unwrap());
        let e = d(end.0, end.1, end.2).and_time(NaiveTime::from_hms_opt(end.3, end.4, 0).unwrap());
        CalendarEvent {
            title: title.to_string(),
            location: String::new(),
            start: s,
            end: e,
            all_day,
        }
    }

    #[test]
    fn shift_month_clamps_and_never_panics() {
        let (m, s) = shift_month(d(2026, 1, 1), d(2026, 1, 31), 1);
        assert_eq!(m, d(2026, 2, 1));
        assert_eq!(s, d(2026, 2, 28));

        let (m, s) = shift_month(d(2024, 1, 1), d(2024, 1, 31), 1);
        assert_eq!(m, d(2024, 2, 1));
        assert_eq!(s, d(2024, 2, 29));

        let (m, s) = shift_month(d(2026, 1, 1), d(2026, 1, 15), -1);
        assert_eq!(m, d(2025, 12, 1));
        assert_eq!(s, d(2025, 12, 15));

        // Boundary dates must not panic.
        let _ = shift_month(NaiveDate::MIN, NaiveDate::MIN, -1);
        let _ = shift_month(NaiveDate::MAX, NaiveDate::MAX, 1);
    }

    #[test]
    fn time_range_and_upcoming_labels() {
        let timed = event("Standup", (2026, 12, 15, 9, 30), (2026, 12, 15, 10, 0), false);
        assert_eq!(event_time_range(&timed), "09:30 – 10:00");

        let point = event("Ping", (2026, 12, 15, 14, 0), (2026, 12, 15, 14, 0), false);
        assert_eq!(event_time_range(&point), "14:00");

        let all_day = event("Holiday", (2026, 12, 15, 0, 0), (2026, 12, 16, 0, 0), true);
        assert_eq!(event_time_range(&all_day), "All day");

        let today = d(2026, 12, 15);
        assert_eq!(upcoming_day_label(today, &timed, today), "09:30");
        assert_eq!(upcoming_day_label(today, &all_day, today), "Today");
        assert_eq!(upcoming_day_label(d(2026, 12, 17), &timed, today), "Thu");
        assert_eq!(upcoming_day_label(d(2026, 12, 21), &timed, today), "Mon");
        assert_eq!(upcoming_day_label(d(2026, 12, 22), &timed, today), "22 Dec");
    }

    #[test]
    fn headless_month_view_click_and_bounds() {
        let ctx = egui::Context::default();
        crate::install_modern_fonts(&ctx);
        let pal = ThemePalette::from_config(
            ThemeKind::Black,
            PastelPalette::Lavender,
            &CustomThemeColors::default(),
        );
        let calendar = CalendarState::default();
        let mut view = MonthView::new(d(2026, 12, 15));

        let mut run_frame = |events: Vec<Event>| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(404.0, 250.0))),
                events,
                ..Default::default()
            };
            ctx.run(input, |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| {
                        view.draw(ui, &pal, &calendar, false);
                    });
            })
        };

        let out = run_frame(vec![]);
        for clipped in &out.shapes {
            let max_y = clipped.shape.visual_bounding_rect().max.y;
            assert!(
                max_y <= super::super::GRID_HEIGHT,
                "shape drawn below {} pt height: {max_y}",
                super::super::GRID_HEIGHT
            );
        }

        let target = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == "20" => {
                    Some(Rect::from_min_size(t.pos, t.galley.size()).center())
                }
                _ => None,
            })
            .expect("day 20 should be drawn");

        run_frame(vec![
            Event::PointerMoved(target),
            Event::PointerButton {
                pos: target,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ]);
        run_frame(vec![Event::PointerButton {
            pos: target,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }]);

        assert_eq!(view.selected, d(2026, 12, 20));
    }
}
