use crate::config::cache_dir;
use crate::state::{AppStateHandle, ShelfFile};
use chrono::Local;
use qrcode::{Color, QrCode};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static SERVER_STOP: OnceLock<Mutex<Option<Arc<AtomicBool>>>> = OnceLock::new();

/// Picks the address a phone on the same network can reach. Works without internet access.
fn detect_lan_ip() -> String {
    let routed = UdpSocket::bind("0.0.0.0:0").ok().and_then(|sock| {
        // `connect` on UDP sends nothing; it only asks the OS which interface routes there.
        sock.connect("8.8.8.8:80").ok()?;
        match sock.local_addr().ok()?.ip() {
            IpAddr::V4(ip) => Some(ip),
            IpAddr::V6(_) => None,
        }
    });
    pick_lan_ip(routed, &interface_ipv4s())
        .map_or_else(|| "127.0.0.1".into(), |ip| ip.to_string())
}

/// Prefers the routed private address, then a private address on a physical-looking interface.
fn pick_lan_ip(routed: Option<Ipv4Addr>, interfaces: &[(String, Ipv4Addr)]) -> Option<Ipv4Addr> {
    if let Some(ip) = routed.filter(|ip| {
        ip.is_private()
            && !interfaces
                .iter()
                .any(|(name, addr)| addr == ip && name == "tunnel")
    }) {
        return Some(ip);
    }
    let virtual_iface = |name: &str| {
        ["docker", "veth", "virbr", "br-", "vmnet", "vboxnet", "tun", "tap", "wg", "zt", "tailscale"]
            .iter()
            .any(|prefix| name.starts_with(prefix))
    };
    let usable = |ip: &Ipv4Addr| !ip.is_loopback() && !ip.is_link_local() && !ip.is_unspecified();
    interfaces
        .iter()
        .filter(|(name, ip)| usable(ip) && ip.is_private() && !virtual_iface(name))
        .map(|(_, ip)| *ip)
        .next()
        .or(routed.filter(usable))
        .or_else(|| interfaces.iter().map(|(_, ip)| *ip).find(usable))
}

#[cfg(target_os = "linux")]
fn interface_ipv4s() -> Vec<(String, Ipv4Addr)> {
    let mut found = Vec::new();
    let mut head: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: getifaddrs fills `head` with a list that we free with freeifaddrs below.
    if unsafe { libc::getifaddrs(&mut head) } != 0 {
        return found;
    }
    let mut cursor = head;
    while !cursor.is_null() {
        // SAFETY: `cursor` walks the list getifaddrs returned and is not used after it is freed.
        let entry = unsafe { &*cursor };
        cursor = entry.ifa_next;
        if entry.ifa_addr.is_null() || entry.ifa_flags & libc::IFF_UP as u32 == 0 {
            continue;
        }
        // SAFETY: ifa_addr is non-null; sa_family tells us it is a sockaddr_in.
        let addr = unsafe { &*entry.ifa_addr };
        if i32::from(addr.sa_family) != libc::AF_INET {
            continue;
        }
        let v4 = unsafe { &*(entry.ifa_addr as *const libc::sockaddr_in) };
        let ip = Ipv4Addr::from(u32::from_be(v4.sin_addr.s_addr));
        let name = unsafe { std::ffi::CStr::from_ptr(entry.ifa_name) }
            .to_string_lossy()
            .into_owned();
        found.push((name, ip));
    }
    // SAFETY: `head` came from a successful getifaddrs call.
    unsafe { libc::freeifaddrs(head) };
    found
}

#[cfg(not(target_os = "linux"))]
fn interface_ipv4s() -> Vec<(String, Ipv4Addr)> {
    use windows::Networking::Connectivity::NetworkInformation;
    let Ok(hosts) = NetworkInformation::GetHostNames() else {
        return vec![];
    };
    let mut result: Vec<_> = hosts
        .into_iter()
        .filter_map(|host| {
            let ip = host.RawName().ok()?.to_string().parse::<Ipv4Addr>().ok()?;
            let adapter = host.IPInformation().ok()?.NetworkAdapter().ok()?;
            // Some VPNs present themselves as Ethernet. Check the hardware flag too.
            use windows::Win32::NetworkManagement::IpHelper::*;
            let mut row = MIB_IF_ROW2::default();
            let guid = adapter.NetworkAdapterId().ok()?;
            let physical = unsafe {
                ConvertInterfaceGuidToLuid(&guid, &mut row.InterfaceLuid).is_err()
                    || GetIfEntry2(&mut row).is_err()
                    || row.InterfaceAndOperStatusFlags._bitfield & 1 != 0
            };
            let name = match adapter.IanaInterfaceType().ok()? {
                71 => "wifi",
                6 if physical => "ethernet",
                _ => "tunnel",
            };
            Some((name.to_owned(), ip))
        })
        .collect();
    result.sort_by_key(|(name, _)| name != "wifi");
    result
}

