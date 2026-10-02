use super::parsed_reply::ParsedReply;
use super::ReplyProcessor;
use crate::Result;
use regex::Regex;
use std::sync::LazyLock;

// Match complete sequences so restrained display never retains a keycap digit,
// skin modifier, variation selector or joiner after its emoji has been removed.
static EMOJI_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"[0-9#*]\u{fe0f}?\u{20e3}|",
        r"[\p{Emoji_Presentation}\p{Extended_Pictographic}]",
        r"[\p{Emoji_Presentation}\p{Extended_Pictographic}\p{Emoji_Modifier}",
        r"\u{fe0e}\u{fe0f}\u{200d}\u{e0020}-\u{e007f}]*",
    ))
    .expect("static display emoji pattern")
});
static KAOMOJI_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"[¯\\_ヽヾ٩╰╭┐┌]*[（(][^\r\n()（）]*[)）][/\\¯_ノﾉヾو۶╯╮┘└✧oO]*",
        r"|[TtQq][_.﹏-][TtQq]|[>＞][_.﹏-][<＜]|[\^＾][_.ω▽-]?[\^＾]",
        r"|(?:QAQ|QWQ|qwq|TwT|UwU|OwO)|[:;=][-^']?[)(DPp]",
    ))
    .expect("static display kaomoji pattern")
});

fn is_face(text: &str, matched: regex::Match<'_>) -> bool {
    let face = matched.as_str();
    if face.contains(['(', '（']) && !face.starts_with([':', ';', '=']) {
        // Parentheses containing ordinary prose, model/version labels, or
        // technical identifiers are not a face and must not suppress fallback.
        return !face
            .chars()
            .any(|ch| matches!(ch, '\u{4e00}'..='\u{9fff}' | '\u{3040}'..='\u{309f}'))
            && !face
                .split(|ch: char| !ch.is_ascii_alphabetic())
                .any(|word| {
                    word.len() >= 3 && !["QAQ", "QWQ", "qwq", "TwT", "UwU", "OwO"].contains(&word)
                })
            && (face.contains([
                '^', '＾', 'ω', '∀', '▽', '◕', '•', '・', 'ツ', '_', '≧', '≦', 'ﾟ', '°', 'ㅂ', '﹏',
                '‿', '︿',
            ]) || ["QAQ", "QWQ", "qwq", "TwT", "UwU", "OwO"]
                .iter()
                .any(|eyes| face.contains(eyes)));
    }
    // Avoid matching letter-shaped faces inside names, code or URLs.
    !text[..matched.start()]
        .chars()
        .next_back()
        .is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        && !text[matched.end()..]
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

pub struct EmotionDecoration {
    style: String,
}

impl EmotionDecoration {
    pub fn new(style: impl Into<String>) -> Self {
        Self {
            style: style.into(),
        }
    }

    pub(crate) fn display_text(&self, text: &str, emotion: &str, allow_fallback: bool) -> String {
        match self.style.as_str() {
            "restrained" => strip_decorations(text),
            "lively" if allow_fallback && !text.trim().is_empty() && !has_decorations(text) => {
                let choices = match emotion {
                    "Happy" => ["😊", "(≧▽≦)"],
                    "Teasing" => ["😉", "(¬‿¬)"],
                    "Sulking" => ["😤", "(｡•́︿•̀｡)"],
                    "Angry" => ["😠", "(╬ Ò﹏Ó)"],
                    "Proud" => ["✨", "(๑•̀ㅂ•́)و✧"],
                    _ => ["🌙", "(・ω・)"],
                };
                let index = text.chars().fold(0u32, |hash, ch| {
                    hash.wrapping_mul(31).wrapping_add(ch as u32)
                }) as usize
                    % choices.len();
                let suffix = choices[index];
                if text.chars().count() + 1 + suffix.chars().count() <= 600 {
                    format!("{} {suffix}", text.trim_end())
                } else {
                    text.to_string()
                }
            }
            _ => text.to_string(),
        }
    }
}

fn strip_decorations(text: &str) -> String {
    let text = EMOJI_REGEX.replace_all(text, "");
    KAOMOJI_REGEX
        .replace_all(&text, |capture: &regex::Captures<'_>| {
            let matched = capture.get(0).unwrap();
            if is_face(&text, matched) {
                "".to_string()
            } else {
                matched.as_str().to_string()
            }
        })
        .replace(['~', '～'], "")
        .trim()
        .to_string()
}

