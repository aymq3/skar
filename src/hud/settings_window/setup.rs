//! First-run setup: a few pages in the Settings window, shown until `setup_done`.

use super::help::HelpUi;
use super::layout::*;
use super::{look, position};
use crate::config::{EnabledTabs, ThemeKind};
use crate::hud::icons::{paint_icon, Icon};
use crate::hud::widgets;
use crate::state::{HudTab, SharedState};
use crate::theme::{font_medium, rich_semibold};
use egui::{
    Align, Align2, Color32, CornerRadius, Layout, Pos2, Rect, RichText, Sense, Stroke, StrokeKind,
    Ui, Vec2,
};
use crate::i18n::t;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Step {
    Place,
    Theme,
    Tabs,
    #[cfg(target_os = "linux")]
    Tools,
}

const STEPS: &[Step] = &[
    Step::Place,
    Step::Theme,
    Step::Tabs,
    #[cfg(target_os = "linux")]
    Step::Tools,
];

/// The height of the row with the dots and buttons.
pub(super) const FOOTER: f32 = 44.0;

type TabFlag = fn(&mut EnabledTabs) -> &mut bool;

const TABS: [(HudTab, Icon, TabFlag); 9] = [
    (HudTab::Media, Icon::Music, |t| &mut t.media),
    (HudTab::Controls, Icon::Controls, |t| &mut t.controls),
    (HudTab::Shelf, Icon::Folder, |t| &mut t.shelf),
    (HudTab::Clipboard, Icon::Clipboard, |t| &mut t.clipboard),
    (HudTab::Widgets, Icon::Dashboard, |t| &mut t.widgets),
    (HudTab::Downloads, Icon::Download, |t| &mut t.downloads),
    (HudTab::Recording, Icon::Video, |t| &mut t.recording),
    (HudTab::Agents, Icon::Terminal, |t| &mut t.agents),
    (HudTab::Notifications, Icon::Bell, |t| &mut t.notifications),
];

#[derive(Default)]
pub(super) struct Setup {
    step: usize,
}

impl Setup {
    /// Draws the current step; true once the user has finished.
    pub(super) fn draw(
        &mut self,
        ui: &mut Ui,
        st: &mut SharedState,
        help: &mut HelpUi,
        pal: &SettingsPalette,
    ) -> bool {
        let full = ui.available_rect_before_wrap();
        let width = full.width().min(560.0);
        let body = Rect::from_min_max(
            Pos2::new(full.center().x - width * 0.5, full.min.y + 16.0),
            Pos2::new(full.center().x + width * 0.5, full.max.y - FOOTER),
        );
        let step = STEPS[self.step];
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            let (title, note) = match step {
                Step::Place => (t!("setup.place"), t!("setup.place_note")),
                Step::Theme => (t!("setup.theme"), t!("setup.theme_note")),
                Step::Tabs => (t!("setup.tabs"), t!("setup.tabs_note")),
                #[cfg(target_os = "linux")]
                Step::Tools => (t!("setup.tools"), t!("setup.tools_note")),
            };
            ui.label(rich_semibold(title, 22.0, pal.text_primary));
            ui.add_space(2.0);
            ui.label(RichText::new(&*note).size(12.5).color(pal.text_secondary));
            ui.add_space(18.0);
            egui::ScrollArea::vertical()
                .id_salt(("setup", self.step))
                .auto_shrink([false, false])
                .show(ui, |ui| match step {
                    Step::Place => place(ui, st, pal),
                    Step::Theme => {
                        // Custom needs its color pickers, which are in Settings.
                        let themes: Vec<_> = ThemeKind::ALL
                            .into_iter()
                            .filter(|theme| *theme != ThemeKind::Custom)
                            .collect();
                        if let Some(theme) = look::theme_grid(ui, st, pal, &themes, 3) {
                            st.config.theme = theme;
                            st.style_dirty = true;
                            st.config.save();
                        }
                    }
                    Step::Tabs => tabs(ui, st, pal),
                    #[cfg(target_os = "linux")]
                    Step::Tools => {
                        group(ui, pal, None, None, |g, ui| help.draw_tools(ui, g, st, pal));
                    }
                });
        });
        #[cfg(not(target_os = "linux"))]
        let _ = help;

        let footer = Rect::from_min_max(
            Pos2::new(body.min.x, full.max.y - FOOTER),
            Pos2::new(body.max.x, full.max.y),
        );
        self.footer(ui, footer, pal)
    }

    fn footer(&mut self, ui: &mut Ui, rect: Rect, pal: &SettingsPalette) -> bool {
        for i in 0..STEPS.len() {
            let x = rect.center().x + (i as f32 - (STEPS.len() - 1) as f32 * 0.5) * 14.0;
            let color = if i == self.step {
                pal.accent
            } else {
                pal.outer_border
            };
            ui.painter()
                .circle_filled(Pos2::new(x, rect.center().y), 3.0, color);
        }
        let last = self.step + 1 == STEPS.len();
        let mut done = false;
        let mut row = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        if self.step > 0
            && widgets::icon_btn(
                &mut row,
                Icon::ChevronLeft,
                30.0,
                pal.hover,
                pal.text_primary,
                &t!("setup.back"),
            )
            .clicked()
        {
            self.step -= 1;
        }
        row.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (icon, tip) = if last {
                (Icon::Check, t!("setup.finish"))
            } else {
                (Icon::ChevronRight, t!("setup.next"))
            };
            if widgets::icon_btn(ui, icon, 30.0, pal.accent, Color32::WHITE, &tip).clicked() {
                if last {
                    done = true;
                } else {
                    self.step += 1;
                }
            }
        });
        done
    }
}

