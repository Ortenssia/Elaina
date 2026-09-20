use crate::domain::task::{ActionPlan, TaskStatus};
use crate::infra::scheduler::SchedulerTick;
use crate::interface::command::{AppCommand, CommandKind};
use crate::interface::OperationStatus;
use crate::{AppError, Result};

pub(super) fn payload_str<'a>(command: &'a AppCommand, key: &str) -> Result<&'a str> {
    command
        .payload
        .get(key)
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| AppError::Parse(format!("Missing '{key}' in payload")))
}

pub(super) fn payload_bool(command: &AppCommand, key: &str) -> bool {
    command
        .payload
        .get(key)
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
}

pub(super) fn payload_string_list(command: &AppCommand, key: &str) -> Result<Vec<String>> {
    let value = command
        .payload
        .get(key)
        .ok_or_else(|| AppError::Parse(format!("Missing '{key}' in payload")))?;
    let array = value
        .as_array()
        .ok_or_else(|| AppError::Parse(format!("'{key}' must be an array of strings")))?;
    let mut items = Vec::with_capacity(array.len());
    for entry in array {
        let text = entry
            .as_str()
            .ok_or_else(|| AppError::Parse(format!("'{key}' must contain only strings")))?;
        items.push(text.to_string());
    }
    Ok(items)
}

pub(super) fn task_status_to_operation(status: &TaskStatus) -> OperationStatus {
    match status {
        TaskStatus::Pending => OperationStatus::Accepted,
        TaskStatus::Running => OperationStatus::Started,
        TaskStatus::Completed => OperationStatus::Finished,
        TaskStatus::Failed => OperationStatus::Failed,
        TaskStatus::Cancelled => OperationStatus::Cancelled,
    }
}

pub(super) fn action_plan_operation_status(plan: &ActionPlan) -> OperationStatus {
    match plan.status {
        crate::domain::task::ActionPlanStatus::Planned => OperationStatus::Accepted,
        crate::domain::task::ActionPlanStatus::Running => OperationStatus::Started,
        crate::domain::task::ActionPlanStatus::Completed => OperationStatus::Finished,
        crate::domain::task::ActionPlanStatus::Failed => OperationStatus::Failed,
        crate::domain::task::ActionPlanStatus::Cancelled => OperationStatus::Cancelled,
    }
}

pub(super) fn readiness_check(id: &str, ok: bool, details: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "id": id,
        "ok": ok,
        "details": details,
    })
}

pub(super) fn command_kind_from_wire(kind: &str) -> CommandKind {
    CommandKind::from_wire(kind)
}

pub(super) fn command_kind_from_step(kind: &str) -> CommandKind {
    command_kind_from_wire(kind)
}

pub(super) fn parse_scheduler_tick(tick: &str) -> Result<SchedulerTick> {
    match tick {
        "startup" => Ok(SchedulerTick::Startup),
        "interval" => Ok(SchedulerTick::Interval),
        "idle" => Ok(SchedulerTick::Idle),
        "all" => Ok(SchedulerTick::All),
        other => Err(AppError::Unsupported(format!(
            "Scheduler tick '{other}' is not supported"
        ))),
    }
}

pub(super) fn payload_command_kind(command: &AppCommand, key: &str) -> Result<Option<CommandKind>> {
    let Some(value) = command.payload.get(key) else {
        return Ok(None);
    };
    if value.is_null() {
        return Ok(None);
    }
    serde_json::from_value(value.clone())
        .map(Some)
        .map_err(AppError::from)
}

pub(super) fn security_grant_matches_command(
    grant: &crate::infra::database::models::SecurityGrant,
    command: &AppCommand,
) -> bool {
    let Some(scope) = grant.scope_json.as_object() else {
        return true;
    };
    if scope.is_empty() {
        return true;
    }

    if let Some(required_keys) = scope
        .get("payload_has")
        .and_then(serde_json::Value::as_array)
    {
        let all_keys_present = required_keys
            .iter()
            .filter_map(serde_json::Value::as_str)
            .all(|key| command.payload.get(key).is_some());
        if !all_keys_present {
            return false;
        }
    }

    if let Some(required_values) = scope
        .get("payload_equals")
        .and_then(serde_json::Value::as_object)
    {
        let all_values_match = required_values
            .iter()
            .all(|(key, expected)| command.payload.get(key) == Some(expected));
        if !all_values_match {
            return false;
        }
    }

    true
}