fn generate_token() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(123456);
    format!("{:x}", (nanos ^ 0x5A3C_91E7) & 0xFFFF_FFFF)
}

pub fn stop_wifi_server(state: &AppStateHandle) {
    let lock = SERVER_STOP.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = lock.lock() {
        if let Some(flag) = guard.take() {
            flag.store(true, Ordering::Relaxed);
        }
    }
    if let Ok(mut st) = state.lock() {
        st.wifi_share.running = false;
        st.wifi_share.status = "Wi-Fi Share stopped".into();
    }
}

pub fn start_wifi_server(state: AppStateHandle) {
    stop_wifi_server(&state);

    let listener = match TcpListener::bind("0.0.0.0:0") {
        Ok(l) => l,
        Err(e) => {
            if let Ok(mut st) = state.lock() {
                st.wifi_share.status = format!("Bind error: {}", e);
                st.wifi_share.error = Some(format!("Couldn't start sharing: {e}"));
            }
            return;
        }
    };
    let _ = listener.set_nonblocking(true);
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(8787);
    let lan_ip = detect_lan_ip();
    let token = generate_token();
    let url = format!("http://{}:{}/?t={}", lan_ip, port, token);

    let (qr_width, qr_modules) = match QrCode::new(url.as_bytes()) {
        Ok(code) => {
            let w = code.width();
            let mods = code.to_colors().into_iter().map(|c| c == Color::Dark).collect();
            (w, mods)
        }
        Err(_) => (0, Vec::new()),
    };

    if let Ok(mut st) = state.lock() {
        st.wifi_share.running = true;
        st.wifi_share.lan_ip = lan_ip;
        st.wifi_share.port = port;
        st.wifi_share.url = url;
        st.wifi_share.qr_width = qr_width;
        st.wifi_share.qr_modules = qr_modules;
        st.wifi_share.status = "Ready — scan QR on same Wi-Fi".into();
        st.wifi_share.error = (st.wifi_share.lan_ip == "127.0.0.1").then(|| {
            "No network connection found. Your phone can't reach this computer.".into()
        });
    }

    let stop_flag = Arc::new(AtomicBool::new(false));
    let lock = SERVER_STOP.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = lock.lock() {
        *guard = Some(stop_flag.clone());
    }

    thread::Builder::new()
        .name("wifi-qr-share".into())
        .spawn(move || {
            while !stop_flag.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let st_clone = state.clone();
                        let tok_clone = token.clone();
                        thread::spawn(move || handle_client(stream, st_clone, &tok_clone));
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(60));
                    }
                    Err(e) => {
                        if let Ok(mut st) = state.lock() {
                            st.wifi_share.running = false;
                            st.wifi_share.status = "Wi-Fi Share stopped".into();
                            st.wifi_share.error = Some(format!("Sharing stopped: {e}"));
                        }
                        break;
                    }
                }
            }
        })
        .ok();
}

