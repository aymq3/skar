//! Collapsed bars on the other monitors when the HUD is shown on all of them.
//!
//! Only one HUD can be open at a time. Pointing at a bar moves the real HUD to its
//! monitor, and the bar takes over the monitor the HUD came from.

use super::{access, compact, compact_vertical, placement, WINDOW_CANVAS_SIZE};
use crate::config::{HudPlacement, HudShape, ThemeKind};
use crate::platform::{self, MonitorGeometry};
use crate::state::AppStateHandle;
use crate::theme::ThemePalette;
use egui::{
    Color32, Context, Pos2, Rect, TextureHandle, Vec2, ViewportBuilder, ViewportId, WindowLevel,
};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

static OPEN_BARS: AtomicUsize = AtomicUsize::new(0);

/// Window titles of the bars that are open now.
#[cfg(target_os = "linux")]
pub fn bar_titles() -> impl Iterator<Item = String> {
    (0..OPEN_BARS.load(Ordering::Relaxed)).map(bar_title)
}

fn bar_title(index: usize) -> String {
    format!("Skar Bar {}", index + 1)
}

/// How the bars look. They copy the collapsed HUD.
#[derive(Clone, PartialEq)]
pub struct Look {
    pub palette: ThemePalette,
    pub theme: ThemeKind,
    pub shape: HudShape,
    pub placement: HudPlacement,
    pub gap: f32,
    pub size: Vec2,
    /// Draw the vertical bar; toasts use the horizontal one at every placement.
    pub upright: bool,
    pub strip: Rect,
    pub strip_color: Color32,
    pub album: Option<TextureHandle>,
    pub album_blur: Option<(TextureHandle, f32)>,
    pub always_on_top: bool,
}

pub struct Target {
    pub monitor: MonitorGeometry,
    pub area: MonitorGeometry,
    pub mode: access::Mode,
}

/// Shared with the bar's own drawing callback.
struct Canvas {
    look: Look,
    mode: access::Mode,
    scale: f32,
    pointed_at: bool,
}

struct Bar {
    monitor: MonitorGeometry,
    canvas: Arc<Mutex<Canvas>>,
    start: Pos2,
    opened_at: Instant,
    configured: Option<(ThemeKind, bool)>,
    /// The position and size last asked for.
    bounds: Option<((i32, i32), (i32, i32))>,
    clip: Option<([i32; 4], [i32; 4])>,
    #[cfg(target_os = "windows")]
    passthrough: bool,
    checked_at: Instant,
    painted_at: Instant,
}

#[derive(Default)]
pub struct Mirrors(Vec<Bar>);

impl Mirrors {
    pub fn invalidate_windows(&mut self) {
        for bar in &mut self.0 {
            bar.configured = None;
            bar.bounds = None;
            bar.clip = None;
        }
    }

    pub fn clear(&mut self) {
        self.0.clear();
        OPEN_BARS.store(0, Ordering::Relaxed);
    }

    /// Takes the monitor whose bar the pointer is on.
    pub fn pointed_at(&self) -> Option<MonitorGeometry> {
        // After a handover the bar still sees the pointer until its window has moved away.
        let on_monitor = |m: MonitorGeometry| {
            platform::get_cursor_pos().is_none_or(|(x, y)| {
                (m.x..m.x + m.width).contains(&x) && (m.y..m.y + m.height).contains(&y)
            })
        };
        self.0.iter().find_map(|bar| {
            let mut canvas = bar.canvas.lock().unwrap_or_else(|p| p.into_inner());
            // A revealed bar was pointed at too, but the window only notices once the
            // pointer moves again.
            let pointed_at =
                std::mem::take(&mut canvas.pointed_at) | (canvas.mode == access::Mode::Reveal);
            (pointed_at && on_monitor(bar.monitor)).then_some(bar.monitor)
        })
    }

    /// The display scale of a bar's monitor, once its window is open.
    pub fn scale(&self, index: usize) -> Option<f32> {
        let bar = self.0.get(index)?;
        Some(bar.canvas.lock().unwrap_or_else(|p| p.into_inner()).scale)
    }

