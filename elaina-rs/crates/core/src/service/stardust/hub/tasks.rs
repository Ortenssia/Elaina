//! Tasks: creating them, reading them with their runs and inbox, and ending
//! them by merging a settled run or discarding the work.
use super::{lock_error, plugins::now, HubService};
use crate::domain::stardust::hub::{
    HubInboxItem, HubMerge, HubRun, HubRunEventKind, HubRunStatus, HubTaskClosure, HubTaskDraft,
    HubTaskOverview,
};
use crate::infra::hub_worker::worktree::{self, MergeOutcome};
use crate::{AppError, Result};
use serde::Serialize;
use std::collections::HashSet;
use std::path::Path;

/// A task with all its runs and inbox items.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HubTaskDetail {
    pub overview: HubTaskOverview,
    pub runs: Vec<HubRun>,
    pub inbox: Vec<HubInboxItem>,
    /// Runs whose worker process is alive, ready for a follow-up turn.
    pub live_runs: Vec<String>,
    /// Runs whose results are being computed.
    pub checking_runs: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "outcome",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum HubMergeReport {
    Merged {
        commit: String,
        task: HubTaskOverview,
    },
    Conflicts {
        files: Vec<String>,
    },
    NothingToMerge,
}

fn conflict(code: &str, message: &str) -> AppError {
    AppError::Conflict {
        code: code.into(),
        message: message.into(),
        details: serde_json::Value::Null,
    }
}

impl HubService {
    pub fn tasks(&self) -> Result<Vec<HubTaskOverview>> {
        self.store.hub_tasks()
    }

    pub fn task(&self, id: &str) -> Result<HubTaskDetail> {
        let overview = self.store.hub_task(id)?;
        let runs = self.store.hub_runs(id)?;
        let mut inbox = vec![];
        for run in &runs {
            inbox.extend(self.store.hub_run_inbox(&run.id)?);
        }
        let live = self.live.lock().map_err(lock_error)?;
        let checking = self.checking.lock().map_err(lock_error)?;
        Ok(HubTaskDetail {
            live_runs: runs
                .iter()
                .filter(|run| {
                    live.get(&run.id)
                        .is_some_and(|live| live.session().is_some())
                })
                .map(|run| run.id.clone())
                .collect(),
            checking_runs: runs
                .iter()
                .filter(|run| checking.contains(&run.id))
                .map(|run| run.id.clone())
                .collect(),
            overview,
            runs,
            inbox,
        })
    }

    pub fn create_task(&self, draft: &HubTaskDraft) -> Result<HubTaskOverview> {
        let repository = Path::new(&draft.repository);
        if !repository.is_absolute() || !repository.join(".git").exists() {
            return Err(AppError::Config(
                "请选择 Git 仓库的根目录（绝对路径）".into(),
            ));
        }
        let task = self
            .store
            .create_hub_task(&crate::interface::new_protocol_id("hub_task"), draft)?;
        let overview = self.store.hub_task(&task.id)?;
        self.emit_task_overview(&overview);
        Ok(overview)
    }

