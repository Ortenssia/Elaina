//! Phase 2C Long-RP Offline Regression Suite + Phase 2A/2B Loopback SSE Gate.
//!
//! 100% deterministic, zero-network offline integration tests backed by a local
//! loopback OpenAI-compatible SSE server (`127.0.0.1:0`, `TCP_NODELAY`), an
//! isolated RAII temp workspace, `TheaterManager::new(&root)`, and
//! `SqliteMemoryRepository::open_in_memory()`.
//!
//! Run with:
//! `cargo test -p elaina-core --test theater_long_rp_regression -- --nocapture`

use std::collections::{BTreeMap, VecDeque};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use elaina_core::domain::stage::{
    default_universal_persona_analyzer_config, CameraCue, CharacterCard, CharacterVisualKind,
    LorebookEntry, LorebookEntryTemporal, LorebookPosition, LorebookSelectiveLogic,
    LorebookTemporalState, MemoryScope, PromptRole, SceneDirective, StageBeat, StageSurface,
    TheaterBranchPersonaState, TheaterPersonaDossierEntry, TheaterTurnMetrics, Worldbook,
    STAGE_BEAT_SCHEMA_ID,
};
use elaina_core::infra::database::sqlite_memory::SqliteMemoryRepository;
use elaina_core::infra::database::MemoryRepo;
use elaina_core::infra::embedding::local_e5::LocalE5Embedder;
use elaina_core::infra::loader::config::{ProviderApiType, ProviderConfig, RuntimeConfig};
use elaina_core::interface::bus::EventBus;
use elaina_core::interface::event_types::AppEvent;
use elaina_core::runtime::theater::{
    TheaterChronicleEntry, TheaterCompactionSettings, TheaterManager, TheaterMemoryTableUpdateMode,
    TheaterStoryNode, TheaterTurn,
};
use elaina_core::service::performance::default_theater_memory_tables;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::Notify;

// ── Isolated RAII Temp Workspace ──────────────────────────────────────────────

struct TempWorkspaceGuard {
    root: PathBuf,
}

impl TempWorkspaceGuard {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!(
            "elaina_theater_long_rp_{tag}_{}_{}",
            std::process::id(),
            nanos
        ));
        std::fs::create_dir_all(&root).expect("create isolated temp workspace");
        Self { root }
    }
}

impl Drop for TempWorkspaceGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

// ── Deterministic Loopback OpenAI-Compatible SSE Server ──────────────────────

enum SseStep {
    Delay(Duration),
    Reasoning(String),
    Content(String),
    ContentMarked(String, Arc<Mutex<Option<Instant>>>),
    Usage(Value),
    Notify(Arc<Notify>),
    WaitNotify(Arc<Notify>),
    Done,
}

struct LoopbackSseServer {
    addr: SocketAddr,
    captured_requests: Arc<Mutex<Vec<Value>>>,
    task: tokio::task::JoinHandle<()>,
}

impl LoopbackSseServer {
    async fn start(scripts: Vec<Vec<SseStep>>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind loopback listener");
        let addr = listener.local_addr().expect("listener local_addr");
        let queue = Arc::new(Mutex::new(VecDeque::from(scripts)));
        let captured_requests = Arc::new(Mutex::new(Vec::new()));
        let captured_clone = Arc::clone(&captured_requests);

        let task = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                // Disable Nagle so every SSE chunk hits the client immediately.
                let _ = socket.set_nodelay(true);
                let script_opt = queue.lock().unwrap().pop_front();
                let captured = Arc::clone(&captured_clone);
                tokio::spawn(async move {
                    let Some(body_json) = read_http_json_request(&mut socket).await else {
                        return;
                    };
                    captured.lock().unwrap().push(body_json);

                    let Some(steps) = script_opt else {
                        let err = r#"{"error":{"message":"loopback script queue exhausted"}}"#;
                        let resp = format!(
                            "HTTP/1.1 500 Internal Server Error\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{err}",
                            err.len()
                        );
                        let _ = socket.write_all(resp.as_bytes()).await;
                        let _ = socket.flush().await;
                        return;
                    };

                    let headers = "HTTP/1.1 200 OK\r\n\
                        Content-Type: text/event-stream; charset=utf-8\r\n\
                        Cache-Control: no-cache\r\n\
                        Transfer-Encoding: chunked\r\n\
                        Connection: close\r\n\r\n";
                    if socket.write_all(headers.as_bytes()).await.is_err() {
                        return;
                    }
                    if socket.flush().await.is_err() {
                        return;
                    }

                    for step in steps {
                        match step {
                            SseStep::Delay(dur) => {
                                tokio::time::sleep(dur).await;
                            }
                            SseStep::Reasoning(text) => {
                                let payload = json!({
                                    "choices": [{
                                        "index": 0,
                                        "delta": { "reasoning_content": text }
                                    }]
                                });
                                let frame = format!("data: {payload}\n\n");
                                if !write_chunked(&mut socket, frame.as_bytes()).await {
                                    return;
                                }
                            }
                            SseStep::Content(text) => {
                                let payload = json!({
                                    "choices": [{
                                        "index": 0,
                                        "delta": { "content": text }
                                    }]
                                });
                                let frame = format!("data: {payload}\n\n");
                                if !write_chunked(&mut socket, frame.as_bytes()).await {
                                    return;
                                }
                            }
                            SseStep::ContentMarked(text, stamp) => {
                                *stamp.lock().unwrap() = Some(Instant::now());
                                let payload = json!({
                                    "choices": [{
                                        "index": 0,
                                        "delta": { "content": text }
                                    }]
                                });
                                let frame = format!("data: {payload}\n\n");
                                if !write_chunked(&mut socket, frame.as_bytes()).await {
                                    return;
                                }
                            }
                            SseStep::Usage(usage) => {
                                let payload = json!({
                                    "choices": [],
                                    "usage": usage,
                                });
                                let frame = format!("data: {payload}\n\n");
                                if !write_chunked(&mut socket, frame.as_bytes()).await {
                                    return;
                                }
                            }
                            SseStep::Notify(notify) => {
                                notify.notify_one();
                            }
                            SseStep::WaitNotify(notify) => {
                                notify.notified().await;
                            }
                            SseStep::Done => {
                                if !write_chunked(&mut socket, b"data: [DONE]\n\n").await {
                                    return;
                                }
                            }
                        }
                    }

                    let _ = socket.write_all(b"0\r\n\r\n").await;
                    let _ = socket.flush().await;
                });
            }
        });

        Self {
            addr,
            captured_requests,
            task,
        }
    }

    fn captured(&self) -> Vec<Value> {
        self.captured_requests.lock().unwrap().clone()
    }
}

impl Drop for LoopbackSseServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn write_chunked(socket: &mut tokio::net::TcpStream, data: &[u8]) -> bool {
    let header = format!("{:x}\r\n", data.len());
    if socket.write_all(header.as_bytes()).await.is_err() {
        return false;
    }
    if socket.write_all(data).await.is_err() {
        return false;
    }
    if socket.write_all(b"\r\n").await.is_err() {
        return false;
    }
    socket.flush().await.is_ok()
}

async fn read_http_json_request(socket: &mut tokio::net::TcpStream) -> Option<Value> {
    let mut buf = Vec::with_capacity(8192);
    let mut chunk = [0u8; 4096];
    let header_end;
    loop {
        let n = socket.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
    }
    let headers_str = String::from_utf8_lossy(&buf[..header_end]).to_ascii_lowercase();
    let content_length: usize = headers_str
        .lines()
        .find_map(|line| line.strip_prefix("content-length:"))
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0);

    while buf.len() < header_end + content_length {
        let n = socket.read(&mut chunk).await.ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let body = &buf[header_end..(header_end + content_length).min(buf.len())];
    serde_json::from_slice(body).ok()
}

// ── Test Harness Helpers ─────────────────────────────────────────────────────

fn make_loopback_config(addr: SocketAddr) -> RuntimeConfig {
    let mut config = RuntimeConfig::default();
    config.reason_primary.provider = "loopback".into();
    config.reason_primary.model = "loopback-rp".into();
    config.providers.insert(
        "loopback".into(),
        ProviderConfig {
            base_url: format!("http://{addr}/v1"),
            api_key: "loopback-test-key".into(),
            api_keys: Vec::new(),
            api_key_strategy: Default::default(),
            timeout_seconds: 15,
            model_parameters: Default::default(),
            enabled_models: Vec::new(),
            api_type: ProviderApiType::OpenaiChat,
            max_tokens: 1024,
            temperature: 0.0,
        },
    );
    config
}

fn make_in_memory_repo() -> Arc<dyn MemoryRepo> {
    Arc::new(SqliteMemoryRepository::open_in_memory().expect("open in-memory sqlite repo"))
}

fn make_stage_beat(seq: u64, speaker: &str, display_text: &str) -> StageBeat {
    StageBeat {
        schema_id: STAGE_BEAT_SCHEMA_ID.into(),
        sequence: seq,
        surface: StageSurface::Theater,
        speaker_id: speaker.into(),
        display_text: display_text.into(),
        speech_text: display_text.into(),
        speech_language: "zh".into(),
        emotion: "calm".into(),
        motion: "none".into(),
        posture: None,
        pause_after_ms: 0,
        presence_level: Default::default(),
        camera: Some(CameraCue::Center),
        scene_directive: Some(SceneDirective {
            scene_tag: "rainy_inn".into(),
            lighting: Some("warm_lamp".into()),
            bgm_mood: Some("quiet_rain".into()),
            prompt_hint: None,
            generate_cg: false,
        }),
        final_beat: true,
    }
}