    pub fn show(&mut self, ctx: &Context, state: &AppStateHandle, look: &Look, targets: &[Target]) {
        self.0.truncate(targets.len());
        let now = Instant::now();
        for (index, target) in targets.iter().enumerate() {
            let id = ViewportId::from_hash_of(("skar_bar", index));
            if self.0.len() == index {
                let scale = ctx.pixels_per_point().max(0.5);
                let (x, y) = origin(target.area, look.placement, scale);
                self.0.push(Bar {
                    monitor: target.monitor,
                    canvas: Arc::new(Mutex::new(Canvas {
                        look: look.clone(),
                        mode: target.mode,
                        scale,
                        pointed_at: false,
                    })),
                    start: Pos2::new(x as f32 / scale, y as f32 / scale),
                    opened_at: now,
                    configured: None,
                    bounds: None,
                    clip: None,
                    #[cfg(target_os = "windows")]
                    passthrough: false,
                    checked_at: now,
                    painted_at: now,
                });
            }
            let bar = &mut self.0[index];
            let (scale, changed) = {
                let mut canvas = bar.canvas.lock().unwrap_or_else(|p| p.into_inner());
                let changed = canvas.look != *look || canvas.mode != target.mode;
                if changed {
                    canvas.look = look.clone();
                    canvas.mode = target.mode;
                }
                (canvas.scale, changed)
            };
            bar.monitor = target.monitor;
            bar.place(index, target, look, scale, now);
            if bar.clip.is_none() {
                // Until then the empty part of its window is in the way.
                ctx.request_repaint_after(Duration::from_millis(50));
            }

            let builder = ViewportBuilder::default()
                .with_title(bar_title(index))
                .with_decorations(false)
                .with_transparent(true)
                .with_resizable(false)
                .with_taskbar(false)
                .with_active(false)
                .with_window_level(WindowLevel::AlwaysOnTop)
                .with_inner_size(WINDOW_CANVAS_SIZE)
                .with_position(bar.start);
            let (canvas, state) = (bar.canvas.clone(), state.clone());
            ctx.show_viewport_deferred(id, builder, move |ctx, _| draw(ctx, &canvas, &state));
            // Each window waits for its own vertical blank, so the bars are repainted less
            // often than the HUD while it animates.
            if changed || now.duration_since(bar.painted_at) >= Duration::from_millis(60) {
                bar.painted_at = now;
                ctx.request_repaint_of(id);
            }
        }
        OPEN_BARS.store(self.0.len(), Ordering::Relaxed);
    }
}

fn origin(area: MonitorGeometry, placement: HudPlacement, scale: f32) -> (i32, i32) {
    placement::window_origin(area, placement, canvas_pixels(scale))
}

pub fn canvas_pixels(scale: f32) -> (i32, i32) {
    (
        (WINDOW_CANVAS_SIZE.x * scale).round() as i32,
        (WINDOW_CANVAS_SIZE.y * scale).round() as i32,
    )
}

impl Bar {
    /// Keeps the window on its monitor, above others, and click-through around the bar.
    fn place(&mut self, index: usize, target: &Target, look: &Look, scale: f32, now: Instant) {
        // The window exists a few frames after the first request.
        if now.duration_since(self.opened_at) < Duration::from_millis(120) {
            return;
        }
        let title = bar_title(index);
        let pixels = canvas_pixels(scale);
        let origin = origin(target.area, look.placement, scale);
        let audit = now.duration_since(self.checked_at) >= Duration::from_millis(400);
        if self.bounds != Some((origin, pixels)) || audit {
            self.checked_at = now;
            let Some(position) = platform::get_window_outer_pos(&title) else {
                return;
            };
            if position != origin || self.bounds != Some((origin, pixels)) {
                let (w, h) = (pixels.0 as u32, pixels.1 as u32);
                platform::set_window_bounds_atomic(&title, origin.0, origin.1, w, h);
            }
            self.bounds = Some((origin, pixels));
        }
        let style = (look.theme, look.always_on_top);
        if self.configured != Some(style) {
            self.configured = Some(style);
            platform::configure_hud_window(&title, look.theme, look.shape, look.always_on_top);
        }
        let canvas = Rect::from_min_size(Pos2::ZERO, WINDOW_CANVAS_SIZE);
        let shell = placement::shell_rect(canvas, look.placement, look.size, look.gap);
        let clip = window_clip(target.mode, shell, look.strip, scale, pixels);
        if self.clip != Some(clip) && platform::set_window_clip(&title, clip.0, clip.1) {
            self.clip = Some(clip);
        }
        // X11 does this through the clip's input part.
        #[cfg(target_os = "windows")]
        {
            let passthrough = matches!(target.mode, access::Mode::Hidden | access::Mode::Strip);
            if self.passthrough != passthrough
                && platform::windows::set_click_through(&title, passthrough)
            {
                self.passthrough = passthrough;
            }
        }
    }
}

