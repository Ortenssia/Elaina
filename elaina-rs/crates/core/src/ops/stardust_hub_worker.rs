//! Hidden acceptance for the coding worker port: this executable as the ACP
//! fixture agent (`--acp-fixture-agent`), driven through `HubWorkers` in a
//! scratch directory: an allowed and a denied edit, a cancelled turn and a
//! turn after it on the same session.
use crate::infra::hub_worker::{fixture, HubWorkers};
use crate::interface::hub_worker::*;
use crate::{AppError, Result};
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::Path, sync::Arc, time::Duration};
use tokio::sync::mpsc;

fn require(value: bool, message: &str) -> Result<()> {
    if value {
        Ok(())
    } else {
        Err(AppError::Other(format!("Hub worker fixture: {message}")))
    }
}

async fn next(events: &mut mpsc::UnboundedReceiver<WorkerUpdate>) -> Result<WorkerUpdate> {
    tokio::time::timeout(Duration::from_secs(20), events.recv())
        .await
        .ok()
        .flatten()
        .ok_or_else(|| AppError::Other("Hub worker fixture: no event arrived".into()))
}

/// Runs an `edit` turn, answering its permission request with `option`.
async fn edit(
    session: &Arc<dyn WorkerSession>,
    events: &mut mpsc::UnboundedReceiver<WorkerUpdate>,
    turn: &str,
    name: &str,
    option: &str,
) -> Result<(WorkerTurnResult, Vec<WorkerEvent>)> {
    let running = session.clone();
    let (turn_id, prompt) = (turn.to_owned(), format!("edit {name}"));
    let task = tokio::spawn(async move { running.prompt(&turn_id, &prompt).await });
    let mut seen = vec![];
    loop {
        let update = next(events).await?;
        require(
            update.turn_id.as_deref() == Some(turn),
            "an event left its turn",
        )?;
        if let WorkerEvent::PermissionRequest { request_id, .. } = &update.event {
            session.answer_permission(request_id, option).await?;
            seen.push(update.event);
            break;
        }
        seen.push(update.event);
    }
    let result = tokio::time::timeout(Duration::from_secs(20), task)
        .await
        .map_err(|_| AppError::Other("Hub worker fixture: the edit turn hung".into()))?
        .map_err(|e| AppError::Other(e.to_string()))??;
    while let Ok(update) = events.try_recv() {
        seen.push(update.event);
    }
    Ok((result, seen))
}

pub async fn run(root: &Path) -> Result<Value> {
    let workspace = root
        .join("Data/Runtime/Stardust/hub-worker-smoke")
        .join(crate::interface::new_protocol_id("run"));
    std::fs::create_dir_all(&workspace)?;
    let env: BTreeMap<String, String> = std::env::vars()
        .filter(|(name, _)| {
            matches!(
                name.as_str(),
                "SystemRoot" | "SYSTEMROOT" | "WINDIR" | "TEMP" | "TMP" | "TMPDIR"
            )
        })
        .collect();
    let launch = WorkerLaunch {
        protocol: WorkerProtocol::Acp {
            model_value: Some("fixture-deep".into()),
        },
        command: WorkerCommand {
            program: std::env::current_exe()?.into_os_string(),
            args: vec!["--acp-fixture-agent".into()],
            cwd: workspace.clone(),
            env,
        },
        secrets: vec![],
        workspace: workspace.clone(),
        resume: None,
        reasoning: None,
        turn_timeout_seconds: 30,
    };
    let (tx, mut events) = mpsc::unbounded_channel();
    let observer: WorkerObserver = Arc::new(move |update| {
        let tx = tx.clone();
        Box::pin(async move {
            tx.send(update)
                .map_err(|_| AppError::Other("Hub worker fixture observer closed".into()))
        })
    });
    let session = HubWorkers.open(launch, observer).await?;
    let identity = session.identity();
    require(
        identity
            .config_options
            .iter()
            .any(|o| o.current_value == "fixture-deep"),
        "the model option was not selected",
    )?;

    let (allowed, seen) = edit(&session, &mut events, "allowed", "allowed.txt", "allow").await?;
    require(
        allowed.outcome == WorkerTurnOutcome::Completed,
        "the allowed edit did not complete",
    )?;
    require(
        std::fs::read_to_string(workspace.join("allowed.txt"))
            .ok()
            .as_deref()
            == Some(fixture::WRITTEN),
        "the allowed edit wrote nothing",
    )?;
    let order: Vec<&str> = seen
        .iter()
        .filter_map(|event| match event {
            WorkerEvent::ToolStart { .. } => Some("tool_start"),
            WorkerEvent::PermissionRequest { .. } => Some("permission"),
            WorkerEvent::ToolEnd {
                outcome: WorkerToolOutcome::Succeeded,
                ..
            } => Some("tool_end"),
            _ => None,
        })
        .collect();
    require(
        order == ["tool_start", "permission", "tool_end"],
        "the call events are out of order",
    )?;

    let (denied, seen) = edit(&session, &mut events, "denied", "denied.txt", "reject").await?;
    require(
        denied.outcome == WorkerTurnOutcome::Completed,
        "the denied edit did not complete",
    )?;
    require(
        !workspace.join("denied.txt").exists(),
        "the denied edit wrote a file",
    )?;
    require(
        seen.iter().any(|event| {
            matches!(
                event,
                WorkerEvent::ToolEnd {
                    outcome: WorkerToolOutcome::Failed,
                    ..
                }
            )
        }),
        "the denied call did not end as failed",
    )?;

    let running = session.clone();
    let held = tokio::spawn(async move { running.prompt("held", "hold").await });
    let first = next(&mut events).await?;
    require(
        matches!(first.event, WorkerEvent::Text { .. }),
        "the held turn sent no text",
    )?;
    session.cancel_turn("held").await?;
    let cancelled = tokio::time::timeout(Duration::from_secs(20), held)
        .await
        .map_err(|_| AppError::Other("Hub worker fixture: the cancel hung".into()))?
        .map_err(|e| AppError::Other(e.to_string()))??;
    require(
        cancelled.outcome == WorkerTurnOutcome::Cancelled,
        "the held turn was not cancelled",
    )?;

    let after = session.prompt("after", "after cancel").await?;
    require(
        after.outcome == WorkerTurnOutcome::Completed,
        "the session did not survive the cancel",
    )?;
    let mut echoed = String::new();
    while let Ok(update) = events.try_recv() {
        if let WorkerEvent::Text { delta } = update.event {
            echoed.push_str(&delta);
        }
    }
    require(
        echoed == "fixture reply: after cancel",
        "the turn after the cancel lost its text",
    )?;
    session.close().await?;
    let _ = std::fs::remove_dir_all(&workspace);
    Ok(json!({
        "ok": true,
        "agent": "this executable --acp-fixture-agent",
        "session": identity.native_session_id,
        "allowed": "written",
        "denied": "not written",
        "cancelled": true,
        "turn_after_cancel": true
    }))
}
