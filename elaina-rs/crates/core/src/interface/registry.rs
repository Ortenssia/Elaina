use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};

use crate::interface::capability::{Capability, CapabilityDescriptor, CapabilityId};
use crate::interface::object::{AppObject, ObjectId, ObjectMetadata, ObjectType};
use crate::interface::provider::{Provider, ProviderDescriptor, ProviderId};
use crate::{AppError, Result};

#[derive(Default)]
pub struct ObjectRegistry {
    objects: RwLock<HashMap<ObjectId, Arc<dyn AppObject>>>,
    capabilities: RwLock<HashMap<CapabilityId, Arc<dyn Capability>>>,
    providers: RwLock<HashMap<ProviderId, Arc<dyn Provider>>>,
}

impl ObjectRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_object(&self, object: Arc<dyn AppObject>) -> Result<()> {
        self.register_batch(vec![object], Vec::new(), Vec::new())
    }

    pub fn register_capability(&self, capability: Arc<dyn Capability>) -> Result<()> {
        self.register_batch(Vec::new(), vec![capability], Vec::new())
    }

    pub fn register_provider(&self, provider: Arc<dyn Provider>) -> Result<()> {
        self.register_batch(Vec::new(), Vec::new(), vec![provider])
    }

    pub fn register_batch(
        &self,
        objects_to_add: Vec<Arc<dyn AppObject>>,
        capabilities_to_add: Vec<Arc<dyn Capability>>,
        providers_to_add: Vec<Arc<dyn Provider>>,
    ) -> Result<()> {
        let mut object_ids = HashSet::new();
        for object in &objects_to_add {
            reserve_registry_id(&mut object_ids, "object", object.id())?;
        }
        for capability in &capabilities_to_add {
            reserve_registry_id(&mut object_ids, "object", capability.id())?;
        }
        for provider in &providers_to_add {
            reserve_registry_id(&mut object_ids, "object", provider.id())?;
        }

        let mut capability_ids = HashSet::new();
        for capability in &capabilities_to_add {
            reserve_registry_id(
                &mut capability_ids,
                "capability",
                &capability.descriptor().id,
            )?;
        }
        let mut provider_ids = HashSet::new();
        for provider in &providers_to_add {
            reserve_registry_id(&mut provider_ids, "provider", &provider.descriptor().id)?;
        }

        let mut objects = self
            .objects
            .write()
            .map_err(|e| AppError::Other(format!("Object registry lock poisoned: {e}")))?;
        let mut capabilities = self
            .capabilities
            .write()
            .map_err(|e| AppError::Other(format!("Capability registry lock poisoned: {e}")))?;
        let mut providers = self
            .providers
            .write()
            .map_err(|e| AppError::Other(format!("Provider registry lock poisoned: {e}")))?;

        for id in &object_ids {
            if objects.contains_key(id) {
                return Err(duplicate_registry_id("object", id));
            }
        }
        for id in &capability_ids {
            if capabilities.contains_key(id) {
                return Err(duplicate_registry_id("capability", id));
            }
        }
        for id in &provider_ids {
            if providers.contains_key(id) {
                return Err(duplicate_registry_id("provider", id));
            }
        }

        for object in objects_to_add {
            objects.insert(object.id().to_string(), object);
        }
        for capability in capabilities_to_add {
            capabilities.insert(capability.descriptor().id.clone(), capability.clone());
            objects.insert(capability.id().to_string(), capability);
        }
        for provider in providers_to_add {
            providers.insert(provider.descriptor().id.clone(), provider.clone());
            objects.insert(provider.id().to_string(), provider);
        }
        Ok(())
    }

    pub fn get_object(&self, id: &str) -> Result<Option<Arc<dyn AppObject>>> {
        let objects = self
            .objects
            .read()
            .map_err(|e| AppError::Other(format!("Object registry lock poisoned: {e}")))?;
        Ok(objects.get(id).cloned())
    }

    pub fn get_capability(&self, id: &str) -> Result<Option<Arc<dyn Capability>>> {
        let capabilities = self
            .capabilities
            .read()
            .map_err(|e| AppError::Other(format!("Capability registry lock poisoned: {e}")))?;
        Ok(capabilities.get(id).cloned())
    }

    pub fn get_provider(&self, id: &str) -> Result<Option<Arc<dyn Provider>>> {
        let providers = self
            .providers
            .read()
            .map_err(|e| AppError::Other(format!("Provider registry lock poisoned: {e}")))?;
        Ok(providers.get(id).cloned())
    }

    pub fn list_objects(&self) -> Result<Vec<ObjectMetadata>> {
        let objects = self
            .objects
            .read()
            .map_err(|e| AppError::Other(format!("Object registry lock poisoned: {e}")))?;
        Ok(objects
            .values()
            .map(|object| object.metadata().clone())
            .collect())
    }

    pub fn list_by_type(&self, object_type: ObjectType) -> Result<Vec<ObjectMetadata>> {
        Ok(self
            .list_objects()?
            .into_iter()
            .filter(|meta| meta.object_type == object_type)
            .collect())
    }

    pub fn list_capabilities(&self) -> Result<Vec<CapabilityDescriptor>> {
        let capabilities = self
            .capabilities
            .read()
            .map_err(|e| AppError::Other(format!("Capability registry lock poisoned: {e}")))?;
        Ok(capabilities
            .values()
            .map(|capability| capability.descriptor().clone())
            .collect())
    }

    pub fn list_providers(&self) -> Result<Vec<ProviderDescriptor>> {
        let providers = self
            .providers
            .read()
            .map_err(|e| AppError::Other(format!("Provider registry lock poisoned: {e}")))?;
        Ok(providers
            .values()
            .map(|provider| provider.descriptor().clone())
            .collect())
    }
}