/// The visible and the clickable part of a HUD window, in pixels.
pub fn window_clip(
    mode: access::Mode,
    shell: Rect,
    strip: Rect,
    scale: f32,
    pixels: (i32, i32),
) -> ([i32; 4], [i32; 4]) {
    match mode {
        access::Mode::Hidden => ([0; 4], [0; 4]),
        access::Mode::Strip => (placement::pixel_bounds(strip, scale, pixels), [0; 4]),
        access::Mode::Normal | access::Mode::Reveal => (
            // Leaves room for the notch's ears and the island's shadow.
            placement::pixel_bounds(shell.expand(18.0), scale, pixels),
            placement::pixel_bounds(shell.expand(4.0), scale, pixels),
        ),
    }
}

fn draw(ctx: &Context, canvas: &Mutex<Canvas>, state: &AppStateHandle) {
    let (look, mode) = {
        let mut canvas = canvas.lock().unwrap_or_else(|p| p.into_inner());
        let scale = ctx.pixels_per_point().max(0.5);
        if canvas.scale != scale {
            canvas.scale = scale;
            ctx.request_repaint_of(ViewportId::ROOT);
        }
        (canvas.look.clone(), canvas.mode)
    };
    let pal = look.palette;
    pal.apply_to_egui(ctx);
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE)
        .show(ctx, |ui| match mode {
            access::Mode::Hidden => {}
            access::Mode::Strip => access::paint_strip(ui.painter(), look.strip, look.strip_color),
            access::Mode::Normal | access::Mode::Reveal => {
                let shell = placement::shell_rect(
                    ui.max_rect(),
                    look.placement,
                    look.size,
                    look.gap,
                );
                pal.paint_shell(
                    ui.painter(),
                    shell,
                    look.shape,
                    placement::Edges::of(look.placement, look.shape),
                    look.theme,
                    0.0,
                    look.album_blur.as_ref().map(|(tex, strength)| (tex, *strength)),
                    None,
                );
                let Ok(mut st) = state.lock() else { return };
                draw_collapsed(ui, &mut st, state, &pal, look.album.as_ref(), shell, look.upright);
            }
        });

    let pointed_at = ctx.input(|i| {
        // The window reaches a little past the bar, for its ears and shadow.
        let shell = placement::shell_rect(i.screen_rect(), look.placement, look.size, look.gap);
        i.pointer.hover_pos().is_some_and(|pos| shell.expand(4.0).contains(pos))
            || !i.raw.hovered_files.is_empty()
    });
    if pointed_at && !matches!(mode, access::Mode::Hidden | access::Mode::Strip) {
        canvas.lock().unwrap_or_else(|p| p.into_inner()).pointed_at = true;
        ctx.request_repaint_of(ViewportId::ROOT);
    }
}

/// The contents of the collapsed bar inside `shell`. Returns true if a button used the click.
pub fn draw_collapsed(
    ui: &mut egui::Ui,
    st: &mut crate::state::SharedState,
    state: &AppStateHandle,
    pal: &ThemePalette,
    album: Option<&TextureHandle>,
    shell: Rect,
    upright: bool,
) -> bool {
    let time = ui.input(|i| i.time);
    let inner = if upright {
        shell.shrink2(Vec2::new(2.0, compact_vertical::OUTER_PAD_Y * 0.5))
    } else {
        shell.shrink2(Vec2::new(9.0, 2.0))
    };
    ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
        ui.set_clip_rect(shell.shrink(1.0));
        if upright {
            compact_vertical::draw(ui, st, state, pal, album, time)
        } else {
            compact::draw_compact_bar(ui, st, state, pal, album, time)
        }
    })
    .inner
}
