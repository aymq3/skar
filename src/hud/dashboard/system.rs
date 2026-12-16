use crate::hud::{
    icons::{paint_icon, Icon},
    widgets,
};
use crate::state::{FocusPhase, FocusState, SharedState};
use crate::theme::{
    font_medium, font_mono, font_semibold, rich_medium, rich_semibold, ThemePalette,
};
use egui::{Align2, Color32, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};
use std::collections::VecDeque;
use std::net::IpAddr;
use std::process::Command;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

pub(super) fn performance(ui: &mut Ui, st: &SharedState, pal: &ThemePalette) {
    let perf = &st.perf;
    let ram_pct = if perf.ram_total_gb > 0.0 {
        Some(100.0 * perf.ram_used_gb / perf.ram_total_gb)
    } else {
        None
    };
    let [cpu_color, gpu_color, ram_color] = if pal.is_light {
        [
            Color32::from_rgb(193, 47, 105),
            Color32::from_rgb(125, 64, 190),
            Color32::from_rgb(175, 104, 0),
        ]
    } else {
        [
            Color32::from_rgb(245, 128, 171),
            Color32::from_rgb(192, 123, 252),
            Color32::from_rgb(250, 169, 50),
        ]
    };
    ui.spacing_mut().item_spacing.y = 1.0;
    for (name, value, temp, history, color, detail) in [
        (
            "CPU",
            Some(perf.cpu_pct),
            perf.cpu_temp_c,
            &perf.cpu_history,
            cpu_color,
            perf.cpu_name.clone(),
        ),
        (
            "GPU",
            perf.gpu.usage_pct,
            perf.gpu.temp_c,
            &perf.gpu_history,
            gpu_color,
            perf.gpu.name.clone(),
        ),
        (
            "RAM",
            ram_pct,
            None,
            &perf.ram_history,
            ram_color,
            format!("{:.1} / {:.1} GiB", perf.ram_used_gb, perf.ram_total_gb),
        ),
    ] {
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
        let painter = ui.painter();
        let y = rect.center().y;
        painter.text(
            Pos2::new(rect.left(), y),
            Align2::LEFT_CENTER,
            name,
            font_semibold(12.0),
            pal.text_secondary,
        );
        if value.is_some() {
            let graph = Rect::from_min_max(
                Pos2::new(rect.left() + 34.0, rect.top() + 2.0),
                Pos2::new(rect.right() - 70.0, rect.bottom() - 2.0),
            );
            widgets::area_sparkline(painter, graph, history, 100.0, color);
            if let Some(last) = history.back() {
                let last_y =
                    graph.bottom() - 1.5 - (last / 100.0).clamp(0.0, 1.0) * (graph.height() - 3.0);
                painter.circle_filled(Pos2::new(graph.right(), last_y), 2.0, color);
            }
        }
        painter.text(
            Pos2::new(rect.right() - 31.0, y),
            Align2::RIGHT_CENTER,
            value.map_or_else(|| "—".into(), |pct| format!("{pct:.0}%")),
            font_mono(12.0),
            pal.text_primary,
        );
        if let Some(temp) = temp {
            painter.text(
                Pos2::new(rect.right(), y),
                Align2::RIGHT_CENTER,
                format!("{temp:.0}°"),
                font_mono(12.0),
                pal.text_primary,
            );
        }
        if !detail.is_empty() {
            response.on_hover_text(detail);
        }
    }

    ui.add_space(2.0);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
    ui.painter().text(
        rect.left_center(),
        Align2::LEFT_CENTER,
        format!(
            "↓ {}   ↑ {}",
            bitrate(perf.network_rx_bps),
            bitrate(perf.network_tx_bps)
        ),
        font_medium(10.0),
        pal.text_secondary,
    );
    ui.painter().text(
        rect.right_center(),
        Align2::RIGHT_CENTER,
        format!("{:.0} FPS", perf.fps),
        font_medium(10.0),
        pal.text_secondary,
    );
    response.on_hover_text(crate::i18n::ui("Download and upload rates · HUD frame rate"));
}

