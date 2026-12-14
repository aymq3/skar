use crate::state::{AudioOutput, BluetoothDevice};
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::Duration;
use zbus::blocking::proxy::Builder as ProxyBuilder;
use zbus::blocking::{Connection, Proxy};
use zbus::proxy::CacheProperties;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

static SYSTEM_CONN: OnceLock<Option<Connection>> = OnceLock::new();

fn system_connection() -> Option<&'static Connection> {
    SYSTEM_CONN
        .get_or_init(|| {
            zbus::blocking::connection::Builder::system()
                .ok()?
                .method_timeout(Duration::from_millis(800))
                .build()
                .ok()
        })
        .as_ref()
}

fn command_ok(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn command_text(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program)
        .args(args)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

// ---------------------------------------------------------------------------
// Volume subscription
// ---------------------------------------------------------------------------

/// Watches PulseAudio/PipeWire events via `pactl subscribe` and invokes `on_event`
/// whenever a line mentioning `sink` or `server` arrives. Falls back to 2 s polling
/// if `pactl` is unavailable or exits.
pub fn watch_volume_events(mut on_event: impl FnMut()) {
    loop {
        if let Ok(mut child) = Command::new("pactl")
            .arg("subscribe")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(stdout) = child.stdout.take() {
                let reader = BufReader::new(stdout);
                for line in reader.lines() {
                    let Ok(line) = line else {
                        break;
                    };
                    let lower = line.to_ascii_lowercase();
                    // "on sink #N" is the output itself; "sink-input" events fire constantly
                    // while streams play and never change the output volume.
                    if lower.contains("on sink #") || lower.contains("on server") {
                        on_event();
                    }
                }
            }
            let _ = child.wait();
            // Avoid tight respawn loop if pactl exits immediately.
            std::thread::sleep(Duration::from_secs(2));
            on_event();
        } else {
            // pactl is missing: fall back to 2 s polling.
            std::thread::sleep(Duration::from_secs(2));
            on_event();
        }
    }
}

// ---------------------------------------------------------------------------
// Audio outputs (pactl)
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct PactlSinkJson {
    name: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    properties: HashMap<String, serde_json::Value>,
}

pub fn parse_pactl_sinks_json(json_str: &str, default_sink: Option<&str>) -> Vec<AudioOutput> {
    let Ok(sinks) = serde_json::from_str::<Vec<PactlSinkJson>>(json_str) else {
        return Vec::new();
    };
    let default_name = default_sink.map(str::trim).filter(|s| !s.is_empty());
    sinks
        .into_iter()
        .filter(|s| !s.name.trim().is_empty())
        .map(|s| {
            let prop_desc = s
                .properties
                .get("node.description")
                .or_else(|| s.properties.get("device.description"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|d| !d.is_empty())
                .map(str::to_string);
            let description = s
                .description
                .as_deref()
                .map(str::trim)
                .filter(|d| !d.is_empty())
                .map(str::to_string)
                .or(prop_desc)
                .unwrap_or_else(|| s.name.clone());
            let is_default = default_name.is_some_and(|d| d == s.name);
            AudioOutput {
                id: s.name,
                description,
                is_default,
            }
        })
        .collect()
}

pub fn parse_pactl_sinks_short(text: &str, default_sink: Option<&str>) -> Vec<AudioOutput> {
    let default_name = default_sink.map(str::trim).filter(|s| !s.is_empty());
    text.lines()
        .filter_map(|line| {
            let mut cols = line.split('\t');
            let _idx = cols.next()?;
            let name = cols.next()?.trim();
            if name.is_empty() {
                return None;
            }
            Some(AudioOutput {
                id: name.to_string(),
                description: name.to_string(),
                is_default: default_name.is_some_and(|d| d == name),
            })
        })
        .collect()
}

pub fn list_audio_outputs() -> Vec<AudioOutput> {
    let default_sink = command_text("pactl", &["get-default-sink"]);
    let default_ref = default_sink.as_deref();
    if let Some(json) = command_text("pactl", &["-f", "json", "list", "sinks"]) {
        let parsed = parse_pactl_sinks_json(&json, default_ref);
        if !parsed.is_empty() {
            return parsed;
        }
    }
    if let Some(short) = command_text("pactl", &["list", "short", "sinks"]) {
        return parse_pactl_sinks_short(&short, default_ref);
    }
    Vec::new()
}

pub fn set_default_audio_output(id: &str) -> bool {
    let trimmed = id.trim();
    if trimmed.is_empty() {
        return false;
    }
    command_ok("pactl", &["set-default-sink", trimmed])
}

// ---------------------------------------------------------------------------
// Brightness (/sys/class/backlight + logind SetBrightness)
// ---------------------------------------------------------------------------

fn first_backlight_dir() -> Option<(String, PathBuf)> {
    let mut entries: Vec<(String, PathBuf)> = fs::read_dir("/sys/class/backlight")
        .ok()?
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                return None;
            }
            Some((name, e.path()))
        })
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    entries.into_iter().next()
}

