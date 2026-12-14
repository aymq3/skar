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

/// Deletes the cached PNG of clips that are being removed from history.
pub fn delete_clip_images<'a>(removed: impl IntoIterator<Item = &'a ClipboardItem>) {
    for path in removed.into_iter().filter_map(|c| c.image_path.as_ref()) {
        let _ = fs::remove_file(path);
    }
}

/// Removes PNGs in the clip cache that no history entry refers to (left by older versions).
fn prune_orphan_images(items: &[ClipboardItem]) {
    let Ok(entries) = fs::read_dir(clips_img_dir()) else {
        return;
    };
    let referenced: std::collections::HashSet<&PathBuf> =
        items.iter().filter_map(|c| c.image_path.as_ref()).collect();
    for path in entries.flatten().map(|e| e.path()) {
        if path.extension().is_some_and(|ext| ext == "png") && !referenced.contains(&path) {
            let _ = fs::remove_file(path);
        }
    }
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

pub fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
    let mut cb = Clipboard::new().map_err(|e| e.to_string())?;
    cb.set_text(text.to_owned()).map_err(|e| e.to_string())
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
    prune_orphan_images(&loaded);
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
                    }
                    // Files also expose a text form; skip it so the two don't alternate.
                    continue;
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
            // The duplicate's freshly saved PNG is not referenced by anything.
            if let Some(path) = item.image_path.filter(|p| Some(p) != existing.image_path.as_ref()) {
                let _ = std::fs::remove_file(path);
            }
            st.clipboard.insert(0, existing);
        } else {
            st.clipboard.insert(0, item);
        }

        let limit = st.config.commands.clipboard_limit.clamp(1, 200) as usize;
        let mut unpinned_count = 0usize;
        st.clipboard.retain(|c| {
            if c.pinned {
                return true;
            }
            unpinned_count += 1;
            let keep = unpinned_count <= limit;
            if !keep {
                if let Some(path) = &c.image_path {
                    let _ = std::fs::remove_file(path);
                }
            }
            keep
        });
        save_clipboard_history(&st.clipboard);
    }
}

