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
const STYLE_BERT_MIN_CLAUSE_CHARS: usize = 12;
const STYLE_BERT_MIN_REMAINING_CHARS: usize = 4;
pub(super) const STYLE_BERT_MAX_PROSODY_SEGMENTS: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct StyleBertProsodySegment {
    pub(super) text: String,
    pub(super) pause_after_ms: u32,
}

/// Plan deterministic cadence inside one spoken beat. The final segment has no
/// internal trailing pause because beat-level `pauseAfterMs` is applied by the
/// ordered playback layer after this complete WAV.
pub(super) fn plan_style_bert_prosody(
    text: &str,
    max_chars: usize,
    tuning: Option<StyleBertVoiceTuning>,
) -> Vec<StyleBertProsodySegment> {
    if !is_speakable_text(text) {
        return Vec::new();
    }
    let pause_scale = style_bert_pause_scale(tuning);
    let mut segments: Vec<StyleBertProsodySegment> = Vec::new();

    for bounded_chunk in split_text_for_tts(text, max_chars) {
        let chars = bounded_chunk.chars().collect::<Vec<_>>();
        let mut current = String::new();
        let mut spoken_chars = 0usize;

        for (index, ch) in chars.iter().copied().enumerate() {
            if is_closing_prosody_punctuation(ch) && spoken_chars == 0 && current.trim().is_empty()
            {
                if let Some(previous) = segments.last_mut() {
                    previous.text.push(ch);
                    continue;
                }
            }
            current.push(ch);
            if ch.is_alphanumeric() {
                spoken_chars += 1;
            }

            let Some((base_pause_ms, minimum_clause_chars)) = prosody_boundary(ch) else {
                continue;
            };

            let next = chars.get(index + 1).copied();
            if matches!(ch, '…' | '.') && next == Some(ch) {
                continue;
            }

            if spoken_chars == 0 {
                if let Some(previous) = segments.last_mut() {
                    previous.text.push_str(&current);
                    previous.pause_after_ms = previous
                        .pause_after_ms
                        .max(scale_style_bert_pause(base_pause_ms, pause_scale));
                    current.clear();
                }
                continue;
            }

            let remaining_spoken_chars = chars[index + 1..]
                .iter()
                .filter(|candidate| candidate.is_alphanumeric())
                .count();
            if spoken_chars < minimum_clause_chars
                || (minimum_clause_chars > 1
                    && remaining_spoken_chars < STYLE_BERT_MIN_REMAINING_CHARS)
            {
                continue;
            }

            push_style_bert_prosody_segment(
                &mut segments,
                &mut current,
                scale_style_bert_pause(base_pause_ms, pause_scale),
            );
            spoken_chars = 0;
        }

        if has_style_bert_spoken_text(&current) {
            push_style_bert_prosody_segment(
                &mut segments,
                &mut current,
                scale_style_bert_pause(120, pause_scale),
            );
        } else if !current.is_empty() {
            if let Some(previous) = segments.last_mut() {
                previous.text.push_str(&current);
            }
        }
    }

    segments.retain(|segment| has_style_bert_spoken_text(&segment.text));
    compact_style_bert_prosody_segments(&mut segments, max_chars);
    if let Some(last) = segments.last_mut() {
        last.pause_after_ms = 0;
    }
    segments
}

pub(super) fn has_style_bert_spoken_text(text: &str) -> bool {
    text.chars().any(|ch| ch.is_alphanumeric())
}

pub(super) fn compact_style_bert_prosody_segments(
    segments: &mut Vec<StyleBertProsodySegment>,
    max_chars: usize,
) {
    while segments.len() > STYLE_BERT_MAX_PROSODY_SEGMENTS {
        let Some(weakest_boundary) = segments[..segments.len() - 1]
            .iter()
            .enumerate()
            .filter(|(index, segment)| {
                segment.text.chars().count() + segments[*index + 1].text.chars().count()
                    <= max_chars
            })
            .min_by_key(|(_, segment)| segment.pause_after_ms)
            .map(|(index, _)| index)
        else {
            break;
        };
        let next = segments.remove(weakest_boundary + 1);
        segments[weakest_boundary].text.push_str(&next.text);
        segments[weakest_boundary].pause_after_ms = next.pause_after_ms;
    }
}

pub(super) fn push_style_bert_prosody_segment(
    segments: &mut Vec<StyleBertProsodySegment>,
    current: &mut String,
    pause_after_ms: u32,
) {
    let text = current.trim().to_string();
    current.clear();
    if !text.is_empty() {
        segments.push(StyleBertProsodySegment {
            text,
            pause_after_ms,
        });
    }
}

pub(super) fn prosody_boundary(ch: char) -> Option<(u32, usize)> {
    match ch {
        '。' | '.' => Some((220, 1)),
        '！' | '!' | '？' | '?' => Some((280, 1)),
        '…' => Some((320, 1)),
        '；' | ';' => Some((160, 8)),
        '：' | ':' => Some((130, 8)),
        '、' | '，' | ',' => Some((90, STYLE_BERT_MIN_CLAUSE_CHARS)),
        _ => None,
    }
}

pub(super) fn is_closing_prosody_punctuation(ch: char) -> bool {
    matches!(
        ch,
        '」' | '』' | '）' | ')' | '】' | ']' | '〉' | '》' | '”' | '’'
    )
}

pub(super) fn style_bert_pause_scale(tuning: Option<StyleBertVoiceTuning>) -> f64 {
    let pause_variation = tuning.unwrap_or_default().pause_variation.clamp(0.1, 2.0);
    (pause_variation / STYLE_BERT_DEFAULT_PAUSE_VARIATION).clamp(0.5, 2.0)
}

pub(super) fn scale_style_bert_pause(base_pause_ms: u32, pause_scale: f64) -> u32 {
    ((base_pause_ms as f64 * pause_scale).round() as u32).clamp(50, 600)
}