fn reserve_registry_id(ids: &mut HashSet<String>, namespace: &str, id: &str) -> Result<()> {
    if ids.insert(id.to_string()) {
        Ok(())
    } else {
        Err(duplicate_registry_id(namespace, id))
    }
}

fn duplicate_registry_id(namespace: &str, id: &str) -> AppError {
    AppError::Conflict {
        code: "registry.duplicate_id".into(),
        message: format!("Registry {namespace} id '{id}' is already registered"),
        details: serde_json::json!({
            "namespace": namespace,
            "id": id,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::object::DescriptorObject;

    #[test]
    fn duplicate_object_registration_keeps_original() {
        let registry = ObjectRegistry::new();
        registry
            .register_object(Arc::new(DescriptorObject::new(ObjectMetadata::new(
                "object.shared",
                ObjectType::Service,
                "Original",
            ))))
            .unwrap();

        let error = registry
            .register_object(Arc::new(DescriptorObject::new(ObjectMetadata::new(
                "object.shared",
                ObjectType::Plugin,
                "Replacement",
            ))))
            .unwrap_err();

        assert!(matches!(error, AppError::Conflict { .. }));
        let registered = registry.get_object("object.shared").unwrap().unwrap();
        assert_eq!(registered.metadata().name, "Original");
        assert_eq!(registered.object_type(), &ObjectType::Service);
    }

    #[test]
    fn batch_conflict_leaves_all_new_objects_unregistered() {
        let registry = ObjectRegistry::new();
        registry
            .register_object(Arc::new(DescriptorObject::new(ObjectMetadata::new(
                "object.existing",
                ObjectType::Service,
                "Existing",
            ))))
            .unwrap();

        let error = registry
            .register_batch(
                vec![
                    Arc::new(DescriptorObject::new(ObjectMetadata::new(
                        "object.new",
                        ObjectType::Service,
                        "New",
                    ))),
                    Arc::new(DescriptorObject::new(ObjectMetadata::new(
                        "object.existing",
                        ObjectType::Plugin,
                        "Collision",
                    ))),
                ],
                Vec::new(),
                Vec::new(),
            )
            .unwrap_err();

        assert!(matches!(error, AppError::Conflict { .. }));
        assert!(registry.get_object("object.new").unwrap().is_none());
        assert_eq!(
            registry
                .get_object("object.existing")
                .unwrap()
                .unwrap()
                .metadata()
                .name,
            "Existing"
        );
    }
}
