use crate::platform::{self, MonitorGeometry};
use egui::{ColorImage, Context, Pos2, Rect, TextureHandle, TextureOptions};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CaptureRegion {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

impl CaptureRegion {
    pub(super) fn around_hud(
        monitor: MonitorGeometry,
        hud_top: i32,
        hud_width: u32,
        hud_height: u32,
        padding: i32,
    ) -> Option<Self> {
        let width = i32::try_from(hud_width).ok()?;
        let height = i32::try_from(hud_height).ok()?;
        let x = (monitor.x + (monitor.width - width) / 2 - padding).max(monitor.x);
        let right =
            (monitor.x + (monitor.width + width) / 2 + padding).min(monitor.x + monitor.width);
        let y = (hud_top - padding).max(monitor.y);
        let bottom = (hud_top + height + padding).min(monitor.y + monitor.height);

        (right > x && bottom > y).then(|| Self {
            x,
            y,
            width: (right - x) as u32,
            height: (bottom - y) as u32,
        })
    }

    fn uv(self, pixels: Rect) -> Rect {
        let project = |p: Pos2| {
            // The texture sampler extends the edge pixels if the HUD spans
            // beyond the capture bounds. Clamping the UV rectangle here
            // would shrink the entire sample when that happens.
            Pos2::new(
                (p.x - self.x as f32) / self.width as f32,
                (p.y - self.y as f32) / self.height as f32,
            )
        };
        Rect::from_min_max(project(pixels.min), project(pixels.max))
    }
}

#[derive(Clone, Copy, PartialEq)]
struct CaptureRequest {
    region: CaptureRegion,
    style: (f32, f32),
}

struct CaptureResult {
    request: CaptureRequest,
    image: ColorImage,
}

struct BackdropTexture {
    region: CaptureRegion,
    handle: TextureHandle,
    updated_at: Instant,
}

pub(super) struct Backdrop {
    request_tx: SyncSender<CaptureRequest>,
    result_rx: Receiver<CaptureResult>,
    last_request: Option<(CaptureRequest, Instant)>,
    texture: Option<BackdropTexture>,
}

impl Backdrop {
    pub(super) fn new(ctx: Context) -> Self {
        let (request_tx, request_rx) = mpsc::sync_channel::<CaptureRequest>(1);
        let (result_tx, result_rx) = mpsc::channel();
        let _ = std::thread::Builder::new()
            .name("liquid-glass-worker".into())
            .spawn(move || {
                while let Ok(request) = request_rx.recv() {
                    let CaptureRegion {
                        x,
                        y,
                        width,
                        height,
                    } = request.region;
                    let Some((w, h, rgba)) = platform::capture_desktop_backdrop(
                        super::WINDOW_TITLE,
                        x,
                        y,
                        width,
                        height,
                    ) else {
                        continue;
                    };
                    if (w, h) != (width, height) {
                        continue;
                    }
                    let Some((w, h, rgba)) = crate::theme::build_liquid_glass_texture(
                        w,
                        h,
                        &rgba,
                        request.style.0,
                        request.style.1,
                    ) else {
                        continue;
                    };
                    let image = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
                    if result_tx.send(CaptureResult { request, image }).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            });
        Self {
            request_tx,
            result_rx,
            last_request: None,
            texture: None,
        }
    }

    pub(super) fn sample(
        &mut self,
        ctx: &Context,
        region: CaptureRegion,
        shell_pixels: Rect,
        style: (f32, f32),
        expanded: bool,
        now: Instant,
    ) -> Option<(&TextureHandle, Rect)> {
        let request = CaptureRequest { region, style };
        while let Ok(result) = self.result_rx.try_recv() {
            if result.request != request {
                continue;
            }
            if let Some(texture) = &mut self.texture {
                texture.region = region;
                texture.updated_at = now;
                texture.handle.set(result.image, TextureOptions::LINEAR);
            } else {
                let handle = ctx.load_texture(
                    "liquid-glass-backdrop",
                    result.image,
                    TextureOptions::LINEAR,
                );
                self.texture = Some(BackdropTexture {
                    region,
                    handle,
                    updated_at: now,
                });
            }
        }
        if self.texture.as_ref().is_some_and(|texture| {
            texture.region != region
                || now.duration_since(texture.updated_at) > Duration::from_secs(3)
        }) {
            self.texture = None;
        }

        let refresh_interval = Duration::from_millis(if expanded { 550 } else { 1_000 });
        let delay = match self.last_request {
            Some((last, at)) => {
                let interval = if request != last {
                    Duration::from_millis(80)
                } else {
                    refresh_interval
                };
                interval.saturating_sub(now.duration_since(at))
            }
            None => Duration::ZERO,
        };
        if delay.is_zero() {
            match self.request_tx.try_send(request) {
                Ok(()) => {
                    self.last_request = Some((request, now));
                    ctx.request_repaint_after(refresh_interval);
                }
                Err(TrySendError::Full(_)) => ctx.request_repaint_after(Duration::from_millis(80)),
                Err(TrySendError::Disconnected(_)) => {}
            }
        } else {
            ctx.request_repaint_after(delay);
        }

        self.texture
            .as_ref()
            .map(|texture| (&texture.handle, region.uv(shell_pixels)))
    }

    pub(super) fn clear(&mut self) {
        self.texture = None;
        self.last_request = None;
        while self.result_rx.try_recv().is_ok() {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_stays_inside_offset_monitor() {
        let monitor = MonitorGeometry {
            x: -120,
            y: -240,
            width: 120,
            height: 240,
        };
        assert_eq!(
            CaptureRegion::around_hud(monitor, -240, 200, 300, 10),
            Some(CaptureRegion {
                x: -120,
                y: -240,
                width: 120,
                height: 240
            })
        );
        assert_eq!(CaptureRegion::around_hud(monitor, 30, 50, 90, 10), None);
    }

    #[test]
    fn glass_uv_keeps_pixel_mapping_at_capture_edges() {
        let region = CaptureRegion {
            x: -120,
            y: -240,
            width: 120,
            height: 120,
        };
        let shell = Rect::from_min_max(Pos2::new(-180.0, -210.0), Pos2::new(-60.0, -120.0));
        let uv = region.uv(shell);
        assert_eq!(uv.min, Pos2::new(-0.5, 0.25));
        assert_eq!(uv.max, Pos2::new(0.5, 1.0));
    }
}
