use crate::engine::dialogue_engine::{DialogueEngine, DialogueExecutor, DialogueInput};
use crate::interface::bus::EventBus;
use crate::interface::event_types::AppEvent;
use crate::interface::{AppCommand, BusinessOwner, CommandHandler, OperationStatus};
use crate::service::dialogue::turn_policy::DialogueTurnContext;
use crate::service::speech::asr::AsrService;
use crate::Result;
use futures::future::BoxFuture;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tokio::sync::Notify;
#[cfg(test)]
mod execution_tests {
    use super::*;
    use crate::infra::loader::config::RuntimeConfig;
    struct Probe {
        started: tokio::sync::mpsc::UnboundedSender<(String, String, Arc<AtomicBool>, Arc<Notify>)>,
    }
    impl DialogueExecutor for Probe {
        fn execute<'a>(
            &'a self,
            input: DialogueInput,
            bus: EventBus,
            cancel: Arc<AtomicBool>,
        ) -> BoxFuture<'a, Result<()>> {
            Box::pin(async move {
                let release = Arc::new(Notify::new());
                self.started
                    .send((
                        input.session_id,
                        bus.correlation_id().unwrap(),
                        cancel,
                        release.clone(),
                    ))
                    .unwrap();
                release.notified().await;
                Ok(())
            })
        }
        fn custom<'a>(
            &'a self,
            _provider: String,
            _model: String,
            _prompt: String,
            _messages: Vec<serde_json::Value>,
            _schema: Option<serde_json::Value>,
            _conversation: Option<String>,
            _participant: Option<String>,
            _cancel: Arc<AtomicBool>,
        ) -> BoxFuture<'a, Result<String>> {
            Box::pin(async { Ok("fixture".into()) })
        }
    }
    fn platform_context(session: &str) -> DialogueTurnContext {
        DialogueTurnContext {
            conversation: Some(
                crate::domain::stardust::conversation::ConversationTurnContext {
                    session_id: session.into(),
                    ..Default::default()
                },
            ),
            ..DialogueTurnContext::direct()
        }
    }
    #[tokio::test]
    async fn actual_actors_run_owners_and_sessions_independently_and_cancel_one_operation() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let probe = Arc::new(Probe { started: tx });
        let asr = Arc::new(AsrService::new(RuntimeConfig::default()));
        let (bus, mut events) = EventBus::new(64);
        let lumos = DialogueEngine::new(
            BusinessOwner::Lumos,
            "engine.dialogue",
            probe.clone(),
            asr.clone(),
            bus.clone(),
            4,
            1,
        );
        let stardust = DialogueEngine::new(
            BusinessOwner::Stardust,
            "engine.stardust.conversation",
            probe,
            asr,
            bus,
            4,
            4,
        );
        lumos
            .send_text_tracked("cmd_lumos".into(), "reused_turn".into(), "daily", "same")
            .unwrap();
        for session in ["same", "other"] {
            stardust
                .send_text_with_context_tracked(
                    format!("cmd_{session}"),
                    "reused_turn".into(),
                    "chapter",
                    session,
                    "",
                    "",
                    crate::interface::reply::TurnOrigin::Direct,
                    platform_context(session),
                )
                .unwrap();
        }
        let mut started = Vec::new();
        for _ in 0..3 {
            started.push(
                tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
                    .await
                    .unwrap()
                    .unwrap(),
            );
        }
        stardust.interrupt_with_target(
            "wrong_session".into(),
            Some("wrong".into()),
            Some("reused_turn".into()),
        );
        assert!(started
            .iter()
            .all(|(_, _, token, _)| !token.load(Ordering::SeqCst)));
        stardust.interrupt_with_target(
            "cancel_platform".into(),
            Some("same".into()),
            Some("reused_turn".into()),
        );
        // Same textual session/turn still denotes separate owner operations.
        assert_eq!(
            started
                .iter()
                .filter(|(_, _, token, _)| token.load(Ordering::SeqCst))
                .count(),
            1
        );
        assert!(!started
            .iter()
            .find(|(session, _, _, _)| session == "other")
            .unwrap()
            .2
            .load(Ordering::SeqCst));
        stardust
            .send_text_with_context_tracked(
                "cmd_next".into(),
                "next_turn".into(),
                "next",
                "same",
                "",
                "",
                crate::interface::reply::TurnOrigin::Direct,
                platform_context("same"),
            )
            .unwrap();
        let next = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(next.1, "next_turn");
        assert!(!next.2.load(Ordering::SeqCst));
        for (_, _, token, release) in &started {
            if !token.load(Ordering::SeqCst) {
                release.notify_one();
            }
        }
        next.3.notify_one();
        let mut cancelled = false;
        for _ in 0..32 {
            let Ok(Ok(event)) =
                tokio::time::timeout(std::time::Duration::from_millis(100), events.recv()).await
            else {
                break;
            };
            if let AppEvent::Object(event) = event {
                if event.source == "engine.stardust.conversation"
                    && event.status == Some(OperationStatus::Cancelled)
                {
                    assert_eq!(event.payload["session_id"], "same");
                    assert_eq!(event.payload["owner"], "stardust");
                    cancelled = true;
                }
            }
        }
        assert!(cancelled);
    }
}

