use super::*;
use crate::commands::{Entry, Source, SOURCES};

#[derive(Default)]
pub(super) struct Editor {
    page: usize,
    draft: Option<Entry>,
    edit: Option<usize>,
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
        page_header(
            ui,
            p,
            "Command Palette",
            "Search Skar and your desktop from one keyboard shortcut.",
        );
        ui.horizontal_wrapped(|ui| {
            for (i, title) in ["General", "Sources", "Custom commands"].iter().enumerate() {
                ui.selectable_value(&mut self.page, i, *title);
            }
        });
        ui.add_space(14.);
        let prefs = &mut st.config.commands;
        let before = prefs.clone();
        match self.page {
            0 => {
                #[cfg(any(windows, target_os = "linux"))]
                {
                    use crate::commands::SHORTCUTS;
                    setting_row(ui, p, h, "commands", "Open palette", None, |ui| {
                        egui::ComboBox::from_id_salt("palette_key")
                            .selected_text(*SHORTCUTS.get(prefs.shortcut).unwrap_or(&"Off"))
                            .show_ui(ui, |ui| {
                                for (i, name) in SHORTCUTS.iter().enumerate() {
                                    ui.selectable_value(&mut prefs.shortcut, i, *name);
                                }
                            });
                    });
                    if st.command_shortcut_busy {
                        ui.colored_label(
                            p.theme_palette().warning,
                            "Shortcut unavailable. Choose another combination.",
                        );
                    }
                }
                toggle_row(
                    ui,
                    p,
                    h,
                    "cmd_dense",
                    &mut prefs.dense,
                    "Compact rows",
                    None,
                );
                toggle_row(
                    ui,
                    p,
                    h,
                    "cmd_blur",
                    &mut prefs.close_on_blur,
                    "Dismiss when focus changes",
                    None,
                );
                toggle_row(
                    ui,
                    p,
                    h,
                    "cmd_math",
                    &mut prefs.remember_math,
                    "Remember copied calculations",
                    Some("Keep up to 50 calculations on this device."),
                );
                if !st.config.calculations.is_empty()
                    && ui.button("Clear calculation history").clicked()
                {
                    st.config.calculations.clear();
                    st.config.save();
                    return;
                }
                toggle_row(
                    ui,
                    p,
                    h,
                    "cmd_fuzzy",
                    &mut prefs.fuzzy,
                    "Fuzzy matching",
                    Some("Type initials or skip letters in a name."),
                );
                toggle_row(
                    ui,
                    p,
                    h,
                    "cmd_pause",
                    &mut prefs.clipboard_paused,
                    "Pause clipboard history",
                    Some("Also pauses capture for Skar’s Clipboard tab."),
                );
                #[cfg(any(windows, target_os = "linux"))]
                toggle_row(
                    ui,
                    p,
                    h,
                    "cmd_paste",
                    &mut prefs.paste,
                    "Paste into previous app",
                    Some("For snippets, emoji, clips and dictation."),
                );
                let initial = &defaults().commands;
                for (id, name, val, default, range) in [
                    ("cmd_rows", "Visible results", &mut prefs.rows, initial.rows, 4..=10),
                    (
                        "cmd_volume",
                        "Volume key presses per step",
                        &mut prefs.volume_step, initial.volume_step,
                        1..=5,
                    ),
                    (
                        "cmd_precision",
                        "Calculator decimal places",
                        &mut prefs.precision, initial.precision,
                        0..=12,
                    ),
                    ("cmd_depth", "Subfolder depth", &mut prefs.depth, initial.depth, 0..=10),
                    (
                        "cmd_clip_limit",
                        "Unpinned clipboard items",
                        &mut prefs.clipboard_limit, initial.clipboard_limit,
                        1..=200,
                    ),
                ] {
                    setting_row(ui, p, h, id, name, None, |ui| {
                        ui.add(egui::Slider::new(val, range));
                        reset_button(ui, p, val, default);
                    });
                }
                subsection_header(ui, p, "File search");
                toggle_row(
                    ui,
                    p,
                    h,
                    "cmd_rootfiles",
                    &mut prefs.files_in_root,
                    "Show files in main search",
                    None,
                );
                ui.label(rich_medium("Leave blank for Desktop, Documents and Downloads. Scans up to 25,000 filenames when you open the palette.",12.,p.text_secondary));
                ui.add(
                    egui::TextEdit::singleline(&mut prefs.folder)
                        .hint_text("Custom folder path")
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(14.);
                subsection_header(ui, p, "Local AI chat");
                ui.label(rich_medium("Uses a local Ollama server on port 11434. Enter an installed model name and enable chat under Sources.",12.,p.text_secondary));
                ui.text_edit_singleline(&mut prefs.model);
                ui.add(
                    egui::TextEdit::multiline(&mut prefs.instructions)
                        .hint_text("Optional instructions for local AI")
                        .desired_width(f32::INFINITY)
                        .desired_rows(2),
                );
                if !prefs.pinned.is_empty() && ui.button("Clear palette pins").clicked() {
                    prefs.pinned.clear();
                }
            }
            1 => {
                ui.label(rich_medium("Choose what appears in search. Browser tabs are read only when you open that category. Clipboard history stays in its own category.",12.,p.text_secondary));
                ui.add_space(8.);
                for &(kind, name, _) in SOURCES {
                    let mut enabled = prefs.enabled(kind);
                    ui.push_id(kind as u8, |ui| {
                        if toggle_row(ui, p, None, "source", &mut enabled, name, None) {
                            prefs.disabled.retain(|s| *s != kind);
                            if !enabled {
                                prefs.disabled.push(kind);
                            }
                        }
                    });
                }
            }
            _ => {
                ui.label(rich_medium("Add a reusable text snippet, a web search, or a local script. Enable each type under Sources.",12.,p.text_secondary));
                ui.add_space(8.);
                ui.label(rich_medium("Optional trusted script folder · Only scripts with title and schemaVersion 1 directives are listed.",12.,p.text_secondary));
                ui.add(
                    egui::TextEdit::singleline(&mut prefs.script_dir)
                        .hint_text("Absolute folder path")
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(8.);
                ui.horizontal_wrapped(|ui| {
                    for (kind, label) in [
                        (Source::Snippets, "+ Snippet"),
                        (Source::Links, "+ Quicklink"),
                        (Source::Scripts, "+ Script"),
                    ] {
                        if ui.button(label).clicked() {
                            self.draft = Some(Entry {
                                name: String::new(),
                                kind,
                                value: String::new(),
                            });
                            self.edit = None;
                        }
                    }
                });
                ui.add_space(10.);
                let mut close = false;
                if let Some(d) = &mut self.draft {
                    subsection_header(ui, p, d.kind.label());
                    ui.add(egui::TextEdit::singleline(&mut d.name).hint_text("Name or keyword"));
                    let hint=match d.kind{
                        Source::Snippets=>"Use {date}, {time} and {query} in your text.",
                        Source::Links=>"Enter an https:// address. Use {query} for the search terms.",
                        _=>"Absolute path to a trusted executable or script. No inline shell commands.",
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
                    ui.add_space(10.);
                }
                if close {
                    self.draft = None;
                    self.edit = None;
                }
                let mut remove = None;
                for (i, item) in prefs.entries.iter().enumerate() {
                    ui.push_id(i, |ui| {
                        hairline(ui, p);
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [ui.available_width() - 144., 32.],
                                egui::Label::new(rich_medium(&item.name, 13., p.text_primary))
                                    .truncate(),
                            );
                            if ui.small_button("Edit").clicked() {
                                self.edit = Some(i);
                                self.draft = Some(item.clone());
                            }
                            if ui.small_button("Remove").clicked() {
                                remove = Some(i);
                            }
                        });
                    });
                }
                if let Some(i) = remove {
                    prefs.entries.remove(i);
                    self.edit = None;
                    self.draft = None;
                }
            }
        }
        *slider_dirty |= *prefs != before;
    }
}
