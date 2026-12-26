use crate::infra::loader::character::CharacterCatalog;
use crate::infra::loader::paths::{get_characters_dir, get_project_root};
use crate::interface::character::CharacterObject;
use crate::interface::command::AppCommand;
use crate::{AppError, Result};

use super::super::helpers::*;

impl super::super::AppRuntime {
    pub(super) fn dispatch_character_read(
        &self,
        scope: &str,
        _command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match scope {
            "characters" => {
                let catalog = CharacterCatalog::scan(get_characters_dir());
                let summaries = catalog.summaries();
                let active_id = self.get_active_character_id();
                Some(Ok(serde_json::json!({
                    "success": true,
                    "characters": summaries,
                    "active_character_id": active_id,
                })))
            }
            "first_run_state" => {
                let state_path = get_project_root()
                    .join("Data")
                    .join("Runtime")
                    .join("first_run_state.json");
                let completed = state_path.exists();
                let wizard_data = if completed {
                    std::fs::read_to_string(&state_path)
                        .ok()
                        .and_then(|content| {
                            serde_json::from_str::<serde_json::Value>(&content).ok()
                        })
                        .unwrap_or_else(|| serde_json::json!({}))
                } else {
                    serde_json::json!({})
                };
                Some(Ok(
                    serde_json::json!({ "completed": completed, "state_path": state_path, "wizard_data": wizard_data }),
                ))
            }
            "hit_zones" => {
                let catalog = CharacterCatalog::scan(get_characters_dir());
                let active_id = self.get_active_character_id();
                let hit_zones = catalog
                    .find(&active_id)
                    .map(|c| c.active_outfit().hit_zones.clone())
                    .unwrap_or_default();
                Some(Ok(serde_json::to_value(hit_zones).unwrap_or_default()))
            }
            _ => None,
        }
    }

    pub(super) async fn dispatch_character_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match action {
            "switch_character" => {
                let character_id = match payload_str(command, "character_id") {
                    Ok(value) => value,
                    Err(error) => return Some(Err(error)),
                };
                let catalog = CharacterCatalog::scan(get_characters_dir());
                if catalog.find(character_id).is_none() {
                    return Some(Err(AppError::NotFound(format!(
                        "Character '{}' not found",
                        character_id
                    ))));
                }
                self.set_active_character_id(character_id);
                self.event_bus
                    .emit(crate::interface::event_types::AppEvent::Ui(
                        crate::interface::event_types::UiEvent::CharacterChanged {
                            id: character_id.to_string(),
                        },
                    ));
                Some(Ok(
                    serde_json::json!({ "success": true, "active_character_id": character_id }),
                ))
            }
            _ => None,
        }
    }
}