#[cfg(test)]
mod audio_execution_tests {
    use super::*;
    use crate::infra::loader::config::{ModelRoute, RuntimeConfig};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    struct AudioProbe(tokio::sync::mpsc::UnboundedSender<DialogueInput>);
    impl DialogueExecutor for AudioProbe {
        fn execute<'a>(
            &'a self,
            input: DialogueInput,
            _bus: EventBus,
            _cancel: Arc<AtomicBool>,
        ) -> BoxFuture<'a, Result<()>> {
            Box::pin(async move {
                self.0.send(input).unwrap();
                Ok(())
            })
        }
        fn custom<'a>(
            &'a self,
            _provider: String,
            _model: String,
            _prompt: String,
            _messages: Vec<serde_json::Value>,
            _schema: Option<serde_json::Value>,
            _conversation: Option<String>,
            _participant: Option<String>,
            _cancel: Arc<AtomicBool>,
        ) -> BoxFuture<'a, Result<String>> {
            Box::pin(async { Ok(String::new()) })
        }
    }
    #[tokio::test]
    async fn actual_asr_turn_keeps_session_and_pending_lumos_cue() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut bytes = Vec::new();
            let mut buffer = [0; 8192];
            loop {
                let count = socket.read(&mut buffer).await.unwrap();
                assert!(count > 0);
                bytes.extend_from_slice(&buffer[..count]);
                let Some(split) = bytes.windows(4).position(|v| v == b"\r\n\r\n") else {
                    continue;
                };
                let headers = String::from_utf8_lossy(&bytes[..split]).to_lowercase();
                let length = headers
                    .lines()
                    .find_map(|v| v.strip_prefix("content-length: "))
                    .unwrap()
                    .trim()
                    .parse::<usize>()
                    .unwrap();
                if bytes.len() >= split + 4 + length {
                    break;
                }
            }
            let body = r#"{"text":"用户说的话"}"#;
            socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes()).await.unwrap();
        });
        let mut config = RuntimeConfig::default();
        config.providers.clear();
        config.providers.insert("fixture".into(),serde_json::from_value(serde_json::json!({"base_url":format!("http://{address}/v1"),"api_key":"local-only","timeout_seconds":3})).unwrap());
        config.asr_primary = ModelRoute {
            provider: "fixture".into(),
            model: "whisper-1".into(),
            ..Default::default()
        };
        let asr = Arc::new(AsrService::new(config));
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let (bus, _) = EventBus::new(32);
        let engine = DialogueEngine::new(
            BusinessOwner::Lumos,
            "engine.dialogue",
            Arc::new(AudioProbe(tx)),
            asr,
            bus,
            4,
            1,
        );
        let command=AppCommand::new("cmd_audio","ui.frontend","engine.dialogue",crate::interface::CommandKind::DialogueSendAudio)
            .with_correlation("audio_turn")
            .with_payload(serde_json::json!({"audio":vec![0u8;5000],"session_id":"configured_lumos_session","audio_context":"PENDING_LUMOS_CUE"}));
        assert!(engine.handle_command(command).await.unwrap().ok);
        let input = tokio::time::timeout(std::time::Duration::from_secs(3), rx.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(input.session_id, "configured_lumos_session");
        assert_eq!(input.user_input, "用户说的话");
        assert!(input.audio_context.contains("PENDING_LUMOS_CUE"));
        assert!(input.audio_context.contains("用户说的话"));
        assert!(input.turn_context.conversation.is_none());
        server.await.unwrap();
    }
}

