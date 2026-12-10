use super::LISTEN_SECONDS;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::core::GUID;
use windows::Win32::Media::Audio::{
    eMultimedia, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator,
    MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR,
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX, WAVEFORMATEXTENSIBLE,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED,
};

const PCM: u16 = 1;
const IEEE_FLOAT: u16 = 3;
const EXTENSIBLE: u16 = 0xfffe;
const PCM_SUBFORMAT: GUID = GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);
const FLOAT_SUBFORMAT: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);

struct ComApartment;

impl Drop for ComApartment {
    fn drop(&mut self) {
        // The worker still owns the apartment and all interfaces have been released.
        unsafe { CoUninitialize() };
    }
}

struct MixFormat(*mut WAVEFORMATEX);

impl Drop for MixFormat {
    fn drop(&mut self) {
        // GetMixFormat transfers ownership of this COM-allocated description.
        unsafe { CoTaskMemFree(Some(self.0.cast())) };
    }
}

#[derive(Clone, Copy)]
enum Encoding {
    Unsigned8,
    Signed16,
    Signed24,
    Signed32,
    Float32,
}

struct Layout {
    channels: usize,
    sample_rate: u32,
    frame_bytes: usize,
    sample_bytes: usize,
    encoding: Encoding,
}

impl Layout {
    unsafe fn from_mix_format(format: &MixFormat) -> Option<Self> {
        let base = *format.0.as_ref()?;
        let wave_type = match base.wFormatTag {
            EXTENSIBLE if base.cbSize >= 22 => {
                let extended = *format.0.cast::<WAVEFORMATEXTENSIBLE>();
                let subformat = extended.SubFormat;
                match subformat {
                    PCM_SUBFORMAT => PCM,
                    FLOAT_SUBFORMAT => IEEE_FLOAT,
                    _ => return None,
                }
            }
            wave_type => wave_type,
        };
        let encoding = match (wave_type, base.wBitsPerSample) {
            (PCM, 8) => Encoding::Unsigned8,
            (PCM, 16) => Encoding::Signed16,
            (PCM, 24) => Encoding::Signed24,
            (PCM, 32) => Encoding::Signed32,
            (IEEE_FLOAT, 32) => Encoding::Float32,
            _ => return None,
        };
        let channels = base.nChannels as usize;
        let frame_bytes = base.nBlockAlign as usize;
        let sample_bytes = base.wBitsPerSample as usize / 8;
        let sample_rate = base.nSamplesPerSec;
        if !(1..=32).contains(&channels)
            || !(8_000..=384_000).contains(&sample_rate)
            || frame_bytes < channels * sample_bytes
        {
            return None;
        }
        Some(Self {
            channels,
            sample_rate,
            frame_bytes,
            sample_bytes,
            encoding,
        })
    }

    fn read_samples(&self, packet: &[u8], samples: &mut Vec<i16>) {
        for frame in packet.chunks_exact(self.frame_bytes) {
            let mut channels = frame[..self.channels * self.sample_bytes]
                .chunks_exact(self.sample_bytes)
                .map(|bytes| decode_sample(self.encoding, bytes));
            let left = channels.next().unwrap_or_default();
            if self.channels == 1 {
                samples.push(left);
                continue;
            }
            let right = channels.next().unwrap_or_default();
            if self.channels == 2 {
                samples.extend([left, right]);
                continue;
            }
            // Preserve stereo and include audio routed to center and surround channels.
            let extra = channels.map(i32::from).sum::<i32>() / (self.channels as i32 - 2);
            samples.extend([
                ((i32::from(left) * 2 + extra) / 3) as i16,
                ((i32::from(right) * 2 + extra) / 3) as i16,
            ]);
        }
    }
}

fn decode_sample(encoding: Encoding, bytes: &[u8]) -> i16 {
    match encoding {
        Encoding::Unsigned8 => (i16::from(bytes[0]) - 128) << 8,
        Encoding::Signed16 => i16::from_le_bytes([bytes[0], bytes[1]]),
        Encoding::Signed24 => i16::from_le_bytes([bytes[1], bytes[2]]),
        Encoding::Signed32 => i16::from_le_bytes([bytes[2], bytes[3]]),
        Encoding::Float32 => {
            let value = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
            (value.clamp(-1.0, 1.0) * i16::MAX as f32) as i16
        }
    }
}

