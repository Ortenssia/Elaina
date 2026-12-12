use crate::motion::MouthShapeFrame;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

/// Lock-free atomic mouth signal shared between the native audio thread and the 60fps renderer.
#[derive(Debug, Default)]
pub struct AtomicMouthSignal {
    open_bits: AtomicU32,
    form_bits: AtomicU32,
    playing: AtomicBool,
}

impl AtomicMouthSignal {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn publish(&self, open: f32, form: f32) {
        self.open_bits
            .store(open.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        self.form_bits
            .store(form.clamp(-1.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn reset(&self) {
        self.open_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
        self.form_bits.store(0.0f32.to_bits(), Ordering::Relaxed);
        self.playing.store(false, Ordering::Relaxed);
    }

    pub fn read(&self) -> MouthShapeFrame {
        MouthShapeFrame {
            open: f32::from_bits(self.open_bits.load(Ordering::Relaxed)),
            form: f32::from_bits(self.form_bits.load(Ordering::Relaxed)),
        }
    }

    pub fn is_playing(&self) -> bool {
        self.playing.load(Ordering::Relaxed)
    }
}

#[derive(Debug, Clone)]
pub struct DecodedWav {
    pub sample_rate: u32,
    pub channels: u16,
    pub bits_per_sample: u16,
    pub raw_pcm: Vec<u8>,
    /// Mono normalized `[-1.0, 1.0]` samples for lip-sync envelope extraction.
    pub mono_f32: Vec<f32>,
}

/// Parse a standard PCM16 / PCM8 / IEEE-Float32 RIFF WAVE byte slice.
pub fn parse_wav_bytes(data: &[u8]) -> Result<DecodedWav, String> {
    if data.len() < 44 || &data[0..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        return Err("invalid WAV header".into());
    }
    let mut offset = 12usize;
    let mut audio_format = 0u16;
    let mut channels = 0u16;
    let mut sample_rate = 0u32;
    let mut bits_per_sample = 0u16;
    let mut raw_pcm: Option<&[u8]> = None;

    while offset + 8 <= data.len() {
        let id = &data[offset..offset + 4];
        let size = u32::from_le_bytes(data[offset + 4..offset + 8].try_into().unwrap()) as usize;
        let payload_start = offset + 8;
        let payload_end = (payload_start + size).min(data.len());
        let chunk = &data[payload_start..payload_end];

        if id == b"fmt " && chunk.len() >= 16 {
            audio_format = u16::from_le_bytes([chunk[0], chunk[1]]);
            channels = u16::from_le_bytes([chunk[2], chunk[3]]);
            sample_rate = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
            bits_per_sample = u16::from_le_bytes([chunk[14], chunk[15]]);
        } else if id == b"data" {
            raw_pcm = Some(chunk);
        }
        offset = payload_start + size + (size & 1);
    }

    let pcm = raw_pcm.ok_or("WAV missing data chunk")?;
    if channels == 0 || sample_rate == 0 {
        return Err("WAV missing valid fmt chunk".into());
    }

    let mono_f32 = match (audio_format, bits_per_sample) {
        (1, 16) => {
            let stride = channels as usize * 2;
            let frames = pcm.len() / stride;
            let mut mono = Vec::with_capacity(frames);
            for f in 0..frames {
                let mut sum = 0.0f32;
                for c in 0..channels as usize {
                    let i = f * stride + c * 2;
                    sum += i16::from_le_bytes([pcm[i], pcm[i + 1]]) as f32 / 32768.0;
                }
                mono.push(sum / channels as f32);
            }
            mono
        }
        (3, 32) => {
            let stride = channels as usize * 4;
            let frames = pcm.len() / stride;
            let mut mono = Vec::with_capacity(frames);
            for f in 0..frames {
                let mut sum = 0.0f32;
                for c in 0..channels as usize {
                    let i = f * stride + c * 4;
                    sum += f32::from_le_bytes([pcm[i], pcm[i + 1], pcm[i + 2], pcm[i + 3]]);
                }
                mono.push((sum / channels as f32).clamp(-1.0, 1.0));
            }
            mono
        }
        (1, 8) => {
            let stride = channels as usize;
            let frames = pcm.len() / stride;
            let mut mono = Vec::with_capacity(frames);
            for f in 0..frames {
                let mut sum = 0.0f32;
                for c in 0..channels as usize {
                    sum += (pcm[f * stride + c] as f32 - 128.0) / 128.0;
                }
                mono.push(sum / channels as f32);
            }
            mono
        }
        _ => {
            return Err(format!(
                "unsupported WAV format={audio_format} bits={bits_per_sample}"
            ))
        }
    };

    Ok(DecodedWav {
        sample_rate,
        channels,
        bits_per_sample,
        raw_pcm: pcm.to_vec(),
        mono_f32,
    })
}

/// Pre-extracted fixed-cadence lip-sync curve `(open, form)` for zero-IPC native playback sync.
#[derive(Debug, Clone)]
pub struct LipSyncTimeline {
    pub frames: Vec<MouthShapeFrame>,
    pub frame_ms: u32,
    pub duration_sec: f32,
}

impl LipSyncTimeline {
    /// Sample the timeline at `elapsed_sec` using linear interpolation between adjacent frames.
    /// Returns `None` once the clip has elapsed (with a tiny 40ms tail grace).
    pub fn sample(&self, elapsed_sec: f32) -> Option<MouthShapeFrame> {
        if self.frames.is_empty() || elapsed_sec < 0.0 || elapsed_sec > self.duration_sec + 0.04 {
            return None;
        }
        let step_sec = (self.frame_ms.max(5) as f32) / 1000.0;
        let f_pos = elapsed_sec / step_sec;
        let idx = f_pos.floor() as usize;
        if idx >= self.frames.len() {
            return Some(MouthShapeFrame { open: 0.0, form: 0.0 });
        }
        let cur = self.frames[idx];
        let next = self
            .frames
            .get(idx + 1)
            .copied()
            .unwrap_or(MouthShapeFrame { open: 0.0, form: 0.0 });
        let frac = (f_pos - idx as f32).clamp(0.0, 1.0);
        let open = cur.open + (next.open - cur.open) * frac;
        let form = if open <= 0.02 {
            0.0
        } else {
            cur.form + (next.form - cur.form) * frac
        };
        Some(MouthShapeFrame { open, form })
    }
}

/// Extract a windowed lip-sync curve `(open, form)` from mono PCM samples:
/// - `open`: RMS amplitude mapped to `[0, 1]`
/// - `form`: zero-crossing rate heuristic mapped to `[-1, 1]` (low ZCR = rounded `o/u`, high ZCR = wide `i/e`)
pub fn extract_lip_sync_frames(mono: &[f32], sample_rate: u32, frame_ms: u32) -> Vec<MouthShapeFrame> {
    let window = ((sample_rate as usize * frame_ms.max(5) as usize) / 1000).max(1);
    let mut frames = Vec::with_capacity(mono.len().div_ceil(window));
    for chunk in mono.chunks(window) {
        let mut sq_sum = 0.0f32;
        let mut crossings = 0usize;
        let mut prev = chunk[0];
        for &s in chunk {
            sq_sum += s * s;
            if (s >= 0.0 && prev < 0.0) || (s < 0.0 && prev >= 0.0) {
                crossings += 1;
            }
            prev = s;
        }
        let rms = (sq_sum / chunk.len() as f32).sqrt();
        let open = ((rms - 0.012) * 4.5).clamp(0.0, 1.0);
        let zcr_hz = (crossings as f32 * sample_rate as f32) / (2.0 * chunk.len() as f32);
        // Typical speech voiced ZCR sits around 300..2600 Hz
        let form = if open <= 0.025 {
            0.0
        } else {
            ((zcr_hz - 1100.0) / 900.0).clamp(-1.0, 1.0)
        };
        frames.push(MouthShapeFrame { open, form });
    }
    frames
}

/// Decode WAV bytes directly to mono f32 samples without copying `raw_pcm`,
/// and build a fixed-cadence `LipSyncTimeline` (e.g. `frame_ms = 16` for ~60 Hz).
pub fn extract_lip_sync_timeline_from_wav_bytes(
    bytes: &[u8],
    frame_ms: u32,
) -> Result<LipSyncTimeline, String> {
    let (sample_rate, mono_f32) = parse_wav_mono_only(bytes)?;
    let frame_ms = frame_ms.max(5);
    let frames = extract_lip_sync_frames(&mono_f32, sample_rate, frame_ms);
    let duration_sec = mono_f32.len() as f32 / sample_rate.max(1) as f32;
    Ok(LipSyncTimeline {
        frames,
        frame_ms,
        duration_sec,
    })
}

fn parse_wav_mono_only(bytes: &[u8]) -> Result<(u32, Vec<f32>), String> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("invalid WAV header (expected RIFF/WAVE)".into());
    }
    let mut pos = 12usize;
    let mut audio_format = 1u16;
    let mut channels = 1u16;
    let mut sample_rate = 24_000u32;
    let mut bits_per_sample = 16u16;
    let mut data_slice: Option<&[u8]> = None;

    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let body_start = pos + 8;
        let body_end = body_start.saturating_add(size).min(bytes.len());
        let body = &bytes[body_start..body_end];
        if id == b"fmt " && body.len() >= 16 {
            audio_format = u16::from_le_bytes([body[0], body[1]]);
            channels = u16::from_le_bytes([body[2], body[3]]).max(1);
            sample_rate = u32::from_le_bytes([body[4], body[5], body[6], body[7]]).max(8000);
            bits_per_sample = u16::from_le_bytes([body[14], body[15]]);
        } else if id == b"data" {
            data_slice = Some(body);
        }
        pos = body_end + (size & 1);
    }