#[cfg(test)]
mod queued_execution_tests {
    use super::*;
    use crate::infra::loader::config::RuntimeConfig;
    use crate::interface::{EventKind, ProtocolErrorKind};
    struct QueuedProbe(tokio::sync::mpsc::UnboundedSender<(String, Arc<Notify>)>);
    impl DialogueExecutor for QueuedProbe {
        fn execute<'a>(
            &'a self,
            _input: DialogueInput,
            bus: EventBus,
            _cancel: Arc<AtomicBool>,
        ) -> BoxFuture<'a, Result<()>> {
            Box::pin(async move {
                let release = Arc::new(Notify::new());
                self.0
                    .send((bus.correlation_id().unwrap(), release.clone()))
                    .unwrap();
                release.notified().await;
                Ok(())
            })
        }
        fn custom<'a>(
            &'a self,
            _provider: String,
            _model: String,
            _prompt: String,
            _messages: Vec<serde_json::Value>,
            _schema: Option<serde_json::Value>,
            _conversation: Option<String>,
            _participant: Option<String>,
            _cancel: Arc<AtomicBool>,
        ) -> BoxFuture<'a, Result<String>> {
            Box::pin(async { Ok(String::new()) })
        }
    }
    #[tokio::test]
    async fn queued_turn_cancellation_never_executes_and_does_not_cancel_active_session() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let (bus, mut events) = EventBus::new(64);
        let engine = DialogueEngine::new(
            BusinessOwner::Stardust,
            "engine.stardust.conversation",
            Arc::new(QueuedProbe(tx)),
            Arc::new(AsrService::new(RuntimeConfig::default())),
            bus,
            4,
            4,
        );
        let context = || DialogueTurnContext {
            conversation: Some(
                crate::domain::stardust::conversation::ConversationTurnContext {
                    session_id: "chapter".into(),
                    ..Default::default()
                },
            ),
            ..DialogueTurnContext::direct()
        };
        engine
            .send_text_with_context_tracked(
                "cmd_active".into(),
                "active".into(),
                "one",
                "chapter",
                "",
                "",
                crate::interface::reply::TurnOrigin::Direct,
                context(),
            )
            .unwrap();
        let active = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
            .await
            .unwrap()
            .unwrap();
        engine
            .send_text_with_context_tracked(
                "cmd_queued".into(),
                "queued".into(),
                "two",
                "chapter",
                "",
                "",
                crate::interface::reply::TurnOrigin::Direct,
                context(),
            )
            .unwrap();
        engine.interrupt_with_target(
            "cancel_queued".into(),
            Some("chapter".into()),
            Some("queued".into()),
        );
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(100), rx.recv())
                .await
                .is_err()
        );
        let mut cancelled = false;
        let mut lifecycle = Vec::new();
        while let Ok(event) = events.try_recv() {
            if let AppEvent::Object(event) = event {
                if event.correlation_id.as_deref() == Some("queued")
                    && event.status == Some(OperationStatus::Cancelled)
                {
                    cancelled = true;
                }
                assert!(
                    !(event.correlation_id.as_deref() == Some("active")
                        && event.status == Some(OperationStatus::Cancelled))
                );
                if matches!(
                    event.kind,
                    EventKind::OutputStarted | EventKind::OutputFinished | EventKind::OutputFailed
                ) {
                    lifecycle.push(event);
                }
            }
        }
        assert!(cancelled);
        active.1.notify_one();
        assert!(engine
            .send_text_with_context_tracked(
                "cmd_replay".into(),
                "queued".into(),
                "replay",
                "chapter",
                "",
                "",
                crate::interface::reply::TurnOrigin::Direct,
                context()
            )
            .is_err());
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            loop {
                let event = events.recv().await.expect("dialogue event bus closed");
                if let AppEvent::Object(event) = event {
                    if matches!(
                        event.kind,
                        EventKind::OutputStarted | EventKind::OutputFinished | EventKind::OutputFailed
                    ) {
                        let finished = event.kind == EventKind::OutputFinished
                            && event.correlation_id.as_deref() == Some("active");
                        lifecycle.push(event);
                        if finished {
                            break;
                        }
                    }
                }
            }
        })
        .await
        .expect("active dialogue did not finish");
        assert_eq!(lifecycle.len(), 3);
        let mut event_ids = std::collections::HashSet::new();
        for (event, (kind, status, turn, cause)) in lifecycle.iter().zip([
            (
                EventKind::OutputStarted,
                OperationStatus::Started,
                "active",
                "cmd_active",
            ),
            (
                EventKind::OutputFailed,
                OperationStatus::Cancelled,
                "queued",
                "cmd_queued",
            ),
            (
                EventKind::OutputFinished,
                OperationStatus::Finished,
                "active",
                "cmd_active",
            ),
        ]) {
            assert!(event.id.starts_with("evt_"));
            assert!(event_ids.insert(event.id.as_str()), "event IDs must be fresh");
            assert_eq!(
                event.protocol_version,
                crate::interface::protocol::BACKEND_PROTOCOL_VERSION
            );
            assert_eq!(event.source, "engine.stardust.conversation");
            assert_eq!(event.target.as_deref(), Some("ui.frontend"));
            assert_eq!(event.kind, kind);
            assert_eq!(event.status, Some(status));
            assert_eq!(event.correlation_id.as_deref(), Some(turn));
            assert_eq!(event.causation_id.as_deref(), Some(cause));
            assert_eq!(
                event.payload,
                serde_json::json!({
                    "session_id": "chapter",
                    "owner": "stardust",
                    "subsystem": "conversation",
                    "surface_mode": "stardust",
                })
            );
        }
        assert!(lifecycle[0].error.is_none());
        assert!(lifecycle[2].error.is_none());
        let error = lifecycle[1].error.as_ref().expect("cancellation error");
        assert_eq!(error.kind, ProtocolErrorKind::Cancelled);
        assert_eq!(error.code, "dialogue.cancelled");
        assert_eq!(error.message, "Owned operation cancelled before execution");
        assert!(!error.retryable);
        assert_eq!(error.details, serde_json::Value::Null);
    }
}

