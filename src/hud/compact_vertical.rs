use crate::config::{MediaRightSlot, NotchSlot};
use crate::hud::compact;
use crate::hud::icons::{paint_icon, Icon};
use crate::hud::widgets;
use crate::state::{AppStateHandle, ControlsOsd, OsdKind, SharedState};
use crate::theme::{rich_medium, rich_semibold, ThemePalette};
use chrono::Local;
use egui::{Pos2, Rect, TextureHandle, Ui, Vec2};
use std::time::Instant;

pub const MIN_WIDTH: f32 = 40.0;

const MIN_LENGTH: f32 = 96.0;
const MAX_LENGTH: f32 = 236.0;
const IDLE_MAX_LENGTH: f32 = 200.0;
/// The caller insets the content by half of this at each end.
pub const OUTER_PAD_Y: f32 = 18.0;
const ITEM_GAP: f32 = 4.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ItemKind {
    AlbumArt,
    Slot(NotchSlot),
    Visualizer,
    UnreadDot,
    Agent(bool),
    FocusRing,
    CountdownRing,
    Recording,
    MicMuted,
    CallActive,
    PerfCpu,
    PerfGpu,
}

impl ItemKind {
    fn height(self) -> f32 {
        match self {
            Self::AlbumArt => 19.0,
            Self::Slot(NotchSlot::Off) => 0.0,
            Self::Slot(NotchSlot::Time) => 32.0,
            Self::Slot(NotchSlot::Date) => 28.0,
            Self::Slot(NotchSlot::Weather) => 15.0,
            Self::Slot(NotchSlot::Battery) => 16.0,
            Self::Visualizer => 13.0,
            Self::UnreadDot => 7.0,
            Self::Agent(_) => 14.0,
            Self::FocusRing | Self::CountdownRing => 12.0,
            Self::Recording => 30.0,
            Self::MicMuted | Self::CallActive => 13.0,
            Self::PerfCpu | Self::PerfGpu => 11.0,
        }
    }
}

struct VerticalPlan {
    top: Option<(ItemKind, f32)>,
    middle: Vec<(ItemKind, f32)>,
    bottom: Option<(ItemKind, f32)>,
    content_h: f32,
    middle_h: f32,
}

impl VerticalPlan {
    fn recompute_heights(&mut self) {
        let mut count = 0usize;
        let mut total = 0.0f32;
        if let Some((_, h)) = self.top {
            total += h;
            count += 1;
        }
        let mut mid = 0.0f32;
        for (i, (_, h)) in self.middle.iter().enumerate() {
            if i > 0 {
                mid += ITEM_GAP;
            }
            mid += *h;
            total += *h;
            count += 1;
        }
        if let Some((_, h)) = self.bottom {
            total += h;
            count += 1;
        }
        if count > 1 {
            total += ITEM_GAP * (count - 1) as f32;
        }
        self.middle_h = mid;
        self.content_h = total;
    }
}

fn slot_item(st: &SharedState, slot: NotchSlot) -> Option<(ItemKind, f32)> {
    match slot {
        NotchSlot::Off => None,
        NotchSlot::Weather if st.weather.temp_c.is_none() => None,
        NotchSlot::Battery if st.battery.percent.is_none() => None,
        other => {
            let kind = ItemKind::Slot(other);
            Some((kind, kind.height()))
        }
    }
}

fn media_right_item(st: &SharedState, slot: MediaRightSlot) -> Option<(ItemKind, f32)> {
    match slot {
        MediaRightSlot::Off => None,
        MediaRightSlot::Visualizer => Some((ItemKind::Visualizer, ItemKind::Visualizer.height())),
        MediaRightSlot::Time => slot_item(st, NotchSlot::Time),
        MediaRightSlot::Date => slot_item(st, NotchSlot::Date),
        MediaRightSlot::Weather => slot_item(st, NotchSlot::Weather),
        MediaRightSlot::Battery => slot_item(st, NotchSlot::Battery),
    }
}

