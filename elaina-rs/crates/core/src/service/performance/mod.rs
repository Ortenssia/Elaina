//! Unified multimodal performance orchestration shared by Desktop Companion
//! (Surface A) and Visual Novel RP Theater (Surface B).

pub mod beat_stream;
pub mod cbs_macros;
pub mod chara_card;
pub mod lorebook_retriever;
pub mod preset_importer;
pub mod prompt_assembler;
pub mod regex_engine;
pub mod scene_compiler;
pub mod scene_visual;
pub mod voice_prefetch;

pub use beat_stream::{stage_beat_from_companion_beat, StageBeatStreamParser, StageStreamOutput};
pub use cbs_macros::{expand_cbs_macros, expand_cbs_macros_stateful, CbsContext, CbsRuntimeState};
pub use chara_card::{
    parse_chara_card_bytes, parse_chara_card_json, parse_chara_card_png, parse_imported_card_bytes,
    ParsedImportedCard,
};
pub use lorebook_retriever::HybridLorebookRetriever;
pub use preset_importer::{
    export_sillytavern_worldbook_json, import_sillytavern_preset_json,
    import_sillytavern_worldbook_json,
};
pub use prompt_assembler::{
    assemble_theater_prompt, combine_thinking_texts, extract_thinking_blocks,
    parse_direct_narrative_output, strip_direct_narrative_tags_for_stream,
    strip_status_blocks_for_prompt, AssembledPrompt, AttributedLoreHit, HistoryTurnPair,
    PromptAssemblyInput,
};
pub use regex_engine::{apply_regex_scripts, RegexRunReport};
pub use scene_compiler::{
    clean_opening_speech_text, compile_empty_stage_backdrop_prompt, infer_weather_from_context,
    resolve_scene_transition, SceneTransitionSpec,
};
pub use scene_visual::{
    SceneGenerationParams, SceneVisualResolution, SceneVisualService, SceneVisualStatus,
};
pub use voice_prefetch::{
    AudioSurfaceLease, BeatVoicePrefetchQueue, BeatVoiceSlotState, PrefetchSpeechJob,
};
