use crate::hud::icons::{paint_icon, Icon};
use crate::hud::widgets;
use crate::services::agents::{
    clear_finished_agents, dismiss_agent, hook_setup_snippet, AgentEntry, AgentStatus,
};
use crate::state::SharedState;
use crate::theme::{font_medium, rich_medium, rich_semibold, ThemePalette};
use chrono::{DateTime, Local};
use egui::{
    pos2, vec2, Align, Align2, Color32, Label, Layout, Rect, ScrollArea, Sense, Stroke, StrokeKind,
    Ui, UiBuilder,
};
use std::ops::Range;
use std::time::Duration;

const ROW_HEIGHT: f32 = 46.0;
const ROW_GAP: f32 = 5.0;
const LIST_HEIGHT: f32 = ROW_HEIGHT * 3.0 + ROW_GAP * 2.0;

pub fn draw_agents_tab(ui: &mut Ui, st: &mut SharedState, pal: &ThemePalette) {
    let total = st.agents.len();
    let mut counts = [0; 4];
    for agent in &st.agents {
        counts[agent.status.sort_rank() as usize] += 1;
    }

    let mut range_rect = Rect::NOTHING;
    let mut clear = false;
    let mut copy_hook = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        for (index, label, color) in [
            (0, "needs you", pal.warning),
            (1, "working", pal.accent),
            (2, "done", pal.success),
        ] {
            if counts[index] > 0 {
                draw_count_pill(ui, &format!("{} {label}", counts[index]), color);
            }
        }
        if total > 0 {
            let (rect, _) = ui.allocate_exact_size(vec2(72.0, 22.0), Sense::hover());
            range_rect = rect;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if counts[2] > 0 {
                clear = widgets::pill_button(
                    ui,
                    "Clear",
                    Color32::TRANSPARENT,
                    pal.text_secondary,
                    pal,
                )
                .on_hover_text(crate::i18n::ui("Clear completed agents"))
                .clicked();
            }
            copy_hook = widgets::icon_btn(
                ui,
                Icon::Copy,
                20.0,
                Color32::TRANSPARENT,
                pal.text_secondary,
                "Copy local agent hook example",
            )
            .clicked();
        });
    });

    if copy_hook {
        ui.ctx().copy_text(hook_setup_snippet().to_owned());
        st.set_status(crate::i18n::ui("Copied local agent hook example"));
    }
    if total == 0 {
        ui.add_space(34.0);
        ui.vertical_centered(|ui| {
            ui.label(rich_semibold(
                crate::i18n::ui("No agents running"),
                14.0,
                pal.text_primary,
            ));
            ui.label(rich_medium(
                crate::i18n::ui("Agents appear here when you open them."),
                11.0,
                pal.text_secondary,
            ));
        });
        return;
    }

    ui.add_space(5.0);
    let now = Local::now();
    let mut dismiss = None;
    let scroll = ui
        .scope(|ui| {
            ui.spacing_mut().item_spacing.y = ROW_GAP;
            ScrollArea::vertical()
                .id_salt("agent_cards")
                .max_height(LIST_HEIGHT)
                .auto_shrink([false, true])
                .show_rows(ui, ROW_HEIGHT, total, |ui, rows| {
                    for agent in &st.agents[rows] {
                        if draw_agent_row(ui, agent, pal, now) {
                            dismiss = Some(agent.id.clone());
                        }
                    }
                })
        })
        .inner;
    let visible = visible_rows(scroll.state.offset.y, scroll.inner_rect.height(), total);
    let range = if visible.len() <= 1 {
        format!("{} of {total}", visible.start + 1)
    } else {
        format!("{}–{} of {total}", visible.start + 1, visible.end)
    };
    ui.painter().text(
        range_rect.left_center(),
        Align2::LEFT_CENTER,
        range,
        font_medium(10.5),
        pal.text_secondary,
    );

    if clear {
        clear_finished_agents(st);
        ui.ctx().request_repaint();
    } else if let Some(id) = dismiss {
        dismiss_agent(st, &id);
        ui.ctx().request_repaint();
    }
    ui.ctx().request_repaint_after(Duration::from_secs(1));
}

fn visible_rows(offset: f32, height: f32, total: usize) -> Range<usize> {
    let stride = ROW_HEIGHT + ROW_GAP;
    let mut first = (offset / stride).floor() as usize;
    if offset >= first as f32 * stride + ROW_HEIGHT {
        first += 1;
    }
    first = first.min(total.saturating_sub(1));
    let end = (((offset + height) / stride).ceil() as usize)
        .min(total)
        .max(first + 1);
    first..end
}

