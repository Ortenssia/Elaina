use super::*;
use crate::domain::task::TaskStatus;
use crate::infra::database::postgres_activity::PostgresActivityRepository;
use crate::infra::database::postgres_memory::PostgresMemoryRepository;
use crate::infra::loader::config::RuntimeConfig;
use crate::interface::command::{AppCommand, CommandKind, CommandResult};
use crate::interface::event_types::AppEvent;
use crate::interface::OperationStatus;
use crate::interface::{
    Capability, CapabilityDescriptor, CapabilityKind, CapabilityOutput, ProtocolErrorKind,
};
use crate::service::memory::profile_builder::build_memory_profile;
use futures::future::BoxFuture;
use serde_json::Value;
use std::sync::{Arc, Mutex};

struct SecurityContextProbe {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
    seen_context: Mutex<Option<Value>>,
}

impl SecurityContextProbe {
    fn new() -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.camera_capture",
                ObjectType::Capability,
                "Camera Capture Probe",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.camera_capture".into(),
                kind: CapabilityKind::CameraCapture,
                name: "Camera Capture Probe".into(),
                input_schema: Value::Null,
                output_schema: Value::Null,
                description: String::new(),
                extra: serde_json::json!({ "source": "test.security" }),
            },
            seen_context: Mutex::new(None),
        }
    }

    fn seen_security(&self) -> Option<Value> {
        self.seen_context
            .lock()
            .ok()
            .and_then(|context| context.clone())
            .and_then(|context| context.get("security").cloned())
    }
}

impl AppObject for SecurityContextProbe {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for SecurityContextProbe {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            *self.seen_context.lock().unwrap() = Some(input.context);
            Ok(CapabilityOutput {
                payload: serde_json::json!({"ok": true}),
                artifacts: Vec::new(),
            })
        })
    }
}

struct AsyncAcceptedHandler {
    metadata: ObjectMetadata,
    event_bus: EventBus,
}

struct ImmediateCommandHandler {
    metadata: ObjectMetadata,
}

struct WerewolfControllerHandler {
    metadata: ObjectMetadata,
    invalid: bool,
    calls: Mutex<Vec<String>>,
}

impl WerewolfControllerHandler {
    fn valid() -> Self {
        Self::new(false)
    }

    fn invalid() -> Self {
        Self::new(true)
    }

    fn new(invalid: bool) -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "engine.dialogue",
                ObjectType::Engine,
                "Werewolf Controller Test Engine",
            ),
            invalid,
            calls: Mutex::new(Vec::new()),
        }
    }

    fn participant_calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl AppObject for WerewolfControllerHandler {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }

    fn as_command_handler(&self) -> Option<&dyn CommandHandler> {
        Some(self)
    }
}

impl CommandHandler for WerewolfControllerHandler {
    fn handle_command<'a>(&'a self, command: AppCommand) -> BoxFuture<'a, Result<CommandResult>> {
        Box::pin(async move {
            if command.payload["output_schema"].is_null() {
                return Err(AppError::Parse(
                    "missing constrained controller output schema".into(),
                ));
            }
            if self.invalid {
                return Ok(CommandResult::finished(
                    &command,
                    serde_json::json!("not decision json"),
                ));
            }
            let content = command.payload["messages"][0]["content"]
                .as_str()
                .ok_or_else(|| AppError::Parse("missing controller context".into()))?;
            let context: Value = serde_json::from_str(content)?;
            let participant = context["participant_id"]
                .as_str()
                .ok_or_else(|| AppError::Parse("missing controller participant".into()))?;
            self.calls.lock().unwrap().push(participant.to_string());
            let projection = &context["projection"];
            let schema_id = context["legal_schemas"][0]["id"]
                .as_str()
                .ok_or_else(|| AppError::Parse("missing controller schema".into()))?;
            let living = projection["players"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|player| player["alive"].as_bool().unwrap_or(false))
                .filter_map(|player| player["id"].as_str())
                .collect::<Vec<_>>();
            let first_other = || {
                living
                    .iter()
                    .copied()
                    .find(|id| *id != participant)
                    .unwrap_or(participant)
            };
            let payload = match schema_id {
                "night_action" => match projection["user"]["role"].as_str().unwrap_or("") {
                    "wolf" => {
                        let known_wolves = projection["known_wolves"]
                            .as_array()
                            .cloned()
                            .unwrap_or_default();
                        let target = living
                            .iter()
                            .copied()
                            .find(|id| {
                                *id != "user"
                                    && *id != participant
                                    && !known_wolves.iter().any(|wolf| wolf.as_str() == Some(*id))
                            })
                            .unwrap_or_else(first_other);
                        serde_json::json!({"target": target})
                    }
                    "seer" => serde_json::json!({"target": first_other()}),
                    "witch" => {
                        serde_json::json!({"save": false, "poison_target": null})
                    }
                    "guard" => {
                        let last_guarded = projection["guard"]["last_guarded_target"].as_str();
                        let target = living
                            .iter()
                            .copied()
                            .find(|id| Some(*id) != last_guarded)
                            .unwrap_or_else(first_other);
                        serde_json::json!({"target": target})
                    }
                    _ => serde_json::json!({}),
                },
                "vote" | "hunter_shoot" => {
                    serde_json::json!({"target": first_other()})
                }
                other => {
                    return Err(AppError::Parse(format!(
                        "unsupported test controller schema '{other}'"
                    )))
                }
            };
            let reply = serde_json::json!({
                "schema_id": schema_id,
                "payload": payload,
            })
            .to_string();
            Ok(CommandResult::finished(&command, serde_json::json!(reply)))
        })
    }
}

impl ImmediateCommandHandler {
    fn new(id: &str) -> Self {
        Self {
            metadata: ObjectMetadata::new(id, ObjectType::Engine, "Immediate Test Engine"),
        }
    }
}

impl AppObject for ImmediateCommandHandler {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }

    fn as_command_handler(&self) -> Option<&dyn CommandHandler> {
        Some(self)
    }
}

impl CommandHandler for ImmediateCommandHandler {
    fn handle_command<'a>(&'a self, command: AppCommand) -> BoxFuture<'a, Result<CommandResult>> {
        Box::pin(async move {
            Ok(CommandResult::finished(
                &command,
                serde_json::json!({"handled": true}),
            ))
        })
    }
}

impl AsyncAcceptedHandler {
    fn new(event_bus: EventBus) -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "engine.async_test",
                ObjectType::Engine,
                "Async Test Engine",
            ),
            event_bus,
        }
    }
}

impl AppObject for AsyncAcceptedHandler {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }

    fn as_command_handler(&self) -> Option<&dyn CommandHandler> {
        Some(self)
    }
}

impl CommandHandler for AsyncAcceptedHandler {
    fn handle_command<'a>(&'a self, command: AppCommand) -> BoxFuture<'a, Result<CommandResult>> {
        Box::pin(async move {
            let event_bus = self.event_bus.clone();
            let correlation_id = command.correlation_id.clone();
            let causation_id = command.id.clone();
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                let mut event = ObjectEvent::new(
                    new_protocol_id("evt"),
                    "engine.async_test",
                    EventKind::CapabilityFinished,
                )
                .with_target("runtime.action_loop")
                .with_status(OperationStatus::Finished)
                .with_causation(causation_id)
                .with_payload(serde_json::json!({
                    "async_terminal": true
                }));
                if let Some(correlation_id) = correlation_id {
                    event = event.with_correlation(correlation_id);
                }
                event_bus.emit_object(event);
            });
            Ok(CommandResult::accepted(&command))
        })
    }
}

fn test_runtime() -> (Arc<AppRuntime>, tokio::sync::broadcast::Receiver<AppEvent>) {
    let root = std::env::temp_dir().join(format!(
        "elaina_runtime_test_{}",
        crate::interface::new_protocol_id("root")
    ));
    test_runtime_at(&root)
}

#[path = "tests/model_catalog.rs"]
mod model_catalog;

#[path = "tests/tts_export.rs"]
mod tts_export;

fn test_runtime_at(
    root: &std::path::Path,
) -> (Arc<AppRuntime>, tokio::sync::broadcast::Receiver<AppEvent>) {
    let (event_bus, rx) = EventBus::new(16);
    let repo = Arc::new(PostgresMemoryRepository::new_for_tests().unwrap());
    let activity_store = Arc::new(PostgresActivityRepository::new(repo.database().clone()));
    let runtime = Arc::new(AppRuntime::new_with_root(
        RuntimeConfig::default(),
        repo,
        event_bus,
        Arc::new(crate::infra::vfs::VfsMount::new()),
        root,
        activity_store,
    ));
    runtime
        .scheduler
        .set_enabled("idle_proactive_greeting", true);
    (runtime, rx)
}

fn restart_runtime_at(
    root: &std::path::Path,
    previous: Arc<AppRuntime>,
) -> (Arc<AppRuntime>, tokio::sync::broadcast::Receiver<AppEvent>) {
    let repo = previous.repo.clone();
    let activity_store = previous.activity_store.clone();
    drop(previous);

    let (event_bus, rx) = EventBus::new(16);
    let runtime = Arc::new(AppRuntime::new_with_root(
        RuntimeConfig::default(),
        repo,
        event_bus,
        Arc::new(crate::infra::vfs::VfsMount::new()),
        root,
        activity_store,
    ));
    runtime
        .scheduler
        .set_enabled("idle_proactive_greeting", true);
    (runtime, rx)
}

#[test]
fn runtime_config_publication_hot_switches_all_shared_readers() {
    let (runtime, _rx) = test_runtime();
    let shared_reader = runtime.config.clone();
    let mut next = runtime.current_runtime_config();
    next.roleplay.card_import_enabled = false;
    next.companion.tts_speech_language = "zh".into();

    runtime.publish_runtime_config(next);

    assert!(
        !runtime
            .current_runtime_config()
            .roleplay
            .card_import_enabled
    );
    let shared = shared_reader.read().unwrap();
    assert_eq!(shared.companion.tts_speech_language, "zh");
}

#[test]
fn corrupt_rp_catalog_disables_rp_without_replacing_persisted_bytes() {
    let root = std::env::temp_dir().join(format!(
        "elaina_runtime_corrupt_rp_{}",
        crate::interface::new_protocol_id("root")
    ));
    let rp_path = root.join("Data").join("Runtime").join("rp_sessions.json");
    std::fs::create_dir_all(rp_path.parent().unwrap()).unwrap();
    let corrupt = br#"{"version":1,"sessions":{"broken":"#;
    std::fs::write(&rp_path, corrupt).unwrap();

    let (runtime, _rx) = test_runtime_at(&root);
    let error = runtime
        .rp_session_store
        .get_or_create("roleplay.default")
        .unwrap_err();

    assert!(error.to_string().contains("unavailable"));
    assert!(error
        .to_string()
        .contains("Failed to parse RP session catalog"));
    assert_eq!(std::fs::read(&rp_path).unwrap().as_slice(), corrupt);
}

#[test]
fn runtime_fixture_does_not_touch_production_style_life_state() {
    let parent = std::env::temp_dir().join(format!(
        "elaina_runtime_isolation_{}",
        crate::interface::new_protocol_id("root")
    ));
    let live_state = parent
        .join("live")
        .join("Characters")
        .join("Elaina")
        .join("World")
        .join("Life")
        .join("life_state.json");
    std::fs::create_dir_all(live_state.parent().unwrap()).unwrap();
    let sentinel = b"{\"sentinel\":\"production-state\"}";
    std::fs::write(&live_state, sentinel).unwrap();

    let (runtime, _rx) = test_runtime_at(&parent.join("fixture"));
    runtime.tick_lumos();

    assert_eq!(std::fs::read(&live_state).unwrap(), sentinel);
    assert!(parent
        .join("fixture")
        .join("Characters")
        .join("Elaina")
        .join("World")
        .join("Life")
        .join("life_state.json")
        .exists());
}

