use super::parsed_reply::ParsedReply;
use super::ReplyProcessor;
use crate::Result;

pub struct ValidateJapanese;

impl ReplyProcessor for ValidateJapanese {
    fn process(&self, reply: &mut ParsedReply) -> Result<()> {
        if reply.voice_language == "ja" || reply.voice_language.is_empty() {
            if !is_speakable_text(&reply.voice_text) {
                reply.voice_text.clear();
            }
            if contains_cjk(&reply.voice_text) && !has_japanese_kana(&reply.voice_text) {
                reply.voice_text.clear();
            }
        } else if reply.voice_language == "zh" {
            if !is_speakable_text(&reply.voice_text) && !contains_cjk(&reply.voice_text) {
                reply.voice_text.clear();
            }
        } else if reply.voice_language == "en" {
            if !is_speakable_text(&reply.voice_text) {
                reply.voice_text.clear();
            }
        }

        // Also check display_ja speakability if it is populated
        if !reply.display_ja.is_empty() && !is_speakable_text(&reply.display_ja) {
            reply.display_ja.clear();
        }
        Ok(())
    }
}

pub fn is_speakable_text(text: &str) -> bool {
    text.chars().filter(|ch| ch.is_alphanumeric()).count() >= 2
}

pub fn has_japanese_kana(text: &str) -> bool {
    text.chars().any(|ch| {
        matches!(
            ch,
            '\u{3040}'..='\u{309f}'
                | '\u{30a0}'..='\u{30ff}'
                | '\u{31f0}'..='\u{31ff}'
                | '\u{ff66}'..='\u{ff9f}'
        )
    })
}

fn contains_cjk(text: &str) -> bool {
    text.chars().any(|ch| matches!(ch, '\u{4e00}'..='\u{9fff}'))
}
