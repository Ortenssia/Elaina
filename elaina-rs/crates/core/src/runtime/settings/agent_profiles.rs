//! Settings read/write dispatch for agent profiles (Fix 6).
//!
//! These handlers route agent profile operations through the runtime
//! settings protocol surface instead of direct Tauri commands.
//!
//!   settings_read  { scope: "agent_profiles" }
//!   settings_write { action: "upsert_agent_profile" }
//!   settings_write { action: "delete_agent_profile" }
//!   settings_write { action: "set_active_agent_profile" }
//!   settings_write { action: "migrate_agent_profiles" }

use crate::interface::command::AppCommand;
use crate::runtime::agent_profile::{AgentProfile, AgentProfileStore};
use crate::{AppError, Result};

use super::super::helpers::*;

impl super::super::AppRuntime {
    pub(super) fn dispatch_agent_profiles_read(
        &self,
        scope: &str,
        _command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        if scope != "agent_profiles" {
            return None;
        }
        let profiles: Vec<AgentProfile> = match self.agent_profile_store.list() {
            Ok(p) => p,
            Err(e) => return Some(Err(e)),
        };
        let active: Option<AgentProfile> = self.agent_profile_store.active().ok().flatten();
        Some(Ok(serde_json::json!({
            "profiles": profiles,
            "active_id": active.map(|p: AgentProfile| p.id),
        })))
    }

    pub(super) async fn dispatch_agent_profiles_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match action {
            "upsert_agent_profile" => {
                let profile: AgentProfile = match serde_json::from_value(
                    command.payload.get("profile").cloned().unwrap_or_default(),
                ) {
                    Ok(p) => p,
                    Err(e) => {
                        return Some(Err(AppError::Parse(format!("Invalid agent profile: {e}"))))
                    }
                };
                Some(
                    self.agent_profile_store
                        .upsert(profile)
                        .map(|_| serde_json::json!({"ok": true})),
                )
            }
            "delete_agent_profile" => {
                let id = payload_str(command, "id").ok()?;
                Some(
                    self.agent_profile_store
                        .delete(id)
                        .map(|_| serde_json::json!({"ok": true})),
                )
            }
            "set_active_agent_profile" => {
                let id = payload_str(command, "id").ok()?;
                Some(
                    self.agent_profile_store
                        .set_active(id)
                        .map(|_| serde_json::json!({"ok": true})),
                )
            }
            "migrate_agent_profiles" => {
                let profiles_json = payload_str(command, "profiles").ok()?;
                let legacy: Vec<AgentProfile> = match serde_json::from_str(profiles_json) {
                    Ok(p) => p,
                    Err(e) => {
                        return Some(Err(AppError::Parse(format!("Invalid profiles JSON: {e}"))))
                    }
                };
                let existing = match self.agent_profile_store.list() {
                    Ok(list) => list,
                    Err(e) => return Some(Err(e)),
                };
                for legacy_profile in legacy {
                    if let Some(ep) = existing.iter().find(|p| p.id == legacy_profile.id) {
                        if ep.updated_at >= legacy_profile.updated_at {
                            continue;
                        }
                    }
                    if let Err(e) = self.agent_profile_store.upsert(legacy_profile) {
                        return Some(Err(e));
                    }
                }
                Some(Ok(serde_json::json!({"ok": true})))
            }
            _ => None,
        }
    }
}
