use crate::platform::MonitorGeometry;
use image::RgbaImage;

pub(super) const OVERLAY_TITLE: &str = "Skar Screen Search";

pub(super) struct Snapshot {
    pub bounds: MonitorGeometry,
    pub pixels: RgbaImage,
}

pub(super) fn capture() -> Result<Vec<Snapshot>, String> {
    let snapshots = capture_displays();
    if snapshots.is_empty() {
        return Err("Skar couldn't capture the desktop. Screen search needs Windows or a composited X11 desktop.".into());
    }
    Ok(snapshots)
}

#[cfg(target_os = "windows")]
fn capture_displays() -> Vec<Snapshot> {
    use crate::hud::WINDOW_TITLE;
    use crate::platform::windows::{capture_desktop_region, get_monitor_at_cursor, own_window};
    use windows::Win32::Foundation::{BOOL, LPARAM, RECT};
    use windows::Win32::Graphics::Dwm::DwmFlush;
    use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE, SW_SHOWNOACTIVATE};

    unsafe extern "system" fn collect_display(
        _monitor: HMONITOR,
        _dc: HDC,
        rect: *mut RECT,
        state: LPARAM,
    ) -> BOOL {
        let displays = &mut *(state.0 as *mut Vec<MonitorGeometry>);
        let rect = &*rect;
        displays.push(MonitorGeometry {
            x: rect.left,
            y: rect.top,
            width: rect.right - rect.left,
            height: rect.bottom - rect.top,
        });
        BOOL(1)
    }

    let active = get_monitor_at_cursor();
    let mut monitors = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(collect_display),
            LPARAM((&mut monitors as *mut Vec<MonitorGeometry>) as isize),
        );
    }
    if monitors.is_empty() {
        monitors.push(active);
    }
    prioritize_display(&mut monitors, (active.x, active.y));

    // Hide the HUD during the brief snapshot, including on builds where capture
    // exclusion is unavailable or GDI renders excluded windows as black.
    let hud = own_window(WINDOW_TITLE);
    let was_visible = hud.is_some_and(|handle| unsafe { ShowWindow(handle, SW_HIDE).as_bool() });
    if was_visible {
        unsafe {
            let _ = DwmFlush();
        }
    }
    let snapshots = capture_monitors(monitors, |bounds, width, height| {
        capture_desktop_region(bounds.x, bounds.y, width, height)
    });
    if let Some(handle) = hud.filter(|_| was_visible) {
        unsafe {
            let _ = ShowWindow(handle, SW_SHOWNOACTIVATE);
        }
    }
    snapshots
}

#[cfg(target_os = "linux")]
fn capture_displays() -> Vec<Snapshot> {
    use crate::hud::WINDOW_TITLE;
    use crate::platform;
    use x11rb::connection::Connection;
    use x11rb::protocol::randr::ConnectionExt;

    if std::env::var("XDG_SESSION_TYPE").is_ok_and(|session| session == "wayland") {
        return Vec::new();
    }

    let Some(mut monitors) = x11rb::connect(None).ok().map(|(connection, screen)| {
        let root = connection.setup().roots[screen].root;
        connection
            .randr_get_monitors(root, true)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .map(|response| {
                response
                    .monitors
                    .into_iter()
                    .map(|display| MonitorGeometry {
                        x: display.x.into(),
                        y: display.y.into(),
                        width: display.width.into(),
                        height: display.height.into(),
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    }) else {
        return Vec::new();
    };
    if monitors.is_empty() {
        monitors.push(platform::get_primary_monitor());
    }
    let cursor = platform::get_cursor_pos().unwrap_or_default();
    prioritize_display(&mut monitors, cursor);
    capture_monitors(monitors, |bounds, width, height| {
        platform::capture_desktop_backdrop(WINDOW_TITLE, bounds.x, bounds.y, width, height)
    })
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
fn capture_displays() -> Vec<Snapshot> {
    Vec::new()
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
fn capture_monitors(
    monitors: Vec<MonitorGeometry>,
    capture_region: impl Fn(MonitorGeometry, u32, u32) -> Option<(u32, u32, Vec<u8>)>,
) -> Vec<Snapshot> {
    monitors
        .into_iter()
        .filter_map(|bounds| {
            let width = u32::try_from(bounds.width).ok()?;
            let height = u32::try_from(bounds.height).ok()?;
            let (width, height, rgba) = capture_region(bounds, width, height)?;
            let pixels = RgbaImage::from_raw(width, height, rgba)?;
            Some(Snapshot { bounds, pixels })
        })
        .collect()
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
fn prioritize_display(monitors: &mut Vec<MonitorGeometry>, cursor: (i32, i32)) {
    monitors.sort_by_key(|bounds| {
        let outside = cursor.0 < bounds.x
            || cursor.0 >= bounds.x + bounds.width
            || cursor.1 < bounds.y
            || cursor.1 >= bounds.y + bounds.height;
        (outside, bounds.y, bounds.x)
    });
    monitors.dedup_by_key(|bounds| (bounds.x, bounds.y, bounds.width, bounds.height));
}

#[cfg(target_os = "windows")]
pub(super) fn place_overlay(title: &str, bounds: MonitorGeometry) {
    // egui viewport positions use points from the parent monitor. Apply the
    // final native rectangle in desktop pixels for mixed-DPI displays.
    crate::platform::set_window_bounds_atomic(
        title,
        bounds.x,
        bounds.y,
        bounds.width as u32,
        bounds.height as u32,
    );
}

#[cfg(not(target_os = "windows"))]
pub(super) fn place_overlay(_title: &str, _bounds: MonitorGeometry) {}
