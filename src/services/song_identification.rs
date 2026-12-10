use crate::config::data_dir;
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::io::{Cursor, Read};
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(target_os = "windows")]
#[path = "song_loopback.rs"]
mod loopback;

pub const LISTEN_SECONDS: u64 = 10;
const HISTORY_LIMIT: usize = 20;
const API_URL: &str = "https://api.audd.io/";

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct IdentifiedSong {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub identified_at: DateTime<Local>,
    spotify_url: Option<String>,
    apple_url: Option<String>,
    pub cover_url: Option<String>,
}

impl IdentifiedSong {
    pub fn from_player(media: &crate::platform::MediaInfo) -> Option<Self> {
        (media.has_track() && !media.artist.trim().is_empty()).then(|| Self {
            title: media.title.clone(),
            artist: media.artist.clone(),
            album: media.album.clone(),
            identified_at: Local::now(),
            spotify_url: None,
            apple_url: None,
            cover_url: None,
        })
    }

    pub fn spotify_url(&self) -> String {
        self.spotify_url
            .as_deref()
            .filter(|url| url.starts_with("https://open.spotify.com/track/"))
            .map(str::to_owned)
            .unwrap_or_else(|| format!("https://open.spotify.com/search/{}", self.query()))
    }

    pub fn youtube_url(&self) -> String {
        format!(
            "https://www.youtube.com/results?search_query={}",
            self.query()
        )
    }

    pub fn apple_url(&self) -> String {
        self.apple_url
            .as_deref()
            .filter(|url| url.starts_with("https://music.apple.com/"))
            .map(str::to_owned)
            .unwrap_or_else(|| format!("https://music.apple.com/search?term={}", self.query()))
    }

    fn query(&self) -> String {
        urlencoding::encode(&format!("{} {}", self.artist, self.title)).into_owned()
    }
}

