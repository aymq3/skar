use crate::hud::icons::{paint_icon, Icon};
use crate::hud::widgets;
use crate::services::agents::{
    clear_all_agents, dismiss_agent, hook_setup_snippet, AgentEntry, AgentStatus,
};
use crate::state::SharedState;
use crate::theme::ThemePalette;
use chrono::Local;
use egui::{Color32, RichText, ScrollArea, Sense, Ui, Vec2};
use std::time::Duration;

pub fn draw_agents_tab(ui: &mut Ui, st: &mut SharedState, pal: &ThemePalette) {
    let attention_count = st
        .agents
        .iter()
        .filter(|a| a.status == AgentStatus::NeedsAttention)
        .count();
    let running_count = st
        .agents
        .iter()
        .filter(|a| a.status == AgentStatus::Running)
        .count();
    let finished_count = st
        .agents
        .iter()
        .filter(|a| a.status == AgentStatus::Finished)
        .count();

    let mut do_clear_all = false;
    let mut copy_hook = false;

    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), 22.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.label(
                RichText::new("AI AGENTS")
                    .size(9.5)
                    .strong()
                    .color(pal.text_secondary),
            );

            if attention_count > 0 {
                draw_count_pill(ui, &format!("{attention_count} attention"), pal.warning);
            }
            if running_count > 0 {
                draw_count_pill(ui, &format!("{running_count} running"), pal.accent);
            }
            if finished_count > 0 && attention_count == 0 && running_count == 0 {
                draw_count_pill(ui, &format!("{finished_count} done"), pal.success);
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;

                if widgets::icon_btn(
                    ui,
                    Icon::Copy,
                    20.0,
                    pal.surface_hover,
                    pal.text_secondary,
                    "Copy hook curl command (127.0.0.1:47630)",
                )
                .clicked()
                {
                    copy_hook = true;
                }

                if !st.agents.is_empty()
                    && widgets::icon_btn(
                        ui,
                        Icon::Trash,
                        20.0,
                        pal.surface_hover,
                        pal.text_secondary,
                        "Dismiss all statuses",
                    )
                    .clicked()
                {
                    do_clear_all = true;
                }
            });
        },
    );

    if copy_hook {
        ui.ctx().copy_text(hook_setup_snippet().to_string());
        st.set_status("Copied agent hook snippet (port 47630)");
    }
    if do_clear_all {
        clear_all_agents(st);
        st.set_status("Dismissed all agent statuses");
    }

    ui.add_space(5.0);

    if st.agents.is_empty() {
        ui.add_space(28.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new("No AI agents detected")
                    .size(12.5)
                    .strong()
                    .color(pal.text_primary),
            );
            ui.add_space(3.0);
            ui.label(
                RichText::new(
                    "Detects Claude Code, Codex, Gemini, OpenCode, Aider,\nCursor, Windsurf, Copilot, Cline, Goose, T3 Code & Antigravity",
                )
                .size(10.0)
                .color(pal.text_secondary),
            );
        });
        return;
    }

    let now = ui.input(|i| i.time);
    let mut dismiss_id: Option<String> = None;

    ScrollArea::vertical()
        .max_height(136.0)
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
        .show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(egui::Margin {
                    right: 10,
                    ..Default::default()
                })
                .show(ui, |ui| {
                    for agent in st.agents.iter() {
                        widgets::glass_card(ui, pal, 7.0, |ui| {
                            if draw_agent_row(ui, agent, pal, now) {
                                dismiss_id = Some(agent.id.clone());
                            }
                        });
                        ui.add_space(4.0);
                    }
                });
        });

    if let Some(id) = dismiss_id {
        dismiss_agent(st, &id);
    }

    if attention_count > 0 || running_count > 0 {
        ui.ctx().request_repaint_after(Duration::from_millis(90));
    }
}