fn read_u64_file(path: &Path) -> Option<u64> {
    fs::read_to_string(path).ok()?.trim().parse::<u64>().ok()
}

pub fn read_brightness() -> Option<u8> {
    let (_, dir) = first_backlight_dir()?;
    let cur = read_u64_file(&dir.join("brightness"))?;
    let max = read_u64_file(&dir.join("max_brightness"))?;
    if max == 0 {
        return None;
    }
    Some(((cur.min(max) * 100 + max / 2) / max).min(100) as u8)
}

pub fn set_brightness(pct: u8) -> bool {
    let Some((name, dir)) = first_backlight_dir() else {
        return false;
    };
    let Some(max) = read_u64_file(&dir.join("max_brightness")) else {
        return false;
    };
    if max == 0 {
        return false;
    }
    let value = ((pct.min(100) as u64 * max + 50) / 100).min(max) as u32;
    let Some(conn) = system_connection() else {
        return false;
    };
    let Ok(builder) = ProxyBuilder::<Proxy<'_>>::new(conn).destination("org.freedesktop.login1") else {
        return false;
    };
    let Ok(builder) = builder.path("/org/freedesktop/login1/session/auto") else {
        return false;
    };
    let Ok(builder) = builder.interface("org.freedesktop.login1.Session") else {
        return false;
    };
    let Ok(proxy) = builder.cache_properties(CacheProperties::No).build() else {
        return false;
    };
    proxy
        .call::<_, _, ()>("SetBrightness", &("backlight", name.as_str(), value))
        .is_ok()
}

// ---------------------------------------------------------------------------
// Wi-Fi (nmcli)
// ---------------------------------------------------------------------------

pub fn parse_nmcli_wifi_ssid(text: &str) -> Option<String> {
    for line in text.lines() {
        let Some((active, ssid)) = line.split_once(':') else {
            continue;
        };
        if active.trim().eq_ignore_ascii_case("yes") {
            let unescaped = ssid.replace("\\:", ":").trim().to_string();
            if !unescaped.is_empty() {
                return Some(unescaped);
            }
        }
    }
    None
}

pub fn read_wifi() -> (bool, Option<String>) {
    let enabled = command_text("nmcli", &["-t", "-f", "WIFI", "g"])
        .is_some_and(|s| s.trim().eq_ignore_ascii_case("enabled"));
    if !enabled {
        return (false, None);
    }
    let ssid = command_text("nmcli", &["-t", "-f", "ACTIVE,SSID", "dev", "wifi"])
        .and_then(|t| parse_nmcli_wifi_ssid(&t));
    (true, ssid)
}

pub fn set_wifi(enabled: bool) -> bool {
    let state = if enabled { "on" } else { "off" };
    command_ok("nmcli", &["radio", "wifi", state])
}

// ---------------------------------------------------------------------------
// Bluetooth (BlueZ over zbus system bus)
// ---------------------------------------------------------------------------

pub type BluezManagedObjects =
    HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;

fn value_as_bool(val: &OwnedValue) -> Option<bool> {
    match &**val {
        Value::Bool(b) => Some(*b),
        _ => None,
    }
}

fn value_as_string(val: &OwnedValue) -> Option<String> {
    match &**val {
        Value::Str(s) => {
            let trimmed = s.as_str().trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        }
        _ => None,
    }
}

fn value_as_u8(val: &OwnedValue) -> Option<u8> {
    match &**val {
        Value::U8(n) => Some(*n),
        Value::U16(n) => Some((*n).min(100) as u8),
        Value::U32(n) => Some((*n).min(100) as u8),
        Value::I32(n) if *n >= 0 => Some((*n).min(100) as u8),
        _ => None,
    }
}

