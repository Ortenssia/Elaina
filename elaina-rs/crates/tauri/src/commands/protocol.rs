use tauri::{Manager, State};

use crate::ManagedAppState;
use elaina_core::interface::{
    AppCommand, CommandKind, CommandResult, MobileCommandEnvelope, ProtocolError,
};

#[tauri::command]
pub async fn dispatch_app_command(
    app: tauri::AppHandle,
    state: State<'_, ManagedAppState>,
    command: AppCommand,
) -> Result<CommandResult, String> {
    let mut retries = 0;
    let (runtime, session_id) = loop {
        let ctx_opt = {
            let state_guard = state.lock().map_err(|e| format!("Lock poisoned: {e}"))?;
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
        if retries > 150 {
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

    if let Some(result) =
        crate::commands::window::dispatch_window_command(&app, command.clone()).await
    {
        return Ok(result);
    }

    let restore_main_window = prepare_transport_side_effects(&app, &command).await;
    let should_sync_runtime_config = matches!(&command.kind, CommandKind::SettingsWrite);

    // Before dispatching a dialogue send, inject any pending interruption cue
    // into the audio_context so the dialogue prompt can acknowledge it.
    let command = if matches!(
        &command.kind,
        CommandKind::DialogueSendText | CommandKind::DialogueSendAudio
    ) {
        if let Some(cue) = runtime.take_interruption_cue() {
            let mut enriched = command.clone();
            if let Some(payload) = enriched.payload.as_object_mut() {
                let existing = payload
                    .get("audio_context")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let tag = format!("[INTERRUPTION_CUE: {}]", cue);
                let augmented = if existing.is_empty() {
                    tag
                } else {
                    format!("{}\n{}", existing, tag)
                };
                payload.insert(
                    "audio_context".to_string(),
                    serde_json::Value::String(augmented),
                );
            }
            enriched
        } else {
            command
        }
    } else {
        command
    };

    let result = match runtime
        .dispatch_authorized(command.clone(), security_decision)
        .await
    {
        Ok(result) => Ok(result),
        Err(error) => Ok(CommandResult::failed(&command, ProtocolError::from(&error))),
    };

    if matches!(&result, Ok(result) if result.ok) && should_sync_runtime_config {
        sync_app_context_config(&state)?;
    }

    if matches!(&result, Ok(result) if result.ok) {
        if matches!(
            &command.kind,
            CommandKind::DialogueSendText | CommandKind::DialogueSendAudio
        ) {
            let text = command
                .payload
                .get("text")
                .and_then(serde_json::Value::as_str);
            runtime.record_life_dialogue_interaction(text);

            // Reset idle timer on user dialogue — proactive greetings
            // should fire when the user hasn't spoken recently, not
            // when the mouse hasn't moved.
            if let Ok(mut state) = app.state::<ManagedAppState>().lock() {
                state.last_user_activity_at = std::time::Instant::now();
            }
        }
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

    if matches!(&result, Ok(result) if result.ok)
        && matches!(&command.kind, CommandKind::DialogueSendText)
    {
        let text = command
            .payload
            .get("text")
            .and_then(serde_json::Value::as_str);
        runtime.record_life_dialogue_interaction(text);
    }

    result
}

pub(crate) fn sync_app_context_config(state: &ManagedAppState) -> Result<(), String> {
    let new_config = elaina_core::infra::loader::config::load_runtime_config(
        &elaina_core::infra::loader::paths::get_config_dir(),
    )
    .map_err(|e| e.to_string())?;
    #[cfg(feature = "native-renderer")]
    let committed_layout = new_config.companion.presentation_layout.clone();

    let state = state.lock().map_err(|e| format!("Lock poisoned: {e}"))?;
    #[cfg(feature = "native-renderer")]
    let mut state = state;
    {
        if let Some(ctx) = state.app_context.as_ref() {
            let mut guard = ctx
                .config
                .write()
                .map_err(|e| format!("Config lock poisoned: {e}"))?;
            *guard = new_config;
        }
    }

    #[cfg(feature = "native-renderer")]
    if state.presentation_layout != committed_layout {
        let fallback_window = state
            .renderer_scene_state
            .snapshot()
            .map(|snapshot| snapshot.window)
            .unwrap_or_else(|| {
                crate::renderer_supervisor::initial_native_window_snapshot("overlay", None)
            });
        let protocol_layout = crate::renderer_supervisor::presentation_layout_snapshot(
            &committed_layout,
            &fallback_window,
        );
        state.presentation_layout = committed_layout;
        state
            .renderer_scene_state
            .update_presentation_layout(protocol_layout.clone());
        state
            .renderer_command_bus
            .send(elaina_render_protocol::Command::SetPresentationLayout(
                protocol_layout,
            ));
    }
    Ok(())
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

    if matches!(&command.kind, CommandKind::DialogueSendText)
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
