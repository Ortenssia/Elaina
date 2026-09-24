use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::RwLock;

use crate::domain::task::{ActionStep, ActionStepStatus};
use crate::Result;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleTrigger {
    Startup,
    Interval,
    Idle,
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchedulerTick {
    Startup,
    Interval,
    Idle,
    All,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SchedulerJobStatus {
    Enabled,
    Disabled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchedulerJob {
    pub id: String,
    pub title: String,
    pub trigger: ScheduleTrigger,
    pub status: SchedulerJobStatus,
    pub priority: i32,
    pub interval_minutes: Option<i64>,
    pub idle_after_minutes: Option<i64>,
    #[serde(default)]
    pub auto_execute: bool,
    pub required_capabilities: Vec<String>,
    pub memory_context: serde_json::Value,
    pub steps: Vec<ActionStep>,
    pub last_task_id: Option<String>,
    pub last_plan_id: Option<String>,
    pub last_run_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchedulerStateFile {
    pub version: String,
    pub jobs: Vec<SchedulerJob>,
}

pub struct SchedulerStore {
    jobs: RwLock<Vec<SchedulerJob>>,
    startup_fired: RwLock<HashSet<String>>,
}

impl SchedulerStore {
    pub fn with_defaults() -> Self {
        Self {
            jobs: RwLock::new(default_scheduler_jobs()),
            startup_fired: RwLock::new(HashSet::new()),
        }
    }

    pub fn from_state_file(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::with_defaults());
        }

        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                preserve_corrupt_scheduler_state(path, &format!("read_failed: {error}"));
                return Ok(Self::with_defaults());
            }
        };
        let state: SchedulerStateFile = match serde_json::from_slice(&bytes) {
            Ok(state) => state,
            Err(error) => {
                preserve_corrupt_scheduler_state(path, &format!("parse_failed: {error}"));
                return Ok(Self::with_defaults());
            }
        };
        Ok(Self {
            jobs: RwLock::new(merge_scheduler_jobs(default_scheduler_jobs(), state.jobs)),
            startup_fired: RwLock::new(HashSet::new()),
        })
    }

    pub fn persist_to_file(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let state = SchedulerStateFile {
            version: "scheduler-state-v1".into(),
            jobs: self.list(),
        };
        let bytes = serde_json::to_vec_pretty(&state)?;
        std::fs::write(path, bytes)?;
        Ok(())
    }

    pub fn list(&self) -> Vec<SchedulerJob> {
        let mut jobs = self.jobs.read().unwrap().clone();
        jobs.sort_by(|a, b| {
            b.priority
                .cmp(&a.priority)
                .then_with(|| a.title.cmp(&b.title))
        });
        jobs
    }

    pub fn get(&self, id: &str) -> Option<SchedulerJob> {
        self.jobs
            .read()
            .unwrap()
            .iter()
            .find(|job| job.id == id)
            .cloned()
    }

    pub fn set_enabled(&self, id: &str, enabled: bool) -> Option<SchedulerJob> {
        let mut jobs = self.jobs.write().unwrap();
        let job = jobs.iter_mut().find(|job| job.id == id)?;
        job.status = if enabled {
            SchedulerJobStatus::Enabled
        } else {
            SchedulerJobStatus::Disabled
        };
        job.updated_at = Utc::now();
        Some(job.clone())
    }

    pub fn mark_run(&self, id: &str, task_id: &str, plan_id: &str) -> Option<SchedulerJob> {
        let mut jobs = self.jobs.write().unwrap();
        let job = jobs.iter_mut().find(|job| job.id == id)?;
        let now = Utc::now();
        job.last_task_id = Some(task_id.to_string());
        job.last_plan_id = Some(plan_id.to_string());
        job.last_run_at = Some(now);
        job.updated_at = now;
        if job.trigger == ScheduleTrigger::Startup {
            self.startup_fired.write().unwrap().insert(id.to_string());
        }
        Some(job.clone())
    }

    /// Record a considered idle opportunity without creating a fake task.
    pub fn mark_skipped(&self, id: &str) -> Option<SchedulerJob> {
        let mut jobs = self.jobs.write().ok()?;
        let job = jobs.iter_mut().find(|job| job.id == id)?;
        let now = Utc::now();
        job.last_run_at = Some(now);
        job.updated_at = now;
        Some(job.clone())
    }

    pub fn due_jobs(
        &self,
        tick: SchedulerTick,
        now: DateTime<Utc>,
        idle_minutes: Option<i64>,
    ) -> Vec<SchedulerJob> {
        let startup_fired = self.startup_fired.read().unwrap().clone();
        self.list()
            .into_iter()
            .filter(|job| job.status == SchedulerJobStatus::Enabled)
            .filter(|job| {
                job_due_for_tick(
                    job,
                    tick,
                    now,
                    idle_minutes,
                    startup_fired.contains(&job.id),
                )
            })
            .collect()
    }
}

