use super::{MAX_DEPTH, MAX_EVENTS, MAX_STREAM_BYTES, append, invalid, limit, no_text, text};
use crate::domain::stardust::resources::{ExtractedResource, ResourceKind, ResourcePage};
use crate::{AppError, Result};
use quick_xml::{NsReader, events::Event, name::ResolveResult};
use std::{
    collections::{BTreeMap, HashSet},
    io::{Cursor, Read},
};

const TYPES_NS: &[u8] = b"http://schemas.openxmlformats.org/package/2006/content-types";
const RELS_NS: &[u8] = b"http://schemas.openxmlformats.org/package/2006/relationships";
const WORD_NS: &[u8] = b"http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const STRICT_WORD_NS: &[u8] = b"http://purl.oclc.org/ooxml/wordprocessingml/main";
const MAIN_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";
const MIME: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";

#[derive(Debug)]
struct Member {
    size: usize,
    crc: u32,
}
fn number16(bytes: &[u8], p: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(
        bytes
            .get(p..p + 2)
            .ok_or_else(|| invalid("truncated ZIP"))?
            .try_into()
            .unwrap(),
    ))
}
fn number32(bytes: &[u8], p: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(
        bytes
            .get(p..p + 4)
            .ok_or_else(|| invalid("truncated ZIP"))?
            .try_into()
            .unwrap(),
    ))
}

