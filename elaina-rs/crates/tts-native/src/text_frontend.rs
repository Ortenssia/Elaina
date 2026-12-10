use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClauseWindow {
    pub full_context_text: String,
    pub target_clause: String,
    pub left_context_chars: usize,
    pub right_context_chars: usize,
}

const EN_KATAKANA_MAP: &[(&str, &str)] = &[
    ("TensorRT", "テンソルアールティー"),
    ("OpenJTalk", "オープンジェートーク"),
    ("SillyTavern", "シリータバーン"),
    ("DeepSeek", "ディープシーク"),
    ("YouTube", "ユーチューブ"),
    ("Bilibili", "ビリビリ"),
    ("Windows", "ウィンドウズ"),
    ("Discord", "ディスコード"),
    ("Browser", "ブラウザ"),
    ("Twitter", "ツイッター"),
    ("OpenAI", "オープンエーアイ"),
    ("Claude", "クロード"),
    ("Gemini", "ジェミニ"),
    ("Google", "グーグル"),
    ("GitHub", "ギットハブ"),
    ("Python", "パイソン"),
    ("Live2D", "ライブツーディー"),
    ("Coffee", "コーヒー"),
    ("Tauri", "タウリ"),
    ("Linux", "リナックス"),
    ("Steam", "スチーム"),
    ("Hello", "ハロー"),
    ("Sorry", "ソーリー"),
    ("Thank", "サンキュー"),
    ("Music", "ミュージック"),
    ("Video", "ビデオ"),
    ("Sleep", "スリープ"),
    ("Rust", "ラスト"),
    ("ONNX", "オニキス"),
    ("CUDA", "クーダ"),
    ("VRAM", "ブイラム"),
    ("HTML", "エイチティーエムエル"),
    ("JSON", "ジェイソン"),
    ("Game", "ゲーム"),
    ("Work", "ワーク"),
    ("Code", "コード"),
    ("API", "エーピーアイ"),
    ("GPU", "ジーピーユー"),
    ("CPU", "シーピーユー"),
    ("FPS", "エフピーエス"),
    ("TTS", "ティーティーエス"),
    ("LLM", "エルエルエム"),
    ("RPG", "アールピージー"),
    ("PSD", "ピーエスディー"),
    ("PNG", "ピーエヌジー"),
    ("Git", "ギット"),
    ("Bug", "バグ"),
    ("Tea", "ティー"),
    ("AI", "エーアイ"),
    ("OK", "オーケー"),
];

fn ascii_letter_to_katakana(b: u8) -> &'static str {
    match b.to_ascii_uppercase() {
        b'A' => "エー",
        b'B' => "ビー",
        b'C' => "シー",
        b'D' => "ディー",
        b'E' => "イー",
        b'F' => "エフ",
        b'G' => "ジー",
        b'H' => "エイチ",
        b'I' => "アイ",
        b'J' => "ジェー",
        b'K' => "ケー",
        b'L' => "エル",
        b'M' => "エム",
        b'N' => "エヌ",
        b'O' => "オー",
        b'P' => "ピー",
        b'Q' => "キュー",
        b'R' => "アール",
        b'S' => "エス",
        b'T' => "ティー",
        b'U' => "ユー",
        b'V' => "ブイ",
        b'W' => "ダブリュー",
        b'X' => "エックス",
        b'Y' => "ワイ",
        b'Z' => "ゼット",
        _ => "",
    }
}

fn is_acronym_token(word: &str) -> Option<(&str, bool)> {
    let bytes = word.as_bytes();
    if bytes.len() >= 2 && bytes.len() <= 5 && bytes.iter().all(|b| b.is_ascii_uppercase()) {
        return Some((word, false));
    }
    if bytes.len() >= 3
        && bytes.len() <= 6
        && bytes.ends_with(b"s")
        && bytes[..bytes.len() - 1].iter().all(|b| b.is_ascii_uppercase())
    {
        return Some((&word[..word.len() - 1], true));
    }
    None
}

