//! Production-actor regression using delayed loopback ASR and vision providers.
use crate::engine::multimodal_engine::MultimodalEngine;
use crate::infra::loader::config::{ProviderConfig, RuntimeConfig};
use crate::interface::{
    bus::EventBus, event_types::AppEvent, AppCommand, CommandHandler, CommandKind, ObjectEvent,
    OperationStatus,
};
use crate::service::{
    speech::{asr::AsrService, tts::TtsService},
    vision::service::VisionService,
};
use std::{sync::Arc, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::mpsc,
    task::JoinSet,
};

async fn terminal(
    events: &mut tokio::sync::broadcast::Receiver<AppEvent>,
    id: &str,
) -> ObjectEvent {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let AppEvent::Object(event) = events.recv().await.unwrap() {
                if event.correlation_id.as_deref() == Some(id)
                    && event
                        .status
                        .as_ref()
                        .is_some_and(OperationStatus::is_terminal)
                {
                    return event;
                }
            }
        }
    })
    .await
    .expect("terminal event must arrive while providers remain delayed")
}

async fn start_empty_stream(
    engine: &MultimodalEngine,
    events: &mut tokio::sync::broadcast::Receiver<AppEvent>,
    speech_id: &str,
    session: &str,
    surface: &str,
) {
    engine
        .begin_speech_stream(
            format!("cmd_{speech_id}"),
            speech_id.into(),
            "reused_turn".into(),
            session.into(),
            surface.into(),
            String::new(),
            "zh".into(),
            1,
        )
        .unwrap();
    // Cancellation uses the control lane, so observe admission before sending it.
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let AppEvent::Object(event) = events.recv().await.unwrap() {
                if event.correlation_id.as_deref() == Some(speech_id)
                    && event.status == Some(OperationStatus::Started)
                {
                    return;
                }
            }
        }
    })
    .await
    .unwrap();
}
async fn scoped_cancel(
    engine: &MultimodalEngine,
    speech_id: &str,
    session: &str,
    surface: &str,
    turn: &str,
) {
    let result = engine.handle_command(
        AppCommand::new(format!("cancel_{speech_id}"), "ui.frontend", "engine.multimodal", CommandKind::SpeechCancel)
            .with_payload(serde_json::json!({"speech_id":speech_id,"session_id":session,"surface_mode":surface,"turn_id":turn})),
    ).await.unwrap();
    assert!(result.ok);
}
async fn assert_scoped_speech_cancellation(
    engine: &MultimodalEngine,
    events: &mut tokio::sync::broadcast::Receiver<AppEvent>,
) {
    for (speech_id, session, surface, turn) in [
        (
            "wrong_session",
            "another_session",
            "stardust",
            "reused_turn",
        ),
        (
            "wrong_surface",
            "shared_session",
            "companion",
            "reused_turn",
        ),
        ("wrong_turn", "shared_session", "stardust", "another_turn"),
    ] {
        start_empty_stream(engine, events, speech_id, "shared_session", "stardust").await;
        scoped_cancel(engine, speech_id, session, surface, turn).await;
        engine.commit_speech_stream(speech_id).unwrap();
        let finished = terminal(events, speech_id).await;
        assert_eq!(
            finished.status,
            Some(OperationStatus::Finished),
            "mismatched ownership must keep {speech_id} alive"
        );
        assert_eq!(finished.payload["session_id"], "shared_session");
        assert_eq!(finished.payload["surface_mode"], "stardust");
        assert_eq!(finished.payload["turn_id"], "reused_turn");
    }
    // Surfaces may reuse textual session+turn ids; speech ids address individual streams.
    for (speech_id, session, surface) in [
        ("matched_platform", "shared_session", "stardust"),
        ("other_owner", "shared_session", "companion"),
        ("other_session", "another_session", "stardust"),
    ] {
        start_empty_stream(engine, events, speech_id, session, surface).await;
    }
    scoped_cancel(
        engine,
        "matched_platform",
        "shared_session",
        "stardust",
        "reused_turn",
    )
    .await;
    let cancelled = terminal(events, "matched_platform").await;
    assert_eq!(cancelled.status, Some(OperationStatus::Cancelled));
    assert_eq!(cancelled.payload["session_id"], "shared_session");
    assert_eq!(cancelled.payload["surface_mode"], "stardust");
    assert_eq!(cancelled.payload["turn_id"], "reused_turn");
    for (speech_id, session, surface) in [
        ("other_owner", "shared_session", "companion"),
        ("other_session", "another_session", "stardust"),
    ] {
        engine.commit_speech_stream(speech_id).unwrap();
        let finished = terminal(events, speech_id).await;
        assert_eq!(finished.status, Some(OperationStatus::Finished));
        assert_eq!(finished.payload["session_id"], session);
        assert_eq!(finished.payload["surface_mode"], surface);
        assert_eq!(finished.payload["turn_id"], "reused_turn");
    }
}