impl Default for SchedulerStore {
    fn default() -> Self {
        Self::with_defaults()
    }
}

pub fn reset_steps_for_run(steps: &[ActionStep]) -> Vec<ActionStep> {
    steps
        .iter()
        .cloned()
        .map(|mut step| {
            step.status = ActionStepStatus::Pending;
            step.result = None;
            step.error = None;
            step
        })
        .collect()
}

fn default_scheduler_jobs() -> Vec<SchedulerJob> {
    let now = Utc::now();
    vec![
        SchedulerJob {
            id: "startup_self_check".into(),
            title: "启动自检：检查服务、记忆和权限账本".into(),
            trigger: ScheduleTrigger::Startup,
            status: SchedulerJobStatus::Enabled,
            priority: 95,
            interval_minutes: None,
            idle_after_minutes: None,
            auto_execute: true,
            required_capabilities: Vec::new(),
            memory_context: serde_json::json!({
                "purpose": "boot_readiness",
                "os_layer": "runtime.scheduler"
            }),
            steps: vec![
                scheduler_step(
                    "readiness_gate",
                    "kernel",
                    "runtime.elaina",
                    "settings_read",
                    serde_json::json!({ "scope": "readiness_gate" }),
                ),
                scheduler_step(
                    "speech_service_status",
                    "service",
                    "service.tts",
                    "speech_service_status",
                    serde_json::json!({}),
                ),
                scheduler_step(
                    "self_check_audit",
                    "memory",
                    "runtime.elaina",
                    "settings_write",
                    serde_json::json!({
                        "action": "record_memory_audit",
                        "event_type": "scheduler",
                        "summary": "Scheduler queued startup self-check"
                    }),
                ),
            ],
            last_task_id: None,
            last_plan_id: None,
            last_run_at: None,
            created_at: now,
            updated_at: now,
        },
        SchedulerJob {
            id: "daily_memory_consolidation".into(),
            title: "每日记忆整理：汇总可写记忆层和行动回写".into(),
            trigger: ScheduleTrigger::Interval,
            status: SchedulerJobStatus::Enabled,
            priority: 70,
            interval_minutes: Some(1440),
            idle_after_minutes: None,
            auto_execute: true,
            required_capabilities: vec!["capability.world_book_search".into()],
            memory_context: serde_json::json!({
                "purpose": "memory_consolidation",
                "layers": ["episodic_memory", "semantic_memory", "preference_memory"]
            }),
            steps: vec![
                scheduler_step(
                    "memory_profile",
                    "memory",
                    "runtime.elaina",
                    "settings_read",
                    serde_json::json!({ "scope": "memory_profile" }),
                ),
                scheduler_step(
                    "consolidation_audit",
                    "memory",
                    "runtime.elaina",
                    "settings_write",
                    serde_json::json!({
                        "action": "record_memory_audit",
                        "event_type": "scheduler",
                        "summary": "Scheduler queued daily memory consolidation checkpoint"
                    }),
                ),
            ],
            last_task_id: None,
            last_plan_id: None,
            last_run_at: None,
            created_at: now,
            updated_at: now,
        },
        SchedulerJob {
            id: "idle_proactive_greeting".into(),
            title: "空闲主动问候：根据角色状态发起轻量互动".into(),
            trigger: ScheduleTrigger::Idle,
            status: SchedulerJobStatus::Enabled,
            priority: 45,
            interval_minutes: None,
            idle_after_minutes: Some(30),
            auto_execute: true,
            required_capabilities: vec!["capability.dialogue".into()],
            memory_context: serde_json::json!({
                "purpose": "proactive_presence",
                "tone": "soft_check_in"
            }),
            steps: vec![
                scheduler_step(
                    "relationship_state",
                    "memory",
                    "runtime.elaina",
                    "settings_read",
                    serde_json::json!({ "scope": "status" }),
                ),
                scheduler_step(
                    "proactive_greeting",
                    "dialogue",
                    "engine.dialogue",
                    "dialogue_send_text",
                    serde_json::json!({
                        "text": "系统检测到一段空闲时间。请以当前角色身份发起一句轻量、不过度打扰的问候。"
                    }),
                ),
            ],
            last_task_id: None,
            last_plan_id: None,
            last_run_at: None,
            created_at: now,
            updated_at: now,
        },
        SchedulerJob {
            id: "vision_follow_up".into(),
            title: "视觉回访：把桌面/摄像头上下文纳入后续行动".into(),
            trigger: ScheduleTrigger::Manual,
            status: SchedulerJobStatus::Enabled,
            priority: 60,
            interval_minutes: None,
            idle_after_minutes: None,
            auto_execute: false,
            required_capabilities: vec![
                "capability.desktop_capture".into(),
                "capability.vision_analysis".into(),
            ],
            memory_context: serde_json::json!({
                "purpose": "visual_context_follow_up",
                "capture": "desktop_or_camera"
            }),
            steps: vec![
                scheduler_step(
                    "desktop_capture",
                    "vision",
                    "capability.desktop_capture",
                    "desktop_capture",
                    serde_json::json!({ "include_mascot": false }),
                ),
                scheduler_step(
                    "vision_analysis",
                    "vision",
                    "engine.multimodal",
                    "vision_analyze",
                    serde_json::json!({
                        "instruction": "分析最近的视觉上下文，找出是否有需要后续提醒或协助的事项。",
                        "image_paths": []
                    }),
                ),
            ],
            last_task_id: None,
            last_plan_id: None,
            last_run_at: None,
            created_at: now,
            updated_at: now,
        },
    ]
}

