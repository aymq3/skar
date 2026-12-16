use crate::hud::icons::{paint_icon, Icon};
use crate::hud::widgets;
use crate::platform::PlaybackStatus;
use crate::state::{AppStateHandle, OsdKind, SharedState};
use crate::theme::{rich_medium, rich_semibold, ThemePalette};
use chrono::Local;
use egui::{Color32, Pos2, Rect, Stroke, TextureHandle, Ui, Vec2};
use crate::i18n::t;
use std::time::{Duration, Instant};

/// Returns `true` if an interactive button (Toast Snooze / Dismiss, or Recording Stop) was
/// clicked so the HUD does not also expand on the same click.
pub fn draw_compact_bar(
    ui: &mut Ui,
    st: &mut SharedState,
    state_handle: &AppStateHandle,
    pal: &ThemePalette,
    album_tex: Option<&TextureHandle>,
    time_secs: f64,
) -> bool {
    let mut consumed_click = false;
    // Transient Volume / Brightness OSD (covers everything, even a toast, for ~1.5 s)
    if let Some((osd, alpha)) = osd_active(st, Instant::now()) {
        ui.horizontal_centered(|ui| {
            ui.set_opacity(alpha);
                    ui.spacing_mut().item_spacing.x = 8.0;
                    match osd.kind {
                        OsdKind::Volume | OsdKind::Brightness => {
                            let (icon, icon_col) = match osd.kind {
                                OsdKind::Volume if osd.muted => (Icon::VolumeMuted, pal.danger),
                                OsdKind::Volume => (Icon::Volume, pal.text_primary),
                                OsdKind::Brightness => (Icon::Sun, pal.text_primary),
                                _ => unreachable!(),
                            };
                            let (icon_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                            paint_icon(ui.painter(), icon, icon_rect.center(), 13.0, icon_col);

                            let bar_w = (ui.available_width() - 46.0).max(40.0);
                            let (bar_alloc, _) =
                                ui.allocate_exact_size(Vec2::new(bar_w, 12.0), egui::Sense::hover());
                            let track =
                                Rect::from_center_size(bar_alloc.center(), Vec2::new(bar_w, 7.0));
                            let p = ui.painter();
                            p.rect_filled(track, 3.5, pal.toggle_off);
                            let frac = if osd.kind == OsdKind::Volume && osd.muted {
                                0.0
                            } else {
                                (osd.value as f32 / 100.0).clamp(0.0, 1.0)
                            };
                            if frac > 0.01 {
                                let fill_w = (bar_w * frac).max(7.0);
                                let fill = Rect::from_min_size(track.min, Vec2::new(fill_w, 7.0));
                                p.rect_filled(fill, 3.5, pal.accent);
                            }
                            ui.label(rich_semibold(format!("{}%", osd.value), 12.0, pal.text_primary));
                        }
                        OsdKind::BluetoothConnected => {
                            let (icon_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                            paint_icon(
                                ui.painter(),
                                Icon::Bluetooth,
                                icon_rect.center(),
                                13.0,
                                pal.accent,
                            );
                            if let Some(pct) = osd.battery_pct {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = 5.0;
                                        let col = if pct <= 20 {
                                            pal.danger
                                        } else {
                                            pal.text_primary
                                        };
                                        ui.label(rich_semibold(format!("{pct}%"), 11.0, col));
                                        let (bat_rect, _) = ui.allocate_exact_size(
                                            Vec2::splat(15.0),
                                            egui::Sense::hover(),
                                        );
                                        paint_icon(
                                            ui.painter(),
                                            Icon::Battery(pct),
                                            bat_rect.center(),
                                            13.0,
                                            col,
                                        );
                                    },
                                );
                            } else {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let (dot_rect, _) = ui.allocate_exact_size(
                                            Vec2::splat(8.0),
                                            egui::Sense::hover(),
                                        );
                                        ui.painter().circle_filled(
                                            dot_rect.center(),
                                            3.2,
                                            pal.success,
                                        );
                                    },
                                );
                            }
                        }
                        OsdKind::BluetoothDisconnected => {
                            let (icon_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                            paint_icon(
                                ui.painter(),
                                Icon::Bluetooth,
                                icon_rect.center(),
                                13.0,
                                pal.text_secondary,
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let (dot_rect, _) = ui.allocate_exact_size(
                                        Vec2::splat(8.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().circle_filled(
                                        dot_rect.center(),
                                        3.2,
                                        pal.danger,
                                    );
                                },
                            );
                        }
                    }
                });
                return false;
    }

    // Active toast / in-game reminder banner
    if let Some(toast) = st.active_toast.clone() {
        let mut dismiss = false;
        let mut snooze_5m = false;
        ui.horizontal_centered(|ui| {
            let dot_col = if toast.is_reminder {
                pal.warning
            } else {
                pal.accent
            };
            let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
            ui.painter().circle_filled(dot_rect.center(), 3.5, dot_col);
            let toast_right_reserve = if toast.is_reminder { 62.0 } else { 26.0 };
            let toast_max_w = (ui.available_width() - toast_right_reserve).max(40.0);
            ui.allocate_ui(Vec2::new(toast_max_w, ui.available_height()), |ui| {
                ui.add(
                    egui::Label::new(rich_semibold(&toast.title, 11.5, pal.text_primary))
                        .truncate(),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::icon_btn(
                    ui,
                    Icon::Close,
                    18.0,
                    pal.surface_hover,
                    pal.text_secondary,
                    &t!("toast.dismiss"),
                )
                .clicked()
                {
                    dismiss = true;
                    consumed_click = true;
                }
                if toast.is_reminder
                    && widgets::pill_button(ui, "5m", pal.surface_hover, pal.text_primary, pal)
                        .on_hover_text(&*t!("toast.snooze_5m"))
                        .clicked()
                {
                    snooze_5m = true;
                    dismiss = true;
                    consumed_click = true;
                }
            });
        });
        if snooze_5m {
            st.snoozed_reminders
                .push((Instant::now() + Duration::from_secs(5 * 60), toast.title));
            st.set_status(crate::i18n::ui("Snoozed 5 min"));
        }
        if dismiss {
            st.active_toast = None;
        }
        return consumed_click;
    }

    // Apple iPhone Dynamic Island compact pill:
    // Leading: Concentric album art thumbnail (or clock when idle)
    // Trailing: Album-tinted 4-bar audio visualizer + minimal status glyphs
    // Show media in the collapsed notch ONLY while actively playing; when paused,
    // return the notch to clean idle slots while keeping the last track in the expanded Media tab.
    let show_compact_media = show_compact_media(st);
    let (agent_attention, agent_running) = agent_status_flags(st);

    ui.horizontal_centered(|ui| {
        if show_compact_media {
            draw_album_thumb(ui, album_tex, pal);
            // Reserve exact space for the trailing wing (media right slot + status glyphs)
            // so long media titles truncate cleanly with "…" BEFORE reaching the right wing.
            let mut right_reserve = match st.config.compact_media_right {
                crate::config::MediaRightSlot::Visualizer => 26.0_f32,
                crate::config::MediaRightSlot::Time => 42.0_f32,
                crate::config::MediaRightSlot::Date => 48.0_f32,
                crate::config::MediaRightSlot::Weather => 40.0_f32,
                crate::config::MediaRightSlot::Battery => 26.0_f32,
                crate::config::MediaRightSlot::Off => 8.0_f32,
            };
            if has_unread_notifications(st) {
                right_reserve += 12.0;
            }
            if agent_attention || agent_running {
                right_reserve += 18.0;
            }
            if st.focus.running {
                right_reserve += 58.0;
            }
            if st.countdown.running() {
                right_reserve += 58.0;
            }
            if st.recording.active() {
                right_reserve += 58.0;
            }
            if st.mic_call.call_active {
                right_reserve += 59.0;
            } else if st.mic_call.mic_muted {
                right_reserve += 18.0;
            }
            if st.config.show_perf_strip_in_compact {
                right_reserve += 216.0;
            }
            let title_max_w = (ui.available_width() - right_reserve).max(28.0);
            if st.config.compact_media_text == crate::config::MediaText::Lyrics {
                draw_lyric_words(ui, st, pal, title_max_w, time_secs);
            } else {
                ui.allocate_ui(Vec2::new(title_max_w, ui.available_height()), |ui| {
                    ui.add(
                        egui::Label::new(rich_semibold(&st.media.title, 11.5, pal.text_primary))
                            .truncate(),
                    );
                });
            }
        } else {
            let slot = st.config.compact_left;
            draw_notch_slot(ui, st, slot, pal);
        }

        // Optional ultra-slim Game Strip (FPS · CPU % °C · GPU % °C · RAM G)
        if st.config.show_perf_strip_in_compact {
            let cpu_t = st
                .perf
                .cpu_temp_c
                .map(|t| format!(" {:.0}°C", t))
                .unwrap_or_default();
            let gpu_t = st
                .perf
                .gpu
                .temp_c
                .map(|t| format!(" {:.0}°C", t))
                .unwrap_or_default();
            let gpu_u = st
                .perf
                .gpu
                .usage_pct
                .map(|g| format!("G{:2.0}%{}", g, gpu_t))
                .unwrap_or_else(|| format!("G--{}", gpu_t));
            let strip = format!(
                "{:.0}fps · C{:2.0}%{} · {} · {:.1}G",
                st.perf.fps, st.perf.cpu_pct, cpu_t, gpu_u, st.perf.ram_used_gb
            );
            ui.label(
                egui::RichText::new(strip)
                    .size(9.5)
                    .monospace()
                    .color(pal.text_secondary),
            );
        }

        // Trailing wing
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 5.0;

            if show_compact_media {
                match st.config.compact_media_right {
                    crate::config::MediaRightSlot::Visualizer => {
                        draw_dynamic_eq(
                            ui,
                            pal.accent,
                            // The capture is taken before the speaker volume, so mute is checked here.
                            is_eq_muted(st),
                        );
                    }
                    crate::config::MediaRightSlot::Time => {
                        draw_notch_slot(ui, st, crate::config::NotchSlot::Time, pal);
                    }
                    crate::config::MediaRightSlot::Date => {
                        draw_notch_slot(ui, st, crate::config::NotchSlot::Date, pal);
                    }
                    crate::config::MediaRightSlot::Weather => {
                        draw_notch_slot(ui, st, crate::config::NotchSlot::Weather, pal);
                    }
                    crate::config::MediaRightSlot::Battery => {
                        draw_notch_slot(ui, st, crate::config::NotchSlot::Battery, pal);
                    }
                    crate::config::MediaRightSlot::Off => {}
                }
            }

            if has_unread_notifications(st) {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(7.0), egui::Sense::hover());
                ui.painter().circle_filled(r.center(), 3.2, pal.danger);
            }

            if agent_attention || agent_running {
                draw_agent_pulse(ui, agent_attention, pal, time_secs);
            }

            if !show_compact_media {
                let slot = st.config.compact_right;
                draw_notch_slot(ui, st, slot, pal);
            }

            if st.focus.running {
                ui.label(
                    egui::RichText::new(st.focus.format_remaining())
                        .size(10.0)
                        .monospace()
                        .color(pal.accent),
                );
                draw_mini_ring(ui, st.focus.progress(), pal.accent, pal.toggle_off);
            }

            if st.countdown.running() {
                let now = Instant::now();
                ui.label(
                    egui::RichText::new(st.countdown.format(now))
                        .size(10.0)
                        .monospace()
                        .color(pal.accent),
                );
                draw_mini_ring(ui, st.countdown.progress(now), pal.accent, pal.toggle_off);
            }

            if st.recording.active() {
                let secs = st.recording.elapsed(Instant::now()).as_secs();
                ui.label(
                    egui::RichText::new(format!("{:02}:{:02}", secs / 60, secs % 60))
                        .size(10.0)
                        .monospace()
                        .color(pal.danger),
                );
                if widgets::icon_btn(
                    ui,
                    Icon::Stop,
                    16.0,
                    pal.surface_hover,
                    pal.danger,
                    "Stop and save",
                )
                .clicked()
                {
                    if !cfg!(test) {
                        crate::services::recorder::stop(state_handle);
                    }
                    consumed_click = true;
                }
            }

            if st.mic_call.mic_muted {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(13.0), egui::Sense::hover());
                paint_icon(ui.painter(), Icon::MicOff, r.center(), 11.5, pal.danger);
            } else if st.mic_call.call_active {
                ui.label(
                    egui::RichText::new(st.mic_call.format_timer())
                        .size(10.0)
                        .monospace()
                        .color(pal.success),
                );
                let (r, _) = ui.allocate_exact_size(Vec2::splat(13.0), egui::Sense::hover());
                paint_icon(ui.painter(), Icon::Mic, r.center(), 11.5, pal.success);
            }
        });
    });
    consumed_click
}