/// Maps BlueZ `ObjectManager.GetManagedObjects` output into
/// `(any_adapter_powered, connected_devices, adapter_object_paths)`.
pub fn map_bluez_objects(objects: &BluezManagedObjects) -> (bool, Vec<BluetoothDevice>, Vec<String>) {
    let mut powered = false;
    let mut devices = Vec::new();
    let mut adapters = Vec::new();

    for (path, ifaces) in objects {
        if let Some(adapter) = ifaces.get("org.bluez.Adapter1") {
            adapters.push(path.as_str().to_string());
            if adapter.get("Powered").and_then(value_as_bool) == Some(true) {
                powered = true;
            }
        }
        if let Some(dev) = ifaces.get("org.bluez.Device1") {
            if dev.get("Connected").and_then(value_as_bool) != Some(true) {
                continue;
            }
            let name = dev
                .get("Alias")
                .and_then(value_as_string)
                .or_else(|| dev.get("Name").and_then(value_as_string))
                .unwrap_or_else(|| "Bluetooth Device".to_string());
            let icon = dev.get("Icon").and_then(value_as_string);
            let battery_pct = ifaces
                .get("org.bluez.Battery1")
                .and_then(|b| b.get("Percentage"))
                .and_then(value_as_u8);
            devices.push(BluetoothDevice {
                name,
                icon,
                battery_pct,
            });
        }
    }

    devices.sort_by_key(|a| a.name.to_lowercase());
    adapters.sort();
    (powered, devices, adapters)
}

fn fetch_bluez_objects(conn: &Connection) -> Option<BluezManagedObjects> {
    let proxy = ProxyBuilder::<Proxy<'_>>::new(conn)
        .destination("org.bluez")
        .ok()?
        .path("/")
        .ok()?
        .interface("org.freedesktop.DBus.ObjectManager")
        .ok()?
        .cache_properties(CacheProperties::No)
        .build()
        .ok()?;
    proxy
        .call::<_, _, BluezManagedObjects>("GetManagedObjects", &())
        .ok()
}

pub fn read_bluetooth() -> (bool, Vec<BluetoothDevice>) {
    let Some(conn) = system_connection() else {
        return (false, Vec::new());
    };
    let Some(objects) = fetch_bluez_objects(conn) else {
        return (false, Vec::new());
    };
    let (powered, devices, _) = map_bluez_objects(&objects);
    (powered, devices)
}

pub fn set_bluetooth(powered: bool) -> bool {
    let Some(conn) = system_connection() else {
        return false;
    };
    let Some(objects) = fetch_bluez_objects(conn) else {
        return false;
    };
    let (_, _, adapters) = map_bluez_objects(&objects);
    if adapters.is_empty() {
        return false;
    }
    let mut any_ok = false;
    for adapter_path in adapters {
        let Ok(builder) = ProxyBuilder::<Proxy<'_>>::new(conn).destination("org.bluez") else {
            continue;
        };
        let Ok(builder) = builder.path(adapter_path.as_str()) else {
            continue;
        };
        let Ok(builder) = builder.interface("org.bluez.Adapter1") else {
            continue;
        };
        let Ok(proxy) = builder.cache_properties(CacheProperties::No).build() else {
            continue;
        };
        if proxy.set_property("Powered", powered).is_ok() {
            any_ok = true;
        }
    }
    any_ok
}

// ---------------------------------------------------------------------------
// Screen off & Dark mode (X11 xset, XFCE xfconf-query, GNOME gsettings)
// ---------------------------------------------------------------------------

pub fn turn_screen_off() -> bool {
    command_ok("xset", &["dpms", "force", "off"])
}

pub fn is_dark_theme_name(name: &str) -> bool {
    let trimmed = name.trim();
    trimmed.ends_with("-dark") || trimmed.ends_with("-Dark")
}