fn plan_items(st: &SharedState, max_content_h: f32) -> VerticalPlan {
    let playing = compact::show_compact_media(st);
    let top = if playing {
        Some((ItemKind::AlbumArt, ItemKind::AlbumArt.height()))
    } else {
        slot_item(st, st.config.compact_left)
    };
    let bottom = if playing {
        media_right_item(st, st.config.compact_media_right)
    } else {
        slot_item(st, st.config.compact_right)
    };

    let mut middle = Vec::new();
    let push = |list: &mut Vec<(ItemKind, f32)>, kind: ItemKind| {
        list.push((kind, kind.height()));
    };
    if compact::has_unread_notifications(st) {
        push(&mut middle, ItemKind::UnreadDot);
    }
    let (agent_attention, agent_running) = compact::agent_status_flags(st);
    if agent_attention || agent_running {
        push(&mut middle, ItemKind::Agent(agent_attention));
    }
    if st.focus.running {
        push(&mut middle, ItemKind::FocusRing);
    }
    if st.countdown.running() {
        push(&mut middle, ItemKind::CountdownRing);
    }
    if st.recording.active() {
        push(&mut middle, ItemKind::Recording);
    }
    if st.mic_call.mic_muted {
        push(&mut middle, ItemKind::MicMuted);
    } else if st.mic_call.call_active {
        push(&mut middle, ItemKind::CallActive);
    }
    if st.config.show_perf_strip_in_compact {
        push(&mut middle, ItemKind::PerfCpu);
        if st.perf.gpu.usage_pct.is_some() {
            push(&mut middle, ItemKind::PerfGpu);
        }
    }

    let mut plan = VerticalPlan {
        top,
        middle,
        bottom,
        content_h: 0.0,
        middle_h: 0.0,
    };
    plan.recompute_heights();

    if plan.content_h > max_content_h {
        plan.middle
            .retain(|(k, _)| !matches!(k, ItemKind::PerfCpu | ItemKind::PerfGpu));
        plan.recompute_heights();
    }
    if plan.content_h > max_content_h
        && matches!(
            plan.bottom,
            Some((ItemKind::Slot(NotchSlot::Date | NotchSlot::Weather), _))
        )
    {
        plan.bottom = None;
        plan.recompute_heights();
    }
    if plan.content_h > max_content_h
        && matches!(
            plan.top,
            Some((ItemKind::Slot(NotchSlot::Date | NotchSlot::Weather), _))
        )
    {
        plan.top = None;
        plan.recompute_heights();
    }

    plan
}

pub fn length(st: &SharedState) -> f32 {
    if compact::osd_active(st, Instant::now()).is_some() {
        // Room for the level bar between its number and icon.
        return st.config.compact_width_px.clamp(108.0, IDLE_MAX_LENGTH);
    }
    let plan = plan_items(st, MAX_LENGTH - OUTER_PAD_Y);
    let base = st.config.compact_width_px.clamp(MIN_LENGTH, IDLE_MAX_LENGTH);
    let target = base + plan.middle_h;
    target
        .max(plan.content_h + OUTER_PAD_Y)
        .clamp(MIN_LENGTH, MAX_LENGTH)
}

pub fn draw(
    ui: &mut Ui,
    st: &mut SharedState,
    state_handle: &AppStateHandle,
    pal: &ThemePalette,
    album_tex: Option<&TextureHandle>,
    time_secs: f64,
) -> bool {
    if let Some((osd, alpha)) = compact::osd_active(st, Instant::now()) {
        draw_osd_vertical(ui, osd, alpha, pal);
        return false;
    }

    let max_h = ui.available_height().min(MAX_LENGTH - OUTER_PAD_Y);
    let plan = plan_items(st, max_h);
    let mut consumed_click = false;

    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;

        let spare = (ui.available_height() - plan.content_h).max(0.0);
        let top_gap = if plan.top.is_some() && !plan.middle.is_empty() {
            ITEM_GAP + spare * 0.5
        } else if plan.top.is_some() && plan.bottom.is_some() {
            ITEM_GAP + spare
        } else if plan.top.is_none() && !plan.middle.is_empty() {
            spare * 0.5
        } else {
            0.0
        };
        let bottom_gap = if plan.bottom.is_some() && !plan.middle.is_empty() {
            ITEM_GAP + spare * 0.5
        } else if plan.top.is_none() && plan.bottom.is_some() {
            spare
        } else {
            0.0
        };

        if let Some((kind, _)) = plan.top {
            consumed_click |= draw_item(ui, kind, st, state_handle, pal, album_tex, time_secs);
        }
        if top_gap > 0.0 {
            ui.add_space(top_gap);
        }
        for (i, (kind, _)) in plan.middle.iter().enumerate() {
            if i > 0 {
                ui.add_space(ITEM_GAP);
            }
            consumed_click |= draw_item(ui, *kind, st, state_handle, pal, album_tex, time_secs);
        }
        if bottom_gap > 0.0 {
            ui.add_space(bottom_gap);
        }
        if let Some((kind, _)) = plan.bottom {
            consumed_click |= draw_item(ui, kind, st, state_handle, pal, album_tex, time_secs);
        }
    });

    consumed_click
}

