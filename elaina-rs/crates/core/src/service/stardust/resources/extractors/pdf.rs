use super::{MAX_DEPTH, MAX_EVENTS, MAX_STREAM_BYTES, append, invalid, limit, no_text};
use crate::domain::stardust::resources::{ExtractedResource, ResourceKind, ResourcePage};
use crate::{AppError, Result};
use lopdf::{Document, Encoding, LoadOptions, Object, ObjectStream, Stream, content::Content};
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashSet},
};

const MAX_OBJECTS: usize = 20_000;
const MAX_CMAP_BYTES: usize = 256 * 1024;
const MAX_CMAP_MAPPINGS: u64 = 65_536;
const MAX_AGGREGATE_STREAM: usize = 16 * 1024 * 1024;

#[derive(Default)]
struct LoadBudget {
    objects: usize,
    nodes: usize,
    streams: usize,
    failure: Option<String>,
}
thread_local! { static LOAD_BUDGET: RefCell<LoadBudget> = RefCell::new(LoadBudget::default()); }

fn inspect_object(object: &Object, depth: usize, nodes: &mut usize) -> Result<()> {
    *nodes += 1;
    if depth > MAX_DEPTH || *nodes > MAX_EVENTS {
        return Err(limit("PDF object complexity"));
    }
    match object {
        Object::Array(values) => {
            for value in values {
                inspect_object(value, depth + 1, nodes)?;
            }
        }
        Object::Dictionary(dict) => {
            for (_, value) in dict.iter() {
                inspect_object(value, depth + 1, nodes)?;
            }
        }
        Object::Stream(stream) => {
            for (_, value) in stream.dict.iter() {
                inspect_object(value, depth + 1, nodes)?;
            }
            validate_decode_params(stream)?;
        }
        _ => {}
    }
    Ok(())
}

fn validate_decode_params(stream: &Stream) -> Result<()> {
    fn check(value: &Object) -> Result<()> {
        match value {
            Object::Null => Ok(()),
            Object::Array(items) => {
                if items.len() > 8 {
                    return Err(limit("PDF filter chain"));
                }
                for item in items {
                    check(item)?;
                }
                Ok(())
            }
            Object::Dictionary(dict) => {
                for (key, max) in [
                    (b"Columns".as_slice(), 8192),
                    (b"Colors".as_slice(), 4),
                    (b"BitsPerComponent".as_slice(), 16),
                ] {
                    if let Ok(value) = dict.get(key) {
                        let n = value.as_i64().map_err(invalid)?;
                        if n <= 0 || n > max {
                            return Err(limit("PDF predictor dimensions"));
                        }
                    }
                }
                Ok(())
            }
            _ => Err(invalid("indirect/invalid PDF DecodeParms is unsupported")),
        }
    }
    if let Ok(value) = stream.dict.get(b"DecodeParms") {
        check(value)?;
    }
    Ok(())
}

fn whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0 | 12)
}
fn skip_space(bytes: &[u8], position: &mut usize) {
    loop {
        while bytes.get(*position).is_some_and(|b| whitespace(*b)) {
            *position += 1;
        }
        if bytes.get(*position) == Some(&b'%') {
            while bytes
                .get(*position)
                .is_some_and(|b| !matches!(b, b'\n' | b'\r'))
            {
                *position += 1;
            }
        } else {
            break;
        }
    }
}
fn token<'a>(bytes: &'a [u8], position: &mut usize) -> Result<&'a [u8]> {
    skip_space(bytes, position);
    let start = *position;
    while bytes
        .get(*position)
        .is_some_and(|b| !whitespace(*b) && !b"()<>[]{}/%".contains(b))
    {
        *position += 1;
    }
    if start == *position {
        return Err(invalid("PDF invalid xref token"));
    }
    Ok(&bytes[start..*position])
}

