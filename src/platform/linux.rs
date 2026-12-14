use crate::config::{HudShape, ThemeKind};
use crate::platform::{
    BatteryInfo, GpuTelemetry, MediaCommand, MediaInfo, MonitorGeometry, NotificationEntry,
    PlatformEvent, PlaybackStatus, SystemAction,
};
use chrono::Local;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread;

static LINUX_ALWAYS_ON_TOP: AtomicBool = AtomicBool::new(true);
use x11rb::connection::Connection;
use x11rb::protocol::composite::ConnectionExt as CompositeExt;
use x11rb::protocol::randr::ConnectionExt as RandrExt;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageData, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as XprotoExt,
    EventMask, GrabMode, MapState, ModMask, PropMode, StackMode, Window, WindowClass,
    CLIENT_MESSAGE_EVENT,
};
use x11rb::wrapper::ConnectionExt as WrapperExt;

pub fn get_cursor_pos() -> Option<(i32, i32)> {
    with_x11(|conn, screen_num| {
        let root = conn.setup().roots[screen_num].root;
        let reply = conn.query_pointer(root).ok()?.reply().ok()?;
        Some((reply.root_x as i32, reply.root_y as i32))
    })
}

pub fn get_primary_monitor() -> MonitorGeometry {
    if let Ok((conn, screen_num)) = x11rb::connect(None) {
        let screen = &conn.setup().roots[screen_num];
        let root = screen.root;
        if let Ok(primary_cookie) = conn.randr_get_output_primary(root) {
            if let Ok(primary) = primary_cookie.reply() {
                if primary.output != 0 {
                    if let Ok(res_cookie) = conn.randr_get_screen_resources_current(root) {
                        if let Ok(res) = res_cookie.reply() {
                            if let Ok(out_cookie) =
                                conn.randr_get_output_info(primary.output, res.config_timestamp)
                            {
                                if let Ok(out) = out_cookie.reply() {
                                    if out.crtc != 0 {
                                        if let Ok(crtc_cookie) =
                                            conn.randr_get_crtc_info(out.crtc, res.config_timestamp)
                                        {
                                            if let Ok(crtc) = crtc_cookie.reply() {
                                                if crtc.width > 0 && crtc.height > 0 {
                                                    return MonitorGeometry {
                                                        x: crtc.x as i32,
                                                        y: crtc.y as i32,
                                                        width: crtc.width as i32,
                                                        height: crtc.height as i32,
                                                    };
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        return MonitorGeometry {
            x: 0,
            y: 0,
            width: screen.width_in_pixels as i32,
            height: screen.height_in_pixels as i32,
        };
    }
    MonitorGeometry::default()
}

fn intern(conn: &impl Connection, name: &str) -> Option<u32> {
    conn.intern_atom(false, name.as_bytes())
        .ok()?
        .reply()
        .ok()
        .map(|r| r.atom)
}

fn find_window_by_title(conn: &impl Connection, root: Window, target: &str) -> Option<Window> {
    let net_wm_name = intern(conn, "_NET_WM_NAME");
    let tree = conn.query_tree(root).ok()?.reply().ok()?;
    for &child in &tree.children {
        if let Ok(cookie) = conn.get_property(false, child, AtomEnum::WM_NAME, AtomEnum::STRING, 0, 128) {
            if let Ok(reply) = cookie.reply() {
                if String::from_utf8_lossy(&reply.value) == target {
                    return Some(child);
                }
            }
        }
        if let Some(atom) = net_wm_name {
            if let Ok(cookie) = conn.get_property(false, child, atom, AtomEnum::ANY, 0, 128) {
                if let Ok(reply) = cookie.reply() {
                    if String::from_utf8_lossy(&reply.value) == target {
                        return Some(child);
                    }
                }
            }
        }
        if let Some(found) = find_window_by_title(conn, child, target) {
            return Some(found);
        }
    }
    None
}

pub fn configure_hud_window(
    title: &str,
    theme: ThemeKind,
    _shape: HudShape,
    fullscreen_overlay: bool,
) {
    let Ok((conn, screen_num)) = x11rb::connect(None) else {
        return;
    };
    let root = conn.setup().roots[screen_num].root;
    let Some(win) = find_window_by_title(&conn, root, title) else {
        return;
    };

    // EWMH spec: once mapped, update _NET_WM_STATE via ClientMessages (never overwrite via ChangeProperty,
    // which causes xfwm4 to desync its cached state and drop _NET_WM_STATE_ABOVE).
    if let (Some(net_wm_state), Some(above), Some(sticky), Some(skip_tb), Some(skip_pg)) = (
        intern(&conn, "_NET_WM_STATE"),
        intern(&conn, "_NET_WM_STATE_ABOVE"),
        intern(&conn, "_NET_WM_STATE_STICKY"),
        intern(&conn, "_NET_WM_STATE_SKIP_TASKBAR"),
        intern(&conn, "_NET_WM_STATE_SKIP_PAGER"),
    ) {
        let send_state = |action: u32, a1: u32, a2: u32| {
            let ev = ClientMessageEvent {
                response_type: CLIENT_MESSAGE_EVENT,
                format: 32,
                sequence: 0,
                window: win,
                type_: net_wm_state,
                data: ClientMessageData::from([action, a1, a2, 2, 0]),
            };
            let _ = conn.send_event(
                false,
                root,
                EventMask::SUBSTRUCTURE_NOTIFY | EventMask::SUBSTRUCTURE_REDIRECT,
                ev,
            );
        };
        send_state(if fullscreen_overlay { 1 } else { 0 }, above, 0);
        send_state(1, sticky, skip_tb);
        send_state(1, skip_pg, 0);
        LINUX_ALWAYS_ON_TOP.store(fullscreen_overlay, Ordering::Relaxed);
        if fullscreen_overlay {
            let _ = conn.configure_window(win, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE));
            let _ = Command::new("wmctrl")
                .args(["-i", "-r", &format!("0x{:x}", win), "-b", "add,above,sticky"])
                .status();
        } else {
            let _ = Command::new("wmctrl")
                .args(["-i", "-r", &format!("0x{:x}", win), "-b", "remove,above"])
                .status();
        }
    }

    // Use UTILITY window type so keyboard input into TextEdit fields works across all X11 WMs
    if let (Some(wm_type), Some(utility)) = (
        intern(&conn, "_NET_WM_WINDOW_TYPE"),
        intern(&conn, "_NET_WM_WINDOW_TYPE_UTILITY"),
    ) {
        let _ = conn.change_property32(PropMode::REPLACE, win, wm_type, AtomEnum::ATOM, &[utility]);
    }

    // Request compositor blur for Liquid Glass on KDE/compatible compositors
    if let Some(blur_atom) = intern(&conn, "_KDE_NET_WM_BLUR_BEHIND_REGION") {
        if matches!(theme, ThemeKind::LiquidGlass) {
            let _ = conn.change_property32(
                PropMode::REPLACE,
                win,
                blur_atom,
                AtomEnum::CARDINAL,
                &[0],
            );
        } else {
            let _ = conn.delete_property(win, blur_atom);
        }
    }

    let _ = conn.flush();
}

thread_local! {
    /// Persistent X11 connection per thread so window positioning & backdrop capture never incur
    /// per-frame socket-open hitches!
    static X11_CONN: std::cell::RefCell<Option<(x11rb::rust_connection::RustConnection, usize)>> =
        const { std::cell::RefCell::new(None) };
}

fn with_x11<R>(f: impl FnOnce(&x11rb::rust_connection::RustConnection, usize) -> Option<R>) -> Option<R> {
    X11_CONN.with(|cell| {
        let mut guard = cell.borrow_mut();
        if guard.is_none() {
            if let Ok((conn, screen_num)) = x11rb::rust_connection::RustConnection::connect(None) {
                *guard = Some((conn, screen_num));
            }
        }
        let (conn, screen_num) = guard.as_ref()?;
        let res = f(conn, *screen_num);
        if conn.flush().is_err() {
            *guard = None;
        }
        res
    })
}

pub fn query_battery_info() -> BatteryInfo {
    let Ok(entries) = fs::read_dir("/sys/class/power_supply") else {
        return BatteryInfo::default();
    };
    let mut best: Option<BatteryInfo> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let cap_path = path.join("capacity");
        let Ok(cap_str) = fs::read_to_string(&cap_path) else {
            continue;
        };
        let Ok(pct) = cap_str.trim().parse::<u8>() else {
            continue;
        };
        let status = fs::read_to_string(path.join("status"))
            .unwrap_or_default()
            .trim()
            .to_lowercase();
        let info = BatteryInfo {
            percent: Some(pct.min(100)),
            charging: status == "charging" || status == "full",
        };
        if name.starts_with("BAT") {
            return info;
        }
        if best.is_none() {
            best = Some(info);
        }
    }
    best.unwrap_or_default()
}

#[allow(dead_code)]
pub fn set_window_bounds_atomic(title: &str, x: i32, y: i32, _w: u32, _h: u32) {
    let _ = with_x11(|conn, screen_num| {
        let root = conn.setup().roots[screen_num].root;
        let win = find_window_by_title(conn, root, title)?;
        let mut aux = ConfigureWindowAux::new().x(x).y(y);
        if LINUX_ALWAYS_ON_TOP.load(Ordering::Relaxed) {
            aux = aux.stack_mode(StackMode::ABOVE);
        }
        let _ = conn.configure_window(win, &aux);
        let _ = conn.flush();
        Some(())
    });
}

pub fn get_window_outer_pos(title: &str) -> Option<(i32, i32)> {
    with_x11(|conn, screen_num| {
        let root = conn.setup().roots[screen_num].root;
        let win = find_window_by_title(conn, root, title)?;
        let reply = conn.translate_coordinates(win, root, 0, 0).ok()?.reply().ok()?;
        Some((reply.dst_x as i32, reply.dst_y as i32))
    })
}

/// Captures the REAL composited desktop + all visible windows BELOW `exclude_title` inside
/// `(x, y, w, h)` using X11 Composite (`name_window_pixmap`) layered over `_XROOTPMAP_ID`.
/// Stops immediately before `exclude_title`'s top-level window -> ZERO self-capture feedback loop!
pub fn capture_desktop_backdrop(
    exclude_title: &str,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
) -> Option<(u32, u32, Vec<u8>)> {
    with_x11(|conn, screen_num| {
    let screen = &conn.setup().roots[screen_num];
    let root = screen.root;
    let sw = screen.width_in_pixels as i32;
    let sh = screen.height_in_pixels as i32;
    if sw <= 0 || sh <= 0 {
        return None;
    }

    let rx = x.clamp(0, sw.saturating_sub(1));
    let ry = y.clamp(0, sh.saturating_sub(1));
    let rw = (w as i32).min(sw - rx).max(1) as u32;
    let rh = (h as i32).min(sh - ry).max(1) as u32;

    // 1. Base layer: desktop wallpaper from _XROOTPMAP_ID / ESETROOT_PMAP_ID (neutral dark fallback)
    let mut dst = vec![24u8; (rw * rh * 4) as usize];
    for px in dst.as_chunks_mut::<4>().0.iter_mut() {
        px[3] = 255;
    }

    for name in ["_XROOTPMAP_ID", "ESETROOT_PMAP_ID"] {
        if let Some(atom) = intern(conn, name) {
            if let Ok(cookie) = conn.get_property(false, root, atom, AtomEnum::PIXMAP, 0, 1) {
                if let Ok(reply) = cookie.reply() {
                    if let Some(pmap) = reply.value32().and_then(|mut it| it.next()) {
                        if pmap != 0 {
                            if let Ok(Ok(geom)) = conn.get_geometry(pmap).map(|c| c.reply()) {
                                let pw = geom.width as i32;
                                let ph = geom.height as i32;
                                let cw = (rw as i32).min(pw - rx).max(0) as u16;
                                let ch = (rh as i32).min(ph - ry).max(0) as u16;
                                if cw > 0 && ch > 0 {
                                    if let Ok(Ok(img)) = conn
                                        .get_image(
                                            x11rb::protocol::xproto::ImageFormat::Z_PIXMAP,
                                            pmap,
                                            rx as i16,
                                            ry as i16,
                                            cw,
                                            ch,
                                            !0,
                                        )
                                        .map(|c| c.reply())
                                    {
                                        blit_x11_image(
                                            &img.data,
                                            img.depth,
                                            cw as u32,
                                            ch as u32,
                                            &mut dst,
                                            rw,
                                            0,
                                            0,
                                        );
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 2. Composite every visible top-level window BELOW Skar using XComposite NameWindowPixmap
    let has_composite = conn
        .composite_query_version(0, 4)
        .ok()
        .and_then(|c| c.reply().ok())
        .map(|v| v.major_version > 0 || v.minor_version >= 2)
        .unwrap_or(false);
    if !has_composite {
        return Some((rw, rh, dst));
    }

    // Walk up from Skar's window to its direct child of `root` (handles xfwm4 reparenting).
    // Bail out if Skar isn't found yet so we NEVER self-capture!
    let self_toplevel = find_window_by_title(conn, root, exclude_title).map(|mut w| {
        for _ in 0..8 {
            let Ok(Ok(tree)) = conn.query_tree(w).map(|c| c.reply()) else {
                break;
            };
            if tree.parent == root || tree.parent == 0 {
                break;
            }
            w = tree.parent;
        }
        w
    })?;

    let Ok(Ok(root_tree)) = conn.query_tree(root).map(|c| c.reply()) else {
        return Some((rw, rh, dst));
    };

    let rx2 = rx + rw as i32;
    let ry2 = ry + rh as i32;

    for child in root_tree.children {
        if child == self_toplevel {
            // Stacking order is bottom-to-top; stop before Skar!
            break;
        }
        let Ok(Ok(attr)) = conn.get_window_attributes(child).map(|c| c.reply()) else {
            continue;
        };
        if attr.map_state != MapState::VIEWABLE || attr.class == WindowClass::INPUT_ONLY {
            continue;
        }
        let Ok(Ok(geom)) = conn.get_geometry(child).map(|c| c.reply()) else {
            continue;
        };
        let wx = geom.x as i32;
        let wy = geom.y as i32;
        let ww = geom.width as i32;
        let wh = geom.height as i32;
        if ww <= 0 || wh <= 0 {
            continue;
        }
        let ix1 = rx.max(wx);
        let iy1 = ry.max(wy);
        let ix2 = rx2.min(wx + ww);
        let iy2 = ry2.min(wy + wh);
        if ix2 <= ix1 || iy2 <= iy1 {
            continue;
        }
        let iw = (ix2 - ix1) as u16;
        let ih = (iy2 - iy1) as u16;
        let Ok(pmap) = conn.generate_id() else {
            continue;
        };
        if conn
            .composite_name_window_pixmap(child, pmap)
            .ok()
            .and_then(|c| c.check().ok())
            .is_some()
        {
            if let Ok(Ok(img)) = conn
                .get_image(
                    x11rb::protocol::xproto::ImageFormat::Z_PIXMAP,
                    pmap,
                    (ix1 - wx) as i16,
                    (iy1 - wy) as i16,
                    iw,
                    ih,
                    !0,
                )
                .map(|c| c.reply())
            {
                blit_x11_image(
                    &img.data,
                    img.depth,
                    iw as u32,
                    ih as u32,
                    &mut dst,
                    rw,
                    (ix1 - rx) as u32,
                    (iy1 - ry) as u32,
                );
            }
            let _ = conn.free_pixmap(pmap);
        }
    }

    let _ = conn.flush();
    Some((rw, rh, dst))
    })
}

#[allow(clippy::too_many_arguments)]
fn blit_x11_image(
    src: &[u8],
    depth: u8,
    sw: u32,
    sh: u32,
    dst: &mut [u8],
    dw: u32,
    dx: u32,
    dy: u32,
) {
    let needed = (sw as usize) * (sh as usize) * 4;
    if src.len() < needed {
        return;
    }
    for row in 0..sh {
        let src_row = (row * sw) as usize;
        let dst_row = ((dy + row) * dw + dx) as usize;
        for col in 0..sw as usize {
            let si = (src_row + col) * 4;
            let di = (dst_row + col) * 4;
            if di + 3 >= dst.len() || si + 3 >= src.len() {
                continue;
            }
            let b = src[si];
            let g = src[si + 1];
            let r = src[si + 2];
            if depth == 32 {
                // X11 32-bit ARGB is premultiplied alpha -> Porter-Duff source-over
                let a = src[si + 3] as u16;
                let inv = 255u16.saturating_sub(a);
                dst[di] = r.saturating_add(((dst[di] as u16 * inv) / 255) as u8);
                dst[di + 1] = g.saturating_add(((dst[di + 1] as u16 * inv) / 255) as u8);
                dst[di + 2] = b.saturating_add(((dst[di + 2] as u16 * inv) / 255) as u8);
                dst[di + 3] = 255;
            } else {
                dst[di] = r;
                dst[di + 1] = g;
                dst[di + 2] = b;
                dst[di + 3] = 255;
            }
        }
    }
}

pub fn start_platform_services(event_tx: Sender<PlatformEvent>) {
    // 1. Global Ctrl+Alt+M hotkey listener via X11 XGrabKey
    let hotkey_tx = event_tx.clone();
    thread::Builder::new()
        .name("linux-hotkey".into())
        .spawn(move || run_x11_hotkey_loop(hotkey_tx))
        .ok();

    // 2. Desktop notifications listener via dbus-monitor
    let notif_tx = event_tx.clone();
    thread::Builder::new()
        .name("linux-dbus-notif".into())
        .spawn(move || run_dbus_notification_monitor(notif_tx))
        .ok();

    // 3. System Tray (StatusNotifierItem via ksni)
    let tray_tx = event_tx;
    thread::Builder::new()
        .name("linux-tray".into())
        .spawn(move || start_tray(tray_tx))
        .ok();
}

fn run_x11_hotkey_loop(tx: Sender<PlatformEvent>) {
    let Ok((conn, screen_num)) = x11rb::connect(None) else {
        return;
    };
    let root = conn.setup().roots[screen_num].root;
    let setup = conn.setup();
    let min_kc = setup.min_keycode;
    let max_kc = setup.max_keycode;

    let Ok(mapping_cookie) = conn.get_keyboard_mapping(min_kc, max_kc - min_kc + 1) else {
        return;
    };
    let Ok(mapping) = mapping_cookie.reply() else {
        return;
    };

    // Find keycode for 'm' (keysym 0x006d)
    let per = mapping.keysyms_per_keycode as usize;
    let mut m_keycode = None;
    for kc in min_kc..=max_kc {
        let base = (kc - min_kc) as usize * per;
        if base < mapping.keysyms.len() {
            let slice = &mapping.keysyms[base..(base + per).min(mapping.keysyms.len())];
            if slice.contains(&0x006d) || slice.contains(&0x004d) {
                m_keycode = Some(kc);
                break;
            }
        }
    }

    let Some(keycode) = m_keycode else {
        return;
    };

    let base_mod = ModMask::CONTROL | ModMask::M1;
    let variants = [
        base_mod,
        base_mod | ModMask::LOCK,
        base_mod | ModMask::M2,
        base_mod | ModMask::LOCK | ModMask::M2,
    ];
    for mods in variants {
        let _ = conn.grab_key(
            false,
            root,
            mods,
            keycode,
            GrabMode::ASYNC,
            GrabMode::ASYNC,
        );
    }
    let _ = conn.flush();

    while let Ok(event) = conn.wait_for_event() {
        if let x11rb::protocol::Event::KeyPress(kp) = event {
            if kp.detail == keycode {
                let _ = tx.send(PlatformEvent::GlobalMicMuteTriggered);
            }
        }
    }
}

fn run_dbus_notification_monitor(tx: Sender<PlatformEvent>) {
    let Ok(mut child) = Command::new("dbus-monitor")
        .args([
            "--session",
            "type='method_call',interface='org.freedesktop.Notifications',member='Notify'",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return;
    };

    let Some(stdout) = child.stdout.take() else {
        return;
    };
    let reader = BufReader::new(stdout);
    let mut collecting = false;
    let mut strings: Vec<String> = Vec::new();
    let mut seq: u64 = 10_000;

    for line in reader.lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.starts_with("method call") && trimmed.contains("member=Notify") {
            if collecting && strings.len() >= 3 {
                emit_parsed_dbus_notif(&tx, &strings, &mut seq);
            }
            collecting = true;
            strings.clear();
        } else if collecting && trimmed.starts_with("string \"") && trimmed.ends_with('"') {
            let inner = &trimmed[8..trimmed.len() - 1];
            strings.push(inner.replace("\\\"", "\""));
            // Notify signature: (app_name, replaces_id, app_icon, summary, body, ...)
            // Strings collected in order: [0]=app_name, [1]=app_icon, [2]=summary, [3]=body
            if strings.len() >= 4 {
                emit_parsed_dbus_notif(&tx, &strings, &mut seq);
                collecting = false;
                strings.clear();
            }
        }
    }
}

fn emit_parsed_dbus_notif(tx: &Sender<PlatformEvent>, strings: &[String], seq: &mut u64) {
    let app = strings.first().cloned().unwrap_or_else(|| "System".into());
    let summary = strings.get(2).cloned().unwrap_or_default();
    let body = strings.get(3).cloned().unwrap_or_default();
    if summary.is_empty() && body.is_empty() {
        return;
    }
    *seq += 1;
    let _ = tx.send(PlatformEvent::NotificationReceived(NotificationEntry {
        id: *seq,
        app_name: if app.is_empty() { "Desktop".into() } else { app },
        title: summary,
        body,
        timestamp: Local::now(),
        is_urgent: false,
    }));
}

struct NotchTray {
    tx: Sender<PlatformEvent>,
}

impl ksni::Tray for NotchTray {
    fn id(&self) -> String {
        "skar".into()
    }

    fn title(&self) -> String {
        "Skar".into()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        // Generate a crisp 24x24 ARGB pill icon
        let size = 24usize;
        let mut data = vec![0u8; size * size * 4];
        for y in 0..size {
            for x in 0..size {
                let idx = (y * size + x) * 4;
                let in_pill = (7..=16).contains(&y) && (2..=21).contains(&x);
                if in_pill {
                    // ARGB32 network byte order
                    data[idx] = 255;
                    data[idx + 1] = 112;
                    data[idx + 2] = 214;
                    data[idx + 3] = 255;
                }
            }
        }
        vec![ksni::Icon {
            width: size as i32,
            height: size as i32,
            data,
        }]
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        let _ = self.tx.send(PlatformEvent::TrayToggleHud);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::*;
        vec![
            StandardItem {
                label: "Toggle HUD".into(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.tx.send(PlatformEvent::TrayToggleHud);
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Switch Notch / Floating Island".into(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.tx.send(PlatformEvent::TrayToggleShape);
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Cycle Theme".into(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.tx.send(PlatformEvent::TrayCycleTheme);
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Toggle Mic Mute (Ctrl+Alt+M)".into(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.tx.send(PlatformEvent::TrayToggleMicMute);
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Settings...".into(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.tx.send(PlatformEvent::TrayOpenSettings);
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Quit Skar".into(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.tx.send(PlatformEvent::TrayQuit);
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

fn start_tray(tx: Sender<PlatformEvent>) {
    let service = ksni::TrayService::new(NotchTray { tx });
    let _ = service.run();
}

pub fn query_media_info() -> MediaInfo {
    // Prefer playerctl --all-players if available so we inspect EVERY active MPRIS2 player
    // (browsers playing YouTube/Twitch/Kick, Spotify, VLC, mpv, etc.) and always pick an
    // actively Playing meaningful session over a Paused background player!
    if let Ok(out) = Command::new("playerctl")
        .args([
            "--all-players",
            "metadata",
            "--format",
            "{{playerName}}\t{{status}}\t{{title}}\t{{artist}}\t{{album}}\t{{position}}\t{{mpris:length}}\t{{mpris:artUrl}}",
        ])
        .output()
    {
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let mut best: Option<MediaInfo> = None;
            for line in stdout.lines() {
                let parts: Vec<&str> = line.split('\t').collect();
                if parts.len() < 7 {
                    continue;
                }
                let status = match parts[1].trim() {
                    "Playing" => PlaybackStatus::Playing,
                    "Paused" => PlaybackStatus::Paused,
                    _ => PlaybackStatus::Stopped,
                };
                let pos_us = parts[5].trim().parse::<f64>().ok();
                let len_us: f64 = parts[6].trim().parse().unwrap_or(0.0);
                let art = parts
                    .get(7)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let cand = MediaInfo {
                    player_name: parts[0].trim().to_string(),
                    status,
                    title: parts[2].trim().to_string(),
                    artist: parts[3].trim().to_string(),
                    album: parts[4].trim().to_string(),
                    position_secs: pos_us.unwrap_or(0.0) / 1_000_000.0,
                    timeline_missing: pos_us.is_none(),
                    timeline_anchor: None,
                    duration_secs: len_us / 1_000_000.0,
                    art_url: art,
                };
                if !cand.is_meaningful_media() {
                    continue;
                }
                if cand.status == PlaybackStatus::Playing {
                    return cand;
                }
                if best.is_none() {
                    best = Some(cand);
                }
            }
            if let Some(info) = best {
                return info;
            }
        }
    }

    // Fallback: direct D-Bus MPRIS2 query across ALL registered players via gdbus
    query_mpris_via_gdbus().unwrap_or_default()
}

fn find_all_mpris_buses() -> Vec<String> {
    let Ok(out) = Command::new("dbus-send")
        .args([
            "--session",
            "--dest=org.freedesktop.DBus",
            "--type=method_call",
            "--print-reply",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus.ListNames",
        ])
        .output()
    else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let mut buses = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if let Some(start) = t.find("org.mpris.MediaPlayer2.") {
            let rest = &t[start..];
            let end = rest.find('"').unwrap_or(rest.len());
            buses.push(rest[..end].to_string());
        }
    }
    buses
}

fn query_mpris_via_gdbus() -> Option<MediaInfo> {
    let mut best: Option<MediaInfo> = None;
    for bus in find_all_mpris_buses() {
        if let Some(cand) = query_single_mpris_bus(&bus) {
            if !cand.is_meaningful_media() {
                continue;
            }
            if cand.status == PlaybackStatus::Playing {
                return Some(cand);
            }
            if best.is_none() {
                best = Some(cand);
            }
        }
    }
    best
}

fn query_single_mpris_bus(bus: &str) -> Option<MediaInfo> {
    let status_out = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            bus,
            "--object-path",
            "/org/mpris/MediaPlayer2",
            "--method",
            "org.freedesktop.DBus.Properties.Get",
            "org.mpris.MediaPlayer2.Player",
            "PlaybackStatus",
        ])
        .output()
        .ok()?;
    let status_txt = String::from_utf8_lossy(&status_out.stdout);
    let status = if status_txt.contains("Playing") {
        PlaybackStatus::Playing
    } else if status_txt.contains("Paused") {
        PlaybackStatus::Paused
    } else {
        PlaybackStatus::Stopped
    };

    let meta_out = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            bus,
            "--object-path",
            "/org/mpris/MediaPlayer2",
            "--method",
            "org.freedesktop.DBus.Properties.Get",
            "org.mpris.MediaPlayer2.Player",
            "Metadata",
        ])
        .output()
        .ok()?;
    let meta = String::from_utf8_lossy(&meta_out.stdout);
    let title = extract_gvariant_string(&meta, "xesam:title': <");
    let artist = extract_gvariant_string(&meta, "xesam:artist': <[");
    let album = extract_gvariant_string(&meta, "xesam:album': <");
    let art_url = {
        let u = extract_gvariant_string(&meta, "mpris:artUrl': <");
        if u.is_empty() { None } else { Some(u) }
    };
    let player_name = bus
        .trim_start_matches("org.mpris.MediaPlayer2.")
        .split('.')
        .next()
        .unwrap_or("Media")
        .to_string();

    // Parse mpris:length (e.g. `<int64 234000000>` — avoid picking up `64` from `int64`!)
    let duration_secs = meta
        .find("mpris:length': <")
        .and_then(|idx| {
            let sub = &meta[idx + "mpris:length': <".len()..];
            let end = sub.find('>')?;
            parse_gdbus_int64(&sub[..end]).map(|us| us as f64 / 1_000_000.0)
        })
        .unwrap_or(0.0);

    // Query live Position property (e.g. `(<int64 35226197>,)`)
    let position_secs = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            bus,
            "--object-path",
            "/org/mpris/MediaPlayer2",
            "--method",
            "org.freedesktop.DBus.Properties.Get",
            "org.mpris.MediaPlayer2.Player",
            "Position",
        ])
        .output()
        .ok()
        .and_then(|o| {
            let s = String::from_utf8_lossy(&o.stdout);
            parse_gdbus_int64(&s).map(|us| us as f64 / 1_000_000.0)
        });

    Some(MediaInfo {
        title,
        artist,
        album,
        player_name,
        status,
        position_secs: position_secs.unwrap_or(0.0),
        timeline_missing: position_secs.is_none(),
        timeline_anchor: None,
        duration_secs,
        art_url,
    })
}

pub fn fetch_media_art_bytes(art_url: Option<&str>) -> Option<Vec<u8>> {
    let url = art_url?.trim();
    if url.is_empty() {
        return None;
    }
    if let Some(rest) = url.strip_prefix("file://") {
        let decoded = urlencoding::decode(rest)
            .map(|c| c.into_owned())
            .unwrap_or_else(|_| rest.to_string());
        return fs::read(decoded).ok();
    }
    if let Some(comma) = url.find(";base64,") {
        if url.starts_with("data:image/") {
            return decode_base64(&url[comma + 8..]);
        }
    }
    if url.starts_with("http://") || url.starts_with("https://") {
        use std::io::Read;
        let agent = crate::services::https_agent(5);
        if let Ok(resp) = agent.get(url).call() {
            let mut buf = Vec::new();
            if resp
                .into_reader()
                .take(8 * 1024 * 1024)
                .read_to_end(&mut buf)
                .is_ok()
                && !buf.is_empty()
            {
                return Some(buf);
            }
        }
    }
    None
}

fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u8;
    for b in input.bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\n' | b'\r' | b' ' | b'\t' => continue,
            _ => return None,
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    if out.is_empty() { None } else { Some(out) }
}

/// Parses a GVariant string literal right after `key` in `gdbus` output.
/// Handles BOTH `'single-quoted'` and `"double-quoted"` (which `gdbus` emits whenever
/// a song title contains an apostrophe, e.g. `"There's Nothing Holdin' Me Back"`!).
fn extract_gvariant_string(meta: &str, key: &str) -> String {
    let Some(idx) = meta.find(key) else {
        return String::new();
    };
    let rest = meta[idx + key.len()..].trim_start();
    let mut chars = rest.chars();
    let quote = match chars.next() {
        Some(q @ ('\'' | '"')) => q,
        _ => return String::new(),
    };
    let mut out = String::new();
    let mut escaped = false;
    for ch in chars {
        if escaped {
            out.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == quote {
            return out;
        } else {
            out.push(ch);
        }
    }
    String::new()
}

fn parse_gdbus_int64(raw: &str) -> Option<i64> {
    // Handles `int64 234000000`, `(<int64 35226197>,)`, `uint64 12345`, or plain `12345`
    raw.split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .filter(|tok| !tok.is_empty() && *tok != "int64" && *tok != "uint64" && *tok != "int32")
        .find_map(|tok| tok.parse::<i64>().ok())
}

pub fn send_media_command(cmd: MediaCommand) {
    let pc_args: Vec<String> = match cmd {
        MediaCommand::PlayPause => vec!["play-pause".into()],
        MediaCommand::Next => vec!["next".into()],
        MediaCommand::Previous => vec!["previous".into()],
        MediaCommand::SeekRelative(delta) => {
            if delta >= 0.0 {
                vec!["position".into(), format!("{:.2}+", delta)]
            } else {
                vec!["position".into(), format!("{:.2}-", -delta)]
            }
        }
        MediaCommand::SeekTo(secs) => {
            vec!["position".into(), format!("{:.2}", secs.max(0.0))]
        }
    };
    if let Ok(status) = Command::new("playerctl").args(&pc_args).status() {
        if status.success() {
            return;
        }
    }

    let target_bus = {
        let buses = find_all_mpris_buses();
        buses
            .iter()
            .find(|b| {
                query_single_mpris_bus(b)
                    .map(|m| m.is_meaningful_media() && m.status == PlaybackStatus::Playing)
                    .unwrap_or(false)
            })
            .cloned()
            .or_else(|| buses.into_iter().next())
    };
    if let Some(bus) = target_bus {
        match cmd {
            MediaCommand::SeekRelative(delta) => {
                let offset_us = (delta * 1_000_000.0) as i64;
                let _ = Command::new("gdbus")
                    .args([
                        "call",
                        "--session",
                        "--dest",
                        &bus,
                        "--object-path",
                        "/org/mpris/MediaPlayer2",
                        "--method",
                        "org.mpris.MediaPlayer2.Player.Seek",
                        &format!("{}", offset_us),
                    ])
                    .status();
            }
            MediaCommand::SeekTo(secs) => {
                let target_us = (secs.max(0.0) * 1_000_000.0) as i64;
                let cur_pos_us = Command::new("gdbus")
                    .args([
                        "call",
                        "--session",
                        "--dest",
                        &bus,
                        "--object-path",
                        "/org/mpris/MediaPlayer2",
                        "--method",
                        "org.freedesktop.DBus.Properties.Get",
                        "org.mpris.MediaPlayer2.Player",
                        "Position",
                    ])
                    .output()
                    .ok()
                    .and_then(|o| parse_gdbus_int64(&String::from_utf8_lossy(&o.stdout)))
                    .unwrap_or(0);
                let delta_us = target_us - cur_pos_us;
                let _ = Command::new("gdbus")
                    .args([
                        "call",
                        "--session",
                        "--dest",
                        &bus,
                        "--object-path",
                        "/org/mpris/MediaPlayer2",
                        "--method",
                        "org.mpris.MediaPlayer2.Player.Seek",
                        &format!("{}", delta_us),
                    ])
                    .status();
            }
            _ => {
                let method = match cmd {
                    MediaCommand::PlayPause => "org.mpris.MediaPlayer2.Player.PlayPause",
                    MediaCommand::Next => "org.mpris.MediaPlayer2.Player.Next",
                    MediaCommand::Previous => "org.mpris.MediaPlayer2.Player.Previous",
                    MediaCommand::SeekRelative(_) | MediaCommand::SeekTo(_) => return,
                };
                let _ = Command::new("dbus-send")
                    .args([
                        "--session",
                        "--type=method_call",
                        &format!("--dest={}", bus),
                        "/org/mpris/MediaPlayer2",
                        method,
                    ])
                    .status();
            }
        }
    }
}

pub fn toggle_mic_mute() -> Option<bool> {
    if Command::new("wpctl")
        .args(["set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
    {
        return get_mic_muted();
    }
    if Command::new("pactl")
        .args(["set-source-mute", "@DEFAULT_SOURCE@", "toggle"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
    {
        return get_mic_muted();
    }
    None
}

pub fn get_mic_muted() -> Option<bool> {
    if let Ok(out) = Command::new("wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SOURCE@"])
        .output()
    {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout);
            return Some(s.contains("[MUTED]"));
        }
    }
    if let Ok(out) = Command::new("pactl")
        .args(["get-source-mute", "@DEFAULT_SOURCE@"])
        .output()
    {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout);
            return Some(s.to_lowercase().contains("yes"));
        }
    }
    None
}

pub fn adjust_volume(steps: i32) {
    if steps == 0 {
        return;
    }
    let pct = (steps.unsigned_abs() * 5).clamp(2, 20);
    let wp_arg = if steps > 0 {
        format!("{}%+", pct)
    } else {
        format!("{}%-", pct)
    };
    if Command::new("wpctl")
        .args(["set-volume", "-l", "1.0", "@DEFAULT_AUDIO_SINK@", &wp_arg])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
    {
        return;
    }
    let pa_arg = if steps > 0 {
        format!("+{}%", pct)
    } else {
        format!("-{}%", pct)
    };
    let _ = Command::new("pactl")
        .args(["set-sink-volume", "@DEFAULT_SINK@", &pa_arg])
        .status();
}

pub fn query_gpu_telemetry() -> GpuTelemetry {
    // Try NVIDIA first
    if let Ok(out) = Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,utilization.gpu,temperature.gpu,memory.used,memory.total",
            "--format=csv,noheader,nounits",
        ])
        .output()
    {
        if out.status.success() {
            let line = String::from_utf8_lossy(&out.stdout);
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

    // Fallback: AMD / Intel sysfs DRM counters
    for card in 0..4 {
        let base = format!("/sys/class/drm/card{}/device", card);
        let busy_path = format!("{}/gpu_busy_percent", base);
        if let Ok(raw) = fs::read_to_string(&busy_path) {
            let usage = raw.trim().parse::<f32>().ok();
            let mut temp = None;
            if let Ok(entries) = fs::read_dir(format!("{}/hwmon", base)) {
                for entry in entries.flatten() {
                    let tpath = entry.path().join("temp1_input");
                    if let Ok(traw) = fs::read_to_string(tpath) {
                        if let Ok(millic) = traw.trim().parse::<f32>() {
                            temp = Some(millic / 1000.0);
                            break;
                        }
                    }
                }
            }
            return GpuTelemetry {
                name: detect_linux_gpu_name().unwrap_or_else(|| format!("DRM GPU{}", card)),
                usage_pct: usage,
                temp_c: temp,
                vram_used_mb: None,
                vram_total_mb: None,
            };
        }
    }

    GpuTelemetry {
        name: detect_linux_gpu_name().unwrap_or_else(|| "Integrated GPU".into()),
        ..Default::default()
    }
}

fn detect_linux_gpu_name() -> Option<String> {
    static CACHED: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    CACHED
        .get_or_init(|| {
            let out = Command::new("lspci").output().ok()?;
            let text = String::from_utf8_lossy(&out.stdout);
            let mut gpus = Vec::new();
            for line in text.lines() {
                let lower = line.to_lowercase();
                if lower.contains("vga compatible") || lower.contains("3d controller") || lower.contains("display controller") {
                    if let Some((_, rest)) = line.split_once(": ") {
                        let clean = rest
                            .split(" (rev")
                            .next()
                            .unwrap_or(rest)
                            .replace("Corporation ", "")
                            .replace("Advanced Micro Devices, Inc. [AMD/ATI] ", "AMD ");
                        let short: String = clean.chars().take(26).collect();
                        gpus.push(short.trim().to_string());
                    }
                }
            }
            if gpus.is_empty() {
                None
            } else {
                // Prefer discrete AMD/NVIDIA if present, else first GPU
                gpus.iter()
                    .find(|g| g.contains("NVIDIA") || g.contains("AMD") || g.contains("Radeon"))
                    .or_else(|| gpus.first())
                    .cloned()
            }
        })
        .clone()
}

pub fn read_clipboard_files() -> Vec<PathBuf> {
    let out = Command::new("xclip")
        .args(["-o", "-selection", "clipboard", "-t", "text/uri-list"])
        .output()
        .or_else(|_| {
            Command::new("wl-paste")
                .args(["-t", "text/uri-list"])
                .output()
        });

    let Ok(out) = out else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }

    let text = String::from_utf8_lossy(&out.stdout);
    let mut paths = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if let Some(stripped) = t.strip_prefix("file://") {
            let decoded = urlencoding::decode(stripped)
                .map(|c| c.into_owned())
                .unwrap_or_else(|_| stripped.to_string());
            let pb = PathBuf::from(decoded);
            if pb.exists() {
                paths.push(pb);
            }
        }
    }
    paths
}

pub fn launch_app(command: &str, args: &[String]) -> Result<(), String> {
    Command::new(command)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Failed to launch {}: {}", command, e))
}

pub fn open_path_or_url(target: &str) {
    let _ = Command::new("xdg-open")
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

pub fn perform_system_action(action: SystemAction) -> Result<String, String> {
    match action {
        SystemAction::OpenStartMenu => {
            // Try xdotool Super_L, or fallback to common Linux app launchers
            if Command::new("xdotool").args(["key", "Super_L"]).status().is_ok() {
                return Ok("Opened App Menu".into());
            }
            for cmd in ["rofi", "ulauncher-toggle", "xfce4-popup-whiskermenu"] {
                if Command::new(cmd).spawn().is_ok() {
                    return Ok(format!("Launched {}", cmd));
                }
            }
            Err("Install xdotool or configure a launcher".into())
        }
        SystemAction::ShowDesktop => {
            let _ = Command::new("wmctrl").args(["-k", "on"]).spawn();
            Ok("Show Desktop triggered".into())
        }
        SystemAction::OpenTaskManager => {
            for cmd in ["gnome-system-monitor", "xfce4-taskmanager", "ksysguard", "htop"] {
                if Command::new(cmd).spawn().is_ok() {
                    return Ok(format!("Opened {}", cmd));
                }
            }
            Err("No system monitor found".into())
        }
        SystemAction::LockScreen => {
            let _ = Command::new("loginctl")
                .arg("lock-session")
                .spawn()
                .or_else(|_| Command::new("xdg-screensaver").arg("lock").spawn());
            Ok("Locking screen...".into())
        }
        SystemAction::OpenSystemSettings => {
            for cmd in ["gnome-control-center", "cinnamon-settings", "systemsettings5", "xfce4-settings-manager"] {
                if Command::new(cmd).spawn().is_ok() {
                    return Ok(format!("Opened {}", cmd));
                }
            }
            Err("No settings app found".into())
        }
    }
}

fn desktop_entry_content() -> String {
    let exe = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "skar".into());
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Skar\n\
         Comment=Lightweight Dynamic Island-style HUD\n\
         Exec=\"{}\"\n\
         Icon=skar\n\
         Terminal=false\n\
         Categories=Utility;DesktopUtility;\n\
         StartupNotify=false\n",
        exe
    )
}

pub fn set_autostart(enabled: bool) -> Result<String, String> {
    let dir = dirs::config_dir()
        .ok_or("Could not find config dir")?
        .join("autostart");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("skar.desktop");
    if enabled {
        fs::write(&path, desktop_entry_content()).map_err(|e| e.to_string())?;
        Ok("Launch on login enabled".into())
    } else {
        if path.exists() {
            fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
        Ok("Launch on login disabled".into())
    }
}

pub fn install_app_menu_shortcut() -> Result<String, String> {
    let data = dirs::data_local_dir().ok_or("Could not find local data dir")?;
    let apps_dir = data.join("applications");
    let icons_dir = data.join("icons/hicolor/scalable/apps");
    fs::create_dir_all(&apps_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&icons_dir).map_err(|e| e.to_string())?;

    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <rect x="4" y="18" width="56" height="28" rx="14" fill="#0B0F1A" stroke="#70D6FF" stroke-width="3"/>
  <circle cx="22" cy="32" r="5" fill="#70D6FF"/>
  <rect x="32" y="29" width="18" height="6" rx="3" fill="#E2E8F0"/>
</svg>"##;
    let _ = fs::write(icons_dir.join("skar.svg"), svg);

    let desktop_path = apps_dir.join("skar.desktop");
    fs::write(&desktop_path, desktop_entry_content()).map_err(|e| e.to_string())?;
    Ok(format!("Installed App Menu entry at {}", desktop_path.display()))
}

pub(crate) fn function_key_down(key: u8) -> bool {
    with_x11(|conn, _| {
        let first = conn.setup().min_keycode;
        let count = conn.setup().max_keycode - first + 1;
        let keys = conn.query_keymap().ok()?.reply().ok()?.keys;
        if keys.iter().all(|&b| b == 0) {
            return Some(false);
        }
        let map = conn.get_keyboard_mapping(first, count).ok()?.reply().ok()?;
        let symbol = 0xffbd + u32::from(key); // XK_F1 through XK_F12
        Some(
            map.keysyms
                .chunks(map.keysyms_per_keycode as usize)
                .enumerate()
                .any(|(i, syms)| {
                    let code = i + first as usize;
                    syms.first() == Some(&symbol) && keys[code / 8] & (1 << (code % 8)) != 0
                }),
        )
    })
    .unwrap_or(false)
}

pub(crate) fn unpressed_cursor() -> Option<(i32, i32)> {
    use x11rb::protocol::xproto::KeyButMask;
    with_x11(|conn, screen| {
        let root = conn.setup().roots[screen].root;
        let p = conn.query_pointer(root).ok()?.reply().ok()?;
        let buttons = KeyButMask::BUTTON1 | KeyButMask::BUTTON2 | KeyButMask::BUTTON3;
        ((u16::from(p.mask) & u16::from(buttons)) == 0).then_some((p.root_x.into(), p.root_y.into()))
    })
}

pub(crate) fn maximized_browser(x: i32, y: i32) -> bool {
    with_x11(|conn, screen| {
        let root = conn.setup().roots[screen].root;
        let property = |win, name: &str| {
            conn.get_property(false, win, intern(conn, name)?, AtomEnum::ANY, 0, 128)
                .ok()?
                .reply()
                .ok()
        };
        let win = property(root, "_NET_ACTIVE_WINDOW")?.value32()?.next()?;
        let states: Vec<_> = property(win, "_NET_WM_STATE")?.value32()?.collect();
        if !states.contains(&intern(conn, "_NET_WM_STATE_MAXIMIZED_VERT")?)
            || !states.contains(&intern(conn, "_NET_WM_STATE_MAXIMIZED_HORZ")?)
        {
            return Some(false);
        }
        let pos = conn
            .translate_coordinates(root, win, x as i16, y as i16)
            .ok()?
            .reply()
            .ok()?;
        let size = conn.get_geometry(win).ok()?.reply().ok()?;
        if pos.dst_x < 0
            || pos.dst_y < 0
            || pos.dst_x as u16 >= size.width
            || pos.dst_y as u16 >= size.height
        {
            return Some(false);
        }
        let class = property(win, "WM_CLASS")?;
        Some(
            class
                .value
                .split(|&c| c == 0)
                .any(|s| super::browser::browser_name(&String::from_utf8_lossy(s))),
        )
    })
    .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gdbus_int64_without_capturing_64_prefix() {
        assert_eq!(parse_gdbus_int64("(<int64 35226197>,)"), Some(35_226_197));
        assert_eq!(parse_gdbus_int64("int64 234000000"), Some(234_000_000));
        assert_eq!(parse_gdbus_int64("uint64 123456"), Some(123_456));
    }

    #[test]
    fn parses_gdbus_strings_with_apostrophes_and_escapes() {
        let meta = "({'xesam:title': <\"There's Nothing Holdin' Me Back\">, 'xesam:artist': <['Shawn Mendes']>, 'xesam:album': <\"Illuminate \\\"Deluxe\\\"\">},)";
        assert_eq!(
            extract_gvariant_string(meta, "xesam:title': <"),
            "There's Nothing Holdin' Me Back"
        );
        assert_eq!(
            extract_gvariant_string(meta, "xesam:artist': <["),
            "Shawn Mendes"
        );
        assert_eq!(
            extract_gvariant_string(meta, "xesam:album': <"),
            "Illuminate \"Deluxe\""
        );
    }
}
