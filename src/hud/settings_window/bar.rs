use super::layout::*;
use super::media::fetch_missing_lyrics;
use crate::config::{MediaRightSlot, MediaText, NotchSlot};
use crate::hud::widgets;
use crate::state::{AppStateHandle, SharedState};
use egui::Ui;
use std::time::Instant;

pub(super) fn draw(
    ui: &mut Ui,
    st: &mut SharedState,
    state_handle: &AppStateHandle,
    pal: &SettingsPalette,
    highlight: Option<(&'static str, Instant)>,
) {
    page_header(ui, pal, "Collapsed bar");
    // An upright bar has its slots above each other.
    let upright = st.config.placement.is_vertical();

    group(ui, pal, highlight, Some("Idle"), |g, ui| {
        let slot_items = NotchSlot::ALL.map(|slot| (slot, slot.label()));
        let mut slots_changed = false;
        g.row(ui, "compact_left", if upright { "Top slot" } else { "Left slot" }, None, |ui| {
            slots_changed |= widgets::segmented_control(
                ui,
                "seg_left_slot",
                &mut st.config.compact_left,
                &slot_items,
                &pal.theme_palette(),
            );
        });
        g.row(ui, "compact_right", if upright { "Bottom slot" } else { "Right slot" }, None, |ui| {
            slots_changed |= widgets::segmented_control(
                ui,
                "seg_right_slot",
                &mut st.config.compact_right,
                &slot_items,
                &pal.theme_palette(),
            );
        });
        if slots_changed {
            st.config.save();
        }
        if g.toggle(
            ui,
            "us_date_format",
            &mut st.config.us_date_format,
            "American date format",
            Some("Show Dec 7 instead of 7 Dec"),
        ) {
            st.config.save();
        }
    });

    group(ui, pal, highlight, Some("While music plays"), |g, ui| {
        let mut text_changed = false;
        g.row(
            ui,
            "compact_media_text",
            "Playing text",
            Some("Title shows when there are no synced lyrics"),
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
            g.row(ui, "compact_lyrics_words", "Words at a time", None, |ui| {
                words_changed = widgets::segmented_control(
                    ui,
                    "seg_lyrics_words",
                    &mut st.config.compact_lyrics_words,
                    &[(2, "2"), (3, "3"), (4, "4")],
                    &pal.theme_palette(),
                );
            });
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
        g.row(
            ui,
            "compact_media_right",
            if upright { "Playing bottom slot" } else { "Playing right slot" },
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
    });

    group(ui, pal, highlight, Some("System stats"), |g, ui| {
        if g.toggle(
            ui,
            "show_perf_strip",
            &mut st.config.show_perf_strip_in_compact,
            "Show telemetry strip in collapsed bar",
            Some("Live FPS, CPU, GPU, and RAM"),
        ) {
            st.config.save();
        }
    });
}
