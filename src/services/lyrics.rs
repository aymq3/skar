use crate::config::cache_dir;
use crate::state::{AppStateHandle, LyricLine, LyricsState};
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

fn strip_title_suffixes(title: &str) -> &str {
    let mut s = title.trim();
    loop {
        let next = if s.ends_with(')') {
            s.rfind('(').map(|i| s[..i].trim_end())
        } else if s.ends_with(']') {
            s.rfind('[').map(|i| s[..i].trim_end())
        } else {
            None
        };
        if let Some(prefix) = next.filter(|p| !p.is_empty()) {
            s = prefix;
            continue;
        }
        // Only strip " - …" when it names a version, so "Song - Part 1" and "Song - Part 2" stay distinct.
        if let Some((prefix, suffix)) = s.rsplit_once(" - ") {
            let prefix = prefix.trim_end();
            let suffix = suffix.to_ascii_lowercase();
            let version = ["remaster", "live", "version", "edit", "mix", "mono", "stereo", "acoustic", "demo"]
                .iter()
                .any(|word| suffix.contains(word));
            if version && !prefix.is_empty() {
                s = prefix;
                continue;
            }
        }
        break;
    }
    s
}

fn matches_search_candidate(row_artist: &str, row_title: &str, artist: &str, title: &str) -> bool {
    row_artist.trim().eq_ignore_ascii_case(artist.trim())
        && strip_title_suffixes(row_title).eq_ignore_ascii_case(strip_title_suffixes(title))
}

fn is_unreachable_err(err: &ureq::Error) -> bool {
    match err {
        ureq::Error::Transport(_) => true,
        ureq::Error::Status(code, _) => (500..=599).contains(code),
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
        if !timestamps.is_empty() {
            let (text, word_times, end_secs) = parse_word_tags(rest);
            // Word times only fit the line they were written for, not its repeats.
            let timed = timestamps.len() == 1;
            for t in timestamps {
                lines.push(LyricLine {
                    time_secs: t,
                    text: text.clone(),
                    word_times: if timed { word_times.clone() } else { Vec::new() },
                    end_secs: end_secs.filter(|_| timed),
                });
            }
        }
    }
    lines.sort_by(|a, b| a.time_secs.total_cmp(&b.time_secs));
    lines
}

/// Splits enhanced LRC text (`<00:12.00>When <00:12.50>the`) into plain text, the start of each
/// word, and the end of the last one. Text without word tags comes back unchanged.
fn parse_word_tags(raw: &str) -> (String, Vec<f64>, Option<f64>) {
    let mut text = String::new();
    let mut tags: Vec<(usize, f64)> = Vec::new();
    let mut rest = raw;
    while let Some(open) = rest.find('<') {
        let tag = rest[open + 1..]
            .find('>')
            .and_then(|len| Some((len, parse_lrc_timestamp(&rest[open + 1..open + 1 + len])?)));
        if let Some((len, secs)) = tag {
            text.push_str(&rest[..open]);
            tags.push((text.len(), secs));
            rest = &rest[open + len + 2..];
        } else {
            text.push_str(&rest[..=open]);
            rest = &rest[open + 1..];
        }
    }
    text.push_str(rest);
    if tags.is_empty() {
        return (text, Vec::new(), None);
    }

    let words: Vec<&str> = text.split_whitespace().collect();
    let mut times = Vec::with_capacity(words.len());
    for word in &words {
        // The last tag before a word starts it; later tags inside it are syllables.
        let start = word.as_ptr() as usize - text.as_ptr() as usize;
        match tags.iter().rev().find(|(at, _)| *at <= start) {
            Some((_, secs)) => times.push(*secs),
            None => break,
        }
    }
    if times.len() != words.len() || times.windows(2).any(|w| w[1] < w[0]) {
        times.clear();
    }
    let end = tags
        .last()
        .filter(|(at, secs)| {
            *at >= text.trim_end().len() && times.last().is_some_and(|last| secs >= last)
        })
        .map(|(_, secs)| *secs);
    (words.join(" "), times, end)
}

/// The few words of a lyric line that the collapsed notch shows at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct LyricGroup {
    /// Line and group number, so a repeated phrase still counts as a change.
    pub key: (usize, usize),
    pub text: String,
    /// How many characters have been sung so far, when the lyrics time each word.
    pub sung_chars: Option<f32>,
}