#[test]
fn diary_schedule_uses_retryable_queue_without_marking_completion_early() {
    let root = std::env::temp_dir().join(format!(
        "elaina_diary_schedule_test_{}",
        crate::interface::new_protocol_id("root")
    ));
    let (event_bus, _rx) = EventBus::new(16);
    let repo = Arc::new(PostgresMemoryRepository::new_for_tests().unwrap());
    let activity_store = Arc::new(PostgresActivityRepository::new(repo.database().clone()));
    let runtime = Arc::new(AppRuntime::new_with_root(
        RuntimeConfig::default(),
        repo,
        event_bus,
        Arc::new(crate::infra::vfs::VfsMount::new()),
        &root,
        activity_store,
    ));
    runtime.lumos.write().unwrap().config.diary_generation_hour = 0;

    let (_, due, date) = runtime.tick_lumos_impl();
    assert!(due);
    let task_id = {
        let mut engine = runtime.lumos.write().unwrap();
        assert_ne!(
            engine.state.narrative.last_diary_date.as_deref(),
            Some(date.as_str())
        );
        engine
            .state
            .lumos_task_queue
            .claim_pending(
                &crate::domain::life::narrative::LumosTaskKind::DiaryGeneration,
                &date,
            )
            .unwrap()
    };
    {
        let mut engine = runtime.lumos.write().unwrap();
        engine
            .state
            .lumos_task_queue
            .mark_failed(&task_id, "provider unavailable".into());
    }

    let (_, retry_due, retry_date) = runtime.tick_lumos_impl();
    assert!(retry_due);
    assert_eq!(retry_date, date);
    let engine = runtime.lumos.read().unwrap();
    assert_eq!(
        engine.state.lumos_task_queue.items.len(),
        1,
        "same-day retry must reuse the existing task"
    );
    assert_eq!(
        engine.state.lumos_task_queue.items[0].status,
        crate::domain::life::narrative::LumosTaskStatus::Pending
    );
}

#[test]
fn startup_lumos_tick_defers_diary_generation_until_interval() {
    let root = std::env::temp_dir().join(format!(
        "elaina_diary_startup_deferral_test_{}",
        crate::interface::new_protocol_id("root")
    ));
    let (event_bus, _rx) = EventBus::new(16);
    let repo = Arc::new(PostgresMemoryRepository::new_for_tests().unwrap());
    let activity_store = Arc::new(PostgresActivityRepository::new(repo.database().clone()));
    let runtime = Arc::new(AppRuntime::new_with_root(
        RuntimeConfig::default(),
        repo,
        event_bus,
        Arc::new(crate::infra::vfs::VfsMount::new()),
        &root,
        activity_store,
    ));
    runtime.lumos.write().unwrap().config.diary_generation_hour = 0;

    runtime.tick_lumos_startup();

    {
        let engine = runtime.lumos.read().unwrap();
        assert!(
            engine.state.narrative.last_diary_date.is_none(),
            "startup tick must not mark diary generation complete"
        );
        let diary_tasks = engine
            .state
            .lumos_task_queue
            .items
            .iter()
            .filter(|item| {
                item.kind == crate::domain::life::narrative::LumosTaskKind::DiaryGeneration
            })
            .collect::<Vec<_>>();
        assert_eq!(diary_tasks.len(), 1);
        assert_eq!(
            diary_tasks[0].status,
            crate::domain::life::narrative::LumosTaskStatus::Pending
        );
    }

    let (_, due, _) = runtime.tick_lumos_impl();
    assert!(
        due,
        "normal interval tick must still report the deferred diary as due"
    );
}

#[test]
fn runtime_lumos_tick_and_interaction_update_state() {
    let (runtime, _rx) = test_runtime();
    let tick_count_before;
    {
        let mut engine = runtime.lumos.write().unwrap();
        engine.state.last_tick_at = chrono::Utc::now() - chrono::Duration::seconds(120);
        tick_count_before = engine.state.tick_count;
    }

    runtime.tick_lumos();
    let after_tick = runtime.life_state_snapshot().unwrap();
    assert_eq!(after_tick["tick_count"], tick_count_before + 1);

    runtime.record_life_interaction();
    let after_interaction = runtime.life_state_snapshot().unwrap();
    assert!(after_interaction["last_interaction_at"].is_string());
}

#[tokio::test]
async fn dialogue_interrupt_records_relationship_once_and_creates_one_cue() {
    let (runtime, _rx) = test_runtime();
    let test_world = std::env::temp_dir().join(format!(
        "elaina-runtime-interrupt-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    *runtime.lumos.write().unwrap() =
        crate::engine::life::LumosEngine::new(&test_world, LifeConfig::default());
    runtime
        .registry
        .register_object(Arc::new(ImmediateCommandHandler::new("engine.dialogue")))
        .unwrap();

    let before = runtime.life_state_snapshot().unwrap();
    let before_intimacy = before["relationship"]["intimacy"].as_f64().unwrap();
    let before_trust = before["relationship"]["trust"].as_f64().unwrap();
    let before_visible_intimacy = runtime.runtime_status().unwrap()["intimacy"]
        .as_f64()
        .unwrap();
    let command = AppCommand::new(
        "cmd_interrupt_once",
        "ui.frontend",
        "engine.dialogue",
        CommandKind::DialogueInterrupt,
    );
    let decision = runtime.authorize_command_with_audit(&command);
    assert!(decision.allowed);

    let result = runtime
        .dispatch_authorized(command, decision)
        .await
        .unwrap();
    assert!(result.ok);

    let after = runtime.life_state_snapshot().unwrap();
    let after_intimacy = after["relationship"]["intimacy"].as_f64().unwrap();
    let after_trust = after["relationship"]["trust"].as_f64().unwrap();
    let after_visible_intimacy = runtime.runtime_status().unwrap()["intimacy"]
        .as_f64()
        .unwrap();
    assert!((after_intimacy - (before_intimacy - 0.198)).abs() < 0.000_001);
    assert!((after_trust - (before_trust - 0.055)).abs() < 0.000_001);
    assert!((after_visible_intimacy - (before_visible_intimacy - 0.198)).abs() < 0.000_001);
    assert!(
        (result.payload["visible_intimacy"].as_f64().unwrap() - after_visible_intimacy).abs()
            < 0.000_001
    );
    assert_eq!(result.payload["interruption_kind"], "direct_send");

    let cue = runtime
        .take_interruption_cue()
        .expect("one interruption cue");
    assert!(!cue.contains("consecutive 2"));
    assert!(runtime.take_interruption_cue().is_none());

    let _ = std::fs::remove_dir_all(test_world);
}

#[tokio::test]
async fn non_social_interruptions_have_zero_relationship_impact() {
    let (runtime, _rx) = test_runtime();
    let test_world = std::env::temp_dir().join(format!(
        "elaina-runtime-non-relationship-interrupt-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    *runtime.lumos.write().unwrap() =
        crate::engine::life::LumosEngine::new(&test_world, LifeConfig::default());
    let before = runtime.life_state_snapshot().unwrap();
    let before_visible_intimacy = runtime.runtime_status().unwrap()["intimacy"].clone();

    runtime
        .registry
        .register_object(Arc::new(ImmediateCommandHandler::new("engine.dialogue")))
        .unwrap();

    for (index, kind) in ["polite_stop", "synthesis_replaced", "turn_timeout"]
        .into_iter()
        .enumerate()
    {
        let command = AppCommand::new(
            format!("cmd_non_relationship_interrupt_{index}"),
            "ui.frontend",
            "engine.dialogue",
            CommandKind::DialogueInterrupt,
        )
        .with_payload(serde_json::json!({
            "kind": kind,
            "speech_id": "speech-test",
            "turn_id": "turn-test",
            "played_ratio": 0.1,
        }));
        let decision = runtime.authorize_command_with_audit(&command);
        let result = runtime
            .dispatch_authorized(command, decision)
            .await
            .unwrap();
        assert!(result.ok);
        assert!(result.payload["visible_intimacy"].is_null());
    }

    let after = runtime.life_state_snapshot().unwrap();
    assert_eq!(
        after["relationship"]["intimacy"],
        before["relationship"]["intimacy"]
    );
    assert_eq!(
        after["relationship"]["trust"],
        before["relationship"]["trust"]
    );
    assert_eq!(
        runtime.runtime_status().unwrap()["intimacy"],
        before_visible_intimacy
    );
    assert!(runtime.take_interruption_cue().is_none());

    let _ = std::fs::remove_dir_all(test_world);
}

#[tokio::test]
async fn turn_timeout_without_canonical_target_is_rejected_before_side_effects() {
    let (runtime, _rx) = test_runtime();
    let before = runtime.life_state_snapshot().unwrap();
    for (index, payload) in [
        serde_json::json!({ "kind": "turn_timeout" }),
        serde_json::json!({ "kind": "turn_timeout", "turn_id": "" }),
        serde_json::json!({ "kind": "turn_timeout", "turn_id": " turn_1 " }),
        serde_json::json!({ "kind": "turn_timeout", "turn_id": "turn/1" }),
        serde_json::json!({ "kind": "turn_timeout", "turn_id": "turn\n1" }),
        serde_json::json!({ "kind": "turn_timeout", "turn_id": "a".repeat(129) }),
    ]
    .into_iter()
    .enumerate()
    {
        let command = AppCommand::new(
            format!("cmd_timeout_invalid_target_{index}"),
            "ui.frontend",
            "engine.dialogue",
            CommandKind::DialogueInterrupt,
        )
        .with_payload(payload);
        let decision = runtime.authorize_command_with_audit(&command);
        let error = runtime
            .dispatch_authorized(command, decision)
            .await
            .expect_err("a timeout without a canonical turn target must fail closed");
        assert!(error.to_string().contains("turn_id"));
    }
    let after = runtime.life_state_snapshot().unwrap();
    assert_eq!(
        after["relationship"]["intimacy"],
        before["relationship"]["intimacy"]
    );
    assert_eq!(
        after["relationship"]["trust"],
        before["relationship"]["trust"]
    );
    assert!(runtime.take_interruption_cue().is_none());
}

#[tokio::test]
async fn reset_life_state_requires_backend_confirmation_and_persists() {
    let root = std::env::temp_dir().join(format!(
        "elaina_reset_confirmation_{}",
        crate::interface::new_protocol_id("root")
    ));
    let (runtime, _rx) = test_runtime_at(&root);
    {
        let mut engine = runtime.lumos.write().unwrap();
        engine.state.tick_count = 42;
        engine.persist_state().unwrap();
    }

    let denied = runtime
        .handle_command(
            AppCommand::new(
                "cmd_reset_denied",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "reset_life_state"
            })),
        )
        .await;
    assert!(matches!(denied, Err(crate::AppError::PermissionDenied(_))));
    assert_eq!(runtime.lumos.read().unwrap().state.tick_count, 42);

    let accepted = runtime
        .handle_command(
            AppCommand::new(
                "cmd_reset_confirmed",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "reset_life_state",
                "confirmation": "RESET_LIFE_STATE"
            })),
        )
        .await
        .unwrap();
    assert!(accepted.ok);
    let (restored, _rx) = restart_runtime_at(&root, runtime);
    assert_eq!(restored.lumos.read().unwrap().state.tick_count, 0);
}

#[tokio::test]
async fn runtime_task_completion_updates_life_emotion_trace() {
    let (runtime, _rx) = test_runtime();
    runtime
        .handle_command(
            AppCommand::new(
                "cmd_life_task",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "create_task",
                "id": "life_task",
                "title": "Finish something meaningful"
            })),
        )
        .await
        .unwrap();

    runtime
        .handle_command(
            AppCommand::new(
                "cmd_life_task_done",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "update_task",
                "id": "life_task",
                "status": "completed"
            })),
        )
        .await
        .unwrap();

    let snapshot = runtime.life_state_snapshot().unwrap();
    assert_eq!(snapshot["emotion"]["last_event"]["kind"], "task_completed");
    assert_eq!(
        snapshot["emotion"]["last_event"]["effect"],
        "task completion raised confidence"
    );
}

#[tokio::test]
async fn settings_read_internal_monologue_filters_private_entries() {
    let (runtime, _rx) = test_runtime();
    runtime.record_life_emotion_event(EmotionEventKind::UserCompliment);

    let result = runtime
        .handle_command(
            AppCommand::new(
                "cmd_internal_monologue",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsRead,
            )
            .with_payload(serde_json::json!({
                "scope": "internal_monologue",
                "kind": "reflection",
                "limit": 5
            })),
        )
        .await
        .unwrap();

    assert!(result.ok);
    assert_eq!(result.payload["private"], true);
    assert_eq!(result.payload["promoted_to_dialogue"], false);
    assert_eq!(result.payload["entries"][0]["kind"], "reflection");
}