    /// Ends the task's live worker processes and removes its worktrees and
    /// branches; their unmerged changes are gone afterwards.
    async fn release(&self, task_id: &str) {
        let live: Vec<_> = self
            .live
            .lock()
            .map(|live| {
                live.values()
                    .filter(|run| run.task_id == task_id)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        for run in live {
            if let Some(session) = run.session.lock().ok().and_then(|mut s| s.take()) {
                let _ = session.close().await;
            }
            if let Ok(mut map) = self.live.lock() {
                map.remove(&run.run_id);
            }
        }
        let Ok(task) = self.store.hub_task(task_id) else {
            return;
        };
        let source = Path::new(&task.task.repository).to_path_buf();
        let mut removed = HashSet::new();
        for run in self.store.hub_runs(task_id).unwrap_or_default() {
            let Some(worktree) = run.worktree else {
                continue;
            };
            if !removed.insert(worktree.path.clone()) {
                continue;
            }
            if let Err(error) = worktree::remove(
                &self.paths.area,
                &source,
                Path::new(&worktree.path),
                &worktree.branch,
            )
            .await
            {
                tracing::warn!("Could not remove hub worktree {}: {error}", worktree.path);
            }
        }
    }

    /// Discards the task: its worktrees and branches are removed.
    pub async fn discard_task(&self, id: &str, expected_revision: u64) -> Result<HubTaskOverview> {
        let closed =
            self.store
                .close_hub_task(id, expected_revision, HubTaskClosure::Discarded, None)?;
        self.release(id).await;
        self.emit_task_overview(&closed);
        Ok(closed)
    }

    /// Deletes a done or discarded task with its runs' owned directories.
    pub fn delete_task(&self, id: &str, expected_revision: u64) -> Result<()> {
        let runs = self.store.hub_runs(id)?;
        self.store.delete_hub_task(id, expected_revision)?;
        for run in runs {
            let directory = self.paths.runs.join(&run.id);
            if directory.exists() {
                if let Err(error) = std::fs::remove_dir_all(&directory) {
                    tracing::warn!("Could not remove {}: {error}", directory.display());
                }
            }
        }
        Ok(())
    }

    /// Merges a settled run into the task's base branch as one commit, then
    /// closes the task as done. Conflicts change nothing and are reported.
    pub async fn merge(
        &self,
        task_id: &str,
        expected_revision: u64,
        run_id: &str,
    ) -> Result<HubMergeReport> {
        let overview = self.store.hub_task(task_id)?;
        let task = &overview.task;
        if task.revision != expected_revision {
            return Err(conflict(
                "WORKBENCH_HUB_TASK_STALE",
                "任务已被修改，请刷新后再试",
            ));
        }
        let run = self.store.hub_run(run_id)?;
        if run.task_id != task_id || run.status != HubRunStatus::Settled {
            return Err(conflict(
                "WORKBENCH_HUB_MERGE_RUN",
                "只能合并本任务中已完成的运行",
            ));
        }
        if self.checking.lock().map_err(lock_error)?.contains(run_id) {
            return Err(conflict("WORKBENCH_HUB_CHECKING", "验收检查仍在进行"));
        }
        if self
            .store
            .hub_runs(task_id)?
            .iter()
            .any(|other| other.status.active())
        {
            return Err(conflict(
                "WORKBENCH_HUB_RUN_ACTIVE",
                "请先停止正在进行的运行",
            ));
        }
        let worktree = run
            .worktree
            .as_ref()
            .ok_or_else(|| conflict("WORKBENCH_HUB_MERGE_RUN", "这个运行没有工作区"))?;
        let area = &self.paths.area;
        let source = Path::new(&task.repository);
        let identity = worktree::user_identity(area, source).await;
        let message = format!(
            "{}\n\nCoding Hub task {}, run {} ({}).",
            task.title, task.id, run.id, run.plugin_id
        );
        let snapshot = worktree::snapshot(
            area,
            Path::new(&worktree.path),
            &worktree.base_commit,
            &message,
            &identity,
        )
        .await?;
        let Some(commit) = snapshot.commit else {
            return Ok(HubMergeReport::NothingToMerge);
        };
        match worktree::merge(area, source, &task.base_ref, &commit, &message, &identity).await? {
            MergeOutcome::Merged { commit } => {
                let closed = self
                    .store
                    .close_hub_task(
                        task_id,
                        expected_revision,
                        HubTaskClosure::Done,
                        Some(HubMerge {
                            run_id: run.id.clone(),
                            commit: commit.clone(),
                            merged_at: now(),
                        }),
                    )
                    .map_err(|error| {
                        AppError::Other(format!("已合并为提交 {commit}，但任务未能结束：{error}"))
                    })?;
                self.release(task_id).await;
                self.emit_task_overview(&closed);
                Ok(HubMergeReport::Merged {
                    commit,
                    task: closed,
                })
            }
            MergeOutcome::Conflicts { files } => {
                let written = self.store.append_hub_run_events(
                    run_id,
                    vec![(
                        run.current_turn_id.clone(),
                        HubRunEventKind::Error {
                            message: format!("合并冲突：{}", files.join("、")),
                        },
                    )],
                )?;
                self.emit_run_events(run_id, &written);
                Ok(HubMergeReport::Conflicts { files })
            }
            MergeOutcome::NothingToMerge => Ok(HubMergeReport::NothingToMerge),
        }
    }
}
