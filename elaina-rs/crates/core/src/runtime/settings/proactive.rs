//! Proactive companion settings: scoped visual-roast grant and the
//! runtime-governed proactive desktop-capture dispatch entry point.
//!
//! Design intent (see
//! `Docs/archive/PROACTIVE_PERCEPTION_AND_TOPIC_RESEARCH_PLAN.md`):
//!
//! - The visual-roast checkbox is the *only* grant control. There is no
//!   duplicate boolean in `CompanionConfig` that could drift from the
//!   security grant ledger.
//! - The grant is scoped to a dedicated principal
//!   (`companion.proactive_visual_roast`) targeting only
//!   `capability.desktop_capture`, and only when the nested capture
//!   command payload carries `origin: proactive_visual_roast`. It must
//!   never authorize generic agent, plugin, manual-camera, file-read, or
//!   arbitrary desktop-capture authority.
//! - Automatic capture always dispatches through the dedicated entry
//!   point below, which builds the nested command with the fixed source
//!   and origin. The frontend never gains a general-purpose
//!   source-spoofing API.
//!
//! `capability.desktop_capture` remains `agent_usable: false`; the model
//! can never decide to take a screenshot by itself.

use crate::interface::command::{AppCommand, CommandKind, CommandResult};
use crate::interface::new_protocol_id;
use crate::Result;

use super::super::helpers::payload_bool;

/// The dedicated proactive visual-roast principal. Only this source may
/// be authorized by the scoped grant to capture the desktop.
pub const PROACTIVE_VISUAL_ROAST_SOURCE: &str = "companion.proactive_visual_roast";

/// The desktop-capture capability targeted by the scoped grant.
pub const DESKTOP_CAPTURE_TARGET: &str = "capability.desktop_capture";

/// The payload origin tag that the nested capture command must carry for
/// the scoped grant to match. This is the `payload_equals` scope key.
pub const PROACTIVE_VISUAL_ROAST_ORIGIN: &str = "proactive_visual_roast";

impl super::super::AppRuntime {
    /// Build the scoped `SecurityGrant` scope JSON for the proactive
    /// visual-roast desktop-capture grant.
    ///
    /// The scope requires the nested capture command to carry
    /// `origin == proactive_visual_roast`, so the same grant cannot
    /// authorize any other desktop-capture caller even if it impersonates
    /// the principal.
    fn proactive_visual_roast_grant_scope() -> serde_json::Value {
        serde_json::json!({
            "payload_equals": {
                "origin": PROACTIVE_VISUAL_ROAST_ORIGIN
            }
        })
    }

    /// Upsert or revoke the scoped proactive visual-roast desktop-capture
    /// grant.
    ///
    /// When `enabled` is true the grant is upserted (idempotent); when
    /// false it is revoked immediately so the next automatic capture is
    /// denied without a restart. Returns the resolved active state so the
    /// caller (settings write handler) can echo it back to the UI.
    pub fn set_proactive_visual_roast_grant(&self, enabled: bool) -> Result<bool> {
        if enabled {
            self.repo.upsert_security_grant(
                PROACTIVE_VISUAL_ROAST_SOURCE,
                DESKTOP_CAPTURE_TARGET,
                Some(&CommandKind::DesktopCapture),
                "User granted proactive visual-roast desktop capture",
                &Self::proactive_visual_roast_grant_scope(),
                None,
                "ui.frontend",
            )?;
            Ok(true)
        } else {
            self.repo.revoke_security_grant(
                PROACTIVE_VISUAL_ROAST_SOURCE,
                DESKTOP_CAPTURE_TARGET,
                Some(&CommandKind::DesktopCapture),
            )?;
            Ok(false)
        }
    }