fn draw_osd_vertical(ui: &mut Ui, osd: ControlsOsd, alpha: f32, pal: &ThemePalette) {
    ui.vertical_centered(|ui| {
        ui.set_opacity(alpha);
        ui.spacing_mut().item_spacing.y = 6.0;
        match osd.kind {
            OsdKind::Volume | OsdKind::Brightness => {
                ui.label(rich_semibold(format!("{}%", osd.value), 11.0, pal.text_primary));

                let bar_h = (ui.available_height() - 30.0).max(32.0);
                let (bar_alloc, _) =
                    ui.allocate_exact_size(Vec2::new(12.0, bar_h), egui::Sense::hover());
                let track = Rect::from_center_size(bar_alloc.center(), Vec2::new(7.0, bar_h));
                let p = ui.painter();
                p.rect_filled(track, 3.5, pal.toggle_off);
                let frac = if osd.kind == OsdKind::Volume && osd.muted {
                    0.0
                } else {
                    (osd.value as f32 / 100.0).clamp(0.0, 1.0)
                };
                if frac > 0.01 {
                    let fill_h = (bar_h * frac).max(7.0);
                    let fill =
                        Rect::from_min_max(Pos2::new(track.min.x, track.max.y - fill_h), track.max);
                    p.rect_filled(fill, 3.5, pal.accent);
                }

                let (icon, icon_col) = match osd.kind {
                    OsdKind::Volume if osd.muted => (Icon::VolumeMuted, pal.danger),
                    OsdKind::Volume => (Icon::Volume, pal.text_primary),
                    OsdKind::Brightness => (Icon::Sun, pal.text_primary),
                    _ => unreachable!(),
                };
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                paint_icon(ui.painter(), icon, icon_rect.center(), 13.0, icon_col);
            }
            OsdKind::BluetoothConnected => {
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                paint_icon(
                    ui.painter(),
                    Icon::Bluetooth,
                    icon_rect.center(),
                    13.0,
                    pal.accent,
                );
                if let Some(pct) = osd.battery_pct {
                    let col = if pct <= 20 {
                        pal.danger
                    } else {
                        pal.text_primary
                    };
                    let (bat_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(15.0), egui::Sense::hover());
                    paint_icon(
                        ui.painter(),
                        Icon::Battery(pct),
                        bat_rect.center(),
                        13.0,
                        col,
                    );
                    ui.label(rich_semibold(format!("{pct}%"), 11.0, col));
                } else {
                    let (dot_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
                    ui.painter()
                        .circle_filled(dot_rect.center(), 3.2, pal.success);
                }
            }
            OsdKind::BluetoothDisconnected => {
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                paint_icon(
                    ui.painter(),
                    Icon::Bluetooth,
                    icon_rect.center(),
                    13.0,
                    pal.text_secondary,
                );
                let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
                ui.painter()
                    .circle_filled(dot_rect.center(), 3.2, pal.danger);
            }
        }
    });
}

fn draw_item(
    ui: &mut Ui,
    kind: ItemKind,
    st: &mut SharedState,
    state_handle: &AppStateHandle,
    pal: &ThemePalette,
    album_tex: Option<&TextureHandle>,
    time_secs: f64,
) -> bool {
    match kind {
        ItemKind::AlbumArt => {
            compact::draw_album_thumb(ui, album_tex, pal);
        }
        ItemKind::Slot(slot) => {
            draw_vertical_slot(ui, st, slot, pal);
        }
        ItemKind::Visualizer => {
            compact::draw_dynamic_eq(ui, pal.accent, compact::is_eq_muted(st));
        }
        ItemKind::UnreadDot => {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(7.0), egui::Sense::hover());
            ui.painter().circle_filled(r.center(), 3.2, pal.danger);
        }
        ItemKind::Agent(attention) => {
            compact::draw_agent_pulse(ui, attention, pal, time_secs);
        }
        ItemKind::FocusRing => {
            compact::draw_mini_ring(ui, st.focus.progress(), pal.accent, pal.toggle_off);
        }
        ItemKind::CountdownRing => {
            compact::draw_mini_ring(
                ui,
                st.countdown.progress(Instant::now()),
                pal.accent,
                pal.toggle_off,
            );
        }
        ItemKind::Recording => {
            let clicked = widgets::icon_btn(
                ui,
                Icon::Stop,
                16.0,
                pal.surface_hover,
                pal.danger,
                "Stop and save",
            )
            .clicked();
            ui.add_space(2.0);
            let secs = st.recording.elapsed(Instant::now()).as_secs();
            ui.label(
                egui::RichText::new(format!("{:02}:{:02}", secs / 60, secs % 60))
                    .size(9.5)
                    .monospace()
                    .color(pal.danger),
            );
            if clicked {
                if !cfg!(test) {
                    crate::services::recorder::stop(state_handle);
                }
                return true;
            }
        }
        ItemKind::MicMuted => {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(13.0), egui::Sense::hover());
            paint_icon(ui.painter(), Icon::MicOff, r.center(), 11.5, pal.danger);
        }
        ItemKind::CallActive => {
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(13.0), egui::Sense::hover());
            paint_icon(ui.painter(), Icon::Mic, r.center(), 11.5, pal.success);
            resp.on_hover_text(st.mic_call.format_timer());
        }
        ItemKind::PerfCpu => {
            ui.label(
                egui::RichText::new(format!("C {:.0}%", st.perf.cpu_pct))
                    .size(9.0)
                    .monospace()
                    .color(pal.text_secondary),
            );
        }
        ItemKind::PerfGpu => {
            if let Some(gpu_pct) = st.perf.gpu.usage_pct {
                ui.label(
                    egui::RichText::new(format!("G {:.0}%", gpu_pct))
                        .size(9.0)
                        .monospace()
                        .color(pal.text_secondary),
                );
            }
        }
    }
    false
}