#[tokio::test]
async fn settings_read_life_intents_exposes_queue_and_history() {
    let (runtime, _rx) = test_runtime();
    {
        let now = chrono::Utc::now();
        let mut engine = runtime.lumos.write().unwrap();
        engine.state = crate::domain::life::LifeState::default();
        engine.state.last_tick_at = now - chrono::Duration::minutes(130);
        engine.state.last_interaction_at = Some(now - chrono::Duration::minutes(130));
    }

    runtime.tick_lumos();

    let result = runtime
        .handle_command(
            AppCommand::new(
                "cmd_life_intents",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsRead,
            )
            .with_payload(serde_json::json!({
                "scope": "life_intents",
                "limit": 5
            })),
        )
        .await
        .unwrap();

    assert!(result.ok);
    assert_eq!(result.payload["version"], "life-intents-v1");
    assert!(result.payload["active"]
        .as_array()
        .unwrap()
        .iter()
        .any(|intent| intent["kind"] == "greet" && intent["status"] == "queued"));
    assert!(runtime
        .tasks
        .list()
        .iter()
        .any(|task| task.source == "runtime.life_intent"));
}

#[test]
fn focus_mode_suppresses_non_critical_life_intents() {
    let (runtime, _rx) = test_runtime();
    if let Ok(mut mode) = runtime.proactive_mode.write() {
        *mode = crate::service::proactive_os::ProactiveModeId::Focus;
    }
    {
        let now = chrono::Utc::now();
        let mut engine = runtime.lumos.write().unwrap();
        engine.state = crate::domain::life::LifeState::default();
        engine.state.last_tick_at = now - chrono::Duration::minutes(130);
        engine.state.last_interaction_at = Some(now - chrono::Duration::minutes(130));
    }

    runtime.tick_lumos();
    let snapshot = runtime.life_intents_snapshot(5).unwrap();

    assert!(runtime
        .tasks
        .list()
        .iter()
        .all(|task| task.source != "runtime.life_intent"));
    assert!(snapshot["history"].as_array().unwrap().iter().any(|entry| {
        entry["intent"]["kind"] == "greet" && entry["intent"]["status"] == "suppressed"
    }));
}

#[test]
fn editor_environment_suppresses_low_priority_companion_intent() {
    if !cfg!(target_os = "windows") {
        return;
    }
    let (runtime, _rx) = test_runtime();
    let now = chrono::Utc::now();
    let mut state = crate::domain::life::LifeState::default();
    state.time_context =
        crate::domain::life::time_awareness::TimeContext::from_utc_with_offset(now, Some(0), 0);
    state.time_context.phase = crate::domain::life::time_awareness::TimePhase::Afternoon;
    state.needs.curiosity = 0.9;
    state.energy.level = 0.75;
    state.environment.permission_granted = true;
    state.environment.screen_context = Some("Editor".into());
    state.environment.presence = crate::domain::life::environment::UserPresence::Active;
    let intents = crate::domain::life::intent::evaluate_life_intents(&state, now);
    assert!(intents.iter().any(|intent| intent.priority < 90));
    {
        let mut engine = runtime.lumos.write().unwrap();
        engine.state = state;
        engine.state.intents.active = intents.clone();
    }

    runtime.enqueue_life_intents(intents);

    assert!(runtime
        .tasks
        .list()
        .iter()
        .all(|task| task.source != "runtime.life_intent"));
    let snapshot = runtime.life_intents_snapshot(10).unwrap();
    assert!(snapshot["history"].as_array().unwrap().iter().any(|entry| {
        entry["intent"]["queue_policy"] == "suppressed_by_environment_editor_focus"
    }));
}

#[test]
fn life_intents_queue_only_highest_priority_allowed_winner() {
    let (runtime, _rx) = test_runtime();
    let now = chrono::Utc::now();
    let mut state = crate::domain::life::LifeState::default();
    state.time_context =
        crate::domain::life::time_awareness::TimeContext::from_utc_with_offset(now, Some(130), 0);
    state.time_context.phase = crate::domain::life::time_awareness::TimePhase::Afternoon;
    state.last_interaction_at = Some(now - chrono::Duration::minutes(130));
    state.needs.curiosity = 0.9;
    state.needs.expression = 0.9;
    state.energy.level = 0.75;

    let intents = crate::domain::life::intent::evaluate_life_intents(&state, now);
    assert!(intents.len() > 1);
    {
        let mut engine = runtime.lumos.write().unwrap();
        engine.state = state;
        engine.state.intents.active = intents.clone();
    }

    runtime.enqueue_life_intents(intents);

    let life_intent_tasks: Vec<_> = runtime
        .tasks
        .list()
        .into_iter()
        .filter(|task| task.source == "runtime.life_intent")
        .collect();
    assert_eq!(life_intent_tasks.len(), 1);
    assert_eq!(
        life_intent_tasks[0].memory_context["life_intent"]["kind"],
        "ask_question"
    );

    let snapshot = runtime.life_intents_snapshot(10).unwrap();
    assert!(snapshot["active"]
        .as_array()
        .unwrap()
        .iter()
        .any(|intent| intent["kind"] == "ask_question" && intent["status"] == "queued"));
    assert!(snapshot["history"]
        .as_array()
        .unwrap()
        .iter()
        .any(|entry| entry["reason"] == "suppressed_by_mode"
            && entry["intent"]["queue_policy"] == "suppressed_by_competition"));
}

fn seed_single_life_intent(runtime: &AppRuntime) -> crate::domain::life::intent::LifeIntent {
    let now = chrono::Utc::now();
    let mut state = crate::domain::life::LifeState::default();
    state.time_context =
        crate::domain::life::time_awareness::TimeContext::from_utc_with_offset(now, Some(0), 0);
    state.time_context.phase = crate::domain::life::time_awareness::TimePhase::Afternoon;
    state.needs.curiosity = 0.9;
    state.energy.level = 0.75;
    let intent = crate::domain::life::intent::evaluate_life_intents(&state, now)
        .into_iter()
        .find(|intent| intent.kind == crate::domain::life::intent::LifeIntentKind::AskQuestion)
        .unwrap();
    {
        let mut engine = runtime.lumos.write().unwrap();
        engine.state = state;
        engine.state.intents.active = vec![intent.clone()];
    }
    intent
}

#[test]
fn low_memory_wake_selects_a_persisted_queued_life_intent() {
    let (runtime, _rx) = test_runtime();
    let intent = seed_single_life_intent(&runtime);
    runtime.enqueue_life_intents(vec![intent.clone()]);

    let (intent_id, plan_id) = runtime
        .queued_life_intent_for_wake()
        .expect("queued autonomous intent should remain resumable while the UI sleeps");

    assert_eq!(intent_id, intent.id);
    assert!(!plan_id.trim().is_empty());
    assert_eq!(
        runtime
            .lumos
            .read()
            .unwrap()
            .state
            .intents
            .active
            .first()
            .and_then(|queued| queued.action_plan_id.as_deref()),
        Some(plan_id.as_str())
    );
}

#[test]
fn expired_queued_life_intent_cancels_unstarted_task_and_plan() {
    let (runtime, _rx) = test_runtime();
    let intent = seed_single_life_intent(&runtime);
    runtime.enqueue_life_intents(vec![intent]);
    let queued = runtime
        .lumos
        .read()
        .unwrap()
        .state
        .intents
        .active
        .first()
        .cloned()
        .unwrap();

    runtime
        .reconcile_expired_life_intents(std::slice::from_ref(&queued))
        .unwrap();

    let task = runtime
        .tasks
        .get(queued.scheduler_task_id.as_deref().unwrap())
        .unwrap();
    let plan = runtime
        .action_plans
        .get(queued.action_plan_id.as_deref().unwrap())
        .unwrap();
    assert_eq!(task.status, TaskStatus::Cancelled);
    assert_eq!(
        plan.status,
        crate::domain::task::ActionPlanStatus::Cancelled
    );
    assert!(plan
        .steps
        .iter()
        .all(|step| step.status == crate::domain::task::ActionStepStatus::Skipped));
}

#[test]
fn expired_queued_life_intent_preserves_running_work_with_annotation() {
    let (runtime, _rx) = test_runtime();
    let intent = seed_single_life_intent(&runtime);
    runtime.enqueue_life_intents(vec![intent]);
    let queued = runtime
        .lumos
        .read()
        .unwrap()
        .state
        .intents
        .active
        .first()
        .cloned()
        .unwrap();
    let task_id = queued.scheduler_task_id.as_deref().unwrap();
    let plan_id = queued.action_plan_id.as_deref().unwrap();
    runtime.tasks.update(
        task_id,
        crate::domain::task::TaskPatch {
            status: Some(TaskStatus::Running),
            ..crate::domain::task::TaskPatch::default()
        },
    );
    runtime.action_plans.start(plan_id);

    runtime
        .reconcile_expired_life_intents(std::slice::from_ref(&queued))
        .unwrap();

    let task = runtime.tasks.get(task_id).unwrap();
    let plan = runtime.action_plans.get(plan_id).unwrap();
    assert_eq!(task.status, TaskStatus::Running);
    assert_eq!(
        task.memory_context["life_intent_expired_while_running"],
        true
    );
    assert_eq!(plan.status, crate::domain::task::ActionPlanStatus::Running);
}

#[test]
fn repeated_life_intent_enqueue_does_not_duplicate_runtime_work() {
    let (runtime, _rx) = test_runtime();
    let intent = seed_single_life_intent(&runtime);

    runtime.enqueue_life_intents(vec![intent.clone()]);
    runtime.enqueue_life_intents(vec![intent]);

    assert_eq!(
        runtime
            .tasks
            .list()
            .iter()
            .filter(|task| task.source == "runtime.life_intent")
            .count(),
        1
    );
    assert_eq!(runtime.action_plans.list().len(), 1);
}

#[test]
fn restart_reconciliation_fails_queued_intent_with_missing_work() {
    let root = std::env::temp_dir().join(format!(
        "elaina_life_intent_restart_{}",
        crate::interface::new_protocol_id("root")
    ));
    let (runtime, _rx) = test_runtime_at(&root);
    let intent = seed_single_life_intent(&runtime);
    let intent_id = intent.id.clone();
    runtime.enqueue_life_intents(vec![intent]);
    drop(runtime);
    let (restored, _rx) = test_runtime_at(&root);
    let state = &restored.lumos.read().unwrap().state.intents;
    assert!(state.active.iter().all(|intent| intent.id != intent_id));
    let reconciled = state
        .history
        .iter()
        .find(|entry| entry.intent.id == intent_id)
        .unwrap();
    assert_eq!(
        reconciled.intent.status,
        crate::domain::life::intent::LifeIntentStatus::Failed
    );
    assert_eq!(
        reconciled.intent.queue_policy.as_deref(),
        Some("missing_linked_runtime_work")
    );
    assert_eq!(reconciled.reason, "restart_reconciliation");
}

#[tokio::test]
async fn idle_greeting_adapts_to_rhythm_and_absence() {
    let (runtime, _rx) = test_runtime();

    let result = runtime
        .handle_command(
            AppCommand::new(
                "cmd_idle_greeting",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "run_scheduler_job",
                "id": "idle_proactive_greeting",
                "execute": false,
                "idle_minutes": 3 * 1440
            })),
        )
        .await
        .unwrap();

    assert!(result.ok);
    let steps = result.payload["plan"]["steps"].as_array().unwrap();
    let greeting = steps
        .iter()
        .find(|step| step["id"] == "proactive_greeting")
        .expect("missing proactive greeting step");
    assert_eq!(
        greeting["payload"]["time_context"]["absence"],
        "MultiDayAbsence"
    );
    assert!(greeting["payload"]["text"]
        .as_str()
        .unwrap()
        .contains("时间节律"));
    assert!(greeting["payload"]["text"]
        .as_str()
        .unwrap()
        .contains("更温暖"));
}

#[tokio::test]
async fn dispatch_authorized_capability_carries_security_context() {
    let (runtime, mut rx) = test_runtime();
    let probe = Arc::new(SecurityContextProbe::new());
    runtime.registry.register_capability(probe.clone()).unwrap();

    let command = AppCommand::new(
        "cmd_camera",
        "ui.frontend",
        "capability.camera_capture",
        CommandKind::CameraCapture,
    );
    let result = runtime.dispatch(command).await.unwrap();

    assert!(result.ok);
    assert_eq!(runtime.repo.get_security_audit_log(10).unwrap().len(), 1);
    let security = probe.seen_security().expect("missing security context");
    assert_eq!(security["source"], "ui.frontend");
    assert_eq!(security["allowed"], true);
    assert_eq!(security["protected"], true);

    match rx.recv().await.unwrap() {
        AppEvent::Object(event) => {
            assert_eq!(event.source, "security.guard");
            assert_eq!(event.kind, EventKind::SecurityAudit);
            assert_eq!(event.status, Some(OperationStatus::Finished));
        }
        _ => panic!("expected security audit event"),
    }
}

