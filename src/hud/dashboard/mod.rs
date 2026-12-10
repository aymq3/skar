mod data;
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
}

impl DashboardUi {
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
        if st.config.widgets.layout.is_empty() {
            ui.add_space(46.0);
            return ui
                .vertical_centered(|ui| {
                    ui.label(rich_semibold(
                        "Your dashboard is empty",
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
                                card_ui.spacing_mut().item_spacing = vec2(5.0, 3.0);
                                changed |= self.card(&mut card_ui, kind, st, handle, pal, expanded);
                            }
                        }
                    });
                }
            });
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
            WidgetKind::WorldClock => return utility::world_clock(ui, pal, &mut st.config.widgets),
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
