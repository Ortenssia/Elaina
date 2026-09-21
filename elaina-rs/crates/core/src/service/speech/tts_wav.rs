use crate::Result;

/// Validate a disk cache entry without allocating a buffer for the waveform.
/// A length-only check accepts truncated WAVs and large HTML/error responses.
pub(crate) fn is_valid_cached_wav(path: &std::path::Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};

    fn validate(path: &std::path::Path) -> std::io::Result<bool> {
        let mut file = std::fs::File::open(path)?;
        let file_len = file.metadata()?.len();
        if file_len <= 1024 {
            return Ok(false);
        }
        let mut header = [0u8; 12];
        file.read_exact(&mut header)?;
        if &header[..4] != b"RIFF" || &header[8..] != b"WAVE" {
            return Ok(false);
        }
        let riff_end = u32::from_le_bytes(header[4..8].try_into().unwrap()) as u64 + 8;
        if riff_end > file_len || riff_end < 44 {
            return Ok(false);
        }
        let mut cursor = 12u64;
        let mut frame_bytes = 0u16;
        while cursor + 8 <= riff_end {
            file.seek(SeekFrom::Start(cursor))?;
            let mut chunk = [0u8; 8];
            file.read_exact(&mut chunk)?;
            let len = u32::from_le_bytes(chunk[4..].try_into().unwrap()) as u64;
            let end = cursor + 8 + len;
            if end > riff_end {
                return Ok(false);
            }
            if &chunk[..4] == b"fmt " && len >= 16 {
                let mut format = [0u8; 16];
                file.read_exact(&mut format)?;
                let channels = u16::from_le_bytes(format[2..4].try_into().unwrap());
                let sample_rate = u32::from_le_bytes(format[4..8].try_into().unwrap());
                frame_bytes = u16::from_le_bytes(format[12..14].try_into().unwrap());
                if channels == 0 || sample_rate == 0 || frame_bytes == 0 {
                    return Ok(false);
                }
            } else if &chunk[..4] == b"data" {
                return Ok(frame_bytes > 0 && len > 0 && len % u64::from(frame_bytes) == 0);
            }
            cursor = end + len % 2;
        }
        Ok(false)
    }

    validate(path).unwrap_or(false)
}

pub fn looks_like_audio(content: &[u8], ext: &str) -> bool {
    if content.len() <= 1024 {
        return false;
    }
    if ext == "mp3" {
        return content.starts_with(b"ID3") || content.first() == Some(&0xff);
    }
    content.starts_with(b"RIFF") || content.starts_with(b"OggS")
}

pub struct WavLayout {
    pub data_start: usize,
    pub data_len: usize,
    pub data_len_offset: usize,
    pub sample_rate: u32,
    pub frame_bytes: usize,
}

pub fn parse_wav_layout(bytes: &[u8]) -> Result<WavLayout> {
    if bytes.len() < 44 || !bytes.starts_with(b"RIFF") || &bytes[8..12] != b"WAVE" {
        return Err(crate::AppError::Api("Invalid WAV payload".into()));
    }

    let mut cursor = 12usize;
    let mut sample_rate = 0u32;
    let mut frame_bytes = 0usize;
    let mut data_start = None;
    let mut data_len = None;
    let mut data_len_offset = None;

    while cursor + 8 <= bytes.len() {
        let id = &bytes[cursor..cursor + 4];
        let len = u32::from_le_bytes(bytes[cursor + 4..cursor + 8].try_into().unwrap()) as usize;
        let body = cursor + 8;
        if body + len > bytes.len() {
            break;
        }
        if id == b"fmt " && len >= 16 {
            let channels =
                u16::from_le_bytes(bytes[body + 2..body + 4].try_into().unwrap()) as usize;
            sample_rate = u32::from_le_bytes(bytes[body + 4..body + 8].try_into().unwrap());
            let bits = u16::from_le_bytes(bytes[body + 14..body + 16].try_into().unwrap()) as usize;
            frame_bytes = channels * bits / 8;
        } else if id == b"data" {
            data_start = Some(body);
            data_len = Some(len);
            data_len_offset = Some(cursor + 4);
            break;
        }
        cursor = body + len + (len % 2);
    }

    Ok(WavLayout {
        data_start: data_start
            .ok_or_else(|| crate::AppError::Api("WAV data chunk missing".into()))?,
        data_len: data_len.unwrap_or(0),
        data_len_offset: data_len_offset.unwrap_or(0),
        sample_rate,
        frame_bytes: frame_bytes.max(1),
    })
}

pub fn wav_duration_ms(path: &std::path::Path) -> Result<u32> {
    let bytes = std::fs::read(path)?;
    let layout = parse_wav_layout(&bytes)?;
    if layout.sample_rate == 0 || layout.frame_bytes == 0 {
        return Err(crate::AppError::Api(
            "WAV duration requires sample rate and frame size".into(),
        ));
    }
    let frames = layout.data_len as u64 / layout.frame_bytes as u64;
    Ok(((frames * 1000) / layout.sample_rate as u64).min(u32::MAX as u64) as u32)
}