pub(super) fn bitrate(bps: f64) -> String {
    if bps >= 1e9 {
        format!("{:.1} Gbps", bps / 1e9)
    } else if bps >= 1e6 {
        format!("{:.1} Mbps", bps / 1e6)
    } else if bps >= 1e3 {
        format!("{:.1} kbps", bps / 1e3)
    } else {
        format!("{bps:.0} bps")
    }
}

const PROBE_INTERVAL: Duration = Duration::from_secs(2);
const UNAVAILABLE_INTERVAL: Duration = Duration::from_secs(10);
const MAX_SAMPLES: usize = 30;

enum ProbeResult {
    Reply(f32),
    Timeout,
    Unavailable,
}

struct PendingProbe {
    result: Receiver<ProbeResult>,
    discard: bool,
}

#[derive(Default)]
pub(super) struct PingState {
    target: Option<IpAddr>,
    pending: Option<PendingProbe>,
    last_probe: Option<Instant>,
    last_seen: Option<Instant>,
    samples: VecDeque<Option<f32>>,
    unavailable: bool,
}

impl PingState {
    fn refresh_target(&mut self, target: IpAddr, now: Instant) {
        let history_expired = self
            .last_seen
            .is_some_and(|last_seen| now.duration_since(last_seen) > Duration::from_secs(10));
        if self.target != Some(target) || history_expired {
            self.target = Some(target);
            if let Some(pending) = &mut self.pending {
                pending.discard = true;
            }
            self.last_probe = None;
            self.samples.clear();
            self.unavailable = false;
        }
        self.last_seen = Some(now);
    }

    fn update(&mut self, ctx: &egui::Context, target: IpAddr) {
        let now = Instant::now();
        self.refresh_target(target, now);

        if let Some(pending) = &self.pending {
            let result = match pending.result.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => ProbeResult::Unavailable,
            };
            let discard = pending.discard;
            self.pending = None;
            if !discard {
                self.record(result);
            }
        }

