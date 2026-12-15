//! A user-recorded global shortcut: any key, with or without modifiers.
use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc,
};

pub const CTRL: u8 = 1;
pub const ALT: u8 = 2;
pub const SHIFT: u8 = 4;
pub const SUPER: u8 = 8;

#[cfg(windows)]
const PRINT: u32 = 0x2c;
#[cfg(not(windows))]
const PRINT: u32 = 0xff61;
#[cfg(windows)]
const KEY_S: u32 = 0x53;
#[cfg(not(windows))]
const KEY_S: u32 = 0x73;

#[cfg(windows)]
const KEY_M: u32 = 0x4d;
#[cfg(not(windows))]
const KEY_M: u32 = 0x6d;

/// `key` is an X11 keysym on Linux and a virtual-key code on Windows; 0 means Off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Hotkey {
    pub mods: u8,
    pub key: u32,
}

impl Default for Hotkey {
    fn default() -> Self {
        Self { mods: 0, key: PRINT }
    }
}

impl<'de> Deserialize<'de> for Hotkey {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Stored {
            /// Index into the fixed list used before shortcuts could be recorded.
            Preset(usize),
            Keys { mods: u8, key: u32 },
        }
        Ok(match Stored::deserialize(d)? {
            Stored::Keys { mods, key } => Self { mods, key },
            Stored::Preset(0) => Self::OFF,
            Stored::Preset(2) => Self { mods: SHIFT, key: PRINT },
            Stored::Preset(3) => Self { mods: CTRL | ALT, key: KEY_S },
            Stored::Preset(4) => Self { mods: SUPER | SHIFT, key: KEY_S },
            Stored::Preset(_) => Self::default(),
        })
    }
}

impl Hotkey {
    pub const OFF: Self = Self { mods: 0, key: 0 };
    /// Mutes the microphone unless another one is recorded.
    pub const MIC: Self = Self { mods: CTRL | ALT, key: KEY_M };

    pub fn is_off(self) -> bool {
        self.key == 0
    }

    pub fn label(self) -> String {
        if self.is_off() {
            return "Off".into();
        }
        let super_name = if cfg!(windows) { "Win" } else { "Super" };
        let mut out = String::new();
        for (bit, name) in [(CTRL, "Ctrl"), (ALT, "Alt"), (SHIFT, "Shift"), (SUPER, super_name)] {
            if self.mods & bit != 0 {
                out.push_str(name);
                out.push_str(" + ");
            }
        }
        out + &key_name(self.key)
    }

    /// True when the shortcut takes over a key needed for ordinary typing.
    pub fn blocks_typing(self) -> bool {
        let name = key_name(self.key);
        !self.is_off()
            && self.mods & (CTRL | ALT | SUPER) == 0
            && (name.chars().count() == 1
                || matches!(name.as_str(), "Space" | "Enter" | "Backspace" | "Tab"))
    }
}

#[cfg(not(windows))]
fn key_name(key: u32) -> String {
    let name = match key {
        0x20 => "Space",
        0xff08 => "Backspace",
        0xff09 | 0xfe20 => "Tab",
        0xff0d | 0xff8d => "Enter",
        0xff13 => "Pause",
        0xff14 => "Scroll Lock",
        0xff1b => "Esc",
        0xff50 => "Home",
        0xff51 => "Left",
        0xff52 => "Up",
        0xff53 => "Right",
        0xff54 => "Down",
        0xff55 => "Page Up",
        0xff56 => "Page Down",
        0xff57 => "End",
        PRINT => "Print Screen",
        0xff63 => "Insert",
        0xff67 => "Menu",
        0xffff => "Delete",
        0x1008_ff1d => "Calculator",
        0x1008_ff2d => "Screen Lock",
        _ => "",
    };
    if !name.is_empty() {
        return name.into();
    }
    let unicode = match key {
        0x21..=0xff => char::from_u32(key),
        0x0100_0000..=0x0110_ffff => char::from_u32(key - 0x0100_0000),
        _ => None,
    };
    match (unicode, key) {
        (Some(c), _) => c.to_uppercase().collect(),
        (_, 0xffbe..=0xffe0) => format!("F{}", key - 0xffbe + 1),
        _ => format!("Key {key:#x}"),
    }
}

#[cfg(windows)]
fn key_name(key: u32) -> String {
    let name = match key {
        0x08 => "Backspace",
        0x09 => "Tab",
        0x0d => "Enter",
        0x13 => "Pause",
        0x1b => "Esc",
        0x20 => "Space",
        0x21 => "Page Up",
        0x22 => "Page Down",
        0x23 => "End",
        0x24 => "Home",
        0x25 => "Left",
        0x26 => "Up",
        0x27 => "Right",
        0x28 => "Down",
        PRINT => "Print Screen",
        0x2d => "Insert",
        0x2e => "Delete",
        0x5d => "Menu",
        0x91 => "Scroll Lock",
        0xba => ";",
        0xbb => "=",
        0xbc => ",",
        0xbd => "-",
        0xbe => ".",
        0xbf => "/",
        0xc0 => "`",
        0xdb => "[",
        0xdc => "\\",
        0xdd => "]",
        0xde => "'",
        _ => "",
    };
    match key {
        _ if !name.is_empty() => name.into(),
        0x30..=0x39 | 0x41..=0x5a => char::from(key as u8).to_string(),
        0x60..=0x69 => format!("Numpad {}", key - 0x60),
        0x70..=0x87 => format!("F{}", key - 0x70 + 1),
        _ => format!("Key {key:#x}"),
    }
}

/// Listens for the next key press. Dropping it stops listening and frees the keyboard.
pub struct Recorder {
    rx: mpsc::Receiver<Option<Hotkey>>,
    cancel: Arc<AtomicBool>,
}

impl Recorder {
    pub const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(8);

    pub fn start(ctx: &egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (ctx, stop) = (ctx.clone(), Arc::clone(&cancel));
        std::thread::spawn(move || {
            let _ = tx.send(super::desktop::record_key(&stop));
            ctx.request_repaint();
        });
        Self { rx, cancel }
    }

    /// `None` while waiting, `Some(None)` when cancelled or timed out.
    pub fn poll(&self) -> Option<Option<Hotkey>> {
        match self.rx.try_recv() {
            Ok(result) => Some(result),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(None),
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_preset_numbers_become_the_same_shortcut() {
        let read = |s: &str| serde_json::from_str::<Hotkey>(s).unwrap().label();
        assert_eq!(read("0"), "Off");
        assert_eq!(read("1"), "Print Screen");
        assert_eq!(read("2"), "Shift + Print Screen");
        assert_eq!(read("3"), "Ctrl + Alt + S");
        assert!(read("4").starts_with("Shift + ") && read("4").ends_with(" + S"));
    }

    #[test]
    fn recorded_shortcuts_survive_saving() {
        for hk in [Hotkey::OFF, Hotkey { mods: CTRL | SUPER, key: KEY_S }] {
            let json = serde_json::to_string(&hk).unwrap();
            assert_eq!(serde_json::from_str::<Hotkey>(&json).unwrap(), hk);
        }
    }

    #[test]
    fn warns_only_when_a_typing_key_is_taken() {
        assert!(Hotkey { mods: 0, key: KEY_S }.blocks_typing());
        assert!(Hotkey { mods: SHIFT, key: KEY_S }.blocks_typing());
        assert!(!Hotkey { mods: CTRL, key: KEY_S }.blocks_typing());
        assert!(!Hotkey::default().blocks_typing());
        assert!(!Hotkey::OFF.blocks_typing());
    }
}
