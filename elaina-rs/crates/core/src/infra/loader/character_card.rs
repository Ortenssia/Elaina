//! Read structured character-card metadata without decoding image pixels.
//! PNG follows the Tavern chara/ccv3 convention. JPEG/WebP compatibility is
//! specifically base64 JSON in EXIF UserComment, not arbitrary image comments.

use anyhow::{bail, ensure, Context, Result};
use base64::Engine;
use serde_json::Value;
use std::collections::HashSet;

pub const MAX_CHARACTER_CARD_FILE_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_CHARACTER_CARD_JSON_BYTES: usize = 32 * 1024 * 1024;
const MAX_METADATA_TEXT_BYTES: usize = 48 * 1024 * 1024;
const MAX_CONTAINER_CHUNKS: usize = 4096;
const MAX_EXIF_DIRECTORIES: usize = 16;
const MAX_EXIF_ENTRIES: usize = 512;
const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

const LENIENT_STANDARD_BASE64: base64::engine::GeneralPurpose =
    base64::engine::GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        base64::engine::GeneralPurposeConfig::new()
            .with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent),
    );

const LENIENT_URL_SAFE_BASE64: base64::engine::GeneralPurpose =
    base64::engine::GeneralPurpose::new(
        &base64::alphabet::URL_SAFE,
        base64::engine::GeneralPurposeConfig::new()
            .with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent),
    );

/// Decode user-selected JSON or image-embedded JSON. No paths, external assets,
/// scripts, archive members or image pixels are opened or evaluated.
pub fn decode_character_card_file(bytes: &[u8]) -> Result<Value> {
    ensure!(
        bytes.len() <= MAX_CHARACTER_CARD_FILE_BYTES,
        "Character-card file exceeds the 64 MiB limit"
    );
    if bytes.starts_with(PNG_SIGNATURE) {
        return decode_png(bytes);
    }
    if bytes.starts_with(b"\xff\xd8") {
        return decode_jpeg(bytes);
    }
    if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        return decode_webp(bytes);
    }
    let json = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    if json
        .iter()
        .copied()
        .find(|byte| !byte.is_ascii_whitespace())
        == Some(b'{')
    {
        return decode_json(json);
    }
    bail!("Unsupported character-card file; use JSON or a PNG/APNG, JPEG or WebP with embedded card metadata")
}

fn trim_trailing_nuls(mut bytes: &[u8]) -> &[u8] {
    while let Some(0) = bytes.last() {
        bytes = &bytes[..bytes.len() - 1];
    }
    bytes
}

fn decode_json(bytes: &[u8]) -> Result<Value> {
    ensure!(
        bytes.len() <= MAX_CHARACTER_CARD_JSON_BYTES,
        "Character-card JSON exceeds the 32 MiB limit"
    );
    let json = trim_trailing_nuls(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes));
    let value: Value =
        serde_json::from_slice(json).context("Invalid character-card UTF-8 JSON")?;
    ensure!(value.is_object(), "Character-card JSON must be an object");
    Ok(value)
}

fn decode_card_text(bytes: &[u8]) -> Result<Value> {
    ensure!(
        bytes.len() <= MAX_METADATA_TEXT_BYTES,
        "Character-card encoded metadata exceeds the 48 MiB limit"
    );
    let trimmed = trim_trailing_nuls(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes));
    let encoded = trimmed
        .iter()
        .copied()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect::<Vec<_>>();
    ensure!(
        !encoded.is_empty(),
        "Character-card encoded metadata is empty"
    );
    ensure!(
        encoded.len() <= MAX_CHARACTER_CARD_JSON_BYTES.div_ceil(3) * 4,
        "Character-card encoded JSON exceeds the 32 MiB decoded limit"
    );
    let decoded = LENIENT_STANDARD_BASE64
        .decode(&encoded)
        .or_else(|err| {
            if encoded.iter().any(|&b| b == b'-' || b == b'_') {
                LENIENT_URL_SAFE_BASE64.decode(&encoded)
            } else {
                Err(err)
            }
        })
        .context("Invalid character-card base64 metadata")?;
    decode_json(&decoded)
}

fn has_non_empty_string_field(map: &serde_json::Map<String, Value>, key: &str) -> bool {
    map.get(key)
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty())
}

fn looks_like_v3_data(data: &serde_json::Map<String, Value>) -> bool {
    const V3_KEYS: &[&str] = &[
        "assets",
        "nickname",
        "group_only_greetings",
        "source",
        "creation_date",
        "modification_date",
    ];
    V3_KEYS.iter().any(|k| data.contains_key(*k))
}

/// Validate that a decoded PNG text-chunk JSON object is a character card (V1 flat,
/// V2, or V3) and normalize `spec` / `spec_version` from the JSON content rather than
/// rejecting real-world keyword-vs-spec mismatches (`chara` carrying V3, `ccv3`
/// carrying V2 or V1, missing `spec_version`, etc.).
fn normalize_png_card_value(mut value: Value) -> Result<Value> {
    let Some(root) = value.as_object_mut() else {
        bail!("Character-card JSON must be an object");
    };

    let parsed_spec: Option<&'static str> = match root.get("spec") {
        None | Some(Value::Null) => None,
        Some(Value::String(raw)) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                None
            } else if trimmed.eq_ignore_ascii_case("chara_card_v3") {
                Some("chara_card_v3")
            } else if trimmed.eq_ignore_ascii_case("chara_card_v2") {
                Some("chara_card_v2")
            } else if trimmed.eq_ignore_ascii_case("chara_card_v1") {
                Some("chara_card_v1")
            } else {
                bail!("Unsupported character-card specification: {trimmed}");
            }
        }
        Some(_) => bail!("Invalid character-card 'spec' field"),
    };

    let has_data_object = match root.get("data") {
        None | Some(Value::Null) => false,
        Some(Value::Object(_)) => true,
        Some(_) => bail!("Character-card 'data' field must be an object"),
    };

    let data_has_name = root
        .get("data")
        .and_then(Value::as_object)
        .is_some_and(|data| has_non_empty_string_field(data, "name"));
    let root_has_name = has_non_empty_string_field(root, "name");
    ensure!(
        data_has_name || root_has_name,
        "Character-card JSON is missing a non-empty 'name' field"
    );

    let raw_spec_version = root
        .get("spec_version")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    if has_data_object {
        let effective_spec = parsed_spec.unwrap_or_else(|| {
            let version_is_v3 = raw_spec_version
                .as_deref()
                .is_some_and(|v| v.starts_with('3'));
            let data_is_v3 = root
                .get("data")
                .and_then(Value::as_object)
                .is_some_and(looks_like_v3_data);
            if version_is_v3 || data_is_v3 {
                "chara_card_v3"
            } else {
                "chara_card_v2"
            }
        });
        root.insert(
            "spec".to_string(),
            Value::String(effective_spec.to_string()),
        );
        let default_ver = match effective_spec {
            "chara_card_v3" => "3.0",
            "chara_card_v1" => "1.0",
            _ => "2.0",
        };
        let expected_major = &default_ver[..1];
        let version_matches_spec = raw_spec_version
            .as_deref()
            .is_some_and(|v| v == expected_major || v.starts_with(&format!("{expected_major}.")));
        if !version_matches_spec {
            root.insert(
                "spec_version".to_string(),
                Value::String(default_ver.to_string()),
            );
        }
    } else if let Some(spec) = parsed_spec {
        root.insert("spec".to_string(), Value::String(spec.to_string()));
    }

    Ok(value)
}