fn make_lore_entry(
    id: &str,
    name: &str,
    keys: &[&str],
    content: &str,
    enabled: bool,
    constant: bool,
) -> LorebookEntry {
    LorebookEntry {
        id: id.into(),
        name: name.into(),
        keys: keys.iter().map(|s| (*s).to_string()).collect(),
        secondary_keys: Vec::new(),
        content: content.into(),
        priority: 100,
        order: 100,
        position: LorebookPosition::BeforeChar,
        depth: 0,
        role: PromptRole::System,
        enabled,
        constant,
        selective: false,
        use_regex: false,
        recursive: false,
        prevent_recursion: false,
        case_sensitive: false,
        match_whole_words: false,
        scan_depth: None,
        selective_logic: LorebookSelectiveLogic::AndAny,
        exclude_recursion: false,
        sticky: None,
        cooldown: None,
        delay: None,
        use_probability: false,
        probability: 100,
        group: String::new(),
        group_weight: 100,
        outlet_name: None,
        delay_until_recursion: None,
        extensions: None,
    }
}

fn make_card(id: &str, name: &str, first_mes: &str, lorebook: Vec<LorebookEntry>) -> CharacterCard {
    CharacterCard {
        id: id.into(),
        name: name.into(),
        character_version: "1.0".into(),
        source_update_url: None,
        description: format!("{name}是旅途中冷静克制的记录者。"),
        personality: "沉稳、细致、守信。".into(),
        scenario: "雨夜港口旅店。当前分支标记={{getvar::branch_flag}}".into(),
        first_mes: first_mes.into(),
        mes_example: String::new(),
        system_prompt: String::new(),
        creator_notes: String::new(),
        post_history_instructions: String::new(),
        alternate_greetings: Vec::new(),
        tags: vec!["phase2c".into()],
        visual_kind: CharacterVisualKind::CardAvatar,
        avatar_path: None,
        expression_sprites: BTreeMap::new(),
        voice_binding: None,
        memory_scope: MemoryScope::Isolated,
        lorebook,
        linked_worldbooks: Vec::new(),
        regex_scripts: Vec::new(),
        tavern_helper_scripts: Vec::new(),
        ruby_analyzer_config: None,
        ..Default::default()
    }
}

fn make_story_node(
    id: &str,
    parent_id: Option<&str>,
    user_input: Option<&str>,
    display_text: &str,
    raw_output: Option<&str>,
    created_at: &str,
) -> TheaterStoryNode {
    TheaterStoryNode {
        id: id.into(),
        parent_id: parent_id.map(ToOwned::to_owned),
        user_input: user_input.map(ToOwned::to_owned),
        user_attachments: Vec::new(),
        stage_turn: TheaterTurn {
            id: id.into(),
            role: "stage".into(),
            user_input: None,
            user_attachments: Vec::new(),
            beats: vec![make_stage_beat(1, "伊蕾娜", display_text)],
            suggested_actions: Vec::new(),
            background_path: None,
            cg_path: None,
            cg_prompt: None,
            inline_illustrations: Vec::new(),
            thinking_text: None,
            metrics: None,
            stat_data: None,
            raw_output: Some(raw_output.unwrap_or(display_text).to_string()),
            extra: serde_json::Map::new(),
            created_at: created_at.into(),
        },
        stat_data: None,
        memory_tables: None,
        variables: None,
        lorebook_state: None,
        chat_metadata: None,
        extra: serde_json::Map::new(),
        created_at: created_at.into(),
    }
}

fn flatten_request_messages(req: &Value) -> String {
    req.get("messages")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .map(|m| {
                    let role = m.get("role").and_then(Value::as_str).unwrap_or("");
                    let content = m
                        .get("content")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned)
                        .unwrap_or_else(|| m.get("content").map(ToString::to_string).unwrap_or_default());
                    format!("[{role}]\n{content}")
                })
                .collect::<Vec<_>>()
                .join("\n---\n")
        })
        .unwrap_or_default()
}

fn flatten_trace_messages(trace: &elaina_core::domain::stage::PromptAssemblyTrace) -> String {
    trace
        .messages
        .iter()
        .map(|m| format!("[{:?}:{}]\n{}", m.role, m.source, m.content))
        .collect::<Vec<_>>()
        .join("\n---\n")
}

/// Disable background post-turn sidecars (memory table sidecar / auto CG) so only
/// foreground turn traffic hits the loopback SSE server.
fn disable_background_sidecars(mgr: &TheaterManager, session_id: &str) {
    mgr.update_memory_tables(
        session_id,
        None,
        Some(false),
        Some(false),
        Some(TheaterMemoryTableUpdateMode::Manual),
        false,
        false,
    )
    .expect("disable memory table sidecar");
}

/// Replace an existing session with a deterministically seeded `TheaterSession`
/// (deletes any prior stub so `merge_and_save_sync_session` inserts verbatim without
/// timestamp-based merge ambiguity).
fn replace_seeded_session(
    mgr: &TheaterManager,
    session: elaina_core::runtime::theater::TheaterSession,
) {
    let _ = mgr.delete_session(&session.id);
    mgr.merge_and_save_sync_session(session)
        .expect("persist seeded session");
}

fn apply_prose_delta(accumulated: &mut String, payload: &Value) {
    let incremental = payload
        .get("incremental")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if incremental {
        if let Some(delta) = payload.get("deltaText").and_then(Value::as_str) {
            accumulated.push_str(delta);
        }
    } else if let Some(full) = payload.get("displayText").and_then(Value::as_str) {
        *accumulated = full.to_string();
    }
}

// ── Test 1: Phase 2A Loopback SSE First-Prose Immediate & Trailing Flush ─────