        let interval = if self.unavailable {
            UNAVAILABLE_INTERVAL
        } else {
            PROBE_INTERVAL
        };
        if let Some(last_probe) = self.last_probe {
            let elapsed = now.duration_since(last_probe);
            if elapsed < interval {
                ctx.request_repaint_after(interval - elapsed);
                return;
            }
        }
        self.last_probe = Some(now);
        let (send, receive) = mpsc::channel();
        let repaint = ctx.clone();
        let spawned = thread::Builder::new()
            .name("widget-ping".into())
            .spawn(move || {
                let _ = send.send(probe(target));
                repaint.request_repaint();
            });
        if spawned.is_ok() {
            self.pending = Some(PendingProbe {
                result: receive,
                discard: false,
            });
        } else {
            self.unavailable = true;
            ctx.request_repaint_after(UNAVAILABLE_INTERVAL);
        }
    }

    fn record(&mut self, result: ProbeResult) {
        self.unavailable = matches!(result, ProbeResult::Unavailable);
        let sample = match result {
            ProbeResult::Reply(ms) => Some(ms),
            ProbeResult::Timeout => None,
            ProbeResult::Unavailable => return,
        };
        if self.samples.len() == MAX_SAMPLES {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    fn jitter(&self) -> Option<f32> {
        let mut previous = None;
        let mut sum = 0.0;
        let mut count = 0;
        for &sample in &self.samples {
            if let (Some(last), Some(current)) = (previous, sample) {
                sum += f32::abs(current - last);
                count += 1;
            }
            previous = sample;
        }
        (count > 0).then(|| sum / count as f32)
    }
}

fn probe(target: IpAddr) -> ProbeResult {
    let address = target.to_string();
    let mut command = Command::new("ping");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        command.args(["-n", "1", "-w", "1000", &address]);
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(not(target_os = "windows"))]
    command
        .env("LC_ALL", "C")
        .args(["-n", "-c", "1", "-W", "1", &address]);

    let Ok(output) = command.output() else {
        return ProbeResult::Unavailable;
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    if let Some(ms) = parse_ping_reply(&stdout, target) {
        return ProbeResult::Reply(ms);
    }
    if !output.stderr.is_empty() || !stdout.to_ascii_lowercase().contains(&address) {
        ProbeResult::Unavailable
    } else {
        ProbeResult::Timeout
    }
}

fn parse_ping_reply(stdout: &str, target: IpAddr) -> Option<f32> {
    stdout.lines().find_map(|line| {
        // The TTL distinguishes replies from summaries. RTT comes before it on Windows
        // and after it on Linux. Read the number without assuming a localized unit.
        let lower = line.to_ascii_lowercase();
        let timing = if let Some((before_ttl, after_ttl)) = lower.split_once("ttl=") {
            if cfg!(target_os = "windows") {
                before_ttl
            } else {
                after_ttl
            }
        } else if cfg!(target_os = "windows") && target.is_ipv6() {
            // Windows IPv6 replies omit TTL. Only take timing from the destination's reply.
            let (source, timing) = lower.rsplit_once(": ")?;
            let from_target = source.split_whitespace().any(|token| {
                let literal = token
                    .trim_matches(['[', ']'])
                    .split('%')
                    .next()
                    .unwrap_or("");
                literal
                    .parse::<IpAddr>()
                    .is_ok_and(|address| address == target)
            });
            if !from_target {
                return None;
            }
            timing
        } else {
            return None;
        };
        let split = timing.rfind(['=', '<'])?;
        let value = timing[split + 1..].trim_start();
        let count = value
            .bytes()
            .take_while(|byte| matches!(byte, b'0'..=b'9' | b'.' | b','))
            .count();
        let millis = value[..count].replace(',', ".").parse::<f32>().ok()?;
        if !millis.is_finite() {
            None
        } else if timing.as_bytes()[split] == b'<' {
            // Windows rounds down to a bound for sub-millisecond replies.
            Some(millis * 0.5)
        } else {
            Some(millis)
        }
    })
}

pub(super) fn ping(
    ui: &mut Ui,
    state: &mut PingState,
    pal: &ThemePalette,
    target: IpAddr,
    expanded: bool,
) {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 79.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    if expanded {
        state.update(ui.ctx(), target);
    }
    let painter = ui.painter();
    let last_reply = if state.unavailable {
        None
    } else {
        state.samples.back().copied().flatten()
    };
    let recent_loss = state
        .samples
        .iter()
        .filter(|sample| sample.is_none())
        .count();
    let status = if state.unavailable {
        "Ping unavailable".into()
    } else if state.samples.is_empty() {
        "Measuring…".into()
    } else {
        let loss = 100.0 * recent_loss as f32 / state.samples.len() as f32;
        let loss = format!("{loss:.0}% lost");
        match state.jitter() {
            Some(jitter) => format!("±{jitter:.0} ms · {loss}"),
            None => loss,
        }
    };
    let rtt = match last_reply {
        Some(ms) if ms < 1.0 => "<1".into(),
        Some(ms) => format!("{ms:.0}"),
        None => "—".into(),
    };
    let rtt_font = font_semibold(if rtt.len() >= 4 { 25.0 } else { 32.0 });
    let rtt_width = painter
        .layout_no_wrap(rtt.clone(), rtt_font.clone(), pal.text_primary)
        .size()
        .x;
    painter.text(
        rect.left_top(),
        Align2::LEFT_TOP,
        rtt,
        rtt_font,
        pal.text_primary,
    );
    if last_reply.is_some() {
        painter.text(
            rect.left_top() + Vec2::new(rtt_width + 4.0, 20.0),
            Align2::LEFT_TOP,
            "ms",
            font_medium(11.0),
            pal.text_secondary,
        );
    }
    let address = target.to_string();
    let mut address_job =
        egui::text::LayoutJob::simple_singleline(address.clone(), font_semibold(11.0), pal.accent);
    address_job.wrap.max_width = (rect.width() - 69.0).max(0.0);
    address_job.wrap.break_anywhere = true;
    address_job.wrap.max_rows = 1;
    let address_label = painter.layout_job(address_job);
    painter.galley(
        rect.right_top() + Vec2::new(-address_label.size().x, 2.0),
        address_label,
        pal.accent,
    );
    painter.text(
        rect.right_top() + Vec2::new(0.0, 19.0),
        Align2::RIGHT_TOP,
        status,
        font_medium(11.0),
        pal.text_secondary,
    );

    let graph = rect.with_min_y(rect.top() + 40.0);
    let max_rtt = state
        .samples
        .iter()
        .flatten()
        .copied()
        .fold(20.0_f32, f32::max);
    let step = graph.width() / MAX_SAMPLES as f32;
    let empty_slots = MAX_SAMPLES - state.samples.len();
    for (index, &sample) in state.samples.iter().enumerate() {
        let x = graph.left() + (empty_slots + index) as f32 * step;
        let (height, color) = match sample {
            Some(ms) => (3.0 + (graph.height() - 3.0) * ms / max_rtt, pal.accent),
            None => (3.0, pal.danger),
        };
        painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(x, graph.bottom() - height),
                Vec2::new((step - 2.0).max(1.0), height),
            ),
            1.0,
            color,
        );
    }
    if state.unavailable {
        response.on_hover_text(format!(
            "{address}\nThe system ping command could not send a probe"
        ));
    } else {
        response.on_hover_text(format!(
            "{address}\nOne ICMP probe every 2 seconds while visible"
        ));
    }
}

