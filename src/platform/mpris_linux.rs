use crate::platform::{MediaCommand, MediaInfo, PlaybackStatus};
use std::collections::HashMap;
use std::sync::{Condvar, Mutex, Once, OnceLock};
use std::time::Duration;
use zbus::blocking::fdo::DBusProxy;
use zbus::blocking::proxy::Builder as ProxyBuilder;
use zbus::blocking::{Connection, MessageIterator, Proxy};
use zbus::message::Type as MessageType;
use zbus::proxy::CacheProperties;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::MatchRule;

const MPRIS_PREFIX: &str = "org.mpris.MediaPlayer2.";
const MPRIS_PATH: &str = "/org/mpris/MediaPlayer2";
const MPRIS_INTERFACE: &str = "org.mpris.MediaPlayer2";
const MPRIS_PLAYER_INTERFACE: &str = "org.mpris.MediaPlayer2.Player";

static SESSION_CONN: OnceLock<Option<Connection>> = OnceLock::new();
static LISTENER_ONCE: Once = Once::new();
static CHANGE_SIGNAL: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());

fn session_connection() -> Option<&'static Connection> {
    SESSION_CONN
        // A frozen player must not stall the media loop: cap every call at 500 ms.
        .get_or_init(|| {
            zbus::blocking::connection::Builder::session()
                .ok()?
                .method_timeout(Duration::from_millis(500))
                .build()
                .ok()
        })
        .as_ref()
}

/// Lists all active MPRIS2 player bus names on the session bus.
pub fn list_players(conn: &Connection) -> Vec<String> {
    let Ok(dbus) = DBusProxy::new(conn) else {
        return Vec::new();
    };
    let Ok(names) = dbus.list_names() else {
        return Vec::new();
    };
    names
        .into_iter()
        .map(|n| n.as_str().to_string())
        .filter(|n| n.starts_with(MPRIS_PREFIX))
        .collect()
}

fn player_name_from_bus(bus: &str) -> String {
    bus.trim_start_matches(MPRIS_PREFIX)
        .split('.')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("Media")
        .to_string()
}

fn value_as_string(val: &Value<'_>) -> Option<String> {
    match val {
        Value::Str(s) => Some(s.as_str().to_string()),
        _ => None,
    }
}

fn value_as_artist(val: &Value<'_>) -> Option<String> {
    match val {
        Value::Array(arr) => {
            let parts: Vec<&str> = arr
                .iter()
                .filter_map(|item| match item {
                    Value::Str(s) => Some(s.as_str().trim()),
                    _ => None,
                })
                .filter(|s| !s.is_empty())
                .collect();
            if parts.is_empty() {
                None
            } else {
                Some(parts.join(", "))
            }
        }
        Value::Str(s) => {
            let trimmed = s.as_str().trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        _ => None,
    }
}

fn value_as_micros_f64(val: &Value<'_>) -> Option<f64> {
    match val {
        Value::I64(n) => Some(*n as f64),
        Value::U64(n) => Some(*n as f64),
        Value::I32(n) => Some(*n as f64),
        Value::U32(n) => Some(*n as f64),
        _ => None,
    }
}

fn value_as_object_path(val: &Value<'_>) -> Option<OwnedObjectPath> {
    match val {
        Value::ObjectPath(p) => OwnedObjectPath::try_from(p.as_str()).ok(),
        Value::Str(s) => OwnedObjectPath::try_from(s.as_str()).ok(),
        _ => None,
    }
}

/// Maps raw MPRIS2 metadata and player properties into a `MediaInfo`.
pub fn metadata_to_media_info(
    meta: &HashMap<String, OwnedValue>,
    player_name: String,
    status: PlaybackStatus,
    position_us: Option<i64>,
    desktop_entry: Option<String>,
) -> MediaInfo {
    let mut title = meta
        .get("xesam:title")
        .and_then(|v| value_as_string(v))
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    if title.is_empty() {
        if let Some(url) = meta.get("xesam:url").and_then(|v| value_as_string(v)) {
            if let Some(name) = super::linux::title_from_url(url.trim()) {
                title = name;
            }
        }
    }

    let artist = meta
        .get("xesam:artist")
        .and_then(|v| value_as_artist(v))
        .unwrap_or_default();

    let album = meta
        .get("xesam:album")
        .and_then(|v| value_as_string(v))
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    let duration_secs = meta
        .get("mpris:length")
        .and_then(|v| value_as_micros_f64(v))
        .map(|us| (us / 1_000_000.0).max(0.0))
        .unwrap_or(0.0);

    let art_url = meta
        .get("mpris:artUrl")
        .and_then(|v| value_as_string(v))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    MediaInfo {
        title,
        artist,
        album,
        player_name,
        status,
        position_secs: position_us
            .map(|us| (us as f64 / 1_000_000.0).max(0.0))
            .unwrap_or(0.0),
        timeline_missing: position_us.is_none(),
        timeline_anchor: None,
        duration_secs,
        art_url,
        desktop_entry: desktop_entry
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
    }
}

fn build_proxy<'a>(conn: &'a Connection, bus: &'a str, interface: &'a str) -> Option<Proxy<'a>> {
    ProxyBuilder::<Proxy<'a>>::new(conn)
        .destination(bus)
        .ok()?
        .path(MPRIS_PATH)
        .ok()?
        .interface(interface)
        .ok()?
        .cache_properties(CacheProperties::No)
        .build()
        .ok()
}

