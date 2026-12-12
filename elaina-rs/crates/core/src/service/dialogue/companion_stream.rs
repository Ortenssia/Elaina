//! Strict streamed wire decoder for the desktop Companion surface.
//!
//! Stardust has a different schema and parser. Sharing is limited to small JSON and
//! language-validation helpers; a field from one surface cannot be accepted by
//! the other surface and then discarded later.

use serde::Deserialize;
use serde_json::Value;
use crate::domain::life::presentation::CompanionStateSnapshot;

use crate::service::dialogue::companion::COMPANION_BEAT_SCHEMA_ID;
use crate::service::dialogue::language_guard::looks_like_japanese;
use crate::service::dialogue::reply_pipeline::emotion_decoration::{has_decorations, EmotionDecoration};
use crate::service::ndjson::{
    complete_json_object_len, contains_han, normalize_voice_language, reject_unknown_fields,
    require_fields, valid_motion,
};
use crate::service::speech::tts_preflight::{
    clean_voice_text, validate_voice_text, VoiceTextValidationResult,
};
use crate::{AppError, Result};

const MAX_BEAT_BYTES: usize = 16 * 1024;
const MAX_TEXT_CHARS: usize = 600;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompanionBeat {
    pub schema_id: String,
    pub sequence: u64,
    pub spoken_zh: String,
    pub speech: String,
    pub speech_language: String,
    pub emotion: String,
    pub motion: String,
    pub pause_after_ms: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assist_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prosody_anchor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style_weight: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<String>,
    pub final_beat: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EarlySpeechBeat {
    pub sequence: u64,
    pub speech: String,
    pub speech_language: String,
    pub emotion: String,
    pub assist_text: Option<String>,
    pub prosody_anchor: Option<String>,
    pub style_weight: Option<f32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CompanionStreamOutput {
    pub beats: Vec<CompanionBeat>,
    pub raw: String,
}

impl CompanionStreamOutput {
    pub fn spoken_zh(&self) -> String {
        self.beats
            .iter()
            .map(|beat| beat.spoken_zh.trim())
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn speech_text(&self) -> String {
        self.beats
            .iter()
            .map(|beat| beat.speech.trim())
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

pub struct CompanionBeatStreamParser {
    pending: String,
    raw: String,
    output: CompanionStreamOutput,
    next_sequence: u64,
    early_emitted_sequence: u64,
    max_beats: usize,
    voice_language: String,
    terminal_seen: bool,
    needs_separator: bool,
    life_state: Option<CompanionStateSnapshot>,
    motions_used: u8,
    decoration: EmotionDecoration,
    decoration_seen: bool,
}

impl CompanionBeatStreamParser {
    pub fn new(max_beats: usize, voice_language: &str) -> Self {
        Self {
            pending: String::new(),
            raw: String::new(),
            output: CompanionStreamOutput::default(),
            next_sequence: 1,
            early_emitted_sequence: 0,
            max_beats: max_beats.clamp(1, 6),
            voice_language: normalize_voice_language(voice_language)
                .unwrap_or("ja")
                .to_string(),
            terminal_seen: false,
            needs_separator: false,
            life_state: None,
            motions_used: 0,
            decoration: EmotionDecoration::new("natural"),
            decoration_seen: false,
        }
    }

    pub fn with_life_state(mut self, state: Option<CompanionStateSnapshot>) -> Self {
        self.life_state = state;
        self
    }

    pub fn with_emotion_style(mut self, style: &str) -> Self {
        self.decoration = EmotionDecoration::new(style);
        self
    }

    pub fn push(&mut self, chunk: &str) -> Result<Vec<CompanionBeat>> {
        self.raw.push_str(chunk);
        self.pending.push_str(chunk);
        let mut beats = Vec::new();
        loop {
            if self.pending.is_empty() {
                break;
            }
            let leading_whitespace = self.pending.len() - self.pending.trim_start().len();
            if self.needs_separator && leading_whitespace == 0 {
                return Err(AppError::Parse(
                    "Companion NDJSON objects must be separated by whitespace".into(),
                ));
            }
            if leading_whitespace > 0 {
                self.pending.drain(..leading_whitespace);
                self.needs_separator = false;
            }
            if self.pending.is_empty() {
                break;
            }
            if !self.pending.starts_with('{') {
                return Err(AppError::Parse(
                    "Companion response must contain only raw JSON objects".into(),
                ));
            }
            let Some(object_end) = complete_json_object_len(&self.pending)? else {
                if self.pending.len() > MAX_BEAT_BYTES {
                    return Err(AppError::Parse(
                        "Companion response object exceeded the 16 KiB protocol limit".into(),
                    ));
                }
                break;
            };
            let object = self.pending[..object_end].to_string();
            self.pending.drain(..object_end);
            beats.push(self.parse_object(&object)?);
            self.needs_separator = true;
        }
        Ok(beats)
    }

    pub fn finish(mut self) -> Result<CompanionStreamOutput> {
        if !self.pending.trim().is_empty() {
            return Err(AppError::Parse(
                "Companion response ended with an incomplete JSON object".into(),
            ));
        }
        if self.output.beats.is_empty() {
            return Err(AppError::Parse(
                "Companion response contained no valid spoken beats".into(),
            ));
        }
        if !self.terminal_seen {
            tracing::warn!(
                beat_count = self.output.beats.len(),
                "Companion response omitted finalBeat=true on last beat; promoting last beat as final"
            );
            if let Some(last) = self.output.beats.last_mut() {
                last.final_beat = true;
            }
        }
        self.output.raw = self.raw;
        Ok(self.output)
    }

    fn parse_object(&mut self, line: &str) -> Result<CompanionBeat> {
        if self.terminal_seen {
            return Err(AppError::Parse(
                "Companion response emitted data after its final beat".into(),
            ));
        }
        let mut value: Value = serde_json::from_str(line)
            .map_err(|error| AppError::Parse(format!("Invalid Companion NDJSON: {error}")))?;
        let required = [
            "type",
            "schemaId",
            "sequence",
            "spokenZh",
            "speech",
            "speechLanguage",
            "emotion",
            "motion",
            "pauseAfterMs",
            "finalBeat",
        ];
        let allowed = [
            "type",
            "schemaId",
            "sequence",
            "spokenZh",
            "speech",
            "speechLanguage",
            "emotion",
            "motion",
            "pauseAfterMs",
            "assistText",
            "prosodyAnchor",
            "styleWeight",
            "camera",
            "finalBeat",
        ];
        {
            let object = value
                .as_object_mut()
                .ok_or_else(|| AppError::Parse("Companion NDJSON item must be an object".into()))?;
            if object.get("type").and_then(Value::as_str) != Some("companion_beat") {
                return Err(AppError::Parse(
                    "Companion NDJSON type must be companion_beat".into(),
                ));
            }
            // Normalize omitted non-authoritative presentation fields so minor
            // LLM slips do not discard an otherwise valid conversational turn.
            if !object.contains_key("schemaId") {
                object.insert(
                    "schemaId".into(),
                    Value::String(COMPANION_BEAT_SCHEMA_ID.into()),
                );
            }
            if !object.contains_key("sequence") {
                object.insert("sequence".into(), Value::from(self.next_sequence));
            }
            if !object.contains_key("speechLanguage") {
                object.insert(
                    "speechLanguage".into(),
                    Value::String(self.voice_language.clone()),
                );
            }
            if !object.contains_key("emotion") {
                object.insert("emotion".into(), Value::String("Normal".into()));
            }
            if !object.contains_key("motion") {
                tracing::warn!(
                    "Companion beat omitted motion; applying canonical no-op motion=none"
                );
                object.insert("motion".into(), Value::String("none".into()));
            }
            if !object.contains_key("pauseAfterMs") {
                object.insert("pauseAfterMs".into(), Value::from(0u32));
            }
            if !object.contains_key("finalBeat") {
                object.insert("finalBeat".into(), Value::Bool(false));
            }
            reject_unknown_fields(object.keys().map(String::as_str), &allowed)?;
            require_fields(object, &required)?;
        }
        let mut beat: CompanionBeat = serde_json::from_value(value)?;
        if let Some(language) = normalize_voice_language(&beat.speech_language) {
            beat.speech_language = language.into();
        }
        self.validate(&mut beat)?;
        // Apply display preferences before both the live event and final output
        // receive this beat. Only the last beat fills a missing lively decoration
        // so earlier model-authored decorations are neither duplicated nor lost.
        beat.spoken_zh = self.decoration.display_text(
            &beat.spoken_zh,
            &beat.emotion,
            beat.final_beat && !self.decoration_seen,
        );
        self.decoration_seen |= has_decorations(&beat.spoken_zh);
        self.next_sequence = self.next_sequence.saturating_add(1);
        self.terminal_seen = beat.final_beat;
        self.output.beats.push(beat.clone());
        Ok(beat)
    }

    fn validate(&mut self, beat: &mut CompanionBeat) -> Result<()> {
        if beat.schema_id != COMPANION_BEAT_SCHEMA_ID {
            return Err(AppError::Parse(format!(
                "Unsupported Companion beat schema '{}'",
                beat.schema_id
            )));
        }
        if self.output.beats.len() >= self.max_beats {
            return Err(AppError::Parse(format!(
                "Companion beat count exceeded max {}",
                self.max_beats
            )));
        }
        if beat.sequence != self.next_sequence {
            tracing::warn!(
                expected = self.next_sequence,
                got = beat.sequence,
                "Companion beat sequence drifted; normalizing to next sequence"
            );
            beat.sequence = self.next_sequence;
        }
        if beat.spoken_zh.trim().is_empty()
            || beat.spoken_zh.chars().count() > MAX_TEXT_CHARS
            || !contains_han(&beat.spoken_zh)
            || looks_like_japanese(&clean_voice_text(&beat.spoken_zh))
        {
            return Err(AppError::Parse(
                "Companion spokenZh must be non-empty natural Chinese dialogue".into(),
            ));
        }
        if beat.speech.chars().count() > MAX_TEXT_CHARS {
            return Err(AppError::Parse(
                "Companion speech must be bounded TTS text".into(),
            ));
        }
        if normalize_voice_language(&beat.speech_language).is_none() {
            tracing::warn!(
                speech_language = %beat.speech_language,
                fallback = %self.voice_language,
                "Companion speechLanguage unsupported; falling back to configured voice language"
            );
            beat.speech_language = self.voice_language.clone();
        }
        // Keep the Chinese beat visible. The stream emitter repairs a missing or
        // wrong-language speech candidate before it can reach TTS.
        if beat.speech_language == self.voice_language {
            if let VoiceTextValidationResult::Ready(cleaned) =
                validate_voice_text(&beat.speech, &self.voice_language)
            {
                beat.speech = cleaned;
            }
        }
        let normalized_emotion = normalize_companion_emotion(&beat.emotion);
        if normalized_emotion != beat.emotion {
            tracing::warn!(
                raw_emotion = %beat.emotion,
                normalized = normalized_emotion,
                "Companion beat emotion normalized to supported set"
            );
            beat.emotion = normalized_emotion.into();
        }
        if !valid_motion(&beat.motion) {
            tracing::warn!(
                raw_motion = %beat.motion,
                "Companion beat motion unsupported; falling back to none"
            );
            beat.motion = "none".into();
        }
        if beat.pause_after_ms > 1500 {
            tracing::warn!(
                raw_pause_ms = beat.pause_after_ms,
                "Companion beat pauseAfterMs exceeded 1500ms; clamping"
            );
            beat.pause_after_ms = 1500;
        }
        if let Some(assist) = beat.assist_text.as_mut() {
            let trimmed = assist.trim().to_string();
            if trimmed.is_empty() {
                beat.assist_text = None;
            } else if trimmed.chars().count() > 120 {
                *assist = trimmed.chars().take(120).collect();
            } else {
                *assist = trimmed;
            }
        }
        if let Some(anchor) = beat.prosody_anchor.as_mut() {
            let trimmed = anchor.trim().to_ascii_lowercase();
            if trimmed.is_empty() {
                beat.prosody_anchor = None;
            } else if trimmed.len() > 48
                || !trimmed
                    .chars()
                    .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_' || ch == '-')
            {
                tracing::warn!(
                    raw_anchor = %anchor,
                    "Companion prosodyAnchor invalid; ignoring optional anchor"
                );
                beat.prosody_anchor = None;
            } else {
                *anchor = trimmed;
            }
        }
        if let Some(weight) = beat.style_weight {
            if !weight.is_finite() || !(0.0..=2.0).contains(&weight) {
                return Err(AppError::Parse(
                    "Companion styleWeight must be within 0.0..=2.0".into(),
                ));
            }
        }
        if let Some(camera) = beat.camera.as_mut() {
            let trimmed = camera.trim().to_ascii_lowercase();
            if trimmed.is_empty() {
                beat.camera = None;
            } else if !matches!(
                trimmed.as_str(),
                "center" | "focus_speaker" | "close_up" | "wide" | "shake"
            ) {
                tracing::warn!(
                    raw_camera = %camera,
                    "Companion camera cue unsupported; ignoring optional camera"
                );
                beat.camera = None;
            } else {
                *camera = trimmed;
            }
        }
        if let Some(state) = &self.life_state {
            beat.motion = state.constrain_motion(&beat.motion, &mut self.motions_used).to_string();
        }
        Ok(())
    }

    /// Incrementally scan an in-flight JSON object for a completed `"speech"` field
    /// so speech-first beats can enter TTS synthesis before `"spokenZh"` finishes streaming.
    pub fn poll_early_speech(&mut self) -> Option<EarlySpeechBeat> {
        if self.terminal_seen || self.early_emitted_sequence >= self.next_sequence {
            return None;
        }
        if self.next_sequence as usize > self.max_beats {
            return None;
        }
        let trimmed = self.pending.trim_start();
        if !trimmed.starts_with('{') {
            return None;
        }
        let speech_raw = extract_completed_json_string(trimmed, "speech")?;
        if let Some(lang) = extract_completed_json_string(trimmed, "speechLanguage") {
            let normalized = normalize_voice_language(&lang)?;
            if normalized != self.voice_language {
                return None;
            }
        }
        let VoiceTextValidationResult::Ready(cleaned_speech) =
            validate_voice_text(&speech_raw, &self.voice_language)
        else {
            return None;
        };
        let emotion = extract_completed_json_string(trimmed, "emotion")
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "Normal".to_string());
        let assist_text = extract_completed_json_string(trimmed, "assistText")
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty() && value.chars().count() <= 120);
        let prosody_anchor = extract_completed_json_string(trimmed, "prosodyAnchor")
            .map(|value| value.trim().to_string())
            .filter(|value| {
                !value.is_empty()
                    && value.len() <= 48
                    && value
                        .chars()
                        .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_' || ch == '-')
            });
        let style_weight = extract_completed_json_number(trimmed, "styleWeight")
            .filter(|value| value.is_finite() && (0.0..=2.0).contains(value));

        self.early_emitted_sequence = self.next_sequence;
        Some(EarlySpeechBeat {
            sequence: self.next_sequence,
            speech: cleaned_speech,
            speech_language: self.voice_language.clone(),
            emotion,
            assist_text,
            prosody_anchor,
            style_weight,
        })
    }
}

fn find_top_level_json_field_value_start(json_prefix: &str, key: &str) -> Option<usize> {
    let bytes = json_prefix.as_bytes();
    let mut index = 0usize;
    let mut depth = 0usize;
    while index < bytes.len() {
        let ch = bytes[index];
        if ch.is_ascii_whitespace() {
            index += 1;
            continue;
        }
        if ch == b'{' {
            depth += 1;
            index += 1;
            continue;
        }
        if ch == b'}' {
            depth = depth.saturating_sub(1);
            index += 1;
            continue;
        }
        if ch == b'"' {
            let Some((parsed, end)) = parse_json_string_literal(&json_prefix[index..]) else {
                return None;
            };
            let after_key = index + end;
            let mut cursor = after_key;
            while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                cursor += 1;
            }
            if depth == 1 && cursor < bytes.len() && bytes[cursor] == b':' {
                cursor += 1;
                while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                    cursor += 1;
                }
                if parsed == key {
                    return Some(cursor);
                }
                // Skip the value of this non-matching key cleanly.
                index = skip_json_value_prefix(json_prefix, cursor)?;
                continue;
            }
            index = after_key;
            continue;
        }
        index += 1;
    }
    None
}

fn parse_json_string_literal(slice: &str) -> Option<(String, usize)> {
    if !slice.starts_with('"') {
        return None;
    }
    let mut escaped = false;
    for (offset, ch) in slice[1..].char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '"' {
            let literal = &slice[..1 + offset + 1];
            let decoded: String = serde_json::from_str(literal).ok()?;
            return Some((decoded, 1 + offset + 1));
        }
    }
    None
}

