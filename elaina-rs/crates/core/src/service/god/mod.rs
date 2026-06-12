//! GOD Authority Service.
//!
//! GOD is a governed game-world authority, not a system-security bypass.
//! This module implements:
//!
//! - `⟦...⟧` parsing and validation
//! - LLM interpretation of GOD text into structured `GodIntent`
//! - Risk classification (low vs high)
//! - Preview and confirmation workflow
//! - Pre-command checkpoint creation
//! - Ordered atomic batch execution
//! - Cartridge extension hooks for GOD validation
//! - Audit binding and permanent `GodModified` branch marking

pub mod parser;

use std::sync::Arc;

use chrono::Utc;
use sha2::{Digest, Sha256};

use crate::domain::activity::{
    cartridge::to_canonical_json, ActionIntent, ActivityEvent, Cartridge, CartridgeEvent,
    CheckpointId, GodIntent, GodRisk, LogicalTime, StateEnvelope, ValidatedAction, VisibilityScope,
};
use crate::infra::database::{
    ActivityStore, AuditRecord, BranchUpdate, CheckpointRecord, EventRecord,
};
use parser::{GodCommand, GodParseResult, GodParser};

/// The result of previewing a GOD batch.
#[derive(Debug, Clone)]
pub struct GodPreview {
    /// The interpreted intents for each command.
    pub intents: Vec<GodIntent>,
    /// Whether this batch requires explicit confirmation.
    pub requires_confirmation: bool,
    /// Summary of the batch for the confirmation dialog.
    pub summary: String,
    /// Checkpoint ID created before execution (None if no checkpoint needed).
    pub checkpoint_id: Option<CheckpointId>,
    /// State hash the preview was calculated against.
    pub expected_state_hash: String,
}

/// Result of executing a GOD batch.
#[derive(Debug)]
pub enum GodExecutionResult {
    /// The batch was executed successfully.
    Executed {
        branch_id: String,
        event_ids: Vec<String>,
        is_god_modified: bool,
    },
    /// The batch was rejected.
    Rejected { reasons: Vec<String> },
    /// The batch was cancelled by the user.
    Cancelled,
}

/// GOD Authority Service.
pub struct GodService {
    store: Arc<dyn ActivityStore>,
}

impl GodService {
    pub fn new(store: Arc<dyn ActivityStore>) -> Self {
        Self { store }
    }

    // ── Public API ───────────────────────────────────────────────

    /// Parse a string for GOD commands.
    pub fn parse(&self, input: &str) -> GodParseResult {
        GodParser::parse(input)
    }

    /// Check if input contains GOD delimiters.
    pub fn contains_delimiters(&self, input: &str) -> bool {
        GodParser::contains_god_delimiters(input)
    }

    /// Generate the shortcut text for GOD input.
    pub fn shortcut(&self, selected_text: Option<&str>) -> String {
        GodParser::shortcut(selected_text)
    }

    /// Preview a parsed GOD batch: interpret commands, classify risk,
    /// and create a valid pre-command checkpoint for high-risk operations.
    pub fn preview(
        &self,
        instance_id: &str,
        branch_id: &str,
        commands: &[GodCommand],
        cartridge: Option<&dyn Cartridge>,
    ) -> Result<GodPreview, String> {
        if commands.is_empty() {
            return Err("No GOD commands to preview".into());
        }
        let instance = self
            .store
            .get_instance(instance_id)
            .map_err(|e| format!("Failed to get Activity instance: {e}"))?
            .ok_or_else(|| format!("Activity instance '{instance_id}' not found"))?;

        let mut intents = Vec::new();
        let mut has_high_risk = false;
        let mut summaries = Vec::new();

        for cmd in commands {
            let text = cmd.text();

            // First try cartridge interpretation
            let intent = match cartridge {
                Some(c) => Self::interpret_with_cartridge(c, text),
                None => Self::default_interpret(text),
            };

            let risk = intent.risk.clone();
            if risk == GodRisk::High {
                has_high_risk = true;
            }

            summaries.push(intent.summary.clone());
            intents.push(intent);
        }

        // Create checkpoint for high-risk operations
        let checkpoint_id = if has_high_risk {
            let now = Utc::now().to_rfc3339();
            let cp_id = CheckpointId::new(crate::interface::new_protocol_id("god_cp"));
            let last_event = self
                .store
                .get_last_event(branch_id)
                .map_err(|e| format!("Failed to get last event: {}", e))?;

            let event_hash = last_event
                .as_ref()
                .map(|e| e.canonical_payload_hash.clone())
                .unwrap_or_default();

            let cp = CheckpointRecord {
                id: cp_id.as_str().to_string(),
                instance_id: instance_id.to_string(),
                branch_id: branch_id.to_string(),
                sequence: last_event.as_ref().map(|e| e.sequence).unwrap_or(-1),
                state_hash: instance.state_content_hash.clone(),
                event_hash,
                logical_time: last_event.as_ref().map(|e| e.logical_time).unwrap_or(0),
                state_snapshot_json: instance.state_payload_json.clone(),
                created_at: now,
            };
            self.store
                .create_checkpoint(&cp)
                .map_err(|e| format!("Failed to create checkpoint: {}", e))?;
            Some(cp_id)
        } else {
            None
        };

        Ok(GodPreview {
            intents,
            requires_confirmation: has_high_risk,
            summary: summaries.join("; "),
            checkpoint_id,
            expected_state_hash: instance.state_content_hash,
        })
    }

