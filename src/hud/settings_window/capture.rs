use super::layout::*;
#[cfg(any(windows, target_os = "linux"))]
use super::shortcut::{shortcut_row, ShortcutRow};
use crate::config::AppConfig;
use crate::hud::icons::Icon;
use crate::hud::widgets;
use crate::platform;
use crate::state::SharedState;
use egui::{Color32, Ui};
use std::time::Instant;

/// The system folder dialog, open on another thread.
type FolderPicker = Option<std::sync::mpsc::Receiver<Option<std::path::PathBuf>>>;

/// Work the screen-capture settings have running in the background.
#[derive(Default)]
pub(super) struct CaptureUi {
    screenshot_folder: FolderPicker,
    recording_folder: FolderPicker,
}

struct FolderSetting {
    id: &'static str,
    title: &'static str,
    default_name: &'static str,
    chosen: fn(&mut AppConfig) -> &mut String,
    resolve: fn(&str) -> std::path::PathBuf,
}

/// Shows where files are saved, with buttons to open, reset and choose the folder.
fn folder_row(
    g: &mut Group<'_>,
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &SettingsPalette,
    picker: &mut FolderPicker,
    setting: FolderSetting,
) {
    if let Some(rx) = picker.as_ref() {
        match rx.try_recv() {
            Ok(Some(path)) => {
                *(setting.chosen)(&mut st.config) = path.to_string_lossy().into_owned();
                st.config.save();
                *picker = None;
            }
            Ok(None) | Err(std::sync::mpsc::TryRecvError::Disconnected) => *picker = None,
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
    }
    let chosen = (setting.chosen)(&mut st.config).clone();
    let shown = if chosen.is_empty() {
        setting.default_name
    } else {
        &chosen
    };
    g.row(ui, setting.id, setting.title, Some(shown), |ui| {
        let picking = picker.is_some();
        if ui
            .add_enabled_ui(!picking, |ui| {
                widgets::pill_button(
                    ui,
                    "Choose…",
                    pal.hover,
                    pal.text_primary,
                    &pal.theme_palette(),
                )
            })
            .inner
            .clicked()
        {
            let (tx, rx) = std::sync::mpsc::channel();
            *picker = Some(rx);
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let picked = rfd::FileDialog::new().pick_folder();
                let _ = tx.send(picked);
                ctx.request_repaint();
            });
        }
        if !picking && reset_button(ui, pal, (setting.chosen)(&mut st.config), String::new()) {
            st.config.save();
        }
        let open = widgets::icon_btn(
            ui,
            Icon::Folder,
            20.0,
            Color32::TRANSPARENT,
            pal.text_secondary,
            "Open folder",
        );
        if open.clicked() {
            let folder = (setting.resolve)(&chosen);
            // It may not exist before the first file is saved.
            match std::fs::create_dir_all(&folder) {
                Ok(()) => platform::open_path_or_url(&folder.to_string_lossy()),
                Err(err) => st.set_status(format!("Couldn't open the folder: {err}")),
            }
        }
    });
}

pub(super) fn draw(
    ui: &mut Ui,
    st: &mut SharedState,
    capture: &mut CaptureUi,
    #[cfg(any(windows, target_os = "linux"))] shortcuts: &mut super::shortcut::ShortcutUi,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
) {
    page_header(ui, pal, "Capture & recording");

    group(ui, pal, highlight, Some("Screenshots"), |g, ui| {
        #[cfg(any(windows, target_os = "linux"))]
        {
            let row = ShortcutRow {
                id: "capture_shortcut",
                title: "Screen capture shortcut",
                value: |config| &mut config.capture_shortcut,
                default: defaults().capture_shortcut,
                other: (st.config.mic_shortcut, "the microphone"),
                busy: st.capture_shortcut_busy,
            };
            shortcut_row(g, ui, st, pal, shortcuts, row);
        }
        if g.toggle(
            ui,
            "capture_save_without_asking",
            &mut st.config.capture_save_without_asking,
            "Save screenshots without asking",
            None,
        ) {
            st.config.save();
        }
        folder_row(
            g,
            ui,
            st,
            pal,
            &mut capture.screenshot_folder,
            FolderSetting {
                id: "capture_folder",
                title: "Screenshot folder",
                default_name: "Pictures/Screenshots",
                chosen: |config| &mut config.capture_folder,
                resolve: crate::hud::screen_search::screenshot_folder,
            },
        );
    });

    group(ui, pal, highlight, Some("Recording"), |g, ui| {
        if g.toggle(
            ui,
            "tab_recording",
            &mut st.config.enabled_tabs.recording,
            "Recording tab",
            Some("Record the screen with sound"),
        ) {
            st.config.save();
        }
        folder_row(
            g,
            ui,
            st,
            pal,
            &mut capture.recording_folder,
            FolderSetting {
                id: "recording_folder",
                title: "Recordings folder",
                default_name: "Videos/Recordings",
                chosen: |config| &mut config.recording_folder,
                resolve: crate::services::recorder::folder,
            },
        );
        #[cfg(target_os = "linux")]
        {
            if g.toggle(
                ui,
                "record_system_sound",
                &mut st.config.record_system_sound,
                "Record system sound",
                None,
            ) {
                st.config.save();
            }
            if g.toggle(
                ui,
                "record_microphone",
                &mut st.config.record_microphone,
                "Record microphone",
                None,
            ) {
                st.config.save();
            }
        }
    });
}
