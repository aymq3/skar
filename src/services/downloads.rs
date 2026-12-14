//! Active browser downloads monitor + optional browser-extension bridge.
//!
//! Shows ONLY currently ongoing (Active or Paused) downloads — never completed history.
//! Supports real Pause / Resume / Cancel via the lightweight companion browser extension
//! (`assets/browser-extension`), while automatically detecting `.crdownload`, `.part`,
//! `.opdownload`, and `.download` temp files on disk as a zero-setup fallback.

use crate::state::AppStateHandle;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::Write;
use std::net::TcpListener;
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

const POLL_INTERVAL: Duration = Duration::from_secs(1);
const BRIDGE_ADDR: &str = "127.0.0.1:47629";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DownloadStatus {
    Active,
    Paused,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadItem {
    pub browser_id: Option<u64>,
    pub filename: String,
    pub path: PathBuf,
    pub size_bytes: u64,
    pub total_bytes: Option<u64>,
    pub speed_bps: u64,
    pub status: DownloadStatus,
    pub browser: String,
    pub modified: SystemTime,
}

impl DownloadItem {
    pub fn is_active(&self) -> bool {
        self.status == DownloadStatus::Active
    }

    pub fn progress(&self) -> Option<f32> {
        self.total_bytes
            .filter(|&t| t > 0)
            .map(|t| (self.size_bytes as f32 / t as f32).clamp(0.0, 1.0))
    }
}

#[derive(Debug, Clone, Default)]
pub struct DownloadsState {
    pub items: Vec<DownloadItem>,
}

impl Deref for DownloadsState {
    type Target = Vec<DownloadItem>;
    fn deref(&self) -> &Self::Target {
        &self.items
    }
}

impl DerefMut for DownloadsState {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.items
    }
}

impl PartialEq<Vec<DownloadItem>> for DownloadsState {
    fn eq(&self, other: &Vec<DownloadItem>) -> bool {
        &self.items == other
    }
}

impl<'a> IntoIterator for &'a DownloadsState {
    type Item = &'a DownloadItem;
    type IntoIter = std::slice::Iter<'a, DownloadItem>;
    fn into_iter(self) -> Self::IntoIter {
        self.items.iter()
    }
}

#[derive(Debug, Clone, Deserialize)]
struct ExtDownloadPayload {
    id: u64,
    filename: String,
    browser: Option<String>,
    bytes_received: u64,
    total_bytes: Option<u64>,
    paused: bool,
    speed_bps: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
struct BridgeCommand {
    action: &'static str,
    id: u64,
}

struct BridgeState {
    ext_items: Vec<DownloadItem>,
    last_ext_push: Option<Instant>,
    pending_cmds: VecDeque<BridgeCommand>,
}

static BRIDGE: OnceLock<Mutex<BridgeState>> = OnceLock::new();

fn bridge() -> &'static Mutex<BridgeState> {
    BRIDGE.get_or_init(|| {
        Mutex::new(BridgeState {
            ext_items: Vec::new(),
            last_ext_push: None,
            pending_cmds: VecDeque::new(),
        })
    })
}

