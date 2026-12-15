//! Feed a single clocked stereo stream to ffmpeg. Closing stdin ends the
//! shorter input, including when loopback is completely silent.
use std::{
    io::Write,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    process::Child,
    sync::mpsc,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::HANDLE,
    Media::Audio::*,
    System::{Com::*, JobObjects::*, Performance::*},
};

pub(super) struct Capture {
    _job: OwnedHandle,
    stop: Option<mpsc::Sender<()>>,
}

impl Capture {
    pub(super) fn attach(child: &mut Child, system: bool, mic: bool) -> Result<Self, String> {
        let job = unsafe {
            let raw = CreateJobObjectW(None, None).map_err(|e| e.to_string())?;
            let owned = OwnedHandle::from_raw_handle(raw.0);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                raw,
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of_val(&limits) as u32,
            )
            .and_then(|_| AssignProcessToJobObject(raw, HANDLE(child.as_raw_handle())))
            .map_err(|e| e.to_string())?;
            owned
        };
        let mut capture = Self {
            _job: job,
            stop: None,
        };
        if system || mic {
            let pipe = child.stdin.take().ok_or("No audio pipe")?;
            let (stop, rx) = mpsc::channel();
            let (ready, started) = mpsc::channel();
            std::thread::Builder::new()
                .name("record-audio".into())
                .spawn(move || unsafe {
                    let initialized = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
                    match open(system, mic) {
                        Ok(inputs) => {
                            if ready.send(Ok(())).is_ok() {
                                if let Err(e) = pump(inputs, pipe, rx) {
                                    crate::services::log::error(format!(
                                        "Recording audio stopped: {e}"
                                    ));
                                }
                            }
                        }
                        Err(e) => {
                            let _ = ready
                                .send(Err(format!("Check audio devices and permissions ({e})")));
                        }
                    }
                    if initialized {
                        CoUninitialize();
                    }
                })
                .map_err(|e| e.to_string())?;
            started
                .recv_timeout(Duration::from_secs(5))
                .map_err(|_| "Audio startup timed out")??;
            capture.stop = Some(stop);
        }
        Ok(capture)
    }
    pub(super) fn stop(&mut self) {
        self.stop.take();
    }
}

struct Input {
    reader: IAudioCaptureClient,
    _client: IAudioClient,
}

unsafe fn open(system: bool, mic: bool) -> windows::core::Result<Vec<Input>> {
    let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let mut inputs = vec![];
    for (enabled, flow, flags) in [
        (system, eRender, AUDCLNT_STREAMFLAGS_LOOPBACK),
        (mic, eCapture, 0),
    ] {
        if !enabled {
            continue;
        }
        let device = enumerator.GetDefaultAudioEndpoint(flow, eConsole)?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 2,
            nSamplesPerSec: 48000,
            nAvgBytesPerSec: 192000,
            nBlockAlign: 4,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            flags | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            2_000_000,
            0,
            &format,
            None,
        )?;
        let reader = client.GetService()?;
        client.Start()?;
        inputs.push(Input {
            reader,
            _client: client,
        });
    }
    Ok(inputs)
}

// WASAPI packet timestamps are QPC in 100 ns units, including across silent gaps.
fn mix(buffer: &mut [i32], offset: i64, samples: &[i16]) {
    let skip = (-offset).max(0) as usize * 2;
    let start = offset.max(0) as usize * 2;
    for (dst, src) in buffer.iter_mut().skip(start).zip(samples.iter().skip(skip)) {
        *dst += i32::from(*src);
    }
}

