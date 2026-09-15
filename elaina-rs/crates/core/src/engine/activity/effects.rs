//! Durable effect lifecycle management.
//!
//! Effects are external operations requested by cartridge transitions.
//! They are never invoked inside a pure rule transition. Instead, the
//! engine records `EffectRequest` values and the effect processor
//! manages their lifecycle asynchronously.
//!
//! Lifecycle: Requested → Running → Completed | Failed | Cancelled
//!                              \-> Paused -> Running (retry/takeover)

use std::sync::Arc;

use crate::domain::activity::EffectRequest;
use crate::interface::{ActivityStore, EffectRecord};

/// Status of a durable effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EffectStatus {
    /// Not yet started.
    Pending,
    /// Currently being executed.
    Running,
    /// Completed successfully.
    Completed,
    /// Failed with an error.
    Failed,
    /// Cancelled before or during execution.
    Cancelled,
    /// Paused (for human takeover).
    Paused,
}

impl EffectStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            EffectStatus::Pending => "pending",
            EffectStatus::Running => "running",
            EffectStatus::Completed => "completed",
            EffectStatus::Failed => "failed",
            EffectStatus::Cancelled => "cancelled",
            EffectStatus::Paused => "paused",
        }
    }

    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            EffectStatus::Completed | EffectStatus::Failed | EffectStatus::Cancelled
        )
    }

    pub fn is_retryable(&self) -> bool {
        matches!(self, EffectStatus::Failed | EffectStatus::Paused)
    }
}

/// Manages the lifecycle of durable effects for an Activity instance.
pub struct EffectProcessor {
    store: Arc<dyn ActivityStore>,
    instance_id: String,
}

impl EffectProcessor {
    pub fn new(store: Arc<dyn ActivityStore>, instance_id: impl Into<String>) -> Self {
        Self {
            store,
            instance_id: instance_id.into(),
        }
    }

    /// Execute a single effect synchronously (delegates to the actual capability).
    /// Returns the result status.
    pub fn execute_effect_sync(
        &self,
        effect: &EffectRequest,
        execute_fn: impl Fn(&EffectRequest) -> std::result::Result<serde_json::Value, String>,
    ) -> crate::Result<EffectStatus> {
        self.store
            .update_effect_status(&effect.id.as_str(), "running", None, None)?;

        match execute_fn(effect) {
            Ok(result) => {
                let result_str = serde_json::to_string(&result).unwrap_or_default();
                self.store.update_effect_status(
                    &effect.id.as_str(),
                    "completed",
                    Some(&result_str),
                    None,
                )?;
                Ok(EffectStatus::Completed)
            }
            Err(error) => {
                self.store.update_effect_status(
                    &effect.id.as_str(),
                    "failed",
                    None,
                    Some(&error),
                )?;
                Ok(EffectStatus::Failed)
            }
        }
    }

    /// Mark an effect as paused (for human takeover).
    pub fn pause_effect(&self, effect_id: &str) -> crate::Result<()> {
        self.store
            .update_effect_status(effect_id, "paused", None, None)?;
        Ok(())
    }

    /// Retry a failed or paused effect.
    pub fn retry_effect(&self, effect_id: &str) -> crate::Result<()> {
        // Reset to pending so the executor picks it up again
        self.store
            .update_effect_status(effect_id, "pending", None, None)?;
        Ok(())
    }

    /// Cancel a pending or running effect.
    pub fn cancel_effect(&self, effect_id: &str) -> crate::Result<()> {
        self.store
            .update_effect_status(effect_id, "cancelled", None, Some("cancelled by user"))?;
        Ok(())
    }

    /// Get all pending effects for this instance.
    pub fn get_pending(&self) -> crate::Result<Vec<EffectRecord>> {
        self.store.get_pending_effects(&self.instance_id)
    }