fn region(bytes: &[u8], offset: usize, length: usize) -> Result<&[u8]> {
    let end = offset
        .checked_add(length)
        .context("Character-card metadata offset overflow")?;
    bytes
        .get(offset..end)
        .context("Truncated character-card container or metadata")
}

fn read_be_u32(bytes: &[u8], offset: usize) -> Result<u32> {
    Ok(u32::from_be_bytes(region(bytes, offset, 4)?.try_into()?))
}

fn read_le_u32(bytes: &[u8], offset: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(region(bytes, offset, 4)?.try_into()?))
}

fn inflate_text(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut decoder = flate2::Decompress::new(true);
    let mut output = Vec::new();
    let mut buffer = [0; 8192];
    loop {
        let input_before = decoder.total_in();
        let output_before = decoder.total_out();
        let status = decoder
            .decompress(
                &bytes[input_before as usize..],
                &mut buffer,
                flate2::FlushDecompress::None,
            )
            .context("Invalid compressed character-card metadata")?;
        let produced = (decoder.total_out() - output_before) as usize;
        ensure!(
            output.len() + produced <= MAX_METADATA_TEXT_BYTES,
            "Decompressed character-card metadata exceeds the 48 MiB limit"
        );
        output.extend_from_slice(&buffer[..produced]);
        if status == flate2::Status::StreamEnd {
            ensure!(
                decoder.total_in() as usize == bytes.len(),
                "Trailing data in compressed character-card metadata"
            );
            return Ok(output);
        }
        ensure!(
            decoder.total_in() > input_before || produced > 0,
            "Truncated compressed character-card metadata"
        );
    }
}

#[derive(Clone, Copy)]
enum PngCardKey {
    V2,
    V3,
}

fn null_field(bytes: &[u8]) -> Result<(&[u8], &[u8])> {
    let split = bytes
        .iter()
        .position(|byte| *byte == 0)
        .context("Missing PNG text-field separator")?;
    Ok((&bytes[..split], &bytes[split + 1..]))
}

fn png_text(kind: &[u8], data: &[u8]) -> Result<Option<(PngCardKey, Vec<u8>)>> {
    let (keyword, rest) = null_field(data)?;
    ensure!(
        !keyword.is_empty() && keyword.len() <= 79,
        "Invalid PNG metadata keyword"
    );
    let key = if keyword.eq_ignore_ascii_case(b"ccv3") {
        PngCardKey::V3
    } else if keyword.eq_ignore_ascii_case(b"chara") {
        PngCardKey::V2
    } else {
        return Ok(None);
    };
    let text = match kind {
        b"tEXt" => {
            ensure!(
                rest.len() <= MAX_METADATA_TEXT_BYTES,
                "Character-card encoded metadata exceeds the 48 MiB limit"
            );
            rest.to_vec()
        }
        b"zTXt" => {
            ensure!(
                rest.first() == Some(&0),
                "Unsupported PNG text compression method"
            );
            inflate_text(&rest[1..])?
        }
        b"iTXt" => {
            let header = region(rest, 0, 2)?;
            ensure!(
                header[0] <= 1,
                "Invalid PNG international text compression flag"
            );
            ensure!(header[1] == 0, "Unsupported PNG text compression method");
            let (_, after_language) = null_field(&rest[2..])?;
            let (translated, text) = null_field(after_language)?;
            std::str::from_utf8(translated).context("Invalid PNG translated keyword UTF-8")?;
            if header[0] == 1 {
                inflate_text(text)?
            } else {
                ensure!(
                    text.len() <= MAX_METADATA_TEXT_BYTES,
                    "Character-card encoded metadata exceeds the 48 MiB limit"
                );
                text.to_vec()
            }
        }
        _ => unreachable!(),
    };
    ensure!(
        text.len() <= MAX_METADATA_TEXT_BYTES,
        "Character-card encoded metadata exceeds the 48 MiB limit"
    );
    Ok(Some((key, text)))
}

fn validate_png_header(data: &[u8]) -> Result<u8> {
    ensure!(data.len() == 13, "Invalid PNG IHDR length");
    ensure!(
        read_be_u32(data, 0)? > 0 && read_be_u32(data, 4)? > 0,
        "Invalid PNG canvas size"
    );
    let depth = data[8];
    let color = data[9];
    let valid_depth = match color {
        0 => matches!(depth, 1 | 2 | 4 | 8 | 16),
        2 | 4 | 6 => matches!(depth, 8 | 16),
        3 => matches!(depth, 1 | 2 | 4 | 8),
        _ => false,
    };
    ensure!(
        valid_depth && data[10] == 0 && data[11] == 0 && data[12] <= 1,
        "Invalid PNG IHDR fields"
    );
    Ok(color)
}

