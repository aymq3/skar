use super::layout::*;
use crate::hud::widgets;
use crate::services::lyrics;
use crate::state::{AppStateHandle, SharedState};
use egui::{Color32, RichText, Ui, Vec2};
use std::time::Instant;

pub(super) fn draw(
    ui: &mut Ui,
    st: &mut SharedState,
    state_handle: &AppStateHandle,
    slider_dirty: &mut bool,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
) {
    page_header_with_tab(
        ui,
        st,
        pal,
        highlight,
        "Media",
        "tab_media",
        |tabs| &mut tabs.media,
    );

    group(ui, pal, highlight, None, |g, ui| {
        if g.toggle(
            ui,
            "media_ambient_color",
            &mut st.config.media_ambient_color,
            "Dynamic colors from album art",
            Some("Tint the HUD from album art"),
        ) {
            st.config.save();
        }

        if st.config.media_ambient_color {
            let (_, commit) = g.slider(
                ui,
                "media_blur_pct",
                "Backdrop blur",
                None,
                &mut st.config.media_blur_pct,
                defaults().media_blur_pct,
                0.0,
                100.0,
                "%",
                slider_dirty,
            );
            if commit {
                st.config.save();
            }
        }

        if g.toggle(
            ui,
            "show_lyrics",
            &mut st.config.show_lyrics,
            "Show synced lyrics",
            Some("Live lyrics beside Now Playing"),
        ) {
            st.config.save();
            if st.config.show_lyrics {
                fetch_missing_lyrics(st, state_handle);
            }
        }

        let mut players: Vec<String> = st.seen_players.clone();
        for filtered in &st.config.media_player_filter {
            let trimmed = filtered.trim();
            if !trimmed.is_empty() && !players.iter().any(|p| p.eq_ignore_ascii_case(trimmed)) {
                players.push(trimmed.to_string());
            }
        }
        players.sort_by_key(|a| a.to_ascii_lowercase());

        let mut toggled_player: Option<String> = None;
        g.row(
            ui,
            "media_player_filter",
            "Hidden players",
            Some("Hide specific apps from Now Playing"),
            |ui| {
                if players.is_empty() {
                    ui.label(
                        RichText::new(crate::i18n::ui("None seen yet"))
                            .size(11.5)
                            .color(pal.text_secondary),
                    );
                } else {
                    let theme_pal = pal.theme_palette();
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                        for name in &players {
                            let is_hidden = st
                                .config
                                .media_player_filter
                                .iter()
                                .any(|f| f.eq_ignore_ascii_case(name));
                            let (bg, fg) = if is_hidden {
                                (
                                    Color32::from_rgba_unmultiplied(
                                        pal.accent.r(),
                                        pal.accent.g(),
                                        pal.accent.b(),
                                        36,
                                    ),
                                    pal.accent,
                                )
                            } else {
                                (pal.hover, pal.text_secondary)
                            };
                            if widgets::pill_button(ui, name, bg, fg, &theme_pal).clicked() {
                                toggled_player = Some(name.clone());
                            }
                        }
                    });
                }
            },
        );
        if let Some(name) = toggled_player {
            if let Some(pos) = st
                .config
                .media_player_filter
                .iter()
                .position(|f| f.eq_ignore_ascii_case(&name))
            {
                st.config.media_player_filter.remove(pos);
            } else {
                st.config.media_player_filter.push(name);
            }
            st.config.save();
        }
    });
}

/// Fetches lyrics for the current track after a setting that shows them is turned on.
pub(super) fn fetch_missing_lyrics(st: &SharedState, state_handle: &AppStateHandle) {
    let track_key = st.media.track_key();
    if st.media.has_track() && st.lyrics.track_key != track_key {
        lyrics::fetch_lyrics_async(
            state_handle.clone(),
            st.media.artist.clone(),
            st.media.title.clone(),
            track_key,
        );
    }
}
