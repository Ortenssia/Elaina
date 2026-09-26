use crate::interface::StyleBertVoiceTuning;

pub(super) fn style_bert_language_for_chunk(_chunk: &str) -> &'static str {
    "JP"
}

pub(super) fn style_from_mood(mood: &str) -> &'static str {
    let mood = mood.to_lowercase();
    if mood.contains("happy") || mood.contains("teasing") {
        "Happy"
    } else if mood.contains("angry") {
        "Angry"
    } else if mood.contains("annoyed") {
        "Annoyed"
    } else if mood.contains("sad") || mood.contains("sulking") {
        "Sad"
    } else if mood.contains("scared") || mood.contains("fear") {
        "Scared"
    } else if mood.contains("surprised") {
        "Surprised"
    } else if mood.contains("gentle") {
        "Gentle"
    } else if mood.contains("proud") || mood.contains("smug") {
        "Proud"
    } else {
        "Neutral"
    }
}

pub(super) fn speed_from_mood(mood: &str) -> &'static str {
    let mood = mood.to_lowercase();
    if mood.contains("sad") || mood.contains("sulking") {
        "0.90"
    } else if mood.contains("angry") || mood.contains("surprised") {
        "1.08"
    } else if mood.contains("happy") || mood.contains("teasing") {
        "1.02"
    } else {
        "1.0"
    }
}

pub(super) fn style_bert_request_values(
    speed: &str,
    tuning: Option<StyleBertVoiceTuning>,
) -> (String, String, String, String) {
    let speed = speed.parse::<f64>().unwrap_or(1.0).clamp(0.75, 1.25);
    let length = (1.0 / speed).clamp(0.8, 1.3334);
    let tuning = tuning.unwrap_or_default();
    (
        format!("{length:.4}"),
        format!("{:.2}", tuning.rhythm_variation.clamp(0.0, 1.0)),
        format!("{:.2}", tuning.voice_variation.clamp(0.1, 2.0)),
        format!("{:.2}", tuning.pause_variation.clamp(0.1, 2.0)),
    )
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

/// Detect the dominant language of a text chunk for GPT-SoVITS `text_lang`.
///
/// GPT-SoVITS requires `text_lang` to match the actual script of the text;
/// sending Chinese text with `text_lang: "ja"` produces severely distorted
/// speech. This function inspects the Unicode script composition of each
/// chunk and returns the most appropriate language code.
pub(super) fn detect_chunk_language(chunk: &str, configured_lang: &str) -> &'static str {
    let mut kana_count: usize = 0;
    let mut han_count: usize = 0;
    let mut latin_count: usize = 0;

    for ch in chunk.chars() {
        if matches!(ch, '\u{3040}'..='\u{309F}' | '\u{30A0}'..='\u{30FF}' | '\u{31F0}'..='\u{31FF}' | '\u{FF66}'..='\u{FF9F}')
        {
            kana_count += 1;
        } else if matches!(ch, '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}')
        {
            han_count += 1;
        } else if ch.is_ascii_alphabetic() {
            latin_count += 1;
        }
    }

    // Japanese text almost always contains kana alongside kanji.
    // If kana is present, it is Japanese.
    if kana_count > 0 {
        return "ja";
    }
    // Pure CJK ideographs with no kana → Chinese
    if han_count > 0 {
        return "zh";
    }
    // Pure Latin letters → English
    if latin_count >= 2 {
        return "en";
    }
    // Fallback to configured language
    match configured_lang {
        "ja" => "ja",
        "zh" => "zh",
        "en" => "en",
        _ => "ja",
    }
}

/// Split text into chunks suitable for TTS synthesis.
///
/// Strategy: accumulate complete sentences until the chunk reaches
/// `max_chars`. If a single sentence exceeds `max_chars`, split it
/// at punctuation sub-boundaries (、，,…) or character boundaries.
/// Never splits mid-sentence when the sentence fits within the limit.
pub(super) fn split_text_for_tts(text: &str, max_chars: usize) -> Vec<String> {
    text.lines()
        .flat_map(|line| split_tts_line(line, max_chars.max(1)))
        .collect()
}

