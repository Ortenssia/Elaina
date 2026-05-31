use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;

use futures::future::BoxFuture;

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
        let security_profile = self.security_profile();
        let mut plugin_metadata = ObjectMetadata::new(
            format!("plugin.{}", self.id),
            ObjectType::Plugin,
            self.name.clone(),
        );
        plugin_metadata.version = self.version.clone();
        plugin_metadata.extra = security_profile.to_extra();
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
}

impl ManifestCapability {
    fn new(mut descriptor: CapabilityDescriptor, profile: &PluginSecurityProfile) -> Self {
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
            }),
        );
        Self {
            metadata: ObjectMetadata::new(
                descriptor.id.clone(),
                ObjectType::Capability,
                descriptor.name.clone(),
            ),
            descriptor,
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

    fn execute<'a>(&'a self, _input: CapabilityInput) -> BoxFuture<'a, Result<CapabilityOutput>> {
        Box::pin(async move {
            Err(AppError::Unsupported(format!(
                "Plugin capability {} has no runtime binding",
                self.descriptor.id
            )))
        })
    }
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