    /// Execute a GOD batch after preview and confirmation.
    pub fn execute_batch(
        &self,
        instance_id: &str,
        branch_id: &str,
        intents: &[GodIntent],
        cartridge: Option<&dyn Cartridge>,
    ) -> Result<GodExecutionResult, String> {
        if intents.is_empty() {
            return Ok(GodExecutionResult::Rejected {
                reasons: vec!["No intents to execute".into()],
            });
        }

        let instance = self
            .store
            .get_instance(instance_id)
            .map_err(|e| format!("Failed to get Activity instance: {e}"))?
            .ok_or_else(|| format!("Activity instance '{instance_id}' not found"))?;
        let cartridge = match cartridge {
            Some(cartridge) => cartridge,
            None => {
                return Ok(GodExecutionResult::Rejected {
                    reasons: vec!["A cartridge is required for GOD state mutation".into()],
                });
            }
        };
        let payload: serde_json::Value = serde_json::from_str(&instance.state_payload_json)
            .map_err(|e| format!("Failed to parse current Activity state: {e}"))?;
        let mut next_state = StateEnvelope::new(cartridge.cartridge_id(), payload).with_versions(
            cartridge.ruleset_version(),
            cartridge.state_schema_version(),
        );
        if next_state.content_hash != instance.state_content_hash {
            return Err("Current Activity state hash does not match persisted state".into());
        }

        let mut reasons = Vec::new();
        for intent in intents {
            if let Err(reason) = cartridge.validate_god_intent(intent) {
                reasons.push(format!("Command '{}': {}", intent.summary, reason));
            }
        }
        if !reasons.is_empty() {
            return Ok(GodExecutionResult::Rejected { reasons });
        }

        for intent in intents {
            next_state = match cartridge.apply_god_intent(intent, &next_state) {
                Ok(state) => state,
                Err(reason) => {
                    return Ok(GodExecutionResult::Rejected {
                        reasons: vec![format!("Command '{}': {}", intent.summary, reason)],
                    });
                }
            };
        }

        let last_event = self
            .store
            .get_last_event(branch_id)
            .map_err(|e| format!("Failed to get last event: {e}"))?;
        let previous_event_hash = last_event
            .as_ref()
            .map(|event| event.canonical_payload_hash.clone());
        let sequence = last_event.as_ref().map_or(0, |event| event.sequence + 1);
        let logical_time = LogicalTime::new(sequence as u64);
        let action_id = crate::interface::new_protocol_id("god_action");
        let action = ValidatedAction::new(
            action_id.clone(),
            ActionIntent::new("god.batch", "god", serde_json::json!({"intents": intents}))
                .with_action_id(action_id.clone()),
            "god_authority",
            logical_time,
        );
        let public_marker = CartridgeEvent::new(
            "god_modified",
            serde_json::json!({
                "summary": intents.iter().map(|intent| intent.summary.as_str()).collect::<Vec<_>>(),
                "command_count": intents.len(),
            }),
            VisibilityScope::Public,
        );
        let canonical_payload_hash = format!(
            "{:X}",
            Sha256::digest(to_canonical_json(&serde_json::json!({
                "action": action,
                "branch_id": branch_id,
                "sequence": sequence,
                "previous_event_hash": previous_event_hash,
                "resulting_state_hash": next_state.content_hash,
                "cartridge_events": [&public_marker],
                "window_changes": [],
                "terminal_result": null,
            })))
        );
        let activity_event = ActivityEvent::new(
            action,
            branch_id,
            sequence as u64,
            logical_time,
            VisibilityScope::Public,
            previous_event_hash.clone(),
            next_state.content_hash.clone(),
            canonical_payload_hash.clone(),
        )
        .with_cartridge_events(vec![public_marker]);
        let now = Utc::now().to_rfc3339();
        let event_id = crate::interface::new_protocol_id("god_event");
        let event_record = EventRecord {
            id: event_id.clone(),
            instance_id: instance_id.to_string(),
            branch_id: branch_id.to_string(),
            sequence,
            previous_event_hash,
            resulting_state_hash: next_state.content_hash.clone(),
            canonical_payload_hash: canonical_payload_hash.clone(),
            action_id,
            actor: "god".into(),
            visibility: serde_json::to_string(&VisibilityScope::Public)
                .map_err(|e| e.to_string())?,
            logical_time: logical_time.value() as i64,
            event_json: serde_json::to_string(&activity_event).map_err(|e| e.to_string())?,
            committed_at: now.clone(),
        };
        let branch_update = BranchUpdate {
            branch_id: branch_id.to_string(),
            event_hash: canonical_payload_hash,
            state_hash: next_state.content_hash.clone(),
            event_count: sequence + 1,
        };
        let audit_record = AuditRecord {
            id: crate::interface::new_protocol_id("god_audit"),
            instance_id: instance_id.to_string(),
            branch_id: branch_id.to_string(),
            event_id: Some(event_id.clone()),
            kind: "god_mutate".into(),
            description: format!(
                "GOD batch: {}",
                intents
                    .iter()
                    .map(|intent| intent.summary.as_str())
                    .collect::<Vec<_>>()
                    .join("; ")
            ),
            audit_json: serde_json::json!({"intents": intents}).to_string(),
            created_at: now,
        };
        self.store
            .transactional_god_mutation(
                &event_record,
                &branch_update,
                &audit_record,
                &serde_json::to_string(&next_state.payload).map_err(|e| e.to_string())?,
            )
            .map_err(|e| format!("Failed to commit GOD batch: {e}"))?;

        Ok(GodExecutionResult::Executed {
            branch_id: branch_id.to_string(),
            event_ids: vec![event_id],
            is_god_modified: true,
        })
    }

