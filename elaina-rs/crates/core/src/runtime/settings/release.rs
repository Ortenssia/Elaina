use crate::interface::command::AppCommand;
use crate::ops::release_gate::v3_transition_framework;
use crate::ops::lumos_release::lumos_release_manifest;
use crate::ops::v3_release::write_v3_release_evidence;
use crate::ops::v4_release::write_v4_release_evidence;
use crate::{AppError, Result};

impl super::super::AppRuntime {
    pub(super) fn dispatch_release_read(
        &self,
        scope: &str,
        _command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match scope {
            "v3_release_gate" => Some(self.v3_release_gate_snapshot()),
            "v4_release_gate" => Some(self.v4_release_gate_snapshot()),
            "lumos_release_manifest" => Some(Ok(lumos_release_manifest())),
            "v3_transition_framework" => {
                Some(serde_json::to_value(v3_transition_framework()).map_err(AppError::from))
            }
            _ => None,
        }
    }

    pub(super) async fn dispatch_release_write(
        &self,
        action: &str,
        _command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match action {
            "write_v3_release_evidence" => {
                let snapshot = self.build_v3_release_gate_snapshot().ok()?;
                Some(
                    serde_json::to_value(write_v3_release_evidence(snapshot).ok()?)
                        .map_err(AppError::from),
                )
            }
            "write_v4_release_evidence" => {
                let snapshot = self.build_v4_release_gate_snapshot().ok()?;
                Some(
                    serde_json::to_value(write_v4_release_evidence(snapshot).ok()?)
                        .map_err(AppError::from),
                )
            }
            _ => None,
        }
    }
}
