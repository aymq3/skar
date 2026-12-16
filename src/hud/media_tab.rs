use crate::hud::icons::{paint_icon, Icon};
use crate::hud::widgets;
use crate::platform::{self, MediaCommand, PlaybackStatus};
use crate::services::lyrics;
use crate::state::{AppStateHandle, SharedState};
use crate::theme::{font_semibold, rich_medium, rich_semibold, ThemePalette};
use egui::{
    Color32, CornerRadius, FontId, Pos2, RichText, ScrollArea, Shape, Stroke, TextureHandle, Ui, Vec2,
};

/// How long the lyrics stay where they were scrolled to before following the song again.
const LYRICS_HOLD_SECS: f64 = 4.0;

pub fn draw_media_tab(
    ui: &mut Ui,
    st: &mut SharedState,
    state_handle: &AppStateHandle,
    pal: &ThemePalette,
    album_tex: Option<&TextureHandle>,
) {
    let time = ui.input(|i| i.time);
    let playing = st.media.status == PlaybackStatus::Playing;
    let play_k = ui
        .ctx()
        .animate_bool_responsive(egui::Id::new("media_playing_k"), playing);

    // Unified flat backlit canvas: 2 columns when lyrics are enabled, sleek centered single-column when disabled
    if st.config.show_lyrics && st.config.lyrics_only && st.media.has_track() {
        draw_lyrics_column(ui, st, state_handle, pal, true);
    } else if st.config.show_lyrics {
        ui.columns(2, |cols| {
            draw_player_column(&mut cols[0], st, pal, album_tex, time, playing, play_k);
            draw_lyrics_column(&mut cols[1], st, state_handle, pal, false);
        });
    } else {
        draw_player_column(ui, st, pal, album_tex, time, playing, play_k);
    }
}