fn draw_vertical_slot(ui: &mut Ui, st: &mut SharedState, slot: NotchSlot, pal: &ThemePalette) {
    let sense = if st.config.enabled_tabs.widgets {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    match slot {
        NotchSlot::Off => {}
        NotchSlot::Time => {
            let now = Local::now();
            let text = format!("{}\n{}", now.format("%H"), now.format("%M"));
            if ui
                .add(egui::Label::new(rich_semibold(text, 13.0, pal.text_primary)).sense(sense))
                .clicked()
                && st.config.enabled_tabs.widgets
            {
                st.calendar_requested = true;
            }
        }
        NotchSlot::Date => {
            let now = Local::now();
            let day = now.format("%-d").to_string();
            let mon = now.format("%b").to_string();
            let text = if st.config.us_date_format {
                format!("{mon}\n{day}")
            } else {
                format!("{day}\n{mon}")
            };
            if ui
                .add(egui::Label::new(rich_medium(text, 11.5, pal.text_primary)).sense(sense))
                .clicked()
                && st.config.enabled_tabs.widgets
            {
                st.calendar_requested = true;
            }
        }
        NotchSlot::Weather => {
            if let Some(temp_c) = st.weather.temp_c {
                let val = if st.config.weather_fahrenheit {
                    temp_c * 9.0 / 5.0 + 32.0
                } else {
                    temp_c
                };
                ui.label(rich_medium(format!("{val:.0}°"), 11.5, pal.text_primary));
            }
        }
        NotchSlot::Battery => {
            compact::draw_battery_ring(ui, st, pal);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;
    use crate::platform::PlaybackStatus;
    use crate::services::agents::{AgentEntry, AgentStatus, DetectionSource, HarnessKind};
    use egui::{Shape, Vec2};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    fn make_state(init: impl FnOnce(&mut SharedState)) -> (AppStateHandle, ThemePalette) {
        let config = AppConfig::default();
        let pal =
            ThemePalette::from_config(config.theme, config.pastel_palette, &config.custom_theme);
        let state = Arc::new(Mutex::new(SharedState::new(config)));
        {
            let mut st = state.lock().unwrap();
            init(&mut st);
        }
        (state, pal)
    }

    fn set_playing(st: &mut SharedState) {
        st.media.title = "Track".into();
        st.media.status = PlaybackStatus::Playing;
    }

    fn set_everything_on(st: &mut SharedState) {
        set_playing(st);
        st.config.compact_left = NotchSlot::Time;
        st.config.compact_right = NotchSlot::Date;
        st.config.compact_media_right = MediaRightSlot::Date;
        st.config.show_perf_strip_in_compact = true;
        st.config.enabled_tabs.notifications = true;
        st.config.enabled_tabs.agents = true;
        st.unread_notifications = 3;
        st.agents.push(AgentEntry {
            id: "1".into(),
            harness: HarnessKind::ClaudeCode,
            status: AgentStatus::NeedsAttention,
            workspace: "test".into(),
            title: None,
            detail: String::new(),
            pid: None,
            cpu_pct: 0.0,
            started_at: Local::now(),
            updated_at: Local::now(),
            finished_at: None,
            source: DetectionSource::Process,
        });
        st.focus.running = true;
        st.countdown.total = Duration::from_secs(60);
        st.countdown.ends_at = Some(Instant::now() + Duration::from_secs(60));
        st.recording.phase = crate::services::recorder::Phase::Recording;
        st.recording.running_since = Some(Instant::now());
        st.mic_call.call_active = true;
        st.perf.cpu_pct = 12.0;
        st.perf.gpu.usage_pct = Some(30.0);
        st.weather.temp_c = Some(21.0);
        st.battery.percent = Some(80);
    }

    fn run_draw(st_init: impl FnOnce(&mut SharedState)) -> (Rect, Vec<egui::epaint::ClippedShape>) {
        let ctx = egui::Context::default();
        crate::install_modern_fonts(&ctx);
        let (state, pal) = make_state(st_init);
        let len = {
            let st = state.lock().unwrap();
            length(&st)
        };
        let pill_rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(MIN_WIDTH, len - OUTER_PAD_Y));
        let input = egui::RawInput {
            screen_rect: Some(pill_rect),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    ui.scope_builder(egui::UiBuilder::new().max_rect(pill_rect), |ui| {
                        let mut st = state.lock().unwrap();
                        draw(ui, &mut st, &state, &pal, None, 1.0);
                    });
                });
        });
        (pill_rect, out.shapes)
    }

    fn assert_text_inside(pill_rect: Rect, shapes: &[egui::epaint::ClippedShape]) {
        let padded = pill_rect.expand(0.5);
        for clipped in shapes {
            if let Shape::Text(text) = &clipped.shape {
                let rect = text.visual_bounding_rect();
                assert!(
                    padded.contains_rect(rect),
                    "text {:?} rect {:?} escaped pill {:?}",
                    text.galley.text(),
                    rect,
                    pill_rect
                );
            }
        }
    }

    #[test]
    fn length_stays_within_limits_and_grows_with_status() {
        let (idle_handle, _) = make_state(|_| {});
        let idle_len = length(&idle_handle.lock().unwrap());
        assert!((MIN_LENGTH..=MAX_LENGTH).contains(&idle_len));

        let (playing_handle, _) = make_state(set_playing);
        let playing_len = length(&playing_handle.lock().unwrap());
        assert!((MIN_LENGTH..=MAX_LENGTH).contains(&playing_len));

        let (status_handle, _) = make_state(|st| {
            st.focus.running = true;
        });
        let status_len = length(&status_handle.lock().unwrap());
        assert!(status_len > idle_len);
        assert!((MIN_LENGTH..=MAX_LENGTH).contains(&status_len));

        let (all_handle, _) = make_state(set_everything_on);
        let all_len = length(&all_handle.lock().unwrap());
        assert!((MIN_LENGTH..=MAX_LENGTH).contains(&all_len));
    }

    #[test]
    fn draw_keeps_all_text_inside_rect() {
        for init in [
            (|_| {}) as fn(&mut SharedState),
            set_playing,
            set_everything_on,
        ] {
            let (rect, shapes) = run_draw(init);
            assert_text_inside(rect, &shapes);
        }
    }
}
