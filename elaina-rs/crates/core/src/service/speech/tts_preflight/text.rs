//! Speech-only normalization. Display fields must never pass through this module.

use regex::Regex;
use std::sync::OnceLock;

pub fn clean_voice_text(text: &str) -> String {
    // Remove complete faces before stripping markup, otherwise their arms or
    // letter-shaped eyes can survive as pronounceable text (e.g. T_T or ツ).
    static FACES: OnceLock<Regex> = OnceLock::new();
    let faces = FACES.get_or_init(|| {
        Regex::new(concat!(
            r"[¯\\_ヽヾ٩╰╭┐┌]*[（(][^\r\n()（）]*[)）][/\\¯_ノﾉヾو۶╯╮┘└✧oO]*",
            r"|[TtQq][_.﹏-][TtQq]|[>＞][_.﹏-][<＜]|[\^＾][_.ω▽-]?[\^＾]",
            r"|(?:QAQ|QWQ|qwq|TwT|UwU|OwO)",
            r"|[:;=][-^']?[)(DPp]",
        ))
        .expect("static kaomoji pattern")
    });
    let text = faces.replace_all(text, |captures: &regex::Captures<'_>| {
        let face = &captures[0];
        let matched = captures.get(0).unwrap();
        let letter_face = face.starts_with(['T', 't', 'Q', 'q', 'U', 'O'])
            || (face.starts_with([':', ';', '='])
                && face
                    .chars()
                    .last()
                    .is_some_and(|ch| ch.is_ascii_alphabetic()));
        if letter_face
            && (text[..matched.start()]
                .chars()
                .next_back()
                .is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '_')
                || text[matched.end()..]
                    .chars()
                    .next()
                    .is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '_'))
        {
            return face.to_string();
        }
        // Parenthetical prose is handled below, with proper nesting. Only
        // consume surrounding arms when the contents actually look like a face.
        if face.starts_with([':', ';', '='])
            || !face.contains(['(', '（'])
            || (face.contains([
                '^', '＾', 'ω', '∀', '▽', '◕', '•', '・', 'ツ', '_', '≧', '≦', 'ﾟ', '°', 'ㅂ',
            ]) && !face
                .chars()
                .any(|ch| matches!(ch, '\u{4e00}'..='\u{9fff}' | '\u{3040}'..='\u{309f}')))
        {
            " ".to_string()
        } else {
            face.to_string()
        }
    });
    let chars: Vec<char> = text.chars().collect();
    let mut cleaned = String::with_capacity(text.len());
    let mut index = 0;
    while index < chars.len() {
        let ch = chars[index];
        // A keycap is an emoji as a whole, including its digit/#/* base.
        if (ch.is_ascii_digit() || matches!(ch, '#' | '*'))
            && (chars.get(index + 1) == Some(&'\u{20e3}')
                || (chars.get(index + 1) == Some(&'\u{fe0f}')
                    && chars.get(index + 2) == Some(&'\u{20e3}')))
        {
            index += if chars.get(index + 1) == Some(&'\u{20e3}') {
                2
            } else {
                3
            };
            cleaned.push(' ');
            continue;
        }
        if let Some(close) = closing_bracket(ch) {
            let mut stack = vec![close];
            let mut end = index + 1;
            while end < chars.len() && !stack.is_empty() {
                if let Some(close) = closing_bracket(chars[end]) {
                    stack.push(close);
                } else if stack.last() == Some(&chars[end]) {
                    stack.pop();
                }
                end += 1;
            }
            if stack.is_empty() {
                cleaned.push(' ');
                index = end;
                continue;
            }
            // An unmatched opener must not swallow all remaining dialogue.
        } else if !matches!(ch, ')' | '）' | ']' | '】' | '>' | '*' | '~' | '`') {
            if is_emoji_component(ch) {
                cleaned.push(' ');
            } else {
                cleaned.push(ch);
            }
        }
        index += 1;
    }

    // Preserve a single explicit boundary, including CRLF and Unicode line
    // separators. Providers assign silence to it; a space alone is not a pause.
    let mut lines: Vec<String> = cleaned
        .replace("\r\n", "\n")
        .replace(['\r', '\u{2028}', '\u{2029}'], "\n")
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect();
    if lines.len() > 1 {
        for line in &mut lines {
            let spoken = line.trim_end_matches(['」', '』', '”', '"', '’']);
            if spoken.chars().last().is_some_and(char::is_alphanumeric) {
                let punctuation = if spoken.chars().any(|ch| {
                    matches!(ch,
                        '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{ff66}'..='\u{ff9f}'
                    )
                }) {
                    '。'
                } else {
                    '.'
                };
                line.insert(spoken.len(), punctuation);
            }
        }
    }
    lines.join("\n")
}

