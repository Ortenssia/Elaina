use serde::Serialize;

use super::event::ObjectEvent;
use super::SemanticEvent;

#[derive(Clone, Debug, Serialize)]
pub enum AppEvent {
    Dialogue(DialogueEvent),
    Multimodal(MultimodalEvent),
    Ui(UiEvent),
    Object(ObjectEvent),
    Semantic(SemanticEvent),
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationBeatEvent {
    pub session_id: String,
    pub turn_id: String,
    pub schema_id: String,
    pub sequence: u64,
    pub narration_zh: String,
    pub speech_zh: String,
    pub speech: String,
    pub speech_language: String,
    pub emotion: String,
    pub motion: String,
    pub pause_after_ms: u32,
    pub final_beat: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompanionBeatEvent {
    pub session_id: String,
    pub turn_id: String,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub life_state: Option<serde_json::Value>,
}

#[derive(Clone, Debug, Serialize)]
pub enum DialogueEvent {
    MoodChanged { mood: String, intimacy: f64 },
    ActionChanged { action: String },
    ConversationBeat { beat: ConversationBeatEvent },
    CompanionBeat { beat: CompanionBeatEvent },
    ConversationOutputFinalized { has_speech: bool },
    ZhToken { text: String },
    JaSentence { text: String },
    StreamFinished,
    Error { text: String },
}

#[derive(Clone, Debug, Serialize)]
pub enum MultimodalEvent {
    TtsIncrementalStarted {
        speech_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        turn_id: Option<String>,
        display_text: String,
    },
    TtsSegmentSynthesized {
        speech_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        turn_id: Option<String>,
        segment_id: u32,
        sequence: u64,
        wav_path: String,
        segment_text: String,
        duration_ms: u32,
        #[serde(default)]
        pause_after_ms: u32,
    },
    TtsIncrementalCommitted {
        speech_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        turn_id: Option<String>,
    },
    TtsSynthesized {
        wav_path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        turn_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        voice_language: Option<String>,
    },
    TtsError {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        turn_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        voice_language: Option<String>,
    },
    TtsCancelled {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        turn_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        voice_language: Option<String>,
    },
    TtsActivationState {
        operation_id: String,
        target_provider: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        previous_provider: Option<String>,
        phase: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        active_provider: Option<String>,
        model_status: String,
        switch_allowed: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rollback_status: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error_code: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error_message: Option<String>,
    },
    AsrResult {
        text: String,
    },
    VisionResult {
        summary: String,
        /// Bounded follow-up kind. Echoed so the frontend can route the
        /// result to the correct follow-up prompt and cannot mis-route a
        /// proactive roast into the generic image prompt or vice versa.
        /// Defaults to manual vision for legacy/untagged emitters.
        #[serde(default)]
        follow_up_kind: super::VisionFollowUpKind,
        /// Cache-scoped capture path for safe terminal cleanup. Only the
        /// dedicated proactive-capture entry point produces this; manual
        /// vision leaves it empty.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        capture_path: Option<String>,
    },
    LipSync {
        mouth_open: f64,
    },
    AudioPlaybackStarted,
    AudioPlaybackFinished,
}

#[derive(Clone, Debug, Serialize)]
pub enum UiEvent {
    BubbleShow { text: String, duration_ms: u64 },
    BubbleHide,
    StatusChanged { status: String },
    IntimacyUpdated { score: f64, level: String },
    MoodUpdated { mood: String },
    SkinChanged { path: String, is_preview: bool },
    SkinCacheRefreshed { path: String },
    WardrobeConflict { path: String, revision: u64 },
    BrowserOpen { url: String, title: String },
    BrowserClose,
    ExternalProcessCrashed { id: String },
    SettingsUpdated { settings: String },
    CharacterChanged { id: String },
}
