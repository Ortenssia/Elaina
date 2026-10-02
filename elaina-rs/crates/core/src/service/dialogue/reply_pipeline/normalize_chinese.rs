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
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .trim()
        .split('\n')
        .map(normalize_zh_line)
        .collect::<Vec<_>>()
        .join("\n")
}

fn normalize_zh_line(text: &str) -> String {
    // Basic whitespace cleanup and trimming
    let normalized = text.trim().to_string();

    // Clean horizontal whitespace within a line; preserve paragraph boundaries outside it.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_display_paragraphs_and_normalizes_line_endings() {
        for text in [
            "第一段。\n\n第二段 😊\n第三段 (≧▽≦)",
            "第一段。\r\n\r\n第二段 😊\r\n第三段 (≧▽≦)",
            "第一段。\r\r第二段 😊\r第三段 (≧▽≦)",
        ] {
            assert_eq!(
                normalize_zh_text(text),
                "第一段。\n\n第二段 😊\n第三段 (≧▽≦)"
            );
        }
    }

    #[test]
    fn horizontal_cleanup_cannot_merge_paragraphs() {
        assert_eq!(
            normalize_zh_text("  中  文。 \n \t \n  API   key 和\t选项。 "),
            "中 文。\n\nAPI key 和选项。"
        );
        assert_eq!(normalize_zh_text("中 文。\n下一段。"), "中文。\n下一段。");
        assert_eq!(normalize_zh_text(" \t\r\n "), "");
    }

    #[test]
    fn paragraph_normalization_changes_display_only() {
        let mut reply = ParsedReply {
            display_zh: "第一段。\n\n第二段。".into(),
            voice_text: "最初です。 次です。".into(),
            ..Default::default()
        };
        NormalizeChinese.process(&mut reply).unwrap();
        assert_eq!(reply.display_zh, "第一段。\n\n第二段。");
        assert_eq!(reply.voice_text, "最初です。 次です。");
    }
}
