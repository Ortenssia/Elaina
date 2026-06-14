//! Bounded vision follow-up kind.
//!
//! Step 3 of
//! `Docs/programs/PROACTIVE_PERCEPTION_AND_TOPIC_RESEARCH_PLAN.md`
//! requires that manual desktop vision and proactive roast cannot consume
//! each other's result. This is enforced by a *bounded* enum carried
//! through the vision request and echoed back on the terminal event.
//!
//! The follow-up kind is never an arbitrary frontend-supplied string: it
//! is one of two typed variants, and the terminal event echoes the same
//! variant plus enough capture identity (the cache-scoped path) for safe
//! cleanup. It must never echo or execute an arbitrary follow-up prompt.

use serde::{Deserialize, Serialize};

/// Why a vision analysis was requested. Drives follow-up routing so the
/// manual "respond to the image you just saw" prompt and the proactive
/// "ground the roast in this summary" prompt never cross.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VisionFollowUpKind {
    /// A user-initiated desktop-vision analysis. Existing generic visual
    /// follow-up behavior applies.
    ManualVision,
    /// A proactive timed-roast visual analysis. The summary must route to
    /// the roast-specific follow-up prompt, not the generic image prompt.
    ProactiveRoast,
}

impl VisionFollowUpKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            VisionFollowUpKind::ManualVision => "manual_vision",
            VisionFollowUpKind::ProactiveRoast => "proactive_roast",
        }
    }

    /// Parse a follow-up kind from its snake_case wire form. Unknown
    /// values resolve to `ManualVision` so a malformed caller never
    /// silently routes a manual result into a proactive-roast follow-up.
    pub fn from_wire(value: &str) -> Self {
        match value {
            "proactive_roast" => VisionFollowUpKind::ProactiveRoast,
            _ => VisionFollowUpKind::ManualVision,
        }
    }

    /// Default for legacy/untagged vision callers (manual behavior).
    pub fn default_manual() -> Self {
        VisionFollowUpKind::ManualVision
    }
}

impl Default for VisionFollowUpKind {
    fn default() -> Self {
        Self::default_manual()
    }
}

/// Typed context attached to a vision analysis request so its terminal
/// event can be correlated and safely cleaned up.
///
/// `capture_path` is echoed only so the frontend can schedule
/// cache-scoped cleanup; it is never re-executed and never reaches the
/// model-facing prompt as a raw path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisionRequestContext {
    pub follow_up_kind: VisionFollowUpKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capture_path: Option<String>,
}

impl VisionRequestContext {
    /// A manual-vision context with no ephemeral capture to clean up.
    pub fn manual() -> Self {
        Self {
            follow_up_kind: VisionFollowUpKind::ManualVision,
            capture_path: None,
        }
    }

    /// A proactive-roast context carrying the cache-scoped capture path
    /// produced by the dedicated proactive-capture dispatch.
    pub fn proactive_roast(capture_path: impl Into<String>) -> Self {
        Self {
            follow_up_kind: VisionFollowUpKind::ProactiveRoast,
            capture_path: Some(capture_path.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follow_up_kind_round_trips_through_wire() {
        for kind in [
            VisionFollowUpKind::ManualVision,
            VisionFollowUpKind::ProactiveRoast,
        ] {
            let s = serde_json::to_string(&kind).unwrap();
            let back: VisionFollowUpKind = serde_json::from_str(&s).unwrap();
            assert_eq!(kind, back);
            assert_eq!(VisionFollowUpKind::from_wire(kind.as_str()), kind);
        }
    }

    #[test]
    fn unknown_follow_up_kind_resolves_to_manual() {
        // Fail-safe: an unknown wire value must never route to a
        // proactive-roast follow-up.
        assert_eq!(
            VisionFollowUpKind::from_wire("totally_open"),
            VisionFollowUpKind::ManualVision
        );
        assert_eq!(
            VisionFollowUpKind::default(),
            VisionFollowUpKind::ManualVision
        );
    }

    #[test]
    fn request_context_round_trips_with_capture_path() {
        let ctx = VisionRequestContext::proactive_roast(".cache/elaina-rs/captures/desktop_x.png");
        let json = serde_json::to_string(&ctx).unwrap();
        let back: VisionRequestContext = serde_json::from_str(&json).unwrap();
        assert_eq!(ctx, back);
        assert_eq!(
            back.follow_up_kind,
            VisionFollowUpKind::ProactiveRoast
        );
        assert_eq!(
            back.capture_path.as_deref(),
            Some(".cache/elaina-rs/captures/desktop_x.png")
        );
    }

    #[test]
    fn manual_request_context_has_no_capture_path() {
        let ctx = VisionRequestContext::manual();
        assert_eq!(ctx.follow_up_kind, VisionFollowUpKind::ManualVision);
        assert!(ctx.capture_path.is_none());
    }

    #[test]
    fn proactive_and_manual_contexts_are_distinguishable() {
        // Manual vision and proactive roast must produce different kinds
        // so their results cannot be mis-routed.
        let manual = VisionRequestContext::manual();
        let roast = VisionRequestContext::proactive_roast("x.png");
        assert_ne!(
            manual.follow_up_kind,
            roast.follow_up_kind
        );
    }
}
