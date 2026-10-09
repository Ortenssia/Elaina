use super::helpers::*;
use chrono::Utc;

use crate::domain::life::{emotion::EmotionEventKind, intent::LifeIntentStatus};
use crate::domain::task::{ActionPlan, ActionStepPatch, ActionStepStatus, TaskPatch, TaskStatus};
use crate::interface::command::{AppCommand, CommandResult};
use crate::interface::event_types::AppEvent;
use crate::interface::{new_protocol_id, EventKind, ObjectEvent, OperationStatus};
use crate::{AppError, Result};

impl super::AppRuntime {
    pub(super) async fn execute_action_plan(
        &self,
        command: &AppCommand,
        plan_id: &str,
    ) -> Result<ActionPlan> {
        let mut plan = self
            .action_plans
            .start(plan_id)
            .ok_or_else(|| AppError::NotFound(format!("Action plan '{plan_id}' not found")))?;
        self.persist_action_plan(&plan)?;
        if let Some(task) = self.tasks.update(
            &plan.task_id,
            TaskPatch {
                status: Some(TaskStatus::Running),
                last_error: Some(None),
                ..TaskPatch::default()
            },
        ) {
            self.persist_task(&task)?;
            self.emit_task_event(command, &task, OperationStatus::Started);
        }
        self.emit_action_plan_event(command, &plan, OperationStatus::Started);

        while matches!(
            action_plan_operation_status(&plan),
            OperationStatus::Accepted | OperationStatus::Started
        ) {
            let Some(step) = plan.steps.get(plan.cursor).cloned() else {
                break;
            };
            let step_kind = crate::interface::CommandKind::from_wire(&step.command_kind);
            let mut step_payload = step.payload.clone();
            if step_kind == crate::interface::CommandKind::SpeechSynthesize {
                let config = self.current_runtime_config();
                let payload = step_payload.as_object_mut().ok_or_else(|| {
                    AppError::Parse("Speech action step payload must be an object".into())
                })?;
                payload.insert(
                    "session_id".into(),
                    serde_json::json!(config.companion.session_id),
                );
                payload.insert("surface_mode".into(), serde_json::json!("companion"));
                payload.insert("standalone".into(), serde_json::json!(true));
                payload.remove("turn_id");
            }
            let step_command = AppCommand {
                protocol_version: crate::interface::BACKEND_PROTOCOL_VERSION.into(),
                id: new_protocol_id("cmd"),
                source: "runtime.action_loop".into(),
                target: step.target.clone(),
                kind: step_kind,
                correlation_id: command
                    .correlation_id
                    .clone()
                    .or_else(|| Some(format!("task_{}", plan.task_id))),
                causation_id: Some(command.id.clone()),
                payload: step_payload,
                timestamp: Utc::now(),
            };

            let timeout_ms = command
                .payload
                .get("async_step_timeout_ms")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(30_000);
            let result = Box::pin(self.dispatch(step_command)).await?;
            let patch = self
                .action_step_patch_from_result(result, timeout_ms)
                .await?;

            plan = self
                .action_plans
                .patch_step(plan_id, &step.id, patch)
                .ok_or_else(|| {
                    AppError::NotFound(format!(
                        "Action plan '{plan_id}' step '{}' not found",
                        step.id
                    ))
                })?;
            self.persist_action_plan(&plan)?;
            self.emit_action_plan_event(command, &plan, action_plan_operation_status(&plan));
            self.maybe_close_action_loop(command, &plan)?;
            if matches!(
                action_plan_operation_status(&plan),
                OperationStatus::Finished | OperationStatus::Failed | OperationStatus::Cancelled
            ) {
                break;
            }
        }
        Ok(plan)
    }

    pub(super) async fn action_step_patch_from_result(
        &self,
        result: CommandResult,
        timeout_ms: u64,
    ) -> Result<ActionStepPatch> {
        if !result.ok {
            return Ok(ActionStepPatch {
                status: Some(ActionStepStatus::Failed),
                result: None,
                error: Some(result.error.map(|error| error.message)),
            });
        }

        if result.status == OperationStatus::Accepted {
            return self
                .await_action_step_terminal_event(result, timeout_ms)
                .await;
        }

        Ok(ActionStepPatch {
            status: Some(ActionStepStatus::Completed),
            result: Some(Some(serde_json::json!({
                "command_id": result.command_id,
                "status": result.status,
                "payload": result.payload,
            }))),
            error: Some(None),
        })
    }

