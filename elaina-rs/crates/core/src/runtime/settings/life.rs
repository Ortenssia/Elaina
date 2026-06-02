use crate::domain::life::internal_monologue::MonologueKind;
use crate::interface::command::AppCommand;
use crate::service::proactive_os::ProactiveModeId;
use crate::Result;

use super::super::helpers::*;

impl super::super::AppRuntime {
    pub(super) fn dispatch_life_read(&self, scope: &str, command: &AppCommand) -> Option<Result<serde_json::Value>> {
        match scope {
            "life_state" => Some(self.life_state_snapshot()),
            "life_intents" => {
                let limit = command.payload.get("limit").and_then(serde_json::Value::as_u64).unwrap_or(20) as usize;
                Some(self.life_intents_snapshot(limit))
            }
            "internal_monologue" => {
                let limit = command.payload.get("limit").and_then(serde_json::Value::as_u64).unwrap_or(20) as usize;
                let kind = command.payload.get("kind").and_then(serde_json::Value::as_str).and_then(MonologueKind::from_filter);
                Some(self.internal_monologue_snapshot(limit, kind))
            }
            "life_narrative" => {
                let narrative = self.life_engine.read().ok().map(|engine| engine.state.narrative.clone()).unwrap_or_default();
                let artifacts_res = crate::service::agent::world_artifacts::build_world_artifact_context(&serde_json::json!({
                    "kind": "diary",
                    "limit": 50
                }));
                let diaries = match artifacts_res {
                    Ok(val) => val.get("artifacts").cloned().unwrap_or(serde_json::json!([])),
                    Err(_) => serde_json::json!([])
                };
                Some(Ok(serde_json::json!({
                    "growth_markers": narrative.growth_markers,
                    "reflection_summary": narrative.reflection_summary,
                    "diaries": diaries
                })))
            }
            _ => None,
        }
    }

    pub(super) async fn dispatch_life_write(&self, action: &str, command: &AppCommand) -> Option<Result<serde_json::Value>> {
        match action {
            "set_proactive_mode" => {
                let mode = payload_str(command, "mode").ok()?;
                let mode = ProactiveModeId::from_wire(mode)?;
                if let Ok(mut guard) = self.proactive_mode.write() { *guard = mode; }
                Some(self.proactive_os_snapshot())
            }
            _ => None,
        }
    }
}