#[tokio::test]
async fn delayed_asr_and_vision_do_not_block_speech_cancel_and_overload_recovers() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let release = Arc::new(tokio::sync::Semaphore::new(0));
    let (started_tx, mut started_rx) = mpsc::unbounded_channel();
    let gate = release.clone();
    let server = tokio::spawn(async move {
        let mut requests = JoinSet::new();
        while let Ok((mut socket, _)) = listener.accept().await {
            let gate = gate.clone();
            let started = started_tx.clone();
            requests.spawn(async move {
                let mut bytes = Vec::new();
                let mut block = [0; 8192];
                loop {
                    let n = socket.read(&mut block).await.unwrap();
                    if n == 0 { return; }
                    bytes.extend_from_slice(&block[..n]);
                    if let Some(end) = bytes.windows(4).position(|v| v == b"\r\n\r\n") {
                        let header = String::from_utf8_lossy(&bytes[..end]);
                        let length: usize = header.lines().find_map(|line| {
                            let (key, value) = line.split_once(':')?;
                            key.eq_ignore_ascii_case("content-length").then(|| value.trim().parse().unwrap())
                        }).unwrap_or(0);
                        if bytes.len() >= end + 4 + length { break; }
                    }
                }
                started.send(()).unwrap();
                gate.acquire().await.unwrap().forget();
                let body = r#"{"text":"fixture transcript","choices":[{"message":{"role":"assistant","content":"fixture vision"},"finish_reason":"stop"}]}"#;
                let response = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                socket.write_all(response.as_bytes()).await.unwrap();
            });
        }
    });
    let (bus, mut events) = EventBus::new(256);
    let mut config = RuntimeConfig::default();
    config.providers.insert(
        "fixture".into(),
        ProviderConfig {
            model_parameters: Default::default(),
            api_type: Default::default(),
            base_url: format!("http://{address}/v1"),
            api_key: "fixture".into(),
            timeout_seconds: 30,
            max_tokens: 128,
            temperature: 0.0,
        },
    );
    config.vision_primary.provider = "fixture".into();
    config.vision_primary.model = "gpt-4o".into();
    config.asr_primary.provider = "fixture".into();
    config.asr_primary.model = "whisper-1".into();
    let tts = Arc::new(TtsService::new(
        Arc::new(std::sync::RwLock::new(config.clone())),
        Arc::new(String::new),
        Arc::new(|| "elaina".into()),
        Arc::new(crate::interface::ObjectRegistry::new()),
        Arc::new(crate::infra::supervisor::ExternalProcessSupervisor::new(
            bus.clone(),
        )),
        bus.clone(),
    ));
    let engine = MultimodalEngine::spawn(
        tts,
        Arc::new(AsrService::new(config.clone())),
        Arc::new(VisionService::new(config)),
        bus,
    );
    engine.transcribe_tracked("asr_cmd".into(), "asr".into(), vec![0; 16000]);
    engine.analyze_tracked(
        "vision_cmd".into(),
        "vision".into(),
        "describe",
        vec![],
        crate::interface::VisionRequestContext::manual(),
    );
    for _ in 0..2 {
        tokio::time::timeout(Duration::from_secs(5), started_rx.recv())
            .await
            .expect("both providers must start")
            .unwrap();
    }
    engine.analyze_tracked(
        "overflow_cmd".into(),
        "overflow".into(),
        "describe",
        vec![],
        crate::interface::VisionRequestContext::manual(),
    );
    assert_eq!(
        terminal(&mut events, "overflow").await.status,
        Some(OperationStatus::Failed)
    );
    engine
        .begin_speech_stream(
            "speech_cmd".into(),
            "speech".into(),
            "turn".into(),
            "stardust.default".into(),
            "stardust".into(),
            "display".into(),
            "ja".into(),
            1,
        )
        .unwrap();
    engine.cancel_speech("speech", Some("turn".into()));
    let cancelled = terminal(&mut events, "speech").await;
    assert_eq!(cancelled.status, Some(OperationStatus::Cancelled));
    assert_eq!(cancelled.payload["session_id"], "stardust.default");
    // Empty streams exercise the real actor and command handler without synthesizing audio.
    assert_scoped_speech_cancellation(&engine, &mut events).await;
    assert_eq!(release.available_permits(), 0);
    release.add_permits(2);
    let mut finished = std::collections::HashSet::new();
    tokio::time::timeout(Duration::from_secs(5), async {
        while finished.len() < 2 {
            if let AppEvent::Object(event) = events.recv().await.unwrap() {
                if event.status == Some(OperationStatus::Finished) {
                    finished.insert(event.correlation_id.unwrap());
                }
            }
        }
    })
    .await
    .unwrap();
    assert!(finished.contains("asr") && finished.contains("vision"));
    // Let the actor reap completed tasks before testing a fresh admission.
    tokio::task::yield_now().await;
    engine.analyze_tracked(
        "recovery_cmd".into(),
        "recovery".into(),
        "describe",
        vec![],
        crate::interface::VisionRequestContext::manual(),
    );
    tokio::time::timeout(Duration::from_secs(5), started_rx.recv())
        .await
        .unwrap()
        .unwrap();
    release.add_permits(1);
    assert_eq!(
        terminal(&mut events, "recovery").await.status,
        Some(OperationStatus::Finished)
    );
    drop(engine);
    server.abort();
}