fn draw_player_column(
    ui: &mut Ui,
    st: &mut SharedState,
    pal: &ThemePalette,
    album_tex: Option<&TextureHandle>,
    time: f64,
    playing: bool,
    play_k: f32,
) {
    let position = st.media_position_secs();
    let track_key = st.media.track_key();
    let estimated_duration = st.media.duration_secs <= 0.5;
    let duration = if !estimated_duration {
        Some(st.media.duration_secs)
    } else if st.lyrics.track_key == track_key {
        st.lyrics.duration_secs.filter(|&seconds| position <= seconds + 2.0)
    } else {
        None
    };
    let left_resp = ui.vertical(|ui| {
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                // Smoothly shrink album art to 0.86x and dim by 40% when paused (NotchPixel signature!)
                let box_size = 52.0f32;
                let (slot, _) = ui.allocate_exact_size(Vec2::splat(box_size), egui::Sense::hover());
                let scale = 0.86 + 0.14 * play_k;
                let art_rect = egui::Rect::from_center_size(slot.center(), Vec2::splat(box_size * scale));

                if let Some(tex) = album_tex {
                    egui::Image::from_texture(tex)
                        .corner_radius(10.0)
                        .paint_at(ui, art_rect);
                    let dim_alpha = ((1.0 - play_k) * 105.0) as u8;
                    if dim_alpha > 2 {
                        ui.painter().rect_filled(
                            art_rect,
                            CornerRadius::same(10),
                            Color32::from_rgba_unmultiplied(0, 0, 0, dim_alpha),
                        );
                    }
                } else {
                    ui.painter()
                        .rect_filled(art_rect, CornerRadius::same(10), pal.surface);
                    paint_icon(ui.painter(), Icon::Music, art_rect.center(), 19.0, pal.accent);
                }

                ui.add_space(6.0);

                ui.vertical(|ui| {
                    ui.add_space(6.0);
                    if st.media.has_track() {
                        ui.add(
                            egui::Label::new(rich_semibold(&st.media.title, 13.5, pal.text_primary))
                                .truncate(),
                        );
                        ui.add_space(1.0);
                        let artist = if st.media.artist.is_empty() {
                            "Unknown Artist"
                        } else {
                            &st.media.artist
                        };
                        ui.add(
                            egui::Label::new(
                                RichText::new(artist).size(11.5).color(pal.text_secondary),
                            )
                            .truncate(),
                        );
                    } else {
                        ui.label(rich_semibold(crate::i18n::ui("Nothing playing"), 13.5, pal.text_primary));
                        ui.label(
                            RichText::new(crate::i18n::ui("Spotify · Browser · VLC"))
                                .size(11.0)
                                .color(pal.text_secondary),
                        );
                    }
                });
            });

            ui.add_space(7.0);

            // Draggable sine-wave scrubber (click OR drag to seek + hover timestamp tooltip!)
            let (hit_rect, bar_resp) = ui.allocate_exact_size(
                Vec2::new(ui.available_width() - 6.0, 14.0),
                if duration.is_some() { egui::Sense::click_and_drag() } else { egui::Sense::hover() },
            );
            let drag_id = ui.id().with((&track_key, "scrubber_drag_frac"));
            let mut drag_frac: Option<f64> = ui.data(|d| d.get_temp(drag_id));
            if let Some(duration) = duration {
                if bar_resp.dragged() {
                    if let Some(pos) = bar_resp.interact_pointer_pos() {
                        let f = ((pos.x - hit_rect.min.x) / hit_rect.width().max(1.0))
                            .clamp(0.0, 1.0) as f64;
                        drag_frac = Some(f);
                        ui.data_mut(|d| d.insert_temp(drag_id, f));
                    }
                } else if bar_resp.drag_stopped() {
                    if let Some(f) = drag_frac.take() {
                        ui.data_mut(|d| d.remove::<f64>(drag_id));
                        seek_to(st, f * duration);
                    }
                } else if bar_resp.clicked() {
                    if let Some(pos) = bar_resp.interact_pointer_pos() {
                        let f = ((pos.x - hit_rect.min.x) / hit_rect.width().max(1.0))
                            .clamp(0.0, 1.0) as f64;
                        seek_to(st, f * duration);
                    }
                }
            }

            let shown_pos = drag_frac.zip(duration).map_or_else(|| st.media_position_secs(), |(f, secs)| f * secs);
            let frac = duration.map_or(0.0, |secs| (shown_pos / secs).clamp(0.0, 1.0) as f32);
            let p = ui.painter();
            let mid_y = hit_rect.center().y;
            let split_x = hit_rect.min.x + hit_rect.width() * frac;

            // Unplayed track
            let unplayed = egui::Rect::from_min_max(
                Pos2::new(split_x, mid_y - 1.5),
                Pos2::new(hit_rect.max.x, mid_y + 1.5),
            );
            if unplayed.width() > 0.5 {
                p.rect_filled(unplayed, CornerRadius::same(2), pal.toggle_off);
            }

            // Played segment: living sine wave while playing, flat line when paused
            let played_w = (split_x - hit_rect.min.x).max(0.0);
            if played_w > 1.5 {
                let amp = 2.4 * play_k;
                let steps = ((played_w / 3.0) as usize).clamp(4, 72);
                let mut pts = Vec::with_capacity(steps + 1);
                for i in 0..=steps {
                    let x = hit_rect.min.x + (i as f32 / steps as f32) * played_w;
                    let wave = ((x * 0.24 - time as f32 * 5.2).sin()) * amp;
                    let edge = ((x - hit_rect.min.x) / 8.0)
                        .min((split_x - x) / 8.0)
                        .clamp(0.0, 1.0);
                    pts.push(Pos2::new(x, mid_y + wave * edge));
                }
                p.add(Shape::line(pts, Stroke::new(2.2_f32, pal.accent)));
            }

            // Smoothly animated capsule thumb
            let thumb_t = ui.ctx().animate_bool_responsive(
                bar_resp.id.with("thumb"),
                bar_resp.hovered() || bar_resp.dragged(),
            );
            let thumb_w = 3.0 + 1.4 * thumb_t;
            let thumb_h = 8.5 + 3.0 * thumb_t;
            let thumb = egui::Rect::from_center_size(
                Pos2::new(split_x.clamp(hit_rect.min.x + 2.0, hit_rect.max.x - 2.0), mid_y),
                Vec2::new(thumb_w, thumb_h),
            );
            if duration.is_some() {
                p.rect_filled(thumb, CornerRadius::same(2), pal.text_primary);
            }

            // Hover timestamp preview
            if let Some(secs) = duration {
                if let Some(pos) = bar_resp.hover_pos() {
                    let hf = ((pos.x - hit_rect.min.x) / hit_rect.width().max(1.0))
                        .clamp(0.0, 1.0) as f64;
                    bar_resp.on_hover_text(fmt_time(hf * secs));
                }
            }

            ui.add_space(1.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(fmt_time(shown_pos))
                        .size(9.0)
                        .monospace()
                        .color(pal.text_secondary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(duration.map_or_else(|| "—".to_owned(), |secs| {
                            let time = fmt_time(secs.round());
                            if estimated_duration { format!("≈{time}") } else { time }
                        }))
                            .size(9.0)
                            .monospace()
                            .color(pal.text_secondary),
                    );
                });
            });

            ui.add_space(5.0);

            // Minimalist icon-only transport controls (slightly gray, brighten on hover)
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), 30.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.add_space((ui.available_width() - 96.0).max(0.0) * 0.5);
                    if widgets::icon_btn(
                        ui,
                        Icon::Prev,
                        28.0,
                        Color32::TRANSPARENT,
                        pal.text_secondary,
                        "Previous",
                    )
                    .clicked()
                    {
                        std::thread::spawn(|| platform::send_media_command(MediaCommand::Previous));
                    }
                    let pp_icon = if playing { Icon::Pause } else { Icon::Play };
                    if widgets::icon_btn(
                        ui,
                        pp_icon,
                        30.0,
                        Color32::TRANSPARENT,
                        pal.text_secondary,
                        "Play / Pause",
                    )
                    .clicked()
                    {
                        std::thread::spawn(|| platform::send_media_command(MediaCommand::PlayPause));
                    }
                    if widgets::icon_btn(
                        ui,
                        Icon::Next,
                        28.0,
                        Color32::TRANSPARENT,
                        pal.text_secondary,
                        "Next",
                    )
                    .clicked()
                    {
                        std::thread::spawn(|| platform::send_media_command(MediaCommand::Next));
                    }
                },
            );
        })
        .response;

        // Scroll wheel over media panel adjusts system volume in 5% steps!
        if left_resp.hovered() {
            let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll_y.abs() > 14.0 {
                let dir = if scroll_y > 0.0 { 1 } else { -1 };
                platform::adjust_volume(dir);
                st.set_status(if dir > 0 { "Volume +" } else { "Volume -" });
            }
        }
}

