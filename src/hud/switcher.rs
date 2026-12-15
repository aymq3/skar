//! Alt+Tab for Windows and Linux (X11). Keep the input hook independent of rendering
//! and preview capture. Windows uses a low-level keyboard hook; Linux grabs Alt+Tab on
//! the root window and the whole keyboard while Alt is held.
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
#[cfg(windows)]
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
    EVENTS.lock().unwrap_or_else(|p| p.into_inner()).push_back(event);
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

#[cfg(windows)]
fn down(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(key.0 as i32) < 0 }
}

#[cfg(windows)]
fn alt_held() -> bool {
    down(VK_MENU)
}

#[cfg(target_os = "linux")]
fn alt_held() -> bool {
    desktop::alt_down()
}

#[cfg(target_os = "linux")]
static FORWARD_BUSY: AtomicBool = AtomicBool::new(false);
#[cfg(target_os = "linux")]
static BACK_BUSY: AtomicBool = AtomicBool::new(false);

/// The shortcut another program still owns, if any. Alt+Tab matters most.
#[cfg(target_os = "linux")]
pub(super) fn busy_shortcut() -> Option<&'static str> {
    if FORWARD_BUSY.load(Ordering::Acquire) {
        Some("Alt+Tab")
    } else if BACK_BUSY.load(Ordering::Acquire) {
        Some("Alt+Shift+Tab")
    } else {
        None
    }
}