pub(super) fn focus(ui: &mut Ui, st: &mut SharedState, pal: &ThemePalette) {
    ui.spacing_mut().item_spacing = Vec2::new(4.0, 2.0);
    let main_row = Vec2::new(ui.available_width(), 55.0);
    ui.allocate_ui_with_layout(
        main_row,
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(55.0), Sense::hover());
            focus_ring(ui, rect, &st.focus, pal);
            ui.vertical(|ui| {
                ui.label(rich_semibold(crate::i18n::ui("Focus timer"), 14.0, pal.text_primary));
                let info = match st.focus.phase {
                    FocusPhase::Work => format!(
                        "{} + {} min",
                        st.config.focus_work_mins, st.config.focus_short_break_mins
                    ),
                    FocusPhase::ShortBreak => {
                        format!("Short break · {}m", st.config.focus_short_break_mins)
                    }
                    FocusPhase::LongBreak => {
                        format!("Long break · {}m", st.config.focus_long_break_mins)
                    }
                };
                ui.label(rich_medium(info, 11.0, pal.text_secondary))
                    .on_hover_text(format!(
                        "{} sessions completed",
                        st.focus.completed_sessions
                    ));
                ui.horizontal(|ui| {
                    if play_pause(ui, st.focus.running, 22.0, pal) {
                        st.focus.running = !st.focus.running;
                    }
                    if widgets::icon_btn(
                        ui,
                        Icon::Refresh,
                        22.0,
                        pal.surface_hover,
                        pal.text_secondary,
                        "Reset focus timer",
                    )
                    .clicked()
                    {
                        st.focus.running = false;
                        st.focus.remaining_secs = st.focus.total_secs;
                    }
                    ui.add_enabled_ui(!st.focus.running, |ui| {
                        for (icon, delta, tooltip) in [
                            (Icon::Minimize, -1_i32, "Shorten this phase by one minute"),
                            (Icon::Plus, 1, "Lengthen this phase by one minute"),
                        ] {
                            if widgets::icon_btn(
                                ui,
                                icon,
                                22.0,
                                pal.surface_hover,
                                pal.text_secondary,
                                tooltip,
                            )
                            .clicked()
                            {
                                let phase = st.focus.phase;
                                let configured = match phase {
                                    FocusPhase::Work => &mut st.config.focus_work_mins,
                                    FocusPhase::ShortBreak => &mut st.config.focus_short_break_mins,
                                    FocusPhase::LongBreak => &mut st.config.focus_long_break_mins,
                                };
                                let minutes = configured
                                    .saturating_add_signed(delta)
                                    .clamp(1, u32::MAX / 60);
                                if *configured != minutes {
                                    *configured = minutes;
                                    set_phase(&mut st.focus, phase, minutes);
                                    st.config.save();
                                }
                            }
                        }
                    });
                });
            });
        },
    );

    ui.horizontal(|ui| {
        for (phase, short, mins) in [
            (FocusPhase::Work, "Work", st.config.focus_work_mins),
            (
                FocusPhase::ShortBreak,
                "Short",
                st.config.focus_short_break_mins,
            ),
            (
                FocusPhase::LongBreak,
                "Long",
                st.config.focus_long_break_mins,
            ),
        ] {
            let active = st.focus.phase == phase;
            if widgets::pill_button(
                ui,
                short,
                if active {
                    pal.tab_active_bg
                } else {
                    Color32::TRANSPARENT
                },
                if active {
                    pal.text_primary
                } else {
                    pal.text_secondary
                },
                pal,
            )
            .on_hover_text(format!("{} · {mins} min", phase.label()))
            .clicked()
            {
                set_phase(&mut st.focus, phase, mins);
            }
        }
    });
}

