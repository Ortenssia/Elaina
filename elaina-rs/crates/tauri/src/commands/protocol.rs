use tauri::{Emitter, Manager, State};

use crate::ManagedAppState;
use elaina_core::interface::{
    AppCommand, CommandKind, CommandResult, MobileCommandEnvelope, OperationStatus, ProtocolError,
    ProtocolErrorKind,
};

#[tauri::command]
pub async fn dispatch_app_command(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    state: State<'_, ManagedAppState>,
    command: AppCommand,
) -> Result<CommandResult, String> {
    // Launch mode is a read-only shell property and does not depend on runtime
    // authorization or bootstrap. All other window commands retain the gate.
    if command.target == "window.main" && matches!(&command.kind, CommandKind::WindowLaunchModeRead)
    {
        if let Some(result) =
            crate::commands::window::dispatch_window_command(&app, command.clone()).await
        {
            return Ok(result);
        }
    }
    let discovery = matches!(&command.kind, CommandKind::SettingsRead)
        && command
            .payload
            .get("scope")
            .and_then(serde_json::Value::as_str)
            == Some("status");
    let mut retries = 0;
    let (runtime, session_id) = loop {
        let ctx_opt = {
            let state_guard = state.lock().map_err(|e| format!("Lock poisoned: {e}"))?;
            if let Some(error) = &state_guard.bootstrap_error {
                return Err(format!("Backend bootstrap failed: {error}"));
            }
            state_guard.app_context.clone()
        };
        if let Some(ctx) = ctx_opt {
            let session_id = ctx
                .config
                .read()
                .map_err(|_| "Config poisoned")?
                .companion
                .session_id
                .clone();
            break (ctx.runtime.clone(), session_id);
        }
        if discovery || retries > 150 {
            return Err("App not bootstrapped".to_string());
        }
        retries += 1;
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    };

    let command = enrich_transport_command(command, &session_id);
    let security_decision = runtime.authorize_command_with_audit(&command);
    if !security_decision.allowed {
        let error = security_decision.into_result().unwrap_err();
        return Ok(CommandResult::failed(&command, ProtocolError::from(&error)));
    }

    // Registration belongs to the native shell. Report its observed state only
    // after the same authorization/audit gate used by other settings reads.
    if command.target == "runtime.elaina"
        && matches!(&command.kind, CommandKind::SettingsRead)
        && command
            .payload
            .get("scope")
            .and_then(serde_json::Value::as_str)
            == Some("global_shortcuts")
    {
        return Ok(CommandResult::finished(
            &command,
            serde_json::json!({"shortcuts": crate::global_shortcuts::snapshot(&app)}),
        ));
    }

    if let Some(result) =
        crate::quick_ask::dispatch_command(&app, &runtime, window.label(), &command).await
    {
        return Ok(result);
    }
    if let Err(error) = crate::quick_ask::preflight_save(&app, &command) {
        return Ok(CommandResult::failed(
            &command,
            ProtocolError::new(
                ProtocolErrorKind::BadRequest,
                "stardust.quick_ask_shortcut_invalid",
                error,
            ),
        ));
    }

    if let Some(result) =
        crate::commands::window::dispatch_window_command(&app, command.clone()).await
    {
        return Ok(result);
    }

    if let Some(result) =
        crate::commands::stardust_files::dispatch_directory_command(&app, &command).await
    {
        return Ok(result);
    }

    let restore_main_window = prepare_transport_side_effects(&app, &command).await;
    let result: Result<CommandResult, String> = match runtime
        .dispatch_authorized(command.clone(), security_decision)
        .await
    {
        Ok(result) => {
            Ok(crate::commands::stardust_files::complete_export(&app, &command, result).await)
        }
        Err(error) => Ok(CommandResult::failed(&command, ProtocolError::from(&error))),
    };

    if crate::quick_ask::is_config_save(&command)
        && result
            .as_ref()
            .is_ok_and(|result| result.ok && matches!(result.status, OperationStatus::Finished))
    {
        // Save is authoritative. OS failure retains the previous active chord
        // and reports the new desired setting through the shortcut snapshot.
        if let Err(error) = crate::quick_ask::reconcile(&app).await {
            tracing::warn!("Quick Ask shortcut reconciliation failed: {error}");
        }
        let _ = app.emit("quick-ask-config-changed", ());
    }

    if restore_main_window {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.show();
        }
    }

    result
}

#[tauri::command]
pub async fn dispatch_mobile_command(
    state: State<'_, ManagedAppState>,
    envelope: MobileCommandEnvelope,
) -> Result<CommandResult, String> {
    let mut retries = 0;
    let runtime = loop {
        let ctx_opt = {
            let state_guard = state.lock().map_err(|e| format!("Lock poisoned: {e}"))?;
            if let Some(error) = &state_guard.bootstrap_error {
                return Err(format!("Backend bootstrap failed: {error}"));
            }
            state_guard.app_context.clone()
        };
        if let Some(ctx) = ctx_opt {
            break ctx.runtime.clone();
        }
        if retries > 150 {
            return Err("App not bootstrapped".to_string());
        }
        retries += 1;
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    };

    let auth_token = std::env::var("ELAINA_MOBILE_AUTH_TOKEN").unwrap_or_default();
    let command = match envelope.into_app_command_with_auth(&auth_token) {
        Ok(command) => command,
        Err(error) => {
            let fallback = AppCommand::new(
                elaina_core::interface::new_protocol_id("cmd_mobile_invalid"),
                "mobile.invalid",
                "runtime.elaina",
                CommandKind::Custom("mobile_command_invalid".into()),
            );
            return Ok(CommandResult::failed(
                &fallback,
                ProtocolError::from(&error),
            ));
        }
    };

    let result = match runtime.dispatch(command.clone()).await {
        Ok(result) => Ok(result),
        Err(error) => Ok(CommandResult::failed(&command, ProtocolError::from(&error))),
    };

    result
}

fn enrich_transport_command(mut command: AppCommand, session_id: &str) -> AppCommand {
    let claimed_source = command.source.clone();
    command.source = "ui.frontend".to_string();
    if claimed_source != command.source {
        if let Some(payload) = command.payload.as_object_mut() {
            payload.insert(
                "_transport_claimed_source".to_string(),
                serde_json::Value::String(claimed_source),
            );
        }
    }

    if command.target == "engine.dialogue"
        && matches!(&command.kind, CommandKind::DialogueSendText)
        && command.payload.get("session_id").is_none()
    {
        if let Some(payload) = command.payload.as_object_mut() {
            payload.insert(
                "session_id".to_string(),
                serde_json::Value::String(session_id.to_string()),
            );
        }
    }
    command
}

async fn prepare_transport_side_effects(app: &tauri::AppHandle, command: &AppCommand) -> bool {
    if !matches!(&command.kind, CommandKind::DesktopCapture) {
        return false;
    }

    let include_mascot = command
        .payload
        .get("include_mascot")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    if include_mascot {
        return false;
    }

    let Some(window) = app.get_webview_window("main") else {
        return false;
    };
    let was_visible = window.is_visible().unwrap_or(false);
    let _ = window.hide();
    tokio::time::sleep(std::time::Duration::from_millis(140)).await;
    was_visible
}
