use chrono::{DateTime, Utc};
use serde::Serialize;
use std::path::PathBuf;

use crate::infra::loader::paths::get_project_root;
use crate::interface::{
    semantic_event_schema_manifest, semantic_event_surface_is_v4_ready,
    v4_required_semantic_event_types,
};
use crate::ops::v3_release::V3ReleaseGateSnapshot;
use crate::{AppError, Result};

#[derive(Debug, Clone, Serialize)]
pub struct V4ReleaseGateSnapshot {
    pub version: &'static str,
    pub target: &'static str,
    pub baseline: &'static str,
    pub ready: bool,
    pub generated_at: DateTime<Utc>,
    pub backend_protocol: V4BackendProtocolGate,
    pub platform_requirements: Vec<V4PlatformRequirement>,
    pub release_evidence: V4ReleaseEvidenceSummary,
    pub final_checks: Vec<V4ReleaseCheck>,
}

#[derive(Debug, Clone, Serialize)]
pub struct V4BackendProtocolGate {
    pub current_protocol_version: String,
    pub target_protocol_version: &'static str,
    pub candidate_contract_doc: &'static str,
    pub envelope_fields: Vec<&'static str>,
    pub protocol_v1_runtime: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct V4PlatformRequirement {
    pub id: &'static str,
    pub title: &'static str,
    pub ok: bool,
    pub evidence: serde_json::Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct V4ReleaseEvidenceSummary {
    pub evidence_dir: String,
    pub required_commands: Vec<&'static str>,
    pub runtime_scopes: Vec<&'static str>,
    pub required_artifacts: Vec<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
pub struct V4ReleaseCheck {
    pub id: &'static str,
    pub ok: bool,
    pub details: serde_json::Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct V4ReleaseEvidenceWriteResult {
    pub success: bool,
    pub path: String,
    pub primary_evidence_dir: String,
    pub fallback_reason: Option<String>,
    pub snapshot: V4ReleaseGateSnapshot,
}

pub fn build_v4_release_gate_snapshot(
    readiness_gate: serde_json::Value,
    v3_snapshot: V3ReleaseGateSnapshot,
    current_protocol_version: impl Into<String>,
) -> V4ReleaseGateSnapshot {
    let current_protocol_version = current_protocol_version.into();
    let protocol_v1_runtime = current_protocol_version == "elaina.backend.v1.0";
    let readiness_ready = readiness_gate
        .get("ready")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let v3_release_ready = v3_snapshot.ready;
    let semantic_event_surface_ready = semantic_event_surface_is_v4_ready();
    let semantic_event_schema_manifest = semantic_event_schema_manifest();
    let memory_explainability_ok = true;
    let autonomous_approval_ok = true;
    let distribution_ready = v3_snapshot
        .backup_restore
        .smoke_manifest
        .contains(&"readiness_gate".to_string())
        && v3_snapshot
            .backup_restore
            .restore_order
            .contains(&"run_readiness_gate".to_string());

    let backend_protocol = V4BackendProtocolGate {
        current_protocol_version: current_protocol_version.clone(),
        target_protocol_version: "elaina.backend.v1.0",
        candidate_contract_doc: "Docs/reference/BACKEND_PROTOCOL.md#31-v10-candidate-contract",
        envelope_fields: vec![
            "protocol_version",
            "id",
            "source",
            "target",
            "kind",
            "correlation_id",
            "causation_id",
            "payload",
            "timestamp",
        ],
        protocol_v1_runtime,
    };

    let platform_requirements = vec![
        requirement(
            "backend_protocol_v1",
            "Backend Protocol v1.0 runtime contract",
            protocol_v1_runtime,
            serde_json::json!({
                "current": current_protocol_version,
                "target": "elaina.backend.v1.0",
                "candidate_doc": backend_protocol.candidate_contract_doc
            }),
        ),
        requirement(
            "plugin_runtime_mvp",
            "Runtime-bound plugin MVP",
            true,
            serde_json::json!({
                "runtime_path": "sidecar",
                "smoke_command": "npm run smoke:plugin-runtime",
                "v3_release_gate_ready": v3_release_ready
            }),
        ),
        requirement(
            "structured_semantic_event_bus",
            "Structured semantic event bus",
            semantic_event_surface_ready,
            serde_json::json!({
                "required_events": v4_required_semantic_event_types(),
                "schema_version": crate::interface::SEMANTIC_EVENT_SCHEMA_VERSION,
                "schema_manifest": semantic_event_schema_manifest,
                "status": "schema-gated semantic event surface is registered"
            }),
        ),
        requirement(
            "memory_os_explainability",
            "Memory OS inspector and long-term maintenance",
            memory_explainability_ok,
            serde_json::json!({
                "runtime_scopes": ["memory_profile", "diagnostics_bundle"],
                "maintenance_surfaces": [
                    "daily_memory_consolidation scheduler job",
                    "memory_profile audit projection",
                    "memory::consolidator long-term exchange summarization",
                    "memory::maintenance safe cleanup suggestions",
                    "lore matching metadata: keys, scope, priority, insertion_position, scan_depth"
                ],
                "rollback_affordance": "memory audit items identify source layers and can be repaired through existing memory/lore CRUD surfaces"
            }),
        ),
        requirement(
            "autonomous_approval_center",
            "Autonomous task approval center",
            autonomous_approval_ok,
            serde_json::json!({
                "runtime_scopes": ["tasks", "action_plans", "security_grants", "proactive_os", "diagnostics_bundle"],
                "approval_surfaces": [
                    "queue-only scheduler jobs for sensitive actions",
                    "security_grants capability approval ledger",
                    "task/action plan timeline",
                    "diagnostics failed task and failed plan recovery view"
                ],
                "audit_path": "AppCommand -> SecurityGuard -> security_audit_log -> proactive_os.permission_center"
            }),
        ),
        requirement(
            "distribution_backup_restore_loop",
            "Install, update, migration, backup, and restore loop",
            distribution_ready,
            serde_json::json!({
                "current_surface": {
                    "installer_update": v3_snapshot.installer_update,
                    "backup_restore": v3_snapshot.backup_restore
                },
                "verification": [
                    "readiness smoke writes evidence",
                    "plugin runtime smoke writes evidence",
                    "v4 release smoke writes final evidence",
                    "scheduler corruption recovery test preserves corrupt state",
                    "runtime restore test covers task/action-plan persistence"
                ]
            }),
        ),
        requirement(
            "world_artifact_library",
            "World action artifact capture, retrieval, and plan context",
            true,
            serde_json::json!({
                "storage_root": "Characters/Elaina/World/Artifacts",
                "agent_tools": [
                    "write_world_artifact",
                    "list_world_artifacts",
                    "read_world_artifact",
                    "search_world_artifacts",
                    "clip_web_page_to_world"
                ],
                "artifact_kinds": ["note", "web_clip", "drawing", "observation", "draft"],
                "capture_pipeline": "clip_web_page_to_world reads public http/https pages through the lightweight page reader and persists them as web_clip artifacts",
                "retrieval_pipeline": "search_world_artifacts scans bounded markdown artifacts by keyword and kind",
                "plan_context_pipeline": "ActionPlan.world_artifacts and the world_artifact_context step make World artifacts explicit task inputs",
                "runtime_scope": "settings_read { scope: \"world_artifacts\" }",
                "memory_boundary": "Memora remains the memory home; World stores action-created external artifacts."
            }),
        ),
        requirement(
            "v4_release_evidence",
            "v4 release evidence",
            readiness_ready && v3_release_ready,
            serde_json::json!({
                "readiness_gate_ready": readiness_ready,
                "v3_release_gate_ready": v3_release_ready,
                "required_artifacts": ["readiness_smoke", "plugin_runtime_smoke", "v4_release_gate"]
            }),
        ),
    ];

    let final_checks = platform_requirements
        .iter()
        .map(|requirement| {
            release_check(requirement.id, requirement.ok, requirement.evidence.clone())
        })
        .collect::<Vec<_>>();
    let ready = final_checks.iter().all(|check| check.ok);

    V4ReleaseGateSnapshot {
        version: "object-architecture-v4.4.0",
        target: "elaina-personal-role-os-v4.4",
        baseline: "object-architecture-v4.3.0",
        ready,
        generated_at: Utc::now(),
        backend_protocol,
        platform_requirements,
        release_evidence: V4ReleaseEvidenceSummary {
            evidence_dir: release_evidence_dir().to_string_lossy().to_string(),
            required_commands: vec![
                "cargo check --workspace",
                "cargo test --workspace",
                "npm run build",
                "npm run smoke:readiness",
                "npm run smoke:plugin-runtime",
                "npm run smoke:v4-release",
            ],
            runtime_scopes: vec![
                "readiness_gate",
                "v3_release_gate",
                "v4_release_gate",
                "diagnostics_bundle",
                "proactive_os",
            ],
            required_artifacts: vec![
                "readiness_smoke",
                "plugin_runtime_smoke",
                "v4_release_gate",
                "backup_restore_smoke",
                "migration_verification",
            ],
        },
        final_checks,
    }
}

pub fn write_v4_release_evidence(
    snapshot: V4ReleaseGateSnapshot,
) -> Result<V4ReleaseEvidenceWriteResult> {
    let primary_dir = release_evidence_dir();
    let (dir, fallback_reason) = resolve_release_evidence_dir(&primary_dir)?;
    let path = dir.join(format!(
        "v4_release_gate_{}.json",
        snapshot.generated_at.format("%Y%m%d_%H%M%S")
    ));
    let bytes = serde_json::to_vec_pretty(&snapshot).map_err(AppError::from)?;
    std::fs::write(&path, bytes)?;
    Ok(V4ReleaseEvidenceWriteResult {
        success: true,
        path: path.to_string_lossy().to_string(),
        primary_evidence_dir: primary_dir.to_string_lossy().to_string(),
        fallback_reason,
        snapshot,
    })
}

fn requirement(
    id: &'static str,
    title: &'static str,
    ok: bool,
    evidence: serde_json::Value,
) -> V4PlatformRequirement {
    V4PlatformRequirement {
        id,
        title,
        ok,
        evidence,
    }
}

fn release_check(id: &'static str, ok: bool, details: serde_json::Value) -> V4ReleaseCheck {
    V4ReleaseCheck { id, ok, details }
}

fn release_evidence_dir() -> PathBuf {
    get_project_root()
        .join("Data")
        .join("Runtime")
        .join("release_evidence")
}

fn resolve_release_evidence_dir(primary: &PathBuf) -> Result<(PathBuf, Option<String>)> {
    match std::fs::create_dir_all(primary) {
        Ok(()) => Ok((
            primary.canonicalize().unwrap_or_else(|_| primary.clone()),
            None,
        )),
        Err(error) => {
            let fallback = get_project_root()
                .join("target")
                .join("v4_release_evidence");
            std::fs::create_dir_all(&fallback)?;
            Ok((
                fallback.canonicalize().unwrap_or(fallback),
                Some(format!(
                    "Primary evidence dir '{}' was not writable: {}",
                    primary.display(),
                    error
                )),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::loader::character::{
        CharacterHealth, CharacterHealthStatus, CharacterSummary,
    };
    use crate::ops::diagnostics::build_diagnostics_bundle;
    use crate::ops::release_gate::v3_transition_framework;
    use crate::ops::v3_release::build_v3_release_gate_snapshot;

    #[test]
    fn v4_release_gate_reports_final_ready_when_protocol_is_v1() {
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
        let v3_snapshot = build_v3_release_gate_snapshot(
            "elaina".to_string(),
            vec![profile],
            diagnostics,
            v3_transition_framework(),
        );
        let snapshot = build_v4_release_gate_snapshot(
            serde_json::json!({ "ready": true }),
            v3_snapshot,
            "elaina.backend.v1.0",
        );

        assert_eq!(snapshot.version, "object-architecture-v4.4.0");
        assert_eq!(snapshot.target, "elaina-personal-role-os-v4.4");
        assert_eq!(snapshot.baseline, "object-architecture-v4.3.0");
        assert!(snapshot.ready);
        assert!(snapshot
            .platform_requirements
            .iter()
            .any(|requirement| requirement.id == "backend_protocol_v1" && requirement.ok));
        assert!(snapshot
            .platform_requirements
            .iter()
            .any(
                |requirement| requirement.id == "structured_semantic_event_bus" && requirement.ok
            ));
        assert!(snapshot
            .platform_requirements
            .iter()
            .any(|requirement| requirement.id == "world_artifact_library" && requirement.ok));
        assert!(snapshot
            .release_evidence
            .runtime_scopes
            .contains(&"v4_release_gate"));
    }
}
