//! Activity orchestration service.
//!
//! The `ActivityService` provides the high-level API for creating,
//! managing, and driving Activity instances. It coordinates the
//! engine, store, random provider, and lifecycle.

pub mod builtin;
pub mod parser;
pub mod trpg;
pub mod werewolf;

use std::sync::Arc;

use crate::domain::activity::{ActionSchema, ActivityInstanceId, Cartridge};
use crate::engine::activity::{ActivityEngine, RandomProvider};
use crate::infra::database::{ActivityStore, BranchRecord};

/// High-level service for Activity lifecycle and action processing.
pub struct ActivityService {
    store: Arc<dyn ActivityStore>,
    random_provider: Arc<dyn RandomProvider>,
}

impl ActivityService {
    /// Create a new activity service backed by the given store.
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

        // Transition to lobby after initialization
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

    /// Check whether an instance exists and its state.
    pub fn instance_status(&self, instance_id: &str) -> crate::Result<Option<String>> {
        let instance = self.store.get_instance(instance_id)?;
        Ok(instance.map(|i| i.lifecycle_state))
    }

    /// List all branches for an instance.
    pub fn instance_branches(&self, instance_id: &str) -> crate::Result<Vec<BranchRecord>> {
        self.store.get_instance_branches(instance_id)
    }

