use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::domain::task::{ActionPlan, TaskRecord};
use crate::infra::database::models::SecurityGrant;
use crate::infra::scheduler::{ScheduleTrigger, SchedulerJob, SchedulerJobStatus};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProactiveModeId {
    Focus,
    Quiet,
    Companion,
    Maintenance,
}

impl ProactiveModeId {
    pub fn from_wire(value: &str) -> Option<Self> {
        match value {
            "focus" => Some(Self::Focus),
            "quiet" => Some(Self::Quiet),
            "companion" => Some(Self::Companion),
            "maintenance" => Some(Self::Maintenance),
            _ => None,
        }
    }

    pub fn as_wire(self) -> &'static str {
        match self {
            Self::Focus => "focus",
            Self::Quiet => "quiet",
            Self::Companion => "companion",
            Self::Maintenance => "maintenance",
        }
    }
}

impl Default for ProactiveModeId {
    fn default() -> Self {
        Self::Companion
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ProactiveOsSnapshot {
    pub version: &'static str,
    pub current_mode: ProactiveModeId,
    pub modes: Vec<ProactiveMode>,
    pub auto_execute_policy: AutoExecutePolicy,
    pub timeline: Vec<TimelineItem>,
    pub permission_center: PermissionCenterSummary,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProactiveMode {
    pub id: ProactiveModeId,
    pub label: &'static str,
    pub scheduler_behavior: &'static str,
    pub auto_execute: &'static str,
    pub interruption_policy: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct AutoExecutePolicy {
    pub mode: ProactiveModeId,
    pub auto_execute_allowed: bool,
    pub allowed_job_ids: Vec<String>,
    pub queue_only_job_ids: Vec<String>,
    pub blocked_job_ids: Vec<String>,
    pub review_required_capabilities: Vec<&'static str>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TimelineItem {
    pub id: String,
    pub kind: &'static str,
    pub title: String,
    pub status: String,
    pub priority: i32,
    pub source: String,
    pub updated_at: DateTime<Utc>,
    pub interruptible: bool,
    pub linked_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PermissionCenterSummary {
    pub active_grants: usize,
    pub expired_grants: usize,
    pub denied_audit_entries: usize,
    pub recent_audit_entries: usize,
    pub protected_surfaces: Vec<&'static str>,
}

pub fn proactive_modes() -> Vec<ProactiveMode> {
    vec![
        ProactiveMode {
            id: ProactiveModeId::Focus,
            label: "Focus",
            scheduler_behavior: "queue only",
            auto_execute: "blocked",
            interruption_policy: "user input cancels active work first",
        },
        ProactiveMode {
            id: ProactiveModeId::Quiet,
            label: "Quiet",
            scheduler_behavior: "silent queue",
            auto_execute: "blocked",
            interruption_policy: "no proactive speech or popups",
        },
        ProactiveMode {
            id: ProactiveModeId::Companion,
            label: "Companion",
            scheduler_behavior: "daily companion jobs may run",
            auto_execute: "safe jobs only",
            interruption_policy: "user input preempts scheduler work",
        },
        ProactiveMode {
            id: ProactiveModeId::Maintenance,
            label: "Maintenance",
            scheduler_behavior: "maintenance jobs may run",
            auto_execute: "maintenance jobs only",
            interruption_policy: "surface failures and keep recovery visible",
        },
    ]
}

pub fn build_proactive_os_snapshot(
    mode: ProactiveModeId,
    scheduler_jobs: Vec<SchedulerJob>,
    tasks: Vec<TaskRecord>,
    action_plans: Vec<ActionPlan>,
    audit_log: Vec<serde_json::Value>,
    grants: Vec<SecurityGrant>,
) -> ProactiveOsSnapshot {
    ProactiveOsSnapshot {
        version: "proactive-os-v1",
        current_mode: mode,
        modes: proactive_modes(),
        auto_execute_policy: build_auto_execute_policy(mode, &scheduler_jobs),
        timeline: build_timeline(tasks, action_plans),
        permission_center: build_permission_center(audit_log, grants),
    }
}

pub fn build_auto_execute_policy(
    mode: ProactiveModeId,
    scheduler_jobs: &[SchedulerJob],
) -> AutoExecutePolicy {
    let mut allowed_job_ids = Vec::new();
    let mut queue_only_job_ids = Vec::new();
    let mut blocked_job_ids = Vec::new();

    for job in scheduler_jobs {
        if job.status != SchedulerJobStatus::Enabled {
            blocked_job_ids.push(job.id.clone());
        } else if job.auto_execute && proactive_policy_allows_auto_execute(mode, job) {
            allowed_job_ids.push(job.id.clone());
        } else {
            queue_only_job_ids.push(job.id.clone());
        }
    }

    AutoExecutePolicy {
        mode,
        auto_execute_allowed: !allowed_job_ids.is_empty(),
        allowed_job_ids,
        queue_only_job_ids,
        blocked_job_ids,
        review_required_capabilities: vec![
            "capability.camera_capture",
            "capability.desktop_capture",
            "capability.memory_mutation",
            "capability.window_control",
        ],
    }
}

pub fn proactive_policy_allows_auto_execute(mode: ProactiveModeId, job: &SchedulerJob) -> bool {
    if job.status != SchedulerJobStatus::Enabled || !job.auto_execute {
        return false;
    }

    match mode {
        ProactiveModeId::Focus | ProactiveModeId::Quiet => false,
        ProactiveModeId::Companion => {
            !requires_user_review(job) && !matches!(job.trigger, ScheduleTrigger::Manual)
        }
        ProactiveModeId::Maintenance => {
            job.id.contains("self_check")
                || job.id.contains("maintenance")
                || job.id.contains("memory_consolidation")
        }
    }
}

fn requires_user_review(job: &SchedulerJob) -> bool {
    job.required_capabilities.iter().any(|capability| {
        matches!(
            capability.as_str(),
            "capability.camera_capture"
                | "capability.desktop_capture"
                | "capability.memory_mutation"
                | "capability.window_control"
        )
    })
}

fn build_timeline(tasks: Vec<TaskRecord>, action_plans: Vec<ActionPlan>) -> Vec<TimelineItem> {
    let mut timeline = Vec::new();
    for task in tasks {
        timeline.push(TimelineItem {
            id: task.id.clone(),
            kind: "task",
            title: task.title,
            status: serde_json::to_value(task.status)
                .ok()
                .and_then(|value| value.as_str().map(ToString::to_string))
                .unwrap_or_else(|| "unknown".to_string()),
            priority: task.priority,
            source: task.source,
            updated_at: task.updated_at,
            interruptible: true,
            linked_id: None,
        });
    }
    for plan in action_plans {
        timeline.push(TimelineItem {
            id: plan.id.clone(),
            kind: "action_plan",
            title: format!("Action plan for {}", plan.task_id),
            status: serde_json::to_value(plan.status)
                .ok()
                .and_then(|value| value.as_str().map(ToString::to_string))
                .unwrap_or_else(|| "unknown".to_string()),
            priority: 0,
            source: "runtime.action_loop".to_string(),
            updated_at: plan.updated_at,
            interruptible: true,
            linked_id: Some(plan.task_id),
        });
    }
    timeline.sort_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then_with(|| b.priority.cmp(&a.priority))
    });
    timeline.truncate(24);
    timeline
}

fn build_permission_center(
    audit_log: Vec<serde_json::Value>,
    grants: Vec<SecurityGrant>,
) -> PermissionCenterSummary {
    let now = Utc::now();
    let expired_grants = grants
        .iter()
        .filter(|grant| grant_is_expired(grant, now))
        .count();
    let active_grants = grants
        .iter()
        .filter(|grant| grant.allowed && !grant_is_expired(grant, now))
        .count();
    let denied_audit_entries = audit_log
        .iter()
        .filter(|entry| entry.get("allowed").and_then(serde_json::Value::as_i64) == Some(0))
        .count();

    PermissionCenterSummary {
        active_grants,
        expired_grants,
        denied_audit_entries,
        recent_audit_entries: audit_log.len(),
        protected_surfaces: vec![
            "settings_write",
            "camera_capture",
            "desktop_capture",
            "plugin_invoke",
            "window_open",
            "window_close",
            "window_quit",
        ],
    }
}

fn grant_is_expired(grant: &SecurityGrant, now: DateTime<Utc>) -> bool {
    let Some(expires_at) = grant.expires_at.as_deref() else {
        return false;
    };
    if expires_at.trim().is_empty() {
        return false;
    }
    DateTime::parse_from_rfc3339(expires_at)
        .map(|expires| expires.with_timezone(&Utc) <= now)
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::task::ActionStepStatus;
    use crate::infra::scheduler::SchedulerJob;

    fn job(id: &str, auto_execute: bool, required_capabilities: Vec<String>) -> SchedulerJob {
        let now = Utc::now();
        SchedulerJob {
            id: id.to_string(),
            title: id.to_string(),
            trigger: ScheduleTrigger::Interval,
            status: SchedulerJobStatus::Enabled,
            priority: 10,
            interval_minutes: Some(10),
            idle_after_minutes: None,
            auto_execute,
            required_capabilities,
            memory_context: serde_json::Value::Null,
            steps: vec![crate::domain::task::ActionStep {
                id: "step".to_string(),
                modality: "memory".to_string(),
                target: "runtime.elaina".to_string(),
                command_kind: "settings_write".to_string(),
                payload: serde_json::Value::Null,
                status: ActionStepStatus::Pending,
                result: None,
                error: None,
            }],
            last_task_id: None,
            last_plan_id: None,
            last_run_at: None,
            created_at: now,
            updated_at: now,
        }
    }

    #[test]
    fn focus_and_quiet_modes_block_auto_execute() {
        let safe = job("daily_memory_consolidation", true, Vec::new());

        assert!(!proactive_policy_allows_auto_execute(
            ProactiveModeId::Focus,
            &safe
        ));
        assert!(!proactive_policy_allows_auto_execute(
            ProactiveModeId::Quiet,
            &safe
        ));
    }

    #[test]
    fn companion_mode_allows_safe_jobs_and_reviews_sensitive_jobs() {
        let safe = job("daily_memory_consolidation", true, Vec::new());
        let sensitive = job(
            "vision_follow_up",
            true,
            vec!["capability.desktop_capture".to_string()],
        );

        assert!(proactive_policy_allows_auto_execute(
            ProactiveModeId::Companion,
            &safe
        ));
        assert!(!proactive_policy_allows_auto_execute(
            ProactiveModeId::Companion,
            &sensitive
        ));
    }

    #[test]
    fn snapshot_exposes_four_modes_and_permission_summary() {
        let snapshot = build_proactive_os_snapshot(
            ProactiveModeId::Companion,
            vec![job("daily_memory_consolidation", true, Vec::new())],
            Vec::new(),
            Vec::new(),
            vec![serde_json::json!({ "allowed": 0 })],
            Vec::new(),
        );

        assert_eq!(snapshot.modes.len(), 4);
        assert_eq!(snapshot.timeline.len(), 0);
        assert_eq!(snapshot.permission_center.denied_audit_entries, 1);
        assert_eq!(
            snapshot.auto_execute_policy.allowed_job_ids,
            vec!["daily_memory_consolidation".to_string()]
        );
    }
}
