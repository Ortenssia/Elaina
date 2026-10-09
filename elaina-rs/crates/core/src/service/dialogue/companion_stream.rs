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

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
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
    pub final_beat: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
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
            return Err(AppError::Parse(
                "Companion response ended without finalBeat=true".into(),
            ));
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
        {
            let object = value
                .as_object_mut()
                .ok_or_else(|| AppError::Parse("Companion NDJSON item must be an object".into()))?;
            if object.get("type").and_then(Value::as_str) != Some("companion_beat") {
                return Err(AppError::Parse(
                    "Companion NDJSON type must be companion_beat".into(),
                ));
            }
            // `motion` is presentation metadata, not spoken content or an
            // authority-bearing field. A provider occasionally omits it even
            // when every semantic field is valid; normalize that one omission
            // to the canonical no-op instead of discarding the whole turn.
            if !object.contains_key("motion") {
                tracing::warn!(
                    "Companion beat omitted motion; applying canonical no-op motion=none"
                );
                object.insert("motion".into(), Value::String("none".into()));
            }
            reject_unknown_fields(object.keys().map(String::as_str), &required)?;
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
        if beat.sequence != self.next_sequence || beat.sequence as usize > self.max_beats {
            return Err(AppError::Parse(format!(
                "Companion beat sequence must be {} within max {}, got {}",
                self.next_sequence, self.max_beats, beat.sequence
            )));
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
            return Err(AppError::Parse(
                "Companion speechLanguage is not supported".into(),
            ));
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
        if !matches!(
            beat.emotion.as_str(),
            "Normal" | "Happy" | "Teasing" | "Sulking" | "Angry" | "Proud"
        ) || !valid_motion(&beat.motion)
            || beat.pause_after_ms > 1500
        {
            return Err(AppError::Parse(
                "Companion beat contains an unsupported performance field".into(),
            ));
        }
        if let Some(state) = &self.life_state {
            beat.motion = state.constrain_motion(&beat.motion, &mut self.motions_used).to_string();
        }
        Ok(())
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

}
