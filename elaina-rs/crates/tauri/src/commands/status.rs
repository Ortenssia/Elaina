use elaina_core::infra::loader::character::CharacterCatalog;
use elaina_core::infra::loader::paths::get_characters_dir;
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

#[tauri::command]
pub fn list_characters(state: State<'_, ManagedAppState>) -> Result<serde_json::Value, String> {
    let state = state
        .lock()
        .map_err(|e| format!("App state lock poisoned: {e}"))?;
    let ctx = state
        .app_context
        .as_ref()
        .ok_or_else(|| "App context not initialized".to_string())?;

    let catalog = CharacterCatalog::scan(get_characters_dir());
    let summaries = catalog.summaries();
    let active_id = ctx.runtime.get_active_character_id();

    Ok(serde_json::json!({
        "success": true,
        "characters": summaries,
        "active_character_id": active_id,
    }))
}

#[tauri::command]
pub fn switch_character(
    state: State<'_, ManagedAppState>,
    character_id: String,
) -> Result<serde_json::Value, String> {
    let state = state
        .lock()
        .map_err(|e| format!("App state lock poisoned: {e}"))?;
    let ctx = state
        .app_context
        .as_ref()
        .ok_or_else(|| "App context not initialized".to_string())?;

    let catalog = CharacterCatalog::scan(get_characters_dir());
    if catalog.find(&character_id).is_none() {
        return Err(format!("Character '{}' not found", character_id));
    }

    ctx.runtime.set_active_character_id(&character_id);
    ctx.event_bus
        .emit(elaina_core::interface::event_types::AppEvent::Ui(
            elaina_core::interface::event_types::UiEvent::CharacterChanged {
                id: character_id.clone(),
            },
        ));

    Ok(serde_json::json!({
        "success": true,
        "active_character_id": character_id,
    }))
}
