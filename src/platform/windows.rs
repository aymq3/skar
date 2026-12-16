#![cfg(target_os = "windows")]

use crate::config::{HudShape, ThemeKind};
use crate::platform::{
    BatteryInfo, GpuTelemetry, MediaCommand, MediaInfo, MonitorGeometry, MonitorInfo,
    NotificationEntry, PlatformEvent, PlaybackStatus, SystemAction, TimelineAnchor,
};
use chrono::Local;
use std::collections::HashSet;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::Sender;
use std::sync::OnceLock;
use std::thread;
use std::time::Duration;
use windows::core::PCWSTR;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionMediaProperties,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Storage::Streams::DataReader;
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus,
};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds};
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::{BOOL, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMSBT_NONE, DWMWCP_DONOTROUND,
};
use windows::Win32::Graphics::Gdi::{
    BitBlt, ClientToScreen, CreateBitmap, CreateCompatibleDC, CreateDIBSection, DeleteDC,
    DeleteObject, EnumDisplayMonitors, GdiFlush, GetDC, GetMonitorInfoW, MonitorFromPoint,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS,
    HDC, HMONITOR, MONITORINFO, MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY, ROP_CODE, SRCCOPY,
};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eCapture, eCommunications, eConsole, IMMDeviceEnumerator, MMDeviceEnumerator,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_SZ,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_D, VK_LWIN,
    VK_VOLUME_DOWN, VK_VOLUME_UP,
};
use windows::Win32::UI::Shell::{
    DragQueryFileW, ShellExecuteW, Shell_NotifyIconW, HDROP, NIF_ICON, NIF_MESSAGE, NIF_TIP,
    NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyMenu, DispatchMessageW, FindWindowExW, GetCursorPos, GetMessageW, GetWindowLongW,
    GetWindowThreadProcessId, LoadIconW, PostMessageW, PostQuitMessage, RegisterClassW,
    SetForegroundWindow, SetWindowDisplayAffinity, SetWindowLongW, SetWindowPos, TrackPopupMenu,
    TranslateMessage, CW_USEDEFAULT, GWL_EXSTYLE, HICON, HWND_NOTOPMOST, HWND_TOPMOST, ICONINFO,
    IDI_APPLICATION, MF_SEPARATOR, MF_STRING, MSG, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_SHOWNORMAL, TPM_BOTTOMALIGN,
    TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WINDOW_EX_STYLE,
    WM_COMMAND, WM_CONTEXTMENU, WM_HOTKEY, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WM_USER,
    WNDCLASSW, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_OVERLAPPEDWINDOW,
};

static CAPTURE_EXCLUDED: AtomicBool = AtomicBool::new(false);

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const WM_TRAYICON: u32 = WM_USER + 42;
const CMD_TOGGLE_HUD: usize = 1001;
const CMD_TOGGLE_SHAPE: usize = 1002;
const CMD_CYCLE_THEME: usize = 1003;
const CMD_TOGGLE_MIC: usize = 1004;
const CMD_OPEN_SETTINGS: usize = 1005;
const CMD_QUIT: usize = 1006;
const CMD_CAPTURE_SCREEN: usize = 1007;

static TRAY_TX: OnceLock<Sender<PlatformEvent>> = OnceLock::new();

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

#[repr(C)]
struct SystemPowerStatus {
    ac_line_status: u8,
    battery_flag: u8,
    battery_life_percent: u8,
    system_status_flag: u8,
    battery_life_time: u32,
    battery_full_life_time: u32,
}

#[repr(C)]
struct OsVersionInfo {
    size: u32,
    major: u32,
    minor: u32,
    build: u32,
    platform_id: u32,
    service_pack: [u16; 128],
}

#[link(name = "kernel32")]
extern "system" {
    fn GetSystemPowerStatus(lp_system_power_status: *mut SystemPowerStatus) -> i32;
}

#[link(name = "ntdll")]
extern "system" {
    fn RtlGetVersion(info: *mut OsVersionInfo) -> i32;
}

fn supports_capture_exclusion() -> bool {
    static SUPPORTED: OnceLock<bool> = OnceLock::new();
    *SUPPORTED.get_or_init(|| {
        let mut info = OsVersionInfo {
            size: std::mem::size_of::<OsVersionInfo>() as u32,
            major: 0,
            minor: 0,
            build: 0,
            platform_id: 0,
            service_pack: [0; 128],
        };
        // Older Windows builds treat EXCLUDEFROMCAPTURE as WDA_MONITOR, which
        // leaves a black rectangle in place of the HUD in screen captures.
        (unsafe { RtlGetVersion(&mut info) }) == 0
            && (info.major, info.build) >= (10, 19041)
    })
}

pub fn query_battery_info() -> BatteryInfo {
    let mut s = SystemPowerStatus {
        ac_line_status: 255,
        battery_flag: 255,
        battery_life_percent: 255,
        system_status_flag: 0,
        battery_life_time: 0,
        battery_full_life_time: 0,
    };
    unsafe {
        if GetSystemPowerStatus(&mut s) != 0 && s.battery_life_percent <= 100 && (s.battery_flag & 128) == 0 {
            return BatteryInfo {
                percent: Some(s.battery_life_percent),
                charging: s.ac_line_status == 1 || (s.battery_flag & 8) != 0,
            };
        }
    }
    BatteryInfo::default()
}

pub fn get_cursor_pos() -> Option<(i32, i32)> {
    unsafe {
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_ok() {
            Some((pt.x, pt.y))
        } else {
            None
        }
    }
}

pub fn list_monitors() -> Vec<MonitorInfo> {
    const MONITORINFOF_PRIMARY: u32 = 1;

    unsafe extern "system" fn collect_monitor(
        monitor: HMONITOR,
        _dc: HDC,
        _rect: *mut RECT,
        state: LPARAM,
    ) -> BOOL {
        let monitors = &mut *(state.0 as *mut Vec<MonitorInfo>);
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(monitor, &mut info.monitorInfo).as_bool() {
            let rect = info.monitorInfo.rcMonitor;
            let len = info
                .szDevice
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(info.szDevice.len());
            let name = String::from_utf16_lossy(&info.szDevice[..len]);
            let primary = (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0;
            monitors.push(MonitorInfo {
                name,
                geometry: MonitorGeometry {
                    x: rect.left,
                    y: rect.top,
                    width: rect.right - rect.left,
                    height: rect.bottom - rect.top,
                },
                primary,
            });
        }
        BOOL(1)
    }

    let mut monitors = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(collect_monitor),
            LPARAM((&mut monitors as *mut Vec<MonitorInfo>) as isize),
        );
    }
    if monitors.is_empty() {
        monitors.push(MonitorInfo {
            name: "Primary".to_owned(),
            geometry: get_primary_monitor(),
            primary: true,
        });
    }
    monitors
}

