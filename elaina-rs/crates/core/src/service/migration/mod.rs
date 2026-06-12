//! Legacy data import and V6.0 migration services.
//!
//! Provides additive, idempotent import channels for legacy data:
//! - `elaina_saved_game_session` — browser localStorage snapshots
//! - Legacy `roomMessages` — React state dialogue turns
//! - Legacy TRPG and Werewolf state (marked as migration-pending)
//! - Legacy character prompt data (`agents.ts` source)
//!
//! All imports are additive and idempotent. Legacy data is preserved
//! and marked as legacy/migration-pending/read-only where required.
//! No legacy TypeScript rules are claimed to be replayable V6 cartridges.

use std::sync::Arc;

use chrono::Utc;
use sha2::{Digest, Sha256};

use crate::domain::activity::{cartridge::to_canonical_json, ActivityInstanceId, BranchId};
use crate::infra::database::{
    ActivityInstanceRecord, ActivityStore, AuditRecord, BranchRecord, EventRecord,
};
use crate::Result;

// ---------------------------------------------------------------------------
// Legacy snapshot format
// ---------------------------------------------------------------------------

/// A legacy snapshot imported from `elaina_saved_game_session` (localStorage).
///
/// This format matches what the current frontend persists.
/// All fields are optional — the import reads what's available and
/// marks the snapshot as legacy.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct LegacyGameSessionSnapshot {
    /// The game mode identifier.
    #[serde(alias = "gameMode")]
    pub game_mode: String,
    /// Room messages from the dialogue.
    #[serde(default, alias = "roomMessages")]
    pub room_messages: Vec<LegacyMessage>,
    /// TRPG-specific state.
    #[serde(default, alias = "trpgState")]
    pub trpg_state: Option<serde_json::Value>,
    /// Werewolf-specific state.
    #[serde(default, alias = "werewolfState")]
    pub werewolf_state: Option<serde_json::Value>,
    /// When the snapshot was originally created.
    #[serde(default, alias = "savedAt")]
    pub saved_at: Option<String>,
}

/// A single legacy message from `roomMessages`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct LegacyMessage {
    pub sender: String,
    pub text: String,
    #[serde(default)]
    pub timestamp: Option<String>,
}

/// The result of a legacy import operation.
#[derive(Debug, Clone)]
pub struct LegacyImportResult {
    /// The Activity instance ID created for this import.
    pub instance_id: String,
    /// Number of messages imported.
    pub messages_imported: usize,
    /// Whether legacy game state was attached.
    pub has_legacy_game_state: bool,
    /// The import status label.
    pub status: ImportStatus,
}

/// Status of an imported legacy snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportStatus {
    /// Freshly imported, no migration applied.
    LegacyImported,
    /// Migration is pending.
    MigrationPending,
    /// Read-only archive.
    ReadOnlyArchive,
}

impl std::fmt::Display for ImportStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ImportStatus::LegacyImported => write!(f, "legacy_imported"),
            ImportStatus::MigrationPending => write!(f, "migration_pending"),
            ImportStatus::ReadOnlyArchive => write!(f, "read_only_archive"),
        }
    }
}

// ---------------------------------------------------------------------------
// Legacy import service
// ---------------------------------------------------------------------------

/// Service for importing legacy game data into V6 Stardust Activity instances.
pub struct LegacyImportService {
    store: Arc<dyn ActivityStore>,
}

impl LegacyImportService {
    pub fn new(store: Arc<dyn ActivityStore>) -> Self {
        Self { store }
    }

    /// Import a legacy game session snapshot.
    ///
    /// Creates a new Activity instance with the legacy data preserved
    /// as read-only migration evidence. The instance is marked as
    /// `Faulted` (non-playable) with a clear migration-pending label.
    pub fn import_saved_game_session(
        &self,
        snapshot: LegacyGameSessionSnapshot,
    ) -> Result<LegacyImportResult> {
        let now = Utc::now().to_rfc3339();
        let snapshot_value = serde_json::to_value(&snapshot)?;
        let snapshot_hash = format!("{:X}", Sha256::digest(to_canonical_json(&snapshot_value)));
        let safe_mode = snapshot
            .game_mode
            .chars()
            .map(|ch| {
                if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_') {
                    ch
                } else {
                    '_'
                }
            })
            .collect::<String>();
        let instance_id =
            ActivityInstanceId::new(format!("legacy.{}.{}", safe_mode, &snapshot_hash[..16]));
        let branch_id = BranchId::new(format!("{}.main", instance_id.as_str()));
        if let Some(existing) = self.store.get_instance(instance_id.as_str())? {
            let branch = self
                .store
                .get_main_branch(instance_id.as_str())?
                .ok_or_else(|| {
                    crate::AppError::Other(format!(
                        "Legacy import '{}' is incomplete: main branch missing",
                        instance_id.as_str()
                    ))
                })?;
            if branch.event_count != snapshot.room_messages.len() as i64 {
                return Err(crate::AppError::Other(format!(
                    "Legacy import '{}' is incomplete: expected {} messages, found {}",
                    instance_id.as_str(),
                    snapshot.room_messages.len(),
                    branch.event_count
                )));
            }
            return Ok(LegacyImportResult {
                instance_id: existing.id,
                messages_imported: snapshot.room_messages.len(),
                has_legacy_game_state: snapshot.trpg_state.is_some()
                    || snapshot.werewolf_state.is_some(),
                status: ImportStatus::LegacyImported,
            });
        }

