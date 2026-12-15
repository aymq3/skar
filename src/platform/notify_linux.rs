use crate::platform::{NotificationEntry, PlatformEvent};
use chrono::Local;
use std::collections::HashMap;
use std::sync::mpsc::Sender;
use zbus::zvariant::{OwnedValue, Value};

type NotifyArgs = (
    String,
    u32,
    String,
    String,
    String,
    Vec<String>,
    HashMap<String, OwnedValue>,
    i32,
);

/// Listens to `org.freedesktop.Notifications.Notify` via `BecomeMonitor` on the session bus.
/// Returns `false` if `BecomeMonitor` is unsupported/forbidden so the caller can fall back.
pub fn run_zbus_notification_monitor(tx: &Sender<PlatformEvent>) -> bool {
    let Ok(conn) = zbus::blocking::Connection::session() else {
        return false;
    };

    let rules = ["type='method_call',interface='org.freedesktop.Notifications',member='Notify'"];
    let res = conn.call_method(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        Some("org.freedesktop.DBus.Monitoring"),
        "BecomeMonitor",
        &(&rules[..], 0u32),
    );
    if res.is_err() {
        return false;
    }

    let mut seq: u64 = 10_000;
    for msg in zbus::blocking::MessageIterator::from(&conn).flatten() {
        if msg.message_type() != zbus::message::Type::MethodCall {
            continue;
        }
        if msg.header().member().map(|m| m.as_str()) != Some("Notify") {
            continue;
        }
        if let Ok(args) = msg.body().deserialize::<NotifyArgs>() {
            seq += 1;
            if let Some(entry) =
                build_notification_entry(seq, args.0, args.1, args.2, args.3, args.4, &args.6)
            {
                if tx.send(PlatformEvent::NotificationReceived(entry)).is_err() {
                    return true;
                }
            }
        }
    }
    // The bus dropped the monitor connection: let the caller fall back to dbus-monitor.
    false
}

pub fn build_notification_entry(
    id: u64,
    app_name: String,
    replaces_id: u32,
    app_icon: String,
    summary: String,
    body: String,
    hints: &HashMap<String, OwnedValue>,
) -> Option<NotificationEntry> {
    let clean_body = strip_markup(&body);
    if summary.is_empty() && clean_body.is_empty() {
        return None;
    }
    let resolved_app = if app_name.is_empty() {
        "Desktop".to_string()
    } else {
        app_name
    };
    let replaces_key = (replaces_id != 0).then(|| format!("{resolved_app}:{replaces_id}"));
    let is_urgent = extract_urgency(hints);
    let desktop_entry = extract_desktop_entry(hints);
    let icon_rgba = extract_icon_rgba(hints);
    let is_level_popup = is_level_popup(&app_icon, hints);

    Some(NotificationEntry {
        id,
        app_name: resolved_app,
        title: summary,
        body: clean_body,
        timestamp: Local::now(),
        is_urgent,
        desktop_entry,
        icon_rgba,
        app_icon,
        replaces_key,
        is_level_popup,
    })
}

/// Desktops announce volume and brightness keys as ordinary notifications with a `value`
/// hint. The icon check keeps real progress notifications (downloads, updates) out.
fn is_level_popup(app_icon: &str, hints: &HashMap<String, OwnedValue>) -> bool {
    let is_level_icon =
        |icon: &str| icon.contains("audio-volume") || icon.contains("display-brightness");
    hints.contains_key("value")
        && (is_level_icon(app_icon)
            || ["image-path", "image_path"].iter().any(|key| {
                hints
                    .get(*key)
                    .and_then(|v| <&str>::try_from(v).ok())
                    .is_some_and(is_level_icon)
            }))
}