unsafe fn pump(
    inputs: Vec<Input>,
    mut pipe: impl Write,
    stop: mpsc::Receiver<()>,
) -> Result<(), Box<dyn std::error::Error>> {
    let (mut ticks, mut frequency) = (0, 0);
    QueryPerformanceFrequency(&mut frequency)?;
    QueryPerformanceCounter(&mut ticks)?;
    let origin = (ticks as i128 * 10_000_000 / frequency as i128) as i64;
    let started = Instant::now();
    let mut written = 0i64;
    let mut pending = vec![0i32; 48000];
    let mut pcm = Vec::new();
    loop {
        let finishing = !matches!(
            stop.recv_timeout(Duration::from_millis(10)),
            Err(mpsc::RecvTimeoutError::Timeout)
        );
        let elapsed = (started.elapsed().as_micros() * 48 / 1000) as i64;
        // Leave 80 ms for the two independent endpoint buffers to arrive.
        let target = if finishing { elapsed } else { elapsed - 3840 };
        for input in &inputs {
            let reader = &input.reader;
            while reader.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags, mut timestamp) =
                    (std::ptr::null_mut(), 0, 0, 0);
                reader.GetBuffer(
                    &mut data,
                    &mut frames,
                    &mut flags,
                    None,
                    Some(&mut timestamp),
                )?;
                if !data.is_null() && flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 == 0 {
                    let frame = if flags & AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32 != 0
                        || timestamp == 0
                    {
                        elapsed - i64::from(frames)
                    } else {
                        (timestamp as i64 - origin) * 48 / 10000
                    };
                    mix(
                        &mut pending,
                        frame - written,
                        std::slice::from_raw_parts(data.cast(), frames as usize * 2),
                    );
                }
                reader.ReleaseBuffer(frames)?;
            }
        }
        while written < target {
            let count = ((target - written) as usize * 2).min(pending.len());
            pcm.clear();
            for value in &pending[..count] {
                pcm.extend_from_slice(&((*value).clamp(-32768, 32767) as i16).to_le_bytes());
            }
            pipe.write_all(&pcm)?;
            pending.copy_within(count.., 0);
            let end = pending.len();
            pending[end - count..].fill(0);
            written += count as i64 / 2;
        }
        if finishing {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires ffmpeg and a Windows audio endpoint"]
    fn windows_live_loopback() {
        use std::process::{Command, Stdio};
        let mut cmd = Command::new("ffmpeg");
        super::super::configure_child_process(&mut cmd);
        // Exercise the real gdigrab and audio arguments on a small crop.
        // Discard encoded frames rather than leaving a desktop recording.
        let options = super::super::Options {
            area: crate::platform::MonitorGeometry {
                x: 0,
                y: 0,
                width: 64,
                height: 64,
            },
            system_sound: true,
            microphone: false,
        };
        let mut args = super::super::build_ffmpeg_args(&options, "", std::path::Path::new("-"));
        args.truncate(args.len() - 3);
        let mut child = cmd
            .args(args)
            .args(["-progress", "pipe:1", "-f", "null", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut capture = Capture::attach(&mut child, true, false).unwrap();
        std::thread::sleep(Duration::from_millis(1600));
        capture.stop();
        for _ in 0..100 {
            if child.try_wait().unwrap().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(child.try_wait().unwrap().is_some());
        let output = child.wait_with_output().unwrap();
        let progress = String::from_utf8_lossy(&output.stdout);
        let micros = progress
            .lines()
            .filter_map(|l| l.strip_prefix("out_time_us=")?.parse::<u64>().ok())
            .max()
            .unwrap();
        println!("Encoded {micros} microseconds");
        assert!(output.status.success() && (1400000..2000000).contains(&micros));
    }

    #[test]
    #[ignore = "requires ffmpeg on PATH"]
    fn windows_live_job_cleanup() {
        use std::process::{Command, Stdio};
        let mut cmd = Command::new("ffmpeg");
        super::super::configure_child_process(&mut cmd);
        let mut child = cmd
            .args([
                "-v",
                "error",
                "-re",
                "-f",
                "lavfi",
                "-i",
                "color=size=64x64:rate=30",
                "-t",
                "10",
                "-f",
                "null",
                "-",
            ])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let capture = Capture::attach(&mut child, false, false).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(child.try_wait().unwrap().is_none());
        let mut member = windows::Win32::Foundation::BOOL::default();
        unsafe {
            IsProcessInJob(
                HANDLE(child.as_raw_handle()),
                HANDLE(capture._job.as_raw_handle()),
                &mut member,
            ).unwrap();
        }
        assert!(member.as_bool());
        // A job close can report exit code 0. Verify the ten-second process
        // actually exits promptly, without writing q or closing its stdin.
        let start = Instant::now();
        drop(capture);
        let status = child.wait().unwrap();
        println!("Job closed in {:?} ({status})", start.elapsed());
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn silence_overlap_and_late_packets() {
        let mut frames = [0; 10];
        mix(&mut frames, 2, &[30000, 12, 1, 2]);
        mix(&mut frames, 2, &[10000, -12]);
        mix(&mut frames, -1, &[1, 2, 3, 4]);
        assert_eq!(frames, [3, 4, 0, 0, 40000, 0, 1, 2, 0, 0]);
    }
}
