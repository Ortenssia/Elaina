use super::helpers::*;
use chrono::Utc;

use crate::domain::life::intent::{LifeIntent, LifeIntentKind, LifeIntentStatus};
use crate::domain::task::{
    ActionPlan, ActionPlanStatus, ActionStep, ActionStepStatus, TaskPatch, TaskStatus,
};
use crate::infra::scheduler::{reset_steps_for_run, SchedulerJobStatus};
use crate::interface::command::AppCommand;
use crate::interface::{new_protocol_id, EventKind, ObjectEvent, OperationStatus};
use crate::service::proactive_os::{proactive_policy_allows_auto_execute, ProactiveModeId};
use crate::{AppError, Result};

impl super::AppRuntime {
    pub fn queued_life_intent_for_wake(&self) -> Option<(String, String)> {
        let now = Utc::now();
        let engine = self.lumos.read().ok()?;
        engine
            .state
            .intents
            .active
            .iter()
            .filter(|intent| intent.status == LifeIntentStatus::Queued)
            .filter(|intent| intent.expires_at > now)
            .filter_map(|intent| {
                intent.action_plan_id.as_ref().map(|plan_id| {
                    (
                        intent.priority,
                        intent.created_at,
                        intent.id.clone(),
                        plan_id.clone(),
                    )
                })
            })
            .max_by(|left, right| left.0.cmp(&right.0).then_with(|| right.1.cmp(&left.1)))
            .map(|(_, _, intent_id, plan_id)| (intent_id, plan_id))
    }

    pub async fn resume_queued_life_intent_after_wake(&self) -> Result<Option<String>> {
        let Some((intent_id, plan_id)) = self.queued_life_intent_for_wake() else {
            return Ok(None);
        };
        let command = AppCommand::new(
            new_protocol_id("cmd_wake"),
            "runtime.low_memory_wake",
            "runtime.elaina",
            crate::interface::CommandKind::SettingsWrite,
        )
        .with_payload(serde_json::json!({
            "action": "resume_queued_life_intent",
            "life_intent_id": intent_id.clone(),
            "action_plan_id": plan_id.clone(),
            "async_step_timeout_ms": 120_000,
        }));
        self.execute_action_plan(&command, &plan_id).await?;
        Ok(Some(intent_id))
    }

    pub(super) fn emit_task_event(
        &self,
        command: &AppCommand,
        task: &crate::domain::task::TaskRecord,
        status: OperationStatus,
    ) {
        let mut event = ObjectEvent::new(
            new_protocol_id("evt"),
            "runtime.task",
            EventKind::StateChanged,
        )
        .with_target("ui.frontend")
        .with_status(status)
        .with_payload(serde_json::json!({
            "task": task,
            "task_id": task.id,
            "task_status": task.status.clone(),
        }));
        if let Some(correlation_id) = &command.correlation_id {
            event = event.with_correlation(correlation_id.clone());
        }
        event = event.with_causation(command.id.clone());
        self.event_bus.emit_object(event);
    }

    pub(super) async fn enqueue_scheduler_job(
        &self,
        command: &AppCommand,
        job_id: &str,
        execute: bool,
    ) -> Result<serde_json::Value> {
        let job = self
            .scheduler
            .get(job_id)
            .ok_or_else(|| AppError::NotFound(format!("Scheduler job '{job_id}' not found")))?;
        if job.status != SchedulerJobStatus::Enabled {
            return Err(AppError::Unsupported(format!(
                "Scheduler job '{job_id}' is disabled"
            )));
        }

        let task_id = new_protocol_id("task_sched");
        let plan_id = new_protocol_id("plan_sched");
        let adapted_steps = self.scheduler_steps_for_run(&job, command);
        let scheduler_context = if job.id == "idle_proactive_greeting" {
            self.idle_greeting_context(command)
                .unwrap_or_else(|| job.memory_context.clone())
        } else {
            job.memory_context.clone()
        };
        let task = self.tasks.create(
            task_id.clone(),
            job.title.clone(),
            "runtime.scheduler".into(),
            job.priority,
            Some(format!("{:?}", job.trigger).to_lowercase()),
            job.required_capabilities.clone(),
            serde_json::json!({
                "scheduler_job_id": job.id.clone(),
                "scheduler_trigger": job.trigger.clone(),
                "scheduler_context": scheduler_context,
            }),
        );
        self.persist_task(&task)?;
        self.emit_task_event(command, &task, OperationStatus::Accepted);

        let plan =
            self.action_plans
                .create_for_task(plan_id.clone(), &task, Some(adapted_steps), None);
        self.persist_action_plan(&plan)?;
        self.emit_action_plan_event(command, &plan, OperationStatus::Accepted);

        let updated_job = self
            .scheduler
            .mark_run(job_id, &task_id, &plan_id)
            .ok_or_else(|| AppError::NotFound(format!("Scheduler job '{job_id}' not found")))?;
        self.persist_scheduler_state()?;
        self.emit_scheduler_event(command, &updated_job, OperationStatus::Accepted);

        if execute {
            let executed_plan = self.execute_action_plan(command, &plan_id).await?;
            return Ok(serde_json::json!({
                "job": updated_job,
                "task": task,
                "plan": executed_plan,
                "executed": true,
            }));
        }

        Ok(serde_json::json!({
            "job": updated_job,
            "task": task,
            "plan": plan,
            "executed": false,
        }))
    }

