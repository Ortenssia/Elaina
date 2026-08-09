use crate::domain::life::internal_monologue::MonologueKind;
use crate::interface::command::AppCommand;
use crate::service::proactive_os::ProactiveModeId;
use crate::Result;

use super::super::helpers::*;

impl super::super::AppRuntime {
    pub(super) fn dispatch_life_read(
        &self,
        scope: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match scope {
            "life_state" => Some(self.life_state_snapshot()),
            "life_intents" => {
                let limit = command
                    .payload
                    .get("limit")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(20) as usize;
                Some(self.life_intents_snapshot(limit))
            }
            "internal_monologue" => {
                let limit = command
                    .payload
                    .get("limit")
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(20) as usize;
                let kind = command
                    .payload
                    .get("kind")
                    .and_then(serde_json::Value::as_str)
                    .and_then(MonologueKind::from_filter);
                Some(self.internal_monologue_snapshot(limit, kind))
            }
            "life_narrative" => {
                let narrative = self
                    .lumos
                    .read()
                    .ok()
                    .map(|engine| engine.state.narrative.clone())
                    .unwrap_or_default();
                let artifacts_res =
                    crate::service::agent::world_artifacts::build_world_artifact_context(
                        &serde_json::json!({
                            "kind": "diary",
                            "limit": 50
                        }),
                    );
                let diaries = match artifacts_res {
                    Ok(val) => val
                        .get("artifacts")
                        .cloned()
                        .unwrap_or(serde_json::json!([])),
                    Err(_) => serde_json::json!([]),
                };
                Some(Ok(serde_json::json!({
                    "growth_markers": narrative.growth_markers,
                    "reflection_summary": narrative.reflection_summary,
                    "diaries": diaries
                })))
            }
            "environment_awareness" => {
                let env = self
                    .lumos
                    .read()
                    .ok()
                    .map(|engine| engine.state.environment.clone())
                    .unwrap_or_default();
                let policy = env.policy();
                Some(Ok(serde_json::json!({
                    "presence": env.presence,
                    "last_active_at": env.last_active_at,
                    "screen_context": env.screen_context,
                    "permission_granted": env.permission_granted,
                    "activity_patterns": env.activity_patterns,
                    "policy": policy,
                })))
            }
            "lumos_task_queue" => {
                let queue = self
                    .lumos
                    .read()
                    .ok()
                    .map(|engine| engine.state.lumos_task_queue.summary())
                    .unwrap_or_default();
                Some(Ok(queue))
            }
            _ => None,
        }
    }

    pub(super) async fn dispatch_life_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match action {
            "set_proactive_mode" => {
                let mode = payload_str(command, "mode").ok()?;
                let mode = ProactiveModeId::from_wire(mode)?;
                if let Ok(mut guard) = self.proactive_mode.write() {
                    *guard = mode;
                }
                Some(self.proactive_os_snapshot())
            }
            "set_environment_permission" => {
                let granted = command
                    .payload
                    .get("granted")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                let persist_result = self
                    .lumos
                    .write()
                    .map_err(|_| crate::AppError::Other("Lumos state lock poisoned".to_string()))
                    .and_then(|mut engine| {
                        let previous = engine.state.environment.clone();
                        engine.state.environment.permission_granted = granted;
                        if !granted {
                            engine.state.environment.screen_context = None;
                        }
                        engine.persist_state().map_err(|error| {
                            engine.state.environment = previous;
                            crate::AppError::Other(error)
                        })
                    });
                if let Err(error) = persist_result {
                    return Some(Err(error));
                }
                let env = self
                    .lumos
                    .read()
                    .ok()
                    .map(|engine| engine.state.environment.clone())
                    .unwrap_or_default();
                let policy = env.policy();
                Some(Ok(serde_json::json!({
                    "presence": env.presence,
                    "last_active_at": env.last_active_at,
                    "screen_context": env.screen_context,
                    "permission_granted": env.permission_granted,
                    "activity_patterns": env.activity_patterns,
                    "policy": policy,
                })))
            }
            "force_life_tick" => {
                let before_tick_count = self
                    .lumos
                    .read()
                    .ok()
                    .map(|engine| engine.state.tick_count)
                    .unwrap_or(0);
                let (pending, diary_due, today_str) = self.tick_lumos_impl();
                self.enqueue_life_intents(pending);
                if diary_due {
                    if let Err(e) = self.generate_diary_async(today_str).await {
                        tracing::error!("Failed to generate daily diary on forced tick: {e}");
                    }
                }
                let env = self
                    .lumos
                    .read()
                    .ok()
                    .map(|engine| engine.state.environment.clone())
                    .unwrap_or_default();
                let policy = env.policy();
                let after_tick_count = self
                    .lumos
                    .read()
                    .ok()
                    .map(|engine| engine.state.tick_count)
                    .unwrap_or(before_tick_count);
                Some(Ok(serde_json::json!({
                    "success": true,
                    "tick_changed": after_tick_count > before_tick_count,
                    "tick_count": after_tick_count,
                    "presence": env.presence,
                    "last_active_at": env.last_active_at,
                    "screen_context": env.screen_context,
                    "permission_granted": env.permission_granted,
                    "activity_patterns": env.activity_patterns,
                    "policy": policy,
                })))
            }
            "reset_life_state" => {
                let confirmed = command
                    .payload
                    .get("confirmation")
                    .and_then(serde_json::Value::as_str)
                    == Some("RESET_LIFE_STATE");
                if !confirmed {
                    return Some(Err(crate::AppError::PermissionDenied(
                        "reset_life_state requires confirmation token RESET_LIFE_STATE".into(),
                    )));
                }
                let reset_result = self
                    .lumos
                    .write()
                    .map_err(|_| crate::AppError::Other("Lumos state lock poisoned".to_string()))
                    .and_then(|mut engine| {
                        let previous = engine.state.clone();
                        engine.state = crate::domain::life::state::LifeState::default();
                        engine.persist_state().map_err(|error| {
                            engine.state = previous;
                            crate::AppError::Other(error)
                        })
                    });
                if let Err(error) = reset_result {
                    return Some(Err(error));
                }
                Some(Ok(serde_json::json!({
                    "success": true
                })))
            }
            "query_weather" => {
                let lat = command
                    .payload
                    .get("latitude")
                    .and_then(serde_json::Value::as_f64)
                    .unwrap_or(31.2);
                let lon = command
                    .payload
                    .get("longitude")
                    .and_then(serde_json::Value::as_f64)
                    .unwrap_or(121.4);
                let imperial = self.current_runtime_config().lumos.weather_units_imperial;
                let service = crate::service::weather::WeatherService::new();
                match service.query_current(lat, lon, imperial).await {
                    Ok(conditions) => {
                        let result = serde_json::to_value(&conditions).ok()?;
                        Some(Ok(result))
                    }
                    Err(e) => Some(Err(e)),
                }
            }
            _ => None,
        }
    }
}
