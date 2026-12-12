use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::RwLock;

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
    #[serde(default)]
    pub required_capabilities: Vec<String>,
    #[serde(default)]
    pub memory_context: serde_json::Value,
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
            version: "scheduler-state-v2".into(),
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

    pub fn mark_run(&self, id: &str) -> Option<SchedulerJob> {
        let mut jobs = self.jobs.write().unwrap();
        let job = jobs.iter_mut().find(|job| job.id == id)?;
        let now = Utc::now();
        job.last_run_at = Some(now);
        job.updated_at = now;
        if job.trigger == ScheduleTrigger::Startup {
            self.startup_fired.write().unwrap().insert(id.to_string());
        }
        Some(job.clone())
    }

    /// Record a considered idle opportunity without triggering speech.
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

fn default_scheduler_jobs() -> Vec<SchedulerJob> {
    let now = Utc::now();
    vec![
        SchedulerJob {
            id: "startup_self_check".into(),
            title: "启动自检：检查服务与记忆状态".into(),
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
            last_run_at: None,
            created_at: now,
            updated_at: now,
        },
        SchedulerJob {
            id: "daily_memory_consolidation".into(),
            title: "每日记忆整理：记录记忆检查点".into(),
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
            idle_after_minutes: Some(10),
            auto_execute: true,
            required_capabilities: vec!["capability.dialogue".into()],
            memory_context: serde_json::json!({
                "purpose": "proactive_presence",
                "tone": "soft_check_in"
            }),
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
            if persisted_job.required_capabilities.is_empty() {
                persisted_job.required_capabilities = default_job.required_capabilities;
            }
            if persisted_job.id == "idle_proactive_greeting"
                && persisted_job.idle_after_minutes == Some(30)
            {
                persisted_job.idle_after_minutes = default_job.idle_after_minutes;
            }
            merged.push(persisted_job);
        } else {
            merged.push(default_job);
        }
    }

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
    fn silent_idle_decision_records_cooldown_without_fabricating_work() {
        let store = SchedulerStore::with_defaults();
        let job = store.mark_skipped("idle_proactive_greeting").unwrap();
        assert!(job.last_run_at.is_some());
        assert!(!store
            .due_jobs(SchedulerTick::Idle, Utc::now(), Some(90))
            .iter()
            .any(|candidate| candidate.id == "idle_proactive_greeting"));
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
        store.mark_run("startup_self_check").unwrap();
        store.persist_to_file(&path).unwrap();

        let restored = SchedulerStore::from_state_file(&path).unwrap();
        let idle = restored.get("idle_proactive_greeting").unwrap();
        let startup = restored.get("startup_self_check").unwrap();

        assert_eq!(idle.status, SchedulerJobStatus::Disabled);
        assert!(startup.last_run_at.is_some());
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

        let _ = std::fs::remove_file(path);
        if let Some(preserved) = preserved {
            let _ = std::fs::remove_file(preserved);
        }
    }
}
