use super::layout::*;
use crate::state::SharedState;
use egui::Ui;
use std::time::Instant;

pub(super) fn draw(
    ui: &mut Ui,
    st: &mut SharedState,
    slider_dirty: &mut bool,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
) {
    page_header(ui, pal, "Files & clipboard");

    group(ui, pal, highlight, Some("HUD tabs"), |g, ui| {
        if g.toggle(
            ui,
            "tab_shelf",
            &mut st.config.enabled_tabs.shelf,
            "File shelf tab",
            Some("Drag-and-drop file tray & Wi-Fi QR sharing"),
        ) {
            st.config.save();
        }
        if g.toggle(
            ui,
            "tab_downloads",
            &mut st.config.enabled_tabs.downloads,
            "Downloads tab",
            Some("Live browser downloads & recent files"),
        ) {
            st.config.save();
        }
        if g.toggle(
            ui,
            "tab_clipboard",
            &mut st.config.enabled_tabs.clipboard,
            "Clipboard tab",
            Some("Copied text, images and files"),
        ) {
            st.config.save();
        }
    });

    group(ui, pal, highlight, Some("Clipboard history"), |g, ui| {
        let prefs = &mut st.config.commands;
        let before = prefs.clone();

        g.toggle(
            ui,
            "cmd_pause",
            &mut prefs.clipboard_paused,
            "Pause history",
            Some("Also pauses capture for Skar’s command palette"),
        );

        let default_limit = defaults().commands.clipboard_limit;
        g.row(
            ui,
            "cmd_clip_limit",
            "Unpinned clipboard items",
            None,
            |ui| {
                slider(ui, pal, egui::Slider::new(&mut prefs.clipboard_limit, 1..=200));
                reset_button(ui, pal, &mut prefs.clipboard_limit, default_limit);
            },
        );

        *slider_dirty |= *prefs != before;
    });
}