fn set_phase(focus: &mut FocusState, phase: FocusPhase, minutes: u32) {
    focus.phase = phase;
    focus.running = false;
    focus.total_secs = minutes.max(1).saturating_mul(60);
    focus.remaining_secs = focus.total_secs;
}

fn focus_ring(ui: &Ui, rect: Rect, focus: &FocusState, pal: &ThemePalette) {
    let painter = ui.painter();
    let center = rect.center();
    let radius = rect.width() * 0.5 - 3.0;
    painter.circle_stroke(center, radius, Stroke::new(4.0_f32, pal.toggle_off));
    let progress = focus.progress().clamp(0.0, 1.0);
    if progress > 0.0 {
        let steps = (progress * 48.0).ceil() as usize;
        let points = (0..=steps)
            .map(|step| {
                let turn = progress * step as f32 / steps as f32;
                let angle = std::f32::consts::TAU * turn - std::f32::consts::FRAC_PI_2;
                center + Vec2::angled(angle) * radius
            })
            .collect();
        painter.add(Shape::line(points, Stroke::new(4.0_f32, pal.accent)));
    }
    let remaining = focus.format_remaining();
    let remaining_size = if remaining.len() <= 6 { 14.0 } else { 10.0 };
    painter.text(
        center,
        Align2::CENTER_CENTER,
        remaining,
        font_mono(remaining_size),
        pal.text_primary,
    );
}

pub(super) fn play_pause(ui: &mut Ui, running: bool, size: f32, pal: &ThemePalette) -> bool {
    let (icon, label) = if running {
        (Icon::Pause, "Pause")
    } else {
        (Icon::Play, "Start")
    };
    let foreground = if pal.is_light {
        Color32::WHITE
    } else {
        Color32::BLACK
    };
    widgets::icon_btn(ui, icon, size, pal.text_primary, foreground, label).clicked()
}

