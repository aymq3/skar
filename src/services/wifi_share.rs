use crate::config::cache_dir;
use crate::state::{AppStateHandle, ShelfFile};
use chrono::Local;
use qrcode::{Color, QrCode};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static SERVER_STOP: OnceLock<Mutex<Option<Arc<AtomicBool>>>> = OnceLock::new();

fn detect_lan_ip() -> String {
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                return addr.ip().to_string();
            }
        }
    }
    "127.0.0.1".into()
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
                    Err(_) => break,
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
        if content_length == 0 || content_length > 250 * 1024 * 1024 {
            let _ = write_response(
                &mut stream,
                "400 Bad Request",
                "text/plain",
                b"Empty or oversized upload (>250MB)",
            );
            return;
        }
        let mut body = vec![0u8; content_length];
        if reader.read_exact(&mut body).is_err() {
            return;
        }
        let safe_name: String = upload_name
            .replace("..", "_")
            .chars()
            .filter(|c| *c != '/' && *c != '\\' && *c != '\0')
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
        if fs::write(&dest, &body).is_ok() {
            let size = body.len() as u64;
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
    candidate
}

fn stream_file(stream: &mut TcpStream, file: &ShelfFile) {
    let Ok(mut f) = File::open(&file.path) else {
        let _ = write_response(stream, "404 Not Found", "text/plain", b"File unavailable");
        return;
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let safe_disp = file.name.replace('"', "_");
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nContent-Disposition: attachment; filename=\"{}\"\r\nConnection: close\r\n\r\n",
        len, safe_disp
    );
    if stream.write_all(header.as_bytes()).is_err() {
        return;
    }
    let mut buf = [0u8; 32768];
    while let Ok(n) = f.read(&mut buf) {
        if n == 0 {
            break;
        }
        if stream.write_all(&buf[..n]).is_err() {
            break;
        }
    }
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
