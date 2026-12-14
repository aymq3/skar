//! Windows Alt+Tab. Keep the input hook independent of rendering and preview capture.
mod preview;
mod scene;

use crate::{
    commands::desktop::{self, Window},
    config::SwitchStyle,
    platform,
};
use egui::{Context, ViewportBuilder, ViewportId};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock,
    },
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const TITLE: &str = "Skar Window Switcher";
static ENABLED: AtomicBool = AtomicBool::new(false);
static HELD: AtomicBool = AtomicBool::new(false);
static SCREEN_READY: AtomicBool = AtomicBool::new(false);
static EVENTS: Mutex<std::collections::VecDeque<Event>> =
    Mutex::new(std::collections::VecDeque::new());
static WAKE: OnceLock<std::thread::Thread> = OnceLock::new();
enum Event {
    Step(i32),
    Finish(bool),
    Click(usize),
}

fn send(event: Event) -> bool {
    let Some(worker) = WAKE.get() else {
        return false;
    };
    EVENTS.lock().unwrap().push_back(event);
    worker.unpark();
    true
}

fn repaint_target() -> ViewportId {
    if SCREEN_READY.load(Ordering::Acquire) {
        ViewportId::from_hash_of(TITLE)
    } else {
        ViewportId::ROOT
    }
}

fn down(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(key.0 as i32) < 0 }
}

unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let data = &*(l.0 as *const KBDLLHOOKSTRUCT);
        let key = VIRTUAL_KEY(data.vkCode as u16);
        let up = data.flags.contains(LLKHF_UP);
        let held = HELD.load(Ordering::Acquire);
        if held && up && matches!(key, VK_LMENU | VK_RMENU | VK_MENU) {
            HELD.store(false, Ordering::Release);
            send(Event::Finish(true));
        } else if held
            && matches!(
                key,
                VK_ESCAPE | VK_RETURN | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN
            )
        {
            if !up {
                match key {
                    VK_ESCAPE | VK_RETURN => {
                        HELD.store(false, Ordering::Release);
                        send(Event::Finish(key == VK_RETURN));
                    }
                    _ => {
                        send(Event::Step(if matches!(key, VK_LEFT | VK_UP) {
                            -1
                        } else {
                            1
                        }));
                    }
                }
            }
            return LRESULT(1);
        } else if key == VK_TAB
            && ENABLED.load(Ordering::Acquire)
            && (held
                || (!up
                    && (data.flags.contains(LLKHF_ALTDOWN) || down(VK_MENU))
                    && !(down(VK_CONTROL) && down(VK_RMENU))
                    && !down(VK_LWIN)
                    && !down(VK_RWIN)))
            && (up || send(Event::Step(if down(VK_SHIFT) { -1 } else { 1 })))
        {
            HELD.store(true, Ordering::Release);
            return LRESULT(1);
        }
    }
    CallNextHookEx(HHOOK::default(), code, w, l)
}

pub(super) struct Switcher {
    active: Option<Arc<Mutex<Session>>>,
    previews: Arc<preview::Pool>,
}
struct Session {
    windows: Vec<Window>,
    selected: i32,
    from: f32,
    moved: Instant,
    opened: Instant,
    bounds: platform::MonitorGeometry,
    cards: Vec<preview::Card>,
    placed: bool,
    frame_times: Option<Vec<Instant>>,
}