/// Returns `true` if the user clicked the dismiss button on this row.
fn draw_agent_row(ui: &mut Ui, agent: &AgentEntry, pal: &ThemePalette, time: f64) -> bool {
    let mut dismissed = false;
    let [hr, hg, hb] = agent.harness.accent_rgb();
    let harness_col = Color32::from_rgb(hr, hg, hb);

    let status_col = match agent.status {
        AgentStatus::NeedsAttention => pal.warning,
        AgentStatus::Running => pal.accent,
        AgentStatus::Finished => pal.success,
    };

    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), 20.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            draw_agent_status_indicator(ui, agent.status, status_col, time);

            ui.label(
                RichText::new(agent.harness.display_name())
                    .size(11.0)
                    .strong()
                    .color(pal.text_primary),
            );

            if !agent.workspace.is_empty() {
                egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(
                        harness_col.r(),
                        harness_col.g(),
                        harness_col.b(),
                        28,
                    ))
                    .corner_radius(egui::CornerRadius::same(5))
                    .inner_margin(egui::Margin::symmetric(5, 1))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(truncate(&agent.workspace, 16))
                                .size(9.0)
                                .color(harness_col),
                        );
                    });
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;

                if widgets::icon_btn(
                    ui,
                    Icon::Close,
                    16.0,
                    Color32::TRANSPARENT,
                    pal.text_secondary,
                    "Dismiss status",
                )
                .clicked()
                {
                    dismissed = true;
                }

                egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(
                        status_col.r(),
                        status_col.g(),
                        status_col.b(),
                        32,
                    ))
                    .corner_radius(egui::CornerRadius::same(5))
                    .inner_margin(egui::Margin::symmetric(5, 1))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(agent.status.label())
                                .size(8.5)
                                .strong()
                                .color(status_col),
                        );
                    });
            });
        },
    );

    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(truncate(&agent.detail, 42))
                .size(9.5)
                .color(pal.text_secondary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let timing = format_agent_timing(agent);
            ui.label(RichText::new(timing).size(9.0).color(pal.text_secondary));
        });
    });

    dismissed
}

fn draw_count_pill(ui: &mut Ui, label: &str, color: Color32) {
    egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            36,
        ))
        .corner_radius(egui::CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(5, 1))
        .show(ui, |ui| {
            ui.label(RichText::new(label).size(8.5).strong().color(color));
        });
}

fn draw_agent_status_indicator(ui: &mut Ui, status: AgentStatus, col: Color32, time: f64) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
    let center = rect.center();
    match status {
        AgentStatus::NeedsAttention => {
            let pulse = (time * 4.2).sin() * 0.5 + 0.5;
            let alpha = (150.0 + pulse * 105.0) as u8;
            let icon_col = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), alpha);
            paint_icon(ui.painter(), Icon::AlertCircle, center, 11.0, icon_col);
        }
        AgentStatus::Running => {
            let pulse = (time * 2.8).sin() * 0.5 + 0.5;
            let alpha = (145.0 + pulse * 110.0) as u8;
            let dot_col = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), alpha);
            ui.painter().circle_filled(center, 3.5, dot_col);
        }
        AgentStatus::Finished => {
            paint_icon(ui.painter(), Icon::CheckCircle, center, 11.0, col);
        }
    }
}

fn format_agent_timing(agent: &AgentEntry) -> String {
    let now = Local::now();
    match agent.status {
        AgentStatus::Finished => {
            let ref_t = agent.finished_at.unwrap_or(agent.updated_at);
            let secs = (now - ref_t).num_seconds().max(0);
            if secs < 60 {
                "just now".into()
            } else {
                format!("{}m ago", secs / 60)
            }
        }
        AgentStatus::Running | AgentStatus::NeedsAttention => {
            let secs = (now - agent.started_at).num_seconds().max(0);
            if secs < 60 {
                format!("{secs}s")
            } else if secs < 3600 {
                format!("{}m {:02}s", secs / 60, secs % 60)
            } else {
                format!("{}h {:02}m", secs / 3600, (secs % 3600) / 60)
            }
        }
    }
}

fn truncate(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let out: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{out}…")
    } else {
        out
    }
}
