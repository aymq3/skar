use egui::{Context, Rect};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
use crate::platform::linux as desktop;
#[cfg(target_os = "windows")]
use crate::platform::windows as desktop;

pub const HEIGHT: f32 = 4.0;
pub const LENGTH: std::ops::RangeInclusive<f32> = 40.0..=400.0;
pub const DELAY: std::ops::RangeInclusive<f32> = 0.1..=2.0;

pub fn paint_bar(painter: &egui::Painter, center: egui::Pos2, width: f32, color: egui::Color32) {
    let bar = Rect::from_center_size(center, egui::vec2(width, HEIGHT));
    painter.rect_filled(bar, HEIGHT / 2.0, color);
    painter.rect_stroke(
        bar,
        HEIGHT / 2.0,
        (0.5, egui::Color32::from_black_alpha(110)),
        egui::StrokeKind::Inside,
    );
}

// Screen coordinates are physical pixels. Exclude the first row below the strip.
pub fn bar_zone(center: f32, top: f32, width: f32, scale: f32) -> Rect {
    let half = width * scale * 0.5;
    Rect::from_min_max(
        egui::pos2((center - half).round(), top),
        egui::pos2(
            (center + half).round() - 1.0,
            top + (HEIGHT * scale).ceil() - 1.0,
        ),
    )
}

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Mode {
    #[default]
    Normal,
    Hidden,
    Strip,
    Reveal,
}

#[derive(Default)]
struct Access {
    entered: Option<Instant>,
    revealed: bool,
}

impl Access {
    fn update(
        &mut self,
        now: Instant,
        held: bool,
        browser: bool,
        hovering: bool,
        dwell: Duration,
    ) -> Mode {
        if held || !browser {
            *self = Self::default();
            return if held { Mode::Hidden } else { Mode::Normal };
        }
        if self.revealed {
            return Mode::Reveal;
        }
        if !hovering {
            self.entered = None;
        } else if now.duration_since(*self.entered.get_or_insert(now)) >= dwell {
            self.revealed = true;
            return Mode::Reveal;
        }
        Mode::Strip
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Options {
    pub key: u8,
    pub browser: bool,
    pub zone: Rect,
    pub dwell: Duration,
}

#[derive(Default)]
struct State {
    options: Option<Options>,
    access: Access,
    mode: Mode,
}

pub struct Watcher(Arc<Mutex<State>>);

impl Watcher {
    // Poll global input without repainting the GL surface while the HUD is idle.
    pub fn new(ctx: Context) -> Self {
        let shared = Arc::new(Mutex::new(State::default()));
        let weak = Arc::downgrade(&shared);
        std::thread::spawn(move || {
            let mut last_check = None;
            let mut browser = false;
            loop {
                std::thread::sleep(Duration::from_millis(20));
                let Some(shared) = weak.upgrade() else { break };
                let options = shared.lock().unwrap_or_else(|p| p.into_inner()).options;
                let Some(opts) = options else {
                    last_check = None;
                    continue;
                };
                let now = Instant::now();
                if !opts.browser {
                    browser = false;
                    last_check = None;
                } else if last_check
                    .is_none_or(|t| now.duration_since(t) >= Duration::from_millis(100))
                {
                    browser = desktop::maximized_browser(
                        opts.zone.center().x as i32,
                        opts.zone.top() as i32,
                    );
                    last_check = Some(now);
                }
                let held = (1..=12).contains(&opts.key) && desktop::function_key_down(opts.key);
                let hovering = browser
                    && !held
                    && desktop::unpressed_cursor()
                        .is_some_and(|(x, y)| opts.zone.contains(egui::pos2(x as f32, y as f32)));
                let mut state = shared.lock().unwrap_or_else(|p| p.into_inner());
                if state.options != options {
                    continue;
                }
                let next = state
                    .access
                    .update(now, held, browser, hovering, opts.dwell);
                if state.mode != next {
                    state.mode = next;
                    drop(state);
                    ctx.request_repaint();
                }
            }
        });
        Self(shared)
    }

    pub fn mode(&self, options: Option<Options>) -> Mode {
        let mut state = self.0.lock().unwrap_or_else(|p| p.into_inner());
        if state.options.map(|o| (o.key, o.browser)) != options.map(|o| (o.key, o.browser)) {
            *state = State::default();
        }
        state.options = options;
        state.mode
    }

    pub fn collapse(&self) {
        let mut state = self.0.lock().unwrap_or_else(|p| p.into_inner());
        if state.mode == Mode::Reveal {
            state.access = Access::default();
            state.mode = Mode::Strip;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DWELL: Duration = Duration::from_millis(500);

    #[test]
    fn only_visible_rows_and_columns_trigger_hover() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let zone = bar_zone(960.0, 12.0, 120.0, scale);
            let bottom = 12.0 + 4.0 * scale;
            assert!(zone.contains(egui::pos2(960.0, bottom - 1.0)));
            assert!(!zone.contains(egui::pos2(960.0, bottom)));
            assert!(!zone.contains(egui::pos2(960.0 + 60.0 * scale, 12.0)));
            assert!(!zone.contains(egui::pos2(959.0 - 60.0 * scale, 12.0)));
        }
    }

    #[test]
    fn custom_delay_controls_reveal() {
        for ms in [100, 350, 1200, 2000] {
            let dwell = Duration::from_millis(ms);
            let mut a = Access::default();
            let now = Instant::now();
            assert!(a.update(now, false, true, true, dwell) == Mode::Strip);
            assert!(
                a.update(
                    now + dwell - Duration::from_millis(1),
                    false,
                    true,
                    true,
                    dwell
                ) == Mode::Strip
            );
            assert!(a.update(now + dwell, false, true, true, dwell) == Mode::Reveal);
        }
    }

    #[test]
    fn click_or_leave_restarts_dwell() {
        let mut access = Access::default();
        let start = Instant::now();
        let mut strip = |ms, hover| {
            access.update(start + Duration::from_millis(ms), false, true, hover, DWELL)
                == Mode::Strip
        };
        assert!(strip(0, true));
        assert!(strip(490, false));
        assert!(strip(700, true));
        assert!(strip(1199, true));
        assert!(!strip(1200, true));
        assert!(access.revealed);
    }

    #[test]
    fn hold_overrides_reveal_and_requires_fresh_hover() {
        let mut a = Access::default();
        let now = Instant::now();
        assert!(a.update(now, false, true, true, DWELL) == Mode::Strip);
        assert!(a.update(now + DWELL, false, true, true, DWELL) == Mode::Reveal);
        assert!(a.update(now + DWELL, true, true, true, DWELL) == Mode::Hidden);
        assert!(a.update(now + DWELL * 4, true, false, true, DWELL) == Mode::Hidden);
        assert!(a.update(now + DWELL * 5, false, true, true, DWELL) == Mode::Strip);
        assert!(a.update(now + DWELL * 6, false, false, true, DWELL) == Mode::Normal);
    }
}
