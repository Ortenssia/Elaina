//! Stardust resources: the neutral contracts plus the pure rules that the
//! service and the repository share (names, extraction bounds, revision checks
//! and keyword chunking).
pub use crate::interface::stardust_resources::*;
use crate::{AppError, Result};

/// Characters per keyword retrieval chunk.
pub const CHUNK_CHARS: usize = 1024;

pub fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name.chars().count() <= 200 && !name.chars().any(char::is_control)
}

pub fn check_name(name: &str) -> Result<()> {
    if valid_name(name) {
        Ok(())
    } else {
        Err(invalid(
            "Name must contain 1 to 200 characters and no control characters",
        ))
    }
}

pub fn check_note(text: &str) -> Result<()> {
    if text.trim().is_empty() || text.len() > MAX_TEXT_BYTES || text.contains('\0') {
        Err(invalid("Note text must be nonempty, contain no NUL and be at most 2 MiB; text was not truncated"))
    } else {
        Ok(())
    }
}

pub fn note_extraction(text: &str) -> ExtractedResource {
    ExtractedResource {
        kind: ResourceKind::Note,
        mime_type: "text/markdown".into(),
        text: text.into(),
        pages: vec![ResourcePage {
            page: None,
            text: text.into(),
        }],
        image: None,
    }
}

pub fn validate_extracted(extracted: &ExtractedResource, byte_len: usize) -> Result<()> {
    if extracted.kind == ResourceKind::Image {
        let image = extracted
            .image
            .as_ref()
            .ok_or_else(|| invalid("Image has no dimensions"))?;
        if byte_len > MAX_IMAGE_BYTES
            || image.width == 0
            || image.height == 0
            || !extracted.text.is_empty()
            || !extracted.pages.is_empty()
        {
            return Err(invalid("Invalid or oversized image extraction"));
        }
    } else if extracted.text.trim().is_empty()
        || extracted.text.len() > MAX_TEXT_BYTES
        || extracted.text.contains('\0')
        || extracted.pages.is_empty()
        || extracted.pages.len() > 200
        || extracted.pages.iter().map(|p| p.text.len()).sum::<usize>() > MAX_TEXT_BYTES
        || extracted.image.is_some()
    {
        return Err(invalid(
            "Document text is empty, unextractable or exceeds 2 MiB; OCR is not available",
        ));
    }
    Ok(())
}

pub fn resource_revision(record: &ResourceRecord, revision: u64) -> Result<&ResourceRevision> {
    record
        .revisions
        .iter()
        .find(|r| r.revision == revision)
        .ok_or_else(|| invalid("Requested resource revision does not exist"))
}

pub fn check_current(record: &ResourceRecord, expected_revision: u64) -> Result<()> {
    if record.deleted {
        return Err(invalid("Resource was deleted"));
    }
    if record.current_revision != expected_revision {
        return Err(invalid(
            "resource_revision_conflict: refresh the resource before using or saving it",
        ));
    }
    Ok(())
}

pub fn check_knowledge_current(record: &KnowledgeRecord, expected: u64) -> Result<()> {
    if record.deleted {
        return Err(invalid("Knowledge base was deleted"));
    }
    if record.revision != expected {
        return Err(invalid(
            "knowledge_revision_conflict: refresh the collection",
        ));
    }
    Ok(())
}

pub fn check_unique_members(members: &[ResourceRef]) -> Result<()> {
    let mut seen = std::collections::HashSet::new();
    if members.iter().all(|member| seen.insert(member.id.as_str())) {
        Ok(())
    } else {
        Err(invalid("Duplicate knowledge member"))
    }
}

/// A knowledge member must be a live document or note revision.
pub fn check_member(record: &ResourceRecord, member: &ResourceRef) -> Result<()> {
    if record.deleted || record.kind == ResourceKind::Image {
        return Err(invalid(
            "Knowledge membership requires a live document or note",
        ));
    }
    resource_revision(record, member.revision).map(|_| ())
}

