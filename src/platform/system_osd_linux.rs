//! Turns off the desktop's own volume and brightness pop-ups while Skar shows its own.
//!
//! Only Xfce offers settings for this. Every changed setting is remembered with its old
//! value, so it can be put back even after a crash.
use serde::{Deserialize, Serialize};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedSetting {
    channel: String,
    property: String,
    /// `None` when the setting did not exist before.
    previous: Option<String>,
}

fn xfconf(args: &[&str]) -> Option<String> {
    let out = Command::new("xfconf-query")
        .args(args)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn supported() -> bool {
    static SUPPORTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SUPPORTED.get_or_init(|| {
        std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.to_uppercase().contains("XFCE"))
            && xfconf(&["-l"]).is_some()
    })
}

/// Panel plugin ids of the volume plugin, from `xfconf-query -c xfce4-panel -p /plugins -lv`.
fn volume_plugins(listing: &str) -> Vec<String> {
    listing
        .lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let (path, kind) = (parts.next()?, parts.next()?);
            (kind == "pulseaudio" && path.matches('/').count() == 2).then(|| path.to_string())
        })
        .collect()
}

/// Hides the pop-ups and records what was changed in `changed`.
pub fn hide(changed: &mut Vec<ChangedSetting>) {
    let mut wanted: Vec<(&str, String, &str, &str)> = xfconf(&["-c", "xfce4-panel", "-p", "/plugins", "-lv"])
        .map(|listing| volume_plugins(&listing))
        .unwrap_or_default()
        .into_iter()
        .map(|p| ("xfce4-panel", format!("{p}/show-notifications"), "uint", "0"))
        .collect();
    wanted.push((
        "xfce4-power-manager",
        "/xfce4-power-manager/show-brightness-popup".into(),
        "bool",
        "false",
    ));
    for (channel, property, kind, value) in wanted {
        let current = xfconf(&["-c", channel, "-p", &property]);
        if current.as_deref() == Some(value) {
            continue;
        }
        let set = xfconf(&["-c", channel, "-p", &property, "-n", "-t", kind, "-s", value]);
        // A value left over from a crash is the user's real one; never overwrite it.
        let known = changed
            .iter()
            .any(|c| c.channel == channel && c.property == property);
        if set.is_some() && !known {
            changed.push(ChangedSetting {
                channel: channel.into(),
                property,
                previous: current,
            });
        }
    }
}

/// Puts back everything `hide` changed.
pub fn restore(changed: &mut Vec<ChangedSetting>) {
    changed.retain(|c| {
        let base = ["-c", c.channel.as_str(), "-p", c.property.as_str()];
        let done = match &c.previous {
            Some(value) => xfconf(&[&base[..], &["-s", value.as_str()]].concat()),
            None => xfconf(&[&base[..], &["-r"]].concat()),
        };
        done.is_none()
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_every_volume_plugin_in_the_panel() {
        let listing = "/plugins/plugin-1                  whiskermenu\n\
                       /plugins/plugin-5                  pulseaudio\n\
                       /plugins/plugin-5/known-players    pulseaudio\n\
                       /plugins/plugin-12                 pulseaudio\n";
        assert_eq!(volume_plugins(listing), ["/plugins/plugin-5", "/plugins/plugin-12"]);
    }
}