#[cfg(test)]
mod ordering_tests {
    use super::*;
    use crate::infra::loader::config::RuntimeConfig;
    struct OrderProbe(tokio::sync::mpsc::UnboundedSender<String>);
    impl DialogueExecutor for OrderProbe {
        fn execute<'a>(
            &'a self,
            _input: DialogueInput,
            bus: EventBus,
            _cancel: Arc<AtomicBool>,
        ) -> BoxFuture<'a, Result<()>> {
            Box::pin(async move {
                tokio::task::yield_now().await;
                self.0.send(bus.correlation_id().unwrap()).unwrap();
                Ok(())
            })
        }
        fn custom<'a>(
            &'a self,
            _provider: String,
            _model: String,
            _prompt: String,
            _messages: Vec<serde_json::Value>,
            _schema: Option<serde_json::Value>,
            _conversation: Option<String>,
            _participant: Option<String>,
            _cancel: Arc<AtomicBool>,
        ) -> BoxFuture<'a, Result<String>> {
            Box::pin(async { Ok(String::new()) })
        }
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn same_session_runs_in_accepted_order_independent_of_task_polling() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let (bus, _) = EventBus::new(128);
        let engine = DialogueEngine::new(
            BusinessOwner::Stardust,
            "engine.stardust.conversation",
            Arc::new(OrderProbe(tx)),
            Arc::new(AsrService::new(RuntimeConfig::default())),
            bus,
            16,
            4,
        );
        for index in 0..12 {
            engine
                .send_text_with_context_tracked(
                    format!("cmd_{index:02}"),
                    format!("turn_{index:02}"),
                    "chapter",
                    "same",
                    "",
                    "",
                    crate::interface::reply::TurnOrigin::Direct,
                    DialogueTurnContext {
                        conversation: Some(
                            crate::domain::stardust::conversation::ConversationTurnContext {
                                session_id: "same".into(),
                                ..Default::default()
                            },
                        ),
                        ..DialogueTurnContext::direct()
                    },
                )
                .unwrap();
        }
        for index in 0..12 {
            assert_eq!(
                tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
                    .await
                    .unwrap()
                    .unwrap(),
                format!("turn_{index:02}")
            );
        }
    }
}