fn place(ui: &mut Ui, st: &mut SharedState, pal: &SettingsPalette) {
    group(ui, pal, None, None, |g, ui| {
        g.custom(ui, |ui| {
            position::placement_picker(ui, st, pal);
        });
        g.row(ui, "shape", &t!("setup.shape"), None, |ui| {
            shape_control(ui, st, pal);
        });
    });
}

pub(super) fn tabs(ui: &mut Ui, st: &mut SharedState, pal: &SettingsPalette) {
    if tab_grid(ui, &mut st.config.enabled_tabs, pal) {
        st.config.save();
    }
}

fn tab_grid(ui: &mut Ui, tabs: &mut EnabledTabs, pal: &SettingsPalette) -> bool {
    const GAP: f32 = 10.0;
    let width = (ui.available_width() - GAP * 2.0) / 3.0;
    let mut changed = false;
    ui.spacing_mut().item_spacing = Vec2::splat(GAP);
    for row in TABS.chunks(3) {
        ui.horizontal(|ui| {
            for (tab, icon, flag) in row {
                let on = flag(tabs);
                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::new(width, 78.0), Sense::click());
                if resp.clicked() {
                    *on = !*on;
                    changed = true;
                }
                let label = tab.label();
                resp.widget_info(|| {
                    egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *on, &*label)
                });
                let fill = if resp.hovered() {
                    pal.hover
                } else {
                    pal.sidebar_bg
                };
                let color = if *on { pal.text_primary } else { pal.text_secondary };
                let p = ui.painter();
                p.rect_filled(rect, CornerRadius::same(10), fill);
                let stroke = if *on {
                    Stroke::new(1.5_f32, pal.accent)
                } else {
                    Stroke::new(1.0_f32, pal.outer_border)
                };
                p.rect_stroke(rect, CornerRadius::same(10), stroke, StrokeKind::Inside);
                if *on {
                    paint_icon(p, Icon::Check, rect.right_top() + Vec2::new(-14.0, 14.0), 12.0, pal.accent);
                }
                paint_icon(p, *icon, rect.center() - Vec2::new(0.0, 10.0), 18.0, color);
                p.text(
                    rect.center() + Vec2::new(0.0, 20.0),
                    Align2::CENTER_CENTER,
                    &*label,
                    font_medium(11.5),
                    color,
                );
            }
        });
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;

    #[test]
    fn clipboard_and_recording_can_be_hidden_and_restored_by_click() {
        use egui::{Event, PointerButton, RawInput};
        let ctx = egui::Context::default();
        crate::install_modern_fonts(&ctx);
        let pal = SettingsPalette::from_light(false);
        let mut tabs = EnabledTabs::default();
        let frame = |tabs: &mut EnabledTabs, events| {
            let mut changed = false;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(500., 360.))),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    changed |= tab_grid(ui, tabs, &pal);
                });
            });
            changed
        };
        frame(&mut tabs, vec![]);
        for enabled in [false, true] {
            for (tab, y) in [(HudTab::Clipboard, 135.), (HudTab::Recording, 223.)] {
                let pos = Pos2::new(80., y);
                let button = |pressed| Event::PointerButton {
                    pos, button: PointerButton::Primary, pressed, modifiers: Default::default(),
                };
                frame(&mut tabs, vec![Event::PointerMoved(pos), button(true)]);
                assert!(frame(&mut tabs, vec![button(false)]));
                tabs = serde_json::from_str(&serde_json::to_string(&tabs).unwrap()).unwrap();
                assert_eq!(tabs.is_enabled(tab), enabled);
            }
            assert_eq!(tabs.enabled_count(), if enabled { 9 } else { 7 });
        }
    }

    #[test]
    fn every_step_draws_and_the_tab_list_is_complete() {
        for step in 0..STEPS.len() {
            let mut st = SharedState::new(AppConfig::default());
            let ctx = egui::Context::default();
            crate::install_modern_fonts(&ctx);
            let pal = SettingsPalette::from_light(step % 2 == 0);
            let mut setup = Setup { step };
            let mut help = HelpUi::default();
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    assert!(!setup.draw(ui, &mut st, &mut help, &pal));
                });
            });
            assert!(!out.shapes.is_empty());
            assert_eq!(setup.step, step);
        }
        let mut tabs = EnabledTabs::default();
        for (_, _, flag) in TABS {
            *flag(&mut tabs) = false;
        }
        assert_eq!(tabs.enabled_count(), 0);
    }
}