fn merge_scheduler_jobs(
    defaults: Vec<SchedulerJob>,
    persisted: Vec<SchedulerJob>,
) -> Vec<SchedulerJob> {
    let mut persisted_by_id: HashMap<String, SchedulerJob> = persisted
        .into_iter()
        .map(|job| (job.id.clone(), job))
        .collect();
    let mut merged = Vec::new();

    for default_job in defaults {
        if let Some(mut persisted_job) = persisted_by_id.remove(&default_job.id) {
            if persisted_job.steps.is_empty() {
                persisted_job.steps = default_job.steps;
            }
            if persisted_job.required_capabilities.is_empty() {
                persisted_job.required_capabilities = default_job.required_capabilities;
            }
            merged.push(persisted_job);
        } else {
            merged.push(default_job);
        }
    }

    merged.extend(persisted_by_id.into_values());
    merged
}

fn preserve_corrupt_scheduler_state(path: &Path, reason: &str) {
    let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
        return;
    };
    let backup_name = format!("{}.corrupt.{}", file_name, Utc::now().timestamp());
    let backup_path = path.with_file_name(backup_name);
    if let Err(error) = std::fs::copy(path, &backup_path) {
        tracing::warn!("Failed to preserve corrupt scheduler state ({reason}): {error}");
    } else {
        tracing::warn!(
            "Recovered corrupt scheduler state ({reason}); preserved copy at {}",
            backup_path.display()
        );
    }
}

fn scheduler_step(
    id: &str,
    modality: &str,
    target: &str,
    command_kind: &str,
    payload: serde_json::Value,
) -> ActionStep {
    ActionStep {
        id: id.into(),
        modality: modality.into(),
        target: target.into(),
        command_kind: command_kind.into(),
        payload,
        status: ActionStepStatus::Pending,
        result: None,
        error: None,
    }
}