fn draw_count_pill(ui: &mut Ui, label: &str, color: Color32) {
    let font = font_medium(11.0);
    let text_width = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), color)
        .size()
        .x;
    let (rect, _) = ui.allocate_exact_size(vec2(text_width + 23.0, 22.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, 11, color.gamma_multiply(0.18));
    ui.painter()
        .circle_filled(rect.left_center() + vec2(9.0, 0.0), 2.8, color);
    ui.painter().text(
        rect.left_center() + vec2(16.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        font,
        color,
    );
}

fn draw_agent_row(
    ui: &mut Ui,
    agent: &AgentEntry,
    pal: &ThemePalette,
    now: DateTime<Local>,
) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::hover());
    let response = ui.interact(rect, ui.make_persistent_id(&agent.id), Sense::click());
    let color = match agent.status {
        AgentStatus::NeedsAttention => pal.warning,
        AgentStatus::Running => pal.accent,
        AgentStatus::Finished => pal.success,
        AgentStatus::Open => pal.text_secondary,
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 12, pal.surface);
    if agent.status == AgentStatus::NeedsAttention {
        painter.rect_filled(rect, 12, color.gamma_multiply(0.11));
        painter.rect_stroke(
            rect,
            12,
            Stroke::new(1.0_f32, color.gamma_multiply(0.68)),
            StrokeKind::Inside,
        );
    }
    draw_agent_icon(ui, rect, agent, color);

    let main_left = rect.left() + 51.0;
    let right = rect.right() - 9.0;
    let title = agent
        .title
        .as_deref()
        .unwrap_or(agent.harness.display_name());
    let age = format_agent_age(agent, now);
    let age_width = painter
        .layout_no_wrap(age.clone(), font_medium(11.0), pal.text_secondary)
        .size()
        .x;
    let title_rect = Rect::from_min_max(
        pos2(main_left, rect.top() + 4.0),
        pos2(right - age_width - 8.0, rect.top() + 23.0),
    );
    draw_line(ui, title_rect, title, Align::Min, 13.0, pal.text_primary)
        .on_hover_text(agent.harness.display_name());
    ui.painter().text(
        pos2(right, title_rect.center().y),
        Align2::RIGHT_CENTER,
        age,
        font_medium(11.0),
        pal.text_secondary,
    );

    let detail_y = rect.top() + 23.0;
    let has_project = !agent.workspace.trim().is_empty();
    let project_width = if has_project {
        let text_width = ui
            .painter()
            .layout_no_wrap(
                agent.workspace.clone(),
                font_medium(10.5),
                pal.text_secondary,
            )
            .size()
            .x;
        (text_width + 17.0).min(111.0)
    } else {
        0.0
    };
    let project_left = right - project_width;
    let mut detail_rect = Rect::from_min_max(
        pos2(main_left, detail_y),
        pos2(project_left - 7.0, rect.bottom() - 5.0),
    );
    let status_icon = match agent.status {
        AgentStatus::NeedsAttention => Some(Icon::AlertCircle),
        AgentStatus::Finished => Some(Icon::CheckCircle),
        AgentStatus::Running | AgentStatus::Open => None,
    };
    if let Some(icon) = status_icon {
        let center = pos2(main_left + 5.5, detail_rect.center().y);
        paint_icon(ui.painter(), icon, center, 11.0, color);
        detail_rect.min.x += 16.0;
    }
    // A title says what the agent is working on, so name the tool next to its status.
    if agent.title.is_some() {
        let [red, green, blue] = agent.harness.accent_rgb();
        let accent = Color32::from_rgb(red, green, blue);
        let name = agent.harness.display_name();
        let width = draw_line(ui, detail_rect, name, Align::Min, 11.0, accent)
            .rect
            .width();
        detail_rect.min.x += width + 8.0;
    }
    let detail = if agent.detail.trim().is_empty() {
        agent.status.label()
    } else {
        &agent.detail
    };
    draw_line(ui, detail_rect, detail, Align::Min, 11.0, color);

    if has_project {
        let project_rect = Rect::from_min_max(
            pos2(project_left + 15.0, detail_y),
            pos2(right, rect.bottom() - 5.0),
        );
        paint_icon(
            ui.painter(),
            Icon::Folder,
            pos2(project_left + 5.5, project_rect.center().y),
            11.0,
            pal.text_secondary,
        );
        draw_line(
            ui,
            project_rect,
            &agent.workspace,
            Align::Max,
            10.5,
            pal.text_secondary,
        );
    }

    let mut dismiss = false;
    response.context_menu(|ui| {
        if ui.button(crate::i18n::ui("Dismiss status")).clicked() {
            dismiss = true;
            ui.close_menu();
        }
    });
    dismiss
}