/// What `draw_lyric_words` showed last, to roll from it to the next words.
#[derive(Clone, Default)]
struct LyricRoll {
    key: Option<(usize, usize)>,
    text: String,
    previous: String,
    changed_at: f64,
}

/// The words being sung, rolling up as they change. Shows the title when there are none.
fn draw_lyric_words(
    ui: &mut Ui,
    st: &SharedState,
    pal: &ThemePalette,
    max_width: f32,
    time_secs: f64,
) {
    const ROLL_SECS: f64 = 0.24;
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(max_width, ui.available_height()),
        egui::Sense::hover(),
    );
    let group = (st.lyrics.track_key == st.media.track_key())
        .then(|| {
            crate::services::lyrics::group_at(
                &st.lyrics,
                st.media_position_secs(),
                st.config.compact_lyrics_words.clamp(2, 4) as usize,
            )
        })
        .flatten();
    let (key, text, sung_chars) = match group {
        Some(g) => (Some(g.key), g.text, g.sung_chars),
        None => (None, st.media.title.clone(), None),
    };

    let id = egui::Id::new("compact_lyric_roll");
    let mut roll: LyricRoll = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    if roll.key != key || roll.text != text {
        roll = LyricRoll {
            key,
            previous: std::mem::replace(&mut roll.text, text),
            text: roll.text,
            changed_at: time_secs,
        };
        ui.data_mut(|d| d.insert_temp(id, roll.clone()));
    }
    let progress = ((time_secs - roll.changed_at) / ROLL_SECS).clamp(0.0, 1.0) as f32;
    let progress = if st.config.reduce_motion { 1.0 } else { progress };
    let eased = 1.0 - (1.0 - progress).powi(3);

    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let layout = |text: &str, color: Color32| {
        let mut job = egui::text::LayoutJob::simple_singleline(
            text.to_owned(),
            crate::theme::font_semibold(11.5),
            color,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(max_width);
        painter.layout_job(job)
    };
    let top = |height: f32, offset: f32| {
        Pos2::new(rect.min.x, rect.center().y - height * 0.5 + offset * rect.height() * 0.7)
    };

    if progress < 1.0 {
        let color = pal.text_primary.gamma_multiply(1.0 - eased);
        let old = layout(&roll.previous, color);
        painter.galley(top(old.size().y, -eased), old, color);
        ui.ctx().request_repaint();
    }
    let opacity = if progress < 1.0 { eased } else { 1.0 };
    let bright = pal.text_primary.gamma_multiply(opacity);
    let Some(sung) = sung_chars else {
        let words = layout(&roll.text, bright);
        painter.galley(top(words.size().y, 1.0 - eased), words, bright);
        return;
    };

    // Word by word: the whole phrase dimmed, with the sung part bright on top.
    let dim = pal.text_primary.gamma_multiply(0.45 * opacity);
    let words = layout(&roll.text, dim);
    let pos = top(words.size().y, 1.0 - eased);
    let edge = words.rows.first().map_or(0.0, |row| {
        let x = |i: usize| row.glyphs.get(i).map_or(row.rect.max.x, |g| g.pos.x);
        let whole = sung as usize;
        x(whole) + (x(whole + 1) - x(whole)) * sung.fract()
    });
    let sung_rect = Rect::from_min_max(rect.min, Pos2::new(pos.x + edge, rect.max.y));
    painter.galley(pos, words, dim);
    painter
        .with_clip_rect(sung_rect.intersect(painter.clip_rect()))
        .galley(pos, layout(&roll.text, bright), bright);
    ui.ctx().request_repaint_after(Duration::from_millis(33));
}