/// Lightweight deterministic English-grapheme-to-Katakana fallback so unknown Latin tokens
/// never reach OpenJTalk / Style-Bert-VITS2 as OOD raw ASCII.
fn english_word_to_katakana(word: &str) -> String {
    if let Some((base, plural)) = is_acronym_token(word) {
        let mut out = String::new();
        for b in base.bytes() {
            out.push_str(ascii_letter_to_katakana(b));
        }
        if plural {
            out.push('ズ');
        }
        return out;
    }
    if word.len() == 1 {
        return ascii_letter_to_katakana(word.as_bytes()[0]).to_string();
    }
    let lower = word.to_ascii_lowercase();
    let b = lower.as_bytes();
    let n = b.len();
    let mut i = 0usize;
    let mut out = String::with_capacity(n * 3);

    let is_vowel = |c: u8| matches!(c, b'a' | b'e' | b'i' | b'o' | b'u' | b'y');

    while i < n {
        let rem = &lower[i..];
        if rem == "tion" || rem == "sion" {
            out.push_str("ション");
            break;
        }
        if rem == "ing" && i >= 2 {
            out.push_str("イング");
            break;
        }
        if (rem == "er" || rem == "or") && i >= 2 {
            out.push_str("アー");
            break;
        }
        if rem == "e" && i >= 2 && !is_vowel(b[i - 1]) {
            break;
        }
        let (digraph, dlen): (Option<&str>, usize) = if rem.starts_with("sh") {
            (Some("sh"), 2)
        } else if rem.starts_with("ch") {
            (Some("ch"), 2)
        } else if rem.starts_with("th") {
            (Some("th"), 2)
        } else if rem.starts_with("ph") {
            (Some("f"), 2)
        } else if rem.starts_with("wh") {
            (Some("w"), 2)
        } else if rem.starts_with("ck") {
            (Some("k"), 2)
        } else if rem.starts_with("qu") {
            out.push_str("ク");
            i += 2;
            continue;
        } else if rem.starts_with("ng") {
            out.push_str("ング");
            i += 2;
            continue;
        } else {
            (None, 0)
        };

        if let Some(dg) = digraph {
            let next_v = b.get(i + dlen).copied().filter(|&c| is_vowel(c));
            let syl = match (dg, next_v) {
                ("sh", Some(b'a')) => "シャ",
                ("sh", Some(b'i' | b'y')) => "シ",
                ("sh", Some(b'u')) => "シュ",
                ("sh", Some(b'e')) => "シェ",
                ("sh", Some(b'o')) => "ショ",
                ("sh", None) => "ッシュ",
                ("ch", Some(b'a')) => "チャ",
                ("ch", Some(b'i' | b'y')) => "チ",
                ("ch", Some(b'u')) => "チュ",
                ("ch", Some(b'e')) => "チェ",
                ("ch", Some(b'o')) => "チョ",
                ("ch", None) => "ッチ",
                ("th", Some(b'a')) => "ザ",
                ("th", Some(b'i' | b'y')) => "シ",
                ("th", Some(b'u')) => "ス",
                ("th", Some(b'e')) => "ゼ",
                ("th", Some(b'o')) => "ゾ",
                ("th", None) => "ス",
                ("f", Some(b'a')) => "ファ",
                ("f", Some(b'i' | b'y')) => "フィ",
                ("f", Some(b'u')) => "フ",
                ("f", Some(b'e')) => "フェ",
                ("f", Some(b'o')) => "フォ",
                ("f", None) => "フ",
                ("w", Some(b'a')) => "ワ",
                ("w", Some(b'i' | b'y')) => "ウィ",
                ("w", Some(b'e')) => "ウェ",
                ("w", Some(b'o')) => "ウォ",
                ("w", _) => "ウ",
                ("k", Some(b'a')) => "カ",
                ("k", Some(b'i' | b'y')) => "キ",
                ("k", Some(b'u')) => "ク",
                ("k", Some(b'e')) => "ケ",
                ("k", Some(b'o')) => "コ",
                ("k", None) => "ック",
                _ => "",
            };
            out.push_str(syl);
            i += dlen + usize::from(next_v.is_some());
            continue;
        }

        if rem.starts_with("ee") || rem.starts_with("ea") {
            out.push_str("イー");
            i += 2;
            continue;
        }
        if rem.starts_with("oo") {
            out.push_str("ウー");
            i += 2;
            continue;
        }
        if rem.starts_with("ou") || rem.starts_with("ow") {
            out.push_str("アウ");
            i += 2;
            continue;
        }
        if rem.starts_with("ai") || rem.starts_with("ay") {
            out.push_str("エイ");
            i += 2;
            continue;
        }
        if rem.starts_with("oi") || rem.starts_with("oy") {
            out.push_str("オイ");
            i += 2;
            continue;
        }
        if rem.starts_with("au") || rem.starts_with("aw") {
            out.push_str("オー");
            i += 2;
            continue;
        }

        let c = b[i];
        if i + 1 < n && b[i + 1] == c && !is_vowel(c) {
            if !matches!(c, b'l' | b'r' | b'm' | b'n') && !out.is_empty() {
                out.push('ッ');
            }
            i += 1;
            continue;
        }

        if is_vowel(c) {
            out.push_str(match c {
                b'a' => "ア",
                b'e' => "エ",
                b'i' | b'y' => "イ",
                b'o' => "オ",
                b'u' => "ウ",
                _ => "",
            });
            i += 1;
            continue;
        }

        let next_v = b.get(i + 1).copied().filter(|&v| is_vowel(v));
        let syl = match (c, next_v) {
            (b'k' | b'c', Some(b'a')) => "カ",
            (b'k', Some(b'i' | b'y')) => "キ",
            (b'c', Some(b'i' | b'y')) => "シ",
            (b'k' | b'c', Some(b'u')) => "ク",
            (b'k', Some(b'e')) => "ケ",
            (b'c', Some(b'e')) => "セ",
            (b'k' | b'c', Some(b'o')) => "コ",
            (b'k' | b'c', None) => "ク",
            (b'g', Some(b'a')) => "ガ",
            (b'g', Some(b'i' | b'y')) => "ギ",
            (b'g', Some(b'u')) => "グ",
            (b'g', Some(b'e')) => "ゲ",
            (b'g', Some(b'o')) => "ゴ",
            (b'g', None) => "グ",
            (b's', Some(b'a')) => "サ",
            (b's', Some(b'i' | b'y')) => "シ",
            (b's', Some(b'u')) => "ス",
            (b's', Some(b'e')) => "セ",
            (b's', Some(b'o')) => "ソ",
            (b's', None) => "ス",
            (b'z', Some(b'a')) => "ザ",
            (b'z', Some(b'i' | b'y')) => "ジ",
            (b'z', Some(b'u')) => "ズ",
            (b'z', Some(b'e')) => "ゼ",
            (b'z', Some(b'o')) => "ゾ",
            (b'z', None) => "ズ",
            (b't', Some(b'a')) => "タ",
            (b't', Some(b'i' | b'y')) => "ティ",
            (b't', Some(b'u')) => "ツ",
            (b't', Some(b'e')) => "テ",
            (b't', Some(b'o')) => "ト",
            (b't', None) => "ト",
            (b'd', Some(b'a')) => "ダ",
            (b'd', Some(b'i' | b'y')) => "ディ",
            (b'd', Some(b'u')) => "ドゥ",
            (b'd', Some(b'e')) => "デ",
            (b'd', Some(b'o')) => "ド",
            (b'd', None) => "ド",
            (b'n', Some(b'a')) => "ナ",
            (b'n', Some(b'i' | b'y')) => "ニ",
            (b'n', Some(b'u')) => "ヌ",
            (b'n', Some(b'e')) => "ネ",
            (b'n', Some(b'o')) => "ノ",
            (b'n', None) => "ン",
            (b'h', Some(b'a')) => "ハ",
            (b'h', Some(b'i' | b'y')) => "ヒ",
            (b'h', Some(b'u')) => "フ",
            (b'h', Some(b'e')) => "ヘ",
            (b'h', Some(b'o')) => "ホ",
            (b'h', None) => "",
            (b'b', Some(b'a')) => "バ",
            (b'b', Some(b'i' | b'y')) => "ビ",
            (b'b', Some(b'u')) => "ブ",
            (b'b', Some(b'e')) => "ベ",
            (b'b', Some(b'o')) => "ボ",
            (b'b', None) => "ブ",
            (b'p', Some(b'a')) => "パ",
            (b'p', Some(b'i' | b'y')) => "ピ",
            (b'p', Some(b'u')) => "プ",
            (b'p', Some(b'e')) => "ペ",
            (b'p', Some(b'o')) => "ポ",
            (b'p', None) => "プ",
            (b'f', Some(b'a')) => "ファ",
            (b'f', Some(b'i' | b'y')) => "フィ",
            (b'f', Some(b'u')) => "フ",
            (b'f', Some(b'e')) => "フェ",
            (b'f', Some(b'o')) => "フォ",
            (b'f', None) => "フ",
            (b'v', Some(b'a')) => "ヴァ",
            (b'v', Some(b'i' | b'y')) => "ヴィ",
            (b'v', Some(b'u')) => "ヴ",
            (b'v', Some(b'e')) => "ヴェ",
            (b'v', Some(b'o')) => "ヴォ",
            (b'v', None) => "ヴ",
            (b'm', Some(b'a')) => "マ",
            (b'm', Some(b'i' | b'y')) => "ミ",
            (b'm', Some(b'u')) => "ム",
            (b'm', Some(b'e')) => "メ",
            (b'm', Some(b'o')) => "モ",
            (b'm', None) => "ム",
            (b'r' | b'l', Some(b'a')) => "ラ",
            (b'r' | b'l', Some(b'i' | b'y')) => "リ",
            (b'r' | b'l', Some(b'u')) => "ル",
            (b'r' | b'l', Some(b'e')) => "レ",
            (b'r' | b'l', Some(b'o')) => "ロ",
            (b'r' | b'l', None) => "ル",
            (b'w', Some(b'a')) => "ワ",
            (b'w', Some(b'i' | b'y')) => "ウィ",
            (b'w', Some(b'u')) => "ウ",
            (b'w', Some(b'e')) => "ウェ",
            (b'w', Some(b'o')) => "ウォ",
            (b'w', None) => "ウ",
            (b'j', Some(b'a')) => "ジャ",
            (b'j', Some(b'i' | b'y')) => "ジ",
            (b'j', Some(b'u')) => "ジュ",
            (b'j', Some(b'e')) => "ジェ",
            (b'j', Some(b'o')) => "ジョ",
            (b'j', None) => "ジ",
            (b'x', Some(b'a')) => "クサ",
            (b'x', Some(b'i' | b'y')) => "キシ",
            (b'x', Some(b'u')) => "クス",
            (b'x', Some(b'e')) => "クセ",
            (b'x', Some(b'o')) => "クソ",
            (b'x', None) => "クス",
            (b'q', _) => "ク",
            _ => "",
        };
        out.push_str(syl);
        i += 1 + usize::from(next_v.is_some());
    }
    out
}