/// Preflight precedes ZipArchive: its central-directory constructor allocates the
/// declared member count and deduplicates names, hiding duplicate entries.
fn preflight(bytes: &[u8]) -> Result<BTreeMap<String, Member>> {
    let eocd = (bytes.len().saturating_sub(65_557)..bytes.len().saturating_sub(21))
        .rev()
        .find(|p| {
            bytes.get(*p..*p + 4) == Some(b"PK\x05\x06")
                && number16(bytes, *p + 20).is_ok_and(|n| *p + 22 + usize::from(n) == bytes.len())
        })
        .ok_or_else(|| invalid("ZIP end record missing"))?;
    let count = usize::from(number16(bytes, eocd + 10)?);
    let central_len = number32(bytes, eocd + 12)? as usize;
    let central = number32(bytes, eocd + 16)? as usize;
    if number16(bytes, eocd + 4)? != 0
        || number16(bytes, eocd + 6)? != 0
        || usize::from(number16(bytes, eocd + 8)?) != count
    {
        return Err(invalid("multipart ZIP is unsupported"));
    }
    if count == 0
        || count > 512
        || central_len > 2 * 1024 * 1024
        || central.checked_add(central_len) != Some(eocd)
    {
        return Err(limit("ZIP64 or excessive ZIP directory"));
    }
    let mut pos = central;
    let mut members = BTreeMap::new();
    let mut ranges = Vec::new();
    for _ in 0..count {
        if bytes.get(pos..pos + 4) != Some(b"PK\x01\x02") {
            return Err(invalid("invalid ZIP central record"));
        }
        let flags = number16(bytes, pos + 8)?;
        let method = number16(bytes, pos + 10)?;
        let crc = number32(bytes, pos + 16)?;
        let compressed = number32(bytes, pos + 20)? as usize;
        let size = number32(bytes, pos + 24)? as usize;
        let name_len = usize::from(number16(bytes, pos + 28)?);
        let extra_len = usize::from(number16(bytes, pos + 30)?);
        let comment_len = usize::from(number16(bytes, pos + 32)?);
        let local = number32(bytes, pos + 42)? as usize;
        if flags & 0x41 != 0 {
            return Err(AppError::Unsupported(
                "resource_encrypted_unsupported: encrypted ZIP".into(),
            ));
        }
        if !matches!(method, 0 | 8) || number16(bytes, pos + 34)? != 0 {
            return Err(invalid("unsupported ZIP compression/disk"));
        }
        if name_len == 0
            || name_len > 512
            || extra_len > 16_384
            || comment_len > 8192
            || compressed == u32::MAX as usize
            || size == u32::MAX as usize
            || local == u32::MAX as usize
        {
            return Err(limit("ZIP member metadata/ZIP64"));
        }
        let raw_name = bytes
            .get(pos + 46..pos + 46 + name_len)
            .ok_or_else(|| invalid("truncated ZIP name"))?;
        let name = std::str::from_utf8(raw_name).map_err(invalid)?;
        if name.starts_with('/')
            || name.contains(['\\', '\0', '%', '?', '#', ':'])
            || name.split('/').any(|p| matches!(p, "." | ".."))
        {
            return Err(invalid("unsafe/noncanonical ZIP member name"));
        }
        if members
            .insert(name.to_owned(), Member { size, crc })
            .is_some()
        {
            return Err(invalid("duplicate ZIP member name"));
        }
        pos = pos
            .checked_add(46 + name_len + extra_len + comment_len)
            .ok_or_else(|| invalid("ZIP metadata overflow"))?;
        if pos > eocd {
            return Err(invalid("truncated ZIP directory"));
        }
        if bytes.get(local..local + 4) != Some(b"PK\x03\x04")
            || number16(bytes, local + 6)? != flags
            || number16(bytes, local + 8)? != method
        {
            return Err(invalid("ZIP local/central mismatch"));
        }
        let local_name_len = usize::from(number16(bytes, local + 26)?);
        let local_extra_len = usize::from(number16(bytes, local + 28)?);
        if local_name_len != name_len
            || local_extra_len > 16_384
            || bytes.get(local + 30..local + 30 + local_name_len) != Some(raw_name)
        {
            return Err(invalid("ZIP local name mismatch"));
        }
        if flags & 8 == 0
            && (number32(bytes, local + 14)? != crc
                || number32(bytes, local + 18)? as usize != compressed
                || number32(bytes, local + 22)? as usize != size)
        {
            return Err(invalid("ZIP local sizes/CRC mismatch"));
        }
        let end = local
            .checked_add(30 + local_name_len + local_extra_len)
            .and_then(|p| p.checked_add(compressed))
            .ok_or_else(|| invalid("ZIP offset overflow"))?;
        if end > central {
            return Err(invalid("ZIP member overlaps central directory"));
        }
        ranges.push((local, end));
    }
    if pos != eocd {
        return Err(invalid("ZIP entry count mismatch"));
    }
    ranges.sort_unstable();
    if ranges.first().map(|p| p.0) != Some(0) || ranges.windows(2).any(|w| w[0].1 > w[1].0) {
        return Err(invalid("overlapping/prefixed ZIP members"));
    }
    Ok(members)
}

