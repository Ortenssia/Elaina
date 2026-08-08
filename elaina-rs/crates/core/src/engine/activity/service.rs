//! Lifecycle facade for creating, loading, and inspecting Activity engines.

use std::sync::Arc;

use crate::domain::activity::{ActionSchema, ActivityInstanceId, Cartridge, RandomProvider};
use crate::interface::{ActivityStore, BranchRecord};

use super::ActivityEngine;

/// High-level facade for Activity lifecycle and action processing.
pub struct ActivityService {
    store: Arc<dyn ActivityStore>,
    random_provider: Arc<dyn RandomProvider>,
}

impl ActivityService {
    /// Create a new Activity service backed by the given store.
    pub fn new(store: Arc<dyn ActivityStore>, random_provider: Arc<dyn RandomProvider>) -> Self {
        Self {
            store,
            random_provider,
        }
    }

    /// Create a new Activity instance with the given cartridge.
    pub fn create_activity(
        &self,
        instance_id: impl Into<ActivityInstanceId>,
        cartridge: Box<dyn Cartridge>,
    ) -> crate::Result<ActivityEngine> {
        let instance_id = instance_id.into();
        let main_branch_id =
            crate::domain::activity::BranchId::new(format!("{}.main", instance_id.as_str()));

        let mut engine = ActivityEngine::new(
            instance_id,
            main_branch_id,
            cartridge,
            self.store.clone(),
            self.random_provider.clone(),
        );

        engine.initialize()?;
        engine.transition_lifecycle("lobby")?;

        Ok(engine)
    }

    /// Load an existing Activity instance for resume or inspection.
    pub fn load_activity(
        &self,
        instance_id: impl Into<ActivityInstanceId>,
        cartridge: Box<dyn Cartridge>,
    ) -> crate::Result<ActivityEngine> {
        let instance_id = instance_id.into();
        let main_branch_id =
            crate::domain::activity::BranchId::new(format!("{}.main", instance_id.as_str()));

        let mut engine = ActivityEngine::new(
            instance_id,
            main_branch_id,
            cartridge,
            self.store.clone(),
            self.random_provider.clone(),
        );

        engine.load()?;
        Ok(engine)
    }

    /// Get the action schemas declared by a cartridge.
    pub fn cartridge_schemas(&self, cartridge: &dyn Cartridge) -> Vec<ActionSchema> {
        cartridge.action_schemas()
    }

    /// Check whether an instance exists and report its lifecycle state.
    pub fn instance_status(&self, instance_id: &str) -> crate::Result<Option<String>> {
        let instance = self.store.get_instance(instance_id)?;
        Ok(instance.map(|instance| instance.lifecycle_state))
    }

    /// List all branches for an instance.
    pub fn instance_branches(&self, instance_id: &str) -> crate::Result<Vec<BranchRecord>> {
        self.store.get_instance_branches(instance_id)
    }

    /// Verify event-chain integrity for a branch.
    pub fn verify_chain(&self, branch_id: &str, from: i64) -> crate::Result<Vec<String>> {
        self.store.verify_event_chain(branch_id, from)
    }
}