pub fn combine_wav_chunks(chunks: &[Vec<u8>], silence_ms: u32) -> Result<Vec<u8>> {
    if chunks.is_empty() {
        return Ok(Vec::new());
    }
    if chunks.len() == 1 {
        return Ok(chunks[0].clone());
    }

    let first = parse_wav_layout(&chunks[0])?;
    let silence = vec![0u8; (first.sample_rate * silence_ms / 1000) as usize * first.frame_bytes];
    let mut data_parts = Vec::new();
    let mut total_data_len = 0usize;

    for (index, chunk) in chunks.iter().enumerate() {
        let layout = parse_wav_layout(chunk)?;
        if layout.frame_bytes != first.frame_bytes || layout.sample_rate != first.sample_rate {
            return Err(crate::AppError::Api(
                "TTS WAV chunks use incompatible formats".into(),
            ));
        }
        if index > 0 {
            total_data_len += silence.len();
            data_parts.push(silence.as_slice());
        }
        let data = &chunk[layout.data_start..layout.data_start + layout.data_len];
        total_data_len += data.len();
        data_parts.push(data);
    }
    total_data_len += silence.len();
    data_parts.push(silence.as_slice());

    let mut output = chunks[0][..first.data_start].to_vec();
    let file_size = (output.len() + total_data_len - 8) as u32;
    output[4..8].copy_from_slice(&file_size.to_le_bytes());
    output[first.data_len_offset..first.data_len_offset + 4]
        .copy_from_slice(&(total_data_len as u32).to_le_bytes());
    for part in data_parts {
        output.extend_from_slice(part);
    }
    Ok(output)
}

/// Combine compatible WAV payloads and insert the requested silence after each
/// corresponding chunk. The pause schedule must have exactly one entry per
/// chunk; callers use a final zero entry when a higher-level playback contract
/// owns the pause after the complete utterance.
pub fn combine_wav_chunks_with_pauses(
    chunks: &[Vec<u8>],
    pauses_after_ms: &[u32],
) -> Result<Vec<u8>> {
    if chunks.len() != pauses_after_ms.len() {
        return Err(crate::AppError::Api(
            "TTS WAV chunk and pause counts differ".into(),
        ));
    }
    if chunks.is_empty() {
        return Ok(Vec::new());
    }
    if chunks.len() == 1 && pauses_after_ms[0] == 0 {
        return Ok(chunks[0].clone());
    }

    let first = parse_wav_layout(&chunks[0])?;
    let mut layouts = Vec::with_capacity(chunks.len());
    let mut total_data_len = 0usize;

    for (chunk, pause_after_ms) in chunks.iter().zip(pauses_after_ms) {
        let layout = parse_wav_layout(chunk)?;
        if layout.frame_bytes != first.frame_bytes || layout.sample_rate != first.sample_rate {
            return Err(crate::AppError::Api(
                "TTS WAV chunks use incompatible formats".into(),
            ));
        }
        let silence_len = (first.sample_rate as usize)
            .checked_mul(*pause_after_ms as usize)
            .and_then(|value| value.checked_div(1000))
            .and_then(|frames| frames.checked_mul(first.frame_bytes))
            .ok_or_else(|| crate::AppError::Api("TTS WAV silence length overflow".into()))?;
        total_data_len = total_data_len
            .checked_add(layout.data_len)
            .and_then(|value| value.checked_add(silence_len))
            .ok_or_else(|| crate::AppError::Api("TTS WAV output length overflow".into()))?;
        layouts.push((layout, silence_len));
    }

    let output_len = first
        .data_start
        .checked_add(total_data_len)
        .ok_or_else(|| crate::AppError::Api("TTS WAV output length overflow".into()))?;
    let riff_size = output_len
        .checked_sub(8)
        .and_then(|value| u32::try_from(value).ok())
        .ok_or_else(|| crate::AppError::Api("TTS WAV output exceeds RIFF limits".into()))?;
    let data_size = u32::try_from(total_data_len)
        .map_err(|_| crate::AppError::Api("TTS WAV data exceeds RIFF limits".into()))?;

    let mut output = Vec::with_capacity(output_len);
    output.extend_from_slice(&chunks[0][..first.data_start]);
    output[4..8].copy_from_slice(&riff_size.to_le_bytes());
    output[first.data_len_offset..first.data_len_offset + 4]
        .copy_from_slice(&data_size.to_le_bytes());

    for (chunk, (layout, silence_len)) in chunks.iter().zip(layouts) {
        output.extend_from_slice(&chunk[layout.data_start..layout.data_start + layout.data_len]);
        output.resize(output.len() + silence_len, 0);
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::{combine_wav_chunks_with_pauses, parse_wav_layout};

    fn mono_pcm_wav(sample_rate: u32, samples: &[i16]) -> Vec<u8> {
        let data_len = (samples.len() * 2) as u32;
        let mut wav = Vec::with_capacity(44 + data_len as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_len).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&sample_rate.to_le_bytes());
        wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_len.to_le_bytes());
        for sample in samples {
            wav.extend_from_slice(&sample.to_le_bytes());
        }
        wav
    }

    #[test]
    fn combine_wav_chunks_with_pauses_inserts_each_scheduled_gap() {
        let first = mono_pcm_wav(1_000, &[11, 12]);
        let second = mono_pcm_wav(1_000, &[21, 22]);
        let combined = combine_wav_chunks_with_pauses(&[first, second], &[100, 0]).unwrap();
        let layout = parse_wav_layout(&combined).unwrap();
        let data = &combined[layout.data_start..layout.data_start + layout.data_len];

        assert_eq!(layout.data_len, 4 + 200 + 4);
        assert_eq!(&data[..4], &[11, 0, 12, 0]);
        assert!(data[4..204].iter().all(|byte| *byte == 0));
        assert_eq!(&data[204..], &[21, 0, 22, 0]);
    }

    #[test]
    fn combine_wav_chunks_with_pauses_rejects_schedule_mismatch() {
        let wav = mono_pcm_wav(1_000, &[1]);
        assert!(combine_wav_chunks_with_pauses(&[wav], &[]).is_err());
    }
}
