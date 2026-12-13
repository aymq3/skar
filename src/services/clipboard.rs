use crate::config::{cache_dir, data_dir};
use crate::platform;
use crate::state::{AppStateHandle, ClipboardItem, ClipboardKind};
use arboard::{Clipboard, ImageData};
use chrono::Local;
use image::{ImageBuffer, Rgba};
use std::borrow::Cow;
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

static SENSITIVE_TEXT_FINGERPRINT: Mutex<Option<String>> = Mutex::new(None);

fn history_file() -> PathBuf {
    data_dir().join("clipboard_history.json")
}

fn clips_img_dir() -> PathBuf {
    let dir = cache_dir().join("clips");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn load_clipboard_history() -> Vec<ClipboardItem> {
    if let Ok(raw) = fs::read_to_string(history_file()) {
        if let Ok(items) = serde_json::from_str::<Vec<ClipboardItem>>(&raw) {
            return items;
        }
    }
    Vec::new()
}

pub fn save_clipboard_history(items: &[ClipboardItem]) {
    if let Ok(json) = serde_json::to_string_pretty(items) {
        let _ = fs::write(history_file(), json);
    }
}

fn hash_bytes(data: &[u8]) -> String {
    let mut h = DefaultHasher::new();
    data.hash(&mut h);
    format!("{:016x}", h.finish())
}

pub fn copy_sensitive_text(clipboard: &mut Clipboard, text: &str) -> Result<(), String> {
    let mut fingerprint = SENSITIVE_TEXT_FINGERPRINT
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let write = clipboard.set();
    #[cfg(target_os = "windows")]
    let write = arboard::SetExtWindows::exclude_from_monitoring(write);
    #[cfg(target_os = "linux")]
    let write = arboard::SetExtLinux::exclude_from_history(write);
    write.text(text).map_err(|error| error.to_string())?;
    *fingerprint = Some(format!("txt:{}", hash_bytes(text.trim().as_bytes())));
    Ok(())
}

#[cfg(target_os = "windows")]
fn system_excluded_from_history() -> bool {
    use std::sync::OnceLock;
    use windows::core::w;
    use windows::Win32::System::DataExchange::{
        IsClipboardFormatAvailable, RegisterClipboardFormatW,
    };

    static EXCLUSION_FORMAT: OnceLock<u32> = OnceLock::new();
    let format = *EXCLUSION_FORMAT.get_or_init(|| unsafe {
        RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"))
    });
    format != 0 && unsafe { IsClipboardFormatAvailable(format).is_ok() }
}

pub fn copy_item_to_clipboard(item: &ClipboardItem) -> Result<(), String> {
    let mut cb = Clipboard::new().map_err(|e| e.to_string())?;
    match item.kind {
        ClipboardKind::Text | ClipboardKind::Link => {
            if let Some(txt) = &item.text {
                cb.set_text(txt.clone()).map_err(|e| e.to_string())?;
            }
        }
        ClipboardKind::Files => {
            let joined = item
                .files
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join("\n");
            cb.set_text(joined).map_err(|e| e.to_string())?;
        }
        ClipboardKind::Image => {
            if let Some(path) = &item.image_path {
                let img = image::open(path).map_err(|e| e.to_string())?.to_rgba8();
                let (w, h) = img.dimensions();
                cb.set_image(ImageData {
                    width: w as usize,
                    height: h as usize,
                    bytes: Cow::Owned(img.into_raw()),
                })
                .map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

pub fn spawn_clipboard_watcher(state: AppStateHandle) {
    // Load persisted history immediately
    let loaded = load_clipboard_history();
    if let Ok(mut st) = state.lock() {
        st.clipboard = loaded;
    }

    thread::Builder::new()
        .name("clipboard-watcher".into())
        .spawn(move || {
            let mut last_fp = String::new();
            let mut cb = Clipboard::new().ok();

            loop {
                thread::sleep(Duration::from_millis(750));
                if state.lock().is_ok_and(|st|st.config.commands.clipboard_paused) {
                    continue;
                }

                #[cfg(target_os = "windows")]
                if system_excluded_from_history() {
                    continue;
                }

                // 1. Check copied files first
                let files = platform::read_clipboard_files();
                if !files.is_empty() {
                    let joined = files
                        .iter()
                        .map(|p| p.display().to_string())
                        .collect::<Vec<_>>()
                        .join("|");
                    let fp = format!("files:{}", hash_bytes(joined.as_bytes()));
                    if fp != last_fp {
                        last_fp = fp.clone();
                        let preview = if files.len() == 1 {
                            files[0]
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| files[0].display().to_string())
                        } else {
                            format!("{} files copied", files.len())
                        };
                        push_clip(
                            &state,
                            ClipboardItem {
                                id: format!("c-{}", Local::now().timestamp_millis()),
                                kind: ClipboardKind::Files,
                                preview,
                                text: None,
                                files,
                                image_path: None,
                                image_dims: None,
                                pinned: false,
                                created_at: Local::now(),
                                fingerprint: fp,
                            },
                        );
                        continue;
                    }
                }

                if cb.is_none() {
                    cb = Clipboard::new().ok();
                }
                let Some(ref mut clip) = cb else {
                    continue;
                };

                // 2. Check text / links
                if let Ok(text) = clip.get_text() {
                    let trimmed = text.trim();
                    if !trimmed.is_empty() {
                        let fp = format!("txt:{}", hash_bytes(trimmed.as_bytes()));
                        if fp != last_fp {
                            last_fp = fp.clone();
                            if SENSITIVE_TEXT_FINGERPRINT
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner())
                                .as_ref()
                                == Some(&fp)
                            {
                                continue;
                            }
                            let is_link = (trimmed.starts_with("http://")
                                || trimmed.starts_with("https://"))
                                && !trimmed.contains(char::is_whitespace);
                            let preview: String = trimmed
                                .lines()
                                .next()
                                .unwrap_or(trimmed)
                                .chars()
                                .take(90)
                                .collect();
                            push_clip(
                                &state,
                                ClipboardItem {
                                    id: format!("c-{}", Local::now().timestamp_millis()),
                                    kind: if is_link {
                                        ClipboardKind::Link
                                    } else {
                                        ClipboardKind::Text
                                    },
                                    preview,
                                    text: Some(text),
                                    files: Vec::new(),
                                    image_path: None,
                                    image_dims: None,
                                    pinned: false,
                                    created_at: Local::now(),
                                    fingerprint: fp,
                                },
                            );
                        }
                        continue;
                    }
                }

                // 3. Check image
                if let Ok(img) = clip.get_image() {
                    if img.width > 0 && img.height > 0 {
                        let sample_len = img.bytes.len().min(4096);
                        let fp = format!(
                            "img:{}x{}:{}",
                            img.width,
                            img.height,
                            hash_bytes(&img.bytes[..sample_len])
                        );
                        if fp != last_fp {
                            last_fp = fp.clone();
                            let id = format!("img-{}", Local::now().timestamp_millis());
                            let path = clips_img_dir().join(format!("{}.png", id));
                            if let Some(buf) = ImageBuffer::<Rgba<u8>, _>::from_raw(
                                img.width as u32,
                                img.height as u32,
                                img.bytes.into_owned(),
                            ) {
                                if buf.save(&path).is_ok() {
                                    push_clip(
                                        &state,
                                        ClipboardItem {
                                            id,
                                            kind: ClipboardKind::Image,
                                            preview: format!("Image ({}x{})", img.width, img.height),
                                            text: None,
                                            files: Vec::new(),
                                            image_path: Some(path),
                                            image_dims: Some((img.width as u32, img.height as u32)),
                                            pinned: false,
                                            created_at: Local::now(),
                                            fingerprint: fp,
                                        },
                                    );
                                }
                            }
                        }
                    }
                }
            }
        })
        .ok();
}

fn push_clip(state: &AppStateHandle, item: ClipboardItem) {
    if let Ok(mut st) = state.lock() {
        // Deduplicate by fingerprint while preserving pinned state
        if let Some(pos) = st
            .clipboard
            .iter()
            .position(|c| c.fingerprint == item.fingerprint)
        {
            let mut existing = st.clipboard.remove(pos);
            existing.created_at = Local::now();
            st.clipboard.insert(0, existing);
        } else {
            st.clipboard.insert(0, item);
        }

        let limit=st.config.commands.clipboard_limit.clamp(1,200) as usize;
        let mut unpinned_count = 0usize;
        st.clipboard.retain(|c| {
            if c.pinned {
                true
            } else {
                unpinned_count += 1;
                unpinned_count <= limit
            }
        });
        save_clipboard_history(&st.clipboard);
    }
}