    /// Verify event chain integrity for a branch.
    pub fn verify_chain(&self, branch_id: &str, from: i64) -> crate::Result<Vec<String>> {
        self.store.verify_event_chain(branch_id, from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::activity::{
        ActionIntent, ActionSchema, ActionWindow, ActionWindowChange, CartridgeId,
        MembershipPolicy, RandomRequest, StateEnvelope, TransitionInput, TransitionOutput,
        WindowChangeKind, WindowMode,
    };
    use crate::engine::activity::{ProcessActionResult, SeededRandomProvider};
    use crate::infra::database::sqlite_activity::SqliteActivityRepository;
    use std::sync::Arc;

    /// Minimal test cartridge — uses simultaneous sealed window so the
    /// same participant can submit multiple actions.
    struct PingCartridge;

    impl Cartridge for PingCartridge {
        fn cartridge_id(&self) -> crate::domain::activity::CartridgeId {
            CartridgeId::new("test.ping")
        }
        fn ruleset_version(&self) -> crate::domain::activity::RulesetVersion {
            crate::domain::activity::RulesetVersion::new("1.0.0")
        }
        fn state_schema_version(&self) -> crate::domain::activity::StateSchemaVersion {
            crate::domain::activity::StateSchemaVersion::new("1.0.0")
        }
        fn initial_state(&self) -> StateEnvelope {
            StateEnvelope::new("test.ping", serde_json::json!({"pings": 0}))
        }
        fn action_schemas(&self) -> Vec<ActionSchema> {
            vec![
                ActionSchema::new("ping", "Ping", serde_json::json!({})).with_random_requests(
                    vec![RandomRequest::Integer {
                        name: "ping_roll".into(),
                        max: 100,
                    }],
                ),
            ]
        }
        fn membership_policy(&self) -> MembershipPolicy {
            MembershipPolicy::FixedAfterStart
        }
        fn action_windows(&self) -> Vec<ActionWindow> {
            // Return an empty participants list — the engine will handle
            // window management; the cartridge re-opens after each action.
            vec![ActionWindow::new(
                "main",
                WindowMode::Sequential,
                vec![crate::domain::activity::ParticipantId::new("alice")],
                vec!["ping".into()],
            )]
        }
        fn validate_action(&self, _input: &TransitionInput) -> Result<(), String> {
            Ok(())
        }
        fn apply(&self, input: TransitionInput) -> TransitionOutput {
            let current = input
                .state
                .payload
                .get("pings")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0);
            let new_payload = serde_json::json!({"pings": current + 1});
            TransitionOutput::new(StateEnvelope::new("test.ping", new_payload)).with_window_changes(
                vec![ActionWindowChange::new("main", WindowChangeKind::Close)],
            )
        }
    }

    fn make_service() -> ActivityService {
        let store: Arc<dyn ActivityStore> =
            Arc::new(SqliteActivityRepository::new_in_memory().unwrap());
        let random: Arc<dyn RandomProvider> = Arc::new(SeededRandomProvider::new(42));
        ActivityService::new(store, random)
    }

    #[test]
    fn create_and_process_ping() {
        let service = make_service();
        let mut engine = service
            .create_activity("ping_test", Box::new(PingCartridge))
            .unwrap();

        // Transition to running
        engine.transition_lifecycle("running").unwrap();

        // Submit a ping action
        let intent = ActionIntent::new("ping", "alice", serde_json::json!({}));
        let result = engine.process_action(intent).unwrap();

        match result {
            ProcessActionResult::Accepted { sequence, .. } => {
                assert_eq!(sequence, 0);
            }
            other => panic!("expected Accepted, got {:?}", other),
        }

        // Verify state persisted
        let status = service.instance_status("ping_test").unwrap();
        assert_eq!(status, Some("running".into()));
    }

    #[test]
    fn reject_action_when_not_running() {
        let service = make_service();
        let mut engine = service
            .create_activity("reject_test", Box::new(PingCartridge))
            .unwrap();

        // Don't transition to running — should reject
        let intent = ActionIntent::new("ping", "alice", serde_json::json!({}));
        let result = engine.process_action(intent).unwrap();

        match result {
            ProcessActionResult::InvalidWindow { .. } => {} // expected
            other => panic!("expected InvalidWindow, got {:?}", other),
        }
    }

    #[test]
    fn create_checkpoint_and_verify() {
        let service = make_service();
        let mut engine = service
            .create_activity("cp_test", Box::new(PingCartridge))
            .unwrap();
        engine.transition_lifecycle("running").unwrap();

        // Process one action
        let intent = ActionIntent::new("ping", "alice", serde_json::json!({}));
        engine.process_action(intent).unwrap();

        // Create checkpoint
        let cp_id = engine.create_checkpoint().unwrap();
        assert!(cp_id.as_str().starts_with("cp_"));
    }

    #[test]
    fn replay_produces_same_state() {
        let store: Arc<dyn ActivityStore> =
            Arc::new(SqliteActivityRepository::new_in_memory().unwrap());
        let random: Arc<dyn RandomProvider> = Arc::new(SeededRandomProvider::new(42));

        // Create and run activity
        let mut engine = {
            let s = ActivityService::new(store.clone(), random.clone());
            let mut e = s
                .create_activity("replay_test", Box::new(PingCartridge))
                .unwrap();
            e.transition_lifecycle("running").unwrap();
            for _ in 0..3 {
                let intent = ActionIntent::new("ping", "alice", serde_json::json!({}));
                e.process_action(intent).unwrap();
            }
            e
        };

        // Create checkpoint after 2 events
        let _cp = engine.create_checkpoint().unwrap();

        // Process one more
        let intent = ActionIntent::new("ping", "alice", serde_json::json!({}));
        engine.process_action(intent).unwrap();

        // Now replay from beginning
        let replayed_state = engine.replay_from(0).unwrap();
        assert_eq!(replayed_state.payload["pings"], 4);
    }

    #[test]
    fn lifecycle_transitions() {
        let service = make_service();
        let engine = service
            .create_activity("lifecycle_test", Box::new(PingCartridge))
            .unwrap();

        assert_eq!(
            service
                .instance_status("lifecycle_test")
                .unwrap()
                .as_deref(),
            Some("lobby")
        );

        engine.transition_lifecycle("running").unwrap();
        assert_eq!(
            service
                .instance_status("lifecycle_test")
                .unwrap()
                .as_deref(),
            Some("running")
        );

        engine.transition_lifecycle("finished").unwrap();
        assert_eq!(
            service
                .instance_status("lifecycle_test")
                .unwrap()
                .as_deref(),
            Some("finished")
        );
    }

    #[test]
    fn cartridge_schemas_available() {
        let service = make_service();
        let cartridge = PingCartridge;
        let schemas = service.cartridge_schemas(&cartridge);
        assert_eq!(schemas.len(), 1);
        assert_eq!(schemas[0].id, "ping");
    }

    #[test]
    fn duplicate_client_action_is_idempotent() {
        let service = make_service();
        let mut engine = service
            .create_activity("duplicate_test", Box::new(PingCartridge))
            .unwrap();
        engine.transition_lifecycle("running").unwrap();

        let intent = ActionIntent::new("ping", "alice", serde_json::json!({}))
            .with_action_id("client_ping_1");
        assert!(matches!(
            engine.process_action(intent.clone()).unwrap(),
            ProcessActionResult::Accepted { .. }
        ));
        assert!(matches!(
            engine.process_action(intent).unwrap(),
            ProcessActionResult::Duplicate { .. }
        ));
    }

    #[test]
    fn stale_expected_state_is_rejected() {
        let service = make_service();
        let mut engine = service
            .create_activity("stale_test", Box::new(PingCartridge))
            .unwrap();
        engine.transition_lifecycle("running").unwrap();
        let initial_hash = engine.current_state().unwrap().content_hash.clone();

        engine
            .process_action(
                ActionIntent::new("ping", "alice", serde_json::json!({})).with_action_id("fresh"),
            )
            .unwrap();
        let stale = engine
            .process_action(
                ActionIntent::new("ping", "alice", serde_json::json!({}))
                    .with_action_id("stale")
                    .with_expected_state_hash(initial_hash),
            )
            .unwrap();
        assert!(matches!(
            stale,
            ProcessActionResult::Rejected { ref reason } if reason.contains("stale action")
        ));
    }

    #[test]
    fn committed_events_are_chained_and_randomness_is_recorded() {
        let store: Arc<dyn ActivityStore> =
            Arc::new(SqliteActivityRepository::new_in_memory().unwrap());
        let random: Arc<dyn RandomProvider> = Arc::new(SeededRandomProvider::new(42));
        let service = ActivityService::new(store.clone(), random);
        let mut engine = service
            .create_activity("chain_test", Box::new(PingCartridge))
            .unwrap();
        engine.transition_lifecycle("running").unwrap();

        for id in ["chain_1", "chain_2"] {
            engine
                .process_action(
                    ActionIntent::new("ping", "alice", serde_json::json!({})).with_action_id(id),
                )
                .unwrap();
        }

        assert!(service
            .verify_chain("chain_test.main", 0)
            .unwrap()
            .is_empty());
        let events = store.get_branch_events("chain_test.main", 0, 10).unwrap();
        assert_eq!(
            events[1].previous_event_hash.as_deref(),
            Some(events[0].canonical_payload_hash.as_str())
        );
        let activity_event: crate::domain::activity::ActivityEvent =
            serde_json::from_str(&events[0].event_json).unwrap();
        assert_eq!(activity_event.action.random_results.len(), 1);
    }

    #[test]
    fn invalid_lifecycle_transition_is_rejected() {
        let service = make_service();
        let engine = service
            .create_activity("invalid_lifecycle", Box::new(PingCartridge))
            .unwrap();
        assert!(engine.transition_lifecycle("paused").is_err());
        assert!(engine.transition_lifecycle("unknown").is_err());
    }
}