pub(super) fn timer(ui: &mut Ui, st: &mut SharedState, pal: &ThemePalette) {
    ui.spacing_mut().item_spacing.y = 2.0;
    ui.horizontal(|ui| {
        let (icon, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
        paint_icon(
            ui.painter(),
            Icon::Timer,
            icon.center(),
            13.0,
            pal.text_secondary,
        );
        ui.label(rich_semibold(crate::i18n::ui("Call timer"), 14.0, pal.text_primary));
    });
    ui.label(
        egui::RichText::new(st.mic_call.format_timer())
            .font(font_mono(27.0))
            .color(pal.text_primary),
    );
    ui.horizontal(|ui| {
        if play_pause(ui, st.mic_call.call_active, 24.0, pal) {
            if st.mic_call.call_active {
                st.mic_call.call_accumulated_secs = st.mic_call.elapsed_secs();
                st.mic_call.call_active = false;
                st.mic_call.call_started_at = None;
            } else {
                st.mic_call.call_active = true;
                st.mic_call.call_started_at = Some(Instant::now());
            }
        }
        if widgets::icon_btn(
            ui,
            Icon::Refresh,
            24.0,
            pal.surface_hover,
            pal.text_secondary,
            "Reset call timer",
        )
        .clicked()
        {
            st.mic_call.call_active = false;
            st.mic_call.call_started_at = None;
            st.mic_call.call_accumulated_secs = 0;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_cards_fit_the_thinner_layout() {
        let ctx = egui::Context::default();
        crate::install_modern_fonts(&ctx);
        let config = crate::config::AppConfig::default();
        let palette =
            ThemePalette::from_config(config.theme, config.pastel_palette, &config.custom_theme);
        let mut st = SharedState::new(config);
        let size = Vec2::new(172.0, 82.0);
        let bounds = Rect::from_min_size(Pos2::ZERO, size);
        let input = egui::RawInput {
            screen_rect: Some(bounds),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    let mut ping_state = PingState::default();
                    let target = "2001:db8:ffff:ffff:ffff:ffff:ffff:ffff".parse().unwrap();
                    for card in 0..4 {
                        let mut card_ui =
                            ui.new_child(egui::UiBuilder::new().id_salt(card).max_rect(bounds));
                        match card {
                            0 => performance(&mut card_ui, &st, &palette),
                            1 => focus(&mut card_ui, &mut st, &palette),
                            2 => timer(&mut card_ui, &mut st, &palette),
                            _ => ping(&mut card_ui, &mut ping_state, &palette, target, false),
                        }
                        assert!(
                            bounds.expand(0.5).contains_rect(card_ui.min_rect()),
                            "card {card} {:?} overflows {bounds:?}",
                            card_ui.min_rect()
                        );
                    }
                    assert!(ping_state.pending.is_none());
                    let mut clipped = ui.new_child(egui::UiBuilder::new().max_rect(bounds));
                    clipped.set_clip_rect(bounds.translate(Vec2::new(0.0, 100.0)));
                    ping(&mut clipped, &mut ping_state, &palette, target, true);
                    assert!(ping_state.pending.is_none());
                });
        });
    }

    #[test]
    fn parses_rtt_from_echo_reply_but_not_summary() {
        let target = "1.1.1.1".parse().unwrap();
        #[cfg(target_os = "windows")]
        assert_eq!(
            parse_ping_reply("Reply from 1.1.1.1: bytes=32 time<1ms TTL=55", target),
            Some(0.5)
        );
        #[cfg(target_os = "windows")]
        assert_eq!(
            parse_ping_reply("Ответ от 1.1.1.1: число байт=32 время=12мс TTL=56", target),
            Some(12.0)
        );
        #[cfg(not(target_os = "windows"))]
        assert_eq!(
            parse_ping_reply(
                "64 bytes from 1.1.1.1: icmp_seq=1 ttl=56 time=12.4 ms",
                target
            ),
            Some(12.4)
        );
        assert_eq!(
            parse_ping_reply("Minimum = 0ms, Maximum = 0ms, Average = 0ms", target),
            None
        );
        let v6 = "2001:db8::1".parse().unwrap();
        #[cfg(target_os = "windows")]
        {
            assert_eq!(
                parse_ping_reply("Reply from 2001:db8:0::1: time=12 ms", v6),
                Some(12.0)
            );
            assert_eq!(
                parse_ping_reply("Reply from 2001:db8::2: time<1ms", v6),
                None
            );
        }
        #[cfg(not(target_os = "windows"))]
        assert_eq!(
            parse_ping_reply(
                "64 bytes from 2001:db8::1: icmp_seq=1 ttl=56 time=12.4 ms",
                v6
            ),
            Some(12.4)
        );
    }

    #[test]
    fn changing_target_clears_history_and_flags_running_probe_for_discard() {
        let now = Instant::now();
        let original = "1.1.1.1".parse().unwrap();
        let updated = "::1".parse().unwrap();
        let mut state = PingState::default();
        state.refresh_target(original, now);
        state.record(ProbeResult::Reply(12.0));
        state.last_probe = Some(now);
        let (_send, receive) = mpsc::channel();
        state.pending = Some(PendingProbe {
            result: receive,
            discard: false,
        });

        state.refresh_target(updated, now);
        assert_eq!(state.target, Some(updated));
        assert!(state.samples.is_empty());
        assert!(state.last_probe.is_none());
        assert!(state.pending.as_ref().unwrap().discard);
    }
}