/// Draws one compact notch slot. Clicking Time or Date requests the calendar month view when enabled.
fn draw_notch_slot(
    ui: &mut Ui,
    st: &mut SharedState,
    slot: crate::config::NotchSlot,
    pal: &ThemePalette,
) {
    use crate::config::NotchSlot;
    let sense = if st.config.enabled_tabs.widgets {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    match slot {
        NotchSlot::Off => {}
        NotchSlot::Time => {
            let now_str = Local::now().format("%H:%M").to_string();
            if ui
                .add(egui::Label::new(rich_semibold(now_str, 11.5, pal.text_primary)).sense(sense))
                .clicked()
                && st.config.enabled_tabs.widgets
            {
                st.calendar_requested = true;
            }
        }
        NotchSlot::Date => {
            let fmt = if st.config.us_date_format {
                "%b %-d"
            } else {
                "%-d %b"
            };
            let date_str = Local::now().format(fmt).to_string();
            if ui
                .add(egui::Label::new(rich_medium(date_str, 11.5, pal.text_primary)).sense(sense))
                .clicked()
                && st.config.enabled_tabs.widgets
            {
                st.calendar_requested = true;
            }
        }
        NotchSlot::Weather => {
            if let Some(temp_c) = st.weather.temp_c {
                let display_t = if st.config.weather_fahrenheit {
                    format!("{:.0}°F", temp_c * 9.0 / 5.0 + 32.0)
                } else {
                    format!("{:.0}°C", temp_c)
                };
                ui.label(rich_medium(display_t, 11.5, pal.text_primary));
            }
        }
        NotchSlot::Battery => {
            draw_battery_ring(ui, st, pal);
        }
    }
}

pub(super) fn osd_active(st: &SharedState, now: Instant) -> Option<(crate::state::ControlsOsd, f32)> {
    if !st.config.osd_enabled {
        return None;
    }
    let osd = st.controls.osd?;
    if osd.age(now) >= crate::state::ControlsOsd::VISIBLE_SECS {
        return None;
    }
    let alpha = if st.config.reduce_motion {
        1.0
    } else {
        osd.eased(now)
    };
    Some((osd, alpha))
}

pub(super) fn show_compact_media(st: &SharedState) -> bool {
    st.media.has_track() && st.media.status == PlaybackStatus::Playing
}

pub(super) fn agent_status_flags(st: &SharedState) -> (bool, bool) {
    if !st.config.enabled_tabs.agents {
        return (false, false);
    }
    let attention = st
        .agents
        .iter()
        .any(|a| a.status == crate::services::agents::AgentStatus::NeedsAttention);
    let running = st
        .agents
        .iter()
        .any(|a| a.status == crate::services::agents::AgentStatus::Running);
    (attention, running)
}

pub(super) fn has_unread_notifications(st: &SharedState) -> bool {
    !st.config.dnd_enabled && st.config.enabled_tabs.notifications && st.unread_notifications > 0
}

pub(super) fn is_eq_muted(st: &SharedState) -> bool {
    st.controls.muted || (st.controls.volume_initialized && st.controls.volume == 0)
}

pub(super) fn draw_album_thumb(
    ui: &mut Ui,
    album_tex: Option<&TextureHandle>,
    pal: &ThemePalette,
) {
    if let Some(tex) = album_tex {
        ui.add(
            egui::Image::from_texture(tex)
                .fit_to_exact_size(Vec2::splat(19.0))
                .corner_radius(5.5),
        );
    } else {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(18.0), egui::Sense::hover());
        ui.painter().rect_filled(r, 5.5, pal.accent_soft);
        paint_icon(ui.painter(), Icon::Music, r.center(), 10.5, pal.accent);
    }
}

