//! Capture only on demand. PrintWindow can block inside another application,
//! so bound both concurrency and queued work, and discard results on dismissal.
use super::{Session, Window};
use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::sync::mpsc;
use windows::Win32::{
    Foundation::*, Graphics::Gdi::*, Storage::Xps::*, UI::WindowsAndMessaging::*,
};

#[derive(Default)]
pub(super) struct Card {
    pub texture: Option<TextureHandle>,
    pending: Option<mpsc::Receiver<Option<ColorImage>>>,
    done: bool,
}

struct Job(Window, Context, mpsc::Sender<Option<ColorImage>>);
pub(super) struct Pool(Vec<mpsc::SyncSender<Job>>);

impl Pool {
    pub fn new() -> Self {
        let mut workers = Vec::new();
        for _ in 0..3 {
            let (tx, rx) = mpsc::sync_channel(1);
            if std::thread::Builder::new()
                .name("skar-preview".into())
                .spawn(move || {
                    while let Ok(Job(window, ctx, reply)) = rx.recv() {
                        if reply.send(unsafe { capture(&window) }).is_ok() {
                            ctx.request_repaint_of(super::repaint_target());
                        }
                    }
                })
                .is_ok()
            {
                workers.push(tx)
            }
        }
        Self(workers)
    }

    pub fn poll(&self, ctx: &Context, s: &mut Session, index: usize) -> bool {
        let mut changed = false;
        let n = s.cards.len();
        for offset in 0..n.min(13) {
            let i = if offset % 2 == 0 {
                (index + n - offset / 2) % n
            } else {
                (index + offset.div_ceil(2)) % n
            };
            let card = &mut s.cards[i];
            if card.done {
                continue;
            }
            if let Some(rx) = &card.pending {
                match rx.try_recv() {
                    Ok(Some(image)) => {
                        changed = true;
                        card.texture =
                            Some(ctx.load_texture("Window preview", image, TextureOptions::LINEAR))
                    }
                    Err(mpsc::TryRecvError::Empty) => continue,
                    _ => {}
                }
                card.done = true;
                card.pending = None;
            } else {
                let (tx, rx) = mpsc::channel();
                let mut job = Job(s.windows[i].clone(), ctx.clone(), tx);
                for worker in &self.0 {
                    match worker.try_send(job) {
                        Ok(()) => {
                            card.pending = Some(rx);
                            break;
                        }
                        Err(mpsc::TrySendError::Full(j) | mpsc::TrySendError::Disconnected(j)) => {
                            job = j
                        }
                    }
                }
            }
        }
        changed
    }
}

unsafe fn capture(window: &Window) -> Option<ColorImage> {
    let hwnd = HWND(window.handle as _);
    let mut pid = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    let mut affinity = 0;
    let _ = GetWindowDisplayAffinity(hwnd, &mut affinity);
    if pid != window.pid || affinity != 0 || IsIconic(hwnd).as_bool() {
        return None;
    }
    let mut r = RECT::default();
    GetWindowRect(hwnd, &mut r).ok()?;
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || h <= 0 || w as i64 * h as i64 > 17_000_000 {
        return None;
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let dc = CreateCompatibleDC(HDC::default());
    if dc.is_invalid() {
        return None;
    }
    let mut bits = std::ptr::null_mut();
    let Ok(bitmap) = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, HANDLE::default(), 0)
    else {
        let _ = DeleteDC(dc);
        return None;
    };
    let old = SelectObject(dc, bitmap);
    let mut result = None;
    if !old.is_invalid()
        && !bits.is_null()
        && PrintWindow(hwnd, dc, PRINT_WINDOW_FLAGS(2)).as_bool()
        && GdiFlush().as_bool()
    {
        let pixels = std::slice::from_raw_parts(bits.cast::<u32>(), w as usize * h as usize);
        let scale = (960. / w as f32).min(640. / h as f32).min(1.);
        let (tw, th) = (
            (w as f32 * scale).max(1.) as usize,
            (h as f32 * scale).max(1.) as usize,
        );
        let mut img = ColorImage::new([tw, th], egui::Color32::BLACK);
        let mut lit = false;
        for y in 0..th {
            let start = (y * h as usize / th) * w as usize;
            for x in 0..tw {
                let [b, g, r, _] = pixels[start + x * w as usize / tw].to_le_bytes();
                lit |= r | g | b != 0;
                img.pixels[y * tw + x] = egui::Color32::from_rgb(r, g, b);
            }
        }
        if lit {
            result = Some(img)
        }
    }
    if !old.is_invalid() {
        let _ = SelectObject(dc, old);
    }
    let _ = DeleteObject(bitmap);
    let _ = DeleteDC(dc);
    result
}