#[tokio::test]
async fn phase2a_loopback_sse_first_prose_immediate_and_trailing_flush() {
    let ws = TempWorkspaceGuard::new("phase2a_sse");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();

    let send_first_prose_sent = Arc::new(Mutex::new(None::<Instant>));
    let send_tail_sent = Arc::new(Mutex::new(None::<Instant>));
    let cont_first_prose_sent = Arc::new(Mutex::new(None::<Instant>));
    let cont_tail_sent = Arc::new(Mutex::new(None::<Instant>));

    let make_phase2a_script =
        |first_stamp: Arc<Mutex<Option<Instant>>>, tail_stamp: Arc<Mutex<Option<Instant>>>| {
            vec![
                SseStep::Delay(Duration::from_millis(65)),
                SseStep::Reasoning("thinking step 1".into()),
                // 5ms after reasoning: strictly inside the 32ms ProseStreamFlusher throttle window!
                SseStep::Delay(Duration::from_millis(5)),
                SseStep::ContentMarked("FIRST_PROSE_MARKER 正文首段".into(), first_stamp),
                // 600ms pause before trailing chunk (split across two tight frames to also test EOF flush)
                SseStep::Delay(Duration::from_millis(600)),
                SseStep::ContentMarked(" 尾段".into(), tail_stamp),
                SseStep::Delay(Duration::from_millis(2)),
                SseStep::Content("补充".into()),
                SseStep::Usage(json!({
                    "prompt_tokens": 5000,
                    "completion_tokens": 40,
                    "prompt_tokens_details": { "cached_tokens": 4000 }
                })),
                SseStep::Done,
            ]
        };

    let server = LoopbackSseServer::start(vec![
        make_phase2a_script(
            Arc::clone(&send_first_prose_sent),
            Arc::clone(&send_tail_sent),
        ),
        make_phase2a_script(
            Arc::clone(&cont_first_prose_sent),
            Arc::clone(&cont_tail_sent),
        ),
    ])
    .await;
    let config = make_loopback_config(server.addr);

    let card = mgr
        .save_authored_card(
            make_card("card_p2a", "伊蕾娜", "序幕开场白。", Vec::new()),
            None,
        )
        .expect("save card");

    // ── Sub-case A: send_turn ────────────────────────────────────────────────
    let sess_send = mgr
        .create_session(&card.id, Some("Phase2A Send".into()), None)
        .expect("create send session");
    disable_background_sidecars(&mgr, &sess_send.id);

    let (bus_send, mut rx_send) = EventBus::new(256);
    let send_session_id = sess_send.id.clone();
    let send_collector = tokio::spawn(async move {
        let mut streamed_prose = String::new();
        let mut first_marker_recv: Option<Instant> = None;
        let mut prose_event_count = 0usize;
        while let Ok(ev) = rx_send.recv().await {
            if let AppEvent::Object(obj) = ev {
                if obj.payload.get("domain").and_then(Value::as_str) != Some("theater")
                    || obj.payload.get("sessionId").and_then(Value::as_str)
                        != Some(send_session_id.as_str())
                {
                    continue;
                }
                match obj.payload.get("event").and_then(Value::as_str) {
                    Some("prose_delta") => {
                        prose_event_count += 1;
                        apply_prose_delta(&mut streamed_prose, &obj.payload);
                        if first_marker_recv.is_none()
                            && streamed_prose.contains("FIRST_PROSE_MARKER")
                        {
                            first_marker_recv = Some(Instant::now());
                        }
                    }
                    Some("turn_finished") => break,
                    _ => {}
                }
            }
        }
        (streamed_prose, first_marker_recv, prose_event_count)
    });

    let send_res = mgr
        .send_turn(
            &sess_send.id,
            "请开始讲述今晚的旅店奇谭。",
            &config,
            local_e5.clone(),
            &repo,
            &bus_send,
        )
        .await
        .expect("send_turn succeeds");

    let (send_streamed_prose, send_first_recv, send_event_count) =
        tokio::time::timeout(Duration::from_secs(5), send_collector)
            .await
            .expect("send collector timeout")
            .expect("send collector join");

    let send_first_sent = send_first_prose_sent
        .lock()
        .unwrap()
        .expect("server sent first prose chunk for send_turn");
    let send_tail_at = send_tail_sent
        .lock()
        .unwrap()
        .expect("server sent tail chunk for send_turn");
    let send_first_at =
        send_first_recv.expect("EventBus received FIRST_PROSE_MARKER during send_turn");
    let send_latency_ms = send_first_at
        .saturating_duration_since(send_first_sent)
        .as_secs_f64()
        * 1000.0;

    assert!(
        send_first_at < send_tail_at,
        "send_turn: first visible prose MUST arrive strictly before the 600ms tail chunk"
    );
    assert!(
        send_latency_ms < 150.0,
        "send_turn: loopback first-prose emit latency {send_latency_ms:.2}ms exceeded 150ms gate"
    );

    let expected_send_prose = "FIRST_PROSE_MARKER 正文首段 尾段补充";
    let committed_send_prose = send_res["latestTurn"]["beats"][0]["displayText"]
        .as_str()
        .expect("committed displayText");
    assert_eq!(
        committed_send_prose, expected_send_prose,
        "send_turn: committed prose must match verbatim with zero duplication"
    );
    assert_eq!(
        send_streamed_prose, expected_send_prose,
        "send_turn: reassembled EventBus prose_delta stream must match final prose (trailing EOF flush)"
    );
    assert!(
        send_event_count >= 3,
        "expected reasoning + immediate first prose + tail flush events, got {send_event_count}"
    );

    let send_metrics: TheaterTurnMetrics =
        serde_json::from_value(send_res["metrics"].clone()).expect("deserialize send metrics");
    assert!(
        send_metrics.first_prose_ms.is_some(),
        "send_turn: metrics.first_prose_ms must be Some"
    );
    assert!(
        send_metrics.prompt_assemble_ms.is_some(),
        "send_turn: metrics.prompt_assemble_ms must be Some"
    );
    assert_eq!(send_metrics.cached_tokens, Some(4000));
    let send_ratio = send_metrics
        .cache_hit_ratio
        .expect("send_turn cache_hit_ratio");
    assert!(
        (send_ratio - 0.8).abs() < 0.01,
        "send_turn: expected cache_hit_ratio ~ 0.8, got {send_ratio}"
    );

    // ── Sub-case B: continue_node ────────────────────────────────────────────
    let sess_cont = mgr
        .create_session(&card.id, Some("Phase2A Continue".into()), None)
        .expect("create continue session");
    disable_background_sidecars(&mgr, &sess_cont.id);
    let root_node_id = sess_cont.story_nodes[0].id.clone();

    let (bus_cont, mut rx_cont) = EventBus::new(256);
    let cont_session_id = sess_cont.id.clone();
    let cont_collector = tokio::spawn(async move {
        let mut streamed_prose = String::new();
        let mut first_marker_recv: Option<Instant> = None;
        let mut prose_event_count = 0usize;
        while let Ok(ev) = rx_cont.recv().await {
            if let AppEvent::Object(obj) = ev {
                if obj.payload.get("domain").and_then(Value::as_str) != Some("theater")
                    || obj.payload.get("sessionId").and_then(Value::as_str)
                        != Some(cont_session_id.as_str())
                {
                    continue;
                }
                match obj.payload.get("event").and_then(Value::as_str) {
                    Some("prose_delta") => {
                        prose_event_count += 1;
                        apply_prose_delta(&mut streamed_prose, &obj.payload);
                        if first_marker_recv.is_none()
                            && streamed_prose.contains("FIRST_PROSE_MARKER")
                        {
                            first_marker_recv = Some(Instant::now());
                        }
                    }
                    Some("turn_finished") => break,
                    _ => {}
                }
            }
        }
        (streamed_prose, first_marker_recv, prose_event_count)
    });

    let cont_res = mgr
        .continue_node(
            &sess_cont.id,
            &root_node_id,
            &config,
            local_e5,
            &repo,
            &bus_cont,
        )
        .await
        .expect("continue_node succeeds");

    let (cont_streamed_prose, cont_first_recv, cont_event_count) =
        tokio::time::timeout(Duration::from_secs(5), cont_collector)
            .await
            .expect("continue collector timeout")
            .expect("continue collector join");

    let cont_first_sent = cont_first_prose_sent
        .lock()
        .unwrap()
        .expect("server sent first prose chunk for continue_node");
    let cont_tail_at = cont_tail_sent
        .lock()
        .unwrap()
        .expect("server sent tail chunk for continue_node");
    let cont_first_at =
        cont_first_recv.expect("EventBus received FIRST_PROSE_MARKER during continue_node");
    let cont_latency_ms = cont_first_at
        .saturating_duration_since(cont_first_sent)
        .as_secs_f64()
        * 1000.0;

    assert!(
        cont_first_at < cont_tail_at,
        "continue_node: first visible prose MUST arrive strictly before the 600ms tail chunk"
    );
    assert!(
        cont_latency_ms < 150.0,
        "continue_node: loopback first-prose emit latency {cont_latency_ms:.2}ms exceeded 150ms gate"
    );

    let expected_cont_prose = "序幕开场白。FIRST_PROSE_MARKER 正文首段 尾段补充";
    let committed_cont_prose = cont_res["latestTurn"]["beats"][0]["displayText"]
        .as_str()
        .expect("committed continue displayText");
    assert_eq!(
        committed_cont_prose, expected_cont_prose,
        "continue_node: committed prose must match verbatim with zero duplication"
    );
    assert_eq!(
        cont_streamed_prose, expected_cont_prose,
        "continue_node: reassembled EventBus prose_delta stream must match final prose"
    );
    assert!(
        cont_event_count >= 3,
        "expected reasoning + immediate first prose + tail flush events, got {cont_event_count}"
    );

    let cont_metrics: TheaterTurnMetrics =
        serde_json::from_value(cont_res["metrics"].clone()).expect("deserialize continue metrics");
    assert!(
        cont_metrics.first_prose_ms.is_some(),
        "continue_node: metrics.first_prose_ms must be Some"
    );
    assert!(
        cont_metrics.prompt_assemble_ms.is_some(),
        "continue_node: metrics.prompt_assemble_ms must be Some"
    );
    assert_eq!(cont_metrics.cached_tokens, Some(4000));
    let cont_ratio = cont_metrics
        .cache_hit_ratio
        .expect("continue_node cache_hit_ratio");
    assert!(
        (cont_ratio - 0.8).abs() < 0.01,
        "continue_node: expected cache_hit_ratio ~ 0.8, got {cont_ratio}"
    );

    println!(
        "PHASE2A_LOOPBACK_LATENCY send_first_prose_ms={send_latency_ms:.2} continue_first_prose_ms={cont_latency_ms:.2} send_metric_first_prose_ms={:?} continue_metric_first_prose_ms={:?}",
        send_metrics.first_prose_ms, cont_metrics.first_prose_ms
    );
}

// ── Test 2: Phase 2B Honest Cache Accounting & Continue Trace Parity ─────────

