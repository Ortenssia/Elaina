use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::Result;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MascotLayout {
    pub model_name: String,
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub layers: serde_json::Value,
    #[serde(default)]
    pub cache_dir: String,
    #[serde(default)]
    pub effects: serde_json::Value,
    #[serde(default)]
    pub mouth_variants: serde_json::Value,
}

/// Load a PSD cache layout from disk.
pub fn load_layout(cache_dir: &Path) -> Result<MascotLayout> {
    let layout_path = cache_dir.join("model_layout.json");
    if !layout_path.exists() {
        return Err(crate::AppError::NotFound(format!(
            "Layout not found at {:?}",
            layout_path
        )));
    }
    let content = std::fs::read_to_string(&layout_path)?;
    let mut layout: MascotLayout = serde_json::from_str(&content)?;
    layout.cache_dir = cache_dir.to_string_lossy().replace('\\', "/");
    layout.effects = load_effects_config(cache_dir, &layout.model_name);
    layout.mouth_variants = resolve_mouth_variants(cache_dir, layout.mouth_variants);
    Ok(layout)
}

fn resolve_mouth_variants(
    cache_dir: &Path,
    existing: serde_json::Value,
) -> serde_json::Value {
    let mut map = match existing {
        serde_json::Value::Object(obj) => obj,
        _ => serde_json::Map::new(),
    };
    for key in ["closed", "a", "i", "u", "e", "o", "smile", "pout"] {
        if map.contains_key(key) {
            continue;
        }
        let filename = format!("mouth_{key}.png");
        if cache_dir.join(&filename).is_file() {
            map.insert(key.to_string(), serde_json::Value::String(filename));
        }
    }
    if map.is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::Value::Object(map)
    }
}

fn load_effects_config(cache_dir: &Path, model_name: &str) -> serde_json::Value {
    let skin_dir = cache_dir.parent().unwrap_or(cache_dir);
    let candidates = [
        skin_dir.join("effects.json"),
        skin_dir.join(format!("{model_name}.effects.json")),
    ];

    for candidate in candidates {
        if let Ok(content) = std::fs::read_to_string(candidate) {
            if let Ok(value) = serde_json::from_str(&content) {
                return value;
            }
        }
    }

    serde_json::Value::Null
}