fn draw_lyrics_column(
    ui: &mut Ui,
    st: &mut SharedState,
    state_handle: &AppStateHandle,
    pal: &ThemePalette,
    only: bool,
) {
        let track_key = st.media.track_key();
        let matching_lyrics = st.lyrics.track_key == track_key;
        let position = st.media_position_secs();
        // Right: Clickable Synced Lyrics floating directly on the backlit dark canvas
        ui.vertical(|ui| {
            let rect = ui.available_rect_before_wrap();
            let div_col = if pal.is_light {
                Color32::from_rgba_unmultiplied(0, 0, 0, 22)
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 22)
            };
            let div_h = (rect.height() - 12.0).clamp(80.0, 140.0);
            if !only {
                ui.painter().line_segment(
                    [
                        Pos2::new(rect.min.x - 4.0, rect.min.y + 4.0),
                        Pos2::new(rect.min.x - 4.0, rect.min.y + 4.0 + div_h),
                    ],
                    Stroke::new(1.0_f32, div_col),
                );
            }

            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                // On its own, the lyrics view has to say what is playing.
                let heading = if only { st.media.title.as_str() } else { "Lyrics" };
                let heading_w = (ui.available_width() - 48.0).max(40.0);
                ui.allocate_ui(Vec2::new(heading_w, 18.0), |ui| {
                    ui.add(
                        egui::Label::new(rich_medium(heading, 10.0, pal.text_secondary)).truncate(),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if st.media.has_track()
                        && widgets::icon_btn(
                            ui,
                            Icon::Pin,
                            18.0,
                            Color32::TRANSPARENT,
                            if only { pal.accent } else { pal.text_secondary },
                            if only { "Show player" } else { "Lyrics only" },
                        )
                        .clicked()
                    {
                        st.config.lyrics_only = !only;
                        st.config.save();
                    }
                    if st.media.has_track()
                        && widgets::icon_btn(
                            ui,
                            Icon::Refresh,
                            18.0,
                            Color32::TRANSPARENT,
                            pal.text_secondary,
                            "Refetch lyrics",
                        )
                        .clicked()
                    {
                        lyrics::fetch_lyrics_async(
                            state_handle.clone(),
                            st.media.artist.clone(),
                            st.media.title.clone(),
                            st.media.track_key(),
                        );
                    }
                });
            });
            ui.add_space(3.0);

            if st.media.has_track() && (!matching_lyrics || st.lyrics.loading) {
                ui.horizontal(|ui| {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(crate::i18n::ui("Syncing lyrics..."))
                            .size(11.0)
                            .color(pal.text_secondary),
                    );
                });
            } else if matching_lyrics && !st.lyrics.synced_lines.is_empty() {
                let active = st.lyrics.active_line_index(position);
                let prev_id = ui.id().with((&track_key, "lyrics_last_active"));
                let prev_active: Option<usize> = ui.data(|d| d.get_temp(prev_id)).flatten();
                let active_changed = active != prev_active;
                if active_changed {
                    ui.data_mut(|d| d.insert_temp(prev_id, active));
                }
                // Scrolling by hand pauses auto-follow, so the next line doesn't pull the view back.
                let hold_id = ui.id().with((&track_key, "lyrics_hold_until"));
                let hold: Option<f64> = ui.data(|d| d.get_temp(hold_id));
                // The scroll area clears the wheel movement it uses, so read it first.
                let (now, wheel) = ui.input(|i| (i.time, i.smooth_scroll_delta.y != 0.0));
                let resumed = hold.is_some_and(|until| now >= until);
                if resumed {
                    ui.data_mut(|d| d.remove::<f64>(hold_id));
                }
                let follow = resumed || (active_changed && hold.is_none());
                let mut requested_seek = None;
                let scroll = ScrollArea::vertical()
                    .id_salt(&track_key)
                    .max_height(112.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        egui::Frame::NONE
                            .inner_margin(egui::Margin {
                                left: 4,
                                right: 8,
                                ..Default::default()
                            })
                            .show(ui, |ui| {
                                for (i, line) in st.lyrics.synced_lines.iter().enumerate() {
                                    let is_active = active == Some(i);
                                    let is_past = active.map(|a| i < a).unwrap_or(false);
                                    let col = if is_active {
                                        pal.text_primary
                                    } else if is_past {
                                        pal.text_secondary.gamma_multiply(0.58)
                                    } else {
                                        pal.text_secondary.gamma_multiply(0.80)
                                    };
                                    // Keep fixed 11.5pt font size so lyrics never reflow/jitter while scrolling;
                                    // use real SemiBold vs Regular weight + brightness for hierarchy!
                                    let font = if is_active {
                                        font_semibold(11.5)
                                    } else {
                                        FontId::proportional(11.5)
                                    };
                                    let display_text = if line.text.trim().is_empty() {
                                        "♪"
                                    } else {
                                        line.text.as_str()
                                    };
                                    let wrap_w = ui.available_width();
                                    let (rect, resp) = {
                                        let size = ui
                                            .painter()
                                            .layout(
                                                display_text.to_string(),
                                                font.clone(),
                                                col,
                                                wrap_w,
                                            )
                                            .size();
                                        ui.allocate_exact_size(size, egui::Sense::click())
                                    };
                                    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                                    let hovered = resp.hovered();
                                    // Soft accent glow pill behind the hovered line so it reads as clickable-to-seek.
                                    if hovered {
                                        let pill = rect.expand2(Vec2::new(6.0, 2.0));
                                        let a = pal.accent;
                                        ui.painter().rect_filled(
                                            pill,
                                            CornerRadius::same(6),
                                            Color32::from_rgba_unmultiplied(a.r(), a.g(), a.b(), 34),
                                        );
                                        ui.painter().rect_stroke(
                                            pill,
                                            CornerRadius::same(6),
                                            Stroke::new(
                                                0.8_f32,
                                                Color32::from_rgba_unmultiplied(
                                                    a.r(), a.g(), a.b(), 90,
                                                ),
                                            ),
                                            egui::StrokeKind::Inside,
                                        );
                                    }
                                    let text_col = if hovered {
                                        lerp_color(col, pal.text_primary, 0.85)
                                    } else {
                                        col
                                    };
                                    let galley = ui.painter().layout(
                                        display_text.to_string(),
                                        font,
                                        text_col,
                                        wrap_w,
                                    );
                                    ui.painter().galley(rect.min, galley, text_col);
                                    if resp.clicked() {
                                        requested_seek = Some(line.time_secs.max(0.0));
                                    }
                                    if is_active && follow {
                                        resp.scroll_to_me(Some(egui::Align::Center));
                                    }
                                    ui.add_space(2.0);
                                }
                            });
                    });
                let scrolled = ui.input(|i| {
                    let inside = |pos: Option<Pos2>| pos.is_some_and(|p| scroll.inner_rect.contains(p));
                    let drag = i.pointer.is_decidedly_dragging() && inside(i.pointer.press_origin());
                    (wheel && inside(i.pointer.hover_pos())) || drag
                });
                if scrolled {
                    ui.data_mut(|d| d.insert_temp(hold_id, now + LYRICS_HOLD_SECS));
                }
                if let Some(target) = requested_seek {
                    ui.data_mut(|d| d.remove::<f64>(hold_id));
                    seek_to(st, target);
                }
            } else if let Some(plain) = st.lyrics.plain_lyrics.as_ref().filter(|_| matching_lyrics) {
                ScrollArea::vertical().max_height(100.0).show(ui, |ui| {
                    ui.label(RichText::new(plain).size(10.5).color(pal.text_primary));
                });
            } else {
                ui.add_space(26.0);
                ui.horizontal(|ui| {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(crate::i18n::ui("Synced lyrics appear here"))
                            .size(11.0)
                            .color(pal.text_secondary.gamma_multiply(0.75)),
                    );
                });
            }
        });
}

