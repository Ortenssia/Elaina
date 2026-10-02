// Core runtime module — struct, initialization, and command dispatch.
// Handler methods live in submodules by responsibility.
// See Docs/OBJECT_ARCHITECTURE_STATUS.md#file-length-guidelines for the split policy.

pub(crate) mod diary;
mod executor;
pub mod helpers;
mod readiness_gate;
mod scheduler_bridge;
pub(crate) mod settings;
pub mod stardust;
mod stardust_agent_tools;
mod stardust_code_host;
#[cfg(test)]
mod tests;
mod tts_scan;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

use crate::domain::life::{
    classify_dialogue_emotion_event,
    emotion::EmotionEventKind,
    intent::LifeIntentStatus,
    internal_monologue::MonologueKind,
    interruption::{InterruptionImpact, InterruptionKind, InterruptionRequest},
    LifeConfig,
};
use crate::domain::memory::rules::classify_intimacy_level;
use crate::domain::task::{ActionPlanStore, TaskStore};
use crate::engine::life::LumosEngine;
use crate::infra::database::json_conversation::JsonConversationStore;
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
use crate::interface::security::SecurityDecision;
use crate::interface::ActivityStore;
use crate::interface::{new_protocol_id, EventKind, ObjectEvent, OperationStatus, ProtocolError};
use crate::runtime::stardust::StardustPlatform;
use crate::service::coding_agent::adapter_registry::AdapterRegistry;
use crate::service::proactive_os::ProactiveModeId;
use crate::{AppError, Result};

use crate::infra::agent_profile_store::JsonAgentProfileStore;
use crate::interface::security::SecurityGuard;
pub(crate) use crate::runtime::settings::config::WardrobeState;
use helpers::*;

