use super::layout::*;
use crate::hud::widgets;
use crate::services::agents::{hooks, HarnessKind};
use crate::state::SharedState;
use egui::{Color32, CornerRadius, Frame, RichText, Ui};
use std::time::Instant;

/// "Connect" rows for tools whose hooks can report to Skar, with a preview before any edit.
#[derive(Default)]
pub(super) struct AgentHooksUi {
    /// Tools in use on this computer, and whether each is connected.
    tools: Vec<(HarnessKind, bool)>,
    checked_at: Option<Instant>,
    pending: Option<hooks::HookChange>,
    message: Option<(HarnessKind, Result<&'static str, String>)>,
}

impl AgentHooksUi {
    fn refresh(&mut self) {
        if self
            .checked_at
            .is_some_and(|at| at.elapsed().as_secs() < 3)
        {
            return;
        }
        self.checked_at = Some(Instant::now());
        self.tools = hooks::CONNECTABLE
            .into_iter()
            .filter(|tool| hooks::is_installed(*tool))
            .map(|tool| (tool, hooks::is_connected(tool)))
            .collect();
    }

    pub(super) fn draw(
        &mut self,
        ui: &mut Ui,
        st: &mut SharedState,
        pal: &SettingsPalette,
        highlight: Option<(&'static str, Instant)>,
    ) {
        self.refresh();
        page_header_with_tab(
            ui,
            st,
            pal,
            highlight,
            "AI agents",
            "tab_agents",
            |tabs| &mut tabs.agents,
        );

        if self.tools.is_empty() {
            record_id("agent_hooks");
            group(ui, pal, highlight, Some("Agent connections"), |g, ui| {
                g.custom(ui, |ui| {
                    ui.label(
                        RichText::new(crate::i18n::ui("Supported tools appear here once you've used them."))
                            .size(12.0)
                            .color(pal.text_secondary),
                    );
                });
            });
            return;
        }

        group(ui, pal, highlight, Some("Agent connections"), |g, ui| {
            for (index, (tool, connected)) in self.tools.clone().into_iter().enumerate() {
                let mut clicked = false;
                g.row(
                    ui,
                    // Search jumps to the first row.
                    if index == 0 {
                        "agent_hooks"
                    } else {
                        tool.slug()
                    },
                    tool.display_name(),
                    Some(if connected {
                        "Connected. Status updates are instant."
                    } else {
                        "Let it tell Skar when it starts, finishes or needs you"
                    }),
                    |ui| {
                        clicked = widgets::pill_button(
                            ui,
                            if connected { "Disconnect" } else { "Connect" },
                            pal.hover,
                            pal.text_primary,
                            &pal.theme_palette(),
                        )
                        .clicked();
                    },
                );
                if clicked {
                    self.message = None;
                    let open = self.pending.take().is_some_and(|change| change.tool == tool);
                    if !open {
                        match hooks::plan(tool, !connected) {
                            Ok(change) => self.pending = Some(change),
                            Err(err) => self.message = Some((tool, Err(err))),
                        }
                    }
                }
                if self.pending.as_ref().is_some_and(|change| change.tool == tool) {
                    g.note(ui, |ui| {
                        self.draw_preview(ui, pal);
                    });
                }
                if let Some((_, result)) = self.message.as_ref().filter(|(of, _)| *of == tool) {
                    let (text, color) = match result {
                        Ok(text) => (*text, pal.text_secondary),
                        Err(text) => (text.as_str(), pal.danger),
                    };
                    g.note(ui, |ui| {
                        ui.label(RichText::new(text).size(11.5).color(color));
                    });
                }
            }
        });
    }

    fn draw_preview(&mut self, ui: &mut Ui, pal: &SettingsPalette) {
        let Some(change) = &self.pending else {
            return;
        };
        ui.label(
            RichText::new(format!(
                "{} {}. A backup is saved next to it.",
                if change.connect {
                    "Adds this to"
                } else {
                    "Removes this from"
                },
                change.path.display()
            ))
            .size(11.5)
            .color(pal.text_secondary),
        );
        ui.add_space(4.0);
        Frame::NONE
            .fill(pal.input_bg)
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::both()
                    .id_salt("agent_hook_preview")
                    .max_height(180.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(&change.preview)
                                    .size(10.5)
                                    .monospace()
                                    .color(pal.text_primary),
                            )
                            .extend(),
                        );
                    });
            });
        ui.add_space(6.0);
        let (mut save, mut cancel) = (false, false);
        ui.horizontal(|ui| {
            let theme = pal.theme_palette();
            save = widgets::pill_button(ui, "Save change", pal.active_nav, pal.text_primary, &theme)
                .clicked();
            cancel = widgets::pill_button(
                ui,
                "Cancel",
                Color32::TRANSPARENT,
                pal.text_secondary,
                &theme,
            )
            .clicked();
        });
        ui.add_space(4.0);
        if save {
            let result = hooks::apply(change).map(|()| match (change.connect, change.tool) {
                (true, HarnessKind::CodexCli) => {
                    "Saved. Codex asks you to trust new hooks: run /hooks in it once."
                }
                (true, HarnessKind::OpenCode) => "Connected.",
                (true, _) => "Saved. Sessions that are already open may need a restart.",
                (false, _) => "Disconnected.",
            });
            self.message = Some((change.tool, result));
            self.checked_at = None;
        }
        if save || cancel {
            self.pending = None;
        }
    }
}
