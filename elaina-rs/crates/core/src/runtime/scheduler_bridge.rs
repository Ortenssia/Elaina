use super::helpers::*;
use chrono::Utc;

use crate::domain::life::{
    emotion::EmotionEventKind,
    intent::{LifeIntent, LifeIntentKind, LifeIntentStatus},
};
use crate::infra::scheduler::{ScheduleTrigger, SchedulerJob, SchedulerJobStatus};
use crate::interface::command::{AppCommand, CommandKind};
use crate::interface::{new_protocol_id, EventKind, ObjectEvent, OperationStatus};
use crate::runtime::ProactiveModeId;
use crate::{AppError, Result};

impl super::AppRuntime {
    pub fn queued_life_intent_for_wake(&self) -> Option<String> {
        let now = Utc::now();
        let engine = self.lumos.read().ok()?;
        engine
            .state
            .intents
            .active
            .iter()
            .filter(|intent| intent.status == LifeIntentStatus::Queued)
            .filter(|intent| intent.expires_at > now)
            .max_by(|left, right| {
                left.priority
                    .cmp(&right.priority)
                    .then_with(|| right.created_at.cmp(&left.created_at))
            })
            .map(|intent| intent.id.clone())
    }

    pub async fn resume_queued_life_intent_after_wake(&self) -> Result<Option<String>> {
        let Some(intent_id) = self.queued_life_intent_for_wake() else {
            return Ok(None);
        };
        let intent = {
            let engine = self
                .lumos
                .read()
                .map_err(|_| AppError::Other("Failed to read Lumos engine state".into()))?;
            engine
                .state
                .intents
                .active
                .iter()
                .find(|item| item.id == intent_id)
                .cloned()
        };
        let Some(intent) = intent else {
            return Ok(None);
        };

        let wake_command = AppCommand::new(
            new_protocol_id("cmd_wake"),
            "runtime.low_memory_wake",
            "runtime.elaina",
            CommandKind::SettingsWrite,
        );
        let outcome = self.execute_life_intent(&wake_command, &intent).await;
        match outcome {
            Ok(()) => {
                self.record_life_emotion_event(EmotionEventKind::TaskCompleted);
                self.record_life_intent_outcome(&intent_id, LifeIntentStatus::Executed);
                Ok(Some(intent_id))
            }
            Err(error) => {
                self.record_life_emotion_event(EmotionEventKind::TaskFailed);
                self.record_life_intent_outcome(&intent_id, LifeIntentStatus::Failed);
                Err(error)
            }
        }
    }

