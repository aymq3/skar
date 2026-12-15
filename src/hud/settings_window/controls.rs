use super::layout::*;
#[cfg(any(windows, target_os = "linux"))]
use super::shortcut::{shortcut_row, ShortcutRow};
use crate::platform;
use crate::state::SharedState;
use egui::Ui;
use std::time::Instant;

pub(super) fn draw(
    ui: &mut Ui,
    st: &mut SharedState,
    #[cfg(any(windows, target_os = "linux"))] shortcuts: &mut super::shortcut::ShortcutUi,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
) {
    page_header_with_tab(
        ui,
        st,
        pal,
        highlight,
        "Controls",
        "tab_controls",
        |tabs| &mut tabs.controls,
    );

    group(
        ui,
        pal,
        highlight,
        Some("Volume & brightness pop-up"),
        |g, ui| {
            if g.toggle(
                ui,
                "osd_enabled",
                &mut st.config.osd_enabled,
                "Volume & brightness OSD",
                Some("Show a brief indicator when volume or brightness changes"),
            ) {
                st.config.save();
            }
            let can_hide = platform::can_hide_system_osd();
            ui.add_enabled_ui(st.config.osd_enabled && can_hide, |ui| {
                if g.toggle(
                    ui,
                    "hide_system_osd",
                    &mut st.config.hide_system_osd,
                    "Hide system pop-up",
                    Some(if can_hide {
                        "Turn off the system's own volume and brightness pop-up while Skar runs"
                    } else {
                        "Your desktop has no setting for this"
                    }),
                ) {
                    st.config.save();
                }
            });
        },
    );

    #[cfg(any(windows, target_os = "linux"))]
    group(ui, pal, highlight, Some("Microphone"), |g, ui| {
        let row = ShortcutRow {
            id: "mic_shortcut",
            title: "Mute shortcut",
            value: |config| &mut config.mic_shortcut,
            default: defaults().mic_shortcut,
            other: (st.config.capture_shortcut, "screen capture"),
            busy: st.mic_shortcut_busy,
        };
        shortcut_row(g, ui, st, pal, shortcuts, row);
    });
}