    let pcm = data_slice.ok_or_else(|| "WAV missing data chunk".to_string())?;
    let mono_f32 = match (audio_format, bits_per_sample) {
        (1, 16) => {
            let stride = channels as usize * 2;
            let frames = pcm.len() / stride;
            let mut mono = Vec::with_capacity(frames);
            for f in 0..frames {
                let mut sum = 0.0f32;
                for c in 0..channels as usize {
                    let o = f * stride + c * 2;
                    let s = i16::from_le_bytes([pcm[o], pcm[o + 1]]) as f32 / 32768.0;
                    sum += s;
                }
                mono.push(sum / channels as f32);
            }
            mono
        }
        (3, 32) => {
            let stride = channels as usize * 4;
            let frames = pcm.len() / stride;
            let mut mono = Vec::with_capacity(frames);
            for f in 0..frames {
                let mut sum = 0.0f32;
                for c in 0..channels as usize {
                    let o = f * stride + c * 4;
                    let s = f32::from_le_bytes([pcm[o], pcm[o + 1], pcm[o + 2], pcm[o + 3]]);
                    sum += s;
                }
                mono.push(sum / channels as f32);
            }
            mono
        }
        (1, 8) => {
            let stride = channels as usize;
            let frames = pcm.len() / stride;
            let mut mono = Vec::with_capacity(frames);
            for f in 0..frames {
                let mut sum = 0.0f32;
                for c in 0..channels as usize {
                    sum += (pcm[f * stride + c] as f32 - 128.0) / 128.0;
                }
                mono.push(sum / channels as f32);
            }
            mono
        }
        _ => {
            return Err(format!(
                "unsupported WAV format={audio_format} bits={bits_per_sample}"
            ))
        }
    };
    Ok((sample_rate, mono_f32))
}

/// Read a local WAV file and build a fixed-cadence `LipSyncTimeline`.
pub fn extract_lip_sync_timeline(path: &Path, frame_ms: u32) -> Result<LipSyncTimeline, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    extract_lip_sync_timeline_from_wav_bytes(&bytes, frame_ms)
}

