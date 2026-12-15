use crate::platform;
use crate::state::AppStateHandle;
use std::thread;

/// Extracts a vibrant primary & secondary RGB color from RGBA pixels.
/// For monochrome / grayscale covers (e.g. B&W albums), returns a sleek neutral silver-white
/// instead of a fake neon blue.
pub fn extract_vibrant_colors(rgba: &[u8]) -> ([u8; 3], [u8; 3]) {
    let mut hue_weight = [0.0f64; 12];
    let mut hue_r = [0.0f64; 12];
    let mut hue_g = [0.0f64; 12];
    let mut hue_b = [0.0f64; 12];

    for chunk in rgba.as_chunks::<4>().0 {
        if chunk[3] < 128 {
            continue;
        }
        let r = chunk[0] as f64 / 255.0;
        let g = chunk[1] as f64 / 255.0;
        let b = chunk[2] as f64 / 255.0;

        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;
        if max < 0.14 || delta < 0.09 {
            continue;
        }
        let sat = delta / max;
        let luma = 0.299 * r + 0.587 * g + 0.114 * b;
        let luma_w = 1.0 - ((luma - 0.52).abs() * 1.4).min(0.85);
        let w = sat * sat * luma_w;
        if w <= 0.015 {
            continue;
        }

        let mut hue = if (max - r).abs() < 1e-6 {
            ((g - b) / delta) % 6.0
        } else if (max - g).abs() < 1e-6 {
            (b - r) / delta + 2.0
        } else {
            (r - g) / delta + 4.0
        };
        if hue < 0.0 {
            hue += 6.0;
        }
        let bucket = ((hue * 2.0) as usize).min(11);
        hue_weight[bucket] += w;
        hue_r[bucket] += r * w;
        hue_g[bucket] += g * w;
        hue_b[bucket] += b * w;
    }

    let mut ranked: Vec<(usize, f64)> = hue_weight
        .iter()
        .enumerate()
        .filter(|(_, &w)| w > 1.2)
        .map(|(i, &w)| (i, w))
        .collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));

    let bucket_rgb = |b: usize| -> [u8; 3] {
        let w = hue_weight[b].max(1e-6);
        let mut r = (hue_r[b] / w).clamp(0.0, 1.0);
        let mut g = (hue_g[b] / w).clamp(0.0, 1.0);
        let mut bl = (hue_b[b] / w).clamp(0.0, 1.0);
        let max_c = r.max(g).max(bl).max(0.001);
        if max_c < 0.72 {
            let boost = 0.78 / max_c;
            r = (r * boost).min(1.0);
            g = (g * boost).min(1.0);
            bl = (bl * boost).min(1.0);
        }
        [(r * 255.0) as u8, (g * 255.0) as u8, (bl * 255.0) as u8]
    };

    if let Some(&(best, _)) = ranked.first() {
        let primary = bucket_rgb(best);
        let secondary = ranked
            .iter()
            .skip(1)
            .find(|&&(b, _)| {
                let d = best.abs_diff(b);
                d.min(12 - d) >= 2
            })
            .map(|&(b, _)| bucket_rgb(b))
            .unwrap_or(primary);
        (primary, secondary)
    } else {
        // Sleek neutral silver-white for B&W / monochrome album covers
        ([218, 220, 226], [164, 166, 174])
    }
}

/// Prepares a 160x96 aspect-preserving center-cropped RGBA source for the HUD backdrop
/// so 0% blur stays sharp & unstretched and Gaussian blur recomputes in <3ms when dragging the slider.
fn make_backdrop_source(img: &image::DynamicImage) -> (u32, u32, Vec<u8>) {
    let cropped = img.resize_to_fill(160, 96, image::imageops::FilterType::Triangle).to_rgba8();
    let (w, h) = cropped.dimensions();
    (w, h, cropped.into_raw())
}

/// Applies real Gaussian blur scaled by `blur_pct` (0% = crisp artwork, 100% = dreamy full blur)
/// and gently darkens so foreground HUD text remains ultra-legible at any blur level.
pub fn blur_backdrop_rgba(w: u32, h: u32, src: &[u8], blur_pct: f32) -> (u32, u32, Vec<u8>) {
    let pct = blur_pct.clamp(0.0, 100.0);
    let mut img = image::RgbaImage::from_raw(w, h, src.to_vec())
        .unwrap_or_else(|| image::RgbaImage::new(w.max(1), h.max(1)));
    if pct >= 1.0 {
        let sigma = (pct / 100.0).powf(1.35) * 22.0;
        img = image::imageops::blur(&img, sigma);
    }
    for px in img.pixels_mut() {
        px[0] = (px[0] as f32 * 0.44) as u8;
        px[1] = (px[1] as f32 * 0.44) as u8;
        px[2] = (px[2] as f32 * 0.44) as u8;
        px[3] = 255;
    }
    let (bw, bh) = img.dimensions();
    (bw, bh, img.into_raw())
}

