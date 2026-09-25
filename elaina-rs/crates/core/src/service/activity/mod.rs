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

}
