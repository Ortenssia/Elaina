use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChunkWindow {
    pub total_start: usize,
    pub total_end: usize,
    pub core_start: usize,
    pub core_end: usize,
    pub trim_left: usize,
    pub trim_right: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LipSyncFrame {
    pub time_ms: u32,
    pub rms: f32,
    pub open: f32,
    pub form: f32,
    pub vowel_a: f32,
    pub vowel_i: f32,
    pub vowel_u: f32,
    pub vowel_e: f32,
    pub vowel_o: f32,
}

/// Plan sliding-window chunks matching `Tool/voice/sbv2_v4/export_trt/chunk_vocoder.py`.
pub fn plan_sliding_chunks(
    total_frames: usize,
    core_frames: usize,
    context_frames: usize,
) -> Vec<ChunkWindow> {
    if total_frames == 0 || core_frames == 0 {
        return Vec::new();
    }
    let mut windows = Vec::new();
    let mut core_start = 0usize;
    while core_start < total_frames {
        let core_end = (core_start + core_frames).min(total_frames);
        let total_start = core_start.saturating_sub(context_frames);
        let total_end = (core_end + context_frames).min(total_frames);
        windows.push(ChunkWindow {
            total_start,
            total_end,
            core_start,
            core_end,
            trim_left: core_start - total_start,
            trim_right: total_end - core_end,
        });
        core_start = core_end;
    }
    windows
}

/// Stitch core waveforms (after trimming left/right context frames) using raised-cosine OLA.
pub fn stitch_chunk_waveforms(
    core_chunks: &[&[f32]],
    fade_samples: usize,
) -> Vec<f32> {
    if core_chunks.is_empty() {
        return Vec::new();
    }
    if core_chunks.len() == 1 {
        return core_chunks[0].to_vec();
    }

    let mut out = core_chunks[0].to_vec();
    for chunk in &core_chunks[1..] {
        if chunk.is_empty() {
            continue;
        }
        let overlap = fade_samples.min(out.len()).min(chunk.len());
        if overlap > 0 {
            let tail_start = out.len() - overlap;
            for i in 0..overlap {
                let t = (i + 1) as f32 / (overlap + 1) as f32;
                let w_in = 0.5 * (1.0 - (PI * t).cos());
                let w_out = 1.0 - w_in;
                out[tail_start + i] = out[tail_start + i] * w_out + chunk[i] * w_in;
            }
            out.extend_from_slice(&chunk[overlap..]);
        } else {
            out.extend_from_slice(chunk);
        }
    }
    out
}

/// Stitch consecutive spoken clauses with RMS level matching and raised-cosine crossfade.
pub fn stitch_clauses_crossfade(
    clauses: &[Vec<f32>],
    sample_rate: u32,
    crossfade_ms: u32,
) -> Vec<f32> {
    let non_empty: Vec<&Vec<f32>> = clauses.iter().filter(|c| !c.is_empty()).collect();
    if non_empty.is_empty() {
        return Vec::new();
    }
    if non_empty.len() == 1 {
        return non_empty[0].clone();
    }

    let fade_samples = ((sample_rate as u64 * crossfade_ms as u64) / 1000) as usize;
    let target_rms = rms_of(non_empty[0]).max(0.02);

    let normalized: Vec<Vec<f32>> = non_empty
        .iter()
        .map(|clause| {
            let r = rms_of(clause);
            if r > 0.005 {
                let gain = (target_rms / r).clamp(0.75, 1.35);
                clause
                    .iter()
                    .map(|s| (s * gain).clamp(-0.98, 0.98))
                    .collect()
            } else {
                (*clause).clone()
            }
        })
        .collect();

    let refs: Vec<&[f32]> = normalized.iter().map(|v| v.as_slice()).collect();
    stitch_chunk_waveforms(&refs, fade_samples)
}

fn rms_of(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = samples.iter().map(|s| s * s).sum();
    (sum_sq / samples.len() as f32).sqrt()
}

/// Extract 60 Hz lip-sync telemetry (`rms`, `open`, `form`, and 5-vowel weights)
/// directly from synthesized PCM without browser `MediaElementAudioSourceNode` decode.
pub fn extract_lip_sync_frames(pcm: &[f32], sample_rate: u32, fps: u32) -> Vec<LipSyncFrame> {
    if pcm.is_empty() || sample_rate == 0 || fps == 0 {
        return Vec::new();
    }
    let hop = ((sample_rate as usize) / (fps as usize)).max(1);
    let mut frames = Vec::with_capacity(pcm.len() / hop + 1);
    let mut offset = 0usize;
    while offset < pcm.len() {
        let end = (offset + hop).min(pcm.len());
        let window = &pcm[offset..end];
        let rms = rms_of(window);
        let open = ((rms - 0.005).max(0.0) * 16.0).powf(0.8).clamp(0.0, 1.0);

        // Lightweight time-domain zero-crossing + energy slope proxy for formant brightness
        let mut crossings = 0usize;
        for pair in window.windows(2) {
            if (pair[0] >= 0.0 && pair[1] < 0.0) || (pair[0] < 0.0 && pair[1] >= 0.0) {
                crossings += 1;
            }
        }
        let zcr_hz = (crossings as f32 * sample_rate as f32) / (2.0 * window.len().max(1) as f32);
        let form = if open <= 0.02 {
            0.0
        } else {
            ((zcr_hz - 1400.0) / 1600.0).clamp(-1.0, 1.0)
        };

        let (va, vi, vu, ve, vo) = if open <= 0.05 {
            (0.0, 0.0, 0.0, 0.0, 0.0)
        } else if form <= -0.35 {
            if open > 0.46 {
                (0.0, 0.0, 0.2, 0.0, 0.8)
            } else {
                (0.0, 0.0, 0.85, 0.0, 0.15)
            }
        } else if form >= 0.35 {
            if open > 0.44 {
                (0.1, 0.2, 0.0, 0.7, 0.0)
            } else {
                (0.0, 0.85, 0.0, 0.15, 0.0)
            }
        } else {
            (0.9, 0.05, 0.0, 0.05, 0.0)
        };

        let time_ms = ((offset as u64 * 1000) / sample_rate as u64) as u32;
        frames.push(LipSyncFrame {
            time_ms,
            rms,
            open,
            form,
            vowel_a: va,
            vowel_i: vi,
            vowel_u: vu,
            vowel_e: ve,
            vowel_o: vo,
        });
        offset = end;
    }
    frames
}

/// Encode mono `f32` PCM (`-1.0..1.0`) into standard 16-bit little-endian RIFF WAV bytes.
pub fn encode_pcm_f32_to_wav(pcm: &[f32], sample_rate: u32) -> Vec<u8> {
    let data_bytes = (pcm.len() * 2) as u32;
    let riff_size = 36u32.saturating_add(data_bytes);
    let byte_rate = sample_rate.saturating_mul(2);

    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    out.extend_from_slice(&1u16.to_le_bytes()); // Mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes()); // Block align
    out.extend_from_slice(&16u16.to_le_bytes()); // Bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &sample in pcm {
        let clamped = sample.clamp(-1.0, 1.0);
        let quantized = if clamped < 0.0 {
            (clamped * 32768.0).round() as i16
        } else {
            (clamped * 32767.0).round() as i16
        };
        out.extend_from_slice(&quantized.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sliding_chunks_cover_every_frame_with_context() {
        let windows = plan_sliding_chunks(150, 64, 16);
        assert_eq!(windows.len(), 3);
        assert_eq!(windows[0].core_start, 0);
        assert_eq!(windows[0].core_end, 64);
        assert_eq!(windows[0].trim_left, 0);
        assert_eq!(windows[0].trim_right, 16);
        assert_eq!(windows[1].core_start, 64);
        assert_eq!(windows[1].core_end, 128);
        assert_eq!(windows[1].trim_left, 16);
        assert_eq!(windows[2].core_start, 128);
        assert_eq!(windows[2].core_end, 150);
        assert_eq!(windows[2].trim_right, 0);
    }

    #[test]
    fn cosine_ola_reconstructs_continuous_sine_without_seam_error() {
        let sample_rate = 44_100;
        let total = 4410;
        let full: Vec<f32> = (0..total)
            .map(|i| 0.35 * (2.0 * PI * 440.0 * i as f32 / sample_rate as f32).sin())
            .collect();
        let fade = 256;
        let c0 = &full[0..2205];
        let c1 = &full[(2205 - fade)..total];
        let stitched = stitch_chunk_waveforms(&[c0, c1], fade);
        assert_eq!(stitched.len(), total);
        let max_err = stitched
            .iter()
            .zip(full.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(max_err < 1e-6, "max seam diff was {max_err}");
    }

    #[test]
    fn lip_sync_and_wav_encoding_produce_valid_outputs() {
        let pcm: Vec<f32> = (0..4410)
            .map(|i| 0.25 * (2.0 * PI * 600.0 * i as f32 / 44100.0).sin())
            .collect();
        let frames = extract_lip_sync_frames(&pcm, 44100, 60);
        assert!(!frames.is_empty());
        assert!(frames[0].open > 0.5);
        let wav = encode_pcm_f32_to_wav(&pcm, 44100);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(wav.len(), 44 + pcm.len() * 2);
    }
}