fn closing_bracket(ch: char) -> Option<char> {
    match ch {
        '(' => Some(')'),
        '（' => Some('）'),
        '[' => Some(']'),
        '【' => Some('】'),
        '<' => Some('>'),
        _ => None,
    }
}

fn is_emoji_component(ch: char) -> bool {
    matches!(ch,
        '\u{1f000}'..='\u{1faff}' | '\u{2600}'..='\u{27bf}'
        | '\u{200b}'..='\u{200d}' | '\u{fe0e}'..='\u{fe0f}'
        | '\u{e0020}'..='\u{e007f}' | '\u{20e3}'
        | '\u{2194}'..='\u{2199}' | '\u{21a9}'..='\u{21aa}'
        | '\u{231a}'..='\u{231b}' | '\u{23e9}'..='\u{23f3}' | '\u{23f8}'..='\u{23fa}'
        | '\u{2934}'..='\u{2935}' | '\u{2b05}'..='\u{2b07}' | '\u{2b1b}'..='\u{2b1c}'
        | '©' | '®' | '‼' | '⁉' | '™' | 'ℹ' | '⭐' | '⭕' | '〰' | '〽' | '㊗' | '㊙'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speech_excludes_emoji_sequences_and_common_faces() {
        for decoration in [
            "😊",
            "❤️",
            "🇯🇵",
            "👩🏽‍💻",
            "1️⃣",
            "#️⃣",
            "☀️",
            "🌀",
            "(^_^)",
            "（≧▽≦）",
            "ヽ(・∀・)ﾉ",
            "٩(◕‿◕｡)۶",
            "╰(*°▽°*)╯",
            "¯\\_(ツ)_/¯",
            "(๑•̀ㅂ•́)و✧",
            "T_T",
            "QAQ",
            "^_^",
            ":)",
            ":-(",
            ";-)",
            "ヾ(≧▽≦*)o",
            "(oﾟvﾟ)ノ",
        ] {
            let text = format!("お帰りなさい {decoration}\n今日は晴れです");
            assert_eq!(
                clean_voice_text(&text),
                "お帰りなさい。\n今日は晴れです。",
                "{decoration}"
            );
        }
    }

    #[test]
    fn speech_retains_line_boundaries_words_and_normal_punctuation() {
        let text = "コーヒーは3.14です！\r\n\r\n **Hello** Major AI A-B https://example.com\u{2028}次に行きます？";
        let expected =
            "コーヒーは3.14です！\nHello Major AI A-B https://example.com.\n次に行きます？";
        assert_eq!(clean_voice_text(text), expected);
        assert_eq!(clean_voice_text(expected), expected);
        assert_eq!(clean_voice_text("hello😊world"), "hello world");
        assert_eq!(clean_voice_text("こんにちはQAQ"), "こんにちは");
        assert_eq!(clean_voice_text("T_Test QWQuality"), "T_Test QWQuality");
        assert_eq!(
            clean_voice_text("Map:Data =Distance key:Port"),
            "Map:Data =Distance key:Port"
        );
    }

    #[test]
    fn annotations_are_nested_and_unmatched_openers_do_not_eat_dialogue() {
        assert_eq!(
            clean_voice_text("はい（小声（微笑む）で）次へ。"),
            "はい 次へ。"
        );
        assert_eq!(clean_voice_text("はい（次へ。"), "はい次へ。");
        assert_eq!(clean_voice_text("😊 (^_^) 🇯🇵"), "");
    }
}
