//! SQLite implementation of SocialAccountLedger.
//! Uses JSON columns for flexible schema on event/draft/policy storage.

use rusqlite::params;
use rusqlite::OptionalExtension;

use crate::infra::database::social_account_ledger::SocialAccountLedger;
use crate::infra::database::sqlite_memory::SQLiteMemoryRepository;
use crate::interface::social_account::{
    ConnectorPolicy, ConnectorStatus, SocialAuditEntry, SocialInboundEvent, SocialOutboundDraft,
};
use crate::Result;

impl SocialAccountLedger for SQLiteMemoryRepository {
    // ── Connector policy ────────────────────────────────────────────

    fn save_social_connector_policy(&self, policy: &ConnectorPolicy) -> Result<()> {
        let conn = self.lock_conn();
        let json = serde_json::to_string(policy)?;
        conn.execute(
            "INSERT INTO social_connector_policy (connector_id, platform, policy_json, updated_at)
             VALUES (?1, ?2, ?3, datetime('now'))
             ON CONFLICT(connector_id) DO UPDATE SET
               platform = excluded.platform,
               policy_json = excluded.policy_json,
               updated_at = datetime('now')",
            params![policy.connector_id, policy.platform, json],
        )?;
        Ok(())
    }

    fn get_social_connector_policy(&self, connector_id: &str) -> Result<Option<ConnectorPolicy>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT policy_json FROM social_connector_policy WHERE connector_id = ?1",
        )?;
        let result: Option<String> = stmt
            .query_row(params![connector_id], |row| row.get(0))
            .optional()?;
        match result {
            Some(json) => Ok(Some(serde_json::from_str(&json)?)),
            None => Ok(None),
        }
    }

    fn list_social_connector_ids(&self) -> Result<Vec<String>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare("SELECT connector_id FROM social_connector_policy")?;
        let ids: Vec<String> = stmt
            .query_map([], |row| row.get(0))?
            .filter_map(|r| match r {
                Ok(id) => Some(id),
                Err(e) => {
                    tracing::warn!("Failed to read social connector id: {e}");
                    None
                }
            })
            .collect();
        Ok(ids)
    }

    // ── Connector status ────────────────────────────────────────────

    fn save_social_connector_status(&self, status: &ConnectorStatus) -> Result<()> {
        let conn = self.lock_conn();
        let json = serde_json::to_string(status)?;
        conn.execute(
            "INSERT INTO social_connector_status (connector_id, platform, status_json, updated_at)
             VALUES (?1, ?2, ?3, datetime('now'))
             ON CONFLICT(connector_id) DO UPDATE SET
               platform = excluded.platform,
               status_json = excluded.status_json,
               updated_at = datetime('now')",
            params![status.connector_id, status.platform, json],
        )?;
        Ok(())
    }

    fn get_social_connector_status(&self, connector_id: &str) -> Result<Option<ConnectorStatus>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT status_json FROM social_connector_status WHERE connector_id = ?1",
        )?;
        let result: Option<String> = stmt
            .query_row(params![connector_id], |row| row.get(0))
            .optional()?;
        match result {
            Some(json) => Ok(Some(serde_json::from_str(&json)?)),
            None => Ok(None),
        }
    }

    fn delete_social_connector(&self, connector_id: &str) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute(
            "DELETE FROM social_connector_policy WHERE connector_id = ?1",
            params![connector_id],
        )?;
        conn.execute(
            "DELETE FROM social_connector_status WHERE connector_id = ?1",
            params![connector_id],
        )?;
        Ok(())
    }

    // ── Inbox events ────────────────────────────────────────────────

    fn save_social_inbox_event(&self, event: &SocialInboundEvent) -> Result<()> {
        let conn = self.lock_conn();
        let json = serde_json::to_string(event)?;
        conn.execute(
            "INSERT INTO social_inbox (event_id, connector_id, platform, conversation_id, sender_id, event_json, received_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                event.event_id,
                event.connector_id,
                event.platform,
                event.conversation_id,
                event.sender_id,
                json,
                event.received_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    fn list_social_inbox(&self, connector_id: &str) -> Result<Vec<SocialInboundEvent>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT event_json FROM social_inbox
             WHERE connector_id = ?1
             ORDER BY received_at DESC
             LIMIT 200",
        )?;
        let events: Vec<SocialInboundEvent> = stmt
            .query_map(params![connector_id], |row| {
                let json: String = row.get(0)?;
                Ok(json)
            })?
            .filter_map(|r| match r {
                Ok(json) => match serde_json::from_str(&json) {
                    Ok(event) => Some(event),
                    Err(e) => {
                        tracing::warn!("Failed to deserialize social inbox event: {e}");
                        None
                    }
                },
                Err(e) => {
                    tracing::warn!("Failed to read social inbox row: {e}");
                    None
                }
            })
            .collect();
        Ok(events)
    }

    fn count_social_inbox(&self, connector_id: &str) -> Result<u64> {
        let conn = self.lock_conn();
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM social_inbox WHERE connector_id = ?1",
            params![connector_id],
            |row| row.get(0),
        )?;
        Ok(count as u64)
    }

    fn trim_social_inbox(&self, connector_id: &str, remove_count: usize) -> Result<usize> {
        let conn = self.lock_conn();
        let deleted = conn.execute(
            "DELETE FROM social_inbox WHERE event_id IN (
                SELECT event_id FROM social_inbox
                WHERE connector_id = ?1
                ORDER BY received_at ASC
                LIMIT ?2
            )",
            params![connector_id, remove_count as i64],
        )?;
        Ok(deleted)
    }

    fn purge_social_inbox(&self, connector_id: &str) -> Result<usize> {
        let conn = self.lock_conn();
        let deleted = conn.execute(
            "DELETE FROM social_inbox WHERE connector_id = ?1",
            params![connector_id],
        )?;
        Ok(deleted)
    }

    // ── Outbound drafts ─────────────────────────────────────────────

    fn save_social_draft(&self, draft: &SocialOutboundDraft) -> Result<()> {
        let conn = self.lock_conn();
        let json = serde_json::to_string(draft)?;
        conn.execute(
            "INSERT INTO social_drafts (draft_id, connector_id, platform, conversation_id, draft_json, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, datetime('now'))
             ON CONFLICT(draft_id) DO UPDATE SET
               connector_id = excluded.connector_id,
               platform = excluded.platform,
               conversation_id = excluded.conversation_id,
               draft_json = excluded.draft_json",
            params![
                draft.draft_id,
                draft.connector_id,
                draft.platform,
                draft.conversation_id,
                json,
            ],
        )?;
        Ok(())
    }

    fn get_social_draft(&self, draft_id: &str) -> Result<Option<SocialOutboundDraft>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT draft_json FROM social_drafts WHERE draft_id = ?1",
        )?;
        let result: Option<String> = stmt
            .query_row(params![draft_id], |row| row.get(0))
            .optional()?;
        match result {
            Some(json) => Ok(Some(serde_json::from_str(&json)?)),
            None => Ok(None),
        }
    }

    fn list_social_drafts(&self, connector_id: &str) -> Result<Vec<SocialOutboundDraft>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT draft_json FROM social_drafts
             WHERE connector_id = ?1
             ORDER BY created_at DESC
             LIMIT 200",
        )?;
        let drafts: Vec<SocialOutboundDraft> = stmt
            .query_map(params![connector_id], |row| {
                let json: String = row.get(0)?;
                Ok(json)
            })?
            .filter_map(|r| match r {
                Ok(json) => match serde_json::from_str(&json) {
                    Ok(draft) => Some(draft),
                    Err(e) => {
                        tracing::warn!("Failed to deserialize social draft: {e}");
                        None
                    }
                },
                Err(e) => {
                    tracing::warn!("Failed to read social draft row: {e}");
                    None
                }
            })
            .collect();
        Ok(drafts)
    }

    fn count_social_drafts(&self, connector_id: &str) -> Result<u64> {
        let conn = self.lock_conn();
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM social_drafts WHERE connector_id = ?1",
            params![connector_id],
            |row| row.get(0),
        )?;
        Ok(count as u64)
    }

    fn purge_social_drafts(&self, connector_id: &str) -> Result<usize> {
        let conn = self.lock_conn();
        let deleted = conn.execute(
            "DELETE FROM social_drafts WHERE connector_id = ?1",
            params![connector_id],
        )?;
        Ok(deleted)
    }

    // ── Audit trail ─────────────────────────────────────────────────

    fn save_social_audit_entry(&self, entry: &SocialAuditEntry) -> Result<()> {
        let conn = self.lock_conn();
        let json = serde_json::to_string(entry)?;
        conn.execute(
            "INSERT INTO social_audit (audit_id, connector_id, platform, entry_json, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                entry.audit_id,
                entry.connector_id,
                entry.platform,
                json,
                entry.created_at,
            ],
        )?;
        Ok(())
    }

    fn list_social_audit(&self, connector_id: &str) -> Result<Vec<SocialAuditEntry>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT entry_json FROM social_audit
             WHERE connector_id = ?1
             ORDER BY created_at DESC
             LIMIT 500",
        )?;
        let entries: Vec<SocialAuditEntry> = stmt
            .query_map(params![connector_id], |row| {
                let json: String = row.get(0)?;
                Ok(json)
            })?
            .filter_map(|r| match r {
                Ok(json) => match serde_json::from_str(&json) {
                    Ok(entry) => Some(entry),
                    Err(e) => {
                        tracing::warn!("Failed to deserialize social audit entry: {e}");
                        None
                    }
                },
                Err(e) => {
                    tracing::warn!("Failed to read social audit row: {e}");
                    None
                }
            })
            .collect();
        Ok(entries)
    }

    fn count_social_audit(&self, connector_id: &str) -> Result<u64> {
        let conn = self.lock_conn();
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM social_audit WHERE connector_id = ?1",
            params![connector_id],
            |row| row.get(0),
        )?;
        Ok(count as u64)
    }

    fn trim_social_audit(&self, connector_id: &str, remove_count: usize) -> Result<usize> {
        let conn = self.lock_conn();
        let deleted = conn.execute(
            "DELETE FROM social_audit WHERE audit_id IN (
                SELECT audit_id FROM social_audit
                WHERE connector_id = ?1
                ORDER BY created_at ASC
                LIMIT ?2
            )",
            params![connector_id, remove_count as i64],
        )?;
        Ok(deleted)
    }

    fn purge_social_audit(&self, connector_id: &str) -> Result<usize> {
        let conn = self.lock_conn();
        let deleted = conn.execute(
            "DELETE FROM social_audit WHERE connector_id = ?1",
            params![connector_id],
        )?;
        Ok(deleted)
    }
}
