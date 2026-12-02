//! Strict streaming NDJSON decoder for unified `StageBeat` objects (`elaina.stage-beat.v1`)
//! plus a lossless adapter from legacy `CompanionBeat`.

use serde_json::Value;

use crate::domain::stage::{
    PresenceLevel, StageBeat, StageSurface, STAGE_BEAT_SCHEMA_ID,
};
use crate::service::dialogue::companion_stream::CompanionBeat;
use crate::service::ndjson::{
    complete_json_object_len, normalize_voice_language, reject_unknown_fields, require_fields,
    valid_motion,
};
use crate::{AppError, Result};

const MAX_STAGE_BEAT_BYTES: usize = 24 * 1024;
const MAX_DISPLAY_CHARS: usize = 1200;
const MAX_SPEECH_CHARS: usize = 800;

/// Lossless adapter mapping a desktop Companion beat into the unified `StageBeat`.
pub fn stage_beat_from_companion_beat(
    beat: &CompanionBeat,
    speaker_id: &str,
    presence_level: PresenceLevel,
) -> StageBeat {
    StageBeat {
        schema_id: STAGE_BEAT_SCHEMA_ID.into(),
        sequence: beat.sequence,
        surface: StageSurface::Companion,
        speaker_id: speaker_id.trim().to_string(),
        display_text: beat.spoken_zh.clone(),
        speech_text: beat.speech.clone(),
        speech_language: beat.speech_language.clone(),
        emotion: beat.emotion.clone(),
        motion: beat.motion.clone(),
        posture: None,
        pause_after_ms: beat.pause_after_ms,
        presence_level,
        camera: None,
        scene_directive: None,
        final_beat: beat.final_beat,
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StageStreamOutput {
    pub beats: Vec<StageBeat>,
    pub raw: String,
}

impl StageStreamOutput {
    pub fn display_text(&self) -> String {
        self.beats
            .iter()
            .map(|beat| beat.display_text.trim())
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

pub struct StageBeatStreamParser {
    surface: StageSurface,
    default_speaker_id: String,
    default_voice_language: String,
    max_beats: usize,
    pending: String,
    raw: String,
    output: StageStreamOutput,
    next_sequence: u64,
    terminal_seen: bool,
    needs_separator: bool,
}

impl StageBeatStreamParser {
    pub fn new(
        surface: StageSurface,
        default_speaker_id: impl Into<String>,
        max_beats: usize,
        voice_language: &str,
    ) -> Self {
        Self {
            surface,
            default_speaker_id: default_speaker_id.into(),
            default_voice_language: normalize_voice_language(voice_language)
                .unwrap_or("ja")
                .to_string(),
            max_beats: max_beats.clamp(1, 16),
            pending: String::new(),
            raw: String::new(),
            output: StageStreamOutput::default(),
            next_sequence: 1,
            terminal_seen: false,
            needs_separator: false,
        }
    }

    pub fn push(&mut self, chunk: &str) -> Result<Vec<StageBeat>> {
        self.raw.push_str(chunk);
        self.pending.push_str(chunk);
        let mut beats = Vec::new();
        loop {
            if self.pending.is_empty() {
                break;
            }
            let leading_ws = self.pending.len() - self.pending.trim_start().len();
            if self.needs_separator && leading_ws == 0 {
                return Err(AppError::Parse(
                    "StageBeat NDJSON objects must be separated by whitespace".into(),
                ));
            }
            if leading_ws > 0 {
                self.pending.drain(..leading_ws);
                self.needs_separator = false;
            }
            if self.pending.is_empty() {
                break;
            }
            if !self.pending.starts_with('{') {
                return Err(AppError::Parse(
                    "StageBeat response must contain only raw JSON objects".into(),
                ));
            }
            let Some(object_end) = complete_json_object_len(&self.pending)? else {
                if self.pending.len() > MAX_STAGE_BEAT_BYTES {
                    return Err(AppError::Parse(
                        "StageBeat object exceeded the 24 KiB protocol limit".into(),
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

    pub fn finish(mut self) -> Result<StageStreamOutput> {
        if !self.pending.trim().is_empty() {
            return Err(AppError::Parse(
                "StageBeat stream ended with an incomplete JSON object".into(),
            ));
        }
        if self.output.beats.is_empty() {
            return Err(AppError::Parse(
                "StageBeat stream contained no valid beats".into(),
            ));
        }
        if !self.terminal_seen {
            return Err(AppError::Parse(
                "StageBeat stream ended without finalBeat=true".into(),
            ));
        }
        self.output.raw = self.raw;
        Ok(self.output)
    }

    fn parse_object(&mut self, line: &str) -> Result<StageBeat> {
        if self.terminal_seen {
            return Err(AppError::Parse(
                "StageBeat stream emitted data after its final beat".into(),
            ));
        }
        let mut value: Value = serde_json::from_str(line)
            .map_err(|error| AppError::Parse(format!("Invalid StageBeat JSON: {error}")))?;
        let allowed = [
            "type",
            "schemaId",
            "sequence",
            "surface",
            "speakerId",
            "displayText",
            "speechText",
            "speechLanguage",
            "emotion",
            "motion",
            "posture",
            "pauseAfterMs",
            "presenceLevel",
            "camera",
            "sceneDirective",
            "finalBeat",
        ];
        let required = [
            "type",
            "schemaId",
            "sequence",
            "displayText",
            "emotion",
            "pauseAfterMs",
            "finalBeat",
        ];
        {
            let object = value
                .as_object_mut()
                .ok_or_else(|| AppError::Parse("StageBeat NDJSON item must be an object".into()))?;
            if object.get("type").and_then(Value::as_str) != Some("stage_beat") {
                return Err(AppError::Parse(
                    "StageBeat NDJSON type must be stage_beat".into(),
                ));
            }
            if !object.contains_key("surface") {
                object.insert("surface".into(), Value::String(self.surface.as_str().into()));
            }
            if !object.contains_key("speakerId") {
                object.insert(
                    "speakerId".into(),
                    Value::String(self.default_speaker_id.clone()),
                );
            }
            if !object.contains_key("speechText") {
                object.insert("speechText".into(), Value::String(String::new()));
            }
            if !object.contains_key("speechLanguage") {
                object.insert(
                    "speechLanguage".into(),
                    Value::String(self.default_voice_language.clone()),
                );
            }
            if !object.contains_key("motion") {
                object.insert("motion".into(), Value::String("none".into()));
            }
            reject_unknown_fields(object.keys().map(String::as_str), &allowed)?;
            require_fields(object, &required)?;
            object.remove("type");
        }

        let mut beat: StageBeat = serde_json::from_value(value)
            .map_err(|error| AppError::Parse(format!("Invalid StageBeat fields: {error}")))?;
        self.validate(&mut beat)?;
        self.next_sequence = self.next_sequence.saturating_add(1);
        self.terminal_seen = beat.final_beat;
        self.output.beats.push(beat.clone());
        Ok(beat)
    }

    fn validate(&self, beat: &mut StageBeat) -> Result<()> {
        if beat.schema_id != STAGE_BEAT_SCHEMA_ID {
            return Err(AppError::Parse(format!(
                "Unsupported StageBeat schema '{}'",
                beat.schema_id
            )));
        }
        if beat.surface != self.surface {
            return Err(AppError::Parse(format!(
                "StageBeat surface mismatch: expected {}, got {}",
                self.surface.as_str(),
                beat.surface.as_str()
            )));
        }
        if beat.sequence != self.next_sequence || beat.sequence as usize > self.max_beats {
            return Err(AppError::Parse(format!(
                "StageBeat sequence must be {} within max {}, got {}",
                self.next_sequence, self.max_beats, beat.sequence
            )));
        }
        if beat.speaker_id.trim().is_empty() || beat.speaker_id.len() > 64 {
            return Err(AppError::Parse(
                "StageBeat speakerId must be 1..=64 bytes".into(),
            ));
        }
        if beat.presence_level > PresenceLevel::L0Silent && beat.display_text.trim().is_empty() {
            return Err(AppError::Parse(
                "Non-silent StageBeat displayText must not be empty".into(),
            ));
        }
        if beat.display_text.chars().count() > MAX_DISPLAY_CHARS {
            return Err(AppError::Parse(
                "StageBeat displayText exceeded character limit".into(),
            ));
        }
        if beat.speech_text.chars().count() > MAX_SPEECH_CHARS {
            return Err(AppError::Parse(
                "StageBeat speechText exceeded character limit".into(),
            ));
        }
        if let Some(lang) = normalize_voice_language(&beat.speech_language) {
            beat.speech_language = lang.into();
        } else {
            return Err(AppError::Parse(format!(
                "Unsupported StageBeat speechLanguage '{}'",
                beat.speech_language
            )));
        }
        if beat.emotion.trim().is_empty() || beat.emotion.len() > 48 {
            return Err(AppError::Parse(
                "StageBeat emotion must be 1..=48 bytes".into(),
            ));
        }
        if !valid_motion(&beat.motion) {
            return Err(AppError::Parse(format!(
                "Invalid StageBeat motion '{}'",
                beat.motion
            )));
        }
        if beat.pause_after_ms > 5_000 {
            return Err(AppError::Parse(
                "StageBeat pauseAfterMs must be <= 5000".into(),
            ));
        }
        if self.surface == StageSurface::Companion
            && (beat.camera.is_some() || beat.scene_directive.is_some())
        {
            return Err(AppError::Parse(
                "Companion StageBeat must not emit theater camera or sceneDirective".into(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::stage::CameraCue;

    #[test]
    fn parses_multi_speaker_theater_stream_with_scene_directive() {
        let mut parser = StageBeatStreamParser::new(StageSurface::Theater, "elaina", 6, "ja");
        let chunk1 = r#"{"type":"stage_beat","schemaId":"elaina.stage-beat.v1","sequence":1,"speakerId":"narrator","displayText":"窗外细雨绵绵，壁炉发出轻微的噼啪声。","speechText":"","speechLanguage":"ja","emotion":"calm","pauseAfterMs":300,"camera":"wide","sceneDirective":{"sceneTag":"rainy_inn","lighting":"warm_fire","bgmMood":"rain_soft","generateCg":false},"finalBeat":false}"#;
        let chunk2 = "\n{\"type\":\"stage_beat\",\"schemaId\":\"elaina.stage-beat.v1\",\"sequence\":2,\"speakerId\":\"elaina\",\"displayText\":\"看来今晚只能在这里歇脚了呢。\",\"speechText\":\"今夜はここに泊まるしかなさそうね。\",\"speechLanguage\":\"ja\",\"emotion\":\"relaxed\",\"motion\":\"nod\",\"pauseAfterMs\":250,\"camera\":\"focus_speaker\",\"finalBeat\":true}";

        let first = parser.push(&chunk1[..40]).unwrap();
        assert!(first.is_empty());
        let first = parser.push(&chunk1[40..]).unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].speaker_id, "narrator");
        assert_eq!(first[0].camera, Some(CameraCue::Wide));
        assert_eq!(
            first[0].scene_directive.as_ref().unwrap().scene_tag,
            "rainy_inn"
        );

        let second = parser.push(chunk2).unwrap();
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].speaker_id, "elaina");
        assert!(second[0].has_audible_speech());

        let out = parser.finish().unwrap();
        assert_eq!(out.beats.len(), 2);
        assert!(out.display_text().contains("壁炉"));
    }

    #[test]
    fn companion_surface_rejects_theater_only_scene_directives() {
        let mut parser = StageBeatStreamParser::new(StageSurface::Companion, "elaina", 4, "ja");
        let bad = r#"{"type":"stage_beat","schemaId":"elaina.stage-beat.v1","sequence":1,"displayText":"晚安。","speechText":"おやすみ。","speechLanguage":"ja","emotion":"calm","pauseAfterMs":200,"sceneDirective":{"sceneTag":"bedroom"},"finalBeat":true}"#;
        let err = parser.push(bad).unwrap_err();
        assert!(err.to_string().contains("theater camera or sceneDirective"));
    }
}
