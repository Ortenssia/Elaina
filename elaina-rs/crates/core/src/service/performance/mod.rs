//! Unified multimodal performance orchestration shared by Desktop Companion
//! (Surface A) and Visual Novel RP Theater (Surface B).

pub mod beat_stream;
pub mod chara_card;
pub mod lorebook_retriever;
pub mod scene_visual;
pub mod voice_prefetch;

pub use beat_stream::{stage_beat_from_companion_beat, StageBeatStreamParser, StageStreamOutput};
pub use chara_card::{parse_chara_card_bytes, parse_chara_card_json, parse_chara_card_png};
pub use lorebook_retriever::HybridLorebookRetriever;
pub use scene_visual::{SceneVisualResolution, SceneVisualService, SceneVisualStatus};
pub use voice_prefetch::{
    AudioSurfaceLease, BeatVoicePrefetchQueue, BeatVoiceSlotState, PrefetchSpeechJob,
};
