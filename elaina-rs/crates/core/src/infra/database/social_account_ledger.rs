//! Social Account Ledger — storage trait for social-account agent data.
//!
//! Inbox events, outbound drafts, connector status/policy, and audit trail.
//! Separate from MemoryRepo so it can be implemented independently or stubbed.

use crate::interface::social_account::{
    ConnectorPolicy, ConnectorStatus, SocialAuditEntry, SocialInboundEvent, SocialOutboundDraft,
};
use crate::Result;

pub trait SocialAccountLedger: Send + Sync {
    // ── Connector policy ────────────────────────────────────────────
    fn save_social_connector_policy(&self, policy: &ConnectorPolicy) -> Result<()>;
    fn get_social_connector_policy(&self, connector_id: &str) -> Result<Option<ConnectorPolicy>>;
    fn list_social_connector_ids(&self) -> Result<Vec<String>>;

    // ── Connector status ────────────────────────────────────────────
    fn save_social_connector_status(&self, status: &ConnectorStatus) -> Result<()>;
    fn get_social_connector_status(
        &self,
        connector_id: &str,
    ) -> Result<Option<ConnectorStatus>>;
    fn delete_social_connector(&self, connector_id: &str) -> Result<()>;

    // ── Inbox events ────────────────────────────────────────────────
    fn save_social_inbox_event(&self, event: &SocialInboundEvent) -> Result<()>;
    fn list_social_inbox(&self, connector_id: &str) -> Result<Vec<SocialInboundEvent>>;
    fn count_social_inbox(&self, connector_id: &str) -> Result<u64>;
    fn trim_social_inbox(&self, connector_id: &str, remove_count: usize) -> Result<usize>;
    fn purge_social_inbox(&self, connector_id: &str) -> Result<usize>;

    // ── Outbound drafts ─────────────────────────────────────────────
    fn save_social_draft(&self, draft: &SocialOutboundDraft) -> Result<()>;
    fn get_social_draft(&self, draft_id: &str) -> Result<Option<SocialOutboundDraft>>;
    fn list_social_drafts(&self, connector_id: &str) -> Result<Vec<SocialOutboundDraft>>;
    fn count_social_drafts(&self, connector_id: &str) -> Result<u64>;
    fn purge_social_drafts(&self, connector_id: &str) -> Result<usize>;

    // ── Audit trail ─────────────────────────────────────────────────
    fn save_social_audit_entry(&self, entry: &SocialAuditEntry) -> Result<()>;
    fn list_social_audit(&self, connector_id: &str) -> Result<Vec<SocialAuditEntry>>;
    fn count_social_audit(&self, connector_id: &str) -> Result<u64>;
    fn trim_social_audit(&self, connector_id: &str, remove_count: usize) -> Result<usize>;
    fn purge_social_audit(&self, connector_id: &str) -> Result<usize>;
}
