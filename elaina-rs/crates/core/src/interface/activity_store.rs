//! Provider-neutral persistence port for Activity event stores.

/// A recorded activity instance for durable persistence.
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

/// A recorded branch for durable persistence.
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

/// A recorded event for durable persistence.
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

/// A recorded checkpoint for durable persistence.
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

/// A recorded play session for durable persistence.
#[derive(Debug, Clone)]
pub struct PlaySessionRecord {
    pub id: String,
    pub instance_id: String,
    pub participant_id: String,
    pub started_at: String,
    pub ended_at: Option<String>,
}

/// A recorded effect for durable persistence.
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

/// A recorded audit entry for durable persistence.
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
    /// Atomically append an event, update the branch, and create effect
    /// records. Either all succeed or none are visible.
    fn transactional_append_event(
        &self,
        event: &EventRecord,
        branch_update: &BranchUpdate,
        effects: &[EffectRecord],
        state_payload_json: &str,
    ) -> crate::Result<()>;

    /// Atomically commit a GOD mutation: append event, update the branch,
    /// mark it as god-modified, and write an audit entry.
    fn transactional_god_mutation(
        &self,
        event: &EventRecord,
        branch_update: &BranchUpdate,
        audit: &AuditRecord,
        state_payload_json: &str,
    ) -> crate::Result<()>;

    // ── Fault detection ───────────────────────────────────────
    /// Check the event chain integrity from the given sequence forward.
    fn verify_event_chain(&self, branch_id: &str, from_sequence: i64)
        -> crate::Result<Vec<String>>;

    /// Check that all checkpoints for a branch have matching hashes.
    fn verify_checkpoint_integrity(&self, branch_id: &str) -> crate::Result<Vec<String>>;
}