fn job_due_for_tick(
    job: &SchedulerJob,
    tick: SchedulerTick,
    now: DateTime<Utc>,
    idle_minutes: Option<i64>,
    startup_already_fired: bool,
) -> bool {
    match job.trigger {
        ScheduleTrigger::Startup => {
            matches!(tick, SchedulerTick::Startup | SchedulerTick::All) && !startup_already_fired
        }
        ScheduleTrigger::Interval => {
            if !matches!(tick, SchedulerTick::Interval | SchedulerTick::All) {
                return false;
            }
            let Some(interval_minutes) = job.interval_minutes else {
                return false;
            };
            let baseline = job.last_run_at.unwrap_or(job.created_at);
            now.signed_duration_since(baseline).num_minutes() >= interval_minutes
        }
        ScheduleTrigger::Idle => {
            if !matches!(tick, SchedulerTick::Idle | SchedulerTick::All) {
                return false;
            }
            let Some(required_idle) = job.idle_after_minutes else {
                return false;
            };
            if idle_minutes.unwrap_or(0) < required_idle {
                return false;
            }
            let baseline = job.last_run_at.unwrap_or(job.created_at);
            now.signed_duration_since(baseline).num_minutes() >= required_idle
        }
        ScheduleTrigger::Manual => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scheduler_defaults_cover_daily_os_jobs() {
        let store = SchedulerStore::with_defaults();
        let jobs = store.list();

        assert!(jobs.iter().any(|job| job.id == "startup_self_check"));
        assert!(jobs
            .iter()
            .any(|job| job.id == "daily_memory_consolidation"));
        assert!(jobs.iter().any(|job| job.id == "idle_proactive_greeting"));
        assert!(jobs.iter().any(|job| job.id == "vision_follow_up"));
    }

    #[test]
    fn scheduler_tracks_last_run() {
        let store = SchedulerStore::with_defaults();
        let job = store
            .mark_run("startup_self_check", "task_1", "plan_1")
            .unwrap();

        assert_eq!(job.last_task_id.as_deref(), Some("task_1"));
        assert_eq!(job.last_plan_id.as_deref(), Some("plan_1"));
        assert!(job.last_run_at.is_some());
    }

    #[test]
    fn silent_idle_decision_records_cooldown_without_fabricating_work() {
        let store = SchedulerStore::with_defaults();
        let job = store.mark_skipped("idle_proactive_greeting").unwrap();
        assert!(job.last_run_at.is_some());
        assert!(job.last_task_id.is_none());
        assert!(job.last_plan_id.is_none());
        assert!(!store
            .due_jobs(SchedulerTick::Idle, Utc::now(), Some(90))
            .iter()
            .any(|candidate| candidate.id == "idle_proactive_greeting"));
    }

    #[test]
    fn scheduler_tick_finds_startup_job_once() {
        let store = SchedulerStore::with_defaults();
        let due = store.due_jobs(SchedulerTick::Startup, Utc::now(), None);

        assert_eq!(
            due.iter()
                .filter(|job| job.id == "startup_self_check")
                .count(),
            1
        );

        store
            .mark_run("startup_self_check", "task_1", "plan_1")
            .unwrap();
        let due_after_run = store.due_jobs(SchedulerTick::Startup, Utc::now(), None);

        assert!(!due_after_run
            .iter()
            .any(|job| job.id == "startup_self_check"));
    }

    #[test]
    fn scheduler_state_persists_policy_and_last_run() {
        let suffix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("elaina_scheduler_state_{}.json", suffix));
        let store = SchedulerStore::with_defaults();

        store.set_enabled("idle_proactive_greeting", false).unwrap();
        store
            .mark_run("startup_self_check", "task_boot", "plan_boot")
            .unwrap();
        store.persist_to_file(&path).unwrap();

        let restored = SchedulerStore::from_state_file(&path).unwrap();
        let idle = restored.get("idle_proactive_greeting").unwrap();
        let startup = restored.get("startup_self_check").unwrap();

        assert_eq!(idle.status, SchedulerJobStatus::Disabled);
        assert_eq!(startup.last_task_id.as_deref(), Some("task_boot"));
        assert_eq!(startup.last_plan_id.as_deref(), Some("plan_boot"));
        assert!(restored
            .due_jobs(SchedulerTick::Startup, Utc::now(), None)
            .iter()
            .any(|job| job.id == "startup_self_check"));

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn corrupt_scheduler_state_recovers_to_defaults_and_preserves_copy() {
        let suffix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("elaina_scheduler_state_corrupt_{}.json", suffix));
        std::fs::write(&path, "{not valid json").unwrap();

        let restored = SchedulerStore::from_state_file(&path).unwrap();
        assert!(restored.get("startup_self_check").is_some());
        assert!(restored.get("daily_memory_consolidation").is_some());

        let parent = path.parent().unwrap();
        let file_name = path.file_name().unwrap().to_string_lossy().to_string();
        let preserved = std::fs::read_dir(parent)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .find(|candidate| {
                candidate
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with(&format!("{file_name}.corrupt.")))
            });
        assert!(preserved.is_some());

        let _ = std::fs::remove_file(&path);
        if let Some(preserved) = preserved {
            let _ = std::fs::remove_file(preserved);
        }
    }
}