pub fn toggled_xfce_theme_name<F>(current: &str, theme_exists: F) -> Option<String>
where
    F: Fn(&str) -> bool,
{
    let trimmed = current.trim();
    if trimmed.is_empty() {
        return None;
    }
    if is_dark_theme_name(trimmed) {
        let base = trimmed
            .strip_suffix("-dark")
            .or_else(|| trimmed.strip_suffix("-Dark"))?;
        if base.is_empty() {
            return None;
        }
        Some(base.to_string())
    } else {
        let lower = format!("{trimmed}-dark");
        if theme_exists(&lower) {
            return Some(lower);
        }
        let title = format!("{trimmed}-Dark");
        if theme_exists(&title) {
            return Some(title);
        }
        None
    }
}

fn theme_dir_exists(name: &str) -> bool {
    if Path::new("/usr/share/themes").join(name).is_dir() {
        return true;
    }
    if let Some(home) = dirs::home_dir() {
        if home.join(".themes").join(name).is_dir()
            || home.join(".local/share/themes").join(name).is_dir()
        {
            return true;
        }
    }
    false
}

enum DarkModeBackend {
    Xfce(String),
    Gnome(bool),
}

fn detect_dark_mode_backend() -> Option<DarkModeBackend> {
    if let Some(raw) = command_text("xfconf-query", &["-c", "xsettings", "-p", "/Net/ThemeName"]) {
        let theme = raw.trim().to_string();
        if !theme.is_empty() {
            return Some(DarkModeBackend::Xfce(theme));
        }
    }
    if let Some(raw) = command_text(
        "gsettings",
        &["get", "org.gnome.desktop.interface", "color-scheme"],
    ) {
        return Some(DarkModeBackend::Gnome(raw.contains("prefer-dark")));
    }
    None
}

pub fn read_dark_mode() -> Option<bool> {
    match detect_dark_mode_backend()? {
        DarkModeBackend::Xfce(name) => Some(is_dark_theme_name(&name)),
        DarkModeBackend::Gnome(dark) => Some(dark),
    }
}

