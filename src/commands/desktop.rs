use super::hotkey::{self, Hotkey};
use crate::platform::windows::{own_window, send_key_chord};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, OnceLock,
};
use windows::{
    core::VARIANT,
    Win32::{
        Foundation::*,
        Graphics::Dwm::*,
        System::Com::*,
        UI::{Accessibility::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

pub const REBIND: u32 = WM_USER + 43;
pub const HOTKEY: usize = 14;
pub const REBIND_CAPTURE: u32 = WM_USER + 44;
pub const HOTKEY_CAPTURE: usize = 15;
pub const REBIND_MIC: u32 = WM_USER + 45;
pub const HOTKEY_MIC: usize = 16;
static CTX: OnceLock<egui::Context> = OnceLock::new();
static TOGGLE: AtomicBool = AtomicBool::new(false);
static CAPTURE_TOGGLE: AtomicBool = AtomicBool::new(false);
pub fn trigger() {
    TOGGLE.fetch_xor(true, Ordering::AcqRel);
    if let Some(ctx) = CTX.get() {
        ctx.request_repaint();
    }
}
pub fn requested() -> bool {
    TOGGLE.swap(false, Ordering::AcqRel)
}

pub fn trigger_capture() {
    CAPTURE_TOGGLE.store(true, Ordering::Release);
    if let Some(ctx) = CTX.get() {
        ctx.request_repaint();
    }
}
pub fn capture_requested() -> bool {
    CAPTURE_TOGGLE.swap(false, Ordering::AcqRel)
}

pub fn bind(ctx: &egui::Context, index: usize) -> Option<bool> {
    CTX.get_or_init(|| ctx.clone());
    let hwnd = own_window("SkarTrayWindowClass")?;
    Some(unsafe { SendMessageW(hwnd, REBIND, WPARAM(index), LPARAM(0)).0 != 0 })
}

pub fn bind_capture(ctx: &egui::Context, hotkey: Hotkey) -> Option<bool> {
    bind_recorded(ctx, REBIND_CAPTURE, hotkey)
}

pub fn bind_mic(ctx: &egui::Context, hotkey: Hotkey) -> Option<bool> {
    bind_recorded(ctx, REBIND_MIC, hotkey)
}

fn bind_recorded(ctx: &egui::Context, message: u32, hotkey: Hotkey) -> Option<bool> {
    CTX.get_or_init(|| ctx.clone());
    let hwnd = own_window("SkarTrayWindowClass")?;
    let packed = (hotkey.mods as usize) << 16 | (hotkey.key as usize & 0xffff);
    Some(unsafe { SendMessageW(hwnd, message, WPARAM(packed), LPARAM(0)).0 != 0 })
}

pub fn register(hwnd: HWND, index: usize) -> LRESULT {
    unsafe {
        let _ = UnregisterHotKey(hwnd, HOTKEY as i32);
        let (mods, key) = match index {
            1 => (MOD_CONTROL | MOD_ALT, VK_SPACE),
            2 => (MOD_ALT, VK_SPACE),
            3 => (MOD_CONTROL | MOD_SHIFT, VK_SPACE),
            4 => (MOD_CONTROL | MOD_ALT, VIRTUAL_KEY(0x4b)),
            _ => return LRESULT(1),
        };
        let registered =
            RegisterHotKey(hwnd, HOTKEY as i32, mods | MOD_NOREPEAT, key.0 as u32).is_ok();
        if !registered {
            crate::services::log::error("shortcuts: palette hotkey registration failed");
        }
        LRESULT(registered as isize)
    }
}

/// Registers a recorded shortcut under `id`, replacing the last one.
pub fn register_recorded(hwnd: HWND, id: usize, packed: usize) -> LRESULT {
    unsafe {
        let _ = UnregisterHotKey(hwnd, id as i32);
        let (held, key) = ((packed >> 16) as u8, (packed & 0xffff) as u32);
        if key == 0 {
            return LRESULT(1);
        }
        let mut mods = MOD_NOREPEAT;
        for (bit, flag) in [
            (hotkey::CTRL, MOD_CONTROL),
            (hotkey::ALT, MOD_ALT),
            (hotkey::SHIFT, MOD_SHIFT),
            (hotkey::SUPER, MOD_WIN),
        ] {
            if held & bit != 0 {
                mods |= flag;
            }
        }
        let registered = RegisterHotKey(hwnd, id as i32, mods, key).is_ok();
        if !registered {
            crate::services::log::error("shortcuts: recorded hotkey registration failed");
        }
        LRESULT(registered as isize)
    }
}

/// What the recording hook has seen. The hook runs on the recording thread only.
#[derive(Default)]
struct Recording {
    mods: u8,
    key: Option<Hotkey>,
    released: bool,
}
thread_local! {
    static RECORDING: std::cell::RefCell<Recording> = std::cell::RefCell::default();
}

unsafe extern "system" fn record_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code < 0 {
        return CallNextHookEx(HHOOK::default(), code, wparam, lparam);
    }
    let vk = (*(lparam.0 as *const KBDLLHOOKSTRUCT)).vkCode;
    let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
    let bit = match VIRTUAL_KEY(vk as u16) {
        VK_CONTROL | VK_LCONTROL | VK_RCONTROL => hotkey::CTRL,
        VK_MENU | VK_LMENU | VK_RMENU => hotkey::ALT,
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT => hotkey::SHIFT,
        VK_LWIN | VK_RWIN => hotkey::SUPER,
        _ => 0,
    };
    RECORDING.with_borrow_mut(|r| match (down, bit, r.key) {
        (true, 0, None) => r.key = Some(Hotkey { mods: r.mods, key: vk }),
        (false, 0, Some(hk)) if hk.key == vk => r.released = true,
        (true, bit, _) => r.mods |= bit,
        (false, bit, _) => r.mods &= !bit,
    });
    // Swallow presses so Windows doesn't act on them; releases are harmless and must pass,
    // or a modifier held before recording would stay stuck down.
    if down {
        LRESULT(1)
    } else {
        CallNextHookEx(HHOOK::default(), code, wparam, lparam)
    }
}

/// Takes over the keyboard until a key is pressed. Returns `None` on Esc, cancel or timeout.
pub fn record_key(cancel: &AtomicBool) -> Option<Hotkey> {
    RECORDING.set(Recording::default());
    let deadline = std::time::Instant::now() + hotkey::Recorder::TIMEOUT;
    unsafe {
        let hook =
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(record_hook), HINSTANCE::default(), 0).ok()?;
        let mut msg = MSG::default();
        while !cancel.load(Ordering::Acquire)
            && std::time::Instant::now() < deadline
            && !RECORDING.with_borrow(|r| r.released)
        {
            // The hook is delivered while this thread pumps messages.
            while PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let _ = UnhookWindowsHookEx(hook);
    }
    let escape = Hotkey { mods: 0, key: VK_ESCAPE.0 as u32 };
    RECORDING.take().key.filter(|hk| *hk != escape)
}

pub fn switch_desktop(right: bool) {
    send_key_chord(&[VK_LWIN, VK_CONTROL, if right { VK_RIGHT } else { VK_LEFT }]);
}
pub fn dictate() -> Result<(), String> {
    send_key_chord(&[VK_LWIN, VIRTUAL_KEY(0x48)]);
    Ok(())
}
pub fn all_emoji() -> Result<(), String> {
    send_key_chord(&[VK_LWIN, VK_OEM_PERIOD]);
    Ok(())
}

pub fn previous_window() -> Option<Window> {
    let handle = unsafe { GetForegroundWindow().0 as usize };
    windows().into_iter().find(|w| w.handle == handle)
}

impl Window {
    pub fn paste_if_focused(&self) {
        if !self.focus() {
            return;
        }
        // The switch can finish after SetForegroundWindow returns.
        for _ in 0..10 {
            if unsafe { GetForegroundWindow().0 as usize } == self.handle {
                send_key_chord(&[VK_CONTROL, VIRTUAL_KEY(0x56)]);
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
    }
}

#[derive(Clone)]
pub struct Window {
    pub(crate) handle: usize,
    pub(crate) pid: u32,
    pub title: String,
    browser: bool,
}
impl Window {
    /// A low-level hook observes Alt+Tab, but the previous app still owns
    /// the foreground input queue. Join it only for the explicit switch.
    pub fn focus_from_switcher(&self) {
        use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
        unsafe {
            let foreground = GetForegroundWindow();
            let mut pid = 0;
            GetWindowThreadProcessId(HWND(self.handle as _), Some(&mut pid));
            if pid != self.pid || foreground.0 as usize == self.handle {
                return;
            }
            let current = GetCurrentThreadId();
            let owner = GetWindowThreadProcessId(foreground, None);
            let attached = owner != 0 && owner != current
                && AttachThreadInput(current, owner, true).as_bool();
            let activated = self.focus();
            if attached {
                let _ = AttachThreadInput(current, owner, false);
            }
            if !activated && GetForegroundWindow() == foreground {
                // Alt may have been released before the overlay processed
                // the gesture. Never release a physically held modifier.
                if GetAsyncKeyState(VK_MENU.0.into()) >= 0 {
                    send_key_chord(&[VK_MENU]);
                    self.focus();
                }
            }
        }
    }

    pub fn focus(&self) -> bool {
        unsafe {
            let hwnd = HWND(self.handle as _);
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid != self.pid {
                return false;
            }
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindowAsync(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd).as_bool()
        }
    }
}

unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
    let mut pid = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == std::process::id()
        || !IsWindowVisible(hwnd).as_bool()
        || hwnd == GetShellWindow()
        || GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0
        || GetWindow(hwnd, GW_OWNER).is_ok()
    {
        return TRUE;
    }
    let mut hidden = 0u32;
    let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&mut hidden as *mut u32).cast(), 4);
    if hidden != 0 {
        return TRUE;
    }
    let mut text = [0u16; 512];
    let n = GetWindowTextW(hwnd, &mut text);
    if n <= 0 {
        return TRUE;
    }
    let title = String::from_utf16_lossy(&text[..n as usize]);
    let n = GetClassNameW(hwnd, &mut text);
    let class = String::from_utf16_lossy(&text[..n as usize]);
    let browser = class == "MozillaWindowClass"
        || (class.starts_with("Chrome_WidgetWin")
            && [
                "chrome", "edge", "brave", "opera", "vivaldi", "chromium", "arc",
            ]
            .iter()
            .any(|s| title.to_lowercase().contains(s)));
    // EnumWindows invokes the callback synchronously with our owned output vector.
    let list = &mut *(data.0 as *mut Vec<Window>);
    list.push(Window {
        handle: hwnd.0 as usize,
        pid,
        title,
        browser,
    });
    TRUE
}

pub fn windows() -> Vec<Window> {
    let mut list = Vec::new();
    unsafe {
        let _ = EnumWindows(
            Some(collect),
            LPARAM((&mut list as *mut Vec<Window>) as isize),
        );
    }
    list
}

// Keep UI Automation interfaces on the worker that created them. Dropping the
// sender when the palette closes releases the session and all tab references.
pub struct Tabs {
    pub names: mpsc::Receiver<Vec<(String, Window)>>,
    pub select: mpsc::Sender<usize>,
}
pub fn tabs(ctx: egui::Context) -> Tabs {
    let (tx, names) = mpsc::channel();
    let (select, rx) = mpsc::channel::<usize>();
    std::thread::spawn(move || unsafe {
        let done = ctx.clone();
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() {
            let _ = tab_worker(ctx, tx, rx);
            CoUninitialize();
        } else {
            drop(tx);
        }
        // Without this a failure would leave the list on "Searching…".
        done.request_repaint_of(egui::ViewportId::ROOT);
    });
    Tabs { names, select }
}
unsafe fn tab_worker(
    ctx: egui::Context,
    tx: mpsc::Sender<Vec<(String, Window)>>,
    rx: mpsc::Receiver<usize>,
) -> windows::core::Result<()> {
    let automation: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
    let test = automation.CreatePropertyCondition(
        UIA_ControlTypePropertyId,
        &VARIANT::from(UIA_TabItemControlTypeId.0),
    )?;
    let mut names = vec![];
    let mut patterns: Vec<IUIAutomationSelectionItemPattern> = vec![];
    for win in windows().into_iter().filter(|w| w.browser) {
        let Ok(root) = automation.ElementFromHandle(HWND(win.handle as _)) else {
            continue;
        };
        let Ok(items) = root.FindAll(TreeScope_Descendants, &test) else {
            continue;
        };
        for i in 0..items.Length()?.min(500) {
            let Ok(item) = items.GetElement(i) else {
                continue;
            };
            let Ok(name) = item.CurrentName() else {
                continue;
            };
            if name.is_empty() {
                continue;
            }
            if let Ok(pattern) = item.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                UIA_SelectionItemPatternId,
            ) {
                patterns.push(pattern);
                names.push((name.to_string(), win.clone()));
            }
        }
    }
    if tx.send(names).is_ok() {
        ctx.request_repaint_of(egui::ViewportId::ROOT);
        if let Ok(i) = rx.recv() {
            if let Some(pattern) = patterns.get(i) {
                pattern.Select()?;
            }
        }
    }
    Ok(())
}