/// Linux input: grab Alt+Tab and Alt+Shift+Tab on the root window while enabled. Once a
/// gesture starts, grab the keyboard so Tab, arrows, Esc, Enter and the Alt release
/// reach Skar instead of the focused app, mirroring the Windows hook.
#[cfg(target_os = "linux")]
fn linux_input() {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt as _, GrabMode, ModMask};
    use x11rb::protocol::Event as X;
    const TAB: u32 = 0xff09;
    const ISO_LEFT_TAB: u32 = 0xfe20;
    const ESCAPE: u32 = 0xff1b;
    const RETURN: u32 = 0xff0d;
    const LEFT: u32 = 0xff51;
    const UP: u32 = 0xff52;
    const RIGHT: u32 = 0xff53;
    const DOWN: u32 = 0xff54;
    const ALT_L: u32 = 0xffe9;
    const ALT_R: u32 = 0xffea;
    let Ok((conn, screen)) = x11rb::connect(None) else {
        return;
    };
    let root = conn.setup().roots[screen].root;
    let code = |sym| desktop::keycode_for(&conn, sym);
    let (Some(tab), Some(esc), Some(ret)) = (code(TAB), code(ESCAPE), code(RETURN)) else {
        return;
    };
    let left_tab = code(ISO_LEFT_TAB);
    let back = [code(LEFT), code(UP)];
    let forward = [code(RIGHT), code(DOWN)];
    let alts = [code(ALT_L), code(ALT_R)];
    let with_locks =
        |m: ModMask| [m, m | ModMask::LOCK, m | ModMask::M2, m | ModMask::LOCK | ModMask::M2];
    // Grabbed one by one: a desktop that keeps only Alt+Shift+Tab must not block Alt+Tab.
    let directions = [
        (with_locks(ModMask::M1), &FORWARD_BUSY, "Alt+Tab"),
        (with_locks(ModMask::M1 | ModMask::SHIFT), &BACK_BUSY, "Alt+Shift+Tab"),
    ];
    let combos: Vec<ModMask> = directions.iter().flat_map(|d| d.0).collect();
    let mut grabbed = [false; 2];
    let mut logged = [false; 2];
    let mut retry_at = Instant::now();
    let mut was_wanted = false;
    // During a gesture, grab only the navigation keys (with Alt held). Never grab the
    // whole keyboard: the Alt release must reach the window manager and apps, or xfwm4
    // keeps treating Alt as held and ignores the activation that follows.
    let nav: Vec<u8> = [Some(esc), Some(ret)]
        .into_iter()
        .chain(back)
        .chain(forward)
        .flatten()
        .collect();
    let mut keys = false;
    loop {
        let held = HELD.load(Ordering::Acquire);
        if keys != held {
            for code in &nav {
                for m in &combos {
                    if held {
                        let _ = conn.grab_key(false, root, *m, *code, GrabMode::ASYNC, GrabMode::ASYNC);
                    } else {
                        let _ = conn.ungrab_key(*code, root, *m);
                    }
                }
            }
            let _ = conn.flush();
            keys = held;
        }
        // The Alt release is not grabbed, so watch the key state instead.
        if held {
            let alt_down = conn
                .query_keymap()
                .ok()
                .and_then(|c| c.reply().ok())
                .is_some_and(|r| {
                    alts.iter()
                        .flatten()
                        .any(|c| r.keys[*c as usize / 8] & (1 << (c % 8)) != 0)
                });
            if !alt_down && HELD.swap(false, Ordering::AcqRel) {
                send(Event::Finish(true));
                continue;
            }
        }
        let want = ENABLED.load(Ordering::Acquire);
        // While a shortcut is taken, look again every few seconds in case it's freed.
        let retry = want && grabbed != [true; 2] && Instant::now() >= retry_at;
        if want != was_wanted || retry {
            was_wanted = want;
            for (i, (masks, _, name)) in directions.iter().enumerate() {
                if grabbed[i] == want {
                    continue;
                }
                let ok = want
                    && masks.iter().all(|m| {
                        conn.grab_key(false, root, *m, tab, GrabMode::ASYNC, GrabMode::ASYNC)
                            .ok()
                            .is_some_and(|c| c.check().is_ok())
                    });
                if !ok {
                    for m in masks {
                        let _ = conn.ungrab_key(tab, root, *m);
                    }
                }
                grabbed[i] = ok;
                if want && !ok && !logged[i] {
                    crate::services::log::error(format!("shortcuts: {name} registration failed"));
                }
                logged[i] = want && !ok;
            }
            for ((_, busy, _), grabbed) in directions.iter().zip(grabbed) {
                busy.store(want && !grabbed, Ordering::Release);
            }
            retry_at = Instant::now() + Duration::from_secs(3);
            let _ = conn.flush();
        }
        let event = match conn.poll_for_event() {
            Ok(Some(event)) => event,
            Ok(None) => {
                std::thread::sleep(Duration::from_millis(15));
                continue;
            }
            Err(_) => return,
        };
        let held = HELD.load(Ordering::Acquire);
        let finish = |accept: bool| {
            HELD.store(false, Ordering::Release);
            send(Event::Finish(accept));
        };
        match event {
            X::KeyPress(k) if k.detail == tab || Some(k.detail) == left_tab => {
                let shift = u16::from(k.state) & u16::from(ModMask::SHIFT) != 0;
                if !held {
                    if !ENABLED.load(Ordering::Acquire) {
                        continue;
                    }
                    HELD.store(true, Ordering::Release);
                }
                send(Event::Step(if shift { -1 } else { 1 }));
            }
            X::KeyPress(k) if held && k.detail == esc => finish(false),
            X::KeyPress(k) if held && k.detail == ret => finish(true),
            X::KeyPress(k) if held && back.contains(&Some(k.detail)) => {
                send(Event::Step(-1));
            }
            X::KeyPress(k) if held && forward.contains(&Some(k.detail)) => {
                send(Event::Step(1));
            }
            _ => {}
        }
    }
}

