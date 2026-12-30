// Core runtime module — struct, initialization, and command dispatch.
// Handler methods live in submodules by responsibility.
// See Docs/ENGINEERING_GUIDE.md (Core Engineering Rules) for the split policy.

pub(crate) mod diary;
pub mod helpers;
pub(crate) mod perception;
mod scheduler_bridge;
pub(crate) mod settings;
#[cfg(all(test, feature = "postgres"))]
mod tests;
pub mod theater;
pub(crate) mod theater_bridge;
pub(crate) mod theater_updater;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProactiveModeId {
    Focus,
    Quiet,
    #[default]
    Companion,
    Maintenance,
}

impl ProactiveModeId {
    pub fn from_wire(value: &str) -> Option<Self> {
        match value {
            "focus" => Some(Self::Focus),
            "quiet" => Some(Self::Quiet),
            "companion" => Some(Self::Companion),
            "maintenance" => Some(Self::Maintenance),
            _ => None,
        }
    }

    pub fn as_wire(self) -> &'static str {
        match self {
            Self::Focus => "focus",
            Self::Quiet => "quiet",
            Self::Companion => "companion",
            Self::Maintenance => "maintenance",
        }
    }
}

use crate::domain::life::{
    classify_dialogue_emotion_event,
    emotion::EmotionEventKind,
    intent::LifeIntentStatus,
    internal_monologue::MonologueKind,
    interruption::{InterruptionImpact, InterruptionKind, InterruptionRequest},
    LifeConfig,
};
use crate::domain::memory::rules::classify_intimacy_level;
use crate::engine::life::LumosEngine;
use crate::infra::database::MemoryRepo;
use crate::infra::loader::character::CharacterCatalog;
use crate::infra::loader::config::RuntimeConfig;
use crate::infra::loader::paths::get_project_root;
use crate::infra::providers::model_catalog::ModelCatalogStore;
use crate::infra::scheduler::SchedulerStore;
use crate::interface::agent_runtime::AgentRuntimePort;
use crate::interface::bus::EventBus;
use crate::interface::capability::CapabilityInput;
use crate::interface::command::{AppCommand, CommandHandler, CommandKind, CommandResult};
use crate::interface::object::{AppObject, ObjectMetadata, ObjectType};
use crate::interface::registry::ObjectRegistry;
use crate::interface::{new_protocol_id, EventKind, ObjectEvent, OperationStatus, ProtocolError};
use crate::{AppError, Result};

pub(crate) use crate::runtime::settings::config::WardrobeState;

pub struct AppRuntime {
    pub metadata: ObjectMetadata,
    pub registry: Arc<ObjectRegistry>,
    pub event_bus: EventBus,
    pub config: Arc<RwLock<RuntimeConfig>>,
    pub repo: Arc<dyn MemoryRepo>,
    pub active_character_id: RwLock<String>,
    pub vfs_mount: Arc<crate::infra::vfs::VfsMount>,
    pub model_catalog: Arc<ModelCatalogStore>,
    pub handbook: Arc<crate::infra::database::handbook::HandbookStore>,
    pub scheduler: SchedulerStore,
    pub scheduler_state_path: PathBuf,
    pub proactive_mode: RwLock<ProactiveModeId>,
    pub lumos: RwLock<LumosEngine>,
    lumos_last_user_activity: Mutex<std::time::Instant>,
    pub wardrobe_state: Arc<RwLock<WardrobeState>>,
    pub wardrobe_operation: Arc<tokio::sync::Mutex<()>>,
    /// The one local E5 worker, shared by Lumos memory and the Theater Lorebook.
    pub(crate) local_embedder: crate::infra::embedding::local_e5::LocalE5Embedder,
    /// Tier 0-1 ambient perception bus (PrivacyGuard + MomentDetector + SharedContextStream).
    pub(crate) perception: Mutex<perception::PerceptionHub>,
    /// L0-L3 Presence engine converting perception signals & moments into quiet posture/micro-thoughts.
    pub(crate) presence: Mutex<crate::engine::presence::PresenceEngine>,
    /// Surface B: Multimodal Visual Novel RP Theater manager.
    pub(crate) theater: Arc<theater::TheaterManager>,
}

