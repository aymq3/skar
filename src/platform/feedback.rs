use std::sync::mpsc::{self, SyncSender};
use std::sync::OnceLock;
use std::thread;
use std::time::Duration;
use windows::core::PCWSTR;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows::Win32::UI::Input::XboxController::{XInputSetState, XINPUT_VIBRATION};

static CLICK: &[u8] = include_bytes!("../../assets/sounds/confirm.wav");
static WORKER: OnceLock<Option<SyncSender<()>>> = OnceLock::new();

pub fn play(sound: bool, haptics: bool) {
    if sound {
        // The embedded WAV lives for the whole process while winmm plays it asynchronously.
        unsafe {
            let _ = PlaySoundW(
                PCWSTR(CLICK.as_ptr().cast()),
                HMODULE::default(),
                SND_ASYNC | SND_MEMORY | SND_NODEFAULT,
            );
        }
    }
    if haptics {
        if let Some(worker) = WORKER.get_or_init(start_haptic_worker) {
            let _ = worker.try_send(());
        }
    }
}

fn start_haptic_worker() -> Option<SyncSender<()>> {
    let (tx, rx) = mpsc::sync_channel(1);
    thread::Builder::new()
        .name("skar-haptics".into())
        .spawn(move || {
            while rx.recv().is_ok() {
                let pulse = XINPUT_VIBRATION {
                    wLeftMotorSpeed: 0,
                    wRightMotorSpeed: 10_000,
                };
                if let Some(controller) =
                    (0..4).find(|&id| unsafe { XInputSetState(id, &pulse) == 0 })
                {
                    thread::sleep(Duration::from_millis(38));
                    unsafe {
                        let _ = XInputSetState(controller, &XINPUT_VIBRATION::default());
                    }
                }
            }
        })
        .ok()?;
    Some(tx)
}
