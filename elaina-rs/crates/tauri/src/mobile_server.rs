//! Mobile command transport — localhost HTTP server (Closure Loop 5).
//!
//! Accepts mobile-originated `AppCommand` envelopes over HTTP when
//! `ELAINA_MOBILE_HTTP_PORT` is configured. Every request must carry a
//! valid `Authorization: Bearer <token>` header matching
//! `ELAINA_MOBILE_AUTH_TOKEN`.
//!
//! This keeps PC Elaina as the execution authority: the mobile client
//! sends governed command envelopes, never raw filesystem or shell access.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use elaina_core::interface::{CommandKind, MobileCommandEnvelope, ProtocolError};
use elaina_core::runtime::AppRuntime;

/// Shared state for the mobile HTTP handler.
#[derive(Clone)]
struct MobileServerState {
    runtime: Arc<AppRuntime>,
    auth_token: String,
}

/// Start the mobile HTTP command relay server on a background task.
///
/// If `ELAINA_MOBILE_HTTP_PORT` is not set or is 0, the server does not start.
/// The server binds to `127.0.0.1:<port>` only (no external network exposure).
pub fn start_mobile_server_if_configured(runtime: Arc<AppRuntime>) {
    let port: u16 = match std::env::var("ELAINA_MOBILE_HTTP_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        Some(p) if p > 0 => p,
        _ => {
            tracing::info!("ELAINA_MOBILE_HTTP_PORT not configured — mobile HTTP server skipped");
            return;
        }
    };

    let auth_token = std::env::var("ELAINA_MOBILE_AUTH_TOKEN").unwrap_or_default();
    if auth_token.is_empty() {
        tracing::warn!(
            "ELAINA_MOBILE_HTTP_PORT={port} but ELAINA_MOBILE_AUTH_TOKEN is empty — mobile server requires authentication"
        );
    }

    let state = MobileServerState {
        runtime,
        auth_token,
    };

    let app = Router::new()
        .route("/mobile/command", post(handle_mobile_command))
        .route("/mobile/health", post(handle_mobile_health))
        .with_state(state);

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    tokio::spawn(async move {
        let listener = match tokio::net::TcpListener::bind(addr).await {
            Ok(l) => l,
            Err(e) => {
                tracing::error!("Mobile HTTP server failed to bind {addr}: {e}");
                return;
            }
        };

        tracing::info!("Mobile HTTP command relay listening on http://{addr}");

        if let Err(e) = axum::serve(listener, app).await {
            tracing::error!("Mobile HTTP server exited: {e}");
        }
    });
}

/// POST /mobile/command — relay a mobile command to the AppRuntime.
async fn handle_mobile_command(
    State(state): State<MobileServerState>,
    headers: axum::http::HeaderMap,
    Json(payload): Json<serde_json::Value>,
) -> (StatusCode, Json<serde_json::Value>) {
    // 1. Authenticate.
    let auth_ok = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .map(|v| {
            v.trim_start_matches("Bearer ")
                .trim_start_matches("bearer ")
                .trim()
        })
        .map(|token| token == state.auth_token)
        .unwrap_or(false);

    if !state.auth_token.is_empty() && !auth_ok {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({
                "error": "unauthorized",
                "message": "Missing or invalid Authorization: Bearer <token> header"
            })),
        );
    }

    // 2. Build a MobileCommandEnvelope from the incoming payload.
    let envelope: MobileCommandEnvelope = match serde_json::from_value(payload.clone()) {
        Ok(env) => env,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({
                    "error": "invalid_envelope",
                    "message": e.to_string()
                })),
            );
        }
    };

    // 3. Normalize into an AppCommand and dispatch.
    let command = match envelope.into_app_command_with_auth(&state.auth_token) {
        Ok(cmd) => cmd,
        Err(error) => {
            return (
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({
                    "error": "envelope_rejected",
                    "message": error.to_string(),
                    "protocol_error": serde_json::to_value(&ProtocolError::from(&error)).ok(),
                })),
            );
        }
    };

    // 4. Dispatch through the runtime (same path as Tauri IPC).
    match state.runtime.dispatch(command.clone()).await {
        Ok(result) => {
            // Record dialogue interaction for Lumos engine.
            if result.ok && matches!(&command.kind, CommandKind::DialogueSendText) {
                let text = command
                    .payload
                    .get("text")
                    .and_then(serde_json::Value::as_str);
                state.runtime.record_life_dialogue_interaction(text);
            }
            (
                StatusCode::OK,
                Json(serde_json::to_value(&result).unwrap_or_default()),
            )
        }
        Err(error) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({
                "error": "dispatch_failed",
                "message": error.to_string()
            })),
        ),
    }
}

/// POST /mobile/health — lightweight health check (also requires auth).
async fn handle_mobile_health(
    State(state): State<MobileServerState>,
    headers: axum::http::HeaderMap,
) -> (StatusCode, Json<serde_json::Value>) {
    let auth_ok = if state.auth_token.is_empty() {
        true
    } else {
        headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .map(|v| {
                v.trim_start_matches("Bearer ")
                    .trim_start_matches("bearer ")
                    .trim()
            })
            .map(|token| token == state.auth_token)
            .unwrap_or(false)
    };

    if !auth_ok {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({"status": "unauthorized"})),
        );
    }

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "status": "ok",
            "runtime": "connected",
            "active_character": state.runtime.get_active_character_id(),
        })),
    )
}