pub(crate) fn has_decorations(text: &str) -> bool {
    EMOJI_REGEX.is_match(text)
        || KAOMOJI_REGEX
            .find_iter(text)
            .any(|matched| is_face(text, matched))
}

impl ReplyProcessor for EmotionDecoration {
    fn process(&self, reply: &mut ParsedReply) -> Result<()> {
        for display_text in [
            &mut reply.display_zh,
            &mut reply.display_ja,
            &mut reply.display_en,
        ] {
            *display_text = self.display_text(display_text, &reply.mood, true);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::service::speech::tts_preflight::clean_voice_text;

    #[test]
    fn lively_choices_follow_mood_and_cover_both_emoji_and_faces() {
        for (emotion, choices) in [
            ("Happy", ["😊", "(≧▽≦)"]),
            ("Teasing", ["😉", "(¬‿¬)"]),
            ("Sulking", ["😤", "(｡•́︿•̀｡)"]),
            ("Angry", ["😠", "(╬ Ò﹏Ó)"]),
            ("Proud", ["✨", "(๑•̀ㅂ•́)و✧"]),
            ("Normal", ["🌙", "(・ω・)"]),
        ] {
            let processor = EmotionDecoration::new("lively");
            let results: Vec<_> = (1..=2)
                .map(|n| processor.display_text(&format!("答复{n}。"), emotion, true))
                .collect();
            for suffix in choices {
                assert!(
                    results.iter().any(|text| text.ends_with(suffix)),
                    "{emotion}: {suffix}"
                );
            }
            for (n, text) in results.iter().enumerate() {
                assert!(has_decorations(text));
                assert_eq!(processor.display_text(text, emotion, true), *text);
                assert_eq!(clean_voice_text(text), format!("答复{}。", n + 1));
            }
        }
    }

    #[test]
    fn recognition_retains_real_parentheses_and_complete_unicode_decorations() {
        for face in [
            "😊",
            "❤️",
            "👩🏽‍💻",
            "🇯🇵",
            "1️⃣",
            "(≧▽≦)",
            "ヽ(・∀・)ﾉ",
            "¯\\_(ツ)_/¯",
            "QAQ",
            "T_T",
            "^_^",
            "(OwO)",
            ":-)",
        ] {
            let text = format!("你好 {face}");
            assert!(has_decorations(&text), "{face}");
            assert_eq!(
                EmotionDecoration::new("natural").display_text(&text, "Happy", true),
                text
            );
            assert_eq!(
                EmotionDecoration::new("lively").display_text(&text, "Happy", true),
                text
            );
            assert_eq!(
                EmotionDecoration::new("restrained").display_text(&text, "Happy", true),
                "你好",
                "{face}"
            );
        }
        for plain in [
            "我记得（上周）的事情。",
            "版本 (v1.2) 与 (API_key)",
            "T_Test QWQuality Map:Data key:Port",
        ] {
            assert!(!has_decorations(plain), "{plain}");
            assert_eq!(
                EmotionDecoration::new("restrained").display_text(plain, "Happy", true),
                plain
            );
            assert!(EmotionDecoration::new("lively")
                .display_text(plain, "Happy", true)
                .starts_with(plain));
        }
    }

    #[test]
    fn fallback_never_overflows_display_limit_or_modifies_speech() {
        let text = "字".repeat(600);
        assert_eq!(
            EmotionDecoration::new("lively").display_text(&text, "Happy", true),
            text
        );
        let mut reply = ParsedReply {
            display_zh: "答复1。".into(),
            voice_text: "答复1。".into(),
            mood: "Angry".into(),
            ..Default::default()
        };
        EmotionDecoration::new("lively")
            .process(&mut reply)
            .unwrap();
        assert!(has_decorations(&reply.display_zh));
        assert_eq!(reply.voice_text, "答复1。");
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

        assert!(has_decorations(&reply.display_zh));
        assert_eq!(reply.display_ja, "");
        assert!(has_decorations(&reply.display_en));
    }
}