/// Picks the words to show at `pos_secs`, at most `per_group` at a time. Returns `None` before
/// the first line and during instrumental breaks.
pub fn group_at(lyrics: &LyricsState, pos_secs: f64, per_group: usize) -> Option<LyricGroup> {
    let index = lyrics.active_line_index(pos_secs)?;
    let line = &lyrics.synced_lines[index];
    let words: Vec<&str> = line.text.split_whitespace().collect();
    if words.is_empty() {
        return None;
    }
    // Lines switch slightly early, so the words in them must too.
    let pos = pos_secs + LyricsState::LEAD_SECS;
    let next = lyrics
        .synced_lines
        .get(index + 1)
        .map_or(f64::INFINITY, |l| l.time_secs);

    let timed = line.word_times.len() == words.len();
    let (starts, end) = if timed {
        let last = line.word_times[words.len() - 1];
        let end = line.end_secs.unwrap_or_else(|| (last + 0.6).min(next.max(last)));
        (line.word_times.clone(), end)
    } else {
        // Without word times, share the line's time out by word length. Lines often end well
        // before the next one starts, so don't stretch them over a long gap.
        let span = (next - line.time_secs).clamp(0.0, words.len() as f64 * 0.6 + 0.4);
        let length = |w: &str| w.chars().count() as f64 + 1.0;
        let total: f64 = words.iter().map(|w| length(w)).sum();
        let mut at = line.time_secs;
        let starts = words
            .iter()
            .map(|w| {
                let start = at;
                at += span * length(w) / total;
                start
            })
            .collect();
        (starts, at)
    };

    // Even groups: five words at up to four a time are 2 + 3, not 4 + 1.
    let groups = words.len().div_ceil(per_group.max(1));
    let bound = |g: usize| g * words.len() / groups;
    let current = starts.iter().rposition(|t| *t <= pos).unwrap_or(0);
    let group = (0..groups).rfind(|g| bound(*g) <= current).unwrap_or(0);
    let range = bound(group)..bound(group + 1);

    let sung_chars = timed.then(|| {
        let mut sung = 0.0;
        for i in range.clone() {
            let until = starts.get(i + 1).copied().unwrap_or(end);
            // The space after a word belongs to it, except at the end of the group.
            let chars = words[i].chars().count() + usize::from(i + 1 < range.end);
            let done = if pos >= until {
                1.0
            } else {
                ((pos - starts[i]) / (until - starts[i]).max(0.01)).clamp(0.0, 1.0)
            };
            sung += chars as f32 * done as f32;
        }
        sung
    });
    Some(LyricGroup {
        key: (index, group),
        text: words[range].join(" "),
        sung_chars,
    })
}