pub(super) fn draw_agent_pulse(ui: &mut Ui, attention: bool, pal: &ThemePalette, time_secs: f64) {
    let col = if attention { pal.warning } else { pal.accent };
    let speed = if attention { 4.2 } else { 2.8 };
    let pulse = (time_secs * speed).sin() * 0.5 + 0.5;
    let alpha = (145.0 + pulse * 110.0) as u8;
    let icon_col = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), alpha);
    let (r, _) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
    paint_icon(ui.painter(), Icon::Terminal, r.center(), 11.5, icon_col);
    ui.ctx().request_repaint_after(Duration::from_millis(90));
}

pub(super) fn draw_battery_ring(ui: &mut Ui, st: &SharedState, pal: &ThemePalette) {
    if let Some(pct) = st.battery.percent {
        let frac = (pct as f32 / 100.0).clamp(0.0, 1.0);
        let ring_col = if pct > 20 { pal.success } else { pal.danger };
        let (r, resp) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
        let center = r.center();
        let radius = 6.2_f32;
        let p = ui.painter();

        // Hollow circular track
        p.circle_stroke(center, radius, egui::Stroke::new(1.8_f32, pal.toggle_off));

        // Progress arc clockwise from 12 o'clock
        let segs = ((frac * 28.0).ceil() as usize).max(2);
        if frac > 0.01 {
            let mut pts = Vec::with_capacity(segs + 1);
            let start = -std::f32::consts::FRAC_PI_2;
            let sweep = std::f32::consts::TAU * frac;
            for i in 0..=segs {
                let a = start + sweep * (i as f32 / segs as f32);
                pts.push(Pos2::new(
                    center.x + a.cos() * radius,
                    center.y + a.sin() * radius,
                ));
            }
            p.add(egui::Shape::line(pts, egui::Stroke::new(1.9_f32, ring_col)));
        }
        let tip = if st.battery.charging {
            format!("Battery: {pct}% (Charging)")
        } else {
            format!("Battery: {pct}%")
        };
        resp.on_hover_text(tip);
    }
}

