use super::*;
use crate::domain::task::TaskStatus;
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
    let runtime = Arc::new(AppRuntime::new_with_root(
        RuntimeConfig::default(),
        repo,
        event_bus,
        Arc::new(crate::infra::vfs::VfsMount::new()),
        root,
    ));
    runtime
        .scheduler
        .set_enabled("idle_proactive_greeting", true);
    (runtime, rx)
}

#[test]
fn diary_schedule_uses_retryable_queue_without_marking_completion_early() {
    let root = std::env::temp_dir().join(format!(
        "elaina_diary_schedule_test_{}",
        crate::interface::new_protocol_id("root")
    ));
    let (event_bus, _rx) = EventBus::new(16);
    let repo = Arc::new(PostgresMemoryRepository::new_for_tests().unwrap());
    let runtime = Arc::new(AppRuntime::new_with_root(
        RuntimeConfig::default(),
        repo,
        event_bus,
        Arc::new(crate::infra::vfs::VfsMount::new()),
        &root,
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
    use crate::domain::life::time_awareness::{AbsenceLevel, TimePhase};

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
    let context = &greeting["payload"]["time_context"];
    assert_eq!(context["absence"], "MultiDayAbsence");
    assert_eq!(context["minutes_since_last_interaction"], 3 * 1440);
    assert_eq!(context["days_since_last_interaction"], 3);
    let absence_guidance = AbsenceLevel::MultiDayAbsence.guidance();
    assert_eq!(context["absence_guidance"], absence_guidance);
    let hour = context["local_hour"].as_u64().unwrap();
    assert!(hour < 24);
    let rhythm = TimePhase::from_hour(hour as u32).rhythm_profile();
    assert_eq!(context["rhythm_id"], rhythm.id);
    assert_eq!(context["rhythm_label"], rhythm.label);
    assert_eq!(context["dialogue_tone"], rhythm.dialogue_tone);
    let prompt = greeting["payload"]["text"].as_str().unwrap();
    assert!(prompt.contains(absence_guidance));
    assert!(prompt.contains(rhythm.label));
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


// ── Proactive Visual Roast: scoped SecurityGrant toggle (Step 1) ──────
//
// These tests cover the grant/permission matrix from
// `Docs/archive/PROACTIVE_PERCEPTION_AND_TOPIC_RESEARCH_PLAN.md` Step 1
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
    fail: Mutex<bool>,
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
            fail: Mutex::new(false),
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
            if *self.fail.lock().unwrap() {
                return Err(AppError::Other("capture probe failed".into()));
            }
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

    let mut events = runtime.event_bus.subscribe();
    // Capture now succeeds and the origin tag reaches the probe payload.
    let result = runtime
        .dispatch_proactive_visual_roast_capture()
        .await
        .unwrap();
    assert!(result.ok, "capture must succeed with the grant");
    let seen = probe.seen_payload().expect("probe ran");
    assert_eq!(seen["origin"], PROACTIVE_ORIGIN);
    assert_eq!(seen["automatic"], true);

    *probe.fail.lock().unwrap() = true;
    let error = runtime
        .dispatch(
            AppCommand::new(
                "cmd_capture_failed",
                PROACTIVE_SOURCE,
                PROACTIVE_TARGET,
                CommandKind::DesktopCapture,
            )
            .with_correlation("capture_test")
            .with_payload(serde_json::json!({
                "origin": PROACTIVE_ORIGIN, "automatic": true,
            })),
        )
        .await
        .unwrap_err();
    assert!(matches!(error, AppError::Other(ref message) if message == "capture probe failed"));
    let lifecycle: Vec<_> = std::iter::from_fn(|| events.try_recv().ok())
        .filter_map(|event| match event {
            AppEvent::Object(event) if event.payload["capability_id"] == PROACTIVE_TARGET => {
                Some(event)
            }
            _ => None,
        })
        .collect();
    assert_eq!(lifecycle.len(), 4);
    let ids: std::collections::HashSet<_> = lifecycle.iter().map(|event| &event.id).collect();
    assert_eq!(ids.len(), 4, "every lifecycle event has its own identity");
    let expected = [
        (
            OperationStatus::Started,
            "capability_started",
            result.command_id.as_str(),
            "",
        ),
        (
            OperationStatus::Finished,
            "capability_finished",
            result.command_id.as_str(),
            "",
        ),
        (
            OperationStatus::Started,
            "capability_started",
            "cmd_capture_failed",
            "capture_test",
        ),
        (
            OperationStatus::Failed,
            "capability_failed",
            "cmd_capture_failed",
            "capture_test",
        ),
    ];
    for (event, (status, name, command_id, correlation)) in lifecycle.iter().zip(expected) {
        assert!(event.id.starts_with("evt_cap"));
        assert_eq!(event.source, "runtime.elaina");
        assert_eq!(event.target.as_deref(), Some(PROACTIVE_TARGET));
        assert_eq!(event.kind, EventKind::OutputDelta);
        assert_eq!(event.status, Some(status));
        assert_eq!(event.causation_id.as_deref(), Some(command_id));
        assert_eq!(event.correlation_id.as_deref(), Some(correlation));
        assert_eq!(
            event.payload,
            serde_json::json!({"capability_id": PROACTIVE_TARGET, "event": name})
        );
    }
    assert!(lifecycle[..3].iter().all(|event| event.error.is_none()));
    let failure = lifecycle[3]
        .error
        .as_ref()
        .expect("failed event carries the error");
    assert_eq!(failure.kind, ProtocolErrorKind::Internal);
    assert_eq!(failure.code, "internal.error");
    assert_eq!(failure.message, "capture probe failed");
    assert!(!failure.retryable);
    assert!(failure.details.is_null());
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

struct OwnedDialogueProbe {
    metadata: ObjectMetadata,
    seen: Mutex<Vec<Value>>,
    reject: bool,
}
impl OwnedDialogueProbe {
    fn new(target: &str, reject: bool) -> Self {
        Self {
            metadata: ObjectMetadata::new(target, ObjectType::Engine, "Owned dialogue probe"),
            seen: Mutex::new(Vec::new()),
            reject,
        }
    }
}
impl AppObject for OwnedDialogueProbe {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
    fn as_command_handler(&self) -> Option<&dyn CommandHandler> {
        Some(self)
    }
}
impl CommandHandler for OwnedDialogueProbe {
    fn handle_command<'a>(&'a self, command: AppCommand) -> BoxFuture<'a, Result<CommandResult>> {
        Box::pin(async move {
            self.seen.lock().unwrap().push(command.payload.clone());
            if self.reject {
                return Err(AppError::Other("Queue rejected request".into()));
            }
            Ok(CommandResult::accepted(&command))
        })
    }
}

#[tokio::test]
async fn rejected_lumos_turn_restores_pending_cue_and_retired_payload_never_dispatches() {
    let root = std::env::temp_dir().join(new_protocol_id("cue_recovery"));
    let (runtime, _rx) = test_runtime_at(&root);
    let probe = Arc::new(OwnedDialogueProbe::new("engine.dialogue", true));
    runtime.registry.register_object(probe.clone()).unwrap();
    runtime.record_life_interruption(InterruptionRequest::default());
    let rejected = AppCommand::new(
        "cmd_reject",
        "ui.frontend",
        "engine.dialogue",
        CommandKind::DialogueSendText,
    )
    .with_payload(serde_json::json!({"text":"hello"}));
    assert!(runtime.dispatch(rejected).await.is_err());
    assert!(runtime
        .lumos
        .read()
        .unwrap()
        .state
        .interruption_cue
        .is_some());
    let legacy = AppCommand::new("cmd_retired", "ui.frontend", "engine.dialogue", CommandKind::DialogueSendText)
        .with_payload(serde_json::json!({"text":"legacy","turn_context":{"rp":{"sessionId":"same","mode":"roleplay"}}}));
    assert!(runtime.dispatch(legacy).await.is_err());
    assert_eq!(probe.seen.lock().unwrap().len(), 1);
    assert!(runtime.take_interruption_cue().is_some());
    let before = runtime.life_state_snapshot().unwrap();
    let invalid_interrupt = AppCommand::new(
        "cmd_invalid_interrupt",
        "ui.frontend",
        "engine.dialogue",
        CommandKind::DialogueInterrupt,
    )
    .with_payload(serde_json::json!({"kind":"direct_send","speech_id":"invalid id"}));
    assert!(runtime.dispatch(invalid_interrupt).await.is_err());
    assert_eq!(
        runtime.life_state_snapshot().unwrap()["relationship"],
        before["relationship"]
    );
    for turn_id in [None, Some(""), Some(" padded"), Some("非ASCII")] {
        let timeout = AppCommand::new(
            "cmd_invalid_timeout",
            "ui.frontend",
            "engine.dialogue",
            CommandKind::DialogueInterrupt,
        )
        .with_payload(serde_json::json!({
            "kind": "turn_timeout", "turn_id": turn_id, "speech_id": "invalid id",
        }));
        assert!(
            matches!(runtime.dispatch(timeout).await.unwrap_err(), AppError::Parse(message)
            if message == "turn_timeout requires a canonical target turn_id")
        );
    }
    assert_eq!(
        runtime.life_state_snapshot().unwrap()["relationship"],
        before["relationship"]
    );
    assert_eq!(probe.seen.lock().unwrap().len(), 1);
    drop(runtime);
    let _ = std::fs::remove_dir_all(root);
}