pub fn capture_wav(cancelled: &AtomicBool) -> Result<Vec<u8>, String> {
    // This function runs on a dedicated worker. The COM objects and packet buffers stay
    // on that thread and all reads are completed before the driver's packet is released.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .map_err(|error| audio_error("Could not start Windows audio capture", error))?;
        let _apartment = ComApartment;
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            .map_err(|error| audio_error("Could not find Windows audio devices", error))?;
        let endpoint = devices
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .map_err(|error| audio_error("Choose a default Windows playback device", error))?;
        let client: IAudioClient = endpoint
            .Activate(CLSCTX_ALL, None)
            .map_err(|error| audio_error("Could not open the default playback device", error))?;
        let format = MixFormat(
            client
                .GetMixFormat()
                .map_err(|error| audio_error("Could not read the playback format", error))?,
        );
        let layout = Layout::from_mix_format(&format)
            .ok_or_else(|| "The default playback device uses an unsupported format.".to_owned())?;
        client
            .Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                2_000_000,
                0,
                format.0,
                None,
            )
            .map_err(|error| audio_error("Could not start playback capture", error))?;
        let capture: IAudioCaptureClient = client
            .GetService()
            .map_err(|error| audio_error("Could not open the playback capture stream", error))?;
        client
            .Start()
            .map_err(|error| audio_error("Could not start the playback capture stream", error))?;
        let result = read_packets(&capture, &layout, cancelled);
        let _ = client.Stop();
        result
    }
}

unsafe fn read_packets(
    capture: &IAudioCaptureClient,
    layout: &Layout,
    cancelled: &AtomicBool,
) -> Result<Vec<u8>, String> {
    let channels = layout.channels.min(2);
    let max_frames = layout.sample_rate as usize * LISTEN_SECONDS as usize;
    let max_samples = max_frames * channels;
    let mut samples = Vec::with_capacity(max_samples);
    let deadline = Instant::now() + Duration::from_secs(LISTEN_SECONDS);
    let mut next_frame = None;
    while Instant::now() < deadline && samples.len() < max_samples {
        if cancelled.load(Ordering::Acquire) {
            return Ok(Vec::new());
        }
        let available = capture
            .GetNextPacketSize()
            .map_err(|error| audio_error("The playback device changed or stopped", error))?;
        if available == 0 {
            std::thread::sleep(Duration::from_millis(12));
            continue;
        }
        let mut data = std::ptr::null_mut();
        let mut frames = 0;
        let mut flags = 0;
        let mut device_position = 0;
        capture
            .GetBuffer(
                &mut data,
                &mut frames,
                &mut flags,
                Some(&mut device_position),
                None,
            )
            .map_err(|error| audio_error("Could not read playback audio", error))?;

        if frames == 0 {
            continue;
        }
        if flags & AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32 == 0 {
            if let Some(expected) = next_frame {
                let missing = device_position
                    .saturating_sub(expected)
                    .min(max_frames as u64) as usize;
                let padded = (samples.len() + missing * channels).min(max_samples);
                samples.resize(padded, 0);
            }
            next_frame = Some(device_position.saturating_add(u64::from(frames)));
        } else {
            next_frame = None;
        }
        if data.is_null() || flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
            samples.resize(samples.len() + frames as usize * channels, 0);
        } else {
            let packet = std::slice::from_raw_parts(data, frames as usize * layout.frame_bytes);
            layout.read_samples(packet, &mut samples);
        }
        capture
            .ReleaseBuffer(frames)
            .map_err(|error| audio_error("Could not release the playback capture buffer", error))?;
        samples.truncate(max_samples);
    }

    let meaningful = samples
        .iter()
        .filter(|sample| sample.unsigned_abs() > 40)
        .take(layout.sample_rate as usize / 10)
        .count();
    if meaningful < layout.sample_rate as usize / 10 {
        return Err(
            "No playback audio detected. Play the song through the default output and try again."
                .into(),
        );
    }
    Ok(pcm_wav(&samples, layout.sample_rate, channels as u16))
}

fn pcm_wav(samples: &[i16], rate: u32, channels: u16) -> Vec<u8> {
    let data_len = std::mem::size_of_val(samples) as u32;
    let block_align = channels * 2;
    let mut wav = Vec::with_capacity(44 + data_len as usize);
    wav.extend(b"RIFF");
    wav.extend((36 + data_len).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(PCM.to_le_bytes());
    wav.extend(channels.to_le_bytes());
    wav.extend(rate.to_le_bytes());
    wav.extend((rate * u32::from(block_align)).to_le_bytes());
    wav.extend(block_align.to_le_bytes());
    wav.extend(16u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(data_len.to_le_bytes());
    wav.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
    wav
}

fn audio_error(action: &str, error: windows::core::Error) -> String {
    format!("{action} ({:#010x})", error.code().0 as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pcm_wav_preserves_signed_samples_and_stream_layout() {
        let samples = [-32768, 0, 32767, 1];
        let wav = pcm_wav(&samples, 48_000, 2);
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(&wav[4..8], &44u32.to_le_bytes());
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[22..24], &2u16.to_le_bytes());
        assert_eq!(&wav[24..28], &48_000u32.to_le_bytes());
        assert_eq!(&wav[40..44], &8u32.to_le_bytes());
        assert_eq!(&wav[44..], &[0, 128, 0, 0, 255, 127, 1, 0]);
    }
}