pub fn strip_markup(input: &str) -> String {
    let mut stripped = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(lt) = rest.find('<') {
        stripped.push_str(&rest[..lt]);
        let after_lt = &rest[lt + 1..];
        if let Some(gt) = after_lt.find('>') {
            let tag = after_lt[..gt].trim();
            if is_simple_markup_tag(tag) {
                rest = &after_lt[gt + 1..];
                continue;
            }
        }
        stripped.push('<');
        rest = after_lt;
    }
    stripped.push_str(rest);
    unescape_entities(&stripped)
}

fn is_simple_markup_tag(tag: &str) -> bool {
    let lower = tag.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "b" | "/b" | "i" | "/i" | "u" | "/u" | "a" | "/a"
    ) || lower.starts_with("a ")
        || lower.starts_with("a\t")
}

fn unescape_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp..];
        if let Some(rem) = after.strip_prefix("&amp;") {
            out.push('&');
            rest = rem;
        } else if let Some(rem) = after.strip_prefix("&lt;") {
            out.push('<');
            rest = rem;
        } else if let Some(rem) = after.strip_prefix("&gt;") {
            out.push('>');
            rest = rem;
        } else if let Some(rem) = after.strip_prefix("&quot;") {
            out.push('"');
            rest = rem;
        } else if let Some(rem) = after.strip_prefix("&apos;") {
            out.push('\'');
            rest = rem;
        } else {
            out.push('&');
            rest = &after[1..];
        }
    }
    out.push_str(rest);
    out
}

fn extract_urgency(hints: &HashMap<String, OwnedValue>) -> bool {
    let Some(val) = hints.get("urgency") else {
        return false;
    };
    match &**val {
        Value::U8(v) => *v == 2,
        Value::I32(v) => *v == 2,
        Value::U32(v) => *v == 2,
        _ => false,
    }
}

fn extract_desktop_entry(hints: &HashMap<String, OwnedValue>) -> Option<String> {
    let val = hints.get("desktop-entry")?;
    match &**val {
        Value::Str(s) => {
            let trimmed = s.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        }
        _ => None,
    }
}

fn extract_icon_rgba(hints: &HashMap<String, OwnedValue>) -> Option<(u32, u32, Vec<u8>)> {
    let val = hints
        .get("image-data")
        .or_else(|| hints.get("image_data"))
        .or_else(|| hints.get("icon_data"))?;
    let Value::Structure(s) = &**val else {
        return None;
    };
    let fields = s.fields();
    if fields.len() < 7 {
        return None;
    }
    let width = match fields[0] {
        Value::I32(v) => v,
        _ => return None,
    };
    let height = match fields[1] {
        Value::I32(v) => v,
        _ => return None,
    };
    let rowstride = match fields[2] {
        Value::I32(v) => v,
        _ => return None,
    };
    let has_alpha = match fields[3] {
        Value::Bool(v) => v,
        _ => return None,
    };
    let bits_per_sample = match fields[4] {
        Value::I32(v) => v,
        _ => return None,
    };
    let channels = match fields[5] {
        Value::I32(v) => v,
        _ => return None,
    };
    let Value::Array(arr) = &fields[6] else {
        return None;
    };
    let mut bytes = Vec::with_capacity(arr.len());
    for item in arr.iter() {
        if let Value::U8(b) = item {
            bytes.push(*b);
        } else {
            return None;
        }
    }
    decode_image_data(
        width,
        height,
        rowstride,
        has_alpha,
        bits_per_sample,
        channels,
        &bytes,
    )
}

