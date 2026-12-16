//! Linux tool check and problem reports, shared by the System page and first-run setup.

use super::layout::*;
use crate::hud::icons::{paint_icon, Icon};
use crate::hud::widgets;
use crate::platform;
use crate::services::{dependencies, report};
use crate::state::SharedState;
use crate::theme::rich_medium;
use egui::{Align, Color32, Layout, RichText, Sense, Ui, Vec2};
use crate::i18n::t;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// How often the list checks again, so it follows an install in a terminal.
const TOOLS_REFRESH: Duration = Duration::from_secs(5);

struct Missing {
    tool: dependencies::Tool,
    install: Option<String>,
}

#[derive(Default)]
pub(super) struct HelpUi {
    missing: Vec<Missing>,
    checked_at: Option<Instant>,
    report: Option<Receiver<Result<PathBuf, String>>>,
}

impl HelpUi {
    fn refresh_tools(&mut self) {
        if self
            .checked_at
            .is_some_and(|at| at.elapsed() < TOOLS_REFRESH)
        {
            return;
        }
        self.checked_at = Some(Instant::now());
        let mut missing: Vec<_> = dependencies::check()
            .into_iter()
            .filter(|tool| !tool.installed)
            .map(|tool| Missing {
                install: dependencies::install_command(&[tool]),
                tool,
            })
            .collect();
        missing.sort_by_key(|m| !m.tool.needed);
        self.missing = missing;
    }

    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    /// The tools Skar can't find. Copying gives a command for the user's own terminal.
    pub(super) fn draw_tools(
        &mut self,
        ui: &mut Ui,
        g: &mut Group<'_>,
        st: &mut SharedState,
        pal: &SettingsPalette,
    ) {
        self.refresh_tools();
        if self.missing.is_empty() {
            g.custom(ui, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                    let green = pal.theme_palette().success;
                    paint_icon(ui.painter(), Icon::CheckCircle, rect.center(), 14.0, green);
                    ui.label(rich_medium(t!("help.tools_ready"), 12.5, pal.text_primary));
                });
            });
            return;
        }
        ui.ctx().request_repaint_after(TOOLS_REFRESH);
        for Missing { tool, install } in &self.missing {
            g.custom(ui, |ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), 22.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                        let (color, tip) = if tool.needed {
                            (pal.theme_palette().warning, t!("help.tool_recommended"))
                        } else {
                            (pal.text_muted, t!("help.tool_optional"))
                        };
                        paint_icon(ui.painter(), Icon::AlertCircle, rect.center(), 14.0, color);
                        resp.on_hover_text(&*tip);
                        ui.label(rich_medium(tool.purpose, 12.5, pal.text_primary));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if let Some(command) = install {
                                if widgets::icon_btn(
                                    ui,
                                    Icon::Copy,
                                    22.0,
                                    Color32::TRANSPARENT,
                                    pal.text_secondary,
                                    command,
                                )
                                .clicked()
                                {
                                    ui.ctx().copy_text(command.clone());
                                    st.set_status(t!("help.command_copied"));
                                }
                            }
                            // Any one of the alternatives will do, so name the first.
                            let program = tool.name.split(" or ").next().unwrap_or(tool.name);
                            ui.label(
                                RichText::new(program)
                                    .size(11.0)
                                    .monospace()
                                    .color(pal.text_muted),
                            );
                        });
                    },
                );
            });
        }
    }

    pub(super) fn draw_report(
        &mut self,
        ui: &mut Ui,
        g: &mut Group<'_>,
        st: &mut SharedState,
        pal: &SettingsPalette,
    ) {
        if let Some(rx) = &self.report {
            match rx.try_recv() {
                Ok(Ok(path)) => {
                    if let Some(folder) = path.parent() {
                        platform::open_path_or_url(&folder.to_string_lossy());
                    }
                    st.set_status(t!("help.report_saved"));
                    self.report = None;
                }
                Ok(Err(err)) => {
                    st.set_status(err);
                    self.report = None;
                }
                Err(TryRecvError::Disconnected) => {
                    st.set_status(t!("help.report_failed"));
                    self.report = None;
                }
                Err(TryRecvError::Empty) => {
                    ui.ctx().request_repaint_after(Duration::from_millis(100));
                }
            }
        }
        let busy = self.report.is_some();
        let mut start = false;
        g.row(
            ui,
            "report_problem",
            &t!("help.report"),
            Some(&t!("help.report_note")),
            |ui| {
                ui.add_enabled_ui(!busy, |ui| {
                    let label = if busy {
                        t!("help.report_creating")
                    } else {
                        t!("help.report_create")
                    };
                    start = widgets::pill_button(
                        ui,
                        &label,
                        pal.hover,
                        pal.text_primary,
                        &pal.theme_palette(),
                    )
                    .clicked();
                });
            },
        );
        if start && !busy {
            let (tx, rx) = std::sync::mpsc::channel();
            let config = st.config.clone();
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let _ = tx.send(report::create(&config));
                ctx.request_repaint();
            });
            self.report = Some(rx);
            ui.ctx().request_repaint();
        }
    }
}
