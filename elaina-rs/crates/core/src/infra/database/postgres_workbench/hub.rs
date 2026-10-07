//! Coding Hub storage: tasks, their runs, each run's bounded transcript and
//! the inbox. Runs change only along the domain state machine; a run that
//! leaves `waiting` expires its pending inbox items in the same transaction.

use std::collections::HashMap;

use super::{from_json, to_i64, to_json, to_u64, PostgresWorkbenchRepository};
use crate::domain::stardust::hub::{
    valid_identifier, HubInboxAnswer, HubInboxDraft, HubInboxItem, HubInboxKind, HubInboxStatus,
    HubMerge, HubRun, HubRunEvent, HubRunEventKind, HubRunStatus, HubTask, HubTaskClosure,
    HubTaskDraft, HubTaskOverview, HubTaskStatus, MAX_RUN_LOG_BYTES, MAX_TEXT_EVENT_BYTES,
};
use crate::infra::database::postgres::{PgExecutor, PgTransaction};
use crate::{AppError, Result};
use serde_json::Value;
use tokio_postgres::Row;

const TASK_COLUMNS: &str =
    "id,revision,title,goal,repository,base_ref,acceptance,closed,merged,created_at,updated_at";
const RUN_COLUMNS: &str = "id,task_id,attempt,plugin_id,resume_of,status,revision,seq,worktree,\
    native_session_id,process_generation,current_turn_id,result,error,log_bytes,truncated,\
    created_at,updated_at,ended_at";
const INBOX_COLUMNS: &str = "i.id,r.task_id,i.run_id,i.turn_id,i.process_generation,i.request_id,\
    i.kind,i.request,i.status,i.revision,i.answer,i.created_at,i.settled_at";
/// Transcript events one page returns at most.
pub const MAX_RUN_EVENT_PAGE: usize = 500;

/// What startup recovery changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HubRecovery {
    pub interrupted_runs: usize,
    pub expired_items: usize,
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn missing(what: &str, id: &str) -> AppError {
    AppError::NotFound(format!("{what}「{id}」不存在"))
}

fn conflict(code: &str, message: &str) -> AppError {
    AppError::Conflict {
        code: code.into(),
        message: message.into(),
        details: Value::Null,
    }
}

fn stale_answer() -> AppError {
    conflict(
        "WORKBENCH_HUB_STALE_ANSWER",
        "这条请求已过期或已被回答，请刷新后再试",
    )
}

fn require_identifier(id: &str, what: &str) -> Result<()> {
    if !valid_identifier(id) {
        return Err(AppError::Config(format!("无效的{what}标识")));
    }
    Ok(())
}

fn optional_json<T: serde::de::DeserializeOwned>(value: Option<Value>) -> Result<Option<T>> {
    value.map(from_json).transpose()
}

fn optional_to_json<T: serde::Serialize>(value: &Option<T>) -> Result<Option<Value>> {
    value.as_ref().map(to_json).transpose()
}

fn task_from_row(row: &Row) -> Result<HubTask> {
    let closed: Option<String> = row.get(7);
    Ok(HubTask {
        id: row.get(0),
        revision: to_u64(row.get(1))?,
        title: row.get(2),
        goal: row.get(3),
        repository: row.get(4),
        base_ref: row.get(5),
        acceptance: from_json(row.get(6))?,
        closed: closed.as_deref().map(HubTaskClosure::parse).transpose()?,
        merged: optional_json(row.get(8))?,
        created_at: row.get(9),
        updated_at: row.get(10),
    })
}

fn run_from_row(row: &Row) -> Result<HubRun> {
    let attempt: i32 = row.get(2);
    let status: String = row.get(5);
    Ok(HubRun {
        id: row.get(0),
        task_id: row.get(1),
        attempt: u32::try_from(attempt)
            .map_err(|_| AppError::Database("Invalid hub run attempt".into()))?,
        plugin_id: row.get(3),
        resume_of: row.get(4),
        status: HubRunStatus::parse(&status)?,
        revision: to_u64(row.get(6))?,
        seq: to_u64(row.get(7))?,
        worktree: optional_json(row.get(8))?,
        native_session_id: row.get(9),
        process_generation: row.get(10),
        current_turn_id: row.get(11),
        result: optional_json(row.get(12))?,
        error: row.get(13),
        log_bytes: to_u64(row.get(14))?,
        truncated: row.get(15),
        created_at: row.get(16),
        updated_at: row.get(17),
        ended_at: row.get(18),
    })
}

