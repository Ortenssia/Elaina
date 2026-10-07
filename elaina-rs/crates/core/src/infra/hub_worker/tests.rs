//! The ACP adapter over a real retained Node process.
use super::{test_support::*, HubWorkers};
use crate::interface::hub_worker::*;
use crate::AppError;
use serde_json::{json, Value};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::mpsc;

fn observer() -> (WorkerObserver, mpsc::UnboundedReceiver<WorkerUpdate>) {
    let (tx, rx) = mpsc::unbounded_channel();
    (
        Arc::new(move |update| {
            let tx = tx.clone();
            Box::pin(async move {
                tx.send(update)
                    .map_err(|_| AppError::Other("test observer closed".into()))
            })
        }),
        rx,
    )
}

async fn next(rx: &mut mpsc::UnboundedReceiver<WorkerUpdate>) -> WorkerUpdate {
    tokio::time::timeout(Duration::from_secs(10), rx.recv())
        .await
        .unwrap()
        .unwrap()
}

async fn open(launch: WorkerLaunch, observer: WorkerObserver) -> Arc<dyn WorkerSession> {
    tokio::time::timeout(Duration::from_secs(10), HubWorkers.open(launch, observer))
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn permission_requests_carry_every_option_and_bind_their_answer() {
    let agent = NodeAgent::new();
    let (obs, mut events) = observer();
    let session = open(agent.launch("normal", true), obs).await;
    assert_eq!(
        session.identity().native_session_id,
        "actual-native-session"
    );
    assert_eq!(
        session.identity().config_options[0].current_value,
        "opaque-model"
    );
    let running = session.clone();
    let turn = tokio::spawn(async move { running.prompt("turn-1", "permission").await });
    let mut journal = vec![];
    let (request, options) = loop {
        let update = next(&mut events).await;
        journal.push(update.clone());
        if let WorkerEvent::PermissionRequest {
            request_id,
            options,
            ..
        } = update.event
        {
            break (request_id, options);
        }
    };
    assert_eq!(request, WorkerRequestId::String("permission-41".into()));
    assert_eq!(
        options.iter().map(|o| o.kind.as_str()).collect::<Vec<_>>(),
        ["allow_once", "allow_always", "reject_once"]
    );
    assert!(matches!(
        &journal[0].event,
        WorkerEvent::ToolStart { call_id, tool, input }
            if call_id == "actual-call" && tool == "Edit fixture" && input == r#"{"file":"owned.txt"}"#
    ));
    assert!(session
        .answer_permission(&request, "allow-once")
        .await
        .is_err());
    session
        .answer_permission(&request, "native-allow-id")
        .await
        .unwrap();
    assert!(session
        .answer_permission(&request, "native-allow-id")
        .await
        .is_err());
    let result = tokio::time::timeout(Duration::from_secs(10), turn)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(result.outcome, WorkerTurnOutcome::Completed);
    while let Ok(update) = events.try_recv() {
        journal.push(update);
    }
    assert!(journal.iter().any(|u| matches!(
        &u.event,
        WorkerEvent::ToolEnd { outcome: WorkerToolOutcome::Succeeded, output, .. } if output == "native receipt"
    )));
    assert!(journal.iter().any(
        |u| matches!(&u.event, WorkerEvent::Text { delta } if delta == "permission finished")
    ));
    assert_eq!(
        journal
            .iter()
            .filter(|u| matches!(u.event, WorkerEvent::ToolStart { .. }))
            .count(),
        1,
        "a call starts once"
    );
    assert!(journal
        .iter()
        .all(|u| u.turn_id.as_deref() == Some("turn-1")));
    let requests = agent.requests();
    assert!(requests
        .iter()
        .any(|q| q["method"] == "session/set_config_option"
            && q["params"]["configId"] == "native-model-config"
            && q["params"]["value"] == "opaque-model"));
    assert_eq!(
        requests
            .iter()
            .filter(|q| q["id"] == "permission-41" && q.get("method").is_none())
            .count(),
        1
    );
    session.close().await.unwrap();
    assert!(agent
        .requests()
        .iter()
        .any(|q| q["method"] == "session/close"));
}

#[tokio::test]
async fn cancellation_is_fenced_and_keeps_the_session() {
    let agent = NodeAgent::new();
    let (obs, mut events) = observer();
    let session = open(agent.launch("normal", false), obs).await;
    session.cancel_turn("pre-cancelled").await.unwrap();
    let skipped = session.prompt("pre-cancelled", "never sent").await.unwrap();
    assert_eq!(skipped.outcome, WorkerTurnOutcome::Cancelled);
    assert!(!agent
        .requests()
        .iter()
        .any(|q| q["method"] == "session/prompt"));
    let running = session.clone();
    let held = tokio::spawn(async move { running.prompt("held", "held-cancel").await });
    assert!(matches!(
        next(&mut events).await.event,
        WorkerEvent::Text { .. }
    ));
    session.cancel_turn("held").await.unwrap();
    let cancelled = tokio::time::timeout(Duration::from_secs(10), held)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(cancelled.outcome, WorkerTurnOutcome::Cancelled);
    while let Ok(update) = events.try_recv() {
        assert!(!matches!(update.event, WorkerEvent::Exit { .. }));
        assert!(
            !matches!(&update.event, WorkerEvent::Text { delta } if delta.contains("late cancelled"))
        );
    }
    let fresh = session.prompt("fresh", "after cancel").await.unwrap();
    assert_eq!(fresh.outcome, WorkerTurnOutcome::Completed);
    let text = next(&mut events).await;
    assert!(
        matches!(&text.event, WorkerEvent::Text { delta } if delta == "literal\u{2028}separator")
    );
    assert_eq!(text.turn_id.as_deref(), Some("fresh"));
    let env: Value = serde_json::from_slice(&std::fs::read(&agent.env).unwrap()).unwrap();
    assert_eq!(
        env,
        json!({"selected": null, "hidden": null, "ambient": null})
    );
    session.close().await.unwrap();
}

#[tokio::test]
async fn an_observer_failure_stops_the_process_before_any_reply() {
    let agent = NodeAgent::new();
    let seen = Arc::new(Mutex::new(vec![]));
    let log = seen.clone();
    let obs: WorkerObserver = Arc::new(move |update| {
        let log = log.clone();
        Box::pin(async move {
            let start = matches!(update.event, WorkerEvent::ToolStart { .. });
            log.lock().unwrap().push(update);
            if start {
                Err(AppError::Other("the journal rejected the call".into()))
            } else {
                Ok(())
            }
        })
    });
    let session = open(agent.launch("normal", false), obs).await;
    assert!(tokio::time::timeout(
        Duration::from_secs(10),
        session.prompt("failed", "permission")
    )
    .await
    .unwrap()
    .is_err());
    assert!(session.prompt("no-replay", "permission").await.is_err());
    let requests = agent.requests();
    assert_eq!(
        requests
            .iter()
            .filter(|q| q["method"] == "session/prompt")
            .count(),
        1
    );
    assert!(!requests
        .iter()
        .any(|q| q["id"] == "permission-41" && q.get("method").is_none()));
    assert!(seen
        .lock()
        .unwrap()
        .iter()
        .any(|u| matches!(u.event, WorkerEvent::Exit { .. })));
    session.close().await.unwrap();
}

#[tokio::test]
async fn an_unexpected_exit_reports_its_code_and_nothing_is_replayed() {
    let agent = NodeAgent::new();
    let (obs, mut events) = observer();
    let session = open(agent.launch("idle-exit", false), obs).await;
    assert!(!session.identity().process_generation.is_empty());
    assert_eq!(
        session.prompt("finished", "first").await.unwrap().outcome,
        WorkerTurnOutcome::Completed
    );
    let exited = loop {
        let update = next(&mut events).await;
        if matches!(update.event, WorkerEvent::Exit { .. }) {
            break update;
        }
    };
    assert!(matches!(
        exited.event,
        WorkerEvent::Exit { code: Some(23), .. }
    ));
    assert!(session.prompt("new", "do not replay").await.is_err());
    assert_eq!(
        agent
            .requests()
            .iter()
            .filter(|q| q["method"] == "session/prompt")
            .count(),
        1
    );
    session.close().await.unwrap();
}

#[tokio::test]
async fn text_batches_never_reassemble_a_split_credential() {
    let agent = NodeAgent::new();
    let (obs, mut events) = observer();
    let session = open(agent.launch("normal", true), obs).await;
    let result = session.prompt("secret-turn", "split-secret").await.unwrap();
    assert_eq!(result.outcome, WorkerTurnOutcome::Completed);
    let mut text = String::new();
    while let Ok(update) = events.try_recv() {
        if let WorkerEvent::Text { delta } = update.event {
            assert!(!delta.contains(SECRET));
            text.push_str(&delta);
        }
    }
    assert_eq!(text, format!("{}[credential] after", "x".repeat(4096)));
    session.close().await.unwrap();
}

#[tokio::test]
async fn a_started_call_cannot_change_its_input() {
    let agent = NodeAgent::new();
    let (obs, _events) = observer();
    let session = open(agent.launch("normal", false), obs).await;
    assert!(tokio::time::timeout(
        Duration::from_secs(10),
        session.prompt("t", "changed-input")
    )
    .await
    .unwrap()
    .is_err());
    session.close().await.unwrap();
}

#[tokio::test]
async fn a_handshake_checks_the_protocol_version_only() {
    let agent = NodeAgent::new();
    let agent_said = super::acp_initialize(&agent.launch("normal", false).command)
        .await
        .unwrap();
    assert_eq!(
        agent_said,
        super::AcpHandshake {
            resume: true,
            load: false,
            close: true,
            auth_methods: vec![],
        }
    );
    assert_eq!(
        agent
            .requests()
            .iter()
            .map(|q| q["method"].as_str().unwrap_or_default().to_owned())
            .collect::<Vec<_>>(),
        ["initialize"]
    );
}
