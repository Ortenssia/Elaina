use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use tokio::io::AsyncWriteExt;

use crate::interface::{
    AppObject, Capability, CapabilityDescriptor, CapabilityInput, CapabilityOutput,
    DescriptorObject, ObjectMetadata, ObjectRegistry, ObjectType, Provider, ProviderDescriptor,
};
use crate::{AppError, Result};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub trusted: bool,
    #[serde(default)]
    pub source_id: Option<String>,
    #[serde(default)]
    pub permissions: Vec<PluginPermission>,
    #[serde(default)]
    pub runtime_impl: Option<String>,
    #[serde(default)]
    pub objects: Vec<ObjectMetadata>,
    #[serde(default)]
    pub capabilities: Vec<CapabilityDescriptor>,
    #[serde(default)]
    pub providers: Vec<ProviderDescriptor>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PluginPermission {
    pub capability: String,
    #[serde(default)]
    pub reason: String,
}

#[derive(Debug, Clone)]
struct PluginSecurityProfile {
    plugin_id: String,
    source_id: String,
    trusted: bool,
    permissions: Vec<PluginPermission>,
}

impl PluginManifest {
    pub fn load_from_file<P: AsRef<std::path::Path>>(path: P) -> Result<Self> {
        let content = std::fs::read_to_string(path)?;
        let manifest: PluginManifest = serde_yaml::from_str(&content).map_err(|e| {
            crate::AppError::Config(format!("Failed to parse plugin manifest: {e}"))
        })?;
        Ok(manifest)
    }

    pub fn register_descriptors(&self, registry: &ObjectRegistry) -> Result<()> {
        self.register_descriptors_with_runtime(registry, None)
    }

    pub fn register_descriptors_with_runtime(
        &self,
        registry: &ObjectRegistry,
        runtime_impl: Option<PathBuf>,
    ) -> Result<()> {
        let security_profile = self.security_profile();
        let mut plugin_metadata = ObjectMetadata::new(
            format!("plugin.{}", self.id),
            ObjectType::Plugin,
            self.name.clone(),
        );
        plugin_metadata.version = self.version.clone();
        plugin_metadata.extra = merge_extra(
            security_profile.to_extra(),
            json!({
                "runtime": runtime_extra(runtime_impl.as_ref()),
            }),
        );
        registry.register_object(Arc::new(DescriptorObject::new(plugin_metadata)))?;

        for object in &self.objects {
            let mut object = object.clone();
            object.extra = merge_extra(
                object.extra,
                json!({
                    "plugin": security_profile.to_extra(),
                }),
            );
            registry.register_object(Arc::new(DescriptorObject::new(object)))?;
        }

        for capability in &self.capabilities {
            registry.register_capability(Arc::new(ManifestCapability::new(
                capability.clone(),
                &security_profile,
                runtime_impl.clone(),
            )))?;
        }

        for provider in &self.providers {
            registry.register_provider(Arc::new(ManifestProvider::new(provider.clone())))?;
        }

        Ok(())
    }

    fn security_profile(&self) -> PluginSecurityProfile {
        PluginSecurityProfile {
            plugin_id: self.id.clone(),
            source_id: self
                .source_id
                .clone()
                .unwrap_or_else(|| format!("plugin.{}", self.id)),
            trusted: self.trusted,
            permissions: self.permissions.clone(),
        }
    }
}

fn runtime_extra(runtime_impl: Option<&PathBuf>) -> Value {
    match runtime_impl {
        Some(path) => json!({
            "kind": "sidecar",
            "path": path,
            "protocol": "elaina.plugin.sidecar.v0.1",
        }),
        None => json!({
            "kind": "descriptor_only",
        }),
    }
}

impl PluginSecurityProfile {
    fn to_extra(&self) -> Value {
        json!({
            "id": self.plugin_id,
            "source_id": self.source_id,
            "trusted": self.trusted,
            "permissions": self.permissions,
        })
    }

    fn permission_for(&self, capability_id: &str) -> Option<&PluginPermission> {
        self.permissions
            .iter()
            .find(|permission| permission.capability == capability_id)
    }
}

fn merge_extra(existing: Value, addition: Value) -> Value {
    match (existing, addition) {
        (Value::Object(mut existing), Value::Object(addition)) => {
            for (key, value) in addition {
                existing.insert(key, value);
            }
            Value::Object(existing)
        }
        (Value::Null, addition) => addition,
        (existing, addition) => json!({
            "manifest": existing,
            "plugin": addition,
        }),
    }
}