struct LumosCueClaim<'a> {
    runtime: &'a AppRuntime,
    saved: Option<crate::domain::life::state::InterruptionCue>,
    accepted: bool,
}
impl Drop for LumosCueClaim<'_> {
    fn drop(&mut self) {
        if self.accepted {
            return;
        }
        if let Some(cue) = self.saved.take() {
            if let Ok(mut engine) = self.runtime.lumos.write() {
                if engine.state.interruption_cue.is_none() {
                    engine.state.interruption_cue = Some(cue);
                    if let Err(error) = engine.persist_state() {
                        tracing::warn!("Failed to restore unaccepted Lumos cue: {error}");
                    }
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct RecordedInterruption {
    impact: InterruptionImpact,
    visible_intimacy: Option<f64>,
}

impl AppRuntime {
    pub fn new(
        config: RuntimeConfig,
        repo: Arc<dyn MemoryRepo>,
        event_bus: EventBus,
        vfs_mount: Arc<crate::infra::vfs::VfsMount>,
    ) -> Self {
        Self::new_with_root(
            config,
            repo,
            event_bus,
            vfs_mount,
            &get_project_root(),
        )
    }

    pub fn flush_theater_catalog(&self) -> Result<bool> {
        self.theater.flush_catalog_now()
    }

    /// Direct handle to the Surface B Theater manager (used by PC LAN sync server & mobile shell).
    pub fn theater(&self) -> Arc<theater::TheaterManager> {
        Arc::clone(&self.theater)
    }

    pub fn prewarm_theater_catalog(&self) -> bool {
        self.theater.prewarm_catalog()
    }

    /// Shared foreground audio surface lease coordinating Surface A (Companion)
    /// and Surface B (Theater) so proactive/companion TTS never overlaps Theater audio.
    pub fn audio_surface_lease(&self) -> crate::service::performance::AudioSurfaceLease {
        self.theater.audio_lease.clone()
    }

    pub fn new_with_root(
        config: RuntimeConfig,
        repo: Arc<dyn MemoryRepo>,
        event_bus: EventBus,
        vfs_mount: Arc<crate::infra::vfs::VfsMount>,
        project_root: &std::path::Path,
    ) -> Self {
        let characters_dir = project_root.join("Characters");
        let elaina_world_dir = characters_dir.join("Elaina").join("World");
        let catalog = CharacterCatalog::scan(&characters_dir);
        let default_id = catalog.first_id().unwrap_or_else(|| "elaina".to_string());
        let scheduler_state_path = elaina_world_dir
            .join("Runtime")
            .join("scheduler_state.json");
        let legacy_scheduler_state_path = project_root
            .join("Data")
            .join("Runtime")
            .join("scheduler_state.json");
        if !scheduler_state_path.exists() && legacy_scheduler_state_path.exists() {
            if let Some(parent) = scheduler_state_path.parent() {
                if let Err(error) = std::fs::create_dir_all(parent) {
                    tracing::warn!("Failed to create Elaina World runtime directory: {error}");
                } else if let Err(error) =
                    std::fs::copy(&legacy_scheduler_state_path, &scheduler_state_path)
                {
                    tracing::warn!(
                        "Failed to migrate scheduler state into Elaina World directory: {error}"
                    );
                }
            }
        }
        let scheduler =
            SchedulerStore::from_state_file(&scheduler_state_path).unwrap_or_else(|error| {
                tracing::warn!("Failed to restore scheduler state: {error}");
                SchedulerStore::with_defaults()
            });
        if let Err(error) = scheduler.persist_to_file(&scheduler_state_path) {
            tracing::warn!("Failed to initialize scheduler state file: {error}");
        }
        let mut life_config = LifeConfig::default();
        life_config.clock = life_clock(&config);
        let lumos = LumosEngine::new(&elaina_world_dir, life_config);
        let model_catalog_path = project_root
            .join("Data")
            .join("Runtime")
            .join("model_catalog.json");
        let model_catalog = Arc::new(
            ModelCatalogStore::open(&model_catalog_path).unwrap_or_else(|error| {
                tracing::warn!(
                    path = %model_catalog_path.display(),
                    "Failed to open model catalog; provider model lists fall back to presets: {error}"
                );
                ModelCatalogStore::unavailable(&model_catalog_path, error.to_string())
            }),
        );
        let runtime = Self {
            metadata: ObjectMetadata::new("runtime.elaina", ObjectType::Runtime, "Elaina Runtime"),
            registry: Arc::new(ObjectRegistry::new()),
            event_bus,
            config: Arc::new(RwLock::new(config.clone())),
            repo,
            active_character_id: RwLock::new(default_id),
            vfs_mount,
            model_catalog,
            handbook: Arc::new(crate::infra::database::handbook::HandbookStore::new(
                project_root,
            )),
            scheduler,
            scheduler_state_path,
            proactive_mode: RwLock::new(ProactiveModeId::default()),
            lumos: RwLock::new(lumos),
            lumos_last_user_activity: Mutex::new(std::time::Instant::now()),
            wardrobe_state: Arc::new(RwLock::new(WardrobeState::new(
                config.companion.skin.clone(),
            ))),
            wardrobe_operation: Arc::new(tokio::sync::Mutex::new(())),
            local_embedder: crate::infra::embedding::local_e5::LocalE5Embedder::new(),
            perception: Mutex::new(perception::PerceptionHub::new()),
            presence: Mutex::new(crate::engine::presence::PresenceEngine::new()),
            theater: Arc::new(theater::TheaterManager::new(project_root)),
        };

        // Wire persisted auto-pruning of exhausted one-time-quota API keys for providers that
        // opt into `auto_prune_exhausted_keys`. Uses the shared config write lock and VFS saver.
        {
            let config_arc = Arc::clone(&runtime.config);
            let vfs_arc = Arc::clone(&runtime.vfs_mount);
            let config_dir = project_root.join("Config");
            crate::infra::providers::key_pool::register_key_prune_handler(Arc::new(
                move |base_url, exhausted_key, _reason, strikes| {
                    let config_arc = Arc::clone(&config_arc);
                    let vfs_arc = Arc::clone(&vfs_arc);
                    let config_dir = config_dir.clone();
                    if let Ok(handle) = tokio::runtime::Handle::try_current() {
                        handle.spawn(async move {
                            let _guard =
                                crate::infra::loader::config::runtime_config_write_lock()
                                    .lock()
                                    .await;
                            let mut current = match crate::infra::loader::config::load_runtime_config(
                                &config_dir,
                            ) {
                                Ok(cfg) => cfg,
                                Err(err) => {
                                    tracing::warn!(
                                        "auto-prune exhausted key: failed to load setting.yaml: {err}"
                                    );
                                    return;
                                }
                            };
                            let updated_providers =
                                crate::infra::loader::config::prune_exhausted_api_key_in_config(
                                    &mut current,
                                    &base_url,
                                    &exhausted_key,
                                );
                            if updated_providers.is_empty() {
                                return;
                            }
                            if let Err(err) =
                                crate::infra::loader::config::save_runtime_config_vfs(
                                    &vfs_arc, &current,
                                )
                                .await
                            {
                                tracing::warn!(
                                    "auto-prune exhausted key: failed to persist setting.yaml: {err}"
                                );
                                return;
                            }
                            match config_arc.write() {
                                Ok(mut live) => *live = current,
                                Err(poisoned) => *poisoned.into_inner() = current,
                            }
                            for (provider_name, remaining) in updated_providers {
                                tracing::warn!(
                                    provider = %provider_name,
                                    strikes,
                                    remaining_keys = remaining,
                                    "permanently pruned exhausted API key from provider pool"
                                );
                            }
                        });
                    }
                },
            ));
        }

        // Chat, resources, drawing and the hub are composed when PostgreSQL
        // Workbench storage is attached.
        runtime
    }

    pub fn get_active_character_id(&self) -> String {
        self.active_character_id
            .read()
            .map(|id| id.clone())
            .unwrap_or_else(|_| "elaina".to_string())
    }

    /// Return one coherent runtime configuration snapshot for an operation.
    /// A settings write publishes a new snapshot atomically; in-flight work
    /// keeps the clone it already captured and the next operation sees the new
    /// configuration.
    pub fn current_runtime_config(&self) -> RuntimeConfig {
        self.config
            .read()
            .map(|config| config.clone())
            .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
    }

    pub(crate) fn publish_runtime_config(&self, config: RuntimeConfig) {
        match self.config.write() {
            Ok(mut current) => *current = config,
            Err(poisoned) => *poisoned.into_inner() = config,
        }
    }

    /// Register any providers present in `config` that are not yet registered in `self.registry`.
    /// Safe to invoke after live settings import or LAN/WebDAV sync without restarting the app.
    pub fn sync_provider_registry_from_config(&self, config: &RuntimeConfig) {
        for provider in crate::infra::providers::catalog::build_provider_catalog(config) {
            let provider_id = provider.descriptor().id.clone();
            if self
                .registry
                .get_provider(&provider_id)
                .ok()
                .flatten()
                .is_none()
            {
                let _ = self.registry.register_provider(provider);
            }
        }
    }

    /// Reload `Config/setting.yaml` from `config_dir`, expand env placeholders, publish into
    /// `self.config`, and register any newly added providers in `self.registry`.
    pub fn reload_runtime_config_from_disk(
        &self,
        config_dir: &std::path::Path,
    ) -> Result<RuntimeConfig> {
        let mut reloaded = crate::infra::loader::config::load_runtime_config(config_dir)?;
        reloaded.resolve();
        self.publish_runtime_config(reloaded.clone());
        self.sync_provider_registry_from_config(&reloaded);
        Ok(reloaded)
    }

    /// Canonical `theater_tts_voices` payload shared by IPC dispatch and the PC LAN sync server.
    pub fn theater_tts_voices_payload() -> serde_json::Value {
        let mut payload = crate::infra::providers::tts_kokoro_zh::kokoro_zh_voices_payload();
        if let Some(obj) = payload.as_object_mut() {
            obj.insert(
                "indexTts25".into(),
                crate::infra::providers::tts_indextts25::indextts25_voices_section(),
            );
        }
        payload
    }

    pub fn set_active_character_id(&self, id: &str) {
        if let Ok(mut guard) = self.active_character_id.write() {
            *guard = id.to_string();
        }
    }

    pub async fn tick_scheduler_from_system(
        &self,
        tick: &str,
        idle_minutes: Option<i64>,
    ) -> Result<serde_json::Value> {
        let mut payload = serde_json::json!({
            "action": "tick_scheduler",
            "tick": tick,
        });
        if let Some(idle_minutes) = idle_minutes {
            payload["idle_minutes"] = serde_json::json!(idle_minutes);
        }
        let command = AppCommand::new(
            new_protocol_id("cmd_sched"),
            "system.scheduler",
            "runtime.elaina",
            CommandKind::SettingsWrite,
        )
        .with_payload(payload)
        .with_correlation(new_protocol_id("sched"));
        self.tick_scheduler(&command).await
    }

    pub async fn tick_idle_scheduler_with_decision(
        &self,
        idle_minutes: i64,
        decision: &crate::service::agent::continuity::IdleDecision,
    ) -> Result<serde_json::Value> {
        let command = AppCommand::new(
            new_protocol_id("cmd_sched"),
            "system.scheduler",
            "runtime.elaina",
            CommandKind::SettingsWrite,
        )
        .with_payload(serde_json::json!({
            "action": "tick_scheduler",
            "tick": "idle",
            "idle_minutes": idle_minutes,
            "idle_decision": decision.as_payload(),
        }))
        .with_correlation(new_protocol_id("sched"));
        self.tick_scheduler(&command).await
    }

    /// Tick the Lumos engine. Called from the system scheduler loop alongside scheduler ticks.
    pub fn tick_lumos(self: &Arc<Self>) {
        self.tick_lumos_with_diary_generation(true);
    }

    /// Tick Lumos during app startup without immediately launching due diary work.
    pub fn tick_lumos_startup(self: &Arc<Self>) {
        self.tick_lumos_with_diary_generation(false);
    }

    fn tick_lumos_with_diary_generation(self: &Arc<Self>, allow_diary_generation: bool) {
        let (pending, diary_due, today_str) = self.tick_lumos_impl();
        self.enqueue_life_intents(pending);

        if diary_due && allow_diary_generation {
            let self_clone = self.clone();
            if tokio::runtime::Handle::try_current().is_ok() {
                tokio::spawn(async move {
                    if let Err(error) = self_clone.generate_diary_async(today_str).await {
                        tracing::error!(
                            "Failed to generate daily diary and self-reflection: {error}"
                        );
                    }
                });
            } else {
                tracing::warn!("No Tokio runtime active; skipping background diary generation");
            }
        } else if diary_due {
            tracing::info!(
                "Diary task for {today_str} is due but deferred during startup Lumos tick"
            );
        }
    }

    /// Inner tick logic of the Lumos engine (can be called synchronously from &self).
    pub fn tick_lumos_impl(&self) -> (Vec<crate::domain::life::intent::LifeIntent>, bool, String) {
        let clock = life_clock(&self.current_runtime_config());
        let (pending, diary_due, today_str) = if let Ok(mut engine) = self.lumos.write() {
            engine.config.clock = clock;
            // Sample cross-OS Tier 0 environment signals once per tick.
            let raw_sample = crate::infra::environment_sensor::sample_system_environment();
            let idle_ms = raw_sample.idle_ms;
            let prev_presence = engine.state.environment.presence;

            let current_presence = if idle_ms >= 300_000 {
                crate::domain::life::environment::UserPresence::Away
            } else if prev_presence == crate::domain::life::environment::UserPresence::Away {
                crate::domain::life::environment::UserPresence::Returning
            } else if idle_ms > 60_000 {
                crate::domain::life::environment::UserPresence::Passive
            } else {
                crate::domain::life::environment::UserPresence::Active
            };

            engine.state.environment.presence = current_presence;
            let now_utc = chrono::Utc::now();
            if current_presence == crate::domain::life::environment::UserPresence::Active
                || current_presence == crate::domain::life::environment::UserPresence::Returning
            {
                engine.state.environment.last_active_at = now_utc;
            }

            // Get local hour
            let (utc_offset_minutes, local_hour_u8) = {
                let time_ctx = &engine.state.time_context;
                (time_ctx.utc_offset_minutes, time_ctx.local_hour)
            };
            let offset = chrono::FixedOffset::east_opt(utc_offset_minutes * 60)
                .unwrap_or_else(|| chrono::FixedOffset::east_opt(0).unwrap());
            let local_now = now_utc.with_timezone(&offset);
            use chrono::Timelike;
            let local_hour = local_now.hour() as usize;

            engine.state.environment.activity_patterns.observe(
                current_presence,
                local_hour,
                &local_now.format("%Y-%m-%d").to_string(),
            );

            // Feed Tier 0 sample through PrivacyGuard -> MomentDetector -> SharedContextStream,
            // then evaluate the L0-L3 Presence engine and emit StateChanged when posture or micro-thought updates.
            if engine.state.environment.permission_granted {
                let observed = self.perception.lock().ok().map(|mut hub| {
                    hub.observe(&raw_sample, now_utc, local_hour_u8)
                });
                if let Some((sig, moments)) = observed {
                    engine.state.environment.screen_context = Some(if sig.privacy_redacted || sig.close_eyes_active {
                        "Unknown".to_string()
                    } else {
                        sig.activity.legacy_bucket().to_string()
                    });
                    if let Ok(mut presence) = self.presence.lock() {
                        let decision = presence.evaluate(&sig, &moments, now_utc);
                        if decision.posture_changed || decision.micro_thought.is_some() {
                            self.event_bus.emit_object(
                                ObjectEvent::new(
                                    new_protocol_id("evt"),
                                    "engine.presence",
                                    EventKind::StateChanged,
                                )
                                .with_payload(serde_json::json!({
                                    "posture": decision.posture,
                                    "presenceLevel": decision.presence_level,
                                    "microThought": decision.micro_thought,
                                    "lightRemarkHint": decision.light_remark_hint,
                                    "moodHint": decision.mood_hint,
                                    "closeEyes": sig.close_eyes_active,
                                    "activity": sig.activity,
                                })),
                            );
                        }
                    }
                }
            } else {
                engine.state.environment.screen_context = None;
            }

            // Perform regular engine tick (which persists when life state advances)
            let ticked = engine.tick(now_utc);
            let pending = engine.pending_life_intents();

            // Check if today's diary is due
            let today_str = local_now.format("%Y-%m-%d").to_string();
            let diary_gen_hour = engine.config.diary_generation_hour;
            let last_diary_date = engine.state.narrative.last_diary_date.clone();

            let diary_due = local_hour_u8 >= diary_gen_hour as u8
                && last_diary_date.as_ref() != Some(&today_str)
                && engine.state.lumos_task_queue.ensure_task(
                    crate::domain::life::narrative::LumosTaskKind::DiaryGeneration,
                    {
                        use chrono::Datelike;
                        local_now.ordinal()
                    },
                    &today_str,
                );

            // Avoid double synchronous fsync when engine.tick() already persisted and no diary task was added.
            if diary_due || !ticked && engine.state.environment.screen_context.is_some() {
                if let Err(e) = engine.persist_state() {
                    tracing::warn!("Failed to persist life state: {e}");
                }
            }

            let _ = engine.take_expired_life_intents();
            (pending, diary_due, today_str)
        } else {
            (Vec::new(), false, String::new())
        };
        (pending, diary_due, today_str)
    }

    /// Record a user interaction in the Lumos engine (dialogue exchange, input, etc.).
    pub fn record_life_interaction(&self) {
        if let Ok(mut engine) = self.lumos.write() {
            engine.record_interaction(chrono::Utc::now());
        }
    }

    /// Record a dialogue interaction and map explicit compliments/criticism into emotion events.
    pub fn record_life_dialogue_interaction(&self, text: Option<&str>) {
        if let Ok(mut engine) = self.lumos.write() {
            engine.record_interaction(chrono::Utc::now());
            if let Some(kind) = text.and_then(classify_dialogue_emotion_event) {
                engine.record_emotion_event(kind);
            }
        }
    }

    pub fn record_life_dialogue_turn(&self, turn_id: &str, text: &str) {
        if let Ok(mut presence) = self.presence.lock() {
            presence.mark_dialogue_turn(chrono::Utc::now());
        }
        if !self
            .get_active_character_id()
            .eq_ignore_ascii_case("elaina")
        {
            return;
        }
        let clock = life_clock(&self.current_runtime_config());
        if let Ok(mut engine) = self.lumos.write() {
            engine.config.clock = clock;
            if engine.record_dialogue_turn(turn_id, chrono::Utc::now()) {
                if let Some(kind) = classify_dialogue_emotion_event(text) {
                    engine.record_emotion_event(kind);
                }
            }
        }
    }

    pub fn record_life_emotion_event(&self, kind: EmotionEventKind) {
        if let Ok(mut engine) = self.lumos.write() {
            engine.record_emotion_event(kind);
        }
    }

    fn record_life_interruption(&self, request: InterruptionRequest) -> RecordedInterruption {
        let impact = self
            .lumos
            .write()
            .map(|mut engine| engine.record_interruption(request))
            .unwrap_or_default();
        let visible_intimacy = if impact.intimacy_loss > 0.0 {
            match self.repo.get_character_state("intimacy") {
                Ok(current) => {
                    let current = current.map(|state| state.val_num).unwrap_or(20.0);
                    let next = (current - impact.intimacy_loss).clamp(0.0, 100.0);
                    let level = classify_intimacy_level(next);
                    match self.repo.set_character_state("intimacy", level, next) {
                        Ok(()) => Some(next),
                        Err(error) => {
                            tracing::warn!(
                                "Failed to project interruption impact into visible intimacy: {error}"
                            );
                            None
                        }
                    }
                }
                Err(error) => {
                    tracing::warn!(
                        "Failed to read visible intimacy for interruption projection: {error}"
                    );
                    None
                }
            }
        } else {
            None
        };
        RecordedInterruption {
            impact,
            visible_intimacy,
        }
    }

    /// Take and clear the one-shot interruption cue from the Lumos engine.
    /// Returns a context string for the dialogue prompt, or `None` if no cue is pending.
    pub fn take_interruption_cue(&self) -> Option<String> {
        self.lumos.write().ok()?.take_interruption_cue()
    }

    /// Get a snapshot of the current life state.
    pub fn life_state_snapshot(&self) -> Result<serde_json::Value> {
        self.lumos
            .read()
            .map(|engine| engine.snapshot())
            .map_err(|_| AppError::Other("Failed to read Lumos engine state".into()))
    }

    /// Read the private internal monologue stream. It is intentionally separate from dialogue.
    pub fn internal_monologue_snapshot(
        &self,
        limit: usize,
        kind: Option<MonologueKind>,
    ) -> Result<serde_json::Value> {
        self.lumos
            .read()
            .map(|engine| engine.internal_monologue_snapshot(limit, kind))
            .map_err(|_| AppError::Other("Failed to read internal monologue".into()))
    }

    pub fn life_intents_snapshot(&self, limit: usize) -> Result<serde_json::Value> {
        self.lumos
            .read()
            .map(|engine| engine.life_intents_snapshot(limit))
            .map_err(|_| AppError::Other("Failed to read life intents".into()))
    }

    pub fn record_life_intent_outcome(&self, intent_id: &str, status: LifeIntentStatus) {
        if let Ok(mut engine) = self.lumos.write() {
            engine.mark_life_intent_outcome(intent_id, status);
        }
    }

    pub async fn dispatch(&self, command: AppCommand) -> Result<CommandResult> {
        let mut command = command;
        if command.target == "engine.dialogue"
            && matches!(
                command.kind,
                CommandKind::DialogueSendText | CommandKind::DialogueSendAudio
            )
            && command.payload.get("session_id").is_none()
        {
            if let Some(payload) = command.payload.as_object_mut() {
                payload.insert(
                    "session_id".into(),
                    serde_json::json!(self.current_runtime_config().companion.session_id),
                );
            }
        }
        let route = crate::interface::resolve_dialogue_owner(&command)?;
        let is_lumos = route
            .as_ref()
            .is_some_and(|route| route.owner == crate::interface::BusinessOwner::Lumos);
        if route.is_some() {
            let target = self.registry.get_object(&command.target)?.ok_or_else(|| {
                AppError::NotFound(format!("Target object {} not found", command.target))
            })?;
            if target.as_command_handler().is_none() {
                return Err(AppError::Unsupported(format!(
                    "Target {} does not handle dialogue",
                    command.target
                )));
            }
        }
        let mut cue_claim = LumosCueClaim {
            runtime: self,
            saved: None,
            accepted: false,
        };
        if is_lumos
            && matches!(
                command.kind,
                CommandKind::DialogueSendText | CommandKind::DialogueSendAudio
            )
        {
            // Parse policy before consuming a one-shot cue. Every transport enters here.
            if command.kind == CommandKind::DialogueSendText {
                crate::service::dialogue::turn_policy::DialogueTurnContext::from_command_payload(
                    &command.payload,
                )?;
                if command
                    .payload
                    .get("text")
                    .and_then(serde_json::Value::as_str)
                    .is_none()
                {
                    return Err(AppError::Parse("Missing text in dialogue payload".into()));
                }
            }
            let cue = if let Ok(mut engine) = self.lumos.write() {
                cue_claim.saved = engine.state.interruption_cue.clone();
                engine.take_interruption_cue()
            } else {
                None
            };
            if let Some(cue) = cue {
                let existing = command
                    .payload
                    .get("audio_context")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("");
                let augmented = format!("{existing}\n[INTERRUPTION_CUE: {cue}]");
                command.payload["audio_context"] = serde_json::json!(augmented);
            }
        }
        let mut direct_interruption = None;
        if command.kind == CommandKind::DialogueInterrupt {
            let request = if command.payload.is_null() {
                InterruptionRequest::default()
            } else {
                serde_json::from_value::<InterruptionRequest>(command.payload.clone())?
            };
            if request.kind == InterruptionKind::TurnTimeout
                && !request
                    .turn_id
                    .as_deref()
                    .is_some_and(crate::interface::is_canonical_route_id)
            {
                return Err(AppError::Parse(
                    "turn_timeout requires a canonical target turn_id".into(),
                ));
            }
            for (field, value) in [
                ("interruption turn_id", request.turn_id.as_deref()),
                ("interruption speech_id", request.speech_id.as_deref()),
            ] {
                if let Some(value) = value {
                    crate::interface::validate_route_id(field, value)?;
                }
            }
            let recorded = if is_lumos {
                self.record_life_interruption(request.clone())
            } else {
                RecordedInterruption {
                    impact: InterruptionImpact::default(),
                    visible_intimacy: None,
                }
            };

            // A timeout is scoped to one dialogue turn. Dropping that turn's
            // reply future cancels its own DialogueTurnStreamEmitter (and therefore
            // its own speech id). Sending the legacy `speech_id: all` command
            // here would incorrectly silence unrelated windows and sessions.
            if request.kind != InterruptionKind::TurnTimeout {
                if let (Some(speech_id), Ok(Some(obj))) = (
                    request.speech_id.as_deref(),
                    self.registry.get_object("engine.multimodal"),
                ) {
                    if let Some(handler) = obj.as_command_handler() {
                        let cancel_cmd = AppCommand::new(
                            crate::interface::new_protocol_id("cmd"),
                            "runtime.elaina",
                            "engine.multimodal",
                            CommandKind::SpeechCancel,
                        )
                        .with_payload(serde_json::json!({
                            "speech_id": speech_id,
                            "turn_id": request.turn_id,
                            "reason": request.kind,
                            "session_id": route.as_ref().and_then(|route| route.session_id.clone()),
                            "surface_mode": "companion",
                        }));

                        let _ = handler.handle_command(cancel_cmd).await;
                    }
                }
            }

            if !matches!(
                request.kind,
                InterruptionKind::DirectSend | InterruptionKind::TurnTimeout
            ) {
                return Ok(CommandResult::finished(
                    &command,
                    serde_json::json!({
                        "interruption_kind": request.kind,
                        "relationship_impact": recorded.impact,
                        "visible_intimacy": recorded.visible_intimacy,
                    }),
                ));
            }
            direct_interruption = Some((request.kind, recorded));
        }

        let target_id = &command.target;
        let mut result = if target_id == &self.metadata.id {
            self.handle_command(command.clone()).await?
        } else if let Some(obj) = self.registry.get_object(target_id)? {
            if let Some(handler) = obj.as_command_handler() {
                handler.handle_command(command.clone()).await?
            } else if let Some(capability) = self.registry.get_capability(target_id)? {
                let capability_event = |status, event: &str| {
                    ObjectEvent::new(
                        new_protocol_id("evt_cap"),
                        "runtime.elaina",
                        EventKind::OutputDelta,
                    )
                    .with_target(target_id.clone())
                    .with_status(status)
                    .with_correlation(command.correlation_id.clone().unwrap_or_default())
                    .with_causation(command.id.clone())
                    .with_payload(serde_json::json!({
                        "capability_id": target_id,
                        "event": event,
                    }))
                };
                // ── Emit capability lifecycle: started ─────────────────
                self.event_bus.emit_object(capability_event(
                    OperationStatus::Started,
                    "capability_started",
                ));

                let exec_result = capability
                    .execute(CapabilityInput {
                        payload: command.payload.clone(),
                        context: serde_json::json!({
                            "command_id": command.id.clone(),
                            "source": command.source.clone(),
                            "target": command.target.clone(),
                            "kind": command.kind.clone(),
                            "correlation_id": command.correlation_id.clone(),
                            "causation_id": command.causation_id.clone(),
                        }),
                    })
                    .await;

                match exec_result {
                    Ok(output) => {
                        // ── Emit capability lifecycle: finished ────────
                        self.event_bus.emit_object(capability_event(
                            OperationStatus::Finished,
                            "capability_finished",
                        ));
                        CommandResult::finished(&command, output.payload)
                    }
                    Err(error) => {
                        // ── Emit capability lifecycle: failed ──────────
                        self.event_bus.emit_object(
                            capability_event(OperationStatus::Failed, "capability_failed")
                                .with_error(ProtocolError::from(&error)),
                        );
                        return Err(error);
                    }
                }
            } else {
                return Err(AppError::Unsupported(format!(
                    "Object {} does not handle commands",
                    target_id
                )));
            }
        } else {
            return Err(AppError::NotFound(format!(
                "Target object {} not found",
                target_id
            )));
        };
        if let Some((kind, recorded)) = direct_interruption {
            if result.ok {
                result.payload = serde_json::json!({
                    "interruption_kind": kind,
                    "relationship_impact": recorded.impact,
                    "visible_intimacy": recorded.visible_intimacy,
                });
            }
        }
        cue_claim.accepted = result.ok;
        if result.ok
            && is_lumos
            && matches!(
                command.kind,
                CommandKind::DialogueSendText | CommandKind::DialogueSendAudio
            )
        {
            if let Ok(mut clock) = self.lumos_last_user_activity.lock() {
                *clock = std::time::Instant::now();
            }
        }
        Ok(result)
    }

    pub fn lumos_idle_minutes(&self) -> u64 {
        self.lumos_last_user_activity
            .lock()
            .map(|clock| clock.elapsed().as_secs() / 60)
            .unwrap_or(0)
    }
}

impl AppObject for AppRuntime {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }

    fn as_command_handler(&self) -> Option<&dyn CommandHandler> {
        Some(self)
    }
}

impl AgentRuntimePort for AppRuntime {
    fn dispatch_command<'a>(
        &'a self,
        command: AppCommand,
    ) -> futures::future::BoxFuture<'a, Result<CommandResult>> {
        Box::pin(async move { self.dispatch(command).await })
    }

    fn active_character_id(&self) -> String {
        self.get_active_character_id()
    }

    fn handbook_context(&self, query: &str) -> Result<serde_json::Value> {
        // Borrow: a full read clones the ever-growing edit history every turn.
        self.handbook.with(&self.get_active_character_id(), |doc| {
            Ok(doc.dialogue_context(query))
        })
    }

    fn shared_context_snapshot(&self) -> Result<serde_json::Value> {
        self.perception
            .lock()
            .map(|hub| hub.prompt_snapshot(chrono::Utc::now()))
            .map_err(|_| crate::AppError::Other("PerceptionHub is unavailable".into()))
    }

    fn record_companion_turn(&self, turn_id: &str, text: &str) -> Result<()> {
        self.record_life_dialogue_turn(turn_id, text);
        Ok(())
    }

    fn companion_state(&self) -> Result<serde_json::Value> {
        if !self
            .get_active_character_id()
            .eq_ignore_ascii_case("elaina")
        {
            return Ok(serde_json::Value::Null);
        }
        let engine = self
            .lumos
            .read()
            .map_err(|_| crate::AppError::Other("Lumos state is unavailable".into()))?;
        if !engine.config.enabled {
            return Ok(serde_json::Value::Null);
        }
        Ok(serde_json::to_value(engine.companion_state())?)
    }

    fn effective_skin(&self) -> String {
        self.wardrobe_state
            .read()
            .map(|state| state.effective_skin.clone())
            .unwrap_or_default()
    }

    fn previous_committed_skin(&self) -> Option<String> {
        self.wardrobe_state
            .read()
            .ok()
            .and_then(|state| state.previous_committed_skin.clone())
    }

    fn commit_skin<'a>(
        &'a self,
        skin_path: &'a str,
    ) -> futures::future::BoxFuture<'a, Result<serde_json::Value>> {
        Box::pin(async move { self.commit_skin_direct(skin_path).await })
    }
}

