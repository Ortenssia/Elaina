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
}

impl RendererResourceCapability {
    pub fn new(default_skin: impl Into<String>) -> Self {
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
                            "enum": ["avatar_path", "mascot_layout"]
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
                    serde_json::to_value(load_mascot_layout(skin)?)?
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

pub fn load_mascot_layout(skin: &str) -> Result<MascotLayout> {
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
    let cache_abs = crate::infra::loader::paths::get_characters_dir()
        .join("Elaina")
        .join(parent)
        .join(cache_dir_name);

    let layout_file = cache_abs.join("model_layout.json");
    if !layout_file.exists() {
        ensure_psd_cache(skin)?;
    }

    load_layout(&cache_abs)
}

pub fn ensure_psd_cache(skin_path_relative: &str) -> Result<()> {
    let root = crate::infra::loader::paths::get_project_root();

    #[cfg(target_os = "windows")]
    let python_exe = root
        .join(".conda")
        .join("envs")
        .join("Elaina")
        .join("python.exe");
    #[cfg(not(target_os = "windows"))]
    let python_exe = root
        .join(".conda")
        .join("envs")
        .join("Elaina")
        .join("bin")
        .join("python");

    let python_exe = if python_exe.exists() {
        python_exe
    } else {
        std::path::PathBuf::from("python")
    };

    let script_path = root
        .join("Tool")
        .join("image")
        .join("psd")
        .join("generate_cache.py");
    if !script_path.exists() {
        return Err(crate::AppError::NotFound(format!(
            "Cache generator script not found at {:?}",
            script_path
        )));
    }

    let mut cmd = std::process::Command::new(&python_exe);
    cmd.arg(&script_path)
        .arg(skin_path_relative)
        .current_dir(&root);

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }

    let output = cmd.output()?;
    if !output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(crate::AppError::Other(format!(
            "PSD cache generator failed with exit code {:?}.\nStdout: {}\nStderr: {}",
            output.status.code(),
            stdout,
            stderr
        )));
    }

    Ok(())
}
