use crate::hud::icons::Icon;
use crate::hud::widgets;
use crate::platform::NotificationEntry;
use crate::state::SharedState;
use crate::theme::ThemePalette;
use egui::{
    Color32, ColorImage, CornerRadius, RichText, ScrollArea, Sense, TextureHandle, TextureOptions,
    Ui, UiBuilder, Vec2,
};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Default)]
struct SwipeState {
    offset_x: f32,
    last_drag_dx: f32,
    dismissing_dir: Option<f32>,
}

enum RowAction {
    Dismiss(u64),
    OpenAndDismiss {
        id: u64,
        desktop_entry: Option<String>,
    },
}

pub fn draw_notifications_tab(ui: &mut Ui, st: &mut SharedState, pal: &ThemePalette) {
    let now = Instant::now();
    let timer_id = ui.id().with("notifications_visible_timer");
    let first_seen = ui.data_mut(|d| {
        let prev: Option<(Instant, Instant)> = d.get_temp(timer_id);
        let first = match prev {
            Some((first, last)) if now.duration_since(last) <= Duration::from_millis(400) => {
                first
            }
            _ => now,
        };
        d.insert_temp(timer_id, (first, now));
        first
    });
    if st.unread_notifications > 0 {
        let elapsed = now.duration_since(first_seen);
        if elapsed >= Duration::from_secs(1) {
            st.unread_notifications = 0;
        } else {
            ui.ctx()
                .request_repaint_after(Duration::from_secs(1) - elapsed);
        }
    }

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
            let dnd_color = if st.config.dnd_enabled {
                pal.danger
            } else {
                pal.text_secondary.gamma_multiply(0.6)
            };
            if ui
                .add(
                    egui::Label::new(RichText::new("DND").size(9.5).strong().color(dnd_color))
                        .sense(Sense::click()),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(if st.config.dnd_enabled {
                    "Do Not Disturb is on (click to turn off)"
                } else {
                    "Turn on Do Not Disturb"
                })
                .clicked()
            {
                st.set_dnd(!st.config.dnd_enabled);
                st.config.save();
            }
        });
    });

    ui.add_space(5.0);

    if st.notifications.is_empty() {
        ui.add_space(36.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(crate::i18n::ui("All caught up"))
                    .size(12.5)
                    .strong()
                    .color(pal.text_primary),
            );
            ui.label(
                RichText::new(crate::i18n::ui("OS notifications & reminders appear here"))
                    .size(10.5)
                    .color(pal.text_secondary),
            );
        });
        return;
    }

    let icons = sync_icon_cache(ui, &st.notifications);
    let reduce_motion = st.config.reduce_motion;
    let groups = group_consecutive(&st.notifications);

    let mut dismiss_ids: Vec<u64> = Vec::new();
    let mut open_entry: Option<(u64, Option<String>)> = None;

    ScrollArea::vertical()
        .max_height(132.0)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for group in groups {
                if group.len() == 1 {
                    if let Some(act) =
                        draw_notification_row(ui, group[0], icons.get(&group[0].id), pal, reduce_motion)
                    {
                        match act {
                            RowAction::Dismiss(id) => dismiss_ids.push(id),
                            RowAction::OpenAndDismiss { id, desktop_entry } => {
                                open_entry = Some((id, desktop_entry));
                            }
                        }
                    }
                    ui.add_space(4.0);
                    continue;
                }

                let app_name = &group[0].app_name;
                let group_key = ui.id().with(("notif_group_expanded", app_name.as_str()));
                let mut expanded: bool = ui.data(|d| d.get_temp(group_key).unwrap_or(false));
                let any_urgent = group.iter().any(|n| n.is_urgent);

                let header_resp = widgets::glass_card(ui, pal, 7.0, |ui| {
                    ui.horizontal(|ui| {
                        if let Some(tex) = icons.get(&group[0].id) {
                            ui.add(
                                egui::Image::new((tex.id(), Vec2::splat(20.0)))
                                    .corner_radius(CornerRadius::same(4)),
                            );
                        }
                        ui.label(
                            RichText::new(app_name)
                                .size(9.5)
                                .strong()
                                .color(if any_urgent { pal.danger } else { pal.accent }),
                        );
                        egui::Frame::new()
                            .fill(pal.surface_hover)
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(egui::Margin::symmetric(5, 1))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(group.len().to_string())
                                        .size(9.0)
                                        .strong()
                                        .color(pal.text_primary),
                                );
                            });
                        let preview_w = (ui.available_width() - 42.0).max(20.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(preview_w, 16.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&group[0].title)
                                            .size(10.5)
                                            .color(pal.text_secondary),
                                    )
                                    .truncate(),
                                );
                            },
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if widgets::icon_btn(
                                ui,
                                Icon::Close,
                                16.0,
                                Color32::TRANSPARENT,
                                pal.text_secondary,
                                "Dismiss group",
                            )
                            .clicked()
                            {
                                dismiss_ids.extend(group.iter().map(|n| n.id));
                            }
                            if expanded {
                                crate::hud::icons::paint_icon(
                                    ui.painter(),
                                    Icon::ChevronUp,
                                    ui.cursor().min + Vec2::new(6.0, 8.0),
                                    11.0,
                                    pal.text_secondary,
                                );
                                ui.add_space(12.0);
                            }
                        });
                    });
                });

                let toggle_resp = ui
                    .interact(
                        header_resp.response.rect,
                        group_key.with("click"),
                        Sense::click(),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(if expanded {
                        "Collapse notifications"
                    } else {
                        "Expand notifications"
                    });
                if toggle_resp.clicked() {
                    expanded = !expanded;
                    ui.data_mut(|d| d.insert_temp(group_key, expanded));
                }
                ui.add_space(4.0);

                if expanded {
                    ui.indent(group_key.with("items"), |ui| {
                        for n in &group {
                            if let Some(act) = draw_notification_row(
                                ui,
                                n,
                                icons.get(&n.id),
                                pal,
                                reduce_motion,
                            ) {
                                match act {
                                    RowAction::Dismiss(id) => dismiss_ids.push(id),
                                    RowAction::OpenAndDismiss { id, desktop_entry } => {
                                        open_entry = Some((id, desktop_entry));
                                    }
                                }
                            }
                            ui.add_space(4.0);
                        }
                    });
                }
            }
        });

    if let Some((id, desktop_entry)) = open_entry {
        if let Some(ref entry) = desktop_entry {
            open_notification_app(entry);
        }
        dismiss_ids.push(id);
    }

    if !dismiss_ids.is_empty() {
        let remove_set: HashSet<u64> = dismiss_ids.into_iter().collect();
        st.notifications.retain(|n| !remove_set.contains(&n.id));
    }
}

