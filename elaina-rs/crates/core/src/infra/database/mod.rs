pub mod agent_memory;
pub mod json_rp;
pub mod migrations;
pub mod models;
pub mod social_account_ledger;
pub mod sqlite_activity;
pub mod sqlite_dialogue;
pub mod sqlite_lore;
pub mod sqlite_memory;

use crate::domain::task::{ActionPlan, TaskRecord};
use crate::interface::command::CommandKind;
use crate::interface::security::SecurityDecision;
use crate::Result;
use models::*;
use social_account_ledger::SocialAccountLedger;
use std::collections::HashMap;

// ── Trait decomposition ─────────────────────────────────────────
//
// MemoryRepo was one large trait mixing three separate domains:
//   - core memory (dialogue, facts, character, milestones, lore, embeddings)
//   - security ledger (audit log, grants)
//   - task ledger (task records, action plans)
//
// These domains share no state and no cross-calls. Extracting them into
// separate traits makes each domain independently testable, mockable, and
// maintainable. MemoryRepo remains as a supertrait so existing code that
// takes Arc<dyn MemoryRepo> still works without changing signatures.
// Callers of security/task methods add `use SecurityLedger` / `use TaskLedger`.

/// Immutable security audit and grant storage.
pub trait SecurityLedger: Send + Sync {
    fn append_security_audit(
        &self,
        decision: &SecurityDecision,
        correlation_id: Option<&str>,
        causation_id: Option<&str>,
    ) -> Result<()>;
    fn get_security_audit_log(&self, limit: usize) -> Result<Vec<serde_json::Value>>;
    fn get_security_grants(&self) -> Result<Vec<SecurityGrant>>;
    fn get_security_grant(
        &self,
        source: &str,
        target: &str,
        kind: &CommandKind,
    ) -> Result<Option<SecurityGrant>>;
    fn get_security_grant_candidates(
        &self,
        source: &str,
        target: &str,
        kind: &CommandKind,
    ) -> Result<Vec<SecurityGrant>>;
    fn upsert_security_grant(
        &self,
        source: &str,
        target: &str,
        kind: Option<&CommandKind>,
        reason: &str,
        scope_json: &serde_json::Value,
        expires_at: Option<&str>,
        granted_by: &str,
    ) -> Result<SecurityGrant>;
    fn revoke_security_grant(
        &self,
        source: &str,
        target: &str,
        kind: Option<&CommandKind>,
    ) -> Result<()>;
}

/// Durable task and action-plan persistence.
pub trait TaskLedger: Send + Sync {
    fn upsert_task_record(&self, task: &TaskRecord) -> Result<()>;
    fn list_task_records(&self) -> Result<Vec<TaskRecord>>;
    fn get_task_record(&self, id: &str) -> Result<Option<TaskRecord>>;
    fn upsert_action_plan(&self, plan: &ActionPlan) -> Result<()>;
    fn list_action_plans(&self) -> Result<Vec<ActionPlan>>;
    fn get_action_plan(&self, id: &str) -> Result<Option<ActionPlan>>;
}

/// Core memory repository — dialogue, facts, character state, milestones,
/// lore, maintenance, and embeddings. Requires SecurityLedger and TaskLedger
/// so that a single Arc<dyn MemoryRepo> still grants access to all three.
pub trait MemoryRepo: SecurityLedger + TaskLedger + SocialAccountLedger {
    // ── Dialogue turns ──────────────────────────────────────────
    fn add_dialogue_turn(
        &self,
        sender: &str,
        zh_text: &str,
        ja_text: &str,
        mood_state: &str,
        session_id: &str,
    ) -> Result<()>;

    fn get_recent_dialogue_turns(
        &self,
        limit: usize,
        session_id: &str,
    ) -> Result<Vec<DialogueTurn>>;

    fn search_dialogue_history(
        &self,
        query: &str,
        limit: usize,
        session_id: &str,
    ) -> Result<Vec<DialogueTurn>>;

    // ── User facts (EAV) ────────────────────────────────────────
    fn upsert_user_fact(&self, key: &str, value: &str, confidence: f64) -> Result<()>;
    fn get_all_user_facts(&self) -> Result<Vec<UserFact>>;

    // ── Character state (EAV) ────────────────────────────────────
    fn set_character_state(&self, key: &str, val_text: &str, val_num: f64) -> Result<()>;
    fn get_character_state(&self, key: &str) -> Result<Option<CharacterState>>;
    fn get_all_character_states(&self) -> Result<HashMap<String, CharacterState>>;

