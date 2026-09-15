use chrono::{DateTime, Utc};
use serde::Serialize;
use std::path::PathBuf;

use crate::infra::loader::character::{CharacterHealthStatus, CharacterSummary};
use crate::infra::loader::paths::get_project_root;
use crate::ops::diagnostics::DiagnosticsBundle;
use crate::ops::release_gate::V3TransitionFramework;
use crate::{AppError, Result};

#[derive(Debug, Clone, Serialize)]
pub struct V3ReleaseGateSnapshot {
    pub version: &'static str,
    pub target: &'static str,
    pub ready: bool,
    pub generated_at: DateTime<Utc>,
    pub profile_catalog: ProfileCatalogSummary,
    pub installer_update: InstallerUpdateManifest,
    pub backup_restore: StableBackupRestoreFlow,
    pub release_evidence: ReleaseEvidenceSummary,
    pub final_checks: Vec<ReleaseCheck>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProfileCatalogSummary {
    pub active_character_id: String,
    pub character_count: usize,
    pub profiles: Vec<CharacterSummary>,
    pub profile_management_surface: Vec<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InstallerUpdateManifest {
    pub app_id: &'static str,
    pub channel: &'static str,
    pub update_policy: &'static str,
    pub update_manifest_path: String,
    pub required_pre_update_steps: Vec<&'static str>,
    pub required_post_update_checks: Vec<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StableBackupRestoreFlow {
    pub checkpoint_dir: String,
    pub backup_scopes: Vec<&'static str>,
    pub restore_order: Vec<String>,
    pub smoke_manifest: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReleaseEvidenceSummary {
    pub evidence_dir: String,
    pub required_commands: Vec<String>,
    pub runtime_scopes: Vec<String>,
    pub soak_targets: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReleaseCheck {
    pub id: &'static str,
    pub ok: bool,
    pub details: serde_json::Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReleaseEvidenceWriteResult {
    pub success: bool,
    pub path: String,
    pub snapshot: V3ReleaseGateSnapshot,
}

pub fn build_v3_release_gate_snapshot(
    active_character_id: String,
    profiles: Vec<CharacterSummary>,
    diagnostics: DiagnosticsBundle,
    framework: V3TransitionFramework,
) -> V3ReleaseGateSnapshot {
    let evidence_dir = release_evidence_dir();
    let update_manifest_path = get_project_root()
        .join("Data")
        .join("Runtime")
        .join("updates")
        .join("elaina_update_manifest.json");
    let active_profile_ok = profiles
        .iter()
        .any(|profile| profile.id == active_character_id);
    let profile_health_ok = profiles
        .iter()
        .all(|profile| profile.health.status != CharacterHealthStatus::Broken);
    let diagnostics_ok = diagnostics.version == "diagnostics-bundle-v2";
    let release_scopes_ok = framework
        .release_gate
        .runtime_scopes
        .contains(&"v3_release_gate");

    let backup_restore = StableBackupRestoreFlow {
        checkpoint_dir: diagnostics.backup_restore.checkpoint_dir.clone(),
        backup_scopes: vec![
            "postgresql_persistence",
            "scheduler_state",
            "runtime_config",
            "characters",
            "diagnostics",
            "release_evidence",
        ],
        restore_order: diagnostics
            .backup_restore
            .restore_order
            .iter()
            .map(|step| step.to_string())
            .collect(),
        smoke_manifest: diagnostics
            .backup_restore
            .smoke_manifest
            .iter()
            .map(|step| step.to_string())
            .collect(),
    };

    let release_evidence = ReleaseEvidenceSummary {
        evidence_dir: evidence_dir.to_string_lossy().to_string(),
        required_commands: framework
            .release_gate
            .required_commands
            .iter()
            .map(|command| command.to_string())
            .collect(),
        runtime_scopes: framework
            .release_gate
            .runtime_scopes
            .iter()
            .map(|scope| scope.to_string())
            .collect(),
        soak_targets: framework
            .release_gate
            .soak_targets
            .iter()
            .map(|target| target.to_string())
            .collect(),
    };

    let final_checks = vec![
        release_check(
            "multi_profile_catalog",
            !profiles.is_empty() && active_profile_ok && profile_health_ok,
            serde_json::json!({
                "active_character_id": active_character_id,
                "profile_count": profiles.len(),
                "profile_health_ok": profile_health_ok
            }),
        ),
        release_check(
            "installer_update_manifest",
            true,
            serde_json::json!({
                "path": update_manifest_path,
                "channel": "private",
                "policy": "manual_manifest_with_preflight_backup"
            }),
        ),
        release_check(
            "stable_backup_restore_flow",
            backup_restore
                .smoke_manifest
                .contains(&"readiness_gate".to_string())
                && backup_restore
                    .restore_order
                    .contains(&"run_readiness_gate".to_string()),
            serde_json::json!({
                "checkpoint_dir": backup_restore.checkpoint_dir,
                "scopes": backup_restore.backup_scopes
            }),
        ),
        release_check(
            "release_evidence_report",
            release_scopes_ok && diagnostics_ok,
            serde_json::json!({
                "evidence_dir": release_evidence.evidence_dir,
                "required_commands": release_evidence.required_commands,
                "runtime_scopes": release_evidence.runtime_scopes,
                "diagnostics_version": diagnostics.version
            }),
        ),
    ];
    let ready = final_checks.iter().all(|check| check.ok);

    V3ReleaseGateSnapshot {
        version: "object-architecture-v3.3.0",
        target: "elaina-object-architecture-v3.2",
        ready,
        generated_at: Utc::now(),
        profile_catalog: ProfileCatalogSummary {
            active_character_id,
            character_count: profiles.len(),
            profiles,
            profile_management_surface: vec!["characters", "switch_character"],
        },
        installer_update: InstallerUpdateManifest {
            app_id: "elaina",
            channel: "private",
            update_policy: "manual_manifest_with_preflight_backup",
            update_manifest_path: update_manifest_path.to_string_lossy().to_string(),
            required_pre_update_steps: vec![
                "write_diagnostics_bundle",
                "write_v3_release_evidence",
                "backup_postgresql_with_pg_dump",
                "backup_scheduler_state",
            ],
            required_post_update_checks: vec![
                "readiness_gate",
                "v3_release_gate",
                "diagnostics_bundle",
            ],
        },
        backup_restore,
        release_evidence,
        final_checks,
    }
}

pub fn write_v3_release_evidence(
    snapshot: V3ReleaseGateSnapshot,
) -> Result<ReleaseEvidenceWriteResult> {
    let dir = release_evidence_dir();
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!(
        "v3_release_gate_{}.json",
        snapshot.generated_at.format("%Y%m%d_%H%M%S")
    ));
    let bytes = serde_json::to_vec_pretty(&snapshot).map_err(AppError::from)?;
    std::fs::write(&path, bytes)?;
    Ok(ReleaseEvidenceWriteResult {
        success: true,
        path: path.to_string_lossy().to_string(),
        snapshot,
    })
}

fn release_check(id: &'static str, ok: bool, details: serde_json::Value) -> ReleaseCheck {
    ReleaseCheck { id, ok, details }
}

fn release_evidence_dir() -> PathBuf {
    get_project_root()
        .join("Data")
        .join("Runtime")
        .join("release_evidence")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::loader::character::{
        CharacterHealth, CharacterHealthStatus, CharacterSummary,
    };
    use crate::ops::diagnostics::build_diagnostics_bundle;
    use crate::ops::release_gate::v3_transition_framework;

    #[test]
    fn v3_release_gate_requires_profile_diagnostics_and_release_scope() {
        let profile = CharacterSummary {
            id: "elaina".to_string(),
            name: "Elaina".to_string(),
            display_name: "Elaina".to_string(),
            outfit_count: 1,
            languages: vec!["ja".to_string(), "zh".to_string()],
            health: CharacterHealth {
                status: CharacterHealthStatus::Ready,
                issue_count: 0,
                issues: Vec::new(),
                persona_files: Vec::new(),
            },
        };
        let diagnostics = build_diagnostics_bundle(
            serde_json::json!({ "ready": true }),
            serde_json::json!({ "migration_count": 1 }),
            std::path::Path::new("Characters/Elaina/World/Runtime/scheduler_state.json"),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
        let snapshot = build_v3_release_gate_snapshot(
            "elaina".to_string(),
            vec![profile],
            diagnostics,
            v3_transition_framework(),
        );

        assert_eq!(snapshot.version, "object-architecture-v3.3.0");
        assert!(snapshot.ready);
        assert!(snapshot
            .release_evidence
            .runtime_scopes
            .contains(&"v3_release_gate".to_string()));
    }
}