pub fn load_history() -> Vec<IdentifiedSong> {
    let mut songs: Vec<IdentifiedSong> = std::fs::read(data_dir().join("identified_songs.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    songs.truncate(HISTORY_LIMIT);
    songs
}

pub fn remember(history: &mut Vec<IdentifiedSong>, song: IdentifiedSong) -> Result<(), String> {
    history.retain(|entry| {
        !(entry.title.eq_ignore_ascii_case(&song.title)
            && entry.artist.eq_ignore_ascii_case(&song.artist))
    });
    history.insert(0, song);
    history.truncate(HISTORY_LIMIT);
    let directory = data_dir();
    let temporary = directory.join(format!("identified_songs.{}.tmp", std::process::id()));
    let bytes = serde_json::to_vec_pretty(history).map_err(|error| error.to_string())?;
    let saved = std::fs::write(&temporary, bytes)
        .and_then(|_| std::fs::rename(&temporary, directory.join("identified_songs.json")));
    if saved.is_err() {
        let _ = std::fs::remove_file(temporary);
    }
    saved.map_err(|error| format!("Could not save song history ({error})"))
}

#[derive(Debug)]
pub enum RecognitionOutcome {
    Match(Box<IdentifiedSong>),
    NoMatch,
    Cancelled,
}

pub fn recognize(
    token: &str,
    cancelled: &AtomicBool,
    uploading: impl FnOnce(),
) -> Result<RecognitionOutcome, String> {
    let token = token.trim();
    if token.is_empty() || token.len() > 512 || token.contains(['\r', '\n']) {
        return Err("Enter a valid AudD API token.".into());
    }

    let capture = capture(cancelled);
    if cancelled.load(Ordering::Acquire) {
        return Ok(RecognitionOutcome::Cancelled);
    }
    let wav = capture?;
    uploading();
    if cancelled.load(Ordering::Acquire) {
        return Ok(RecognitionOutcome::Cancelled);
    }
    recognize_wav(token, &wav)
}

#[cfg(target_os = "windows")]
fn capture(cancelled: &AtomicBool) -> Result<Vec<u8>, String> {
    loopback::capture_wav(cancelled)
}

#[cfg(not(target_os = "windows"))]
fn capture(_: &AtomicBool) -> Result<Vec<u8>, String> {
    Err("Playback capture is available on Windows.".into())
}

fn recognize_wav(token: &str, wav: &[u8]) -> Result<RecognitionOutcome, String> {
    let (content_type, body) = multipart_body(token, wav);
    let response = super::https_agent(18)
        .post(API_URL)
        .set("Content-Type", &content_type)
        .send_bytes(&body);

    let response = match response {
        Ok(response) => response,
        Err(ureq::Error::Status(401 | 403, _)) => {
            return Err("AudD rejected the API token.".into());
        }
        Err(ureq::Error::Status(429, _)) => {
            return Err("AudD's request limit was reached. Try again later.".into());
        }
        Err(ureq::Error::Status(code, _)) => return Err(format!("AudD returned HTTP {code}.")),
        Err(ureq::Error::Transport(_)) => {
            return Err("Could not reach AudD. Check your internet connection.".into());
        }
    };
    let parsed: AuddResponse = serde_json::from_reader(response.into_reader().take(512 * 1024))
        .map_err(|_| "AudD returned an unreadable response.".to_owned())?;
    parse_match(parsed)
}

fn multipart_body(token: &str, wav: &[u8]) -> (String, Vec<u8>) {
    use std::hash::{BuildHasher, RandomState};

    let boundary = format!("skar-{:016x}", RandomState::new().hash_one(wav.len()));
    let header = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"api_token\"\r\n\r\n{token}\r\n\
         --{boundary}\r\nContent-Disposition: form-data; name=\"return\"\r\n\r\napple_music,spotify\r\n\
         --{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"sample.wav\"\r\n\
         Content-Type: audio/wav\r\n\r\n"
    );
    let trailer = format!("\r\n--{boundary}--\r\n");
    let mut body = Vec::with_capacity(header.len() + wav.len() + trailer.len());
    body.extend_from_slice(header.as_bytes());
    body.extend_from_slice(wav);
    body.extend_from_slice(trailer.as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

#[derive(Deserialize)]
struct AuddResponse {
    status: String,
    result: Option<AuddMatch>,
    error: Option<AuddError>,
}

#[derive(Deserialize)]
struct AuddError {
    error_code: u32,
}

#[derive(Deserialize)]
struct AuddMatch {
    title: String,
    artist: String,
    album: Option<String>,
    spotify: Option<Spotify>,
    apple_music: Option<AppleMusic>,
}

#[derive(Deserialize)]
struct Spotify {
    external_urls: Option<SpotifyLinks>,
    album: Option<SpotifyAlbum>,
}

#[derive(Deserialize)]
struct SpotifyLinks {
    spotify: Option<String>,
}

#[derive(Deserialize)]
struct SpotifyAlbum {
    #[serde(default)]
    images: Vec<SpotifyImage>,
}

#[derive(Deserialize)]
struct SpotifyImage {
    url: String,
    width: Option<u32>,
}

#[derive(Deserialize)]
struct AppleMusic {
    url: Option<String>,
    artwork: Option<AppleArtwork>,
}

#[derive(Deserialize)]
struct AppleArtwork {
    url: String,
}

fn parse_match(parsed: AuddResponse) -> Result<RecognitionOutcome, String> {
    if parsed.status != "success" {
        return Err(match parsed.error.map(|error| error.error_code) {
            Some(900 | 901) => "AudD rejected the API token.".into(),
            Some(300 | 500) => {
                "AudD could not read this recording. Try another part of the song.".into()
            }
            Some(code) => {
                format!("AudD returned error {code}. Check your AudD account and try again.")
            }
            None => "AudD could not identify the audio. Try again.".into(),
        });
    }
    let Some(song) = parsed.result else {
        return Ok(RecognitionOutcome::NoMatch);
    };
    let (title, artist) = (song.title.trim(), song.artist.trim());
    if title.is_empty() || artist.is_empty() {
        return Err("AudD returned incomplete song information.".into());
    }
    let spotify_url = song.spotify.as_ref().and_then(|spotify| {
        spotify
            .external_urls
            .as_ref()
            .and_then(|urls| urls.spotify.clone())
    });
    let apple_url = song
        .apple_music
        .as_ref()
        .and_then(|apple| apple.url.clone());
    let cover_url = song
        .spotify
        .and_then(|spotify| spotify.album)
        .and_then(|album| {
            album
                .images
                .into_iter()
                .filter(|cover| is_cover_url(&cover.url))
                .min_by_key(|cover| cover.width.unwrap_or(320).abs_diff(160))
                .map(|cover| cover.url)
        })
        .or_else(|| {
            song.apple_music
                .and_then(|apple| apple.artwork)
                .map(|art| art.url.replace("{w}", "160").replace("{h}", "160"))
                .filter(|url| is_cover_url(url))
        });
    Ok(RecognitionOutcome::Match(Box::new(IdentifiedSong {
        title: title.into(),
        artist: artist.into(),
        album: song.album.unwrap_or_default(),
        spotify_url,
        apple_url,
        cover_url,
        identified_at: Local::now(),
    })))
}

fn is_cover_url(url: &str) -> bool {
    let Some((host, _)) = url
        .strip_prefix("https://")
        .and_then(|rest| rest.split_once('/'))
    else {
        return false;
    };
    host == "i.scdn.co"
        || (host.ends_with(".mzstatic.com")
            && host
                .bytes()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, b'-' | b'.')))
}

pub fn cover_image(url: &str) -> Option<egui::ColorImage> {
    if !is_cover_url(url) {
        return None;
    }
    let response = super::https_agent(6).get(url).call().ok()?;
    const MAX_IMAGE_BYTES: u64 = 2 * 1024 * 1024;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(MAX_IMAGE_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return None;
    }
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(1024);
    limits.max_image_height = Some(1024);
    limits.max_alloc = Some(16 * 1024 * 1024);
    reader.limits(limits);
    let rgba = reader.decode().ok()?.thumbnail(160, 160).into_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audd_metadata_prefers_direct_links_and_builds_artwork() {
        let parsed = serde_json::from_str(
            r#"{
            "status":"success", "result":{
                "title":"Paper Sky", "artist":"The Commas", "album":"Altitude",
                "spotify":{"external_urls":{"spotify":"https://open.spotify.com/track/example"}},
                "apple_music":{"url":"https://music.apple.com/us/song/example/42",
                    "artwork":{"url":"https://is1-ssl.mzstatic.com/image/thumb/{w}x{h}bb.jpg"}}
            }
        }"#,
        )
        .unwrap();
        let RecognitionOutcome::Match(song) = parse_match(parsed).unwrap() else {
            panic!("expected a match")
        };
        assert_eq!(song.title, "Paper Sky");
        assert_eq!(song.artist, "The Commas");
        assert_eq!(song.spotify_url(), "https://open.spotify.com/track/example");
        assert_eq!(
            song.apple_url(),
            "https://music.apple.com/us/song/example/42"
        );
        assert_eq!(
            song.youtube_url(),
            "https://www.youtube.com/results?search_query=The%20Commas%20Paper%20Sky"
        );
        assert_eq!(
            song.cover_url.as_deref(),
            Some("https://is1-ssl.mzstatic.com/image/thumb/160x160bb.jpg")
        );
    }

    #[test]
    fn audd_distinguishes_no_match_from_a_rejected_token() {
        let no_match = serde_json::from_str(r#"{"status":"success","result":null}"#).unwrap();
        assert!(matches!(
            parse_match(no_match),
            Ok(RecognitionOutcome::NoMatch)
        ));
        let rejected =
            serde_json::from_str(r#"{"status":"error","error":{"error_code":900}}"#).unwrap();
        assert_eq!(
            parse_match(rejected).unwrap_err(),
            "AudD rejected the API token."
        );
    }
}