    // ── Episodic milestones ──────────────────────────────────────
    fn add_episodic_milestone(&self, event_type: &str, description: &str) -> Result<()>;
    fn get_recent_milestones(&self, limit: usize) -> Result<Vec<serde_json::Value>>;

    // ── World Book lore ──────────────────────────────────────────
    fn add_lore_entry(
        &self,
        key: &str,
        value: &str,
        is_active: bool,
        source: &str,
        secondary_keys: &str,
        priority: i32,
        insertion_position: &str,
        scan_depth: i32,
        scope: &str,
        match_mode: &str,
        case_sensitive: bool,
    ) -> Result<()>;

    fn delete_lore_entry(&self, key: &str) -> Result<()>;
    fn get_all_lore_entries(&self) -> Result<Vec<LoreEntry>>;
    fn query_lore_entries(&self, text: &str) -> Result<Vec<LoreEntry>>;

    // ── Maintenance ──────────────────────────────────────────────
    fn get_memory_counts(&self) -> Result<HashMap<String, i64>>;
    fn get_memory_snapshot(&self, limit: usize) -> Result<serde_json::Value>;

    fn clear_memory(
        &self,
        dialogue_history: bool,
        user_facts: bool,
        milestones: bool,
        reset_character: bool,
        custom_lore: bool,
    ) -> Result<HashMap<String, i64>>;

    fn clear_memory_by_time_range(
        &self,
        start: &str,
        end: &str,
        dialogue_history: bool,
        user_facts: bool,
        milestones: bool,
        custom_lore: bool,
    ) -> Result<HashMap<String, i64>>;

    fn clear_memory_by_keyword(
        &self,
        keyword: &str,
        dialogue_history: bool,
        user_facts: bool,
        milestones: bool,
        custom_lore: bool,
    ) -> Result<HashMap<String, i64>>;

    // ── Embedding cache ──────────────────────────────────────────
    fn get_cached_embedding(&self, namespace: &str, text_hash: &str) -> Result<Option<Vec<f32>>>;
    fn insert_cached_embedding(
        &self,
        namespace: &str,
        text_hash: &str,
        text: &str,
        embedding: &[f32],
    ) -> Result<()>;
}

// ── Activity store trait and records ────────────────────────

/// A recorded activity instance for database persistence.
#[derive(Debug, Clone)]
pub struct ActivityInstanceRecord {
    pub id: String,
    pub lifecycle_state: String,
    pub cartridge_id: String,
    pub ruleset_version: String,
    pub state_schema_version: String,
    pub state_payload_json: String,
    pub state_content_hash: String,
    pub main_branch_id: String,
    pub created_at: String,
    pub updated_at: String,
}

/// A recorded branch for database persistence.
#[derive(Debug, Clone)]
pub struct BranchRecord {
    pub id: String,
    pub instance_id: String,
    pub parent_branch_id: Option<String>,
    pub fork_sequence: Option<i64>,
    pub is_god_modified: bool,
    pub event_count: i64,
    pub last_event_hash: Option<String>,
    pub last_state_hash: Option<String>,
    pub created_at_logical_time: i64,
    pub created_at: String,
}

/// Parameters for updating a branch after an event is committed.
#[derive(Debug, Clone)]
pub struct BranchUpdate {
    pub branch_id: String,
    pub event_hash: String,
    pub state_hash: String,
    pub event_count: i64,
}

/// A recorded event for database persistence.
#[derive(Debug, Clone)]
pub struct EventRecord {
    pub id: String,
    pub instance_id: String,
    pub branch_id: String,
    pub sequence: i64,
    pub previous_event_hash: Option<String>,
    pub resulting_state_hash: String,
    pub canonical_payload_hash: String,
    pub action_id: String,
    pub actor: String,
    pub visibility: String,
    pub logical_time: i64,
    pub event_json: String,
    pub committed_at: String,
}

/// A recorded checkpoint for database persistence.
#[derive(Debug, Clone)]
pub struct CheckpointRecord {
    pub id: String,
    pub instance_id: String,
    pub branch_id: String,
    pub sequence: i64,
    pub state_hash: String,
    pub event_hash: String,
    pub logical_time: i64,
    pub state_snapshot_json: String,
    pub created_at: String,
}

/// A recorded play session for database persistence.
#[derive(Debug, Clone)]
pub struct PlaySessionRecord {
    pub id: String,
    pub instance_id: String,
    pub participant_id: String,
    pub started_at: String,
    pub ended_at: Option<String>,
}

