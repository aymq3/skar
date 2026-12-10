use crate::config::cache_dir;
use crate::state::{AppStateHandle, LyricLine};
use serde::Deserialize;
use std::fs;
use std::path::PathBuf;
use std::thread;

#[derive(Debug, Deserialize)]
struct LrcLibResponse {
    #[serde(rename = "trackName")]
    track_name: String,
    #[serde(rename = "artistName")]
    artist_name: String,
    duration: Option<f64>,
    #[serde(rename = "syncedLyrics")]
    synced_lyrics: Option<String>,
    #[serde(rename = "plainLyrics")]
    plain_lyrics: Option<String>,
}

impl LrcLibResponse {
    fn matches_track(&self, artist: &str, title: &str) -> bool {
        self.artist_name.trim().eq_ignore_ascii_case(artist.trim())
            && self.track_name.trim().eq_ignore_ascii_case(title.trim())
    }
}

pub fn parse_lrc(raw: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    for line in raw.lines() {
        let mut rest = line.trim();
        let mut timestamps = Vec::new();
        while rest.starts_with('[') {
            if let Some(close) = rest.find(']') {
                let tag = &rest[1..close];
                if let Some(secs) = parse_lrc_timestamp(tag) {
                    timestamps.push(secs);
                }
                rest = rest[close + 1..].trim();
            } else {
                break;
            }
        }
        if !timestamps.is_empty() && !rest.is_empty() {
            for t in timestamps {
                lines.push(LyricLine {
                    time_secs: t,
                    text: rest.to_string(),
                });
            }
        }
    }
    lines.sort_by(|a, b| a.time_secs.total_cmp(&b.time_secs));
    lines
}

fn parse_lrc_timestamp(tag: &str) -> Option<f64> {
    let (m_str, s_str) = tag.split_once(':')?;
    let mins: f64 = m_str.trim().parse().ok()?;
    let secs: f64 = s_str.trim().parse().ok()?;
    Some(mins * 60.0 + secs)
}

fn cache_path_for(key: &str) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hasher);
    let digest = hasher.finish();
    let safe: String = key
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(64)
        .collect();
    let dir = cache_dir().join("lyrics");
    let _ = fs::create_dir_all(&dir);
    dir.join(format!("{}_{:016x}.lrc", safe, digest))
}

pub fn fetch_lyrics_async(state: AppStateHandle, artist: String, title: String, track_key: String) {
    thread::Builder::new()
        .name("lyrics-fetch".into())
        .spawn(move || {
            let needs_duration = if let Ok(mut st) = state.lock() {
                if st.media.track_key() != track_key {
                    return;
                }
                st.lyrics.track_key = track_key.clone();
                st.lyrics.duration_secs = None;
                st.lyrics.loading = true;
                st.lyrics.synced_lines.clear();
                st.lyrics.plain_lyrics = None;
                st.lyrics.status_msg = "Searching synced lyrics...".into();
                st.media.duration_secs <= 0.5 && !artist.trim().is_empty()
            } else {
                return;
            };

            // Check local cache first
            let cpath = cache_path_for(&track_key);
            let duration_path = cpath.with_extension("duration");
            let mut duration = fs::read_to_string(&duration_path)
                .ok()
                .and_then(|value| value.parse::<f64>().ok())
                .filter(|value| value.is_finite() && *value > 0.5);
            let mut cached_lyrics = false;
            if let Ok(cached) = fs::read_to_string(&cpath) {
                let parsed = parse_lrc(&cached);
                if !parsed.is_empty() {
                    if let Ok(mut st) = state.lock() {
                        if st.lyrics.track_key == track_key && st.media.track_key() == track_key {
                            st.lyrics.duration_secs = duration;
                            st.lyrics.synced_lines = parsed;
                            st.lyrics.loading = false;
                            st.lyrics.status_msg = "Synced (cached)".into();
                            cached_lyrics = true;
                        }
                    }
                    if !needs_duration || duration.is_some() {
                        return;
                    }
                }
            }

            let agent = crate::services::https_agent(6);

            let url = format!(
                "https://lrclib.net/api/get?track_name={}&artist_name={}",
                urlencoding::encode(&title),
                urlencoding::encode(&artist)
            );

            let mut synced: Option<String> = None;
            let mut plain: Option<String> = None;

            if let Ok(resp) = agent.get(&url).call() {
                if let Ok(data) = resp.into_json::<LrcLibResponse>() {
                    if data.matches_track(&artist, &title) {
                        duration = data.duration.or(duration);
                    }
                    synced = data.synced_lyrics;
                    plain = data.plain_lyrics;
                }
            }

            // Fallback to /api/search if exact match wasn't found
            if (synced.is_none() && plain.is_none() && !cached_lyrics)
                || (needs_duration && duration.is_none())
            {
                let query = format!("{} {}", artist, title);
                let search_url = format!(
                    "https://lrclib.net/api/search?q={}",
                    urlencoding::encode(query.trim())
                );
                if let Ok(resp) = agent.get(&search_url).call() {
                    if let Ok(list) = resp.into_json::<Vec<LrcLibResponse>>() {
                        let exact = list.iter().find(|row| row.matches_track(&artist, &title));
                        if let Some(exact) = exact {
                            duration = exact.duration.or(duration);
                        }
                        if synced.is_none() && plain.is_none() {
                            if let Some(row) = exact.or_else(|| list.first()) {
                                synced = row.synced_lyrics.clone();
                                plain = row.plain_lyrics.clone();
                            }
                        }
                    }
                }
            }

            if let Ok(mut st) = state.lock() {
                if st.lyrics.track_key != track_key || st.media.track_key() != track_key {
                    return;
                }
                st.lyrics.duration_secs =
                    duration.filter(|value| value.is_finite() && *value > 0.5);
                if let Some(duration) = st.lyrics.duration_secs {
                    let _ = fs::write(&duration_path, duration.to_string());
                }
                st.lyrics.loading = false;
                if cached_lyrics {
                    return;
                }
                if let Some(raw_lrc) = synced {
                    let parsed = parse_lrc(&raw_lrc);
                    if !parsed.is_empty() {
                        let _ = fs::write(&cpath, &raw_lrc);
                        st.lyrics.synced_lines = parsed;
                        st.lyrics.status_msg = "Synced lyrics via LRCLIB".into();
                        return;
                    }
                }
                if let Some(p) = plain {
                    st.lyrics.plain_lyrics = Some(p);
                    st.lyrics.status_msg = "Plain lyrics (unsynced)".into();
                } else {
                    st.lyrics.status_msg = "No lyrics found for this track".into();
                }
            }
        })
        .ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_synced_lrc_and_sorts_multi_timestamps() {
        let sample =
            "[00:12.50]First line\n[01:02.00][00:05.00]Repeated chorus\n[ti:Metadata ignored]\n";
        let lines = parse_lrc(sample);
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].text, "Repeated chorus");
        assert!((lines[0].time_secs - 5.0).abs() < 0.01);
        assert_eq!(lines[1].text, "First line");
        assert!((lines[1].time_secs - 12.5).abs() < 0.01);
        assert_eq!(lines[2].text, "Repeated chorus");
        assert!((lines[2].time_secs - 62.0).abs() < 0.01);
    }
}