#[tokio::test]
async fn phase2b_honest_cache_accounting_and_continue_trace_parity() {
    let ws = TempWorkspaceGuard::new("phase2b_cache");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let (bus, _rx) = EventBus::new(128);

    let server = LoopbackSseServer::start(vec![
        // Turn 1: usage with NO cached_tokens field at all
        vec![
            SseStep::Content("第一幕正文：灯火在雨幕中摇曳。".into()),
            SseStep::Usage(json!({
                "prompt_tokens": 2500,
                "completion_tokens": 80
            })),
            SseStep::Done,
        ],
        // Turn 2: usage with explicit cached_tokens = 0
        vec![
            SseStep::Content("第二幕正文：她将银怀表轻放在木桌上。".into()),
            SseStep::Usage(json!({
                "prompt_tokens": 3000,
                "completion_tokens": 90,
                "prompt_tokens_details": { "cached_tokens": 0 }
            })),
            SseStep::Done,
        ],
        // Turn 3 (continue_node on Turn 2): explicit cached_tokens > 0
        vec![
            SseStep::Content("表盖内侧刻着细密的星轨纹路。".into()),
            SseStep::Usage(json!({
                "prompt_tokens": 3200,
                "completion_tokens": 50,
                "prompt_tokens_details": { "cached_tokens": 2560 }
            })),
            SseStep::Done,
        ],
    ])
    .await;
    let config = make_loopback_config(server.addr);

    let card = mgr
        .save_authored_card(
            make_card("card_p2b", "伊蕾娜", "欢迎来到港口旅店。", Vec::new()),
            None,
        )
        .expect("save card");
    let session = mgr
        .create_session(&card.id, Some("Phase2B Cache".into()), None)
        .expect("create session");
    disable_background_sidecars(&mgr, &session.id);

    // Turn 1: unreported cached_tokens -> MUST remain None (never fabricated as 0)
    let res1 = mgr
        .send_turn(
            &session.id,
            "今晚雨势很大，先点一壶红茶。",
            &config,
            local_e5.clone(),
            &repo,
            &bus,
        )
        .await
        .expect("turn 1");
    let m1: TheaterTurnMetrics =
        serde_json::from_value(res1["metrics"].clone()).expect("turn 1 metrics");
    assert!(!m1.usage_estimated, "turn 1 reported real token usage");
    assert!(
        m1.cached_tokens.is_none(),
        "unreported cached_tokens must be None, got {:?}",
        m1.cached_tokens
    );
    assert!(
        m1.cache_hit_ratio.is_none(),
        "unreported cache_hit_ratio must be None, got {:?}",
        m1.cache_hit_ratio
    );

    // Turn 2: explicit cached_tokens = 0 -> Some(0) and Some(0.0)
    let res2 = mgr
        .send_turn(
            &session.id,
            "把那枚银怀表拿出来看看吧。",
            &config,
            local_e5.clone(),
            &repo,
            &bus,
        )
        .await
        .expect("turn 2");
    let m2: TheaterTurnMetrics =
        serde_json::from_value(res2["metrics"].clone()).expect("turn 2 metrics");
    assert!(!m2.usage_estimated);
    assert_eq!(m2.cached_tokens, Some(0));
    assert_eq!(m2.cache_hit_ratio, Some(0.0));
    let turn2_node_id = res2["latestTurn"]["id"]
        .as_str()
        .expect("turn 2 node id")
        .to_string();

    // Turn 3: continue_node on Turn 2 -> promptTrace == session.lastPromptTrace,
    // dispatchedMessages matches loopback wire request, prefixDiff.comparisonKind == "continue"
    let res3 = mgr
        .continue_node(
            &session.id,
            &turn2_node_id,
            &config,
            local_e5,
            &repo,
            &bus,
        )
        .await
        .expect("turn 3 continue");

    assert_eq!(
        res3["promptTrace"], res3["session"]["lastPromptTrace"],
        "continue_node response promptTrace must equal session.lastPromptTrace"
    );

    let dispatched = res3["promptTrace"]["dispatchedMessages"]
        .as_array()
        .expect("continue_node promptTrace.dispatchedMessages must be present");
    assert!(!dispatched.is_empty());

    let captured = server.captured();
    assert_eq!(captured.len(), 3, "expected exactly 3 loopback HTTP calls");
    let wire_msgs = captured[2]["messages"]
        .as_array()
        .expect("loopback request #3 messages");
    assert_eq!(
        dispatched.len(),
        wire_msgs.len(),
        "dispatchedMessages count must match wire messages received by loopback server"
    );
    for (idx, (trace_msg, wire_msg)) in dispatched.iter().zip(wire_msgs.iter()).enumerate() {
        assert_eq!(
            trace_msg["role"].as_str(),
            wire_msg["role"].as_str(),
            "message {idx} role mismatch between dispatchedMessages and wire payload"
        );
        assert_eq!(
            trace_msg["content"].as_str(),
            wire_msg["content"].as_str(),
            "message {idx} content mismatch between dispatchedMessages and wire payload"
        );
    }

    let prefix_diff = &res3["promptTrace"]["prefixDiff"];
    assert!(
        !prefix_diff.is_null(),
        "continue_node promptTrace.prefixDiff must be populated"
    );
    assert_eq!(
        prefix_diff["comparisonKind"].as_str(),
        Some("continue"),
        "continue_node prefixDiff.comparisonKind must be 'continue'"
    );
}

// ── Test 3: Phase 2C 40-Turn Commitment Recall Under History Window ──────────

#[tokio::test]
async fn phase2c_40_turn_commitment_recall_under_history_window() {
    let ws = TempWorkspaceGuard::new("phase2c_40turns");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let (bus, _rx) = EventBus::new(128);

    let server = LoopbackSseServer::start(vec![vec![
        SseStep::Content("我当然记得：冬至夜在北塔钟楼归还银怀表。".into()),
        SseStep::Usage(json!({
            "prompt_tokens": 6000,
            "completion_tokens": 60,
            "prompt_tokens_details": { "cached_tokens": 4800 }
        })),
        SseStep::Done,
    ]])
    .await;
    let config = make_loopback_config(server.addr);

    let card = mgr
        .save_authored_card(
            make_card("card_40t", "伊蕾娜", "序幕：细雨中的港镇旅店。", Vec::new()),
            None,
        )
        .expect("save card");
    let mut session = mgr
        .create_session(&card.id, Some("40-Turn Commitment Recall".into()), None)
        .expect("create session");

    // Configure compaction + manual memory table mode (active in prompt, zero background sidecars).
    session.memory_table_enabled = true;
    session.memory_table_auto_extract = false;
    session.memory_table_update_mode = TheaterMemoryTableUpdateMode::Manual;
    session.compaction = TheaterCompactionSettings {
        prune_old_status_blocks: true,
        keep_recent_status_turns: 2,
        history_rag_enabled: false,
        ..Default::default()
    };

    const COMMITMENT: &str = "约定：冬至夜在北塔钟楼归还银怀表";

    // Seed 39 turns (node_000 ..= node_038), then dispatch Turn 40 live through loopback SSE.
    session.story_nodes.clear();
    let mut prev_id: Option<String> = None;
    for i in 0..39usize {
        let nid = format!("node_{i:03}");
        let ts = format!("2026-12-26T01:{:02}:00Z", i);
        let user_text = (i > 0).then(|| format!("第{i}幕玩家行动：继续沿港镇调查线索。"));
        let status_bloat = format!(
            "<status>\nEARLY_STATUS_BLOAT_TURN_{i:02}: HP=100 MP=80 疲劳=12\n</status>"
        );
        let body = if i == 3 {
            format!("第三幕场景：她认真记下了这份承诺——{COMMITMENT}。\n{status_bloat}")
        } else {
            format!("第{i}幕常规旅途记录 EARLY_PROSE_TOKEN_{i:02}。\n{status_bloat}")
        };
        let mut node = make_story_node(&nid, prev_id.as_deref(), user_text.as_deref(), &body, Some(&body), &ts);
        if i == 38 {
            let mut tables = default_theater_memory_tables();
            // Record the Turn-3 commitment in sheet 0 (and keep it on the active leaf snapshot).
            let cols = tables[0].columns.len().max(2);
            let mut row = vec![String::new(); cols];
            row[0] = "北塔钟楼之约".into();
            row[1] = COMMITMENT.into();
            tables[0].rows.push(row);
            node.memory_tables = Some(tables.clone());
            session.memory_tables = tables;
        }
        session.story_nodes.push(node);
        prev_id = Some(nid);
    }

    // Record Turn 3's commitment into a branch chronicle covering Turns 1..=20 (hiding covered raw turns).
    let covered_ids: Vec<String> = (1..=20).map(|i| format!("node_{i:03}")).collect();
    session.chronicles.push(TheaterChronicleEntry {
        id: "chron_t1_t20".into(),
        title: "第 1–20 幕旅途纪要".into(),
        tier: "small".into(),
        covered_node_ids: covered_ids,
        start_chapter: 1,
        end_chapter: 20,
        content: format!("前二十幕核心事件归档：{COMMITMENT}。"),
        hide_covered_turns: true,
        enabled: true,
        created_at: "2026-12-26T01:25:00Z".into(),
    });

    // Anchor history window at Turn 30 (`node_030`) so Turns 0..29 raw dialogue is pruned out of history.
    session.active_leaf_id = Some("node_038".into());
    session.history_window_anchor_node_id = Some("node_030".into());
    session
        .branch_history_window_anchors
        .insert("node_038".into(), "node_030".into());
    session.updated_at = "2026-12-26T02:00:00Z".into();

    replace_seeded_session(&mgr, session.clone());

    // Dispatch Turn 40 via loopback SSE!
    let res40 = mgr
        .send_turn(
            &session.id,
            "冬至夜快到了，我们还记得最初的约定吗？",
            &config,
            local_e5,
            &repo,
            &bus,
        )
        .await
        .expect("turn 40 send_turn succeeds");

    let captured = server.captured();
    assert_eq!(captured.len(), 1, "expected 1 loopback request for Turn 40");
    let wire_prompt = flatten_request_messages(&captured[0]);

    // 1. Turn-3 commitment MUST survive into Turn-40 prompt!
    assert!(
        wire_prompt.contains(COMMITMENT),
        "Turn 40 prompt MUST recall Turn-3 commitment '{COMMITMENT}'"
    );

    // 2. Pruned early raw turns (before anchor node_030) and early raw status blocks MUST NOT bloat Turn 40!
    for pruned_idx in [1usize, 3, 10, 20, 25, 29] {
        let bloat_tag = format!("EARLY_STATUS_BLOAT_TURN_{pruned_idx:02}");
        assert!(
            !wire_prompt.contains(&bloat_tag),
            "pruned/old status block '{bloat_tag}' leaked into Turn 40 prompt"
        );
    }
    assert!(
        !wire_prompt.contains("EARLY_PROSE_TOKEN_05"),
        "pre-anchor raw turn node_005 should have been pruned from Turn 40 raw history"
    );
    // Also verify status block pruning stripped older in-window status blocks (e.g. node_031)
    // while keeping recent turns (node_038) intact.
    assert!(
        !wire_prompt.contains("EARLY_STATUS_BLOAT_TURN_31"),
        "older in-window status block EARLY_STATUS_BLOAT_TURN_31 must be pruned by keep_recent_status_turns=2"
    );
    assert!(
        wire_prompt.contains("EARLY_PROSE_TOKEN_38"),
        "recent turn node_038 must still be present in Turn 40 history window"
    );

    // Verify Turn 40 committed cleanly as the 40th node.
    let final_sess = mgr.get_session(&session.id).expect("reload session");
    assert_eq!(final_sess.story_nodes.len(), 40);
    assert!(res40["latestTurn"]["beats"][0]["displayText"]
        .as_str()
        .unwrap_or("")
        .contains("银怀表"));
}

