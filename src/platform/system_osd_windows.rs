//! Hides the Windows volume/brightness flyout while Skar shows its own pop-up.
//!
//! Windows has no setting for this, so a window-event hook hides the flyout whenever
//! Explorer shows it. Nothing is changed permanently.
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Once,
};
use windows::{
    core::w,
    Win32::{
        Foundation::{HMODULE, HWND, RECT},
        UI::{Accessibility::*, HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
    },
};

static HIDE: AtomicBool = AtomicBool::new(false);
static HOOK: Once = Once::new();

pub fn set_hidden(hide: bool) {
    HIDE.store(hide, Ordering::Release);
    if hide {
        HOOK.call_once(|| {
            let _ = std::thread::Builder::new()
                .name("skar-system-osd".into())
                .spawn(|| unsafe {
                    let hook = SetWinEventHook(
                        EVENT_OBJECT_SHOW,
                        EVENT_OBJECT_SHOW,
                        HMODULE::default(),
                        Some(on_show),
                        0,
                        0,
                        WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                    );
                    let mut msg = MSG::default();
                    while GetMessageW(&mut msg, HWND::default(), 0, 0).0 > 0 {
                        DispatchMessageW(&msg);
                    }
                    let _ = UnhookWinEvent(hook);
                });
        });
    }
}

unsafe extern "system" fn on_show(
    _: HWINEVENTHOOK,
    _: u32,
    hwnd: HWND,
    object: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if object == OBJID_WINDOW.0 && HIDE.load(Ordering::Acquire) && is_flyout(hwnd) {
        let _ = ShowWindowAsync(hwnd, SW_HIDE);
    }
}

unsafe fn is_flyout(hwnd: HWND) -> bool {
    let mut class = [0u16; 64];
    let n = GetClassNameW(hwnd, &mut class).max(0) as usize;
    match String::from_utf16_lossy(&class[..n]).as_str() {
        // Windows 10
        "NativeHWNDHost" => {
            GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION.0 != WS_CAPTION.0
                && FindWindowExW(hwnd, HWND::default(), w!("DirectUIHWND"), None).is_ok()
        }
        // Windows 11 shares this class with Alt+Tab and Task View, which are larger and
        // take focus. The flyout is a small bar that never does.
        "XamlExplorerHostIslandWindow" => {
            let mut r = RECT::default();
            let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
            GetWindowRect(hwnd, &mut r).is_ok()
                && (r.right - r.left) as f32 <= 420.0 * scale
                && (r.bottom - r.top) as f32 <= 130.0 * scale
                && GetForegroundWindow() != hwnd
        }
        _ => false,
    }
}