    pub(super) async fn await_action_step_terminal_event(
        &self,
        result: CommandResult,
        timeout_ms: u64,
    ) -> Result<ActionStepPatch> {
        let Some(correlation_id) = result.correlation_id.clone() else {
            return Ok(ActionStepPatch {
                status: Some(ActionStepStatus::Failed),
                result: None,
                error: Some(Some(format!(
                    "Accepted command '{}' has no correlation_id for terminal event tracking",
                    result.command_id
                ))),
            });
        };
        let command_id = result.command_id.clone();
        let mut rx = self.event_bus.subscribe();
        let wait = async move {
            loop {
                match rx.recv().await {
                    Ok(AppEvent::Object(event))
                        if event.correlation_id.as_deref() == Some(correlation_id.as_str())
                            && event.causation_id.as_deref() == Some(command_id.as_str())
                            && event
                                .status
                                .as_ref()
                                .is_some_and(OperationStatus::is_terminal) =>
                    {
                        return Ok(event);
                    }
                    Ok(_) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(error) => {
                        return Err(AppError::Other(format!(
                            "Action step event subscription closed: {error}"
                        )))
                    }
                }
            }
        };

        match tokio::time::timeout(std::time::Duration::from_millis(timeout_ms), wait).await {
            Ok(Ok(event)) => {
                let status = event.status.clone().unwrap_or(OperationStatus::Failed);
                if status == OperationStatus::Finished {
                    Ok(ActionStepPatch {
                        status: Some(ActionStepStatus::Completed),
                        result: Some(Some(serde_json::json!({
                            "command_id": result.command_id,
                            "status": status,
                            "event_id": event.id,
                            "event_kind": event.kind,
                            "source": event.source,
                            "payload": event.payload,
                        }))),
                        error: Some(None),
                    })
                } else {
                    let message = event
                        .error
                        .map(|error| error.message)
                        .unwrap_or_else(|| format!("Async command ended with status {status:?}"));
                    Ok(ActionStepPatch {
                        status: Some(ActionStepStatus::Failed),
                        result: None,
                        error: Some(Some(message)),
                    })
                }
            }
            Ok(Err(error)) => Err(error),
            Err(_) => Ok(ActionStepPatch {
                status: Some(ActionStepStatus::Failed),
                result: None,
                error: Some(Some(format!(
                    "Timed out waiting {timeout_ms}ms for terminal event from accepted command '{}'",
                    result.command_id
                ))),
            }),
        }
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

    pub(super) fn emit_action_plan_event(
        &self,
        command: &AppCommand,
        plan: &ActionPlan,
        status: OperationStatus,
    ) {
        let current_step = plan.steps.get(plan.cursor).cloned();
        let mut event = ObjectEvent::new(
            new_protocol_id("evt"),
            "runtime.action_loop",
            EventKind::StateChanged,
        )
        .with_target("ui.frontend")
        .with_status(status)
        .with_payload(serde_json::json!({
            "event": "action_plan_updated",
            "plan": plan,
            "plan_id": plan.id,
            "task_id": plan.task_id,
            "current_step": current_step,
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

    pub(super) fn maybe_close_action_loop(
        &self,
        command: &AppCommand,
        plan: &ActionPlan,
    ) -> Result<()> {
        if !matches!(
            action_plan_operation_status(plan),
            OperationStatus::Finished | OperationStatus::Failed | OperationStatus::Cancelled
        ) {
            return Ok(());
        }

        if let Some(task) = self.tasks.update(
            &plan.task_id,
            TaskPatch {
                status: Some(
                    if action_plan_operation_status(plan) == OperationStatus::Finished {
                        TaskStatus::Completed
                    } else {
                        TaskStatus::Failed
                    },
                ),
                last_error: Some(None),
                ..TaskPatch::default()
            },
        ) {
            self.persist_task(&task)?;
            self.emit_task_event(command, &task, action_plan_operation_status(plan));
            if action_plan_operation_status(plan) == OperationStatus::Finished {
                self.record_life_emotion_event(EmotionEventKind::TaskCompleted);
                self.record_life_intent_task_outcome(&task.id, LifeIntentStatus::Executed);
                let summary = format!(
                    "Action loop completed for task '{}': {} steps",
                    task.title,
                    plan.steps.len()
                );
                self.repo.add_episodic_milestone("action_loop", &summary)?;
                self.emit_memory_audit_event(command, "action_loop", &summary);
            } else if action_plan_operation_status(plan) == OperationStatus::Failed {
                self.record_life_emotion_event(EmotionEventKind::TaskFailed);
                self.record_life_intent_task_outcome(&task.id, LifeIntentStatus::Failed);
            }
        }
        Ok(())
    }
}
