//! Real audio levels for the collapsed notch's visualizer.
//!
//! Captures what the speakers are playing (the default output's monitor through `parec` on Linux,
//! WASAPI loopback on Windows) and reduces it to a few frequency bands. Capture only runs while
//! something is drawing the levels.

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use std::ops::Range;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};

pub const BARS: usize = 4;

/// Band edges in Hz, with a boost in dB because music gets quieter as pitch rises.
const BANDS: [(f32, f32, f32); BARS] = [
    (40.0, 160.0, 0.0),
    (160.0, 600.0, 4.0),
    (600.0, 2400.0, 9.0),
    (2400.0, 9000.0, 15.0),
];
/// How far below the recent loudest band a bar reaches the bottom.
const RANGE_DB: f32 = 30.0;
/// Quiet passages are scaled up only this far, so near-silence stays flat.
const MIN_PEAK_DB: f32 = -45.0;

/// Capture stops this long after the last frame that drew the levels.
const IDLE_AFTER: Duration = Duration::from_millis(1500);
/// Silence for this long may mean the default output changed, so capture reconnects.
const RECONNECT_AFTER: Duration = Duration::from_secs(5);
const RETRY_AFTER: Duration = Duration::from_secs(10);

static LEVELS: [AtomicU32; BARS] = [const { AtomicU32::new(0) }; BARS];
static LAST_WANTED: Mutex<Option<Instant>> = Mutex::new(None);
static CAPTURING: AtomicBool = AtomicBool::new(false);
static WORKER: OnceLock<Thread> = OnceLock::new();

/// Current level of each band, low to high, from 0 to 1. Calling this keeps capture running.
pub fn levels() -> [f32; BARS] {
    if let Ok(mut wanted) = LAST_WANTED.lock() {
        *wanted = Some(Instant::now());
    }
    if !CAPTURING.load(Ordering::Acquire) {
        if let Some(worker) = WORKER.get() {
            worker.unpark();
        }
    }
    std::array::from_fn(|i| f32::from_bits(LEVELS[i].load(Ordering::Relaxed)))
}

fn wanted() -> bool {
    LAST_WANTED
        .lock()
        .is_ok_and(|w| w.is_some_and(|at| at.elapsed() < IDLE_AFTER))
}

fn publish(levels: [f32; BARS]) {
    for (slot, level) in LEVELS.iter().zip(levels) {
        slot.store(level.to_bits(), Ordering::Relaxed);
    }
}

pub fn spawn_spectrum_service() {
    thread::Builder::new()
        .name("spectrum".into())
        .spawn(|| {
            let _ = WORKER.set(thread::current());
            let mut logged_error = false;
            loop {
                while !wanted() {
                    CAPTURING.store(false, Ordering::Release);
                    thread::park();
                }
                CAPTURING.store(true, Ordering::Release);
                let result = capture::run(None, &wanted, &publish);
                publish([0.0; BARS]);
                match result {
                    Ok(()) => logged_error = false,
                    Err(error) => {
                        if !logged_error {
                            #[cfg(target_os = "linux")]
                            let error = error.kind();
                            crate::services::log::error(format!(
                                "spectrum: audio capture failed: {error:?}"
                            ));
                            logged_error = true;
                        }
                        thread::sleep(RETRY_AFTER);
                    }
                }
            }
        })
        .ok();
}

struct Analyzer {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    bins: [Range<usize>; BARS],
    /// The latest samples; analysed whenever it is full, then half is dropped.
    samples: Vec<f32>,
    buf: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    hop_secs: f32,
    peak_db: f32,
    levels: [f32; BARS],
    last_sound: Instant,
}

