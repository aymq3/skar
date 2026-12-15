use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    ui: &mut Ui,
    st: &mut SharedState,
    state_handle: &AppStateHandle,
    city_draft: &mut String,
    slider_dirty: &mut bool,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
) {
    page_header(
        ui,
        pal,
        "Media & Weather",
        "Now playing, lyrics, and live conditions.",
    );
    subsection_header(ui, pal, "Weather");

    let mut submit_weather = false;
    setting_row(
        ui,
        pal,
        highlight,
        "weather_city",
        "Weather location",
        Some("City or region for live conditions"),
        |ui| {
            let resp = widgets::sleek_input(
                ui,
                city_draft,
                "City or region",
                220.0,
                &pal.theme_palette(),
            );
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                submit_weather = true;
            }
            if widgets::pill_button(
                ui,
                "Save & Refresh",
                pal.text_primary,
                pal.canvas_bg,
                &pal.theme_palette(),
            )
            .clicked()
            {
                submit_weather = true;
            }
        },
    );

    if submit_weather {
        st.config.weather_city = city_draft.trim().to_string();
        st.config.save();
        weather::refresh_weather_now(state_handle.clone());
        let status = if st.config.weather_city.is_empty() {
            "Updating weather using IP location".to_string()
        } else {
            format!("Updating weather for {}", st.config.weather_city)
        };
        st.set_status(status);
    }

    let temp_text = match st.weather.temp_c {
        Some(temp) if st.config.weather_fahrenheit => {
            format!("{:.0}°F", temp * 9.0 / 5.0 + 32.0)
        }
        Some(temp) => format!("{:.0}°C", temp),
        None => "--".to_string(),
    };
    let current_line = if st.weather.city.trim().is_empty() {
        "Waiting for weather data...".to_string()
    } else {
        format!(
            "Current: {} · {} · {}",
            st.weather.city, st.weather.condition, temp_text
        )
    };
    ui.label(
        RichText::new(current_line)
            .size(11.5)
            .color(pal.text_secondary),
    );

    if toggle_row(
        ui,
        pal,
        highlight,
        "weather_fahrenheit",
        &mut st.config.weather_fahrenheit,
        "Use Fahrenheit (°F)",
        None,
    ) {
        st.config.save();
    }

    ui.add_space(6.0);
    subsection_header(ui, pal, "Now Playing");

    if toggle_row(
        ui,
        pal,
        highlight,
        "media_ambient_color",
        &mut st.config.media_ambient_color,
        "Dynamic colors from album art",
        Some("Tint the HUD from album art"),
    ) {
        st.config.save();
    }

    if st.config.media_ambient_color {
        let (_, commit) = slider_row(
            ui,
            pal,
            highlight,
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

    if toggle_row(
        ui,
        pal,
        highlight,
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

    let mut text_changed = false;
    setting_row(
        ui,
        pal,
        highlight,
        "compact_media_text",
        "Playing text",
        Some("Collapsed notch; title shows when there are no synced lyrics"),
        |ui| {
            text_changed = widgets::segmented_control(
                ui,
                "seg_media_text",
                &mut st.config.compact_media_text,
                &[
                    (MediaText::Title, MediaText::Title.label()),
                    (MediaText::Lyrics, MediaText::Lyrics.label()),
                ],
                &pal.theme_palette(),
            );
        },
    );
    if text_changed {
        st.config.save();
        if st.config.compact_media_text == MediaText::Lyrics {
            fetch_missing_lyrics(st, state_handle);
        }
    }

    if st.config.compact_media_text == MediaText::Lyrics {
        let mut words_changed = false;
        setting_row(
            ui,
            pal,
            highlight,
            "compact_lyrics_words",
            "Words at a time",
            None,
            |ui| {
                words_changed = widgets::segmented_control(
                    ui,
                    "seg_lyrics_words",
                    &mut st.config.compact_lyrics_words,
                    &[(2, "2"), (3, "3"), (4, "4")],
                    &pal.theme_palette(),
                );
            },
        );
        if words_changed {
            st.config.save();
        }
    }

    let media_slots = [
        (
            MediaRightSlot::Visualizer,
            MediaRightSlot::Visualizer.label(),
        ),
        (MediaRightSlot::Time, MediaRightSlot::Time.label()),
        (MediaRightSlot::Date, MediaRightSlot::Date.label()),
        (MediaRightSlot::Weather, MediaRightSlot::Weather.label()),
        (MediaRightSlot::Battery, MediaRightSlot::Battery.label()),
        (MediaRightSlot::Off, MediaRightSlot::Off.label()),
    ];
    let mut slot_changed = false;
    setting_row(
        ui,
        pal,
        highlight,
        "compact_media_right",
        "Playing right slot",
        Some("Replaces the EQ visualizer"),
        |ui| {
            slot_changed = widgets::segmented_control(
                ui,
                "seg_media_right_slot",
                &mut st.config.compact_media_right,
                &media_slots,
                &pal.theme_palette(),
            );
        },
    );
    if slot_changed {
        st.config.save();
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
    setting_row(
        ui,
        pal,
        highlight,
        "media_player_filter",
        "Hidden players",
        Some("Hide specific apps from Now Playing"),
        |ui| {
            if players.is_empty() {
                ui.label(
                    RichText::new("None seen yet")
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
}

/// Fetches lyrics for the current track after a setting that shows them is turned on.
fn fetch_missing_lyrics(st: &SharedState, state_handle: &AppStateHandle) {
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
