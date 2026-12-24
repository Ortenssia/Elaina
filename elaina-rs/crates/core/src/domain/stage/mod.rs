//! Pure domain contracts shared by Surface A (Desktop Companion) and
//! Surface B (Multimodal Visual Novel RP Theater).

pub mod beat;
pub mod character;
pub mod codex;
pub mod lorebook;
pub mod memory_firewall;
pub mod persona_analyzer;
pub mod scene_cache;

pub use beat::{
    CameraCue, PresenceLevel, SceneDirective, StageBeat, StageSurface, STAGE_BEAT_SCHEMA_ID,
};
pub use character::{
    CharacterCard, CharacterVisualKind, LorebookEntry, LorebookSelectiveLogic, MemoryScope,
    VoiceBinding,
};
pub use codex::{
    apply_model_profile_to_preset, build_theater_turn_metrics, default_direct_narrative_preset,
    default_director_ndjson_preset, default_user_persona, extract_tavern_helper_scripts,
    InjectionPosition, LorebookHitTrace, LorebookPosition, OutputProtocolMode, PrefillMode,
    PromptAssemblyTrace, PromptBlock, PromptRole, PromptTraceMessage, RegexPlacement, RegexScript,
    RoleMergeStrategy, SamplingParams, SPresetChatSquash, SPresetForcedPostProcessing,
    SPresetOutputPreprocessing, SPresetScriptHook, SPresetToolBinding, TavernHelperButton,
    TavernHelperScript, TheaterModelProfile, TheaterPreset, TheaterSPresetConfig,
    TheaterTurnMetrics, UserPersona, Worldbook, BUILTIN_PERSONA_TRAVELER_ID,
    BUILTIN_PRESET_DIRECT_ID, BUILTIN_PRESET_DIRECTOR_ID,
};
pub use lorebook::{
    match_lorebook_entries, match_lorebook_entries_with_options, match_lorebook_entries_with_turns,
    LorebookBudget, LorebookEntryTemporal, LorebookMatch, LorebookMatchOptions,
    LorebookTemporalState,
};
pub use memory_firewall::{
    can_flow_back_to_companion, can_read_companion_memory, resolve_memory_write_target,
    MemoryWriteTarget,
};
pub use persona_analyzer::{
    apply_format_protection, default_universal_persona_analyzer_config,
    extract_ruby_analyzer_from_card_data, parse_ruby_analyzer_json, parse_ruby_analyzer_json_str,
    sanitize_persona_cliches, TheaterBranchPersonaState, TheaterPersonaAnalyzerConfig,
    TheaterPersonaAnalyzerTask, TheaterPersonaDossierEntry, TheaterPersonaFormatProtection,
};
pub use scene_cache::{SceneCacheEntry, SceneCacheKey, SceneCacheManifest, SceneVisualKind};
