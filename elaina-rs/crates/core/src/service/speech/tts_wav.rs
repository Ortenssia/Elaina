use crate::Result;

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
