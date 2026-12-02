//! Unified performance beat contract for Desktop Companion and VN RP Theater.

use serde::{Deserialize, Serialize};

pub const STAGE_BEAT_SCHEMA_ID: &str = "elaina.stage-beat.v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageSurface {
    Companion,
    Theater,
}

impl StageSurface {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Companion => "companion",
            Self::Theater => "theater",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PresenceLevel {
    /// Silent posture / expression / gaze shift (zero text, zero audio).
    L0Silent,
    /// Non-intrusive 2-3s micro-thought bubble above mascot.
    L1MicroThought,
    /// Brief natural-gap remark with optional gentle voice.
    L2LightRemark,
    /// Full conversational or theatrical turn with voice and stage cues.
    L3Dialogue,
}

impl Default for PresenceLevel {
    fn default() -> Self {
        Self::L3Dialogue
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CameraCue {
    Center,
    FocusSpeaker,
    CloseUp,
    Wide,
    Shake,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneDirective {
    pub scene_tag: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lighting: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bgm_mood: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_hint: Option<String>,
    #[serde(default)]
    pub generate_cg: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageBeat {
    pub schema_id: String,
    pub sequence: u64,
    pub surface: StageSurface,
    pub speaker_id: String,
    pub display_text: String,
    pub speech_text: String,
    pub speech_language: String,
    pub emotion: String,
    pub motion: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub posture: Option<String>,
    pub pause_after_ms: u32,
    #[serde(default)]
    pub presence_level: PresenceLevel,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<CameraCue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene_directive: Option<SceneDirective>,
    pub final_beat: bool,
}

impl StageBeat {
    pub fn has_audible_speech(&self) -> bool {
        self.presence_level >= PresenceLevel::L2LightRemark && !self.speech_text.trim().is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presence_levels_order_from_silent_to_dialogue() {
        assert!(PresenceLevel::L0Silent < PresenceLevel::L1MicroThought);
        assert!(PresenceLevel::L1MicroThought < PresenceLevel::L2LightRemark);
        assert!(PresenceLevel::L2LightRemark < PresenceLevel::L3Dialogue);
    }

    #[test]
    fn stage_beat_round_trips_json_and_checks_audibility() {
        let beat = StageBeat {
            schema_id: STAGE_BEAT_SCHEMA_ID.into(),
            sequence: 1,
            surface: StageSurface::Theater,
            speaker_id: "elaina".into(),
            display_text: "雨声敲在旅店的窗棂上。".into(),
            speech_text: "雨の音が窓を叩いているわね。".into(),
            speech_language: "ja".into(),
            emotion: "calm".into(),
            motion: "none".into(),
            posture: Some("listening_rain".into()),
            pause_after_ms: 350,
            presence_level: PresenceLevel::L3Dialogue,
            camera: Some(CameraCue::FocusSpeaker),
            scene_directive: Some(SceneDirective {
                scene_tag: "rainy_inn_evening".into(),
                lighting: Some("warm_lamp".into()),
                bgm_mood: Some("quiet_rain".into()),
                prompt_hint: Some("cozy fantasy tavern room, rain outside window".into()),
                generate_cg: false,
            }),
            final_beat: true,
        };
        assert!(beat.has_audible_speech());
        let json = serde_json::to_string(&beat).unwrap();
        let parsed: StageBeat = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, beat);

        let mut silent = beat;
        silent.presence_level = PresenceLevel::L1MicroThought;
        assert!(!silent.has_audible_speech());
    }
}
