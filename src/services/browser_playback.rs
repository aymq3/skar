use crate::platform::{MediaInfo, PlaybackStatus};
use serde::Deserialize;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MAX_AGE: Duration = Duration::from_secs(4);
static SAMPLES: Mutex<Vec<(Sample, Instant)>> = Mutex::new(Vec::new());

#[derive(Deserialize)]
struct Sample {
    title: String,
    artist: String,
    position: f64,
    duration: Option<f64>,
    playing: bool,
    rate: f64,
}

impl Sample {
    fn matches(&self, info: &MediaInfo) -> bool {
        self.title.trim().eq_ignore_ascii_case(info.title.trim())
            && (self.artist.trim().is_empty()
                || info.artist.trim().is_empty()
                || self.artist.trim().eq_ignore_ascii_case(info.artist.trim()))
    }

    fn apply(&self, info: &mut MediaInfo, age: Duration) {
        // An older paused tab can have the same metadata as the live session.
        // A timing supplement must never stop the native playback clock.
        if !self.playing && info.status == PlaybackStatus::Playing {
            return;
        }
        let duration = self.duration.filter(|value| *value > 0.5);
        let elapsed = if self.playing {
            age.as_secs_f64() * self.rate
        } else {
            0.0
        };
        info.position_secs = (self.position + elapsed).min(duration.unwrap_or(f64::MAX));
        if let Some(duration) = duration {
            info.duration_secs = duration;
        }
        info.timeline_missing = false;
        info.timeline_anchor = None;
        info.status = if self.playing {
            PlaybackStatus::Playing
        } else {
            PlaybackStatus::Paused
        };
    }
}

pub fn apply_if_fresh(info: &mut MediaInfo) {
    let has_native_timing = info.duration_secs > 0.5
        && !info.timeline_missing
        && info
            .timeline_anchor
            .is_none_or(|anchor| anchor.position_secs > 0.5);
    if !info.has_track() || has_native_timing {
        return;
    }
    if let Ok(samples) = SAMPLES.lock() {
        if let Some((sample, received)) = samples
            .iter()
            .rev()
            .find(|(sample, received)| received.elapsed() < MAX_AGE && sample.matches(info))
        {
            sample.apply(info, received.elapsed());
        }
    }
}

pub fn start() {
    let _ = std::thread::Builder::new()
        .name("browser-playback".into())
        .spawn(|| {
            // 47630 belongs to the agents hook bridge; playback has its own port.
            let Ok(listener) = TcpListener::bind("127.0.0.1:47631") else {
                super::queue_notice(
                    "Playback Bridge unavailable",
                    "Port 47631 is in use by another app.",
                );
                return;
            };
            for mut stream in listener.incoming().flatten() {
                let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
                let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));
                let Some(sample) = read_sample(&stream) else {
                    continue;
                };
                if let Ok(mut samples) = SAMPLES.lock() {
                    samples.retain(|(old, received)| {
                        received.elapsed() < MAX_AGE
                            && (old.title != sample.title || old.artist != sample.artist)
                    });
                    if samples.len() >= 16 {
                        samples.remove(0);
                    }
                    samples.push((sample, Instant::now()));
                }
                let _ = stream.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n");
            }
        });
}

fn read_sample(stream: impl Read) -> Option<Sample> {
    let mut request = BufReader::new(stream).take(8_192);
    let mut line = String::new();
    request.read_line(&mut line).ok()?;
    if !line.starts_with("POST /playback HTTP/1.") {
        return None;
    }
    let mut size = None;
    let mut extension_header = false;
    loop {
        line.clear();
        if request.read_line(&mut line).ok()? == 0 {
            return None;
        }
        if line == "\r\n" {
            break;
        }
        let (key, value) = line.trim_end().split_once(':')?;
        let value = value.trim();
        if key.eq_ignore_ascii_case("content-length") {
            size = value.parse::<usize>().ok().filter(|size| *size <= 4096);
        } else if key.eq_ignore_ascii_case("x-skar-playback") {
            extension_header = value == "1";
        } else if key.eq_ignore_ascii_case("origin")
            && !(value.starts_with("moz-extension://") || value.starts_with("chrome-extension://"))
        {
            return None;
        }
    }
    // Ordinary pages cannot send the extension header without a CORS preflight.
    if !extension_header {
        return None;
    }
    let mut body = vec![0; size?];
    request.read_exact(&mut body).ok()?;
    let sample: Sample = serde_json::from_slice(&body).ok()?;
    if sample.title.trim().is_empty()
        || sample.position < 0.0
        || !(0.1..=16.0).contains(&sample.rate)
    {
        return None;
    }
    Some(sample)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(origin: &str, marker: &str) -> String {
        let body = r#"{"title":"Pleaser","artist":"Wallows","position":43.0,"duration":187.0,"playing":true,"rate":1.0}"#;
        format!(
            "POST /playback HTTP/1.1\r\nOrigin: {origin}\r\nX-Skar-Playback: {marker}\r\nContent-Length: {}\r\n\r\n{body}",
            body.len(),
        )
    }

    #[test]
    fn browser_position_and_duration_replace_missing_native_timing() {
        let request = request("moz-extension://test", "1");
        let sample = read_sample(request.as_bytes()).unwrap();
        let mut info = MediaInfo {
            title: "Pleaser".into(),
            artist: "Wallows".into(),
            timeline_missing: true,
            ..Default::default()
        };
        assert!(sample.matches(&info));
        sample.apply(&mut info, Duration::from_secs(2));
        assert_eq!(info.position_secs, 45.0);
        assert_eq!(info.duration_secs, 187.0);
        assert!(!info.timeline_missing);
        info.artist = "Another artist".into();
        assert!(!sample.matches(&info));
    }

    #[test]
    fn paused_browser_sample_cannot_freeze_a_playing_session() {
        let request = request("moz-extension://test", "1");
        let mut sample = read_sample(request.as_bytes()).unwrap();
        sample.playing = false;
        let mut info = MediaInfo {
            status: PlaybackStatus::Playing,
            position_secs: 55.0,
            timeline_missing: true,
            ..Default::default()
        };
        sample.apply(&mut info, Duration::ZERO);
        assert_eq!(info.status, PlaybackStatus::Playing);
        assert_eq!(info.position_secs, 55.0);
        assert!(info.timeline_missing);
    }

    #[test]
    fn accepts_timing_only_from_the_extension_request_shape() {
        assert!(read_sample(request("https://example.com", "1").as_bytes()).is_none());
        assert!(read_sample(request("moz-extension://test", "0").as_bytes()).is_none());
    }
}