    async fn execute_life_intent(&self, command: &AppCommand, intent: &LifeIntent) -> Result<()> {
        let current_config = self.current_runtime_config();
        let task_context = serde_json::json!({
            "life_intent_id": intent.id,
            "life_intent_kind": intent.kind,
            "source_state": intent.source_state,
            "suggested_action": intent.suggested_action,
        });

        if intent.suggested_action.requires_user_attention {
            let research_policy = if intent.kind.is_eligible_for_proactive_research() {
                crate::service::dialogue::turn_policy::DialogueTurnToolPolicy::for_proactive_research(
                    &current_config.companion.proactive_topic_research,
                )
            } else {
                None
            };
            let tool_policy = research_policy.unwrap_or_else(
                crate::service::dialogue::turn_policy::DialogueTurnToolPolicy::no_tools,
            );
            let dialogue_command = AppCommand::new(
                new_protocol_id("cmd"),
                "runtime.life_intent",
                "engine.dialogue",
                CommandKind::DialogueSendText,
            )
            .with_payload(serde_json::json!({
                "text": intent.suggested_action.dialogue_seed,
                "task": task_context,
                "turn_context": {
                    "origin": "life_intent",
                    "proactive_kind": intent.kind.as_str(),
                    "tool_policy": tool_policy,
                },
            }));
            let result = Box::pin(self.dispatch(dialogue_command)).await?;
            if !result.ok {
                let message = result
                    .error
                    .map(|error| error.message)
                    .unwrap_or_else(|| "Life intent dialogue failed".into());
                return Err(AppError::Other(message));
            }
        }

        let summary = format!("Life intent '{}' resolved directly", intent.kind.as_str());
        self.repo.add_episodic_milestone("life_intent", &summary)?;
        self.emit_memory_audit_event(command, "life_intent", &summary);
        Ok(())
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

        let updated_job = self
            .scheduler
            .mark_run(job_id)
            .ok_or_else(|| AppError::NotFound(format!("Scheduler job '{job_id}' not found")))?;
        self.persist_scheduler_state()?;
        self.emit_scheduler_event(command, &updated_job, OperationStatus::Accepted);

        if execute {
            match job.id.as_str() {
                "idle_proactive_greeting" => {
                    let payload = self.idle_greeting_dialogue_payload(command);
                    let dialogue_command = AppCommand::new(
                        new_protocol_id("cmd"),
                        "runtime.scheduler",
                        "engine.dialogue",
                        CommandKind::DialogueSendText,
                    )
                    .with_payload(payload);
                    let result = Box::pin(self.dispatch(dialogue_command)).await?;
                    if !result.ok {
                        let message = result
                            .error
                            .map(|error| error.message)
                            .unwrap_or_else(|| "Idle proactive greeting failed".into());
                        return Err(AppError::Other(message));
                    }
                }
                "startup_self_check" => {
                    let summary = "Scheduler ran startup self-check";
                    self.repo.add_episodic_milestone("scheduler", summary)?;
                    self.emit_memory_audit_event(command, "scheduler", summary);
                }
                "daily_memory_consolidation" => {
                    let summary = "Scheduler ran daily memory consolidation checkpoint";
                    self.repo.add_episodic_milestone("scheduler", summary)?;
                    self.emit_memory_audit_event(command, "scheduler", summary);
                }
                _ => {}
            }
            self.emit_scheduler_event(command, &updated_job, OperationStatus::Finished);
            return Ok(serde_json::json!({
                "job": updated_job,
                "executed": true,
            }));
        }

        Ok(serde_json::json!({
            "job": updated_job,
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
            if job_id == "idle_proactive_greeting" && !idle_decision_allows_enqueue(&command.payload)
            {
                self.scheduler.mark_skipped(&job_id);
                self.persist_scheduler_state()?;
                tracing::info!(idle_minutes, "Idle dialogue decision: remain silent");
                continue;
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
                    .filter(|intent| intent.status == LifeIntentStatus::Pending)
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

            if let Ok(mut engine) = self.lumos.write() {
                let queued = engine
                    .mark_life_intent_queued(&intent.id, format!("queued_by_{}", mode.as_wire()));
                if let Err(error) = queued {
                    tracing::warn!("Failed to persist queued LifeIntent '{}': {error}", intent.id);
                }
            }
        }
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

    pub(super) fn emit_memory_audit_event(
        &self,
        command: &AppCommand,
        event_type: &str,
        summary: &str,
    ) {
        let mut event = ObjectEvent::new(
            new_protocol_id("evt"),
            "service.memory",
            EventKind::StateChanged,
        )
        .with_target("ui.frontend")
        .with_status(OperationStatus::Finished)
        .with_payload(serde_json::json!({
            "event": "memory_audit_recorded",
            "event_type": event_type,
            "summary": summary,
        }));
        if let Some(correlation_id) = &command.correlation_id {
            event = event.with_correlation(correlation_id.clone());
        }
        event = event.with_causation(command.id.clone());
        self.event_bus.emit_object(event);
    }

    pub(super) fn emit_scheduler_event(
        &self,
        command: &AppCommand,
        job: &crate::infra::scheduler::SchedulerJob,
        status: OperationStatus,
    ) {
        let mut event = ObjectEvent::new(
            new_protocol_id("evt"),
            "runtime.scheduler",
            EventKind::StateChanged,
        )
        .with_target("ui.frontend")
        .with_status(status)
        .with_payload(serde_json::json!({
            "event": "scheduler_job_updated",
            "job": job,
            "job_id": job.id.clone(),
            "job_status": job.status.clone(),
        }));
        if let Some(correlation_id) = &command.correlation_id {
            event = event.with_correlation(correlation_id.clone());
        }
        event = event.with_causation(command.id.clone());
        self.event_bus.emit_object(event);
    }

    pub(super) fn idle_greeting_dialogue_payload(&self, command: &AppCommand) -> serde_json::Value {
        let Some(context) = self.idle_greeting_context(command) else {
            return serde_json::json!({
                "text": "系统检测到一段空闲时间。请以当前角色身份发起一句轻量、不过度打扰的问候。",
                "origin": "proactive",
            });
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
        let config = self.current_runtime_config();
        let tool_policy = idle_turn_policy(action, &config.companion.proactive_topic_research);
        serde_json::json!({
            "text": text,
            "origin": "proactive",
            "time_context": context,
            "turn_context": {
                "origin": "idle_reflection",
                "proactive_kind": if action == "new_topic" { "explore_interest" } else { "check_on_user" },
                "tool_policy": tool_policy,
            },
        })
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

fn proactive_policy_allows_auto_execute(mode: ProactiveModeId, job: &SchedulerJob) -> bool {
    if job.status != SchedulerJobStatus::Enabled || !job.auto_execute {
        return false;
    }
    match mode {
        ProactiveModeId::Focus | ProactiveModeId::Quiet => false,
        ProactiveModeId::Companion => !matches!(job.trigger, ScheduleTrigger::Manual),
        ProactiveModeId::Maintenance => {
            job.id.contains("self_check")
                || job.id.contains("maintenance")
                || job.id.contains("memory_consolidation")
        }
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
