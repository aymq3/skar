use super::layout::*;
use crate::commands::{Entry, Source, SOURCES};
use crate::hud::command_palette::source_icon;
use crate::hud::icons::{paint_icon, Icon};
use crate::hud::widgets;
use crate::state::SharedState;
use crate::theme::rich_medium;
use egui::{Align, Layout, Ui};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Instant;

#[derive(Default)]
pub(super) struct Editor {
    page: usize,
    draft: Option<Entry>,
    edit: Option<usize>,
    models_rx: Option<Receiver<Result<Vec<String>, String>>>,
    models: Option<Result<Vec<String>, String>>,
    /// Typing a model's name although the installed ones are listed.
    type_model: bool,
}

impl Editor {
    pub(super) fn open_general(&mut self) {
        self.page = 0;
    }

    pub(super) fn draw(
        &mut self,
        ui: &mut Ui,
        st: &mut SharedState,
        slider_dirty: &mut bool,
        p: &SettingsPalette,
        h: Option<(&'static str, Instant)>,
    ) {
        if let Some(rx) = &self.models_rx {
            match rx.try_recv() {
                Ok(res) => {
                    self.models = Some(res);
                    self.models_rx = None;
                }
                Err(TryRecvError::Disconnected) => self.models_rx = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        page_header(ui, p, "Apps & palette");

        group(ui, p, h, None, |g, ui| {
            if g.toggle(
                ui,
                "tab_launcher",
                &mut st.config.enabled_tabs.launcher,
                "Apps tab",
                Some("Quick system actions & custom app shortcuts"),
            ) {
                st.config.save();
            }
        });

        widgets::segmented_control(
            ui,
            "seg_command_page",
            &mut self.page,
            &[(0, "General"), (1, "Sources"), (2, "Custom commands")],
            &p.theme_palette(),
        );
        ui.add_space(14.0);

        let prefs = &mut st.config.commands;
        let before = prefs.clone();
        match self.page {
            0 => {
                group(ui, p, h, Some("Opening"), |g, ui| {
                    #[cfg(any(windows, target_os = "linux"))]
                    {
                        use crate::commands::SHORTCUTS;
                        g.row(ui, "commands", "Open palette", None, |ui| {
                            egui::ComboBox::from_id_salt("palette_key")
                                .selected_text(*SHORTCUTS.get(prefs.shortcut).unwrap_or(&"Off"))
                                .show_ui(ui, |ui| {
                                    for (i, name) in SHORTCUTS.iter().enumerate() {
                                        ui.selectable_value(&mut prefs.shortcut, i, *name);
                                    }
                                });
                        });
                        if st.command_shortcut_busy {
                            g.note(ui, |ui| {
                                ui.colored_label(
                                    p.theme_palette().warning,
                                    "Shortcut unavailable. Choose another combination.",
                                );
                            });
                        }
                    }
                    g.toggle(
                        ui,
                        "cmd_blur",
                        &mut prefs.close_on_blur,
                        "Dismiss when focus changes",
                        None,
                    );
                });

                let initial = &defaults().commands;
                group(ui, p, h, Some("Results"), |g, ui| {
                    g.toggle(ui, "cmd_dense", &mut prefs.dense, "Compact rows", None);
                    g.toggle(
                        ui,
                        "cmd_fuzzy",
                        &mut prefs.fuzzy,
                        "Fuzzy matching",
                        Some("Type initials or skip letters in a name."),
                    );
                    g.row(ui, "cmd_rows", "Visible results", None, |ui| {
                        slider(ui, p, egui::Slider::new(&mut prefs.rows, 4..=10));
                        reset_button(ui, p, &mut prefs.rows, initial.rows);
                    });
                    #[cfg(any(windows, target_os = "linux"))]
                    g.toggle(
                        ui,
                        "cmd_paste",
                        &mut prefs.paste,
                        "Paste into previous app",
                        Some("For snippets, emoji, clips and dictation."),
                    );
                    g.row(
                        ui,
                        "cmd_volume",
                        "Volume command step",
                        Some("For the palette's volume up and down."),
                        |ui| {
                            slider(ui, p, egui::Slider::new(&mut prefs.volume_step, 1..=5));
                            reset_button(ui, p, &mut prefs.volume_step, initial.volume_step);
                        },
                    );
                    if !prefs.pinned.is_empty() {
                        g.note(ui, |ui| {
                            if ui.button("Clear palette pins").clicked() {
                                prefs.pinned.clear();
                            }
                        });
                    }
                });

                let mut clear_calcs = false;
                group(ui, p, h, Some("Calculator"), |g, ui| {
                    g.toggle(
                        ui,
                        "cmd_math",
                        &mut prefs.remember_math,
                        "Remember copied calculations",
                        Some("Keep up to 50 calculations on this device."),
                    );
                    if !st.config.calculations.is_empty() {
                        g.note(ui, |ui| {
                            if ui.button("Clear calculation history").clicked() {
                                clear_calcs = true;
                            }
                        });
                    }
                    g.row(
                        ui,
                        "cmd_precision",
                        "Calculator decimal places",
                        None,
                        |ui| {
                            slider(ui, p, egui::Slider::new(&mut prefs.precision, 0..=12));
                            reset_button(ui, p, &mut prefs.precision, initial.precision);
                        },
                    );
                });
                if clear_calcs {
                    st.config.calculations.clear();
                    st.config.save();
                    return;
                }

                group(ui, p, h, Some("Files"), |g, ui| {
                    g.toggle(
                        ui,
                        "cmd_rootfiles",
                        &mut prefs.files_in_root,
                        "Show files in main search",
                        None,
                    );
                    g.row(ui, "cmd_depth", "Subfolder depth", None, |ui| {
                        slider(ui, p, egui::Slider::new(&mut prefs.depth, 0..=10));
                        reset_button(ui, p, &mut prefs.depth, initial.depth);
                    });
                    g.custom(ui, |ui| {
                        ui.label(rich_medium(
                            "Leave blank for Desktop, Documents and Downloads. Scans up to 25,000 filenames when you open the palette.",
                            12.,
                            p.text_secondary,
                        ));
                        ui.add_space(4.0);
                        let width = ui.available_width();
                        widgets::sleek_input(
                            ui,
                            &mut prefs.folder,
                            "Custom folder path",
                            width,
                            &p.theme_palette(),
                        );
                    });
                });

                group(ui, p, h, Some("Local AI chat"), |g, ui| {
                    g.custom(ui, |ui| {
                        ui.label(rich_medium(
                            "Uses a local Ollama server on port 11434. Choose an installed model and enable chat under Sources.",
                            12.,
                            p.text_secondary,
                        ));
                        ui.add_space(4.0);
                        let theme = p.theme_palette();
                        let known = match &self.models {
                            Some(Ok(list)) if !list.is_empty() => Some(list),
                            _ => None,
                        };
                        ui.horizontal(|ui| {
                            let button = 24.0;
                            let width = (ui.available_width()
                                - button
                                - ui.spacing().item_spacing.x)
                                .max(80.0);
                            if let Some(list) = known.filter(|_| !self.type_model) {
                                let selected = if prefs.model.is_empty() {
                                    "Choose a model"
                                } else {
                                    prefs.model.as_str()
                                };
                                egui::ComboBox::from_id_salt("ollama_model")
                                    .width(width)
                                    .selected_text(selected)
                                    .show_ui(ui, |ui| {
                                        for name in list {
                                            ui.selectable_value(
                                                &mut prefs.model,
                                                name.clone(),
                                                name,
                                            );
                                        }
                                        if ui.selectable_label(false, "Type a name…").clicked() {
                                            self.type_model = true;
                                        }
                                    });
                            } else {
                                widgets::sleek_input(
                                    ui,
                                    &mut prefs.model,
                                    "Model name, such as llama3.2",
                                    width,
                                    &theme,
                                );
                            }
                            let fetch = ui
                                .add_enabled_ui(self.models_rx.is_none(), |ui| {
                                    widgets::icon_btn(
                                        ui,
                                        Icon::Refresh,
                                        button,
                                        p.hover,
                                        p.text_primary,
                                        "Find installed models",
                                    )
                                })
                                .inner;
                            if fetch.clicked() {
                                self.type_model = false;
                                let (tx, rx) = mpsc::channel();
                                self.models_rx = Some(rx);
                                let ctx = ui.ctx().clone();
                                std::thread::spawn(move || {
                                    let _ = tx.send(crate::commands::chat_models());
                                    ctx.request_repaint();
                                });
                            }
                        });
                        let problem = match &self.models {
                            Some(Ok(list)) if list.is_empty() => Some("No models installed"),
                            Some(Err(error)) => Some(error.as_str()),
                            _ => None,
                        };
                        if let Some(text) = problem {
                            ui.add_space(4.0);
                            ui.label(rich_medium(text, 12., p.text_secondary));
                        }
                        ui.add_space(4.0);
                        ui.add(
                            egui::TextEdit::multiline(&mut prefs.instructions)
                                .hint_text("Optional instructions for local AI")
                                .margin(egui::Margin::symmetric(9, 5))
                                .desired_width(f32::INFINITY)
                                .desired_rows(2),
                        );
                    });
                });
            }
            1 => {
                group(ui, p, h, None, |g, ui| {
                    g.note(ui, |ui| {
                        ui.add_space(4.0);
                        ui.label(rich_medium(
                            "Choose what appears in search. Browser tabs are read only when you open that category. Clipboard history stays in its own category.",
                            12.,
                            p.text_secondary,
                        ));
                    });
                    for &(kind, name, _) in SOURCES {
                        let mut enabled = prefs.enabled(kind);
                        ui.push_id(kind as u8, |ui| {
                            if g.toggle(ui, "source", &mut enabled, name, None) {
                                prefs.disabled.retain(|s| *s != kind);
                                if !enabled {
                                    prefs.disabled.push(kind);
                                }
                            }
                        });
                    }
                });
            }
            _ => {
                group(ui, p, h, None, |g, ui| {
                    g.custom(ui, |ui| {
                        ui.label(rich_medium(
                            "Add a reusable text snippet, a web search, or a local script. Enable each type under Sources.",
                            12.,
                            p.text_secondary,
                        ));
                        ui.add_space(6.);
                        ui.label(rich_medium(
                            "Optional trusted script folder · Only scripts with title and schemaVersion 1 directives are listed.",
                            12.,
                            p.text_secondary,
                        ));
                        ui.add_space(4.);
                        let width = ui.available_width();
                        let theme = p.theme_palette();
                        widgets::sleek_input(
                            ui,
                            &mut prefs.script_dir,
                            "Absolute folder path",
                            width,
                            &theme,
                        );
                        ui.add_space(8.);
                        ui.horizontal_wrapped(|ui| {
                            for (kind, label) in [
                                (Source::Snippets, "Add snippet"),
                                (Source::Links, "Add quicklink"),
                                (Source::Scripts, "Add script"),
                            ] {
                                if widgets::pill_button(ui, label, p.hover, p.text_primary, &theme)
                                    .clicked()
                                {
                                    self.draft = Some(Entry {
                                        name: String::new(),
                                        kind,
                                        value: String::new(),
                                    });
                                    self.edit = None;
                                }
                            }
                        });
                    });

                    let mut close = false;
                    if let Some(d) = &mut self.draft {
                        g.custom(ui, |ui| {
                            ui.label(rich_medium(d.kind.label(), 12.5, p.text_primary));
                            ui.add_space(4.0);
                            let width = ui.available_width();
                            widgets::sleek_input(
                                ui,
                                &mut d.name,
                                "Name or keyword",
                                width,
                                &p.theme_palette(),
                            );
                            let hint = match d.kind {
                                Source::Snippets => "Use {date}, {time} and {query} in your text.",
                                Source::Links => {
                                    "Enter an https:// address. Use {query} for the search terms."
                                }
                                _ => "Absolute path to a trusted executable or script. No inline shell commands.",
                            };
                            ui.label(rich_medium(hint, 12., p.text_secondary));
                            ui.add(
                                egui::TextEdit::multiline(&mut d.value)
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(3),
                            );
                            let valid = !d.name.trim().is_empty()
                                && !d.value.trim().is_empty()
                                && match d.kind {
                                    Source::Links => crate::commands::link(&d.value, "test").is_some(),
                                    Source::Scripts => std::path::Path::new(&d.value).is_absolute(),
                                    _ => true,
                                };
                            ui.horizontal(|ui| {
                                if ui.add_enabled(valid, egui::Button::new("Save")).clicked() {
                                    if let Some(i) = self.edit {
                                        prefs.entries[i] = d.clone();
                                    } else {
                                        prefs.entries.push(d.clone());
                                    }
                                    close = true;
                                }
                                close |= ui.button("Cancel").clicked();
                            });
                        });
                    }
                    if close {
                        self.draft = None;
                        self.edit = None;
                    }

                    let mut remove = None;
                    for (i, item) in prefs.entries.iter().enumerate() {
                        g.custom(ui, |ui| {
                            ui.push_id(i, |ui| {
                                ui.horizontal(|ui| {
                                    ui.set_height(28.0);
                                    let (rect, _) = ui.allocate_exact_size(
                                        egui::Vec2::splat(18.0),
                                        egui::Sense::hover(),
                                    );
                                    paint_icon(
                                        ui.painter(),
                                        source_icon(item.kind),
                                        rect.center(),
                                        14.0,
                                        p.text_secondary,
                                    );
                                    ui.scope(|ui| {
                                        ui.set_max_width((ui.available_width() - 64.0).max(40.0));
                                        let name = rich_medium(&item.name, 13., p.text_primary);
                                        ui.add(egui::Label::new(name).truncate());
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let mut button = |icon, tip| {
                                            widgets::icon_btn(
                                                ui,
                                                icon,
                                                24.0,
                                                egui::Color32::TRANSPARENT,
                                                p.text_secondary,
                                                tip,
                                            )
                                            .clicked()
                                        };
                                        if button(Icon::Trash, "Remove") {
                                            remove = Some(i);
                                        }
                                        if button(Icon::Pen, "Edit") {
                                            self.edit = Some(i);
                                            self.draft = Some(item.clone());
                                        }
                                    });
                                });
                            });
                        });
                    }
                    if let Some(i) = remove {
                        prefs.entries.remove(i);
                        self.edit = None;
                        self.draft = None;
                    }
                });
            }
        }
        *slider_dirty |= *prefs != before;
    }
}
