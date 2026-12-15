//! X11 counterpart of the Windows palette helpers: a global shortcut, open windows,
//! virtual desktops and paste-back. Uses EWMH hints, so it works with any
//! standards-compliant window manager on X11 (and XWayland windows).
use super::hotkey::{self, Hotkey};
use std::process::Command;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex, OnceLock,
};
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, GrabMode, ModMask,
    Window as XWindow,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

static CTX: OnceLock<egui::Context> = OnceLock::new();
static TOGGLE: AtomicBool = AtomicBool::new(false);
static CAPTURE_TOGGLE: AtomicBool = AtomicBool::new(false);
/// Connection that owns the palette key grab; a listener thread reads its events.
static GRAB: OnceLock<Option<(Arc<RustConnection>, XWindow)>> = OnceLock::new();
static BOUND: Mutex<Option<(u8, u16)>> = Mutex::new(None);
static CAPTURE_BOUND: Mutex<Option<(u8, u16)>> = Mutex::new(None);
static MIC_BOUND: Mutex<Option<(u8, u16)>> = Mutex::new(None);

pub fn trigger() {
    TOGGLE.fetch_xor(true, Ordering::AcqRel);
    if let Some(ctx) = CTX.get() {
        ctx.request_repaint();
    }
}
pub fn requested() -> bool {
    TOGGLE.swap(false, Ordering::AcqRel)
}

fn trigger_capture() {
    CAPTURE_TOGGLE.store(true, Ordering::Release);
    if let Some(ctx) = CTX.get() {
        ctx.request_repaint();
    }
}
pub fn capture_requested() -> bool {
    CAPTURE_TOGGLE.swap(false, Ordering::AcqRel)
}

const SPACE: u32 = 0x20;
const KEY_K: u32 = 0x6b;

/// Shortcut choices match `commands::SHORTCUTS`.
fn combo(index: usize) -> Option<(ModMask, u32)> {
    Some(match index {
        1 => (ModMask::CONTROL | ModMask::M1, SPACE),
        2 => (ModMask::M1, SPACE),
        3 => (ModMask::CONTROL | ModMask::SHIFT, SPACE),
        4 => (ModMask::CONTROL | ModMask::M1, KEY_K),
        _ => return None,
    })
}

fn recorded_combo(hotkey: Hotkey) -> Option<(ModMask, u32)> {
    if hotkey.is_off() {
        return None;
    }
    let mut mods = ModMask::from(0u16);
    for (bit, mask) in MODIFIERS {
        if hotkey.mods & bit != 0 {
            mods |= mask;
        }
    }
    Some((mods, hotkey.key))
}

const MODIFIERS: [(u8, ModMask); 4] = [
    (hotkey::CTRL, ModMask::CONTROL),
    (hotkey::ALT, ModMask::M1),
    (hotkey::SHIFT, ModMask::SHIFT),
    (hotkey::SUPER, ModMask::M4),
];

/// Shift, Ctrl, Alt, Super, AltGr and the lock keys: held, never a shortcut on their own.
fn is_modifier(keysym: u32) -> bool {
    matches!(keysym, 0 | 0xffe1..=0xffee | 0xff7e | 0xff7f | 0xfe03 | 0xfe11)
}