fn skip_json_value_prefix(json_prefix: &str, start: usize) -> Option<usize> {
    let rest = &json_prefix[start..];
    let first = rest.as_bytes().first().copied()?;
    if first == b'"' {
        let (_, len) = parse_json_string_literal(rest)?;
        return Some(start + len);
    }
    if first == b'{' || first == b'[' {
        let mut depth = 0usize;
        let mut in_string = false;
        let mut escaped = false;
        for (offset, ch) in rest.char_indices() {
            if in_string {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    in_string = false;
                }
                continue;
            }
            match ch {
                '"' => in_string = true,
                '{' | '[' => depth += 1,
                '}' | ']' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return Some(start + offset + ch.len_utf8());
                    }
                }
                _ => {}
            }
        }
        return None;
    }
    for (offset, ch) in rest.char_indices() {
        if matches!(ch, ',' | '}' | ']') {
            return Some(start + offset);
        }
    }
    None
}

fn extract_completed_json_string(json_prefix: &str, key: &str) -> Option<String> {
    let start = find_top_level_json_field_value_start(json_prefix, key)?;
    let (decoded, _) = parse_json_string_literal(&json_prefix[start..])?;
    Some(decoded)
}

fn extract_completed_json_number(json_prefix: &str, key: &str) -> Option<f32> {
    let start = find_top_level_json_field_value_start(json_prefix, key)?;
    let rest = &json_prefix[start..];
    let end = rest.find(|ch: char| matches!(ch, ',' | '}' | ' ' | '\t' | '\r' | '\n'))?;
    rest[..end].parse::<f32>().ok()
}