impl Switcher {
    pub(super) fn new(ctx: &Context) -> Self {
        let ctx = ctx.clone();
        // Never wait for egui in a low-level keyboard callback. Windows can
        // silently drop a hook if the renderer blocks its message pump.
        if let Ok(worker) = std::thread::Builder::new()
            .name("skar-switch-wake".into())
            .spawn(move || loop {
                std::thread::park();
                let only_steps = EVENTS
                    .lock()
                    .unwrap()
                    .iter()
                    .all(|e| matches!(e, Event::Step(_)));
                let target = repaint_target();
                ctx.request_repaint_of(target);
                if !only_steps && target != ViewportId::ROOT {
                    ctx.request_repaint_of(ViewportId::ROOT);
                }
            })
        {
            if WAKE.set(worker.thread().clone()).is_err() {
                return Self {
                    active: None,
                    previews: Arc::new(preview::Pool::new()),
                };
            }
            let _ = std::thread::Builder::new()
                .name("skar-switch-input".into())
                .spawn(|| unsafe {
                    let handle = loop {
                        if let Ok(handle) =
                            SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), HINSTANCE::default(), 0)
                        {
                            break handle;
                        }
                        std::thread::sleep(Duration::from_secs(1));
                    };
                    let mut msg = MSG::default();
                    while GetMessageW(&mut msg, HWND::default(), 0, 0).0 > 0 {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    let _ = UnhookWindowsHookEx(handle);
                });
        }
        Self {
            active: None,
            previews: Arc::new(preview::Pool::new()),
        }
    }

    pub(super) fn update(&mut self, ctx: &Context, style: SwitchStyle, reduced: bool) {
        ENABLED.store(style != SwitchStyle::Windows, Ordering::Release);
        let now = Instant::now();
        let id = ViewportId::from_hash_of(TITLE);
        let mut changed = false;
        let events = std::mem::take(&mut *EVENTS.lock().unwrap());
        for event in events {
            match event {
                Event::Step(delta) => {
                    changed = true;
                    if let Some(s) = self.active.as_mut() {
                        let mut s = s.lock().unwrap();
                        s.step(now, delta);
                    } else {
                        let foreground = unsafe { GetForegroundWindow() }.0 as usize;
                        let mut windows = desktop::windows();
                        if windows.is_empty() {
                            continue;
                        }
                        let current = windows.iter().position(|w| w.handle == foreground);
                        if let Some(i) = current {
                            let front = windows.remove(i);
                            windows.insert(0, front);
                        }
                        let selected = if current.is_none() && delta > 0 {
                            0
                        } else {
                            delta
                        };
                        self.active = Some(Arc::new(Mutex::new(Session {
                            cards: (0..windows.len())
                                .map(|_| preview::Card::default())
                                .collect(),
                            windows,
                            selected,
                            from: selected as f32,
                            opened: now,
                            moved: now,
                            bounds: platform::windows::get_monitor_at_cursor(),
                            placed: false,
                            frame_times: std::env::var_os("SKAR_SWITCH_TIMING").map(|_| Vec::new()),
                        })));
                    }
                }
                Event::Click(_) | Event::Finish(_) => {
                    SCREEN_READY.store(false, Ordering::Release);
                    hide();
                    if let Some(s) = self.active.take() {
                        let s = s.lock().unwrap();
                        let target = match event {
                            Event::Click(i) => s.windows.get(i),
                            Event::Finish(true) => s.windows.get(s.index()),
                            _ => None,
                        };
                        if let Some(window) = target {
                            window.focus();
                        }
                    }
                }
            }
        }
        if style == SwitchStyle::Windows {
            SCREEN_READY.store(false, Ordering::Release);
            self.active = None;
            HELD.store(false, Ordering::Release);
            return;
        }
        // Retain the HWND and GL surface between gestures. Leave one physical
        // row uncovered so WGL cannot promote this to a full-screen surface
        // and bypass DWM alpha compositing.
        let session = self.active.clone();
        let b = platform::get_primary_monitor();
        let p = ctx.pixels_per_point();
        let builder = ViewportBuilder::default()
            .with_title(TITLE)
            .with_active(false)
            .with_position([b.x as f32 / p, b.y as f32 / p])
            .with_inner_size([b.width as f32 / p, (b.height - 1) as f32 / p])
            .with_visible(false)
            .with_decorations(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_transparent(true)
            .with_always_on_top();
        if let Some(active) = &session {
            let mut s = active.lock().unwrap();
            let index = s.index();
            changed |= self.previews.poll(ctx, &mut s, index);
            if !s.placed {
                if let Some(hwnd) = platform::windows::own_window(TITLE) {
                    unsafe {
                        // glutin can clear the transparent attribute when creating
                        // secondary WGL windows. Explicitly enable DWM alpha on
                        // the actual HWND, using an empty region to avoid blur.
                        use windows::Win32::Graphics::{
                            Dwm::*,
                            Gdi::{CreateRectRgn, DeleteObject},
                        };
                        let region = CreateRectRgn(0, 0, -1, -1);
                        let blur = DWM_BLURBEHIND {
                            dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION,
                            fEnable: TRUE,
                            hRgnBlur: region,
                            fTransitionOnMaximized: FALSE,
                        };
                        let _ = DwmEnableBlurBehindWindow(hwnd, &blur);
                        let _ = DeleteObject(region);
                        let flags = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                        SetWindowLongW(
                            hwnd,
                            GWL_EXSTYLE,
                            (flags | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) as i32,
                        );
                        let b = s.bounds;
                        s.placed = SetWindowPos(
                            hwnd,
                            HWND_TOPMOST,
                            b.x,
                            b.y,
                            b.width,
                            b.height - 1,
                            SWP_NOACTIVATE | SWP_SHOWWINDOW,
                        )
                        .is_ok();
                    }
                }
                if !s.placed {
                    ctx.request_repaint();
                }
                changed = true;
            }
        }
        let previews = self.previews.clone();
        // Drive only the switcher swap chain on animation frames. Rendering the
        // HUD synchronously as well can wait for a second vertical blank.
        ctx.show_viewport_deferred(id, builder, move |screen, _| {
            let Some(session) = &session else {
                hide();
                return;
            };
            let mut s = session.lock().unwrap();
            SCREEN_READY.store(true, Ordering::Release);
            let now = Instant::now();
            let finishing = {
                let mut queue = EVENTS.lock().unwrap();
                while let Some(Event::Step(delta)) = queue.front() {
                    s.step(now, *delta);
                    queue.pop_front();
                }
                !queue.is_empty()
            };
            // The main HUD may still be waiting for its next paint. Hide now
            // and let it consume the queued selection exactly once.
            if finishing {
                hide();
                SCREEN_READY.store(false, Ordering::Release);
                screen.request_repaint_of(ViewportId::ROOT);
                return;
            }
            let index = s.index();
            previews.poll(screen, &mut s, index);
            if let Some(times) = &mut s.frame_times {
                if times.len() < 1024 {
                    times.push(Instant::now());
                }
            }
            if let Some(choice) = scene::draw(screen, &s, style, reduced) {
                if HELD.swap(false, Ordering::AcqRel) {
                    hide();
                    send(choice.map_or(Event::Finish(false), Event::Click));
                }
            } else if !reduced
                && (s.opened.elapsed().as_millis() < 100 || s.moved.elapsed().as_millis() < 145)
            {
                screen.request_repaint();
            } else {
                screen.request_repaint_after(Duration::from_millis(200));
            }
            if !down(VK_MENU) && HELD.swap(false, Ordering::AcqRel) {
                send(Event::Finish(true));
            }
        });
        if changed {
            ctx.request_repaint_of(id);
        }
    }
}

fn hide() {
    if let Some(hwnd) = platform::windows::own_window(TITLE) {
        unsafe {
            if IsWindowVisible(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }
}

impl Session {
    fn step(&mut self, now: Instant, delta: i32) {
        self.from = self.position(now);
        self.moved = now;
        self.selected += delta;
    }
    fn index(&self) -> usize {
        self.selected.rem_euclid(self.windows.len() as i32) as usize
    }
    fn position(&self, now: Instant) -> f32 {
        let remaining = (1. - now.duration_since(self.moved).as_secs_f32() / 0.14).max(0.);
        self.selected as f32 + (self.from - self.selected as f32) * remaining.powi(3)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(times) = &self.frame_times {
            let intervals: Vec<_> = times
                .windows(2)
                .map(|w| (w[1] - w[0]).as_micros())
                .collect();
            eprintln!("Alt+Tab draw intervals (us): {intervals:?}");
        }
    }
}