pub struct AppRuntime {
    pub metadata: ObjectMetadata,
    pub registry: Arc<ObjectRegistry>,
    pub event_bus: EventBus,
    pub config: Arc<RwLock<RuntimeConfig>>,
    pub repo: Arc<dyn MemoryRepo>,
    pub active_character_id: RwLock<String>,
    pub vfs_mount: Arc<crate::infra::vfs::VfsMount>,
    pub security_guard: SecurityGuard,
    pub agent_profile_store: Arc<JsonAgentProfileStore>,
    pub stardust: StardustPlatform,
    pub model_catalog: Arc<ModelCatalogStore>,
    pub handbook: Arc<crate::infra::database::handbook::HandbookStore>,
    pub(crate) tts_exports: crate::infra::providers::local_tts::export_job::ExportJobs,
    pub tasks: TaskStore,
    pub action_plans: ActionPlanStore,
    pub scheduler: SchedulerStore,
    pub scheduler_state_path: PathBuf,
    pub proactive_mode: RwLock<ProactiveModeId>,
    pub lumos: RwLock<LumosEngine>,
    lumos_last_user_activity: Mutex<std::time::Instant>,
    pub adapter_registry: Arc<AdapterRegistry>,
    pub wardrobe_state: Arc<RwLock<WardrobeState>>,
    pub wardrobe_operation: Arc<tokio::sync::Mutex<()>>,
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
        activity_store: Arc<dyn ActivityStore>,
    ) -> Self {
        Self::new_with_root(
            config,
            repo,
            event_bus,
            vfs_mount,
            &get_project_root(),
            activity_store,
        )
    }

    pub fn new_with_root(
        config: RuntimeConfig,
        repo: Arc<dyn MemoryRepo>,
        event_bus: EventBus,
        vfs_mount: Arc<crate::infra::vfs::VfsMount>,
        project_root: &std::path::Path,
        activity_store: Arc<dyn ActivityStore>,
    ) -> Self {
        let characters_dir = project_root.join("Characters");
        let elaina_world_dir = characters_dir.join("Elaina").join("World");
        let config_dir = project_root.join("Config");
        let catalog = CharacterCatalog::scan(&characters_dir);
        let default_id = catalog.first_id().unwrap_or_else(|| "elaina".to_string());
        let task_records = repo.list_task_records().unwrap_or_else(|error| {
            tracing::warn!("Failed to restore task records: {error}");
            Vec::new()
        });
        let action_plans = repo.list_action_plans().unwrap_or_else(|error| {
            tracing::warn!("Failed to restore action plans: {error}");
            Vec::new()
        });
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
        let agent_profile_store = Arc::new(JsonAgentProfileStore::new(&config_dir));
        if let Err(error) = agent_profile_store.load() {
            tracing::warn!("Failed to load agent profiles, starting fresh: {error}");
        }
        let conversation_store_path = project_root
            .join("Data")
            .join("Runtime")
            .join("Stardust")
            .join("conversations.json");
        let conversation_store = Arc::new(JsonConversationStore::open(&conversation_store_path).unwrap_or_else(
            |error| {
                tracing::error!(
                    path = %conversation_store_path.display(),
                    "Failed to open Stardust conversation session store; Stardust conversation is unavailable: {error}"
                );
                JsonConversationStore::unavailable(&conversation_store_path, error.to_string())
            },
        ));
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
            security_guard: SecurityGuard::new(),
            agent_profile_store,
            stardust: StardustPlatform::new(conversation_store, activity_store),
            model_catalog,
            handbook: Arc::new(crate::infra::database::handbook::HandbookStore::new(
                project_root,
            )),
            tts_exports: crate::infra::providers::local_tts::export_job::ExportJobs::new(
                project_root,
            ),
            tasks: TaskStore::from_records(task_records),
            action_plans: ActionPlanStore::from_plans(action_plans),
            scheduler,
            scheduler_state_path,
            proactive_mode: RwLock::new(ProactiveModeId::default()),
            lumos: RwLock::new(lumos),
            lumos_last_user_activity: Mutex::new(std::time::Instant::now()),
            adapter_registry: Arc::new(AdapterRegistry::new()),
            wardrobe_state: Arc::new(RwLock::new(WardrobeState::new(
                config.companion.skin.clone(),
            ))),
            wardrobe_operation: Arc::new(tokio::sync::Mutex::new(())),
        };
        let workbench_config = runtime.config.clone();
        runtime.stardust.compose_workbench_chat(
            crate::service::stardust::workbench::WorkbenchChatService::new(
                project_root,
                Arc::new(move || {
                    workbench_config
                        .read()
                        .map(|config| config.clone())
                        .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
                }),
                runtime.event_bus.clone(),
            ),
        );
        runtime.stardust.compose_resources(
            crate::service::stardust::resources::StardustResourcesService::new(project_root),
        );
        if let (Ok(chat), Ok(resources)) = (
            runtime.stardust.workbench_chat(),
            runtime.stardust.resources(),
        ) {
            if let Err(error) = chat.attach_resource_context(resources) {
                tracing::error!("Could not attach Stardust resource context: {error}");
            }
        }
        let drawing_config = runtime.config.clone();
        runtime.stardust.compose_drawing(
            crate::service::stardust::drawing::StardustDrawingService::new(
                project_root,
                Arc::new(move || {
                    drawing_config
                        .read()
                        .map(|config| config.clone())
                        .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
                }),
            ),
        );
        let agent_config = runtime.config.clone();
        runtime
            .stardust
            .compose_agent(crate::service::stardust::agent::StardustAgentService::new(
                project_root,
                Arc::new(move || {
                    agent_config
                        .read()
                        .map(|config| config.clone())
                        .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
                }),
                None,
            ));
        let code_config = runtime.config.clone();
        runtime.stardust.compose_code(
            crate::infra::stardust_code::StardustCodeHarness::new(
                project_root,
                Arc::new(move || {
                    code_config.read().map(|config| config.clone())
                        .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
                }),
            ).and_then(|harness| crate::service::stardust::code::StardustCodeService::new(
                project_root, Arc::new(harness), None,
            )),
        );
        runtime.reconcile_queued_life_intents_on_startup();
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
        let (pending, diary_due, today_str, expired) = if let Ok(mut engine) = self.lumos.write() {
            engine.config.clock = clock;
            // Update environment state
            let idle_ms = win_sensing::get_system_idle_ms();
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

            // Screen context mapping
            if engine.state.environment.permission_granted && cfg!(target_os = "windows") {
                if let Some(title) = win_sensing::get_focused_window_title() {
                    let title_lower = title.to_lowercase();
                    let classification = if title_lower.contains("visual studio")
                        || title_lower.contains("code")
                        || title_lower.contains("rustrover")
                        || title_lower.contains("clion")
                        || title_lower.contains("rider")
                        || title_lower.contains("eclipse")
                        || title_lower.contains("idea")
                    {
                        "Editor".to_string()
                    } else if title_lower.contains("steam")
                        || title_lower.contains("game")
                        || title_lower.contains("genshin")
                        || title_lower.contains("minecraft")
                        || title_lower.contains("cyberpunk")
                    {
                        "Game".to_string()
                    } else if title_lower.contains("chrome")
                        || title_lower.contains("edge")
                        || title_lower.contains("firefox")
                        || title_lower.contains("opera")
                        || title_lower.contains("browser")
                    {
                        "Browser".to_string()
                    } else {
                        "Other".to_string()
                    };
                    engine.state.environment.screen_context = Some(classification);
                } else {
                    engine.state.environment.screen_context = Some("Unknown".to_string());
                }
            } else {
                engine.state.environment.screen_context = None;
            }

            // Perform regular engine tick
            engine.tick(now_utc);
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

            if let Err(e) = engine.persist_state() {
                tracing::warn!("Failed to persist life state: {e}");
            }

            let expired = engine.take_expired_life_intents();
            (pending, diary_due, today_str, expired)
        } else {
            (Vec::new(), false, String::new(), Vec::new())
        };
        if let Err(error) = self.reconcile_expired_life_intents(&expired) {
            tracing::warn!("Failed to reconcile expired LifeIntent work: {error}");
        }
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

    pub fn record_life_intent_task_outcome(&self, task_id: &str, status: LifeIntentStatus) {
        if let Ok(mut engine) = self.lumos.write() {
            engine.mark_life_intent_task_outcome(task_id, status);
        }
    }

    /// Enforce capability descriptor metadata policy (Fix 2 + Step 5).
    ///
    /// If the command targets a registered capability, reads its descriptor
    /// metadata and adjusts the decision:
    /// - `requires_grant: true` → deny-by-default unless source is statically
    ///   allowed or a SecurityGrant matches
    /// - `sensitivity: dangerous` + agent.* source → always deny unless grant
    fn apply_capability_metadata_policy(
        &self,
        decision: &mut SecurityDecision,
        command: &AppCommand,
    ) {
        let target = &command.target;
        if !target.starts_with("capability.") {
            return;
        }

        // Read descriptor metadata
        let (requires_grant, sensitivity) = match self.registry.get_capability(target) {
            Ok(Some(cap)) => {
                let desc = cap.descriptor();
                let requires_grant = desc
                    .extra
                    .get("requires_grant")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                let sensitivity = desc
                    .extra
                    .get("sensitivity")
                    .and_then(serde_json::Value::as_str)
                    .map(|s| s.to_string());
                (requires_grant, sensitivity)
            }
            _ => return,
        };

        // Sources that may invoke requires_grant capabilities without
        // a user SecurityGrant. These are internal system services.
        let is_system_source =
            command.source.starts_with("system.") || command.source == "runtime.elaina";

        // Preserve a positive, explicit ACL decision. `decision.allowed` alone
        // is not sufficient here because unprotected/custom command kinds are
        // default-open; those must still require a ledger grant when their
        // target capability says `requires_grant`.
        let statically_allowed = decision.protected && decision.allowed;

        // ── requires_grant: deny-by-default ──────────────────────
        if requires_grant {
            decision.protected = true;
            if !is_system_source && !statically_allowed {
                // Deny now; the SecurityGrant lookup in
                // authorize_command_with_audit may override this.
                decision.allowed = false;
                decision.reason = format!(
                    "Capability '{}' requires an explicit security grant for source '{}'",
                    target, command.source
                );
            }
        }

        // ── Sensitivity: dangerous + agent.* → always require grant ──
        if sensitivity.as_deref() == Some("dangerous") && command.source.starts_with("agent.") {
            decision.protected = true;
            if !is_system_source {
                decision.allowed = false;
                decision.reason = format!(
                    "Dangerous capability '{}' requires an explicit security grant for agent principal '{}'",
                    target, command.source
                );
            }
        }
    }

    pub fn authorize_command(&self, command: &AppCommand) -> Result<()> {
        self.security_guard.check_permission(command)
    }

    pub fn authorize_command_with_audit(&self, command: &AppCommand) -> SecurityDecision {
        let mut decision = self.security_guard.authorize(command);

        // ── Capability metadata policy (Fix 2) ─────────────────────
        // If the command targets a registered capability whose descriptor
        // requires a grant, mark the decision as protected so the
        // SecurityGrant lookup path activates.
        self.apply_capability_metadata_policy(&mut decision, command);

        if decision.protected && !decision.allowed {
            match self.repo.get_security_grant_candidates(
                &decision.source,
                &decision.target,
                &decision.kind,
            ) {
                Ok(grants) => {
                    if let Some(grant) = grants
                        .into_iter()
                        .find(|grant| security_grant_matches_command(grant, command))
                    {
                        decision.allowed = true;
                        decision.reason = format!(
                            "Caller '{}' is authorized by security grant #{} for target '{}'",
                            decision.source, grant.id, decision.target
                        );
                        decision.allowed_sources.push(format!("grant:{}", grant.id));
                    }
                }
                Err(error) => {
                    tracing::warn!("Failed to read security grants: {error}");
                }
            }
        }
        self.audit_security_decision(command, &decision);
        decision
    }

    pub async fn dispatch(&self, command: AppCommand) -> Result<CommandResult> {
        let decision = self.authorize_command_with_audit(&command);
        if !decision.allowed {
            let error = decision.into_result().unwrap_err();
            let proto_err = ProtocolError::from(&error);
            return Ok(CommandResult::failed(&command, proto_err));
        }

        self.dispatch_authorized(command, decision).await
    }

    pub async fn dispatch_authorized(
        &self,
        command: AppCommand,
        decision: SecurityDecision,
    ) -> Result<CommandResult> {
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
            if request.kind == InterruptionKind::TurnTimeout {
                let Some(turn_id) = request.turn_id.as_deref() else {
                    return Err(AppError::Parse(
                        "turn_timeout requires a canonical target turn_id".into(),
                    ));
                };
                if !crate::interface::is_canonical_route_id(turn_id) {
                    return Err(AppError::Parse(
                        "turn_timeout requires a canonical target turn_id".into(),
                    ));
                }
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
                let speech_id = request
                    .speech_id
                    .as_deref()
                    .filter(|value| crate::interface::is_canonical_route_id(value));
                if request.speech_id.is_some() && speech_id.is_none() {
                    return Err(AppError::Parse(
                        "Dialogue interruption speech_id must be canonical".into(),
                    ));
                }
                if let (Some(speech_id), Ok(Some(obj))) =
                    (speech_id, self.registry.get_object("engine.multimodal"))
                {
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
                            "surface_mode": if is_lumos { "companion" } else { "stardust" },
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
                // ── Emit capability lifecycle: started ─────────────────
                self.event_bus.emit_object(
                    ObjectEvent::new(
                        new_protocol_id("evt_cap"),
                        "runtime.elaina",
                        EventKind::OutputDelta,
                    )
                    .with_target(target_id.clone())
                    .with_status(OperationStatus::Started)
                    .with_correlation(command.correlation_id.clone().unwrap_or_default())
                    .with_causation(command.id.clone())
                    .with_payload(serde_json::json!({
                        "capability_id": target_id,
                        "event": "capability_started",
                    })),
                );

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
                            "security": decision.to_context_value(),
                        }),
                    })
                    .await;

                match exec_result {
                    Ok(output) => {
                        // ── Emit capability lifecycle: finished ────────
                        self.event_bus.emit_object(
                            ObjectEvent::new(
                                new_protocol_id("evt_cap"),
                                "runtime.elaina",
                                EventKind::OutputDelta,
                            )
                            .with_target(target_id.clone())
                            .with_status(OperationStatus::Finished)
                            .with_correlation(command.correlation_id.clone().unwrap_or_default())
                            .with_causation(command.id.clone())
                            .with_payload(serde_json::json!({
                                "capability_id": target_id,
                                "event": "capability_finished",
                            })),
                        );
                        CommandResult::finished(&command, output.payload)
                    }
                    Err(error) => {
                        // ── Emit capability lifecycle: failed ──────────
                        self.event_bus.emit_object(
                            ObjectEvent::new(
                                new_protocol_id("evt_cap"),
                                "runtime.elaina",
                                EventKind::OutputDelta,
                            )
                            .with_target(target_id.clone())
                            .with_status(OperationStatus::Failed)
                            .with_correlation(command.correlation_id.clone().unwrap_or_default())
                            .with_causation(command.id.clone())
                            .with_error(ProtocolError::from(&error))
                            .with_payload(serde_json::json!({
                                "capability_id": target_id,
                                "event": "capability_failed",
                            })),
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

    fn audit_security_decision(&self, command: &AppCommand, decision: &SecurityDecision) {
        if !decision.protected && decision.allowed {
            return;
        }

        if let Err(error) = self.repo.append_security_audit(
            decision,
            command.correlation_id.as_deref(),
            command.causation_id.as_deref(),
        ) {
            tracing::warn!("Failed to persist security audit decision: {error}");
        }

        let status = if decision.allowed {
            OperationStatus::Finished
        } else {
            OperationStatus::Failed
        };
        let mut event = ObjectEvent::new(
            new_protocol_id("sec"),
            "security.guard",
            EventKind::SecurityAudit,
        )
        .with_target(command.target.clone())
        .with_status(status)
        .with_payload(decision.to_context_value());

        if let Some(correlation_id) = &command.correlation_id {
            event = event.with_correlation(correlation_id.clone());
        }
        if let Some(causation_id) = &command.causation_id {
            event = event.with_causation(causation_id.clone());
        }
        if !decision.allowed {
            let error = decision.into_result().unwrap_err();
            event = event.with_error(ProtocolError::from(&error));
        }

        self.event_bus.emit_object(event);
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

impl CommandHandler for AppRuntime {
    fn handle_command<'a>(
        &'a self,
        command: AppCommand,
    ) -> futures::future::BoxFuture<'a, Result<CommandResult>> {
        Box::pin(async move {
            let payload = match command.kind {
                CommandKind::SettingsRead => self.handle_settings_read(&command)?,
                CommandKind::SettingsWrite => self.handle_settings_write(&command).await?,
                CommandKind::StateUpdate => self.handle_state_update(&command)?,
                CommandKind::KnowledgeSearch => self.handle_knowledge_command(&command)?,
                CommandKind::PluginInvoke => self.handle_plugin_invoke(&command).await?,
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

#[cfg(target_os = "windows")]
mod win_sensing {
    use std::ffi::c_void;

    #[repr(C)]
    struct LASTINPUTINFO {
        cb_size: u32,
        dw_time: u32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetLastInputInfo(plii: *mut LASTINPUTINFO) -> i32;
        fn GetForegroundWindow() -> *mut c_void;
        fn GetWindowTextW(hwnd: *mut c_void, lp_string: *mut u16, n_max_count: i32) -> i32;
        fn GetTickCount() -> u32;
    }

    pub fn get_system_idle_ms() -> u64 {
        let mut lii = LASTINPUTINFO {
            cb_size: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dw_time: 0,
        };
        unsafe {
            if GetLastInputInfo(&mut lii) != 0 {
                let tick = GetTickCount();
                if tick >= lii.dw_time {
                    (tick - lii.dw_time) as u64
                } else {
                    ((u32::MAX - lii.dw_time) + tick) as u64
                }
            } else {
                0
            }
        }
    }

    pub fn get_focused_window_title() -> Option<String> {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.is_null() {
                return None;
            }
            let mut buf = vec![0u16; 256];
            let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), 256);
            if len > 0 {
                Some(String::from_utf16_lossy(&buf[..len as usize]))
            } else {
                None
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod win_sensing {
    use crate::infra::coding_agent::tool_discovery::find_command;
    use std::process::Command;

    pub fn get_system_idle_ms() -> u64 {
        if find_command("xprintidle").is_some() {
            if let Ok(output) = Command::new("xprintidle").output() {
                if output.status.success() {
                    let out_str = String::from_utf8_lossy(&output.stdout);
                    if let Ok(ms) = out_str.trim().parse::<u64>() {
                        return ms;
                    }
                }
            }
        }
        0
    }

    pub fn get_focused_window_title() -> Option<String> {
        if find_command("xdotool").is_some() {
            if let Ok(output) = Command::new("xdotool")
                .args(["getwindowfocus", "getwindowname"])
                .output()
            {
                if output.status.success() {
                    let title = String::from_utf8_lossy(&output.stdout).trim().to_string();
                    if !title.is_empty() {
                        return Some(title);
                    }
                }
            }
        }
        None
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