/// Brand-matched ambient color fallback when a media/streaming platform (e.g. Kick, Twitch,
/// YouTube Live, Spotify Web) doesn't expose a thumbnail image yet.
pub fn platform_fallback_colors(
    title: &str,
    artist: &str,
    album: &str,
    player_name: &str,
) -> Option<([u8; 3], [u8; 3])> {
    let hay = format!(
        "{} {} {} {}",
        title.to_lowercase(),
        artist.to_lowercase(),
        album.to_lowercase(),
        player_name.to_lowercase()
    );
    if hay.contains("twitch") {
        Some(([145, 70, 255], [100, 65, 165]))
    } else if hay.contains("kick.com") || hay.contains(" - kick") || hay.contains("| kick") || hay.contains("kick") && player_name.to_lowercase().contains("chrome") {
        Some(([83, 252, 24], [34, 197, 94]))
    } else if hay.contains("youtube") || hay.contains("youtu.be") {
        Some(([255, 45, 58], [185, 28, 42]))
    } else if hay.contains("spotify") {
        Some(([30, 215, 96], [22, 163, 74]))
    } else if hay.contains("soundcloud") {
        Some(([255, 85, 0], [234, 88, 12]))
    } else if hay.contains("netflix") {
        Some(([229, 9, 20], [153, 27, 27]))
    } else if hay.contains("apple music") {
        Some(([250, 45, 72], [219, 39, 119]))
    } else if hay.contains("crunchyroll") {
        Some(([244, 117, 33], [194, 65, 12]))
    } else if hay.contains("vlc") {
        Some(([255, 136, 0], [217, 119, 6]))
    } else {
        None
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn parse_desktop_icon_name(content: &str) -> Option<String> {
    let mut in_desktop_entry = false;
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_desktop_entry = line == "[Desktop Entry]";
            continue;
        }
        if in_desktop_entry {
            if let Some(val) = line.strip_prefix("Icon=") {
                let icon = val.trim();
                if !icon.is_empty() {
                    return Some(icon.to_string());
                }
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn resolve_desktop_app_icon_bytes(desktop_entry: &str) -> Option<Vec<u8>> {
    use std::path::{Path, PathBuf};

    let entry = desktop_entry.trim().trim_end_matches(".desktop");
    if entry.is_empty() {
        return None;
    }
    let filename = format!("{entry}.desktop");
    let mut app_dirs: Vec<PathBuf> = Vec::new();
    if let Some(home) = dirs::home_dir() {
        app_dirs.push(home.join(".local/share/applications"));
    }
    let xdg_dirs = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    for dir in xdg_dirs.split(':').filter(|s| !s.trim().is_empty()) {
        app_dirs.push(Path::new(dir).join("applications"));
    }

    let icon_name = app_dirs.into_iter().find_map(|dir| {
        let content = std::fs::read_to_string(dir.join(&filename)).ok()?;
        parse_desktop_icon_name(&content)
    })?;

    if icon_name.ends_with(".svg") || icon_name.ends_with(".svgz") {
        return None;
    }

    let mut candidates: Vec<PathBuf> = Vec::new();
    let icon_path = Path::new(&icon_name);
    if icon_path.is_absolute() {
        candidates.push(icon_path.to_path_buf());
    } else {
        let sizes = ["256x256", "128x128", "64x64", "48x48"];
        for size in sizes {
            candidates.push(PathBuf::from(format!(
                "/usr/share/icons/hicolor/{size}/apps/{icon_name}.png"
            )));
        }
        candidates.push(PathBuf::from(format!("/usr/share/pixmaps/{icon_name}.png")));
        for size in sizes {
            candidates.push(PathBuf::from(format!(
                "/var/lib/flatpak/exports/share/icons/hicolor/{size}/apps/{icon_name}.png"
            )));
        }
        if let Some(home) = dirs::home_dir() {
            for size in sizes {
                candidates.push(home.join(format!(
                    ".local/share/flatpak/exports/share/icons/hicolor/{size}/apps/{icon_name}.png"
                )));
            }
        }
    }

    for path in candidates {
        if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("svg") || e.eq_ignore_ascii_case("svgz"))
        {
            continue;
        }
        if let Ok(bytes) = std::fs::read(&path) {
            if !bytes.is_empty() {
                return Some(bytes);
            }
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
pub fn fetch_album_art_async(
    state: AppStateHandle,
    art_url: Option<String>,
    track_key: String,
    title: String,
    artist: String,
    album: String,
    player_name: String,
    desktop_entry: Option<String>,
) {
    let blur_pct = state
        .lock()
        .map(|s| s.config.media_blur_pct)
        .unwrap_or(80.0);
    thread::Builder::new()
        .name("album-art-fetch".into())
        .spawn(move || {
            let decode_bytes = |raw: Vec<u8>| {
                let img = image::load_from_memory(&raw).ok()?;
                let (w, h) = (img.width(), img.height());
                if w == 0 || h == 0 {
                    return None;
                }
                let backdrop_src = make_backdrop_source(&img);
                let blurred = blur_backdrop_rgba(
                    backdrop_src.0,
                    backdrop_src.1,
                    &backdrop_src.2,
                    blur_pct,
                );
                let side = w.min(h).max(1);
                let cropped = img.crop_imm((w - side) / 2, (h - side) / 2, side, side);
                let thumb = cropped.thumbnail_exact(128, 128).to_rgba8();
                let (tw, th) = thumb.dimensions();
                let rgba = thumb.into_raw();
                let (primary, secondary) = extract_vibrant_colors(&rgba);
                Some((tw, th, rgba, backdrop_src, blurred, primary, secondary))
            };

            let mut decoded =
                platform::fetch_media_art_bytes(art_url.as_deref()).and_then(decode_bytes);
            #[cfg(target_os = "linux")]
            if decoded.is_none() {
                if let Some(entry) = desktop_entry.as_deref() {
                    decoded = resolve_desktop_app_icon_bytes(entry).and_then(decode_bytes);
                }
            }
            #[cfg(windows)]
            if decoded.is_none() {
                decoded = desktop_entry
                    .as_deref()
                    .and_then(|entry| {
                        windows::ApplicationModel::AppInfo::GetFromAppUserModelId(&entry.into())
                            .ok()
                    })
                    .as_ref()
                    .and_then(platform::windows::app_logo)
                    .and_then(decode_bytes);
            }

            if let Ok(mut st) = state.lock() {
                if st.media.track_key() != track_key {
                    return;
                }
                if let Some((w, h, rgba, backdrop_src, blurred, primary, secondary)) = decoded {
                    st.album_art.track_key = track_key;
                    st.album_art.rgba = Some((w, h, rgba));
                    st.album_art.backdrop_src_rgba = Some(backdrop_src);
                    st.album_art.blurred_rgba = Some(blurred);
                    st.album_art.blur_pct_applied = blur_pct;
                    st.album_art.primary_rgb = Some(primary);
                    st.album_art.secondary_rgb = Some(secondary);
                    st.album_art.revision = st.album_art.revision.wrapping_add(1);
                } else {
                    // No thumbnail yet — use platform brand ambient colors if recognized
                    let fallback = platform_fallback_colors(&title, &artist, &album, &player_name);
                    st.album_art.track_key = track_key;
                    st.album_art.rgba = None;
                    st.album_art.backdrop_src_rgba = None;
                    st.album_art.blurred_rgba = None;
                    st.album_art.primary_rgb = fallback.map(|(p, _)| p);
                    st.album_art.secondary_rgb = fallback.map(|(_, s)| s);
                    st.album_art.revision = st.album_art.revision.wrapping_add(1);
                }
            }
        })
        .ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_vibrant_colors_ignoring_dark_background() {
        let mut rgba = Vec::new();
        for _ in 0..100 {
            rgba.extend_from_slice(&[5, 5, 8, 255]);
        }
        for _ in 0..40 {
            rgba.extend_from_slice(&[220, 40, 140, 255]);
        }
        for _ in 0..20 {
            rgba.extend_from_slice(&[30, 210, 235, 255]);
        }
        let (p, s) = extract_vibrant_colors(&rgba);
        assert!(p[0] > 180 && p[2] > 100);
        assert!(s[1] > 160 && s[2] > 180);
    }

    #[test]
    fn grayscale_cover_uses_neutral_silver_not_blue() {
        let mut rgba = Vec::new();
        for i in 0..120u8 {
            rgba.extend_from_slice(&[i * 2, i * 2, i * 2, 255]);
        }
        let (p, _) = extract_vibrant_colors(&rgba);
        assert!((p[0] as i32 - p[2] as i32).abs() < 15);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn parses_icon_from_desktop_entry_section_only() {
        let desktop = "\
[Desktop Action NewWindow]
Icon=other-icon

[Desktop Entry]
Name=Spotify
Icon=spotify-client
Type=Application
";
        assert_eq!(
            parse_desktop_icon_name(desktop).as_deref(),
            Some("spotify-client")
        );
    }
}
