//! Script guards shared by prompt-history filtering and the real-time RP beat
//! validator.

pub(super) fn looks_like_japanese(text: &str) -> bool {
    let mut kana = 0;
    let mut hiragana = 0;
    let mut han = 0;

    for ch in text.chars() {
        if matches!(ch, '\u{3040}'..='\u{309f}') {
            kana += 1;
            hiragana += 1;
        } else if matches!(
            ch,
            '\u{30a0}'..='\u{30ff}' | '\u{31f0}'..='\u{31ff}' | '\u{ff66}'..='\u{ff9f}'
        ) {
            kana += 1;
        } else if matches!(
            ch,
            '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}'
        ) {
            han += 1;
        }
    }

    const GRAMMAR_MARKERS: &[&str] = &[
        "です",
        "ます",
        "でした",
        "ません",
        "ください",
        "ている",
        "でいる",
        "でしょう",
        "じゃない",
        "ではない",
        "だよ",
        "だね",
        "よね",
        "だ。",
        "だ！",
        "だ？",
    ];
    let has_japanese_grammar =
        hiragana >= 2 && GRAMMAR_MARKERS.iter().any(|marker| text.contains(marker));

    (kana >= 4 && kana > han) || has_japanese_grammar
}

#[cfg(test)]
mod tests {
    use super::looks_like_japanese;

    #[test]
    fn japanese_guard_rejects_grammar_and_kana_dominant_display_text() {
        assert!(looks_like_japanese("本日は魔法学院休校です。"));
        assert!(looks_like_japanese("もちろん、覚えていますよ。"));
    }

    #[test]
    fn japanese_guard_keeps_chinese_with_incidental_japanese_names() {
        assert!(!looks_like_japanese("我喜欢《魔女の旅々》，也认识伊蕾娜。"));
        assert!(!looks_like_japanese("你好，旅行者。"));
    }
}