fn sync_icon_cache(ui: &Ui, notifications: &[NotificationEntry]) -> HashMap<u64, TextureHandle> {
    let cache_id = ui.id().with("notif_icon_cache");
    let active_ids: HashSet<u64> = notifications.iter().map(|n| n.id).collect();
    ui.data_mut(|d| {
        let mut cache: HashMap<u64, TextureHandle> = d.get_temp(cache_id).unwrap_or_default();
        cache.retain(|id, _| active_ids.contains(id));
        for n in notifications {
            if cache.contains_key(&n.id) {
                continue;
            }
            if let Some((w, h, ref rgba)) = n.icon_rgba {
                if w > 0 && h > 0 && rgba.len() == (w as usize) * (h as usize) * 4 {
                    let ci = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba);
                    let tex = ui.ctx().load_texture(
                        format!("notif-icon-{}", n.id),
                        ci,
                        TextureOptions::LINEAR,
                    );
                    cache.insert(n.id, tex);
                }
            }
        }
        d.insert_temp(cache_id, cache.clone());
        cache
    })
}

fn group_consecutive<'a>(notifications: &'a [NotificationEntry]) -> Vec<Vec<&'a NotificationEntry>> {
    let mut groups: Vec<Vec<&'a NotificationEntry>> = Vec::new();
    for n in notifications {
        if let Some(last) = groups.last_mut() {
            if last[0].app_name == n.app_name {
                last.push(n);
                continue;
            }
        }
        groups.push(vec![n]);
    }
    groups
}