/// One keyword retrieval unit of a revision, in reading order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextChunk {
    pub page: Option<u32>,
    pub line_start: u32,
    pub line_end: u32,
    pub text: String,
}

/// Splits pages into chunks of about `CHUNK_CHARS`, preferring line breaks
/// after half a chunk. Chunk indexes are positions in the returned list.
pub fn chunk_pages(pages: &[ResourcePage]) -> Vec<TextChunk> {
    let mut chunks = Vec::new();
    for page in pages {
        let mut text = String::new();
        let mut count = 0usize;
        let mut line = 1u32;
        let mut start = 1u32;
        for character in page.text.chars() {
            text.push(character);
            count += 1;
            if character == '\n' {
                line += 1;
            }
            if count >= CHUNK_CHARS || character == '\n' && count >= CHUNK_CHARS / 2 {
                let end = if character == '\n' { line - 1 } else { line };
                chunks.push(TextChunk {
                    page: page.page,
                    line_start: start,
                    line_end: end,
                    text: std::mem::take(&mut text),
                });
                count = 0;
                start = line;
            }
        }
        if !text.is_empty() {
            chunks.push(TextChunk {
                page: page.page,
                line_start: start,
                line_end: line,
                text,
            });
        }
    }
    chunks
}

/// Lowercases per character, the same mapping `tokens` applies, so every token
/// of a text is a substring of its search text.
pub fn search_text(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).collect()
}

/// Keyword terms: CJK unigrams and bigrams plus lowercase alphanumeric words
/// split every 64 characters.
pub fn tokens(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut word = String::new();
    let mut word_chars = 0usize;
    let mut previous = None;
    for character in text.chars() {
        let cjk = matches!(character as u32,0x3040..=0x30ff|0x3400..=0x9fff|0xac00..=0xd7af|0x20000..=0x2ffff);
        if cjk {
            if !word.is_empty() {
                tokens.push(std::mem::take(&mut word));
                word_chars = 0;
            }
            tokens.push(character.to_string());
            if let Some(last) = previous {
                tokens.push(format!("{last}{character}"));
            }
            previous = Some(character);
        } else {
            previous = None;
            if character.is_alphanumeric() {
                for lower in character.to_lowercase() {
                    word.push(lower);
                    word_chars += 1;
                }
                if word_chars >= 64 {
                    tokens.push(std::mem::take(&mut word));
                    word_chars = 0;
                }
            } else if !word.is_empty() {
                tokens.push(std::mem::take(&mut word));
                word_chars = 0;
            }
        }
    }
    if !word.is_empty() {
        tokens.push(word);
    }
    tokens
}

pub fn invalid(message: &str) -> AppError {
    AppError::Parse(message.into())
}

pub fn missing(kind: &str, id: &str) -> AppError {
    AppError::NotFound(format!("Stardust {kind} '{id}' not found"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_token_is_a_substring_of_the_search_text() {
        let text = "ΟΔΥΣΣΕΥΣ İstanbul Straße 银河观测 ＡＢＣ x".to_string() + &"long".repeat(20);
        let lowered = search_text(&text);
        for token in tokens(&text) {
            assert!(lowered.contains(&token), "{token} missing from {lowered}");
        }
    }

    #[test]
    fn chunks_keep_line_ranges_and_page_order() {
        let pages = vec![
            ResourcePage {
                page: Some(1),
                text: format!("{}\nsecond line", "a".repeat(600)),
            },
            ResourcePage {
                page: Some(2),
                text: "b".repeat(1500),
            },
        ];
        let chunks = chunk_pages(&pages);
        assert_eq!(chunks.len(), 4);
        assert_eq!((chunks[0].line_start, chunks[0].line_end), (1, 1));
        assert_eq!((chunks[1].line_start, chunks[1].line_end), (2, 2));
        assert_eq!(chunks[2].page, Some(2));
        assert_eq!(chunks[2].text.chars().count(), CHUNK_CHARS);
        assert_eq!(chunks[3].text.chars().count(), 1500 - CHUNK_CHARS);
    }
}