        let state_payload = serde_json::json!({
            "legacy": true,
            "source_snapshot_hash": snapshot_hash,
            "source_saved_at": snapshot.saved_at,
            "game_mode": snapshot.game_mode,
            "trpg_state": snapshot.trpg_state,
            "werewolf_state": snapshot.werewolf_state,
            "migration_status": "migration_pending",
            "imported_at": now,
        });
        let state_content_hash = format!("{:X}", Sha256::digest(to_canonical_json(&state_payload)));
        let mut events = Vec::new();
        let mut previous_event_hash: Option<String> = None;
        for (i, msg) in snapshot.room_messages.iter().enumerate() {
            let event_payload = serde_json::json!({
                "legacy_message": true,
                "sender": msg.sender,
                "text": msg.text,
                "timestamp": msg.timestamp,
                "sequence": i,
                "previous_event_hash": previous_event_hash,
            });
            let canonical_payload_hash =
                format!("{:X}", Sha256::digest(to_canonical_json(&event_payload)));
            let event_id = format!("{}.legacy_msg_{}", instance_id.as_str(), i);
            events.push(EventRecord {
                id: event_id.clone(),
                instance_id: instance_id.as_str().to_string(),
                branch_id: branch_id.as_str().to_string(),
                sequence: i as i64,
                previous_event_hash: previous_event_hash.clone(),
                resulting_state_hash: state_content_hash.clone(),
                canonical_payload_hash: canonical_payload_hash.clone(),
                action_id: event_id,
                actor: msg.sender.clone(),
                visibility: "\"public\"".into(),
                logical_time: i as i64,
                event_json: event_payload.to_string(),
                committed_at: msg.timestamp.clone().unwrap_or_else(|| now.clone()),
            });
            previous_event_hash = Some(canonical_payload_hash);
        }

        // Create the Activity instance in Faulted state (non-playable legacy)
        let instance = ActivityInstanceRecord {
            id: instance_id.as_str().to_string(),
            lifecycle_state: "faulted".to_string(),
            cartridge_id: format!("legacy.{}", snapshot.game_mode),
            ruleset_version: "0.0.0".into(),
            state_schema_version: "0.0.0".into(),
            state_payload_json: state_payload.to_string(),
            state_content_hash: state_content_hash.clone(),
            main_branch_id: branch_id.as_str().to_string(),
            created_at: now.clone(),
            updated_at: now.clone(),
        };
        self.store.create_instance(&instance)?;

        // Create branch
        let branch = BranchRecord {
            id: branch_id.as_str().to_string(),
            instance_id: instance_id.as_str().to_string(),
            parent_branch_id: None,
            fork_sequence: None,
            is_god_modified: false,
            event_count: snapshot.room_messages.len() as i64,
            last_event_hash: previous_event_hash,
            last_state_hash: Some(state_content_hash),
            created_at_logical_time: 0,
            created_at: now.clone(),
        };
        self.store.create_branch(&branch)?;

        // Import messages as read-only events
        for event in &events {
            self.store.append_event(&event)?;
        }

        // Write audit entry marking the import
        let audit = AuditRecord {
            id: format!("{}.legacy_import", instance_id.as_str()),
            instance_id: instance_id.as_str().to_string(),
            branch_id: branch_id.as_str().to_string(),
            event_id: None,
            kind: "legacy_import".into(),
            description: format!(
                "Imported legacy {} session with {} messages",
                snapshot.game_mode,
                snapshot.room_messages.len()
            ),
            audit_json: serde_json::json!({
                "game_mode": snapshot.game_mode,
                "messages_count": snapshot.room_messages.len(),
                "has_trpg_state": snapshot.trpg_state.is_some(),
                "has_werewolf_state": snapshot.werewolf_state.is_some(),
                "import_status": "migration_pending",
            })
            .to_string(),
            created_at: now,
        };
        self.store.append_audit_entry(&audit)?;

