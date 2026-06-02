//! Coding-tool adapter registry (Phase 2).
//!
//! Stores `Arc<dyn CodingToolAdapter>` instances injected by bootstrap.
//! The service layer selects an adapter by label at start-session time.
//!
//! No adapter-specific branches exist in dialogue or settings code.
//! Adapter selection is purely data-driven.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use crate::interface::coding_adapter::{CodingSessionSnapshot, CodingToolAdapter};
use crate::{AppError, Result};

/// Registry of available coding-tool adapters.
pub struct AdapterRegistry {
    adapters: RwLock<HashMap<String, Arc<dyn CodingToolAdapter>>>,
}

impl AdapterRegistry {
    pub fn new() -> Self {
        Self {
            adapters: RwLock::new(HashMap::new()),
        }
    }

    /// Register an adapter (called during bootstrap).
    pub fn register(&self, adapter: Arc<dyn CodingToolAdapter>) -> Result<()> {
        let id = adapter.adapter_id().to_string();
        let mut map = self.adapters.write().unwrap();
        if map.contains_key(&id) {
            return Err(AppError::Other(format!(
                "Adapter '{id}' is already registered"
            )));
        }
        map.insert(id, adapter);
        Ok(())
    }

    /// List ids of registered adapters.
    pub fn list_ids(&self) -> Vec<String> {
        let map = self.adapters.read().unwrap();
        let mut ids: Vec<String> = map.keys().cloned().collect();
        ids.sort();
        ids
    }

    /// List ids of adapters whose backing tool is installed.
    pub fn installed_ids(&self) -> Vec<String> {
        let map = self.adapters.read().unwrap();
        let mut ids: Vec<String> = map
            .iter()
            .filter(|(_, adapter)| adapter.is_installed())
            .map(|(id, _)| id.clone())
            .collect();
        ids.sort();
        ids
    }

    /// Get an adapter by id.
    pub fn get(&self, id: &str) -> Result<Arc<dyn CodingToolAdapter>> {
        let map = self.adapters.read().unwrap();
        map.get(id)
            .cloned()
            .ok_or_else(|| AppError::NotFound(format!("Adapter '{id}' not found")))
    }

    /// Read status of a session from its owning adapter.
    ///
    /// If the session does not belong to a registered adapter return
    /// a diagnostic snapshot rather than an error.
    pub async fn read_session_status(
        &self,
        session_id: &str,
        adapter_id: &str,
    ) -> CodingSessionSnapshot {
        match self.get(adapter_id) {
            Ok(adapter) => match adapter.read_status(session_id).await {
                Ok(snap) => snap,
                Err(_) => CodingSessionSnapshot {
                    schema_version: 1,
                    session_id: session_id.into(),
                    adapter: adapter_id.into(),
                    status: "failed".into(),
                    workspace_root: String::new(),
                    worktree_path: None,
                    worktree_branch: None,
                    task_id: None,
                    plan_id: None,
                    user_request_id: None,
                    current_step: None,
                    pending_approval: None,
                    terminal_cause: Some(serde_json::json!({
                        "kind": "adapter_error",
                        "recoverable": false,
                        "recovery_hint": "The adapter could not read this session"
                    })),
                    pid: None,
                    exit_code: None,
                    last_stderr_tail: None,
                    last_control_result: None,
                    started_at: None,
                    updated_at: chrono::Utc::now().to_rfc3339(),
                    last_heartbeat: None,
                },
            },
            Err(_) => CodingSessionSnapshot {
                schema_version: 1,
                session_id: session_id.into(),
                adapter: adapter_id.into(),
                status: "failed".into(),
                workspace_root: String::new(),
                worktree_path: None,
                worktree_branch: None,
                task_id: None,
                plan_id: None,
                user_request_id: None,
                current_step: None,
                pending_approval: None,
                terminal_cause: Some(serde_json::json!({
                    "kind": "adapter_error",
                    "recoverable": false,
                    "recovery_hint": "Unknown adapter"
                })),
                pid: None,
                exit_code: None,
                last_stderr_tail: None,
                last_control_result: None,
                started_at: None,
                updated_at: chrono::Utc::now().to_rfc3339(),
                last_heartbeat: None,
            },
        }
    }
}

impl Default for AdapterRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::coding_agent::fake::FakeAdapter;

    #[test]
    fn unknown_adapter_returns_not_found() {
        let registry = AdapterRegistry::new();
        assert!(registry.get("nonexistent").is_err());
    }

    #[test]
    fn registered_fake_adapter_can_be_selected() {
        let registry = AdapterRegistry::new();
        let tmp = std::env::temp_dir().join(format!("elaina_ca_reg_test_{}", std::process::id()));
        let adapter = Arc::new(FakeAdapter::new(tmp.clone()));
        registry.register(adapter.clone()).unwrap();

        let ids = registry.list_ids();
        assert!(ids.contains(&"fake".into()));

        let installed = registry.installed_ids();
        assert!(installed.contains(&"fake".into()));

        let got = registry.get("fake").unwrap();
        assert_eq!(got.adapter_id(), "fake");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn duplicate_registration_is_rejected() {
        let registry = AdapterRegistry::new();
        let tmp1 = std::env::temp_dir().join(format!("elaina_ca_dup1_{}", std::process::id()));
        let tmp2 = std::env::temp_dir().join(format!("elaina_ca_dup2_{}", std::process::id()));
        let a1 = Arc::new(FakeAdapter::new(tmp1.clone())) as Arc<dyn CodingToolAdapter>;
        let a2 = Arc::new(FakeAdapter::new(tmp2.clone())) as Arc<dyn CodingToolAdapter>;

        registry.register(a1).unwrap();
        assert!(registry.register(a2).is_err()); // second "fake" rejected

        let _ = std::fs::remove_dir_all(&tmp1);
        let _ = std::fs::remove_dir_all(&tmp2);
    }
}
