use crate::hud::icons::Icon;
use crate::hud::widgets;
use crate::state::SharedState;
use crate::theme::ThemePalette;
use egui::{Color32, RichText, ScrollArea, Ui};

pub fn draw_notifications_tab(ui: &mut Ui, st: &mut SharedState, pal: &ThemePalette) {
    st.unread_notifications = 0;

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("ALERTS · {}", st.notifications.len()))
                .size(9.5)
                .strong()
                .color(pal.text_secondary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !st.notifications.is_empty()
                && widgets::icon_btn(
                    ui,
                    Icon::Close,
                    20.0,
                    pal.surface_hover,
                    pal.text_secondary,
                    "Clear all",
                )
                .clicked()
            {
                st.notifications.clear();
            }
            if st.config.dnd_enabled {
                ui.label(
                    RichText::new("DND")
                        .size(9.5)
                        .strong()
                        .color(pal.danger),
                );
            }
        });
    });

    ui.add_space(5.0);

    if st.notifications.is_empty() {
        ui.add_space(36.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new("All caught up")
                    .size(12.5)
                    .strong()
                    .color(pal.text_primary),
            );
            ui.label(
                RichText::new("OS notifications & reminders appear here")
                    .size(10.5)
                    .color(pal.text_secondary),
            );
        });
        return;
    }

    let mut remove_idx = None;
    ScrollArea::vertical()
        .max_height(132.0)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (idx, n) in st.notifications.iter().enumerate() {
                widgets::glass_card(ui, pal, 7.0, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&n.app_name)
                                .size(9.5)
                                .strong()
                                .color(if n.is_urgent { pal.danger } else { pal.accent }),
                        );
                        ui.label(
                            RichText::new(&n.title)
                                .size(11.0)
                                .strong()
                                .color(pal.text_primary),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if widgets::icon_btn(
                                ui,
                                Icon::Close,
                                16.0,
                                Color32::TRANSPARENT,
                                pal.text_secondary,
                                "Dismiss",
                            )
                            .clicked()
                            {
                                remove_idx = Some(idx);
                            }
                            ui.label(
                                RichText::new(n.timestamp.format("%H:%M").to_string())
                                    .size(9.0)
                                    .color(pal.text_secondary),
                            );
                        });
                    });
                    if !n.body.is_empty() {
                        ui.label(RichText::new(&n.body).size(10.0).color(pal.text_secondary));
                    }
                });
                ui.add_space(4.0);
            }
        });

    if let Some(i) = remove_idx {
        st.notifications.remove(i);
    }
}