pub fn send_download_action(item: &DownloadItem, action: &'static str) -> Result<(), &'static str> {
    let Some(id) = item.browser_id else {
        return Err("Load assets/browser-extension to pause/resume in browser");
    };
    if let Ok(mut b) = bridge().lock() {
        b.pending_cmds.push_back(BridgeCommand { action, id });
    }
    Ok(())
}

/// Resolve the current user's Downloads folder, falling back to `~/Downloads`.
pub fn downloads_dir() -> PathBuf {
    let primary = dirs::download_dir();
    if let Some(dir) = &primary {
        if dir.is_dir() {
            return dir.clone();
        }
    }
    let fallback = dirs::home_dir().map(|home| home.join("Downloads"));
    if let Some(dir) = &fallback {
        if dir.is_dir() {
            return dir.clone();
        }
    }
    primary
        .or(fallback)
        .unwrap_or_else(|| PathBuf::from("Downloads"))
}

pub fn spawn_downloads_service(state: AppStateHandle) {
    spawn_extension_bridge();

    thread::Builder::new()
        .name("downloads-poller".into())
        .spawn(move || {
            // Track (last_bytes, last_growth_at) per disk path to compute live speed & paused state
            let mut tracker: HashMap<PathBuf, (u64, Instant)> = HashMap::new();
            loop {
                let dl_enabled = state
                    .lock()
                    .map(|s| s.config.enabled_tabs.downloads)
                    .unwrap_or(true);
                if !dl_enabled {
                    thread::sleep(Duration::from_secs(4));
                    continue;
                }
                let ext_active = bridge()
                    .lock()
                    .ok()
                    .and_then(|b| {
                        let fresh = b
                            .last_ext_push
                            .map(|t| t.elapsed() < Duration::from_secs(6))
                            .unwrap_or(false);
                        if fresh {
                            Some(b.ext_items.clone())
                        } else {
                            None
                        }
                    });

                let items = if let Some(ext) = ext_active {
                    ext
                } else {
                    let now = Instant::now();
                    let mut disk = scan_downloads_dir(&downloads_dir());
                    tracker.retain(|p, _| disk.iter().any(|d| &d.path == p));
                    for item in &mut disk {
                        let entry = tracker
                            .entry(item.path.clone())
                            .or_insert((item.size_bytes, now));
                        if item.size_bytes > entry.0 {
                            let dt = now.duration_since(entry.1).as_secs_f64().max(0.5);
                            item.speed_bps = ((item.size_bytes - entry.0) as f64 / dt) as u64;
                            *entry = (item.size_bytes, now);
                            item.status = DownloadStatus::Active;
                        } else if now.duration_since(entry.1) >= Duration::from_secs(3) {
                            item.speed_bps = 0;
                            item.status = DownloadStatus::Paused;
                        }
                    }
                    disk
                };

                if let Ok(mut st) = state.lock() {
                    if st.downloads != items {
                        st.downloads = items;
                    }
                }
                thread::sleep(POLL_INTERVAL);
            }
        })
        .ok();
}

fn spawn_extension_bridge() {
    thread::Builder::new()
        .name("downloads-bridge".into())
        .spawn(move || {
            let Ok(listener) = TcpListener::bind(BRIDGE_ADDR) else {
                super::queue_notice(
                    "Downloads Bridge unavailable",
                    "Port 47629 is in use by another app.",
                );
                return;
            };
            for mut stream in listener.incoming().flatten() {
                let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
                let Some((req, body)) = super::read_http_request(&mut stream, 256 * 1024) else {
                    continue;
                };
                let body = body.as_str();
                if req.starts_with("POST /downloads") {
                    let Ok(payloads) = serde_json::from_str::<Vec<ExtDownloadPayload>>(body) else {
                        // Keep queued pause/resume/cancel commands for the next valid report.
                        let _ = stream.write_all(
                            b"HTTP/1.1 400 Bad Request\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\n\r\n",
                        );
                        continue;
                    };
                    {
                        if let Ok(mut b) = bridge().lock() {
                            b.ext_items = payloads
                                .into_iter()
                                .map(|p| DownloadItem {
                                    browser_id: Some(p.id),
                                    filename: Path::new(&p.filename)
                                        .file_name()
                                        .map(|f| f.to_string_lossy().into_owned())
                                        .unwrap_or_else(|| p.filename.clone()),
                                    path: resolve_download_path(&p.filename, &downloads_dir()),
                                    size_bytes: p.bytes_received,
                                    total_bytes: p.total_bytes.filter(|&t| t > 0),
                                    speed_bps: p.speed_bps.unwrap_or(0),
                                    status: if p.paused {
                                        DownloadStatus::Paused
                                    } else {
                                        DownloadStatus::Active
                                    },
                                    browser: p.browser.unwrap_or_else(|| "Browser".into()),
                                    modified: SystemTime::now(),
                                })
                                .collect();
                            b.last_ext_push = Some(Instant::now());
                        }
                    }
                    let cmds: Vec<BridgeCommand> = bridge()
                        .lock()
                        .map(|mut b| b.pending_cmds.drain(..).collect())
                        .unwrap_or_default();
                    let json = serde_json::to_string(&cmds).unwrap_or_else(|_| "[]".into());
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: {}\r\n\r\n{}",
                        json.len(),
                        json
                    );
                    let _ = stream.write_all(resp.as_bytes());
                } else {
                    let _ = stream.write_all(
                        b"HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\n\r\n",
                    );
                }
            }
        })
        .ok();
}