pub fn get_primary_monitor() -> MonitorGeometry {
    monitor_geometry(POINT::default(), MONITOR_DEFAULTTOPRIMARY).unwrap_or_default()
}

pub fn get_monitor_at_cursor() -> MonitorGeometry {
    get_cursor_pos()
        .and_then(|(x, y)| monitor_geometry(POINT { x, y }, MONITOR_DEFAULTTONEAREST))
        .unwrap_or_else(get_primary_monitor)
}

fn monitor_geometry(
    point: POINT,
    flags: windows::Win32::Graphics::Gdi::MONITOR_FROM_FLAGS,
) -> Option<MonitorGeometry> {
    unsafe {
        let handle = MonitorFromPoint(point, flags);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(handle, &mut info).as_bool() {
            return None;
        }
        let rect = info.rcMonitor;
        Some(MonitorGeometry {
            x: rect.left,
            y: rect.top,
            width: rect.right - rect.left,
            height: rect.bottom - rect.top,
        })
    }
}

pub(crate) fn own_window(title: &str) -> Option<HWND> {
    let wide = to_wide(title);
    unsafe {
        let mut hwnd = HWND::default();
        loop {
            hwnd = FindWindowExW(None, hwnd, PCWSTR::null(), PCWSTR(wide.as_ptr())).ok()?;
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == std::process::id() {
                return Some(hwnd);
            }
        }
    }
}

pub fn work_area(monitor: MonitorGeometry) -> MonitorGeometry {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    let center = POINT {
        x: monitor.x + monitor.width / 2,
        y: monitor.y + monitor.height / 2,
    };
    let found = unsafe {
        let handle = MonitorFromPoint(center, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(handle, &mut info.monitorInfo).as_bool()
    };
    if !found {
        return monitor;
    }
    let work = info.monitorInfo.rcWork;
    MonitorGeometry {
        x: work.left,
        y: work.top,
        width: work.right - work.left,
        height: work.bottom - work.top,
    }
}

pub fn get_window_client_origin(title: &str) -> Option<(i32, i32)> {
    let hwnd = own_window(title)?;
    let mut origin = POINT::default();
    if unsafe { ClientToScreen(hwnd, &mut origin) }.as_bool() {
        Some((origin.x, origin.y))
    } else {
        None
    }
}

// WGL secondary viewports and a restarted compositor can lose the alpha channel.
pub(crate) fn enable_alpha(hwnd: HWND) {
    use windows::Win32::Graphics::{Dwm::*, Gdi::CreateRectRgn};
    unsafe {
        let region = CreateRectRgn(0, 0, -1, -1);
        let blur = DWM_BLURBEHIND {
            dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION,
            fEnable: BOOL(1),
            hRgnBlur: region,
            ..Default::default()
        };
        let _ = DwmEnableBlurBehindWindow(hwnd, &blur);
        let _ = DeleteObject(region);
        let no_border = 0xffff_fffe_u32;
        let _ = DwmSetWindowAttribute(
            hwnd, DWMWA_BORDER_COLOR, (&no_border as *const u32).cast(), 4,
        );
    }
}

pub fn set_palette_clip(title: &str, [x, y, right, bottom]: [i32; 4], radius: i32) -> bool {
    use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
    let Some(hwnd) = own_window(title) else { return false };
    enable_alpha(hwnd);
    unsafe {
        let region = CreateRoundRectRgn(x, y, right + 1, bottom + 1, radius * 2, radius * 2);
        if region.is_invalid() {
            return false;
        }
        if SetWindowRgn(hwnd, region, false) != 0 {
            return true;
        }
        let _ = DeleteObject(region);
        false
    }
}

pub fn set_window_clip(title: &str, [left, top, right, bottom]: [i32; 4]) -> bool {
    use windows::Win32::Graphics::Gdi::{CreateRectRgn, SetWindowRgn};

    let Some(hwnd) = own_window(title) else {
        return false;
    };
    unsafe {
        let region = CreateRectRgn(left, top, right, bottom);
        if region.is_invalid() {
            return false;
        }
        // The GL frame redraws this window. Avoid a separate GDI redraw while animating.
        // Windows owns the region on success.
        if SetWindowRgn(hwnd, region, false) != 0 {
            return true;
        }
        let _ = DeleteObject(region);
        false
    }
}

pub fn configure_hud_window(
    title: &str,
    theme: ThemeKind,
    _shape: HudShape,
    fullscreen_overlay: bool,
) {
    let Some(hwnd) = own_window(title) else {
        if title == crate::hud::WINDOW_TITLE {
            CAPTURE_EXCLUDED.store(false, Ordering::Relaxed);
        }
        return;
    };
    unsafe {
        // Hide from taskbar / Alt-Tab and toggle topmost cleanly
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let mut new_ex = (ex | WS_EX_TOOLWINDOW.0) & !WS_EX_APPWINDOW.0;
        if fullscreen_overlay {
            new_ex |= WS_EX_TOPMOST.0;
        } else {
            new_ex &= !WS_EX_TOPMOST.0;
        }
        let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, new_ex as i32);

        let _ = SetWindowPos(
            hwnd,
            if fullscreen_overlay {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            },
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );

        // Let egui paint custom notch/pill corners without DWM rectangular clipping
        let corner_pref = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner_pref as *const _ as *const _,
            std::mem::size_of_val(&corner_pref) as u32,
        );

        let excluded = theme == ThemeKind::LiquidGlass
            && supports_capture_exclusion()
            && SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE).is_ok();
        if !excluded {
            let _ = SetWindowDisplayAffinity(hwnd, WDA_NONE);
        }
        enable_alpha(hwnd);
        // Only the HUD itself draws the captured backdrop.
        if title == crate::hud::WINDOW_TITLE {
            CAPTURE_EXCLUDED.store(excluded, Ordering::Relaxed);
        }

        // The HUD's own masked backdrop keeps the transparent area outside the
        // notch or pill clear, including when capture is unavailable.
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &DWMSBT_NONE as *const _ as *const _,
            std::mem::size_of_val(&DWMSBT_NONE) as u32,
        );
    }
}

