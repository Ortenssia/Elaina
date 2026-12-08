use std::path::Path;

use futures::future::BoxFuture;
use serde_json::json;

use crate::interface::{
    AppObject, Capability, CapabilityDescriptor, CapabilityInput, CapabilityKind, CapabilityOutput,
    ObjectMetadata, ObjectType,
};
use crate::renderer::load_layout::{load_layout, MascotLayout};
use crate::Result;

pub struct RendererResourceCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
    default_skin: String,
    get_active_character_id: Box<dyn Fn() -> String + Send + Sync>,
}

impl RendererResourceCapability {
    pub fn new(
        default_skin: impl Into<String>,
        get_active_character_id: impl Fn() -> String + Send + Sync + 'static,
    ) -> Self {
        Self {
            metadata: ObjectMetadata::new(
                "capability.renderer_resource",
                ObjectType::Capability,
                "Renderer Resource Capability",
            ),
            descriptor: CapabilityDescriptor {
                id: "capability.renderer_resource".into(),
                kind: CapabilityKind::Rendering,
                name: "Renderer Resource".into(),
                input_schema: json!({
                    "type": "object",
                    "required": ["resource"],
                    "properties": {
                        "resource": {
                            "type": "string",
                            "enum": ["avatar_path", "font_path", "mascot_layout"]
                        },
                        "skin": { "type": "string" }
                    }
                }),
                output_schema: json!({ "type": ["object", "string"] }),
                description: "Resolve renderer assets such as avatar and mascot layout resources."
                    .into(),
                extra: json!({
                    "source": "system.renderer",
                    "sensitivity": "safe",
                    "owner_layer": "service",
                    "owner_path": "renderer/resource",
                    "ui_category": "renderer",
                    "agent_usable": false,
                    "requires_grant": false,
                    "execution_model": "sync",
                }),
            },
            default_skin: default_skin.into(),
            get_active_character_id: Box::new(get_active_character_id),
        }
    }
}

impl AppObject for RendererResourceCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for RendererResourceCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            let resource = input
                .payload
                .get("resource")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| crate::AppError::Parse("Missing 'resource' in payload".into()))?;
            let payload = match resource {
                "avatar_path" => serde_json::Value::String(get_avatar_path()?),
                "font_path" => serde_json::Value::String(get_font_path()?),
                "mascot_layout" => {
                    let configured_skin = crate::infra::loader::config::load_runtime_config(
                        &crate::infra::loader::paths::get_config_dir(),
                    )
                    .map(|config| config.companion.skin)
                    .unwrap_or_else(|_| self.default_skin.clone());
                    let skin = input
                        .payload
                        .get("skin")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or(&configured_skin);
                    serde_json::to_value(load_mascot_layout_for_character(
                        &(self.get_active_character_id)(),
                        skin,
                    )?)?
                }
                other => {
                    return Err(crate::AppError::Unsupported(format!(
                        "Renderer resource '{other}' is not supported"
                    )))
                }
            };
            Ok(CapabilityOutput {
                payload,
                artifacts: vec![],
            })
        })
    }
}

pub fn get_avatar_path() -> Result<String> {
    let path = crate::infra::loader::paths::get_project_root()
        .join("Data")
        .join("Setup.png");
    if path.exists() {
        Ok(path.to_string_lossy().to_string())
    } else {
        Err(crate::AppError::NotFound("Avatar file not found".into()))
    }
}

pub fn get_font_path() -> Result<String> {
    let path = crate::infra::loader::paths::get_project_root()
        .join("Data")
        .join("Fonts")
        .join("LXGWWenKai-Regular.ttf");
    if path.exists() {
        Ok(path.to_string_lossy().to_string())
    } else {
        Err(crate::AppError::NotFound("Font file not found".into()))
    }
}

pub fn load_mascot_layout(skin: &str) -> Result<MascotLayout> {
    load_mascot_layout_for_character("Elaina", skin)
}

fn psd_cache_dir_for_character(character_id: &str, skin: &str) -> Result<std::path::PathBuf> {
    if skin.is_empty() {
        return Err(crate::AppError::Config("No skin configured".into()));
    }
    let skin_path = Path::new(skin);
    let stem = skin_path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| crate::AppError::Parse("Invalid skin path".into()))?;
    let parent = skin_path
        .parent()
        .ok_or_else(|| crate::AppError::Parse("Invalid skin path parent".into()))?;
    let cache_dir_name = format!("{}_cache_v3", stem);
    Ok(crate::infra::loader::paths::get_characters_dir()
        .join(character_id)
        .join(parent)
        .join(cache_dir_name))
}

pub fn load_mascot_layout_for_character(character_id: &str, skin: &str) -> Result<MascotLayout> {
    let cache_abs = psd_cache_dir_for_character(character_id, skin)?;

    let layout_file = cache_abs.join("model_layout.json");
    if !layout_file.exists() {
        ensure_psd_cache_for_character(character_id, skin)?;
    }

    load_layout(&cache_abs)
}

pub fn ensure_psd_cache(skin_path_relative: &str) -> Result<()> {
    ensure_psd_cache_for_character("Elaina", skin_path_relative)
}

pub fn ensure_psd_cache_for_character(character_id: &str, skin_path_relative: &str) -> Result<()> {
    run_psd_cache_generator(character_id, skin_path_relative, false)
}

pub fn regenerate_psd_cache_for_character(
    character_id: &str,
    skin_path_relative: &str,
) -> Result<()> {
    run_psd_cache_generator(character_id, skin_path_relative, true)
}

fn run_psd_cache_generator(
    character_id: &str,
    skin_path_relative: &str,
    force: bool,
) -> Result<()> {
    // Only pre-exported v3 PNG layer caches are supported at runtime; Python PSD
    // conversion has been removed to keep the desktop runtime Python-free.
    if !force {
        if let Ok(cache_dir) = psd_cache_dir_for_character(character_id, skin_path_relative) {
            if cache_dir.join("model_layout.json").is_file() {
                return Ok(());
            }
        }
    }

    Err(crate::AppError::Unsupported(format!(
        "Runtime Python PSD conversion has been removed; pre-export '{skin_path_relative}' offline into its *_cache_v3 PNG layer folder."
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn psd_cache_dir_resolves_v3_folder_for_nested_skin_path() {
        let dir = psd_cache_dir_for_character("Elaina", "Clothing/私服/私服.psd").unwrap();
        assert!(dir.ends_with(Path::new("Elaina").join("Clothing").join("私服").join("私服_cache_v3")));
    }

    #[test]
    fn ensure_psd_cache_skips_python_when_layout_already_exists() {
        // Real project outfits already ship with *_cache_v3/model_layout.json.
        // If present in this checkout, ensure_psd_cache_for_character must return Ok(())
        // immediately without invoking Python.
        if let Ok(cache_dir) = psd_cache_dir_for_character("Elaina", "Clothing/私服/私服.psd") {
            if cache_dir.join("model_layout.json").is_file() {
                ensure_psd_cache_for_character("Elaina", "Clothing/私服/私服.psd")
                    .expect("existing v3 cache should bypass Python regeneration");
            }
        }
    }
}
