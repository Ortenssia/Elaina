pub mod agent_memory;
pub mod handbook;
pub mod json_conversation;
pub mod json_stardust_agent;
pub mod json_stardust_code;
pub mod json_stardust_drawing;
pub mod json_stardust_resources;
pub mod json_workbench;
pub mod models;
pub mod postgres;
pub mod postgres_activity;
pub mod postgres_memory;
pub mod postgres_workbench;
pub mod social_account_ledger;

use crate::domain::task::{ActionPlan, TaskRecord};
use crate::interface::command::CommandKind;
use crate::interface::memory_types::{
    MemoryConsolidationJob, MemoryConsolidationResult, MemoryDelta,
};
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
    /// Non-secret relational health details used by readiness and diagnostics.
    fn persistence_health(&self) -> Result<serde_json::Value>;

    /// Persist an exchange atomically, optionally enqueueing durable derivation.
    fn record_memory_exchange(
        &self,
        user: &str,
        ja: &str,
        zh: &str,
        session: &str,
        enqueue: bool,
    ) -> Result<()>;
    fn claim_memory_consolidation(&self) -> Result<Option<MemoryConsolidationJob>>;
    fn fail_memory_consolidation(&self, job: &MemoryConsolidationJob, error: &str) -> Result<()>;
    fn retry_failed_memory_consolidations(&self) -> Result<()>;
    fn memory_consolidation_status(&self, limit: usize) -> Result<serde_json::Value>;
    /// Operate on failed active jobs only. Skipped historical jobs are terminal.
    fn resolve_memory_consolidation(
        &self,
        id: i64,
        skip: bool,
        reason: &str,
        actor: &str,
    ) -> Result<()>;
    /// None means the job was already consumed, cancelled or superseded.
    fn apply_memory_delta(
        &self,
        job: Option<&MemoryConsolidationJob>,
        delta: &MemoryDelta,
    ) -> Result<Option<MemoryConsolidationResult>>;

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

    /// Publish an isolated room exchange atomically without daily derivation.
    fn record_room_exchange(
        &self,
        _session_id: &str,
        _participant: &str,
        _context: &str,
        _reply: &str,
    ) -> Result<()> {
        Err(crate::AppError::Unsupported(
            "Room exchange persistence is unavailable".into(),
        ))
    }

    /// Explicit Stardust room projection. It never falls back to daily recall.
    fn get_recent_room_turns(&self, _limit: usize, _session_id: &str) -> Result<Vec<DialogueTurn>> {
        Err(crate::AppError::Unsupported(
            "Room history projection is unavailable".into(),
        ))
    }
    fn search_room_history(
        &self,
        _query: &str,
        _limit: usize,
        _session_id: &str,
    ) -> Result<Vec<DialogueTurn>> {
        Err(crate::AppError::Unsupported(
            "Room history search is unavailable".into(),
        ))
    }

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
    /// Recent milestones that are experiences, excluding the audit event
    /// types in [`crate::domain::memory::rules::AUDIT_MILESTONE_EVENT_TYPES`].
    fn get_recent_memory_milestones(&self, limit: usize) -> Result<Vec<serde_json::Value>>;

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
    fn get_cached_embeddings(
        &self,
        namespace: &str,
        text_hashes: &[String],
    ) -> Result<HashMap<String, Vec<f32>>>;
    fn get_cached_embedding(&self, namespace: &str, text_hash: &str) -> Result<Option<Vec<f32>>>;
    fn insert_cached_embedding(
        &self,
        namespace: &str,
        text_hash: &str,
        text: &str,
        embedding: &[f32],
    ) -> Result<()>;
}