pub fn capture_desktop_backdrop(x: i32, y: i32, w: u32, h: u32) -> Option<(u32, u32, Vec<u8>)> {
    if !CAPTURE_EXCLUDED.load(Ordering::Relaxed) {
        return None;
    }
    capture_desktop_region(x, y, w, h)
}

/// Read a physical region of the virtual desktop into a top-down RGBA buffer.
pub fn capture_desktop_region(x: i32, y: i32, w: u32, h: u32) -> Option<(u32, u32, Vec<u8>)> {
    let width = i32::try_from(w).ok()?;
    let height = i32::try_from(h).ok()?;
    let len = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    if len == 0 || len > isize::MAX as usize {
        return None;
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        let screen_dc = GetDC(HWND::default());
        if screen_dc.is_invalid() {
            return None;
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        if mem_dc.is_invalid() {
            ReleaseDC(HWND::default(), screen_dc);
            return None;
        }
        let out = (|| {
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(
                screen_dc, &info, DIB_RGB_COLORS, &mut bits, HANDLE::default(), 0,
            ).ok()?;
            let old = SelectObject(mem_dc, bitmap);
            let result = if !old.is_invalid() && !bits.is_null()
                && BitBlt(
                    mem_dc, 0, 0, width, height, screen_dc, x, y,
                    ROP_CODE(SRCCOPY.0 | CAPTUREBLT.0),
                ).is_ok()
                && GdiFlush().as_bool()
            {
                let mut rgba = std::slice::from_raw_parts(bits.cast::<u8>(), len).to_vec();
                for pixel in rgba.as_chunks_mut::<4>().0 {
                    pixel.swap(0, 2);
                    pixel[3] = 255;
                }
                Some((w, h, rgba))
            } else {
                None
            };
            if !old.is_invalid() {
                let _ = SelectObject(mem_dc, old);
            }
            let _ = DeleteObject(bitmap);
            result
        })();
        let _ = DeleteDC(mem_dc);
        ReleaseDC(HWND::default(), screen_dc);
        out
    }
}

#[allow(dead_code)]
pub fn set_window_bounds_atomic(title: &str, x: i32, y: i32, w: u32, h: u32) {
    let Some(hwnd) = own_window(title) else {
        return;
    };
    unsafe {
        let mut flags = SWP_NOZORDER | SWP_NOACTIVATE;
        if w == 0 || h == 0 {
            flags |= SWP_NOSIZE;
        }
        let _ = SetWindowPos(hwnd, HWND::default(), x, y, w as i32, h as i32, flags);
    }
}

pub fn start_platform_services(event_tx: Sender<PlatformEvent>) {
    let _ = TRAY_TX.set(event_tx.clone());

    // 1. Native Win32 System Tray thread
    thread::Builder::new()
        .name("win-tray".into())
        .spawn(run_tray_thread)
        .ok();

    // 2. Windows UserNotificationListener polling thread
    let notif_tx = event_tx;
    thread::Builder::new()
        .name("win-notifications".into())
        .spawn(move || run_windows_notification_listener(notif_tx))
        .ok();
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        crate::commands::desktop::REBIND => crate::commands::desktop::register(hwnd, wparam.0),
        WM_HOTKEY if wparam.0 == crate::commands::desktop::HOTKEY => {
            crate::commands::desktop::trigger();
            LRESULT(0)
        }
        crate::commands::desktop::REBIND_CAPTURE => {
            crate::commands::desktop::register_recorded(
                hwnd,
                crate::commands::desktop::HOTKEY_CAPTURE,
                wparam.0,
            )
        }
        crate::commands::desktop::REBIND_MIC => crate::commands::desktop::register_recorded(
            hwnd,
            crate::commands::desktop::HOTKEY_MIC,
            wparam.0,
        ),
        WM_HOTKEY if wparam.0 == crate::commands::desktop::HOTKEY_MIC => {
            super::mic_shortcut_pressed();
            LRESULT(0)
        }
        WM_HOTKEY if wparam.0 == crate::commands::desktop::HOTKEY_CAPTURE => {
            crate::commands::desktop::trigger_capture();
            LRESULT(0)
        }
        WM_TRAYICON => {
            let ev = lparam.0 as u32;
            if ev == WM_LBUTTONUP {
                if let Some(tx) = TRAY_TX.get() {
                    let _ = tx.send(PlatformEvent::TrayToggleHud);
                }
            } else if ev == WM_RBUTTONUP || ev == WM_CONTEXTMENU {
                if let Ok(menu) = CreatePopupMenu() {
                    let items = [
                        (CMD_TOGGLE_HUD, "Toggle HUD"),
                        (CMD_TOGGLE_SHAPE, "Switch Notch / Floating Island"),
                        (CMD_CYCLE_THEME, "Cycle Theme"),
                        (CMD_TOGGLE_MIC, "Toggle Mic Mute"),
                        (CMD_CAPTURE_SCREEN, "Capture screen"),
                        (CMD_OPEN_SETTINGS, "Settings..."),
                    ];
                    for (id, label) in items {
                        let w = to_wide(crate::i18n::translated(label));
                        let _ = AppendMenuW(menu, MF_STRING, id, PCWSTR(w.as_ptr()));
                    }
                    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                    let q = to_wide(crate::i18n::translated("Quit Skar"));
                    let _ = AppendMenuW(menu, MF_STRING, CMD_QUIT, PCWSTR(q.as_ptr()));

                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    let _ = SetForegroundWindow(hwnd);
                    let cmd = TrackPopupMenu(
                        menu,
                        TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD | TPM_RIGHTBUTTON,
                        pt.x,
                        pt.y,
                        0,
                        hwnd,
                        None,
                    );
                    let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
                    let _ = DestroyMenu(menu);
                    if cmd.0 > 0 {
                        handle_tray_command(cmd.0 as usize);
                    }
                }
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            handle_tray_command(wparam.0 & 0xFFFF);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn handle_tray_command(cmd_id: usize) {
    if let Some(tx) = TRAY_TX.get() {
        match cmd_id {
            CMD_TOGGLE_HUD => {
                let _ = tx.send(PlatformEvent::TrayToggleHud);
            }
            CMD_TOGGLE_SHAPE => {
                let _ = tx.send(PlatformEvent::TrayToggleShape);
            }
            CMD_CYCLE_THEME => {
                let _ = tx.send(PlatformEvent::TrayCycleTheme);
            }
            CMD_TOGGLE_MIC => {
                let _ = tx.send(PlatformEvent::TrayToggleMicMute);
            }
            CMD_CAPTURE_SCREEN => {
                let _ = tx.send(PlatformEvent::TrayCaptureScreen);
            }
            CMD_OPEN_SETTINGS => {
                let _ = tx.send(PlatformEvent::TrayOpenSettings);
            }
            CMD_QUIT => {
                let _ = tx.send(PlatformEvent::TrayQuit);
                PostQuitMessage(0);
            }
            _ => {}
        }
    }
}

unsafe fn create_custom_tray_icon() -> Option<HICON> {
    let (w, h, rgba) = crate::hud::icons::app_icon_rgba();
    let mut bgra = Vec::with_capacity(rgba.len());
    for px in rgba.as_chunks::<4>().0 {
        bgra.push(px[2]);
        bgra.push(px[1]);
        bgra.push(px[0]);
        bgra.push(px[3]);
    }
    let hbm_color = CreateBitmap(w as i32, h as i32, 1, 32, Some(bgra.as_ptr() as *const _));
    let mask_bytes = vec![0u8; ((w * h) / 8) as usize];
    let hbm_mask = CreateBitmap(w as i32, h as i32, 1, 1, Some(mask_bytes.as_ptr() as *const _));
    let ii = ICONINFO {
        fIcon: BOOL(1),
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: hbm_mask,
        hbmColor: hbm_color,
    };
    let icon = CreateIconIndirect(&ii).ok();
    let _ = DeleteObject(hbm_color);
    let _ = DeleteObject(hbm_mask);
    icon
}

fn run_tray_thread() {
    unsafe {
        let class_name = to_wide("SkarTrayWindowClass");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(tray_wnd_proc),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let Ok(hwnd) = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            PCWSTR(class_name.as_ptr()),
            PCWSTR(class_name.as_ptr()),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            0,
            0,
            HWND::default(),
            None,
            None,
            None,
        ) else {
            return;
        };

        let custom_hicon = create_custom_tray_icon();
        let tray_hicon = custom_hicon
            .unwrap_or_else(|| LoadIconW(None, IDI_APPLICATION).unwrap_or_default());
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAYICON,
            hIcon: tray_hicon,
            ..Default::default()
        };
        let tip = to_wide("Skar — Dynamic Island HUD");
        let copy_len = tip.len().min(nid.szTip.len());
        nid.szTip[..copy_len].copy_from_slice(&tip[..copy_len]);

        let _ = Shell_NotifyIconW(NIM_ADD, &nid);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        if let Some(hi) = custom_hicon {
            let _ = DestroyIcon(hi);
        }
    }
}

// UserNotification exposes the visual binding but not ToastNotification.Priority.
fn urgent_title(title: &str) -> bool {
    let title = title.trim_start().to_ascii_lowercase();
    [
        "urgent:",
        "[urgent]",
        "critical:",
        "[critical]",
        "incoming call",
        "alarm:",
    ]
    .iter()
    .any(|tag| title.starts_with(tag))
}

fn run_windows_notification_listener(tx: Sender<PlatformEvent>) {
    let Ok(listener) = UserNotificationListener::Current() else {
        return;
    };
    let access = listener
        .RequestAccessAsync()
        .ok()
        .and_then(|op| op.get().ok());
    if access != Some(UserNotificationListenerAccessStatus::Allowed) {
        return;
    }

    let mut seen: HashSet<u32> = HashSet::new();
    let mut initialized = false;

    loop {
        if let Ok(op) = listener.GetNotificationsAsync(NotificationKinds::Toast) {
            if let Ok(list) = op.get() {
                let count = list.Size().unwrap_or(0);
                let mut current_ids = HashSet::with_capacity(count as usize);
                for i in 0..count {
                    if let Ok(n) = list.GetAt(i) {
                        let id = n.Id().unwrap_or(0);
                        current_ids.insert(id);
                        if seen.insert(id) && initialized {
                            let app_name = n
                                .AppInfo()
                                .ok()
                                .and_then(|a| a.DisplayInfo().ok())
                                .and_then(|d| d.DisplayName().ok())
                                .map(|s| s.to_string())
                                .unwrap_or_else(|| "Windows".into());

                            let app = n.AppInfo().ok();
                            let desktop_entry = app
                                .as_ref()
                                .and_then(|a| a.AppUserModelId().ok())
                                .map(|id| id.to_string())
                                .filter(|id| !id.is_empty());
                            let icon_rgba = app
                                .as_ref()
                                .and_then(app_logo)
                                .and_then(|bytes| image::load_from_memory(&bytes).ok())
                                .map(|img| {
                                    let img = img.thumbnail(96, 96).into_rgba8();
                                    (img.width(), img.height(), img.into_raw())
                                });
                            let mut urgent = false;
                            let mut title = String::new();
                            let mut body = String::new();
                            if let Ok(notif) = n.Notification() {
                                if let Ok(visual) = notif.Visual() {
                                    if let Ok(template) = KnownNotificationBindings::ToastGeneric() {
                                        if let Ok(binding) = visual.GetBinding(&template) {
                                            if let Ok(hints) = binding.Hints() {
                                                urgent = ["scenario", "priority", "urgency"]
                                                    .iter()
                                                    .filter_map(|key| {
                                                        hints.Lookup(&(*key).into()).ok()
                                                    })
                                                    .any(|v| {
                                                        matches!(
                                                            v.to_string()
                                                                .to_ascii_lowercase()
                                                                .as_str(),
                                                            "alarm"
                                                                | "incomingcall"
                                                                | "urgent"
                                                                | "high"
                                                                | "critical"
                                                        )
                                                    });
                                            }
                                            if let Ok(texts) = binding.GetTextElements() {
                                                let tcount = texts.Size().unwrap_or(0);
                                                if tcount >= 1 {
                                                    title = texts
                                                        .GetAt(0)
                                                        .ok()
                                                        .and_then(|e| e.Text().ok())
                                                        .map(|s| s.to_string())
                                                        .unwrap_or_default();
                                                }
                                                if tcount >= 2 {
                                                    body = texts
                                                        .GetAt(1)
                                                        .ok()
                                                        .and_then(|e| e.Text().ok())
                                                        .map(|s| s.to_string())
                                                        .unwrap_or_default();
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            if !title.is_empty() || !body.is_empty() {
                                let _ = tx.send(PlatformEvent::NotificationReceived(
                                    NotificationEntry {
                                        id: id as u64,
                                        app_name,
                                        timestamp: Local::now(),
                                        desktop_entry,
                                        icon_rgba,
                                        is_urgent: urgent || urgent_title(&title),
                                        title,
                                        body,
                                        ..Default::default()
                                    },
                                ));
                            }
                        }
                    }
                }
                seen = current_ids;
                initialized = true;
            }
        }
        thread::sleep(Duration::from_millis(1500));
    }
}

fn read_smtc_session_info(
    session: &windows::Media::Control::GlobalSystemMediaTransportControlsSession,
) -> MediaInfo {
    let player_name = session
        .SourceAppUserModelId()
        .map(|s| s.to_string())
        .unwrap_or_else(|_| "Media".into());

    let status = session
        .GetPlaybackInfo()
        .ok()
        .and_then(|p| p.PlaybackStatus().ok())
        .map(|s| match s {
            GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing => {
                PlaybackStatus::Playing
            }
            GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused => {
                PlaybackStatus::Paused
            }
            _ => PlaybackStatus::Stopped,
        })
        .unwrap_or(PlaybackStatus::Stopped);

    let (title, artist, album) = session
        .TryGetMediaPropertiesAsync()
        .ok()
        .and_then(|op| op.get().ok())
        .map(|props| {
            (
                props.Title().map(|s| s.to_string()).unwrap_or_default(),
                props.Artist().map(|s| s.to_string()).unwrap_or_default(),
                props.AlbumTitle().map(|s| s.to_string()).unwrap_or_default(),
            )
        })
        .unwrap_or_default();

    let (position_secs, duration_secs, timeline_missing, timeline_anchor) = session
        .GetTimelineProperties()
        .ok()
        .map(|tl| {
            let reported_pos = tl
                .Position()
                .ok()
                .map(|t| t.Duration as f64 / 10_000_000.0);
            let mut pos = reported_pos.unwrap_or(0.0);
            let updated = tl.LastUpdatedTime().ok().filter(|t| t.UniversalTime > 0);
            let anchor = reported_pos.zip(updated).map(|(position_secs, updated)| TimelineAnchor {
                position_secs,
                updated_ticks: updated.UniversalTime,
            });
            let missing = reported_pos.is_none() || (pos == 0.0 && updated.is_none());
            let end = tl
                .EndTime()
                .map(|t| t.Duration as f64 / 10_000_000.0)
                .unwrap_or(0.0);
            // Browsers (e.g. music.youtube.com on Chrome/Edge) only push SMTC Position on seek/play,
            // so extrapolate elapsed time from LastUpdatedTime while actively Playing!
            if status == PlaybackStatus::Playing && !missing {
                if let Some(updated) = updated {
                    if let Ok(unix_dur) =
                        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
                    {
                        let now_ticks = (unix_dur.as_secs() as i64 + 11_644_473_600) * 10_000_000
                            + (unix_dur.subsec_nanos() as i64 / 100);
                        let elapsed = (now_ticks - updated.UniversalTime) as f64 / 10_000_000.0;
                        if elapsed > 0.0 && elapsed < 3600.0 {
                            pos += elapsed;
                        }
                    }
                }
            }
            let pos = if end > 0.5 {
                pos.clamp(0.0, end)
            } else {
                pos.max(0.0)
            };
            (pos, end.max(0.0), missing, anchor)
        })
        .unwrap_or((0.0, 0.0, true, None));

    MediaInfo {
        title,
        artist,
        album,
        desktop_entry: Some(player_name.clone()),
        player_name,
        status,
        position_secs,
        timeline_missing,
        timeline_anchor,
        duration_secs,
        art_url: None,
    }
}

fn pick_best_smtc_session(
    mgr: &GlobalSystemMediaTransportControlsSessionManager,
) -> Option<(
    windows::Media::Control::GlobalSystemMediaTransportControlsSession,
    MediaInfo,
)> {
    let mut choice = super::MediaChoice::new();
    let current = mgr.GetCurrentSession().ok();
    if let Some(cur) = &current {
        if choice.consider(cur.clone(), read_smtc_session_info(cur)) {
            return choice.best;
        }
    }
    if let Ok(sessions) = mgr.GetSessions() {
        for session in sessions {
            if current.as_ref() == Some(&session) {
                continue;
            }
            let info = read_smtc_session_info(&session);
            if choice.consider(session, info) {
                break;
            }
        }
    }
    choice.best
}

// Keep the subscriptions alive between clock samples. A session-list change
// rebuilds the set before selecting the next player.
struct MediaWatch {
    manager: GlobalSystemMediaTransportControlsSessionManager,
    events: std::sync::mpsc::Receiver<()>,
    changed: std::sync::Arc<AtomicBool>,
    unsubscribe: Vec<Box<dyn FnOnce()>>,
}

impl Drop for MediaWatch {
    fn drop(&mut self) {
        for remove in self.unsubscribe.drain(..) {
            remove();
        }
    }
}

impl MediaWatch {
    fn new() -> Option<Self> {
        use windows::Foundation::TypedEventHandler;
        let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
            .ok()?
            .get()
            .ok()?;
        let (tx, events) = std::sync::mpsc::sync_channel(1);
        let changed = std::sync::Arc::new(AtomicBool::new(false));
        let mut unsubscribe: Vec<Box<dyn FnOnce()>> = Vec::new();
        macro_rules! listen {
            ($source:ident,$event:ident,$remove:ident,$refresh:expr) => {{
                let tx = tx.clone();
                let dirty = changed.clone();
                let handler = TypedEventHandler::new(move |_, _| {
                    if $refresh {
                        dirty.store(true, Ordering::Release);
                    }
                    let _ = tx.try_send(());
                    Ok(())
                });
                if let Ok(token) = $source.$event(&handler) {
                    let source = $source.clone();
                    unsubscribe.push(Box::new(move || {
                        let _ = source.$remove(token);
                    }));
                }
            }};
        }
        listen!(manager, SessionsChanged, RemoveSessionsChanged, true);
        listen!(
            manager,
            CurrentSessionChanged,
            RemoveCurrentSessionChanged,
            false
        );
        if let Ok(sessions) = manager.GetSessions() {
            for session in sessions {
                listen!(
                    session,
                    MediaPropertiesChanged,
                    RemoveMediaPropertiesChanged,
                    false
                );
                listen!(
                    session,
                    PlaybackInfoChanged,
                    RemovePlaybackInfoChanged,
                    false
                );
            }
        }
        Some(Self {
            manager,
            events,
            changed,
            unsubscribe,
        })
    }
}

thread_local! {
    static MEDIA_WATCH: std::cell::RefCell<Option<MediaWatch>> = const { std::cell::RefCell::new(None) };
}

pub fn wait_for_media_change(timeout: Duration) {
    MEDIA_WATCH.with_borrow(|watch| {
        if let Some(watch) = watch {
            if !matches!(
                watch.events.recv_timeout(timeout),
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
            ) {
                return;
            }
        }
        std::thread::sleep(timeout);
    });
}

pub fn query_media_info() -> MediaInfo {
    MEDIA_WATCH.with_borrow_mut(|watch| {
        if watch
            .as_ref()
            .is_none_or(|w| w.changed.load(Ordering::Acquire) || w.manager.GetSessions().is_err())
        {
            *watch = MediaWatch::new();
        }
        watch
            .as_ref()
            .and_then(|w| pick_best_smtc_session(&w.manager))
            .map(|(_, info)| info)
            .unwrap_or_default()
    })
}

pub fn fetch_media_art_bytes(_art_url: Option<&str>) -> Option<Vec<u8>> {
    let mgr = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .ok()?
        .get()
        .ok()?;
    let (session, _) = pick_best_smtc_session(&mgr)?;
    let props = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    read_smtc_thumbnail_bytes(&props)
}

fn read_smtc_thumbnail_bytes(
    props: &GlobalSystemMediaTransportControlsSessionMediaProperties,
) -> Option<Vec<u8>> {
    stream_bytes(props.Thumbnail().ok()?.OpenReadAsync().ok()?.get().ok()?)
}

pub fn app_logo(app: &windows::ApplicationModel::AppInfo) -> Option<Vec<u8>> {
    stream_bytes(
        app.DisplayInfo()
            .ok()?
            .GetLogo(windows::Foundation::Size {
                Width: 96.,
                Height: 96.,
            })
            .ok()?
            .OpenReadAsync()
            .ok()?
            .get()
            .ok()?,
    )
}

fn stream_bytes(
    stream: windows::Storage::Streams::IRandomAccessStreamWithContentType,
) -> Option<Vec<u8>> {
    const MAX_THUMB_BYTES: u64 = 16 * 1024 * 1024;
    let size = stream.Size().ok()?;
    if size == 0 || size > MAX_THUMB_BYTES {
        return None;
    }
    let input = stream.GetInputStreamAt(0).ok()?;
    let reader = DataReader::CreateDataReader(&input).ok()?;

    let mut out = Vec::with_capacity(size as usize);
    let mut remaining = size as u32;
    while remaining > 0 {
        let loaded = reader.LoadAsync(remaining).ok()?.get().ok()?;
        if loaded == 0 {
            break;
        }
        let mut chunk = vec![0u8; loaded as usize];
        reader.ReadBytes(&mut chunk).ok()?;
        out.extend_from_slice(&chunk);
        remaining -= loaded;
    }
    let _ = reader.Close();
    if out.is_empty() { None } else { Some(out) }
}

pub fn send_media_command(cmd: MediaCommand) {
    let Ok(mgr_op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() else {
        return;
    };
    let Ok(mgr) = mgr_op.get() else {
        return;
    };
    let Some((session, _)) = pick_best_smtc_session(&mgr) else {
        return;
    };
    match cmd {
        MediaCommand::PlayPause => {
            let _ = session.TryTogglePlayPauseAsync().and_then(|op| op.get());
        }
        MediaCommand::Next => {
            let _ = session.TrySkipNextAsync().and_then(|op| op.get());
        }
        MediaCommand::Previous => {
            let _ = session.TrySkipPreviousAsync().and_then(|op| op.get());
        }
        MediaCommand::SeekRelative(delta) => {
            if let Ok(tl) = session.GetTimelineProperties() {
                if let Ok(pos) = tl.Position() {
                    let target = (pos.Duration + (delta * 10_000_000.0) as i64).max(0);
                    let _ = session
                        .TryChangePlaybackPositionAsync(target)
                        .and_then(|op| op.get());
                }
            }
        }
        MediaCommand::SeekTo(secs) => {
            let target = (secs.max(0.0) * 10_000_000.0) as i64;
            let _ = session
                .TryChangePlaybackPositionAsync(target)
                .and_then(|op| op.get());
        }
    }
}

pub(super) fn with_endpoint<F, T>(flow: windows::Win32::Media::Audio::EDataFlow, f: F) -> Option<T>
where
    F: FnOnce(&IAudioEndpointVolume) -> Option<T>,
{
    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let should_uninit = hr.is_ok();
        let res = (|| {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let device = enumerator
                .GetDefaultAudioEndpoint(flow, eConsole)
                .or_else(|_| enumerator.GetDefaultAudioEndpoint(flow, eCommunications))
                .ok()?;
            let vol: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).ok()?;
            f(&vol)
        })();
        if should_uninit {
            CoUninitialize();
        }
        res
    }
}

pub fn get_mic_muted() -> Option<bool> {
    with_endpoint(eCapture, |vol| unsafe { vol.GetMute().ok().map(|b| b.as_bool()) })
}

pub fn speaker_volume(set: Option<u8>, toggle: bool) -> Option<(u8, bool)> {
    with_endpoint(windows::Win32::Media::Audio::eRender, |vol| unsafe {
        if let Some(percent) = set {
            vol.SetMasterVolumeLevelScalar(percent.min(100) as f32 / 100., std::ptr::null()).ok()?;
        }
        if toggle {
            let muted = vol.GetMute().ok()?.as_bool();
            vol.SetMute(!muted, std::ptr::null()).ok()?;
        }
        Some(((vol.GetMasterVolumeLevelScalar().ok()? * 100.).round() as u8, vol.GetMute().ok()?.as_bool()))
    })
}

pub fn toggle_mic_mute() -> Option<bool> {
    with_endpoint(eCapture, |vol| unsafe {
        let current = vol.GetMute().ok()?.as_bool();
        let next = !current;
        vol.SetMute(BOOL::from(next), std::ptr::null()).ok()?;
        Some(next)
    })
}

/// Calls the built-in display's brightness driver interface. Desktop monitors don't have
/// one, so this fails there.
fn lcd_ioctl(code: u32, input: &[u8], output: &mut [u8]) -> Option<u32> {
    use std::os::windows::io::AsRawHandle;
    let lcd = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(r"\\.\LCD")
        .ok()?;
    let mut written = 0u32;
    unsafe {
        windows::Win32::System::IO::DeviceIoControl(
            HANDLE(lcd.as_raw_handle()),
            code,
            (!input.is_empty()).then_some(input.as_ptr().cast()),
            input.len() as u32,
            (!output.is_empty()).then_some(output.as_mut_ptr().cast()),
            output.len() as u32,
            Some(&mut written),
            None,
        )
        .ok()?;
    }
    Some(written)
}

// DISPLAY_BRIGHTNESS is three bytes: which power source applies (1 = mains, 2 = battery,
// 3 = both), then the mains and battery levels in percent.
const IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS: u32 = 0x0023_0498;
const IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS: u32 = 0x0023_049c;

pub fn read_brightness() -> Option<u8> {
    let mut level = [0u8; 3];
    let got = lcd_ioctl(IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS, &[], &mut level)?;
    (got >= 3).then(|| if level[0] == 2 { level[2] } else { level[1] }.min(100))
}

pub fn set_brightness(pct: u8) -> bool {
    let pct = pct.min(100);
    lcd_ioctl(IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS, &[3, pct, pct], &mut []).is_some()
}

pub fn adjust_volume(steps: i32) {
    let key = if steps > 0 {
        VK_VOLUME_UP
    } else if steps < 0 {
        VK_VOLUME_DOWN
    } else {
        return;
    };
    for _ in 0..steps.unsigned_abs().min(5) {
        send_key_chord(&[key]);
    }
}

pub fn query_gpu_telemetry() -> GpuTelemetry {
    if let Ok(out) = Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,utilization.gpu,temperature.gpu,memory.used,memory.total",
            "--format=csv,noheader,nounits",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            let line = text.lines().next().unwrap_or("");
            let parts: Vec<&str> = line.trim().split(',').map(|s| s.trim()).collect();
            if parts.len() >= 5 {
                return GpuTelemetry {
                    name: parts[0].to_string(),
                    usage_pct: parts[1].parse().ok(),
                    temp_c: parts[2].parse().ok(),
                    vram_used_mb: parts[3].parse().ok(),
                    vram_total_mb: parts[4].parse().ok(),
                };
            }
        }
    }
    super::telemetry_windows::gpu().unwrap_or_else(|| GpuTelemetry {
        name: "System GPU".into(),
        ..Default::default()
    })
}

pub fn read_clipboard_files() -> Vec<PathBuf> {
    const CF_HDROP: u32 = 15;
    let mut paths = Vec::new();
    unsafe {
        if OpenClipboard(HWND::default()).is_err() {
            return paths;
        }
        if let Ok(handle) = GetClipboardData(CF_HDROP) {
            let hdrop = HDROP(handle.0);
            let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, None);
            for i in 0..count {
                let len = DragQueryFileW(hdrop, i, None);
                if len > 0 {
                    let mut buf = vec![0u16; (len + 1) as usize];
                    let written = DragQueryFileW(hdrop, i, Some(&mut buf));
                    if written > 0 {
                        let s = String::from_utf16_lossy(&buf[..written as usize]);
                        let pb = PathBuf::from(s);
                        if pb.exists() {
                            paths.push(pb);
                        }
                    }
                }
            }
        }
        let _ = CloseClipboard();
    }
    paths
}

pub fn launch_app(command: &str, args: &[String]) -> Result<(), String> {
    Command::new(command)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Failed to launch {}: {}", command, e))
}

pub fn open_path_or_url(target: &str) {
    let verb = to_wide("open");
    let file = to_wide(target);
    unsafe {
        let _ = ShellExecuteW(
            HWND::default(),
            PCWSTR(verb.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

pub(crate) fn send_key_chord(keys: &[VIRTUAL_KEY]) {
    let mut inputs: Vec<INPUT> = Vec::with_capacity(keys.len() * 2);
    for &vk in keys {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    ..Default::default()
                },
            },
        });
    }
    for &vk in keys.iter().rev() {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    dwFlags: KEYEVENTF_KEYUP,
                    ..Default::default()
                },
            },
        });
    }
    unsafe {
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn perform_system_action(action: SystemAction) -> Result<String, String> {
    match action {
        SystemAction::ShowDesktop => {
            send_key_chord(&[VK_LWIN, VK_D]);
            Ok("Toggled Desktop".into())
        }
        SystemAction::OpenTaskManager => {
            launch_app("taskmgr.exe", &[])?;
            Ok("Opened Task Manager".into())
        }
        SystemAction::OpenSystemSettings => {
            open_path_or_url("ms-settings:");
            Ok("Opened Windows Settings".into())
        }
    }
}

pub fn set_autostart(enabled: bool) -> Result<String, String> {
    let subkey = to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let value_name = to_wide("Skar");
    unsafe {
        let mut hkey = HKEY::default();
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
        .ok()
        .map_err(|e| format!("Registry open failed: {}", e))?;

        let result = if enabled {
            let exe = std::env::current_exe()
                .map(|p| format!("\"{}\"", p.display()))
                .unwrap_or_else(|_| "skar.exe".into());
            let data = to_wide(&exe);
            let bytes: &[u8] =
                std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * 2);
            RegSetValueExW(hkey, PCWSTR(value_name.as_ptr()), 0, REG_SZ, Some(bytes))
                .ok()
                .map(|_| "Enabled Start with Windows (HKCU Run)".to_string())
                .map_err(|e| format!("Registry write failed: {}", e))
        } else {
            let _ = RegDeleteValueW(hkey, PCWSTR(value_name.as_ptr()));
            Ok("Disabled Start with Windows".to_string())
        };

        let _ = RegCloseKey(hkey);
        result
    }
}

pub fn install_app_menu_shortcut() -> Result<String, String> {
    let exe = std::env::current_exe()
        .map(|p| p.display().to_string())
        .map_err(|e| e.to_string())?;
    let script = format!(
        "$s=(New-Object -COM WScript.Shell).CreateShortcut(\"$env:APPDATA\\Microsoft\\Windows\\Start Menu\\Programs\\Skar.lnk\");\
         $s.TargetPath='{}';$s.IconLocation=$s.TargetPath+',0';$s.Description='Skar Dynamic Island HUD';$s.Save()",
        exe.replace('\'', "''")
    );
    let status = Command::new("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok("Installed Start Menu shortcut (Skar.lnk)".into())
    } else {
        Err("Failed to create Start Menu shortcut".into())
    }
}

// winit rewrites the entire extended style on MousePassthrough changes,
// dropping Skar's tool-window flag. Change just the input flags instead.
pub(crate) fn set_click_through(title: &str, enabled: bool) -> bool {
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetLayeredWindowAttributes, LWA_ALPHA, WS_EX_LAYERED, WS_EX_TRANSPARENT,
    };
    let Some(hwnd) = own_window(title) else { return false };
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let flags = WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0;
        let next = if enabled { style | flags } else { style & !flags };
        if next != style {
            SetWindowLongW(hwnd, GWL_EXSTYLE, next as i32);
        }
        // A newly layered window needs an explicit opacity before it is visible.
        if enabled && SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA).is_err() {
            return false;
        }
        GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 == next
    }
}

