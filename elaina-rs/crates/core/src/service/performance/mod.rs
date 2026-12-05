//! Unified multimodal performance orchestration shared by Desktop Companion
//! (Surface A) and Visual Novel RP Theater (Surface B).

pub mod beat_stream;
pub mod cbs_macros;
pub mod chara_card;
pub mod lorebook_retriever;
pub mod scene_compiler;
pub mod scene_visual;
pub mod voice_prefetch;

pub use beat_stream::{stage_beat_from_companion_beat, StageBeatStreamParser, StageStreamOutput};
pub use cbs_macros::{expand_cbs_macros, CbsContext};
pub use chara_card::{
    parse_chara_card_bytes, parse_chara_card_json, parse_chara_card_png, parse_imported_card_bytes,
    ParsedImportedCard,
};
pub use lorebook_retriever::HybridLorebookRetriever;
pub use scene_compiler::{
    clean_opening_speech_text, compile_empty_stage_backdrop_prompt, infer_weather_from_context,
    resolve_scene_transition, SceneTransitionSpec,
};
pub use scene_visual::{SceneVisualResolution, SceneVisualService, SceneVisualStatus};
pub use voice_prefetch::{
    AudioSurfaceLease, BeatVoicePrefetchQueue, BeatVoiceSlotState, PrefetchSpeechJob,
};
