//! Pure domain contracts shared by Surface A (Desktop Companion) and
//! Surface B (Multimodal Visual Novel RP Theater).

pub mod beat;
pub mod budget;
pub mod character;
pub mod codex;
pub mod episodic_memory;
pub mod living_mind;
pub mod lorebook;
pub mod memory_firewall;
pub mod offstage_agenda;
pub mod persona_analyzer;
pub mod resource_ledger;
pub mod scene_cache;
pub mod universal_state;
pub mod world_inference;
pub mod world_laws;

pub use beat::{
    CameraCue, PresenceLevel, SceneDirective, StageBeat, StageSurface, STAGE_BEAT_SCHEMA_ID,
};
pub use budget::{
    estimate_domain_tokens, TheaterBudgetTier, TheaterPlayMode, TheaterRuntimeStatusSummary,
    TheaterTokenBudgetProfile,
};
pub use character::{
    CharacterCard, CharacterVisualKind, LorebookEntry, LorebookSelectiveLogic, MemoryScope,
    VoiceBinding,
};
pub use codex::{
    apply_model_profile_to_preset, build_theater_turn_metrics, compute_prompt_prefix_diff,
    default_direct_narrative_preset, default_director_ndjson_preset, default_user_persona,
    extract_tavern_helper_scripts, InjectionPosition, LorebookHitTrace, LorebookPosition,
    MemoryAuditTrace, OutputProtocolMode, PrefillMode, PromptAssemblyTrace, PromptBlock, PromptDispatchedMeta,
    PromptPrefixDiff, PromptRole, PromptTraceMessage, RegexPlacement, RegexScript,
    RoleMergeStrategy, SamplingParams, SPresetChatSquash, SPresetForcedPostProcessing,
    SPresetOutputPreprocessing, SPresetScriptHook, SPresetToolBinding, TavernHelperButton,
    TavernHelperScript, TheaterModelProfile, TheaterPreset, TheaterSPresetConfig,
    TheaterTurnMetrics, UserPersona, Worldbook, BUILTIN_PERSONA_TRAVELER_ID,
    BUILTIN_PRESET_DIRECT_ID, BUILTIN_PRESET_DIRECTOR_ID,
};
pub use episodic_memory::{
    extract_branch_episodic_events, extract_inline_summary_tag, render_episodic_memory_cue,
    render_episodic_memory_cue_with_constraints, sanitize_scene_constraints, strip_details_blocks,
    BlockedPerspectiveDossierTrace, EpisodicContinuityTrace, EpisodicEvent, EpisodicEventKind,
    EpisodicEventStatus, EpisodicExtractionInput, EpisodicExtractionResult, EpisodicTurnSignal,
    DIRECTIVE_MAX_ACTIVE_ITEMS, DIRECTIVE_RECENCY_WINDOW_FLOORS, EPISODIC_CUE_DEFAULT_MAX_TOKENS,
    EPISODIC_CUE_HARD_MAX_TOKENS, SCENE_CONSTRAINTS_MAX_ITEMS, SCENE_CONSTRAINT_MAX_CHARS,
};
pub use living_mind::{
    apply_director_review_action, build_mind_history_page, build_mind_journal_summary,
    merge_mind_journals, parse_living_mind_analyzer_json, project_living_mind_prompt_cues,
    replay_mind_journal_for_path, validate_and_apply_analyzer_delta, TheaterIdeologyDomainState,
    TheaterIdeologyMotion, TheaterIdeologyPole, TheaterIdeologyTension, TheaterMindActorRef,
    TheaterMindActorSummaryItem, TheaterMindActorView, TheaterMindAgenda, TheaterMindAgendaStatus,
    TheaterMindAwarenessKind, TheaterMindAxis, TheaterMindBelief, TheaterMindClaim,
    TheaterMindConflictRecord, TheaterMindDelta, TheaterMindDeltaOp, TheaterMindErosAxis,
    TheaterMindEvent, TheaterMindEventStatus, TheaterMindEvidenceRef, TheaterMindHistoryPage,
    TheaterMindIdeologyShift, TheaterMindIdeologyState, TheaterMindInterpretation,
    TheaterMindJournal, TheaterMindJournalSummary, TheaterMindReviewAction,
    TheaterMindReviewResult, TheaterMindStabilityKind, DEFAULT_LIVING_MIND_CUE_MAX_CHARS,
    THEATER_MIND_JOURNAL_SCHEMA_VERSION,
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
pub use offstage_agenda::*;
pub use resource_ledger::*;
pub use world_laws::*;
pub use persona_analyzer::{
    apply_format_protection, build_subject_perspective_binding_anchor,
    default_universal_persona_analyzer_config, detect_persona_perspective_contamination,
    extract_ruby_analyzer_from_card_data, format_ontology_mind_body,
    format_ontology_mind_for_prompt, infer_task_subject_actor,
    living_mind_deep_persona_analyzer_config, living_mind_four_persona_analyzer_config,
    living_mind_lite_persona_analyzer_config, normalize_ontology_npc_key,
    normalize_ontology_presence, parse_ontology_npc_cards, parse_ruby_analyzer_json,
    parse_ruby_analyzer_json_str, parse_single_ontology_mind_text,
    persona_analyzer_config_by_template, resolve_effective_discipline_note,
    resolve_effective_discipline_note_for_preset, sanitize_persona_cliches,
    strip_quoted_direct_speech, PerspectiveContamination, TheaterBranchPersonaState,
    TheaterOntologyMind, TheaterPersonaAnalyzerConfig, TheaterPersonaAnalyzerTask,
    TheaterPersonaDossierEntry, TheaterPersonaFormatProtection,
};
pub use scene_cache::{SceneCacheEntry, SceneCacheKey, SceneCacheManifest, SceneVisualKind};
pub use universal_state::{
    apply_universal_state_patch, format_universal_state_d2_projection, infer_universal_theme,
    parse_universal_state_patch, TheaterAwarenessLevel, TheaterUniversalCharacterPatch,
    TheaterUniversalCharacterState, TheaterUniversalEventPatch, TheaterUniversalEventRecord,
    TheaterUniversalLocationNode, TheaterUniversalLocationPatch, TheaterUniversalRelationship,
    TheaterUniversalRelationshipPatch, TheaterUniversalScenePatch, TheaterUniversalSceneState,
    TheaterUniversalStatePatch, TheaterUniversalStatusConfig, TheaterUniversalStatusUpdateMode,
    TheaterUniversalTheme, TheaterUniversalWorldState,
};
pub use world_inference::{
    estimate_world_cue_tokens, evaluate_world_inference, evaluate_world_inference_with_char_cap,
    extract_structured_story_clock,
    gregorian_weekday, push_world_suppression_key, sanitize_world_curated_rules,
    StructuredStoryClock, WorldAudienceScope, WorldCalendarKind, WorldCuratedPremise,
    WorldCuratedRule, WorldCuratedRuleScope, WorldInferenceCandidate, WorldInferenceDiagnostic,
    WorldInferenceInput, WorldInferenceKind, WorldInferenceOutput, WorldInferenceReasonCode,
    WorldPremiseKind, WorldPremiseRecord, WORLD_INFERENCE_MAX_CUE_CHARS,
    WORLD_INFERENCE_MAX_CUE_TOKENS, WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD,
    WORLD_INFERENCE_MAX_EMITTED, WORLD_INFERENCE_MAX_PAIRS, WORLD_INFERENCE_MAX_PROVISIONAL,
    WORLD_INFERENCE_MAX_RECORDS, WORLD_INFERENCE_MAX_SUPPRESSION_KEYS,
    WORLD_INFERENCE_RULE_VERSION,
};