pub(crate) fn function_key_down(key: u8) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_F1};
    unsafe { GetAsyncKeyState(i32::from(VK_F1.0) + i32::from(key) - 1) < 0 }
}

pub(crate) fn unpressed_cursor() -> Option<(i32, i32)> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
    };
    if [VK_LBUTTON, VK_MBUTTON, VK_RBUTTON]
        .iter()
        .any(|k| unsafe { GetAsyncKeyState(k.0.into()) < 0 })
    {
        return None;
    }
    get_cursor_pos()
}

pub(crate) fn maximized_browser(x: i32, y: i32) -> bool {
    use windows::Win32::{
        Foundation::{CloseHandle, RECT},
        System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION,
        },
        UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowRect, IsIconic, IsZoomed},
    };
    unsafe {
        let hwnd = GetForegroundWindow();
        let mut rect = RECT::default();
        if !IsZoomed(hwnd).as_bool()
            || IsIconic(hwnd).as_bool()
            || GetWindowRect(hwnd, &mut rect).is_err()
            || x < rect.left
            || x >= rect.right
            || y < rect.top
            || y >= rect.bottom
        {
            return false;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let result = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        if result.is_err() {
            return false;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]).to_ascii_lowercase();
        let name = path.rsplit('\\').next().unwrap_or_default();
        super::browser::browser_name(name)
            || (name == "browser.exe"
                && ["yandexbrowser", "coccoc", "centbrowser"]
                    .iter()
                    .any(|dir| path.split('\\').any(|part| part == *dir)))
    }
}

