use crate::infra::scheduler::SchedulerTick;
use crate::interface::command::AppCommand;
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