/// Replace English tokens with natural Katakana readings before passing Japanese text into
/// OpenJTalk / jpreprocess: curated loanwords match first, then unknown words & acronyms fall
/// back to deterministic English-to-Katakana transcoding so no raw ASCII OOD tokens leak.
pub fn sanitize_en_to_katakana(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let ch = text[i..].chars().next().unwrap();
        if ch.is_ascii_alphabetic() {
            let prev_is_ascii = i > 0 && bytes[i - 1].is_ascii_alphanumeric();
            if !prev_is_ascii {
                if let Some((eng, kata)) = EN_KATAKANA_MAP.iter().find(|(eng, _)| {
                    bytes
                        .get(i..i + eng.len())
                        .is_some_and(|slice| slice.eq_ignore_ascii_case(eng.as_bytes()))
                        && !text[i + eng.len()..]
                            .chars()
                            .next()
                            .is_some_and(|next| next.is_ascii_alphanumeric())
                }) {
                    output.push_str(kata);
                    i += eng.len();
                    continue;
                }
                let mut end = i;
                while end < bytes.len() && bytes[end].is_ascii_alphabetic() {
                    end += 1;
                }
                let token = &text[i..end];
                output.push_str(&english_word_to_katakana(token));
                i = end;
                continue;
            }
        }
        output.push(ch);
        i += ch.len_utf8();
    }
    output
}
/// Normalize decorative runs for punctuated v4/v5 unified models:
/// fold repeated ellipses (`……`, `...`) into a single `…` hesitation marker
/// while stripping decorative em/en dashes.
pub fn normalize_v4_punctuation(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut idx = 0usize;
    while idx < chars.len() {
        let ch = chars[idx];
        let is_ellipsis = matches!(ch, '…' | '⋯' | '‥')
            || (matches!(ch, '.' | '．') && chars.get(idx + 1) == Some(&ch));
        if is_ellipsis {
            while idx < chars.len() && matches!(chars[idx], '…' | '⋯' | '‥' | '.' | '．') {
                idx += 1;
            }
            if !out.trim_end().is_empty() && !out.ends_with('…') {
                out.push('…');
            }
            continue;
        }
        if matches!(ch, '—' | '―' | '–') {
            while idx < chars.len() && matches!(chars[idx], '—' | '―' | '–') {
                idx += 1;
            }
            if !out.is_empty() && !out.ends_with(['、', '。', '…', ' ']) {
                out.push('、');
            }
            continue;
        }
        out.push(ch);
        idx += 1;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Split Japanese utterances into clauses while preserving `left_chars` (~6) of left
/// context and `right_chars` (~4) of lookahead context for DeBERTa prosody continuity.
pub fn split_clauses_with_context(
    text: &str,
    left_chars: usize,
    right_chars: usize,
) -> Vec<ClauseWindow> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut start = 0usize;
    for (idx, ch) in chars.iter().enumerate() {
        let is_strong = matches!(ch, '。' | '！' | '？' | '!' | '?');
        let is_soft = matches!(ch, '、' | '，' | ',') && (idx - start + 1) >= 8;
        if is_strong || is_soft {
            let end = idx + 1;
            if end > start {
                spans.push((start, end));
                start = end;
            }
        }
    }
    if start < chars.len() {
        // Merge tiny <4-char trailing fragments into the previous clause so VITS duration
        // prediction does not stretch or distort isolated 1–3 char syllables.
        if chars.len() - start < 4 {
            if let Some(last) = spans.last_mut() {
                last.1 = chars.len();
            } else {
                spans.push((start, chars.len()));
            }
        } else {
            spans.push((start, chars.len()));
        }
    }
    spans
        .into_iter()
        .filter_map(|(s, e)| {
            let clause: String = chars[s..e].iter().collect();
            let clause_trimmed = clause.trim().to_string();
            if clause_trimmed.is_empty() {
                return None;
            }
            let ctx_start = s.saturating_sub(left_chars);
            let ctx_end = (e + right_chars).min(chars.len());
            let full_context_text: String = chars[ctx_start..ctx_end].iter().collect();
            Some(ClauseWindow {
                full_context_text,
                target_clause: clause_trimmed,
                left_context_chars: s - ctx_start,
                right_context_chars: ctx_end - e,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn en_to_katakana_handles_curated_acronyms_and_unknown_english_words() {
        let input = "RustとTauriでGPU推論、APIsとPythonとShaderも対応OK。";
        let out = sanitize_en_to_katakana(input);
        assert!(out.contains("ラストとタウリでジーピーユー推論"), "got: {out}");
        assert!(out.contains("エーピーアイズ"), "plural acronym APIs should transcode, got: {out}");
        assert!(out.contains("パイソン"), "got: {out}");
        assert!(out.contains("オーケー"), "got: {out}");
        assert!(
            !out.chars().any(|c| c.is_ascii_alphabetic()),
            "no raw ASCII Latin letters should leak into JP G2P: {out}"
        );
    }
    #[test]
    fn v4_punctuation_folds_repeated_ellipses_into_single_hesitation_mark() {
        assert_eq!(
            normalize_v4_punctuation("ええと……それは...どうでしょうか。"),
            "ええと…それは…どうでしょうか。"
        );
    }

    #[test]
    fn clause_windows_include_left_and_right_context() {
        let windows = split_clauses_with_context(
            "あらあら、それは随分と自信満々ですね。次は私が相手ですよ！",
            6,
            4,
        );
        assert_eq!(windows.len(), 2);
        assert_eq!(windows[0].target_clause, "あらあら、それは随分と自信満々ですね。");
        assert!(windows[0].right_context_chars > 0);
        assert!(windows[1].left_context_chars > 0);
        assert!(windows[1].full_context_text.contains("ですね。次は"));
    }
}
