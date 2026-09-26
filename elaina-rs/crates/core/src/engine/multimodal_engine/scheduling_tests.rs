use super::*;
use std::time::Duration;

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

#[tokio::test]
async fn admission_is_bounded_but_fifo_cancel_and_commit_remain_available() {
    let (bus, mut events) = EventBus::new(32);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let engine = MultimodalEngine {
        metadata: ObjectMetadata::new("engine.multimodal", ObjectType::Engine, "fixture"),
        command_tx: tx,
        command_slots: Arc::new(tokio::sync::Semaphore::new(COMMAND_CAPACITY)),
        event_bus: bus,
    };
    for _ in 0..COMMAND_CAPACITY {
        engine
            .enqueue(MultimodalCommand::TranscribeAudio {
                causation_id: "cmd".into(),
                correlation_id: "queued".into(),
                pcm_bytes: vec![],
            })
            .unwrap();
    }
    assert!(engine
        .enqueue(MultimodalCommand::TranscribeAudio {
            causation_id: "overflow_cmd".into(),
            correlation_id: "overflow".into(),
            pcm_bytes: vec![],
        })
        .is_err());
    let rejected = terminal(&mut events, "overflow").await;
    assert_eq!(rejected.status, Some(OperationStatus::Failed));
    assert_eq!(rejected.causation_id.as_deref(), Some("overflow_cmd"));
    engine.cancel_speech("speech", None);
    engine.commit_speech_stream("speech").unwrap();
    for _ in 0..COMMAND_CAPACITY {
        assert!(matches!(
            rx.recv().await.unwrap().command,
            MultimodalCommand::TranscribeAudio { .. }
        ));
    }
    assert!(matches!(
        rx.recv().await.unwrap().command,
        MultimodalCommand::CancelSpeech { .. }
    ));
    assert!(matches!(
        rx.recv().await.unwrap().command,
        MultimodalCommand::CommitSpeechStream { .. }
    ));
    assert_eq!(engine.command_slots.available_permits(), COMMAND_CAPACITY);
    engine
        .begin_speech_stream(
            "cmd".into(),
            "speech".into(),
            "turn".into(),
            "default".into(),
            "companion".into(),
            "".into(),
            "ja".into(),
            1,
        )
        .unwrap();
    drop(rx);
    assert!(engine.commit_speech_stream("speech").is_err());
}
