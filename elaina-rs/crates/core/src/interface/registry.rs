use std::collections::HashMap;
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
        let id = object.id().to_string();
        let mut objects = self
            .objects
            .write()
            .map_err(|e| AppError::Other(format!("Object registry lock poisoned: {e}")))?;
        objects.insert(id, object);
        Ok(())
    }

    pub fn register_capability(&self, capability: Arc<dyn Capability>) -> Result<()> {
        let capability_id = capability.descriptor().id.clone();
        let object_id = capability.id().to_string();
        {
            let mut capabilities = self
                .capabilities
                .write()
                .map_err(|e| AppError::Other(format!("Capability registry lock poisoned: {e}")))?;
            capabilities.insert(capability_id, capability.clone());
        }
        let mut objects = self
            .objects
            .write()
            .map_err(|e| AppError::Other(format!("Object registry lock poisoned: {e}")))?;
        objects.insert(object_id, capability);
        Ok(())
    }

    pub fn register_provider(&self, provider: Arc<dyn Provider>) -> Result<()> {
        let provider_id = provider.descriptor().id.clone();
        let object_id = provider.id().to_string();
        {
            let mut providers = self
                .providers
                .write()
                .map_err(|e| AppError::Other(format!("Provider registry lock poisoned: {e}")))?;
            providers.insert(provider_id, provider.clone());
        }
        let mut objects = self
            .objects
            .write()
            .map_err(|e| AppError::Other(format!("Object registry lock poisoned: {e}")))?;
        objects.insert(object_id, provider);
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
