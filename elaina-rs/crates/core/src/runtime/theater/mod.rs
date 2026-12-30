//! Surface B — Multimodal Visual Novel RP Theater runtime manager.
//!
//! Owns local card library (`Data/Theater/cards.json`), branchable RP sessions
//! (`Data/Theater/sessions.json`), SillyTavern Chara Card v2 PNG/JSON import,
//! Memory Firewall enforcement, hybrid Lorebook retrieval, unified `StageBeat`
//! turn execution, and cached scene background / Event CG generation.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use base64::Engine;
use chrono::Utc;
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::domain::stage::{
    apply_model_profile_to_preset, build_theater_turn_metrics, can_read_companion_memory,
    compute_prompt_prefix_diff, default_direct_narrative_preset, default_director_ndjson_preset,
    default_user_persona, estimate_domain_tokens, push_world_suppression_key,
    resolve_memory_write_target, sanitize_world_curated_rules, CharacterCard, CharacterVisualKind,
    LorebookBudget, LorebookEntry, LorebookHitTrace, LorebookMatchOptions, LorebookSelectiveLogic,
    LorebookTemporalState, MemoryScope, MemoryWriteTarget, OutputProtocolMode, PrefillMode,
    PresenceLevel, PromptAssemblyTrace, PromptDispatchedMeta, PromptRole,
    PromptTraceMessage, RegexScript, SceneCacheKey, SceneVisualKind, StageBeat, StageSurface,
    TheaterBudgetTier, TheaterModelProfile, TheaterPlayMode, TheaterPreset,
    TheaterRuntimeStatusSummary, TheaterTurnMetrics, UserPersona, VoiceBinding,
    WorldCuratedRule, Worldbook, BUILTIN_PRESET_DIRECT_ID, BUILTIN_PRESET_DIRECTOR_ID,
    STAGE_BEAT_SCHEMA_ID,
};
use crate::infra::database::MemoryRepo;
use crate::infra::embedding::local_e5::LocalE5Embedder;
use crate::infra::loader::config::{ProviderApiType, RuntimeConfig};
use crate::infra::providers::client_factory::build_clients;
use crate::infra::providers::comfyui_image;
use crate::infra::providers::image_generation::{
    DrawingOptions, DrawingRoute, ReferenceImageInput,
};
use crate::infra::providers::openai_compat_client::TheaterRequestExtras;
use crate::infra::providers::openai_stream::ChatStreamEvent;
use crate::interface::bus::EventBus;
use crate::interface::command::AppCommand;
use crate::interface::{new_protocol_id, EventKind, ObjectEvent, OperationStatus};
use crate::service::ndjson::complete_json_object_len;
#[cfg(test)]
use crate::service::performance::assemble_theater_prompt;
use crate::service::performance::{
    apply_memory_table_json_body,
    chatu8_preset, clean_opening_speech_text, combine_thinking_texts,
    compile_empty_stage_backdrop_prompt,
    default_theater_memory_tables, detect_proxy_error,
    expand_cbs_macros_stateful, expand_stat_data_macros, export_preset_to_st_json,
    export_sillytavern_worldbook_json, extract_and_apply_memory_table_updates,
    extract_and_apply_mvu_updates, extract_init_stat_data, extract_init_stat_data_with_macros,
    extract_thinking_blocks, import_sillytavern_preset_json,
    import_worldbook_or_gvu_bundle_json,
    infer_weather_from_context, parse_direct_narrative_output, parse_imported_card_bytes,
    resolve_scene_transition, sanitize_output,
    strip_direct_narrative_tags_for_stream, strip_memory_table_tags,
    strip_mvu_tags_for_display_and_history, strip_status_blocks_for_prompt, AttributedLoreHit,
    AudioSurfaceLease, CbsContext, CbsRuntimeState, HistoryEmbeddingCache, HistoryRagBudget,
    HistoryRagCandidate, HistoryTurnPair, HybridHistoryRetriever, HybridLorebookRetriever,
    LorebookEmbeddingCache, PromptAssemblyInput, ProxyErrorKind, SanitizeProfile,
    SceneGenerationParams, SceneVisualService, SceneVisualStatus,
    AssetKind, PresetMergePolicy, TheaterAssetSubscription,
    StageBeatStreamParser, TheaterMemoryTable, upgrade_memory_tables_to_six_sheet_template,
    build_card_copilot_messages, encode_chara_card_png, export_card_workspace_dir,
    export_chara_card_json, import_card_workspace_dir, lint_character_card,
    parse_card_copilot_reply,
};
use crate::{AppError, Result};


mod archive_io;
mod colab_comfy;
mod dispatch;
mod helpers;
mod index_store;
mod memory_ops;
mod models;
mod persona_analyzer;
mod sidecar_llm;
pub mod sync;
mod turn_engine;
mod universal_state;
mod visual_ops;
mod workshop_ops;
mod world_context;
mod world_laws_ops;
#[cfg(test)]
mod tests;

use colab_comfy::{
    ColabComfyConfig, ColabComfyManager, MANAGED_COLAB_PROVIDER_ID, MANAGED_COLAB_WORKFLOW_ID,
};
use helpers::*;
use index_store::*;
use models::*;
use persona_analyzer::*;
use universal_state::*;

pub use index_store::TheaterCacheStats;
pub use models::{
    serialize_preset_for_ipc, serialize_session_for_ipc, serialize_worldbook_for_ipc,
    TheaterCardConsciousnessPref, TheaterCardPersonaPref, TheaterChronicleEntry,
    TheaterCompactionSettings, TheaterDrawingConfig, TheaterGenerateCgOptions,
    TheaterMemoryTableUpdateMode, TheaterPreparedRequestOverride, TheaterRenderMode,
    TheaterSession, TheaterStoryNode, TheaterTurn, PERSONA_CARD_NATIVE_ID,
};
pub use sync::{
    merge_theater_session, read_stripped_avatar_png, strip_png_text_chunks,
    TheaterSyncCardSummary, TheaterSyncConfig, TheaterSyncConfigBundle, TheaterSyncConfigPatch,
    TheaterSyncManifest, TheaterSyncPresetSummary, TheaterSyncReport, TheaterSyncSessionSummary,
    TheaterSyncWorldbookSummary, DEFAULT_SYNC_LAN_PORT,
};
#[allow(unused_imports)]
pub use persona_analyzer::{
    apply_format_protection, default_universal_persona_analyzer_config,
    extract_ruby_analyzer_from_card_data, format_ontology_mind_body,
    format_ontology_mind_for_prompt, living_mind_deep_persona_analyzer_config,
    living_mind_lite_persona_analyzer_config, normalize_ontology_npc_key,
    normalize_ontology_presence, parse_ontology_npc_cards, parse_ruby_analyzer_json,
    parse_ruby_analyzer_json_str, parse_single_ontology_mind_text,
    persona_analyzer_config_by_template, resolve_effective_discipline_note,
    sanitize_persona_cliches, TheaterBranchPersonaState, TheaterOntologyMind,
    TheaterPersonaAnalyzerConfig, TheaterPersonaAnalyzerTask, TheaterPersonaDossierEntry,
    TheaterPersonaFormatProtection,
};
#[allow(unused_imports)]
pub use universal_state::{
    apply_universal_state_patch, format_universal_state_d2_projection, infer_universal_theme,
    parse_universal_state_patch, TheaterUniversalCharacterPatch, TheaterUniversalCharacterState,
    TheaterUniversalEventPatch, TheaterUniversalEventRecord, TheaterUniversalLocationNode,
    TheaterUniversalLocationPatch, TheaterUniversalRelationship, TheaterUniversalRelationshipPatch,
    TheaterUniversalScenePatch, TheaterUniversalSceneState, TheaterUniversalStatePatch,
    TheaterUniversalStatusConfig, TheaterUniversalStatusUpdateMode, TheaterUniversalTheme,
    TheaterUniversalWorldState,
};
pub(crate) use helpers::{
    collect_active_worldbooks, expand_opening_greeting_stateful, resolve_effective_persona,
    worldbook_matches_card_links,
};
pub(crate) use models::{TheaterCancelToken, TheaterCatalog, BUILTIN_ELAINA_CARD_ID};
pub(in crate::runtime) use dispatch::dispatch_theater_read_with_manager;

pub struct TheaterManager {
    pub(crate) project_root: PathBuf,
    pub(crate) theater_dir: PathBuf,
    catalog: Arc<Mutex<TheaterCatalog>>,
    catalog_loaded: Arc<AtomicBool>,
    storage_tracker: Arc<Mutex<SplitStorageTracker>>,
    dirty_entities: Arc<Mutex<DirtyCatalogSet>>,
    in_flight_dirty: Arc<Mutex<DirtyCatalogSet>>,
    preset_storage_lock: Mutex<()>,
    catalog_dirty_version: Arc<AtomicU64>,
    catalog_flushed_version: Arc<AtomicU64>,
    catalog_disk_writes: Arc<AtomicU64>,
    catalog_flush_scheduled: Arc<AtomicBool>,
    archiving_sessions: Mutex<std::collections::HashSet<String>>,
    in_flight_sessions: Mutex<std::collections::HashMap<String, TheaterCancelToken>>,
    pending_finalizations: Mutex<std::collections::HashMap<String, PendingFinalizationEntry>>,
    prepared_turns: Mutex<std::collections::HashMap<String, CachedPreparedTurn>>,
    /// Transient per-session FIFO (`<= 64`) world-inference suppression keys (never persisted).
    world_suppression_keys: Mutex<std::collections::HashMap<String, Vec<String>>>,
    /// Transient in-flight `turn_id -> dedup_key` staging map recorded ONLY after clean commit.
    pending_world_dedup_keys: Mutex<std::collections::HashMap<String, String>>,
    gallery_dir_index: std::sync::RwLock<BTreeMap<String, PathBuf>>,
    session_summary_cache: Mutex<std::collections::HashMap<String, CachedSessionSummary>>,
    lorebook_embedding_cache: LorebookEmbeddingCache,
    refreshing_memory_sessions: Mutex<std::collections::HashSet<String>>,
    pending_memory_refresh_nodes: Mutex<std::collections::HashMap<String, std::collections::VecDeque<String>>>,
    analyzing_persona_sessions:
        Mutex<std::collections::HashMap<String, (u64, tokio::sync::watch::Sender<bool>)>>,
    persona_analyzer_run_seq: AtomicU64,
    analyzing_universal_sessions: Mutex<std::collections::HashSet<String>>,
    pending_universal_refresh_nodes: Mutex<std::collections::HashMap<String, std::collections::VecDeque<String>>>,
    pub(crate) manual_memory_table_edits:
        BoundedManualEditTracker<memory_ops::ManualMemoryTableEditRecord>,
    pub(crate) manual_universal_edits:
        BoundedManualEditTracker<universal_state::ManualUniversalEditRecord>,
    generating_cg_sessions: Mutex<std::collections::HashSet<String>>,
    history_embedding_cache: HistoryEmbeddingCache,
    pub scene_visuals: Arc<SceneVisualService>,
    pub colab_comfy: Arc<ColabComfyManager>,
    pub audio_lease: AudioSurfaceLease,
}

pub(crate) struct SessionInFlightGuard {
    manager: Arc<TheaterManager>,
    session_id: String,
    cancel_token: TheaterCancelToken,
}

impl SessionInFlightGuard {
    pub(crate) fn cancel_token(&self) -> TheaterCancelToken {
        self.cancel_token.clone()
    }
}

impl Drop for SessionInFlightGuard {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.manager.in_flight_sessions.lock() {
            guard.remove(&self.session_id);
        }
    }
}

impl Drop for TheaterManager {
    fn drop(&mut self) {
        if let Err(err) = self.flush_catalog_now() {
            tracing::warn!("Theater catalog shutdown flush failed: {err}");
        }
    }
}

impl TheaterManager {
    pub fn new(project_root: &Path) -> Self {
        let theater_dir = project_root.join("Data").join("Theater");
        // Lazy catalog hydration: avoid parsing multi-MB Theater catalogs on desktop companion boot
        // when Theater is never opened. `lock_catalog()` hydrates on first access.
        Self {
            project_root: project_root.to_path_buf(),
            theater_dir,
            catalog: Arc::new(Mutex::new(TheaterCatalog::default())),
            catalog_loaded: Arc::new(AtomicBool::new(false)),
            storage_tracker: Arc::new(Mutex::new(SplitStorageTracker::default())),
            dirty_entities: Arc::new(Mutex::new(DirtyCatalogSet::default())),
            in_flight_dirty: Arc::new(Mutex::new(DirtyCatalogSet::default())),
            preset_storage_lock: Mutex::new(()),
            catalog_dirty_version: Arc::new(AtomicU64::new(0)),
            catalog_flushed_version: Arc::new(AtomicU64::new(0)),
            catalog_disk_writes: Arc::new(AtomicU64::new(0)),
            catalog_flush_scheduled: Arc::new(AtomicBool::new(false)),
            archiving_sessions: Mutex::new(std::collections::HashSet::new()),
            in_flight_sessions: Mutex::new(std::collections::HashMap::new()),
            pending_finalizations: Mutex::new(std::collections::HashMap::new()),
            prepared_turns: Mutex::new(std::collections::HashMap::new()),
            world_suppression_keys: Mutex::new(std::collections::HashMap::new()),
            pending_world_dedup_keys: Mutex::new(std::collections::HashMap::new()),
            gallery_dir_index: std::sync::RwLock::new(BTreeMap::new()),
            session_summary_cache: Mutex::new(std::collections::HashMap::new()),
            lorebook_embedding_cache: LorebookEmbeddingCache::new(),
            refreshing_memory_sessions: Mutex::new(std::collections::HashSet::new()),
            pending_memory_refresh_nodes: Mutex::new(std::collections::HashMap::new()),
            analyzing_persona_sessions: Mutex::new(std::collections::HashMap::new()),
            persona_analyzer_run_seq: AtomicU64::new(1),
            analyzing_universal_sessions: Mutex::new(std::collections::HashSet::new()),
            pending_universal_refresh_nodes: Mutex::new(std::collections::HashMap::new()),
            manual_memory_table_edits: BoundedManualEditTracker::new(
                memory_ops::MAX_MANUAL_MEMORY_TABLE_TRACKER_ENTRIES,
            ),
            manual_universal_edits: BoundedManualEditTracker::new(
                universal_state::MAX_MANUAL_UNIVERSAL_TRACKER_ENTRIES,
            ),
            generating_cg_sessions: Mutex::new(std::collections::HashSet::new()),
            history_embedding_cache: HistoryEmbeddingCache::new(),
            scene_visuals: Arc::new(SceneVisualService::new(project_root)),
            colab_comfy: Arc::new(ColabComfyManager::new(project_root)),
            audio_lease: AudioSurfaceLease::new(),
        }
    }

    pub(crate) fn current_manual_memory_table_rev(&self) -> u64 {
        self.manual_memory_table_edits.current_rev()
    }

    pub(crate) fn current_manual_universal_rev(&self) -> u64 {
        self.manual_universal_edits.current_rev()
    }

    fn load_catalog(theater_dir: &Path) -> (TheaterCatalog, SplitStorageTracker, usize, Vec<String>) {
        let meta_path = theater_dir.join(CATALOG_META_FILE);
        if meta_path.is_file() {
            if let Ok(raw_meta) = std::fs::read(&meta_path) {
                if let Ok(meta) = serde_json::from_slice::<TheaterCatalogMetaOwned>(&raw_meta) {
                    let reconciled = reconcile_split_stores(
                        theater_dir,
                        &meta.card_order,
                        &meta.session_order,
                    );
                    let mut tracker = SplitStorageTracker {
                        migrated: true,
                        meta_hash: None,
                        card_files: reconciled.card_files,
                        session_files: reconciled.session_files,
                        preset_files: std::collections::HashMap::new(),
                    };

                    let mut presets_by_id: std::collections::HashMap<String, TheaterPreset> =
                        std::collections::HashMap::new();
                    let presets_dir = theater_dir.join(CATALOG_PRESETS_DIR);
                    if let Ok(entries) = std::fs::read_dir(&presets_dir) {
                        for entry in entries.flatten() {
                            let path = entry.path();
                            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                                continue;
                            }
                            if let Ok(bytes) = std::fs::read(&path) {
                                if let Ok(preset) = serde_json::from_slice::<TheaterPreset>(&bytes)
                                {
                                    let file_name = path
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .map(ToOwned::to_owned)
                                        .unwrap_or_else(|| safe_entity_filename(&preset.id));
                                    let h = fnv1a_bytes(&bytes);
                                    tracker
                                        .preset_files
                                        .insert(preset.id.clone(), (file_name, h));
                                    presets_by_id.insert(preset.id.clone(), preset);
                                }
                            }
                        }
                    }
                    // Backward-compatible migration: pull any legacy inline presets from catalog_meta.json.
                    let had_inline_presets = !meta.presets.is_empty();
                    for legacy_preset in meta.presets {
                        presets_by_id
                            .entry(legacy_preset.id.clone())
                            .or_insert(legacy_preset);
                    }
                    let mut presets = Vec::with_capacity(presets_by_id.len());
                    for id in &meta.preset_order {
                        if let Some(preset) = presets_by_id.remove(id) {
                            presets.push(preset);
                        }
                    }
                    let mut extra_presets: Vec<TheaterPreset> =
                        presets_by_id.into_values().collect();
                    extra_presets.sort_by(|a, b| a.id.cmp(&b.id));
                    presets.extend(extra_presets);
                    if had_inline_presets {
                        // Force meta rewrite on next save so inline presets drop out of catalog_meta.json.
                        tracker.migrated = false;
                    }

                    let catalog = TheaterCatalog {
                        version: meta.version.max(2),
                        cards: reconciled.cards,
                        sessions: reconciled.sessions,
                        presets,
                        active_preset_id: meta.active_preset_id,
                        worldbooks: meta.worldbooks,
                        regex_scripts: meta.regex_scripts,
                        model_profiles: meta.model_profiles,
                        personas: meta.personas,
                        default_persona_id: meta.default_persona_id,
                        card_persona_prefs: meta.card_persona_prefs,
                        card_worldbook_prefs: meta.card_worldbook_prefs,
                        card_preset_prefs: meta.card_preset_prefs,
                        card_render_mode_prefs: meta.card_render_mode_prefs,
                        card_consciousness_prefs: meta.card_consciousness_prefs,
                        card_universal_status_prefs: meta.card_universal_status_prefs,
                        card_world_inference_rules: meta.card_world_inference_rules,
                        card_world_laws: meta.card_world_laws,
                        card_play_mode_prefs: meta.card_play_mode_prefs,
                        card_budget_tier_prefs: meta.card_budget_tier_prefs,
                        card_gallery_dirs: meta.card_gallery_dirs,
                        inject_typography_guide: meta.inject_typography_guide,
                        card_vars: meta.card_vars,
                        global_vars: meta.global_vars,
                        subscriptions: meta.subscriptions,
                    };
                    tracker.meta_hash = if had_inline_presets {
                        None
                    } else {
                        Some(fnv1a_bytes(&raw_meta))
                    };
                    return (
                        catalog,
                        tracker,
                        reconciled.healed_lore_entries,
                        reconciled.healed_card_ids,
                    );
                }
            }
        }

