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

fn avatar_dir_for_character(character_id: &str, skin: &str) -> Result<std::path::PathBuf> {
    if skin.is_empty() {
        return Err(crate::AppError::Config("No avatar configured".into()));
    }
    let character_dir = crate::infra::loader::paths::get_characters_dir().join(character_id);
    let (_, avatar_dir) =
        crate::infra::loader::character::resolve_avatar_dir_in(&character_dir, skin)?;
    Ok(avatar_dir)
}

pub fn load_mascot_layout_for_character(character_id: &str, skin: &str) -> Result<MascotLayout> {
    let avatar_dir = avatar_dir_for_character(character_id, skin)?;
    load_layout(&avatar_dir)
}

pub fn ensure_psd_cache(skin_path_relative: &str) -> Result<()> {
    ensure_psd_cache_for_character("Elaina", skin_path_relative)
}

pub fn ensure_psd_cache_for_character(character_id: &str, skin_path_relative: &str) -> Result<()> {
    let avatar_dir = avatar_dir_for_character(character_id, skin_path_relative)?;
    if avatar_dir.join("manifest.json").is_file() {
        return Ok(());
    }
    Err(crate::AppError::NotFound(format!(
        "Avatar manifest not found for '{skin_path_relative}'"
    )))
}

pub fn regenerate_psd_cache_for_character(
    character_id: &str,
    skin_path_relative: &str,
) -> Result<()> {
    ensure_psd_cache_for_character(character_id, skin_path_relative)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn resolves_avatar_dir_for_canonical_and_legacy_paths() {
        let dir = avatar_dir_for_character("Elaina", "Avatars/classic").unwrap();
        assert!(dir.ends_with(Path::new("Elaina").join("Avatars").join("classic")));

        let legacy_dir = avatar_dir_for_character("Elaina", "Clothing/经典/经典.psd").unwrap();
        assert_eq!(legacy_dir, dir);
    }

    #[test]
    fn ensure_avatar_manifest_succeeds_for_avatar_package() {
        ensure_psd_cache_for_character("Elaina", "Avatars/classic")
            .expect("avatar manifest should validate cleanly");
    }
}
