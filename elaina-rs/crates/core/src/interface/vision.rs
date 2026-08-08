use serde::{Deserialize, Serialize};

/// Why a vision analysis was requested. This bounded wire value prevents
/// manual and proactive results from consuming each other's follow-up path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VisionFollowUpKind {
    ManualVision,
    ProactiveRoast,
}

impl VisionFollowUpKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::ManualVision => "manual_vision",
            Self::ProactiveRoast => "proactive_roast",
        }
    }

    pub fn from_wire(value: &str) -> Self {
        match value {
            "proactive_roast" => Self::ProactiveRoast,
            _ => Self::ManualVision,
        }
    }

    pub fn default_manual() -> Self {
        Self::ManualVision
    }
}

impl Default for VisionFollowUpKind {
    fn default() -> Self {
        Self::default_manual()
    }
}

/// Correlation data echoed by vision completion events. `capture_path` is
/// cleanup metadata only and must never be executed or injected as a prompt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisionRequestContext {
    pub follow_up_kind: VisionFollowUpKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capture_path: Option<String>,
}

impl VisionRequestContext {
    pub fn manual() -> Self {
        Self {
            follow_up_kind: VisionFollowUpKind::ManualVision,
            capture_path: None,
        }
    }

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
    fn vision_follow_up_round_trips_and_unknown_values_fail_safe() {
        for kind in [
            VisionFollowUpKind::ManualVision,
            VisionFollowUpKind::ProactiveRoast,
        ] {
            let encoded = serde_json::to_string(&kind).unwrap();
            let decoded: VisionFollowUpKind = serde_json::from_str(&encoded).unwrap();
            assert_eq!(kind, decoded);
            assert_eq!(VisionFollowUpKind::from_wire(kind.as_str()), kind);
        }
        assert_eq!(
            VisionFollowUpKind::from_wire("unknown"),
            VisionFollowUpKind::ManualVision
        );
    }

    #[test]
    fn vision_follow_up_context_preserves_capture_identity() {
        let context = VisionRequestContext::proactive_roast("capture.png");
        let encoded = serde_json::to_string(&context).unwrap();
        let decoded: VisionRequestContext = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, context);
        assert_eq!(VisionRequestContext::manual().capture_path, None);
    }
}