impl Analyzer {
    fn new(rate: u32) -> Self {
        // About 43 ms of sound at any rate: enough to tell bass notes apart without lagging.
        let size = (rate as usize * 43 / 1000).next_power_of_two().clamp(256, 16384);
        let fft = FftPlanner::new().plan_fft_forward(size);
        let hz_per_bin = rate as f32 / size as f32;
        let bins = BANDS.map(|(low, high, _)| {
            let start = ((low / hz_per_bin).round() as usize).clamp(1, size / 2 - 1);
            let end = ((high / hz_per_bin).round() as usize).clamp(start + 1, size / 2);
            start..end
        });
        Self {
            window: (0..size)
                .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / size as f32).cos())
                .collect(),
            scratch: vec![Complex::default(); fft.get_inplace_scratch_len()],
            buf: Vec::with_capacity(size),
            samples: Vec::with_capacity(size),
            hop_secs: (size / 2) as f32 / rate as f32,
            fft,
            bins,
            peak_db: MIN_PEAK_DB,
            levels: [0.0; BARS],
            last_sound: Instant::now(),
        }
    }

    /// Adds mono samples and returns the new levels once there are enough of them.
    fn push(&mut self, samples: impl Iterator<Item = f32>) -> Option<[f32; BARS]> {
        let size = self.window.len();
        let mut updated = false;
        for sample in samples {
            let sample = if sample.is_finite() { sample } else { 0.0 };
            if sample.abs() > 1e-5 {
                self.last_sound = Instant::now();
            }
            self.samples.push(sample);
            if self.samples.len() == size {
                self.analyze();
                self.samples.drain(..size / 2);
                updated = true;
            }
        }
        updated.then_some(self.levels)
    }

    fn analyze(&mut self) {
        self.buf.clear();
        self.buf.extend(
            self.samples
                .iter()
                .zip(&self.window)
                .map(|(s, w)| Complex::new(s * w, 0.0)),
        );
        self.fft
            .process_with_scratch(&mut self.buf, &mut self.scratch);
        let scale = 4.0 / self.window.len() as f32;
        let db: [f32; BARS] = std::array::from_fn(|i| {
            let power: f32 = self.buf[self.bins[i].clone()]
                .iter()
                .map(|c| c.norm_sqr() * scale * scale)
                .sum();
            10.0 * power.max(1e-12).log10() + BANDS[i].2
        });
        let loudest = db.iter().copied().fold(f32::MIN, f32::max);
        self.peak_db = (self.peak_db - 4.0 * self.hop_secs)
            .max(loudest)
            .max(MIN_PEAK_DB);
        // Rise fast, fall slower.
        let attack = 1.0 - (-self.hop_secs / 0.02).exp();
        let release = 1.0 - (-self.hop_secs / 0.11).exp();
        for (level, db) in self.levels.iter_mut().zip(db) {
            let target = (1.0 + (db - self.peak_db) / RANGE_DB).clamp(0.0, 1.0);
            let k = if target > *level { attack } else { release };
            *level += (target - *level) * k;
            if *level < 0.005 {
                *level = 0.0;
            }
        }
    }

    fn should_reconnect(&self) -> bool {
        self.last_sound.elapsed() > RECONNECT_AFTER
    }
}

#[cfg(target_os = "linux")]
mod capture {
    use super::*;
    use std::io::{self, Read};
    use std::os::fd::AsRawFd;
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command, Stdio};

    const RATE: u32 = 24_000;

    struct Recorder(Child);

    impl Drop for Recorder {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// Captures until `wanted` says stop or the output has been silent for a while.
    pub fn run(
        device: Option<&str>,
        wanted: &dyn Fn() -> bool,
        publish: &dyn Fn([f32; BARS]),
    ) -> io::Result<()> {
        let mut command = Command::new("parec");
        command
            .arg(format!("--device={}", device.unwrap_or("@DEFAULT_MONITOR@")))
            .arg(format!("--rate={RATE}"))
            .args(["--format=float32le", "--channels=1", "--latency-msec=30"])
            .args(["--client-name=Skar", "--stream-name=Visualizer"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        // Without this, parec outlives Skar whenever it has no sound to write.
        // SAFETY: prctl is async-signal-safe and only affects the new process.
        unsafe {
            command.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                Ok(())
            });
        }
        let mut child = command.spawn()?;
        let mut out = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let _recorder = Recorder(child);

        let mut analyzer = Analyzer::new(RATE);
        let mut chunk = [0u8; 4096];
        let mut filled = 0;
        while wanted() && !analyzer.should_reconnect() {
            let mut fd = libc::pollfd {
                fd: out.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: `fd` is one valid pollfd for a pipe this function owns.
            if unsafe { libc::poll(&mut fd, 1, 200) } <= 0 {
                // A suspended output sends nothing at all.
                publish([0.0; BARS]);
                continue;
            }
            let n = out.read(&mut chunk[filled..])?;
            if n == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            filled += n;
            let whole = filled - filled % 4;
            let samples = chunk[..whole]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|bytes| f32::from_le_bytes(*bytes));
            if let Some(levels) = analyzer.push(samples) {
                publish(levels);
            }
            chunk.copy_within(whole..filled, 0);
            filled -= whole;
        }
        Ok(())
    }
}