        let path = theater_dir.join("catalog.json");
        let legacy = std::fs::read(&path)
            .ok()
            .and_then(|raw| serde_json::from_slice::<LegacyTheaterCatalog>(&raw).ok())
            .unwrap_or_else(|| LegacyTheaterCatalog {
                version: 2,
                ..Default::default()
            });
        let mut cards = CardStore::new(theater_dir.join(CATALOG_CARDS_DIR), MAX_HOT_CARDS);
        for card in legacy.cards {
            cards.push(card);
        }
        let mut sessions =
            SessionStore::new(theater_dir.join(CATALOG_SESSIONS_DIR), MAX_HOT_SESSIONS);
        for mut session in legacy.sessions {
            session.ensure_story_tree();
            let card_hint = cards.get_hot(&session.card_id).cloned();
            sessions.push(session, card_hint.as_ref());
        }
        let catalog = TheaterCatalog {
            version: legacy.version.max(2),
            cards,
            sessions,
            presets: legacy.presets,
            active_preset_id: legacy.active_preset_id,
            worldbooks: legacy.worldbooks,
            regex_scripts: legacy.regex_scripts,
            model_profiles: legacy.model_profiles,
            personas: legacy.personas,
            default_persona_id: legacy.default_persona_id,
            card_persona_prefs: legacy.card_persona_prefs,
            card_worldbook_prefs: legacy.card_worldbook_prefs,
            card_preset_prefs: legacy.card_preset_prefs,
            card_render_mode_prefs: legacy.card_render_mode_prefs,
            card_consciousness_prefs: legacy.card_consciousness_prefs,
            card_universal_status_prefs: legacy.card_universal_status_prefs,
            card_world_inference_rules: legacy.card_world_inference_rules,
            card_world_laws: legacy.card_world_laws,
            card_play_mode_prefs: legacy.card_play_mode_prefs,
            card_budget_tier_prefs: legacy.card_budget_tier_prefs,
            card_gallery_dirs: legacy.card_gallery_dirs,
            inject_typography_guide: legacy.inject_typography_guide,
            card_vars: legacy.card_vars,
            global_vars: legacy.global_vars,
            subscriptions: legacy.subscriptions,
        };
        (catalog, SplitStorageTracker::default(), 0, Vec::new())
    }

    pub(super) fn ensure_builtin_personas(catalog: &mut TheaterCatalog) {
        if catalog.personas.is_empty() {
            catalog.personas.push(default_user_persona());
        }
        if catalog
            .default_persona_id
            .as_deref()
            .map(|id| !catalog.personas.iter().any(|p| p.id == id))
            .unwrap_or(true)
        {
            catalog.default_persona_id = catalog.personas.first().map(|p| p.id.clone());
        }
    }

    /// Auto-heal already-imported worldbooks and any hot (e.g. legacy-migrated) cards whose
    /// lorebook entries were previously misclassified as `after_char`/`before_char` because
    /// top-level CCv2 `position` shadowed `extensions.position: 4` (`AtDepth`).
    /// Cold indexed cards are healed automatically when parsed during index reconciliation or load.
    pub(super) fn heal_legacy_at_depth_lorebook_entries(catalog: &mut TheaterCatalog) -> usize {
        let mut total = 0usize;
        let mut healed_card_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut healed_wb_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
        let hot_card_ids = catalog.cards.hot_ids();
        for cid in hot_card_ids {
            if let Some((true, n)) = catalog.cards.mutate_if_changed(&cid, |card| {
                let n = heal_lorebook_entries_at_depth(&mut card.lorebook);
                (n > 0, n)
            }) {
                total += n;
                healed_card_ids.insert(cid);
            }
        }
        for wb in &mut catalog.worldbooks {
            let n = heal_lorebook_entries_at_depth(&mut wb.entries);
            if n > 0 {
                total += n;
                healed_wb_ids.insert(wb.id.clone());
            }
        }
        for cid in &healed_card_ids {
            let _ = Self::invalidate_catgod_ledger_for_card_in_catalog(catalog, cid);
        }
        for wid in &healed_wb_ids {
            if let Some(wb) = catalog.worldbooks.iter().find(|w| &w.id == wid).cloned() {
                let _ = Self::invalidate_catgod_ledger_for_worldbook_in_catalog(
                    catalog,
                    &wb,
                    wb.enabled_globally,
                );
            }
        }
        total
    }

    fn invalidate_catgod_ledger_for_sids_in_catalog(
        catalog: &mut TheaterCatalog,
        matching_sids: Vec<String>,
    ) -> Vec<String> {
        let mut invalidated_hot_sids: Vec<String> = Vec::new();
        let mut cold_sids: Vec<String> = Vec::new();
        for sid in matching_sids {
            if let Some((changed, ())) = catalog
                .sessions
                .mutate_hot_if_changed(&sid, |session| {
                    let changed = invalidate_session_catgod_oracle_ledger(session);
                    (changed, ())
                })
            {
                if changed {
                    invalidated_hot_sids.push(sid);
                } else {
                    catalog.sessions.clear_pending_catgod_invalidation(&sid);
                }
            } else {
                cold_sids.push(sid);
            }
        }
        if !cold_sids.is_empty() {
            catalog
                .sessions
                .record_pending_catgod_invalidations(&cold_sids);
        }
        invalidated_hot_sids
    }

    pub(super) fn invalidate_catgod_ledger_for_card_in_catalog(
        catalog: &mut TheaterCatalog,
        card_id: &str,
    ) -> Vec<String> {
        let matching_sids: Vec<String> = catalog
            .sessions
            .summaries_in_order()
            .filter(|s| s.card_id == card_id)
            .map(|s| s.id.clone())
            .collect();
        Self::invalidate_catgod_ledger_for_sids_in_catalog(catalog, matching_sids)
    }

    pub(super) fn invalidate_catgod_ledger_for_worldbook_in_catalog(
        catalog: &mut TheaterCatalog,
        wb: &Worldbook,
        was_enabled_globally: bool,
    ) -> Vec<String> {
        let linked_card_ids: std::collections::HashSet<String> = catalog
            .cards
            .summaries_in_order()
            .filter(|c| worldbook_matches_links(wb, &c.linked_worldbooks))
            .map(|c| c.id.clone())
            .collect();
        let matching_sids: Vec<String> = catalog
            .sessions
            .summaries_in_order()
            .filter(|s| {
                wb.enabled_globally
                    || was_enabled_globally
                    || s.worldbook_ids.iter().any(|id| id == &wb.id)
                    || linked_card_ids.contains(&s.card_id)
            })
            .map(|s| s.id.clone())
            .collect();
        Self::invalidate_catgod_ledger_for_sids_in_catalog(catalog, matching_sids)
    }

    /// Durably invalidates `catgod_oracle.ledger` for all sessions referencing `card_id`:
    /// - Hot sessions are stripped and immediately persisted to disk (and cleared from SQLite pending table).
    /// - Cold sessions are durably recorded in SQLite `pending_catgod_invalidations` and stripped+persisted on first load.
    pub(super) fn invalidate_catgod_ledger_for_card(
        &self,
        catalog: &mut TheaterCatalog,
        card_id: &str,
    ) -> Result<()> {
        let hot_sids = Self::invalidate_catgod_ledger_for_card_in_catalog(catalog, card_id);
        for sid in hot_sids {
            self.save_single_session(catalog, &sid)?;
        }
        Ok(())
    }

    /// Durably invalidates `catgod_oracle.ledger` for all sessions referencing `wb`:
    /// - Hot sessions are stripped and immediately persisted to disk (and cleared from SQLite pending table).
    /// - Cold sessions are durably recorded in SQLite `pending_catgod_invalidations` and stripped+persisted on first load.
    pub(super) fn invalidate_catgod_ledger_for_worldbook(
        &self,
        catalog: &mut TheaterCatalog,
        wb: &Worldbook,
        was_enabled_globally: bool,
    ) -> Result<()> {
        let hot_sids =
            Self::invalidate_catgod_ledger_for_worldbook_in_catalog(catalog, wb, was_enabled_globally);
        for sid in hot_sids {
            self.save_single_session(catalog, &sid)?;
        }
        Ok(())
    }

    pub(super) fn migrate_legacy_builtin_presets(presets: &mut [TheaterPreset]) -> usize {
        use crate::domain::stage::{InjectionPosition, PromptBlock};

        let mut migrated = 0usize;
        for preset in presets.iter_mut() {
            let is_builtin_target = preset.builtin
                || preset.id == BUILTIN_PRESET_DIRECT_ID
                || preset.id == BUILTIN_PRESET_DIRECTOR_ID;
            if !is_builtin_target {
                continue;
            }
            let mut changed = false;
            if preset.lorebook_max_entries <= 12 {
                preset.lorebook_max_entries = 32;
                changed = true;
            }
            if preset.lorebook_max_chars <= 4_800 {
                preset.lorebook_max_chars = 24_000;
                changed = true;
            }
            if preset.sampling.context_budget_chars <= 24_000 {
                preset.sampling.context_budget_chars = 192_000;
                if preset.sampling.context_budget_tokens.is_none() {
                    preset.sampling.context_budget_tokens = Some(64_000);
                }
                changed = true;
            }
            let has_persona_block = preset.prompts.iter().any(|p| {
                matches!(
                    p.identifier.as_str(),
                    "personaDescription" | "persona_description" | "userPersona"
                )
            });
            if !has_persona_block {
                let persona_block = PromptBlock {
                    id: "blk_persona_desc".into(),
                    name: "玩家人设档案 (Persona)".into(),
                    identifier: "personaDescription".into(),
                    role: PromptRole::System,
                    content: String::new(),
                    enabled: true,
                    marker: true,
                    injection_position: InjectionPosition::Relative,
                    injection_depth: 0,
                    injection_order: 25,
                    forbid_overrides: false,
                };
                if let Some(char_idx) = preset
                    .prompts
                    .iter()
                    .position(|p| p.identifier == "charDescription")
                {
                    preset.prompts.insert(char_idx, persona_block);
                } else if let Some(wi_idx) = preset
                    .prompts
                    .iter()
                    .position(|p| p.identifier == "worldInfoBefore")
                {
                    preset.prompts.insert(wi_idx + 1, persona_block);
                } else {
                    preset.prompts.push(persona_block);
                }
                changed = true;
            }
            if preset.id == BUILTIN_PRESET_DIRECTOR_ID
                || preset.output_mode == OutputProtocolMode::DirectorNdjson
            {
                if let Some(typo) = preset.prompts.iter_mut().find(|p| {
                    p.id == "blk_typography_guide" || p.identifier == "typography_guide"
                }) {
                    if typo.enabled {
                        typo.enabled = false;
                        changed = true;
                    }
                }
            }
            if changed {
                migrated += 1;
            }
        }
        migrated
    }

    /// Restore external presets imported before `jailbreak` and `postHistory` were separated:
    /// non-marker `postHistory` blocks carrying preset content or placed before `chatHistory`
    /// hijack card `post_history_instructions` (UPHI). Restores their identifier to `"jailbreak"`.
    pub(super) fn migrate_stale_post_history_blocks(presets: &mut [TheaterPreset]) -> usize {
        let mut migrated = 0usize;
        for preset in presets.iter_mut() {
            if preset.builtin {
                continue;
            }
            let chat_history_idx = preset
                .prompts
                .iter()
                .position(|b| b.identifier == "chatHistory");
            let mut changed = false;
            for (idx, block) in preset.prompts.iter_mut().enumerate() {
                if block.identifier == "postHistory"
                    && !block.marker
                    && (!block.content.trim().is_empty()
                        || chat_history_idx.is_some_and(|ch_idx| idx < ch_idx))
                {
                    block.identifier = "jailbreak".into();
                    changed = true;
                }
            }
            if changed {
                migrated += 1;
            }
        }
        migrated
    }

    pub(super) fn migrate_legacy_external_preset_caps(catalog: &mut TheaterCatalog) -> usize {
        let mut migrated = 0usize;
        for preset in &mut catalog.presets {
            if preset.builtin {
                continue;
            }
            let mut changed = false;
            if preset.lorebook_max_chars <= 4_800 {
                preset.lorebook_max_chars = 24_000;
                changed = true;
            }
            if preset.lorebook_max_entries <= 12 {
                preset.lorebook_max_entries = 32;
                changed = true;
            }
            if changed {
                migrated += 1;
            }
        }
        migrated
    }

    pub(super) fn ensure_builtin_presets(catalog: &mut TheaterCatalog) {
        if !catalog
            .presets
            .iter()
            .any(|p| p.id == BUILTIN_PRESET_DIRECT_ID)
        {
            catalog.presets.insert(0, default_direct_narrative_preset());
        }
        if !catalog
            .presets
            .iter()
            .any(|p| p.id == BUILTIN_PRESET_DIRECTOR_ID)
        {
            catalog.presets.push(default_director_ndjson_preset());
        }
        if catalog
            .active_preset_id
            .as_deref()
            .map(|id| !catalog.presets.iter().any(|p| p.id == id))
            .unwrap_or(true)
        {
            catalog.active_preset_id = Some(BUILTIN_PRESET_DIRECT_ID.to_string());
        }
    }

    fn write_catalog_split_full(
        theater_dir: &Path,
        catalog: &mut TheaterCatalog,
        tracker: &mut SplitStorageTracker,
    ) -> Result<()> {
        let cards_dir = theater_dir.join(CATALOG_CARDS_DIR);
        let sessions_dir = theater_dir.join(CATALOG_SESSIONS_DIR);
        let presets_dir = theater_dir.join(CATALOG_PRESETS_DIR);
        std::fs::create_dir_all(&cards_dir)?;
        std::fs::create_dir_all(&sessions_dir)?;
        std::fs::create_dir_all(&presets_dir)?;

        let mut index_batch = IndexBatchUpdate::new();

        let removed_cards: Vec<(String, String)> = tracker
            .card_files
            .iter()
            .filter(|(id, _)| !catalog.cards.contains_id(id.as_str()))
            .map(|(id, (file, _))| (id.clone(), file.clone()))
            .collect();
        for (id, file) in removed_cards {
            let _ = std::fs::remove_file(cards_dir.join(file));
            tracker.card_files.remove(&id);
            index_batch.card_deletes.push(id);
        }

        let cards_to_write = if tracker.migrated {
            catalog.cards.dirty_or_unbacked_hot_ids()
        } else {
            catalog.cards.hot_ids()
        };
        for card_id in cards_to_write {
            let Some(card) = catalog.cards.get_hot(&card_id) else {
                continue;
            };
            let h = hash_json_streaming(card);
            let unchanged = tracker
                .card_files
                .get(&card_id)
                .is_some_and(|(_, prev)| *prev != 0 && *prev == h);
            if !unchanged || !tracker.migrated {
                let file_name = tracker
                    .card_files
                    .get(&card_id)
                    .map(|(f, _)| f.clone())
                    .unwrap_or_else(|| safe_entity_filename(&card_id));
                write_atomic_compact_json(&cards_dir.join(&file_name), card)?;
                tracker
                    .card_files
                    .insert(card_id.clone(), (file_name.clone(), h));
                let summary = CardSummary::from_card(card);
                index_batch
                    .card_upserts
                    .push((card_id.clone(), file_name.clone(), summary));
                catalog.cards.mark_persisted(&card_id, file_name, None);
            } else if let Some((file_name, _)) = tracker.card_files.get(&card_id).cloned() {
                catalog.cards.mark_persisted(&card_id, file_name, None);
            }
        }

        let removed_sessions: Vec<(String, String)> = tracker
            .session_files
            .iter()
            .filter(|(id, _)| !catalog.sessions.contains_id(id.as_str()))
            .map(|(id, (file, _))| (id.clone(), file.clone()))
            .collect();
        for (id, file) in removed_sessions {
            let _ = std::fs::remove_file(sessions_dir.join(file));
            tracker.session_files.remove(&id);
            index_batch.session_deletes.push(id);
        }

        let sessions_to_write = catalog.sessions.dirty_or_unbacked_hot_ids();
        for session_id in sessions_to_write {
            let Some(session) = catalog.sessions.get_hot(&session_id) else {
                continue;
            };
            let disk_view = TheaterSessionDiskRef::from_session(session);
            let h = hash_json_streaming(&disk_view);
            let unchanged = tracker
                .session_files
                .get(&session_id)
                .is_some_and(|(_, prev)| *prev != 0 && *prev == h);
            let card_id = session.card_id.clone();
            if !unchanged || !tracker.migrated {
                let file_name = tracker
                    .session_files
                    .get(&session_id)
                    .map(|(f, _)| f.clone())
                    .unwrap_or_else(|| safe_entity_filename(&session_id));
                let (written_h, disk_sha256) = Self::write_atomic_compact_json_with_hashes(
                    &sessions_dir.join(&file_name),
                    &disk_view,
                )?;
                tracker
                    .session_files
                    .insert(session_id.clone(), (file_name.clone(), written_h));
                let card_hint = catalog.cards.get_hot(&card_id).cloned();
                catalog.sessions.mark_persisted(
                    &session_id,
                    file_name.clone(),
                    card_hint.as_ref(),
                    None,
                    Some(disk_sha256),
                );
                if let Some(summary) = catalog.sessions.summary(&session_id).cloned() {
                    index_batch
                        .session_upserts
                        .push((session_id, file_name, summary));
                }
            } else if let Some((file_name, _)) = tracker.session_files.get(&session_id).cloned() {
                let card_hint = catalog.cards.get_hot(&card_id).cloned();
                let existing_sha = catalog
                    .sessions
                    .summary(&session_id)
                    .map(|s| s.disk_sha256.clone())
                    .filter(|s| !s.is_empty());
                catalog.sessions.mark_persisted(
                    &session_id,
                    file_name,
                    card_hint.as_ref(),
                    None,
                    existing_sha,
                );
            }
        }

        let live_preset_ids: std::collections::HashSet<&str> =
            catalog.presets.iter().map(|p| p.id.as_str()).collect();
        let removed_presets: Vec<(String, String)> = tracker
            .preset_files
            .iter()
            .filter(|(id, _)| !live_preset_ids.contains(id.as_str()))
            .map(|(id, (file, _))| (id.clone(), file.clone()))
            .collect();
        for (id, file) in removed_presets {
            let _ = std::fs::remove_file(presets_dir.join(file));
            tracker.preset_files.remove(&id);
        }
        for preset in &catalog.presets {
            let h = hash_json_streaming(preset);
            let unchanged = tracker
                .preset_files
                .get(&preset.id)
                .is_some_and(|(_, prev)| *prev == h);
            if !unchanged || !tracker.migrated {
                let file_name = tracker
                    .preset_files
                    .get(&preset.id)
                    .map(|(f, _)| f.clone())
                    .unwrap_or_else(|| safe_entity_filename(&preset.id));
                write_atomic_compact_json(&presets_dir.join(&file_name), preset)?;
                tracker
                    .preset_files
                    .insert(preset.id.clone(), (file_name, h));
            }
        }

        let meta_ref = TheaterCatalogMetaRef::from_catalog(catalog);
        let meta_hash = hash_json_streaming(&meta_ref);
        if tracker.meta_hash != Some(meta_hash) || !tracker.migrated {
            write_atomic_compact_json(&theater_dir.join(CATALOG_META_FILE), &meta_ref)?;
            tracker.meta_hash = Some(meta_hash);
        }

        apply_index_batch(theater_dir, &index_batch);

        if !tracker.migrated {
            tracker.migrated = true;
            let legacy_path = theater_dir.join("catalog.json");
            if legacy_path.is_file() {
                let backup_path = theater_dir.join("catalog.json.legacy.bak");
                if !backup_path.exists() {
                    let _ = std::fs::rename(&legacy_path, &backup_path);
                } else {
                    let _ = std::fs::remove_file(&legacy_path);
                }
            }
        }
        Ok(())
    }

    fn write_catalog_split_dirty(
        theater_dir: &Path,
        catalog: &mut TheaterCatalog,
        dirty: &DirtyCatalogSet,
        tracker: &mut SplitStorageTracker,
    ) -> Result<()> {
        if !tracker.migrated || dirty.full_rescan {
            return Self::write_catalog_split_full(theater_dir, catalog, tracker);
        }

        let mut need_meta = dirty.meta_dirty;
        let mut index_batch = IndexBatchUpdate::new();

        if !dirty.dirty_card_ids.is_empty() {
            let cards_dir = theater_dir.join(CATALOG_CARDS_DIR);
            std::fs::create_dir_all(&cards_dir)?;
            for card_id in &dirty.dirty_card_ids {
                if let Some(card) = catalog.cards.get_hot(card_id) {
                    let is_new = !tracker.card_files.contains_key(card_id);
                    let file_name = tracker
                        .card_files
                        .get(card_id)
                        .map(|(f, _)| f.clone())
                        .unwrap_or_else(|| safe_entity_filename(card_id));
                    let h = write_atomic_compact_json_hashed(&cards_dir.join(&file_name), card)?;
                    tracker
                        .card_files
                        .insert(card_id.clone(), (file_name.clone(), h));
                    let summary = CardSummary::from_card(card);
                    index_batch
                        .card_upserts
                        .push((card_id.clone(), file_name.clone(), summary));
                    catalog.cards.mark_persisted(card_id, file_name, None);
                    if is_new {
                        need_meta = true;
                    }
                } else if !catalog.cards.contains_id(card_id) {
                    if let Some((file_name, _)) = tracker.card_files.remove(card_id) {
                        let _ = std::fs::remove_file(cards_dir.join(file_name));
                        need_meta = true;
                    }
                    index_batch.card_deletes.push(card_id.clone());
                }
            }
        }

        if !dirty.dirty_session_ids.is_empty() {
            let sessions_dir = theater_dir.join(CATALOG_SESSIONS_DIR);
            std::fs::create_dir_all(&sessions_dir)?;
            for session_id in &dirty.dirty_session_ids {
                if let Some(session) = catalog.sessions.get_hot(session_id) {
                    let is_new = !tracker.session_files.contains_key(session_id);
                    let file_name = tracker
                        .session_files
                        .get(session_id)
                        .map(|(f, _)| f.clone())
                        .unwrap_or_else(|| safe_entity_filename(session_id));
                    let disk_view = TheaterSessionDiskRef::from_session(session);
                    let card_id = session.card_id.clone();
                    let (h, disk_sha256) = Self::write_atomic_compact_json_with_hashes(
                        &sessions_dir.join(&file_name),
                        &disk_view,
                    )?;
                    tracker
                        .session_files
                        .insert(session_id.clone(), (file_name.clone(), h));
                    let card_hint = catalog.cards.get_hot(&card_id).cloned();
                    catalog.sessions.mark_persisted(
                        session_id,
                        file_name.clone(),
                        card_hint.as_ref(),
                        None,
                        Some(disk_sha256),
                    );
                    if let Some(summary) = catalog.sessions.summary(session_id).cloned() {
                        index_batch
                            .session_upserts
                            .push((session_id.clone(), file_name, summary));
                    }
                    if is_new {
                        need_meta = true;
                    }
                } else if !catalog.sessions.contains_id(session_id) {
                    if let Some((file_name, _)) = tracker.session_files.remove(session_id) {
                        let _ = std::fs::remove_file(sessions_dir.join(file_name));
                        need_meta = true;
                    }
                    index_batch.session_deletes.push(session_id.clone());
                }
            }
        }

        if !dirty.dirty_preset_ids.is_empty() {
            let presets_dir = theater_dir.join(CATALOG_PRESETS_DIR);
            std::fs::create_dir_all(&presets_dir)?;
            for preset_id in &dirty.dirty_preset_ids {
                if let Some(preset) = catalog.presets.iter().find(|p| &p.id == preset_id) {
                    let is_new = !tracker.preset_files.contains_key(preset_id);
                    let file_name = tracker
                        .preset_files
                        .get(preset_id)
                        .map(|(f, _)| f.clone())
                        .unwrap_or_else(|| safe_entity_filename(preset_id));
                    let h =
                        write_atomic_compact_json_hashed(&presets_dir.join(&file_name), preset)?;
                    tracker
                        .preset_files
                        .insert(preset_id.clone(), (file_name, h));
                    if is_new {
                        need_meta = true;
                    }
                } else if let Some((file_name, _)) = tracker.preset_files.remove(preset_id) {
                    let _ = std::fs::remove_file(presets_dir.join(file_name));
                    need_meta = true;
                }
            }
        }

        if need_meta {
            let meta_ref = TheaterCatalogMetaRef::from_catalog(catalog);
            let meta_h =
                write_atomic_compact_json_hashed(&theater_dir.join(CATALOG_META_FILE), &meta_ref)?;
            tracker.meta_hash = Some(meta_h);
        }

        apply_index_batch(theater_dir, &index_batch);
        Ok(())
    }

    /// Serialize `value` to compact JSON bytes once, compute both FNV-1a (`u64`) and
    /// SHA-256 hex digests in a single pass over those bytes, and persist atomically.
    fn write_atomic_compact_json_with_hashes<T: Serialize>(
        path: &Path,
        value: &T,
    ) -> Result<(u64, String)> {
        use sha2::{Digest, Sha256};
        use std::sync::atomic::AtomicU64;

        static HASHED_ATOMIC_NONCE: AtomicU64 = AtomicU64::new(1);

        let bytes = serde_json::to_vec(value)?;
        let fnv = fnv1a_bytes(&bytes);
        let sha_hex = {
            let digest = Sha256::digest(&bytes);
            let mut out = String::with_capacity(64);
            for b in digest {
                use std::fmt::Write as _;
                let _ = write!(&mut out, "{b:02x}");
            }
            out
        };

        let pid = std::process::id();
        let nonce = HASHED_ATOMIC_NONCE.fetch_add(1, Ordering::Relaxed);
        let mut tmp_name = path
            .file_name()
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| std::ffi::OsString::from("data.json"));
        tmp_name.push(format!(".{pid}.h{nonce}.tmp"));
        let tmp = path.with_file_name(tmp_name);

        let write_res: std::io::Result<()> = (|| {
            let mut file = std::fs::File::create(&tmp)?;
            std::io::Write::write_all(&mut file, &bytes)?;
            file.sync_all()?;
            Ok(())
        })();
        if let Err(err) = write_res {
            let _ = std::fs::remove_file(&tmp);
            return Err(err.into());
        }

        const RENAME_BACKOFF_MS: [u64; 5] = [15, 20, 30, 40, 50];
        let mut last_err = None;
        for (attempt, delay_ms) in std::iter::once(0u64)
            .chain(RENAME_BACKOFF_MS.iter().copied())
            .enumerate()
        {
            if attempt > 0 {
                std::thread::sleep(std::time::Duration::from_millis(delay_ms));
            }
            match std::fs::rename(&tmp, path) {
                Ok(()) => return Ok((fnv, sha_hex)),
                Err(err) => {
                    #[cfg(windows)]
                    let retryable = matches!(err.raw_os_error(), Some(5 | 32));
                    #[cfg(not(windows))]
                    let retryable = false;
                    if attempt < RENAME_BACKOFF_MS.len() && retryable {
                        last_err = Some(err);
                    } else {
                        let _ = std::fs::remove_file(&tmp);
                        return Err(err.into());
                    }
                }
            }
        }
        let _ = std::fs::remove_file(&tmp);
        Err(last_err
            .unwrap_or_else(|| {
                std::io::Error::new(std::io::ErrorKind::Other, "atomic rename failed")
            })
            .into())
    }

    fn write_dirty_snapshot(
        theater_dir: &Path,
        mut snapshot: DirtyCatalogSnapshot,
        tracker: &mut SplitStorageTracker,
    ) -> Result<(FlushedEntityVersions, std::collections::HashMap<String, String>)> {
        let mut flushed = FlushedEntityVersions {
            cards: Vec::new(),
            sessions: Vec::new(),
        };
        let mut session_shas: std::collections::HashMap<String, String> =
            std::collections::HashMap::new();
        if let Some(ref mut full_catalog) = snapshot.full_catalog {
            Self::write_catalog_split_full(theater_dir, full_catalog, tracker)?;
            return Ok((flushed, session_shas));
        }

        let mut index_batch = IndexBatchUpdate::new();

        if !snapshot.cards.is_empty() {
            let cards_dir = theater_dir.join(CATALOG_CARDS_DIR);
            std::fs::create_dir_all(&cards_dir)?;
            for (card_id, card_opt) in snapshot.cards {
                if let Some((card, dirty_gen, summary)) = card_opt {
                    let file_name = tracker
                        .card_files
                        .get(&card_id)
                        .map(|(f, _)| f.clone())
                        .unwrap_or_else(|| safe_entity_filename(&card_id));
                    let h = write_atomic_compact_json_hashed(&cards_dir.join(&file_name), &card)?;
                    tracker
                        .card_files
                        .insert(card_id.clone(), (file_name.clone(), h));
                    index_batch
                        .card_upserts
                        .push((card_id.clone(), file_name.clone(), summary));
                    flushed.cards.push((card_id, file_name, dirty_gen));
                } else if let Some((file_name, _)) = tracker.card_files.remove(&card_id) {
                    let _ = std::fs::remove_file(cards_dir.join(file_name));
                    index_batch.card_deletes.push(card_id);
                }
            }
        }

        if !snapshot.sessions.is_empty() {
            let sessions_dir = theater_dir.join(CATALOG_SESSIONS_DIR);
            std::fs::create_dir_all(&sessions_dir)?;
            for (session_id, session_opt) in snapshot.sessions {
                if let Some((session, dirty_gen, mut summary)) = session_opt {
                    let file_name = tracker
                        .session_files
                        .get(&session_id)
                        .map(|(f, _)| f.clone())
                        .unwrap_or_else(|| safe_entity_filename(&session_id));
                    let disk_view = TheaterSessionDiskRef::from_session(&session);
                    let (h, disk_sha256) = Self::write_atomic_compact_json_with_hashes(
                        &sessions_dir.join(&file_name),
                        &disk_view,
                    )?;
                    summary.disk_sha256 = disk_sha256.clone();
                    tracker
                        .session_files
                        .insert(session_id.clone(), (file_name.clone(), h));
                    index_batch
                        .session_upserts
                        .push((session_id.clone(), file_name.clone(), summary));
                    session_shas.insert(session_id.clone(), disk_sha256);
                    flushed.sessions.push((session_id, file_name, dirty_gen));
                } else if let Some((file_name, _)) = tracker.session_files.remove(&session_id) {
                    let _ = std::fs::remove_file(sessions_dir.join(file_name));
                    index_batch.session_deletes.push(session_id);
                }
            }
        }

        if !snapshot.presets.is_empty() {
            let presets_dir = theater_dir.join(CATALOG_PRESETS_DIR);
            std::fs::create_dir_all(&presets_dir)?;
            for (preset_id, preset_opt) in snapshot.presets {
                if let Some(preset) = preset_opt {
                    let file_name = tracker
                        .preset_files
                        .get(&preset_id)
                        .map(|(f, _)| f.clone())
                        .unwrap_or_else(|| safe_entity_filename(&preset_id));
                    let h =
                        write_atomic_compact_json_hashed(&presets_dir.join(&file_name), &preset)?;
                    tracker
                        .preset_files
                        .insert(preset_id, (file_name, h));
                } else if let Some((file_name, _)) = tracker.preset_files.remove(&preset_id) {
                    let _ = std::fs::remove_file(presets_dir.join(file_name));
                }
            }
        }

        if let Some(meta) = snapshot.meta {
            let meta_h =
                write_atomic_compact_json_hashed(&theater_dir.join(CATALOG_META_FILE), &meta)?;
            tracker.meta_hash = Some(meta_h);
        }

        apply_index_batch(theater_dir, &index_batch);
        Ok((flushed, session_shas))
    }

    fn get_preset_storage_unlocked(&self, preset_id: &str) -> Result<BTreeMap<String, String>> {
        let trimmed = preset_id.trim();
        if trimmed.is_empty() {
            return Ok(BTreeMap::new());
        }
        let path = self
            .theater_dir
            .join(CATALOG_PRESET_STORAGE_DIR)
            .join(safe_entity_filename(trimmed));
        if !path.is_file() {
            return Ok(BTreeMap::new());
        }
        let bytes = std::fs::read(&path)?;
        Ok(serde_json::from_slice(&bytes).unwrap_or_default())
    }

    fn set_preset_storage_unlocked(
        &self,
        preset_id: &str,
        entries: BTreeMap<String, String>,
    ) -> Result<BTreeMap<String, String>> {
        let trimmed = preset_id.trim();
        if trimmed.is_empty() {
            return Err(AppError::Parse("preset_id cannot be empty".into()));
        }
        let dir = self.theater_dir.join(CATALOG_PRESET_STORAGE_DIR);
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(safe_entity_filename(trimmed));
        write_atomic_compact_json(&path, &entries)?;
        Ok(entries)
    }

    pub fn get_preset_storage(&self, preset_id: &str) -> Result<BTreeMap<String, String>> {
        let _guard = self
            .preset_storage_lock
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        self.get_preset_storage_unlocked(preset_id)
    }

    pub fn set_preset_storage(
        &self,
        preset_id: &str,
        entries: BTreeMap<String, String>,
    ) -> Result<BTreeMap<String, String>> {
        let _guard = self
            .preset_storage_lock
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        self.set_preset_storage_unlocked(preset_id, entries)
    }

    pub fn apply_preset_storage_mutations(
        &self,
        preset_id: &str,
        mutations: &BTreeMap<String, Option<String>>,
    ) -> Result<BTreeMap<String, String>> {
        let _guard = self
            .preset_storage_lock
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if mutations.is_empty() || preset_id.trim().is_empty() {
            return self.get_preset_storage_unlocked(preset_id);
        }
        let mut current = self.get_preset_storage_unlocked(preset_id)?;
        for (k, v) in mutations {
            match v {
                Some(val) => {
                    current.insert(k.clone(), val.clone());
                }
                None => {
                    current.remove(k);
                }
            }
        }
        self.set_preset_storage_unlocked(preset_id, current)
    }

    pub(crate) fn save_catalog(&self, catalog: &mut TheaterCatalog) -> Result<()> {
        self.sync_gallery_dir_index(catalog);
        let mut tracker = self
            .storage_tracker
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let pending_dirty = {
            let mut d = self
                .dirty_entities
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            let mut in_flight = self
                .in_flight_dirty
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            let mut combined = std::mem::take(&mut *d);
            combined.merge_from(std::mem::take(&mut *in_flight));
            combined
        };
        let ver = self.catalog_dirty_version.fetch_add(1, Ordering::SeqCst) + 1;
        // Always perform a full split write so untracked mutations (e.g. newly authored/duplicated
        // cards) are never silently skipped when unrelated entities are pending in `dirty_entities`.
        if let Err(err) = Self::write_catalog_split_full(&self.theater_dir, catalog, &mut tracker) {
            let mut d = self
                .dirty_entities
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            d.merge_from(pending_dirty);
            d.full_rescan = true;
            return Err(err);
        }
        self.catalog_flushed_version.store(ver, Ordering::SeqCst);
        self.catalog_disk_writes.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    /// Fast O(1) persistence path for single-session mutations: writes ONLY `sessions/<id>.json`
    /// (plus `catalog_meta.json` if the session is brand-new or deleted) without hashing or touching
    /// any unchanged cards, presets, or other sessions, and without degrading to full `save_catalog`
    /// when unrelated entities are pending debounced flush.
    pub(crate) fn save_single_session(
        &self,
        catalog: &mut TheaterCatalog,
        session_id: &str,
    ) -> Result<()> {
        let mut tracker = self
            .storage_tracker
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let ver = self.catalog_dirty_version.fetch_add(1, Ordering::SeqCst) + 1;
        if !tracker.migrated {
            Self::write_catalog_split_full(&self.theater_dir, catalog, &mut tracker)?;
            let mut d = self
                .dirty_entities
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            d.clear();
            self.in_flight_dirty
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clear();
            self.catalog_flushed_version.store(ver, Ordering::SeqCst);
            self.catalog_disk_writes.fetch_add(1, Ordering::SeqCst);
            return Ok(());
        }
        let mut dirty = DirtyCatalogSet::default();
        dirty.dirty_session_ids.insert(session_id.to_string());
        Self::write_catalog_split_dirty(&self.theater_dir, catalog, &dirty, &mut tracker)?;
        let pending_empty = {
            let mut pending = self
                .dirty_entities
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            let mut in_flight = self
                .in_flight_dirty
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            pending.dirty_session_ids.remove(session_id);
            in_flight.dirty_session_ids.remove(session_id);
            pending.is_empty() && in_flight.is_empty()
        };
        if pending_empty && !self.catalog_flush_scheduled.load(Ordering::SeqCst) {
            self.catalog_flushed_version.store(ver, Ordering::SeqCst);
        }
        self.catalog_disk_writes.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    pub(crate) fn save_session_and_meta(
        &self,
        catalog: &mut TheaterCatalog,
        session_id: &str,
    ) -> Result<()> {
        self.sync_gallery_dir_index(catalog);
        let mut tracker = self
            .storage_tracker
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let ver = self.catalog_dirty_version.fetch_add(1, Ordering::SeqCst) + 1;
        if !tracker.migrated {
            Self::write_catalog_split_full(&self.theater_dir, catalog, &mut tracker)?;
            let mut d = self
                .dirty_entities
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            d.clear();
            self.in_flight_dirty
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clear();
            self.catalog_flushed_version.store(ver, Ordering::SeqCst);
            self.catalog_disk_writes.fetch_add(1, Ordering::SeqCst);
            return Ok(());
        }
        let mut dirty = DirtyCatalogSet {
            meta_dirty: true,
            ..Default::default()
        };
        dirty.dirty_session_ids.insert(session_id.to_string());
        Self::write_catalog_split_dirty(&self.theater_dir, catalog, &dirty, &mut tracker)?;
        let pending_empty = {
            let mut pending = self
                .dirty_entities
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            let mut in_flight = self
                .in_flight_dirty
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            pending.dirty_session_ids.remove(session_id);
            pending.meta_dirty = false;
            in_flight.dirty_session_ids.remove(session_id);
            in_flight.meta_dirty = false;
            pending.is_empty() && in_flight.is_empty()
        };
        if pending_empty && !self.catalog_flush_scheduled.load(Ordering::SeqCst) {
            self.catalog_flushed_version.store(ver, Ordering::SeqCst);
        }
        self.catalog_disk_writes.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    pub(crate) fn save_single_card(
        &self,
        catalog: &mut TheaterCatalog,
        card_id: &str,
    ) -> Result<()> {
        self.sync_gallery_dir_index(catalog);
        let mut tracker = self
            .storage_tracker
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let ver = self.catalog_dirty_version.fetch_add(1, Ordering::SeqCst) + 1;
        if !tracker.migrated {
            Self::write_catalog_split_full(&self.theater_dir, catalog, &mut tracker)?;
            let mut d = self
                .dirty_entities
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            d.clear();
            self.in_flight_dirty
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clear();
            self.catalog_flushed_version.store(ver, Ordering::SeqCst);
            self.catalog_disk_writes.fetch_add(1, Ordering::SeqCst);
            return Ok(());
        }
        let mut dirty = DirtyCatalogSet::default();
        dirty.dirty_card_ids.insert(card_id.to_string());
        Self::write_catalog_split_dirty(&self.theater_dir, catalog, &dirty, &mut tracker)?;
        let pending_empty = {
            let mut pending = self
                .dirty_entities
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            let mut in_flight = self
                .in_flight_dirty
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            pending.dirty_card_ids.remove(card_id);
            in_flight.dirty_card_ids.remove(card_id);
            pending.is_empty() && in_flight.is_empty()
        };
        if pending_empty && !self.catalog_flush_scheduled.load(Ordering::SeqCst) {
            self.catalog_flushed_version.store(ver, Ordering::SeqCst);
        }
        self.catalog_disk_writes.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    pub(crate) fn save_single_preset(
        &self,
        catalog: &mut TheaterCatalog,
        preset_id: &str,
    ) -> Result<()> {
        let mut tracker = self
            .storage_tracker
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let ver = self.catalog_dirty_version.fetch_add(1, Ordering::SeqCst) + 1;
        if !tracker.migrated {
            Self::write_catalog_split_full(&self.theater_dir, catalog, &mut tracker)?;
            let mut d = self
                .dirty_entities
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            d.clear();
            self.in_flight_dirty
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clear();
            self.catalog_flushed_version.store(ver, Ordering::SeqCst);
            self.catalog_disk_writes.fetch_add(1, Ordering::SeqCst);
            return Ok(());
        }
        let mut dirty = DirtyCatalogSet::default();
        dirty.dirty_preset_ids.insert(preset_id.to_string());
        Self::write_catalog_split_dirty(&self.theater_dir, catalog, &dirty, &mut tracker)?;
        let pending_empty = {
            let mut pending = self
                .dirty_entities
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            let mut in_flight = self
                .in_flight_dirty
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            pending.dirty_preset_ids.remove(preset_id);
            in_flight.dirty_preset_ids.remove(preset_id);
            pending.is_empty() && in_flight.is_empty()
        };
        if pending_empty && !self.catalog_flush_scheduled.load(Ordering::SeqCst) {
            self.catalog_flushed_version.store(ver, Ordering::SeqCst);
        }
        self.catalog_disk_writes.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    pub(crate) fn save_meta_only(&self, catalog: &mut TheaterCatalog) -> Result<()> {
        self.sync_gallery_dir_index(catalog);
        let mut tracker = self
            .storage_tracker
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let ver = self.catalog_dirty_version.fetch_add(1, Ordering::SeqCst) + 1;
        if !tracker.migrated {
            Self::write_catalog_split_full(&self.theater_dir, catalog, &mut tracker)?;
            let mut d = self
                .dirty_entities
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            d.clear();
            self.in_flight_dirty
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clear();
            self.catalog_flushed_version.store(ver, Ordering::SeqCst);
            self.catalog_disk_writes.fetch_add(1, Ordering::SeqCst);
            return Ok(());
        }
        let dirty = DirtyCatalogSet {
            meta_dirty: true,
            ..Default::default()
        };
        Self::write_catalog_split_dirty(&self.theater_dir, catalog, &dirty, &mut tracker)?;
        let pending_empty = {
            let mut pending = self
                .dirty_entities
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            let mut in_flight = self
                .in_flight_dirty
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            pending.meta_dirty = false;
            in_flight.meta_dirty = false;
            pending.is_empty() && in_flight.is_empty()
        };
        if pending_empty && !self.catalog_flush_scheduled.load(Ordering::SeqCst) {
            self.catalog_flushed_version.store(ver, Ordering::SeqCst);
        }
        self.catalog_disk_writes.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    pub(crate) fn mark_session_dirty(&self, session_id: &str) {
        {
            let mut d = self
                .dirty_entities
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            d.dirty_session_ids.insert(session_id.to_string());
        }
        self.schedule_debounced_flush();
    }

    pub(crate) fn mark_card_dirty(&self, card_id: &str) {
        {
            let mut d = self
                .dirty_entities
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            d.dirty_card_ids.insert(card_id.to_string());
        }
        self.schedule_debounced_flush();
    }

    pub(crate) fn mark_preset_dirty(&self, preset_id: &str) {
        {
            let mut d = self
                .dirty_entities
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            d.dirty_preset_ids.insert(preset_id.to_string());
        }
        self.schedule_debounced_flush();
    }

    pub(crate) fn mark_meta_dirty(&self) {
        {
            let mut d = self
                .dirty_entities
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            d.meta_dirty = true;
        }
        self.schedule_debounced_flush();
    }

    /// Marks the entire catalog for a debounced flush (legacy fallback; prefer entity-specific
    /// `mark_session_dirty` / `mark_card_dirty` / `mark_preset_dirty` / `mark_meta_dirty`).
    #[allow(dead_code)]
    pub(crate) fn mark_catalog_dirty(&self) {
        {
            let mut d = self
                .dirty_entities
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            d.full_rescan = true;
        }
        self.schedule_debounced_flush();
    }

    fn build_dirty_snapshot(
        guard: &TheaterCatalog,
        migrated: bool,
        taken: &DirtyCatalogSet,
    ) -> DirtyCatalogSnapshot {
        if !migrated || taken.full_rescan {
            return DirtyCatalogSnapshot {
                cards: Vec::new(),
                sessions: Vec::new(),
                presets: Vec::new(),
                meta: None,
                full_catalog: Some(guard.clone()),
            };
        }

        let cards: Vec<(String, Option<(CharacterCard, u64, CardSummary)>)> = taken
            .dirty_card_ids
            .iter()
            .filter_map(|id| {
                if let Some(e) = guard.cards.get_hot_entry(id) {
                    Some((
                        id.clone(),
                        Some((
                            e.value.clone(),
                            e.dirty_gen,
                            CardSummary::from_card(&e.value),
                        )),
                    ))
                } else if !guard.cards.contains_id(id) {
                    Some((id.clone(), None))
                } else {
                    // Live cold entry already persisted on disk; skip so we never emit
                    // a spurious deletion tombstone for an evicted session/card.
                    None
                }
            })
            .collect();
        let sessions: Vec<(String, Option<(TheaterSession, u64, SessionSummary)>)> = taken
            .dirty_session_ids
            .iter()
            .filter_map(|id| {
                if let Some(e) = guard.sessions.get_hot_entry(id) {
                    let card_hint = guard.cards.get_hot(&e.value.card_id);
                    let prev_g = guard
                        .sessions
                        .summary(id)
                        .and_then(|s| s.greeting_index);
                    let resolved_g =
                        infer_session_greeting_index(&e.value, card_hint).or(prev_g);
                    let preview = extract_session_opening_preview(&e.value);
                    // Defer SHA-256 computation to `write_dirty_snapshot` where the session is
                    // serialized once on the blocking writer thread (avoids 27 MB serialize under lock).
                    let summary = SessionSummary::from_session_with_sha256(
                        &e.value,
                        resolved_g,
                        preview,
                        e.value.turns.len(),
                        Some(String::new()),
                    );
                    Some((id.clone(), Some((e.value.clone(), e.dirty_gen, summary))))
                } else if !guard.sessions.contains_id(id) {
                    Some((id.clone(), None))
                } else {
                    // Live cold entry already persisted on disk; skip so we never emit
                    // a spurious deletion tombstone for an evicted session.
                    None
                }
            })
            .collect();
        let presets: Vec<(String, Option<TheaterPreset>)> = taken
            .dirty_preset_ids
            .iter()
            .map(|id| {
                (
                    id.clone(),
                    guard.presets.iter().find(|p| &p.id == id).cloned(),
                )
            })
            .collect();
        let meta = taken
            .meta_dirty
            .then(|| TheaterCatalogMetaOwned::from_catalog(guard));
        DirtyCatalogSnapshot {
            cards,
            sessions,
            presets,
            meta,
            full_catalog: None,
        }
    }

    fn schedule_debounced_flush(&self) {
        self.catalog_dirty_version.fetch_add(1, Ordering::SeqCst);
        if self
            .catalog_flush_scheduled
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            self.catalog_flush_scheduled.store(false, Ordering::SeqCst);
            return;
        };
        let theater_dir = self.theater_dir.clone();
        let catalog = Arc::clone(&self.catalog);
        let tracker = Arc::clone(&self.storage_tracker);
        let dirty_entities = Arc::clone(&self.dirty_entities);
        let in_flight_dirty = Arc::clone(&self.in_flight_dirty);
        let dirty = Arc::clone(&self.catalog_dirty_version);
        let flushed = Arc::clone(&self.catalog_flushed_version);
        let writes = Arc::clone(&self.catalog_disk_writes);
        let scheduled = Arc::clone(&self.catalog_flush_scheduled);

        handle.spawn(async move {
            loop {
                let observed = dirty.load(Ordering::SeqCst);
                tokio::time::sleep(std::time::Duration::from_millis(CATALOG_DEBOUNCE_IDLE_MS)).await;
                let latest = dirty.load(Ordering::SeqCst);
                if latest != observed {
                    continue;
                }
                if latest > flushed.load(Ordering::SeqCst) {
                    let (snapshot_opt, taken_dirty) = {
                        let guard = catalog.lock().unwrap_or_else(|p| p.into_inner());
                        let migrated = tracker
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .migrated;
                        let mut d_guard = dirty_entities
                            .lock()
                            .unwrap_or_else(|p| p.into_inner());
                        if d_guard.is_empty() {
                            (None, DirtyCatalogSet::default())
                        } else {
                            let taken = std::mem::take(&mut *d_guard);
                            in_flight_dirty
                                .lock()
                                .unwrap_or_else(|p| p.into_inner())
                                .merge_from(taken.clone());
                            let snap = Self::build_dirty_snapshot(&guard, migrated, &taken);
                            (Some(snap), taken)
                        }
                    };
                    if let Some(snapshot) = snapshot_opt {
                        let dir_clone = theater_dir.clone();
                        let tracker_clone = Arc::clone(&tracker);
                        let in_flight_clone = Arc::clone(&in_flight_dirty);
                        let dirty_clone = Arc::clone(&dirty);
                        let flushed_clone = Arc::clone(&flushed);
                        let write_res = tokio::task::spawn_blocking(
                            move || -> Result<Option<(FlushedEntityVersions, std::collections::HashMap<String, String>)>> {
                                let mut guard =
                                    tracker_clone.lock().unwrap_or_else(|p| p.into_inner());
                                // Abort stale snapshot write if a newer synchronous save or mutation advanced dirty_version.
                                if dirty_clone.load(Ordering::SeqCst) != latest
                                    || flushed_clone.load(Ordering::SeqCst) >= latest
                                {
                                    return Ok(None);
                                }
                                let flushed_pair =
                                    Self::write_dirty_snapshot(&dir_clone, snapshot, &mut guard)?;
                                // Clear in_flight_dirty only after durable write succeeds under storage_tracker.
                                in_flight_clone
                                    .lock()
                                    .unwrap_or_else(|p| p.into_inner())
                                    .clear();
                                flushed_clone.store(latest, Ordering::SeqCst);
                                Ok(Some(flushed_pair))
                            },
                        )
                        .await;
                        match write_res {
                            Ok(Ok(Some((flushed_vers, mut flushed_session_shas)))) => {
                                writes.fetch_add(1, Ordering::SeqCst);
                                if !flushed_vers.cards.is_empty()
                                    || !flushed_vers.sessions.is_empty()
                                {
                                    let mut cat_guard =
                                        catalog.lock().unwrap_or_else(|p| p.into_inner());
                                    for (cid, fname, gen) in flushed_vers.cards {
                                        cat_guard.cards.mark_persisted(&cid, fname, Some(gen));
                                    }
                                    for (sid, fname, gen) in flushed_vers.sessions {
                                        let card_hint = cat_guard
                                            .sessions
                                            .get_hot(&sid)
                                            .and_then(|s| cat_guard.cards.get_hot(&s.card_id))
                                            .cloned();
                                        let precomputed_sha = flushed_session_shas.remove(&sid);
                                        cat_guard.sessions.mark_persisted(
                                            &sid,
                                            fname,
                                            card_hint.as_ref(),
                                            Some(gen),
                                            precomputed_sha,
                                        );
                                    }
                                }
                            }
                            Ok(Ok(None)) => {
                                // Restore any still-unflushed in-flight dirty IDs back to dirty_entities.
                                // If `flush_catalog_now()` or `save_catalog()` already drained them,
                                // `remaining` is empty and nothing is redundantly re-queued.
                                let mut d_guard = dirty_entities
                                    .lock()
                                    .unwrap_or_else(|p| p.into_inner());
                                let remaining = std::mem::take(
                                    &mut *in_flight_dirty
                                        .lock()
                                        .unwrap_or_else(|p| p.into_inner()),
                                );
                                if !remaining.is_empty() {
                                    d_guard.merge_from(remaining);
                                }
                            }
                            Ok(Err(err)) => {
                                let mut d_guard = dirty_entities
                                    .lock()
                                    .unwrap_or_else(|p| p.into_inner());
                                let remaining = std::mem::take(
                                    &mut *in_flight_dirty
                                        .lock()
                                        .unwrap_or_else(|p| p.into_inner()),
                                );
                                if !remaining.is_empty() {
                                    d_guard.merge_from(remaining);
                                } else {
                                    d_guard.merge_from(taken_dirty);
                                }
                                tracing::warn!("Debounced Theater catalog flush failed: {err}");
                            }
                            Err(err) => {
                                let mut d_guard = dirty_entities
                                    .lock()
                                    .unwrap_or_else(|p| p.into_inner());
                                let remaining = std::mem::take(
                                    &mut *in_flight_dirty
                                        .lock()
                                        .unwrap_or_else(|p| p.into_inner()),
                                );
                                if !remaining.is_empty() {
                                    d_guard.merge_from(remaining);
                                } else {
                                    d_guard.merge_from(taken_dirty);
                                }
                                tracing::warn!("Debounced Theater catalog flush join error: {err}");
                            }
                        }
                    } else {
                        flushed.store(latest, Ordering::SeqCst);
                    }
                }
                scheduled.store(false, Ordering::SeqCst);
                // Re-check in case a mutation raced right before clearing `scheduled`.
                if dirty.load(Ordering::SeqCst) > flushed.load(Ordering::SeqCst)
                    && scheduled
                        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                        .is_ok()
                {
                    continue;
                }
                break;
            }
        });
    }

    /// Immediately flushes any pending or in-flight debounced catalog mutations to disk
    /// (invoked before `send_turn`/`continue_node`/`regenerate_node`, on background pause, and on shutdown).
    pub fn flush_catalog_now(&self) -> Result<bool> {
        if !self.catalog_loaded.load(Ordering::Acquire) {
            return Ok(false);
        }
        let has_in_flight = !self
            .in_flight_dirty
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_empty();
        let dirty = self.catalog_dirty_version.load(Ordering::SeqCst);
        if !has_in_flight && dirty <= self.catalog_flushed_version.load(Ordering::SeqCst) {
            return Ok(false);
        }
        let mut guard = self.lock_catalog();
        let mut tracker = self
            .storage_tracker
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let pending_dirty = {
            let mut d = self
                .dirty_entities
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            let mut in_flight = self
                .in_flight_dirty
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            let mut combined = std::mem::take(&mut *d);
            combined.merge_from(std::mem::take(&mut *in_flight));
            combined
        };
        let latest = self.catalog_dirty_version.load(Ordering::SeqCst);
        if pending_dirty.is_empty() {
            if !self.catalog_flush_scheduled.load(Ordering::SeqCst) {
                self.catalog_flushed_version.store(latest, Ordering::SeqCst);
            }
            return Ok(false);
        }
        let ver = self.catalog_dirty_version.fetch_add(1, Ordering::SeqCst) + 1;
        if let Err(err) = Self::write_catalog_split_dirty(
            &self.theater_dir,
            &mut guard,
            &pending_dirty,
            &mut tracker,
        ) {
            let mut d = self
                .dirty_entities
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            d.merge_from(pending_dirty);
            return Err(err);
        }
        self.catalog_flushed_version.store(ver, Ordering::SeqCst);
        self.catalog_disk_writes.fetch_add(1, Ordering::SeqCst);
        Ok(true)
    }

    #[cfg(test)]
    pub fn catalog_disk_write_count(&self) -> u64 {
        self.catalog_disk_writes.load(Ordering::SeqCst)
    }

    #[cfg(test)]
    pub fn is_catalog_loaded(&self) -> bool {
        self.catalog_loaded.load(Ordering::Acquire)
    }

    /// Returns lightweight cache residency and index statistics for telemetry and baseline tests.
    pub fn cache_stats(&self) -> TheaterCacheStats {
        let catalog = self.lock_catalog();
        TheaterCacheStats {
            indexed_cards: catalog.cards.len(),
            hot_cards: catalog.cards.hot_len(),
            max_hot_cards: catalog.cards.max_hot(),
            indexed_sessions: catalog.sessions.len(),
            hot_sessions: catalog.sessions.hot_len(),
            max_hot_sessions: catalog.sessions.max_hot(),
            index_db_exists: self.theater_dir.join(THEATER_INDEX_DB_FILE).is_file(),
        }
    }

    /// Pre-hydrate the split Theater catalog metadata index when not yet loaded.
    /// Designed for low-priority background `spawn_blocking` warm-up after companion startup.
    pub fn prewarm_catalog(&self) -> bool {
        if self.catalog_loaded.load(Ordering::Acquire) {
            return false;
        }
        let _guard = self.lock_catalog();
        true
    }

    pub(crate) fn lock_catalog(&self) -> std::sync::MutexGuard<'_, TheaterCatalog> {
        let mut guard = self.catalog.lock().unwrap_or_else(|poisoned| {
            tracing::warn!("Recovering poisoned Theater catalog mutex");
            poisoned.into_inner()
        });
        if !self.catalog_loaded.load(Ordering::Acquire) {
            let (mut loaded, mut loaded_tracker, reconciled_healed_lore, reconciled_healed_cards) =
                Self::load_catalog(&self.theater_dir);
            for cid in &reconciled_healed_cards {
                let _ = Self::invalidate_catgod_ledger_for_card_in_catalog(&mut loaded, cid);
            }
            Self::ensure_builtin_companion_card(&mut loaded);
            Self::ensure_builtin_presets(&mut loaded);
            let migrated_builtin_presets =
                Self::migrate_legacy_builtin_presets(&mut loaded.presets);
            let migrated_presets = Self::migrate_legacy_external_preset_caps(&mut loaded);
            let migrated_post_history_presets =
                Self::migrate_stale_post_history_blocks(&mut loaded.presets);
            let healed_lore_entries =
                reconciled_healed_lore + Self::heal_legacy_at_depth_lorebook_entries(&mut loaded);
            Self::ensure_builtin_personas(&mut loaded);
            let backfilled = Self::backfill_card_tavern_helper_scripts_from_avatars(
                &self.theater_dir,
                &mut loaded,
            );
            let backfilled_ruby = Self::backfill_card_ruby_analyzer_from_avatars(
                &self.theater_dir,
                &mut loaded,
            );
            if backfilled > 0
                || backfilled_ruby > 0
                || migrated_builtin_presets > 0
                || migrated_presets > 0
                || migrated_post_history_presets > 0
                || healed_lore_entries > 0
            {
                if let Err(err) = Self::write_catalog_split_full(
                    &self.theater_dir,
                    &mut loaded,
                    &mut loaded_tracker,
                ) {
                    tracing::warn!(
                        "Failed to persist migrated builtins ({migrated_builtin_presets}) / migrated presets ({migrated_presets}) / migrated postHistory ({migrated_post_history_presets}) / healed lore entries ({healed_lore_entries}) / backfilled scripts ({backfilled}) / backfilled ruby ({backfilled_ruby}): {err}"
                    );
                } else {
                    if migrated_builtin_presets > 0 {
                        tracing::info!(
                            migrated_builtin_presets,
                            "Migrated legacy builtin Theater presets (caps, 64k context budget, personaDescription marker, NDJSON typography disable)"
                        );
                    }
                    if migrated_presets > 0 {
                        tracing::info!(
                            migrated_presets,
                            "Migrated legacy external Theater preset worldbook caps (<=4800 chars -> 24000, <=12 entries -> 32)"
                        );
                    }
                    if migrated_post_history_presets > 0 {
                        tracing::info!(
                            migrated_post_history_presets,
                            "Migrated stale non-marker external preset postHistory blocks back to jailbreak"
                        );
                    }
                    if healed_lore_entries > 0 {
                        tracing::info!(
                            healed_lore_entries,
                            "Auto-healed legacy AtDepth lorebook entries whose extensions.position=4 was shadowed by top-level after_char"
                        );
                    }
                    if backfilled > 0 {
                        tracing::info!(
                            backfilled,
                            "Auto-backfilled tavern_helper scripts for legacy Theater cards from archived PNG avatars"
                        );
                    }
                    if backfilled_ruby > 0 {
                        tracing::info!(
                            backfilled_ruby,
                            "Auto-backfilled RUBY persona analyzer configs for legacy Theater cards from archived PNG avatars"
                        );
                    }
                }
            }
            self.sync_gallery_dir_index(&loaded);
            *guard = loaded;
            let mut tracker_guard = self
                .storage_tracker
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            *tracker_guard = loaded_tracker;
            self.catalog_loaded.store(true, Ordering::Release);
        }
        guard
    }

    pub(super) fn sync_gallery_dir_index(&self, catalog: &TheaterCatalog) {
        let mut next = BTreeMap::new();
        for card_id in catalog.cards.order() {
            let dir = catalog
                .card_gallery_dirs
                .get(card_id)
                .map(String::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| self.default_card_gallery_dir(card_id));
            next.insert(card_id.clone(), dir);
        }
        if let Ok(mut idx) = self.gallery_dir_index.write() {
            *idx = next;
        }
    }

    pub fn world_suppression_keys_for_session(&self, session_id: &str) -> Vec<String> {
        self.world_suppression_keys
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(session_id)
            .cloned()
            .unwrap_or_default()
    }

    pub fn record_world_suppression_key(&self, session_id: &str, key: String) {
        let trimmed = key.trim();
        if trimmed.is_empty() {
            return;
        }
        let mut map = self
            .world_suppression_keys
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let entry = map.entry(session_id.to_string()).or_default();
        push_world_suppression_key(entry, trimmed.to_string());
    }

    pub fn clear_world_suppression_keys(&self, session_id: &str) {
        self.world_suppression_keys
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(session_id);
    }

    pub(super) fn set_pending_world_dedup_key(&self, turn_id: &str, dedup_key: String) {
        let trimmed = dedup_key.trim();
        if turn_id.trim().is_empty() || trimmed.is_empty() {
            return;
        }
        self.pending_world_dedup_keys
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(turn_id.to_string(), trimmed.to_string());
    }

    pub(super) fn take_pending_world_dedup_key(&self, turn_id: &str) -> Option<String> {
        self.pending_world_dedup_keys
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(turn_id)
    }

    pub(super) fn discard_pending_world_dedup_key(&self, turn_id: &str) {
        self.pending_world_dedup_keys
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(turn_id);
    }

    fn store_prepared_turn(&self, cached: CachedPreparedTurn) -> String {
        let token = new_protocol_id("prep");
        if let Ok(mut map) = self.prepared_turns.lock() {
            map.retain(|_, v| v.created_at.elapsed() < std::time::Duration::from_secs(60));
            if map.len() >= 16 {
                if let Some(oldest_k) = map
                    .iter()
                    .min_by_key(|(_, v)| v.created_at)
                    .map(|(k, _)| k.clone())
                {
                    map.remove(&oldest_k);
                }
            }
            map.insert(token.clone(), cached);
        }
        token
    }

    fn take_prepared_turn(
        &self,
        token: &str,
        session_id: &str,
        mode: &str,
        expected_parent_id: Option<&str>,
        expected_context_fingerprint: &str,
    ) -> Option<CachedPreparedTurn> {
        let mut map = self.prepared_turns.lock().ok()?;
        map.retain(|_, v| v.created_at.elapsed() < std::time::Duration::from_secs(60));
        let entry = map.remove(token)?;
        if entry.session_id == session_id
            && entry.mode == mode
            && entry.parent_id.as_deref() == expected_parent_id
            && entry.context_fingerprint == expected_context_fingerprint
        {
            Some(entry)
        } else {
            None
        }
    }

    /// One-time silent migration for cards imported before `tavern_helper_scripts` support:
    /// inspects archived original card PNGs under `Data/Theater/avatars/` and restores any
    /// `extensions.tavern_helper` scripts into the persisted card JSONs.
    fn backfill_card_tavern_helper_scripts_from_avatars(
        theater_dir: &Path,
        catalog: &mut TheaterCatalog,
    ) -> usize {
        let marker_path = theater_dir.join(".tavern_helper_backfill_v1.done");
        if marker_path.is_file() {
            return 0;
        }
        if catalog.cards.is_empty() {
            return 0;
        }
        let avatars_dir_upper = theater_dir.join("Avatars");
        let avatars_dir_lower = theater_dir.join("avatars");
        let project_root = theater_dir.parent().and_then(Path::parent);
        let mut backfilled = 0usize;

        let candidate_cards: Vec<(String, Option<String>)> = catalog
            .cards
            .summaries_in_order()
            .filter(|c| c.id != BUILTIN_ELAINA_CARD_ID && c.tavern_helper_script_count == 0)
            .map(|c| (c.id.clone(), c.avatar_path.clone()))
            .collect();

        for (card_id, avatar_path) in candidate_cards {
            let mut candidates: Vec<PathBuf> = Vec::with_capacity(6);
            for ext in ["png", "webp", "jpg"] {
                candidates.push(avatars_dir_upper.join(format!("{card_id}.{ext}")));
                candidates.push(avatars_dir_lower.join(format!("{card_id}.{ext}")));
            }
            if let Some(raw_av) = avatar_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                let av_path = PathBuf::from(raw_av);
                if av_path.is_absolute() {
                    candidates.push(av_path);
                } else {
                    if let Some(root) = project_root {
                        candidates.push(root.join(&av_path));
                    }
                    candidates.push(theater_dir.join(&av_path));
                }
            }

            for cand in candidates {
                if !cand.is_file() {
                    continue;
                }
                let Ok(bytes) = std::fs::read(&cand) else {
                    continue;
                };
                if let Ok(root_val) =
                    crate::infra::loader::character_card::decode_character_card_file(&bytes)
                {
                    let data = root_val
                        .get("data")
                        .filter(|v| v.is_object())
                        .unwrap_or(&root_val);
                    let scripts = crate::domain::stage::extract_tavern_helper_scripts(
                        data.get("extensions"),
                    );
                    if !scripts.is_empty() {
                        if let Some(card) = catalog.cards.get_mut(&card_id) {
                            card.tavern_helper_scripts = scripts;
                            backfilled += 1;
                        }
                    }
                    break;
                }
            }
        }

        if theater_dir.is_dir() {
            let _ = std::fs::write(&marker_path, format!("backfilled={backfilled}\n"));
        }
        backfilled
    }

    /// One-time silent migration for cards imported before `ruby_analyzer_config` support:
    /// inspects archived card PNGs under `Data/Theater/Avatars/` and restores any
    /// `extensions.RubyAnalyzer` / `rubyAnalyzer` / `ruby` configuration.
    fn backfill_card_ruby_analyzer_from_avatars(
        theater_dir: &Path,
        catalog: &mut TheaterCatalog,
    ) -> usize {
        let marker_path = theater_dir.join(".ruby_analyzer_backfill_v1.done");
        if marker_path.is_file() {
            return 0;
        }
        if catalog.cards.is_empty() {
            return 0;
        }
        let avatars_dir_upper = theater_dir.join("Avatars");
        let avatars_dir_lower = theater_dir.join("avatars");
        let project_root = theater_dir.parent().and_then(Path::parent);
        let mut backfilled = 0usize;

        let candidate_cards: Vec<(String, Option<String>)> = catalog
            .cards
            .summaries_in_order()
            .filter(|c| c.id != BUILTIN_ELAINA_CARD_ID && !c.has_ruby_analyzer)
            .map(|c| (c.id.clone(), c.avatar_path.clone()))
            .collect();

        for (card_id, avatar_path) in candidate_cards {
            let mut candidates: Vec<PathBuf> = Vec::with_capacity(6);
            for ext in ["png", "webp", "jpg"] {
                candidates.push(avatars_dir_upper.join(format!("{card_id}.{ext}")));
                candidates.push(avatars_dir_lower.join(format!("{card_id}.{ext}")));
            }
            if let Some(raw_av) = avatar_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                let av_path = PathBuf::from(raw_av);
                if av_path.is_absolute() {
                    candidates.push(av_path);
                } else {
                    if let Some(root) = project_root {
                        candidates.push(root.join(&av_path));
                    }
                    candidates.push(theater_dir.join(&av_path));
                }
            }

            for cand in candidates {
                if !cand.is_file() {
                    continue;
                }
                let Ok(bytes) = std::fs::read(&cand) else {
                    continue;
                };
                if let Ok(root_val) =
                    crate::infra::loader::character_card::decode_character_card_file(&bytes)
                {
                    let data = root_val
                        .get("data")
                        .filter(|v| v.is_object())
                        .unwrap_or(&root_val);
                    if let Some(cfg) = extract_ruby_analyzer_from_card_data(data) {
                        if let Some(card) = catalog.cards.get_mut(&card_id) {
                            card.ruby_analyzer_config = Some(cfg);
                            backfilled += 1;
                        }
                    }
                    break;
                }
            }
        }

        if theater_dir.is_dir() {
            let _ = std::fs::write(&marker_path, format!("backfilled={backfilled}\n"));
        }
        backfilled
    }
    pub(super) fn ensure_builtin_companion_card(catalog: &mut TheaterCatalog) {
        if catalog.cards.contains_id(BUILTIN_ELAINA_CARD_ID) {
            return;
        }
        catalog.cards.insert_front(CharacterCard {
                id: BUILTIN_ELAINA_CARD_ID.into(),
                name: "伊蕾娜 (灰之魔女)".into(),
                character_version: String::new(),
                source_update_url: None,
                description: "旅途中的灰之魔女伊蕾娜。银灰长发与琉璃色眼眸，机敏优雅、偶尔有点小得意，喜欢面包与异国奇谭。".into(),
                personality: "从容、聪慧、略带调皮与自恋，内心温柔而重情义。".into(),
                scenario: "黄昏细雨落在异国港口小镇的旅店窗棂上，炉火微暖，两杯红茶刚端上木桌，一段新的故事正要展开。".into(),
                first_mes: "外面的雨一时半会儿看来是停不了了呢。正好，旅店的红茶还热着——今晚你想听哪一段旅途故事，还是说……我们现在就去写一段新的？".into(),
                mes_example: String::new(),
                system_prompt: String::new(),
                creator_notes: "《妮可冒险谭》内置伴侣篇章。可按需开启与主伴侣共享记忆。".into(),
                post_history_instructions: String::new(),
                alternate_greetings: Vec::new(),
                tags: vec!["伴侣预设".into(), "魔女之旅".into(), "妮可冒险谭".into()],
                visual_kind: CharacterVisualKind::LayeredRig,
                avatar_path: None,
                expression_sprites: Default::default(),
                voice_binding: None,
                memory_scope: MemoryScope::CompanionShared,
                lorebook: Vec::new(),
                linked_worldbooks: Vec::new(),
                regex_scripts: Vec::new(),
                tavern_helper_scripts: Vec::new(),
                ruby_analyzer_config: None,
                ..Default::default()
            });
    }

    pub fn snapshot(&self) -> Result<Value> {
        self.snapshot_with_options(false, None)
    }

    pub fn snapshot_with_options(
        &self,
        slim: bool,
        active_card_id: Option<&str>,
    ) -> Result<Value> {
        let mut catalog = self.lock_catalog();
        let active_card_id = active_card_id.map(str::trim).filter(|s| !s.is_empty());
        let mut summary_cache = self
            .session_summary_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let live_session_ids: std::collections::HashSet<&str> = catalog
            .sessions
            .order()
            .iter()
            .map(String::as_str)
            .collect();
        summary_cache.retain(|id, _| live_session_ids.contains(id.as_str()));

        let session_ids: Vec<String> = catalog.sessions.order().to_vec();
        let sessions: Vec<Value> = session_ids
            .iter()
            .filter_map(|sid| {
                if let Some(s) = catalog.sessions.get_hot(sid) {
                    let opening_len = s
                        .turns
                        .iter()
                        .find(|t| t.role == "stage")
                        .and_then(|t| t.beats.first())
                        .map(|b| b.display_text.len())
                        .unwrap_or(0);
                    let fp = (s.updated_at.clone(), s.greeting_index, s.turns.len(), opening_len);
                    let (resolved_greeting_idx, opening_preview) = match summary_cache.get(&s.id) {
                        Some(cached) if cached.fingerprint == fp => {
                            (cached.greeting_index, cached.opening_preview.clone())
                        }
                        _ => {
                            let card = catalog.cards.get_hot(&s.card_id);
                            let g_idx = infer_session_greeting_index(s, card).or_else(|| {
                                catalog
                                    .sessions
                                    .summary(&s.id)
                                    .and_then(|sum| sum.greeting_index)
                            });
                            let preview = extract_session_opening_preview(s);
                            summary_cache.insert(
                                s.id.clone(),
                                CachedSessionSummary {
                                    fingerprint: fp,
                                    greeting_index: g_idx,
                                    opening_preview: preview.clone(),
                                },
                            );
                            (g_idx, preview)
                        }
                    };
                    Some(json!({
                        "id": s.id,
                        "title": s.title,
                        "cardId": s.card_id,
                        "greetingIndex": resolved_greeting_idx,
                        "openingPreview": opening_preview,
                        "memoryScope": s.memory_scope,
                        "flowbackOptIn": s.flowback_opt_in,
                        "presetId": s.preset_id,
                        "personaId": s.persona_id,
                        "userNameOverride": s.user_name_override,
                        "providerOverride": s.provider_override,
                        "modelOverride": s.model_override,
                        "worldbookIds": s.worldbook_ids,
                        "turnCount": s.turns.len(),
                        "currentSceneTag": s.current_scene_tag,
                        "currentBackgroundPath": s.current_background_path,
                        "guestCardIds": s.guest_card_ids,
                        "speakerVoiceMap": s.speaker_voice_map,
                        "updatedAt": s.updated_at,
                    }))
                } else {
                    catalog
                        .sessions
                        .summary(sid)
                        .map(SessionSummary::to_snapshot_ipc_value)
                }
            })
            .collect();
        drop(summary_cache);

        let card_ids: Vec<String> = catalog.cards.order().to_vec();
        let cards: Vec<Value> = card_ids
            .iter()
            .filter_map(|cid| {
                let is_slim_card = slim && active_card_id != Some(cid.as_str());
                let gallery_dir = catalog.card_gallery_dirs.get(cid).cloned();
                let mut val = if is_slim_card {
                    if let Some(hot_card) = catalog.cards.get_hot(cid) {
                        serialize_card_for_ipc(hot_card, true, gallery_dir.as_deref())
                    } else {
                        catalog
                            .cards
                            .summary(cid)?
                            .to_slim_ipc_value(gallery_dir.as_deref())
                    }
                } else if slim {
                    // Explicit active card in slim mode: load into hot cache on demand.
                    let full_card = catalog.cards.get(cid)?;
                    serialize_card_for_ipc(full_card, false, gallery_dir.as_deref())
                } else {
                    // Full snapshot (`slim=false`): read cold cards transiently so we do NOT
                    // bloat or thrash the bounded LRU hot cache.
                    if let Some(hot_card) = catalog.cards.get_hot(cid) {
                        serialize_card_for_ipc(hot_card, false, gallery_dir.as_deref())
                    } else {
                        let transient = catalog.cards.read_transient(cid)?;
                        serialize_card_for_ipc(&transient, false, gallery_dir.as_deref())
                    }
                };
                if let Some(pref) = catalog.card_consciousness_prefs.get(cid) {
                    if let Some(obj) = val.as_object_mut() {
                        obj.insert("consciousnessEnabledPref".into(), json!(pref.enabled));
                        if !is_slim_card {
                            if let Some(ref cfg) = pref.config {
                                obj.insert("consciousnessConfigPref".into(), json!(cfg));
                            }
                        }
                    }
                }
                Some(val)
            })
            .collect();

        let presets: Vec<Value> = catalog
            .presets
            .iter()
            .map(|p| serialize_preset_for_ipc(p, slim))
            .collect();

        let worldbooks: Vec<Value> = catalog
            .worldbooks
            .iter()
            .map(|wb| serialize_worldbook_for_ipc(wb, slim))
            .collect();

        let card_consciousness_prefs_val = if slim {
            let mut m = serde_json::Map::new();
            for (cid, pref) in &catalog.card_consciousness_prefs {
                if active_card_id == Some(cid.as_str()) {
                    m.insert(cid.clone(), json!(pref));
                } else {
                    m.insert(cid.clone(), json!({ "enabled": pref.enabled }));
                }
            }
            Value::Object(m)
        } else {
            json!(&catalog.card_consciousness_prefs)
        };

        let card_universal_status_prefs_val = if slim {
            let mut m = serde_json::Map::new();
            if let Some(aid) = active_card_id {
                if let Some(pref) = catalog.card_universal_status_prefs.get(aid) {
                    m.insert(aid.to_string(), json!(pref));
                }
            }
            Value::Object(m)
        } else {
            json!(&catalog.card_universal_status_prefs)
        };

        let card_world_inference_rules_val = if slim {
            let mut m = serde_json::Map::new();
            if let Some(aid) = active_card_id {
                if let Some(rules) = catalog.card_world_inference_rules.get(aid) {
                    m.insert(aid.to_string(), json!(rules));
                }
            }
            Value::Object(m)
        } else {
            json!(&catalog.card_world_inference_rules)
        };

        let card_world_laws_val = if slim {
            let mut m = serde_json::Map::new();
            if let Some(aid) = active_card_id {
                if let Some(laws) = catalog.card_world_laws.get(aid) {
                    m.insert(aid.to_string(), json!(laws));
                }
            }
            Value::Object(m)
        } else {
            json!(&catalog.card_world_laws)
        };

        Ok(json!({
            "cards": cards,
            "sessions": sessions,
            "presets": presets,
            "activePresetId": catalog.active_preset_id,
            "worldbooks": worldbooks,
            "regexScripts": catalog.regex_scripts,
            "modelProfiles": catalog.model_profiles,
            "personas": catalog.personas,
            "defaultPersonaId": catalog.default_persona_id,
            "globalVars": catalog.global_vars,
            "cardWorldbookPrefs": &catalog.card_worldbook_prefs,
            "cardPresetPrefs": &catalog.card_preset_prefs,
            "cardPersonaPrefs": &catalog.card_persona_prefs,
            "cardRenderModePrefs": catalog.card_render_mode_prefs,
            "cardConsciousnessPrefs": card_consciousness_prefs_val,
            "cardUniversalStatusPrefs": card_universal_status_prefs_val,
            "cardWorldInferenceRules": card_world_inference_rules_val,
            "cardWorldLaws": card_world_laws_val,
            "cardPlayModePrefs": &catalog.card_play_mode_prefs,
            "cardBudgetTierPrefs": &catalog.card_budget_tier_prefs,
            "injectTypographyGuide": catalog.inject_typography_guide,
            "subscriptions": catalog.subscriptions,
            "activeAudioSurface": self.audio_lease.active_surface(),
        }))
    }

    pub fn get_card_payload(&self, card_id: &str) -> Result<Value> {
        let mut catalog = self.lock_catalog();
        let gallery_dir = catalog.card_gallery_dirs.get(card_id).cloned();
        let pref = catalog.card_consciousness_prefs.get(card_id).cloned();
        let card = catalog
            .cards
            .get(card_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater card '{card_id}' not found")))?;
        let mut card_val = serialize_card_for_ipc(card, false, gallery_dir.as_deref());
        if let Some(pref) = pref {
            if let Some(obj) = card_val.as_object_mut() {
                obj.insert("consciousnessEnabledPref".into(), json!(pref.enabled));
                if let Some(ref cfg) = pref.config {
                    obj.insert("consciousnessConfigPref".into(), json!(cfg));
                }
            }
        }
        Ok(json!({
            "ok": true,
            "card": card_val,
        }))
    }

    pub fn get_preset_payload(&self, preset_id: &str) -> Result<Value> {
        let catalog = self.lock_catalog();
        let preset = catalog
            .presets
            .iter()
            .find(|p| p.id == preset_id)
            .ok_or_else(|| {
                AppError::NotFound(format!("Theater preset '{preset_id}' not found"))
            })?;
        Ok(json!({
            "ok": true,
            "preset": serialize_preset_for_ipc(preset, false),
        }))
    }

    pub fn get_worldbook_payload(&self, worldbook_id: &str) -> Result<Value> {
        let catalog = self.lock_catalog();
        let wb = catalog
            .worldbooks
            .iter()
            .find(|w| w.id == worldbook_id)
            .ok_or_else(|| {
                AppError::NotFound(format!("Theater worldbook '{worldbook_id}' not found"))
            })?;
        Ok(json!({
            "ok": true,
            "worldbook": serialize_worldbook_for_ipc(wb, false),
        }))
    }

    pub fn get_session_payload(&self, session_id: &str) -> Result<Value> {
        let mut catalog = self.lock_catalog();
        let session = catalog
            .sessions
            .get(session_id)
            .ok_or_else(|| {
                AppError::NotFound(format!("Theater session '{session_id}' not found"))
            })?;
        serialize_session_for_ipc(session)
    }

    pub fn get_session(&self, session_id: &str) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        catalog
            .sessions
            .get_cloned(session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))
    }

    pub fn import_card_bytes(&self, bytes: &[u8]) -> Result<CharacterCard> {
        let parsed = parse_imported_card_bytes(bytes)?;
        let mut card = parsed.card;
        if let Some((ext, avatar_bytes)) = parsed.avatar_bytes {
            let avatars_dir = self.theater_dir.join("Avatars");
            std::fs::create_dir_all(&avatars_dir)?;
            let avatar_file = avatars_dir.join(format!("{}.{ext}", card.id));
            std::fs::write(&avatar_file, avatar_bytes)?;
            card.avatar_path = Some(avatar_file.to_string_lossy().to_string());
        }
        if !parsed.expression_assets.is_empty() {
            let assets_dir = self.theater_dir.join("Assets").join(&card.id);
            std::fs::create_dir_all(&assets_dir)?;
            for (emotion, ext, data) in parsed.expression_assets {
                let sprite_file = assets_dir.join(format!("{emotion}.{ext}"));
                std::fs::write(&sprite_file, data)?;
                card.expression_sprites
                    .insert(emotion, sprite_file.to_string_lossy().to_string());
            }
            card.visual_kind = CharacterVisualKind::PortraitSprites;
        }
        let mut catalog = self.lock_catalog();
        let existed = catalog.cards.contains_id(&card.id);
        catalog.cards.upsert(card.clone());
        if existed {
            self.invalidate_catgod_ledger_for_card(&mut catalog, &card.id)?;
        }
        self.save_single_card(&mut catalog, &card.id)?;
        Ok(card)
    }

    pub fn update_card_voice_binding(
        &self,
        card_id: &str,
        voice_binding: Option<VoiceBinding>,
    ) -> Result<CharacterCard> {
        let mut catalog = self.lock_catalog();
        let updated = {
            let card = catalog
                .cards
                .get_mut(card_id)
                .ok_or_else(|| AppError::NotFound(format!("Theater card '{card_id}' not found")))?;
            card.voice_binding = voice_binding;
            card.clone()
        };
        self.save_single_card(&mut catalog, card_id)?;
        Ok(updated)
    }

    pub(crate) fn default_card_gallery_dir(&self, card_id: &str) -> PathBuf {
        let slug = safe_entity_filename(card_id);
        let dir_name = slug.strip_suffix(".json").unwrap_or(&slug);
        self.theater_dir.join("gallery").join(dir_name)
    }

    /// Lightweight local gallery filename scan (capped at `max_files`) used by prompt assembly
    /// to synthesize an automatic `@D1` image catalog when a card has no native image rules.
    pub(super) fn scan_card_local_gallery_filenames(
        &self,
        card_id: &str,
        max_files: usize,
    ) -> Vec<String> {
        if max_files == 0 {
            return Vec::new();
        }
        if !self.catalog_loaded.load(Ordering::Acquire) {
            drop(self.lock_catalog());
        }
        let effective_dir = self
            .gallery_dir_index
            .read()
            .ok()
            .and_then(|idx| idx.get(card_id).cloned())
            .unwrap_or_else(|| self.default_card_gallery_dir(card_id));
        if !effective_dir.is_dir() {
            return Vec::new();
        }
        fn collect_image_paths(base: &Path, cur: &Path, depth: usize, out: &mut Vec<String>) {
            if depth > 2 || out.len() >= 256 {
                return;
            }
            let Ok(rd) = std::fs::read_dir(cur) else {
                return;
            };
            for entry in rd.flatten() {
                if out.len() >= 256 {
                    break;
                }
                let path = entry.path();
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                if meta.is_dir() {
                    collect_image_paths(base, &path, depth + 1, out);
                } else if meta.is_file() {
                    let ext = path
                        .extension()
                        .and_then(|s| s.to_str())
                        .map(|s| s.to_ascii_lowercase())
                        .unwrap_or_default();
                    if matches!(
                        ext.as_str(),
                        "png" | "jpg" | "jpeg" | "webp" | "gif" | "avif" | "svg"
                    ) {
                        let rel = path
                            .strip_prefix(base)
                            .unwrap_or(&path)
                            .to_string_lossy()
                            .replace('\\', "/");
                        if !rel.is_empty() {
                            out.push(rel);
                        }
                    }
                }
            }
        }
        let mut files = Vec::new();
        collect_image_paths(&effective_dir, &effective_dir, 0, &mut files);
        files.sort();
        files.truncate(max_files);
        files
    }

    /// Securely resolves a read-only image file inside a character card's bound gallery directory
    /// (custom or default). Enforces strict canonicalized prefix containment and image extension
    /// allowlisting for `elaina-sandbox` `/gallery` serving.
    pub fn resolve_card_gallery_image_file(&self, card_id: &str, rel_path: &str) -> Option<PathBuf> {
        let clean_rel = rel_path.trim().trim_start_matches('/');
        if clean_rel.is_empty()
            || clean_rel.contains("..")
            || clean_rel.contains('\\')
            || clean_rel.contains('\0')
            || clean_rel.contains(':')
        {
            return None;
        }
        if !self.catalog_loaded.load(Ordering::Acquire) {
            drop(self.lock_catalog());
        }
        let effective_dir = self
            .gallery_dir_index
            .read()
            .ok()
            .and_then(|idx| idx.get(card_id).cloned())?;
        let canon_dir = std::fs::canonicalize(&effective_dir).ok()?;
        let candidate = canon_dir.join(clean_rel);
        let canon_file = std::fs::canonicalize(&candidate).ok()?;
        if !canon_file.starts_with(&canon_dir) || !canon_file.is_file() {
            return None;
        }
        let ext = canon_file
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(
            ext.as_str(),
            "png" | "jpg" | "jpeg" | "webp" | "gif" | "avif" | "svg"
        ) {
            return None;
        }
        Some(canon_file)
    }

    pub fn list_card_gallery_files(&self, card_id: &str) -> Result<TheaterCardGalleryScan> {
        let catalog = self.lock_catalog();
        if !catalog.cards.contains_id(card_id) {
            return Err(AppError::NotFound(format!(
                "Theater card '{card_id}' not found"
            )));
        }
        let default_dir = self.default_card_gallery_dir(card_id);
        let custom_dir = catalog.card_gallery_dirs.get(card_id).cloned();
        let effective_path = custom_dir
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| default_dir.clone());
        drop(catalog);

        let exists = effective_path.is_dir();
        let mut files = Vec::new();
        if exists {
            fn walk_images(
                base: &Path,
                cur: &Path,
                depth: usize,
                out: &mut Vec<TheaterGalleryFileEntry>,
            ) {
                if depth > 2 || out.len() >= 2000 {
                    return;
                }
                let Ok(rd) = std::fs::read_dir(cur) else {
                    return;
                };
                for entry in rd.flatten() {
                    if out.len() >= 2000 {
                        break;
                    }
                    let path = entry.path();
                    let Ok(meta) = entry.metadata() else {
                        continue;
                    };
                    if meta.is_dir() {
                        walk_images(base, &path, depth + 1, out);
                    } else if meta.is_file() {
                        let ext = path
                            .extension()
                            .and_then(|s| s.to_str())
                            .map(|s| s.to_ascii_lowercase())
                            .unwrap_or_default();
                        if matches!(
                            ext.as_str(),
                            "png" | "jpg" | "jpeg" | "webp" | "gif" | "avif" | "svg"
                        ) {
                            let file_name = path
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("")
                                .to_string();
                            let relative_path = path
                                .strip_prefix(base)
                                .unwrap_or(&path)
                                .to_string_lossy()
                                .replace('\\', "/");
                            out.push(TheaterGalleryFileEntry {
                                file_name,
                                relative_path,
                                full_path: path.to_string_lossy().to_string(),
                                size_bytes: meta.len(),
                            });
                        }
                    }
                }
            }
            walk_images(&effective_path, &effective_path, 0, &mut files);
            files.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
        }

        Ok(TheaterCardGalleryScan {
            card_id: card_id.to_string(),
            default_dir: default_dir.to_string_lossy().to_string(),
            custom_dir,
            effective_dir: effective_path.to_string_lossy().to_string(),
            exists,
            files,
        })
    }

    pub fn set_card_gallery_dir(
        &self,
        card_id: &str,
        dir_path: Option<String>,
    ) -> Result<TheaterCardGalleryScan> {
        let cleaned = dir_path
            .map(|s| s.trim().trim_matches('"').to_string())
            .filter(|s| !s.is_empty());
        if let Some(ref p) = cleaned {
            let pb = PathBuf::from(p);
            if !pb.is_dir() {
                return Err(AppError::Parse(format!(
                    "本地图包目录不存在或不是文件夹：{p}"
                )));
            }
        }
        {
            let mut catalog = self.lock_catalog();
            if !catalog.cards.contains_id(card_id) {
                return Err(AppError::NotFound(format!(
                    "Theater card '{card_id}' not found"
                )));
            }
            match cleaned {
                Some(path) => {
                    catalog.card_gallery_dirs.insert(card_id.to_string(), path);
                }
                None => {
                    catalog.card_gallery_dirs.remove(card_id);
                }
            }
            self.save_meta_only(&mut catalog)?;
        }
        self.list_card_gallery_files(card_id)
    }

    pub fn open_card_gallery_dir(&self, card_id: &str) -> Result<String> {
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            let _ = card_id;
            return Err(AppError::Unsupported(
                "当前移动平台不支持打开本地图库目录".into(),
            ));
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            let scan = self.list_card_gallery_files(card_id)?;
            let raw_target = PathBuf::from(&scan.effective_dir);
            if !raw_target.exists() {
                std::fs::create_dir_all(&raw_target)?;
            }
            let target = std::fs::canonicalize(&raw_target).unwrap_or(raw_target);
            #[cfg(target_os = "windows")]
            {
                let win_path = target
                    .to_string_lossy()
                    .trim_start_matches(r"\\?\")
                    .replace('/', "\\");
                std::process::Command::new("explorer")
                    .arg(&win_path)
                    .spawn()
                    .map_err(|e| AppError::Other(format!("无法打开图库目录: {e}")))?;
                return Ok(win_path);
            }
            #[cfg(target_os = "macos")]
            {
                std::process::Command::new("open")
                    .arg(&target)
                    .spawn()
                    .map_err(|e| AppError::Other(format!("无法打开图库目录: {e}")))?;
            }
            #[cfg(all(
                unix,
                not(any(target_os = "macos", target_os = "android", target_os = "ios"))
            ))]
            {
                std::process::Command::new("xdg-open")
                    .arg(&target)
                    .spawn()
                    .map_err(|e| AppError::Other(format!("无法打开图库目录: {e}")))?;
            }
            #[cfg(not(target_os = "windows"))]
            {
                Ok(target.to_string_lossy().to_string())
            }
        }
    }

    pub(crate) fn detect_image_magic_ext(bytes: &[u8]) -> Option<&'static str> {
        if bytes.len() >= 8 && bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Some("png");
        }
        if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
            return Some("jpg");
        }
        if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            return Some("webp");
        }
        if bytes.len() >= 6 && (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
            return Some("gif");
        }
        if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
            let brand = &bytes[8..12];
            if brand == b"avif" || brand == b"avis" || brand == b"mif1" {
                return Some("avif");
            }
        }
        None
    }

    fn percent_decode_utf8(input: &str) -> String {
        let bytes = input.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' && i + 2 < bytes.len() {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
                if let Some(val) = hex.and_then(|s| u8::from_str_radix(s, 16).ok()) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
            out.push(bytes[i]);
            i += 1;
        }
        String::from_utf8(out).unwrap_or_else(|_| input.to_string())
    }

    fn is_windows_reserved_stem(stem: &str) -> bool {
        let upper = stem.trim().to_ascii_uppercase();
        matches!(
            upper.as_str(),
            "CON"
                | "PRN"
                | "AUX"
                | "NUL"
                | "COM1"
                | "COM2"
                | "COM3"
                | "COM4"
                | "COM5"
                | "COM6"
                | "COM7"
                | "COM8"
                | "COM9"
                | "LPT1"
                | "LPT2"
                | "LPT3"
                | "LPT4"
                | "LPT5"
                | "LPT6"
                | "LPT7"
                | "LPT8"
                | "LPT9"
        )
    }

    pub(crate) fn safe_gallery_filename_from_url(raw_url: &str, fallback_ext: &str) -> String {
        let parsed = reqwest::Url::parse(raw_url.trim()).ok();
        let parsed_path = parsed
            .as_ref()
            .map(|u| u.path().to_string())
            .unwrap_or_else(|| raw_url.trim().to_string());
        let raw_base_encoded = parsed_path
            .rsplit('/')
            .next()
            .unwrap_or("")
            .split(['?', '#'])
            .next()
            .unwrap_or("")
            .trim();
        let decoded_base = Self::percent_decode_utf8(raw_base_encoded);

        // Extract valid image extension BEFORE truncating stem so long CJK/CDN names keep their extension.
        let (raw_stem, valid_ext) = match Path::new(&decoded_base)
            .extension()
            .and_then(|s| s.to_str())
        {
            Some(ext)
                if matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "png" | "jpg" | "jpeg" | "webp" | "gif" | "avif"
                ) =>
            {
                let stem = Path::new(&decoded_base)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("");
                (stem, Some(ext.to_ascii_lowercase()))
            }
            _ => (decoded_base.as_str(), None),
        };

        let mut clean_stem = String::with_capacity(raw_stem.len().min(80));
        for ch in raw_stem.chars() {
            if ch.is_control()
                || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
            {
                clean_stem.push('_');
            } else if clean_stem.chars().count() < 72 {
                clean_stem.push(ch);
            }
        }
        let mut clean_stem = clean_stem.trim_matches(['.', ' ']).to_string();
        if Self::is_windows_reserved_stem(&clean_stem) {
            clean_stem = format!("_{clean_stem}");
        }
        let ext = valid_ext.unwrap_or_else(|| fallback_ext.to_string());
        if !clean_stem.is_empty() {
            format!("{clean_stem}.{ext}")
        } else {
            let mut h = Fnv1aWriter::new();
            let _ = std::io::Write::write_all(&mut h, raw_url.as_bytes());
            format!("img_{:016x}.{ext}", h.0)
        }
    }

    pub async fn download_card_gallery_images(
        &self,
        card_id: &str,
        urls: Vec<String>,
    ) -> Result<TheaterGalleryDownloadReport> {
        const MAX_BATCH_URLS: usize = 64;
        const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;
        const CONCURRENCY: usize = 4;

        let initial_scan = self.list_card_gallery_files(card_id)?;
        let target_dir = PathBuf::from(&initial_scan.effective_dir);
        std::fs::create_dir_all(&target_dir)?;

        let existing_names: std::collections::HashSet<String> = initial_scan
            .files
            .iter()
            .map(|f| f.file_name.to_ascii_lowercase())
            .collect();

        // Deduplicate & cap batch size cleanly
        let mut unique_urls = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for u in urls {
            let trimmed = u.trim().to_string();
            if trimmed.is_empty() || !seen.insert(trimmed.clone()) {
                continue;
            }
            unique_urls.push(trimmed);
            if unique_urls.len() >= MAX_BATCH_URLS {
                break;
            }
        }

        let requested = unique_urls.len();
        let sem = Arc::new(tokio::sync::Semaphore::new(CONCURRENCY));
        let existing_arc = Arc::new(existing_names);
        let dir_arc = Arc::new(target_dir);
        let disk_cache = Arc::new(crate::infra::media_disk_cache::MediaDiskCache::desktop_default());
        let card_id_arc: Arc<str> = Arc::from(card_id);

        let mut tasks = Vec::with_capacity(requested);
        for (task_idx, url) in unique_urls.into_iter().enumerate() {
            let sem_c = Arc::clone(&sem);
            let existing_c = Arc::clone(&existing_arc);
            let dir_c = Arc::clone(&dir_arc);
            let disk_cache_c = Arc::clone(&disk_cache);
            let card_id_c = Arc::clone(&card_id_arc);
            tasks.push(async move {
                let already_cached = ["webp", "png", "jpg", "jpeg", "gif", "avif"]
                    .iter()
                    .any(|ext| {
                        let cand = Self::safe_gallery_filename_from_url(&url, ext);
                        existing_c.contains(&cand.to_ascii_lowercase())
                            || dir_c.join(&cand).is_file()
                    });
                if already_cached {
                    return (0usize, 1usize, None);
                }
                let _permit = match sem_c.acquire().await {
                    Ok(p) => p,
                    Err(_) => {
                        return (
                            0,
                            0,
                            Some(TheaterGalleryDownloadFailure {
                                url,
                                reason: "下载队列已关闭".into(),
                            }),
                        );
                    }
                };
                // Cache-first lookup in shared MediaDiskCache so already-viewed images copy locally
                // with zero duplicate network download.
                let cache_lookup_url = url.clone();
                let cache_for_get = Arc::clone(&disk_cache_c);
                let cached_bytes = tokio::task::spawn_blocking(move || {
                    cache_for_get.get(&cache_lookup_url).map(|entry| entry.bytes)
                })
                .await
                .ok()
                .flatten()
                .filter(|b| Self::detect_image_magic_ext(b).is_some());

                let bytes = if let Some(hit_bytes) = cached_bytes {
                    hit_bytes
                } else {
                    let fetched = match crate::service::performance::asset_updater::fetch_remote_bytes_ssrf_safe(
                        &url,
                        MAX_IMAGE_BYTES,
                        None,
                        None,
                        Some("image/avif,image/webp,image/png,image/jpeg,image/*;q=0.8,*/*;q=0.5"),
                    )
                    .await
                    {
                        Ok(p) => p,
                        Err(e) => {
                            return (
                                0,
                                0,
                                Some(TheaterGalleryDownloadFailure {
                                    url,
                                    reason: e.to_string(),
                                }),
                            );
                        }
                    };
                    if Self::detect_image_magic_ext(&fetched.bytes).is_none() {
                        return (
                            0,
                            0,
                            Some(TheaterGalleryDownloadFailure {
                                url,
                                reason: "远端返回非有效图片内容（可能为防盗链或错误页）".into(),
                            }),
                        );
                    }
                    let put_cache = Arc::clone(&disk_cache_c);
                    let put_url = url.clone();
                    let put_bytes = fetched.bytes.clone();
                    let put_card = Arc::clone(&card_id_c);
                    let _ = tokio::task::spawn_blocking(move || {
                        let _ = put_cache.put(&put_url, &put_bytes, None, Some(&put_card));
                    })
                    .await;
                    fetched.bytes
                };
                let Some(detected_ext) = Self::detect_image_magic_ext(&bytes) else {
                    return (
                        0,
                        0,
                        Some(TheaterGalleryDownloadFailure {
                            url,
                            reason: "远端返回非有效图片内容（可能为防盗链或错误页）".into(),
                        }),
                    );
                };
                let file_name = Self::safe_gallery_filename_from_url(&url, detected_ext);
                let final_path = dir_c.join(&file_name);
                if final_path.is_file() {
                    return (0, 1, None);
                }
                let tmp_path = dir_c.join(format!("{file_name}.{task_idx}.elaina_part"));
                let write_res = tokio::task::spawn_blocking(move || -> std::io::Result<()> {
                    if let Err(err) = std::fs::write(&tmp_path, &bytes) {
                        let _ = std::fs::remove_file(&tmp_path);
                        return Err(err);
                    }
                    if let Err(err) = std::fs::rename(&tmp_path, &final_path) {
                        let _ = std::fs::remove_file(&tmp_path);
                        if final_path.is_file() {
                            return Ok(());
                        }
                        return Err(err);
                    }
                    Ok(())
                })
                .await;
                match write_res {
                    Ok(Ok(())) => (1, 0, None),
                    Ok(Err(e)) => (
                        0,
                        0,
                        Some(TheaterGalleryDownloadFailure {
                            url,
                            reason: format!("写入本地文件失败: {e}"),
                        }),
                    ),
                    Err(e) => (
                        0,
                        0,
                        Some(TheaterGalleryDownloadFailure {
                            url,
                            reason: format!("落盘任务中止: {e}"),
                        }),
                    ),
                }
            });
        }

        let outcomes = futures::future::join_all(tasks).await;
        let mut downloaded = 0usize;
        let mut skipped = 0usize;
        let mut failures = Vec::new();
        for (d, s, fail) in outcomes {
            downloaded += d;
            skipped += s;
            if let Some(f) = fail {
                failures.push(f);
            }
        }
        let failed = failures.len();
        let scan = self.list_card_gallery_files(card_id)?;
        Ok(TheaterGalleryDownloadReport {
            card_id: card_id.to_string(),
            effective_dir: scan.effective_dir.clone(),
            requested,
            downloaded,
            skipped,
            failed,
            failures,
            scan,
        })
    }

    pub fn acquire_audio_lease(&self) -> u64 {
        self.audio_lease.acquire(StageSurface::Theater)
    }

    pub fn release_audio_lease(&self, token: u64) -> bool {
        self.audio_lease.release(StageSurface::Theater, token)
    }

    pub fn delete_card(&self, card_id: &str) -> Result<bool> {
        if card_id == BUILTIN_ELAINA_CARD_ID {
            return Err(AppError::Unsupported(
                "内置主伴侣角色预设不可删除".into(),
            ));
        }
        let (removed, avatar_to_unlink) = {
            let mut catalog = self.lock_catalog();
            let deleted_avatar = catalog
                .cards
                .summary(card_id)
                .and_then(|s| s.avatar_path.clone())
                .map(|p| p.trim().to_string())
                .filter(|p| !p.is_empty());

            let removed = catalog.cards.remove(card_id);
            let avatar_to_unlink = if removed {
                catalog.card_persona_prefs.remove(card_id);
                catalog.card_worldbook_prefs.remove(card_id);
                catalog.card_preset_prefs.remove(card_id);
                catalog.card_render_mode_prefs.remove(card_id);
                catalog.card_consciousness_prefs.remove(card_id);
                catalog.card_universal_status_prefs.remove(card_id);
                catalog.card_world_inference_rules.remove(card_id);
                catalog.card_world_laws.remove(card_id);
                catalog.card_play_mode_prefs.remove(card_id);
                catalog.card_budget_tier_prefs.remove(card_id);
                catalog.card_gallery_dirs.remove(card_id);
                catalog.card_vars.remove(card_id);
                catalog.subscriptions.retain(|s| s.target_id != card_id);
                self.save_single_card(&mut catalog, card_id)?;
                self.save_meta_only(&mut catalog)?;

                deleted_avatar.and_then(|raw_path| {
                    let target = PathBuf::from(&raw_path);
                    let canonical_target = std::fs::canonicalize(&target).ok()?;
                    let still_referenced = catalog.cards.order().iter().any(|other_id| {
                        catalog
                            .cards
                            .summary(other_id)
                            .and_then(|s| s.avatar_path.as_deref())
                            .map(str::trim)
                            .filter(|p| !p.is_empty())
                            .is_some_and(|other_raw| {
                                other_raw == raw_path
                                    || std::fs::canonicalize(other_raw)
                                        .is_ok_and(|other_canon| other_canon == canonical_target)
                            })
                    });
                    (!still_referenced).then_some(canonical_target)
                })
            } else {
                None
            };
            (removed, avatar_to_unlink)
        };

        if removed {
            if let Some(canonical_avatar) = avatar_to_unlink {
                let avatars_dir = self.theater_dir.join("Avatars");
                if let Ok(canonical_avatars_dir) = std::fs::canonicalize(&avatars_dir) {
                    if canonical_avatar.starts_with(&canonical_avatars_dir)
                        && canonical_avatar.is_file()
                    {
                        if let Err(err) = std::fs::remove_file(&canonical_avatar) {
                            tracing::warn!(
                                card_id = %card_id,
                                avatar = %canonical_avatar.display(),
                                "Failed to remove unreferenced avatar after delete_card: {err}"
                            );
                        }
                    }
                }
            }

            let proxy_cache_dir = self.theater_dir.join("proxy_cache");
            if proxy_cache_dir.join("index.db").is_file() {
                let disk_cache = crate::infra::media_disk_cache::MediaDiskCache::new_at(
                    proxy_cache_dir,
                    crate::infra::media_disk_cache::DEFAULT_DESKTOP_MAX_BYTES,
                );
                if let Err(err) = disk_cache.delete_by_card(card_id) {
                    tracing::warn!(
                        card_id = %card_id,
                        "Failed to purge proxy_cache entries after delete_card: {err}"
                    );
                }
            }
        }
        Ok(removed)
    }

    pub fn set_card_persona_pref(
        &self,
        card_id: &str,
        persona_id: Option<String>,
        user_name_override: Option<String>,
        clear: bool,
        apply_to_session_id: Option<&str>,
    ) -> Result<Value> {
        let card_id = card_id.trim();
        if card_id.is_empty() {
            return Err(AppError::Parse(
                "set_card_persona_pref requires non-empty 'cardId'".into(),
            ));
        }
        let mut catalog = self.lock_catalog();
        if !catalog.cards.contains_id(card_id) {
            return Err(AppError::NotFound(format!(
                "Theater card '{card_id}' not found"
            )));
        }

        let norm_persona_id = if clear {
            None
        } else {
            persona_id
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        };
        let norm_name_override = if clear {
            None
        } else {
            user_name_override
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        };

        if let Some(ref pid) = norm_persona_id {
            if pid != PERSONA_CARD_NATIVE_ID
                && !catalog.personas.iter().any(|existing| &existing.id == pid)
            {
                return Err(AppError::NotFound(format!("Persona '{pid}' not found")));
            }
        }

        let should_clear = clear || (norm_persona_id.is_none() && norm_name_override.is_none());
        let (eff_persona_id, eff_name_override) = if should_clear {
            catalog.card_persona_prefs.remove(card_id);
            (None, None)
        } else {
            catalog.card_persona_prefs.insert(
                card_id.to_string(),
                TheaterCardPersonaPref {
                    persona_id: norm_persona_id.clone(),
                    user_name_override: norm_name_override.clone(),
                },
            );
            (norm_persona_id, norm_name_override)
        };

        let mut updated_session: Option<TheaterSession> = None;
        let mut saved_session_id: Option<String> = None;
        if let Some(sid) = apply_to_session_id.map(str::trim).filter(|s| !s.is_empty()) {
            let belongs_to_card = catalog
                .sessions
                .get_cloned(sid)
                .is_some_and(|s| s.card_id == card_id);
            if belongs_to_card {
                if let Some(session) = catalog.sessions.get_mut(sid) {
                    // When cleared, reset to `None` so `resolve_effective_persona` follows
                    // `catalog.default_persona_id` without mutating global default!
                    session.persona_id = eff_persona_id.clone();
                    session.user_name_override = eff_name_override.clone();
                    session.updated_at = Utc::now().to_rfc3339();
                    updated_session = Some(session.clone());
                    saved_session_id = Some(sid.to_string());
                }
            }
        }

        let prefs = catalog.card_persona_prefs.clone();
        if let Some(ref sid) = saved_session_id {
            self.save_session_and_meta(&mut catalog, sid)?;
        } else {
            self.save_meta_only(&mut catalog)?;
        }

        let session_ipc = match updated_session {
            Some(ref s) => serialize_session_for_ipc(s)?,
            None => Value::Null,
        };
        Ok(json!({
            "ok": true,
            "cardId": card_id,
            "personaId": eff_persona_id,
            "userNameOverride": eff_name_override,
            "cardPersonaPrefs": prefs,
            "session": session_ipc,
        }))
    }

    pub fn update_world_inference(&self, session_id: &str, enabled: bool) -> Result<Value> {
        let session_id = session_id.trim();
        if session_id.is_empty() {
            return Err(AppError::Parse(
                "update_world_inference requires non-empty 'sessionId'".into(),
            ));
        }
        let mut catalog = self.lock_catalog();
        let updated = {
            let session = catalog
                .sessions
                .get_mut(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            session.world_inference_enabled = enabled;
            session.updated_at = Utc::now().to_rfc3339();
            session.clone()
        };
        self.save_single_session(&mut catalog, session_id)?;
        drop(catalog);
        if !enabled {
            self.clear_world_suppression_keys(session_id);
        }
        Ok(json!({
            "ok": true,
            "session": serialize_session_for_ipc(&updated)?,
            "worldInferenceEnabled": enabled,
        }))
    }

    pub fn set_card_world_rules(
        &self,
        card_id: &str,
        rules: Vec<WorldCuratedRule>,
    ) -> Result<Value> {
        let card_id = card_id.trim();
        if card_id.is_empty() {
            return Err(AppError::Parse(
                "set_card_world_rules requires non-empty 'cardId'".into(),
            ));
        }
        let mut catalog = self.lock_catalog();
        if !catalog.cards.contains_id(card_id) {
            return Err(AppError::NotFound(format!(
                "Theater card '{card_id}' not found"
            )));
        }
        let sanitized = sanitize_world_curated_rules(rules);
        if sanitized.is_empty() {
            catalog.card_world_inference_rules.remove(card_id);
        } else {
            catalog
                .card_world_inference_rules
                .insert(card_id.to_string(), sanitized.clone());
        }
        let all_rules = catalog.card_world_inference_rules.clone();
        self.save_meta_only(&mut catalog)?;
        Ok(json!({
            "ok": true,
            "cardId": card_id,
            "rules": sanitized,
            "cardWorldInferenceRules": all_rules,
        }))
    }

    #[allow(dead_code)]
    pub(super) fn get_cached_card_world_laws(
        &self,
        card_id: &str,
    ) -> Vec<crate::domain::stage::WorldLawItem> {
        let catalog = self.lock_catalog();
        catalog
            .card_world_laws
            .get(card_id)
            .map(|cache| cache.laws.clone())
            .unwrap_or_default()
    }

    pub(super) fn get_cached_card_world_laws_cache(
        &self,
        card_id: &str,
    ) -> Option<crate::domain::stage::TheaterCardWorldLawsCache> {
        let catalog = self.lock_catalog();
        catalog.card_world_laws.get(card_id).cloned()
    }

    pub fn get_resource_ledger(&self, session_id: &str) -> Result<Value> {
        let session_id = session_id.trim();
        if session_id.is_empty() {
            return Err(AppError::Parse(
                "theater_get_resource_ledger requires non-empty 'session_id'".into(),
            ));
        }
        let mut catalog = self.lock_catalog();
        let session = catalog
            .sessions
            .get(session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        let ancestor_ids: Vec<String> = session
            .path_node_refs(session.active_leaf_id.as_deref())
            .into_iter()
            .map(|n| n.id.clone())
            .collect();
        let summary = match session.resource_ledger.as_ref() {
            Some(journal) => {
                crate::domain::stage::build_resource_ledger_summary(journal, &ancestor_ids)
            }
            None => crate::domain::stage::build_resource_ledger_summary(
                &crate::domain::stage::TheaterResourceLedgerJournal::default(),
                &ancestor_ids,
            ),
        };
        Ok(json!({
            "sessionId": session_id,
            "summary": summary,
        }))
    }

    pub fn apply_ledger_op(
        &self,
        session_id: &str,
        receipt_id: String,
        op: crate::domain::stage::LedgerOp,
        note: String,
    ) -> Result<Value> {
        use std::collections::HashSet;
        use crate::domain::stage::{
            build_resource_ledger_summary, replay_resource_ledger_for_path,
            validate_and_append_ledger_entry, LedgerEntry, TheaterResourceLedgerJournal,
        };

        let session_id = session_id.trim();
        if session_id.is_empty() {
            return Err(AppError::Parse(
                "theater_apply_ledger_op requires non-empty 'session_id'".into(),
            ));
        }
        let receipt_id = receipt_id.trim().to_string();
        if receipt_id.is_empty() {
            return Err(AppError::Parse(
                "theater_apply_ledger_op requires non-empty 'receipt_id'".into(),
            ));
        }

        let mut catalog = self.lock_catalog();
        let outcome = catalog
            .sessions
            .mutate_if_changed(session_id, |session| {
                session.ensure_story_tree();
                let path_nodes = session.path_node_refs(session.active_leaf_id.as_deref());
                let mut ancestor_ids: Vec<String> =
                    path_nodes.iter().map(|n| n.id.clone()).collect();
                let leaf_node_id = path_nodes
                    .last()
                    .map(|n| n.id.clone())
                    .or_else(|| session.active_leaf_id.clone())
                    .unwrap_or_else(|| "__root__".to_string());
                let leaf_revision = path_nodes.last().map(|n| n.content_revision).unwrap_or(0);
                if ancestor_ids.is_empty() {
                    ancestor_ids.push(leaf_node_id.clone());
                }

                let mut candidate: TheaterResourceLedgerJournal =
                    session.resource_ledger.clone().unwrap_or_default();
                let prev_closed_ids: HashSet<String> =
                    replay_resource_ledger_for_path(&candidate, &ancestor_ids)
                        .map(|st| {
                            st.obligations
                                .into_iter()
                                .filter(|ob| ob.status.is_closed())
                                .map(|ob| ob.id.trim().to_ascii_lowercase())
                                .collect()
                        })
                        .unwrap_or_default();

                let entry = LedgerEntry {
                    receipt_id: receipt_id.clone(),
                    node_id: leaf_node_id.clone(),
                    node_revision: leaf_revision,
                    created_at: Utc::now().timestamp().max(0) as u64,
                    op: op.clone(),
                    note: note.clone(),
                };

                match validate_and_append_ledger_entry(&mut candidate, &ancestor_ids, entry) {
                    Ok((next_state, applied_new)) => {
                        if applied_new {
                            session.resource_ledger = Some(candidate.clone());
                            let newly_closed_obligation = next_state.obligations.iter().any(|ob| {
                                ob.status.is_closed()
                                    && !prev_closed_ids
                                        .contains(&ob.id.trim().to_ascii_lowercase())
                            });
                            if newly_closed_obligation && session.mind_journal.is_some() {
                                let _ = universal_state::evaluate_offstage_agendas_on_turn_commit(
                                    session,
                                    &leaf_node_id,
                                );
                            }
                            session.updated_at = Utc::now().to_rfc3339();
                        }
                        let summary = build_resource_ledger_summary(&candidate, &ancestor_ids);
                        (applied_new, Ok((applied_new, summary, session.clone())))
                    }
                    Err(err_msg) => (false, Err(AppError::Parse(err_msg))),
                }
            })
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;

        let (changed, op_res) = outcome;
        let (applied_new, summary, updated_session) = op_res?;
        if changed {
            self.save_single_session(&mut catalog, session_id)?;
        }
        drop(catalog);
        Ok(json!({
            "sessionId": session_id,
            "appliedNew": applied_new,
            "summary": summary,
            "session": serialize_session_for_ipc(&updated_session)?,
        }))
    }

    pub fn set_card_render_mode(
        &self,
        card_id: &str,
        mode: TheaterRenderMode,
    ) -> Result<BTreeMap<String, TheaterRenderMode>> {
        let mut catalog = self.lock_catalog();
        if !catalog.cards.contains_id(card_id) {
            return Err(AppError::NotFound(format!(
                "Theater card '{card_id}' not found"
            )));
        }
        if mode == TheaterRenderMode::Auto {
            catalog.card_render_mode_prefs.remove(card_id);
        } else {
            catalog
                .card_render_mode_prefs
                .insert(card_id.to_string(), mode);
        }
        let prefs = catalog.card_render_mode_prefs.clone();
        self.save_meta_only(&mut catalog)?;
        Ok(prefs)
    }

    pub fn set_card_preset_pref(
        &self,
        card_id: &str,
        preset_id: Option<&str>,
    ) -> Result<BTreeMap<String, String>> {
        let mut catalog = self.lock_catalog();
        if !catalog.cards.contains_id(card_id) {
            return Err(AppError::NotFound(format!(
                "Theater card '{card_id}' not found"
            )));
        }
        let normalized = preset_id.map(str::trim).filter(|s| !s.is_empty());
        if let Some(pid) = normalized {
            if !catalog.presets.iter().any(|p| p.id == pid) {
                return Err(AppError::NotFound(format!(
                    "Theater preset '{pid}' not found"
                )));
            }
            catalog
                .card_preset_prefs
                .insert(card_id.to_string(), pid.to_string());
        } else {
            catalog.card_preset_prefs.remove(card_id);
        }
        let prefs = catalog.card_preset_prefs.clone();
        self.save_meta_only(&mut catalog)?;
        Ok(prefs)
    }

    pub fn set_typography_guide(&self, enabled: bool) -> Result<bool> {
        let mut catalog = self.lock_catalog();
        catalog.inject_typography_guide = enabled;
        self.save_meta_only(&mut catalog)?;
        Ok(enabled)
    }

    pub fn create_session(
        &self,
        card_id: &str,
        custom_title: Option<&str>,
        greeting_index: Option<usize>,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let card = catalog
            .cards
            .get_cloned(card_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater card '{card_id}' not found")))?;

        let now = Utc::now().to_rfc3339();
        let session_id = new_protocol_id("theater");
        let has_alt_greetings = card.alternate_greetings.iter().any(|s| !s.trim().is_empty());
        let (effective_greeting_idx, raw_greeting) = match greeting_index {
            Some(idx) if idx > 0 => match card
                .alternate_greetings
                .get(idx - 1)
                .filter(|s| !s.trim().is_empty())
            {
                Some(alt) => (idx, alt.as_str()),
                None => (0usize, card.first_mes.as_str()),
            },
            _ => (0usize, card.first_mes.as_str()),
        };

        let title = custom_title
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| {
                if has_alt_greetings {
                    format!("{} · 开场白 {}", card.name, effective_greeting_idx + 1)
                } else {
                    format!("{} · 冒险谭新篇", card.name)
                }
            });

        let (inherited_persona_id, inherited_name_override) = resolve_initial_session_persona(
            &catalog,
            &card,
            None,
            (!raw_greeting.trim().is_empty()).then_some(raw_greeting),
        );

        let active_persona = resolve_persona_for_ids(
            &catalog,
            inherited_persona_id.as_deref(),
            inherited_name_override.as_deref(),
        );
        let init_stat_data =
            extract_init_stat_data_with_macros(&card.lorebook, &card.name, &active_persona.name);
        let mut init_local_vars = BTreeMap::new();
        let initial_global_vars_snapshot = catalog.global_vars.clone();
        let card_vars_snapshot = catalog.card_vars.get(&card.id).cloned();
        let mut turns = Vec::new();
        if !raw_greeting.trim().is_empty() {
            let (expanded_greeting, cleaned_greeting, opening_speech) =
                expand_opening_greeting_stateful_with_card_vars(
                    raw_greeting,
                    &card,
                    &active_persona.name,
                    &session_id,
                    init_stat_data.as_ref(),
                    &mut init_local_vars,
                    card_vars_snapshot.as_ref(),
                    &mut catalog.global_vars,
                );
            let voice_lang = card
                .voice_binding
                .as_ref()
                .map(|b| b.language.clone())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "ja".into());
            turns.push(TheaterTurn {
                id: new_protocol_id("turn"),
                role: "stage".into(),
                user_input: None,
                user_attachments: Vec::new(),
                beats: vec![StageBeat {
                    schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                    sequence: 1,
                    surface: StageSurface::Theater,
                    speaker_id: card.name.clone(),
                    display_text: cleaned_greeting,
                    speech_text: opening_speech,
                    speech_language: voice_lang,
                    emotion: "gentle".into(),
                    motion: "none".into(),
                    posture: None,
                    pause_after_ms: 300,
                    presence_level: PresenceLevel::L3Dialogue,
                    camera: Some(crate::domain::stage::CameraCue::FocusSpeaker),
                    scene_directive: None,
                    final_beat: true,
                }],
                suggested_actions: Vec::new(),
                background_path: None,
                cg_path: None,
                cg_prompt: None,
                inline_illustrations: Vec::new(),
                thinking_text: None,
                metrics: None,
                stat_data: init_stat_data,
                raw_output: Some(expanded_greeting),
                extra: serde_json::Map::new(),
                created_at: now.clone(),
            });
        }
        let global_vars_changed = catalog.global_vars != initial_global_vars_snapshot;

        let inherited_worldbook_ids: Vec<String> = catalog
            .card_worldbook_prefs
            .get(&card.id)
            .map(|ids| {
                ids.iter()
                    .filter(|id| catalog.worldbooks.iter().any(|wb| &wb.id == *id))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        // Inherit card-bound preset preference when valid; otherwise ordinary sessions follow
        // the global active preset (`preset_id: None`) and the native Elaina companion card
        // defaults to the NDJSON visual-novel director preset.
        let bound_preset_id = catalog
            .card_preset_prefs
            .get(&card.id)
            .filter(|pid| catalog.presets.iter().any(|p| &p.id == *pid))
            .cloned();
        let default_preset_id = bound_preset_id.or_else(|| {
            if card.id == BUILTIN_ELAINA_CARD_ID {
                Some(BUILTIN_PRESET_DIRECTOR_ID.to_string())
            } else {
                None
            }
        });
        let inherited_play_mode = catalog
            .card_play_mode_prefs
            .get(&card.id)
            .copied()
            .unwrap_or(TheaterPlayMode::Original);
        let inherited_budget_tier = catalog
            .card_budget_tier_prefs
            .get(&card.id)
            .copied()
            .unwrap_or_else(|| inherited_play_mode.recommended_budget_tier());
        let (
            inherited_persona_analyzer_enabled,
            inherited_persona_analyzer_config,
            inherited_world_inference_enabled,
        ) = if let Some(pref) = catalog.card_consciousness_prefs.get(&card.id).cloned() {
            (
                pref.enabled,
                pref.config.or_else(|| card.ruby_analyzer_config.clone()),
                inherited_play_mode != TheaterPlayMode::Original,
            )
        } else if inherited_play_mode != TheaterPlayMode::Original {
            let mut four_cfg = crate::domain::stage::living_mind_four_persona_analyzer_config();
            let cycle = inherited_play_mode.default_consciousness_cycle();
            four_cfg.cycle_length = cycle;
            for t in &mut four_cfg.tasks {
                t.cycle_positions = vec![cycle];
                t.manual_only = false;
            }
            (true, Some(four_cfg), true)
        } else {
            (
                card.ruby_analyzer_config
                    .as_ref()
                    .is_some_and(|cfg| cfg.enabled_by_default || !cfg.tasks.is_empty()),
                card.ruby_analyzer_config.clone(),
                false,
            )
        };
        let mut session = TheaterSession {
            id: session_id,
            title,
            card_id: card.id.clone(),
            greeting_index: if has_alt_greetings {
                Some(effective_greeting_idx)
            } else {
                None
            },
            memory_scope: card.memory_scope,
            flowback_opt_in: false,
            current_scene_tag: Some("opening_scene".into()),
            current_lighting: Some("warm_dusk".into()),
            current_bgm_mood: Some("gentle_ambient".into()),
            current_background_path: None,
            turns,
            story_nodes: Vec::new(),
            active_leaf_id: None,
            preset_id: default_preset_id,
            persona_id: inherited_persona_id,
            user_name_override: inherited_name_override,
            author_note: String::new(),
            author_note_depth: default_author_note_depth(),
            author_note_role: PromptRole::System,
            scene_constraints: Vec::new(),
            story_summary: String::new(),
            branch_summaries: BTreeMap::new(),
            chronicles: Vec::new(),
            memory_tables: Vec::new(),
            memory_table_enabled: false,
            memory_table_auto_extract: true,
            memory_table_update_mode: TheaterMemoryTableUpdateMode::Sidecar,
            compaction: TheaterCompactionSettings::default(),
            stream_output: true,
            drawing: TheaterDrawingConfig::default(),
            provider_override: None,
            model_override: None,
            worldbook_ids: inherited_worldbook_ids,
            variables: init_local_vars.clone(),
            chat_metadata: serde_json::Map::new(),
            hidden_turn_ids: Vec::new(),
            history_window_anchor_node_id: None,
            branch_history_window_anchors: BTreeMap::new(),
            persona_analyzer_enabled: inherited_persona_analyzer_enabled,
            persona_analyzer_config: inherited_persona_analyzer_config,
            branch_persona_dossiers: BTreeMap::new(),
            mind_journal: None,
            resource_ledger: None,
            universal_status_config: catalog.card_universal_status_prefs.get(&card.id).cloned(),
            branch_universal_states: BTreeMap::new(),
            world_inference_enabled: inherited_world_inference_enabled,
            play_mode: inherited_play_mode,
            budget_tier: inherited_budget_tier,
            guest_card_ids: Vec::new(),
            speaker_voice_map: BTreeMap::new(),
            prompt_injections: Vec::new(),
            last_prompt_trace: None,
            updated_at: now,
        };
        session.ensure_story_tree();
        if let Some(root) = session.story_nodes.first_mut() {
            root.variables = Some(init_local_vars);
        }
        let new_session_id = session.id.clone();
        catalog.sessions.insert_front(session.clone(), Some(&card));
        if global_vars_changed {
            self.save_session_and_meta(&mut catalog, &new_session_id)?;
        } else {
            self.save_single_session(&mut catalog, &new_session_id)?;
        }
        Ok(session)
    }

    pub fn delete_session(&self, session_id: &str) -> Result<bool> {
        let mut catalog = self.lock_catalog();
        let removed = catalog.sessions.remove(session_id);
        if removed {
            if let Ok(mut cache) = self.session_summary_cache.lock() {
                cache.remove(session_id);
            }
            self.clear_world_suppression_keys(session_id);
            self.save_single_session(&mut catalog, session_id)?;
        }
        Ok(removed)
    }

    pub fn update_session_settings(
        &self,
        session_id: &str,
        memory_scope: Option<MemoryScope>,
        flowback_opt_in: Option<bool>,
        preset_id: Option<Option<String>>,
        worldbook_ids: Option<Vec<String>>,
        provider_override: Option<Option<String>>,
        model_override: Option<Option<String>>,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let valid_preset_ids: Vec<String> = catalog.presets.iter().map(|p| p.id.clone()).collect();
        let valid_wb_ids: Vec<String> = catalog.worldbooks.iter().map(|w| w.id.clone()).collect();
        let (updated, remember_worldbooks) = catalog
            .sessions
            .try_mutate(session_id, |session| -> Result<(TheaterSession, Option<(String, Vec<String>)>)> {
                if let Some(scope) = memory_scope {
                    if scope == MemoryScope::CompanionShared
                        && session.card_id != BUILTIN_ELAINA_CARD_ID
                    {
                        return Err(AppError::PermissionDenied(
                            "外部导入角色卡受记忆防火墙保护，仅主伴侣角色支持共享记忆。".into(),
                        ));
                    }
                    session.memory_scope = scope;
                    if scope == MemoryScope::Isolated {
                        session.flowback_opt_in = false;
                    }
                }
                if let Some(opt_in) = flowback_opt_in {
                    if opt_in && session.memory_scope != MemoryScope::CompanionShared {
                        return Err(AppError::PermissionDenied(
                            "请先开启与主伴侣共享记忆，才能允许剧情回流到主记忆。".into(),
                        ));
                    }
                    session.flowback_opt_in = opt_in;
                }
                if let Some(pid_opt) = preset_id {
                    match pid_opt {
                        Some(pid) if !pid.trim().is_empty() => {
                            let trimmed = pid.trim().to_string();
                            if !valid_preset_ids.iter().any(|existing| existing == &trimmed) {
                                return Err(AppError::NotFound(format!(
                                    "Preset '{trimmed}' not found"
                                )));
                            }
                            session.preset_id = Some(trimmed);
                        }
                        _ => {
                            session.preset_id = None;
                        }
                    }
                }
                let mut remember_worldbooks: Option<(String, Vec<String>)> = None;
                if let Some(wb_ids) = worldbook_ids {
                    let cleaned: Vec<String> = wb_ids
                        .into_iter()
                        .filter(|id| valid_wb_ids.iter().any(|existing| existing == id))
                        .collect();
                    if session.worldbook_ids != cleaned {
                        invalidate_session_catgod_oracle_ledger(session);
                    }
                    session.worldbook_ids = cleaned.clone();
                    remember_worldbooks = Some((session.card_id.clone(), cleaned));
                }
                if let Some(prov_opt) = provider_override {
                    session.provider_override = prov_opt
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty());
                }
                if let Some(mod_opt) = model_override {
                    session.model_override = mod_opt
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty());
                }
                session.updated_at = Utc::now().to_rfc3339();
                Ok((session.clone(), remember_worldbooks))
            })?
            .ok_or_else(|| {
                AppError::NotFound(format!("Theater session '{session_id}' not found"))
            })?;
        let meta_changed = if let Some((cid, wbs)) = remember_worldbooks {
            if wbs.is_empty() {
                catalog.card_worldbook_prefs.remove(&cid);
            } else {
                catalog.card_worldbook_prefs.insert(cid, wbs);
            }
            true
        } else {
            false
        };
        if meta_changed {
            self.save_session_and_meta(&mut catalog, session_id)?;
        } else {
            self.save_single_session(&mut catalog, session_id)?;
        }
        Ok(updated)
    }

    /// Unified Phase 5.1A play-mode & token-budget-tier update.
    ///
    /// - Persists per-card inheritance preferences (`card_play_mode_prefs` / `card_budget_tier_prefs`)
    ///   so new sessions on the same card inherit the user's chosen play mode & budget tier while
    ///   leaving all other existing sessions untouched.
    /// - When `play_mode` is explicitly provided:
    ///   - `Original`: disables `world_inference_enabled` & `persona_analyzer_enabled`.
    ///   - `Immersive` (recommended): enables `world_inference_enabled` & four-part consciousness
    ///     (4-turn cycle, preserving existing provider/model overrides) and selects `Standard` (256K)
    ///     unless an explicit `budget_tier` is also supplied.
    ///   - `DeepSim`: enables `world_inference_enabled` & four-part consciousness (2-turn cycle)
    ///     and selects `Deep` (512K–1M) unless an explicit `budget_tier` is also supplied.
    pub fn update_session_play_mode_and_budget(
        &self,
        session_id: &str,
        play_mode: Option<TheaterPlayMode>,
        budget_tier: Option<TheaterBudgetTier>,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let card_ruby_cfg = catalog
            .sessions
            .summary(session_id)
            .map(|s| s.card_id.clone())
            .and_then(|cid| catalog.cards.get(&cid).and_then(|c| c.ruby_analyzer_config.clone()));
        let is_card_ruby_cfg = |cfg: &crate::domain::stage::TheaterPersonaAnalyzerConfig| -> bool {
            let tpl = cfg
                .template_id
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .to_ascii_lowercase();
            let is_builtin_tpl = matches!(
                tpl.as_str(),
                "living_mind_four" | "living_mind_deep" | "living_mind_lite" | "universal"
            );
            !is_builtin_tpl
                && (tpl == "ruby"
                    || cfg.tasks.iter().any(|t| !t.prompt_key.trim().is_empty())
                    || !cfg.source_label.trim().is_empty())
        };
        let (card_id, eff_mode, eff_tier, consciousness_pref, updated) = catalog
            .sessions
            .try_mutate(session_id, |session| -> Result<_> {
                let mut mode_changed = false;
                let mut next_consciousness_pref: Option<TheaterCardConsciousnessPref> = None;
                let active_is_ruby = session
                    .persona_analyzer_config
                    .as_ref()
                    .is_some_and(&is_card_ruby_cfg);
                if let Some(mode) = play_mode {
                    session.play_mode = mode;
                    mode_changed = true;
                    match mode {
                        TheaterPlayMode::Original => {
                            session.world_inference_enabled = false;
                            if active_is_ruby {
                                // Preserve card-native RUBY analyzer state on Original mode.
                                let keep_enabled = card_ruby_cfg
                                    .as_ref()
                                    .is_some_and(|c| c.enabled_by_default || !c.tasks.is_empty());
                                session.persona_analyzer_enabled = keep_enabled;
                                next_consciousness_pref = Some(TheaterCardConsciousnessPref {
                                    enabled: keep_enabled,
                                    config: session.persona_analyzer_config.clone(),
                                });
                            } else {
                                session.persona_analyzer_enabled = false;
                                next_consciousness_pref = Some(TheaterCardConsciousnessPref {
                                    enabled: false,
                                    config: session.persona_analyzer_config.clone(),
                                });
                            }
                        }
                        TheaterPlayMode::Immersive | TheaterPlayMode::DeepSim => {
                            session.world_inference_enabled = true;
                            session.persona_analyzer_enabled = true;
                            if active_is_ruby {
                                // Never wipe card-native RUBY tasks (which often power embedded HTML widgets);
                                // keep the RUBY config intact while activating World Details + target budget tier.
                                next_consciousness_pref = Some(TheaterCardConsciousnessPref {
                                    enabled: true,
                                    config: session.persona_analyzer_config.clone(),
                                });
                            } else {
                                let prev_provider = session
                                    .persona_analyzer_config
                                    .as_ref()
                                    .and_then(|c| c.provider_override.clone());
                                let prev_model = session
                                    .persona_analyzer_config
                                    .as_ref()
                                    .and_then(|c| c.model_override.clone());
                                let mut cfg =
                                    crate::domain::stage::living_mind_four_persona_analyzer_config();
                                cfg.provider_override = prev_provider;
                                cfg.model_override = prev_model;
                                let cycle = mode.default_consciousness_cycle();
                                cfg.cycle_length = cycle;
                                for t in &mut cfg.tasks {
                                    t.cycle_positions = vec![cycle];
                                    t.manual_only = false;
                                }
                                session.persona_analyzer_config = Some(cfg.clone());
                                next_consciousness_pref = Some(TheaterCardConsciousnessPref {
                                    enabled: true,
                                    config: Some(cfg),
                                });
                            }
                        }
                    }
                    if budget_tier.is_none() {
                        session.budget_tier = mode.recommended_budget_tier();
                    }
                }
                if let Some(tier) = budget_tier {
                    session.budget_tier = tier;
                }
                session.updated_at = Utc::now().to_rfc3339();
                Ok((
                    session.card_id.clone(),
                    mode_changed.then_some(session.play_mode),
                    Some(session.budget_tier),
                    next_consciousness_pref,
                    session.clone(),
                ))
            })?
            .ok_or_else(|| {
                AppError::NotFound(format!("Theater session '{session_id}' not found"))
            })?;

        if let Some(mode) = eff_mode {
            catalog.card_play_mode_prefs.insert(card_id.clone(), mode);
        }
        if let Some(tier) = eff_tier {
            catalog.card_budget_tier_prefs.insert(card_id.clone(), tier);
        }
        if let Some(pref) = consciousness_pref {
            catalog.card_consciousness_prefs.insert(card_id, pref);
        }
        self.save_session_and_meta(&mut catalog, session_id)?;
        Ok(updated)
    }

    pub fn rename_session(&self, session_id: &str, new_title: &str) -> Result<TheaterSession> {
        let trimmed = new_title.trim();
        if trimmed.is_empty() {
            return Err(AppError::Parse("篇章标题不能为空".into()));
        }
        let mut catalog = self.lock_catalog();
        let session = catalog
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        session.title = trimmed.chars().take(80).collect();
        session.updated_at = Utc::now().to_rfc3339();
        let updated = session.clone();
        self.save_single_session(&mut catalog, session_id)?;
        Ok(updated)
    }

    pub fn update_session_narrative_meta(
        &self,
        session_id: &str,
        persona_id: Option<Option<String>>,
        user_name_override: Option<Option<String>>,
        author_note: Option<String>,
        author_note_depth: Option<usize>,
        author_note_role: Option<PromptRole>,
        story_summary: Option<String>,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let valid_persona_ids: Vec<String> = catalog.personas.iter().map(|p| p.id.clone()).collect();
        let should_remember_card_pref = persona_id.is_some() || user_name_override.is_some();
        let (card_id, updated) = catalog
            .sessions
            .try_mutate(session_id, |session| -> Result<(String, TheaterSession)> {
                if let Some(pid_opt) = persona_id {
                    match pid_opt {
                        Some(pid) if !pid.trim().is_empty() => {
                            let trimmed = pid.trim().to_string();
                            if trimmed != PERSONA_CARD_NATIVE_ID
                                && !valid_persona_ids.iter().any(|existing| existing == &trimmed)
                            {
                                return Err(AppError::NotFound(format!(
                                    "Persona '{trimmed}' not found"
                                )));
                            }
                            session.persona_id = Some(trimmed);
                        }
                        _ => {
                            session.persona_id = None;
                        }
                    }
                }
                if let Some(name_opt) = user_name_override {
                    session.user_name_override = name_opt
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty());
                }
                if let Some(note) = author_note {
                    session.author_note = note;
                }
                if let Some(depth) = author_note_depth {
                    session.author_note_depth = depth.min(24);
                }
                if let Some(role) = author_note_role {
                    session.author_note_role = role;
                }
                if let Some(summary) = story_summary {
                    session.ensure_story_tree();
                    session.set_branch_story_summary(summary);
                }
                session.updated_at = Utc::now().to_rfc3339();
                Ok((session.card_id.clone(), session.clone()))
            })?
            .ok_or_else(|| {
                AppError::NotFound(format!("Theater session '{session_id}' not found"))
            })?;
        if should_remember_card_pref {
            if updated.persona_id.is_none() && updated.user_name_override.is_none() {
                catalog.card_persona_prefs.remove(&card_id);
            } else {
                catalog.card_persona_prefs.insert(
                    card_id,
                    TheaterCardPersonaPref {
                        persona_id: updated.persona_id.clone(),
                        user_name_override: updated.user_name_override.clone(),
                    },
                );
            }
            self.save_session_and_meta(&mut catalog, session_id)?;
        } else {
            self.save_single_session(&mut catalog, session_id)?;
        }
        Ok(updated)
    }

    /// Update player-pinned hard scene constraints (`<= 8` sanitized items, `<= 160` chars each)
    /// injected with highest priority into `@D1` across all presets.
    pub fn update_session_scene_constraints(
        &self,
        session_id: &str,
        constraints: Vec<String>,
    ) -> Result<TheaterSession> {
        let sanitized = crate::domain::stage::sanitize_scene_constraints(&constraints);
        let mut catalog = self.lock_catalog();
        let updated = catalog
            .sessions
            .try_mutate(session_id, |session| -> Result<TheaterSession> {
                session.scene_constraints = sanitized.clone();
                session.updated_at = Utc::now().to_rfc3339();
                Ok(session.clone())
            })?
            .ok_or_else(|| {
                AppError::NotFound(format!("Theater session '{session_id}' not found"))
            })?;
        self.save_single_session(&mut catalog, session_id)?;
        Ok(updated)
    }

    pub fn update_session_compaction(
        &self,
        session_id: &str,
        mut compaction: TheaterCompactionSettings,
    ) -> Result<TheaterSession> {
        compaction.keep_recent_status_turns = compaction.keep_recent_status_turns.min(12);
        compaction.keep_recent_raw_chapters = compaction.keep_recent_raw_chapters.clamp(2, 40);
        compaction.archive_batch_size = compaction.archive_batch_size.clamp(3, 50);
        compaction.auto_consolidate_threshold = compaction.auto_consolidate_threshold.clamp(2, 20);
        compaction.summary_provider = compaction
            .summary_provider
            .and_then(|s| {
                let t = s.trim().to_string();
                (!t.is_empty()).then_some(t)
            });
        compaction.summary_model = compaction
            .summary_model
            .and_then(|s| {
                let t = s.trim().to_string();
                (!t.is_empty()).then_some(t)
            });
        compaction.custom_summary_prompt = compaction
            .custom_summary_prompt
            .and_then(|s| {
                let t = s.trim().to_string();
                (!t.is_empty()).then_some(t)
            });
        let mut catalog = self.lock_catalog();
        let session = catalog
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        session.compaction = compaction;
        session.updated_at = Utc::now().to_rfc3339();
        let updated = session.clone();
        self.save_single_session(&mut catalog, session_id)?;
        Ok(updated)
    }

    pub fn update_session_stream_output(
        &self,
        session_id: &str,
        stream_output: bool,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let session = catalog
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        session.stream_output = stream_output;
        session.updated_at = Utc::now().to_rfc3339();
        let updated = session.clone();
        self.save_single_session(&mut catalog, session_id)?;
        Ok(updated)
    }

    pub fn update_session_drawing(
        &self,
        session_id: &str,
        mut drawing: TheaterDrawingConfig,
    ) -> Result<TheaterSession> {
        drawing.provider = drawing
            .provider
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        drawing.model = drawing
            .model
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        drawing.size = drawing
            .size
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        drawing.quality = drawing
            .quality
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        drawing.style_prefix = drawing.style_prefix.trim().chars().take(600).collect();
        drawing.distill_provider = drawing
            .distill_provider
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        drawing.distill_model = drawing
            .distill_model
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        drawing.visual_dna_map = drawing
            .visual_dna_map
            .into_iter()
            .filter_map(|(k, v)| {
                let name: String = k.trim().chars().take(64).collect();
                let dna: String = v.trim().chars().take(500).collect();
                if name.is_empty() || dna.is_empty() {
                    None
                } else {
                    Some((name, dna))
                }
            })
            .take(32)
            .collect();

        let mut catalog = self.lock_catalog();
        let session = catalog
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| AppError::NotFound(format!("Theater session '{session_id}' not found")))?;
        session.drawing = drawing;
        session.updated_at = Utc::now().to_rfc3339();
        let updated = session.clone();
        self.save_single_session(&mut catalog, session_id)?;
        Ok(updated)
    }

    /// Persist user-uploaded image attachments (`data:image/(png|jpeg|jpg|webp|gif);base64,...`)
    /// to `Data/Theater/Attachments/<safe_session_id>/<id>.<ext>` and return portable relative paths.
    pub fn save_turn_attachments(
        &self,
        session_id: &str,
        data_urls: &[String],
    ) -> Result<Vec<String>> {
        const MAX_ATTACHMENTS: usize = 4;
        const MAX_ATTACHMENT_BYTES: usize = 8 * 1024 * 1024;
        const MAX_B64_CHARS: usize = (MAX_ATTACHMENT_BYTES * 4 / 3) + 64;

        let non_empty: Vec<&str> = data_urls
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect();
        if non_empty.is_empty() {
            return Ok(Vec::new());
        }
        if non_empty.len() > MAX_ATTACHMENTS {
            return Err(AppError::Parse(format!(
                "单轮最多上传 {MAX_ATTACHMENTS} 张图片附件（当前提交了 {} 张）",
                non_empty.len()
            )));
        }

        let safe_session_slug = safe_entity_filename(session_id);
        let safe_session_dir = safe_session_slug
            .strip_suffix(".json")
            .unwrap_or(&safe_session_slug);
        let target_dir = self
            .theater_dir
            .join("Attachments")
            .join(safe_session_dir);
        std::fs::create_dir_all(&target_dir)?;

        let mut saved_paths = Vec::with_capacity(non_empty.len());
        for (idx, raw_url) in non_empty.into_iter().enumerate() {
            let Some((header, b64_raw)) = raw_url.split_once(";base64,") else {
                return Err(AppError::Parse(format!(
                    "第 {} 张附件格式无效：仅支持 data:image/(png|jpeg|jpg|webp|gif);base64,... 格式",
                    idx + 1
                )));
            };
            let header_lower = header.trim().to_ascii_lowercase();
            let declared_ext = match header_lower.as_str() {
                "data:image/png" => "png",
                "data:image/jpeg" | "data:image/jpg" => "jpg",
                "data:image/webp" => "webp",
                "data:image/gif" => "gif",
                _ => {
                    return Err(AppError::Parse(format!(
                        "第 {} 张附件类型不支持：仅允许 PNG/JPEG/WebP/GIF 图片",
                        idx + 1
                    )));
                }
            };
            let b64_clean: String = b64_raw.chars().filter(|c| !c.is_ascii_whitespace()).collect();
            if b64_clean.is_empty() {
                return Err(AppError::Parse(format!("第 {} 张附件内容为空", idx + 1)));
            }
            if b64_clean.len() > MAX_B64_CHARS {
                return Err(AppError::Parse(format!(
                    "第 {} 张附件超出单张 8 MiB 体积限制",
                    idx + 1
                )));
            }
            let decoded = base64::engine::general_purpose::STANDARD
                .decode(&b64_clean)
                .map_err(|e| {
                    AppError::Parse(format!("第 {} 张附件 Base64 解码失败: {e}", idx + 1))
                })?;
            if decoded.is_empty() || decoded.len() > MAX_ATTACHMENT_BYTES {
                return Err(AppError::Parse(format!(
                    "第 {} 张附件体积无效（单张上限 8 MiB）",
                    idx + 1
                )));
            }
            let ext = match Self::detect_image_magic_ext(&decoded) {
                Some(detected @ ("png" | "jpg" | "webp" | "gif")) => detected,
                _ => {
                    return Err(AppError::Parse(format!(
                        "第 {} 张附件不是有效的 PNG/JPEG/WebP/GIF 图片文件",
                        idx + 1
                    )));
                }
            };
            let _ = declared_ext;
            let file_name = format!("{}.{ext}", new_protocol_id("att"));
            let disk_path = target_dir.join(&file_name);
            std::fs::write(&disk_path, &decoded)?;
            saved_paths.push(format!(
                "Data/Theater/Attachments/{safe_session_dir}/{file_name}"
            ));
        }

        Ok(saved_paths)
    }

    /// Path-traversal-safe loader that reads a persisted attachment under
    /// `Data/Theater/Attachments/` and re-encodes it into a `data:image/...;base64,...` URL.
    pub fn load_attachment_data_url(&self, rel_path: &str) -> Option<String> {
        const MAX_ATTACHMENT_BYTES: u64 = 8 * 1024 * 1024;

        let normalized = rel_path.trim().replace('\\', "/");
        let trimmed = normalized.trim_start_matches('/');
        if trimmed.is_empty()
            || trimmed.contains("..")
            || trimmed.contains('\0')
            || trimmed.contains(':')
        {
            return None;
        }
        let sub_path = trimmed
            .strip_prefix("Data/Theater/Attachments/")
            .or_else(|| trimmed.strip_prefix("Attachments/"))?;
        if sub_path.is_empty() || sub_path.starts_with('/') {
            return None;
        }

        let attachments_root = self.theater_dir.join("Attachments");
        let canon_root = std::fs::canonicalize(&attachments_root).ok()?;
        let candidate = canon_root.join(sub_path);
        let canon_file = std::fs::canonicalize(&candidate).ok()?;
        if !canon_file.starts_with(&canon_root) || !canon_file.is_file() {
            return None;
        }

        let meta = std::fs::metadata(&canon_file).ok()?;
        if meta.len() == 0 || meta.len() > MAX_ATTACHMENT_BYTES {
            return None;
        }
        let bytes = std::fs::read(&canon_file).ok()?;
        let mime = match Self::detect_image_magic_ext(&bytes) {
            Some("png") => "image/png",
            Some("jpg") => "image/jpeg",
            Some("webp") => "image/webp",
            Some("gif") => "image/gif",
            _ => match canon_file
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase())
                .as_deref()
            {
                Some("png") => "image/png",
                Some("jpg") | Some("jpeg") => "image/jpeg",
                Some("webp") => "image/webp",
                Some("gif") => "image/gif",
                _ => return None,
            },
        };
        let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
        Some(format!("data:{mime};base64,{b64}"))
    }

    /// Attach persisted relative image paths to an existing story node and rebuild active turns.
    #[allow(dead_code)]
    pub fn set_turn_attachments_on_node(
        &self,
        session_id: &str,
        node_id: &str,
        rel_paths: Vec<String>,
    ) -> Result<()> {
        let mut catalog = self.lock_catalog();
        catalog
            .sessions
            .try_mutate(session_id, |session| -> Result<()> {
                session.ensure_story_tree();
                let node = session
                    .story_nodes
                    .iter_mut()
                    .find(|n| n.id == node_id)
                    .ok_or_else(|| {
                        AppError::NotFound(format!(
                            "Story node '{node_id}' not found in session '{session_id}'"
                        ))
                    })?;
                node.user_attachments = rel_paths;
                session.rebuild_active_turns();
                session.updated_at = Utc::now().to_rfc3339();
                Ok(())
            })?
            .ok_or_else(|| {
                AppError::NotFound(format!("Theater session '{session_id}' not found"))
            })?;
        self.save_single_session(&mut catalog, session_id)?;
        Ok(())
    }

    /// Update multi-character guest cast (`guest_card_ids`, max 3, excluding primary card &
    /// nonexistent cards) and/or multi-speaker voice map (`speaker_voice_map`).
    pub fn update_session_cast(
        &self,
        session_id: &str,
        guest_card_ids: Option<Vec<String>>,
        speaker_voice_map: Option<BTreeMap<String, String>>,
    ) -> Result<TheaterSession> {
        const MAX_GUEST_CARDS: usize = 3;
        const MAX_VOICE_MAP_ENTRIES: usize = 64;

        let mut catalog = self.lock_catalog();
        let valid_card_ids: std::collections::HashSet<String> =
            catalog.cards.order().iter().cloned().collect();
        let session = catalog
            .sessions
            .get_mut(session_id)
            .ok_or_else(|| {
                AppError::NotFound(format!("Theater session '{session_id}' not found"))
            })?;

        if let Some(ids) = guest_card_ids {
            let primary_id = session.card_id.clone();
            let mut seen = std::collections::HashSet::new();
            let mut filtered = Vec::new();
            for raw in ids {
                let id = raw.trim().to_string();
                if id.is_empty()
                    || id == primary_id
                    || !valid_card_ids.contains(&id)
                    || !seen.insert(id.clone())
                {
                    continue;
                }
                filtered.push(id);
                if filtered.len() >= MAX_GUEST_CARDS {
                    break;
                }
            }
            session.guest_card_ids = filtered;
        }

        if let Some(voice_map) = speaker_voice_map {
            session.speaker_voice_map = voice_map
                .into_iter()
                .filter_map(|(k, v)| {
                    let speaker: String = k.trim().chars().take(64).collect();
                    let voice_id: String = v.trim().chars().take(128).collect();
                    if speaker.is_empty() || voice_id.is_empty() {
                        None
                    } else {
                        Some((speaker, voice_id))
                    }
                })
                .take(MAX_VOICE_MAP_ENTRIES)
                .collect();
        }

        session.updated_at = Utc::now().to_rfc3339();
        let updated = session.clone();
        self.save_single_session(&mut catalog, session_id)?;
        Ok(updated)
    }

    pub fn update_chronicle(
        &self,
        session_id: &str,
        chronicle_id: &str,
        title: Option<String>,
        content: Option<String>,
        hide_covered_turns: Option<bool>,
        enabled: Option<bool>,
    ) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let updated = catalog
            .sessions
            .try_mutate(session_id, |session| -> Result<TheaterSession> {
                let entry = session
                    .chronicles
                    .iter_mut()
                    .find(|c| c.id == chronicle_id)
                    .ok_or_else(|| {
                        AppError::NotFound(format!("Chronicle '{chronicle_id}' not found"))
                    })?;
                if let Some(t) = title {
                    let trimmed = t.trim();
                    if !trimmed.is_empty() {
                        entry.title = trimmed.to_string();
                    }
                }
                if let Some(c) = content {
                    entry.content = c.trim().to_string();
                }
                if let Some(h) = hide_covered_turns {
                    entry.hide_covered_turns = h;
                }
                if let Some(e) = enabled {
                    entry.enabled = e;
                }
                session.updated_at = Utc::now().to_rfc3339();
                Ok(session.clone())
            })?
            .ok_or_else(|| {
                AppError::NotFound(format!("Theater session '{session_id}' not found"))
            })?;
        self.save_single_session(&mut catalog, session_id)?;
        Ok(updated)
    }

    pub fn delete_chronicle(&self, session_id: &str, chronicle_id: &str) -> Result<TheaterSession> {
        let mut catalog = self.lock_catalog();
        let updated = catalog
            .sessions
            .try_mutate(session_id, |session| -> Result<TheaterSession> {
                let before = session.chronicles.len();
                session.chronicles.retain(|c| c.id != chronicle_id);
                if session.chronicles.len() == before {
                    return Err(AppError::NotFound(format!(
                        "Chronicle '{chronicle_id}' not found"
                    )));
                }
                session.updated_at = Utc::now().to_rfc3339();
                Ok(session.clone())
            })?
            .ok_or_else(|| {
                AppError::NotFound(format!("Theater session '{session_id}' not found"))
            })?;
        self.save_single_session(&mut catalog, session_id)?;
        Ok(updated)
    }

    /// Solidify a chronicle entry into a persistent Worldbook lore entry mounted on the session.
    pub fn promote_chronicle_to_worldbook(
        &self,
        session_id: &str,
        chronicle_id: &str,
        entry_name: Option<String>,
        keys: Option<Vec<String>>,
    ) -> Result<Value> {
        let mut catalog = self.lock_catalog();
        let (sess_card_id, chronicle) = {
            let session = catalog
                .sessions
                .get(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            let chronicle = session
                .chronicles
                .iter()
                .find(|c| c.id == chronicle_id)
                .cloned()
                .ok_or_else(|| {
                    AppError::NotFound(format!("Chronicle '{chronicle_id}' not found"))
                })?;
            (session.card_id.clone(), chronicle)
        };
        let card_name = catalog
            .cards
            .summary(&sess_card_id)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| "旅途".into());

        let wb_id = format!("wb_memory_{sess_card_id}");
        let wb_name = format!("《{card_name}》· 旅途记忆书");
        let now = Utc::now().to_rfc3339();

        let final_name = entry_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&chronicle.title)
            .to_string();
        let final_keys: Vec<String> = keys
            .unwrap_or_default()
            .into_iter()
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty())
            .collect();
        let effective_keys = if final_keys.is_empty() {
            let mut auto = vec![final_name.clone()];
            if !card_name.trim().is_empty() && !auto.contains(&card_name) {
                auto.push(card_name.clone());
            }
            auto
        } else {
            final_keys
        };

        let new_entry = crate::domain::stage::LorebookEntry {
            id: new_protocol_id("lore"),
            name: final_name,
            keys: effective_keys,
            secondary_keys: Vec::new(),
            content: chronicle.content.clone(),
            priority: 15,
            order: 60,
            position: crate::domain::stage::LorebookPosition::AfterChar,
            depth: 4,
            role: PromptRole::System,
            enabled: true,
            constant: false,
            selective: false,
            use_regex: false,
            recursive: true,
            prevent_recursion: false,
            case_sensitive: false,
            match_whole_words: false,
            scan_depth: None,
            selective_logic: LorebookSelectiveLogic::AndAny,
            exclude_recursion: false,
            sticky: None,
            cooldown: None,
            delay: None,
            use_probability: false,
            probability: 100,
            group: String::new(),
            group_weight: 100,
            outlet_name: None,
            delay_until_recursion: None,
            extensions: Default::default(),
        };

        let wb_clone = if let Some(wb) = catalog.worldbooks.iter_mut().find(|w| w.id == wb_id) {
            wb.entries.push(new_entry.clone());
            wb.updated_at = now.clone();
            wb.clone()
        } else {
            let wb = Worldbook {
                id: wb_id.clone(),
                name: wb_name,
                description: "由剧场卷宗小结固化的长期记忆词条（默认关键词精准触发，可按需开启语义检索）。".into(),
                scope_tag: "卷宗固化记忆".into(),
                tags: Vec::new(),
                enabled_globally: false,
                use_semantic: false,
                scan_depth: 10,
                max_entries: 6,
                max_chars: 2800,
                entries: vec![new_entry.clone()],
                updated_at: now.clone(),
            };
            catalog.worldbooks.push(wb.clone());
            wb
        };

        let session_clone = {
            let session = catalog
                .sessions
                .get_mut(session_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Theater session '{session_id}' not found"))
                })?;
            if !session.worldbook_ids.iter().any(|id| id == &wb_id) {
                session.worldbook_ids.push(wb_id);
            }
            invalidate_session_catgod_oracle_ledger(session);
            session.updated_at = now;
            session.clone()
        };
        self.save_session_and_meta(&mut catalog, session_id)?;

        Ok(json!({
            "session": serialize_session_for_ipc(&session_clone)?,
            "worldbook": serialize_worldbook_for_ipc(&wb_clone, false),
            "entry": new_entry,
        }))
    }

    // ── User Persona CRUD ──────────────────────────────────────────────────────

    pub fn save_persona(&self, mut persona: UserPersona) -> Result<UserPersona> {
        persona.name = persona.name.trim().to_string();
        if persona.name.is_empty() {
            return Err(AppError::Parse("玩家人设名称不能为空".into()));
        }
        if persona.id.trim().is_empty() {
            persona.id = new_protocol_id("persona");
        }
        persona.updated_at = Utc::now().to_rfc3339();
        let mut catalog = self.lock_catalog();
        if let Some(existing) = catalog.personas.iter_mut().find(|p| p.id == persona.id) {
            *existing = persona.clone();
        } else {
            catalog.personas.push(persona.clone());
        }
        if catalog.default_persona_id.is_none() {
            catalog.default_persona_id = Some(persona.id.clone());
        }
        self.save_meta_only(&mut catalog)?;
        Ok(persona)
    }

    pub fn delete_persona(&self, persona_id: &str) -> Result<bool> {
        let mut catalog = self.lock_catalog();
        if catalog.personas.len() <= 1 && catalog.personas.iter().any(|p| p.id == persona_id) {
            return Err(AppError::PermissionDenied(
                "至少需保留一个玩家人设档案；可直接编辑名称与简介。".into(),
            ));
        }
        let before = catalog.personas.len();
        catalog.personas.retain(|p| p.id != persona_id);
        let removed = catalog.personas.len() < before;
        if removed {
            if catalog.default_persona_id.as_deref() == Some(persona_id) {
                catalog.default_persona_id = catalog.personas.first().map(|p| p.id.clone());
            }
            let affected_sessions: Vec<String> = catalog
                .sessions
                .summaries_in_order()
                .filter(|s| s.persona_id.as_deref() == Some(persona_id))
                .map(|s| s.id.clone())
                .collect();
            let mut dirty_sessions = Vec::new();
            for sid in affected_sessions {
                if let Some((true, ())) = catalog.sessions.mutate_if_changed(&sid, |s| {
                    if s.persona_id.as_deref() == Some(persona_id) {
                        s.persona_id = None;
                        (true, ())
                    } else {
                        (false, ())
                    }
                }) {
                    dirty_sessions.push(sid);
                }
            }
            for pref in catalog.card_persona_prefs.values_mut() {
                if pref.persona_id.as_deref() == Some(persona_id) {
                    pref.persona_id = None;
                }
            }
            catalog
                .card_persona_prefs
                .retain(|_, pref| pref.persona_id.is_some() || pref.user_name_override.is_some());
            for sid in &dirty_sessions {
                self.save_single_session(&mut catalog, sid)?;
            }
            self.save_meta_only(&mut catalog)?;
        }
        Ok(removed)
    }

    pub fn set_default_persona(&self, persona_id: &str) -> Result<String> {
        let mut catalog = self.lock_catalog();
        if !catalog.personas.iter().any(|p| p.id == persona_id) {
            return Err(AppError::NotFound(format!("Persona '{persona_id}' not found")));
        }
        catalog.default_persona_id = Some(persona_id.to_string());
        self.save_meta_only(&mut catalog)?;
        Ok(persona_id.to_string())
    }

    // ── Codex CRUD: Presets, Worldbooks, Regex Scripts, Card Lorebook ──────────

    pub fn save_preset(&self, mut preset: TheaterPreset) -> Result<TheaterPreset> {
        let mut catalog = self.lock_catalog();
        if preset.id.trim().is_empty() {
            preset.id = new_protocol_id("preset");
        }
        if preset.name.trim().is_empty() {
            preset.name = "未命名预设".into();
        }
        preset.updated_at = Utc::now().to_rfc3339();
        if let Some(existing) = catalog.presets.iter_mut().find(|p| p.id == preset.id) {
            // Preserve builtin marker so built-in presets remain non-deletable while editable.
            preset.builtin = existing.builtin;
            *existing = preset.clone();
        } else {
            preset.builtin = false;
            catalog.presets.push(preset.clone());
        }
        self.save_single_preset(&mut catalog, &preset.id)?;
        Ok(preset)
    }

    pub fn delete_preset(&self, preset_id: &str) -> Result<bool> {
        let mut catalog = self.lock_catalog();
        if let Some(p) = catalog.presets.iter().find(|p| p.id == preset_id) {
            if p.builtin {
                return Err(AppError::PermissionDenied("内置默认预设不可删除，可直接编辑或复制新建。".into()));
            }
        }
        let before = catalog.presets.len();
        catalog.presets.retain(|p| p.id != preset_id);
        let removed = catalog.presets.len() < before;
        if removed {
            if catalog.active_preset_id.as_deref() == Some(preset_id) {
                catalog.active_preset_id = Some(BUILTIN_PRESET_DIRECT_ID.to_string());
            }
            let affected_sessions: Vec<String> = catalog
                .sessions
                .summaries_in_order()
                .filter(|s| s.preset_id.as_deref() == Some(preset_id))
                .map(|s| s.id.clone())
                .collect();
            let mut dirty_sessions = Vec::new();
            for sid in affected_sessions {
                if let Some((true, ())) = catalog.sessions.mutate_if_changed(&sid, |s| {
                    if s.preset_id.as_deref() == Some(preset_id) {
                        s.preset_id = None;
                        (true, ())
                    } else {
                        (false, ())
                    }
                }) {
                    dirty_sessions.push(sid);
                }
            }
            catalog.card_preset_prefs.retain(|_, pid| pid != preset_id);
            catalog.subscriptions.retain(|s| s.target_id != preset_id);
            for sid in &dirty_sessions {
                self.save_single_session(&mut catalog, sid)?;
            }
            self.save_single_preset(&mut catalog, preset_id)?;
            self.save_meta_only(&mut catalog)?;
        }
        Ok(removed)
    }

    pub fn set_active_preset(&self, preset_id: &str) -> Result<String> {
        let mut catalog = self.lock_catalog();
        if !catalog.presets.iter().any(|p| p.id == preset_id) {
            return Err(AppError::NotFound(format!("Preset '{preset_id}' not found")));
        }
        catalog.active_preset_id = Some(preset_id.to_string());
        self.save_meta_only(&mut catalog)?;
        Ok(preset_id.to_string())
    }

    pub fn import_preset_json(
        &self,
        raw_json: &str,
        fallback_name: Option<&str>,
    ) -> Result<TheaterPreset> {
        let preset = import_sillytavern_preset_json(raw_json, fallback_name)?;
        self.save_preset(preset)
    }

    pub fn save_worldbook(&self, mut wb: Worldbook) -> Result<Worldbook> {
        let mut catalog = self.lock_catalog();
        if wb.id.trim().is_empty() {
            wb.id = new_protocol_id("wb");
        }
        if wb.name.trim().is_empty() {
            wb.name = "未命名世界书".into();
        }
        wb.updated_at = Utc::now().to_rfc3339();
        let mut was_enabled_globally = false;
        if let Some(existing) = catalog.worldbooks.iter_mut().find(|w| w.id == wb.id) {
            was_enabled_globally = existing.enabled_globally;
            *existing = wb.clone();
        } else {
            catalog.worldbooks.push(wb.clone());
        }
        self.invalidate_catgod_ledger_for_worldbook(&mut catalog, &wb, was_enabled_globally)?;
        self.save_meta_only(&mut catalog)?;
        Ok(wb)
    }

    pub fn delete_worldbook(&self, wb_id: &str) -> Result<bool> {
        let mut catalog = self.lock_catalog();
        let removed_wb = catalog.worldbooks.iter().find(|w| w.id == wb_id).cloned();
        let before = catalog.worldbooks.len();
        catalog.worldbooks.retain(|w| w.id != wb_id);
        let removed = catalog.worldbooks.len() < before;
        if removed {
            if let Some(ref wb) = removed_wb {
                self.invalidate_catgod_ledger_for_worldbook(&mut catalog, wb, wb.enabled_globally)?;
            }
            let affected_sessions: Vec<String> = catalog
                .sessions
                .summaries_in_order()
                .filter(|s| s.worldbook_ids.iter().any(|id| id == wb_id))
                .map(|s| s.id.clone())
                .collect();
            let mut dirty_sessions = Vec::new();
            for sid in affected_sessions {
                if let Some((true, ())) = catalog.sessions.mutate_if_changed(&sid, |s| {
                    let before_len = s.worldbook_ids.len();
                    s.worldbook_ids.retain(|id| id != wb_id);
                    (s.worldbook_ids.len() < before_len, ())
                }) {
                    dirty_sessions.push(sid);
                }
            }
            for prefs in catalog.card_worldbook_prefs.values_mut() {
                prefs.retain(|id| id != wb_id);
            }
            catalog.card_worldbook_prefs.retain(|_, v| !v.is_empty());
            catalog.subscriptions.retain(|s| s.target_id != wb_id);
            for sid in &dirty_sessions {
                self.save_single_session(&mut catalog, sid)?;
            }
            self.save_meta_only(&mut catalog)?;
        }
        Ok(removed)
    }

    pub fn import_worldbook_json(
        &self,
        raw_json: &str,
        fallback_name: Option<&str>,
    ) -> Result<Worldbook> {
        let bundle = import_worldbook_or_gvu_bundle_json(raw_json, fallback_name)?;
        let primary = bundle
            .worldbooks
            .first()
            .cloned()
            .ok_or_else(|| AppError::Parse("世界书 JSON 缺少 entries 字段".into()))?;
        let mut catalog = self.lock_catalog();
        let mut updated_wbs: Vec<(Worldbook, bool)> = Vec::new();
        for mut wb in bundle.worldbooks {
            wb.updated_at = Utc::now().to_rfc3339();
            let mut was_global = false;
            if let Some(slot) = catalog.worldbooks.iter_mut().find(|w| w.id == wb.id) {
                was_global = slot.enabled_globally;
                *slot = wb.clone();
            } else {
                catalog.worldbooks.push(wb.clone());
            }
            updated_wbs.push((wb, was_global));
        }
        for (wb, was_global) in &updated_wbs {
            self.invalidate_catgod_ledger_for_worldbook(&mut catalog, wb, *was_global)?;
        }
        for rx in bundle.regex_scripts {
            if let Some(slot) = catalog.regex_scripts.iter_mut().find(|r| r.id == rx.id) {
                *slot = rx;
            } else {
                catalog.regex_scripts.push(rx);
            }
        }
        self.save_meta_only(&mut catalog)?;
        Ok(primary)
    }

    pub fn export_worldbook_json(&self, wb_id: &str) -> Result<String> {
        let catalog = self.lock_catalog();
        let wb = catalog
            .worldbooks
            .iter()
            .find(|w| w.id == wb_id)
            .ok_or_else(|| AppError::NotFound(format!("Worldbook '{wb_id}' not found")))?;
        Ok(export_sillytavern_worldbook_json(wb))
    }

    pub fn export_preset_st_json(&self, preset_id: &str) -> Result<(String, String)> {
        let catalog = self.lock_catalog();
        let preset = catalog
            .presets
            .iter()
            .find(|p| p.id == preset_id)
            .ok_or_else(|| AppError::NotFound(format!("Preset '{preset_id}' not found")))?;
        let stem: String = preset
            .name
            .trim()
            .chars()
            .map(|c| {
                if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
                    || c.is_control()
                {
                    '_'
                } else {
                    c
                }
            })
            .collect();
        let safe_stem = stem.trim().trim_matches('.');
        let filename = if safe_stem.is_empty() {
            "preset.json".to_string()
        } else if safe_stem.to_ascii_lowercase().ends_with(".json") {
            safe_stem.to_string()
        } else {
            format!("{safe_stem}.json")
        };
        Ok((filename, export_preset_to_st_json(preset)))
    }

    pub fn test_worldbook(&self, wb_id: &str, sample_text: &str) -> Result<Vec<LorebookHitTrace>> {
        let mut catalog = self.lock_catalog();
        let active_preset = catalog
            .active_preset_id
            .as_deref()
            .and_then(|pid| catalog.presets.iter().find(|p| p.id == pid))
            .or_else(|| catalog.presets.first());
        let preset_max_entries = active_preset
            .map(|p| p.lorebook_max_entries.max(1))
            .unwrap_or(32);
        let preset_max_chars = active_preset
            .map(|p| p.lorebook_max_chars.max(400))
            .unwrap_or(24_000);
        let preset_sem_threshold = active_preset
            .map(|p| {
                p.lorebook_semantic_threshold
                    .max(crate::domain::stage::lorebook::MIN_SEMANTIC_ACTIVATION_THRESHOLD)
            })
            .unwrap_or(crate::domain::stage::lorebook::MIN_SEMANTIC_ACTIVATION_THRESHOLD);
        let preset_rec_depth = active_preset
            .map(|p| p.lorebook_recursive_depth)
            .unwrap_or(2);
        let preset_scan_depth = active_preset
            .map(|p| p.lorebook_scan_depth.max(1))
            .unwrap_or(4);
        let default_persona = resolve_effective_persona(&catalog, None);

        let (wb_name, entries, max_entries, max_chars, scan_depth, char_name) =
            if let Some(card_id) = wb_id.strip_prefix("card:") {
                let card = catalog
                    .cards
                    .get(card_id)
                    .ok_or_else(|| AppError::NotFound(format!("Card '{card_id}' not found")))?;
                (
                    format!("{} · 内嵌世界书", card.name),
                    card.lorebook.clone(),
                    preset_max_entries,
                    preset_max_chars,
                    preset_scan_depth,
                    Some(card.name.clone()),
                )
            } else {
                let wb = catalog
                    .worldbooks
                    .iter()
                    .find(|w| w.id == wb_id)
                    .ok_or_else(|| AppError::NotFound(format!("Worldbook '{wb_id}' not found")))?;
                let linked_char = catalog
                    .cards
                    .summaries_in_order()
                    .find(|c| worldbook_matches_links(wb, &c.linked_worldbooks))
                    .map(|c| c.name.clone());
                let wb_scan_depth = if wb.scan_depth > 0 {
                    wb.scan_depth
                } else {
                    preset_scan_depth
                };
                (
                    wb.name.clone(),
                    wb.entries.clone(),
                    wb.max_entries.min(preset_max_entries).max(1),
                    wb.max_chars.min(preset_max_chars).max(400),
                    wb_scan_depth,
                    linked_char,
                )
            };
        let hits = crate::domain::stage::match_lorebook_entries_with_options(
            &entries,
            &[],
            sample_text,
            &std::collections::HashMap::new(),
            LorebookBudget {
                max_entries,
                max_chars,
                semantic_threshold: preset_sem_threshold,
                recursive_depth: preset_rec_depth,
            },
            LorebookMatchOptions {
                default_scan_depth: Some(scan_depth),
                use_semantic: false,
                char_name,
                user_name: Some(default_persona.name),
                ..Default::default()
            },
            None,
        );
        Ok(hits
            .into_iter()
            .map(|h| {
                let reason = if h.constant {
                    "常驻".into()
                } else if h.matched_by_keyword {
                    "关键词".into()
                } else if h.matched_by_recursion {
                    "递归触发".into()
                } else {
                    "命中".into()
                };
                LorebookHitTrace {
                    worldbook_name: wb_name.clone(),
                    entry_id: h.id,
                    entry_name: h.name,
                    position: h.position,
                    depth: h.depth,
                    reason,
                    score: h.score,
                    chars: h.content.chars().count(),
                }
            })
            .collect())
    }

    pub fn update_card_lorebook(
        &self,
        card_id: &str,
        entries: Vec<LorebookEntry>,
    ) -> Result<CharacterCard> {
        let mut catalog = self.lock_catalog();
        let card = catalog
            .cards
            .get_mut(card_id)
            .ok_or_else(|| AppError::NotFound(format!("Card '{card_id}' not found")))?;
        card.lorebook = entries;
        let updated = card.clone();
        self.invalidate_catgod_ledger_for_card(&mut catalog, card_id)?;
        self.save_single_card(&mut catalog, card_id)?;
        Ok(updated)
    }

    pub fn update_card_regex_scripts(
        &self,
        card_id: &str,
        scripts: Vec<RegexScript>,
    ) -> Result<CharacterCard> {
        let mut catalog = self.lock_catalog();
        let card = catalog
            .cards
            .get_mut(card_id)
            .ok_or_else(|| AppError::NotFound(format!("Card '{card_id}' not found")))?;
        card.regex_scripts = scripts;
        let updated = card.clone();
        self.save_single_card(&mut catalog, card_id)?;
        Ok(updated)
    }

    pub fn save_regex_script(&self, mut script: RegexScript) -> Result<RegexScript> {
        let mut catalog = self.lock_catalog();
        if script.id.trim().is_empty() {
            script.id = new_protocol_id("rx");
        }
        if let Some(existing) = catalog.regex_scripts.iter_mut().find(|r| r.id == script.id) {
            *existing = script.clone();
        } else {
            catalog.regex_scripts.push(script.clone());
        }
        self.save_meta_only(&mut catalog)?;
        Ok(script)
    }

    pub fn delete_regex_script(&self, script_id: &str) -> Result<bool> {
        let mut catalog = self.lock_catalog();
        let before = catalog.regex_scripts.len();
        catalog.regex_scripts.retain(|r| r.id != script_id);
        let removed = catalog.regex_scripts.len() < before;
        if removed {
            self.save_meta_only(&mut catalog)?;
        }
        Ok(removed)
    }

    pub fn save_model_profile(
        &self,
        mut profile: TheaterModelProfile,
    ) -> Result<TheaterModelProfile> {
        profile.provider = profile.provider.trim().to_string();
        profile.model = profile.model.trim().to_string();
        if profile.model.is_empty() {
            return Err(AppError::Parse("模型 ID 不能为空".into()));
        }
        if profile.id.trim().is_empty() {
            profile.id = new_protocol_id("mprof");
        }
        profile.updated_at = Utc::now().to_rfc3339();
        let mut catalog = self.lock_catalog();
        if let Some(existing) = catalog.model_profiles.iter_mut().find(|p| {
            p.id == profile.id
                || (p.provider.eq_ignore_ascii_case(&profile.provider)
                    && p.model.eq_ignore_ascii_case(&profile.model))
        }) {
            profile.id = existing.id.clone();
            *existing = profile.clone();
        } else {
            catalog.model_profiles.push(profile.clone());
        }
        self.save_meta_only(&mut catalog)?;
        Ok(profile)
    }

    pub fn delete_model_profile(&self, profile_id: &str) -> Result<bool> {
        let mut catalog = self.lock_catalog();
        let before = catalog.model_profiles.len();
        catalog.model_profiles.retain(|p| p.id != profile_id);
        let removed = catalog.model_profiles.len() < before;
        if removed {
            self.save_meta_only(&mut catalog)?;
        }
        Ok(removed)
    }

}