fn split_tts_line(text: &str, max_chars: usize) -> Vec<String> {
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.is_empty() {
        return vec![];
    }

    // Step 1: split into sentences by terminal punctuation.
    // Preserve the punctuation with its sentence.
    let sentence_endings = ['。', '！', '？', '!', '?', '.'];
    let mut sentences: Vec<String> = Vec::new();
    let mut current_sentence = String::new();
    for ch in normalized.chars() {
        current_sentence.push(ch);
        if sentence_endings.contains(&ch) {
            sentences.push(current_sentence.trim().to_string());
            current_sentence.clear();
        }
    }
    if !current_sentence.trim().is_empty() {
        sentences.push(current_sentence.trim().to_string());
    }

    // Step 2: accumulate sentences into chunks up to max_chars.
    let mut chunks: Vec<String> = Vec::new();
    let mut current_chunk = String::new();
    for sentence in sentences {
        let sentence_len = sentence.chars().count();

        // If a single sentence exceeds max_chars, split it at
        // sub-boundaries (、，,…) or character boundaries.
        if sentence_len > max_chars {
            // Flush current chunk first.
            if !current_chunk.trim().is_empty() {
                chunks.push(current_chunk.trim().to_string());
                current_chunk.clear();
            }
            // Split the oversized sentence.
            let sub_chunks = split_oversized_sentence(&sentence, max_chars);
            chunks.extend(sub_chunks);
            continue;
        }

        // If adding this sentence would exceed max_chars, start a new chunk.
        if current_chunk.chars().count() + sentence_len > max_chars
            && !current_chunk.trim().is_empty()
        {
            chunks.push(current_chunk.trim().to_string());
            current_chunk.clear();
        }

        current_chunk.push_str(&sentence);
    }

    if !current_chunk.trim().is_empty() {
        chunks.push(current_chunk.trim().to_string());
    }

    chunks
}

/// Split a single sentence that exceeds max_chars into smaller chunks.
/// Tries to break at sub-sentence punctuation (、，,…), falling back
/// to character-boundary splitting.
pub(super) fn split_oversized_sentence(sentence: &str, max_chars: usize) -> Vec<String> {
    let sub_breaks = ['、', '，', ',', '…'];
    let mut chunks = Vec::new();
    let mut current = String::new();
    for ch in sentence.chars() {
        current.push(ch);
        if current.chars().count() >= max_chars
            || (sub_breaks.contains(&ch) && current.chars().count() >= max_chars / 2)
        {
            chunks.push(current.trim().to_string());
            current.clear();
        }
    }
    if !current.trim().is_empty() {
        chunks.push(current.trim().to_string());
    }
    chunks
}

const STYLE_BERT_DEFAULT_PAUSE_VARIATION: f64 = 0.8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct StyleBertProsodySegment {
    pub(super) text: String,
    pub(super) pause_after_ms: u32,
}

/// The RP frontend expands each ellipsis into three period phones and retains
/// decorative dashes. Use ordinary punctuation for acoustic pauses instead;
/// leading decorations have no speech to pause after. Keep decimal points,
/// single hyphens and Japanese vowel-length marks unchanged.
fn normalize_style_bert_punctuation(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut output = String::with_capacity(text.len());
    let mut index = 0;
    while index < chars.len() {
        let ch = chars[index];
        let decoration = matches!(ch, '…' | '⋯' | '‥' | '—' | '―' | '–')
            || (matches!(ch, '.' | '．' | '-') && chars.get(index + 1) == Some(&ch));
        if !decoration {
            output.push(ch);
            index += 1;
            continue;
        }
        index += 1;
        while chars
            .get(index)
            .is_some_and(|ch| matches!(ch, '…' | '⋯' | '‥' | '—' | '―' | '–' | '.' | '．' | '-'))
        {
            index += 1;
        }
        let previous = output.chars().rfind(|ch| !ch.is_whitespace());
        let next = chars[index..]
            .iter()
            .copied()
            .find(|ch| !ch.is_whitespace());
        if previous.is_some_and(|ch| ch.is_alphanumeric() || is_style_bert_closing_quote(ch)) {
            match next {
                None => output.push('。'),
                Some(ch) if is_style_bert_closing_quote(ch) => output.push('。'),
                Some(ch) if is_style_bert_boundary_suffix(ch) => {}
                Some(_) => output.push('、'),
            }
        }
    }
    output.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Preserve a complete spoken beat whenever it fits the synthesis budget. The
/// model needs both sides of a comma, hesitation or question to plan intonation.
/// Only oversized beats require independent synthesis and an external pause.
pub(super) fn plan_style_bert_prosody(
    text: &str,
    max_chars: usize,
    tuning: Option<StyleBertVoiceTuning>,
) -> Vec<StyleBertProsodySegment> {
    if !is_speakable_text(text) {
        return Vec::new();
    }
    let lines: Vec<_> = text
        .lines()
        .map(str::trim)
        .filter(|line| line.chars().any(char::is_alphanumeric))
        .collect();
    let mut segments = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let mut line_segments = plan_style_bert_line(line, max_chars, tuning);
        if index + 1 < lines.len() {
            if let Some(last) = line_segments.last_mut() {
                // A newline is an explicit spoken boundary even without punctuation.
                last.pause_after_ms = scale_style_bert_pause(320, style_bert_pause_scale(tuning));
            }
        }
        segments.extend(line_segments);
    }
    segments
}