pub(super) fn draw_dynamic_eq(ui: &mut Ui, color: Color32, muted: bool) {
    let levels = crate::services::spectrum::levels();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(16.0, 13.0), egui::Sense::hover());
    let p = ui.painter();
    let cy = rect.center().y;
    for (i, level) in levels.into_iter().enumerate() {
        let h = 2.6 + if muted { 0.0 } else { level * 10.4 };
        let x = rect.min.x + 1.0 + i as f32 * 3.8;
        let bar = Rect::from_min_max(
            Pos2::new(x, cy - h * 0.5),
            Pos2::new(x + 2.2, cy + h * 0.5),
        );
        p.rect_filled(bar, 1.1, color);
    }
}

pub(super) fn draw_mini_ring(ui: &mut Ui, progress: f32, accent: Color32, track: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(12.0), egui::Sense::hover());
    let p = ui.painter();
    let center = rect.center();
    let r = 4.8;
    p.circle_stroke(center, r, Stroke::new(1.5_f32, track));
    let steps = ((progress.clamp(0.0, 1.0)) * 20.0).ceil() as usize;
    if steps >= 1 {
        let mut pts = Vec::with_capacity(steps + 1);
        for i in 0..=steps {
            let a = -std::f32::consts::FRAC_PI_2
                + (i as f32 / 20.0) * std::f32::consts::TAU;
            pts.push(Pos2::new(center.x + a.cos() * r, center.y + a.sin() * r));
        }
        p.add(egui::Shape::line(pts, Stroke::new(1.7_f32, accent)));
    }
}