#[cfg(test)]
mod storage_integrity_tests {
    use super::*;

    #[test]
    fn save_catalog_persists_new_card_even_when_unrelated_session_is_dirty() {
        let root = std::env::temp_dir().join(format!(
            "elaina_save_catalog_dirty_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root);
        let sess = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();

        // Mark an unrelated session dirty so `dirty_entities` is non-empty.
        mgr.mark_session_dirty(&sess.id);

        // Save a brand-new card via `save_authored_card` (which calls `save_catalog`).
        let card: CharacterCard = serde_json::from_value(json!({
            "id": "card_must_not_be_dropped",
            "name": "测试新卡",
            "description": "d",
            "firstMes": "hello"
        }))
        .unwrap();
        mgr.save_authored_card(card, None).unwrap();

        // Reload from disk in a fresh manager: the newly authored card MUST survive!
        let reloaded = TheaterManager::new(&root);
        let snap = reloaded.snapshot().unwrap();
        let cards = snap["cards"].as_array().unwrap();
        assert!(
            cards.iter().any(|c| c["id"] == "card_must_not_be_dropped"),
            "save_catalog must not drop untracked card mutations when dirty_entities is non-empty"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn sync_save_bumps_dirty_version_and_flush_restores_dirty_flags_on_error() {
        let root = std::env::temp_dir().join(format!(
            "elaina_sync_version_test_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root);
        let sess = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();

        let ver_before = mgr.catalog_dirty_version.load(Ordering::SeqCst);
        {
            let mut cat = mgr.lock_catalog();
            cat.sessions.get_mut(&sess.id).unwrap().title = "同步版本更新".into();
            mgr.save_single_session(&mut cat, &sess.id).unwrap();
        }
        let ver_after = mgr.catalog_dirty_version.load(Ordering::SeqCst);
        assert!(
            ver_after > ver_before,
            "save_single_session must advance catalog_dirty_version so stale debounced snapshots abort"
        );

        // Simulate disk write failure by placing a regular file where `sessions` dir should be
        // (or testing `flush_catalog_now` failure path via a blocked directory).
        let bad_root = std::env::temp_dir().join(format!(
            "elaina_flush_err_restore_{}",
            new_protocol_id("t")
        ));
        let bad_mgr = TheaterManager::new(&bad_root);
        let s2 = bad_mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();
        // Replace sessions directory with a file so writing the session file fails.
        let sessions_dir = bad_root.join("Data").join("Theater").join(CATALOG_SESSIONS_DIR);
        let _ = std::fs::remove_dir_all(&sessions_dir);
        std::fs::write(&sessions_dir, b"blocker").unwrap();

        bad_mgr.mark_session_dirty(&s2.id);
        assert!(bad_mgr.flush_catalog_now().is_err());
        {
            let d = bad_mgr.dirty_entities.lock().unwrap();
            assert!(
                d.dirty_session_ids.contains(&s2.id),
                "flush_catalog_now must restore pending_dirty when disk write fails"
            );
        }

        // Remove blocker and verify subsequent flush succeeds.
        let _ = std::fs::remove_file(&sessions_dir);
        assert!(bad_mgr.flush_catalog_now().unwrap());

        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&bad_root);
    }

    #[test]
    fn preset_storage_concurrent_mutations_preserve_all_keys() {
        let root = std::env::temp_dir().join(format!(
            "elaina_preset_storage_conc_{}",
            new_protocol_id("t")
        ));
        let mgr = Arc::new(TheaterManager::new(&root));
        let mut handles = Vec::new();
        for i in 0..8 {
            let m = Arc::clone(&mgr);
            handles.push(std::thread::spawn(move || {
                for j in 0..5 {
                    let mut muts = BTreeMap::new();
                    muts.insert(format!("t{i}_k{j}"), Some(format!("v{i}_{j}")));
                    m.apply_preset_storage_mutations("preset_conc", &muts).unwrap();
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        let final_map = mgr.get_preset_storage("preset_conc").unwrap();
        assert_eq!(final_map.len(), 40);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn migrate_legacy_builtin_presets_upgrades_caps_budget_persona_and_ndjson_typography_idempotently()
    {
        let mut direct = default_direct_narrative_preset();
        direct.lorebook_max_entries = 12;
        direct.lorebook_max_chars = 4_800;
        direct.sampling.context_budget_chars = 24_000;
        direct.sampling.context_budget_tokens = None;
        direct
            .prompts
            .retain(|p| p.identifier != "personaDescription");

        let mut director = default_director_ndjson_preset();
        director.lorebook_max_entries = 12;
        director.lorebook_max_chars = 4_800;
        director.sampling.context_budget_chars = 24_000;
        director.sampling.context_budget_tokens = None;
        director
            .prompts
            .retain(|p| p.identifier != "personaDescription");
        director
            .prompts
            .iter_mut()
            .find(|p| p.id == "blk_typography_guide")
            .unwrap()
            .enabled = true;

        let mut presets = vec![direct, director];
        let count_first = TheaterManager::migrate_legacy_builtin_presets(&mut presets);
        assert_eq!(count_first, 2);

        for p in &presets {
            assert_eq!(p.lorebook_max_entries, 32);
            assert_eq!(p.lorebook_max_chars, 24_000);
            assert_eq!(p.sampling.context_budget_chars, 192_000);
            assert_eq!(p.sampling.context_budget_tokens, Some(64_000));
            let persona_idx = p
                .prompts
                .iter()
                .position(|b| b.identifier == "personaDescription" && b.marker && b.enabled)
                .expect("personaDescription marker inserted");
            let char_idx = p
                .prompts
                .iter()
                .position(|b| b.identifier == "charDescription")
                .unwrap();
            assert_eq!(persona_idx + 1, char_idx);
        }
        assert!(
            presets[0]
                .prompts
                .iter()
                .find(|b| b.id == "blk_typography_guide")
                .unwrap()
                .enabled
        );
        assert!(
            !presets[1]
                .prompts
                .iter()
                .find(|b| b.id == "blk_typography_guide")
                .unwrap()
                .enabled
        );

        let count_second = TheaterManager::migrate_legacy_builtin_presets(&mut presets);
        assert_eq!(count_second, 0, "builtin migration must be idempotent");
    }

    #[test]
    fn migrate_stale_post_history_blocks_restores_external_jailbreak_and_preserves_builtin_marker()
    {
        use crate::domain::stage::{InjectionPosition, PromptBlock};

        let builtin = default_direct_narrative_preset();
        let mut trans_am = default_direct_narrative_preset();
        trans_am.id = "preset_trans_am".into();
        trans_am.builtin = false;
        trans_am.prompts = vec![
            PromptBlock {
                id: "blk_posthistory_4".into(),
                name: "格式与控制权".into(),
                identifier: "postHistory".into(),
                role: PromptRole::System,
                content: "control rules".into(),
                enabled: true,
                marker: false,
                injection_position: InjectionPosition::Relative,
                injection_depth: 4,
                injection_order: 100,
                forbid_overrides: false,
            },
            PromptBlock {
                id: "blk_history".into(),
                name: "Chat History".into(),
                identifier: "chatHistory".into(),
                role: PromptRole::System,
                content: String::new(),
                enabled: true,
                marker: true,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 100,
                forbid_overrides: false,
            },
        ];

        let mut ny_gemini = default_direct_narrative_preset();
        ny_gemini.id = "preset_ny_gemini".into();
        ny_gemini.builtin = false;
        ny_gemini.prompts = vec![
            PromptBlock {
                id: "blk_history".into(),
                name: "Chat History".into(),
                identifier: "chatHistory".into(),
                role: PromptRole::System,
                content: String::new(),
                enabled: true,
                marker: true,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 100,
                forbid_overrides: false,
            },
            PromptBlock {
                id: "blk_posthistory_3".into(),
                name: "NY预设".into(),
                identifier: "postHistory".into(),
                role: PromptRole::User,
                content: "【Reply directly】".into(),
                enabled: true,
                marker: false,
                injection_position: InjectionPosition::Relative,
                injection_depth: 4,
                injection_order: 100,
                forbid_overrides: false,
            },
        ];

        let mut presets = vec![builtin, trans_am, ny_gemini];
        let count_first = TheaterManager::migrate_stale_post_history_blocks(&mut presets);
        assert_eq!(count_first, 2);
        assert!(presets[0]
            .prompts
            .iter()
            .any(|b| b.identifier == "postHistory" && b.marker));
        assert_eq!(presets[1].prompts[0].identifier, "jailbreak");
        assert_eq!(presets[2].prompts[1].identifier, "jailbreak");

        let count_second = TheaterManager::migrate_stale_post_history_blocks(&mut presets);
        assert_eq!(count_second, 0, "postHistory migration must be idempotent");
    }

    #[test]
    fn ordinary_sessions_follow_global_preset_and_can_unpin_to_none() {
        let root = std::env::temp_dir().join(format!(
            "elaina_session_preset_follow_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root);

        // Builtin Elaina card preserves director preset default.
        let elaina_sess = mgr.create_session(BUILTIN_ELAINA_CARD_ID, None, None).unwrap();
        assert_eq!(
            elaina_sess.preset_id.as_deref(),
            Some(BUILTIN_PRESET_DIRECTOR_ID)
        );

        // External card session leaves preset_id = None so it follows global active_preset_id.
        let card_json = json!({
            "spec": "chara_card_v2",
            "data": { "name": "Saya", "first_mes": "Hello!" }
        })
        .to_string();
        let card = mgr.import_card_bytes(card_json.as_bytes()).unwrap();
        let sess = mgr.create_session(&card.id, None, None).unwrap();
        assert_eq!(sess.preset_id, None);

        // Explicitly pinning and then clearing with "" restores preset_id = None.
        let pinned = mgr
            .update_session_settings(
                &sess.id,
                None,
                None,
                Some(Some(BUILTIN_PRESET_DIRECT_ID.to_string())),
                None,
                None,
                None,
            )
            .unwrap();
        assert_eq!(
            pinned.preset_id.as_deref(),
            Some(BUILTIN_PRESET_DIRECT_ID)
        );

        let cleared = mgr
            .update_session_settings(
                &sess.id,
                None,
                None,
                Some(Some(String::new())),
                None,
                None,
                None,
            )
            .unwrap();
        assert_eq!(cleared.preset_id, None);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn cold_live_session_in_dirty_entities_is_never_deleted_on_debounced_flush() {
        let root = std::env::temp_dir().join(format!(
            "elaina_cold_live_debounced_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root);

        // Create 10 sessions (> MAX_HOT_SESSIONS = 8) so early sessions evict cold from LRU.
        let mut session_ids = Vec::new();
        for i in 0..10 {
            let sess = mgr
                .create_session(
                    BUILTIN_ELAINA_CARD_ID,
                    Some(&format!("Cold Session {i}")),
                    None,
                )
                .unwrap();
            session_ids.push(sess.id);
        }
        let cold_sid = session_ids[0].clone();

        // Reload in a fresh manager so all sessions start cold, and confirm cold_sid is live but not hot.
        let mgr2 = TheaterManager::new(&root);
        {
            let guard = mgr2.lock_catalog();
            assert!(guard.sessions.contains_id(&cold_sid));
            assert!(
                guard.sessions.get_hot(&cold_sid).is_none(),
                "target session should be cold in LRU"
            );

            // Direct snapshot check: live cold session must be skipped, truly absent ID gets tombstone.
            let mut dirty = DirtyCatalogSet::default();
            dirty.dirty_session_ids.insert(cold_sid.clone());
            dirty
                .dirty_session_ids
                .insert("sess_genuinely_deleted".to_string());
            let snap = TheaterManager::build_dirty_snapshot(&guard, true, &dirty);
            assert!(
                !snap.sessions.iter().any(|(id, _)| id == &cold_sid),
                "live cold session must NEVER emit a deletion tombstone"
            );
            assert!(
                snap.sessions
                    .iter()
                    .any(|(id, opt)| id == "sess_genuinely_deleted" && opt.is_none()),
                "absent session ID must still emit a deletion tombstone"
            );
        }

        // End-to-end debounced flush with cold_sid re-inserted into dirty_entities.
        mgr2.mark_session_dirty(&cold_sid);
        tokio::time::sleep(std::time::Duration::from_millis(
            CATALOG_DEBOUNCE_IDLE_MS + 250,
        ))
        .await;

        let session_file = root
            .join("Data")
            .join("Theater")
            .join(CATALOG_SESSIONS_DIR)
            .join(safe_entity_filename(&cold_sid));
        assert!(
            session_file.is_file(),
            "debounced flush must NEVER delete live cold session JSON file"
        );

        // Fresh manager must still load the cold session intact.
        let mgr3 = TheaterManager::new(&root);
        let reloaded = mgr3.get_session_payload(&cold_sid).unwrap();
        assert_eq!(reloaded["title"], "Cold Session 0");

        drop(mgr3);
        drop(mgr2);
        drop(mgr);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn flush_catalog_now_flushes_in_flight_dirty_before_returning() {
        let root = std::env::temp_dir().join(format!(
            "elaina_inflight_barrier_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root);
        let sess = mgr
            .create_session(BUILTIN_ELAINA_CARD_ID, Some("Before InFlight"), None)
            .unwrap();

        // Simulate the exact race window where debounced flush moved dirty_entities -> in_flight_dirty
        // before spawn_blocking acquired storage_tracker.
        {
            let mut cat = mgr.lock_catalog();
            cat.sessions.get_mut(&sess.id).unwrap().title = "Persisted Via Barrier".into();
        }
        {
            let mut in_flight = mgr.in_flight_dirty.lock().unwrap();
            in_flight.dirty_session_ids.insert(sess.id.clone());
        }
        mgr.catalog_dirty_version.fetch_add(1, Ordering::SeqCst);

        // flush_catalog_now MUST merge in_flight_dirty and write synchronously (never return Ok(false)).
        let flushed = mgr.flush_catalog_now().unwrap();
        assert!(
            flushed,
            "flush_catalog_now must flush in-flight dirty entries instead of returning Ok(false)"
        );
        assert!(
            mgr.in_flight_dirty.lock().unwrap().is_empty(),
            "in_flight_dirty must be drained after flush_catalog_now"
        );

        let reloaded = TheaterManager::new(&root);
        let payload = reloaded.get_session_payload(&sess.id).unwrap();
        assert_eq!(payload["title"], "Persisted Via Barrier");

        drop(reloaded);
        drop(mgr);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn delete_card_unlinks_unreferenced_avatar_and_proxy_cache_but_preserves_shared_avatar() {
        let root = std::env::temp_dir().join(format!(
            "elaina_delete_card_cleanup_{}",
            new_protocol_id("t")
        ));
        let mgr = TheaterManager::new(&root);
        let avatars_dir = root.join("Data").join("Theater").join("Avatars");
        std::fs::create_dir_all(&avatars_dir).unwrap();

        let unique_avatar = avatars_dir.join("card_unique.png");
        let shared_avatar = avatars_dir.join("card_shared.png");
        let external_avatar = root.join("outside_avatar.png");
        let png_bytes = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDRdemo";
        std::fs::write(&unique_avatar, png_bytes).unwrap();
        std::fs::write(&shared_avatar, png_bytes).unwrap();
        std::fs::write(&external_avatar, png_bytes).unwrap();

        {
            let mut cat = mgr.lock_catalog();
            let make_card = |id: &str, avatar: &Path| CharacterCard {
                id: id.into(),
                name: id.into(),
                avatar_path: Some(avatar.to_string_lossy().to_string()),
                ..Default::default()
            };
            cat.cards.push(make_card("card_u", &unique_avatar));
            cat.cards.push(make_card("card_s1", &shared_avatar));
            cat.cards.push(make_card("card_s2", &shared_avatar));
            cat.cards.push(make_card("card_ext", &external_avatar));
            mgr.save_catalog(&mut cat).unwrap();
        }

        // Seed proxy_cache entries attributed to card_u and card_s2.
        let cache = crate::infra::media_disk_cache::MediaDiskCache::new_at(
            root.join("Data").join("Theater").join("proxy_cache"),
            crate::infra::media_disk_cache::DEFAULT_DESKTOP_MAX_BYTES,
        );
        cache
            .put("https://img.example.com/u.png", png_bytes, Some("image/png"), Some("card_u"))
            .unwrap();
        cache
            .put("https://img.example.com/s2.png", png_bytes, Some("image/png"), Some("card_s2"))
            .unwrap();

        // 1. Deleting card_u removes its unreferenced avatar AND its proxy_cache entry.
        assert!(mgr.delete_card("card_u").unwrap());
        assert!(!unique_avatar.exists(), "unreferenced avatar inside Avatars/ should be removed");
        assert!(cache.get("https://img.example.com/u.png").is_none());
        assert!(cache.get("https://img.example.com/s2.png").is_some());

        // 2. Deleting card_s1 MUST preserve shared_avatar because card_s2 still references it.
        assert!(mgr.delete_card("card_s1").unwrap());
        assert!(shared_avatar.exists(), "shared avatar must be preserved while referenced");

        // 3. Deleting card_s2 (last reference) removes shared_avatar and its proxy_cache entry.
        assert!(mgr.delete_card("card_s2").unwrap());
        assert!(!shared_avatar.exists(), "shared avatar should be removed once unreferenced");
        assert!(cache.get("https://img.example.com/s2.png").is_none());

        // 4. Avatar outside Data/Theater/Avatars/ must NEVER be unlinked.
        assert!(mgr.delete_card("card_ext").unwrap());
        assert!(external_avatar.exists(), "file outside Avatars/ must never be unlinked");

        drop(mgr);
        let _ = std::fs::remove_dir_all(&root);
    }
}
