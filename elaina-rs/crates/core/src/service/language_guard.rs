//! Script guards shared by prompt-history filtering and the platform conversation beat
//! validator.

pub(crate) fn looks_like_japanese(text: &str) -> bool {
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

}