fn parse_lrc_timestamp(tag: &str) -> Option<f64> {
    let mut parts = tag.split(':');
    let first = parts.next()?.trim();
    let second = parts.next()?.trim();
    match (parts.next(), parts.next()) {
        (None, _) => {
            let mins: f64 = first.parse().ok()?;
            let secs: f64 = second.parse().ok()?;
            let total = mins * 60.0 + secs;
            (total.is_finite() && mins >= 0.0 && secs >= 0.0).then_some(total)
        }
        (Some(third), None) => {
            let hours: f64 = first.parse().ok()?;
            let mins: f64 = second.parse().ok()?;
            let secs: f64 = third.trim().parse().ok()?;
            let total = hours * 3600.0 + mins * 60.0 + secs;
            (total.is_finite() && hours >= 0.0 && mins >= 0.0 && secs >= 0.0).then_some(total)
        }
        (Some(_), Some(_)) => None,
    }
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
            let mut get_unreachable = false;

            match agent.get(&url).call() {
                Ok(resp) => {
                    if let Ok(data) = resp.into_json::<LrcLibResponse>() {
                        if data.matches_track(&artist, &title) {
                            duration = data.duration.or(duration);
                        }
                        synced = data.synced_lyrics;
                        plain = data.plain_lyrics;
                    }
                }
                Err(ref err) if is_unreachable_err(err) => {
                    crate::services::log::error(format!(
                        "lyrics: lookup request failed: {:?}",
                        err.kind()
                    ));
                    get_unreachable = true;
                }
                Err(_) => {}
            }

            // Fallback to /api/search if exact match wasn't found
            let mut search_unreachable = false;
            if (synced.is_none() && plain.is_none() && !cached_lyrics)
                || (needs_duration && duration.is_none())
            {
                let query = format!("{} {}", artist, title);
                let search_url = format!(
                    "https://lrclib.net/api/search?q={}",
                    urlencoding::encode(query.trim())
                );
                match agent.get(&search_url).call() {
                    Ok(resp) => {
                        if let Ok(list) = resp.into_json::<Vec<LrcLibResponse>>() {
                            let matched = list
                                .iter()
                                .find(|row| row.matches_track(&artist, &title))
                                .or_else(|| {
                                    list.iter().find(|row| {
                                        matches_search_candidate(
                                            &row.artist_name,
                                            &row.track_name,
                                            &artist,
                                            &title,
                                        )
                                    })
                                });
                            if let Some(row) = matched {
                                duration = row.duration.or(duration);
                                if synced.is_none() && plain.is_none() {
                                    synced = row.synced_lyrics.clone();
                                    plain = row.plain_lyrics.clone();
                                }
                            }
                        }
                    }
                    Err(ref err) if is_unreachable_err(err) => {
                        crate::services::log::error(format!(
                            "lyrics: search request failed: {:?}",
                            err.kind()
                        ));
                        search_unreachable = true;
                    }
                    Err(_) => {}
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
                } else if get_unreachable && search_unreachable {
                    st.lyrics.status_msg = "Couldn't reach LRCLIB — check your connection".into();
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

    fn lyrics(raw: &str) -> LyricsState {
        LyricsState {
            synced_lines: parse_lrc(raw),
            ..Default::default()
        }
    }

    #[test]
    fn reads_word_times_and_strips_their_tags() {
        let lines = parse_lrc(
            "[00:10.00] <00:10.00> Hel<00:10.20>lo <00:10.50> big <00:11.00> world <00:12.00>\n\
             [00:20.00]I <3 you\n",
        );
        assert_eq!(lines[0].text, "Hello big world");
        assert_eq!(lines[0].word_times, [10.0, 10.5, 11.0]);
        assert_eq!(lines[0].end_secs, Some(12.0));
        assert_eq!(lines[1].text, "I <3 you");
        assert!(lines[1].word_times.is_empty());
        // Broken word times fall back to plain line timing.
        let lines = parse_lrc("[00:10.00]Oh <00:12.00>my <00:11.00>word");
        assert_eq!(lines[0].text, "Oh my word");
        assert!(lines[0].word_times.is_empty());
    }

    #[test]
    fn splits_a_line_into_even_groups_in_order() {
        let st = lyrics("[00:10.00]one two three four five\n[00:13.00]\n[00:20.00]last line here");
        let text = |pos, per| group_at(&st, pos, per).map(|g| g.text);
        assert_eq!(text(5.0, 4), None);
        assert_eq!(text(10.0, 4).unwrap(), "one two");
        assert_eq!(text(12.7, 4).unwrap(), "three four five");
        assert_eq!(text(15.0, 4), None);
        // The last line has no next line to end it.
        assert_eq!(text(20.0, 2).unwrap(), "last");
        assert_eq!(text(500.0, 2).unwrap(), "line here");
        assert!(group_at(&st, 10.0, 3).unwrap().sung_chars.is_none());
    }

    #[test]
    fn word_times_fill_the_group_as_it_is_sung() {
        let st = lyrics("[00:10.00]<00:10.00>ab <00:11.00>cd <00:12.00>ef <00:13.00>gh<00:14.00>");
        let at = |pos: f64| group_at(&st, pos - LyricsState::LEAD_SECS, 2).unwrap();
        assert_eq!(at(10.5).text, "ab cd");
        assert!((at(10.5).sung_chars.unwrap() - 1.5).abs() < 0.01);
        assert!((at(11.5).sung_chars.unwrap() - 4.0).abs() < 0.01);
        assert_eq!(at(12.0).text, "ef gh");
        assert!((at(20.0).sung_chars.unwrap() - 5.0).abs() < 0.01);
    }

    #[test]
    fn parses_hh_mm_ss_timestamps_and_rejects_metadata() {
        assert!((parse_lrc_timestamp("01:02:03.50").unwrap() - 3723.5).abs() < 0.001);
        assert!((parse_lrc_timestamp("00:05:10").unwrap() - 310.0).abs() < 0.001);
        assert!(parse_lrc_timestamp("ti:Title").is_none());
        assert!(parse_lrc_timestamp("ar:Artist:Extra").is_none());
        assert!(parse_lrc_timestamp("01:02:03:04").is_none());
    }

    #[test]
    fn keeps_empty_timestamped_lines_for_instrumental_breaks() {
        let sample = "[00:10.00]Verse 1\n[00:20.00]\n[00:30.00]   \n[00:40.00]Verse 2\n";
        let lines = parse_lrc(sample);
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[1].text, "");
        assert!((lines[1].time_secs - 20.0).abs() < 0.01);
        assert_eq!(lines[2].text, "");
        assert!((lines[2].time_secs - 30.0).abs() < 0.01);
    }

    #[test]
    fn matches_search_candidate_strips_suffixes_and_checks_artist() {
        assert!(matches_search_candidate(
            "Daft Punk",
            "Instant Crush (Remastered 2011)",
            "daft punk",
            "Instant Crush"
        ));
        assert!(matches_search_candidate(
            "Queen",
            "Bohemian Rhapsody [Live]",
            "QUEEN",
            "Bohemian Rhapsody"
        ));
        assert!(matches_search_candidate(
            "The Beatles",
            "Hey Jude - Remastered",
            "the beatles",
            "Hey Jude"
        ));
        assert!(!matches_search_candidate(
            "Other Artist",
            "Hey Jude",
            "The Beatles",
            "Hey Jude"
        ));
        assert!(!matches_search_candidate(
            "Pink Floyd",
            "Another Brick in the Wall - Part 2",
            "Pink Floyd",
            "Another Brick in the Wall - Part 1"
        ));
        assert!(!matches_search_candidate(
            "The Beatles",
            "Let It Be",
            "The Beatles",
            "Hey Jude"
        ));
    }
}