/// Takes over the keyboard until a key is pressed, so keys the desktop already uses can be
/// recorded too. Returns `None` on Esc, cancel or timeout.
pub fn record_key(cancel: &AtomicBool) -> Option<Hotkey> {
    let (conn, screen) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots[screen].root;
    let first = conn.setup().min_keycode;
    let map = conn
        .get_keyboard_mapping(first, conn.setup().max_keycode - first + 1)
        .ok()?
        .reply()
        .ok()?;
    let per = map.keysyms_per_keycode.max(1) as usize;
    let deadline = std::time::Instant::now() + hotkey::Recorder::TIMEOUT;
    let waiting = || !cancel.load(Ordering::Acquire) && std::time::Instant::now() < deadline;
    while conn
        .grab_keyboard(false, root, x11rb::CURRENT_TIME, GrabMode::ASYNC, GrabMode::ASYNC)
        .ok()?
        .reply()
        .ok()?
        .status
        != x11rb::protocol::xproto::GrabStatus::SUCCESS
    {
        if !waiting() {
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    // Closing the connection on return releases the keyboard.
    while waiting() {
        let Some(event) = conn.poll_for_event().ok()? else {
            std::thread::sleep(Duration::from_millis(10));
            continue;
        };
        let Event::KeyPress(press) = event else {
            continue;
        };
        let at = press.detail.saturating_sub(first) as usize * per;
        let keysym = map.keysyms.get(at).copied().unwrap_or(0);
        if is_modifier(keysym) {
            continue;
        }
        let state = u16::from(press.state);
        let mods = MODIFIERS
            .iter()
            .filter(|(_, mask)| state & u16::from(*mask) != 0)
            .fold(0, |acc, (bit, _)| acc | bit);
        // Wait for the key to come up, or its auto-repeat would fire the new shortcut.
        let released_by = std::time::Instant::now() + Duration::from_secs(3);
        while std::time::Instant::now() < released_by {
            let keys = conn.query_keymap().ok()?.reply().ok()?.keys;
            if keys[press.detail as usize / 8] & (1 << (press.detail % 8)) == 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let escape = keysym == 0xff1b && mods == 0;
        return (!escape).then_some(Hotkey { mods, key: keysym });
    }
    None
}

fn grab_connection() -> Option<&'static (Arc<RustConnection>, XWindow)> {
    GRAB.get_or_init(|| {
        let (conn, screen) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots[screen].root;
        let conn = Arc::new(conn);
        let listener = Arc::clone(&conn);
        std::thread::Builder::new()
            .name("skar-palette-key".into())
            .spawn(move || {
                let conn = listener;
                while let Ok(event) = conn.wait_for_event() {
                    if let Event::KeyPress(key) = event {
                        let mods = u16::from(key.state) & !u16::from(ModMask::LOCK | ModMask::M2);
                        if BOUND.lock().ok().and_then(|b| *b) == Some((key.detail, mods)) {
                            trigger();
                        }
                        if CAPTURE_BOUND.lock().ok().and_then(|b| *b) == Some((key.detail, mods)) {
                            trigger_capture();
                        }
                        if MIC_BOUND.lock().ok().and_then(|b| *b) == Some((key.detail, mods)) {
                            crate::platform::mic_shortcut_pressed();
                        }
                    }
                }
            })
            .ok()?;
        Some((conn, root))
    })
    .as_ref()
}

pub(crate) fn keycode_for(conn: &RustConnection, keysym: u32) -> Option<u8> {
    let setup = conn.setup();
    let (first, last) = (setup.min_keycode, setup.max_keycode);
    let map = conn
        .get_keyboard_mapping(first, last - first + 1)
        .ok()?
        .reply()
        .ok()?;
    let per = map.keysyms_per_keycode.max(1) as usize;
    map.keysyms
        .chunks(per)
        .position(|syms| syms.contains(&keysym))
        .map(|i| first + i as u8)
}

/// Lock-key variants so the shortcut still fires with Caps Lock or Num Lock on.
fn variants(mods: ModMask) -> [ModMask; 4] {
    [
        mods,
        mods | ModMask::LOCK,
        mods | ModMask::M2,
        mods | ModMask::LOCK | ModMask::M2,
    ]
}

fn bind_slot(
    ctx: &egui::Context,
    slot: &Mutex<Option<(u8, u16)>>,
    combo: Option<(ModMask, u32)>,
) -> Option<bool> {
    CTX.get_or_init(|| ctx.clone());
    let (conn, root) = grab_connection()?;
    let mut bound = slot.lock().ok()?;
    if let Some((code, mods)) = bound.take() {
        for m in variants(ModMask::from(mods)) {
            let _ = conn.ungrab_key(code, *root, m);
        }
    }
    let Some((mods, keysym)) = combo else {
        let _ = conn.flush();
        return Some(true);
    };
    let code = keycode_for(conn, keysym)?;
    let mut ok = true;
    for m in variants(mods) {
        ok &= conn
            .grab_key(false, *root, m, code, GrabMode::ASYNC, GrabMode::ASYNC)
            .ok()
            .is_some_and(|c| c.check().is_ok());
    }
    if !ok {
        crate::services::log::error("shortcuts: desktop hotkey registration failed");
        for m in variants(mods) {
            let _ = conn.ungrab_key(code, *root, m);
        }
        let _ = conn.flush();
        return Some(false);
    }
    *bound = Some((code, u16::from(mods)));
    let _ = conn.flush();
    Some(true)
}

/// Registers the palette shortcut. Returns `Some(false)` when another app owns it.
pub fn bind(ctx: &egui::Context, index: usize) -> Option<bool> {
    bind_slot(ctx, &BOUND, combo(index))
}

/// Registers the screen-capture shortcut. Returns `Some(false)` when another app owns it.
pub fn bind_capture(ctx: &egui::Context, hotkey: Hotkey) -> Option<bool> {
    bind_slot(ctx, &CAPTURE_BOUND, recorded_combo(hotkey))
}

/// Registers the mic mute shortcut. Returns `Some(false)` when another app owns it.
pub fn bind_mic(ctx: &egui::Context, hotkey: Hotkey) -> Option<bool> {
    bind_slot(ctx, &MIC_BOUND, recorded_combo(hotkey))
}

struct Ewmh {
    conn: RustConnection,
    root: XWindow,
}

impl Ewmh {
    fn connect() -> Option<Self> {
        let (conn, screen) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots[screen].root;
        Some(Self { conn, root })
    }
    fn atom(&self, name: &str) -> Option<u32> {
        Some(
            self.conn
                .intern_atom(false, name.as_bytes())
                .ok()?
                .reply()
                .ok()?
                .atom,
        )
    }
    fn cardinals(&self, win: XWindow, name: &str) -> Option<Vec<u32>> {
        let reply = self
            .conn
            .get_property(false, win, self.atom(name)?, AtomEnum::ANY, 0, 4096)
            .ok()?
            .reply()
            .ok()?;
        let values = reply.value32()?.collect();
        Some(values)
    }
    fn cardinal(&self, win: XWindow, name: &str) -> Option<u32> {
        self.cardinals(win, name)?.first().copied()
    }
    fn title(&self, win: XWindow) -> Option<String> {
        for (name, kind) in [
            ("_NET_WM_NAME", self.atom("UTF8_STRING")?),
            ("WM_NAME", AtomEnum::ANY.into()),
        ] {
            let reply = self
                .conn
                .get_property(false, win, self.atom(name)?, kind, 0, 1024)
                .ok()?
                .reply()
                .ok()?;
            let text = String::from_utf8_lossy(&reply.value).trim().to_string();
            if !text.is_empty() {
                return Some(text);
            }
        }
        None
    }
    fn send(&self, win: XWindow, name: &str, data: [u32; 5]) -> bool {
        let Some(kind) = self.atom(name) else {
            return false;
        };
        let event = ClientMessageEvent::new(32, win, kind, data);
        let sent = self
            .conn
            .send_event(
                false,
                self.root,
                EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                event,
            )
            .is_ok();
        sent && self.conn.flush().is_ok()
    }
    /// The X server's current time, read from the PropertyNotify of a throwaway window.
    fn server_time(&self) -> Option<u32> {
        use x11rb::protocol::xproto::{CreateWindowAux, PropMode, WindowClass};
        use x11rb::wrapper::ConnectionExt as _;
        let win = self.conn.generate_id().ok()?;
        self.conn
            .create_window(
                0,
                win,
                self.root,
                -1,
                -1,
                1,
                1,
                0,
                WindowClass::INPUT_ONLY,
                0,
                &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE),
            )
            .ok()?;
        let atom = self.atom("_SKAR_TIME");
        let mut time = None;
        if let Some(atom) = atom {
            let _ = self
                .conn
                .change_property8(PropMode::REPLACE, win, atom, AtomEnum::STRING, b"t");
            let _ = self.conn.flush();
            let deadline = std::time::Instant::now() + Duration::from_millis(500);
            while time.is_none() && std::time::Instant::now() < deadline {
                match self.conn.poll_for_event() {
                    Ok(Some(Event::PropertyNotify(e))) if e.window == win => time = Some(e.time),
                    Ok(Some(_)) => {}
                    Ok(None) => std::thread::sleep(Duration::from_millis(2)),
                    Err(_) => break,
                }
            }
        }
        let _ = self.conn.destroy_window(win);
        let _ = self.conn.flush();
        time
    }
    fn active(&self) -> Option<XWindow> {
        self.cardinal(self.root, "_NET_ACTIVE_WINDOW")
            .filter(|w| *w != 0)
    }
}

pub fn switch_desktop(right: bool) {
    let Some(x) = Ewmh::connect() else { return };
    let count = x.cardinal(x.root, "_NET_NUMBER_OF_DESKTOPS").unwrap_or(1);
    let Some(current) = x.cardinal(x.root, "_NET_CURRENT_DESKTOP") else {
        return;
    };
    // Like Windows, stop at the first and last desktop instead of wrapping.
    let target = if right {
        (current + 1).min(count.saturating_sub(1))
    } else {
        current.saturating_sub(1)
    };
    if target != current {
        x.send(x.root, "_NET_CURRENT_DESKTOP", [target, 0, 0, 0, 0]);
    }
}

/// Starts offline voice typing with nerd-dictation, which types into the focused
/// palette field and stops after three seconds of silence, like Windows voice typing.
pub fn dictate() -> Result<(), String> {
    let args = ["begin", "--timeout", "3"].map(String::from);
    crate::platform::launch_app("nerd-dictation", &args)
        .map_err(|_| "Install nerd-dictation and a VOSK model for voice typing".into())
}

/// Opens the first installed emoji or character picker.
pub fn all_emoji() -> Result<(), String> {
    const PICKERS: &[(&str, &[&str])] = &[
        ("emote", &[]),
        ("gnome-characters", &[]),
        ("ibus", &["emoji"]),
        ("rofimoji", &[]),
        ("smile", &[]),
        ("kcharselect", &[]),
        ("gucharmap", &[]),
    ];
    // Flatpak apps are not on PATH under their usual names.
    const FLATPAKS: &[&str] = &["com.tomjwatson.Emote", "org.gnome.Characters", "it.mijorus.smile"];
    for (program, args) in PICKERS {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        if crate::platform::launch_app(program, &args).is_ok() {
            return Ok(());
        }
    }
    for id in FLATPAKS {
        let installed = Command::new("flatpak")
            .args(["info", id])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if installed && crate::platform::launch_app("flatpak", &["run".into(), id.to_string()]).is_ok() {
            return Ok(());
        }
    }
    Err("Install an emoji picker such as GNOME Characters or Emote".into())
}

/// The focused application window, if the window manager reports one.
pub fn active_handle() -> Option<XWindow> {
    Ewmh::connect()?.active()
}

/// Whether either Alt key is physically held.
pub fn alt_down() -> bool {
    const ALT_L: u32 = 0xffe9;
    const ALT_R: u32 = 0xffea;
    let Ok((conn, _)) = x11rb::connect(None) else {
        return false;
    };
    let Some(keys) = conn.query_keymap().ok().and_then(|c| c.reply().ok()) else {
        return false;
    };
    [ALT_L, ALT_R]
        .into_iter()
        .filter_map(|sym| keycode_for(&conn, sym))
        .any(|code| keys.keys[code as usize / 8] & (1 << (code % 8)) != 0)
}

pub fn previous_window() -> Option<Window> {
    let x = Ewmh::connect()?;
    let active = x.active()?;
    windows().into_iter().find(|w| w.handle == active)
}

#[derive(Clone)]
pub struct Window {
    pub(crate) handle: XWindow,
    pub(crate) pid: u32,
    pub title: String,
}

impl Window {
    pub fn focus(&self) -> bool {
        let Some(x) = Ewmh::connect() else {
            return false;
        };
        // The window may have closed or been replaced since the palette opened.
        let alive = x
            .cardinals(x.root, "_NET_CLIENT_LIST")
            .is_some_and(|list| list.contains(&self.handle));
        if !alive
            || x.cardinal(self.handle, "_NET_WM_PID")
                .is_some_and(|p| p != self.pid)
        {
            return false;
        }
        // Only switch when needed: asking xfwm4 to "switch" to the current desktop makes it
        // refocus that desktop's last window, which can override the activation below.
        let current = x.cardinal(x.root, "_NET_CURRENT_DESKTOP");
        if let Some(desktop) = x.cardinal(self.handle, "_NET_WM_DESKTOP") {
            if desktop != u32::MAX && Some(desktop) != current {
                x.send(x.root, "_NET_CURRENT_DESKTOP", [desktop, 0, 0, 0, 0]);
            }
        }
        // Source indication 2 = pager, which window managers honour without focus-stealing
        // checks. A timestamp of 0 makes xfwm4 use the last event it saw, which can predate
        // a keyboard grab release; X then silently ignores the focus change.
        let time = x.server_time().unwrap_or(0);
        let sent = x.send(self.handle, "_NET_ACTIVE_WINDOW", [2, time, 0, 0, 0]);
        // Also ask for a raise, as wmctrl does. xfwm4 sometimes drops the activation
        // message right after a keyboard grab ends but always focuses a raised window.
        let _ = x.conn.configure_window(
            self.handle,
            &x11rb::protocol::xproto::ConfigureWindowAux::new()
                .stack_mode(x11rb::protocol::xproto::StackMode::ABOVE),
        );
        sent && x.conn.flush().is_ok()
    }

    pub fn paste_if_focused(&self) {
        if !self.focus() {
            return;
        }
        let Some(x) = Ewmh::connect() else { return };
        for _ in 0..10 {
            std::thread::sleep(Duration::from_millis(30));
            if x.active() == Some(self.handle) {
                let _ = Command::new("xdotool")
                    .args(["key", "--clearmodifiers", "ctrl+v"])
                    .status();
                return;
            }
        }
    }
}

/// Normal application windows on the current virtual desktop, most recently used first.
pub fn windows() -> Vec<Window> {
    let Some(x) = Ewmh::connect() else {
        return vec![];
    };
    let list = x
        .cardinals(x.root, "_NET_CLIENT_LIST_STACKING")
        .filter(|l| !l.is_empty())
        .map(|mut l| {
            l.reverse();
            l
        })
        .or_else(|| x.cardinals(x.root, "_NET_CLIENT_LIST"))
        .unwrap_or_default();
    let current = x.cardinal(x.root, "_NET_CURRENT_DESKTOP");
    let normal = x.atom("_NET_WM_WINDOW_TYPE_NORMAL");
    let dialog = x.atom("_NET_WM_WINDOW_TYPE_DIALOG");
    let skip = x.atom("_NET_WM_STATE_SKIP_TASKBAR");
    let own = std::process::id();
    list.into_iter()
        .filter_map(|win| {
            let pid = x.cardinal(win, "_NET_WM_PID").unwrap_or(0);
            if pid == own {
                return None;
            }
            if let Some(types) = x.cardinals(win, "_NET_WM_WINDOW_TYPE") {
                if !types.is_empty()
                    && !types
                        .iter()
                        .any(|t| Some(*t) == normal || Some(*t) == dialog)
                {
                    return None;
                }
            }
            if x.cardinals(win, "_NET_WM_STATE")
                .is_some_and(|s| s.iter().any(|t| Some(*t) == skip))
            {
                return None;
            }
            let desktop = x.cardinal(win, "_NET_WM_DESKTOP");
            if let (Some(d), Some(c)) = (desktop, current) {
                if d != c && d != u32::MAX {
                    return None;
                }
            }
            Some(Window {
                handle: win,
                pid,
                title: x.title(win)?,
            })
        })
        .collect()
}

/// Focuses the most recent open window whose `WM_CLASS` (instance or class) matches `desktop_entry`.
pub fn focus_by_wm_class(desktop_entry: &str) -> bool {
    let needle = desktop_entry
        .trim()
        .strip_suffix(".desktop")
        .unwrap_or(desktop_entry.trim())
        .to_ascii_lowercase();
    if needle.is_empty() {
        return false;
    }
    let short_needle = needle.rsplit('.').next().unwrap_or(&needle);
    let Some(x) = Ewmh::connect() else {
        return false;
    };
    let Some(wm_class_atom) = x.atom("WM_CLASS") else {
        return false;
    };
    for win in windows() {
        let Ok(cookie) = x
            .conn
            .get_property(false, win.handle, wm_class_atom, AtomEnum::STRING, 0, 256)
        else {
            continue;
        };
        let Ok(reply) = cookie.reply() else {
            continue;
        };
        let matched = reply
            .value
            .split(|&b| b == 0)
            .filter(|s| !s.is_empty())
            .any(|part| {
                let s = String::from_utf8_lossy(part).to_ascii_lowercase();
                s == needle || s == short_needle
            });
        if matched && win.focus() {
            return true;
        }
    }
    false
}

/// Open browser tabs, reported by the Skar Tab Bridge extension. Same shape as the
/// Windows UI Automation session: names arrive once, then one selection may follow.
pub struct Tabs {
    pub names: std::sync::mpsc::Receiver<Vec<(String, Window)>>,
    pub select: std::sync::mpsc::Sender<usize>,
}

pub fn tabs(ctx: egui::Context) -> Tabs {
    use crate::services::browser_tabs;
    let (tx, names) = std::sync::mpsc::channel();
    let (select, rx) = std::sync::mpsc::channel::<usize>();
    std::thread::spawn(move || {
        let list = if browser_tabs::connected() {
            browser_tabs::list(std::time::Duration::from_millis(1500))
        } else {
            vec![]
        };
        let open = windows();
        let rows = list
            .iter()
            .map(|tab| {
                let active = list
                    .iter()
                    .find(|t| t.browser == tab.browser && t.window_id == tab.window_id && t.active)
                    .map(|t| t.title.as_str())
                    .unwrap_or("");
                (tab.title.clone(), browser_window(&open, active, &tab.url))
            })
            .collect();
        if tx.send(rows).is_ok() {
            ctx.request_repaint_of(egui::ViewportId::ROOT);
            if let Ok(i) = rx.recv() {
                if let Some(tab) = list.get(i) {
                    browser_tabs::select(tab);
                }
            }
        }
    });
    Tabs { names, select }
}

/// Finds the X window showing `active_title`. Browsers title their window after the
/// active tab, e.g. "Docs - Brave". Falls back to a placeholder, titled with the tab's
/// site, that the extension raises itself.
fn browser_window(open: &[Window], active_title: &str, url: &str) -> Window {
    open.iter()
        .find(|w| !active_title.is_empty() && w.title.starts_with(active_title))
        .cloned()
        .unwrap_or(Window {
            handle: 0,
            pid: 0,
            title: url
                .split("://")
                .nth(1)
                .and_then(|rest| rest.split('/').next())
                .filter(|host| !host.is_empty())
                .unwrap_or("Browser")
                .to_string(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recorded_shortcuts_map_to_x11_keys() {
        assert_eq!(recorded_combo(Hotkey::OFF), None);
        assert_eq!(
            recorded_combo(Hotkey::default()),
            Some((ModMask::from(0u16), 0xff61))
        );
        let all = hotkey::CTRL | hotkey::ALT | hotkey::SHIFT | hotkey::SUPER;
        assert_eq!(
            recorded_combo(Hotkey { mods: all, key: 0x73 }),
            Some((ModMask::CONTROL | ModMask::M1 | ModMask::SHIFT | ModMask::M4, 0x73))
        );
        assert!(is_modifier(0xffe3) && is_modifier(0xffeb) && !is_modifier(0xff61));
    }
}
