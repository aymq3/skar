use crate::config::HudPlacement;
use crate::hud::placement;
use crate::platform::MonitorGeometry;
use egui::{vec2, Context, Pos2, Rect, Vec2};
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
    paint_strip(painter, Rect::from_center_size(center, vec2(width, HEIGHT)), color);
}

/// Size of the slim bar, which runs along the edge it's attached to.
pub fn strip_size(placement: HudPlacement, length: f32) -> Vec2 {
    if placement.is_vertical() {
        vec2(HEIGHT, length)
    } else {
        vec2(length, HEIGHT)
    }
}

pub fn paint_strip(painter: &egui::Painter, bar: Rect, color: egui::Color32) {
    painter.rect_filled(bar, HEIGHT / 2.0, color);
    painter.rect_stroke(
        bar,
        HEIGHT / 2.0,
        (0.5, egui::Color32::from_black_alpha(110)),
        egui::StrokeKind::Inside,
    );
}

/// The pixels that the slim bar covers on the screen. `Rect::contains` includes the far
/// edges, so they are one pixel short.
pub fn bar_zone(area: MonitorGeometry, placement: HudPlacement, length: f32, scale: f32) -> Rect {
    let size = strip_size(placement, length) * scale;
    let pixels = (size.x.round() as i32, size.y.round() as i32);
    let (x, y) = placement::window_origin(area, placement, pixels);
    let min = Pos2::new(x as f32, y as f32);
    Rect::from_min_max(min, min + vec2(pixels.0 as f32 - 1.0, pixels.1 as f32 - 1.0))
}

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Mode {
    #[default]
    Normal,
    Hidden,
    Strip,
    Reveal,
}

#[derive(Default, Clone, Copy)]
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

#[derive(Clone, PartialEq)]
pub struct Options {
    pub key: u8,
    pub browser: bool,
    /// The slim bar on each monitor that shows the HUD.
    pub zones: Vec<Rect>,
    /// Where each of those monitors starts, to tell them apart.
    pub screens: Vec<(i32, i32)>,
    pub dwell: Duration,
}

/// What one monitor's HUD is doing.
#[derive(Default, Clone, Copy)]
struct Screen {
    access: Access,
    mode: Mode,
}

#[derive(Default)]
struct State {
    options: Option<Options>,
    screens: Vec<Screen>,
}

pub struct Watcher(Arc<Mutex<State>>);

impl Watcher {
    // Poll global input without repainting the GL surface while the HUD is idle.
    pub fn new(ctx: Context) -> Self {
        let shared = Arc::new(Mutex::new(State::default()));
        let weak = Arc::downgrade(&shared);
        std::thread::spawn(move || {
            let mut last_check = None;
            let mut browsers: Vec<bool> = Vec::new();
            loop {
                std::thread::sleep(Duration::from_millis(20));
                let Some(shared) = weak.upgrade() else { break };
                let options = shared.lock().unwrap_or_else(|p| p.into_inner()).options.clone();
                let Some(opts) = &options else {
                    last_check = None;
                    continue;
                };
                let now = Instant::now();
                if !opts.browser {
                    browsers.clear();
                    last_check = None;
                } else if browsers.len() != opts.zones.len()
                    || last_check
                        .is_none_or(|t| now.duration_since(t) >= Duration::from_millis(100))
                {
                    browsers = opts
                        .zones
                        .iter()
                        .map(|zone| {
                            let center = zone.center();
                            desktop::maximized_browser(center.x as i32, center.y as i32)
                        })
                        .collect();
                    last_check = Some(now);
                }
                let held = (1..=12).contains(&opts.key) && desktop::function_key_down(opts.key);
                let cursor = (!held && browsers.contains(&true))
                    .then(desktop::unpressed_cursor)
                    .flatten()
                    .map(|(x, y)| Pos2::new(x as f32, y as f32));
                let mut state = shared.lock().unwrap_or_else(|p| p.into_inner());
                if state.options != options {
                    continue;
                }
                let mut changed = false;
                for (i, (screen, zone)) in state.screens.iter_mut().zip(&opts.zones).enumerate() {
                    let browser = browsers.get(i).copied().unwrap_or(false);
                    let hovering = browser && cursor.is_some_and(|pos| zone.contains(pos));
                    let next = screen.access.update(now, held, browser, hovering, opts.dwell);
                    changed |= screen.mode != next;
                    screen.mode = next;
                }
                drop(state);
                if changed {
                    ctx.request_repaint();
                }
            }
        });
        Self(shared)
    }