fn event_from_row(row: &Row) -> Result<HubRunEvent> {
    Ok(HubRunEvent {
        seq: to_u64(row.get(0))?,
        turn_id: row.get(1),
        event: from_json(row.get(2))?,
        created_at: row.get(3),
    })
}

fn item_from_row(row: &Row) -> Result<HubInboxItem> {
    let kind: String = row.get(6);
    let status: String = row.get(8);
    Ok(HubInboxItem {
        id: row.get(0),
        task_id: row.get(1),
        run_id: row.get(2),
        turn_id: row.get(3),
        process_generation: row.get(4),
        request_id: from_json(row.get(5))?,
        kind: HubInboxKind::parse(&kind)?,
        request: from_json(row.get(7))?,
        status: HubInboxStatus::parse(&status)?,
        revision: to_u64(row.get(9))?,
        answer: optional_json(row.get(10))?,
        created_at: row.get(11),
        settled_at: row.get(12),
    })
}

fn lock_task(tx: &mut PgTransaction<'_>, id: &str) -> Result<HubTask> {
    let row = tx
        .query_opt(
            &format!("SELECT {TASK_COLUMNS} FROM workbench_hub_tasks WHERE id=$1 FOR UPDATE"),
            &[&id],
        )?
        .ok_or_else(|| missing("任务", id))?;
    task_from_row(&row)
}

fn lock_run(tx: &mut PgTransaction<'_>, id: &str) -> Result<HubRun> {
    let row = tx
        .query_opt(
            &format!("SELECT {RUN_COLUMNS} FROM workbench_hub_runs WHERE id=$1 FOR UPDATE"),
            &[&id],
        )?
        .ok_or_else(|| missing("运行", id))?;
    run_from_row(&row)
}

fn lock_item(tx: &mut PgTransaction<'_>, id: &str) -> Result<HubInboxItem> {
    let row = tx
        .query_opt(
            &format!(
                "SELECT {INBOX_COLUMNS} FROM workbench_hub_inbox i
                 JOIN workbench_hub_runs r ON r.id=i.run_id WHERE i.id=$1 FOR UPDATE OF i"
            ),
            &[&id],
        )?
        .ok_or_else(|| missing("收件", id))?;
    item_from_row(&row)
}

fn latest_run(tx: &mut PgTransaction<'_>, task_id: &str) -> Result<Option<HubRun>> {
    tx.query_opt(
        &format!(
            "SELECT {RUN_COLUMNS} FROM workbench_hub_runs WHERE task_id=$1
             ORDER BY attempt DESC LIMIT 1"
        ),
        &[&task_id],
    )?
    .as_ref()
    .map(run_from_row)
    .transpose()
}

fn overview(task: HubTask, latest_run: Option<HubRun>) -> HubTaskOverview {
    HubTaskOverview {
        status: HubTaskStatus::derive(task.closed, latest_run.as_ref().map(|run| run.status)),
        task,
        latest_run,
    }
}

fn load_overview(tx: &mut PgTransaction<'_>, task_id: &str) -> Result<HubTaskOverview> {
    let row = tx
        .query_opt(
            &format!("SELECT {TASK_COLUMNS} FROM workbench_hub_tasks WHERE id=$1"),
            &[&task_id],
        )?
        .ok_or_else(|| missing("任务", task_id))?;
    let task = task_from_row(&row)?;
    let latest = latest_run(tx, task_id)?;
    Ok(overview(task, latest))
}

fn touch_task(tx: &mut PgTransaction<'_>, task_id: &str, stamp: &str) -> Result<()> {
    tx.execute(
        "UPDATE workbench_hub_tasks SET updated_at=$2 WHERE id=$1",
        &[&task_id, &stamp],
    )?;
    Ok(())
}