#[cfg(target_os = "windows")]
mod capture {
    use super::*;
    use windows::core::{Error, Result};
    use windows::Win32::Foundation::E_NOTIMPL;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator,
        MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_LOOPBACK,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED,
    };

    /// Captures until `wanted` says stop or the output has been silent for a while.
    pub fn run(
        _device: Option<&str>,
        wanted: &dyn Fn() -> bool,
        publish: &dyn Fn([f32; BARS]),
    ) -> Result<()> {
        // SAFETY: COM is initialised on this thread for as long as `loopback` uses it.
        unsafe {
            let initialized = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            let result = loopback(wanted, publish);
            if initialized {
                CoUninitialize();
            }
            result
        }
    }

    unsafe fn loopback(wanted: &dyn Fn() -> bool, publish: &dyn Fn([f32; BARS])) -> Result<()> {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let format = client.GetMixFormat()?;
        let (rate, channels, bits) = (
            (*format).nSamplesPerSec,
            (*format).nChannels as usize,
            (*format).wBitsPerSample,
        );
        // 200 ms buffer, in 100 ns units.
        let started = client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK,
            2_000_000,
            0,
            format,
            None,
        );
        CoTaskMemFree(Some(format as *const _));
        started?;
        // The shared mix format is 32-bit float on every supported Windows version.
        if bits != 32 || channels == 0 {
            return Err(Error::from_hresult(E_NOTIMPL));
        }
        let reader: IAudioCaptureClient = client.GetService()?;
        client.Start()?;

        let mut analyzer = Analyzer::new(rate);
        let mut last_packet = Instant::now();
        while wanted() && !analyzer.should_reconnect() {
            while reader.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
                reader.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                let levels = if silent || data.is_null() {
                    analyzer.push(std::iter::repeat_n(0.0, frames as usize))
                } else {
                    let samples =
                        std::slice::from_raw_parts(data as *const f32, frames as usize * channels);
                    analyzer.push(
                        samples
                            .chunks_exact(channels)
                            .map(|frame| frame.iter().sum::<f32>() / channels as f32),
                    )
                };
                reader.ReleaseBuffer(frames)?;
                last_packet = Instant::now();
                if let Some(levels) = levels {
                    publish(levels);
                }
            }
            // Loopback sends no packets at all while nothing is playing.
            if last_packet.elapsed() > Duration::from_millis(200) {
                publish([0.0; BARS]);
            }
            thread::sleep(Duration::from_millis(20));
        }
        let _ = client.Stop();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settle(rate: u32, sample: impl Fn(f32) -> f32) -> [f32; BARS] {
        let mut analyzer = Analyzer::new(rate);
        analyzer
            .push((0..rate).map(|i| sample(i as f32 / rate as f32)))
            .unwrap()
    }

    fn tone(hz: f32, amplitude: f32) -> impl Fn(f32) -> f32 {
        move |t| (std::f32::consts::TAU * hz * t).sin() * amplitude
    }

    #[test]
    fn each_tone_moves_its_own_bar() {
        for rate in [24_000, 44_100, 48_000, 96_000] {
            for (bar, hz) in [90.0, 300.0, 1200.0, 5000.0].into_iter().enumerate() {
                let levels = settle(rate, tone(hz, 0.3));
                assert!(levels[bar] > 0.95, "{hz} Hz at {rate}: {levels:?}");
                for (other, level) in levels.iter().enumerate() {
                    assert!(other == bar || *level < 0.2, "{hz} Hz at {rate}: {levels:?}");
                }
            }
        }
    }

    #[test]
    fn silence_is_flat_and_quiet_music_still_moves() {
        assert_eq!(settle(24_000, |_| 0.0), [0.0; BARS]);
        assert!(settle(24_000, tone(300.0, 0.00005))[1] < 0.05);
        assert!(settle(24_000, tone(300.0, 0.01))[1] > 0.8);
    }

    #[test]
    fn bars_fall_back_to_flat_when_the_sound_stops() {
        let mut analyzer = Analyzer::new(24_000);
        analyzer.push((0..24_000).map(|i| tone(300.0, 0.5)(i as f32 / 24_000.0)));
        assert_eq!(
            analyzer.push(std::iter::repeat_n(0.0, 24_000)),
            Some([0.0; BARS])
        );
    }

    /// Prints live levels for five seconds. Set `SKAR_TEST_SOURCE` to capture another source:
    /// `cargo test watch_real_audio -- --ignored --nocapture`
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore]
    fn watch_real_audio() {
        let source = std::env::var("SKAR_TEST_SOURCE").ok();
        let start = Instant::now();
        let last = std::cell::Cell::new(None::<Instant>);
        capture::run(
            source.as_deref(),
            &|| start.elapsed() < Duration::from_secs(5),
            &|levels| {
                if last.get().is_none_or(|at| at.elapsed() > Duration::from_millis(200)) {
                    last.set(Some(Instant::now()));
                    println!("{:.1}s {levels:.2?}", start.elapsed().as_secs_f32());
                }
            },
        )
        .unwrap();
    }
}