    pub(super) async fn tick_scheduler(&self, command: &AppCommand) -> Result<serde_json::Value> {
        let tick = parse_scheduler_tick(
            command
                .payload
                .get("tick")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("interval"),
        )?;
        let idle_minutes = command
            .payload
            .get("idle_minutes")
            .and_then(serde_json::Value::as_i64);
        let now = Utc::now();
        let due_jobs = self.scheduler.due_jobs(tick, now, idle_minutes);
        let proactive_mode = self.current_proactive_mode();
        let environment_policy = self
            .lumos
            .read()
            .ok()
            .map(|engine| engine.state.environment.policy());
        let mut triggered = Vec::new();
        let mut failed = Vec::new();

        for job in due_jobs {
            let job_id = job.id.clone();
            if job_id == "idle_proactive_greeting" {
                if !idle_decision_allows_enqueue(&command.payload) {
                    self.scheduler.mark_skipped(&job_id);
                    self.persist_scheduler_state()?;
                    tracing::info!(idle_minutes, "Idle dialogue decision: remain silent");
                    continue;
                }
            }
            let environment_allows = environment_policy
                .as_ref()
                .map(|policy| {
                    !(job.id == "idle_proactive_greeting"
                        && policy.suppress_low_priority_interruptions)
                })
                .unwrap_or(true);
            let auto_execute = job.auto_execute
                && environment_allows
                && proactive_policy_allows_auto_execute(proactive_mode, &job);
            match self
                .enqueue_scheduler_job(command, &job_id, auto_execute)
                .await
            {
                Ok(result) => triggered.push(result),
                Err(error) => failed.push(serde_json::json!({
                    "job_id": job_id,
                    "error": error.to_string(),
                })),
            }
        }

        Ok(serde_json::json!({
            "success": failed.is_empty(),
            "tick": format!("{:?}", tick).to_lowercase(),
            "idle_minutes": idle_minutes,
            "triggered": triggered,
            "failed": failed,
        }))
    }