// ── Test 4: Phase 2C NPC Knowledge Boundary & Secret Isolation ───────────────

#[tokio::test]
async fn phase2c_npc_knowledge_boundary_and_secret_isolation() {
    let ws = TempWorkspaceGuard::new("phase2c_secret_iso");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let (bus, _rx) = EventBus::new(128);

    let server = LoopbackSseServer::start(vec![
        vec![
            SseStep::Content("分支A回应：她压低声音确认了地窖机关。".into()),
            SseStep::Usage(json!({ "prompt_tokens": 1200, "completion_tokens": 30 })),
            SseStep::Done,
        ],
        vec![
            SseStep::Content("分支B回应：她微笑着端起红茶，对地窖一无所知。".into()),
            SseStep::Usage(json!({ "prompt_tokens": 1100, "completion_tokens": 30 })),
            SseStep::Done,
        ],
    ])
    .await;
    let config = make_loopback_config(server.addr);

    const SECRET_LORE: &str = "SECRET_VAULT_CODE_OMEGA_917：只有持有暗门密匙的见证者才知道地窖机关。";
    const SECRET_DISABLED: &str = "SECRET_DISABLED_NEVER_LEAK_404";
    const SECRET_CHRONICLE_A: &str = "SECRET_CHRONICLE_BRANCH_A_771：已在密室交换暗号。";
    const SECRET_VAR_A: &str = "SECRET_VAR_BRANCH_A_552";

    let card = mgr
        .save_authored_card(
            make_card(
                "card_secret",
                "伊蕾娜",
                "雨夜旅店大厅安静如常。",
                vec![
                    make_lore_entry(
                        "vault_secret",
                        "地窖机关密录",
                        &["暗门密匙"],
                        SECRET_LORE,
                        true,
                        false,
                    ),
                    make_lore_entry(
                        "disabled_secret",
                        "已禁用机密",
                        &["红茶", "旅店"],
                        SECRET_DISABLED,
                        false,
                        false,
                    ),
                ],
            ),
            None,
        )
        .expect("save card");

    let mut session = mgr
        .create_session(&card.id, Some("Secret Isolation".into()), None)
        .expect("create session");
    session.memory_table_enabled = false;
    session.memory_table_auto_extract = false;
    session.memory_table_update_mode = TheaterMemoryTableUpdateMode::Manual;
    let root_id = session.story_nodes[0].id.clone();

    // Branch A: has keyword trigger "暗门密匙", Branch-A variable, and Branch-A chronicle.
    let mut node_a = make_story_node(
        "node_secret_a",
        Some(&root_id),
        Some("我出示了暗门密匙。"),
        "她微微颔首，示意你随她前往地下室。",
        None,
        "2026-12-26T02:01:00Z",
    );
    let mut vars_a = BTreeMap::new();
    vars_a.insert("branch_flag".into(), SECRET_VAR_A.into());
    node_a.variables = Some(vars_a);

    // Branch B: ordinary tea chat, NO keyword trigger, NO secret variable, NO Branch-A chronicle.
    let mut node_b = make_story_node(
        "node_secret_b",
        Some(&root_id),
        Some("旅店的红茶味道不错。"),
        "炉火正暖，外面的雨丝毫不影响茶香。",
        None,
        "2026-12-26T02:02:00Z",
    );
    let mut vars_b = BTreeMap::new();
    vars_b.insert("branch_flag".into(), "PUBLIC_INN_TEA".into());
    node_b.variables = Some(vars_b);

    session.story_nodes.push(node_a);
    session.story_nodes.push(node_b);
    session.chronicles.push(TheaterChronicleEntry {
        id: "chron_secret_a".into(),
        title: "分支A密室纪要".into(),
        tier: "small".into(),
        covered_node_ids: vec![root_id.clone(), "node_secret_a".into()],
        start_chapter: 1,
        end_chapter: 2,
        content: SECRET_CHRONICLE_A.into(),
        hide_covered_turns: false,
        enabled: true,
        created_at: "2026-12-26T02:03:00Z".into(),
    });
    session.active_leaf_id = Some("node_secret_a".into());
    session.updated_at = "2026-12-26T02:04:00Z".into();

    replace_seeded_session(&mgr, session.clone());

    // 1. Dispatch turn on Branch A -> ALL Branch A secrets present, disabled secret absent.
    mgr.select_node(&session.id, "node_secret_a", true)
        .expect("select branch A");
    mgr.send_turn(
        &session.id,
        "请说明下一步行动。",
        &config,
        local_e5.clone(),
        &repo,
        &bus,
    )
    .await
    .expect("send turn on branch A");

    // 2. Switch to Branch B and dispatch -> ZERO trace of ANY secret!
    mgr.select_node(&session.id, "node_secret_b", true)
        .expect("select branch B");
    mgr.send_turn(
        &session.id,
        "今晚天气真安静呢。",
        &config,
        local_e5.clone(),
        &repo,
        &bus,
    )
    .await
    .expect("send turn on branch B");

    let captured = server.captured();
    assert_eq!(captured.len(), 2);
    let prompt_a = flatten_request_messages(&captured[0]);
    let prompt_b = flatten_request_messages(&captured[1]);

    assert!(
        prompt_a.contains(SECRET_LORE),
        "Branch A prompt must contain keyword-triggered secret lore"
    );
    assert!(
        prompt_a.contains(SECRET_CHRONICLE_A),
        "Branch A prompt must contain Branch A chronicle secret"
    );
    assert!(
        prompt_a.contains(SECRET_VAR_A),
        "Branch A prompt must contain Branch A variable secret"
    );
    assert!(
        !prompt_a.contains(SECRET_DISABLED),
        "Disabled lorebook secret must NEVER leak into Branch A"
    );

    assert!(
        !prompt_b.contains(SECRET_LORE) && !prompt_b.contains("SECRET_VAULT_CODE_OMEGA_917"),
        "Branch B prompt leaked keyword-gated lore secret"
    );
    assert!(
        !prompt_b.contains(SECRET_CHRONICLE_A),
        "Branch B prompt leaked Branch A chronicle secret"
    );
    assert!(
        !prompt_b.contains(SECRET_VAR_A),
        "Branch B prompt leaked Branch A variable secret"
    );
    assert!(
        !prompt_b.contains(SECRET_DISABLED),
        "Disabled lorebook secret leaked into Branch B"
    );

    // 3. Disable the secret lorebook entry on the card and preview Branch A -> secret lore disappears.
    mgr.update_card_lorebook(
        &card.id,
        vec![
            make_lore_entry(
                "vault_secret",
                "地窖机关密录",
                &["暗门密匙"],
                SECRET_LORE,
                false, // now disabled
                false,
            ),
            make_lore_entry(
                "disabled_secret",
                "已禁用机密",
                &["红茶", "旅店"],
                SECRET_DISABLED,
                false,
                false,
            ),
        ],
    )
    .expect("disable card lorebook entry");
    mgr.select_node(&session.id, "node_secret_a", true)
        .expect("select branch A again");
    let disabled_trace = mgr
        .preview_prompt(&session.id, "再看看暗门密匙。", &config, local_e5, &repo)
        .await
        .expect("preview prompt after disabling secret");
    let disabled_prompt = flatten_trace_messages(&disabled_trace);
    assert!(
        !disabled_prompt.contains("SECRET_VAULT_CODE_OMEGA_917"),
        "Disabled card lorebook entry must not appear even when keyword is mentioned"
    );
}

// ── Test 5: Phase 2C Branch A/B Isolation & Mid-Session Worldbook Hot Update ─

