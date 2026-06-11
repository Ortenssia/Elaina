use crate::interface::command::AppCommand;
use crate::{AppError, Result};

impl super::super::AppRuntime {
    pub(super) fn dispatch_diagnostics_read(
        &self,
        scope: &str,
        _command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match scope {
            "readiness_gate" => Some(self.v1_readiness_gate()),
            "diagnostics_bundle" => Some(self.diagnostics_bundle()),
            "proactive_os" => Some(self.proactive_os_snapshot()),
            _ => None,
        }
    }

    pub(super) async fn dispatch_diagnostics_write(
        &self,
        action: &str,
        _command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match action {
            "grant_security_capability" => {
                let source = super::super::helpers::payload_str(_command, "source").ok()?;
                let target = super::super::helpers::payload_str(_command, "target").ok()?;
                let reason = _command
                    .payload
                    .get("reason")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("User granted plugin capability access");
                let kind = super::super::helpers::payload_command_kind(_command, "kind").ok()?;
                let scope_json = _command
                    .payload
                    .get("scope_json")
                    .or_else(|| _command.payload.get("scope"))
                    .cloned()
                    .unwrap_or_else(|| serde_json::json!({}));
                let expires_at = _command
                    .payload
                    .get("expires_at")
                    .and_then(serde_json::Value::as_str);
                let grant = self
                    .repo
                    .upsert_security_grant(
                        source,
                        target,
                        kind.as_ref(),
                        reason,
                        &scope_json,
                        expires_at,
                        &_command.source,
                    )
                    .ok()?;
                Some(serde_json::to_value(grant).map_err(AppError::from))
            }
            "revoke_security_capability" => {
                let source = super::super::helpers::payload_str(_command, "source").ok()?;
                let target = super::super::helpers::payload_str(_command, "target").ok()?;
                let kind = super::super::helpers::payload_command_kind(_command, "kind").ok()?;
                self.repo
                    .revoke_security_grant(source, target, kind.as_ref())
                    .ok()?;
                Some(Ok(
                    serde_json::json!({ "success": true, "source": source, "target": target }),
                ))
            }
            "write_diagnostics_bundle" => {
                let bundle = self.build_diagnostics_bundle_value().ok()?;
                Some(
                    serde_json::to_value(
                        crate::ops::diagnostics::write_diagnostics_bundle(bundle).ok()?,
                    )
                    .map_err(AppError::from),
                )
            }
            _ => None,
        }
    }
}
