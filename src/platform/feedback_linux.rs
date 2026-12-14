//! Linux feedback: plays the bundled confirm chime through PipeWire, PulseAudio or ALSA,
//! and pulses the first gamepad that supports force-feedback rumble (evdev).
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, SyncSender};
use std::sync::OnceLock;
use std::thread;

static CLICK: &[u8] = include_bytes!("../../assets/sounds/confirm.wav");
static WORKER: OnceLock<Option<SyncSender<()>>> = OnceLock::new();
static HAPTICS: OnceLock<Option<SyncSender<()>>> = OnceLock::new();

pub fn play(sound: bool, haptics: bool) {
    if sound {
        if let Some(worker) = WORKER.get_or_init(start_worker) {
            // Drop the request if a chime is already playing.
            let _ = worker.try_send(());
        }
    }
    if haptics {
        if let Some(worker) = HAPTICS.get_or_init(start_haptic_worker) {
            let _ = worker.try_send(());
        }
    }
}

/// `struct ff_effect` from linux/input.h (48 bytes on 64-bit targets).
#[repr(C)]
#[derive(Default)]
struct FfEffect {
    kind: u16,
    id: i16,
    direction: u16,
    trigger_button: u16,
    trigger_interval: u16,
    replay_length: u16,
    replay_delay: u16,
    _pad: u16,
    strong_magnitude: u16,
    weak_magnitude: u16,
    _rest: [u64; 3],
}

/// `struct input_event` used to start a stored effect.
#[repr(C)]
struct InputEvent {
    time: libc::timeval,
    kind: u16,
    code: u16,
    value: i32,
}

const EV_FF: u16 = 0x15;
const FF_RUMBLE: u16 = 0x50;
const EVIOCSFF: u64 = (1 << 30) | ((std::mem::size_of::<FfEffect>() as u64) << 16) | (0x45 << 8) | 0x80;
const EVIOCRMFF: u64 = (1 << 30) | (4 << 16) | (0x45 << 8) | 0x81;

/// Whether a sysfs `capabilities/ff` bitmask (space-separated hex words, most significant
/// first) includes FF_RUMBLE.
fn supports_rumble(mask: &str) -> bool {
    let bit = FF_RUMBLE as usize;
    let words: Vec<&str> = mask.split_whitespace().collect();
    let Some(word) = words.len().checked_sub(1 + bit / 64).and_then(|i| words.get(i)) else {
        return false;
    };
    u64::from_str_radix(word, 16).is_ok_and(|w| w & (1 << (bit % 64)) != 0)
}

fn rumble_device() -> Option<PathBuf> {
    let mut entries: Vec<_> = std::fs::read_dir("/sys/class/input").ok()?.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    entries.into_iter().find_map(|e| {
        let name = e.file_name().into_string().ok()?;
        let mask = std::fs::read_to_string(e.path().join("device/capabilities/ff")).ok()?;
        (name.starts_with("event") && supports_rumble(&mask)).then(|| PathBuf::from("/dev/input").join(name))
    })
}

/// A short 38 ms pulse on the high-frequency motor, matching the Windows XInput pulse.
fn pulse(path: &std::path::Path) -> Option<()> {
    use std::io::Write;
    use std::os::fd::AsRawFd;
    let mut file = std::fs::OpenOptions::new().read(true).write(true).open(path).ok()?;
    let mut effect = FfEffect {
        kind: FF_RUMBLE,
        id: -1,
        replay_length: 38,
        weak_magnitude: 10_000,
        ..Default::default()
    };
    // SAFETY: `effect` matches the kernel's ff_effect layout and outlives the call.
    if unsafe { libc::ioctl(file.as_raw_fd(), EVIOCSFF as _, &mut effect) } < 0 {
        return None;
    }
    let event = InputEvent {
        time: libc::timeval { tv_sec: 0, tv_usec: 0 },
        kind: EV_FF,
        code: effect.id as u16,
        value: 1,
    };
    // SAFETY: InputEvent is plain old data with the kernel's input_event layout.
    let bytes = unsafe {
        std::slice::from_raw_parts((&event as *const InputEvent).cast::<u8>(), std::mem::size_of::<InputEvent>())
    };
    let _ = file.write_all(bytes);
    thread::sleep(std::time::Duration::from_millis(60));
    // SAFETY: removes the effect uploaded above by id.
    unsafe { libc::ioctl(file.as_raw_fd(), EVIOCRMFF as _, effect.id as libc::c_int) };
    Some(())
}

fn start_haptic_worker() -> Option<SyncSender<()>> {
    let (tx, rx) = mpsc::sync_channel(1);
    thread::Builder::new()
        .name("skar-haptics".into())
        .spawn(move || {
            while rx.recv().is_ok() {
                if let Some(device) = rumble_device() {
                    let _ = pulse(&device);
                }
            }
        })
        .ok()?;
    Some(tx)
}

fn sound_file() -> Option<PathBuf> {
    let dir = dirs::cache_dir()?.join("skar");
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join("confirm.wav");
    if std::fs::metadata(&path).map(|m| m.len()).ok() != Some(CLICK.len() as u64) {
        std::fs::write(&path, CLICK).ok()?;
    }
    Some(path)
}

fn start_worker() -> Option<SyncSender<()>> {
    let path = sound_file()?;
    let (tx, rx) = mpsc::sync_channel(1);
    thread::Builder::new()
        .name("skar-sounds".into())
        .spawn(move || {
            while rx.recv().is_ok() {
                for player in ["pw-play", "paplay", "aplay"] {
                    let mut cmd = Command::new(player);
                    if player == "aplay" {
                        cmd.arg("-q");
                    }
                    let played = cmd
                        .arg(&path)
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .status()
                        .is_ok_and(|s| s.success());
                    if played {
                        break;
                    }
                }
            }
        })
        .ok()?;
    Some(tx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_kernel_layouts() {
        assert_eq!(std::mem::size_of::<FfEffect>(), 48);
        assert_eq!(std::mem::size_of::<InputEvent>(), 24);
        assert_eq!(EVIOCSFF, 0x4030_4580);
    }

    #[test]
    fn reads_rumble_capability() {
        // Typical Xbox pad: rumble, periodic, sine, gain.
        assert!(supports_rumble("107030000 0"));
        assert!(supports_rumble("10000 0"));
        assert!(!supports_rumble("0"));
        assert!(!supports_rumble("1 0"));
    }
}