/// Extract only a small direct trailer/stream dictionary. The content parser
/// decodes escaped names for us, so `/Col#75mns` cannot bypass predictor checks.
/// No stream is opened or decompressed during this preflight.
fn xref_dictionary(bytes: &[u8], position: &mut usize) -> Result<lopdf::Dictionary> {
    skip_space(bytes, position);
    let start = *position;
    if bytes.get(start..start + 2) != Some(b"<<") {
        return Err(invalid("PDF xref dictionary missing"));
    }
    let mut depth = 0usize;
    while *position < bytes.len() {
        if *position - start > 65_536 {
            return Err(limit("PDF xref dictionary bytes"));
        }
        match bytes[*position] {
            b'%' => {
                while bytes
                    .get(*position)
                    .is_some_and(|b| !matches!(b, b'\n' | b'\r'))
                {
                    *position += 1;
                }
            }
            b'(' => {
                *position += 1;
                let mut strings = 1usize;
                while strings > 0 {
                    if *position >= bytes.len() || *position - start > 65_536 {
                        return Err(invalid("PDF truncated xref literal"));
                    }
                    match bytes[*position] {
                        b'\\' => {
                            *position += 1;
                            if bytes.get(*position) == Some(&b'\r')
                                && bytes.get(*position + 1) == Some(&b'\n')
                            {
                                *position += 1;
                            }
                        }
                        b'(' => {
                            strings += 1;
                            if strings > MAX_DEPTH {
                                return Err(limit("PDF xref literal nesting"));
                            }
                        }
                        b')' => strings -= 1,
                        _ => {}
                    }
                    *position += 1;
                }
            }
            b'<' if bytes.get(*position + 1) == Some(&b'<') => {
                depth += 1;
                if depth > MAX_DEPTH {
                    return Err(limit("PDF xref dictionary nesting"));
                }
                *position += 2;
            }
            b'>' if bytes.get(*position + 1) == Some(&b'>') => {
                if depth == 0 {
                    return Err(invalid("PDF xref dictionary nesting"));
                }
                depth -= 1;
                *position += 2;
                if depth == 0 {
                    let mut encoded = bytes[start..*position].to_vec();
                    encoded.extend_from_slice(b" preflight");
                    let parsed = Content::decode_strict(&encoded).map_err(invalid)?;
                    if parsed.operations.len() != 1 || parsed.operations[0].operands.len() != 1 {
                        return Err(invalid("PDF xref dictionary shape"));
                    }
                    let dict = parsed.operations[0].operands[0]
                        .as_dict()
                        .map_err(invalid)?
                        .clone();
                    inspect_object(&Object::Dictionary(dict.clone()), 0, &mut 0)?;
                    return Ok(dict);
                }
            }
            b'<' => {
                *position += 1;
                while bytes.get(*position).is_some_and(|b| *b != b'>') {
                    if *position - start > 65_536 {
                        return Err(limit("PDF xref hex literal"));
                    }
                    *position += 1;
                }
                if bytes.get(*position) != Some(&b'>') {
                    return Err(invalid("PDF truncated xref hex literal"));
                }
                *position += 1;
            }
            _ => *position += 1,
        }
    }
    Err(invalid("PDF truncated xref dictionary"))
}

