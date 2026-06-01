// Tauri commands for agent profile CRUD.
//
// These replace the frontend localStorage-based agent profile management
// with a backend-owned JSON store under Config/agent_profiles.json.

use elaina_core::runtime::agent_profile::{AgentProfile, AgentProfileStore};
use tauri::State;

use crate::ManagedAppState;

#[tauri::command]
pub fn get_agent_profiles(
    state: State<'_, ManagedAppState>,
) -> Result<Vec<AgentProfile>, String> {
    let state = state
        .lock()
        .map_err(|e| format!("App state lock poisoned: {e}"))?;
    let ctx = state
        .app_context
        .as_ref()
        .ok_or_else(|| "App context not initialized".to_string())?;
    ctx.runtime.agent_profile_store.list().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn upsert_agent_profile(
    state: State<'_, ManagedAppState>,
    profile: AgentProfile,
) -> Result<(), String> {
    let state = state
        .lock()
        .map_err(|e| format!("App state lock poisoned: {e}"))?;
    let ctx = state
        .app_context
        .as_ref()
        .ok_or_else(|| "App context not initialized".to_string())?;
    ctx.runtime.agent_profile_store.upsert(profile).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_agent_profile(
    state: State<'_, ManagedAppState>,
    id: String,
) -> Result<(), String> {
    let state = state
        .lock()
        .map_err(|e| format!("App state lock poisoned: {e}"))?;
    let ctx = state
        .app_context
        .as_ref()
        .ok_or_else(|| "App context not initialized".to_string())?;
    ctx.runtime.agent_profile_store.delete(&id).map_err(|e| e.to_string())
}

/// One-time migration: import agent profiles from frontend localStorage.
/// Called once by the frontend on first load after upgrade.
#[tauri::command]
pub fn migrate_agent_profiles_from_localstorage(
    state: State<'_, ManagedAppState>,
    profiles_json: String,
) -> Result<(), String> {
    let profiles: Vec<AgentProfile> =
        serde_json::from_str(&profiles_json).map_err(|e| format!("Invalid JSON: {e}"))?;
    let state = state
        .lock()
        .map_err(|e| format!("App state lock poisoned: {e}"))?;
    let ctx = state
        .app_context
        .as_ref()
        .ok_or_else(|| "App context not initialized".to_string())?;
    for profile in profiles {
        ctx.runtime.agent_profile_store.upsert(profile).map_err(|e| e.to_string())?;
    }
    Ok(())
}