pub fn decode_image_data(
    width: i32,
    height: i32,
    rowstride: i32,
    has_alpha: bool,
    bits_per_sample: i32,
    channels: i32,
    data: &[u8],
) -> Option<(u32, u32, Vec<u8>)> {
    if width <= 0 || height <= 0 || bits_per_sample != 8 {
        return None;
    }
    let expected_channels = if has_alpha { 4 } else { 3 };
    if channels != expected_channels {
        return None;
    }
    let w = width as usize;
    let h = height as usize;
    let ch = channels as usize;
    if rowstride < 0 {
        return None;
    }
    let stride = rowstride as usize;
    if stride < w.checked_mul(ch)? {
        return None;
    }
    let needed = (h - 1).checked_mul(stride)?.checked_add(w.checked_mul(ch)?)?;
    if data.len() < needed {
        return None;
    }

    let mut out = Vec::with_capacity(w.checked_mul(h)?.checked_mul(4)?);
    for y in 0..h {
        let row_start = y * stride;
        let row = &data[row_start..row_start + w * ch];
        if has_alpha {
            out.extend_from_slice(row);
        } else {
            for px in row.as_chunks::<3>().0 {
                out.push(px[0]);
                out.push(px[1]);
                out.push(px[2]);
                out.push(255);
            }
        }
    }
    Some((width as u32, height as u32, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn critical_urgency_sets_is_urgent() {
        let mut hints = HashMap::new();
        hints.insert("urgency".into(), OwnedValue::from(2u8));
        hints.insert(
            "desktop-entry".into(),
            OwnedValue::try_from(Value::from("firefox")).unwrap(),
        );
        let entry = build_notification_entry(
            1,
            "Firefox".into(),
            42,
            "firefox".into(),
            "Alert".into(),
            "Check tab".into(),
            &hints,
        )
        .unwrap();
        assert!(entry.is_urgent);
        assert_eq!(entry.desktop_entry.as_deref(), Some("firefox"));
        assert_eq!(entry.replaces_key.as_deref(), Some("Firefox:42"));

        hints.insert("urgency".into(), OwnedValue::from(1u8));
        let normal = build_notification_entry(
            2,
            "Firefox".into(),
            0,
            "".into(),
            "Info".into(),
            "Normal".into(),
            &hints,
        )
        .unwrap();
        assert!(!normal.is_urgent);
        assert!(normal.replaces_key.is_none());
    }

    #[test]
    fn only_volume_and_brightness_notifications_count_as_level_popups() {
        let hints = |icon: &str, value: bool| {
            let mut h = HashMap::new();
            h.insert(
                "image-path".to_string(),
                OwnedValue::try_from(Value::from(icon)).unwrap(),
            );
            if value {
                h.insert("value".to_string(), OwnedValue::from(25i32));
            }
            h
        };
        // Exactly what "Xfce volume control" sends on each key press.
        assert!(is_level_popup("", &hints("audio-volume-low-symbolic", true)));
        assert!(is_level_popup("", &hints("display-brightness-symbolic", true)));
        // A download's progress and a plain message stay visible.
        assert!(!is_level_popup("", &hints("folder-download", true)));
        assert!(!is_level_popup("", &hints("audio-volume-low-symbolic", false)));
    }

    #[test]
    fn strip_markup_removes_tags_and_unescapes_entities() {
        let input = r#"<b>Bold</b> &amp; <i>italic</i> <u>under</u> <a href="https://example.com">link</a> &lt;3 &quot;hi&quot; &apos;ok&apos;"#;
        assert_eq!(
            strip_markup(input),
            r#"Bold & italic under link <3 "hi" 'ok'"#
        );
    }

    #[test]
    fn decode_rgb_without_alpha_and_rowstride_padding() {
        // 2x2 RGB image with rowstride = 8 (2*3 = 6 bytes + 2 padding bytes per row)
        let data = vec![
            10, 20, 30, 40, 50, 60, 0xaa, 0xbb, // row 0 + padding
            70, 80, 90, 100, 110, 120, 0xcc, 0xdd, // row 1 + padding
        ];
        let (w, h, rgba) = decode_image_data(2, 2, 8, false, 8, 3, &data).unwrap();
        assert_eq!((w, h), (2, 2));
        assert_eq!(
            rgba,
            vec![
                10, 20, 30, 255, 40, 50, 60, 255, // row 0
                70, 80, 90, 255, 100, 110, 120, 255, // row 1
            ]
        );
    }
}