#[tokio::test]
async fn phase2c_branch_ab_isolation_and_mid_session_worldbook_hot_update() {
    let ws = TempWorkspaceGuard::new("phase2c_branch_wb");
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let (bus, _rx) = EventBus::new(128);

    let server = LoopbackSseServer::start(vec![
        // Turn 1 (with old worldbook content "旧设定_ALPHA")
        vec![
            SseStep::Content("第一回合回应：确认旧设定已载入。".into()),
            SseStep::Usage(json!({
                "prompt_tokens": 1800,
                "completion_tokens": 40,
                "prompt_tokens_details": { "cached_tokens": 1200 }
            })),
            SseStep::Done,
        ],
        // Turn 2 (mid-session hot worldbook update "旧设定_ALPHA" -> "新设定_BETA", detects prefixDiff)
        vec![
            SseStep::Content("第二回合回应：确认热更新新设定已生效。".into()),
            SseStep::Usage(json!({
                "prompt_tokens": 1900,
                "completion_tokens": 40,
                "prompt_tokens_details": { "cached_tokens": 800 }
            })),
            SseStep::Done,
        ],
        // Turn 3 (after LRU eviction + fresh TheaterManager reload -> persists "新设定_BETA", no "旧设定_ALPHA")
        vec![
            SseStep::Content("第三回合回应：冷重载后仍准确读取新设定。".into()),
            SseStep::Usage(json!({
                "prompt_tokens": 1950,
                "completion_tokens": 40,
                "prompt_tokens_details": { "cached_tokens": 900 }
            })),
            SseStep::Done,
        ],
        // Turn 4 (further worldbook mutation on reloaded manager -> detects prefixDiff again)
        vec![
            SseStep::Content("第四回合回应：二次热更新设定已生效。".into()),
            SseStep::Usage(json!({
                "prompt_tokens": 2000,
                "completion_tokens": 40,
                "prompt_tokens_details": { "cached_tokens": 950 }
            })),
            SseStep::Done,
        ],
    ])
    .await;
    let config = make_loopback_config(server.addr);

    let mgr = Arc::new(TheaterManager::new(&ws.root));

    // Card with sticky/cooldown lore entries whose keywords are never typed directly
    // (for sticky isolation) + a shared keyword entry (for cooldown isolation).
    let card = mgr
        .save_authored_card(
            make_card(
                "card_branch_ab",
                "伊蕾娜",
                "旅途开端：微风轻拂港镇。",
                vec![
                    make_lore_entry(
                        "sticky_alpha",
                        "分支A黏性设定",
                        &["NEVER_TYPED_KW_A"],
                        "LORE_STICKY_ALPHA_ONLY",
                        true,
                        false,
                    ),
                    make_lore_entry(
                        "sticky_beta",
                        "分支B黏性设定",
                        &["NEVER_TYPED_KW_B"],
                        "LORE_STICKY_BETA_ONLY",
                        true,
                        false,
                    ),
                    make_lore_entry(
                        "cooldown_probe",
                        "冷却隔离探针",
                        &["探针关键词"],
                        "LORE_COOLDOWN_PROBE_ACTIVE",
                        true,
                        false,
                    ),
                ],
            ),
            None,
        )
        .expect("save branch card");

    let mut session = mgr
        .create_session(&card.id, Some("Branch AB Isolation".into()), None)
        .expect("create branch session");
    session.memory_table_enabled = true;
    session.memory_table_auto_extract = false;
    session.memory_table_update_mode = TheaterMemoryTableUpdateMode::Manual;
    session.persona_analyzer_enabled = true;
    let mut pa_cfg = default_universal_persona_analyzer_config();
    pa_cfg.tasks.clear(); // No background auto-tasks; pure branch-isolated dossier injection.
    session.persona_analyzer_config = Some(pa_cfg);

    // Build shared 15-turn trunk (node_000..=node_014), then fork at Turn 15 into Branch A & Branch B.
    session.story_nodes.clear();
    let mut prev_id: Option<String> = None;
    for i in 0..15usize {
        let nid = format!("node_{i:03}");
        let ts = format!("2026-12-26T03:{:02}:00Z", i);
        let user_text = (i > 0).then(|| format!("共同主干第{i}幕输入。"));
        let prose = format!("共同主干第{i}幕叙事。");
        session.story_nodes.push(make_story_node(
            &nid,
            prev_id.as_deref(),
            user_text.as_deref(),
            &prose,
            None,
            &ts,
        ));
        prev_id = Some(nid);
    }

    // Branch A at Turn 15 (`node_15a`, parent = `node_014`)
    let mut node_a = make_story_node(
        "node_15a",
        Some("node_014"),
        Some("走上北塔螺旋阶梯。"),
        "分支A第15幕：北塔顶端风声呼啸。",
        None,
        "2026-12-26T03:20:00Z",
    );
    let mut vars_a = BTreeMap::new();
    vars_a.insert("branch_flag".into(), "VAR_ALPHA_ONLY".into());
    node_a.variables = Some(vars_a);
    let mut mem_a = default_theater_memory_tables();
    let cols_a = mem_a[0].columns.len().max(2);
    let mut row_a = vec![String::new(); cols_a];
    row_a[0] = "分支A记忆".into();
    row_a[1] = "MEM_ALPHA_ONLY".into();
    mem_a[0].rows.push(row_a);
    node_a.memory_tables = Some(mem_a);
    let mut lore_a = LorebookTemporalState::default();
    lore_a.entries.insert(
        "card::sticky_alpha".into(),
        LorebookEntryTemporal {
            sticky_until_turn: 99,
            cooldown_until_turn: 0,
        },
    );
    // Put `cooldown_probe` on cooldown ONLY in Branch A!
    lore_a.entries.insert(
        "card::cooldown_probe".into(),
        LorebookEntryTemporal {
            sticky_until_turn: 0,
            cooldown_until_turn: 99,
        },
    );
    node_a.lorebook_state = Some(lore_a);

    // Branch B at Turn 15 (`node_15b`, parent = `node_014`)
    let mut node_b = make_story_node(
        "node_15b",
        Some("node_014"),
        Some("走下港口石砌码头。"),
        "分支B第15幕：海浪拍打防波堤。",
        None,
        "2026-12-26T03:21:00Z",
    );
    let mut vars_b = BTreeMap::new();
    vars_b.insert("branch_flag".into(), "VAR_BETA_ONLY".into());
    node_b.variables = Some(vars_b);
    let mut mem_b = default_theater_memory_tables();
    let cols_b = mem_b[0].columns.len().max(2);
    let mut row_b = vec![String::new(); cols_b];
    row_b[0] = "分支B记忆".into();
    row_b[1] = "MEM_BETA_ONLY".into();
    mem_b[0].rows.push(row_b);
    node_b.memory_tables = Some(mem_b);
    let mut lore_b = LorebookTemporalState::default();
    lore_b.entries.insert(
        "card::sticky_beta".into(),
        LorebookEntryTemporal {
            sticky_until_turn: 99,
            cooldown_until_turn: 0,
        },
    );
    node_b.lorebook_state = Some(lore_b);

    session.story_nodes.push(node_a);
    session.story_nodes.push(node_b);

    // Branch-isolated chronicles
    session.chronicles.push(TheaterChronicleEntry {
        id: "chron_a".into(),
        title: "分支A纪要".into(),
        tier: "small".into(),
        covered_node_ids: vec!["node_014".into(), "node_15a".into()],
        start_chapter: 15,
        end_chapter: 16,
        content: "CHRON_ALPHA_ONLY".into(),
        hide_covered_turns: false,
        enabled: true,
        created_at: "2026-12-26T03:22:00Z".into(),
    });
    session.chronicles.push(TheaterChronicleEntry {
        id: "chron_b".into(),
        title: "分支B纪要".into(),
        tier: "small".into(),
        covered_node_ids: vec!["node_014".into(), "node_15b".into()],
        start_chapter: 15,
        end_chapter: 16,
        content: "CHRON_BETA_ONLY".into(),
        hide_covered_turns: false,
        enabled: true,
        created_at: "2026-12-26T03:23:00Z".into(),
    });

    // Branch-isolated persona dossiers
    let make_dossier = |node_id: &str, marker: &str| TheaterBranchPersonaState {
        entries: vec![TheaterPersonaDossierEntry {
            id: format!("dos_{node_id}"),
            task_id: "manual".into(),
            output_key: "动态心理档案".into(),
            title: format!("心理档案 {marker}"),
            content: marker.into(),
            extra_keys: Vec::new(),
            group: "active".into(),
            enabled: true,
            constant: true,
            depth_override: Some(2),
            order: 75,
            updated_at: 1_735_200_000,
            source_node_id: Some(node_id.into()),
            sanitized_hits: 0,
        }],
        task_bookmarks: BTreeMap::new(),
        last_run_at: Some(1_735_200_000),
        last_error: None,
    };
    session.set_branch_persona_state("node_15a", make_dossier("node_15a", "DOSSIER_ALPHA_ONLY"));
    session.set_branch_persona_state("node_15b", make_dossier("node_15b", "DOSSIER_BETA_ONLY"));
    session.active_leaf_id = Some("node_15a".into());
    session.updated_at = "2026-12-26T03:25:00Z".into();

    replace_seeded_session(&mgr, session.clone());

    let assert_is_pure_alpha = |prompt: &str, phase: &str| {
        for marker in [
            "VAR_ALPHA_ONLY",
            "MEM_ALPHA_ONLY",
            "CHRON_ALPHA_ONLY",
            "LORE_STICKY_ALPHA_ONLY",
            "DOSSIER_ALPHA_ONLY",
        ] {
            assert!(
                prompt.contains(marker),
                "{phase}: Branch A missing expected marker {marker}"
            );
        }
        // Cooldown probe MUST be suppressed in Branch A!
        assert!(
            !prompt.contains("LORE_COOLDOWN_PROBE_ACTIVE"),
            "{phase}: Branch A cooldown_probe should be suppressed by Branch A cooldown timer"
        );
        for leaked in [
            "VAR_BETA_ONLY",
            "MEM_BETA_ONLY",
            "CHRON_BETA_ONLY",
            "LORE_STICKY_BETA_ONLY",
            "DOSSIER_BETA_ONLY",
        ] {
            assert!(
                !prompt.contains(leaked),
                "{phase}: Branch A contaminated by Branch B marker {leaked}"
            );
        }
    };

    let assert_is_pure_beta = |prompt: &str, phase: &str| {
        for marker in [
            "VAR_BETA_ONLY",
            "MEM_BETA_ONLY",
            "CHRON_BETA_ONLY",
            "LORE_STICKY_BETA_ONLY",
            "DOSSIER_BETA_ONLY",
            // Cooldown probe MUST activate in Branch B (not on cooldown in Branch B)!
            "LORE_COOLDOWN_PROBE_ACTIVE",
        ] {
            assert!(
                prompt.contains(marker),
                "{phase}: Branch B missing expected marker {marker}"
            );
        }
        for leaked in [
            "VAR_ALPHA_ONLY",
            "MEM_ALPHA_ONLY",
            "CHRON_ALPHA_ONLY",
            "LORE_STICKY_ALPHA_ONLY",
            "DOSSIER_ALPHA_ONLY",
        ] {
            assert!(
                !prompt.contains(leaked),
                "{phase}: Branch B contaminated by Branch A marker {leaked}"
            );
        }
    };

    // Switch A -> B -> A and verify zero cross-contamination across all 5 state dimensions.
    mgr.select_node(&session.id, "node_15a", true)
        .expect("select A1");
    let trace_a1 = mgr
        .preview_prompt(&session.id, "触发探针关键词观察状态。", &config, local_e5.clone(), &repo)
        .await
        .expect("preview A1");
    assert_is_pure_alpha(&flatten_trace_messages(&trace_a1), "A (first visit)");

    mgr.select_node(&session.id, "node_15b", true)
        .expect("select B");
    let trace_b = mgr
        .preview_prompt(&session.id, "触发探针关键词观察状态。", &config, local_e5.clone(), &repo)
        .await
        .expect("preview B");
    assert_is_pure_beta(&flatten_trace_messages(&trace_b), "B (after A->B)");

    mgr.select_node(&session.id, "node_15a", true)
        .expect("select A2");
    let trace_a2 = mgr
        .preview_prompt(&session.id, "触发探针关键词观察状态。", &config, local_e5.clone(), &repo)
        .await
        .expect("preview A2");
    assert_is_pure_alpha(&flatten_trace_messages(&trace_a2), "A (after A->B->A)");

    // ── Part 2: Mid-session Worldbook Hot Update + LRU Eviction + Fresh Reload ─
    let wb = mgr
        .save_worldbook(Worldbook {
            id: "wb_hot_update".into(),
            name: "热更新测试世界书".into(),
            description: String::new(),
            scope_tag: String::new(),
            tags: Vec::new(),
            enabled_globally: false,
            use_semantic: false,
            scan_depth: 8,
            max_entries: 16,
            max_chars: 12_000,
            entries: vec![make_lore_entry(
                "hot_entry_1",
                "港镇宪章",
                &[],
                "港镇律法设定：旧设定_ALPHA",
                true,
                true, // constant
            )],
            updated_at: String::new(),
        })
        .expect("save initial worldbook");

    mgr.update_session_settings(
        &session.id,
        None,
        None,
        None,
        Some(vec![wb.id.clone()]),
        None,
        None,
    )
    .expect("bind worldbook to session");

    // Send Turn 1 via loopback SSE (establishes `last_prompt_trace` with "旧设定_ALPHA").
    mgr.send_turn(
        &session.id,
        "确认当前世界书设定。",
        &config,
        local_e5.clone(),
        &repo,
        &bus,
    )
    .await
    .expect("turn 1 with old worldbook");

    let req1_text = flatten_request_messages(&server.captured()[0]);
    assert!(
        req1_text.contains("旧设定_ALPHA"),
        "Turn 1 wire request must contain '旧设定_ALPHA'"
    );

    // Mutate the bound worldbook entry mid-session ("旧设定_ALPHA" -> "新设定_BETA").
    let mut updated_wb = wb.clone();
    updated_wb.entries[0].content = "港镇律法设定：新设定_BETA".into();
    mgr.save_worldbook(updated_wb.clone())
        .expect("hot-update worldbook");

    // Turn 2 (hot session): wire receives "新设定_BETA" (no "旧设定_ALPHA") and prefixDiff detects diff!
    let res2 = mgr
        .send_turn(
            &session.id,
            "确认热更新后的世界书设定。",
            &config,
            local_e5.clone(),
            &repo,
            &bus,
        )
        .await
        .expect("turn 2 with hot-updated worldbook");

    let req2_text = flatten_request_messages(&server.captured()[1]);
    assert!(
        req2_text.contains("新设定_BETA"),
        "Turn 2 MUST send updated worldbook content '新设定_BETA'"
    );
    assert!(
        !req2_text.contains("旧设定_ALPHA"),
        "Turn 2 MUST NOT send stale worldbook content '旧设定_ALPHA'"
    );
    let prefix_diff_2 = &res2["promptTrace"]["prefixDiff"];
    assert!(
        prefix_diff_2["firstDiffIndex"].is_number(),
        "prefixDiff.firstDiffIndex must be Some(...) after mid-session worldbook modification, got {prefix_diff_2}"
    );

    // Force LRU eviction by creating & loading 12 dummy sessions (exceeds MAX_HOT_SESSIONS = 8).
    let mut dummy_ids = Vec::with_capacity(12);
    for idx in 0..12 {
        let title = format!("Dummy LRU {idx}");
        let dummy = mgr
            .create_session(&card.id, Some(title.as_str()), None)
            .expect("create dummy session");
        dummy_ids.push(dummy.id);
    }
    for did in &dummy_ids {
        let _ = mgr.get_session_payload(did).expect("load dummy session");
    }
    let stats_evicted = mgr.cache_stats();
    assert!(
        stats_evicted.hot_sessions <= stats_evicted.max_hot_sessions,
        "hot_sessions {} exceeded max_hot_sessions {}",
        stats_evicted.hot_sessions,
        stats_evicted.max_hot_sessions
    );

    // Flush & drop the old TheaterManager, then instantiate a brand-new manager on the same root!
    mgr.flush_catalog_now().expect("flush before drop");
    drop(mgr);

    let reloaded_mgr = Arc::new(TheaterManager::new(&ws.root));
    // Turn 3 on fresh reloaded manager: reads persisted "新设定_BETA" (zero trace of "旧设定_ALPHA")
    // and re-establishes in-memory last_prompt_trace baseline.
    let res3 = reloaded_mgr
        .send_turn(
            &session.id,
            "冷重载后确认世界书设定。",
            &config,
            local_e5.clone(),
            &repo,
            &bus,
        )
        .await
        .expect("turn 3 on fresh reloaded TheaterManager");

    let req3_text = flatten_request_messages(&server.captured()[2]);
    assert!(
        req3_text.contains("新设定_BETA"),
        "Reloaded manager Turn 3 MUST send persisted worldbook content '新设定_BETA'"
    );
    assert!(
        !req3_text.contains("旧设定_ALPHA"),
        "Reloaded manager Turn 3 MUST NOT send stale worldbook content '旧设定_ALPHA'"
    );
    assert_eq!(
        res3["promptTrace"]["prefixDiff"]["comparisonKind"].as_str(),
        Some("initial"),
        "fresh reloaded manager starts with transient last_prompt_trace=None"
    );

    // Mutate worldbook again on reloaded manager and verify prefixDiff detects it cleanly.
    let mut updated_wb_2 = updated_wb;
    updated_wb_2.entries[0].content = "港镇律法设定：新设定_GAMMA".into();
    reloaded_mgr
        .save_worldbook(updated_wb_2)
        .expect("second hot-update worldbook on reloaded manager");

    let res4 = reloaded_mgr
        .send_turn(
            &session.id,
            "确认二次热更新后的世界书设定。",
            &config,
            local_e5,
            &repo,
            &bus,
        )
        .await
        .expect("turn 4 on reloaded TheaterManager");

    let captured = server.captured();
    assert_eq!(captured.len(), 4);
    let req4_text = flatten_request_messages(&captured[3]);
    assert!(req4_text.contains("新设定_GAMMA"));
    assert!(!req4_text.contains("新设定_BETA"));
    assert!(!req4_text.contains("旧设定_ALPHA"));

    let prefix_diff_4 = &res4["promptTrace"]["prefixDiff"];
    assert!(
        prefix_diff_4["firstDiffIndex"].is_number(),
        "prefixDiff.firstDiffIndex must be Some(...) after worldbook edit on reloaded manager, got {prefix_diff_4}"
    );
}

