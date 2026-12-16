mod calendar;
mod data;
mod meters;
mod system;
mod utility;

use super::widgets;
use crate::config::WidgetKind;
use crate::state::{AppStateHandle, SharedState};
use crate::theme::{rich_semibold, ThemePalette};
use egui::{vec2, Align, Layout, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder};

pub(super) const PANEL_HEIGHT: f32 = 262.0;
const CARD_HEIGHT: f32 = 98.0;
const CARD_GAP: f32 = 8.0;
const GRID_HEIGHT: f32 = 2.0 * CARD_HEIGHT + CARD_GAP;

#[derive(Default)]
pub(super) struct DashboardUi {
    calculator: utility::Calculator,
    photos: data::Photos,
    ping: system::PingState,
    month: Option<calendar::MonthView>,
}

impl DashboardUi {
    pub fn open_month(&mut self) {
        self.month = Some(calendar::MonthView::new(chrono::Local::now().date_naive()));
        crate::services::calendar::refresh_if_stale();
    }

    pub fn close_month(&mut self) {
        self.month = None;
    }

    pub fn poll(&mut self, ctx: &egui::Context, config: &mut crate::config::AppConfig) {
        if self.photos.poll(ctx, &mut config.widgets) {
            config.save();
        }
    }

    pub fn draw(
        &mut self,
        ui: &mut Ui,
        st: &mut SharedState,
        handle: &AppStateHandle,
        pal: &ThemePalette,
        expanded: bool,
    ) -> bool {
        if let Some(month_view) = &mut self.month {
            if month_view.draw(ui, pal, &st.calendar, st.config.us_date_format) {
                self.close_month();
            }
            return false;
        }
        if st.config.widgets.layout.is_empty() {
            ui.add_space(46.0);
            return ui
                .vertical_centered(|ui| {
                    ui.label(rich_semibold(
                        crate::i18n::ui("Your dashboard is empty"),
                        15.0,
                        pal.text_primary,
                    ));
                    ui.add_space(8.0);
                    widgets::pill_button(
                        ui,
                        "Open Widgets Settings",
                        pal.accent_soft,
                        pal.text_primary,
                        pal,
                    )
                    .clicked()
                })
                .inner;
        }
        if self.grid(ui, st, handle, pal, expanded) {
            st.config.save();
        }
        false
    }

    fn grid(
        &mut self,
        ui: &mut Ui,
        st: &mut SharedState,
        handle: &AppStateHandle,
        pal: &ThemePalette,
        expanded: bool,
    ) -> bool {
        let layout = st.config.widgets.layout.clone();
        let mut changed = false;
        let mut open_calendar = false;
        ScrollArea::vertical()
            .id_salt("widget_grid")
            .max_height(GRID_HEIGHT)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = CARD_GAP;
                let width = (ui.available_width() - CARD_GAP) / 2.0;
                for row in layout.chunks(2) {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = CARD_GAP;
                        for &kind in row {
                            let (rect, _) =
                                ui.allocate_exact_size(vec2(width, CARD_HEIGHT), Sense::hover());
                            let painter = ui.painter();
                            painter.rect_filled(rect, 14, pal.surface);
                            painter.rect_stroke(
                                rect,
                                14,
                                Stroke::new(1.0_f32, pal.card_border),
                                StrokeKind::Inside,
                            );

                            let opens_calendar =
                                matches!(kind, WidgetKind::Calendar | WidgetKind::Clock);
                            if opens_calendar
                                && ui
                                    .interact(
                                        rect,
                                        ui.id().with(("open_cal", kind)),
                                        Sense::click(),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                            {
                                open_calendar = true;
                            }

                            let inner = rect.shrink(8.0);
                            let clip = ui.clip_rect().intersect(inner);
                            if clip.is_positive() {
                                let mut card_ui = ui.new_child(
                                    UiBuilder::new()
                                        .id_salt(kind)
                                        .max_rect(inner)
                                        .layout(Layout::top_down(Align::Min)),
                                );
                                card_ui.set_clip_rect(clip);
                                // Selectable text would take the clicks that open the calendar.
                                card_ui.style_mut().interaction.selectable_labels =
                                    !opens_calendar;
                                card_ui.spacing_mut().item_spacing = vec2(5.0, 3.0);
                                changed |= self.card(&mut card_ui, kind, st, handle, pal, expanded);
                            }
                        }
                    });
                }
            });
        if open_calendar {
            self.open_month();
        }
        changed
    }

    fn card(
        &mut self,
        ui: &mut Ui,
        kind: WidgetKind,
        st: &mut SharedState,
        handle: &AppStateHandle,
        pal: &ThemePalette,
        expanded: bool,
    ) -> bool {
        match kind {
            WidgetKind::Performance => system::performance(ui, st, pal),
            WidgetKind::Calculator => utility::calculator(ui, pal, &mut self.calculator),
            WidgetKind::Ping => system::ping(
                ui,
                &mut self.ping,
                pal,
                st.config.widgets.ping_target,
                expanded,
            ),
            WidgetKind::FocusTimer => system::focus(ui, st, pal),
            WidgetKind::CallTimer => system::timer(ui, st, pal),
            WidgetKind::Clock => utility::clock(ui, pal, st.config.us_date_format),
            WidgetKind::WorldClock => meters::world_clock(ui, pal, &st.config.widgets.world_clocks),
            WidgetKind::Calendar => calendar::card(ui, pal, &st.calendar, st.config.us_date_format),
            WidgetKind::Disks => meters::disks(ui, pal, &st.perf.disks),
            WidgetKind::Network => meters::network(ui, pal, &st.perf),
            WidgetKind::Timer => meters::timer(ui, pal, &mut st.countdown),
            WidgetKind::Todo => return utility::todo(ui, pal, &mut st.config.widgets),
            WidgetKind::Photos => {
                return data::photos(ui, pal, &mut st.config.widgets, &mut self.photos)
            }
            WidgetKind::Weather => {
                data::weather(ui, pal, &st.weather, st.config.weather_fahrenheit, handle)
            }
            WidgetKind::Batteries => data::batteries(ui, pal, st.battery),
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;
    use egui::{Event, PointerButton, Pos2, Rect, Shape};
    use std::sync::{Arc, Mutex};

    #[test]
    fn clicking_the_clock_text_opens_the_month_view() {
        let ctx = egui::Context::default();
        crate::install_modern_fonts(&ctx);
        let mut config = AppConfig::default();
        config.widgets.layout = vec![WidgetKind::Clock];
        let pal =
            ThemePalette::from_config(config.theme, config.pastel_palette, &config.custom_theme);
        let state = Arc::new(Mutex::new(SharedState::new(config)));
        let mut dashboard = DashboardUi::default();
        let mut frame = |events: Vec<Event>| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(420.0, 260.0))),
                events,
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let mut st = state.lock().unwrap();
                    dashboard.draw(ui, &mut st, &state, &pal, true);
                });
            });
            let title = out.shapes.iter().find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == "Local clock" => {
                    Some(Rect::from_min_size(t.pos, t.galley.size()).center())
                }
                _ => None,
            });
            (title, dashboard.month.is_some())
        };
        frame(vec![]);
        let pos = frame(vec![]).0.expect("the clock should be drawn");
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(vec![Event::PointerMoved(pos), button(true)]);
        assert!(frame(vec![button(false)]).1);
    }
}
