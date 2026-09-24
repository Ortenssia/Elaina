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
        let mut frame_bytes = None;
        while cursor + 8 <= riff_end {
            file.seek(SeekFrom::Start(cursor))?;
            let mut chunk = [0u8; 8];
            file.read_exact(&mut chunk)?;
            let len = u32::from_le_bytes(chunk[4..].try_into().unwrap()) as u64;
            let end = cursor + 8 + len;
            if end > riff_end {
                return Ok(false);
            }
            if &chunk[..4] == b"fmt " {
                if frame_bytes.is_some() {
                    return Ok(false);
                }
                let mut format = [0u8; 40];
                let prefix_len = len.min(format.len() as u64) as usize;
                file.read_exact(&mut format[..prefix_len])?;
                let Ok((_, size)) = parse_wav_format(&format[..prefix_len], len) else {
                    return Ok(false);
                };
                frame_bytes = Some(size as u64);
            } else if &chunk[..4] == b"data" {
                return Ok(frame_bytes.is_some_and(|size| len > 0 && len.is_multiple_of(size)));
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

#[derive(PartialEq, Eq)]
struct WavFormat {
    encoding: u32,
    channels: u16,
    sample_rate: u32,
    bits: u16,
    valid_bits: u16,
    channel_mask: u32,
}

struct ParsedWav {
    layout: WavLayout,
    format: WavFormat,
    fact_samples_offset: Option<usize>,
}

fn wav_error(message: &str) -> crate::AppError {
    crate::AppError::Api(message.into())
}

/// Only the first 40 format bytes are needed, even for a large disk cache file.
fn parse_wav_format(bytes: &[u8], chunk_len: u64) -> Result<(WavFormat, usize)> {
    if bytes.len() < 16 {
        return Err(wav_error("WAV format chunk is truncated"));
    }
    let mut format = WavFormat {
        encoding: u32::from(u16::from_le_bytes(bytes[0..2].try_into().unwrap())),
        channels: u16::from_le_bytes(bytes[2..4].try_into().unwrap()),
        sample_rate: u32::from_le_bytes(bytes[4..8].try_into().unwrap()),
        bits: u16::from_le_bytes(bytes[14..16].try_into().unwrap()),
        valid_bits: u16::from_le_bytes(bytes[14..16].try_into().unwrap()),
        channel_mask: 0,
    };
    if format.encoding == 0xfffe {
        if bytes.len() < 40 {
            return Err(wav_error("WAV extensible format is truncated"));
        }
        let extra_len = usize::from(u16::from_le_bytes(bytes[16..18].try_into().unwrap()));
        if extra_len < 22 || extra_len as u64 + 18 > chunk_len {
            return Err(wav_error("Invalid WAV extensible format length"));
        }
        // Standard PCM/IEEE-float subformats use the wave-format GUID suffix.
        if bytes[28..40] != [0, 0, 0x10, 0, 0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71] {
            return Err(wav_error("Unsupported WAV subformat"));
        }
        format.encoding = u32::from_le_bytes(bytes[24..28].try_into().unwrap());
        format.valid_bits = u16::from_le_bytes(bytes[18..20].try_into().unwrap());
        format.channel_mask = u32::from_le_bytes(bytes[20..24].try_into().unwrap());
    }
    if !matches!(format.encoding, 1 | 3)
        || format.channels == 0
        || format.sample_rate == 0
        || format.bits == 0
        || !format.bits.is_multiple_of(8)
        || format.valid_bits == 0
        || format.valid_bits > format.bits
        || (format.channel_mask != 0
            && format.channel_mask.count_ones() != u32::from(format.channels))
        || (format.encoding == 3
            && (!matches!(format.bits, 32 | 64) || format.valid_bits != format.bits))
    {
        return Err(wav_error("Invalid or unsupported WAV sample format"));
    }
    let frame_bytes = usize::from(format.channels) * usize::from(format.bits / 8);
    let block_align = usize::from(u16::from_le_bytes(bytes[12..14].try_into().unwrap()));
    let byte_rate = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
    if block_align != frame_bytes
        || u64::from(byte_rate) != u64::from(format.sample_rate) * frame_bytes as u64
    {
        return Err(wav_error("WAV frame size or byte rate is inconsistent"));
    }
    Ok((format, frame_bytes))
}

pub fn parse_wav_layout(bytes: &[u8]) -> Result<WavLayout> {
    Ok(parse_wav(bytes)?.layout)
}

fn parse_wav(bytes: &[u8]) -> Result<ParsedWav> {
    if bytes.len() < 44 || !bytes.starts_with(b"RIFF") || &bytes[8..12] != b"WAVE" {
        return Err(wav_error("Invalid WAV payload"));
    }
    let riff_end = u64::from(u32::from_le_bytes(bytes[4..8].try_into().unwrap())) + 8;
    if riff_end > bytes.len() as u64 || riff_end < 44 {
        return Err(wav_error("Invalid WAV RIFF length"));
    }
    let riff_end = riff_end as usize;

    let mut cursor = 12usize;
    let mut format = None;
    let mut fact_samples_offset = None;

    while riff_end.saturating_sub(cursor) >= 8 {
        let id = &bytes[cursor..cursor + 4];
        let len = u32::from_le_bytes(bytes[cursor + 4..cursor + 8].try_into().unwrap()) as usize;
        let body = cursor + 8;
        let end = body
            .checked_add(len)
            .filter(|end| *end <= riff_end)
            .ok_or_else(|| wav_error("WAV chunk exceeds RIFF bounds"))?;
        if id == b"fmt " {
            if format.is_some() {
                return Err(wav_error("Duplicate WAV format chunk"));
            }
            format = Some(parse_wav_format(&bytes[body..end], len as u64)?);
        } else if id == b"fact" && len >= 4 {
            fact_samples_offset = Some(body);
        } else if id == b"data" {
            let (format, frame_bytes) =
                format.ok_or_else(|| wav_error("WAV format chunk missing before data"))?;
            if len == 0 || !len.is_multiple_of(frame_bytes) {
                return Err(wav_error("WAV data must contain complete audio frames"));
            }
            return Ok(ParsedWav {
                layout: WavLayout {
                    data_start: body,
                    data_len: len,
                    data_len_offset: cursor + 4,
                    sample_rate: format.sample_rate,
                    frame_bytes,
                },
                format,
                fact_samples_offset,
            });
        }
        cursor = end
            .checked_add(len % 2)
            .filter(|end| *end <= riff_end)
            .ok_or_else(|| wav_error("WAV chunk padding exceeds RIFF bounds"))?;
    }
    Err(wav_error("WAV data chunk missing"))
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
    // The fixed-pause provider historically adds a trailing gap only when
    // multiple chunks are joined. Keep that policy at this entry point.
    let pause = if chunks.len() == 1 { 0 } else { silence_ms };
    combine_wav_chunks_with_pauses(chunks, &vec![pause; chunks.len()])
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
    let parsed_first = parse_wav(&chunks[0])?;
    if chunks.len() == 1 && pauses_after_ms[0] == 0 {
        return Ok(chunks[0].clone());
    }

    let first = &parsed_first.layout;
    let mut layouts = Vec::with_capacity(chunks.len());
    let mut total_data_len = 0usize;

    for (chunk, pause_after_ms) in chunks.iter().zip(pauses_after_ms) {
        let parsed = parse_wav(chunk)?;
        if parsed.format != parsed_first.format {
            return Err(crate::AppError::Api(
                "TTS WAV chunks use incompatible formats".into(),
            ));
        }
        let layout = parsed.layout;
        let silence_frames = u64::from(first.sample_rate) * u64::from(*pause_after_ms) / 1000;
        let silence_len = silence_frames
            .checked_mul(first.frame_bytes as u64)
            .and_then(|bytes| usize::try_from(bytes).ok())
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
        .and_then(|len| len.checked_add(total_data_len % 2))
        .ok_or_else(|| crate::AppError::Api("TTS WAV output length overflow".into()))?;
    let riff_size = output_len
        .checked_sub(8)
        .and_then(|value| u32::try_from(value).ok())
        .ok_or_else(|| crate::AppError::Api("TTS WAV output exceeds RIFF limits".into()))?;
    let data_size = u32::try_from(total_data_len)
        .map_err(|_| crate::AppError::Api("TTS WAV data exceeds RIFF limits".into()))?;

    let mut output = Vec::new();
    output
        .try_reserve_exact(output_len)
        .map_err(|_| wav_error("Unable to allocate TTS WAV output"))?;
    output.extend_from_slice(&chunks[0][..first.data_start]);
    output[4..8].copy_from_slice(&riff_size.to_le_bytes());
    output[first.data_len_offset..first.data_len_offset + 4]
        .copy_from_slice(&data_size.to_le_bytes());
    if let Some(offset) = parsed_first.fact_samples_offset {
        let frames = (total_data_len / first.frame_bytes) as u32;
        output[offset..offset + 4].copy_from_slice(&frames.to_le_bytes());
    }

    let silence_byte = if parsed_first.format.encoding == 1 && parsed_first.format.bits == 8 {
        128
    } else {
        0
    };
    for (chunk, (layout, silence_len)) in chunks.iter().zip(layouts) {
        output.extend_from_slice(&chunk[layout.data_start..layout.data_start + layout.data_len]);
        output.resize(output.len() + silence_len, silence_byte);
    }
    output.resize(output_len, 0); // RIFF padding is not part of the data length.
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::{combine_wav_chunks, combine_wav_chunks_with_pauses, parse_wav_layout};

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

    fn formatted_wav(tag: u16, channels: u16, bits: u16, data: &[u8]) -> Vec<u8> {
        let mut wav = mono_pcm_wav(1_000, &[]);
        let frame_bytes = channels * (bits / 8);
        wav[20..22].copy_from_slice(&tag.to_le_bytes());
        wav[22..24].copy_from_slice(&channels.to_le_bytes());
        wav[28..32].copy_from_slice(&(1_000 * u32::from(frame_bytes)).to_le_bytes());
        wav[32..34].copy_from_slice(&frame_bytes.to_le_bytes());
        wav[34..36].copy_from_slice(&bits.to_le_bytes());
        wav[40..44].copy_from_slice(&(data.len() as u32).to_le_bytes());
        wav.extend_from_slice(data);
        if !data.len().is_multiple_of(2) {
            wav.push(0);
        }
        let riff_size = (wav.len() - 8) as u32;
        wav[4..8].copy_from_slice(&riff_size.to_le_bytes());
        wav
    }

    #[test]
    fn parser_rejects_missing_or_invalid_format_metadata() {
        let valid = mono_pcm_wav(1_000, &[1, 2]);
        for (offset, replacement) in [
            (12, b"JUNK".as_slice()),
            (22, &[0, 0]),
            (24, &[0, 0, 0, 0]),
            (28, &[0, 0, 0, 0]),
            (32, &[4, 0]),
            (34, &[0, 0]),
        ] {
            let mut invalid = valid.clone();
            invalid[offset..offset + replacement.len()].copy_from_slice(replacement);
            assert!(parse_wav_layout(&invalid).is_err(), "metadata at {offset}");
        }
    }

    #[test]
    fn parser_rejects_riff_bounds_and_incomplete_frames() {
        let valid = mono_pcm_wav(1_000, &[1, 2]);
        for size in [36u32, 100, u32::MAX] {
            let mut invalid = valid.clone();
            invalid[4..8].copy_from_slice(&size.to_le_bytes());
            assert!(parse_wav_layout(&invalid).is_err(), "RIFF size {size}");
        }
        let mut partial = valid;
        partial[40..44].copy_from_slice(&3u32.to_le_bytes());
        assert!(parse_wav_layout(&partial).is_err());
    }

    #[test]
    fn assemblers_reject_different_formats_with_identical_frame_sizes() {
        let mono_i32 = formatted_wav(1, 1, 32, &[1, 0, 0, 0]);
        for other in [
            formatted_wav(1, 2, 16, &[1, 0, 2, 0]),
            formatted_wav(3, 1, 32, &1.0f32.to_le_bytes()),
        ] {
            let chunks = [mono_i32.clone(), other];
            assert!(combine_wav_chunks(&chunks, 0).is_err());
            assert!(combine_wav_chunks_with_pauses(&chunks, &[0, 0]).is_err());
        }
    }

    #[test]
    fn assemblers_validate_single_chunks() {
        let invalid = vec![0u8; 44];
        assert!(combine_wav_chunks(std::slice::from_ref(&invalid), 0).is_err());
        assert!(combine_wav_chunks_with_pauses(&[invalid], &[0]).is_err());
    }

    #[test]
    fn assemblers_reject_oversized_pauses_without_panicking() {
        let wav = mono_pcm_wav(48_000, &[1, 2]);
        let chunks = [wav.clone(), wav];
        let result = std::panic::catch_unwind(|| combine_wav_chunks(&chunks, u32::MAX));
        assert!(result.expect("pause arithmetic must not panic").is_err());
        assert!(combine_wav_chunks_with_pauses(&chunks, &[u32::MAX, 0]).is_err());
    }

    #[test]
    fn unsigned_pcm_silence_and_odd_data_padding_are_correct() {
        let chunks = [
            formatted_wav(1, 1, 8, &[130]),
            formatted_wav(1, 1, 8, &[140]),
        ];
        let combined = combine_wav_chunks_with_pauses(&chunks, &[1, 0]).unwrap();
        let layout = parse_wav_layout(&combined).unwrap();
        assert_eq!(layout.data_len, 3);
        assert_eq!(&combined[layout.data_start..], &[130, 128, 140, 0]);
        assert_eq!(
            u32::from_le_bytes(combined[4..8].try_into().unwrap()) as usize,
            combined.len() - 8
        );
    }

    #[test]
    fn fixed_pauses_preserve_single_chunk_and_trailing_gap_behavior() {
        let wav = mono_pcm_wav(1_000, &[11, 12]);
        assert_eq!(
            combine_wav_chunks(std::slice::from_ref(&wav), 100).unwrap(),
            wav
        );
        let chunks = [wav.clone(), wav];
        assert_eq!(
            combine_wav_chunks(&chunks, 100).unwrap(),
            combine_wav_chunks_with_pauses(&chunks, &[100, 100]).unwrap()
        );
        assert!(combine_wav_chunks(&[], 100).unwrap().is_empty());
    }

    #[test]
    fn float_samples_are_preserved_with_zero_silence() {
        let wav = formatted_wav(3, 1, 32, &0.5f32.to_le_bytes());
        let combined = combine_wav_chunks_with_pauses(&[wav], &[1]).unwrap();
        let layout = parse_wav_layout(&combined).unwrap();
        assert_eq!(
            &combined[layout.data_start..layout.data_start + 4],
            &0.5f32.to_le_bytes()
        );
        assert_eq!(&combined[layout.data_start + 4..], &[0; 4]);
    }

    fn insert_chunk(wav: &mut Vec<u8>, id: &[u8; 4], body: &[u8]) {
        let mut chunk = Vec::from(*id);
        chunk.extend_from_slice(&(body.len() as u32).to_le_bytes());
        chunk.extend_from_slice(body);
        if !body.len().is_multiple_of(2) {
            chunk.push(0);
        }
        wav.splice(36..36, chunk);
        let riff_size = (wav.len() - 8) as u32;
        wav[4..8].copy_from_slice(&riff_size.to_le_bytes());
    }

    #[test]
    fn parser_skips_odd_unknown_chunks_and_merge_updates_fact_frames() {
        let mut wav = formatted_wav(3, 1, 32, &0.5f32.to_le_bytes());
        insert_chunk(&mut wav, b"fact", &1u32.to_le_bytes());
        insert_chunk(&mut wav, b"JUNK", &[42]);
        let combined = combine_wav_chunks_with_pauses(&[wav], &[2]).unwrap();
        let layout = parse_wav_layout(&combined).unwrap();
        assert_eq!(layout.data_start, 66);
        assert_eq!(layout.data_len, 12);
        assert_eq!(&combined[44..46], &[42, 0]);
        assert_eq!(u32::from_le_bytes(combined[54..58].try_into().unwrap()), 3);
    }

    fn extensible_wav(encoding: u32, bits: u16, channel_mask: u32, data: &[u8]) -> Vec<u8> {
        let mut wav = formatted_wav(encoding as u16, 1, bits, data);
        let mut extension = Vec::new();
        extension.extend_from_slice(&22u16.to_le_bytes());
        extension.extend_from_slice(&bits.to_le_bytes());
        extension.extend_from_slice(&channel_mask.to_le_bytes());
        extension.extend_from_slice(&encoding.to_le_bytes());
        extension.extend_from_slice(&[0, 0, 0x10, 0, 0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71]);
        wav.splice(36..36, extension);
        wav[16..20].copy_from_slice(&40u32.to_le_bytes());
        wav[20..22].copy_from_slice(&0xfffeu16.to_le_bytes());
        let riff_size = (wav.len() - 8) as u32;
        wav[4..8].copy_from_slice(&riff_size.to_le_bytes());
        wav
    }

    #[test]
    fn extensible_pcm_and_float_preserve_format_and_reject_channel_mask_changes() {
        for (encoding, bits, data) in [(1, 8, vec![129]), (3, 32, 0.5f32.to_le_bytes().to_vec())] {
            let wav = extensible_wav(encoding, bits, 1, &data);
            let combined =
                combine_wav_chunks_with_pauses(std::slice::from_ref(&wav), &[1]).unwrap();
            let layout = parse_wav_layout(&combined).unwrap();
            assert_eq!(
                &combined[layout.data_start..layout.data_start + data.len()],
                data
            );
            assert_eq!(layout.data_len, data.len() * 2);
            let other = extensible_wav(encoding, bits, 2, &data);
            assert!(combine_wav_chunks(&[wav.clone(), other], 0).is_err());
            for offset in [36, 40, 48] {
                let mut invalid = wav.clone();
                invalid[offset] = 0xff;
                assert!(parse_wav_layout(&invalid).is_err(), "extension at {offset}");
            }
        }
    }

    #[test]
    fn cache_and_duration_use_validated_wav_metadata() {
        struct CachedFile(std::path::PathBuf);
        impl Drop for CachedFile {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(&self.0);
            }
        }
        let path = std::env::temp_dir().join(format!(
            "elaina_wav_quality_{}_{}.wav",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let fixture = CachedFile(path);
        let wav = mono_pcm_wav(1_000, &[11; 1_000]);
        std::fs::write(&fixture.0, &wav).unwrap();
        assert!(super::is_valid_cached_wav(&fixture.0));
        assert_eq!(super::wav_duration_ms(&fixture.0).unwrap(), 1_000);
        for offset in [20, 22, 24, 28, 32, 34] {
            let mut invalid = wav.clone();
            invalid[offset..offset + 2].fill(0);
            std::fs::write(&fixture.0, &invalid).unwrap();
            assert!(
                !super::is_valid_cached_wav(&fixture.0),
                "cache metadata at {offset}"
            );
            assert!(parse_wav_layout(&invalid).is_err());
        }
        let extensible = extensible_wav(1, 16, 1, &vec![0; 2_000]);
        std::fs::write(&fixture.0, extensible).unwrap();
        assert!(super::is_valid_cached_wav(&fixture.0));
    }

    #[test]
    fn parser_rejects_every_truncation_without_panicking() {
        let wav = mono_pcm_wav(1_000, &[1, 2, 3]);
        for end in 0..wav.len() {
            assert!(parse_wav_layout(&wav[..end]).is_err(), "truncated at {end}");
        }
        let mut duplicate = wav;
        let format = duplicate[20..36].to_vec();
        insert_chunk(&mut duplicate, b"fmt ", &format);
        assert!(parse_wav_layout(&duplicate).is_err());
    }
}