pub fn set_dark_mode(dark: bool) -> bool {
    match detect_dark_mode_backend() {
        Some(DarkModeBackend::Xfce(current)) => {
            if is_dark_theme_name(&current) == dark {
                return true;
            }
            let Some(next) = toggled_xfce_theme_name(&current, theme_dir_exists) else {
                return false;
            };
            command_ok(
                "xfconf-query",
                &["-c", "xsettings", "-p", "/Net/ThemeName", "-s", &next],
            )
        }
        Some(DarkModeBackend::Gnome(_)) => {
            let val = if dark { "prefer-dark" } else { "default" };
            command_ok(
                "gsettings",
                &["set", "org.gnome.desktop.interface", "color-scheme", val],
            )
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pactl_sinks_json_sample() {
        let sample = r#"[
            {
                "index": 49,
                "name": "alsa_output.pci-0000_00_1f.3.analog-stereo",
                "description": "Built-in Audio Analog Stereo",
                "properties": {
                    "node.description": "Built-in Audio Analog Stereo"
                }
            },
            {
                "index": 53,
                "name": "bluez_output.AA_BB_CC_DD_EE_FF.1",
                "description": "",
                "properties": {
                    "device.description": "WH-1000XM5"
                }
            }
        ]"#;
        let outputs = parse_pactl_sinks_json(
            sample,
            Some("bluez_output.AA_BB_CC_DD_EE_FF.1\n"),
        );
        assert_eq!(outputs.len(), 2);
        assert_eq!(outputs[0].id, "alsa_output.pci-0000_00_1f.3.analog-stereo");
        assert_eq!(outputs[0].description, "Built-in Audio Analog Stereo");
        assert!(!outputs[0].is_default);
        assert_eq!(outputs[1].id, "bluez_output.AA_BB_CC_DD_EE_FF.1");
        assert_eq!(outputs[1].description, "WH-1000XM5");
        assert!(outputs[1].is_default);
    }

    #[test]
    fn parses_pactl_sinks_short_fallback() {
        let sample = "49\talsa_output.pci-0000_00_1f.3.analog-stereo\tPipeWire\ts32le 2ch 48000Hz\tRUNNING\n53\thdmi_sink\tPipeWire\ts32le 2ch 48000Hz\tSUSPENDED\n";
        let outputs = parse_pactl_sinks_short(sample, Some("alsa_output.pci-0000_00_1f.3.analog-stereo"));
        assert_eq!(outputs.len(), 2);
        assert!(outputs[0].is_default);
        assert!(!outputs[1].is_default);
        assert_eq!(outputs[1].id, "hdmi_sink");
    }

    #[test]
    fn parses_nmcli_wifi_ssid() {
        let sample = "no:NeighborNet\nyes:My\\:Home\\:WiFi\nno:Guest\n";
        assert_eq!(
            parse_nmcli_wifi_ssid(sample).as_deref(),
            Some("My:Home:WiFi")
        );
        assert_eq!(parse_nmcli_wifi_ssid("no:Other\n"), None);
    }

    #[test]
    fn maps_bluez_managed_objects() {
        let mut objects: BluezManagedObjects = HashMap::new();

        let mut adapter_props = HashMap::new();
        adapter_props.insert("Powered".to_string(), OwnedValue::from(true));
        let mut adapter_ifaces = HashMap::new();
        adapter_ifaces.insert("org.bluez.Adapter1".to_string(), adapter_props);
        objects.insert(
            OwnedObjectPath::try_from("/org/bluez/hci0").unwrap(),
            adapter_ifaces,
        );

        let mut dev1_props = HashMap::new();
        dev1_props.insert("Connected".to_string(), OwnedValue::from(true));
        dev1_props.insert(
            "Alias".to_string(),
            OwnedValue::try_from(Value::from("WH-1000XM5")).unwrap(),
        );
        dev1_props.insert(
            "Icon".to_string(),
            OwnedValue::try_from(Value::from("audio-headphones")).unwrap(),
        );
        let mut bat1_props = HashMap::new();
        bat1_props.insert("Percentage".to_string(), OwnedValue::from(85u8));
        let mut dev1_ifaces = HashMap::new();
        dev1_ifaces.insert("org.bluez.Device1".to_string(), dev1_props);
        dev1_ifaces.insert("org.bluez.Battery1".to_string(), bat1_props);
        objects.insert(
            OwnedObjectPath::try_from("/org/bluez/hci0/dev_AA_BB").unwrap(),
            dev1_ifaces,
        );

        let mut dev2_props = HashMap::new();
        dev2_props.insert("Connected".to_string(), OwnedValue::from(false));
        dev2_props.insert(
            "Name".to_string(),
            OwnedValue::try_from(Value::from("Disconnected Mouse")).unwrap(),
        );
        let mut dev2_ifaces = HashMap::new();
        dev2_ifaces.insert("org.bluez.Device1".to_string(), dev2_props);
        objects.insert(
            OwnedObjectPath::try_from("/org/bluez/hci0/dev_CC_DD").unwrap(),
            dev2_ifaces,
        );

        let (powered, devices, adapters) = map_bluez_objects(&objects);
        assert!(powered);
        assert_eq!(adapters, vec!["/org/bluez/hci0".to_string()]);
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].name, "WH-1000XM5");
        assert_eq!(devices[0].icon.as_deref(), Some("audio-headphones"));
        assert_eq!(devices[0].battery_pct, Some(85));
    }

    #[test]
    fn detects_dark_theme_names() {
        assert!(is_dark_theme_name("Adwaita-dark"));
        assert!(is_dark_theme_name("Arc-Dark"));
        assert!(is_dark_theme_name("  Matcha-dark-azul-dark \n"));
        assert!(!is_dark_theme_name("Adwaita"));
        assert!(!is_dark_theme_name("dark-theme"));
    }

    #[test]
    fn toggles_xfce_theme_names() {
        let existing = ["Adwaita", "Adwaita-dark", "Greybird-Dark"];
        let exists = |name: &str| existing.contains(&name);

        assert_eq!(
            toggled_xfce_theme_name("Adwaita", exists).as_deref(),
            Some("Adwaita-dark")
        );
        assert_eq!(
            toggled_xfce_theme_name("Adwaita-dark", exists).as_deref(),
            Some("Adwaita")
        );
        assert_eq!(
            toggled_xfce_theme_name("Greybird", exists).as_deref(),
            Some("Greybird-Dark")
        );
        assert_eq!(
            toggled_xfce_theme_name("Greybird-Dark", exists).as_deref(),
            Some("Greybird")
        );
        assert_eq!(toggled_xfce_theme_name("NoDarkVariant", exists), None);
        assert_eq!(toggled_xfce_theme_name("  ", exists), None);
    }
}