/// Native Windows PCM WAV player that drives `AtomicMouthSignal` in real time via `waveOut`.
pub struct NativeAudioLipSync {
    signal: Arc<AtomicMouthSignal>,
    cancel_flag: Arc<AtomicBool>,
}

impl NativeAudioLipSync {
    pub fn new(signal: Arc<AtomicMouthSignal>) -> Self {
        Self {
            signal,
            cancel_flag: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn stop(&self) {
        self.cancel_flag.store(true, Ordering::SeqCst);
        self.signal.reset();
    }

    pub fn play_wav_file(&mut self, path: &Path) -> Result<(), String> {
        let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let wav = parse_wav_bytes(&bytes)?;
        self.stop();
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel_flag = cancel.clone();
        let signal = self.signal.clone();

        #[cfg(target_os = "windows")]
        {
            std::thread::spawn(move || {
                let _ = play_wav_windows(wav, signal, cancel);
            });
            Ok(())
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (wav, signal, cancel);
            Err("native waveOut playback is Windows-only".into())
        }
    }
}

#[cfg(target_os = "windows")]
fn play_wav_windows(
    wav: DecodedWav,
    signal: Arc<AtomicMouthSignal>,
    cancel: Arc<AtomicBool>,
) -> Result<(), String> {
    use std::time::{Duration, Instant};
    use windows::Win32::Media::Audio::{
        waveOutClose, waveOutOpen, waveOutPrepareHeader, waveOutReset, waveOutUnprepareHeader,
        waveOutWrite, CALLBACK_NULL, HWAVEOUT, WAVEFORMATEX, WAVEHDR, WAVE_FORMAT_PCM,
        WAVE_MAPPER, WHDR_DONE,
    };

    let frames = extract_lip_sync_frames(&wav.mono_f32, wav.sample_rate, 20);
    let block_align = wav.channels * (wav.bits_per_sample / 8);
    let format = WAVEFORMATEX {
        wFormatTag: if wav.bits_per_sample == 32 { 3 } else { WAVE_FORMAT_PCM as u16 },
        nChannels: wav.channels,
        nSamplesPerSec: wav.sample_rate,
        nAvgBytesPerSec: wav.sample_rate * block_align as u32,
        nBlockAlign: block_align,
        wBitsPerSample: wav.bits_per_sample,
        cbSize: 0,
    };

    unsafe {
        let mut hwo = HWAVEOUT::default();
        let rc = waveOutOpen(
            Some(&mut hwo),
            WAVE_MAPPER,
            &format,
            None,
            None,
            CALLBACK_NULL,
        );
        if rc != 0 {
            return Err(format!("waveOutOpen failed: {rc}"));
        }

        let mut pcm = wav.raw_pcm;
        let mut hdr = WAVEHDR {
            lpData: windows::core::PSTR(pcm.as_mut_ptr()),
            dwBufferLength: pcm.len() as u32,
            ..Default::default()
        };
        let hdr_size = std::mem::size_of::<WAVEHDR>() as u32;
        if waveOutPrepareHeader(hwo, &mut hdr, hdr_size) != 0 {
            let _ = waveOutClose(hwo);
            return Err("waveOutPrepareHeader failed".into());
        }

        signal.playing.store(true, Ordering::Relaxed);
        let started = Instant::now();
        if waveOutWrite(hwo, &mut hdr, hdr_size) == 0 {
            while (hdr.dwFlags & WHDR_DONE) == 0 {
                if cancel.load(Ordering::Relaxed) {
                    let _ = waveOutReset(hwo);
                    break;
                }
                let frame_idx = (started.elapsed().as_millis() / 20) as usize;
                if let Some(f) = frames.get(frame_idx) {
                    signal.publish(f.open, f.form);
                } else {
                    signal.publish(0.0, 0.0);
                }
                std::thread::sleep(Duration::from_millis(12));
            }
        }
        let _ = waveOutUnprepareHeader(hwo, &mut hdr, hdr_size);
        let _ = waveOutClose(hwo);
    }
    signal.reset();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_sine_wav(sample_rate: u32, freq_hz: f32, duration_ms: u32) -> Vec<u8> {
        let num_samples = (sample_rate * duration_ms / 1000) as usize;
        let data_bytes = (num_samples * 2) as u32;
        let mut out = Vec::with_capacity(44 + data_bytes as usize);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes()); // PCM
        out.extend_from_slice(&1u16.to_le_bytes()); // mono
        out.extend_from_slice(&sample_rate.to_le_bytes());
        out.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_bytes.to_le_bytes());
        for i in 0..num_samples {
            let t = i as f32 / sample_rate as f32;
            let s = ((t * freq_hz * std::f32::consts::TAU).sin() * 24000.0) as i16;
            out.extend_from_slice(&s.to_le_bytes());
        }
        out
    }

