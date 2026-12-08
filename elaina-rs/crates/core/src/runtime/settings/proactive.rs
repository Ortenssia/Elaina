//! Proactive companion settings: persisted visual-roast opt-in and the
//! runtime-governed proactive desktop-capture dispatch entry point.
//!
//! `capability.desktop_capture` remains `agent_usable: false`; the model
//! can never decide to take a screenshot by itself, and proactive capture
//! fails closed unless `companion.proactive_visual_roast_granted` is true.

use crate::infra::loader::config::{runtime_config_write_lock, save_runtime_config_vfs};
use crate::interface::command::{AppCommand, CommandKind, CommandResult};
use crate::interface::{new_protocol_id, ProtocolError};
use crate::{AppError, Result};

use super::super::helpers::payload_bool;

pub const PROACTIVE_VISUAL_ROAST_SOURCE: &str = "companion.proactive_visual_roast";
pub const DESKTOP_CAPTURE_TARGET: &str = "capability.desktop_capture";
pub const PROACTIVE_VISUAL_ROAST_ORIGIN: &str = "proactive_visual_roast";

impl super::super::AppRuntime {
    /// Update the in-memory proactive visual-roast opt-in flag.
    pub fn set_proactive_visual_roast_grant(&self, enabled: bool) -> Result<bool> {
        let mut config = self.current_runtime_config();
        config.companion.proactive_visual_roast_granted = enabled;
        self.publish_runtime_config(config);
        Ok(enabled)
    }

    /// Fail-closed check for whether proactive desktop capture is enabled.
    pub fn proactive_visual_roast_grant_active(&self) -> bool {
        self.current_runtime_config()
            .companion
            .proactive_visual_roast_granted
    }

    /// Dedicated runtime-governed proactive desktop-capture dispatch.
    pub async fn dispatch_proactive_visual_roast_capture(&self) -> Result<CommandResult> {
        if !self.current_runtime_config().vision_primary.is_enabled() {
            return Err(AppError::Config(
                "视觉观测未启用，请在魔力回路中选择模型并保存。".into(),
            ));
        }
        let nested = AppCommand::new(
            new_protocol_id("cmd"),
            PROACTIVE_VISUAL_ROAST_SOURCE,
            DESKTOP_CAPTURE_TARGET,
            CommandKind::DesktopCapture,
        )
        .with_payload(serde_json::json!({
            "origin": PROACTIVE_VISUAL_ROAST_ORIGIN,
            "automatic": true,
        }));
        if !self.proactive_visual_roast_grant_active() {
            let error = AppError::PermissionDenied(
                "定时视觉围观未开启桌面观察授权，已跳过桌面截取。".into(),
            );
            return Ok(CommandResult::failed(&nested, ProtocolError::from(&error)));
        }
        let (removed, skipped) =
            crate::service::media::cleanup_stale_captures(std::time::Duration::from_secs(600));
        if removed > 0 || skipped > 0 {
            tracing::debug!(
                removed,
                skipped,
                "Proactive capture crash-recovery cleanup completed"
            );
        }
        self.dispatch(nested).await
    }

    /// Tier 2 Gated Glance: on-demand desktop capture gated by PrivacyGuard (close_eyes /
    /// sensitive window fail-closed) AND the proactive visual-roast opt-in flag.
    pub async fn dispatch_gated_glance(&self) -> Result<CommandResult> {
        if let Ok(hub) = self.perception.lock() {
            if hub.privacy.close_eyes {
                return Err(AppError::PermissionDenied(
                    "已开启闭眼回避模式，不会截取桌面画面。".into(),
                ));
            }
            if hub
                .stream
                .latest_signal()
                .is_some_and(|sig| sig.privacy_redacted)
            {
                return Err(AppError::PermissionDenied(
                    "当前前台窗口位于隐私黑名单中，已跳过画面截取。".into(),
                ));
            }
        }
        self.dispatch_proactive_visual_roast_capture().await
    }

    /// Settings-read handler for proactive visual-roast state.
    pub(super) fn dispatch_proactive_read(&self, scope: &str) -> Option<Result<serde_json::Value>> {
        match scope {
            "proactive_visual_roast_grant" => Some(Ok(serde_json::json!({
                "source": PROACTIVE_VISUAL_ROAST_SOURCE,
                "target": DESKTOP_CAPTURE_TARGET,
                "origin": PROACTIVE_VISUAL_ROAST_ORIGIN,
                "granted": self.proactive_visual_roast_grant_active(),
            }))),
            _ => None,
        }
    }

    /// Settings-write handler for the proactive visual-roast opt-in toggle
    /// and the governed proactive-capture dispatch surface.
    pub(super) async fn dispatch_proactive_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match action {
            "set_proactive_visual_roast_grant" => {
                let enabled = payload_bool(command, "enabled");
                let _config_write = runtime_config_write_lock().lock().await;
                let resolved = match self.set_proactive_visual_roast_grant(enabled) {
                    Ok(value) => value,
                    Err(error) => return Some(Err(error)),
                };
                let config = self.current_runtime_config();
                if let Err(error) = save_runtime_config_vfs(&self.vfs_mount, &config).await {
                    if !matches!(error, AppError::NotFound(_)) {
                        tracing::warn!(
                            "Failed to persist proactive_visual_roast_granted to config: {error}"
                        );
                    }
                }
                Some(Ok(serde_json::json!({
                    "success": true,
                    "source": PROACTIVE_VISUAL_ROAST_SOURCE,
                    "target": DESKTOP_CAPTURE_TARGET,
                    "origin": PROACTIVE_VISUAL_ROAST_ORIGIN,
                    "granted": resolved,
                })))
            }
            "dispatch_proactive_visual_roast_capture" => {
                let result = self.dispatch_proactive_visual_roast_capture().await;
                Some(result.map(|cr| {
                    serde_json::json!({
                        "ok": cr.ok,
                        "status": format!("{:?}", cr.status),
                        "payload": cr.payload,
                        "origin": PROACTIVE_VISUAL_ROAST_ORIGIN,
                    })
                }))
            }
            "dispatch_gated_glance" => {
                let result = self.dispatch_gated_glance().await;
                Some(result.map(|cr| {
                    serde_json::json!({
                        "ok": cr.ok,
                        "status": format!("{:?}", cr.status),
                        "payload": cr.payload,
                        "origin": PROACTIVE_VISUAL_ROAST_ORIGIN,
                        "gatedGlance": true,
                    })
                }))
            }
            "cleanup_capture" => {
                let path = super::super::helpers::payload_str(command, "path");
                Some(match path {
                    Ok(path) => crate::service::media::cleanup_capture(path)
                        .map(|()| serde_json::json!({ "success": true, "path": path })),
                    Err(error) => Err(error),
                })
            }
            _ => None,
        }
    }
}