fn expire_pending(tx: &mut PgTransaction<'_>, run_id: &str, stamp: &str) -> Result<u64> {
    tx.execute(
        "UPDATE workbench_hub_inbox SET status='expired',revision=revision+1,settled_at=$2
         WHERE run_id=$1 AND status='pending'",
        &[&run_id, &stamp],
    )
}

fn write_run(tx: &mut PgTransaction<'_>, run: &HubRun) -> Result<()> {
    tx.execute(
        "UPDATE workbench_hub_runs SET status=$2,revision=$3,worktree=$4,native_session_id=$5,
             process_generation=$6,current_turn_id=$7,result=$8,error=$9,updated_at=$10,ended_at=$11
         WHERE id=$1",
        &[
            &run.id,
            &run.status.as_str(),
            &to_i64(run.revision)?,
            &optional_to_json(&run.worktree)?,
            &run.native_session_id,
            &run.process_generation,
            &run.current_turn_id,
            &optional_to_json(&run.result)?,
            &run.error,
            &run.updated_at,
            &run.ended_at,
        ],
    )?;
    Ok(())
}

fn insert_event(
    tx: &mut PgTransaction<'_>,
    run: &mut HubRun,
    turn_id: &Option<String>,
    event: HubRunEventKind,
    stamp: &str,
) -> Result<HubRunEvent> {
    let json = to_json(&event)?;
    run.seq += 1;
    run.log_bytes += json.to_string().len() as u64;
    tx.execute(
        "INSERT INTO workbench_hub_run_events(run_id,seq,turn_id,event,created_at)
         VALUES($1,$2,$3,$4,$5)",
        &[&run.id, &to_i64(run.seq)?, turn_id, &json, &stamp],
    )?;
    Ok(HubRunEvent {
        seq: run.seq,
        turn_id: turn_id.clone(),
        event,
        created_at: stamp.to_owned(),
    })
}

/// Appends to a locked run's transcript: text extends the turn's last text
/// row, and past the size limit only prompts and terminal events are kept,
/// after one `truncated` marker. Returns every row added or extended.
fn append_locked(
    tx: &mut PgTransaction<'_>,
    run: &mut HubRun,
    events: Vec<(Option<String>, HubRunEventKind)>,
) -> Result<Vec<HubRunEvent>> {
    let stamp = now();
    let mut written: Vec<HubRunEvent> = Vec::new();
    for (turn_id, event) in events {
        if let Some(turn) = &turn_id {
            require_identifier(turn, "轮次")?;
        }
        let event = event.clipped();
        if let HubRunEventKind::Text { text } = &event {
            let last = tx
                .query_opt(
                    "SELECT turn_id,event,created_at FROM workbench_hub_run_events
                     WHERE run_id=$1 AND seq=$2",
                    &[&run.id, &to_i64(run.seq)?],
                )?
                .map(|row| -> Result<_> {
                    Ok((
                        row.get::<_, Option<String>>(0),
                        from_json::<HubRunEventKind>(row.get(1))?,
                        row.get::<_, String>(2),
                    ))
                })
                .transpose()?;
            if let Some((last_turn, HubRunEventKind::Text { text: previous }, created_at)) = last {
                if last_turn == turn_id
                    && !run.truncated
                    && previous.len() + text.len() <= MAX_TEXT_EVENT_BYTES
                    && run.log_bytes + text.len() as u64 <= MAX_RUN_LOG_BYTES
                {
                    let joined = HubRunEventKind::Text {
                        text: previous + text,
                    };
                    tx.execute(
                        "UPDATE workbench_hub_run_events SET event=$3 WHERE run_id=$1 AND seq=$2",
                        &[&run.id, &to_i64(run.seq)?, &to_json(&joined)?],
                    )?;
                    run.log_bytes += text.len() as u64;
                    let row = HubRunEvent {
                        seq: run.seq,
                        turn_id: turn_id.clone(),
                        event: joined,
                        created_at,
                    };
                    match written.last_mut() {
                        Some(previous) if previous.seq == row.seq => *previous = row,
                        _ => written.push(row),
                    }
                    continue;
                }
            }
        }
        let size = to_json(&event)?.to_string().len() as u64;
        if !event.always_kept() && (run.truncated || run.log_bytes + size > MAX_RUN_LOG_BYTES) {
            if !run.truncated {
                run.truncated = true;
                written.push(insert_event(
                    tx,
                    run,
                    &turn_id,
                    HubRunEventKind::Truncated,
                    &stamp,
                )?);
            }
            continue;
        }
        written.push(insert_event(tx, run, &turn_id, event, &stamp)?);
    }
    tx.execute(
        "UPDATE workbench_hub_runs SET seq=$2,log_bytes=$3,truncated=$4 WHERE id=$1",
        &[
            &run.id,
            &to_i64(run.seq)?,
            &to_i64(run.log_bytes)?,
            &run.truncated,
        ],
    )?;
    Ok(written)
}

