use super::parsed_reply::ParsedReply;
use super::ReplyProcessor;
use crate::Result;
use regex::Regex;
use std::sync::LazyLock;

// Kaomoji pattern inspired by tts_preflight.rs (strips anything in brackets plus emojis)
// We only strip or detect these to determine if the model output has decorations.
static EMOJI_REGEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\p{Emoji_Presentation}\p{Extended_Pictographic}]+").unwrap());

static KAOMOJI_REGEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[(（][^()（）]+[)）]|[~～]+").unwrap());

pub struct EmotionDecoration {
    style: String,
}

impl EmotionDecoration {
    pub fn new(style: impl Into<String>) -> Self {
        Self {
            style: style.into(),
        }
    }
}

fn strip_decorations(text: &mut String) {
    *text = EMOJI_REGEX.replace_all(text, "").to_string();
    *text = KAOMOJI_REGEX.replace_all(text, "").to_string();
}

fn has_decorations(text: &str) -> bool {
    EMOJI_REGEX.is_match(text) || KAOMOJI_REGEX.is_match(text)
}

impl ReplyProcessor for EmotionDecoration {
    fn process(&self, reply: &mut ParsedReply) -> Result<()> {
        match self.style.as_str() {
            "restrained" => {
                strip_decorations(&mut reply.display_zh);
                strip_decorations(&mut reply.display_ja);
                strip_decorations(&mut reply.display_en);
            }
            "lively" => {
                let fallback = " (๑•̀ㅂ•́)و✧";
                for display_text in [
                    &mut reply.display_zh,
                    &mut reply.display_ja,
                    &mut reply.display_en,
                ] {
                    if !display_text.is_empty() && !has_decorations(display_text) {
                        display_text.push_str(fallback);
                    }
                }
            }
            _ => {
                // natural: leave output unchanged
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lively_updates_only_non_empty_fields() {
        let processor = EmotionDecoration::new("lively");
        let mut reply = ParsedReply {
            display_zh: "你好呀".into(),
            display_ja: "".into(),
            display_en: "Hello".into(),
            ..Default::default()
        };

        processor.process(&mut reply).unwrap();

        assert!(reply.display_zh.ends_with("(๑•̀ㅂ•́)و✧"));
        assert_eq!(reply.display_ja, "");
        assert!(reply.display_en.ends_with("(๑•̀ㅂ•́)و✧"));
    }
}
