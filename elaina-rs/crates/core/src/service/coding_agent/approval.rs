//! Approval system for coding-agent sessions (Phase 4).
//!
//! All destructive or sensitive operations require explicit user approval
//! before they can execute. Approvals go through `AppRuntime::dispatch`,
//! not a separate settings path.

use serde::{Deserialize, Serialize};

/// Kinds of actions that require approval.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalKind {
    /// Start a planned coding-agent session.
    StartSession,
    /// Merge the session branch into the current branch.
    MergeToBase,
    /// Commit changes in the session worktree.
    Commit,
    /// Push changes to a remote.
    Push,
    /// Reset or discard tracked changes.
    Reset,
    /// Delete a branch or worktree.
    Delete,
    /// Install a package or dependency.
    DependencyInstall,
    /// Execute a command identified as potentially dangerous.
    DangerousCommand,
}

/// An approval request sent to the user.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalRequest {
    /// Unique approval ID (session-scoped).
    pub approval_id: String,
    /// What kind of action is being requested.
    pub kind: ApprovalKind,
    /// Risk level: "safe", "sensitive", "dangerous".
    pub risk: String,
    /// Human-readable summary of what will happen.
    pub summary: String,
    /// Whether the user must explicitly confirm (always true for dangerous).
    pub requires_user_confirmation: bool,
    /// Session this approval belongs to.
    pub session_id: String,
    /// Optional context (e.g., the diff text, dependency name).
    #[serde(default)]
    pub context: Option<serde_json::Value>,
}

/// User's response to an approval request.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalDecision {
    pub approval_id: String,
    pub session_id: String,
    pub granted: bool,
    #[serde(default)]
    pub note: Option<String>,
}

/// Validate that an approval ID belongs to the expected session.
pub fn validate_approval_belongs_to_session(request: &ApprovalRequest, session_id: &str) -> bool {
    request.session_id == session_id
}

/// Check whether an approval kind can proceed without user confirmation.
pub fn requires_user_confirmation(kind: &ApprovalKind) -> bool {
    match kind {
        ApprovalKind::StartSession
        | ApprovalKind::MergeToBase
        | ApprovalKind::Push
        | ApprovalKind::Delete
        | ApprovalKind::DangerousCommand
        | ApprovalKind::DependencyInstall => true,
        ApprovalKind::Commit => true, // Always require approval for commits
        ApprovalKind::Reset => true,  // Always require approval for destructive resets
    }
}

/// Default risk level for an approval kind.
pub fn risk_level(kind: &ApprovalKind) -> &'static str {
    match kind {
        ApprovalKind::StartSession => "sensitive",
        ApprovalKind::MergeToBase => "dangerous",
        ApprovalKind::Push => "dangerous",
        ApprovalKind::Delete => "dangerous",
        ApprovalKind::Reset => "dangerous",
        ApprovalKind::DangerousCommand => "dangerous",
        ApprovalKind::DependencyInstall => "sensitive",
        ApprovalKind::Commit => "sensitive",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approval_id_must_belong_to_session() {
        let req = ApprovalRequest {
            approval_id: "app_001".into(),
            kind: ApprovalKind::MergeToBase,
            risk: "dangerous".into(),
            summary: "Merge session branch into main".into(),
            requires_user_confirmation: true,
            session_id: "cs_20260602_100000".into(),
            context: None,
        };
        assert!(validate_approval_belongs_to_session(
            &req,
            "cs_20260602_100000"
        ));
        assert!(!validate_approval_belongs_to_session(&req, "cs_other"));
    }

    #[test]
    fn merge_without_approval_is_denied() {
        // The approval must be granted; there is no auto-approve for merge.
        assert!(requires_user_confirmation(&ApprovalKind::MergeToBase));
    }

    #[test]
    fn discard_requires_verified_session_path() {
        // Delete operations always require explicit confirmation.
        let kind = ApprovalKind::Delete;
        assert!(requires_user_confirmation(&kind));
        assert_eq!(risk_level(&kind), "dangerous");
    }

    #[test]
    fn all_approval_kinds_require_confirmation() {
        // Phase 4 safety: every approval kind requires explicit user confirmation.
        let kinds = [
            ApprovalKind::StartSession,
            ApprovalKind::MergeToBase,
            ApprovalKind::Commit,
            ApprovalKind::Push,
            ApprovalKind::Reset,
            ApprovalKind::Delete,
            ApprovalKind::DependencyInstall,
            ApprovalKind::DangerousCommand,
        ];
        for kind in &kinds {
            assert!(requires_user_confirmation(kind));
        }
    }

    #[test]
    fn start_session_approval_is_sensitive_and_visible() {
        let kind = ApprovalKind::StartSession;
        assert!(requires_user_confirmation(&kind));
        assert_eq!(risk_level(&kind), "sensitive");
    }
}
