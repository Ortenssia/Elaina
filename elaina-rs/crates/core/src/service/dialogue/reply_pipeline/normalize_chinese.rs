use super::parsed_reply::ParsedReply;
use super::ReplyProcessor;
use crate::Result;

pub struct NormalizeChinese;

impl ReplyProcessor for NormalizeChinese {
    fn process(&self, reply: &mut ParsedReply) -> Result<()> {
        reply.display_zh = normalize_zh_text(&reply.display_zh);
        Ok(())
    }
}

fn normalize_zh_text(text: &str) -> String {
    // Basic whitespace cleanup and trimming
    let normalized = text.trim().to_string();

    // Replace multiple spaces/newlines inside Chinese sentences with single space or clean them up
    // Specifically, between Chinese characters we don't need spaces.
    let mut cleaned = String::with_capacity(normalized.len());
    let mut chars = normalized.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch.is_whitespace() {
            // Check if surrounded by Chinese characters
            let next_char = chars.peek();
            let is_between_cjk = next_char.map(|&nc| is_cjk_char(nc)).unwrap_or(false)
                && cleaned.chars().last().map(is_cjk_char).unwrap_or(false);
            if !is_between_cjk {
                cleaned.push(' ');
            }
            // skip extra whitespace
            while let Some(&nc) = chars.peek() {
                if nc.is_whitespace() {
                    chars.next();
                } else {
                    break;
                }
            }
        } else {
            cleaned.push(ch);
        }
    }

    cleaned.trim().to_string()
}

fn is_cjk_char(c: char) -> bool {
    // Checks if a character is in the CJK Unified Ideographs block
    matches!(c, '\u{4e00}'..='\u{9fff}' | '\u{3400}'..='\u{4dbf}' | '\u{f900}'..='\u{faff}')
}