/// Queries a single MPRIS2 player bus for its current state and metadata.
pub fn query_player(conn: &Connection, bus: &str) -> Option<MediaInfo> {
    let player_proxy = build_proxy(conn, bus, MPRIS_PLAYER_INTERFACE)?;
    let status_str: String = player_proxy.get_property("PlaybackStatus").ok()?;
    let status = match status_str.trim() {
        "Playing" => PlaybackStatus::Playing,
        "Paused" => PlaybackStatus::Paused,
        _ => PlaybackStatus::Stopped,
    };

    let meta: HashMap<String, OwnedValue> = player_proxy.get_property("Metadata").ok()?;
    let position_us: Option<i64> = player_proxy.get_property("Position").ok();

    let desktop_entry = build_proxy(conn, bus, MPRIS_INTERFACE)
        .and_then(|p| p.get_property::<String>("DesktopEntry").ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    Some(metadata_to_media_info(
        &meta,
        player_name_from_bus(bus),
        status,
        position_us,
        desktop_entry,
    ))
}

/// Queries MPRIS2 over D-Bus. Returns `None` only when no session bus connection is available
/// so callers can fall back to `playerctl`/`gdbus`.
pub fn query_media_info_dbus() -> Option<MediaInfo> {
    let conn = session_connection()?;
    let mut best: Option<(MediaInfo, String)> = None;

    for bus in list_players(conn) {
        let Some(cand) = query_player(conn, &bus) else {
            continue;
        };
        if crate::platform::is_media_player_filtered(&cand.player_name) {
            continue;
        }
        if !cand.is_meaningful_media() {
            continue;
        }
        let suffix = bus.strip_prefix(MPRIS_PREFIX).unwrap_or(&bus).to_string();
        if cand.status == PlaybackStatus::Playing {
            super::linux::set_shown_player(Some(suffix));
            return Some(cand);
        }
        if best.is_none() {
            best = Some((cand, suffix));
        }
    }

    if let Some((info, suffix)) = best {
        super::linux::set_shown_player(Some(suffix));
        Some(info)
    } else {
        super::linux::set_shown_player(None);
        Some(MediaInfo::default())
    }
}

fn target_bus_for_command(conn: &Connection) -> Option<String> {
    let players = list_players(conn);
    if let Some(shown_suffix) = super::linux::shown_player() {
        let full = format!("{MPRIS_PREFIX}{shown_suffix}");
        if players.iter().any(|b| b == &full) {
            return Some(full);
        }
    }
    players.into_iter().find(|bus| {
        query_player(conn, bus)
            .map(|m| {
                !crate::platform::is_media_player_filtered(&m.player_name)
                    && m.is_meaningful_media()
                    && m.status == PlaybackStatus::Playing
            })
            .unwrap_or(false)
    })
}

/// Sends a media control command over D-Bus. Returns `false` if no connection or player
/// is available (or if the call fails) so the caller can fall back to `playerctl`/`gdbus`.
pub fn send_command_dbus(cmd: MediaCommand) -> bool {
    let Some(conn) = session_connection() else {
        return false;
    };
    let Some(bus) = target_bus_for_command(conn) else {
        return false;
    };
    let Some(proxy) = build_proxy(conn, &bus, MPRIS_PLAYER_INTERFACE) else {
        return false;
    };

    match cmd {
        MediaCommand::PlayPause => proxy.call::<_, _, ()>("PlayPause", &()).is_ok(),
        MediaCommand::Next => proxy.call::<_, _, ()>("Next", &()).is_ok(),
        MediaCommand::Previous => proxy.call::<_, _, ()>("Previous", &()).is_ok(),
        MediaCommand::SeekRelative(delta) => {
            let offset_us = (delta * 1_000_000.0) as i64;
            proxy.call::<_, _, ()>("Seek", &(offset_us,)).is_ok()
        }
        MediaCommand::SeekTo(secs) => {
            let target_us = (secs.max(0.0) * 1_000_000.0) as i64;
            let track_id = proxy
                .get_property::<HashMap<String, OwnedValue>>("Metadata")
                .ok()
                .and_then(|meta| meta.get("mpris:trackid").and_then(|v| value_as_object_path(v)));

            if let Some(track_id) = track_id {
                if proxy
                    .call::<_, _, ()>("SetPosition", &(track_id, target_us))
                    .is_ok()
                {
                    return true;
                }
            }

            let Ok(cur_pos_us) = proxy.get_property::<i64>("Position") else {
                return false;
            };
            let delta_us = target_us - cur_pos_us;
            proxy.call::<_, _, ()>("Seek", &(delta_us,)).is_ok()
        }
    }
}

fn mark_changed() {
    let (lock, cvar) = &CHANGE_SIGNAL;
    if let Ok(mut changed) = lock.lock() {
        *changed = true;
        cvar.notify_all();
    }
}

fn subscribe_change_rules(conn: &Connection) -> zbus::Result<()> {
    let dbus = DBusProxy::new(conn)?;
    let props_rule = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .interface("org.freedesktop.DBus.Properties")?
        .member("PropertiesChanged")?
        .path(MPRIS_PATH)?
        .build();
    let seeked_rule = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .interface(MPRIS_PLAYER_INTERFACE)?
        .member("Seeked")?
        .build();
    let owner_rule = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .sender("org.freedesktop.DBus")?
        .interface("org.freedesktop.DBus")?
        .member("NameOwnerChanged")?
        .arg0ns("org.mpris.MediaPlayer2")?
        .build();

    dbus.add_match_rule(props_rule)?;
    dbus.add_match_rule(seeked_rule)?;
    dbus.add_match_rule(owner_rule)?;
    Ok(())
}

/// Spawns a background thread listening for MPRIS2 D-Bus signals.
pub fn spawn_change_listener() {
    LISTENER_ONCE.call_once(|| {
        std::thread::Builder::new()
            .name("mpris-dbus-listener".into())
            .spawn(|| {
                let Ok(conn) = Connection::session() else {
                    return;
                };
                if subscribe_change_rules(&conn).is_err() {
                    return;
                }
                for msg in MessageIterator::from(&conn) {
                    let Ok(msg) = msg else {
                        break;
                    };
                    if msg.header().message_type() == MessageType::Signal {
                        mark_changed();
                    }
                }
            })
            .ok();
    });
}

/// Waits up to `timeout` for an MPRIS2 change signal, coalescing bursts for ~40 ms.
pub fn wait_for_change(timeout: Duration) {
    spawn_change_listener();
    let (lock, cvar) = &CHANGE_SIGNAL;
    let Ok(guard) = lock.lock() else {
        std::thread::sleep(timeout);
        return;
    };
    let (mut guard, result) = match cvar.wait_timeout_while(guard, timeout, |changed| !*changed) {
        Ok(res) => res,
        Err(poisoned) => poisoned.into_inner(),
    };

    if !result.timed_out() || *guard {
        drop(guard);
        std::thread::sleep(Duration::from_millis(40));
        if let Ok(mut guard) = lock.lock() {
            *guard = false;
        }
    } else {
        *guard = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::Array;

    #[test]
    fn maps_artist_array_and_u64_vs_i64_length() {
        let mut meta = HashMap::new();
        meta.insert(
            "xesam:title".into(),
            OwnedValue::from(zbus::zvariant::Str::from("Track One")),
        );
        let mut artists = Array::new(&zbus::zvariant::Signature::Str);
        artists.append(Value::from("Artist A")).unwrap();
        artists.append(Value::from("Artist B")).unwrap();
        meta.insert(
            "xesam:artist".into(),
            OwnedValue::try_from(Value::Array(artists)).unwrap(),
        );
        meta.insert(
            "xesam:album".into(),
            OwnedValue::from(zbus::zvariant::Str::from("Album X")),
        );
        meta.insert("mpris:length".into(), OwnedValue::from(125_000_000u64));

        let info = metadata_to_media_info(
            &meta,
            "spotify".into(),
            PlaybackStatus::Playing,
            Some(42_000_000),
            Some("spotify".into()),
        );
        assert_eq!(info.artist, "Artist A, Artist B");
        assert_eq!(info.duration_secs, 125.0);
        assert_eq!(info.position_secs, 42.0);
        assert!(!info.timeline_missing);
        assert_eq!(info.desktop_entry.as_deref(), Some("spotify"));

        meta.insert("mpris:length".into(), OwnedValue::from(240_000_000i64));
        let info_i64 =
            metadata_to_media_info(&meta, "spotify".into(), PlaybackStatus::Paused, None, None);
        assert_eq!(info_i64.duration_secs, 240.0);
        assert!(info_i64.timeline_missing);
    }

    #[test]
    fn empty_title_falls_back_to_file_url() {
        let mut meta = HashMap::new();
        meta.insert(
            "xesam:title".into(),
            OwnedValue::from(zbus::zvariant::Str::from("   ")),
        );
        meta.insert(
            "xesam:url".into(),
            OwnedValue::from(zbus::zvariant::Str::from(
                "file:///home/me/Music/My%20Song.flac",
            )),
        );

        let info = metadata_to_media_info(
            &meta,
            "vlc".into(),
            PlaybackStatus::Playing,
            Some(1_000_000),
            None,
        );
        assert_eq!(info.title, "My Song");
    }
}
