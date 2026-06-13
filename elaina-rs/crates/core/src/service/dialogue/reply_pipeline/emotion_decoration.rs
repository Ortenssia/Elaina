use super::parsed_reply::ParsedReply;
use super::ReplyProcessor;
use crate::Result;
use regex::Regex;
use std::sync::LazyLock;

// Kaomoji pattern inspired by tts_preflight.rs (strips anything in brackets plus emojis)
// We only strip or detect these to determine if the model output has decorations.
static EMOJI_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[\p{Emoji_Presentation}\p{Extended_Pictographic}]+").unwrap()
});

static KAOMOJI_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[(（][^()（）]+[)）]|[~～]+").unwrap()
});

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
                let zh_has = has_decorations(&reply.display_zh);
                let ja_has = has_decorations(&reply.display_ja);
                let en_has = has_decorations(&reply.display_en);

                if !zh_has && !ja_has && !en_has {
                    let fallback = " (๑•̀ㅂ•́)و✧";
                    if !reply.display_zh.is_empty() {
                        reply.display_zh.push_str(fallback);
                    }
                    if !reply.display_ja.is_empty() {
                        reply.display_ja.push_str(fallback);
                    }
                    if !reply.display_en.is_empty() {
                        reply.display_en.push_str(fallback);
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
    fn restrained_strips_decorations() {
        let processor = EmotionDecoration::new("restrained");
        let mut reply = ParsedReply {
            display_zh: "你好呀 😊 (挥手)".into(),
            display_ja: "こんにちは（笑）".into(),
            display_en: "Hello~".into(),
            voice_text: "Voice text is untouched (^_^) 😊".into(),
            ..Default::default()
        };

        processor.process(&mut reply).unwrap();

        assert_eq!(reply.display_zh, "你好呀  ");
        assert_eq!(reply.display_ja, "こんにちは");
        assert_eq!(reply.display_en, "Hello");
        assert_eq!(reply.voice_text, "Voice text is untouched (^_^) 😊"); // Untouched
    }

    #[test]
    fn natural_leaves_decorations_unchanged() {
        let processor = EmotionDecoration::new("natural");
        let mut reply = ParsedReply {
            display_zh: "你好呀 😊".into(),
            display_ja: "こんにちは（笑）".into(),
            display_en: "Hello~".into(),
            ..Default::default()
        };

        processor.process(&mut reply).unwrap();

        assert_eq!(reply.display_zh, "你好呀 😊");
        assert_eq!(reply.display_ja, "こんにちは（笑）");
        assert_eq!(reply.display_en, "Hello~");
    }

    #[test]
    fn lively_adds_fallback_if_all_omitted() {
        let processor = EmotionDecoration::new("lively");
        let mut reply = ParsedReply {
            display_zh: "你好呀".into(),
            display_ja: "こんにちは".into(),
            display_en: "Hello".into(),
            ..Default::default()
        };

        processor.process(&mut reply).unwrap();

        assert!(reply.display_zh.ends_with("(๑•̀ㅂ•́)و✧"));
        assert!(reply.display_ja.ends_with("(๑•̀ㅂ•́)و✧"));
        assert!(reply.display_en.ends_with("(๑•̀ㅂ•́)و✧"));
    }

    #[test]
    fn lively_skips_fallback_if_any_decoration_present() {
        let processor = EmotionDecoration::new("lively");
        let mut reply = ParsedReply {
            display_zh: "你好呀".into(),
            display_ja: "こんにちは 😊".into(),
            display_en: "Hello".into(),
            ..Default::default()
        };

        processor.process(&mut reply).unwrap();

        assert_eq!(reply.display_zh, "你好呀");
        assert_eq!(reply.display_ja, "こんにちは 😊");
        assert_eq!(reply.display_en, "Hello");
    }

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