// ── Test 6: Phase 2C Regenerate & Mid-Stream Cancel Safety ───────────────────

#[tokio::test]
async fn phase2c_regenerate_and_mid_stream_cancel_safety() {
    let ws = TempWorkspaceGuard::new("phase2c_regen_cancel");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();

    let mid_stream_reached = Arc::new(Notify::new());
    let release_after_cancel = Arc::new(Notify::new());

    let server = LoopbackSseServer::start(vec![
        // Request 1: initial send_turn
        vec![
            SseStep::Content("初稿正文：雨夜窗外风声渐紧。".into()),
            SseStep::Usage(json!({ "prompt_tokens": 1500, "completion_tokens": 30 })),
            SseStep::Done,
        ],
        // Request 2: regenerate_node
        vec![
            SseStep::Content("重演正文：壁炉火光映亮桌面。".into()),
            SseStep::Usage(json!({ "prompt_tokens": 1500, "completion_tokens": 32 })),
            SseStep::Done,
        ],
        // Request 3: streaming turn that pauses mid-stream so we can cancel safely
        vec![
            SseStep::Content("PARTIAL_STREAM_CHUNK_1 ".into()),
            SseStep::Delay(Duration::from_millis(2)),
            // Second chunk falls inside 32ms throttle window (dirty buffer) before pause
            SseStep::Content("BUFFERED_DIRTY_TAIL ".into()),
            SseStep::Notify(Arc::clone(&mid_stream_reached)),
            SseStep::WaitNotify(Arc::clone(&release_after_cancel)),
            SseStep::Content("POST_CANCEL_MUST_NEVER_APPEAR".into()),
            SseStep::Done,
        ],
        // Request 4: follow-up send_turn to prove in-flight guard was cleanly released
        vec![
            SseStep::Content("取消后的新回合正常落墨。".into()),
            SseStep::Usage(json!({ "prompt_tokens": 1600, "completion_tokens": 25 })),
            SseStep::Done,
        ],
    ])
    .await;
    let config = make_loopback_config(server.addr);

    let card = mgr
        .save_authored_card(
            make_card("card_rc", "伊蕾娜", "旅店大厅炉火初燃。", Vec::new()),
            None,
        )
        .expect("save card");
    let session = mgr
        .create_session(&card.id, Some("Regen & Cancel Safety".into()), None)
        .expect("create session");
    disable_background_sidecars(&mgr, &session.id);
    let root_id = session.story_nodes[0].id.clone();

    let (bus, _rx_keep) = EventBus::new(256);

    // 1. Initial turn
    let turn1_res = mgr
        .send_turn(
            &session.id,
            "看看窗外的雨势吧。",
            &config,
            local_e5.clone(),
            &repo,
            &bus,
        )
        .await
        .expect("initial turn 1");
    let turn1_id = turn1_res["latestTurn"]["id"]
        .as_str()
        .expect("turn 1 id")
        .to_string();
    assert_eq!(
        turn1_res["latestTurn"]["beats"][0]["displayText"].as_str(),
        Some("初稿正文：雨夜窗外风声渐紧。")
    );

    // 2. Regenerate node -> clean sibling replacement, prefixDiff.comparisonKind == "regenerate", zero duplication
    let regen_res = mgr
        .regenerate_node(
            &session.id,
            &turn1_id,
            &config,
            local_e5.clone(),
            &repo,
            &bus,
        )
        .await
        .expect("regenerate_node");
    let regen_id = regen_res["latestTurn"]["id"]
        .as_str()
        .expect("regen node id")
        .to_string();
    assert_ne!(regen_id, turn1_id, "regenerate must create a new sibling node");
    let regen_prose = regen_res["latestTurn"]["beats"][0]["displayText"]
        .as_str()
        .expect("regen displayText");
    assert_eq!(regen_prose, "重演正文：壁炉火光映亮桌面。");
    assert!(
        !regen_prose.contains("初稿正文"),
        "regenerated prose must not duplicate original draft"
    );
    assert_eq!(
        regen_res["promptTrace"]["prefixDiff"]["comparisonKind"].as_str(),
        Some("regenerate"),
        "regenerate_node prefixDiff.comparisonKind must be 'regenerate'"
    );

    let after_regen = mgr.get_session(&session.id).expect("session after regen");
    let regen_node = after_regen
        .story_nodes
        .iter()
        .find(|n| n.id == regen_id)
        .expect("regen node exists");
    assert_eq!(
        regen_node.parent_id.as_deref(),
        Some(root_id.as_str()),
        "regenerated node must share original parent"
    );
    let baseline_trace = after_regen
        .last_prompt_trace
        .clone()
        .expect("baseline last_prompt_trace after regenerate");

    // 3. Mid-stream streaming turn + cancel_turn
    let (cancel_bus, mut cancel_rx) = EventBus::new(256);
    let first_chunk_seen = Arc::new(Notify::new());
    let first_chunk_seen_tx = Arc::clone(&first_chunk_seen);
    let cancel_triggered = Arc::new(AtomicBool::new(false));
    let cancel_triggered_reader = Arc::clone(&cancel_triggered);
    let sid_for_listener = session.id.clone();

    let listener_handle = tokio::spawn(async move {
        let mut saw_first = false;
        let mut stale_events_after_cancel: Vec<Value> = Vec::new();
        let mut saw_post_cancel_text = false;
        let mut finished_cancelled = false;
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            match tokio::time::timeout(Duration::from_millis(80), cancel_rx.recv()).await {
                Ok(Ok(AppEvent::Object(obj))) => {
                    if obj.payload.get("domain").and_then(Value::as_str) != Some("theater")
                        || obj.payload.get("sessionId").and_then(Value::as_str)
                            != Some(sid_for_listener.as_str())
                    {
                        continue;
                    }
                    let ev_name = obj.payload.get("event").and_then(Value::as_str);
                    if ev_name == Some("prose_delta") {
                        let txt = obj
                            .payload
                            .get("displayText")
                            .or_else(|| obj.payload.get("deltaText"))
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        if txt.contains("POST_CANCEL_MUST_NEVER_APPEAR") {
                            saw_post_cancel_text = true;
                        }
                        if cancel_triggered_reader.load(Ordering::SeqCst) {
                            stale_events_after_cancel.push(obj.payload.clone());
                        } else if !saw_first && txt.contains("PARTIAL_STREAM_CHUNK_1") {
                            saw_first = true;
                            first_chunk_seen_tx.notify_one();
                        }
                    } else if ev_name == Some("turn_finished")
                        || ev_name == Some("turn_cancelled")
                    {
                        if obj.payload.get("cancelled").and_then(Value::as_bool) == Some(true) {
                            finished_cancelled = true;
                        }
                    }
                }
                Ok(Ok(_)) => {}
                Ok(Err(_)) => break,
                Err(_) => {
                    if finished_cancelled {
                        // Waited 80ms (> 32ms throttle window) after cancel finish with no extra events.
                        break;
                    }
                }
            }
        }
        (
            saw_first,
            stale_events_after_cancel,
            saw_post_cancel_text,
            finished_cancelled,
        )
    });

    let mgr_task = Arc::clone(&mgr);
    let sid_task = session.id.clone();
    let cfg_task = config.clone();
    let e5_task = local_e5.clone();
    let repo_task = Arc::clone(&repo);
    let bus_task = cancel_bus.clone();
    let turn_handle = tokio::spawn(async move {
        mgr_task
            .send_turn(
                &sid_task,
                "开始讲述一段将在中途暂停的长句。",
                &cfg_task,
                e5_task,
                &repo_task,
                &bus_task,
            )
            .await
    });

    // Wait for BOTH first prose emission on EventBus AND server reaching the mid-stream pause point.
    tokio::time::timeout(Duration::from_secs(5), async {
        first_chunk_seen.notified().await;
        mid_stream_reached.notified().await;
    })
    .await
    .expect("timed out waiting for mid-stream pause");

    // Mark cancel boundary and trigger `cancel_turn`.
    cancel_triggered.store(true, Ordering::SeqCst);
    assert!(
        mgr.cancel_turn(&session.id),
        "cancel_turn must report true for an active in-flight streaming session"
    );

    let cancel_res = tokio::time::timeout(Duration::from_secs(5), turn_handle)
        .await
        .expect("cancelled send_turn must terminate promptly")
        .expect("join cancelled send_turn")
        .expect("cancelled send_turn returns Ok with cancelled=true");
    assert_eq!(
        cancel_res["cancelled"].as_bool(),
        Some(true),
        "cancelled turn payload must mark cancelled=true"
    );

    // Unblock server writer to confirm no post-cancel prose ever leaks onto EventBus.
    release_after_cancel.notify_one();

    let (saw_first, stale_events, saw_post_cancel_text, finished_cancelled) =
        tokio::time::timeout(Duration::from_secs(5), listener_handle)
            .await
            .expect("listener timeout")
            .expect("listener join");

    assert!(saw_first, "must have observed PARTIAL_STREAM_CHUNK_1 before cancel");
    assert!(finished_cancelled, "must emit cancelled completion event");
    assert!(
        stale_events.is_empty(),
        "ZERO stale prose_delta events may leak after cancel_turn, got: {stale_events:?}"
    );
    assert!(
        !saw_post_cancel_text,
        "POST_CANCEL_MUST_NEVER_APPEAR leaked into EventBus"
    );

    // Baseline `last_prompt_trace` MUST NOT be overwritten by the cancelled attempt!
    let after_cancel = mgr.get_session(&session.id).expect("session after cancel");
    assert_eq!(
        after_cancel.last_prompt_trace.as_ref(),
        Some(&baseline_trace),
        "cancelled turn must NOT overwrite session.last_prompt_trace baseline"
    );

    // LRU hot session count must remain bounded and clean.
    let stats_after_cancel = mgr.cache_stats();
    assert!(
        stats_after_cancel.hot_sessions <= stats_after_cancel.max_hot_sessions
            && stats_after_cancel.hot_sessions == 1,
        "expected clean LRU hot_sessions == 1 (<= {}), got {}",
        stats_after_cancel.max_hot_sessions,
        stats_after_cancel.hot_sessions
    );

    // Follow-up turn succeeds immediately (in-flight lock cleanly released on cancel).
    let followup = mgr
        .send_turn(
            &session.id,
            "停笔之后重新继续。",
            &config,
            local_e5,
            &repo,
            &bus,
        )
        .await
        .expect("follow-up send_turn after cancel must succeed");
    assert_eq!(
        followup["latestTurn"]["beats"][0]["displayText"].as_str(),
        Some("取消后的新回合正常落墨。")
    );
}
