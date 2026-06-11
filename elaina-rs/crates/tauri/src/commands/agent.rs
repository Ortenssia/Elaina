// Tauri commands for agent profile CRUD.
//
// These replace the frontend localStorage-based agent profile management
// with a backend-owned JSON store under Config/agent_profiles.json.

use elaina_core::runtime::agent_profile::{AgentProfile, AgentProfileStore};
use tauri::State;

use crate::ManagedAppState;

#[tauri::command]
pub fn get_agent_profiles(state: State<'_, ManagedAppState>) -> Result<Vec<AgentProfile>, String> {
    let state = state
        .lock()
        .map_err(|e| format!("App state lock poisoned: {e}"))?;
    let ctx = state
        .app_context
        .as_ref()
        .ok_or_else(|| "App context not initialized".to_string())?;
    ctx.runtime
        .agent_profile_store
        .list()
        .map_err(|e| e.to_string())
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
    ctx.runtime
        .agent_profile_store
        .upsert(profile)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_agent_profile(state: State<'_, ManagedAppState>, id: String) -> Result<(), String> {
    let state = state
        .lock()
        .map_err(|e| format!("App state lock poisoned: {e}"))?;
    let ctx = state
        .app_context
        .as_ref()
        .ok_or_else(|| "App context not initialized".to_string())?;
    ctx.runtime
        .agent_profile_store
        .delete(&id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_active_agent_profile(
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
    ctx.runtime
        .agent_profile_store
        .set_active(&id)
        .map_err(|e| e.to_string())
}

/// One-time migration: merge agent profiles from frontend localStorage.
///
/// Merge rule:
/// - Same ID exists in backend AND backend updated_at >= legacy updated_at → keep backend
/// - Same ID exists in backend AND backend updated_at <  legacy updated_at → update from legacy
/// - Missing ID → insert legacy
///
/// Never deletes existing backend profiles.
#[tauri::command]
pub fn migrate_agent_profiles_from_localstorage(
    state: State<'_, ManagedAppState>,
    profiles_json: String,
) -> Result<(), String> {
    let legacy: Vec<AgentProfile> =
        serde_json::from_str(&profiles_json).map_err(|e| format!("Invalid JSON: {e}"))?;
    let state = state
        .lock()
        .map_err(|e| format!("App state lock poisoned: {e}"))?;
    let ctx = state
        .app_context
        .as_ref()
        .ok_or_else(|| "App context not initialized".to_string())?;
    let store = &ctx.runtime.agent_profile_store;

    let existing = store.list().map_err(|e| e.to_string())?;

    for legacy_profile in legacy {
        if let Some(existing_profile) = existing.iter().find(|p| p.id == legacy_profile.id) {
            // Keep the newer version
            if existing_profile.updated_at >= legacy_profile.updated_at {
                continue; // backend is newer or same — skip
            }
        }
        // Insert or update from legacy
        store.upsert(legacy_profile).map_err(|e| e.to_string())?;
    }

    Ok(())
}
