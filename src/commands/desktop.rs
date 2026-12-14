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

pub fn bind_capture(ctx: &egui::Context, index: usize) -> Option<bool> {
    CTX.get_or_init(|| ctx.clone());
    let hwnd = own_window("SkarTrayWindowClass")?;
    Some(unsafe { SendMessageW(hwnd, REBIND_CAPTURE, WPARAM(index), LPARAM(0)).0 != 0 })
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
        LRESULT(
            RegisterHotKey(hwnd, HOTKEY as i32, mods | MOD_NOREPEAT, key.0 as u32).is_ok() as isize,
        )
    }
}

pub fn register_capture(hwnd: HWND, index: usize) -> LRESULT {
    unsafe {
        let _ = UnregisterHotKey(hwnd, HOTKEY_CAPTURE as i32);
        let (mods, key) = match index {
            1 => (HOT_KEY_MODIFIERS(0), VK_SNAPSHOT),
            2 => (MOD_SHIFT, VK_SNAPSHOT),
            3 => (MOD_CONTROL | MOD_ALT, VIRTUAL_KEY(0x53)),
            4 => (MOD_WIN | MOD_SHIFT, VIRTUAL_KEY(0x53)),
            _ => return LRESULT(1),
        };
        LRESULT(
            RegisterHotKey(hwnd, HOTKEY_CAPTURE as i32, mods | MOD_NOREPEAT, key.0 as u32).is_ok()
                as isize,
        )
    }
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
        if self.focus() && unsafe { GetForegroundWindow().0 as usize } == self.handle {
            send_key_chord(&[VK_CONTROL, VIRTUAL_KEY(0x56)]);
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
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }
        let _ = tab_worker(ctx, tx, rx);
        CoUninitialize();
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
        ctx.request_repaint();
        if let Ok(i) = rx.recv() {
            if let Some(pattern) = patterns.get(i) {
                pattern.Select()?;
            }
        }
    }
    Ok(())
}