fn preflight_xrefs(bytes: &[u8]) -> Result<()> {
    let marker = bytes
        .windows(9)
        .rposition(|w| w == b"startxref")
        .ok_or_else(|| invalid("PDF startxref missing"))?;
    let mut position = marker + 9;
    let start: usize = std::str::from_utf8(token(bytes, &mut position)?)
        .map_err(invalid)?
        .parse()
        .map_err(invalid)?;
    let mut pending = vec![start];
    let mut seen = HashSet::new();
    while let Some(offset) = pending.pop() {
        if !seen.insert(offset) {
            continue;
        }
        if seen.len() > 64 {
            return Err(limit("PDF xref revision chain"));
        }
        if offset >= bytes.len() {
            return Err(invalid("PDF xref offset outside file"));
        }
        let mut position = offset;
        let first = token(bytes, &mut position)?;
        let is_stream = first != b"xref";
        if is_stream {
            std::str::from_utf8(first)
                .map_err(invalid)?
                .parse::<u32>()
                .map_err(invalid)?;
            std::str::from_utf8(token(bytes, &mut position)?)
                .map_err(invalid)?
                .parse::<u16>()
                .map_err(invalid)?;
            if token(bytes, &mut position)? != b"obj" {
                return Err(invalid("PDF xref stream object header"));
            }
        } else {
            let mut found = false;
            for _ in 0..MAX_OBJECTS * 5 {
                if position - offset > 2 * 1024 * 1024 {
                    return Err(limit("PDF xref table bytes"));
                }
                if token(bytes, &mut position)? == b"trailer" {
                    found = true;
                    break;
                }
            }
            if !found {
                return Err(limit("PDF xref table entries"));
            }
        }
        let dict = xref_dictionary(bytes, &mut position)?;
        let size = dict
            .get(b"Size")
            .and_then(Object::as_i64)
            .map_err(invalid)?;
        if size <= 0 || size > MAX_OBJECTS as i64 + 1 {
            return Err(limit("PDF xref object count"));
        }
        if is_stream {
            if !dict.has_type(b"XRef") {
                return Err(invalid("PDF xref stream type"));
            }
            validate_decode_params(&Stream::new(dict.clone(), vec![]))?;
            if let Ok(index) = dict.get(b"Index") {
                let values = index.as_array().map_err(invalid)?;
                if values.len() % 2 != 0 || values.len() > MAX_OBJECTS * 2 {
                    return Err(limit("PDF xref index sections"));
                }
                let mut entries = 0i64;
                for pair in values.chunks_exact(2) {
                    let start = pair[0].as_i64().map_err(invalid)?;
                    let count = pair[1].as_i64().map_err(invalid)?;
                    if start < 0
                        || count < 0
                        || start.checked_add(count).is_none_or(|end| end > size)
                    {
                        return Err(invalid("PDF xref index range"));
                    }
                    entries = entries
                        .checked_add(count)
                        .ok_or_else(|| limit("PDF xref entries"))?;
                    if entries > MAX_OBJECTS as i64 {
                        return Err(limit("PDF xref entries"));
                    }
                }
            }
        }
        for key in [b"Prev".as_slice(), b"XRefStm".as_slice()] {
            if let Ok(value) = dict.get(key) {
                let offset: usize = value
                    .as_i64()
                    .map_err(invalid)?
                    .try_into()
                    .map_err(invalid)?;
                pending.push(offset);
            }
        }
    }
    Ok(())
}

fn validate_object_stream(stream: &Stream) -> Result<usize> {
    let count: usize = stream
        .dict
        .get(b"N")
        .and_then(Object::as_i64)
        .map_err(invalid)?
        .try_into()
        .map_err(invalid)?;
    let first: usize = stream
        .dict
        .get(b"First")
        .and_then(Object::as_i64)
        .map_err(invalid)?
        .try_into()
        .map_err(invalid)?;
    if count == 0 || count > 256 || first > 8192 {
        return Err(limit("PDF object stream header/count"));
    }
    let plain = stream
        .get_plain_content_with_limit(MAX_STREAM_BYTES)
        .map_err(invalid)?;
    let header = std::str::from_utf8(
        plain
            .get(..first)
            .ok_or_else(|| invalid("PDF object stream First offset"))?,
    )
    .map_err(invalid)?;
    let numbers: Vec<u32> = header
        .split_whitespace()
        .take(514)
        .map(|n| n.parse().map_err(invalid))
        .collect::<Result<_>>()?;
    if numbers.len() != count * 2 {
        return Err(invalid("PDF object stream count mismatch"));
    }
    let body = &plain[first..];
    let mut ids = HashSet::new();
    let mut offsets = Vec::with_capacity(count);
    for pair in numbers.chunks_exact(2) {
        if pair[0] == 0 || !ids.insert(pair[0]) {
            return Err(invalid("PDF duplicate object stream ID"));
        }
        let offset = pair[1] as usize;
        if offset >= body.len() || offsets.last().is_some_and(|p| *p >= offset) {
            return Err(invalid("PDF overlapping/repeated object stream offsets"));
        }
        offsets.push(offset);
    }
    // lopdf parses each member to the end of the whole stream. First parse
    // disjoint spans so an offset inside another large literal cannot amplify
    // allocation by repeatedly copying that literal.
    for (i, offset) in offsets.iter().enumerate() {
        let end = offsets.get(i + 1).copied().unwrap_or(body.len());
        let header = format!("{} 0 ", numbers[i * 2]);
        let mut content = header.as_bytes().to_vec();
        content.extend_from_slice(&body[*offset..end]);
        let mut dict = lopdf::Dictionary::new();
        dict.set("Type", "ObjStm");
        dict.set("N", 1);
        dict.set("First", header.len() as i64);
        let parsed =
            ObjectStream::new_with_limit(&Stream::new(dict, content), Some(MAX_STREAM_BYTES))
                .map_err(invalid)?;
        if parsed.objects.len() != 1 {
            return Err(invalid("PDF malformed/overlapping object stream member"));
        }
    }
    Ok(plain.len())
}