struct ManifestCapability {
    metadata: ObjectMetadata,
    descriptor: CapabilityDescriptor,
    runtime_binding: Option<PluginRuntimeBinding>,
}

#[derive(Debug, Clone)]
struct PluginRuntimeBinding {
    plugin_id: String,
    source_id: String,
    impl_path: PathBuf,
}

impl ManifestCapability {
    fn new(
        mut descriptor: CapabilityDescriptor,
        profile: &PluginSecurityProfile,
        runtime_impl: Option<PathBuf>,
    ) -> Self {
        let permission = profile.permission_for(&descriptor.id).cloned();
        descriptor.description = if permission.is_some() {
            descriptor.description
        } else if descriptor.description.is_empty() {
            "Plugin capability declared without an explicit permission grant.".into()
        } else {
            descriptor.description
        };
        descriptor.extra = merge_extra(
            descriptor.extra,
            json!({
                "plugin": profile.to_extra(),
                "permission": permission,
                "runtime": runtime_extra(runtime_impl.as_ref()),
            }),
        );
        Self {
            metadata: ObjectMetadata::new(
                descriptor.id.clone(),
                ObjectType::Capability,
                descriptor.name.clone(),
            ),
            descriptor,
            runtime_binding: runtime_impl.map(|impl_path| PluginRuntimeBinding {
                plugin_id: profile.plugin_id.clone(),
                source_id: profile.source_id.clone(),
                impl_path,
            }),
        }
    }
}

impl AppObject for ManifestCapability {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Capability for ManifestCapability {
    fn descriptor(&self) -> &CapabilityDescriptor {
        &self.descriptor
    }

    fn execute<'a>(&'a self, input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            if let Some(binding) = self.runtime_binding.clone() {
                execute_sidecar_capability(&binding, &self.descriptor.id, input).await
            } else {
                Err(AppError::Unsupported(format!(
                    "Plugin capability {} has no runtime binding",
                    self.descriptor.id
                )))
            }
        })
    }
}

#[derive(Debug, Deserialize)]
struct SidecarCapabilityOutput {
    #[serde(default = "default_sidecar_ok")]
    ok: bool,
    #[serde(default)]
    payload: Value,
    #[serde(default)]
    artifacts: Vec<String>,
    #[serde(default)]
    error: Option<String>,
}

fn default_sidecar_ok() -> bool {
    true
}

