//! Activity application abilities: cartridges and action parsing.

pub mod builtin;
pub mod parser;
pub mod trpg;
pub mod werewolf;

#[cfg(test)]
mod tests {
    use crate::domain::activity::{
        ActionIntent, ActionSchema, ActionWindow, ActionWindowChange, Cartridge, CartridgeId,
        MembershipPolicy, RandomProvider, RandomRequest, StateEnvelope, TransitionInput,
        TransitionOutput, WindowChangeKind, WindowMode,
    };
    use crate::engine::activity::{ActivityService, ProcessActionResult, SeededRandomProvider};
    use crate::infra::database::postgres_activity::PostgresActivityRepository;
    use crate::interface::ActivityStore;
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
            Arc::new(PostgresActivityRepository::new_for_tests().unwrap());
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
            Arc::new(PostgresActivityRepository::new_for_tests().unwrap());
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
            Arc::new(PostgresActivityRepository::new_for_tests().unwrap());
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