fn draw_notification_row(
    ui: &mut Ui,
    n: &NotificationEntry,
    icon_tex: Option<&TextureHandle>,
    pal: &ThemePalette,
    reduce_motion: bool,
) -> Option<RowAction> {
    let swipe_id = ui.id().with(("notif_swipe", n.id));
    let mut swipe: SwipeState = ui.data(|d| d.get_temp(swipe_id).unwrap_or_default());

    let avail_rect = ui.available_rect_before_wrap();
    let card_w = avail_rect.width().max(60.0);

    if let Some(dir) = swipe.dismissing_dir {
        if reduce_motion {
            ui.data_mut(|d| d.remove::<SwipeState>(swipe_id));
            return Some(RowAction::Dismiss(n.id));
        }
        let dt = ui.input(|i| i.stable_dt.min(0.05));
        swipe.offset_x += dir * card_w * 4.5 * dt;
        ui.ctx().request_repaint();
        if swipe.offset_x.abs() >= card_w {
            ui.data_mut(|d| d.remove::<SwipeState>(swipe_id));
            return Some(RowAction::Dismiss(n.id));
        }
    }

    let mut shifted_rect = avail_rect;
    shifted_rect.min.x += swipe.offset_x;
    shifted_rect.max.x += swipe.offset_x;

    let mut close_clicked = false;
    let inner = ui.scope_builder(UiBuilder::new().max_rect(shifted_rect), |ui| {
        widgets::glass_card(ui, pal, 7.0, |ui| {
            ui.horizontal(|ui| {
                if let Some(tex) = icon_tex {
                    ui.add(
                        egui::Image::new((tex.id(), Vec2::splat(24.0)))
                            .corner_radius(CornerRadius::same(5)),
                    );
                }
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&n.app_name)
                                .size(9.5)
                                .strong()
                                .color(if n.is_urgent { pal.danger } else { pal.accent }),
                        );
                        let time_str = n.timestamp.format("%H:%M").to_string();
                        let time_w = ui
                            .painter()
                            .layout_no_wrap(
                                time_str.clone(),
                                egui::FontId::proportional(9.0),
                                pal.text_secondary,
                            )
                            .size()
                            .x;
                        let right_w = 16.0 + time_w + ui.spacing().item_spacing.x * 2.0;
                        let title_w = (ui.available_width() - right_w).max(24.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(title_w, 16.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&n.title)
                                            .size(11.0)
                                            .strong()
                                            .color(pal.text_primary),
                                    )
                                    .truncate(),
                                );
                            },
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
                                close_clicked = true;
                            }
                            ui.label(
                                RichText::new(time_str)
                                    .size(9.0)
                                    .color(pal.text_secondary),
                            );
                        });
                    });
                    if !n.body.is_empty() {
                        ui.label(RichText::new(&n.body).size(10.0).color(pal.text_secondary));
                    }
                });
            });
        })
    });

    let card_rect = inner.response.rect;
    let layout_rect = egui::Rect::from_min_size(
        egui::pos2(avail_rect.min.x, card_rect.min.y),
        Vec2::new(avail_rect.width(), card_rect.height()),
    );
    ui.advance_cursor_after_rect(layout_rect);

    if close_clicked {
        ui.data_mut(|d| d.remove::<SwipeState>(swipe_id));
        return Some(RowAction::Dismiss(n.id));
    }

    let row_resp = ui.interact(card_rect, swipe_id.with("interact"), Sense::click_and_drag());
    let row_resp = if n.desktop_entry.is_some() {
        row_resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        row_resp
    };

    let mut action = None;
    if swipe.dismissing_dir.is_none() {
        if row_resp.dragged() {
            let dx = row_resp.drag_delta().x;
            swipe.offset_x += dx;
            swipe.last_drag_dx = dx;
        } else if row_resp.drag_stopped() {
            let threshold = card_w * 0.35;
            if swipe.offset_x.abs() >= threshold || swipe.last_drag_dx.abs() >= 14.0 {
                if reduce_motion {
                    ui.data_mut(|d| d.remove::<SwipeState>(swipe_id));
                    return Some(RowAction::Dismiss(n.id));
                }
                let dir = if swipe.offset_x.abs() > 0.5 {
                    swipe.offset_x.signum()
                } else {
                    swipe.last_drag_dx.signum()
                };
                swipe.dismissing_dir = Some(dir);
                ui.ctx().request_repaint();
            } else {
                swipe.offset_x = 0.0;
                swipe.last_drag_dx = 0.0;
            }
        } else if row_resp.clicked() && swipe.offset_x.abs() < 4.0 {
            action = Some(RowAction::OpenAndDismiss {
                id: n.id,
                desktop_entry: n.desktop_entry.clone(),
            });
        }
    }

    ui.data_mut(|d| d.insert_temp(swipe_id, swipe));
    action
}

fn open_notification_app(desktop_entry: &str) {
    #[cfg(target_os = "linux")]
    {
        if !crate::commands::desktop::focus_by_wm_class(desktop_entry) {
            // Detached launch so no zombie process is left behind.
            let _ = crate::platform::launch_app("gtk-launch", &[desktop_entry.to_string()]);
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        if !desktop_entry.is_empty() && !desktop_entry.contains(['/', '\\', '"', '\0']) {
            let _ = std::process::Command::new("explorer.exe")
                .arg(format!(r"shell:AppsFolder\{desktop_entry}"))
                .spawn();
        }
    }
}
