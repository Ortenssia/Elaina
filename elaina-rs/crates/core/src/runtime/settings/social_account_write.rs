//! Settings write scope dispatch for social account agent.
//! Actions: save_connector_policy, ingest_event, create_draft, approve_draft,
//!          reject_draft, send_message, purge_inbox, purge_drafts, purge_audit,
//!          update_connector_status

use crate::interface::command::AppCommand;
use crate::interface::protocol::new_protocol_id;
use crate::interface::social_account::{
    ConnectorPolicy, ConnectorStatus, ConversationType, DraftStatus, SocialAuditAction,
    SocialAuditEntry, SocialInboundEvent, SocialMemoryPolicy, SocialOutboundDraft,
    DEFAULT_AUDIT_MAX_ENTRIES, DEFAULT_DRAFTS_MAX, DEFAULT_INBOX_MAX_EVENTS,
};
use crate::{AppError, Result};

use super::super::helpers::payload_str;

impl super::super::AppRuntime {
    pub(super) async fn dispatch_social_account_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match action {
            "save_connector_policy" => {
                let policy: ConnectorPolicy =
                    serde_json::from_value(command.payload.get("policy")?.clone()).ok()?;
                Some(self.save_connector_policy(&policy))
            }
            "ingest_social_event" => {
                let event: SocialInboundEvent =
                    serde_json::from_value(command.payload.get("event")?.clone()).ok()?;
                Some(self.ingest_social_event(&event))
            }
            "create_social_draft" => {
                let draft: SocialOutboundDraft =
                    serde_json::from_value(command.payload.get("draft")?.clone()).ok()?;
                Some(self.create_social_draft(&draft))
            }
            "approve_social_draft" => {
                let draft_id = payload_str(command, "draft_id").ok()?;
                Some(self.approve_social_draft(draft_id))
            }
            "reject_social_draft" => {
                let draft_id = payload_str(command, "draft_id").ok()?;
                let reason = command
                    .payload
                    .get("reason")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("Rejected by user");
                Some(self.reject_social_draft(draft_id, reason))
            }
            "send_approved_draft" => {
                let draft_id = payload_str(command, "draft_id").ok()?;
                Some(self.send_social_draft(draft_id))
            }
            "purge_social_inbox" => {
                let connector_id = payload_str(command, "connector_id").ok()?;
                Some(self.purge_social_inbox(connector_id))
            }
            "purge_social_drafts" => {
                let connector_id = payload_str(command, "connector_id").ok()?;
                Some(self.purge_social_drafts(connector_id))
            }
            "purge_social_audit" => {
                let connector_id = payload_str(command, "connector_id").ok()?;
                Some(self.purge_social_audit(connector_id))
            }
            "update_connector_status" => {
                let status: ConnectorStatus =
                    serde_json::from_value(command.payload.get("status")?.clone()).ok()?;
                Some(self.update_connector_status(&status))
            }
            "delete_connector" => {
                let connector_id = payload_str(command, "connector_id").ok()?;
                Some(self.delete_connector(connector_id))
            }
            "save_social_audit_entry" => {
                let entry: SocialAuditEntry =
                    serde_json::from_value(command.payload.get("entry")?.clone()).ok()?;
                Some(self.save_social_audit_from_sidecar(&entry))
            }
            _ => None,
        }
    }

    // ── Policy ──────────────────────────────────────────────────────

    fn save_connector_policy(&self, policy: &ConnectorPolicy) -> Result<serde_json::Value> {
        self.repo.save_social_connector_policy(policy)?;
        Ok(serde_json::json!({ "saved": true, "connector_id": policy.connector_id }))
    }

    // ── Event ingestion ─────────────────────────────────────────────

    fn ingest_social_event(&self, event: &SocialInboundEvent) -> Result<serde_json::Value> {
        // ── Memory policy gate ──────────────────────────────────────
        // Check whether this social event should be persisted to
        // long-term memory. The default policy is "no long-term memory
        // unless the connector explicitly opts in." Public/group traffic
        // is always excluded from long-term memory to keep the
        // relationship model intimate.
        let memory_policy = self
            .repo
            .get_social_connector_policy(&event.connector_id)
            .ok()
            .flatten()
            .map(|p| p.memory_policy)
            .unwrap_or_default();

        let allow_long_term_memory = match memory_policy {
            SocialMemoryPolicy::NoLongTermMemoryWithoutOptIn => false,
            SocialMemoryPolicy::TrustedPrivateSummary => {
                event.risk.trusted_sender && event.conversation_type == ConversationType::Dm
            }
            SocialMemoryPolicy::PerConversationOptIn => {
                // Check if this specific conversation has opted in
                // (stored as a policy extension; for now, default to false)
                false
            }
        };

        // When long-term memory is allowed, we can summarize the event
        // as a Memory artifact (not implemented yet — gate is in place).
        if allow_long_term_memory {
            tracing::debug!(
                "Social event {} allowed for long-term memory (policy: {:?})",
                event.event_id,
                memory_policy
            );
        }

        // Bound-check: enforce max inbox size per connector
        let count = self
            .repo
            .count_social_inbox(&event.connector_id)
            .unwrap_or(0);
        if count >= DEFAULT_INBOX_MAX_EVENTS as u64 {
            // Trim oldest entries to make room
            let excess = count.saturating_sub(DEFAULT_INBOX_MAX_EVENTS as u64 - 1);
            if let Err(e) = self
                .repo
                .trim_social_inbox(&event.connector_id, excess as usize)
            {
                tracing::warn!(
                    "Failed to trim social inbox for {}: {e}",
                    event.connector_id
                );
            }
        }

        self.repo.save_social_inbox_event(event)?;

        // Write audit entry
        self.append_social_audit(
            &event.connector_id,
            &event.platform,
            SocialAuditAction::EventReceived,
            Some(&event.conversation_id),
            Some(&event.sender_id),
            Some(&event.event_id),
            "Inbound social event received",
        );

        Ok(serde_json::json!({ "ingested": true, "event_id": event.event_id }))
    }

    // ── Draft lifecycle ─────────────────────────────────────────────

    fn create_social_draft(&self, draft: &SocialOutboundDraft) -> Result<serde_json::Value> {
        let count = self
            .repo
            .count_social_drafts(&draft.connector_id)
            .unwrap_or(0);
        if count >= DEFAULT_DRAFTS_MAX as u64 {
            return Err(AppError::Other(format!(
                "Draft limit ({DEFAULT_DRAFTS_MAX}) reached for connector '{}'",
                draft.connector_id
            )));
        }

        self.repo.save_social_draft(draft)?;

        self.append_social_audit(
            &draft.connector_id,
            &draft.platform,
            SocialAuditAction::DraftCreated,
            Some(&draft.conversation_id),
            None,
            Some(&draft.draft_id),
            &format!("Draft created: {}", draft.audit.reason),
        );

        Ok(serde_json::json!({ "created": true, "draft_id": draft.draft_id }))
    }

    fn approve_social_draft(&self, draft_id: &str) -> Result<serde_json::Value> {
        let mut draft = self
            .repo
            .get_social_draft(draft_id)?
            .ok_or_else(|| AppError::NotFound(format!("Draft '{draft_id}' not found")))?;

        if draft.status != DraftStatus::Pending {
            return Err(AppError::Unsupported(format!(
                "Draft '{draft_id}' is not pending (status: {:?})",
                draft.status
            )));
        }

        draft.status = DraftStatus::Approved;
        self.repo.save_social_draft(&draft)?;

        self.append_social_audit(
            &draft.connector_id,
            &draft.platform,
            SocialAuditAction::DraftApproved,
            Some(&draft.conversation_id),
            None,
            Some(draft_id),
            "Draft approved",
        );

        Ok(serde_json::json!({ "approved": true, "draft_id": draft_id }))
    }

    fn reject_social_draft(&self, draft_id: &str, reason: &str) -> Result<serde_json::Value> {
        let mut draft = self
            .repo
            .get_social_draft(draft_id)?
            .ok_or_else(|| AppError::NotFound(format!("Draft '{draft_id}' not found")))?;

        if draft.status != DraftStatus::Pending {
            return Err(AppError::Unsupported(format!(
                "Draft '{draft_id}' is not pending (status: {:?})",
                draft.status
            )));
        }

        draft.status = DraftStatus::Rejected;
        self.repo.save_social_draft(&draft)?;

        self.append_social_audit(
            &draft.connector_id,
            &draft.platform,
            SocialAuditAction::DraftRejected,
            Some(&draft.conversation_id),
            None,
            Some(draft_id),
            &format!("Draft rejected: {reason}"),
        );

        Ok(serde_json::json!({ "rejected": true, "draft_id": draft_id, "reason": reason }))
    }

    fn send_social_draft(&self, draft_id: &str) -> Result<serde_json::Value> {
        let mut draft = self
            .repo
            .get_social_draft(draft_id)?
            .ok_or_else(|| AppError::NotFound(format!("Draft '{draft_id}' not found")))?;

        if draft.status != DraftStatus::Approved {
            return Err(AppError::PermissionDenied(format!(
                "Draft '{draft_id}' must be approved before sending (status: {:?})",
                draft.status
            )));
        }

        draft.status = DraftStatus::Sent;
        self.repo.save_social_draft(&draft)?;

        // Update outbound counter in connector status
        if let Ok(Some(mut status)) = self.repo.get_social_connector_status(&draft.connector_id) {
            status.outbound_sent = status.outbound_sent.saturating_add(1);
            let _ = self.repo.save_social_connector_status(&status);
        }

        self.append_social_audit(
            &draft.connector_id,
            &draft.platform,
            SocialAuditAction::OutboundSent,
            Some(&draft.conversation_id),
            None,
            Some(draft_id),
            "Approved draft sent",
        );

        Ok(serde_json::json!({ "sent": true, "draft_id": draft_id }))
    }

    // ── Connector status ────────────────────────────────────────────

    fn update_connector_status(&self, status: &ConnectorStatus) -> Result<serde_json::Value> {
        self.repo.save_social_connector_status(status)?;

        if let Some(ref error) = status.error {
            self.append_social_audit(
                &status.connector_id,
                &status.platform,
                SocialAuditAction::ConnectorFailed,
                None,
                None,
                None,
                &format!("Connector error: {error}"),
            );
        }

        Ok(serde_json::json!({ "updated": true, "connector_id": status.connector_id }))
    }

    fn delete_connector(&self, connector_id: &str) -> Result<serde_json::Value> {
        self.repo.purge_social_inbox(connector_id).ok();
        self.repo.purge_social_drafts(connector_id).ok();
        self.repo.delete_social_connector(connector_id)?;
        Ok(serde_json::json!({ "deleted": true, "connector_id": connector_id }))
    }

    // ── Purging ─────────────────────────────────────────────────────

    fn purge_social_inbox(&self, connector_id: &str) -> Result<serde_json::Value> {
        let count = self.repo.purge_social_inbox(connector_id).unwrap_or(0);
        Ok(serde_json::json!({ "purged": true, "connector_id": connector_id, "removed": count }))
    }

    fn purge_social_drafts(&self, connector_id: &str) -> Result<serde_json::Value> {
        let count = self.repo.purge_social_drafts(connector_id).unwrap_or(0);
        Ok(serde_json::json!({ "purged": true, "connector_id": connector_id, "removed": count }))
    }

    fn purge_social_audit(&self, connector_id: &str) -> Result<serde_json::Value> {
        let count = self.repo.purge_social_audit(connector_id).unwrap_or(0);
        Ok(serde_json::json!({ "purged": true, "connector_id": connector_id, "removed": count }))
    }

    // ── Sidecar audit entry ingestion ──────────────────────────────

    fn save_social_audit_from_sidecar(
        &self,
        entry: &SocialAuditEntry,
    ) -> Result<serde_json::Value> {
        // Bound-check before append
        if let Ok(count) = self.repo.count_social_audit(&entry.connector_id) {
            if count >= DEFAULT_AUDIT_MAX_ENTRIES as u64 {
                let _ = self.repo.trim_social_audit(
                    &entry.connector_id,
                    count.saturating_sub(DEFAULT_AUDIT_MAX_ENTRIES as u64 - 1) as usize,
                );
            }
        }
        self.repo.save_social_audit_entry(entry)?;
        Ok(serde_json::json!({ "saved": true, "audit_id": entry.audit_id }))
    }

    // ── Audit helper ────────────────────────────────────────────────

    fn append_social_audit(
        &self,
        connector_id: &str,
        platform: &str,
        action: SocialAuditAction,
        conversation_id: Option<&str>,
        sender_id: Option<&str>,
        reference_id: Option<&str>,
        reason: &str,
    ) {
        let entry = SocialAuditEntry {
            audit_id: new_protocol_id("social_audit"),
            connector_id: connector_id.to_string(),
            platform: platform.to_string(),
            action,
            conversation_id: conversation_id.map(|s| s.to_string()),
            sender_id: sender_id.map(|s| s.to_string()),
            reference_id: reference_id.map(|s| s.to_string()),
            created_at: chrono::Utc::now().to_rfc3339(),
            reason: reason.to_string(),
            extra: serde_json::Value::Null,
        };

        // Bound-check before append
        if let Ok(count) = self.repo.count_social_audit(connector_id) {
            if count >= DEFAULT_AUDIT_MAX_ENTRIES as u64 {
                if let Err(e) = self.repo.trim_social_audit(
                    connector_id,
                    count.saturating_sub(DEFAULT_AUDIT_MAX_ENTRIES as u64 - 1) as usize,
                ) {
                    tracing::warn!("Failed to trim social audit for {connector_id}: {e}");
                }
            }
        }

        if let Err(e) = self.repo.save_social_audit_entry(&entry) {
            tracing::warn!("Failed to persist social audit entry: {e}");
        }
    }
}