fn handle_client(mut stream: TcpStream, state: AppStateHandle, expected_token: &str) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));

    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });

    let mut request_line = String::new();
    if reader.read_line(&mut request_line).is_err() || request_line.is_empty() {
        return;
    }

    let mut content_length: usize = 0;
    let mut expect_continue = false;
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h).is_err() || h == "\r\n" || h == "\n" || h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_length = v.trim().parse().unwrap_or(0);
            } else if k.eq_ignore_ascii_case("expect")
                && v.trim().eq_ignore_ascii_case("100-continue")
            {
                expect_continue = true;
            }
        }
    }
    if expect_continue {
        let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
    }

    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }
    let method = parts[0];
    let target = parts[1];
    let (path, query) = target.split_once('?').unwrap_or((target, ""));

    let mut token_ok = false;
    let mut upload_name = String::from("phone-upload.bin");
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == "t" && v == expected_token {
                token_ok = true;
            } else if k == "name" {
                upload_name = urlencoding::decode(v)
                    .map(|c| c.into_owned())
                    .unwrap_or_else(|_| v.to_string());
            }
        }
    }

    if !token_ok {
        let _ = write_response(&mut stream, "403 Forbidden", "text/plain", b"Invalid session token");
        return;
    }

    if method == "GET" && path == "/" {
        let html = render_mobile_page(&state, expected_token);
        let _ = write_response(&mut stream, "200 OK", "text/html; charset=utf-8", html.as_bytes());
    } else if method == "GET" && path.starts_with("/dl/") {
        let id = &path[4..];
        let found = state
            .lock()
            .ok()
            .and_then(|st| st.shelf_files.iter().find(|f| f.id == id).cloned());
        if let Some(file) = found {
            stream_file(&mut stream, &file);
        } else {
            let _ = write_response(&mut stream, "404 Not Found", "text/plain", b"File not found");
        }
    } else if method == "POST" && path == "/upload" {
        if content_length == 0 || content_length as u64 > MAX_UPLOAD_BYTES {
            let _ = write_response(
                &mut stream,
                "400 Bad Request",
                "text/plain",
                b"Empty or oversized upload (over 4 GB)",
            );
            return;
        }
        let safe_name: String = upload_name
            .replace("..", "_")
            .chars()
            .filter(|c| *c != '/' && *c != '\\' && !c.is_control())
            .collect();
        let safe_name = if safe_name.is_empty() {
            "phone-file.bin".into()
        } else {
            safe_name
        };

        let recv_dir = dirs::download_dir()
            .unwrap_or_else(cache_dir)
            .join("Skar-Received");
        let _ = fs::create_dir_all(&recv_dir);
        let dest = unique_path(&recv_dir, &safe_name);
        if let Some(size) = receive_upload(&mut reader, content_length as u64, &dest) {
            let file_id = format!("up-{}", Local::now().timestamp_millis());
            let display_name = dest
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or(safe_name);
            if let Ok(mut st) = state.lock() {
                st.shelf_files.insert(
                    0,
                    ShelfFile {
                        id: file_id,
                        path: dest.clone(),
                        name: display_name.clone(),
                        size_bytes: size,
                        from_phone: true,
                        added_at: Local::now(),
                    },
                );
                st.push_notification(
                    "Wi-Fi Shelf",
                    format!("Received from phone: {}", display_name),
                    format!("Saved to {}", dest.display()),
                    false,
                    false,
                );
            }
            let _ = write_response(&mut stream, "200 OK", "text/plain", b"Uploaded!");
        } else {
            let _ = write_response(&mut stream, "500 Internal Server Error", "text/plain", b"Write failed");
        }
    } else {
        let _ = write_response(&mut stream, "404 Not Found", "text/plain", b"Not found");
    }
}

const MAX_UPLOAD_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// Streams the request body to `dest` instead of holding the whole upload in memory.
/// Removes the partial file if the phone disconnects early.
fn receive_upload(body: &mut impl Read, expected: u64, dest: &Path) -> Option<u64> {
    let written = File::create(dest).ok().and_then(|file| {
        let mut out = std::io::BufWriter::new(file);
        let copied = std::io::copy(&mut body.take(expected), &mut out).ok()?;
        out.flush().ok()?;
        Some(copied)
    });
    if written == Some(expected) {
        return written;
    }
    let _ = fs::remove_file(dest);
    None
}

fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let candidate = dir.join(name);
    if !candidate.exists() {
        return candidate;
    }
    let stem = candidate
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    let ext = candidate
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for i in 1..1000 {
        let next = dir.join(format!("{}-{}{}", stem, i, ext));
        if !next.exists() {
            return next;
        }
    }
    // Never overwrite an existing file.
    dir.join(format!(
        "{}-{}{}",
        stem,
        chrono::Local::now().timestamp_millis(),
        ext
    ))
}

fn stream_file(stream: &mut TcpStream, file: &ShelfFile) {
    let Ok(mut f) = File::open(&file.path) else {
        let _ = write_response(stream, "404 Not Found", "text/plain", b"File unavailable");
        return;
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    // Quotes and control characters (CR/LF) must not reach the response headers.
    let safe_disp: String = file
        .name
        .chars()
        .map(|c| if c == '"' || c.is_control() { '_' } else { c })
        .collect();
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nContent-Disposition: attachment; filename=\"{}\"\r\nConnection: close\r\n\r\n",
        len, safe_disp
    );
    if stream.write_all(header.as_bytes()).is_err() {
        return;
    }
    // io::copy retries interrupted reads, so the body always matches Content-Length.
    let _ = std::io::copy(&mut f, stream);
}