impl AppRuntime {
    /// Resolves a read-only local gallery image strictly within the card's bound gallery directory.
    pub fn resolve_theater_gallery_image_file(
        &self,
        card_id: &str,
        rel_path: &str,
    ) -> Option<PathBuf> {
        self.theater
            .resolve_card_gallery_image_file(card_id, rel_path)
    }
}

impl CommandHandler for AppRuntime {
    fn handle_command<'a>(
        &'a self,
        command: AppCommand,
    ) -> futures::future::BoxFuture<'a, Result<CommandResult>> {
        Box::pin(async move {
            let payload = match command.kind {
                CommandKind::SettingsRead => self.handle_settings_read_async(&command).await?,
                CommandKind::SettingsWrite => self.handle_settings_write(&command).await?,
                CommandKind::StateUpdate => self.handle_state_update(&command)?,
                CommandKind::KnowledgeSearch => self.handle_knowledge_command(&command)?,
                _ => {
                    return Err(AppError::Unsupported(format!(
                        "Command kind {:?} not supported by AppRuntime",
                        command.kind
                    )))
                }
            };
            Ok(CommandResult::finished(&command, payload))
        })
    }
}

fn life_clock(config: &RuntimeConfig) -> crate::domain::life::activity::LifeClock {
    let lumos = &config.lumos;
    crate::domain::life::activity::LifeClock {
        timezone_offset_minutes: lumos.timezone_offset_minutes,
        custom_time_enabled: lumos.custom_time_enabled,
        custom_hour: lumos.custom_hour,
        custom_day_of_week: lumos.custom_day_of_week,
        custom_season: lumos.custom_season.clone(),
    }
}