    /// Reflect the active scoped grant state. Returns `true` only when a
    /// non-expired matching grant exists; this is the single source of
    /// truth for the visual-roast checkbox.
    pub fn proactive_visual_roast_grant_active(&self) -> bool {
        // get_security_grant_candidates already filters by source, target,
        // allowed = 1, matching kind, and non-expiry, so any returned row
        // is a live matching authorization. Fail closed on ledger errors.
        match self.repo.get_security_grant_candidates(
            PROACTIVE_VISUAL_ROAST_SOURCE,
            DESKTOP_CAPTURE_TARGET,
            &CommandKind::DesktopCapture,
        ) {
            Ok(grants) => grants.iter().any(|grant| grant.allowed),
            Err(error) => {
                tracing::warn!("Failed to read proactive visual-roast grant state: {error}");
                false
            }
        }
    }

    /// Dedicated runtime-governed proactive desktop-capture dispatch.
    ///
    /// Builds a nested `DesktopCapture` command carrying the fixed
    /// `companion.proactive_visual_roast` source and the
    /// `proactive_visual_roast` origin tag, then dispatches it through
    /// the normal runtime path so the security guard, capability
    /// metadata policy, scoped grant lookup, and audit log all apply.
    ///
    /// Callers cannot choose the source or origin; both are fixed here.
    pub async fn dispatch_proactive_visual_roast_capture(&self) -> Result<CommandResult> {
        if !self.current_runtime_config().vision_primary.is_enabled() {
            return Err(crate::AppError::Config(
                "视觉观测未启用，请在魔力回路中选择模型并保存。".into(),
            ));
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
        let nested = AppCommand::new(
            new_protocol_id("cmd"),
            PROACTIVE_VISUAL_ROAST_SOURCE,
            DESKTOP_CAPTURE_TARGET,
            CommandKind::DesktopCapture,
        )
        .with_payload(serde_json::json!({
            "origin": PROACTIVE_VISUAL_ROAST_ORIGIN,
            // Mark the capture as automatic/proactive for audit clarity.
            // Vision analysis is deliberately separate: this entry point
            // only captures and returns the path.
            "automatic": true,
        }));
        self.dispatch(nested).await
    }

    /// Tier 2 Gated Glance: on-demand desktop capture gated by PrivacyGuard (close_eyes /
    /// sensitive window fail-closed) AND the existing scoped `SecurityGrant` (`agent_usable: false`).
    /// Temporary screenshots are immediately eligible for cache-scoped deletion via `cleanup_capture`.
    pub async fn dispatch_gated_glance(&self) -> Result<CommandResult> {
        if let Ok(hub) = self.perception.lock() {
            if hub.privacy.close_eyes {
                return Err(crate::AppError::PermissionDenied(
                    "已开启闭眼回避模式，不会截取桌面画面。".into(),
                ));
            }
            if hub
                .stream
                .latest_signal()
                .is_some_and(|sig| sig.privacy_redacted)
            {
                return Err(crate::AppError::PermissionDenied(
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

    /// Settings-write handler for the proactive visual-roast grant toggle
    /// and the governed proactive-capture dispatch surface.
    pub(super) async fn dispatch_proactive_write(
        &self,
        action: &str,
        command: &AppCommand,
    ) -> Option<Result<serde_json::Value>> {
        match action {
            "set_proactive_visual_roast_grant" => {
                let enabled = payload_bool(command, "enabled");
                Some(
                    self.set_proactive_visual_roast_grant(enabled)
                        .map(|resolved| {
                            serde_json::json!({
                                "success": true,
                                "source": PROACTIVE_VISUAL_ROAST_SOURCE,
                                "target": DESKTOP_CAPTURE_TARGET,
                                "origin": PROACTIVE_VISUAL_ROAST_ORIGIN,
                                "granted": resolved,
                            })
                        }),
                )
            }
            "dispatch_proactive_visual_roast_capture" => {
                // Governed proactive desktop capture. The dedicated entry
                // point fixes the source/origin; the nested command
                // dispatches through the normal security path so the
                // scoped grant must be active.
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
                // Safe cache-scoped capture cleanup. Only paths that
                // resolve under `.cache/elaina-rs/captures/` are removed.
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