fn load_filter(id: (u32, u16), object: &mut Object) -> Option<((u32, u16), Object)> {
    LOAD_BUDGET.with(|state| {
        let mut state = state.borrow_mut();
        if state.failure.is_some() {
            return None;
        }
        state.objects += 1;
        let result = (|| {
            if state.objects > MAX_OBJECTS {
                return Err(limit("PDF object count"));
            }
            inspect_object(object, 0, &mut state.nodes)?;
            if let Object::Stream(stream) = object {
                if stream.dict.has_type(b"ObjStm") {
                    state.streams = state
                        .streams
                        .checked_add(validate_object_stream(stream)?)
                        .ok_or_else(|| limit("PDF aggregate object streams"))?;
                    if state.streams > MAX_AGGREGATE_STREAM {
                        return Err(limit("PDF aggregate object streams"));
                    }
                }
            }
            Ok(())
        })();
        if let Err(error) = result {
            state.failure = Some(error.to_string());
            None
        } else {
            Some((id, object.clone()))
        }
    })
}

fn source_code(value: &Object) -> Result<(u32, usize)> {
    let bytes = value.as_str().map_err(invalid)?;
    if bytes.is_empty() || bytes.len() > 4 {
        return Err(invalid("PDF CMap source code width"));
    }
    Ok((
        bytes.iter().fold(0u32, |n, b| (n << 8) | u32::from(*b)),
        bytes.len(),
    ))
}
fn target(value: &Object) -> Result<&[u8]> {
    let bytes = value.as_str().map_err(invalid)?;
    if bytes.is_empty() || bytes.len() > 32 || bytes.len() % 2 != 0 {
        return Err(limit("PDF CMap Unicode sequence width"));
    }
    Ok(bytes)
}

/// ToUnicodeCMap constructs a reverse map for every expanded range. A tiny
/// <00000000>..<FFFFFFFF> range is therefore unsafe even with bounded streams.
fn validate_cmap(bytes: &[u8]) -> Result<u64> {
    if bytes.len() > MAX_CMAP_BYTES {
        return Err(limit("PDF CMap bytes"));
    }
    let content = Content::decode_strict(bytes).map_err(invalid)?;
    let mut mappings = 0u64;
    for op in &content.operations {
        match op.operator.as_str() {
            "endbfchar" => {
                if op.operands.len() % 2 != 0 {
                    return Err(invalid("PDF CMap bfchar operands"));
                }
                for pair in op.operands.chunks_exact(2) {
                    source_code(&pair[0])?;
                    target(&pair[1])?;
                    mappings += 1;
                }
            }
            "endbfrange" => {
                if op.operands.len() % 3 != 0 {
                    return Err(invalid("PDF CMap bfrange operands"));
                }
                for triple in op.operands.chunks_exact(3) {
                    let (start, width) = source_code(&triple[0])?;
                    let (end, end_width) = source_code(&triple[1])?;
                    if end < start || width != end_width {
                        return Err(invalid("PDF CMap invalid source range"));
                    }
                    let count = u64::from(end) - u64::from(start) + 1;
                    mappings = mappings
                        .checked_add(count)
                        .ok_or_else(|| limit("PDF CMap mappings"))?;
                    if mappings > MAX_CMAP_MAPPINGS {
                        return Err(limit("PDF CMap expanded mappings"));
                    }
                    match &triple[2] {
                        Object::Array(values) => {
                            if values.len() as u64 != count {
                                return Err(invalid("PDF CMap range target count"));
                            }
                            for value in values {
                                target(value)?;
                            }
                        }
                        value => {
                            let bytes = target(value)?;
                            let last =
                                u16::from_be_bytes(bytes[bytes.len() - 2..].try_into().unwrap());
                            if bytes.len() > 2 && u64::from(last) + count - 1 > u64::from(u16::MAX)
                            {
                                return Err(invalid("PDF CMap multi-unit target range overflow"));
                            }
                        }
                    }
                }
            }
            "usecmap" => {
                return Err(AppError::Unsupported(
                    "resource_pdf_encoding_unsupported: inherited CMap".into(),
                ));
            }
            _ => {}
        }
        if mappings > MAX_CMAP_MAPPINGS {
            return Err(limit("PDF CMap expanded mappings"));
        }
    }
    Ok(mappings)
}