    pub(super) fn enqueue_life_intents(&self, mut intents: Vec<LifeIntent>) {
        if intents.is_empty() {
            return;
        }

        let pending_ids = self
            .lumos
            .read()
            .ok()
            .map(|engine| {
                engine
                    .state
                    .intents
                    .active
                    .iter()
                    .filter(|intent| {
                        intent.status == crate::domain::life::intent::LifeIntentStatus::Pending
                    })
                    .map(|intent| intent.id.clone())
                    .collect::<std::collections::HashSet<_>>()
            })
            .unwrap_or_default();
        intents.retain(|intent| pending_ids.contains(&intent.id));
        if intents.is_empty() {
            return;
        }

        let mode = self.current_proactive_mode();
        let environment_policy = self
            .lumos
            .read()
            .ok()
            .map(|engine| engine.state.environment.policy());
        intents.sort_by(|left, right| right.priority.cmp(&left.priority));

        let winner_id = intents
            .iter()
            .find(|intent| {
                life_intent_allowed_by_mode(mode, intent)
                    && environment_policy
                        .as_ref()
                        .map(|policy| life_intent_allowed_by_environment(policy, intent))
                        .unwrap_or(true)
            })
            .map(|intent| intent.id.clone());

        for intent in intents {
            if Some(intent.id.as_str()) != winner_id.as_deref() {
                let allowed_by_mode = life_intent_allowed_by_mode(mode, &intent);
                let allowed_by_environment = environment_policy
                    .as_ref()
                    .map(|policy| life_intent_allowed_by_environment(policy, &intent))
                    .unwrap_or(true);
                let suppression_reason = if !allowed_by_mode {
                    mode.as_wire()
                } else if !allowed_by_environment {
                    "environment_editor_focus"
                } else {
                    "competition"
                };
                if let Ok(mut engine) = self.lumos.write() {
                    engine.mark_life_intent_suppressed(&intent.id, suppression_reason);
                }
                continue;
            }

            let task_id = new_protocol_id("task_life_intent");
            let plan_id = new_protocol_id("plan_life_intent");
            let task = self.tasks.create(
                task_id.clone(),
                intent.suggested_action.title.clone(),
                "runtime.life_intent".into(),
                intent.priority,
                Some("life_intent".into()),
                Vec::new(),
                serde_json::json!({
                    "life_intent": intent.clone(),
                    "ttl_seconds": intent.ttl_seconds,
                    "expires_at": intent.expires_at,
                }),
            );
            if let Err(error) = self.persist_task(&task) {
                self.tasks.remove(&task_id);
                tracing::warn!("Failed to persist life intent task: {error}");
                continue;
            }

            let current_config =
                crate::infra::loader::config::load_runtime_config(
                    &crate::infra::loader::paths::get_config_dir(),
                )
                .unwrap_or_else(|error| {
                    tracing::warn!(
                        "Failed to reload proactive topic research config; using startup snapshot: {error}"
                    );
                    self.current_runtime_config()
                });
            let plan = self.action_plans.create_for_task(
                plan_id.clone(),
                &task,
                Some(life_intent_action_steps(
                    &intent,
                    &current_config.companion.proactive_topic_research,
                )),
                None,
            );
            if let Err(error) = self.persist_action_plan(&plan) {
                self.action_plans.remove(&plan_id);
                if let Some(failed_task) = self.tasks.update(
                    &task_id,
                    TaskPatch {
                        status: Some(TaskStatus::Failed),
                        last_error: Some(Some(format!(
                            "failed to persist LifeIntent action plan: {error}"
                        ))),
                        ..TaskPatch::default()
                    },
                ) {
                    let _ = self.persist_task(&failed_task);
                }
                if let Ok(mut engine) = self.lumos.write() {
                    if engine.state.intents.mark_reconciliation_failed(
                        &intent.id,
                        Utc::now(),
                        "enqueue_plan_persistence_failed",
                    ) {
                        let _ = engine.persist_state();
                    }
                }
                tracing::warn!("Failed to persist life intent action plan: {error}");
                continue;
            }

            if let Ok(mut engine) = self.lumos.write() {
                let queued = engine.mark_life_intent_queued(
                    &intent.id,
                    task_id.clone(),
                    plan_id.clone(),
                    format!("queued_by_{}", mode.as_wire()),
                );
                if !matches!(queued, Ok(true)) {
                    drop(engine);
                    self.cancel_unstarted_life_intent_work(
                        &task_id,
                        &plan_id,
                        "failed to persist queued LifeIntent link",
                    );
                    if let Ok(mut engine) = self.lumos.write() {
                        if engine.state.intents.mark_reconciliation_failed(
                            &intent.id,
                            Utc::now(),
                            "enqueue_link_persistence_failed",
                        ) {
                            let _ = engine.persist_state();
                        }
                    }
                }
            }
        }
    }