fn write_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let header = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        status,
        content_type,
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(body)
}

fn render_mobile_page(state: &AppStateHandle, token: &str) -> String {
    let files = state
        .lock()
        .map(|st| st.shelf_files.clone())
        .unwrap_or_default();

    let mut list_html = String::new();
    if files.is_empty() {
        list_html.push_str("<p class='empty'>No files on the desktop shelf yet. Drop files onto Skar or upload from your phone below.</p>");
    } else {
        for f in &files {
            let escaped = html_escape(&f.name);
            let kb = (f.size_bytes as f64 / 1024.0).max(0.1);
            let size_label = if kb >= 1024.0 {
                format!("{:.1} MB", kb / 1024.0)
            } else {
                format!("{:.0} KB", kb)
            };
            list_html.push_str(&format!(
                "<a class='card' href='/dl/{}?t={}'><div><strong>{}</strong><div class='meta'>{}</div></div><span class='btn'>Download</span></a>",
                f.id, token, escaped, size_label
            ));
        }
    }

    format!(
        r#"<!doctype html><html><head><meta charset='utf-8'><meta name='viewport' content='width=device-width,initial-scale=1'>
<title>Skar Wi-Fi Shelf</title>
<style>
body{{font-family:-apple-system,BlinkMacSystemFont,Segoe UI,Roboto,sans-serif;background:#0a0d14;color:#f1f5f9;margin:0;padding:20px;}}
h1{{font-size:20px;margin:0 0 6px}} .sub{{color:#94a3b8;font-size:13px;margin-bottom:18px}}
.card{{display:flex;justify-content:space-between;align-items:center;background:#141a26;border:1px solid #263147;border-radius:14px;padding:14px;margin-bottom:10px;text-decoration:none;color:inherit}}
.meta{{font-size:12px;color:#94a3b8;margin-top:2px}}
.btn{{background:#38bdf8;color:#081018;padding:7px 12px;border-radius:10px;font-weight:600;font-size:13px}}
.upload{{margin-top:20px;background:#141a26;border:1px dashed #38bdf8;border-radius:14px;padding:16px;text-align:center}}
input[type=file]{{color:#cbd5e1;margin-bottom:10px;max-width:100%}}
button{{background:#38bdf8;color:#081018;border:0;padding:10px 18px;border-radius:10px;font-weight:700;font-size:14px}}
.empty{{color:#94a3b8;font-size:14px;padding:12px 0}}
#st{{margin-top:10px;font-size:13px;color:#4ade80}}
</style></head><body>
<h1>Skar Wi-Fi Shelf</h1>
<div class='sub'>Zero-app local Wi-Fi transfer</div>
{}
<div class='upload'>
  <div style='margin-bottom:10px;font-weight:600'>Send file from Phone to PC</div>
  <input id='f' type='file'><br>
  <button onclick='send()'>Upload to Shelf</button>
  <div id='st'></div>
</div>
<script>
async function send(){{
  const inp=document.getElementById('f');
  if(!inp.files.length) return;
  const file=inp.files[0];
  document.getElementById('st').textContent='Uploading '+file.name+'...';
  const r=await fetch('/upload?t={}&name='+encodeURIComponent(file.name),{{method:'POST',body:file}});
  document.getElementById('st').textContent=r.ok?'Sent to PC! Refreshing...':'Upload failed';
  if(r.ok) setTimeout(()=>location.reload(),700);
}}
</script></body></html>"#,
        list_html, token
    )
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uploads_stream_to_disk_and_drop_partial_files() {
        let dir = std::env::temp_dir().join(format!("skar-upload-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let full = dir.join("full.bin");
        assert_eq!(receive_upload(&mut &b"hello"[..], 5, &full), Some(5));
        assert_eq!(fs::read(&full).unwrap(), b"hello");
        let short = dir.join("short.bin");
        assert_eq!(receive_upload(&mut &b"hel"[..], 5, &short), None);
        assert!(!short.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn lan_ip_works_offline_and_skips_virtual_interfaces() {
        let ifaces = vec![
            ("lo".to_string(), Ipv4Addr::new(127, 0, 0, 1)),
            ("docker0".to_string(), Ipv4Addr::new(172, 17, 0, 1)),
            ("wlan0".to_string(), Ipv4Addr::new(192, 168, 1, 42)),
        ];
        // No internet route at all: use the Wi-Fi address, not docker or loopback.
        assert_eq!(pick_lan_ip(None, &ifaces), Some(Ipv4Addr::new(192, 168, 1, 42)));
        // A routed private address wins.
        let routed = Some(Ipv4Addr::new(10, 0, 0, 5));
        assert_eq!(pick_lan_ip(routed, &ifaces), routed);
        let vpn = vec![
            ("tunnel".into(), Ipv4Addr::new(10, 0, 0, 5)),
            ifaces[2].clone(),
        ];
        assert_eq!(pick_lan_ip(routed, &vpn), Some(ifaces[2].1));
        // A routed public address loses to a private LAN address.
        let public = Some(Ipv4Addr::new(203, 0, 113, 9));
        assert_eq!(pick_lan_ip(public, &ifaces), Some(Ipv4Addr::new(192, 168, 1, 42)));
        assert_eq!(pick_lan_ip(None, &ifaces[..1]), None);
    }
    use crate::config::AppConfig;
    use crate::state::SharedState;

    #[test]
    fn wifi_share_end_to_end_download_and_upload() {
        let state = Arc::new(Mutex::new(SharedState::new(AppConfig::default())));

        // Create a temporary file to put on the shelf
        let tmp_dir = std::env::temp_dir().join("skar-wifi-test");
        let _ = fs::create_dir_all(&tmp_dir);
        let src_file = tmp_dir.join("hello.txt");
        fs::write(&src_file, b"Skar Wi-Fi payload 12345").unwrap();

        {
            let mut st = state.lock().unwrap();
            st.shelf_files.push(ShelfFile {
                id: "test-1".into(),
                path: src_file.clone(),
                name: "hello.txt".into(),
                size_bytes: 27,
                from_phone: false,
                added_at: Local::now(),
            });
        }

        start_wifi_server(state.clone());
        let (port, url, qr_w, qr_len) = {
            let st = state.lock().unwrap();
            assert!(st.wifi_share.running);
            (
                st.wifi_share.port,
                st.wifi_share.url.clone(),
                st.wifi_share.qr_width,
                st.wifi_share.qr_modules.len(),
            )
        };
        assert!(qr_w > 0 && qr_len == qr_w * qr_w);
        let token = url.split("?t=").nth(1).unwrap().to_string();

        // 1. Invalid token -> 403 Forbidden
        let bad_resp = ureq::get(&format!("http://127.0.0.1:{}/?t=wrong", port)).call();
        assert!(bad_resp.is_err());

        // 2. Valid token -> 200 HTML containing shelf filename
        let page = ureq::get(&format!("http://127.0.0.1:{}/?t={}", port, token))
            .call()
            .unwrap()
            .into_string()
            .unwrap();
        assert!(page.contains("hello.txt"));

        // 3. Download shelf file -> exact bytes match
        let mut dl_bytes = Vec::new();
        ureq::get(&format!("http://127.0.0.1:{}/dl/test-1?t={}", port, token))
            .call()
            .unwrap()
            .into_reader()
            .read_to_end(&mut dl_bytes)
            .unwrap();
        assert_eq!(dl_bytes, b"Skar Wi-Fi payload 12345");

        // 4. Upload from phone -> added to shelf + notification + saved to disk
        let up_resp = ureq::post(&format!(
            "http://127.0.0.1:{}/upload?t={}&name=..%2Fphone-note.txt",
            port, token
        ))
        .send_bytes(b"from-phone-bytes")
        .unwrap();
        assert_eq!(up_resp.status(), 200);

        let uploaded_path = {
            let st = state.lock().unwrap();
            let top = &st.shelf_files[0];
            assert!(top.from_phone);
            assert!(!top.name.contains(".."));
            assert!(top.name.contains("phone-note.txt"));
            assert_eq!(st.notifications.len(), 1);
            top.path.clone()
        };
        assert_eq!(fs::read(&uploaded_path).unwrap(), b"from-phone-bytes");

        // Cleanup
        stop_wifi_server(&state);
        assert!(!state.lock().unwrap().wifi_share.running);
        let _ = fs::remove_file(&uploaded_path);
        let _ = fs::remove_file(&src_file);
        let _ = fs::remove_dir(&tmp_dir);
    }
}