#[cfg(windows)]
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
            #[cfg(target_os = "linux")]
            let _ = std::thread::Builder::new()
                .name("skar-switch-input".into())
                .spawn(linux_input);
            #[cfg(windows)]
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
        let events = std::mem::take(&mut *EVENTS.lock().unwrap_or_else(|p| p.into_inner()));
        for event in events {
            match event {
                Event::Step(delta) => {
                    changed = true;
                    if let Some(s) = self.active.as_mut() {
                        let mut s = s.lock().unwrap_or_else(|p| p.into_inner());
                        s.step(now, delta);
                    } else {
                        #[cfg(windows)]
                        let foreground = Some(unsafe { GetForegroundWindow() }.0 as usize);
                        #[cfg(target_os = "linux")]
                        let foreground = desktop::active_handle();
                        let mut windows = desktop::windows();
                        if windows.is_empty() {
                            // End the gesture so the Linux input thread releases its grab.
                            HELD.store(false, Ordering::Release);
                            continue;
                        }
                        let current = windows.iter().position(|w| Some(w.handle) == foreground);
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
                            #[cfg(windows)]
                            bounds: platform::windows::get_monitor_at_cursor(),
                            #[cfg(target_os = "linux")]
                            bounds: platform::get_primary_monitor(),
                            placed: false,
                            frame_times: std::env::var_os("SKAR_SWITCH_TIMING").map(|_| Vec::new()),
                        })));
                    }
                }
                Event::Click(_) | Event::Finish(_) => {
                    SCREEN_READY.store(false, Ordering::Release);
                    hide();
                    if let Some(s) = self.active.take() {
                        let s = s.lock().unwrap_or_else(|p| p.into_inner());
                        let target = match event {
                            Event::Click(i) => s.windows.get(i),
                            Event::Finish(true) => s.windows.get(s.index()),
                            _ => None,
                        };
                        if let Some(window) = target {
                            #[cfg(windows)]
                            window.focus();
                            // When the switcher window closes, xfwm4 refocuses the window
                            // that was active before it, overriding an earlier activation.
                            // Activate only once the switcher is gone.
                            #[cfg(target_os = "linux")]
                            {
                                let window = window.clone();
                                let previous = s.windows.first().map(|w| w.handle);
                                std::thread::spawn(move || {
                                    for _ in 0..50 {
                                        if platform::get_window_outer_pos(TITLE).is_none() {
                                            break;
                                        }
                                        std::thread::sleep(Duration::from_millis(10));
                                    }
                                    std::thread::sleep(Duration::from_millis(30));
                                    let ok = window.focus();
                                    // xfwm4 occasionally drops an activation; retry while
                                    // focus is still on the window the gesture began from.
                                    for _ in 0..4 {
                                        std::thread::sleep(Duration::from_millis(100));
                                        let active = desktop::active_handle();
                                        if active == Some(window.handle) || active != previous {
                                            break;
                                        }
                                        window.focus();
                                    }
                                    if std::env::var_os("SKAR_SWITCH_DEBUG").is_some() {
                                        std::thread::sleep(Duration::from_millis(300));
                                        eprintln!(
                                            "Alt+Tab: target {:#x} {:?} sent={ok} active after 300ms={:?}",
                                            window.handle,
                                            window.title,
                                            desktop::active_handle().map(|h| format!("{h:#x}"))
                                        );
                                    }
                                });
                            }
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
        #[cfg(windows)]
        let b = platform::get_primary_monitor();
        #[cfg(target_os = "linux")]
        let b = session
            .as_ref()
            .map(|s| s.lock().unwrap_or_else(|p| p.into_inner()).bounds)
            .unwrap_or_else(platform::get_primary_monitor);
        let p = ctx.pixels_per_point();
        // Linux shows the window only while a gesture is active; Windows keeps it hidden
        // and reveals it with SetWindowPos below.
        #[cfg(target_os = "linux")]
        if session.is_none() {
            return;
        }
        let builder = ViewportBuilder::default()
            .with_title(TITLE)
            .with_active(false)
            .with_position([b.x as f32 / p, b.y as f32 / p])
            .with_inner_size([b.width.max(1) as f32 / p, (b.height - 1).max(1) as f32 / p])
            .with_visible(cfg!(target_os = "linux"))
            .with_decorations(false)
            .with_resizable(false)
            .with_taskbar(false)
            .with_transparent(true)
            .with_always_on_top();
        // A dock window is never given focus by the window manager, so closing it
        // cannot pull focus back to Skar after the chosen window is activated.
        #[cfg(target_os = "linux")]
        let builder = builder.with_window_type(egui::X11WindowType::Dock);
        if let Some(active) = &session {
            let mut s = active.lock().unwrap_or_else(|p| p.into_inner());
            let index = s.index();
            changed |= self.previews.poll(ctx, &mut s, index);
            #[cfg(target_os = "linux")]
            {
                s.placed = true;
            }
            #[cfg(windows)]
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
            let mut s = session.lock().unwrap_or_else(|p| p.into_inner());
            SCREEN_READY.store(true, Ordering::Release);
            let now = Instant::now();
            let finishing = {
                let mut queue = EVENTS.lock().unwrap_or_else(|p| p.into_inner());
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
            // Windows can miss the Alt release in the hook; Linux sees it while grabbed,
            // but check here too in case the grab was lost.
            if !alt_held() && HELD.swap(false, Ordering::AcqRel) {
                send(Event::Finish(true));
            }
        });
        if changed {
            ctx.request_repaint_of(id);
        }
    }
}

/// On Linux the viewport closes when the session ends, so there is nothing to hide.
#[cfg(target_os = "linux")]
fn hide() {}

#[cfg(windows)]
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
