use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct V3TransitionFramework {
    pub version: &'static str,
    pub target: &'static str,
    pub current_baseline: &'static str,
    pub stages: Vec<V3TransitionStage>,
    pub capability_tracks: Vec<V3CapabilityTrack>,
    pub release_gate: V3ReleaseGate,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct V3TransitionStage {
    pub id: &'static str,
    pub title: &'static str,
    pub goal: &'static str,
    pub required_outcomes: Vec<&'static str>,
    pub exit_gate: Vec<&'static str>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct V3CapabilityTrack {
    pub id: &'static str,
    pub title: &'static str,
    pub owner_surface: &'static str,
    pub status: &'static str,
    pub next_entry_point: &'static str,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct V3ReleaseGate {
    pub id: &'static str,
    pub required_commands: Vec<&'static str>,
    pub runtime_scopes: Vec<&'static str>,
    pub protocol_commands: Vec<&'static str>,
    pub soak_targets: Vec<&'static str>,
}

pub fn v3_transition_framework() -> V3TransitionFramework {
    V3TransitionFramework {
        version: "v3-transition-framework-v1",
        target: "elaina-object-architecture-v3.3",
        current_baseline: "object-architecture-v3.2.0",
        stages: vec![
            V3TransitionStage {
                id: "turn_1",
                title: "Framework and protocol closure",
                goal: "Make every core UI action enter through the object protocol and pin the v3 release gate.",
                required_outcomes: vec![
                    "managed_window_open_close_uses_protocol",
                    "v3_transition_framework_runtime_scope",
                    "release_gate_script",
                    "four_turn_roadmap_doc",
                ],
                exit_gate: vec![
                    "npm run check:protocol",
                    "npm run check:window-shell",
                    "npm run check:release-gate",
                    "cargo check --workspace",
                ],
            },
            V3TransitionStage {
                id: "turn_2",
                title: "Proactive OS and permission center",
                goal: "Promote scheduler intent, interruption, and permission grants into visible daily-control surfaces.",
                required_outcomes: vec![
                    "focus_quiet_companion_maintenance_modes",
                    "safe_auto_execute_policy",
                    "task_action_timeline_ui",
                    "permission_center_grant_review",
                ],
                exit_gate: vec![
                    "scheduler_tick_tests",
                    "permission_audit_tests",
                    "frontend_build",
                ],
            },
            V3TransitionStage {
                id: "turn_3",
                title: "Reliability recovery and diagnostics",
                goal: "Give the app a visible degraded state, diagnostics bundle, and backup/restore runway.",
                required_outcomes: vec![
                    "service_supervisor_recovery_limits",
                    "diagnostics_bundle_entry",
                    "postgresql_backup_restore_plan",
                    "scheduler_state_corruption_recovery",
                ],
                exit_gate: vec![
                    "cargo test -p elaina-core",
                    "supervisor_recovery_tests",
                    "diagnostics_bundle_smoke",
                ],
            },
            V3TransitionStage {
                id: "turn_4",
                title: "Installer profiles and v3 release gate",
                goal: "Close v3.0 as a daily-role OS with profile management, update path, and full gate evidence.",
                required_outcomes: vec![
                    "multi_character_profile_management",
                    "installer_update_manifest",
                    "stable_backup_restore_flow",
                    "release_gate_evidence_report",
                ],
                exit_gate: vec![
                    "cargo test --workspace",
                    "npm run build",
                    "readiness_gate_ready",
                    "soak_subset_complete",
                ],
            },
        ],
        capability_tracks: vec![
            V3CapabilityTrack {
                id: "protocol",
                title: "Object protocol closure",
                owner_surface: "window.main/runtime.elaina/ui.frontend",
                status: "active",
                next_entry_point: "window_open/window_close protocol commands",
            },
            V3CapabilityTrack {
                id: "proactive_os",
                title: "Proactive personal OS",
                owner_surface: "runtime.scheduler",
                status: "active",
                next_entry_point: "proactive_os runtime scope and OS console controls",
            },
            V3CapabilityTrack {
                id: "reliability",
                title: "Reliability and recovery",
                owner_surface: "supervisor/runtime diagnostics",
                status: "active",
                next_entry_point: "diagnostics_bundle runtime scope and supervisor restart limits",
            },
            V3CapabilityTrack {
                id: "profiles_update",
                title: "Profiles installer and update",
                owner_surface: "runtime.elaina/settings",
                status: "active",
                next_entry_point: "v3_release_gate runtime scope and release evidence report",
            },
        ],
        release_gate: V3ReleaseGate {
            id: "v3_release_gate",
            required_commands: vec![
                "cargo check --workspace",
                "cargo test -p elaina-core",
                "npm run check:protocol",
                "npm run check:window-shell",
                "npm run check:release-gate",
                "npm run build",
            ],
            runtime_scopes: vec![
                "readiness_gate",
                "v3_transition_framework",
                "proactive_os",
                "diagnostics_bundle",
                "v3_release_gate",
            ],
            protocol_commands: vec![
                "window_quit",
                "window_launch_mode_read",
                "window_open",
                "window_close",
                "window_click_through_update",
                "settings_read",
                "settings_write",
                "plugin_invoke",
            ],
            soak_targets: vec![
                "overnight_idle_no_unbounded_growth",
                "interruption_cancels_active_action",
                "tts_failure_visible_recoverable_audited",
                "scheduler_state_corruption_recovers",
            ],
        },
    }
}

pub fn v3_transition_framework_is_wired() -> bool {
    let framework = v3_transition_framework();
    framework.stages.len() == 4
        && framework
            .release_gate
            .runtime_scopes
            .contains(&"v3_transition_framework")
        && framework
            .release_gate
            .runtime_scopes
            .contains(&"proactive_os")
        && framework
            .release_gate
            .runtime_scopes
            .contains(&"diagnostics_bundle")
        && framework
            .release_gate
            .runtime_scopes
            .contains(&"v3_release_gate")
        && framework
            .release_gate
            .protocol_commands
            .contains(&"window_open")
        && framework
            .release_gate
            .protocol_commands
            .contains(&"window_close")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v3_framework_has_four_turns_and_release_gate() {
        let framework = v3_transition_framework();

        assert_eq!(framework.stages.len(), 4);
        assert_eq!(framework.target, "elaina-object-architecture-v3.3");
        assert!(framework
            .release_gate
            .required_commands
            .contains(&"npm run check:release-gate"));
        assert!(v3_transition_framework_is_wired());
    }
}