fn normalize_companion_emotion(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "normal" | "neutral" | "calm" | "relaxed" | "peaceful" | "default" => "Normal",
        "happy" | "smile" | "cheerful" | "glad" | "joy" | "joyful" | "delighted" | "amused" => "Happy",
        "teasing" | "playful" | "mischievous" | "tease" | "wry" | "sarcastic" => "Teasing",
        "sulking" | "pout" | "pouting" | "grumpy" | "petulant" => "Sulking",
        "angry" | "mad" | "furious" | "upset" => "Angry",
        "proud" | "confident" | "boastful" => "Proud",
        "smug" | "cheeky" | "triumphant" => "Smug",
        "deadpan" | "flat" | "unimpressed" | "blank" | "stoic" | "dry" => "Deadpan",
        "annoyed" | "irritated" | "exasperated" | "frustrated" => "Annoyed",
        "sad" | "melancholy" | "sorry" | "down" | "lonely" => "Sad",
        "embarrassed" | "shy" | "blush" | "flustered" | "bashful" => "Embarrassed",
        "curious" | "interested" | "wondering" | "inquisitive" | "thoughtful" | "thinking" => "Curious",
        "gentle" | "warm" | "soft" | "kind" | "affectionate" | "tender" | "caring" => "Gentle",
        "surprised" | "shocked" | "startled" | "amazed" | "astonished" => "Surprised",
        "sigh" | "tired" | "weary" | "helpless" | "resigned" | "sleepy" => "Sigh",
        "excited" | "enthusiastic" | "eager" | "thrilled" => "Excited",
        _ => "Normal",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lively_decoration_is_part_of_emitted_and_stored_final_beat() {
        let mut parser = CompanionBeatStreamParser::new(3, "ja").with_emotion_style("lively");
        let first = parser.push(&(line(1, false) + "\n")).unwrap();
        assert!(!has_decorations(&first[0].spoken_zh));
        let wire = line(2, true);
        let split = wire.find("spokenZh").unwrap();
        assert!(parser.push(&wire[..split]).unwrap().is_empty());
        let last = parser.push(&wire[split..]).unwrap();
        assert!(has_decorations(&last[0].spoken_zh));
        assert_eq!(last[0].speech, "もちろん、あなたのことは覚えていますよ。");
        let output = parser.finish().unwrap();
        assert_eq!(output.beats, [first, last].concat());
        let mut reply = crate::service::dialogue::reply_pipeline::ParsedReply { display_zh: output.spoken_zh(), mood: "Happy".into(), ..Default::default() };
        use crate::service::dialogue::reply_pipeline::ReplyProcessor;
        EmotionDecoration::new("lively").process(&mut reply).unwrap();
        assert_eq!(reply.display_zh, output.spoken_zh());
    }

    #[test]
    fn earlier_model_decoration_suppresses_lively_fallback_on_later_beats() {
        for decoration in ["😊", "(≧▽≦)"] {
            let mut parser = CompanionBeatStreamParser::new(2, "ja").with_emotion_style("lively");
            let mut value: Value = serde_json::from_str(&line(1, false)).unwrap();
            value["spokenZh"] = format!("欢迎回来 {decoration}").into();
            assert!(has_decorations(&parser.push(&(value.to_string() + "\n")).unwrap()[0].spoken_zh));
            assert_eq!(parser.push(&line(2, true)).unwrap()[0].spoken_zh, "我当然记得你。");
            assert_eq!(parser.finish().unwrap().beats.len(), 2);
        }
    }

    #[test]
    fn restrained_stream_removes_only_display_decoration_before_emission() {
        let mut value: Value = serde_json::from_str(&line(1, true)).unwrap();
        value["spokenZh"] = "我记得（上周）的事情。👩🏽‍💻 (≧▽≦)".into();
        let mut parser = CompanionBeatStreamParser::new(2, "ja").with_emotion_style("restrained");
        let emitted = parser.push(&value.to_string()).unwrap();
        assert_eq!(emitted[0].spoken_zh, "我记得（上周）的事情。");
        assert_eq!(emitted[0].speech, "もちろん、あなたのことは覚えていますよ。");
        assert_eq!(parser.finish().unwrap().beats, emitted);
    }

    #[test]
    fn tired_stream_keeps_happy_emotion_and_limits_motion_across_beats() {
        let mut state = crate::domain::life::state::LifeState::default();
        state.energy.level = 0.2;
        let view = CompanionStateSnapshot::from_state(&state);
        let mut parser = CompanionBeatStreamParser::new(6, "ja").with_life_state(Some(view));
        for sequence in 1..=3 {
            let mut value: Value = serde_json::from_str(&line(sequence, sequence == 3)).unwrap();
            value["emotion"] = serde_json::json!("Happy");
            value["motion"] = serde_json::json!(if sequence == 1 { "jump" } else { "small_nod" });
            parser.push(&(value.to_string() + "\n")).unwrap();
        }
        let output = parser.finish().unwrap();
        assert_eq!(output.beats.iter().map(|beat| beat.motion.as_str()).collect::<Vec<_>>(),
            vec!["none", "small_nod", "none"]);
        assert!(output.beats.iter().all(|beat| beat.emotion == "Happy"));
    }

    fn line(sequence: u64, final_beat: bool) -> String {
        serde_json::json!({
            "type": "companion_beat",
            "schemaId": COMPANION_BEAT_SCHEMA_ID,
            "sequence": sequence,
            "spokenZh": "我当然记得你。",
            "speech": "もちろん、あなたのことは覚えていますよ。",
            "speechLanguage": "ja",
            "emotion": "Happy",
            "motion": "smile_proud",
            "pauseAfterMs": 180,
            "finalBeat": final_beat,
        })
        .to_string()
    }

    #[test]
    fn streamed_beats_keep_decorated_bubbles_and_clean_only_speech() {
        let display = "好 ヽ(・∀・)ﾉ ヽ(・∀・)ﾉ 😊\n来！";
        let mut value: Value = serde_json::from_str(&line(1, false)).unwrap();
        value["spokenZh"] = display.into();
        value["speech"] = "お帰りなさい 🇯🇵 ヽ(・∀・)ﾉ\n今日は晴れです ❤️".into();
        let wire = value.to_string();
        let cut = wire.find("speechLanguage").unwrap();
        let mut parser = CompanionBeatStreamParser::new(2, "ja");
        assert!(parser.push(&wire[..cut]).unwrap().is_empty());
        let first = parser.push(&wire[cut..]).unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].spoken_zh, display);
        assert_eq!(first[0].speech, "お帰りなさい\n今日は晴れです");
        assert_eq!(first[0].pause_after_ms, 180);
        let second = parser.push(&format!("\n{}", line(2, true))).unwrap();
        assert_eq!(second[0].sequence, 2);
        assert_eq!(parser.finish().unwrap().beats.len(), 2);
    }

    #[test]
    fn companion_parser_accepts_its_schema_and_rejects_platform_fields() {
        let mut parser = CompanionBeatStreamParser::new(2, "ja");
        assert_eq!(parser.push(&line(1, true)).unwrap().len(), 1);
        assert_eq!(parser.finish().unwrap().spoken_zh(), "我当然记得你。");

        let mut rejects_rp = CompanionBeatStreamParser::new(2, "ja");
        let rp = serde_json::json!({
            "type": "beat",
            "schemaId": "elaina.stardust.conversation-beat.v1",
            "sequence": 1,
            "narrationZh": "她抬起眼。",
            "speechZh": "我记得。",
            "speech": "覚えています。",
            "speechLanguage": "ja",
            "emotion": "Normal",
            "motion": "none",
            "pauseAfterMs": 0,
            "finalBeat": true,
        });
        assert!(rejects_rp.push(&rp.to_string()).is_err());
    }

    #[test]
    fn separators_survive_empty_chunks_and_preserve_unicode_whitespace() {
        let first = line(1, false);
        let second = line(2, true);
        for space in "\t\n\u{b}\u{c}\r \u{85}\u{a0}\u{1680}\u{2000}\u{2001}\u{2002}\u{2003}\u{2004}\u{2005}\u{2006}\u{2007}\u{2008}\u{2009}\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}".chars() {
            let mut parser = CompanionBeatStreamParser::new(2, "ja");
            assert!(parser.push("").unwrap().is_empty());
            assert_eq!(parser.push(&format!("{space}{first}")).unwrap().len(), 1);
            assert!(parser.push("").unwrap().is_empty());
            assert!(parser.push(&space.to_string()).unwrap().is_empty());
            assert!(parser.push("").unwrap().is_empty());
            assert_eq!(parser.push(&second).unwrap().len(), 1);
            assert_eq!(parser.finish().unwrap().raw, format!("{space}{first}{space}{second}"));
        }
        for (tail, error) in [
            (second.as_str(), "objects must be separated"),
            ("\u{200b}", "objects must be separated"),
            ("garbage", "objects must be separated"),
            (" garbage", "only raw JSON objects"),
        ] {
            let mut parser = CompanionBeatStreamParser::new(2, "ja");
            parser.push(&first).unwrap();
            assert!(parser.push("").unwrap().is_empty());
            assert!(
                matches!(parser.push(tail), Err(AppError::Parse(message)) if message.contains(error))
            );
        }
    }

    #[test]
    fn object_limits_keep_existing_complete_and_incomplete_behavior() {
        let padded =
            |wire: String, spaces| wire.replacen('{', &format!("{{{}", " ".repeat(spaces)), 1);
        let combined = format!(
            "{}\n{}",
            padded(line(1, false), 9000),
            padded(line(2, true), 9000)
        );
        assert!(combined.len() > MAX_BEAT_BYTES);
        let mut parser = CompanionBeatStreamParser::new(2, "ja");
        assert_eq!(parser.push(&combined).unwrap().len(), 2);
        assert_eq!(parser.finish().unwrap().beats.len(), 2);

        let prefix = format!("{{{}", " ".repeat(MAX_BEAT_BYTES));
        let mut incomplete = CompanionBeatStreamParser::new(1, "ja");
        assert!(
            matches!(incomplete.push(&prefix), Err(AppError::Parse(message)) if message.contains("16 KiB"))
        );
        // Companion currently limits incomplete objects only; ablation preserves that policy.
        let mut complete = CompanionBeatStreamParser::new(1, "ja");
        assert_eq!(
            complete
                .push(&padded(line(1, true), MAX_BEAT_BYTES))
                .unwrap()
                .len(),
            1
        );
        assert_eq!(complete.finish().unwrap().beats.len(), 1);
    }

    #[test]
    fn poll_early_speech_dispatches_before_spoken_zh_completes_and_handles_escapes() {
        let mut parser = CompanionBeatStreamParser::new(3, "ja");
        let chunk1 = r#"{"type":"companion_beat","schemaId":"elaina.companion-beat.v1","sequence":1,"emotion":"Smug","motion":"action_puff_proud","assistText":"得意げに","prosodyAnchor":"smug_tease","styleWeight":0.85,"speechLanguage":"ja","speech":"ふふん、\"天才魔女\"の私に"#;
        assert!(parser.push(chunk1).unwrap().is_empty());
        assert!(parser.poll_early_speech().is_none());

        let chunk2 = r#"お任せあれ！","spokenZh":"哼哼，交给我吧"#;
        assert!(parser.push(chunk2).unwrap().is_empty());
        let early = parser.poll_early_speech().expect("speech closed before spokenZh");
        assert_eq!(early.sequence, 1);
        assert_eq!(early.emotion, "Smug");
        assert_eq!(early.assist_text.as_deref(), Some("得意げに"));
        assert_eq!(early.prosody_anchor.as_deref(), Some("smug_tease"));
        assert_eq!(early.style_weight, Some(0.85));
        assert!(early.speech.contains("天才魔女"));
        assert!(parser.poll_early_speech().is_none(), "must not emit duplicate early speech");

        let chunk3 = r#"。","camera":"close_up","pauseAfterMs":0,"finalBeat":true}"#;
        let beats = parser.push(chunk3).unwrap();
        assert_eq!(beats.len(), 1);
        assert_eq!(beats[0].camera.as_deref(), Some("close_up"));
        assert_eq!(beats[0].emotion, "Smug");
        assert!(parser.finish().is_ok());
    }

    #[test]
    fn optional_prosody_fields_validate_bounds_and_reject_unknown_keys() {
        let mut bad_weight = CompanionBeatStreamParser::new(1, "ja");
        let raw_bad_weight = serde_json::json!({
            "type": "companion_beat",
            "schemaId": COMPANION_BEAT_SCHEMA_ID,
            "sequence": 1,
            "spokenZh": "测试。",
            "speech": "テストです。",
            "speechLanguage": "ja",
            "emotion": "Deadpan",
            "motion": "none",
            "styleWeight": 4.5,
            "pauseAfterMs": 0,
            "finalBeat": true
        })
        .to_string();
        assert!(bad_weight.push(&raw_bad_weight).is_err());

        let mut bad_unknown = CompanionBeatStreamParser::new(1, "ja");
        let raw_unknown = serde_json::json!({
            "type": "companion_beat",
            "schemaId": COMPANION_BEAT_SCHEMA_ID,
            "sequence": 1,
            "spokenZh": "测试。",
            "speech": "テストです。",
            "speechLanguage": "ja",
            "emotion": "Deadpan",
            "motion": "none",
            "unexpectedKey": true,
            "pauseAfterMs": 0,
            "finalBeat": true
        })
        .to_string();
        assert!(bad_unknown.push(&raw_unknown).is_err());
    }

    #[test]
    fn benign_presentation_drift_normalizes_instead_of_aborting_turn() {
        let mut parser = CompanionBeatStreamParser::new(3, "ja");
        let drifted = serde_json::json!({
            "type": "companion_beat",
            "spokenZh": "这有什么难的，交给我吧。",
            "speech": "そんなの簡単ですよ、私に任せてください。",
            "emotion": "Playful",
            "motion": "INVALID MOTION NAME",
            "pauseAfterMs": 2800,
            "prosodyAnchor": "Not Valid Anchor!",
            "camera": "zoom_in_dramatic"
        })
        .to_string();
        let beats = parser.push(&drifted).expect("benign drift should recover");
        assert_eq!(beats.len(), 1);
        assert_eq!(beats[0].emotion, "Teasing");
        assert_eq!(beats[0].motion, "none");
        assert_eq!(beats[0].pause_after_ms, 1500);
        assert_eq!(beats[0].prosody_anchor, None);
        assert_eq!(beats[0].camera, None);
        let output = parser.finish().expect("omitted finalBeat should auto-promote");
        assert!(output.beats[0].final_beat);
    }
}