/// Browsers report either an absolute path or a name relative to the Downloads folder.
fn resolve_download_path(reported: &str, dir: &Path) -> PathBuf {
    let reported = PathBuf::from(reported);
    if reported.is_absolute() {
        reported
    } else {
        dir.join(reported)
    }
}

/// Scans `dir` for ONLY currently in-progress browser downloads (no completed files).
pub fn scan_downloads_dir(dir: &Path) -> Vec<DownloadItem> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut active = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let Some(os_name) = path.file_name() else {
            continue;
        };
        let raw_name = os_name.to_string_lossy();
        if let Some(browser) = active_download_browser(&raw_name) {
            active.push(DownloadItem {
                browser_id: None,
                filename: strip_temp_extension(&raw_name),
                path,
                size_bytes: meta.len(),
                total_bytes: None,
                speed_bps: 0,
                status: DownloadStatus::Active,
                browser: browser.to_string(),
                modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            });
        }
    }

    active.sort_by(|a, b| {
        b.modified
            .cmp(&a.modified)
            .then_with(|| a.filename.cmp(&b.filename))
    });
    active
}

/// Returns the browser label when `filename` is a known in-progress temp file.
pub fn active_download_browser(filename: &str) -> Option<&'static str> {
    let lower = filename.to_ascii_lowercase();
    if lower.ends_with(".crdownload") {
        Some("Chrome")
    } else if lower.ends_with(".opdownload") {
        Some("Opera")
    } else if lower.ends_with(".part") {
        Some("Firefox")
    } else if lower.ends_with(".download") {
        Some("Safari")
    } else {
        None
    }
}

/// Remove a browser's temporary download suffix for display.
pub fn strip_temp_extension(filename: &str) -> String {
    let lower = filename.to_ascii_lowercase();
    for ext in [".crdownload", ".opdownload", ".download", ".part"] {
        if lower.ends_with(ext) && filename.len() > ext.len() {
            return filename[..filename.len() - ext.len()].to_string();
        }
    }
    filename.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_browser_paths_join_the_downloads_folder() {
        let dir = Path::new("/home/me/Downloads");
        assert_eq!(
            resolve_download_path("movie.mkv", dir),
            dir.join("movie.mkv")
        );
        #[cfg(unix)]
        assert_eq!(
            resolve_download_path("/tmp/a.zip", dir),
            PathBuf::from("/tmp/a.zip")
        );
    }

    #[test]
    fn detects_only_active_downloads_and_strips_temp_extensions() {
        let dir = std::env::temp_dir().join(format!("skar-dl-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("movie.mp4.crdownload"), b"abcd").unwrap();
        fs::write(dir.join("archive.zip.part"), b"xy").unwrap();
        fs::write(dir.join("finished.pdf"), b"done").unwrap();

        let items = scan_downloads_dir(&dir);
        assert_eq!(items.len(), 2);
        assert!(items.iter().all(|i| i.filename != "finished.pdf"));
        assert!(items.iter().any(|i| i.filename == "movie.mp4" && i.browser == "Chrome"));
        assert!(items.iter().any(|i| i.filename == "archive.zip" && i.browser == "Firefox"));

        let _ = fs::remove_dir_all(&dir);
    }
}