fn decode_png(bytes: &[u8]) -> Result<Value> {
    let mut offset = PNG_SIGNATURE.len();
    let mut chunks = 0;
    let mut color = None;
    let mut palette = false;
    let mut saw_data = false;
    let mut nonempty_data = false;
    let mut data_ended = false;
    let mut complete = false;
    let mut v2 = None;
    let mut v3 = None;
    while offset < bytes.len() {
        chunks += 1;
        ensure!(chunks <= MAX_CONTAINER_CHUNKS, "Too many PNG chunks");
        let header = region(bytes, offset, 8)?;
        let length = read_be_u32(header, 0)? as usize;
        let kind = &header[4..8];
        ensure!(
            kind.iter().all(u8::is_ascii_alphabetic) && kind[2].is_ascii_uppercase(),
            "Invalid PNG chunk type"
        );
        let data_offset = offset.checked_add(8).context("PNG offset overflow")?;
        let data = region(bytes, data_offset, length)?;
        let crc_offset = data_offset
            .checked_add(length)
            .context("PNG length overflow")?;
        let crc = read_be_u32(bytes, crc_offset)?;
        let mut checksum = crc32fast::Hasher::new();
        checksum.update(kind);
        checksum.update(data);
        ensure!(checksum.finalize() == crc, "PNG chunk CRC mismatch");
        offset = crc_offset.checked_add(4).context("PNG length overflow")?;
        ensure!(
            color.is_some() || kind == b"IHDR",
            "PNG must begin with IHDR"
        );
        if saw_data && kind != b"IDAT" {
            data_ended = true;
        }
        match kind {
            b"IHDR" => {
                ensure!(
                    color.is_none() && chunks == 1,
                    "Duplicate or misplaced PNG IHDR"
                );
                color = Some(validate_png_header(data)?);
            }
            b"PLTE" => {
                ensure!(
                    !palette
                        && !saw_data
                        && !data.is_empty()
                        && data.len() <= 768
                        && data.len() % 3 == 0,
                    "Invalid PNG palette chunk"
                );
                palette = true;
            }
            b"IDAT" => {
                ensure!(!data_ended, "PNG image-data chunks must be consecutive");
                ensure!(
                    color != Some(3) || palette,
                    "Indexed PNG is missing its palette"
                );
                saw_data = true;
                nonempty_data |= !data.is_empty();
            }
            b"IEND" => {
                ensure!(
                    data.is_empty() && saw_data && nonempty_data,
                    "Invalid or incomplete PNG image envelope"
                );
                ensure!(offset == bytes.len(), "Trailing data after PNG IEND");
                complete = true;
                break;
            }
            b"tEXt" | b"zTXt" | b"iTXt" => {
                if let Some((key, text)) = png_text(kind, data)? {
                    let slot = match key {
                        PngCardKey::V2 => &mut v2,
                        PngCardKey::V3 => &mut v3,
                    };
                    ensure!(
                        slot.is_none(),
                        "Duplicate character-card PNG metadata is ambiguous"
                    );
                    *slot = Some(text);
                }
            }
            _ => ensure!(
                kind[0].is_ascii_lowercase(),
                "Unsupported critical PNG chunk"
            ),
        }
    }
    ensure!(complete, "Truncated PNG: missing IEND");
    // Align with SillyTavern (`character-card-parser`): prefer `ccv3` when present,
    // fall back to `chara` if `ccv3` fails to decode, and accept V1/V2/V3 payloads
    // under either keyword.
    let mut candidates = Vec::with_capacity(2);
    if let Some(text) = v3 {
        candidates.push(text);
    }
    if let Some(text) = v2 {
        candidates.push(text);
    }
    if candidates.is_empty() {
        bail!("This PNG image has no embedded character-card metadata; a plain image is not a character card")
    }
    let mut first_err = None;
    for text in candidates {
        match decode_card_text(&text).and_then(normalize_png_card_value) {
            Ok(value) => return Ok(value),
            Err(err) => {
                if first_err.is_none() {
                    first_err = Some(err);
                }
            }
        }
    }
    Err(first_err.expect("PNG candidate loop had at least one error"))
}

#[derive(Clone, Copy)]
enum Endian {
    Little,
    Big,
}

impl Endian {
    fn u16(self, bytes: &[u8], offset: usize) -> Result<u16> {
        let word = region(bytes, offset, 2)?.try_into()?;
        Ok(match self {
            Self::Little => u16::from_le_bytes(word),
            Self::Big => u16::from_be_bytes(word),
        })
    }

    fn u32(self, bytes: &[u8], offset: usize) -> Result<u32> {
        let word = region(bytes, offset, 4)?.try_into()?;
        Ok(match self {
            Self::Little => u32::from_le_bytes(word),
            Self::Big => u32::from_be_bytes(word),
        })
    }
}

fn user_comment_text(bytes: &[u8], endian: Endian) -> Result<Vec<u8>> {
    ensure!(
        bytes.len() <= MAX_METADATA_TEXT_BYTES + 8,
        "EXIF character-card comment exceeds the 48 MiB limit"
    );
    let text = if let Some(text) = bytes.strip_prefix(b"UNICODE\0") {
        let (endian, text) = if let Some(text) = text.strip_prefix(b"\xff\xfe") {
            (Endian::Little, text)
        } else if let Some(text) = text.strip_prefix(b"\xfe\xff") {
            (Endian::Big, text)
        } else {
            (endian, text)
        };
        ensure!(text.len() % 2 == 0, "Truncated UTF-16 EXIF UserComment");
        let units = (0..text.len())
            .step_by(2)
            .map(|offset| endian.u16(text, offset))
            .collect::<Result<Vec<_>>>()?;
        String::from_utf16(&units).context("Invalid UTF-16 EXIF UserComment")?
    } else {
        ensure!(
            !bytes.starts_with(b"JIS\0\0\0\0\0"),
            "Unsupported JIS EXIF UserComment encoding"
        );
        let text = bytes
            .strip_prefix(b"ASCII\0\0\0")
            .or_else(|| bytes.strip_prefix(&[0; 8]))
            .unwrap_or(bytes);
        std::str::from_utf8(text)
            .context("Invalid UTF-8 EXIF UserComment")?
            .to_string()
    };
    Ok(text.trim_end_matches('\0').as_bytes().to_vec())
}