fn read_member(
    archive: &mut zip::ZipArchive<Cursor<&[u8]>>,
    entries: &BTreeMap<String, Member>,
    name: &str,
    max: usize,
) -> Result<String> {
    let expected = entries
        .get(name)
        .ok_or_else(|| invalid(format!("DOCX missing {name}")))?;
    if expected.size > max {
        return Err(limit("DOCX XML member exceeds limit"));
    }
    let mut member = archive.by_name(name).map_err(invalid)?;
    if member.encrypted() || member.size() as usize != expected.size {
        return Err(invalid("DOCX ZIP member metadata mismatch"));
    }
    let mut bytes = Vec::with_capacity(expected.size);
    member
        .by_ref()
        .take((max + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(invalid)?;
    if bytes.len() != expected.size || bytes.len() > max || crc32fast::hash(&bytes) != expected.crc
    {
        return Err(invalid("DOCX member size/CRC mismatch"));
    }
    text::decode(&bytes, max)
}

fn attributes(event: &quick_xml::events::BytesStart<'_>) -> Result<BTreeMap<String, String>> {
    let mut result = BTreeMap::new();
    for (count, attribute) in event.attributes().enumerate() {
        if count >= 128 {
            return Err(limit("XML attribute count"));
        }
        let attribute = attribute.map_err(invalid)?;
        let key = std::str::from_utf8(attribute.key.as_ref())
            .map_err(invalid)?
            .to_owned();
        let value = attribute
            .decode_and_unescape_value(quick_xml::Reader::from_str("").decoder())
            .map_err(invalid)?
            .into_owned();
        if value.len() > 8192 {
            return Err(limit("XML attribute size"));
        }
        result.insert(key, value);
    }
    Ok(result)
}

fn walk(
    xml: &str,
    expected_root: &[u8],
    namespace: &[u8],
    mut visit: impl FnMut(Option<&[u8]>, &Event<'_>, usize) -> Result<()>,
) -> Result<()> {
    let mut reader = NsReader::from_str(xml);
    let mut depth = 0;
    let mut roots = 0;
    for _ in 0..MAX_EVENTS {
        let (resolved, event) = reader.read_resolved_event().map_err(invalid)?;
        let ns = match resolved {
            ResolveResult::Bound(value) => Some(value.into_inner()),
            ResolveResult::Unbound => None,
            ResolveResult::Unknown(_) => return Err(invalid("unknown XML namespace prefix")),
        };
        match &event {
            Event::Start(e) | Event::Empty(e) => {
                attributes(e)?;
                if depth == 0 {
                    roots += 1;
                    let namespace_matches = ns == Some(namespace)
                        || (expected_root == b"document" && ns == Some(STRICT_WORD_NS));
                    if roots != 1 || e.local_name().as_ref() != expected_root || !namespace_matches
                    {
                        return Err(invalid("DOCX XML root/namespace mismatch"));
                    }
                }
                if matches!(event, Event::Start(_)) {
                    depth += 1;
                }
                if depth > MAX_DEPTH {
                    return Err(limit("XML nesting"));
                }
            }
            Event::End(_) => {
                if depth == 0 {
                    return Err(invalid("XML unbalanced end"));
                }
            }
            Event::DocType(_) => return Err(invalid("DOCTYPE/entities are unsupported")),
            Event::GeneralRef(e) => {
                if e.resolve_char_ref().map_err(invalid)?.is_none()
                    && quick_xml::escape::resolve_predefined_entity(&e.decode().map_err(invalid)?)
                        .is_none()
                {
                    return Err(invalid("unknown XML entity"));
                }
            }
            Event::Text(e) if depth == 0 && !e.decode().map_err(invalid)?.trim().is_empty() => {
                return Err(invalid("XML text outside document"));
            }
            Event::Eof => {
                return if roots == 1 && depth == 0 {
                    Ok(())
                } else {
                    Err(invalid("XML incomplete document"))
                };
            }
            _ => {}
        }
        visit(ns, &event, depth)?;
        if matches!(event, Event::End(_)) {
            depth -= 1;
        }
    }
    Err(limit("XML event count"))
}

pub(super) fn extract(bytes: &[u8]) -> Result<ExtractedResource> {
    let entries = preflight(bytes)?;
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(invalid)?;
    let types = read_member(&mut archive, &entries, "[Content_Types].xml", 512 * 1024)?;
    let rels = read_member(&mut archive, &entries, "_rels/.rels", 512 * 1024)?;
    let mut main_type = false;
    let mut declared_parts = HashSet::new();
    walk(&types, b"Types", TYPES_NS, |ns, event, _| {
        if let Event::Start(e) | Event::Empty(e) = event {
            if ns == Some(TYPES_NS) && e.local_name().as_ref() == b"Override" {
                let attrs = attributes(e)?;
                if let Some(part) = attrs.get("PartName") {
                    if !declared_parts.insert(part.clone()) {
                        return Err(invalid("duplicate DOCX content type"));
                    }
                    if part == "/word/document.xml" {
                        if attrs.get("ContentType").map(String::as_str) != Some(MAIN_TYPE) {
                            return Err(invalid("not a static DOCX document main part"));
                        }
                        main_type = true;
                    }
                }
            }
        }
        Ok(())
    })?;
    let mut main_relationship = false;
    let mut ids = HashSet::new();
    walk(&rels, b"Relationships", RELS_NS, |ns, event, _| {
        if let Event::Start(e) | Event::Empty(e) = event {
            if ns == Some(RELS_NS) && e.local_name().as_ref() == b"Relationship" {
                let attrs = attributes(e)?;
                let id = attrs
                    .get("Id")
                    .ok_or_else(|| invalid("DOCX relationship missing ID"))?;
                if !ids.insert(id.clone()) {
                    return Err(invalid("duplicate DOCX relationship ID"));
                }
                if attrs.get("Type").is_some_and(|v|v=="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" || v=="http://purl.oclc.org/ooxml/officeDocument/relationships/officeDocument") {
                    if main_relationship || attrs.get("TargetMode").is_some_and(|v|v!="Internal") || !attrs.get("Target").is_some_and(|v|v=="word/document.xml"||v=="/word/document.xml") {
                        return Err(invalid("DOCX main relationship is external/ambiguous/unsupported"));
                    }
                    main_relationship=true;
                }
            }
        }
        Ok(())
    })?;
    if !main_type || !main_relationship {
        return Err(invalid("DOCX main content type/relationship missing"));
    }
    let document = read_member(
        &mut archive,
        &entries,
        "word/document.xml",
        MAX_STREAM_BYTES,
    )?;
    let mut output = String::new();
    let (mut body, mut skipped, mut text_depth) = (None, None, None);
    walk(&document, b"document", WORD_NS, |ns, event, depth| {
        let word = ns == Some(WORD_NS) || ns == Some(STRICT_WORD_NS);
        match event {
            Event::Start(e) | Event::Empty(e) if word => {
                let local = e.local_name();
                match local.as_ref() {
                    b"body" => body = Some(depth),
                    b"del" | b"moveFrom"
                        if skipped.is_none() && matches!(event, Event::Start(_)) =>
                    {
                        skipped = Some(depth)
                    }
                    b"t" if body.is_some()
                        && skipped.is_none()
                        && matches!(event, Event::Start(_)) =>
                    {
                        text_depth = Some(depth)
                    }
                    b"tab" if body.is_some() && skipped.is_none() => append(&mut output, "\t")?,
                    b"br" | b"cr" if body.is_some() && skipped.is_none() => {
                        append(&mut output, "\n")?
                    }
                    _ => {}
                }
            }
            Event::Text(e) if text_depth.is_some() => {
                append(&mut output, &e.decode().map_err(invalid)?)?
            }
            Event::CData(e) if text_depth.is_some() => {
                append(&mut output, &e.decode().map_err(invalid)?)?
            }
            Event::GeneralRef(e) => {
                let value = if let Some(c) = e.resolve_char_ref().map_err(invalid)? {
                    c.to_string()
                } else {
                    quick_xml::escape::resolve_predefined_entity(&e.decode().map_err(invalid)?)
                        .ok_or_else(|| invalid("unknown XML entity"))?
                        .to_owned()
                };
                if text_depth.is_some() {
                    append(&mut output, &value)?;
                }
            }
            Event::End(e) => {
                if word
                    && body.is_some()
                    && skipped.is_none()
                    && matches!(e.local_name().as_ref(), b"p" | b"tr")
                    && !output.ends_with('\n')
                {
                    append(&mut output, "\n")?;
                }
                if text_depth == Some(depth) {
                    text_depth = None;
                }
                if skipped == Some(depth) {
                    skipped = None;
                }
                if body == Some(depth) {
                    body = None;
                }
            }
            _ => {}
        }
        Ok(())
    })?;
    if output.trim().is_empty() {
        return Err(no_text());
    }
    Ok(ExtractedResource {
        kind: ResourceKind::Document,
        mime_type: MIME.into(),
        pages: vec![ResourcePage {
            page: None,
            text: output.clone(),
        }],
        text: output,
        image: None,
    })
}