    /// Check if a capability is authorized for this instance.
    /// This is a simplified check — real authorization goes through
    /// the security ledger.
    pub fn is_capability_authorized(&self, _capability: &str) -> bool {
        // For now, all capabilities declared by the cartridge are authorized.
        // Full authorization through the security ledger is Slice 6+.
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::activity::EffectId;
    use crate::infra::database::postgres_activity::PostgresActivityRepository;
    use crate::interface::ActivityInstanceRecord;
    use std::sync::Arc;

    fn make_store(instance_id: &str) -> Arc<dyn ActivityStore> {
        let store = Arc::new(PostgresActivityRepository::new_for_tests().unwrap());
        let now = chrono::Utc::now().to_rfc3339();
        store
            .create_instance(&ActivityInstanceRecord {
                id: instance_id.to_string(),
                lifecycle_state: "active".into(),
                cartridge_id: "cartridge.effect_test".into(),
                ruleset_version: "1".into(),
                state_schema_version: "1".into(),
                state_payload_json: "{}".into(),
                state_content_hash: "state_initial".into(),
                main_branch_id: format!("branch_{instance_id}"),
                created_at: now.clone(),
                updated_at: now,
            })
            .unwrap();
        store
    }

    fn sample_effect(id: &str, instance_id: &str) -> EffectRecord {
        let now = chrono::Utc::now().to_rfc3339();
        EffectRecord {
            id: id.to_string(),
            instance_id: instance_id.to_string(),
            event_id: "evt_1".into(),
            capability: "llm.narration".into(),
            payload_json: "{}".into(),
            status: "pending".into(),
            result_json: None,
            error_text: None,
            correlation_id: None,
            created_at: now.clone(),
            updated_at: now,
        }
    }

    #[test]
    fn execute_effect_completed() {
        let instance_id = "exec_test";
        let store = make_store(instance_id);
        store
            .create_effect_record(&sample_effect("eff_exec", instance_id))
            .unwrap();

        let processor = EffectProcessor::new(store.clone(), instance_id);
        let effect_req = EffectRequest::new(
            EffectId::new("eff_exec"),
            "llm.narration",
            serde_json::json!({"text": "hello"}),
        );

        let status = processor
            .execute_effect_sync(&effect_req, |_| Ok(serde_json::json!({"ok": true})))
            .unwrap();

        assert_eq!(status, EffectStatus::Completed);

        // Verify status in store
        let pending = store.get_pending_effects(instance_id).unwrap();
        assert!(pending.is_empty());
    }

    #[test]
    fn execute_effect_failed() {
        let instance_id = "fail_test";
        let store = make_store(instance_id);
        store
            .create_effect_record(&sample_effect("eff_fail", instance_id))
            .unwrap();

        let processor = EffectProcessor::new(store.clone(), instance_id);
        let effect_req = EffectRequest::new(
            EffectId::new("eff_fail"),
            "llm.narration",
            serde_json::json!({}),
        );

        let status = processor
            .execute_effect_sync(&effect_req, |_| Err("LLM unavailable".into()))
            .unwrap();

        assert_eq!(status, EffectStatus::Failed);
    }

    #[test]
    fn pause_and_retry_effect() {
        let instance_id = "pause_test";
        let store = make_store(instance_id);
        store
            .create_effect_record(&sample_effect("eff_pause", instance_id))
            .unwrap();

        let processor = EffectProcessor::new(store.clone(), instance_id);

        // Mark as running first
        store
            .update_effect_status("eff_pause", "running", None, None)
            .unwrap();

        // Pause
        processor.pause_effect("eff_pause").unwrap();

        // Verify paused
        let pending = store.get_pending_effects(instance_id).unwrap();
        assert!(pending.is_empty());

        // Retry
        processor.retry_effect("eff_pause").unwrap();

        // Now it's pending again
        let pending = store.get_pending_effects(instance_id).unwrap();
        assert_eq!(pending.len(), 1);
    }

    #[test]
    fn cancel_effect() {
        let instance_id = "cancel_test";
        let store = make_store(instance_id);
        store
            .create_effect_record(&sample_effect("eff_cancel", instance_id))
            .unwrap();

        let processor = EffectProcessor::new(store.clone(), instance_id);
        processor.cancel_effect("eff_cancel").unwrap();

        let pending = store.get_pending_effects(instance_id).unwrap();
        assert!(pending.is_empty());
    }

    #[test]
    fn get_pending_effects() {
        let instance_id = "pending_test";
        let store = make_store(instance_id);

        store
            .create_effect_record(&sample_effect("e1", instance_id))
            .unwrap();
        store
            .create_effect_record(&sample_effect("e2", instance_id))
            .unwrap();

        let processor = EffectProcessor::new(store.clone(), instance_id);
        let pending = processor.get_pending().unwrap();
        assert_eq!(pending.len(), 2);
    }

    #[test]
    fn effect_status_transitions() {
        assert!(!EffectStatus::Pending.is_terminal());
        assert!(EffectStatus::Completed.is_terminal());
        assert!(EffectStatus::Failed.is_terminal());
        assert!(EffectStatus::Cancelled.is_terminal());

        assert!(EffectStatus::Failed.is_retryable());
        assert!(EffectStatus::Paused.is_retryable());
        assert!(!EffectStatus::Completed.is_retryable());
    }
}