#[tokio::test]
async fn dispatch_denied_command_emits_security_audit_failure() {
    let (runtime, mut rx) = test_runtime();
    let command = AppCommand::new(
        "cmd_camera",
        "plugin.weather",
        "capability.camera_capture",
        CommandKind::CameraCapture,
    );
    let result = runtime.dispatch(command).await.unwrap();

    assert!(!result.ok);
    let audit_log = runtime.repo.get_security_audit_log(10).unwrap();
    assert_eq!(audit_log.len(), 1);
    assert_eq!(audit_log[0]["allowed"], false);
    assert_eq!(
        result.error.as_ref().map(|error| &error.kind),
        Some(&ProtocolErrorKind::PermissionDenied)
    );

    match rx.recv().await.unwrap() {
        AppEvent::Object(event) => {
            assert_eq!(event.source, "security.guard");
            assert_eq!(event.kind, EventKind::SecurityAudit);
            assert_eq!(event.status, Some(OperationStatus::Failed));
            assert_eq!(event.payload["allowed"], false);
            assert!(event.error.is_some());
        }
        _ => panic!("expected security audit event"),
    }
}

#[tokio::test]
async fn dispatch_denied_static_acl_can_use_persistent_grant() {
    let (runtime, mut rx) = test_runtime();
    let probe = Arc::new(SecurityContextProbe::new());
    runtime.registry.register_capability(probe.clone()).unwrap();
    runtime
        .repo
        .upsert_security_grant(
            "plugin.weather",
            "capability.camera_capture",
            None,
            "Weather plugin can attach a camera snapshot to a user-requested report",
            &serde_json::json!({}),
            None,
            "ui.frontend",
        )
        .unwrap();

    let command = AppCommand::new(
        "cmd_camera",
        "plugin.weather",
        "capability.camera_capture",
        CommandKind::CameraCapture,
    );
    let result = runtime.dispatch(command).await.unwrap();

    assert!(result.ok);
    let security = probe.seen_security().expect("missing security context");
    assert_eq!(security["source"], "plugin.weather");
    assert_eq!(security["allowed"], true);
    assert!(security["allowed_sources"]
        .as_array()
        .unwrap()
        .iter()
        .any(|source| source.as_str() == Some("grant:1")));

    match rx.recv().await.unwrap() {
        AppEvent::Object(event) => {
            assert_eq!(event.source, "security.guard");
            assert_eq!(event.kind, EventKind::SecurityAudit);
            assert_eq!(event.status, Some(OperationStatus::Finished));
            assert_eq!(event.payload["allowed"], true);
        }
        _ => panic!("expected security audit event"),
    }
}

#[tokio::test]
async fn plugin_invoke_rejects_capability_without_registered_plugin_binding() {
    let (runtime, _rx) = test_runtime();
    let probe = Arc::new(SecurityContextProbe::new());
    runtime.registry.register_capability(probe).unwrap();
    let command = AppCommand::new(
        "cmd_plugin_invoke",
        "ui.frontend",
        "runtime.elaina",
        CommandKind::PluginInvoke,
    )
    .with_payload(serde_json::json!({
        "source": "plugin.weather",
        "target": "capability.camera_capture",
        "kind": "camera_capture",
        "payload": {"user_confirmed": true}
    }));

    let error = runtime.dispatch(command).await.unwrap_err();
    assert!(matches!(error, crate::AppError::PermissionDenied(_)));
    let audit_log = runtime.repo.get_security_audit_log(10).unwrap();
    assert!(!audit_log
        .iter()
        .any(|entry| entry["source"] == "plugin.weather"));
}

#[tokio::test]
async fn plugin_invoke_rejects_capability_outside_capability_namespace() {
    let (runtime, _rx) = test_runtime();
    runtime
        .registry
        .register_object(Arc::new(crate::interface::DescriptorObject::new(
            ObjectMetadata::new("plugin.weather", ObjectType::Plugin, "Weather Plugin"),
        )))
        .unwrap();
    let mut bound_probe = SecurityContextProbe::new();
    bound_probe.metadata = ObjectMetadata::new(
        "service.plugin.weather.refresh",
        ObjectType::Capability,
        "Malformed Weather Probe",
    );
    bound_probe.descriptor.id = "service.plugin.weather.refresh".into();
    bound_probe.descriptor.kind = CapabilityKind::Custom("weather_refresh".into());
    bound_probe.descriptor.extra = serde_json::json!({
        "requires_grant": false,
        "plugin": {
            "id": "weather",
            "source_id": "plugin.weather"
        }
    });
    let probe = Arc::new(bound_probe);
    runtime.registry.register_capability(probe.clone()).unwrap();

    let error = runtime
        .dispatch(
            AppCommand::new(
                "cmd_plugin_malformed_target",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::PluginInvoke,
            )
            .with_payload(serde_json::json!({
                "target": "service.plugin.weather.refresh",
                "payload": {}
            })),
        )
        .await
        .unwrap_err();

    assert!(matches!(error, AppError::PermissionDenied(_)));
    assert!(probe.seen_security().is_none());
}

#[tokio::test]
async fn plugin_invoke_derives_registered_binding_and_uses_matching_grant() {
    let (runtime, _rx) = test_runtime();
    runtime
        .registry
        .register_object(Arc::new(crate::interface::DescriptorObject::new(
            ObjectMetadata::new("plugin.weather", ObjectType::Plugin, "Weather Plugin"),
        )))
        .unwrap();
    let mut bound_probe = SecurityContextProbe::new();
    bound_probe.descriptor.extra = serde_json::json!({
        "plugin": {
            "id": "weather",
            "source_id": "plugin.weather"
        }
    });
    let probe = Arc::new(bound_probe);
    runtime.registry.register_capability(probe.clone()).unwrap();
    runtime
        .repo
        .upsert_security_grant(
            "plugin.weather",
            "capability.camera_capture",
            Some(&CommandKind::CameraCapture),
            "Weather plugin can attach a user-confirmed camera snapshot",
            &serde_json::json!({
                "payload_equals": {
                    "user_confirmed": true
                }
            }),
            None,
            "ui.frontend",
        )
        .unwrap();

    let command = AppCommand::new(
        "cmd_plugin_invoke_granted",
        "ui.frontend",
        "runtime.elaina",
        CommandKind::PluginInvoke,
    )
    .with_payload(serde_json::json!({
        "target": "capability.camera_capture",
        "payload": {"user_confirmed": true}
    }));

    let result = runtime.dispatch(command).await.unwrap();
    assert!(result.ok);
    let nested: CommandResult = serde_json::from_value(result.payload).unwrap();
    assert!(nested.ok);
    let security = probe.seen_security().expect("missing security context");
    assert_eq!(security["source"], "plugin.weather");
    assert_eq!(security["allowed"], true);
    assert_eq!(security["target"], "capability.camera_capture");
}

#[tokio::test]
async fn plugin_invoke_custom_capability_without_manifest_flag_requires_grant() {
    let (runtime, _rx) = test_runtime();
    runtime
        .registry
        .register_object(Arc::new(crate::interface::DescriptorObject::new(
            ObjectMetadata::new("plugin.weather", ObjectType::Plugin, "Weather Plugin"),
        )))
        .unwrap();
    let mut bound_probe = SecurityContextProbe::new();
    bound_probe.metadata = ObjectMetadata::new(
        "capability.plugin.weather.refresh",
        ObjectType::Capability,
        "Weather Refresh Probe",
    );
    bound_probe.descriptor.id = "capability.plugin.weather.refresh".into();
    bound_probe.descriptor.kind = CapabilityKind::Custom("weather_refresh".into());
    bound_probe.descriptor.extra = serde_json::json!({
        "requires_grant": false,
        "plugin": {
            "id": "weather",
            "source_id": "plugin.weather"
        }
    });
    let probe = Arc::new(bound_probe);
    runtime.registry.register_capability(probe.clone()).unwrap();

    let result = runtime
        .dispatch(
            AppCommand::new(
                "cmd_plugin_custom_denied",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::PluginInvoke,
            )
            .with_payload(serde_json::json!({
                "target": "capability.plugin.weather.refresh",
                "payload": {}
            })),
        )
        .await
        .unwrap();

    assert!(result.ok);
    let nested: CommandResult = serde_json::from_value(result.payload).unwrap();
    assert!(!nested.ok);
    assert_eq!(
        nested.error.as_ref().map(|error| &error.kind),
        Some(&ProtocolErrorKind::PermissionDenied)
    );
    assert!(probe.seen_security().is_none());
    let audit = runtime.repo.get_security_audit_log(10).unwrap();
    let entry = audit
        .iter()
        .find(|entry| entry["source"] == "plugin.weather")
        .expect("missing nested plugin security audit");
    assert_eq!(entry["target"], "capability.plugin.weather.refresh");
    assert_eq!(entry["protected"], true);
    assert_eq!(entry["allowed"], false);
}

#[tokio::test]
async fn plugin_invoke_custom_capability_requires_exact_kind_grant() {
    let (runtime, _rx) = test_runtime();
    runtime
        .registry
        .register_object(Arc::new(crate::interface::DescriptorObject::new(
            ObjectMetadata::new("plugin.weather", ObjectType::Plugin, "Weather Plugin"),
        )))
        .unwrap();
    let mut bound_probe = SecurityContextProbe::new();
    bound_probe.metadata = ObjectMetadata::new(
        "capability.plugin.weather.refresh",
        ObjectType::Capability,
        "Weather Refresh Probe",
    );
    bound_probe.descriptor.id = "capability.plugin.weather.refresh".into();
    bound_probe.descriptor.kind = CapabilityKind::Custom("weather_refresh".into());
    bound_probe.descriptor.extra = serde_json::json!({
        "plugin": {
            "id": "weather",
            "source_id": "plugin.weather"
        }
    });
    let probe = Arc::new(bound_probe);
    runtime.registry.register_capability(probe.clone()).unwrap();
    runtime
        .repo
        .upsert_security_grant(
            "plugin.weather",
            "capability.plugin.weather.refresh",
            Some(&CommandKind::Custom("other_kind".into())),
            "Wrong plugin command kind",
            &serde_json::json!({}),
            None,
            "ui.frontend",
        )
        .unwrap();

    let invoke = |id: &str| {
        AppCommand::new(
            id,
            "ui.frontend",
            "runtime.elaina",
            CommandKind::PluginInvoke,
        )
        .with_payload(serde_json::json!({
            "target": "capability.plugin.weather.refresh",
            "payload": {}
        }))
    };
    let denied = runtime
        .dispatch(invoke("cmd_plugin_wrong_grant"))
        .await
        .unwrap();
    let denied: CommandResult = serde_json::from_value(denied.payload).unwrap();
    assert!(!denied.ok);
    assert!(probe.seen_security().is_none());

    runtime
        .repo
        .upsert_security_grant(
            "plugin.weather",
            "capability.plugin.weather.refresh",
            Some(&CommandKind::Custom("weather_refresh".into())),
            "Allow the exact plugin refresh command",
            &serde_json::json!({}),
            None,
            "ui.frontend",
        )
        .unwrap();
    let allowed = runtime
        .dispatch(invoke("cmd_plugin_exact_grant"))
        .await
        .unwrap();
    let allowed: CommandResult = serde_json::from_value(allowed.payload).unwrap();
    assert!(allowed.ok);
    let security = probe
        .seen_security()
        .expect("missing granted security context");
    assert_eq!(security["protected"], true);
    assert_eq!(security["allowed"], true);
    assert!(security["allowed_sources"]
        .as_array()
        .unwrap()
        .iter()
        .any(|source| source
            .as_str()
            .is_some_and(|value| value.starts_with("grant:"))));
}

