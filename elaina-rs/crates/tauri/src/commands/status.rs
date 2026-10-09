use elaina_core::interface::{CapabilityDescriptor, ObjectMetadata, ProviderDescriptor};
use tauri::State;

use crate::ManagedAppState;

#[tauri::command]
pub fn get_registered_objects(
    state: State<'_, ManagedAppState>,
) -> Result<Vec<ObjectMetadata>, String> {
    let state = state
        .lock()
        .map_err(|e| format!("App state lock poisoned: {e}"))?;
    let ctx = state
        .app_context
        .as_ref()
        .ok_or_else(|| "App context not initialized".to_string())?;
    ctx.object_registry
        .list_objects()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_registered_capabilities(
    state: State<'_, ManagedAppState>,
) -> Result<Vec<CapabilityDescriptor>, String> {
    let state = state
        .lock()
        .map_err(|e| format!("App state lock poisoned: {e}"))?;
    let ctx = state
        .app_context
        .as_ref()
        .ok_or_else(|| "App context not initialized".to_string())?;
    ctx.object_registry
        .list_capabilities()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_registered_providers(
    state: State<'_, ManagedAppState>,
) -> Result<Vec<ProviderDescriptor>, String> {
    let state = state
        .lock()
        .map_err(|e| format!("App state lock poisoned: {e}"))?;
    let ctx = state
        .app_context
        .as_ref()
        .ok_or_else(|| "App context not initialized".to_string())?;
    ctx.object_registry
        .list_providers()
        .map_err(|e| e.to_string())
}
