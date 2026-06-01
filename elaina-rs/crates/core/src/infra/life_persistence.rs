use std::path::Path;

use crate::domain::life::state::LifeState;

/// Persist LifeState to the given JSON file path.
pub fn save_life_state(state: &LifeState, path: &Path) -> Result<(), String> {
    let json =
        serde_json::to_string_pretty(state).map_err(|e| format!("serialize life state: {e}"))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create life dir: {e}"))?;
    }
    std::fs::write(path, json).map_err(|e| format!("write life state: {e}"))?;
    Ok(())
}

/// Load LifeState from the given JSON file path, if it exists.
pub fn load_life_state(path: &Path) -> Option<LifeState> {
    if !path.exists() {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}