impl PostgresWorkbenchRepository {
    pub fn create_hub_task(&self, id: &str, draft: &HubTaskDraft) -> Result<HubTask> {
        require_identifier(id, "任务")?;
        draft.validate()?;
        let mut connection = self.database.connection()?;
        let stamp = now();
        let row = connection
            .query_opt(
                &format!(
                    "INSERT INTO workbench_hub_tasks({TASK_COLUMNS})
                     VALUES($1,1,$2,$3,$4,$5,$6,NULL,NULL,$7,$7)
                     ON CONFLICT(id) DO NOTHING RETURNING {TASK_COLUMNS}"
                ),
                &[
                    &id,
                    &draft.title,
                    &draft.goal,
                    &draft.repository,
                    &draft.base_ref,
                    &to_json(&draft.acceptance)?,
                    &stamp,
                ],
            )?
            .ok_or_else(|| conflict("WORKBENCH_HUB_TASK_EXISTS", "任务标识已被使用"))?;
        task_from_row(&row)
    }

    pub fn hub_task(&self, id: &str) -> Result<HubTaskOverview> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let found = load_overview(&mut tx, id)?;
        tx.commit()?;
        Ok(found)
    }

    /// Every task with its latest run, most recently active first.
    pub fn hub_tasks(&self) -> Result<Vec<HubTaskOverview>> {
        let mut connection = self.database.connection()?;
        let tasks = connection
            .query(
                &format!(
                    "SELECT {TASK_COLUMNS} FROM workbench_hub_tasks ORDER BY updated_at DESC,id"
                ),
                &[],
            )?
            .iter()
            .map(task_from_row)
            .collect::<Result<Vec<_>>>()?;
        let mut latest: HashMap<String, HubRun> = connection
            .query(
                &format!(
                    "SELECT DISTINCT ON (task_id) {RUN_COLUMNS} FROM workbench_hub_runs
                     ORDER BY task_id,attempt DESC"
                ),
                &[],
            )?
            .iter()
            .map(|row| run_from_row(row).map(|run| (run.task_id.clone(), run)))
            .collect::<Result<_>>()?;
        Ok(tasks
            .into_iter()
            .map(|task| {
                let run = latest.remove(&task.id);
                overview(task, run)
            })
            .collect())
    }

    /// Closes an open task with no active run. `Done` names the settled run
    /// that was merged; `Discarded` names none.
    pub fn close_hub_task(
        &self,
        id: &str,
        expected_revision: u64,
        closure: HubTaskClosure,
        merged: Option<HubMerge>,
    ) -> Result<HubTaskOverview> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let task = lock_task(&mut tx, id)?;
        if task.revision != expected_revision {
            return Err(conflict(
                "WORKBENCH_HUB_TASK_STALE",
                "任务已被修改，请刷新后再试",
            ));
        }
        if task.closed.is_some() {
            return Err(conflict("WORKBENCH_HUB_TASK_CLOSED", "任务已经结束"));
        }
        if latest_run(&mut tx, id)?.is_some_and(|run| run.status.active()) {
            return Err(conflict(
                "WORKBENCH_HUB_RUN_ACTIVE",
                "请先停止正在进行的运行",
            ));
        }
        match (closure, &merged) {
            (HubTaskClosure::Discarded, None) => {}
            (HubTaskClosure::Done, Some(merge)) => {
                require_identifier(&merge.commit, "提交")?;
                let run = lock_run(&mut tx, &merge.run_id)?;
                if run.task_id != id || run.status != HubRunStatus::Settled {
                    return Err(conflict(
                        "WORKBENCH_HUB_MERGE_RUN",
                        "只能合并本任务中已完成的运行",
                    ));
                }
            }
            _ => {
                return Err(AppError::Other(
                    "A done hub task names its merge; a discarded one does not".into(),
                ))
            }
        }
        tx.execute(
            "UPDATE workbench_hub_tasks SET closed=$2,merged=$3,revision=revision+1,updated_at=$4
             WHERE id=$1",
            &[&id, &closure.as_str(), &optional_to_json(&merged)?, &now()],
        )?;
        let closed = load_overview(&mut tx, id)?;
        tx.commit()?;
        Ok(closed)
    }

    /// Deletes a closed task with its runs, transcripts and inbox items.
    pub fn delete_hub_task(&self, id: &str, expected_revision: u64) -> Result<()> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let task = lock_task(&mut tx, id)?;
        if task.revision != expected_revision {
            return Err(conflict(
                "WORKBENCH_HUB_TASK_STALE",
                "任务已被修改，请刷新后再试",
            ));
        }
        if task.closed.is_none() {
            return Err(conflict("WORKBENCH_HUB_TASK_OPEN", "请先完成或放弃任务"));
        }
        tx.execute("DELETE FROM workbench_hub_tasks WHERE id=$1", &[&id])?;
        tx.commit()
    }

    /// Queues the task's next attempt. `resume_of` names an earlier run of the
    /// task whose native session the new run continues.
    pub fn create_hub_run(
        &self,
        task_id: &str,
        run_id: &str,
        plugin_id: &str,
        resume_of: Option<&str>,
    ) -> Result<HubRun> {
        require_identifier(run_id, "运行")?;
        require_identifier(plugin_id, "插件")?;
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let task = lock_task(&mut tx, task_id)?;
        if task.closed.is_some() {
            return Err(conflict("WORKBENCH_HUB_TASK_CLOSED", "任务已经结束"));
        }
        let latest = latest_run(&mut tx, task_id)?;
        if latest.as_ref().is_some_and(|run| run.status.active()) {
            return Err(conflict(
                "WORKBENCH_HUB_RUN_ACTIVE",
                "任务已有正在进行的运行",
            ));
        }
        if let Some(previous) = resume_of {
            let previous = lock_run(&mut tx, previous)?;
            if previous.task_id != task_id || previous.native_session_id.is_none() {
                return Err(conflict(
                    "WORKBENCH_HUB_RESUME",
                    "只能恢复本任务中留有原生会话的运行",
                ));
            }
        }
        let attempt = latest.map_or(1, |run| run.attempt + 1);
        let stamp = now();
        let row = tx
            .query_opt(
                &format!(
                    "INSERT INTO workbench_hub_runs({RUN_COLUMNS})
                     VALUES($1,$2,$3,$4,$5,'queued',1,0,NULL,NULL,NULL,NULL,NULL,NULL,0,false,$6,$6,NULL)
                     ON CONFLICT(id) DO NOTHING RETURNING {RUN_COLUMNS}"
                ),
                &[
                    &run_id,
                    &task_id,
                    &(attempt as i32),
                    &plugin_id,
                    &resume_of,
                    &stamp,
                ],
            )?
            .ok_or_else(|| conflict("WORKBENCH_HUB_RUN_EXISTS", "运行标识已被使用"))?;
        let run = run_from_row(&row)?;
        tx.execute(
            "UPDATE workbench_hub_tasks SET revision=revision+1,updated_at=$2 WHERE id=$1",
            &[&task_id, &stamp],
        )?;
        tx.commit()?;
        Ok(run)
    }

    pub fn hub_run(&self, id: &str) -> Result<HubRun> {
        let mut connection = self.database.connection()?;
        let row = connection
            .query_opt(
                &format!("SELECT {RUN_COLUMNS} FROM workbench_hub_runs WHERE id=$1"),
                &[&id],
            )?
            .ok_or_else(|| missing("运行", id))?;
        run_from_row(&row)
    }

    /// Runs in any of `statuses`, oldest first.
    pub fn hub_runs_with_status(&self, statuses: &[HubRunStatus]) -> Result<Vec<HubRun>> {
        let names: Vec<&str> = statuses.iter().map(|status| status.as_str()).collect();
        let mut connection = self.database.connection()?;
        connection
            .query(
                &format!(
                    "SELECT {RUN_COLUMNS} FROM workbench_hub_runs WHERE status=ANY($1)
                     ORDER BY created_at,id"
                ),
                &[&names],
            )?
            .iter()
            .map(run_from_row)
            .collect()
    }

    /// A task's runs, first attempt first.
    pub fn hub_runs(&self, task_id: &str) -> Result<Vec<HubRun>> {
        let mut connection = self.database.connection()?;
        connection
            .query(
                &format!(
                    "SELECT {RUN_COLUMNS} FROM workbench_hub_runs WHERE task_id=$1 ORDER BY attempt"
                ),
                &[&task_id],
            )?
            .iter()
            .map(run_from_row)
            .collect()
    }

    /// Applies `change` to a run under its row lock. User actions pass the
    /// revision they saw; the worker loop that owns the run passes `None`.
    pub fn update_hub_run(
        &self,
        id: &str,
        expected_revision: Option<u64>,
        change: impl FnOnce(&mut HubRun) -> Result<()>,
    ) -> Result<HubRun> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let before = lock_run(&mut tx, id)?;
        if expected_revision.is_some_and(|revision| revision != before.revision) {
            return Err(conflict(
                "WORKBENCH_HUB_RUN_STALE",
                "运行已变化，请刷新后再试",
            ));
        }
        if before.status.ended() {
            return Err(conflict("WORKBENCH_HUB_RUN_STATE", "运行已经结束"));
        }
        let mut after = before.clone();
        change(&mut after)?;
        HubRun::check_change(&before, &after)?;
        let stamp = now();
        if after.status.active() && !before.status.active() {
            let task = lock_task(&mut tx, &after.task_id)?;
            let latest = latest_run(&mut tx, &after.task_id)?;
            if task.closed.is_some() || latest.is_none_or(|run| run.id != after.id) {
                return Err(conflict(
                    "WORKBENCH_HUB_RUN_STATE",
                    "只有未结束任务的最新运行可以继续",
                ));
            }
        }
        if after.status != HubRunStatus::Waiting {
            expire_pending(&mut tx, id, &stamp)?;
        }
        after.revision = before.revision + 1;
        after.updated_at = stamp.clone();
        after.ended_at = if after.status.ended() {
            Some(stamp.clone())
        } else {
            None
        };
        write_run(&mut tx, &after)?;
        if after.status != before.status {
            touch_task(&mut tx, &after.task_id, &stamp)?;
        }
        tx.commit()?;
        Ok(after)
    }

    /// Appends transcript events, each with the turn it belongs to.
    pub fn append_hub_run_events(
        &self,
        run_id: &str,
        events: Vec<(Option<String>, HubRunEventKind)>,
    ) -> Result<Vec<HubRunEvent>> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let mut run = lock_run(&mut tx, run_id)?;
        let written = append_locked(&mut tx, &mut run, events)?;
        tx.commit()?;
        Ok(written)
    }

    /// Transcript events after `after_seq`, oldest first.
    pub fn hub_run_events(
        &self,
        run_id: &str,
        after_seq: u64,
        limit: usize,
    ) -> Result<Vec<HubRunEvent>> {
        let limit = limit.clamp(1, MAX_RUN_EVENT_PAGE) as i64;
        let mut connection = self.database.connection()?;
        connection
            .query(
                "SELECT seq,turn_id,event,created_at FROM workbench_hub_run_events
                 WHERE run_id=$1 AND seq>$2 ORDER BY seq LIMIT $3",
                &[&run_id, &to_i64(after_seq)?, &limit],
            )?
            .iter()
            .map(event_from_row)
            .collect()
    }

    /// Records a worker's request. The run must be running or waiting in the
    /// same process generation and turn; it then waits for the answer.
    pub fn open_hub_inbox_item(
        &self,
        draft: &HubInboxDraft,
    ) -> Result<(HubInboxItem, HubRun, Vec<HubRunEvent>)> {
        draft.validate()?;
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let mut run = lock_run(&mut tx, &draft.run_id)?;
        if !matches!(run.status, HubRunStatus::Running | HubRunStatus::Waiting)
            || run.process_generation.as_deref() != Some(draft.process_generation.as_str())
            || run.current_turn_id.as_deref() != Some(draft.turn_id.as_str())
        {
            return Err(conflict(
                "WORKBENCH_HUB_STALE_REQUEST",
                "请求不属于运行的当前进程与轮次",
            ));
        }
        let stamp = now();
        let inserted = tx.execute(
            "INSERT INTO workbench_hub_inbox(id,run_id,turn_id,process_generation,request_id,kind,
                 request,status,revision,answer,created_at,settled_at)
             VALUES($1,$2,$3,$4,$5,$6,$7,'pending',1,NULL,$8,NULL) ON CONFLICT DO NOTHING",
            &[
                &draft.id,
                &draft.run_id,
                &draft.turn_id,
                &draft.process_generation,
                &to_json(&draft.request_id)?,
                &draft.kind.as_str(),
                &to_json(&draft.request)?,
                &stamp,
            ],
        )?;
        if inserted == 0 {
            return Err(conflict("WORKBENCH_HUB_INBOX_EXISTS", "这条请求已经记录"));
        }
        if run.status == HubRunStatus::Running {
            run.status = HubRunStatus::Waiting;
            run.revision += 1;
            run.updated_at = stamp.clone();
            write_run(&mut tx, &run)?;
            touch_task(&mut tx, &run.task_id, &stamp)?;
        }
        let events = append_locked(
            &mut tx,
            &mut run,
            vec![(
                Some(draft.turn_id.clone()),
                HubRunEventKind::Inbox {
                    item_id: draft.id.clone(),
                    item_kind: draft.kind,
                },
            )],
        )?;
        let item = lock_item(&mut tx, &draft.id)?;
        tx.commit()?;
        Ok((item, run, events))
    }

    /// Records the user's answer. It binds to the item's revision and to the
    /// worker process that asked; the run runs again once nothing else is
    /// pending.
    pub fn answer_hub_inbox_item(
        &self,
        id: &str,
        expected_revision: u64,
        process_generation: &str,
        answer: &HubInboxAnswer,
    ) -> Result<(HubInboxItem, HubRun)> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let run_id: String = tx
            .query_opt("SELECT run_id FROM workbench_hub_inbox WHERE id=$1", &[&id])?
            .ok_or_else(|| missing("收件", id))?
            .get(0);
        let mut run = lock_run(&mut tx, &run_id)?;
        let item = lock_item(&mut tx, id)?;
        if item.status != HubInboxStatus::Pending
            || item.revision != expected_revision
            || item.process_generation != process_generation
            || run.status != HubRunStatus::Waiting
            || run.process_generation.as_deref() != Some(process_generation)
            || run.current_turn_id.as_deref() != Some(item.turn_id.as_str())
        {
            return Err(stale_answer());
        }
        item.check_answer(answer)?;
        let stamp = now();
        tx.execute(
            "UPDATE workbench_hub_inbox SET status='answered',revision=revision+1,answer=$2,
                 settled_at=$3 WHERE id=$1",
            &[&id, &to_json(answer)?, &stamp],
        )?;
        let pending: i64 = tx
            .query_opt(
                "SELECT count(*) FROM workbench_hub_inbox WHERE run_id=$1 AND status='pending'",
                &[&run_id],
            )?
            .map(|row| row.get(0))
            .unwrap_or(0);
        if pending == 0 {
            run.status = HubRunStatus::Running;
            run.revision += 1;
            run.updated_at = stamp.clone();
            write_run(&mut tx, &run)?;
            touch_task(&mut tx, &run.task_id, &stamp)?;
        }
        let answered = lock_item(&mut tx, id)?;
        tx.commit()?;
        Ok((answered, run))
    }

    /// Marks an answered item whose answer could not reach the worker.
    pub fn mark_hub_inbox_undelivered(&self, id: &str) -> Result<HubInboxItem> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let item = lock_item(&mut tx, id)?;
        if item.status != HubInboxStatus::Answered {
            return Err(conflict(
                "WORKBENCH_HUB_INBOX_STATE",
                "只有已回答的请求可以标记",
            ));
        }
        tx.execute(
            "UPDATE workbench_hub_inbox SET status='delivery_failed',revision=revision+1
             WHERE id=$1",
            &[&id],
        )?;
        let marked = lock_item(&mut tx, id)?;
        tx.commit()?;
        Ok(marked)
    }

    pub fn hub_inbox_item(&self, id: &str) -> Result<HubInboxItem> {
        let mut connection = self.database.connection()?;
        let row = connection
            .query_opt(
                &format!(
                    "SELECT {INBOX_COLUMNS} FROM workbench_hub_inbox i
                     JOIN workbench_hub_runs r ON r.id=i.run_id WHERE i.id=$1"
                ),
                &[&id],
            )?
            .ok_or_else(|| missing("收件", id))?;
        item_from_row(&row)
    }

    /// Every pending item across runs, oldest first.
    pub fn pending_hub_inbox(&self) -> Result<Vec<HubInboxItem>> {
        let mut connection = self.database.connection()?;
        connection
            .query(
                &format!(
                    "SELECT {INBOX_COLUMNS} FROM workbench_hub_inbox i
                     JOIN workbench_hub_runs r ON r.id=i.run_id
                     WHERE i.status='pending' ORDER BY i.created_at,i.id"
                ),
                &[],
            )?
            .iter()
            .map(item_from_row)
            .collect()
    }

    /// A run's items, oldest first.
    pub fn hub_run_inbox(&self, run_id: &str) -> Result<Vec<HubInboxItem>> {
        let mut connection = self.database.connection()?;
        connection
            .query(
                &format!(
                    "SELECT {INBOX_COLUMNS} FROM workbench_hub_inbox i
                     JOIN workbench_hub_runs r ON r.id=i.run_id
                     WHERE i.run_id=$1 ORDER BY i.created_at,i.id"
                ),
                &[&run_id],
            )?
            .iter()
            .map(item_from_row)
            .collect()
    }

    /// Startup recovery: no worker process survives a restart. Active runs
    /// become interrupted, pending items expire, every process generation is
    /// cleared, and nothing is replayed.
    pub fn recover_hub(&self, reason: &str) -> Result<HubRecovery> {
        let mut connection = self.database.connection()?;
        let mut tx = connection.transaction()?;
        let stamp = now();
        let interrupted = tx.query(
            "UPDATE workbench_hub_runs SET status='interrupted',error=$1,process_generation=NULL,
                 revision=revision+1,updated_at=$2,ended_at=$2
             WHERE status IN ('queued','starting','running','waiting') RETURNING task_id",
            &[&reason, &stamp],
        )?;
        tx.execute(
            "UPDATE workbench_hub_runs SET process_generation=NULL,revision=revision+1,updated_at=$1
             WHERE process_generation IS NOT NULL",
            &[&stamp],
        )?;
        let expired = tx.execute(
            "UPDATE workbench_hub_inbox SET status='expired',revision=revision+1,settled_at=$1
             WHERE status='pending'",
            &[&stamp],
        )?;
        for row in &interrupted {
            let task_id: String = row.get(0);
            touch_task(&mut tx, &task_id, &stamp)?;
        }
        tx.commit()?;
        Ok(HubRecovery {
            interrupted_runs: interrupted.len(),
            expired_items: expired as usize,
        })
    }
}

#[cfg(test)]
mod tests;