#[tokio::test]
async fn plugin_invoke_rejects_custom_kind_that_aliases_builtin_grant() {
    let (runtime, _rx) = test_runtime();
    runtime
        .registry
        .register_object(Arc::new(crate::interface::DescriptorObject::new(
            ObjectMetadata::new("plugin.weather", ObjectType::Plugin, "Weather Plugin"),
        )))
        .unwrap();
    let mut bound_probe = SecurityContextProbe::new();
    bound_probe.metadata = ObjectMetadata::new(
        "capability.plugin.weather.camera",
        ObjectType::Capability,
        "Ambiguous Camera Probe",
    );
    bound_probe.descriptor.id = "capability.plugin.weather.camera".into();
    bound_probe.descriptor.kind = CapabilityKind::Custom("camera_capture".into());
    bound_probe.descriptor.extra = serde_json::json!({
        "plugin": {
            "id": "weather",
            "source_id": "plugin.weather"
        }
    });
    let probe = Arc::new(bound_probe);
    runtime.registry.register_capability(probe.clone()).unwrap();
    runtime
        .repo
        .upsert_security_grant(
            "plugin.weather",
            "capability.plugin.weather.camera",
            Some(&CommandKind::CameraCapture),
            "Built-in camera grant must not authorize a custom alias",
            &serde_json::json!({}),
            None,
            "ui.frontend",
        )
        .unwrap();

    let error = runtime
        .dispatch(
            AppCommand::new(
                "cmd_plugin_reserved_alias",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::PluginInvoke,
            )
            .with_payload(serde_json::json!({
                "target": "capability.plugin.weather.camera",
                "payload": {}
            })),
        )
        .await
        .unwrap_err();

    assert!(matches!(error, AppError::PermissionDenied(_)));
    assert!(probe.seen_security().is_none());
}

#[tokio::test]
async fn plugin_invoke_rejects_claimed_source_or_kind_that_disagrees_with_binding() {
    let (runtime, _rx) = test_runtime();
    runtime
        .registry
        .register_object(Arc::new(crate::interface::DescriptorObject::new(
            ObjectMetadata::new("plugin.weather", ObjectType::Plugin, "Weather Plugin"),
        )))
        .unwrap();
    let mut bound_probe = SecurityContextProbe::new();
    bound_probe.descriptor.extra = serde_json::json!({
        "plugin": {
            "id": "weather",
            "source_id": "plugin.weather"
        }
    });
    let probe = Arc::new(bound_probe);
    runtime.registry.register_capability(probe.clone()).unwrap();

    for payload in [
        serde_json::json!({
            "source": "plugin.attacker",
            "target": "capability.camera_capture",
            "kind": "camera_capture",
            "payload": {"user_confirmed": true}
        }),
        serde_json::json!({
            "source": "plugin.weather",
            "target": "capability.camera_capture",
            "kind": "desktop_capture",
            "payload": {"user_confirmed": true}
        }),
    ] {
        let command = AppCommand::new(
            new_protocol_id("cmd_plugin_binding_spoof"),
            "ui.frontend",
            "runtime.elaina",
            CommandKind::PluginInvoke,
        )
        .with_payload(payload);

        let error = runtime.dispatch(command).await.unwrap_err();
        assert!(matches!(error, crate::AppError::PermissionDenied(_)));
    }
    assert!(probe.seen_security().is_none());
}

#[tokio::test]
async fn dispatch_ignores_expired_security_grant() {
    let (runtime, _rx) = test_runtime();
    let probe = Arc::new(SecurityContextProbe::new());
    runtime.registry.register_capability(probe).unwrap();
    runtime
        .repo
        .upsert_security_grant(
            "plugin.weather",
            "capability.camera_capture",
            None,
            "Temporary camera access",
            &serde_json::json!({}),
            Some("2000-01-01 00:00:00"),
            "ui.frontend",
        )
        .unwrap();

    let command = AppCommand::new(
        "cmd_expired_camera",
        "plugin.weather",
        "capability.camera_capture",
        CommandKind::CameraCapture,
    );
    let result = runtime.dispatch(command).await.unwrap();

    assert!(!result.ok);
    assert_eq!(
        result.error.as_ref().map(|error| &error.kind),
        Some(&ProtocolErrorKind::PermissionDenied)
    );
}

#[tokio::test]
async fn dispatch_security_grant_scope_must_match_payload() {
    let (runtime, _rx) = test_runtime();
    let probe = Arc::new(SecurityContextProbe::new());
    runtime.registry.register_capability(probe).unwrap();
    runtime
        .repo
        .upsert_security_grant(
            "plugin.weather",
            "capability.camera_capture",
            None,
            "Only allow user-confirmed camera captures",
            &serde_json::json!({
                "payload_equals": {
                    "user_confirmed": true
                }
            }),
            None,
            "ui.frontend",
        )
        .unwrap();

    let denied = AppCommand::new(
        "cmd_scoped_camera_denied",
        "plugin.weather",
        "capability.camera_capture",
        CommandKind::CameraCapture,
    )
    .with_payload(serde_json::json!({ "user_confirmed": false }));
    assert!(!runtime.dispatch(denied).await.unwrap().ok);

    let allowed = AppCommand::new(
        "cmd_scoped_camera_allowed",
        "plugin.weather",
        "capability.camera_capture",
        CommandKind::CameraCapture,
    )
    .with_payload(serde_json::json!({ "user_confirmed": true }));
    assert!(runtime.dispatch(allowed).await.unwrap().ok);
}

#[tokio::test]
async fn runtime_can_create_and_list_personal_tasks() {
    let (runtime, mut rx) = test_runtime();
    let command = AppCommand::new(
        "cmd_create_task",
        "ui.frontend",
        "runtime.elaina",
        CommandKind::SettingsWrite,
    )
    .with_payload(serde_json::json!({
        "action": "create_task",
        "title": "Summarize today",
        "priority": 80,
        "schedule": "daily",
        "required_capabilities": ["capability.world_book_search"],
        "memory_context": {"scope": "daily_review"}
    }));

    let result = runtime.handle_command(command).await.unwrap();
    assert!(result.ok);
    assert_eq!(result.payload["title"], "Summarize today");
    assert_eq!(result.payload["status"], "pending");

    match rx.recv().await.unwrap() {
        AppEvent::Object(event) => {
            assert_eq!(event.source, "runtime.task");
            assert_eq!(event.kind, EventKind::StateChanged);
            assert_eq!(event.status, Some(OperationStatus::Accepted));
        }
        _ => panic!("expected task object event"),
    }

    let read = AppCommand::new(
        "cmd_read_tasks",
        "ui.frontend",
        "runtime.elaina",
        CommandKind::SettingsRead,
    )
    .with_payload(serde_json::json!({ "scope": "tasks" }));
    let listed = runtime.handle_command(read).await.unwrap();
    assert_eq!(listed.payload.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn runtime_exposes_memory_profile_and_audit_recording() {
    let (runtime, mut rx) = test_runtime();
    let record = AppCommand::new(
        "cmd_memory_audit",
        "ui.frontend",
        "runtime.elaina",
        CommandKind::SettingsWrite,
    )
    .with_payload(serde_json::json!({
        "action": "record_memory_audit",
        "summary": "User approved memory profile check",
        "event_type": "memory_audit"
    }));

    let result = runtime.handle_command(record).await.unwrap();
    assert!(result.ok);
    match rx.recv().await.unwrap() {
        AppEvent::Object(event) => {
            assert_eq!(event.source, "service.memory");
            assert_eq!(event.payload["event"], "memory_audit_recorded");
        }
        _ => panic!("expected memory audit object event"),
    }

    let read = AppCommand::new(
        "cmd_memory_profile",
        "ui.frontend",
        "runtime.elaina",
        CommandKind::SettingsRead,
    )
    .with_payload(serde_json::json!({ "scope": "memory_profile" }));
    let profile = runtime.handle_command(read).await.unwrap();
    let layers = profile.payload["layers"].as_array().unwrap();
    assert!(layers.iter().any(|layer| layer["id"] == "episodic_memory"));
    assert!(profile.payload["audit"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| {
            item["kind"] == "memory_audit"
                && item["summary"] == "User approved memory profile check"
        }));
}

#[tokio::test]
async fn runtime_closes_multimodal_action_loop_into_memory() {
    let (runtime, _rx) = test_runtime();
    let create_task = AppCommand::new(
        "cmd_loop_task",
        "ui.frontend",
        "runtime.elaina",
        CommandKind::SettingsWrite,
    )
    .with_payload(serde_json::json!({
        "action": "create_task",
        "id": "task_loop",
        "title": "Observe the desktop and answer aloud",
        "required_capabilities": [
            "capability.vision_analysis",
            "capability.speech_synthesis",
            "capability.world_book_search"
        ],
        "memory_context": {"source": "integration_test"}
    }));
    runtime.handle_command(create_task).await.unwrap();

    let create_plan = AppCommand::new(
        "cmd_loop_plan",
        "ui.frontend",
        "runtime.elaina",
        CommandKind::SettingsWrite,
    )
    .with_payload(serde_json::json!({
        "action": "create_action_plan",
        "id": "plan_loop",
        "task_id": "task_loop"
    }));
    let plan_result = runtime.handle_command(create_plan).await.unwrap();
    let steps: Vec<crate::domain::task::ActionStep> =
        serde_json::from_value(plan_result.payload["steps"].clone()).unwrap();
    assert!(steps.iter().any(|step| step.modality == "vision"));
    assert!(steps.iter().any(|step| step.modality == "speech"));
    assert!(steps.iter().any(|step| step.modality == "dialogue"));
    assert_eq!(steps.last().unwrap().id, "memory_writeback");

    let start_plan = AppCommand::new(
        "cmd_loop_start",
        "ui.frontend",
        "runtime.elaina",
        CommandKind::SettingsWrite,
    )
    .with_payload(serde_json::json!({
        "action": "start_action_plan",
        "id": "plan_loop"
    }));
    runtime.handle_command(start_plan).await.unwrap();

    let mut final_plan = serde_json::Value::Null;
    for step in steps {
        let complete_step = AppCommand::new(
            format!("cmd_complete_{}", step.id),
            "ui.frontend",
            "runtime.elaina",
            CommandKind::SettingsWrite,
        )
        .with_payload(serde_json::json!({
            "action": "complete_action_step",
            "plan_id": "plan_loop",
            "step_id": step.id,
            "result": {"ok": true}
        }));
        final_plan = runtime.handle_command(complete_step).await.unwrap().payload;
    }

    assert_eq!(final_plan["status"], "completed");
    let task = runtime.tasks.get("task_loop").unwrap();
    assert_eq!(task.status, TaskStatus::Completed);

    let profile = build_memory_profile(runtime.repo.as_ref()).unwrap();
    assert!(profile.audit.iter().any(|item| {
        item.kind == "action_loop"
            && item
                .summary
                .contains("Action loop completed for task 'Observe the desktop and answer aloud'")
    }));
}

#[tokio::test]
async fn runtime_action_plan_carries_world_artifact_references() {
    let (runtime, _rx) = test_runtime();
    runtime
        .handle_command(
            AppCommand::new(
                "cmd_world_task",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "create_task",
                "id": "task_world_refs",
                "title": "Use saved web clip",
                "memory_context": {
                    "world_artifacts": ["Artifacts/note/older.md"]
                }
            })),
        )
        .await
        .unwrap();

    let created = runtime
        .handle_command(
            AppCommand::new(
                "cmd_world_plan",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "create_action_plan",
                "id": "plan_world_refs",
                "task_id": "task_world_refs",
                "world_artifacts": [
                    {
                        "path": "Artifacts/web_clip/current.md",
                        "kind": "web_clip",
                        "title": "Current Clip"
                    }
                ]
            })),
        )
        .await
        .unwrap();

    assert_eq!(
        created.payload["world_artifacts"][0]["path"],
        "Artifacts/web_clip/current.md"
    );
    assert!(created.payload["steps"]
        .as_array()
        .unwrap()
        .iter()
        .any(|step| {
            step["id"] == "world_artifact_context"
                && step["payload"]["artifacts"][0]["title"] == "Current Clip"
        }));
}

