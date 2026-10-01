//! Local, bounded extraction of explicitly uploaded bytes. No path or network access.
mod docx;
mod image;
mod pdf;
#[cfg(test)]
mod tests;
mod text;

use crate::domain::stardust::resources::{ExtractedResource, MAX_DOCUMENT_BYTES, MAX_TEXT_BYTES};
use crate::{AppError, Result};

pub(super) const MAX_STREAM_BYTES: usize = 4 * 1024 * 1024;
pub(super) const MAX_EVENTS: usize = 200_000;
pub(super) const MAX_DEPTH: usize = 64;

pub(super) fn invalid(message: impl std::fmt::Display) -> AppError {
    AppError::Parse(format!("resource_invalid: {message}"))
}
pub(super) fn limit(message: &str) -> AppError {
    AppError::Parse(format!("resource_limit_exceeded: {message}"))
}
pub(super) fn append(out: &mut String, value: &str) -> Result<()> {
    if value.len() > MAX_TEXT_BYTES.saturating_sub(out.len()) {
        return Err(limit("extracted text exceeds 2 MiB"));
    }
    out.push_str(value);
    Ok(())
}
pub(super) fn no_text() -> AppError {
    AppError::Unsupported("resource_document_no_text: this document has no extractable text; scanned PDFs require OCR, which is not enabled".into())
}

/// Synchronous by design: the resource service runs this behind its two-parser semaphore.
/// MIME is checked against decoded content; it never selects a permissive parser.
pub fn extract_file(bytes: &[u8], mime_hint: Option<&str>) -> Result<ExtractedResource> {
    if bytes.is_empty() {
        return Err(invalid("empty file"));
    }
    if bytes.len() > MAX_DOCUMENT_BYTES {
        return Err(limit("file exceeds 16 MiB"));
    }
    let hint = mime_hint
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let result = std::panic::catch_unwind(|| {
        if bytes.starts_with(b"%PDF-") {
            pdf::extract(bytes)
        } else if bytes.starts_with(b"PK\x03\x04") {
            docx::extract(bytes)
        } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n")
            || bytes.starts_with(b"\xff\xd8")
            || (bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"))
        {
            image::extract(bytes)
        } else {
            text::extract(bytes, &hint)
        }
    })
    .map_err(|_| invalid("malformed document caused parser failure"))??;
    if !hint.is_empty() && hint != "application/octet-stream" && hint != result.mime_type {
        return Err(invalid(format!(
            "resource_mime_mismatch: declared {hint}, decoded {}",
            result.mime_type
        )));
    }
    Ok(result)
}