fn exif_comment(data: &[u8]) -> Result<Option<Vec<u8>>> {
    let tiff = data.strip_prefix(b"Exif\0\0").unwrap_or(data);
    region(tiff, 0, 8)?;
    let endian = match &tiff[..2] {
        b"II" => Endian::Little,
        b"MM" => Endian::Big,
        _ => bail!("Invalid EXIF TIFF byte order"),
    };
    ensure!(endian.u16(tiff, 2)? == 42, "Invalid EXIF TIFF header");
    let first = endian.u32(tiff, 4)? as usize;
    if first == 0 {
        return Ok(None);
    }
    let mut pending = vec![first];
    let mut visited = HashSet::new();
    let mut comment = None;
    while let Some(offset) = pending.pop() {
        ensure!(
            offset >= 8 && visited.insert(offset),
            "Duplicate or cyclic EXIF directories"
        );
        ensure!(
            visited.len() <= MAX_EXIF_DIRECTORIES,
            "Too many EXIF directories"
        );
        let count = endian.u16(tiff, offset)? as usize;
        ensure!(count <= MAX_EXIF_ENTRIES, "Too many EXIF directory entries");
        let entries_offset = offset
            .checked_add(2)
            .context("EXIF directory offset overflow")?;
        let table_size = count
            .checked_mul(12)
            .context("EXIF directory length overflow")?;
        region(
            tiff,
            entries_offset,
            table_size
                .checked_add(4)
                .context("EXIF directory length overflow")?,
        )?;
        for index in 0..count {
            let entry = entries_offset + index * 12;
            let tag = endian.u16(tiff, entry)?;
            let field_type = endian.u16(tiff, entry + 2)?;
            let count = endian.u32(tiff, entry + 4)? as usize;
            match tag {
                0x8769 => {
                    ensure!(
                        field_type == 4 && count == 1,
                        "Invalid EXIF subdirectory pointer"
                    );
                    let pointer = endian.u32(tiff, entry + 8)? as usize;
                    ensure!(pointer != 0, "Invalid empty EXIF subdirectory pointer");
                    pending.push(pointer);
                }
                0x9286 => {
                    ensure!(
                        comment.is_none(),
                        "Duplicate EXIF UserComment character-card metadata is ambiguous"
                    );
                    ensure!(
                        field_type == 7 && count > 0 && count <= MAX_METADATA_TEXT_BYTES + 8,
                        "Invalid EXIF UserComment type or size"
                    );
                    let pointer = if count <= 4 {
                        entry + 8
                    } else {
                        endian.u32(tiff, entry + 8)? as usize
                    };
                    let text = region(tiff, pointer, count)?;
                    comment = Some(user_comment_text(text, endian)?);
                }
                _ => {}
            }
        }
        let next = endian.u32(tiff, entries_offset + table_size)? as usize;
        if next != 0 {
            pending.push(next);
        }
        ensure!(
            pending.len() <= MAX_EXIF_DIRECTORIES,
            "Too many EXIF directory pointers"
        );
    }
    Ok(comment)
}

fn decode_jpeg(bytes: &[u8]) -> Result<Value> {
    ensure!(
        bytes.ends_with(b"\xff\xd9"),
        "Truncated JPEG: missing final end marker"
    );
    let mut offset = 2;
    let mut segments = 0;
    let mut exif = None;
    let mut saw_exif = false;
    let mut frame_components = None;
    let mut saw_scan = false;
    while offset < bytes.len() {
        segments += 1;
        ensure!(segments <= MAX_CONTAINER_CHUNKS, "Too many JPEG segments");
        ensure!(
            region(bytes, offset, 1)? == b"\xff",
            "Invalid JPEG segment marker"
        );
        while bytes.get(offset) == Some(&0xff) {
            offset += 1;
        }
        let marker = *region(bytes, offset, 1)?.first().unwrap();
        offset += 1;
        if marker == 0xd9 {
            ensure!(offset == bytes.len(), "Trailing data after JPEG end marker");
            break;
        }
        if marker == 0x01 {
            continue;
        }
        ensure!(
            marker >= 0xc0 && marker != 0xd8 && !(0xd0..=0xd7).contains(&marker),
            "Invalid JPEG header marker"
        );
        let length = u16::from_be_bytes(region(bytes, offset, 2)?.try_into()?) as usize;
        ensure!(length >= 2, "Invalid JPEG segment length");
        let data = region(bytes, offset + 2, length - 2)?;
        offset = offset
            .checked_add(length)
            .context("JPEG segment length overflow")?;
        if matches!(marker, 0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf) {
            ensure!(frame_components.is_none(), "Duplicate JPEG frame header");
            region(data, 0, 6)?;
            let height = u16::from_be_bytes(data[1..3].try_into()?);
            let width = u16::from_be_bytes(data[3..5].try_into()?);
            let count = data[5] as usize;
            ensure!(
                (1..=16).contains(&data[0])
                    && width > 0
                    && height > 0
                    && count > 0
                    && data.len() == 6 + count * 3,
                "Invalid JPEG frame header"
            );
            let mut components = HashSet::new();
            for component in data[6..].chunks_exact(3) {
                ensure!(
                    components.insert(component[0])
                        && (1..=4).contains(&(component[1] >> 4))
                        && (1..=4).contains(&(component[1] & 0xf))
                        && component[2] <= 3,
                    "Invalid JPEG frame component"
                );
            }
            frame_components = Some(components);
        }
        if marker == 0xda {
            let frame = frame_components
                .as_ref()
                .context("JPEG scan is missing its frame header")?;
            let count = *data.first().context("Empty JPEG scan header")? as usize;
            ensure!(
                count > 0 && count <= frame.len() && data.len() == 1 + count * 2 + 3,
                "Invalid JPEG scan header"
            );
            let mut components = HashSet::new();
            for component in data[1..1 + count * 2].chunks_exact(2) {
                ensure!(
                    frame.contains(&component[0])
                        && components.insert(component[0])
                        && (component[1] >> 4) <= 3
                        && (component[1] & 0xf) <= 3,
                    "Invalid JPEG scan component"
                );
            }
            let parameters = &data[1 + count * 2..];
            ensure!(
                parameters[0] <= 63
                    && parameters[1] <= 63
                    && (parameters[2] >> 4) <= 13
                    && (parameters[2] & 0xf) <= 13,
                "Invalid JPEG scan parameters"
            );
            ensure!(
                offset < bytes.len() - 2,
                "JPEG scan is missing compressed image data"
            );
            saw_scan = true;
            break; // The compressed image scan is deliberately not decoded.
        }
        if marker == 0xe1 && data.starts_with(b"Exif\0\0") {
            ensure!(!saw_exif, "Duplicate JPEG EXIF metadata is ambiguous");
            saw_exif = true;
            exif = exif_comment(data)?;
        }
    }
    ensure!(saw_scan, "JPEG image envelope is missing its frame or scan");
    let comment = exif.context("This JPEG image has no embedded EXIF UserComment character card; a plain image is not a character card")?;
    decode_card_text(&comment)
}