/// A recorded effect for database persistence.
#[derive(Debug, Clone)]
pub struct EffectRecord {
    pub id: String,
    pub instance_id: String,
    pub event_id: String,
    pub capability: String,
    pub payload_json: String,
    pub status: String,
    pub result_json: Option<String>,
    pub error_text: Option<String>,
    pub correlation_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// A recorded audit entry for database persistence.
#[derive(Debug, Clone)]
pub struct AuditRecord {
    pub id: String,
    pub instance_id: String,
    pub branch_id: String,
    pub event_id: Option<String>,
    pub kind: String,
    pub description: String,
    pub audit_json: String,
    pub created_at: String,
}

/// Durable Activity event-store persistence.
pub trait ActivityStore: Send + Sync {
    // ── Instance lifecycle ────────────────────────────────────
    fn create_instance(&self, instance: &ActivityInstanceRecord) -> crate::Result<()>;
    fn get_instance(&self, id: &str) -> crate::Result<Option<ActivityInstanceRecord>>;
    fn update_instance_lifecycle(&self, id: &str, state: &str) -> crate::Result<()>;
    fn update_instance_state(
        &self,
        id: &str,
        state_payload_json: &str,
        content_hash: &str,
    ) -> crate::Result<()>;

    // ── Branches ──────────────────────────────────────────────
    fn create_branch(&self, branch: &BranchRecord) -> crate::Result<()>;
    fn get_branch(&self, id: &str) -> crate::Result<Option<BranchRecord>>;
    fn get_instance_branches(&self, instance_id: &str) -> crate::Result<Vec<BranchRecord>>;
    fn get_main_branch(&self, instance_id: &str) -> crate::Result<Option<BranchRecord>>;
    fn delete_branch(&self, id: &str) -> crate::Result<()>;

    // ── Events ────────────────────────────────────────────────
    fn append_event(&self, event: &EventRecord) -> crate::Result<()>;
    fn get_event(&self, id: &str) -> crate::Result<Option<EventRecord>>;
    fn get_branch_events(
        &self,
        branch_id: &str,
        from_sequence: i64,
        limit: i64,
    ) -> crate::Result<Vec<EventRecord>>;
    fn get_event_by_action_id(
        &self,
        instance_id: &str,
        action_id: &str,
    ) -> crate::Result<Option<EventRecord>>;
    fn get_branch_event_count(&self, branch_id: &str) -> crate::Result<i64>;
    fn get_last_event(&self, branch_id: &str) -> crate::Result<Option<EventRecord>>;

    // ── Checkpoints ───────────────────────────────────────────
    fn create_checkpoint(&self, checkpoint: &CheckpointRecord) -> crate::Result<()>;
    fn get_latest_checkpoint(&self, branch_id: &str) -> crate::Result<Option<CheckpointRecord>>;

    // ── Play sessions ─────────────────────────────────────────
    fn create_play_session(&self, session: &PlaySessionRecord) -> crate::Result<()>;
    fn end_play_session(&self, id: &str, ended_at: &str) -> crate::Result<()>;

    // ── Effects ───────────────────────────────────────────────
    fn create_effect_record(&self, effect: &EffectRecord) -> crate::Result<()>;
    fn update_effect_status(
        &self,
        id: &str,
        status: &str,
        result_json: Option<&str>,
        error_text: Option<&str>,
    ) -> crate::Result<()>;
    fn get_pending_effects(&self, instance_id: &str) -> crate::Result<Vec<EffectRecord>>;

    // ── Audit ─────────────────────────────────────────────────
    fn append_audit_entry(&self, entry: &AuditRecord) -> crate::Result<()>;
    fn get_audit_entries(&self, instance_id: &str) -> crate::Result<Vec<AuditRecord>>;

    // ── Transactional operations ──────────────────────────────
    /// Atomically append an event, update the branch, and create
    /// effect records. Either all succeed or none are visible.
    fn transactional_append_event(
        &self,
        event: &EventRecord,
        branch_update: &BranchUpdate,
        effects: &[EffectRecord],
        state_payload_json: &str,
    ) -> crate::Result<()>;

    /// Atomically commit a GOD mutation: append event, update
    /// branch, mark as god-modified, and write audit entry.
    fn transactional_god_mutation(
        &self,
        event: &EventRecord,
        branch_update: &BranchUpdate,
        audit: &AuditRecord,
        state_payload_json: &str,
    ) -> crate::Result<()>;

    // ── Fault detection ───────────────────────────────────────
    /// Check the event chain integrity from the given sequence
    /// forward. Returns descriptions of any mismatches found.
    fn verify_event_chain(&self, branch_id: &str, from_sequence: i64)
        -> crate::Result<Vec<String>>;

    /// Check that all checkpoints for a branch have matching hashes.
    fn verify_checkpoint_integrity(&self, branch_id: &str) -> crate::Result<Vec<String>>;
}