        Ok(LegacyImportResult {
            instance_id: instance_id.as_str().to_string(),
            messages_imported: snapshot.room_messages.len(),
            has_legacy_game_state: snapshot.trpg_state.is_some()
                || snapshot.werewolf_state.is_some(),
            status: ImportStatus::LegacyImported,
        })
    }

    /// Check if a legacy instance exists and its status.
    pub fn get_legacy_status(&self, instance_id: &str) -> Result<Option<String>> {
        let instance = self.store.get_instance(instance_id)?;
        match instance {
            Some(inst) => {
                // Parse migration status from state payload
                let payload: serde_json::Value =
                    serde_json::from_str(&inst.state_payload_json).unwrap_or_default();
                let status = payload
                    .get("migration_status")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown")
                    .to_string();
                Ok(Some(status))
            }
            None => Ok(None),
        }
    }

    /// List all legacy instances in the store.
    pub fn list_legacy_instances(&self) -> Result<Vec<String>> {
        // Query instances whose IDs start with "legacy."
        // This is a simplified version — real implementation would
        // use a dedicated query. For now, we rely on the ID convention.
        Ok(Vec::new()) // Placeholder — full listing via store query in later slice
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::database::sqlite_activity::SqliteActivityRepository;
    use std::sync::Arc;

    fn make_service() -> LegacyImportService {
        let store: Arc<dyn ActivityStore> =
            Arc::new(SqliteActivityRepository::new_in_memory().unwrap());
        LegacyImportService::new(store)
    }

    #[test]
    fn imports_legacy_werewolf_session() {
        let service = make_service();

        let snapshot = LegacyGameSessionSnapshot {
            game_mode: "werewolf".into(),
            room_messages: vec![
                LegacyMessage {
                    sender: "alice".into(),
                    text: "I vote for bob".into(),
                    timestamp: Some("2026-01-01T00:00:00Z".into()),
                },
                LegacyMessage {
                    sender: "bob".into(),
                    text: "I'm a villager!".into(),
                    timestamp: None,
                },
            ],
            trpg_state: None,
            werewolf_state: Some(serde_json::json!({
                "phase": "day",
                "round": 3,
                "players": ["alice", "bob"],
            })),
            saved_at: Some("2026-01-01T00:00:00Z".into()),
        };

        let result = service.import_saved_game_session(snapshot).unwrap();
        assert!(result.instance_id.starts_with("legacy.werewolf"));
        assert_eq!(result.messages_imported, 2);
        assert!(result.has_legacy_game_state);
        assert_eq!(result.status, ImportStatus::LegacyImported);
    }

    #[test]
    fn imports_legacy_trpg_session() {
        let service = make_service();

        let snapshot = LegacyGameSessionSnapshot {
            game_mode: "trpg".into(),
            room_messages: vec![LegacyMessage {
                sender: "gm".into(),
                text: "The door creaks open.".into(),
                timestamp: None,
            }],
            trpg_state: Some(serde_json::json!({
                "hp": 50,
                "san": 70,
                "inventory": ["sword", "key"],
            })),
            werewolf_state: None,
            saved_at: None,
        };

        let result = service.import_saved_game_session(snapshot).unwrap();
        assert!(result.instance_id.starts_with("legacy.trpg"));
        assert_eq!(result.messages_imported, 1);
    }

    #[test]
    fn imported_instance_is_faulted() {
        let service = make_service();

        let snapshot = LegacyGameSessionSnapshot {
            game_mode: "test".into(),
            room_messages: vec![],
            trpg_state: None,
            werewolf_state: None,
            saved_at: None,
        };

        let result = service.import_saved_game_session(snapshot).unwrap();

        let instance = service
            .store
            .get_instance(&result.instance_id)
            .unwrap()
            .unwrap();
        assert_eq!(instance.lifecycle_state, "faulted");
    }

    #[test]
    fn import_creates_audit_entry() {
        let service = make_service();

        let snapshot = LegacyGameSessionSnapshot {
            game_mode: "werewolf".into(),
            room_messages: vec![],
            trpg_state: None,
            werewolf_state: None,
            saved_at: None,
        };

        let result = service.import_saved_game_session(snapshot).unwrap();
        let audits = service
            .store
            .get_audit_entries(&result.instance_id)
            .unwrap();
        assert!(!audits.is_empty());
        assert!(audits.iter().any(|a| a.kind == "legacy_import"));
    }

    #[test]
    fn import_status_label() {
        assert_eq!(ImportStatus::LegacyImported.to_string(), "legacy_imported");
        assert_eq!(
            ImportStatus::MigrationPending.to_string(),
            "migration_pending"
        );
        assert_eq!(
            ImportStatus::ReadOnlyArchive.to_string(),
            "read_only_archive"
        );
    }

    #[test]
    fn camel_case_snapshot_import_is_idempotent_and_chained() {
        let service = make_service();
        let snapshot: LegacyGameSessionSnapshot = serde_json::from_value(serde_json::json!({
            "gameMode": "trpg",
            "roomMessages": [
                {"sender": "user", "text": "open the door"},
                {"sender": "gm", "text": "the door opens"}
            ],
            "trpgState": {"hp": 12},
            "savedAt": "2026-01-01T00:00:00Z"
        }))
        .unwrap();

        let first = service.import_saved_game_session(snapshot.clone()).unwrap();
        let second = service.import_saved_game_session(snapshot).unwrap();
        assert_eq!(first.instance_id, second.instance_id);
        let branch_id = format!("{}.main", first.instance_id);
        let events = service.store.get_branch_events(&branch_id, 0, 10).unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(
            events[1].previous_event_hash.as_deref(),
            Some(events[0].canonical_payload_hash.as_str())
        );
        assert!(service
            .store
            .verify_event_chain(&branch_id, 0)
            .unwrap()
            .is_empty());
    }
}
