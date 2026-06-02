//! Settings read scope dispatch for social account agent.
//! Scopes: social_accounts, social_account, social_account_inbox,
//!         social_account_drafts, social_account_audit

use crate::interface::command::AppCommand;
use crate::interface::social_account::{
    SocialAuditEntry, SocialInboundEvent, SocialOutboundDraft,
};
use crate::{AppError, Result};

use super::super::helpers::payload_str;

impl super::super::AppRuntime {
    pub(super) fn dispatch_social_account_read(
        &self,
        scope: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match scope {
            "social_accounts" => Some(self.read_social_accounts()),
            "social_account" => {
                let connector_id = payload_str(command, "connector_id").ok()?;
                Some(self.read_social_account_status(connector_id))
            }
            "social_account_inbox" => {
                let connector_id = payload_str(command, "connector_id").ok()?;
                Some(self.read_social_account_inbox(connector_id))
            }
            "social_account_drafts" => {
                let connector_id = payload_str(command, "connector_id").ok()?;
                Some(self.read_social_account_drafts(connector_id))
            }
            "social_account_audit" => {
                let connector_id = payload_str(command, "connector_id").ok()?;
                Some(self.read_social_account_audit(connector_id))
            }
            _ => None,
        }
    }

    /// List all configured social account connectors with their status.
    fn read_social_accounts(&self) -> Result<serde_json::Value> {
        // For now, read from repo. In the future, connectors may be
        // discovered from config or a connector registry.
        let accounts = self.repo.list_social_connector_ids().unwrap_or_default();
        let statuses: Vec<serde_json::Value> = accounts
            .iter()
            .filter_map(|id| {
                self.repo
                    .get_social_connector_status(id)
                    .ok()
                    .flatten()
                    .map(|s| {
                        serde_json::json!({
                            "connector_id": s.connector_id,
                            "platform": s.platform,
                            "running": s.running,
                            "enabled": s.enabled,
                            "last_connected_at": s.last_connected_at,
                            "last_event_at": s.last_event_at,
                            "events_received": s.events_received,
                            "commands_dispatched": s.commands_dispatched,
                            "outbound_sent": s.outbound_sent,
                            "error": s.error,
                        })
                    })
            })
            .collect();
        Ok(serde_json::json!({ "accounts": statuses }))
    }

    /// Read status for a single connector.
    fn read_social_account_status(&self, connector_id: &str) -> Result<serde_json::Value> {
        match self.repo.get_social_connector_status(connector_id)? {
            Some(status) => Ok(serde_json::to_value(status).map_err(AppError::from)?),
            None => Err(AppError::NotFound(format!(
                "Social connector '{connector_id}' not found"
            ))),
        }
    }

    /// Read bounded inbox for a connector.
    fn read_social_account_inbox(&self, connector_id: &str) -> Result<serde_json::Value> {
        let events: Vec<SocialInboundEvent> =
            self.repo.list_social_inbox(connector_id).unwrap_or_default();
        Ok(serde_json::to_value(events).map_err(AppError::from)?)
    }

    /// Read drafts for a connector.
    fn read_social_account_drafts(&self, connector_id: &str) -> Result<serde_json::Value> {
        let drafts: Vec<SocialOutboundDraft> =
            self.repo.list_social_drafts(connector_id).unwrap_or_default();
        Ok(serde_json::to_value(drafts).map_err(AppError::from)?)
    }

    /// Read audit trail for a connector.
    fn read_social_account_audit(&self, connector_id: &str) -> Result<serde_json::Value> {
        let entries: Vec<SocialAuditEntry> =
            self.repo.list_social_audit(connector_id).unwrap_or_default();
        Ok(serde_json::to_value(entries).map_err(AppError::from)?)
    }
}
