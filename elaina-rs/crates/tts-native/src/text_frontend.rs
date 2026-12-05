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
    ("GitHub", "ギットハブ"),
    ("Python", "パイソン"),
    ("Tauri", "タウリ"),
    ("Rust", "ラスト"),
    ("ONNX", "オニキス"),
    ("CUDA", "クーダ"),
    ("VRAM", "ブイラム"),
    ("HTML", "エイチティーエムエル"),
    ("JSON", "ジェイソン"),
    ("API", "エーピーアイ"),
    ("GPU", "ジーピーユー"),
    ("CPU", "シーピーユー"),
    ("FPS", "エフピーエス"),
    ("TTS", "ティーティーエス"),
    ("LLM", "エルエルエム"),
    ("AI", "エーアイ"),
    ("Git", "ギット"),
    ("Bug", "バグ"),
    ("bug", "バグ"),
    ("Code", "コード"),
    ("code", "コード"),
    ("OK", "オーケー"),
];

/// Replace common English technical tokens with natural Katakana readings at ASCII
/// word boundaries before passing Japanese text into OpenJTalk / jpreprocess.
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
                    text[i..].starts_with(eng)
                        && !text[i + eng.len()..]
                            .chars()
                            .next()
                            .is_some_and(|next| next.is_ascii_alphanumeric())
                }) {
                    output.push_str(kata);
                    i += eng.len();
                    continue;
                }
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
        spans.push((start, chars.len()));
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
    fn en_to_katakana_preserves_boundaries_and_unknown_words() {
        let input = "RustとTauriでGPU推論、APIsとPythonも対応OK。";
        let out = sanitize_en_to_katakana(input);
        assert!(out.contains("ラストとタウリでジーピーユー推論"));
        assert!(out.contains("パイソン"));
        assert!(out.contains("オーケー"));
        assert!(out.contains("APIs")); // boundary guard prevents partial replacement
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
