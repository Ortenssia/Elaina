use super::{append, invalid, limit, no_text};
use crate::Result;
use crate::domain::stardust::resources::{
    ExtractedResource, MAX_TEXT_BYTES, ResourceKind, ResourcePage,
};

pub(super) fn decode(bytes: &[u8], max: usize) -> Result<String> {
    if bytes.len() > max {
        return Err(limit("text member exceeds byte limit"));
    }
    let result = if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        let little = bytes[0] == 0xff;
        let content = &bytes[2..];
        if content.len() % 2 != 0 {
            return Err(invalid("truncated UTF-16 code unit"));
        }
        let units = content.chunks_exact(2).map(|p| {
            if little {
                u16::from_le_bytes([p[0], p[1]])
            } else {
                u16::from_be_bytes([p[0], p[1]])
            }
        });
        let mut output = String::new();
        for value in char::decode_utf16(units) {
            let value = value.map_err(|_| invalid("invalid UTF-16 surrogate"))?;
            let mut buffer = [0; 4];
            append(&mut output, value.encode_utf8(&mut buffer))?;
        }
        output
    } else {
        let content = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
        std::str::from_utf8(content)
            .map_err(|_| invalid("only UTF-8 or BOM-marked UTF-16 text is supported"))?
            .to_owned()
    };
    if result.len() > MAX_TEXT_BYTES {
        return Err(limit("decoded text exceeds 2 MiB"));
    }
    if result
        .chars()
        .any(|c| c == '\0' || (c.is_control() && !matches!(c, '\n' | '\r' | '\t' | '\u{c}')))
    {
        return Err(invalid("binary/control data is not a text document"));
    }
    Ok(result)
}

pub(super) fn extract(bytes: &[u8], hint: &str) -> Result<ExtractedResource> {
    let text = decode(bytes, MAX_TEXT_BYTES)?;
    if text.trim().is_empty() {
        return Err(no_text());
    }
    let mime_type = if hint == "text/markdown" {
        "text/markdown"
    } else {
        "text/plain"
    };
    Ok(ExtractedResource {
        kind: ResourceKind::Document,
        mime_type: mime_type.into(),
        pages: vec![ResourcePage {
            page: None,
            text: text.clone(),
        }],
        text,
        image: None,
    })
}