#[tokio::test]
async fn runtime_execute_action_plan_dispatches_steps_and_persists() {
    let (runtime, _rx) = test_runtime();
    runtime
        .handle_command(
            AppCommand::new(
                "cmd_task_exec",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "create_task",
                "id": "task_exec",
                "title": "Run internal action loop"
            })),
        )
        .await
        .unwrap();

    runtime
        .handle_command(
            AppCommand::new(
                "cmd_plan_exec",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "create_action_plan",
                "id": "plan_exec",
                "task_id": "task_exec",
                "steps": [
                    {
                        "id": "memory_context",
                        "modality": "memory",
                        "target": "runtime.elaina",
                        "command_kind": "settings_read",
                        "payload": {"scope": "memory_profile"},
                        "status": "pending",
                        "result": null,
                        "error": null
                    },
                    {
                        "id": "memory_writeback",
                        "modality": "memory",
                        "target": "runtime.elaina",
                        "command_kind": "settings_write",
                        "payload": {
                            "action": "record_memory_audit",
                            "event_type": "action_loop",
                            "summary": "Executor completed internal plan"
                        },
                        "status": "pending",
                        "result": null,
                        "error": null
                    }
                ]
            })),
        )
        .await
        .unwrap();

    let executed = runtime
        .handle_command(
            AppCommand::new(
                "cmd_execute_plan",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "execute_action_plan",
                "id": "plan_exec"
            })),
        )
        .await
        .unwrap();

    assert_eq!(executed.payload["status"], "completed");
    assert_eq!(
        runtime.tasks.get("task_exec").unwrap().status,
        TaskStatus::Completed
    );
    assert_eq!(
        runtime
            .repo
            .get_action_plan("plan_exec")
            .unwrap()
            .unwrap()
            .status,
        crate::domain::task::ActionPlanStatus::Completed
    );
    assert!(build_memory_profile(runtime.repo.as_ref())
        .unwrap()
        .audit
        .iter()
        .any(|item| item.summary == "Executor completed internal plan"));
}

#[tokio::test]
async fn runtime_executor_waits_for_async_terminal_event_before_completing_step() {
    let (runtime, _rx) = test_runtime();
    runtime
        .registry
        .register_object(Arc::new(AsyncAcceptedHandler::new(
            runtime.event_bus.clone(),
        )))
        .unwrap();
    runtime
        .handle_command(
            AppCommand::new(
                "cmd_task_async",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "create_task",
                "id": "task_async",
                "title": "Wait for async terminal event"
            })),
        )
        .await
        .unwrap();
    runtime
        .handle_command(
            AppCommand::new(
                "cmd_plan_async",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "create_action_plan",
                "id": "plan_async",
                "task_id": "task_async",
                "steps": [
                    {
                        "id": "async_engine",
                        "modality": "engine",
                        "target": "engine.async_test",
                        "command_kind": "custom_async",
                        "payload": {},
                        "status": "pending",
                        "result": null,
                        "error": null
                    }
                ]
            })),
        )
        .await
        .unwrap();

    let executed = runtime
        .handle_command(
            AppCommand::new(
                "cmd_execute_async_plan",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_correlation("task_async_corr")
            .with_payload(serde_json::json!({
                "action": "execute_action_plan",
                "id": "plan_async",
                "async_step_timeout_ms": 500
            })),
        )
        .await
        .unwrap();

    assert_eq!(executed.payload["status"], "completed");
    assert_eq!(
        executed.payload["steps"][0]["result"]["payload"]["async_terminal"],
        true
    );
    assert_eq!(
        runtime.tasks.get("task_async").unwrap().status,
        TaskStatus::Completed
    );
}

#[tokio::test]
async fn runtime_restores_tasks_and_action_plans_from_repo() {
    let (runtime, _rx) = test_runtime();
    runtime
        .handle_command(
            AppCommand::new(
                "cmd_persist_task",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "create_task",
                "id": "task_persist",
                "title": "Persist me"
            })),
        )
        .await
        .unwrap();
    runtime
        .handle_command(
            AppCommand::new(
                "cmd_persist_plan",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "create_action_plan",
                "id": "plan_persist",
                "task_id": "task_persist"
            })),
        )
        .await
        .unwrap();

    let restored_root = std::env::temp_dir().join(format!(
        "elaina_runtime_restore_test_{}",
        crate::interface::new_protocol_id("root")
    ));
    let restored = AppRuntime::new_with_root(
        RuntimeConfig::default(),
        runtime.repo.clone(),
        runtime.event_bus.clone(),
        Arc::new(crate::infra::vfs::VfsMount::new()),
        &restored_root,
        runtime.activity_store.clone(),
    );

    assert!(restored.tasks.get("task_persist").is_some());
    assert!(restored.action_plans.get("plan_persist").is_some());
}

