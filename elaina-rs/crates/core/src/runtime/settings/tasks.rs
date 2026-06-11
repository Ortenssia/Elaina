use crate::domain::life::{emotion::EmotionEventKind, intent::LifeIntentStatus};
use crate::domain::task::{
    default_required_capabilities, parse_requested_steps, parse_world_artifact_refs,
    ActionStepPatch, ActionStepStatus, TaskPatch, TaskStatus,
};
use crate::interface::command::AppCommand;
use crate::interface::{new_protocol_id, OperationStatus};
use crate::service::agent::world_artifacts::build_world_artifact_context;
use crate::{AppError, Result};

use super::super::helpers::*;

impl super::super::AppRuntime {
    pub(super) fn dispatch_tasks_read(
        &self,
        scope: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match scope {
            "tasks" => Some(serde_json::to_value(self.tasks.list()).map_err(AppError::from)),
            "action_plans" => {
                Some(serde_json::to_value(self.action_plans.list()).map_err(AppError::from))
            }
            "world_artifacts" => {
                Some(build_world_artifact_context(&command.payload).map_err(AppError::Other))
            }
            _ => None,
        }
    }

    pub(super) async fn dispatch_tasks_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match action {
            "create_task" => {
                let title = payload_str(command, "title").ok()?;
                let id = command
                    .payload
                    .get("id")
                    .and_then(serde_json::Value::as_str)
                    .map(ToString::to_string)
                    .unwrap_or_else(|| new_protocol_id("task"));
                let priority = command
                    .payload
                    .get("priority")
                    .and_then(serde_json::Value::as_i64)
                    .unwrap_or(50) as i32;
                let schedule = command
                    .payload
                    .get("schedule")
                    .and_then(serde_json::Value::as_str)
                    .map(ToString::to_string);
                let memory_context = command
                    .payload
                    .get("memory_context")
                    .cloned()
                    .unwrap_or_else(|| serde_json::json!({}));
                let task = self.tasks.create(
                    id,
                    title.to_string(),
                    command.source.clone(),
                    priority,
                    schedule,
                    default_required_capabilities(&command.payload),
                    memory_context,
                );
                self.persist_task(&task).ok()?;
                self.emit_task_event(command, &task, OperationStatus::Accepted);
                Some(serde_json::to_value(task).map_err(AppError::from))
            }
            "update_task" => {
                let id = payload_str(command, "id").ok()?;
                let patch = TaskPatch {
                    title: command
                        .payload
                        .get("title")
                        .and_then(serde_json::Value::as_str)
                        .map(ToString::to_string),
                    priority: command
                        .payload
                        .get("priority")
                        .and_then(serde_json::Value::as_i64)
                        .map(|v| v as i32),
                    schedule: command.payload.get("schedule").map(|v| {
                        if v.is_null() {
                            None
                        } else {
                            v.as_str().map(ToString::to_string)
                        }
                    }),
                    status: command
                        .payload
                        .get("status")
                        .cloned()
                        .map(serde_json::from_value)
                        .transpose()
                        .ok()?,
                    required_capabilities: command
                        .payload
                        .get("required_capabilities")
                        .map(default_required_capabilities),
                    memory_context: command.payload.get("memory_context").cloned(),
                    last_error: command.payload.get("last_error").map(|v| {
                        if v.is_null() {
                            None
                        } else {
                            v.as_str().map(ToString::to_string)
                        }
                    }),
                };
                let task = self
                    .tasks
                    .update(id, patch)
                    .ok_or_else(|| AppError::NotFound(format!("Task '{id}' not found")))
                    .ok()?;
                self.persist_task(&task).ok()?;
                self.emit_task_event(command, &task, task_status_to_operation(&task.status));
                match task.status {
                    TaskStatus::Completed => {
                        self.record_life_emotion_event(EmotionEventKind::TaskCompleted);
                        self.record_life_intent_task_outcome(&task.id, LifeIntentStatus::Executed);
                    }
                    TaskStatus::Failed => {
                        self.record_life_emotion_event(EmotionEventKind::TaskFailed);
                        self.record_life_intent_task_outcome(&task.id, LifeIntentStatus::Failed);
                    }
                    TaskStatus::Cancelled => {
                        self.record_life_intent_task_outcome(&task.id, LifeIntentStatus::Suppressed)
                    }
                    _ => {}
                }
                Some(serde_json::to_value(task).map_err(AppError::from))
            }
            "cancel_task" => {
                let id = payload_str(command, "id").ok()?;
                let task = self.tasks.update(
                    id,
                    TaskPatch {
                        status: Some(TaskStatus::Cancelled),
                        last_error: Some(None),
                        ..TaskPatch::default()
                    },
                )?;
                self.persist_task(&task).ok()?;
                self.emit_task_event(command, &task, OperationStatus::Cancelled);
                Some(serde_json::to_value(task).map_err(AppError::from))
            }
            "create_action_plan" => {
                let task_id = payload_str(command, "task_id").ok()?;
                let task = self.tasks.get(task_id)?;
                let plan_id = command
                    .payload
                    .get("id")
                    .and_then(serde_json::Value::as_str)
                    .map(ToString::to_string)
                    .unwrap_or_else(|| new_protocol_id("plan"));
                let plan = self.action_plans.create_for_task(
                    plan_id,
                    &task,
                    parse_requested_steps(&command.payload),
                    Some(parse_world_artifact_refs(&command.payload)),
                );
                self.persist_action_plan(&plan).ok()?;
                self.emit_action_plan_event(command, &plan, OperationStatus::Accepted);
                Some(serde_json::to_value(plan).map_err(AppError::from))
            }
            "start_action_plan" => {
                let id = payload_str(command, "id").ok()?;
                let plan = self.action_plans.start(id)?;
                if let Some(task) = self.tasks.update(
                    &plan.task_id,
                    TaskPatch {
                        status: Some(TaskStatus::Running),
                        last_error: Some(None),
                        ..TaskPatch::default()
                    },
                ) {
                    self.emit_task_event(command, &task, OperationStatus::Started);
                    self.persist_task(&task).ok()?;
                }
                self.persist_action_plan(&plan).ok()?;
                self.emit_action_plan_event(command, &plan, OperationStatus::Started);
                Some(serde_json::to_value(plan).map_err(AppError::from))
            }
            "execute_action_plan" => {
                let id = payload_str(command, "id").ok()?;
                let plan = self.execute_action_plan(command, id).await.ok()?;
                Some(serde_json::to_value(plan).map_err(AppError::from))
            }
            "complete_action_step" => {
                let plan_id = payload_str(command, "plan_id").ok()?;
                let step_id = payload_str(command, "step_id").ok()?;
                let plan = self.action_plans.patch_step(
                    plan_id,
                    step_id,
                    ActionStepPatch {
                        status: Some(ActionStepStatus::Completed),
                        result: Some(command.payload.get("result").cloned()),
                        error: Some(None),
                    },
                )?;
                self.persist_action_plan(&plan).ok()?;
                self.emit_action_plan_event(command, &plan, action_plan_operation_status(&plan));
                self.maybe_close_action_loop(command, &plan).ok()?;
                Some(serde_json::to_value(plan).map_err(AppError::from))
            }
            "fail_action_step" => {
                let plan_id = payload_str(command, "plan_id").ok()?;
                let step_id = payload_str(command, "step_id").ok()?;
                let error = command
                    .payload
                    .get("error")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("Action step failed")
                    .to_string();
                let plan = self.action_plans.patch_step(
                    plan_id,
                    step_id,
                    ActionStepPatch {
                        status: Some(ActionStepStatus::Failed),
                        result: None,
                        error: Some(Some(error.clone())),
                    },
                )?;
                if let Some(task) = self.tasks.update(
                    &plan.task_id,
                    TaskPatch {
                        status: Some(TaskStatus::Failed),
                        last_error: Some(Some(error)),
                        ..TaskPatch::default()
                    },
                ) {
                    self.persist_task(&task).ok()?;
                    self.emit_task_event(command, &task, OperationStatus::Failed);
                    self.record_life_emotion_event(EmotionEventKind::TaskFailed);
                }
                self.persist_action_plan(&plan).ok()?;
                self.emit_action_plan_event(command, &plan, OperationStatus::Failed);
                Some(serde_json::to_value(plan).map_err(AppError::from))
            }
            _ => None,
        }
    }
}