#[cfg(test)]
mod custom_execution_tests {
    use super::*;
    use crate::infra::loader::config::RuntimeConfig;
    use crate::interface::CommandKind;
    struct Dropped {
        prompt: String,
        tx: tokio::sync::mpsc::UnboundedSender<String>,
    }
    impl Drop for Dropped {
        fn drop(&mut self) {
            let _ = self.tx.send(self.prompt.clone());
        }
    }
    struct CustomProbe {
        started: tokio::sync::mpsc::UnboundedSender<(String, Arc<AtomicBool>, Arc<Notify>)>,
        dropped: tokio::sync::mpsc::UnboundedSender<String>,
    }
    impl DialogueExecutor for CustomProbe {
        fn execute<'a>(
            &'a self,
            _input: DialogueInput,
            _bus: EventBus,
            _cancel: Arc<AtomicBool>,
        ) -> BoxFuture<'a, Result<()>> {
            Box::pin(async { Ok(()) })
        }
        fn custom<'a>(
            &'a self,
            _provider: String,
            _model: String,
            prompt: String,
            _messages: Vec<serde_json::Value>,
            _schema: Option<serde_json::Value>,
            _conversation: Option<String>,
            _participant: Option<String>,
            cancel: Arc<AtomicBool>,
        ) -> BoxFuture<'a, Result<String>> {
            Box::pin(async move {
                let _dropped = Dropped {
                    prompt: prompt.clone(),
                    tx: self.dropped.clone(),
                };
                let release = Arc::new(Notify::new());
                self.started
                    .send((prompt, cancel, release.clone()))
                    .unwrap();
                release.notified().await;
                Ok("fixture".into())
            })
        }
    }
    fn custom(subsystem: &str, session: &str, turn: &str, prompt: &str) -> AppCommand {
        AppCommand::new(format!("cmd_{prompt}"), "runtime.activity_controller", "engine.stardust.conversation", CommandKind::DialogueCustomAgent)
            .with_correlation(turn)
            .with_payload(serde_json::json!({"owner":"stardust","subsystem":subsystem,"session_id":session,"system_prompt":prompt,"messages":[]}))
    }
    fn interrupt(subsystem: &str, session: &str, turn: &str) -> AppCommand {
        AppCommand::new("cmd_interrupt", "ui.frontend", "engine.stardust.conversation", CommandKind::DialogueInterrupt)
            .with_payload(serde_json::json!({"owner":"stardust","subsystem":subsystem,"session_id":session,"turn_id":turn}))
    }
    fn launch(
        engine: Arc<DialogueEngine>,
        command: AppCommand,
    ) -> tokio::task::JoinHandle<Result<crate::interface::CommandResult>> {
        tokio::spawn(async move { engine.handle_command(command).await })
    }
    async fn next<T>(rx: &mut tokio::sync::mpsc::UnboundedReceiver<T>) -> T {
        tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
            .await
            .unwrap()
            .unwrap()
    }
    fn fixture() -> (
        Arc<DialogueEngine>,
        tokio::sync::mpsc::UnboundedReceiver<(String, Arc<AtomicBool>, Arc<Notify>)>,
        tokio::sync::mpsc::UnboundedReceiver<String>,
        tokio::sync::broadcast::Receiver<AppEvent>,
    ) {
        let (started, starts) = tokio::sync::mpsc::unbounded_channel();
        let (dropped, drops) = tokio::sync::mpsc::unbounded_channel();
        let (bus, events) = EventBus::new(64);
        let engine = DialogueEngine::new(
            BusinessOwner::Stardust,
            "engine.stardust.conversation",
            Arc::new(CustomProbe { started, dropped }),
            Arc::new(AsrService::new(RuntimeConfig::default())),
            bus,
            8,
            4,
        );
        (Arc::new(engine), starts, drops, events)
    }
    #[tokio::test]
    async fn dropped_custom_requests_cancel_only_their_subsystem_and_instance() {
        let (engine, mut starts, mut drops, mut events) = fixture();
        let a = launch(
            engine.clone(),
            custom("activity", "same", "reused", "activity_a"),
        );
        let b = launch(
            engine.clone(),
            custom("activity", "other", "reused", "activity_b"),
        );
        let chapter = launch(
            engine.clone(),
            custom("conversation", "same", "reused", "chapter"),
        );
        let mut started = Vec::new();
        for _ in 0..3 {
            started.push(next(&mut starts).await);
        }
        // Identical textual session+turn in different subsystems still executes independently.
        assert_eq!(started.len(), 3);
        engine
            .handle_command(interrupt("activity", "wrong", "reused"))
            .await
            .unwrap();
        assert!(started
            .iter()
            .all(|(_, token, _)| !token.load(Ordering::SeqCst)));
        a.abort();
        assert!(a.await.unwrap_err().is_cancelled());
        assert_eq!(next(&mut drops).await, "activity_a");
        let token = |name: &str| {
            &started
                .iter()
                .find(|(prompt, _, _)| prompt == name)
                .unwrap()
                .1
        };
        assert!(token("activity_a").load(Ordering::SeqCst));
        assert!(!token("activity_b").load(Ordering::SeqCst));
        assert!(!token("chapter").load(Ordering::SeqCst));
        engine
            .handle_command(interrupt("conversation", "same", "reused"))
            .await
            .unwrap();
        assert!(chapter.await.unwrap().is_err());
        assert_eq!(next(&mut drops).await, "chapter");
        started
            .iter()
            .find(|(prompt, _, _)| prompt == "activity_b")
            .unwrap()
            .2
            .notify_one();
        assert!(b.await.unwrap().unwrap().ok);
        let mut cancelled = Vec::new();
        while let Ok(Ok(event)) =
            tokio::time::timeout(std::time::Duration::from_millis(100), events.recv()).await
        {
            if let AppEvent::Object(event) = event {
                if event.status == Some(OperationStatus::Cancelled) {
                    cancelled.push((
                        event.payload["subsystem"].as_str().unwrap().to_string(),
                        event.payload["session_id"].as_str().unwrap().to_string(),
                    ));
                }
            }
        }
        assert!(cancelled.contains(&("activity".into(), "same".into())));
        assert!(cancelled.contains(&("conversation".into(), "same".into())));
    }
    #[tokio::test]
    async fn dropped_queued_custom_request_never_executes_and_does_not_cancel_active_request() {
        let (engine, mut starts, mut drops, mut events) = fixture();
        let active = launch(
            engine.clone(),
            custom("activity", "instance", "active", "active"),
        );
        let (_, active_token, _) = next(&mut starts).await;
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
        let queued_engine = engine.clone();
        let queued = tokio::spawn(async move {
            let future =
                queued_engine.handle_command(custom("activity", "instance", "queued", "queued"));
            tokio::pin!(future);
            assert!(futures::poll!(&mut future).is_pending());
            ready_tx.send(()).unwrap();
            future.await
        });
        ready_rx.await.unwrap();
        queued.abort();
        assert!(queued.await.unwrap_err().is_cancelled());
        loop {
            let event = tokio::time::timeout(std::time::Duration::from_secs(2), events.recv())
                .await
                .unwrap()
                .unwrap();
            if let AppEvent::Object(event) = event {
                if event.correlation_id.as_deref() == Some("queued")
                    && event.status == Some(OperationStatus::Cancelled)
                {
                    break;
                }
            }
        }
        assert!(!active_token.load(Ordering::SeqCst));
        assert!(starts.try_recv().is_err());
        assert!(drops.try_recv().is_err());
        active.abort();
        let _ = active.await;
        assert_eq!(next(&mut drops).await, "active");
        let next_task = launch(engine, custom("activity", "instance", "next", "next"));
        let (prompt, token, release) = next(&mut starts).await;
        assert_eq!(prompt, "next");
        assert!(!token.load(Ordering::SeqCst));
        release.notify_one();
        assert!(next_task.await.unwrap().unwrap().ok);
    }
}