fn plan_style_bert_line(
    text: &str,
    max_chars: usize,
    tuning: Option<StyleBertVoiceTuning>,
) -> Vec<StyleBertProsodySegment> {
    let normalized = normalize_style_bert_punctuation(text);
    let chars = normalized.chars().collect::<Vec<_>>();
    let max_chars = max_chars.max(1);
    let pause_scale = style_bert_pause_scale(tuning);
    let mut segments = Vec::new();
    let mut start = 0;
    while start < chars.len() {
        let remaining = &chars[start..];
        let count = if remaining.len() <= max_chars {
            remaining.len()
        } else {
            style_bert_bounded_cut(remaining, max_chars)
        };
        let text = remaining[..count].iter().collect::<String>();
        let pause = style_bert_boundary(remaining, count).map_or(120, |(_, pause)| pause);
        segments.push(StyleBertProsodySegment {
            text: text.trim().to_string(),
            pause_after_ms: if start + count == chars.len() {
                0
            } else {
                scale_style_bert_pause(pause, pause_scale)
            },
        });
        start += count;
    }
    segments
}

/// Prefer the last complete sentence, then the last clause within the budget.
/// Punctuation runs and closing quotes stay with the preceding speech. An
/// unpunctuated oversized input still has a bounded character fallback.
fn style_bert_bounded_cut(chars: &[char], max_chars: usize) -> usize {
    let mut sentence_cut = None;
    let mut clause_cut = None;
    let mut quotes = Vec::new();
    let minimum = (max_chars / 3).max(1);
    let mut fallback = max_chars;
    for index in 0..max_chars {
        match chars[index] {
            '「' => quotes.push('」'),
            '『' => quotes.push('』'),
            '（' | '(' => quotes.push(if chars[index] == '(' { ')' } else { '）' }),
            ch if quotes.last() == Some(&ch) => {
                quotes.pop();
            }
            _ => {}
        }
        let cut = index + 1;
        // Do not detach trailing punctuation/quotes from their preceding word.
        if chars
            .get(cut)
            .is_some_and(|ch| is_style_bert_boundary_suffix(*ch))
        {
            continue;
        }
        fallback = cut;
        if !quotes.is_empty() || cut < minimum {
            continue;
        }
        let Some((strong, _)) = style_bert_boundary(chars, cut) else {
            continue;
        };
        if !chars[cut..].iter().any(|ch| ch.is_alphanumeric()) {
            continue;
        }
        if strong {
            sentence_cut = Some(cut);
        } else if chars[cut..]
            .iter()
            .filter(|ch| ch.is_alphanumeric())
            .count()
            >= 4
        {
            clause_cut = Some(cut);
        }
    }
    sentence_cut.or(clause_cut).unwrap_or(fallback)
}

fn is_style_bert_closing_quote(ch: char) -> bool {
    matches!(
        ch,
        '」' | '』' | '）' | ')' | '】' | ']' | '〉' | '》' | '”' | '’'
    )
}

fn is_style_bert_boundary_suffix(ch: char) -> bool {
    is_style_bert_closing_quote(ch)
        || matches!(
            ch,
            '。' | '.'
                | '！'
                | '!'
                | '？'
                | '?'
                | '…'
                | '、'
                | '，'
                | ','
                | '；'
                | ';'
                | '：'
                | ':'
        )
}

fn style_bert_boundary(chars: &[char], cut: usize) -> Option<(bool, u32)> {
    let end = chars[..cut]
        .iter()
        .rposition(|ch| !ch.is_whitespace() && !is_style_bert_closing_quote(*ch))?;
    match chars[end] {
        '。' => Some((true, 220)),
        '.' if !(end > 0
            && chars[end - 1].is_ascii_alphanumeric()
            && chars.get(end + 1).is_some_and(char::is_ascii_alphanumeric)) =>
        {
            Some((true, 220))
        }
        '！' | '!' | '？' | '?' => Some((true, 280)),
        '…' => Some((false, 320)),
        '；' | ';' => Some((false, 160)),
        '：' | ':' => Some((false, 130)),
        '、' | '，' | ',' => Some((false, 90)),
        _ => None,
    }
}

pub(super) fn style_bert_pause_scale(tuning: Option<StyleBertVoiceTuning>) -> f64 {
    let pause_variation = tuning.unwrap_or_default().pause_variation.clamp(0.1, 2.0);
    (pause_variation / STYLE_BERT_DEFAULT_PAUSE_VARIATION).clamp(0.5, 2.0)
}

pub(super) fn scale_style_bert_pause(base_pause_ms: u32, pause_scale: f64) -> u32 {
    ((base_pause_ms as f64 * pause_scale).round() as u32).clamp(50, 600)
}