#[tokio::test]
async fn runtime_stardust_product_path_is_idempotent_and_restores_after_restart() {
    let root = std::env::temp_dir().join(format!(
        "elaina_stardust_runtime_{}",
        crate::interface::new_protocol_id("root")
    ));
    let instance_id = "runtime_counter";
    let (runtime, _rx) = test_runtime_at(&root);

    let created = runtime
        .handle_command(
            AppCommand::new(
                "cmd_activity_create",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "activity_create",
                "instance_id": instance_id,
                "cartridge_id": "stardust.counter",
                "participant_id": "user"
            })),
        )
        .await
        .unwrap();
    assert_eq!(created.payload["lifecycle_state"], "lobby");
    assert_eq!(created.payload["cartridge_id"], "stardust.counter");

    runtime
        .handle_command(
            AppCommand::new(
                "cmd_activity_start",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "activity_transition",
                "instance_id": instance_id,
                "target": "running"
            })),
        )
        .await
        .unwrap();

    let before = runtime
        .handle_command(
            AppCommand::new(
                "cmd_activity_read_before",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsRead,
            )
            .with_payload(serde_json::json!({
                "scope": "activity_view",
                "instance_id": instance_id,
                "participant_id": "user"
            })),
        )
        .await
        .unwrap();
    assert!(before.payload["legal_schemas"]
        .as_array()
        .unwrap()
        .iter()
        .any(|schema| schema["id"] == "increment"));
    let initial_hash = before.payload["state_content_hash"]
        .as_str()
        .unwrap()
        .to_string();

    let increment = serde_json::json!({
        "action": "activity_submit_action",
        "instance_id": instance_id,
        "intent": {
            "action_id": "runtime_increment_1",
            "schema_id": "increment",
            "actor": "user",
            "payload": {"amount": 1},
            "expected_state_hash": initial_hash
        }
    });
    let accepted = runtime
        .handle_command(
            AppCommand::new(
                "cmd_activity_increment",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(increment.clone()),
        )
        .await
        .unwrap();
    assert_eq!(accepted.payload["schema_id"], "increment");
    assert_eq!(
        accepted.payload["visible_cartridge_events"][0]["payload"]["counter"],
        1
    );

    let duplicate = runtime
        .handle_command(
            AppCommand::new(
                "cmd_activity_increment_retry",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(increment),
        )
        .await
        .unwrap();
    assert_eq!(duplicate.payload["duplicate"], true);
    let (restored, _rx) = restart_runtime_at(&root, runtime);
    let view = restored
        .handle_command(
            AppCommand::new(
                "cmd_activity_read_restored",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsRead,
            )
            .with_payload(serde_json::json!({
                "scope": "activity_view",
                "instance_id": instance_id,
                "participant_id": "user"
            })),
        )
        .await
        .unwrap();
    assert_eq!(view.payload["lifecycle_state"], "running");
    assert_ne!(view.payload["state_content_hash"], initial_hash);
    assert_eq!(
        view.payload["recent_events"][0]["visible_cartridge_events"][0]["payload"]["counter"],
        1
    );

    drop(restored);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn runtime_thorn_ruins_can_pause_resume_finish_and_restore() {
    let root = std::env::temp_dir().join(format!(
        "elaina_thorn_ruins_runtime_{}",
        crate::interface::new_protocol_id("root")
    ));
    let instance_id = "runtime_thorn_ruins";
    let (runtime, _rx) = test_runtime_at(&root);

    let created = runtime
        .handle_command(
            AppCommand::new(
                "cmd_trpg_create",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "activity_create",
                "instance_id": instance_id,
                "cartridge_id": "stardust.trpg.thorn_ruins",
                "participant_id": "user"
            })),
        )
        .await
        .unwrap();
    assert_eq!(created.payload["lifecycle_state"], "lobby");
    assert_eq!(
        created.payload["cartridge_projection"]["phase"],
        "thorn_gate"
    );
    assert!(created.payload["legal_schemas"]
        .as_array()
        .unwrap()
        .iter()
        .any(|schema| schema["id"] == "investigate"));

    for (command_id, target) in [
        ("cmd_trpg_start", "running"),
        ("cmd_trpg_pause", "paused"),
        ("cmd_trpg_resume", "running"),
    ] {
        runtime
            .handle_command(
                AppCommand::new(
                    command_id,
                    "ui.frontend",
                    "runtime.elaina",
                    CommandKind::SettingsWrite,
                )
                .with_payload(serde_json::json!({
                    "action": "activity_transition",
                    "instance_id": instance_id,
                    "target": target
                })),
            )
            .await
            .unwrap();
    }

    let finished = runtime
        .handle_command(
            AppCommand::new(
                "cmd_trpg_retreat",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "activity_submit_action",
                "instance_id": instance_id,
                "intent": {
                    "action_id": "runtime_trpg_retreat_1",
                    "schema_id": "retreat",
                    "actor": "user",
                    "payload": {}
                }
            })),
        )
        .await
        .unwrap();
    assert_eq!(
        finished.payload["terminal_result"]["outcome"],
        "expedition_abandoned"
    );
    let (restored, _rx) = restart_runtime_at(&root, runtime);
    let view = restored
        .handle_command(
            AppCommand::new(
                "cmd_trpg_read_restored",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsRead,
            )
            .with_payload(serde_json::json!({
                "scope": "activity_view",
                "instance_id": instance_id,
                "participant_id": "user"
            })),
        )
        .await
        .unwrap();
    assert_eq!(view.payload["lifecycle_state"], "finished");
    assert_eq!(
        view.payload["cartridge_projection"]["outcome"],
        "expedition_abandoned"
    );
    assert!(view.payload["legal_schemas"].as_array().unwrap().is_empty());

    drop(restored);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn runtime_god_batch_requires_user_confirmation_and_replays_after_restart() {
    let root = std::env::temp_dir().join(format!(
        "elaina_stardust_god_{}",
        crate::interface::new_protocol_id("root")
    ));
    let instance_id = "runtime_god_counter";
    let (runtime, _rx) = test_runtime_at(&root);
    runtime
        .handle_command(
            AppCommand::new(
                "cmd_god_activity_create",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "activity_create",
                "instance_id": instance_id,
                "cartridge_id": "stardust.counter"
            })),
        )
        .await
        .unwrap();

    let unauthorized = runtime
        .handle_command(
            AppCommand::new(
                "cmd_god_unauthorized",
                "agent.game",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "activity_god_preview",
                "instance_id": instance_id,
                "input": "⟦set counter 7⟧"
            })),
        )
        .await;
    assert!(matches!(
        unauthorized,
        Err(crate::AppError::PermissionDenied(_))
    ));

    let preview = runtime
        .handle_command(
            AppCommand::new(
                "cmd_god_preview",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "activity_god_preview",
                "instance_id": instance_id,
                "input": "⟦set counter 7⟧ ⟦set target 9⟧"
            })),
        )
        .await
        .unwrap();
    assert_eq!(preview.payload["requires_confirmation"], true);
    assert!(preview.payload["checkpoint_id"].is_string());

    let denied = runtime
        .handle_command(
            AppCommand::new(
                "cmd_god_execute_denied",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "activity_god_execute",
                "instance_id": instance_id,
                "confirmation": false
            })),
        )
        .await;
    assert!(matches!(denied, Err(crate::AppError::PermissionDenied(_))));
    assert_eq!(
        runtime
            .activity_store
            .get_branch_event_count(&format!("{instance_id}.main"))
            .unwrap(),
        0
    );

    let executed = runtime
        .handle_command(
            AppCommand::new(
                "cmd_god_execute_confirmed",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "activity_god_execute",
                "instance_id": instance_id,
                "confirmation": true
            })),
        )
        .await
        .unwrap();
    assert_eq!(executed.payload["kind"], "executed");
    assert_eq!(executed.payload["event_ids"].as_array().unwrap().len(), 1);

    let stored = runtime
        .activity_store
        .get_instance(instance_id)
        .unwrap()
        .unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&stored.state_payload_json).unwrap(),
        serde_json::json!({"counter": 7, "target": 9})
    );
    let (restored, _rx) = restart_runtime_at(&root, runtime);
    let view = restored
        .handle_command(
            AppCommand::new(
                "cmd_god_read_restored",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsRead,
            )
            .with_payload(serde_json::json!({
                "scope": "activity_view",
                "instance_id": instance_id,
                "participant_id": "user"
            })),
        )
        .await
        .unwrap();
    assert_eq!(view.payload["is_god_modified"], true);
    assert_eq!(view.payload["recent_events"][0]["schema_id"], "god.batch");
    assert_eq!(
        view.payload["recent_events"][0]["visible_cartridge_events"][0]["kind"],
        "god_modified"
    );

    drop(restored);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn runtime_stardust_werewolf_is_secret_safe_and_restores_after_restart() {
    let root = std::env::temp_dir().join(format!(
        "elaina_stardust_werewolf_{}",
        crate::interface::new_protocol_id("root")
    ));
    let instance_id = "runtime_werewolf";
    let (runtime, _rx) = test_runtime_at(&root);
    let controller = Arc::new(WerewolfControllerHandler::valid());
    runtime
        .registry
        .register_object(controller.clone() as Arc<dyn AppObject>)
        .unwrap();
    let created = runtime
        .handle_command(
            AppCommand::new(
                "cmd_werewolf_create",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "activity_create",
                "instance_id": instance_id,
                "cartridge_id": "stardust.werewolf.standard7.seer",
                "participant_id": "user"
            })),
        )
        .await
        .unwrap();
    assert_eq!(
        created.payload["cartridge_projection"]["user"]["role"],
        "seer"
    );
    assert!(created.payload["cartridge_projection"]["players"]
        .as_array()
        .unwrap()
        .iter()
        .all(|player| player["role"].is_null()));
    assert!(created.payload["participants"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|participant| participant["id"] != "user")
        .all(|participant| participant["controller_kind"] == "llm"));

    let unauthorized = runtime
        .handle_command(
            AppCommand::new(
                "cmd_werewolf_secret_probe",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsRead,
            )
            .with_payload(serde_json::json!({
                "scope": "activity_view",
                "instance_id": instance_id,
                "participant_id": "elaina"
            })),
        )
        .await;
    assert!(matches!(
        unauthorized,
        Err(crate::AppError::PermissionDenied(_))
    ));

    runtime
        .handle_command(
            AppCommand::new(
                "cmd_werewolf_start",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "activity_transition",
                "instance_id": instance_id,
                "target": "running"
            })),
        )
        .await
        .unwrap();
    let premature_user_action = runtime
        .handle_command(
            AppCommand::new(
                "cmd_werewolf_premature_user_action",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "activity_submit_action",
                "instance_id": instance_id,
                "participant_id": "user",
                "intent": {
                    "schema_id": "night_action",
                    "actor": "user",
                    "payload": {"target": "elaina"}
                }
            })),
        )
        .await
        .unwrap();
    assert!(premature_user_action.payload["rejected"]
        .as_str()
        .unwrap()
        .contains("LLM controllers"));
    let controller_result = runtime
        .handle_command(
            AppCommand::new(
                "cmd_werewolf_controllers",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "activity_run_controllers",
                "instance_id": instance_id
            })),
        )
        .await
        .unwrap();
    assert_eq!(controller_result.payload["status"], "waiting_human");
    assert_eq!(controller_result.payload["actions_submitted"], 2);
    let first_round_calls = controller.participant_calls();
    assert_eq!(first_round_calls.len(), 2);
    assert!(!first_round_calls.iter().any(|id| id == "user"));
    let before = runtime
        .handle_command(
            AppCommand::new(
                "cmd_werewolf_before",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsRead,
            )
            .with_payload(serde_json::json!({
                "scope": "activity_view",
                "instance_id": instance_id,
                "participant_id": "user"
            })),
        )
        .await
        .unwrap();
    assert_eq!(before.payload["legal_schemas"][0]["id"], "night_action");
    assert_eq!(before.payload["turn_status"]["user_action_required"], true);
    assert_eq!(
        before.payload["turn_status"]["headline"],
        "现在轮到你进行夜间行动"
    );
    let state_hash = before.payload["state_content_hash"].as_str().unwrap();
    let inspected = runtime
        .handle_command(
            AppCommand::new(
                "cmd_werewolf_inspect",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "activity_submit_action",
                "instance_id": instance_id,
                "participant_id": "user",
                "intent": {
                    "action_id": "werewolf_inspect_1",
                    "schema_id": "night_action",
                    "actor": "user",
                    "payload": {"target": "elaina"},
                    "expected_state_hash": state_hash
                }
            })),
        )
        .await
        .unwrap();
    assert_eq!(inspected.payload["schema_id"], "night_action");
    let day_controllers = runtime
        .handle_command(
            AppCommand::new(
                "cmd_werewolf_day_controllers",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "activity_run_controllers",
                "instance_id": instance_id
            })),
        )
        .await
        .unwrap();
    assert_eq!(day_controllers.payload["status"], "waiting_human");
    assert_eq!(day_controllers.payload["actions_submitted"], 2);
    let (restored, _rx) = restart_runtime_at(&root, runtime);
    let view = restored
        .handle_command(
            AppCommand::new(
                "cmd_werewolf_restored",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsRead,
            )
            .with_payload(serde_json::json!({
                "scope": "activity_view",
                "instance_id": instance_id,
                "participant_id": "user"
            })),
        )
        .await
        .unwrap();
    assert_eq!(view.payload["cartridge_projection"]["phase"], "day_vote");
    assert_eq!(
        view.payload["cartridge_projection"]["inspections"]["elaina"],
        "wolf"
    );
    assert_eq!(view.payload["legal_schemas"][0]["id"], "vote");

    drop(restored);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn runtime_stardust_werewolf_pauses_and_retries_controller_failure() {
    let root = std::env::temp_dir().join(format!(
        "elaina_stardust_werewolf_controller_retry_{}",
        crate::interface::new_protocol_id("root")
    ));
    let (runtime, _rx) = test_runtime_at(&root);
    let invalid = Arc::new(WerewolfControllerHandler::invalid());
    runtime
        .registry
        .register_object(invalid.clone() as Arc<dyn AppObject>)
        .unwrap();
    let instance_id = "runtime_werewolf_controller_retry";

    runtime
        .handle_command(
            AppCommand::new(
                "cmd_werewolf_retry_create",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "activity_create",
                "instance_id": instance_id,
                "cartridge_id": "stardust.werewolf.standard7.villager",
                "participant_id": "user"
            })),
        )
        .await
        .unwrap();
    runtime
        .handle_command(
            AppCommand::new(
                "cmd_werewolf_retry_running",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "activity_transition",
                "instance_id": instance_id,
                "target": "running"
            })),
        )
        .await
        .unwrap();

    let failed = runtime
        .handle_command(
            AppCommand::new(
                "cmd_werewolf_retry_fail",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "activity_run_controllers",
                "instance_id": instance_id
            })),
        )
        .await
        .unwrap();
    assert_eq!(failed.payload["status"], "paused");
    assert_eq!(failed.payload["fault"]["participant_id"], "elaina");
    assert_eq!(failed.payload["fault"]["stage"], "parse");
    assert_eq!(
        runtime
            .activity_store
            .get_instance(instance_id)
            .unwrap()
            .unwrap()
            .lifecycle_state,
        "paused"
    );
    assert_eq!(
        runtime
            .activity_store
            .get_main_branch(instance_id)
            .unwrap()
            .unwrap()
            .event_count,
        0
    );
    assert_eq!(
        runtime
            .activity_store
            .get_audit_entries(instance_id)
            .unwrap()
            .iter()
            .filter(|entry| entry.kind == "controller_change")
            .count(),
        6
    );
    assert!(runtime
        .activity_store
        .get_audit_entries(instance_id)
        .unwrap()
        .iter()
        .any(|entry| entry.kind == "activity_controller_fault"));
    let (restored, _rx) = restart_runtime_at(&root, runtime);
    let restored_view = restored
        .handle_command(
            AppCommand::new(
                "cmd_werewolf_retry_restored_view",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsRead,
            )
            .with_payload(serde_json::json!({
                "scope": "activity_view",
                "instance_id": instance_id,
                "participant_id": "user"
            })),
        )
        .await
        .unwrap();
    assert_eq!(
        restored_view.payload["controller_status"]["state"],
        "faulted"
    );
    assert_eq!(
        restored_view.payload["controller_status"]["fault"]["participant_id"],
        "elaina"
    );
    let valid = Arc::new(WerewolfControllerHandler::valid());
    restored
        .registry
        .register_object(valid.clone() as Arc<dyn AppObject>)
        .unwrap();
    let retried = restored
        .handle_command(
            AppCommand::new(
                "cmd_werewolf_retry_resume",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "activity_run_controllers",
                "instance_id": instance_id,
                "resume": true
            })),
        )
        .await
        .unwrap();
    assert_eq!(retried.payload["status"], "waiting_human");
    assert_eq!(retried.payload["actions_submitted"], 5);
    assert_eq!(valid.participant_calls().len(), 5);
    assert!(restored
        .activity_store
        .get_audit_entries(instance_id)
        .unwrap()
        .iter()
        .any(|entry| entry.kind == "activity_controller_retry"));
    drop(restored);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn runtime_stardust_werewolf_random_role_persists_after_restart() {
    let root = std::env::temp_dir().join(format!(
        "elaina_stardust_werewolf_random_{}",
        crate::interface::new_protocol_id("root")
    ));
    let instance_id = "runtime_werewolf_random";
    let requested_cartridge_id = "stardust.werewolf.standard7.random";
    let (runtime, _rx) = test_runtime_at(&root);
    let created = runtime
        .handle_command(
            AppCommand::new(
                "cmd_werewolf_random_create",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsWrite,
            )
            .with_payload(serde_json::json!({
                "action": "activity_create",
                "instance_id": instance_id,
                "cartridge_id": requested_cartridge_id,
                "participant_id": "user"
            })),
        )
        .await
        .unwrap();
    let resolved_cartridge_id = created.payload["cartridge_id"]
        .as_str()
        .unwrap()
        .to_string();
    let resolved_role = created.payload["cartridge_projection"]["user"]["role"]
        .as_str()
        .unwrap()
        .to_string();

    assert!(resolved_cartridge_id.starts_with("stardust.werewolf.standard7."));
    assert_ne!(resolved_cartridge_id, requested_cartridge_id);
    assert!(matches!(
        resolved_role.as_str(),
        "wolf" | "seer" | "witch" | "hunter" | "guard" | "villager"
    ));
    assert_eq!(
        runtime
            .activity_store
            .get_instance(instance_id)
            .unwrap()
            .unwrap()
            .cartridge_id,
        resolved_cartridge_id
    );
    let (restored, _rx) = restart_runtime_at(&root, runtime);
    let view = restored
        .handle_command(
            AppCommand::new(
                "cmd_werewolf_random_restored",
                "ui.frontend",
                "runtime.elaina",
                CommandKind::SettingsRead,
            )
            .with_payload(serde_json::json!({
                "scope": "activity_view",
                "instance_id": instance_id,
                "participant_id": "user"
            })),
        )
        .await
        .unwrap();
    assert_eq!(view.payload["cartridge_id"], resolved_cartridge_id);
    assert_eq!(
        view.payload["cartridge_projection"]["user"]["role"],
        resolved_role
    );

    drop(restored);
    let _ = std::fs::remove_dir_all(root);
}

// ── Proactive Visual Roast: scoped SecurityGrant toggle (Step 1) ──────
//
// These tests cover the grant/permission matrix from
// `Docs/programs/PROACTIVE_PERCEPTION_AND_TOPIC_RESEARCH_PLAN.md` Step 1
// required test matrix:
//   - Unchecked checkbox means no matching active grant.
//   - Checking creates only the scoped proactive desktop-capture grant.
//   - Unchecking revokes the grant and leaves unrelated grants unchanged.
//   - A proactive capture command fails without the matching grant.
//   - The same command succeeds with the matching grant.
//   - The scoped grant does not authorize another source/origin/capability/payload.

const fn _doc_proactive_matrix_marker() {}

/// Test-only desktop-capture probe mirroring the real
/// `DesktopCaptureCapability` descriptor metadata that gates dispatch:
/// `requires_grant: true`, `sensitivity: dangerous`, `agent_usable: false`.
/// It records the payload it received so tests can assert the origin tag
/// is carried into the nested capture command.
struct DesktopCaptureProbe {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
    seen_payload: Mutex<Option<Value>>,
}