/// Parses CSS-style colour strings (`#RGB`, `#RRGGBB`, `#RRGGBBAA`,
/// `rgb(r,g,b)`, `rgba(r,g,b,a)`, `hsl(h,s%,l%)`) into `[r, g, b, a]`.
pub fn parse_color(text: &str) -> Option<[u8; 4]> {
    let s = text.trim();
    if let Some(hex) = s.strip_prefix('#') {
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        return match hex.len() {
            3 => {
                let mut bytes = hex.bytes();
                let r = hex_nibble(bytes.next()?)?;
                let g = hex_nibble(bytes.next()?)?;
                let b = hex_nibble(bytes.next()?)?;
                Some([r * 17, g * 17, b * 17, 255])
            }
            6 => Some([
                u8::from_str_radix(&hex[0..2], 16).ok()?,
                u8::from_str_radix(&hex[2..4], 16).ok()?,
                u8::from_str_radix(&hex[4..6], 16).ok()?,
                255,
            ]),
            8 => Some([
                u8::from_str_radix(&hex[0..2], 16).ok()?,
                u8::from_str_radix(&hex[2..4], 16).ok()?,
                u8::from_str_radix(&hex[4..6], 16).ok()?,
                u8::from_str_radix(&hex[6..8], 16).ok()?,
            ]),
            _ => None,
        };
    }

    let (func, rest) = s.split_once('(')?;
    let inner = rest.strip_suffix(')')?;
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();

    if func.eq_ignore_ascii_case("rgb") {
        if parts.len() != 3 {
            return None;
        }
        let r: u8 = parts[0].parse().ok()?;
        let g: u8 = parts[1].parse().ok()?;
        let b: u8 = parts[2].parse().ok()?;
        return Some([r, g, b, 255]);
    }

    if func.eq_ignore_ascii_case("rgba") {
        if parts.len() != 4 {
            return None;
        }
        let r: u8 = parts[0].parse().ok()?;
        let g: u8 = parts[1].parse().ok()?;
        let b: u8 = parts[2].parse().ok()?;
        let a: f32 = parts[3].parse().ok()?;
        if !a.is_finite() || !(0.0..=1.0).contains(&a) {
            return None;
        }
        return Some([r, g, b, (a * 255.0).round() as u8]);
    }

    if func.eq_ignore_ascii_case("hsl") {
        if parts.len() != 3 {
            return None;
        }
        let h: f32 = parts[0].parse().ok()?;
        let sat: f32 = parts[1].strip_suffix('%')?.trim().parse().ok()?;
        let light: f32 = parts[2].strip_suffix('%')?.trim().parse().ok()?;
        if !h.is_finite()
            || !sat.is_finite()
            || !light.is_finite()
            || !(0.0..=360.0).contains(&h)
            || !(0.0..=100.0).contains(&sat)
            || !(0.0..=100.0).contains(&light)
        {
            return None;
        }
        let (r, g, b) = hsl_to_rgb(h, sat / 100.0, light / 100.0);
        return Some([r, g, b, 255]);
    }

    None
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn hsl_to_rgb(h_deg: f32, s: f32, l: f32) -> (u8, u8, u8) {
    if s == 0.0 {
        let v = (l * 255.0).round() as u8;
        return (v, v, v);
    }
    let h = (h_deg % 360.0) / 360.0;
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let r = (hue_to_rgb(p, q, h + 1.0 / 3.0) * 255.0).round() as u8;
    let g = (hue_to_rgb(p, q, h) * 255.0).round() as u8;
    let b = (hue_to_rgb(p, q, h - 1.0 / 3.0) * 255.0).round() as u8;
    (r, g, b)
}

fn hue_to_rgb(p: f32, q: f32, mut t: f32) -> f32 {
    if t < 0.0 {
        t += 1.0;
    }
    if t > 1.0 {
        t -= 1.0;
    }
    if t < 1.0 / 6.0 {
        return p + (q - p) * 6.0 * t;
    }
    if t < 1.0 / 2.0 {
        return q;
    }
    if t < 2.0 / 3.0 {
        return p + (q - p) * (2.0 / 3.0 - t) * 6.0;
    }
    p
}

#[cfg(test)]
mod tests {
    use super::parse_color;

    #[test]
    fn parses_hex_colors() {
        assert_eq!(parse_color("#f0a"), Some([255, 0, 170, 255]));
        assert_eq!(parse_color("  #F0A  "), Some([255, 0, 170, 255]));
        assert_eq!(parse_color("#1a2b3c"), Some([0x1a, 0x2b, 0x3c, 255]));
        assert_eq!(parse_color("#1A2B3C80"), Some([0x1a, 0x2b, 0x3c, 0x80]));
    }

    #[test]
    fn parses_rgb_and_rgba() {
        assert_eq!(parse_color("rgb(10, 20, 30)"), Some([10, 20, 30, 255]));
        assert_eq!(parse_color("  RGB( 0 , 128 , 255 ) "), Some([0, 128, 255, 255]));
        assert_eq!(parse_color("rgba(255, 0, 128, 0.5)"), Some([255, 0, 128, 128]));
        assert_eq!(parse_color("RGBA(10,20,30,1)"), Some([10, 20, 30, 255]));
        assert_eq!(parse_color("rgba(10,20,30,0)"), Some([10, 20, 30, 0]));
    }

    #[test]
    fn parses_hsl() {
        assert_eq!(parse_color("hsl(0, 100%, 50%)"), Some([255, 0, 0, 255]));
        assert_eq!(parse_color("  HSL( 120 , 100% , 50% ) "), Some([0, 255, 0, 255]));
        assert_eq!(parse_color("hsl(240, 100%, 50%)"), Some([0, 0, 255, 255]));
        assert_eq!(parse_color("hsl(360, 0%, 50%)"), Some([128, 128, 128, 255]));
    }

    #[test]
    fn rejects_invalid_colors() {
        assert_eq!(parse_color(""), None);
        assert_eq!(parse_color("#12"), None);
        assert_eq!(parse_color("#1234"), None);
        assert_eq!(parse_color("#gggggg"), None);
        assert_eq!(parse_color("rgb(300,0,0)"), None);
        assert_eq!(parse_color("rgb(-1,0,0)"), None);
        assert_eq!(parse_color("rgb(1,2)"), None);
        assert_eq!(parse_color("rgba(1,2,3,1.5)"), None);
        assert_eq!(parse_color("rgba(1,2,3,-0.1)"), None);
        assert_eq!(parse_color("hsl(400, 50%, 50%)"), None);
        assert_eq!(parse_color("hsl(180, 101%, 50%)"), None);
        assert_eq!(parse_color("hsl(180, 50, 50%)"), None);
        assert_eq!(parse_color("not a color"), None);
    }
}
