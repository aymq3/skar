//! A row that records a global shortcut.
use super::layout::*;
use crate::commands::hotkey::{Hotkey, Recorder};
use crate::config::AppConfig;
use crate::hud::icons::Icon;
use crate::hud::widgets;
use crate::state::SharedState;
use egui::{Color32, Ui};

/// The shortcut being recorded, by row id. Only one can be recorded at a time.
#[derive(Default)]
pub(super) struct ShortcutUi(Option<(&'static str, Recorder)>);

impl ShortcutUi {
    pub(super) fn is_recording(&self) -> bool {
        self.0.is_some()
    }

    /// Frees the keyboard when the page is left mid-recording.
    pub(super) fn stop(&mut self) {
        self.0 = None;
    }
}

pub(super) struct ShortcutRow {
    pub id: &'static str,
    pub title: &'static str,
    pub value: fn(&mut AppConfig) -> &mut Hotkey,
    pub default: Hotkey,
    /// The other recorded shortcut and what it does, so one key can't do both.
    pub other: (Hotkey, &'static str),
    /// Another app owns the current shortcut.
    pub busy: bool,
}

pub(super) fn shortcut_row(
    g: &mut Group<'_>,
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    shortcuts: &mut ShortcutUi,
    row: ShortcutRow,
) {
    let recording = shortcuts.0.as_ref().is_some_and(|(id, _)| *id == row.id);
    if recording {
        if let Some(result) = shortcuts.0.as_ref().and_then(|(_, r)| r.poll()) {
            shortcuts.0 = None;
            match result {
                Some(hotkey) if hotkey == row.other.0 => {
                    st.set_status(format!("{} is already used for {}", hotkey.label(), row.other.1));
                }
                Some(hotkey) => {
                    *(row.value)(&mut st.config) = hotkey;
                    st.config.save();
                }
                None => {}
            }
        }
    }

    let recording = shortcuts.0.as_ref().is_some_and(|(id, _)| *id == row.id);
    let mut current = *(row.value)(&mut st.config);
    let before = current;
    g.row(
        ui,
        row.id,
        row.title,
        Some(if recording {
            "Press any key or combination. Esc cancels."
        } else {
            "Click to record any key or combination"
        }),
        |ui| {
            let text = if recording {
                "Press keys…".to_owned()
            } else {
                current.label()
            };
            if ui
                .add(egui::Button::new(text).min_size(egui::Vec2::new(150.0, 24.0)))
                .clicked()
            {
                shortcuts.0 = (!recording).then(|| (row.id, Recorder::start(ui.ctx())));
            }
            if recording {
                return;
            }
            if !current.is_off()
                && widgets::icon_btn(
                    ui,
                    Icon::Close,
                    20.0,
                    Color32::TRANSPARENT,
                    pal.text_secondary,
                    "Turn off",
                )
                .clicked()
            {
                current = Hotkey::OFF;
            }
            if row.default != row.other.0 {
                reset_button(ui, pal, &mut current, row.default);
            }
        },
    );
    if current != before {
        *(row.value)(&mut st.config) = current;
        st.config.save();
    }

    let warning = if current.blocks_typing() {
        Some("This key won't type anything while Skar is running.")
    } else if row.busy && !current.is_off() {
        Some("Another app uses this shortcut. Choose another combination.")
    } else {
        None
    };
    if let Some(warning) = warning {
        g.note(ui, |ui| {
            ui.colored_label(pal.theme_palette().warning, warning);
        });
    }
}
