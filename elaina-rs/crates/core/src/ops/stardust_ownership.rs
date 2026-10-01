//! Explicit loopback fixtures for the exact debug artifact; no paid providers or user stores.
use crate::engine::dialogue_engine::{DialogueEngine, DialogueExecutor, DialogueInput};
use crate::infra::database::json_conversation::JsonConversationStore;
use crate::infra::loader::config::{ModelRoute, ProviderConfig, RuntimeConfig};
use crate::interface::bus::EventBus;
use crate::interface::event_types::AppEvent;
use crate::interface::{BusinessOwner, OperationStatus};
use crate::service::dialogue::turn_policy::DialogueTurnContext;
use crate::service::stardust::conversation::{ConversationService, ConversationSettings};
use crate::{AppError, Result};
use futures::future::BoxFuture;
use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::Notify;
struct FixtureDirectory(std::path::PathBuf);
impl Drop for FixtureDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn check(condition: bool, message: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(AppError::Other(format!(
            "Stardust ownership fixture: {message}"
        )))
    }
}
fn context(session: &str) -> DialogueTurnContext {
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
pub async fn run() -> Result<Value> {
    let directory = FixtureDirectory(
        std::env::temp_dir().join(crate::interface::new_protocol_id("stardust-ownership")),
    );
    std::fs::create_dir_all(&directory.0)?;
    let store_path = directory.0.join("conversations.json");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await?;
        let mut bytes = Vec::new();
        let mut buffer = [0; 8192];
        let request = loop {
            let count = socket.read(&mut buffer).await?;
            if count == 0 {
                return Err(AppError::Other("Fixture request closed".into()));
            }
            bytes.extend_from_slice(&buffer[..count]);
            let Some(split) = bytes.windows(4).position(|v| v == b"\r\n\r\n") else {
                continue;
            };
            let headers = String::from_utf8_lossy(&bytes[..split]).to_lowercase();
            let length = headers
                .lines()
                .find_map(|l| l.strip_prefix("content-length: "))
                .ok_or_else(|| AppError::Other("Fixture request length missing".into()))?
                .trim()
                .parse::<usize>()
                .map_err(|e| AppError::Other(e.to_string()))?;
            if bytes.len() < split + 4 + length {
                continue;
            }
            break serde_json::from_slice::<Value>(&bytes[split + 4..split + 4 + length])?;
        };
        let delta = json!({"type":"scene_delta","location":"星空下的旅馆"});
        let beat = json!({"type":"beat","schemaId":"elaina.stardust.conversation-beat.v1","sequence":1,"narrationZh":"她望向窗外。","speechZh":"旅途还会继续。","speech":"旅途还会继续。","speechLanguage":"zh","emotion":"Normal","motion":"none","pauseAfterMs":0,"finalBeat":true});
        let event = json!({"choices":[{"delta":{"content":format!("{delta}\n{beat}\n")}}]});
        let body = format!("data: {event}\n\ndata: [DONE]\n\n");
        socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes()).await?;
        Ok::<Value, AppError>(request)
    });
    let mut config = RuntimeConfig::default();
    config.providers.clear();
    config.providers.insert(
        "fixture".into(),
        ProviderConfig {
            base_url: format!("http://{address}/v1"),
            api_key: "local-only".into(),
            timeout_seconds: 5,
            max_tokens: 1024,
            temperature: 0.0,
            api_type: Default::default(),
            model_parameters: Default::default(),
        },
    );
    config.stardust.model_primary = ModelRoute {
        provider: "fixture".into(),
        model: "independent-stardust-model".into(),
        ..Default::default()
    };
    config.stardust.model_backup = None;
    config.stardust.persona = "STARDUST_OWN_PERSONA".into();
    config.stardust.voice_enabled = false;
    config.companion.tts_speech_language = "zh".into();
    let settings = ConversationSettings::from_runtime(&config);
    let store = Arc::new(JsonConversationStore::open(&store_path)?);
    let service = ConversationService::new(
        Arc::new(move || settings.clone()),
        "LUMOS_BOOT_PERSONA".into(),
        store.clone(),
    );
    let (bus, _) = EventBus::new(32);
    let bus = bus.with_dialogue_context(
        "engine.stardust.conversation",
        Some("ui.frontend".into()),
        Some("fixture_turn".into()),
        Some("fixture_command".into()),
        "shared_session",
        "stardust",
    );
    service
        .reply_stream_owned(
            "继续旅途",
            "",
            "",
            "shared_session",
            crate::interface::reply::TurnOrigin::Direct,
            bus,
            context("shared_session"),
            Arc::new(AtomicBool::new(false)),
        )
        .await?;
    let request = server.await.map_err(|e| AppError::Other(e.to_string()))??;
    check(
        request["model"] == "independent-stardust-model",
        "wrong selected model",
    )?;
    check(request.get("tools").is_none(), "chapter exposed tools")?;
    let sent = request.to_string();
    check(
        sent.contains("STARDUST_OWN_PERSONA") && !sent.contains("LUMOS_BOOT_PERSONA"),
        "persona ownership leaked",
    )?;
    let branch = store.create_branch("shared_session", Some("fixture_turn"))?;
    check(branch.alternatives.len() == 1, "turn persistence missing")?;
    let expected = serde_json::to_value(&branch)?;
    drop(service);
    drop(store);
    let restored = JsonConversationStore::open(&store_path)?.get_or_create("shared_session")?;
    check(
        serde_json::to_value(&restored)? == expected,
        "restart changed content or branches",
    )?;
    let actor = actor_acceptance().await?;
    Ok(
        json!({"provider":"loopback deterministic fixture","independent_model":true,"independent_persona":true,"chapter_no_tools":true,
        "conversation_turns":restored.alternatives.len(),"branches":restored.branches.len(),"scene_location":restored.scene.location,"restart_equivalent":true,"actors":actor,
        "scope":"actual owner scheduler and platform conversation provider/parser/persistence; no foreground or audible quality claim"}),
    )
}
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
                    bus.correlation_id().unwrap_or_default(),
                    cancel,
                    release.clone(),
                ))
                .map_err(|e| AppError::Other(e.to_string()))?;
            release.notified().await;
            Ok(())
        })
    }
    fn custom<'a>(
        &'a self,
        _provider: String,
        _model: String,
        _prompt: String,
        _messages: Vec<Value>,
        _schema: Option<Value>,
        _conversation: Option<String>,
        _participant: Option<String>,
        _cancel: Arc<AtomicBool>,
    ) -> BoxFuture<'a, Result<String>> {
        Box::pin(async { Ok("fixture".into()) })
    }
}
async fn actor_acceptance() -> Result<Value> {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let probe = Arc::new(Probe { started: tx });
    let asr = Arc::new(crate::service::speech::asr::AsrService::new(
        RuntimeConfig::default(),
    ));
    let (bus, mut events) = EventBus::new(64);
    let lumos = DialogueEngine::spawn_diagnostic(
        BusinessOwner::Lumos,
        probe.clone(),
        asr.clone(),
        bus.clone(),
        4,
    );
    let stardust = DialogueEngine::spawn_diagnostic(BusinessOwner::Stardust, probe, asr, bus, 4);
    lumos.send_text_tracked(
        "fixture_lumos".into(),
        "reused_turn".into(),
        "daily",
        "same",
    )?;
    for session in ["same", "other"] {
        stardust.send_text_with_context_tracked(
            format!("fixture_{session}"),
            "reused_turn".into(),
            "chapter",
            session,
            "",
            "",
            crate::interface::reply::TurnOrigin::Direct,
            context(session),
        )?;
    }
    let mut started = Vec::new();
    for _ in 0..3 {
        started.push(
            tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
                .await
                .map_err(|_| AppError::Other("Independent actor start timed out".into()))?
                .ok_or_else(|| AppError::Other("Actor fixture channel closed".into()))?,
        );
    }
    stardust.interrupt_owned_diagnostic("wrong", "reused_turn");
    check(
        started
            .iter()
            .all(|(_, _, token, _)| !token.load(Ordering::SeqCst)),
        "wrong session cancelled an operation",
    )?;
    stardust.interrupt_owned_diagnostic("same", "reused_turn");
    check(
        started
            .iter()
            .filter(|(_, _, token, _)| token.load(Ordering::SeqCst))
            .count()
            == 1,
        "cancellation crossed an owner/session",
    )?;
    stardust.send_text_with_context_tracked(
        "fixture_next".into(),
        "next_turn".into(),
        "next",
        "same",
        "",
        "",
        crate::interface::reply::TurnOrigin::Direct,
        context("same"),
    )?;
    let next = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
        .await
        .map_err(|_| AppError::Other("Cancelled future did not release session queue".into()))?
        .ok_or_else(|| AppError::Other("Actor fixture closed".into()))?;
    check(
        next.1 == "next_turn" && !next.2.load(Ordering::SeqCst),
        "new operation reused cancellation state",
    )?;
    for (_, _, token, release) in started {
        if !token.load(Ordering::SeqCst) {
            release.notify_one();
        }
    }
    next.3.notify_one();
    let mut terminal = false;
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
                check(
                    event.payload["session_id"] == "same",
                    "cancelled event routed elsewhere",
                )?;
                terminal = true;
            }
        }
    }
    check(terminal, "owned cancellation terminal event missing")?;
    Ok(
        json!({"concurrent_owners":true,"concurrent_platform_sessions":true,"reused_textual_ids_isolated":true,"wrong_session_ignored":true,"cancelled_future_released_queue":true,"next_turn_has_fresh_token":true,"owned_terminal_event":true}),
    )
}