    /// Get audit entries for an instance.
    pub fn get_audit_entries(&self, instance_id: &str) -> Result<Vec<AuditRecord>, String> {
        self.store
            .get_audit_entries(instance_id)
            .map_err(|e| e.to_string())
    }

    // ── Private helpers ──────────────────────────────────────────

    /// Default interpretation when no cartridge is available.
    fn default_interpret(text: &str) -> GodIntent {
        GodIntent {
            schema_id: "god.command".into(),
            payload: serde_json::json!({"raw": text}),
            summary: text.to_string(),
            risk: GodRisk::High, // unknown commands are high risk by default
        }
    }

    /// Interpret a command text through a cartridge.
    fn interpret_with_cartridge(cartridge: &dyn Cartridge, text: &str) -> GodIntent {
        // Try to use the cartridge's GOD interpretation
        cartridge.interpret_god_text(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::activity::{
        ActionSchema, ActionWindow, CartridgeId, MembershipPolicy, StateEnvelope, TransitionOutput,
        WindowMode,
    };
    use crate::infra::database::{sqlite_activity::SqliteActivityRepository, BranchRecord};

    struct TestGodCartridge;

    impl Cartridge for TestGodCartridge {
        fn cartridge_id(&self) -> CartridgeId {
            CartridgeId::new("test.god")
        }
        fn ruleset_version(&self) -> crate::domain::activity::RulesetVersion {
            crate::domain::activity::RulesetVersion::new("1.0.0")
        }
        fn state_schema_version(&self) -> crate::domain::activity::StateSchemaVersion {
            crate::domain::activity::StateSchemaVersion::new("1.0.0")
        }
        fn initial_state(&self) -> StateEnvelope {
            StateEnvelope::new("test.god", serde_json::json!({"god_commands": 0}))
                .with_versions(self.ruleset_version(), self.state_schema_version())
        }
        fn action_schemas(&self) -> Vec<ActionSchema> {
            vec![ActionSchema::new(
                "god.command",
                "GOD command",
                serde_json::json!({}),
            )]
        }
        fn membership_policy(&self) -> MembershipPolicy {
            MembershipPolicy::FixedAfterStart
        }
        fn action_windows(&self) -> Vec<ActionWindow> {
            vec![]
        }
        fn validate_action(
            &self,
            _input: &crate::domain::activity::TransitionInput,
        ) -> Result<(), String> {
            Ok(())
        }
        fn apply(&self, _input: crate::domain::activity::TransitionInput) -> TransitionOutput {
            TransitionOutput::new(self.initial_state())
        }
        fn interpret_god_text(&self, text: &str) -> GodIntent {
            GodIntent {
                schema_id: "god.command".into(),
                payload: serde_json::json!({"interpreted": text}),
                summary: format!("interpreted: {}", text),
                risk: if text.contains("reveal") {
                    GodRisk::Low
                } else {
                    GodRisk::High
                },
            }
        }
        fn validate_god_intent(&self, intent: &GodIntent) -> Result<(), String> {
            if intent.payload.get("interpreted").and_then(|v| v.as_str()) == Some("crash") {
                return Err("crash command rejected".into());
            }
            Ok(())
        }
        fn apply_god_intent(
            &self,
            intent: &GodIntent,
            state: &StateEnvelope,
        ) -> Result<StateEnvelope, String> {
            if intent.payload.get("interpreted").and_then(|v| v.as_str()) == Some("fail apply") {
                return Err("apply failure requested".into());
            }
            let count = state.payload["god_commands"].as_i64().unwrap_or(0) + 1;
            Ok(
                StateEnvelope::new("test.god", serde_json::json!({"god_commands": count}))
                    .with_versions(self.ruleset_version(), self.state_schema_version()),
            )
        }
    }

    fn make_service() -> (GodService, Arc<dyn ActivityStore>) {
        let store: Arc<dyn ActivityStore> =
            Arc::new(SqliteActivityRepository::new_in_memory().unwrap());
        (GodService::new(store.clone()), store)
    }

    fn setup_instance(store: &Arc<dyn ActivityStore>, id: &str) -> (String, String) {
        let now = chrono::Utc::now().to_rfc3339();
        let state = TestGodCartridge.initial_state();
        let instance = crate::infra::database::ActivityInstanceRecord {
            id: id.to_string(),
            lifecycle_state: "running".into(),
            cartridge_id: "test.god".into(),
            ruleset_version: "1.0.0".into(),
            state_schema_version: "1.0.0".into(),
            state_payload_json: serde_json::to_string(&state.payload).unwrap(),
            state_content_hash: state.content_hash.clone(),
            main_branch_id: format!("{}.main", id),
            created_at: now.clone(),
            updated_at: now,
        };
        store.create_instance(&instance).unwrap();

        let branch = BranchRecord {
            id: format!("{}.main", id),
            instance_id: id.to_string(),
            parent_branch_id: None,
            fork_sequence: None,
            is_god_modified: false,
            event_count: 0,
            last_event_hash: None,
            last_state_hash: None,
            created_at_logical_time: 0,
            created_at: chrono::Utc::now().to_rfc3339(),
        };
        store.create_branch(&branch).unwrap();

        (id.to_string(), format!("{}.main", id))
    }

    #[test]
    fn parse_god_text() {
        let (service, _) = make_service();
        let result = service.parse("⟦reveal roles⟧");
        assert!(result.errors.is_empty());
        assert_eq!(result.commands.len(), 1);
    }

    #[test]
    fn preview_single_command() {
        let (service, store) = make_service();
        let (instance_id, branch_id) = setup_instance(&store, "preview_test");
        let cartridge = TestGodCartridge;

        let result = service.parse("⟦reveal roles⟧");
        let preview = service
            .preview(&instance_id, &branch_id, &result.commands, Some(&cartridge))
            .unwrap();

        assert_eq!(preview.intents.len(), 1);
        assert!(!preview.requires_confirmation); // "reveal" is low risk
    }

    #[test]
    fn preview_high_risk_requires_confirmation() {
        let (service, store) = make_service();
        let (instance_id, branch_id) = setup_instance(&store, "high_risk");
        let cartridge = TestGodCartridge;

        let result = service.parse("⟦reset game⟧");
        let preview = service
            .preview(&instance_id, &branch_id, &result.commands, Some(&cartridge))
            .unwrap();

        assert!(preview.requires_confirmation);
        assert!(preview.checkpoint_id.is_some());
    }

    #[test]
    fn execute_god_batch() {
        let (service, store) = make_service();
        let (instance_id, branch_id) = setup_instance(&store, "exec_god");
        let cartridge = TestGodCartridge;

        let result = service.parse("⟦reveal roles⟧");
        let preview = service
            .preview(&instance_id, &branch_id, &result.commands, Some(&cartridge))
            .unwrap();

        let exec_result = service
            .execute_batch(&instance_id, &branch_id, &preview.intents, Some(&cartridge))
            .unwrap();

        match exec_result {
            GodExecutionResult::Executed {
                event_ids,
                is_god_modified,
                ..
            } => {
                assert!(!event_ids.is_empty());
                assert!(is_god_modified);
            }
            _ => panic!("Expected Executed"),
        }

        // Verify audit entries were created
        let audits = service.get_audit_entries(&instance_id).unwrap();
        assert!(!audits.is_empty());
        assert!(audits.iter().any(|a| a.kind == "god_mutate"));
        assert_eq!(
            store
                .get_instance(&instance_id)
                .unwrap()
                .unwrap()
                .state_payload_json,
            r#"{"god_commands":1}"#
        );
    }

    #[test]
    fn execute_god_batch_with_validation_rejection() {
        let (service, store) = make_service();
        let (instance_id, branch_id) = setup_instance(&store, "reject_god");
        let cartridge = TestGodCartridge;

        let result = service.parse("⟦crash⟧");
        let preview = service
            .preview(&instance_id, &branch_id, &result.commands, Some(&cartridge))
            .unwrap();

        let exec_result = service
            .execute_batch(&instance_id, &branch_id, &preview.intents, Some(&cartridge))
            .unwrap();

        match exec_result {
            GodExecutionResult::Rejected { reasons } => {
                assert!(reasons.iter().any(|r| r.contains("crash")));
            }
            _ => panic!("Expected Rejected"),
        }
        assert_eq!(store.get_branch_event_count(&branch_id).unwrap(), 0);
        assert!(
            !store
                .get_branch(&branch_id)
                .unwrap()
                .unwrap()
                .is_god_modified
        );
    }

    #[test]
    fn execute_god_batch_is_atomic_when_later_apply_fails() {
        let (service, store) = make_service();
        let (instance_id, branch_id) = setup_instance(&store, "atomic_god");
        let cartridge = TestGodCartridge;
        let parsed = service.parse("⟦reveal roles⟧ ⟦fail apply⟧");
        let preview = service
            .preview(&instance_id, &branch_id, &parsed.commands, Some(&cartridge))
            .unwrap();

        let result = service
            .execute_batch(&instance_id, &branch_id, &preview.intents, Some(&cartridge))
            .unwrap();
        assert!(matches!(result, GodExecutionResult::Rejected { .. }));
        assert_eq!(store.get_branch_event_count(&branch_id).unwrap(), 0);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(
                &store
                    .get_instance(&instance_id)
                    .unwrap()
                    .unwrap()
                    .state_payload_json
            )
            .unwrap(),
            serde_json::json!({"god_commands": 0})
        );
    }

    #[test]
    fn parse_and_preview_multiple_commands() {
        let (service, store) = make_service();
        let (instance_id, branch_id) = setup_instance(&store, "multi_god");
        let cartridge = TestGodCartridge;

        let result = service.parse("⟦reveal roles⟧ ⟦set hp 50⟧");
        assert_eq!(result.commands.len(), 2);

        let preview = service
            .preview(&instance_id, &branch_id, &result.commands, Some(&cartridge))
            .unwrap();

        assert_eq!(preview.intents.len(), 2);
    }

    #[test]
    fn god_delimiter_shortcut() {
        let (service, _) = make_service();
        let empty = service.shortcut(None);
        assert_eq!(empty, "\u{27E6}\u{27E7}");

        let with_text = service.shortcut(Some("reveal"));
        assert_eq!(with_text, "\u{27E6}reveal\u{27E7}");
    }

    #[test]
    fn contains_delimiters_detection() {
        let (service, _) = make_service();
        assert!(service.contains_delimiters("⟦reveal⟧"));
        assert!(!service.contains_delimiters("reveal"));
    }

    #[test]
    fn execute_empty_batch_rejected() {
        let (service, store) = make_service();
        let (instance_id, branch_id) = setup_instance(&store, "empty_god");

        let result = service
            .execute_batch(&instance_id, &branch_id, &[], None::<&dyn Cartridge>)
            .unwrap();

        match result {
            GodExecutionResult::Rejected { reasons } => {
                assert!(!reasons.is_empty());
            }
            _ => panic!("Expected Rejected"),
        }
    }
}