fn decode_webp(bytes: &[u8]) -> Result<Value> {
    region(bytes, 0, 12)?;
    ensure!(
        read_le_u32(bytes, 4)? as usize == bytes.len() - 8,
        "Invalid or truncated WebP RIFF size"
    );
    let mut offset = 12;
    let mut chunks = 0;
    let mut exif = None;
    let mut saw_exif = false;
    let mut saw_image = false;
    while offset < bytes.len() {
        chunks += 1;
        ensure!(chunks <= MAX_CONTAINER_CHUNKS, "Too many WebP chunks");
        let header = region(bytes, offset, 8)?;
        let kind = &header[..4];
        let length = read_le_u32(header, 4)? as usize;
        let data_offset = offset
            .checked_add(8)
            .context("WebP chunk offset overflow")?;
        let data = region(bytes, data_offset, length)?;
        offset = data_offset
            .checked_add(length)
            .context("WebP chunk length overflow")?;
        if length % 2 != 0 {
            ensure!(
                region(bytes, offset, 1)? == b"\0",
                "Invalid WebP chunk padding"
            );
            offset += 1;
        }
        match kind {
            b"EXIF" => {
                ensure!(!saw_exif, "Duplicate WebP EXIF metadata is ambiguous");
                saw_exif = true;
                exif = exif_comment(data)?;
            }
            b"VP8 " | b"VP8L" | b"ANMF" => {
                ensure!(!data.is_empty(), "Empty WebP image chunk");
                saw_image = true;
            }
            _ => {}
        }
    }
    ensure!(saw_image, "WebP image envelope is missing image data");
    let comment = exif.context("This WebP image has no embedded EXIF UserComment character card; a plain image is not a character card")?;
    decode_card_text(&comment)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    fn card(v3: bool) -> Value {
        json!({"spec": if v3 {"chara_card_v3"} else {"chara_card_v2"},
            "spec_version": if v3 {"3.0"} else {"2.0"},
            "data": {"name": "星空旅人", "description": "在星空下旅行。", "system_prompt": "保持角色语气。"}})
    }

    fn encoded(value: &Value) -> Vec<u8> {
        base64::engine::general_purpose::STANDARD
            .encode(serde_json::to_vec(value).unwrap())
            .into_bytes()
    }

    fn compressed(bytes: &[u8]) -> Vec<u8> {
        let mut encoder =
            flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(bytes).unwrap();
        encoder.finish().unwrap()
    }

    fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut chunk = (data.len() as u32).to_be_bytes().to_vec();
        chunk.extend_from_slice(kind);
        chunk.extend_from_slice(data);
        let mut crc = crc32fast::Hasher::new();
        crc.update(kind);
        crc.update(data);
        chunk.extend_from_slice(&crc.finalize().to_be_bytes());
        chunk
    }

    fn png(extra_chunks: &[Vec<u8>]) -> Vec<u8> {
        let mut bytes = PNG_SIGNATURE.to_vec();
        bytes.extend(png_chunk(b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0]));
        for chunk in extra_chunks {
            bytes.extend(chunk);
        }
        // A real 1x1 RGBA scanline: filter=0, black, alpha=255.
        bytes.extend(png_chunk(b"IDAT", &compressed(&[0, 0, 0, 0, 255])));
        bytes.extend(png_chunk(b"IEND", &[]));
        bytes
    }

    fn text_chunk(kind: &[u8; 4], key: &str, text: &[u8], zipped: bool) -> Vec<u8> {
        let mut bytes = key.as_bytes().to_vec();
        bytes.push(0);
        let payload = if zipped {
            compressed(text)
        } else {
            text.to_vec()
        };
        match kind {
            b"tEXt" => {}
            b"zTXt" => bytes.push(0),
            b"iTXt" => {
                bytes.extend([u8::from(zipped), 0]);
                bytes.extend(b"zh\0");
                bytes.extend("角色\0".as_bytes());
            }
            _ => unreachable!(),
        }
        bytes.extend(payload);
        png_chunk(kind, &bytes)
    }

    fn push_u16(bytes: &mut Vec<u8>, value: u16, endian: Endian) {
        bytes.extend(match endian {
            Endian::Little => value.to_le_bytes(),
            Endian::Big => value.to_be_bytes(),
        });
    }

    fn push_u32(bytes: &mut Vec<u8>, value: u32, endian: Endian) {
        bytes.extend(match endian {
            Endian::Little => value.to_le_bytes(),
            Endian::Big => value.to_be_bytes(),
        });
    }

    fn put_u32(bytes: &mut [u8], offset: usize, value: u32, endian: Endian) {
        bytes[offset..offset + 4].copy_from_slice(&match endian {
            Endian::Little => value.to_le_bytes(),
            Endian::Big => value.to_be_bytes(),
        });
    }

    fn tiff(comment: &[u8], endian: Endian, duplicate: bool) -> Vec<u8> {
        let mut bytes = match endian {
            Endian::Little => b"II".to_vec(),
            Endian::Big => b"MM".to_vec(),
        };
        push_u16(&mut bytes, 42, endian);
        push_u32(&mut bytes, 8, endian);
        push_u16(&mut bytes, 1, endian);
        push_u16(&mut bytes, 0x8769, endian);
        push_u16(&mut bytes, 4, endian);
        push_u32(&mut bytes, 1, endian);
        push_u32(&mut bytes, 26, endian);
        push_u32(&mut bytes, 0, endian);
        push_u16(&mut bytes, if duplicate { 2 } else { 1 }, endian);
        for _ in 0..if duplicate { 2 } else { 1 } {
            push_u16(&mut bytes, 0x9286, endian);
            push_u16(&mut bytes, 7, endian);
            push_u32(&mut bytes, comment.len() as u32, endian);
            push_u32(&mut bytes, if duplicate { 56 } else { 44 }, endian);
        }
        push_u32(&mut bytes, 0, endian);
        bytes.extend(comment);
        bytes
    }

    fn ascii_comment(value: &Value) -> Vec<u8> {
        let mut bytes = b"ASCII\0\0\0".to_vec();
        bytes.extend(encoded(value));
        bytes.push(0);
        bytes
    }

    fn unicode_comment(value: &Value, endian: Endian, bom: bool) -> Vec<u8> {
        let mut bytes = b"UNICODE\0".to_vec();
        if bom {
            push_u16(&mut bytes, 0xfeff, endian);
        }
        for unit in String::from_utf8(encoded(value)).unwrap().encode_utf16() {
            push_u16(&mut bytes, unit, endian);
        }
        push_u16(&mut bytes, 0, endian);
        bytes
    }

    fn jpeg(segments: &[Vec<u8>]) -> Vec<u8> {
        let mut bytes = b"\xff\xd8".to_vec();
        for segment in segments {
            bytes.extend(b"\xff\xe1");
            bytes.extend(((segment.len() + 2) as u16).to_be_bytes());
            bytes.extend(segment);
        }
        // Metadata/scan envelope fixture; compressed pixels are never decoded.
        bytes.extend(b"\xff\xc0\0\x0b\x08\0\x01\0\x01\x01\x01\x11\0");
        bytes.extend(b"\xff\xda\0\x08\x01\x01\0\0\x3f\0\0\xff\xd9");
        bytes
    }

    fn jpeg_exif(tiff: &[u8]) -> Vec<u8> {
        let mut data = b"Exif\0\0".to_vec();
        data.extend(tiff);
        data
    }

    fn webp_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut bytes = kind.to_vec();
        bytes.extend((data.len() as u32).to_le_bytes());
        bytes.extend(data);
        if data.len() % 2 != 0 {
            bytes.push(0);
        }
        bytes
    }

    fn webp(extra: &[Vec<u8>]) -> Vec<u8> {
        let mut chunks = webp_chunk(b"VP8X", &[8, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        // 1x1 VP8L frame header; this fixture exercises container metadata only.
        chunks.extend(webp_chunk(b"VP8L", &[0x2f, 0, 0, 0, 0]));
        for chunk in extra {
            chunks.extend(chunk);
        }
        let mut bytes = b"RIFF".to_vec();
        bytes.extend(((chunks.len() + 4) as u32).to_le_bytes());
        bytes.extend(b"WEBP");
        bytes.extend(chunks);
        bytes
    }

    #[test]
    fn json_file_sniff_preserves_unicode_and_rejects_invalid_or_oversized_content() {
        for v3 in [false, true] {
            let value = card(v3);
            let mut raw = b"\xef\xbb\xbf \n".to_vec();
            raw.extend(serde_json::to_vec(&value).unwrap());
            assert_eq!(decode_character_card_file(&raw).unwrap(), value);
        }
        for bytes in [
            b"{broken}".as_slice(),
            b"{\"name\":\"\xff\"}",
            b"[]",
            b"GIF89a",
            b"PK\x03\x04",
        ] {
            assert!(decode_character_card_file(bytes).is_err());
        }
        let mut large_json = vec![b' '; MAX_CHARACTER_CARD_JSON_BYTES + 1];
        large_json[0] = b'{';
        assert!(decode_character_card_file(&large_json)
            .unwrap_err()
            .to_string()
            .contains("32 MiB"));
        assert!(
            decode_character_card_file(&vec![0; MAX_CHARACTER_CARD_FILE_BYTES + 1])
                .unwrap_err()
                .to_string()
                .contains("64 MiB")
        );
        // Verify large Tavern cards with >2 MiB base64 metadata decode cleanly.
        let large_lore = json!({
            "spec": "chara_card_v2",
            "spec_version": "2.0",
            "data": {
                "name": "LargeLoreCard",
                "description": "x".repeat(2_200_000)
            }
        });
        let large_png = png(&[text_chunk(b"tEXt", "chara", &encoded(&large_lore), false)]);
        assert_eq!(decode_character_card_file(&large_png).unwrap()["data"]["name"], "LargeLoreCard");
    }

    #[test]
    fn png_standard_text_and_apng_prefer_ccv3_with_fallback_and_cross_spec_tolerance() {
        let v2 = card(false);
        let v3 = card(true);
        let v1_flat = json!({"name": "FlatV1", "description": "Legacy V1 flat card."});
        let simple = png(&[text_chunk(b"tEXt", "ChArA", &encoded(&v2), false)]);
        assert_eq!(decode_character_card_file(&simple).unwrap(), v2);
        let mut fc = Vec::new();
        for value in [0_u32, 1, 1, 0, 0] {
            fc.extend(value.to_be_bytes());
        }
        fc.extend([0, 1, 0, 10, 0, 0]);
        let animated = png(&[
            png_chunk(b"acTL", &[0, 0, 0, 1, 0, 0, 0, 0]),
            png_chunk(b"fcTL", &fc),
            text_chunk(b"tEXt", "chara", &encoded(&v2), false),
            text_chunk(b"tEXt", "ccv3", &encoded(&v3), false),
        ]);
        assert_eq!(decode_character_card_file(&animated).unwrap(), v3);

        // `chara` carrying V3 JSON and `ccv3` carrying V2 or V1 flat JSON must all succeed.
        assert_eq!(
            decode_character_card_file(&png(&[text_chunk(b"tEXt", "chara", &encoded(&v3), false)]))
                .unwrap(),
            v3
        );
        assert_eq!(
            decode_character_card_file(&png(&[text_chunk(b"tEXt", "CCV3", &encoded(&v2), false)]))
                .unwrap(),
            v2
        );
        assert_eq!(
            decode_character_card_file(&png(&[text_chunk(
                b"tEXt",
                "ccv3",
                &encoded(&v1_flat),
                false
            )]))
            .unwrap(),
            v1_flat
        );

        // Corrupt or non-card `ccv3` falls back cleanly to valid `chara`.
        for bad_ccv3 in [
            text_chunk(b"tEXt", "ccv3", b"not-base64!!!", false),
            text_chunk(b"tEXt", "ccv3", &encoded(&json!({})), false),
            text_chunk(
                b"tEXt",
                "ccv3",
                &encoded(&json!({"spec": "unsupported_spec", "data": {"name": "X"}})),
                false,
            ),
        ] {
            assert_eq!(
                decode_character_card_file(&png(&[
                    text_chunk(b"tEXt", "chara", &encoded(&v2), false),
                    bad_ccv3
                ]))
                .unwrap(),
                v2
            );
        }

        // Genuinely non-card or unsupported-spec payloads without a valid fallback still fail.
        for invalid in [
            json!({}),
            json!({"foo": "bar"}),
            json!({"spec": "lorebook_v2", "data": {"name": "NotACard"}}),
            json!({"spec": "chara_card_v2", "data": "not-an-object"}),
        ] {
            assert!(decode_character_card_file(&png(&[text_chunk(
                b"tEXt",
                "chara",
                &encoded(&invalid),
                false
            )]))
            .is_err());
        }
    }

    #[test]
    fn png_compressed_and_international_text_follow_bounded_encoding() {
        let value = card(false);
        for (kind, zipped) in [(b"zTXt", true), (b"iTXt", false), (b"iTXt", true)] {
            let bytes = png(&[text_chunk(kind, "chara", &encoded(&value), zipped)]);
            assert_eq!(decode_character_card_file(&bytes).unwrap(), value);
        }
        let mut bad_method = b"chara\0\x01".to_vec();
        bad_method.extend(compressed(&encoded(&value)));
        assert!(decode_character_card_file(&png(&[png_chunk(b"zTXt", &bad_method)])).is_err());
        assert!(decode_character_card_file(&png(&[png_chunk(
            b"iTXt",
            b"chara\0\0\0unterminated"
        )]))
        .is_err());
        let mut nonstandard_method = b"chara\0\0\x01\0\0".to_vec();
        nonstandard_method.extend(encoded(&value));
        assert!(
            decode_character_card_file(&png(&[png_chunk(b"iTXt", &nonstandard_method)])).is_err()
        );
    }

    #[test]
    fn png_crc_chunk_lengths_required_envelope_and_metadata_ambiguity_are_checked() {
        let chunk = text_chunk(b"tEXt", "chara", &encoded(&card(false)), false);
        let valid = png(&[chunk.clone()]);
        for length in [7, 8, 12, valid.len() - 1, valid.len() - 12] {
            assert!(decode_character_card_file(&valid[..length]).is_err());
        }
        let mut corrupt = valid.clone();
        corrupt[33 + 8] ^= 1;
        assert!(decode_character_card_file(&corrupt)
            .unwrap_err()
            .to_string()
            .contains("CRC"));
        let mut malformed = valid.clone();
        malformed[33..37].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(decode_character_card_file(&malformed).is_err());
        let mut trailing = valid;
        trailing.push(0);
        assert!(decode_character_card_file(&trailing).is_err());
        assert!(decode_character_card_file(&png(&[chunk.clone(), chunk]))
            .unwrap_err()
            .to_string()
            .contains("Duplicate"));
        assert!(decode_character_card_file(&png(&[]))
            .unwrap_err()
            .to_string()
            .contains("no embedded"));
        let mut no_image = PNG_SIGNATURE.to_vec();
        no_image.extend(png_chunk(b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0]));
        no_image.extend(png_chunk(b"IEND", &[]));
        assert!(decode_character_card_file(&no_image).is_err());
    }

    #[test]
    fn png_compression_bombs_truncated_streams_and_trailing_stream_bytes_reject() {
        let text = encoded(&card(false));
        let mut truncated = compressed(&text);
        truncated.truncate(truncated.len() - 1);
        let mut trailing = compressed(&text);
        trailing.push(0);
        for compressed_text in [
            truncated,
            trailing,
            compressed(&vec![b'A'; MAX_METADATA_TEXT_BYTES + 1]),
        ] {
            let mut data = b"chara\0\0".to_vec();
            data.extend(compressed_text);
            assert!(decode_character_card_file(&png(&[png_chunk(b"zTXt", &data)])).is_err());
        }
        assert!(decode_character_card_file(&png(&[text_chunk(
            b"tEXt",
            "chara",
            &vec![b'A'; MAX_METADATA_TEXT_BYTES + 1],
            false
        )]))
        .is_err());
    }

    #[test]
    fn metadata_base64_utf8_json_and_keyword_version_must_all_be_valid() {
        for text in [
            b"%%%".to_vec(),
            base64::engine::general_purpose::STANDARD
                .encode([0xff])
                .into_bytes(),
            base64::engine::general_purpose::STANDARD
                .encode(b"{broken}")
                .into_bytes(),
            base64::engine::general_purpose::STANDARD
                .encode(b"[]")
                .into_bytes(),
        ] {
            assert!(decode_character_card_file(&png(&[text_chunk(
                b"tEXt", "chara", &text, false
            )]))
            .is_err());
        }
        let oversized = json!({"data":"x".repeat(MAX_CHARACTER_CARD_JSON_BYTES)});
        assert!(decode_character_card_file(&png(&[text_chunk(
            b"tEXt",
            "chara",
            &encoded(&oversized),
            false
        )]))
        .is_err());
    }

    #[test]
    fn jpeg_and_webp_extract_explicit_exif_ascii_and_unicode_user_comments() {
        for v3 in [false, true] {
            let value = card(v3);
            for endian in [Endian::Little, Endian::Big] {
                for comment in [
                    ascii_comment(&value),
                    encoded(&value),
                    unicode_comment(&value, endian, false),
                ] {
                    let metadata = tiff(&comment, endian, false);
                    assert_eq!(
                        decode_character_card_file(&jpeg(&[jpeg_exif(&metadata)])).unwrap(),
                        value
                    );
                    assert_eq!(
                        decode_character_card_file(&webp(&[webp_chunk(b"EXIF", &metadata)]))
                            .unwrap(),
                        value
                    );
                    assert_eq!(
                        decode_character_card_file(&webp(&[webp_chunk(
                            b"EXIF",
                            &jpeg_exif(&metadata)
                        )]))
                        .unwrap(),
                        value
                    );
                }
            }
            // UTF-16 BOM takes precedence over the TIFF directory byte order.
            let metadata = tiff(
                &unicode_comment(&value, Endian::Little, true),
                Endian::Big,
                false,
            );
            assert_eq!(
                decode_character_card_file(&jpeg(&[jpeg_exif(&metadata)])).unwrap(),
                value
            );
        }
    }

    #[test]
    fn exif_offsets_remain_chunk_local_and_cycles_entries_and_duplicates_reject() {
        let valid = tiff(&ascii_comment(&card(false)), Endian::Little, false);
        let mut outside = valid.clone();
        put_u32(&mut outside, 36, valid.len() as u32 + 8, Endian::Little);
        let mut cycle = valid.clone();
        put_u32(&mut cycle, 40, 26, Endian::Little);
        let mut oversized_table = valid.clone();
        oversized_table[8..10].copy_from_slice(&((MAX_EXIF_ENTRIES + 1) as u16).to_le_bytes());
        let mut bad_header = valid.clone();
        bad_header[2] = 0;
        let duplicate = tiff(&ascii_comment(&card(false)), Endian::Little, true);
        for malformed in [outside, cycle, oversized_table, bad_header, duplicate] {
            let mut container = vec![webp_chunk(b"EXIF", &malformed)];
            container.push(webp_chunk(b"XMP ", &vec![b'X'; 1024]));
            assert!(decode_character_card_file(&webp(&container)).is_err());
            assert!(decode_character_card_file(&jpeg(&[jpeg_exif(&malformed)])).is_err());
        }
        assert!(decode_character_card_file(&webp(&[
            webp_chunk(b"EXIF", &valid),
            webp_chunk(b"EXIF", &valid)
        ]))
        .is_err());
        assert!(
            decode_character_card_file(&jpeg(&[jpeg_exif(&valid), jpeg_exif(&valid)])).is_err()
        );
    }

    #[test]
    fn jpeg_webp_bounds_padding_and_missing_comment_fail_without_xmp_fallback() {
        let value = card(false);
        let metadata = tiff(&ascii_comment(&value), Endian::Little, false);
        let valid_jpeg = jpeg(&[jpeg_exif(&metadata)]);
        let frame_marker = valid_jpeg
            .windows(2)
            .position(|word| word == b"\xff\xc0")
            .unwrap();
        let scan_marker = valid_jpeg
            .windows(2)
            .position(|word| word == b"\xff\xda")
            .unwrap();
        let mut metadata_only = valid_jpeg[..frame_marker].to_vec();
        metadata_only.extend(b"\xff\xd9");
        assert!(decode_character_card_file(&metadata_only).is_err());
        let mut missing_frame = valid_jpeg[..frame_marker].to_vec();
        missing_frame.extend(&valid_jpeg[scan_marker..]);
        assert!(decode_character_card_file(&missing_frame).is_err());
        let mut empty_scan = valid_jpeg[..scan_marker].to_vec();
        empty_scan.extend(b"\xff\xda\0\x02\0\xff\xd9");
        assert!(decode_character_card_file(&empty_scan).is_err());
        let mut missing_data = valid_jpeg.clone();
        missing_data.remove(missing_data.len() - 3);
        assert!(decode_character_card_file(&missing_data).is_err());
        assert!(decode_character_card_file(&valid_jpeg[..valid_jpeg.len() - 1]).is_err());
        let mut bad_jpeg_length = valid_jpeg.clone();
        bad_jpeg_length[4..6].copy_from_slice(&u16::MAX.to_be_bytes());
        assert!(decode_character_card_file(&bad_jpeg_length).is_err());
        let valid_webp = webp(&[webp_chunk(b"EXIF", &metadata)]);
        assert!(decode_character_card_file(&valid_webp[..valid_webp.len() - 1]).is_err());
        let mut bad_size = valid_webp;
        put_u32(&mut bad_size, 4, u32::MAX, Endian::Little);
        assert!(decode_character_card_file(&bad_size).is_err());
        let mut padding = webp_chunk(b"XMP ", &[1]);
        *padding.last_mut().unwrap() = 1;
        assert!(
            decode_character_card_file(&webp(&[webp_chunk(b"EXIF", &metadata), padding])).is_err()
        );
        assert!(
            decode_character_card_file(&webp(&[webp_chunk(b"XMP ", &encoded(&value))]))
                .unwrap_err()
                .to_string()
                .contains("no embedded")
        );
        let mut xmp = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
        xmp.extend(encoded(&value));
        assert!(decode_character_card_file(&jpeg(&[xmp]))
            .unwrap_err()
            .to_string()
            .contains("no embedded"));
        let mut unicode_odd = b"UNICODE\0".to_vec();
        unicode_odd.push(1);
        assert!(decode_character_card_file(&jpeg(&[jpeg_exif(&tiff(
            &unicode_odd,
            Endian::Little,
            false
        ))]))
        .is_err());
    }
}