    #[test]
    fn parses_pcm16_wav_and_extracts_lip_sync_envelope() {
        let low = parse_wav_bytes(&make_sine_wav(16_000, 320.0, 100)).expect("low wav");
        let high = parse_wav_bytes(&make_sine_wav(16_000, 2200.0, 100)).expect("high wav");
        let low_frames = extract_lip_sync_frames(&low.mono_f32, low.sample_rate, 20);
        let high_frames = extract_lip_sync_frames(&high.mono_f32, high.sample_rate, 20);
        assert_eq!(low_frames.len(), 5);
        assert!(low_frames[2].open > 0.7);
        assert!(low_frames[2].form < -0.3, "low freq should map to rounded o/u form");
        assert!(high_frames[2].form > 0.3, "high freq should map to wide i/e form");
    }

    #[test]
    fn timeline_60hz_interpolates_and_completes_cleanly() {
        let wav = make_sine_wav(24_000, 1950.0, 160);
        let timeline = extract_lip_sync_timeline_from_wav_bytes(&wav, 16).expect("60hz timeline");
        assert_eq!(timeline.frames.len(), 10);
        assert!((timeline.duration_sec - 0.16).abs() < 0.005);

        let mid = timeline.sample(0.056).expect("mid-clip frame");
        assert!(mid.open > 0.7);
        assert!(mid.form > 0.25, "high freq should retain positive form");

        assert!(timeline.sample(-0.01).is_none());
        assert!(timeline.sample(0.25).is_none(), "expired clip should return None");
    }
}