fn decode_text(out: &mut String, encoding: &Encoding<'_>, bytes: &[u8]) -> Result<()> {
    if let Encoding::UnicodeMapEncoding(map) = encoding {
        let (mut code, mut len) = (0u32, 0u8);
        for byte in bytes {
            if len == 4 {
                append(
                    out,
                    &String::from_utf16_lossy(&map.get_or_replacement_char(code, len)),
                )?;
                code = 0;
                len = 0;
            }
            len += 1;
            code = (code << 8) | u32::from(*byte);
            if let Some(value) = map.get(code, len) {
                append(out, &String::from_utf16_lossy(&value))?;
                code = 0;
                len = 0;
            }
        }
        if len > 0 {
            append(
                out,
                &String::from_utf16_lossy(&map.get_or_replacement_char(code, len)),
            )?;
        }
    } else if matches!(
        encoding,
        Encoding::SimpleEncoding(b"UniGB-UCS2-H" | b"UniGB-UTF16-H")
    ) {
        if bytes.len() % 2 != 0 {
            return Err(invalid("PDF truncated UTF-16 text"));
        }
        for value in char::decode_utf16(
            bytes
                .chunks_exact(2)
                .map(|p| u16::from_be_bytes([p[0], p[1]])),
        ) {
            let value = value.map_err(|_| invalid("PDF invalid UTF-16 text"))?;
            let mut buffer = [0; 4];
            append(out, value.encode_utf8(&mut buffer))?;
        }
    } else {
        // Non-CMap encodings are single-byte or UTF-16BE; an even-sized chunk
        // bounds temporary decoding while preserving UTF-16 code-unit boundaries.
        for chunk in bytes.chunks(1024) {
            append(out, &encoding.bytes_to_string(chunk).map_err(invalid)?)?;
        }
    }
    Ok(())
}
fn collect(
    out: &mut String,
    encoding: &Encoding<'_>,
    values: &[Object],
    depth: usize,
) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err(limit("PDF text array nesting"));
    }
    for value in values {
        match value {
            Object::String(bytes, _) => decode_text(out, encoding, bytes)?,
            Object::Array(values) => collect(out, encoding, values, depth + 1)?,
            Object::Integer(n) if *n < -100 => append(out, " ")?,
            Object::Real(n) if *n < -100.0 => append(out, " ")?,
            _ => {}
        }
    }
    Ok(())
}