async fn execute_sidecar_capability(
    binding: &PluginRuntimeBinding,
    capability_id: &str,
    input: CapabilityInput,
) -> Result<CapabilityOutput> {
    let envelope = json!({
        "schema_id": "elaina.plugin.sidecar.invoke",
        "schema_version": "0.1",
        "plugin_id": binding.plugin_id,
        "source_id": binding.source_id,
        "capability_id": capability_id,
        "input": input,
    });
    let mut command = sidecar_command(&binding.impl_path)?;
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = command.spawn().map_err(AppError::Io)?;
    if let Some(stdin) = child.stdin.as_mut() {
        stdin
            .write_all(serde_json::to_string(&envelope)?.as_bytes())
            .await
            .map_err(AppError::Io)?;
    }
    drop(child.stdin.take());

    let output = tokio::time::timeout(Duration::from_secs(5), child.wait_with_output())
        .await
        .map_err(|_| {
            AppError::Other(format!(
                "Plugin sidecar '{}' timed out",
                binding.impl_path.display()
            ))
        })?
        .map_err(AppError::Io)?;

    if !output.status.success() {
        return Err(AppError::Other(format!(
            "Plugin sidecar '{}' exited with status {:?}: {}",
            binding.impl_path.display(),
            output.status.code(),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }

    let stdout = String::from_utf8(output.stdout).map_err(|error| {
        AppError::Parse(format!(
            "Plugin sidecar '{}' returned non-UTF8 output: {error}",
            binding.impl_path.display()
        ))
    })?;
    let value: Value = serde_json::from_str(stdout.trim()).map_err(|error| {
        AppError::Parse(format!(
            "Plugin sidecar '{}' returned invalid JSON: {error}",
            binding.impl_path.display()
        ))
    })?;
    let output = if value.get("payload").is_some()
        || value.get("artifacts").is_some()
        || value.get("ok").is_some()
        || value.get("error").is_some()
    {
        serde_json::from_value::<SidecarCapabilityOutput>(value)?
    } else {
        SidecarCapabilityOutput {
            ok: true,
            payload: value,
            artifacts: Vec::new(),
            error: None,
        }
    };
    if !output.ok {
        return Err(AppError::Other(output.error.unwrap_or_else(|| {
            format!("Plugin sidecar '{}' failed", binding.impl_path.display())
        })));
    }

    Ok(CapabilityOutput {
        payload: output.payload,
        artifacts: output.artifacts,
    })
}

fn sidecar_command(path: &std::path::Path) -> Result<tokio::process::Command> {
    let command_path = command_safe_path(path);
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mut command = match extension.as_str() {
        "cmd" | "bat" if cfg!(target_os = "windows") => {
            let mut command = tokio::process::Command::new("cmd");
            command.arg("/C").arg(&command_path);
            command
        }
        "ps1" if cfg!(target_os = "windows") => {
            let mut command = tokio::process::Command::new("powershell");
            command
                .arg("-NoProfile")
                .arg("-ExecutionPolicy")
                .arg("Bypass")
                .arg("-File")
                .arg(&command_path);
            command
        }
        _ => tokio::process::Command::new(&command_path),
    };
    if let Some(parent) = path.parent() {
        command.current_dir(command_safe_path(parent));
    }
    Ok(command)
}

fn command_safe_path(path: &std::path::Path) -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        let raw = path.to_string_lossy();
        if let Some(stripped) = raw.strip_prefix(r"\\?\") {
            return PathBuf::from(stripped);
        }
    }
    path.to_path_buf()
}

struct ManifestProvider {
    metadata: ObjectMetadata,
    descriptor: ProviderDescriptor,
}

impl ManifestProvider {
    fn new(descriptor: ProviderDescriptor) -> Self {
        Self {
            metadata: ObjectMetadata::new(
                descriptor.id.clone(),
                ObjectType::Provider,
                descriptor.name.clone(),
            ),
            descriptor,
        }
    }
}

impl AppObject for ManifestProvider {
    fn metadata(&self) -> &ObjectMetadata {
        &self.metadata
    }
}

impl Provider for ManifestProvider {
    fn descriptor(&self) -> &ProviderDescriptor {
        &self.descriptor
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::interface::{CapabilityKind, ProviderKind};

    #[test]
    fn test_manifest_registers_declared_descriptors() {
        let registry = ObjectRegistry::new();
        let manifest = PluginManifest {
            id: "sample".into(),
            name: "Sample Plugin".into(),
            version: "0.1.0".into(),
            trusted: false,
            source_id: None,
            permissions: vec![PluginPermission {
                capability: "capability.sample".into(),
                reason: "test".into(),
            }],
            runtime_impl: None,
            objects: vec![ObjectMetadata::new(
                "object.sample",
                ObjectType::Service,
                "Sample Object",
            )],
            capabilities: vec![CapabilityDescriptor {
                id: "capability.sample".into(),
                kind: CapabilityKind::Custom("sample".into()),
                name: "Sample Capability".into(),
                input_schema: Value::Null,
                output_schema: Value::Null,
                description: String::new(),
                extra: Value::Null,
            }],
            providers: vec![ProviderDescriptor {
                id: "provider.sample".into(),
                kind: ProviderKind::Custom("sample".into()),
                name: "Sample Provider".into(),
                vendor: None,
                kinds: vec![],
                supported_capabilities: vec!["capability.sample".into()],
                config_schema: Value::Null,
                description: String::new(),
            }],
        };

        manifest.register_descriptors(&registry).unwrap();

        assert!(registry.get_object("plugin.sample").unwrap().is_some());
        assert!(registry.get_object("object.sample").unwrap().is_some());
        assert!(registry
            .get_capability("capability.sample")
            .unwrap()
            .is_some());
        let capability = registry
            .list_capabilities()
            .unwrap()
            .into_iter()
            .find(|capability| capability.id == "capability.sample")
            .unwrap();
        assert_eq!(capability.extra["plugin"]["source_id"], "plugin.sample");
        assert_eq!(capability.extra["permission"]["reason"], "test");
        assert!(registry.get_provider("provider.sample").unwrap().is_some());
    }
}