    pub(super) fn reconcile_expired_life_intents(&self, intents: &[LifeIntent]) -> Result<()> {
        for intent in intents {
            let Some(task_id) = intent.scheduler_task_id.as_deref() else {
                continue;
            };
            let plan_id = intent.action_plan_id.as_deref();
            if let Some(task) = self.tasks.get(task_id) {
                match task.status {
                    TaskStatus::Pending => {
                        if let Some(cancelled) = self.tasks.update(
                            task_id,
                            TaskPatch {
                                status: Some(TaskStatus::Cancelled),
                                last_error: Some(Some(
                                    "LifeIntent TTL expired before start".into(),
                                )),
                                ..TaskPatch::default()
                            },
                        ) {
                            self.persist_task(&cancelled)?;
                        }
                    }
                    TaskStatus::Running => {
                        let mut context = task.memory_context.clone();
                        context["life_intent_expired_while_running"] =
                            serde_json::Value::Bool(true);
                        context["life_intent_expired_at"] =
                            serde_json::Value::String(Utc::now().to_rfc3339());
                        if let Some(updated) = self.tasks.update(
                            task_id,
                            TaskPatch {
                                memory_context: Some(context),
                                ..TaskPatch::default()
                            },
                        ) {
                            self.persist_task(&updated)?;
                        }
                    }
                    TaskStatus::Completed | TaskStatus::Failed | TaskStatus::Cancelled => {}
                }
            }
            if let Some(plan_id) = plan_id {
                if let Some(plan) = self.action_plans.get(plan_id) {
                    if plan.status == ActionPlanStatus::Planned {
                        if let Some(cancelled) = self.action_plans.cancel_if_unstarted(plan_id) {
                            self.persist_action_plan(&cancelled)?;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn reconcile_queued_life_intents_on_startup(&self) {
        let queued = self
            .lumos
            .read()
            .ok()
            .map(|engine| {
                engine
                    .state
                    .intents
                    .active
                    .iter()
                    .filter(|intent| {
                        intent.status == crate::domain::life::intent::LifeIntentStatus::Queued
                    })
                    .cloned()
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        for intent in queued {
            let task = intent
                .scheduler_task_id
                .as_deref()
                .and_then(|id| self.tasks.get(id));
            let plan = intent
                .action_plan_id
                .as_deref()
                .and_then(|id| self.action_plans.get(id));
            let terminal_status = task.as_ref().and_then(|task| match task.status {
                TaskStatus::Completed => {
                    Some(crate::domain::life::intent::LifeIntentStatus::Executed)
                }
                TaskStatus::Failed => Some(crate::domain::life::intent::LifeIntentStatus::Failed),
                TaskStatus::Cancelled => {
                    Some(crate::domain::life::intent::LifeIntentStatus::Suppressed)
                }
                TaskStatus::Pending | TaskStatus::Running => None,
            });
            if let (Some(task_id), Some(status)) =
                (intent.scheduler_task_id.as_deref(), terminal_status)
            {
                self.record_life_intent_task_outcome(task_id, status);
                continue;
            }
            if task.is_none() || plan.is_none() {
                if let Ok(mut engine) = self.lumos.write() {
                    if engine.state.intents.mark_reconciliation_failed(
                        &intent.id,
                        Utc::now(),
                        "missing_linked_runtime_work",
                    ) {
                        let _ = engine.persist_state();
                    }
                }
            }
        }
    }

    fn cancel_unstarted_life_intent_work(&self, task_id: &str, plan_id: &str, reason: &str) {
        if let Some(cancelled) = self.action_plans.cancel_if_unstarted(plan_id) {
            let _ = self.persist_action_plan(&cancelled);
        }
        if let Some(cancelled) = self.tasks.update(
            task_id,
            TaskPatch {
                status: Some(TaskStatus::Cancelled),
                last_error: Some(Some(reason.to_string())),
                ..TaskPatch::default()
            },
        ) {
            let _ = self.persist_task(&cancelled);
        }
    }

    pub(super) fn persist_task(&self, task: &crate::domain::task::TaskRecord) -> Result<()> {
        self.repo.upsert_task_record(task)
    }

    pub(super) fn persist_action_plan(&self, plan: &ActionPlan) -> Result<()> {
        self.repo.upsert_action_plan(plan)
    }

    pub(super) fn persist_scheduler_state(&self) -> Result<()> {
        self.scheduler.persist_to_file(&self.scheduler_state_path)
    }

    pub(super) fn current_proactive_mode(&self) -> ProactiveModeId {
        self.proactive_mode
            .read()
            .map(|mode| *mode)
            .unwrap_or_default()
    }

    fn scheduler_steps_for_run(
        &self,
        job: &crate::infra::scheduler::SchedulerJob,
        command: &AppCommand,
    ) -> Vec<ActionStep> {
        let mut steps = reset_steps_for_run(&job.steps);
        if job.id != "idle_proactive_greeting" {
            return steps;
        }

        let Some(context) = self.idle_greeting_context(command) else {
            return steps;
        };
        let decision = command
            .payload
            .get("idle_decision")
            .unwrap_or(&serde_json::Value::Null);
        let action = decision["action"].as_str().unwrap_or("silent");
        let topic = decision["prompt"].as_str().unwrap_or("");
        let text = format!(
            "伊蕾娜已私下决定{}。话题线索：{}。请结合近期对话和当前时间，以自然的角色口吻只说必要的一两句；若是追问，接住未完的话而不要重复旧话题；若是新话题，表达自己真正的想法。时间节律：{}；缺席提示：{}；季节提示：{}。",
            if action == "follow_up" { "温和追问" } else { "开启新话题" },
            topic,
            context["rhythm_label"].as_str().unwrap_or("unknown rhythm"),
            context["absence_guidance"].as_str().unwrap_or("no absence guidance"),
            context["season_hint"].as_str().unwrap_or("no season hint"),
        );
        for step in &mut steps {
            if step.id == "proactive_greeting" {
                step.payload["text"] = serde_json::Value::String(text.clone());
                step.payload["origin"] = serde_json::Value::String("proactive".into());
                step.payload["time_context"] = context.clone();
                let config = self.current_runtime_config();
                let tool_policy =
                    idle_turn_policy(action, &config.companion.proactive_topic_research);
                step.payload["turn_context"] = serde_json::json!({
                    "origin": "idle_reflection",
                    "proactive_kind": if action == "new_topic" { "explore_interest" } else { "check_on_user" },
                    "tool_policy": tool_policy,
                });
            }
        }
        steps
    }

    fn idle_greeting_context(&self, command: &AppCommand) -> Option<serde_json::Value> {
        let idle_minutes = command
            .payload
            .get("idle_minutes")
            .and_then(serde_json::Value::as_i64);
        let engine = self.lumos.read().ok()?;
        let time_context = if idle_minutes.is_some() {
            crate::domain::life::time_awareness::TimeContext::from_utc_local(
                Utc::now(),
                idle_minutes,
            )
        } else {
            engine.state.time_context.clone()
        };
        let rhythm = time_context.rhythm_profile();
        Some(serde_json::json!({
            "phase": format!("{:?}", time_context.phase),
            "local_hour": time_context.local_hour,
            "season": format!("{:?}", time_context.season),
            "season_hint": time_context.season.cultural_hint(),
            "minutes_since_last_interaction": time_context.minutes_since_last_interaction,
            "days_since_last_interaction": time_context.days_since_last_interaction,
            "absence": format!("{:?}", time_context.absence),
            "absence_guidance": time_context.absence.guidance(),
            "rhythm_id": rhythm.id,
            "rhythm_label": rhythm.label,
            "dialogue_tone": rhythm.dialogue_tone,
            "greeting_style": rhythm.greeting_style,
            "proactive_weight": rhythm.proactive_weight,
        }))
    }
}

fn idle_decision_allows_enqueue(payload: &serde_json::Value) -> bool {
    let action = payload
        .pointer("/idle_decision/action")
        .and_then(serde_json::Value::as_str);
    let prompt = payload
        .pointer("/idle_decision/prompt")
        .and_then(serde_json::Value::as_str);
    matches!(action, Some("follow_up" | "new_topic"))
        && prompt.is_some_and(|text| !text.trim().is_empty() && text.chars().count() <= 100)
}

fn idle_turn_policy(
    action: &str,
    config: &crate::infra::loader::config::ProactiveTopicResearchConfig,
) -> crate::service::dialogue::turn_policy::DialogueTurnToolPolicy {
    use crate::service::dialogue::turn_policy::DialogueTurnToolPolicy;
    if action == "new_topic" {
        DialogueTurnToolPolicy::for_proactive_research(config)
            .unwrap_or_else(DialogueTurnToolPolicy::no_tools)
    } else {
        DialogueTurnToolPolicy::no_tools()
    }
}

fn life_intent_allowed_by_mode(mode: ProactiveModeId, intent: &LifeIntent) -> bool {
    match mode {
        ProactiveModeId::Focus | ProactiveModeId::Quiet => intent.priority >= 90,
        ProactiveModeId::Companion => true,
        ProactiveModeId::Maintenance => matches!(intent.kind, LifeIntentKind::Rest),
    }
}

fn life_intent_allowed_by_environment(
    policy: &crate::domain::life::environment::EnvironmentPolicy,
    intent: &LifeIntent,
) -> bool {
    !(policy.suppress_low_priority_interruptions
        && intent.priority < 90
        && intent.suggested_action.requires_user_attention)
}

fn life_intent_action_steps(
    intent: &LifeIntent,
    research_config: &crate::infra::loader::config::ProactiveTopicResearchConfig,
) -> Vec<ActionStep> {
    let task_context = serde_json::json!({
        "life_intent_id": intent.id,
        "life_intent_kind": intent.kind,
        "source_state": intent.source_state,
        "suggested_action": intent.suggested_action,
    });
    let mut steps = Vec::new();

    if intent.suggested_action.requires_user_attention {
        // Build the typed proactive-research tool policy for eligible
        // topic-opening intents. greet/check_on_user/rest never carry a
        // research policy, so they receive no proactive web tools
        // regardless of the global setting.
        let research_policy = if intent.kind.is_eligible_for_proactive_research() {
            crate::service::dialogue::turn_policy::DialogueTurnToolPolicy::for_proactive_research(
                research_config,
            )
        } else {
            None
        };
        let mut dialogue_payload = serde_json::json!({
            "text": intent.suggested_action.dialogue_seed,
            "task": task_context,
            // Typed turn context so the dialogue service can narrow tools
            // and route the follow-up. origin=life_intent marks this as a
            // proactive topic turn; proactive_kind identifies the intent.
            "turn_context": {
                "origin": "life_intent",
                "proactive_kind": intent.kind.as_str(),
            },
        });
        if let Some(policy) = research_policy.as_ref() {
            dialogue_payload["turn_context"]["tool_policy"] =
                serde_json::to_value(policy).unwrap_or(serde_json::Value::Null);
        } else {
            // Eligibility aside, attach an explicit no-tools policy so an
            // ineligible proactive turn never inherits the direct-dialogue
            // tool set. This keeps greetings/check-ins/rest tool-free.
            dialogue_payload["turn_context"]["tool_policy"] = serde_json::to_value(
                crate::service::dialogue::turn_policy::DialogueTurnToolPolicy::no_tools(),
            )
            .unwrap_or(serde_json::Value::Null);
        }
        steps.push(ActionStep {
            id: "life_intent_dialogue".into(),
            modality: "dialogue".into(),
            target: "engine.dialogue".into(),
            command_kind: "dialogue_send_text".into(),
            payload: dialogue_payload,
            status: ActionStepStatus::Pending,
            result: None,
            error: None,
        });
    }

    steps.push(ActionStep {
        id: "life_intent_memory_writeback".into(),
        modality: "memory".into(),
        target: "runtime.elaina".into(),
        command_kind: "settings_write".into(),
        payload: serde_json::json!({
            "action": "record_memory_audit",
            "event_type": "life_intent",
            "summary": format!(
                "Life intent '{}' resolved through action queue",
                intent.kind.as_str()
            ),
            "task": task_context,
        }),
        status: ActionStepStatus::Pending,
        result: None,
        error: None,
    });

    steps
}

#[cfg(test)]
mod continuity_tests {
    use super::*;

    #[test]
    fn idle_silence_or_missing_prompt_never_enqueues_speech() {
        assert!(!idle_decision_allows_enqueue(&serde_json::json!({})));
        assert!(!idle_decision_allows_enqueue(&serde_json::json!({
            "idle_decision": { "action": "silent", "prompt": "" }
        })));
        assert!(!idle_decision_allows_enqueue(&serde_json::json!({
            "idle_decision": { "action": "new_topic", "prompt": "" }
        })));
        assert!(idle_decision_allows_enqueue(&serde_json::json!({
            "idle_decision": { "action": "follow_up", "prompt": "继续聊刚才的问题" }
        })));
    }

    #[test]
    fn only_new_topic_can_receive_configured_web_tools() {
        let config = crate::infra::loader::config::ProactiveTopicResearchConfig {
            mode: "search_and_read".into(),
            max_tool_calls: 2,
        };
        assert_eq!(idle_turn_policy("follow_up", &config).max_tool_calls, 0);
        let policy = idle_turn_policy("new_topic", &config);
        assert_eq!(policy.max_tool_calls, 2);
        assert_eq!(
            policy.allowed_capabilities,
            vec!["capability.web_search", "capability.read_web_page"]
        );
    }
}