pub(super) fn extract(bytes: &[u8]) -> Result<ExtractedResource> {
    preflight_xrefs(bytes)?;
    LOAD_BUDGET.with(|state| *state.borrow_mut() = LoadBudget::default());
    let loaded = Document::load_mem_with_options(
        bytes,
        LoadOptions {
            strict: true,
            filter: Some(load_filter),
            max_decompressed_size: Some(MAX_STREAM_BYTES),
            ..Default::default()
        },
    );
    if let Some(error) = LOAD_BUDGET.with(|s| s.borrow_mut().failure.take()) {
        return Err(invalid(error));
    }
    let document = loaded.map_err(invalid)?;
    if document.is_encrypted()
        || document.was_encrypted()
        || document.trailer.get(b"Encrypt").is_ok()
    {
        return Err(AppError::Unsupported(
            "resource_encrypted_unsupported: encrypted PDF".into(),
        ));
    }
    if document.objects.len() > MAX_OBJECTS {
        return Err(limit("PDF object count"));
    }
    let page_ids: Vec<_> = document.page_iter().take(201).collect();
    if page_ids.is_empty() {
        return Err(invalid("PDF has no pages"));
    }
    if page_ids.len() > 200 {
        return Err(limit("PDF exceeds 200 pages"));
    }
    let mut pages = Vec::with_capacity(page_ids.len());
    let mut output = String::new();
    let (mut stream_bytes, mut cmap_mappings, mut events) = (0usize, 0u64, 0usize);
    // Share font encodings across pages to avoid repeatedly expanding the same CMap.
    let mut encodings: BTreeMap<usize, Encoding<'_>> = BTreeMap::new();
    for (index, page_id) in page_ids.into_iter().enumerate() {
        let fonts = document.get_page_fonts(page_id).map_err(invalid)?;
        let mut names = BTreeMap::new();
        for (name, font) in fonts {
            let key = font as *const lopdf::Dictionary as usize;
            if !encodings.contains_key(&key) {
                let encoding = if let Ok(value) = font.get(b"ToUnicode") {
                    let cmap = match value {
                        Object::Reference(id) => document.get_object(*id).map_err(invalid)?,
                        _ => value,
                    };
                    let stream = cmap.as_stream().map_err(invalid)?;
                    let plain = stream
                        .get_plain_content_with_limit(MAX_CMAP_BYTES)
                        .map_err(invalid)?;
                    cmap_mappings += validate_cmap(&plain)?;
                    stream_bytes = stream_bytes
                        .checked_add(plain.len())
                        .ok_or_else(|| limit("PDF aggregate streams"))?;
                    if cmap_mappings > MAX_CMAP_MAPPINGS {
                        return Err(limit("PDF aggregate CMap mappings"));
                    }
                    // ToUnicode is the authoritative glyph-to-Unicode mapping.
                    // lopdf otherwise prefers /Encoding and silently falls back
                    // to StandardEncoding on malformed CMaps. Require a real,
                    // accepted Unicode map instead of fabricating ASCII text.
                    let mut unicode_font = font.clone();
                    unicode_font.remove(b"Encoding");
                    match unicode_font
                        .get_font_encoding_with_limit(&document, MAX_CMAP_BYTES)
                        .map_err(invalid)?
                    {
                        Encoding::UnicodeMapEncoding(map) => Encoding::UnicodeMapEncoding(map),
                        _ => return Err(AppError::Unsupported(
                            "resource_pdf_encoding_unsupported: ToUnicode map could not be decoded"
                                .into(),
                        )),
                    }
                } else {
                    font.get_font_encoding_with_limit(&document, MAX_CMAP_BYTES)
                        .map_err(invalid)?
                };
                encodings.insert(key, encoding);
            }
            names.insert(name, key);
        }
        let content_bytes = document
            .get_page_content_with_limit(page_id, MAX_STREAM_BYTES)
            .map_err(invalid)?;
        stream_bytes = stream_bytes
            .checked_add(content_bytes.len())
            .ok_or_else(|| limit("PDF aggregate streams"))?;
        if stream_bytes > MAX_AGGREGATE_STREAM {
            return Err(limit("PDF aggregate page/font streams"));
        }
        let content = Content::decode_strict(&content_bytes).map_err(invalid)?;
        events = events
            .checked_add(content.operations.len())
            .ok_or_else(|| limit("PDF content operations"))?;
        if events > MAX_EVENTS {
            return Err(limit("PDF content operations"));
        }
        let mut page_text = String::new();
        let mut font = None;
        for operation in content.operations {
            match operation.operator.as_str() {
                "Tf" => {
                    let name = operation
                        .operands
                        .first()
                        .ok_or_else(|| invalid("PDF missing font operand"))?
                        .as_name()
                        .map_err(invalid)?;
                    font = names.get(name).and_then(|key| encodings.get(key));
                }
                "Tj" | "TJ" | "'" | "\"" => {
                    let encoding =
                        font.ok_or_else(|| invalid("PDF text references an unavailable font"))?;
                    if matches!(operation.operator.as_str(), "'" | "\"")
                        && !page_text.ends_with('\n')
                    {
                        append(&mut page_text, "\n")?;
                    }
                    let operands = if operation.operator == "\"" {
                        operation
                            .operands
                            .get(2..3)
                            .ok_or_else(|| invalid("PDF quote operands"))?
                    } else {
                        operation.operands.as_slice()
                    };
                    collect(&mut page_text, encoding, operands, 0)?;
                }
                "T*" | "ET" if !page_text.is_empty() && !page_text.ends_with('\n') => {
                    append(&mut page_text, "\n")?
                }
                _ => {}
            }
        }
        if !output.is_empty() {
            append(&mut output, "\n")?;
        }
        append(&mut output, &page_text)?;
        pages.push(ResourcePage {
            page: Some((index + 1) as u32),
            text: page_text,
        });
    }
    if output.trim().is_empty() {
        return Err(no_text());
    }
    Ok(ExtractedResource {
        kind: ResourceKind::Document,
        mime_type: "application/pdf".into(),
        text: output,
        pages,
        image: None,
    })
}

#[cfg(test)]
pub(super) fn validate_test_cmap(bytes: &[u8]) -> Result<u64> {
    validate_cmap(bytes)
}

#[cfg(test)]
pub(super) fn validate_test_xrefs(bytes: &[u8]) -> Result<()> {
    preflight_xrefs(bytes)
}
