//! Unified multimodal performance orchestration shared by Desktop Companion
//! (Surface A) and Visual Novel RP Theater (Surface B).

pub mod beat_stream;
pub mod card_workshop;
pub mod cbs_macros;
pub mod chara_card;
pub mod chatu8_preset;
pub mod asset_updater;
pub mod ejs_template;
pub mod history_rag;
pub mod lorebook_retriever;
pub mod memory_table;
pub mod mvu_engine;
pub mod output_parser;
pub mod output_sanitizer;
pub mod preset_importer;
pub mod prompt_assembler;
pub mod regex_engine;
pub mod scene_compiler;
pub mod slash_engine;
pub mod scene_visual;
pub mod voice_prefetch;

pub use asset_updater::{
    apply_mirror_prefix, fetch_remote_bytes_ssrf_safe, list_asset_backups, merge_card_in_place,
    merge_preset_in_place, merge_worldbook_in_place, parse_asset_manifest_json,
    parse_github_release_assets, read_asset_backup_payload, read_local_source_bytes, sha256_hex,
    validate_public_http_url, write_asset_backup, AssetBackupEntry, AssetBundleManifest, AssetKind,
    AssetUpdateCheckResult, BundleUpdatePreviewItem, PresetMergePolicy, TheaterAssetSubscription,
    UpdateSourceKind, MAX_REMOTE_CARD_BYTES, MAX_REMOTE_JSON_BYTES,
};
pub use beat_stream::{stage_beat_from_companion_beat, StageBeatStreamParser, StageStreamOutput};
pub use card_workshop::{
    build_card_copilot_messages, build_chara_card_spec_value, encode_chara_card_png,
    export_card_workspace_dir, export_chara_card_json, import_card_workspace_dir,
    lint_character_card, parse_card_copilot_reply, CardCopilotProposal, CardCopilotResponse,
    CardLintIssue, CardLintReport, CardTokenBudget, CardWorkspaceSyncReport,
};
pub use cbs_macros::{expand_cbs_macros, expand_cbs_macros_stateful, CbsContext, CbsRuntimeState};
pub use chara_card::{
    parse_chara_card_bytes, parse_chara_card_json, parse_chara_card_png, parse_imported_card_bytes,
    ParsedImportedCard,
};
pub use chatu8_preset::{
    compile_chatu8_messages, delete_chatu8_preset, import_chatu8_preset, list_chatu8_presets,
    load_chatu8_preset, parse_chatu8_images_output, parse_chatu8_preset_json, Chatu8PresetEntry,
    Chatu8PresetRecord, Chatu8PresetSummary, CompiledChatu8Prompt, PlannedInlineIllustration,
};
pub use ejs_template::{evaluate_ejs_template, EjsEvalContext, EjsEvalResult};
pub use history_rag::{
    HistoryEmbeddingCache, HistoryRagBudget, HistoryRagCandidate, HistoryRagConfig,
    HybridHistoryRetriever, RecalledHistoryExcerpt,
};
pub use lorebook_retriever::{HybridLorebookRetriever, LorebookEmbeddingCache};
pub use memory_table::{
    apply_memory_table_json_body, build_memory_table_backfill_messages,
    build_memory_table_update_protocol, build_memory_table_update_protocol_with_mvu,
    default_theater_memory_tables, extract_and_apply_memory_table_updates,
    extract_and_apply_st_table_edit_updates, format_memory_tables_for_prompt,
    format_mvu_readonly_context_for_ledger, strip_memory_table_tags,
    upgrade_memory_tables_to_six_sheet_template, MemoryTableUpdateResult, TheaterMemoryTable,
};
pub use mvu_engine::{
    compute_mvu_delta, expand_stat_data_macros, extract_and_apply_mvu_updates,
    extract_init_stat_data, extract_init_stat_data_with_macros, format_stat_data_for_prompt,
    get_stat_data_path, set_stat_data_path, strip_mvu_tags_for_display_and_history,
    MvuUpdateResult,
};
pub use output_sanitizer::{
    detect_proxy_error, sanitize_output, trim_partial_streaming_tail, ProxyErrorKind,
    SanitizeProfile, SanitizedOutput, StreamSanitizer,
};
pub use preset_importer::{
    export_preset_to_st_json, export_sillytavern_worldbook_json, import_sillytavern_preset_json,
    import_sillytavern_worldbook_json, import_worldbook_or_gvu_bundle_json,
    ImportedWorldbookBundle,
};
pub use prompt_assembler::{
    assemble_theater_prompt, assemble_theater_prompt_with_extras, combine_thinking_texts,
    estimate_prompt_tokens, extract_stream_preview_and_thinking, extract_thinking_blocks,
    parse_direct_narrative_output, recover_escaped_body_from_thinking_wrapper,
    strip_direct_narrative_tags_for_stream, strip_status_blocks_for_prompt, AssembledPrompt,
    AttributedLoreHit, HistoryTurnPair, PromptAssemblyExtras, PromptAssemblyInput,
    StreamPreviewState,
};
pub use regex_engine::{
    apply_regex_scripts, apply_regex_scripts_with_depth, RegexRunReport,
};
pub use scene_compiler::{
    clean_opening_speech_text, compile_empty_stage_backdrop_prompt, infer_weather_from_context,
    resolve_scene_transition, SceneTransitionSpec,
};
pub use scene_visual::{
    SceneGenerationParams, SceneVisualResolution, SceneVisualService, SceneVisualStatus,
};
pub use slash_engine::{
    evaluate_slash_pipeline, parse_slash_pipeline, ParsedSlashCommand, QueuedSlashSend,
    SlashCommandKind, SlashEvalOutcome, SlashExecutionHost,
};
pub use voice_prefetch::{
    AudioSurfaceLease, BeatVoicePrefetchQueue, BeatVoiceSlotState, PrefetchSpeechJob,
};