#[cfg(test)]
mod window_clip_tests {
    use super::*;
    use windows::core::w;
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::GetWindowRgnBox;
    use windows::Win32::UI::WindowsAndMessaging::{DestroyWindow, GetClientRect, WS_POPUP};

    #[test]
    #[ignore = "requires Windows media session access"]
    fn windows_live_media_subscription() {
        let watch = MediaWatch::new().unwrap();
        assert!(watch.unsubscribe.len() >= 2);
        assert!(watch.manager.GetSessions().is_ok());
    }

    #[test]
    fn explicit_notification_urgency() {
        assert!(urgent_title(" [URGENT] Server offline"));
        assert!(urgent_title("Incoming call from Jane"));
        assert!(!urgent_title("No urgent updates"));
    }

    #[test]
    fn clipping_the_pill_keeps_the_native_canvas_size() {
        const TITLE: &str = "Skar window clip test";
        struct TestWindow(HWND);
        impl Drop for TestWindow {
            fn drop(&mut self) {
                let _ = unsafe { DestroyWindow(self.0) };
            }
        }

        unsafe {
            let hwnd = TestWindow(CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!("Skar window clip test"),
                WS_POPUP,
                0, 0, 472, 258,
                None, None, None, None,
            ).unwrap());
            use windows::Win32::UI::WindowsAndMessaging::{WS_EX_LAYERED, WS_EX_TRANSPARENT};
            SetWindowLongW(hwnd.0, GWL_EXSTYLE, WS_EX_TOOLWINDOW.0 as i32);
            assert!(set_click_through(TITLE, true));
            assert_eq!(GetWindowLongW(hwnd.0, GWL_EXSTYLE) as u32,
                WS_EX_TOOLWINDOW.0 | WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0);
            assert!(set_click_through(TITLE, false));
            assert_eq!(GetWindowLongW(hwnd.0, GWL_EXSTYLE) as u32, WS_EX_TOOLWINDOW.0);
            let mut initial = RECT::default();
            GetClientRect(hwnd.0, &mut initial).unwrap();

            use windows::Win32::Graphics::Gdi::{CreateRectRgn, GetWindowRgn, PtInRegion};
            for height in [220, 80, 210] {
                assert!(set_palette_clip(TITLE, [0, 0, 430, height], 18));
                let region = CreateRectRgn(0, 0, 0, 0);
                GetWindowRgn(hwnd.0, region);
                assert!(!PtInRegion(region, 0, 0).as_bool());
                assert!(PtInRegion(region, 215, height - 1).as_bool());
                assert!(!PtInRegion(region, 215, height).as_bool());
                let _ = DeleteObject(region);
            }

            for clip in [[0, 0, 0, 0], [136, 0, 336, 4], [116, 0, 356, 44], [98, 0, 374, 83], [16, 0, 456, 225], [116, 0, 356, 44]] {
                assert!(set_window_clip(TITLE, clip));
                let mut clipped = RECT::default();
                GetWindowRgnBox(hwnd.0, &mut clipped);
                assert_eq!([clipped.left, clipped.top, clipped.right, clipped.bottom], clip);

                let mut client = RECT::default();
                GetClientRect(hwnd.0, &mut client).unwrap();
                assert_eq!(client, initial);
            }
        }
    }
}