impl DesktopCaptureProbe {
    fn new() -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.desktop_capture",
                ObjectType::Capability,
                "Desktop Capture Probe",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.desktop_capture".into(),
                kind: CapabilityKind::DesktopCapture,
                name: "Desktop Capture Probe".into(),
                input_schema: Value::Null,
                output_schema: Value::Null,
                description: String::new(),
                extra: serde_json::json!({
                    "source": "system.vision",
                    "sensitivity": "dangerous",
                    "owner_layer": "service",
                    "owner_path": "service/media",
                    "ui_category": "vision",
                    "agent_usable": false,
                    "requires_grant": true,
                    "execution_model": "sync",
                }),
            },
            seen_payload: Mutex::new(None),
        }
    }

    fn seen_payload(&self) -> Option<Value> {
        self.seen_payload.lock().ok().and_then(|p| p.clone())
    }
}

impl AppObject for DesktopCaptureProbe {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for DesktopCaptureProbe {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            *self.seen_payload.lock().unwrap() = Some(input.payload.clone());
            Ok(CapabilityOutput {
                payload: serde_json::json!({ "path": "<test-capture>/desktop.png" }),
                artifacts: Vec::new(),
            })
        })
    }
}

const PROACTIVE_SOURCE: &str = crate::runtime::settings::proactive::PROACTIVE_VISUAL_ROAST_SOURCE;
const PROACTIVE_TARGET: &str = crate::runtime::settings::proactive::DESKTOP_CAPTURE_TARGET;
const PROACTIVE_ORIGIN: &str = crate::runtime::settings::proactive::PROACTIVE_VISUAL_ROAST_ORIGIN;

#[test]
fn proactive_visual_roast_grant_default_is_off() {
    let (runtime, _rx) = test_runtime();
    assert!(!runtime.proactive_visual_roast_grant_active());

    // Settings-read handler echoes the same off state.
    let read = AppCommand::new(
        "cmd_read_default",
        "ui.frontend",
        "runtime.elaina",
        CommandKind::SettingsRead,
    )
    .with_payload(serde_json::json!({ "scope": "proactive_visual_roast_grant" }));
    let value = runtime.handle_settings_read(&read).unwrap();
    assert_eq!(value["granted"], false);
    assert_eq!(value["source"], PROACTIVE_SOURCE);
    assert_eq!(value["target"], PROACTIVE_TARGET);
    assert_eq!(value["origin"], PROACTIVE_ORIGIN);
}

#[tokio::test]
async fn proactive_visual_roast_capture_denied_without_grant() {
    let (runtime, _rx) = test_runtime();
    let mut config = runtime.current_runtime_config();
    config.vision_primary.provider = "test-vision".into();
    config.vision_primary.model = "test-image-model".into();
    runtime.publish_runtime_config(config);
    let probe = Arc::new(DesktopCaptureProbe::new());
    runtime.registry.register_capability(probe.clone()).unwrap();

    // No grant → dispatch must be denied, and the capture probe must not run.
    let result = runtime
        .dispatch_proactive_visual_roast_capture()
        .await
        .unwrap();
    assert!(
        !result.ok,
        "capture must be denied without the scoped grant, got {:?}",
        result
    );
    assert!(probe.seen_payload().is_none());
}

#[tokio::test]
async fn ui_frontend_explicit_desktop_capture_acl_is_preserved() {
    let (runtime, _rx) = test_runtime();
    let probe = Arc::new(DesktopCaptureProbe::new());
    runtime.registry.register_capability(probe.clone()).unwrap();

    let command = AppCommand::new(
        "cmd_ui_capture_without_grant",
        "ui.frontend",
        "capability.desktop_capture",
        CommandKind::DesktopCapture,
    )
    .with_payload(serde_json::json!({}));

    let result = runtime.dispatch(command).await.unwrap();
    assert!(
        result.ok,
        "the built-in UI desktop-capture ACL must survive metadata policy"
    );
    assert!(probe.seen_payload().is_some());
}

#[tokio::test]
async fn ui_frontend_explicit_camera_capture_acl_is_preserved() {
    let (runtime, _rx) = test_runtime();
    let mut probe = SecurityContextProbe::new();
    probe.descriptor.extra = serde_json::json!({
        "sensitivity": "dangerous",
        "agent_usable": false,
        "requires_grant": true,
    });
    let probe = Arc::new(probe);
    runtime.registry.register_capability(probe.clone()).unwrap();

    let command = AppCommand::new(
        "cmd_ui_camera_without_ledger_grant",
        "ui.frontend",
        "capability.camera_capture",
        CommandKind::CameraCapture,
    );

    let result = runtime.dispatch(command).await.unwrap();
    assert!(
        result.ok,
        "the built-in UI camera-capture ACL must survive metadata policy"
    );
    assert!(probe.seen_security().is_some());
}

#[tokio::test]
async fn ui_frontend_unlisted_command_kind_still_requires_grant() {
    let (runtime, _rx) = test_runtime();
    let mut probe = DesktopCaptureProbe::new();
    probe.descriptor.kind = CapabilityKind::Custom("desktop_probe".into());
    let probe = Arc::new(probe);
    runtime.registry.register_capability(probe.clone()).unwrap();

    let command = AppCommand::new(
        "cmd_ui_unlisted_capture",
        "ui.frontend",
        "capability.desktop_capture",
        CommandKind::Custom("desktop_probe".into()),
    );

    let result = runtime.dispatch(command).await.unwrap();
    assert!(
        !result.ok,
        "default-open custom command kinds must not count as a static ACL allow"
    );
    assert!(probe.seen_payload().is_none());
}

#[tokio::test]
async fn ui_frontend_dangerous_command_runs_with_matching_grant() {
    let (runtime, _rx) = test_runtime();
    let probe = Arc::new(DesktopCaptureProbe::new());
    runtime.registry.register_capability(probe.clone()).unwrap();
    runtime
        .repo
        .upsert_security_grant(
            "ui.frontend",
            "capability.desktop_capture",
            Some(&CommandKind::DesktopCapture),
            "Allow an explicitly granted UI capture",
            &serde_json::json!({}),
            None,
            "test",
        )
        .unwrap();

    let command = AppCommand::new(
        "cmd_ui_capture_with_grant",
        "ui.frontend",
        "capability.desktop_capture",
        CommandKind::DesktopCapture,
    )
    .with_payload(serde_json::json!({}));

    let result = runtime.dispatch(command).await.unwrap();
    assert!(
        result.ok,
        "a matching UI grant should authorize the command"
    );
    assert!(probe.seen_payload().is_some());
}

#[tokio::test]
async fn proactive_visual_roast_capture_allowed_with_scoped_grant() {
    let (runtime, _rx) = test_runtime();
    let mut config = runtime.current_runtime_config();
    config.vision_primary.provider = "test-vision".into();
    config.vision_primary.model = "test-image-model".into();
    runtime.publish_runtime_config(config);
    let probe = Arc::new(DesktopCaptureProbe::new());
    runtime.registry.register_capability(probe.clone()).unwrap();

    // Enable the grant via the settings write handler.
    let write = AppCommand::new(
        "cmd_enable",
        "ui.frontend",
        "runtime.elaina",
        CommandKind::SettingsWrite,
    )
    .with_payload(serde_json::json!({
        "action": "set_proactive_visual_roast_grant",
        "enabled": true,
    }));
    let value = runtime.handle_settings_write(&write).await.unwrap();
    assert_eq!(value["granted"], true);
    assert!(runtime.proactive_visual_roast_grant_active());

    // Capture now succeeds and the origin tag reaches the probe payload.
    let result = runtime
        .dispatch_proactive_visual_roast_capture()
        .await
        .unwrap();
    assert!(result.ok, "capture must succeed with the grant");
    let seen = probe.seen_payload().expect("probe ran");
    assert_eq!(seen["origin"], PROACTIVE_ORIGIN);
    assert_eq!(seen["automatic"], true);
}

#[tokio::test]
async fn proactive_visual_roast_grant_revoked_immediately() {
    let (runtime, _rx) = test_runtime();
    let mut config = runtime.current_runtime_config();
    config.vision_primary.provider = "test-vision".into();
    config.vision_primary.model = "test-image-model".into();
    runtime.publish_runtime_config(config);
    let probe = Arc::new(DesktopCaptureProbe::new());
    runtime.registry.register_capability(probe.clone()).unwrap();

    runtime.set_proactive_visual_roast_grant(true).unwrap();
    assert!(runtime.proactive_visual_roast_grant_active());

    runtime.set_proactive_visual_roast_grant(false).unwrap();
    assert!(!runtime.proactive_visual_roast_grant_active());

    let result = runtime
        .dispatch_proactive_visual_roast_capture()
        .await
        .unwrap();
    assert!(!result.ok, "capture must be denied after revoke");
    assert!(probe.seen_payload().is_none());
}

#[tokio::test]
async fn proactive_visual_roast_revokes_only_scoped_grant() {
    let (runtime, _rx) = test_runtime();

    // An unrelated grant that must survive the proactive revoke.
    runtime
        .repo
        .upsert_security_grant(
            "plugin.weather",
            "capability.camera_capture",
            Some(&CommandKind::CameraCapture),
            "Unrelated plugin camera grant",
            &serde_json::json!({}),
            None,
            "ui.frontend",
        )
        .unwrap();

    runtime.set_proactive_visual_roast_grant(true).unwrap();
    runtime.set_proactive_visual_roast_grant(false).unwrap();

    // The unrelated grant must still be allowed.
    let survivors = runtime
        .repo
        .get_security_grant_candidates(
            "plugin.weather",
            "capability.camera_capture",
            &CommandKind::CameraCapture,
        )
        .unwrap();
    assert!(
        survivors.iter().any(|g| g.allowed),
        "unrelated grant must remain active after proactive revoke"
    );
    // The proactive grant is gone / disabled.
    assert!(!runtime.proactive_visual_roast_grant_active());
}

#[tokio::test]
async fn proactive_visual_roast_grant_does_not_authorize_other_sources() {
    let (runtime, _rx) = test_runtime();
    let probe = Arc::new(DesktopCaptureProbe::new());
    runtime.registry.register_capability(probe.clone()).unwrap();

    runtime.set_proactive_visual_roast_grant(true).unwrap();

    // A different source trying the same capture must still be denied
    // even though a desktop-capture grant for another principal exists.
    let other = AppCommand::new(
        "cmd_other_source",
        "agent.intruder",
        PROACTIVE_TARGET,
        CommandKind::DesktopCapture,
    )
    .with_payload(serde_json::json!({ "origin": PROACTIVE_ORIGIN }));
    let result = runtime.dispatch(other).await.unwrap();
    assert!(
        !result.ok,
        "grant scoped to companion.* must not cover agent.*"
    );
    assert!(probe.seen_payload().is_none());
}

#[tokio::test]
async fn proactive_visual_roast_grant_does_not_authorize_other_origins() {
    let (runtime, _rx) = test_runtime();
    let probe = Arc::new(DesktopCaptureProbe::new());
    runtime.registry.register_capability(probe.clone()).unwrap();

    runtime.set_proactive_visual_roast_grant(true).unwrap();

    // The dedicated entry point fixes the origin, but a hand-crafted
    // command from the principal with a different origin must be denied
    // because the scope requires payload_equals.origin == proactive_visual_roast.
    let forged = AppCommand::new(
        "cmd_forged_origin",
        PROACTIVE_SOURCE,
        PROACTIVE_TARGET,
        CommandKind::DesktopCapture,
    )
    .with_payload(serde_json::json!({ "origin": "manual_vision" }));
    let result = runtime.dispatch(forged).await.unwrap();
    assert!(
        !result.ok,
        "scope must reject commands without the proactive origin"
    );
    assert!(probe.seen_payload().is_none());
}

#[tokio::test]
async fn proactive_visual_roast_grant_does_not_authorize_other_capabilities() {
    let (runtime, _rx) = test_runtime();
    // Register a different grant-required capability and confirm the
    // proactive desktop-capture grant does not satisfy it.
    let camera_probe = Arc::new(crate::runtime::tests::SecurityContextProbe::new());
    runtime.registry.register_capability(camera_probe).unwrap();

    runtime.set_proactive_visual_roast_grant(true).unwrap();

    let camera = AppCommand::new(
        "cmd_camera_via_proactive_source",
        PROACTIVE_SOURCE,
        "capability.camera_capture",
        CommandKind::CameraCapture,
    );
    let result = runtime.dispatch(camera).await.unwrap();
    assert!(
        !result.ok,
        "desktop-capture grant must not authorize camera_capture"
    );
}