fn seek_to(st: &mut SharedState, target: f64) {
    st.start_media_seek(target);
    // Tests must not touch the music playing on this computer.
    if cfg!(test) {
        return;
    }
    std::thread::spawn(move || platform::send_media_command(MediaCommand::SeekTo(target)));
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgba_unmultiplied(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8,
        (a.a() as f32 + (b.a() as f32 - a.a() as f32) * t) as u8,
    )
}

fn fmt_time(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{:02}:{:02}", s / 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;
    use crate::state::LyricLine;
    use egui::{Event, PointerButton, Rect};
    use std::sync::{Arc, Mutex};

    struct Tab {
        ctx: egui::Context,
        state: AppStateHandle,
        time: f64,
    }

    impl Tab {
        fn new() -> Self {
            let mut st = SharedState::new(AppConfig {
                lyrics_only: true,
                reduce_motion: true,
                ..Default::default()
            });
            st.media.title = "Song".into();
            st.media.artist = "Artist".into();
            st.media.duration_secs = 400.0;
            // Paused, so the position only changes when the test sets it.
            st.media.status = PlaybackStatus::Paused;
            st.lyrics.track_key = st.media.track_key();
            st.lyrics.synced_lines = (0..40)
                .map(|i| LyricLine {
                    time_secs: i as f64 * 10.0,
                    text: format!("line {i}"),
                    word_times: Vec::new(),
                    end_secs: None,
                })
                .collect();
            let ctx = egui::Context::default();
            crate::install_modern_fonts(&ctx);
            Self { ctx, state: Arc::new(Mutex::new(st)), time: 0.0 }
        }

        /// Draws one frame and returns where the given line was drawn.
        fn frame(&mut self, events: Vec<Event>, line: usize) -> Rect {
            self.time += 0.05;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 200.0))),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let out = self.ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let mut st = self.state.lock().unwrap();
                    let pal = ThemePalette::from_config(
                        st.config.theme,
                        st.config.pastel_palette,
                        &st.config.custom_theme,
                    );
                    draw_media_tab(ui, &mut st, &self.state, &pal, None);
                });
            });
            let wanted = format!("line {line}");
            out.shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == wanted => {
                        Some(Rect::from_min_size(t.pos, t.galley.size()))
                    }
                    _ => None,
                })
                .expect("the line should be drawn")
        }

        fn settle(&mut self, line: usize) -> f32 {
            for _ in 0..30 {
                self.frame(vec![], line);
            }
            self.frame(vec![], line).center().y
        }
    }

    fn button(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }
    }

    #[test]
    fn dragging_lyrics_scrolls_and_pauses_following() {
        let mut tab = Tab::new();
        tab.state.lock().unwrap().media.position_secs = 200.0;
        let start = tab.settle(20);
        let from = Pos2::new(40.0, start);

        tab.frame(vec![Event::PointerMoved(from), button(from, true)], 20);
        for step in 1..=5 {
            tab.frame(vec![Event::PointerMoved(from - Vec2::new(0.0, step as f32 * 8.0))], 20);
        }
        let end = from - Vec2::new(0.0, 40.0);
        let dragged = tab.frame(vec![button(end, false)], 20).center().y;
        assert!((dragged - (start - 40.0)).abs() < 3.0, "{start} -> {dragged}");
        // A drag is not a click.
        assert_eq!(tab.state.lock().unwrap().media.position_secs, 200.0);

        // The next line must not pull the view back yet.
        tab.state.lock().unwrap().media.position_secs = 210.0;
        tab.frame(vec![Event::PointerGone], 21);
        let held = tab.settle(21);
        assert!(held < start - 10.0, "followed too early: {held}");
        // After the pause it follows the song again.
        tab.time += LYRICS_HOLD_SECS;
        let followed = tab.settle(21);
        assert!((followed - start).abs() < 3.0, "{start} vs {followed}");
    }

    #[test]
    fn clicking_a_line_seeks_to_it() {
        let mut tab = Tab::new();
        tab.state.lock().unwrap().media.position_secs = 200.0;
        tab.settle(20);
        let target = tab.frame(vec![], 22).center();
        tab.frame(vec![Event::PointerMoved(target), button(target, true)], 22);
        tab.frame(vec![button(target, false)], 22);
        assert_eq!(tab.state.lock().unwrap().media.position_secs, 220.0);
    }
}