fn draw_agent_icon(ui: &Ui, row: Rect, agent: &AgentEntry, status: Color32) {
    let painter = ui.painter();
    let center = pos2(row.left() + 24.0, row.center().y);
    let rect = Rect::from_center_size(center, vec2(34.0, 34.0));
    let [red, green, blue] = agent.harness.accent_rgb();
    let accent = Color32::from_rgb(red, green, blue);
    painter.rect_filled(rect, 10, accent.gamma_multiply(0.16));
    painter.rect_stroke(
        rect,
        10,
        Stroke::new(
            1.2_f32,
            // Nothing to report, so only the tool's own colour shows.
            if agent.status == AgentStatus::Open {
                Color32::TRANSPARENT
            } else {
                status.gamma_multiply(0.85)
            },
        ),
        StrokeKind::Inside,
    );
    paint_icon(painter, Icon::Terminal, center, 15.0, accent);
}

fn draw_line(
    ui: &mut Ui,
    rect: Rect,
    text: &str,
    align: Align,
    size: f32,
    color: Color32,
) -> egui::Response {
    let mut line = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(align)),
    );
    line.spacing_mut().item_spacing = vec2(0.0, 0.0);
    let margin = (rect.height() - size).max(0.0) * 0.5;
    line.add_space(margin - 1.0);
    line.add(Label::new(rich_medium(text, size, color)).truncate())
}

fn format_agent_age(agent: &AgentEntry, now: DateTime<Local>) -> String {
    let start = if agent.status == AgentStatus::Finished {
        agent.finished_at.unwrap_or(agent.updated_at)
    } else {
        agent.started_at
    };
    let secs = (now - start).num_seconds().max(0);
    match secs {
        0..60 => format!("{secs}s"),
        60..3600 => format!("{}m", secs / 60),
        _ => format!("{}h", secs / 3600),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AppConfig, CustomThemeColors, PastelPalette, ThemeKind};
    use crate::services::agents::{DetectionSource, HarnessKind};

    #[test]
    fn reports_three_rows_at_start_and_end_of_agent_list() {
        assert_eq!(visible_rows(0.0, LIST_HEIGHT, 4), 0..3);
        assert_eq!(visible_rows(ROW_HEIGHT + ROW_GAP, LIST_HEIGHT, 4), 1..4);
        assert_eq!(visible_rows(ROW_HEIGHT, LIST_HEIGHT, 4), 1..4);
        assert_eq!(visible_rows(0.0, ROW_HEIGHT, 1), 0..1);
    }

    #[test]
    fn paints_summary_and_three_full_cards_in_agent_panel() {
        let ctx = egui::Context::default();
        crate::install_modern_fonts(&ctx);
        let pal = ThemePalette::from_config(
            ThemeKind::Black,
            PastelPalette::Lavender,
            &CustomThemeColors::default(),
        );
        pal.apply_to_egui(&ctx);
        let now = Local::now();
        let mut st = SharedState::new(AppConfig::default());
        st.agents = [
            AgentStatus::NeedsAttention,
            AgentStatus::Running,
            AgentStatus::Finished,
            AgentStatus::Finished,
        ]
        .into_iter()
        .enumerate()
        .map(|(index, status)| AgentEntry {
            id: index.to_string(),
            harness: HarnessKind::CodexCli,
            status,
            title: Some(format!("Example task {index}")),
            workspace: "workspace".into(),
            detail: status.label().into(),
            pid: None,
            cpu_pct: 0.0,
            started_at: now,
            updated_at: now,
            finished_at: (status == AgentStatus::Finished).then_some(now),
            source: DetectionSource::Hook,
        })
        .collect();
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(404.0, 184.0))),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| {
                        draw_agents_tab(ui, &mut st, &pal);
                    });
            },
        );
        let text_shapes: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some((text.galley.text(), text.pos.y, shape.clip_rect)),
                _ => None,
            })
            .collect();
        assert!(text_shapes.iter().any(|(text, _, _)| *text == "1–3 of 4"));
        for index in 0..3 {
            let title = format!("Example task {index}");
            let (_, y, clip) = text_shapes
                .iter()
                .find(|(text, _, _)| *text == title)
                .unwrap();
            assert!(*y >= clip.top() && *y + 13.0 <= clip.bottom());
        }
    }
}