    /// The mode of each zone, in the order they were given. Empty while there's nothing to watch.
    pub fn modes(&self, options: Option<Options>) -> Vec<Mode> {
        let mut state = self.0.lock().unwrap_or_else(|p| p.into_inner());
        let watched = |o: &Options| (o.key, o.browser, o.zones.len());
        if state.options.as_ref().map(watched) != options.as_ref().map(watched) {
            state.screens.clear();
        } else if let (Some(old), Some(new)) = (&state.options, &options) {
            // The HUD moving to another monitor changes the order; each keeps its own state.
            let order: Vec<usize> = new
                .screens
                .iter()
                .filter_map(|screen| old.screens.iter().position(|s| s == screen))
                .collect();
            if old.screens != new.screens && order.len() == state.screens.len() {
                let screens = std::mem::take(&mut state.screens);
                state.screens = order.iter().map(|&i| screens[i]).collect();
            }
        }
        let count = options.as_ref().map_or(0, |o| o.zones.len());
        state.screens.resize_with(count, Screen::default);
        state.options = options;
        state.screens.iter().map(|screen| screen.mode).collect()
    }

    pub fn collapse(&self) {
        let mut state = self.0.lock().unwrap_or_else(|p| p.into_inner());
        for screen in state.screens.iter_mut().filter(|s| s.mode == Mode::Reveal) {
            *screen = Screen {
                mode: Mode::Strip,
                ..Default::default()
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DWELL: Duration = Duration::from_millis(500);

    #[test]
    fn only_visible_rows_and_columns_trigger_hover() {
        let area = MonitorGeometry { x: 0, y: 12, width: 1920, height: 1000 };
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let zone = bar_zone(area, HudPlacement::Top, 120.0, scale);
            let bottom = 12.0 + 4.0 * scale;
            assert!(zone.contains(egui::pos2(960.0, bottom - 1.0)));
            assert!(!zone.contains(egui::pos2(960.0, bottom)));
            assert!(!zone.contains(egui::pos2(960.0 + 60.0 * scale, 12.0)));
            assert!(!zone.contains(egui::pos2(959.0 - 60.0 * scale, 12.0)));

            let zone = bar_zone(area, HudPlacement::Right, 120.0, scale);
            assert!(zone.contains(egui::pos2(1919.0, 512.0)));
            assert!(!zone.contains(egui::pos2(1919.0 - 4.0 * scale, 512.0)));
            let zone = bar_zone(area, HudPlacement::BottomLeft, 120.0, scale);
            assert!(zone.contains(egui::pos2(0.0, 1011.0)));
            assert!(!zone.contains(egui::pos2(120.0 * scale, 1011.0)));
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

    #[test]
    fn a_screen_keeps_its_state_when_the_hud_moves_to_it() {
        let watcher = Watcher(Arc::default());
        let (a, b) = (
            Rect::from_min_size(Pos2::ZERO, egui::vec2(10.0, 4.0)),
            Rect::from_min_size(Pos2::new(1920.0, 0.0), egui::vec2(10.0, 4.0)),
        );
        let options = |zones: Vec<Rect>| {
            let screens = zones.iter().map(|z| (z.min.x as i32, 0)).collect();
            Some(Options { key: 0, browser: true, zones, screens, dwell: DWELL })
        };
        watcher.modes(options(vec![a, b]));
        watcher.0.lock().unwrap().screens[1].mode = Mode::Reveal;
        assert!(watcher.modes(options(vec![b, a])) == [Mode::Reveal, Mode::Normal]);
    }
}
