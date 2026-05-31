use crate::interface::command::{AppCommand, CommandKind};
use crate::interface::OperationStatus;
use crate::service::scheduler::SchedulerTick;
use crate::service::task::{ActionPlan, TaskStatus};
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
        crate::service::task::ActionPlanStatus::Planned => OperationStatus::Accepted,
        crate::service::task::ActionPlanStatus::Running => OperationStatus::Started,
        crate::service::task::ActionPlanStatus::Completed => OperationStatus::Finished,
        crate::service::task::ActionPlanStatus::Failed => OperationStatus::Failed,
        crate::service::task::ActionPlanStatus::Cancelled => OperationStatus::Cancelled,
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
    match kind {
        "dialogue_send_text" => CommandKind::DialogueSendText,
        "dialogue_send_audio" => CommandKind::DialogueSendAudio,
        "dialogue_interrupt" => CommandKind::DialogueInterrupt,
        "dialogue_custom_agent" => CommandKind::DialogueCustomAgent,
        "speech_synthesize" => CommandKind::SpeechSynthesize,
        "speech_transcribe" => CommandKind::SpeechTranscribe,
        "speech_interactive_voice" => CommandKind::SpeechInteractiveVoice,
        "speech_service_status" => CommandKind::SpeechServiceStatus,
        "speech_service_start" => CommandKind::SpeechServiceStart,
        "speech_service_start_all" => CommandKind::SpeechServiceStartAll,
        "speech_service_stop" => CommandKind::SpeechServiceStop,
        "speech_service_restart" => CommandKind::SpeechServiceRestart,
        "speech_service_logs" => CommandKind::SpeechServiceLogs,
        "speech_service_recover" => CommandKind::SpeechServiceRecover,
        "vision_analyze" => CommandKind::VisionAnalyze,
        "knowledge_search" => CommandKind::KnowledgeSearch,
        "settings_read" => CommandKind::SettingsRead,
        "settings_write" => CommandKind::SettingsWrite,
        "state_update" => CommandKind::StateUpdate,
        "camera_open" => CommandKind::CameraOpen,
        "camera_close" => CommandKind::CameraClose,
        "camera_capture" => CommandKind::CameraCapture,
        "desktop_capture" => CommandKind::DesktopCapture,
        "window_quit" => CommandKind::WindowQuit,
        "window_launch_mode_read" => CommandKind::WindowLaunchModeRead,
        "window_open" => CommandKind::WindowOpen,
        "window_close" => CommandKind::WindowClose,
        "window_drag_start" => CommandKind::WindowDragStart,
        "window_click_through_update" => CommandKind::WindowClickThroughUpdate,
        "pointer_position_read" => CommandKind::PointerPositionRead,
        "plugin_enable" => CommandKind::PluginEnable,
        "plugin_disable" => CommandKind::PluginDisable,
        "plugin_invoke" => CommandKind::PluginInvoke,
        "render_resource_read" => CommandKind::RenderResourceRead,
        other => CommandKind::Custom(other.to_string()),
    }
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
    grant: &crate::database::models::SecurityGrant,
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
