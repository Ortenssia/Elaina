//! Hidden acceptance for the Coding Hub through its settings protocol: this
//! executable as a custom ACP plugin (`--acp-fixture-agent`), two parallel
//! runs on a temporary repository (an allowed and a denied edit), a merge,
//! a run with nothing to merge, a conflict and a discard, and the companion
//! notices those runs send.
use super::stardust_workbench::{command, write};
use crate::infra::hub_worker::worktree::{git, GitArea};
use crate::interface::command::CommandKind;
use crate::interface::event_types::AppEvent;
use crate::runtime::AppRuntime;
use crate::{AppError, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn require(value: bool, message: &str) -> Result<()> {
    if value {
        Ok(())
    } else {
        Err(AppError::Other(format!("Coding Hub fixture: {message}")))
    }
}

async fn read(runtime: &AppRuntime, scope: &str, extra: Value) -> Result<Value> {
    let mut payload = json!({"scope": scope});
    if let (Some(payload), Some(extra)) = (payload.as_object_mut(), extra.as_object()) {
        payload.extend(extra.clone());
    }
    command(runtime, CommandKind::SettingsRead, payload).await
}

async fn task(runtime: &AppRuntime, id: &str) -> Result<Value> {
    read(runtime, "stardust_hub_task", json!({"task_id": id})).await
}

/// Waits until `done` holds for the task's detail.
pub(super) async fn wait(
    runtime: &AppRuntime,
    id: &str,
    what: &str,
    done: impl Fn(&Value) -> bool,
) -> Result<Value> {
    for _ in 0..600 {
        let detail = task(runtime, id).await?;
        if done(&detail) {
            return Ok(detail);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Err(AppError::Other(format!(
        "Coding Hub fixture: task {id} never became {what}: {}",
        task(runtime, id).await?
    )))
}

pub(super) fn run_status(detail: &Value) -> &str {
    detail["runs"][0]["status"].as_str().unwrap_or_default()
}

pub(super) fn checked(detail: &Value, commands: usize) -> bool {
    run_status(detail) == "settled"
        && detail["checkingRuns"].as_array().is_some_and(Vec::is_empty)
        && detail["runs"][0]["result"]["diff"].is_object()
        && detail["runs"][0]["result"]["acceptance"]
            .as_array()
            .is_some_and(|results| results.len() == commands)
}

async fn create(
    runtime: &AppRuntime,
    repository: &Path,
    goal: &str,
    acceptance: &[&str],
) -> Result<String> {
    let created = write(
        runtime,
        json!({"action": "stardust_hub_task_create", "task": {
            "title": format!("Fixture {goal}"), "goal": goal,
            "repository": repository, "baseRef": "main", "acceptance": acceptance
        }}),
    )
    .await?;
    created["task"]["id"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| AppError::Other("Coding Hub fixture: no task id".into()))
}

async fn start(runtime: &AppRuntime, task_id: &str) -> Result<()> {
    write(
        runtime,
        json!({"action": "stardust_hub_run_start", "task_id": task_id, "plugin_id": "fixture-agent"}),
    )
    .await
    .map(|_| ())
}

async fn answer(runtime: &AppRuntime, detail: &Value, option: &str) -> Result<()> {
    let item = &detail["inbox"][0];
    write(
        runtime,
        json!({"action": "stardust_hub_inbox_answer", "item_id": item["id"],
               "expected_revision": item["revision"], "answer": {"optionId": option, "text": null}}),
    )
    .await
    .map(|_| ())
}

async fn merge(runtime: &AppRuntime, detail: &Value) -> Result<Value> {
    write(
        runtime,
        json!({"action": "stardust_hub_task_merge", "task_id": detail["overview"]["task"]["id"],
               "expected_revision": detail["overview"]["task"]["revision"],
               "run_id": detail["runs"][0]["id"]}),
    )
    .await
}

pub(super) async fn commit(area: &GitArea, directory: &Path, message: &str) -> Result<()> {
    git(area, directory, &["add", "-A"]).await?;
    git(
        area,
        directory,
        &[
            "-c",
            "user.name=Hub Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--quiet",
            "-m",
            message,
        ],
    )
    .await?;
    Ok(())
}

/// Collects the companion notices sent while the scenario runs.
fn collect_notices(runtime: &AppRuntime) -> (Arc<Mutex<Vec<Value>>>, tokio::task::JoinHandle<()>) {
    let notices = Arc::new(Mutex::new(Vec::new()));
    let mut events = runtime.event_bus.subscribe();
    let sink = notices.clone();
    let task = tokio::spawn(async move {
        loop {
            match events.recv().await {
                Ok(AppEvent::Object(event)) if event.payload["event"] == "hub_notice" => {
                    if let Ok(mut notices) = sink.lock() {
                        notices.push(event.payload["notice"].clone());
                    }
                }
                Ok(_) => {}
                Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                    if let Ok(mut notices) = sink.lock() {
                        notices.push(json!({"kind": "lagged", "skipped": skipped}));
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    });
    (notices, task)
}

/// How many notices of each kind arrived, once `expected` have.
async fn notice_counts(notices: &Mutex<Vec<Value>>, expected: usize) -> Result<Value> {
    for _ in 0..100 {
        let sent = notices.lock().map(|sent| sent.clone()).unwrap_or_default();
        if sent.len() >= expected {
            let count = |kind: &str| sent.iter().filter(|notice| notice["kind"] == kind).count();
            return Ok(json!({"needsInput": count("needs_input"), "review": count("review"),
                             "failed": count("failed"), "lagged": count("lagged"),
                             "reviewsPassing": sent.iter().filter(|notice| notice["kind"] == "review" && notice["passed"] == 1).count()}));
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    Err(AppError::Other(format!(
        "Coding Hub fixture: expected {expected} notices, got {:?}",
        notices.lock().map(|sent| sent.clone()).unwrap_or_default()
    )))
}

pub async fn run(runtime: &AppRuntime, root: &Path) -> Result<Value> {
    let (notices, collector) = collect_notices(runtime);
    let result = scenario(runtime, root, &notices).await;
    collector.abort();
    result
}

async fn scenario(runtime: &AppRuntime, root: &Path, notices: &Mutex<Vec<Value>>) -> Result<Value> {
    let scratch = root.join("hub-fixture");
    let area = GitArea {
        control: scratch.join("git"),
        worktrees: scratch.join("unused"),
        user_config: false,
    };
    let repository: PathBuf = scratch.join("repository");
    std::fs::create_dir_all(&repository)?;
    git(
        &area,
        &repository,
        &["init", "--quiet", "--initial-branch=main"],
    )
    .await?;
    std::fs::write(repository.join("tracked.txt"), "base\n")?;
    commit(&area, &repository, "base").await?;
    let repository = repository.canonicalize()?;

    let executable = std::env::current_exe()?;
    write(
        runtime,
        json!({"action": "stardust_hub_worker_custom_save", "plugin_id": "fixture-agent",
               "expected_revision": null,
               "custom": {"name": "Fixture agent", "manifest": {
                   "protocol": "acp", "args": ["--acp-fixture-agent"], "executable": executable,
                   "login": {"preferred": "own", "own": true}
               }},
               "choice": {"enabled": true, "login": "own", "route": null, "settings": {}}}),
    )
    .await?;
    let probed = write(
        runtime,
        json!({"action": "stardust_hub_worker_probe", "plugin_id": "fixture-agent"}),
    )
    .await?;
    require(
        probed["probe"]["health"] == "degraded",
        "a custom plugin is untested",
    )?;
    require(
        probed["probe"]["resume"] == true,
        "the fixture agent can resume",
    )?;
    let workers = read(runtime, "stardust_hub_workers", json!({})).await?;
    require(
        workers.as_array().map(Vec::len) == Some(5),
        "four presets and the custom plugin are listed",
    )?;

    // Two runs in parallel: an allowed and a denied edit.
    let allowed = create(
        runtime,
        &repository,
        "edit alpha.txt",
        &["git status --short"],
    )
    .await?;
    let denied = create(runtime, &repository, "edit beta.txt", &[]).await?;
    start(runtime, &allowed).await?;
    start(runtime, &denied).await?;
    let waiting_allowed =
        wait(runtime, &allowed, "waiting", |d| run_status(d) == "waiting").await?;
    let waiting_denied = wait(runtime, &denied, "waiting", |d| run_status(d) == "waiting").await?;
    let inbox = read(runtime, "stardust_hub_inbox", json!({})).await?;
    require(
        inbox.as_array().map(Vec::len) == Some(2),
        "both runs ask at once",
    )?;
    answer(runtime, &waiting_allowed, "allow").await?;
    answer(runtime, &waiting_denied, "reject").await?;
    let settled = wait(runtime, &allowed, "checked", |d| checked(d, 1)).await?;
    let result = &settled["runs"][0]["result"];
    require(
        result["diff"]["files"] == 1,
        "the allowed edit changed one file",
    )?;
    require(
        result["acceptance"][0]["exitCode"] == 0,
        "the acceptance command ran",
    )?;
    require(
        result["acceptance"][0]["output"]
            .as_str()
            .is_some_and(|output| output.contains("alpha.txt")),
        "the acceptance output shows the worktree",
    )?;
    let events = read(
        runtime,
        "stardust_hub_run_events",
        json!({"run_id": settled["runs"][0]["id"]}),
    )
    .await?;
    let kinds: Vec<&str> = events
        .as_array()
        .map(|events| {
            events
                .iter()
                .filter_map(|e| e["event"]["kind"].as_str())
                .collect()
        })
        .unwrap_or_default();
    for kind in [
        "prompt",
        "text",
        "tool_start",
        "inbox",
        "tool_end",
        "settled",
    ] {
        require(
            kinds.contains(&kind),
            &format!("the transcript lacks {kind}"),
        )?;
    }
    let merged = merge(runtime, &settled).await?;
    require(merged["outcome"] == "merged", "the allowed run merged")?;
    require(
        std::fs::read_to_string(repository.join("alpha.txt")).is_ok_and(|text| {
            text.replace("\r\n", "\n") == crate::infra::hub_worker::fixture::WRITTEN
        }),
        "the merge reached the checkout",
    )?;
    let worktree = settled["runs"][0]["worktree"]["path"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    require(
        !Path::new(&worktree).exists(),
        "a done task drops its worktree",
    )?;

    let refused = wait(runtime, &denied, "checked", |d| checked(d, 0)).await?;
    require(
        refused["runs"][0]["result"]["diff"]["files"] == 0,
        "the denied edit changed nothing",
    )?;
    require(
        merge(runtime, &refused).await?["outcome"] == "nothing_to_merge",
        "nothing to merge",
    )?;

    // A conflict changes nothing; discarding removes the work.
    let conflicting = create(runtime, &repository, "edit tracked.txt", &[]).await?;
    start(runtime, &conflicting).await?;
    let asking = wait(runtime, &conflicting, "waiting", |d| {
        run_status(d) == "waiting"
    })
    .await?;
    answer(runtime, &asking, "allow").await?;
    let ready = wait(runtime, &conflicting, "checked", |d| checked(d, 0)).await?;
    std::fs::write(repository.join("tracked.txt"), "main moved\n")?;
    commit(&area, &repository, "main moved").await?;
    let report = merge(runtime, &ready).await?;
    require(report["outcome"] == "conflicts", "the conflict was found")?;
    require(
        report["files"] == json!(["tracked.txt"]),
        "the conflicting file is named",
    )?;
    require(
        std::fs::read_to_string(repository.join("tracked.txt"))?.replace("\r\n", "\n")
            == "main moved\n",
        "a conflict leaves the checkout alone",
    )?;
    for detail in [&ready, &refused] {
        let fresh = task(
            runtime,
            detail["overview"]["task"]["id"]
                .as_str()
                .unwrap_or_default(),
        )
        .await?;
        let discarded = write(
            runtime,
            json!({"action": "stardust_hub_task_discard", "task_id": fresh["overview"]["task"]["id"],
                   "expected_revision": fresh["overview"]["task"]["revision"]}),
        )
        .await?;
        require(discarded["status"] == "discarded", "the task was discarded")?;
    }
    let conflict_worktree = ready["runs"][0]["worktree"]["path"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    require(
        !Path::new(&conflict_worktree).exists(),
        "a discarded task drops its worktree",
    )?;
    let branches = git(&area, &repository, &["branch", "--list", "stardust/hub/*"]).await?;
    require(branches.trim().is_empty(), "no hub branches remain")?;
    let tasks = read(runtime, "stardust_hub_tasks", json!({})).await?;
    let statuses: Vec<&str> = tasks
        .as_array()
        .map(|tasks| tasks.iter().filter_map(|t| t["status"].as_str()).collect())
        .unwrap_or_default();
    require(
        statuses.iter().filter(|s| **s == "done").count() == 1
            && statuses.iter().filter(|s| **s == "discarded").count() == 2,
        "one task is done and two are discarded",
    )?;
    // Each run asked once and settled once; nothing failed.
    let counts = notice_counts(notices, 6).await?;
    require(
        counts == json!({"needsInput": 3, "review": 3, "failed": 0, "lagged": 0, "reviewsPassing": 1}),
        &format!("the companion notices are wrong: {counts}"),
    )?;
    Ok(json!({
        "ok": true,
        "plugin": "custom fixture agent (this executable)",
        "parallelRuns": 2,
        "merged": merged["commit"],
        "nothingToMerge": true,
        "conflictFiles": report["files"],
        "discarded": 2,
        "notices": counts,
    }))
}
