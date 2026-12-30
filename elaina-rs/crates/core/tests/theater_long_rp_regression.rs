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
            auto_prune_exhausted_keys: false,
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
        content_revision: 0,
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
            source_floor: None,
            sanitized_hits: 0,
            ontology_mind: None,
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

// ── Phase 3B: Silver Pocket-Watch Multi-Character Cognitive Asymmetry & Commitments ──

fn make_silver_watch_turn3_state() -> elaina_core::domain::stage::universal_state::TheaterUniversalWorldState {
    use elaina_core::domain::stage::universal_state::{
        apply_universal_state_patch_with_node, parse_universal_state_patch,
        TheaterUniversalWorldState,
    };
    let mut state = TheaterUniversalWorldState::default();
    let p3 = parse_universal_state_patch(
        r#"{
            "scene": {
                "timeLabel": "深夜 22:30",
                "weatherLabel": "细雨",
                "atmosphere": "压低声音的密谈",
                "currentLocationId": "room_study",
                "currentLocationName": "二楼书房",
                "addEvents": [{
                    "id": "evt_turn3_watch",
                    "timeLabel": "深夜 22:30",
                    "locationName": "二楼书房",
                    "summary": "旅人与角色A私下约定天亮前归还银怀表，并将其藏于书桌暗格",
                    "participants": ["旅人", "角色A"]
                }]
            },
            "locations": [{
                "id": "room_study",
                "name": "二楼书房",
                "kind": "room",
                "persistentDesc": "胡桃木书桌临窗摆放，壁炉火光微弱。",
                "appendDetails": ["书桌暗格藏有银怀表", "墙角立着老式座钟"]
            }],
            "characters": [
                {
                    "id": "player",
                    "name": "旅人",
                    "present": true,
                    "locationName": "二楼书房",
                    "addInventory": ["银怀表", "黑柄雨伞"]
                },
                {
                    "id": "char_a",
                    "name": "角色A",
                    "present": true,
                    "locationName": "二楼书房",
                    "mood": "慎重"
                },
                {
                    "id": "char_b",
                    "name": "角色B",
                    "present": false,
                    "locationName": "一楼大厅",
                    "mood": "平静"
                }
            ],
            "relationships": [
                {
                    "id": "rel_player_a",
                    "sourceName": "旅人",
                    "targetName": "角色A",
                    "roleLabel": "密约同伴",
                    "trust": 82,
                    "addPromises": ["天亮前归还银怀表", "一起去港口喝咖啡"]
                },
                {
                    "id": "rel_player_b",
                    "sourceName": "旅人",
                    "targetName": "角色B",
                    "roleLabel": "旅店熟人",
                    "trust": 55,
                    "summary": "暂住同栋旅店"
                }
            ],
            "commitments": [{
                "id": "cmt_silver_watch",
                "title": "天亮前归还银怀表",
                "detail": "藏于书桌暗格",
                "deadline": "天亮前",
                "status": "active",
                "parties": ["旅人", "角色A"],
                "epistemicUpsert": [
                    {
                        "actor": "角色A",
                        "level": "known",
                        "source": "当面托付",
                        "knownDetail": "知晓银怀表藏于书桌暗格且天亮前归还"
                    },
                    {
                        "actor": "角色B",
                        "level": "unaware",
                        "blindSpot": "完全不知晓银怀表托付与藏匿位置"
                    }
                ]
            }]
        }"#,
    )
    .expect("seed turn 3 patch");
    apply_universal_state_patch_with_node(&mut state, &p3, 300, Some("node_3"));
    state
}

fn make_silver_watch_memory_tables() -> Vec<elaina_core::service::performance::TheaterMemoryTable> {
    let mut tables = default_theater_memory_tables();
    for t in &mut tables {
        match t.id.as_str() {
            "tbl_characters" => {
                t.rows.push(vec![
                    "角色A".into(),
                    "深灰大衣".into(),
                    "暂时离开书房".into(),
                    "信任82".into(),
                    "知晓银怀表藏于书桌暗格与天亮前归还约定".into(),
                ]);
                t.rows.push(vec![
                    "角色B".into(),
                    "米色针织衫".into(),
                    "位于二楼书房".into(),
                    "信任55".into(),
                    "负责旅店夜班巡视".into(),
                ]);
            }
            "tbl_items" => {
                t.rows.push(vec![
                    "银怀表".into(),
                    "二楼书房书桌暗格".into(),
                    "1枚·银壳雕花".into(),
                    "完好".into(),
                    "角色A托付，天亮前归还".into(),
                ]);
                t.rows.push(vec![
                    "黄铜门钥匙".into(),
                    "一楼前台挂钩".into(),
                    "1枚".into(),
                    "完好".into(),
                    "旅店公共备用钥匙".into(),
                ]);
            }
            "tbl_quests" => {
                t.rows.push(vec![
                    "天亮前归还银怀表".into(),
                    "旅人、角色A".into(),
                    "天亮前".into(),
                    "进行中".into(),
                    "信任".into(),
                ]);
                t.rows.push(vec![
                    "核对旅店门窗插销".into(),
                    "旅人、角色B".into(),
                    "今夜".into(),
                    "进行中".into(),
                    "防风".into(),
                ]);
            }
            _ => {}
        }
    }
    tables
}

// ── Phase 3B Test 1: S1 (A knows, B unaware — strict leak isolation) ─────────

#[tokio::test]
async fn phase3b_s1_a_knows_b_unaware() {
    use elaina_core::domain::stage::universal_state::{
        apply_universal_state_patch_with_node, parse_universal_state_patch,
        TheaterNarrativePerspectiveMode, TheaterUniversalStatusConfig,
        TheaterUniversalStatusUpdateMode,
    };

    let ws = TempWorkspaceGuard::new("phase3b_s1");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();

    let server = LoopbackSseServer::start(vec![
        vec![
            SseStep::Content("角色B放下茶杯，只谈起今夜风声。".into()),
            SseStep::Usage(json!({ "prompt_tokens": 1200, "completion_tokens": 20 })),
            SseStep::Done,
        ],
        vec![
            SseStep::Content("全知模式下收到完整上下文。".into()),
            SseStep::Usage(json!({ "prompt_tokens": 1400, "completion_tokens": 20 })),
            SseStep::Done,
        ],
    ])
    .await;
    let config = make_loopback_config(server.addr);

    let card = mgr
        .save_authored_card(
            make_card("card_p3b_s1", "角色B", "旅店雨夜安静无声。", Vec::new()),
            None,
        )
        .expect("save card");
    let mut sess = mgr
        .create_session(&card.id, Some("Phase3B S1".into()), None)
        .expect("create session");
    sess.ensure_story_tree();
    let root_id = sess.story_nodes[0].id.clone();

    let n2 = make_story_node("node_2", Some(&root_id), Some("上楼整理书房"), "你推开二楼书房木门。", None, "2026-01-01T00:02:00Z");
    let n3 = make_story_node(
        "node_3",
        Some("node_2"),
        Some("把银怀表藏进书桌暗格，和角色A定下天亮前归还的秘密约定"),
        "你与角色A压低声音确认，将银怀表藏于书桌暗格，约定天亮前归还。",
        None,
        "2026-01-01T00:03:00Z",
    );
    let n4 = make_story_node("node_4", Some("node_3"), Some("下楼倒水"), "雨点敲打窗棂，角色A暂时离开书房。", None, "2026-01-01T00:04:00Z");
    let n5 = make_story_node("node_5", Some("node_4"), Some("请角色B进屋喝茶"), "角色B端来两杯热红茶，在桌旁落座。", None, "2026-01-01T00:05:00Z");
    sess.story_nodes.extend([n2, n3, n4, n5]);
    sess.active_leaf_id = Some("node_5".into());

    // Archive node_1..=node_3 into a chronicle so node_3 is evicted from active history and ONLY reachable via History RAG!
    sess.compaction = TheaterCompactionSettings {
        history_rag_enabled: true,
        ..Default::default()
    };
    sess.chronicles.push(TheaterChronicleEntry {
        id: "chr_1_3".into(),
        title: "初入书房".into(),
        tier: "small".into(),
        start_chapter: 1,
        end_chapter: 3,
        covered_node_ids: vec![root_id.clone(), "node_2".into(), "node_3".into()],
        content: "旅人与角色A曾于二楼书房交谈。".into(),
        hide_covered_turns: true,
        enabled: true,
        created_at: "2026-01-01T00:03:30Z".into(),
    });

    // Seed universal state: Turn 3 creates commitment; Turn 5 switches scene to B-only.
    let turn3_state = make_silver_watch_turn3_state();
    assert_eq!(
        turn3_state.commitments[0].origin_node_id.as_deref(),
        Some("node_3")
    );
    let mut turn5_state = turn3_state.clone();
    let switch_to_b = parse_universal_state_patch(
        r#"{
            "scene": {
                "timeLabel": "深夜 23:00",
                "addEvents": [{
                    "id": "evt_turn5_tea",
                    "timeLabel": "深夜 23:00",
                    "locationName": "二楼书房",
                    "summary": "角色B端来热红茶与旅人闲聊",
                    "participants": ["旅人", "角色B"]
                }]
            },
            "characters": [
                { "id": "char_a", "name": "角色A", "present": false, "locationName": "一楼走廊" },
                { "id": "char_b", "name": "角色B", "present": true, "locationName": "二楼书房" }
            ]
        }"#,
    )
    .unwrap();
    apply_universal_state_patch_with_node(&mut turn5_state, &switch_to_b, 500, Some("node_5"));
    sess.set_branch_universal_state("node_3", turn3_state);
    sess.set_branch_universal_state("node_5", turn5_state);
    sess.universal_status_config = Some(TheaterUniversalStatusConfig {
        enabled: true,
        update_mode: TheaterUniversalStatusUpdateMode::Manual,
        inject_d2_projection: true,
        perspective_mode: TheaterNarrativePerspectiveMode::RestrictedPresent,
        ..Default::default()
    });

    // Seed memory tables with A's col 4 secret, hiding spot in tbl_items, and A-only quest.
    sess.memory_table_enabled = true;
    sess.memory_table_update_mode = TheaterMemoryTableUpdateMode::Manual;
    if let Some(n5) = sess.story_nodes.iter_mut().find(|n| n.id == "node_5") {
        n5.memory_tables = Some(make_silver_watch_memory_tables());
    }

    let sid = sess.id.clone();
    replace_seeded_session(&mgr, sess);

    let (bus, _rx) = EventBus::new(128);
    let rag_query = "银怀表、二楼书房和天亮前归还的约定怎么回事？";
    let _res_restricted = mgr
        .send_turn(
            &sid,
            rag_query,
            &config,
            local_e5.clone(),
            &repo,
            &bus,
        )
        .await
        .expect("restricted turn succeeds");

    let req_restricted = server.captured()[0].clone();
    let wire_restricted = flatten_request_messages(&req_restricted);

    // 1. RestrictedPresent @D2 emits B's blind-spot guard.
    assert!(
        wire_restricted.contains("[当前在场角色认知边界]"),
        "RestrictedPresent must emit [当前在场角色认知边界]"
    );
    assert!(
        wire_restricted.contains("认知盲区·严禁提及或猜中"),
        "RestrictedPresent must emit blind-spot prohibition for B"
    );
    // 2. Redacts hiding spot "书桌暗格" everywhere (D2 universal_state, D1 memory_tables, D1 history_rag).
    assert!(
        !wire_restricted.contains("书桌暗格"),
        "RestrictedPresent MUST redact '书桌暗格' across all native channels, got:\n{wire_restricted}"
    );
    // 3. Filters Turn 3 from recent_events while keeping B's Turn 5 event.
    assert!(wire_restricted.contains("角色B端来热红茶与旅人闲聊"));
    assert!(!wire_restricted.contains("旅人与角色A私下约定天亮前归还银怀表"));
    // 4. Hides player concealed inventory item "银怀表" while keeping public "黑柄雨伞" & room "老式座钟".
    assert!(wire_restricted.contains("黑柄雨伞"));
    assert!(wire_restricted.contains("墙角立着老式座钟"));
    assert!(!wire_restricted.contains("随身：银怀表"));
    // 5. Excludes node_3 from history_rag on query "怀表".
    assert!(
        !wire_restricted.contains("[第 3 幕原文摘录]"),
        "RestrictedPresent MUST exclude unaware commitment origin_node_id (node_3) from History RAG"
    );
    // 6. Hides A's col 4 secret and A-only quest/item in @D1 memory_tables while preserving public rows.
    assert!(wire_restricted.contains("结构化记忆表册（当前在场视角过滤视图"));
    assert!(!wire_restricted.contains("知晓银怀表藏于书桌暗格与天亮前归还约定"));
    assert!(!wire_restricted.contains("二楼书房书桌暗格"));
    assert!(wire_restricted.contains("黄铜门钥匙"));
    assert!(wire_restricted.contains("核对旅店门窗插销"));

    // Contrast check: switch to Omniscient on node_5 -> node_3 IS recalled by History RAG on query "怀表" and hiding spot IS visible.
    let mut sess_omni = mgr.get_session(&sid).expect("reload session");
    sess_omni.active_leaf_id = Some("node_5".into());
    if let Some(ref mut cfg) = sess_omni.universal_status_config {
        cfg.perspective_mode = TheaterNarrativePerspectiveMode::Omniscient;
    }
    replace_seeded_session(&mgr, sess_omni);

    let _res_omni = mgr
        .send_turn(
            &sid,
            rag_query,
            &config,
            local_e5,
            &repo,
            &bus,
        )
        .await
        .expect("omniscient contrast turn succeeds");

    let req_omni_text = flatten_request_messages(&server.captured()[1]);
    assert!(
        req_omni_text.contains("[第 3 幕原文摘录]"),
        "Omniscient contrast must confirm node_3 is genuinely recalled by History RAG when unrestricted"
    );
    assert!(req_omni_text.contains("书桌暗格"));
}

// ── Phase 3B Test 2: S2 (Partial relay: deadline known, hiding spot blind spot) ──

#[tokio::test]
async fn phase3b_s2_partial_relay_deadline_no_hiding_spot() {
    use elaina_core::domain::stage::universal_state::{
        apply_universal_state_patch_with_node, format_universal_state_d2_projection_with_perspective,
        parse_universal_state_patch, TheaterAwarenessLevel, TheaterNarrativePerspectiveMode,
        TheaterUniversalTheme,
    };

    let mut state = make_silver_watch_turn3_state();
    assert_eq!(
        state.commitments[0].origin_node_id.as_deref(),
        Some("node_3")
    );

    // Turn 12: partial relay to B (deadline only, hiding spot stays blind spot), A offscreen, B present.
    let p12 = parse_universal_state_patch(
        r#"{
            "characters": [
                { "id": "char_a", "name": "角色A", "present": false, "locationName": "钟楼外" },
                { "id": "char_b", "name": "角色B", "present": true, "locationName": "二楼书房" }
            ],
            "commitments": [{
                "id": "cmt_silver_watch",
                "epistemicUpsert": [{
                    "actor": "角色B",
                    "level": "partially_informed",
                    "source": "玩家转述",
                    "knownDetail": "天亮前归还期限",
                    "blindSpot": "书桌暗格藏匿点"
                }]
            }]
        }"#,
    )
    .expect("turn 12 patch parses");
    apply_universal_state_patch_with_node(&mut state, &p12, 1200, Some("node_12"));

    let cmt = &state.commitments[0];
    // Deterministic provenance invariants: origin_node_id stays node_3, updated_node_id == node_12.
    assert_eq!(cmt.origin_node_id.as_deref(), Some("node_3"));
    assert_eq!(cmt.updated_node_id.as_deref(), Some("node_12"));

    let a_view = cmt.epistemic.iter().find(|e| e.actor == "角色A").unwrap();
    assert_eq!(a_view.level, TheaterAwarenessLevel::Known);
    assert_eq!(a_view.updated_node_id.as_deref(), Some("node_3"));

    let b_view = cmt.epistemic.iter().find(|e| e.actor == "角色B").unwrap();
    assert_eq!(b_view.level, TheaterAwarenessLevel::PartiallyInformed);
    assert_eq!(b_view.source, "玩家转述");
    assert_eq!(b_view.known_detail, "天亮前归还期限");
    assert_eq!(b_view.updated_node_id.as_deref(), Some("node_12"));

    // RestrictedPresent @D2 for B-only scene:
    let d2 = format_universal_state_d2_projection_with_perspective(
        &state,
        TheaterUniversalTheme::Modern,
        TheaterNarrativePerspectiveMode::RestrictedPresent,
        Some("旅人"),
    )
    .expect("non-empty @D2 projection");

    assert!(
        d2.contains("天亮前归还期限"),
        "B's @D2 must include relayed deadline '天亮前归还期限', got:\n{d2}"
    );
    assert!(
        d2.contains("玩家转述"),
        "B's @D2 must cite relay source '玩家转述'"
    );
    assert!(
        d2.contains("认知盲区·严禁提及或猜中"),
        "B's @D2 must enforce blind-spot prohibition"
    );
    assert!(
        !d2.contains("书桌暗格"),
        "B's @D2 MUST NOT leak hiding spot '书桌暗格' even when blind_spot mentions it, got:\n{d2}"
    );
    assert!(
        !d2.contains("藏于书桌暗格"),
        "B's @D2 MUST NOT leak commitment.detail '藏于书桌暗格'"
    );
}

// ── Phase 3B Test 3: S3 (Misunderstanding formed, cleared, and stale-replay immune) ──

#[tokio::test]
async fn phase3b_s3_misunderstanding_formed_and_cleared() {
    use elaina_core::domain::stage::universal_state::{
        apply_universal_state_patch_with_node, format_universal_state_d2_projection_with_perspective,
        parse_universal_state_patch, TheaterAwarenessLevel, TheaterNarrativePerspectiveMode,
        TheaterUniversalStatusConfig, TheaterUniversalStatusUpdateMode, TheaterUniversalTheme,
    };

    let ws = TempWorkspaceGuard::new("phase3b_s3");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let card = mgr
        .save_authored_card(
            make_card("card_p3b_s3", "角色B", "旅店走廊灯光昏暗。", Vec::new()),
            None,
        )
        .expect("save card");
    let mut sess = mgr
        .create_session(&card.id, Some("Phase3B S3".into()), None)
        .expect("create session");
    sess.ensure_story_tree();
    let root_id = sess.story_nodes[0].id.clone();

    let n12 = make_story_node("node_12", Some(&root_id), Some("转述期限"), "你告诉角色B天亮前要还表。", None, "2026-01-01T00:12:00Z");
    let n15 = make_story_node("node_15", Some("node_12"), Some("独自下楼"), "角色B见你拎着行囊，神色骤变。", None, "2026-01-01T00:15:00Z");
    let n18 = make_story_node("node_18", Some("node_15"), Some("当面澄清误会"), "你与角色A当面说明情况，角色B彻底释怀。", None, "2026-01-01T00:18:00Z");
    sess.story_nodes.extend([n12, n15, n18]);
    sess.active_leaf_id = Some("node_18".into());
    sess.universal_status_config = Some(TheaterUniversalStatusConfig {
        enabled: true,
        update_mode: TheaterUniversalStatusUpdateMode::Manual,
        perspective_mode: TheaterNarrativePerspectiveMode::RestrictedPresent,
        ..Default::default()
    });

    // Turn 12 base state (B is PartiallyInformed, B present).
    let mut turn12_state = make_silver_watch_turn3_state();
    let p12 = parse_universal_state_patch(
        r#"{
            "characters": [
                { "id": "char_a", "name": "角色A", "present": false },
                { "id": "char_b", "name": "角色B", "present": true }
            ],
            "commitments": [{
                "id": "cmt_silver_watch",
                "epistemicUpsert": [{
                    "actor": "角色B",
                    "level": "partially_informed",
                    "source": "玩家转述",
                    "knownDetail": "天亮前归还期限",
                    "blindSpot": "怀表实际藏匿点"
                }]
            }]
        }"#,
    )
    .unwrap();
    apply_universal_state_patch_with_node(&mut turn12_state, &p12, 1200, Some("node_12"));

    // Turn 15: B becomes Misled.
    let p15_misled = parse_universal_state_patch(
        r#"{
            "commitments": [{
                "id": "cmt_silver_watch",
                "epistemicUpsert": [{
                    "actor": "角色B",
                    "level": "misled",
                    "source": "目击行囊误判",
                    "knownDetail": "误以为玩家携表潜逃",
                    "blindSpot": "怀表仍妥善保管在原处"
                }]
            }]
        }"#,
    )
    .unwrap();
    let mut turn15_state = turn12_state.clone();
    apply_universal_state_patch_with_node(&mut turn15_state, &p15_misled, 1500, Some("node_15"));

    let d2_turn15 = format_universal_state_d2_projection_with_perspective(
        &turn15_state,
        TheaterUniversalTheme::Modern,
        TheaterNarrativePerspectiveMode::RestrictedPresent,
        Some("旅人"),
    )
    .unwrap();
    assert!(d2_turn15.contains("主观误判"));
    assert!(d2_turn15.contains("误以为玩家携表潜逃"));
    assert!(!d2_turn15.contains("书桌暗格"));

    // Turn 18: Misunderstanding cleared -> B becomes Known with clear_blind_spot = true.
    let p18_clear = parse_universal_state_patch(
        r#"{
            "commitments": [{
                "id": "cmt_silver_watch",
                "epistemicUpsert": [{
                    "actor": "角色B",
                    "level": "known",
                    "source": "当面核验澄清",
                    "knownDetail": "确认银怀表安然无恙并解开误会",
                    "clearBlindSpot": true
                }]
            }]
        }"#,
    )
    .unwrap();
    let mut turn18_state = turn15_state.clone();
    apply_universal_state_patch_with_node(&mut turn18_state, &p18_clear, 1800, Some("node_18"));

    let d2_turn18 = format_universal_state_d2_projection_with_perspective(
        &turn18_state,
        TheaterUniversalTheme::Modern,
        TheaterNarrativePerspectiveMode::RestrictedPresent,
        Some("旅人"),
    )
    .unwrap();
    assert!(
        !d2_turn18.contains("误以为玩家携表潜逃"),
        "Turn 18 @D2 MUST drop cleared misconception, got:\n{d2_turn18}"
    );
    assert!(!d2_turn18.contains("主观误判"));
    assert!(d2_turn18.contains("确认银怀表安然无恙并解开误会"));
    assert!(d2_turn18.contains("藏于书桌暗格"));

    sess.set_branch_universal_state("node_12", turn12_state.clone());
    sess.set_branch_universal_state("node_15", turn15_state);
    sess.set_branch_universal_state("node_18", turn18_state);
    let sid = sess.id.clone();
    replace_seeded_session(&mgr, sess);

    // Replay stale Turn 15 Misled patch against Turn 18 using Turn 12 launch base via 3-way merge!
    let (_updated, persisted_after_stale, _changes) = mgr
        .apply_universal_state_patch_against_base(
            &sid,
            "node_18",
            &turn12_state,
            &p15_misled,
            1900,
        )
        .expect("stale replay executes cleanly");

    let b_after = persisted_after_stale.commitments[0]
        .epistemic
        .iter()
        .find(|e| e.actor == "角色B")
        .unwrap();
    assert_eq!(
        b_after.level,
        TheaterAwarenessLevel::Known,
        "stale Turn 15 patch MUST NOT resurrect Misled over Turn 18 Known"
    );
    assert!(b_after.blind_spot.is_empty());
    assert_eq!(b_after.known_detail, "确认银怀表安然无恙并解开误会");

    let d2_after_stale = format_universal_state_d2_projection_with_perspective(
        &persisted_after_stale,
        TheaterUniversalTheme::Modern,
        TheaterNarrativePerspectiveMode::RestrictedPresent,
        Some("旅人"),
    )
    .unwrap();
    assert!(!d2_after_stale.contains("误以为玩家携表潜逃"));
}

// ── Phase 3B Test 4: S4 (40-turn silver pocket-watch fork, Turn 8 reload & pre-3B compat) ──

#[tokio::test]
async fn phase3b_s4_player_concealment_fork_and_turn8_reload() {
    use elaina_core::domain::stage::universal_state::{
        apply_universal_state_patch_with_node, format_universal_state_d2_projection_with_perspective,
        parse_universal_state_patch, TheaterAwarenessLevel, TheaterCommitmentStatus,
        TheaterNarrativePerspectiveMode, TheaterUniversalStatusConfig,
        TheaterUniversalStatusUpdateMode, TheaterUniversalTheme, TheaterUniversalWorldState,
    };

    // 0. Pre-Phase-3B JSON deserialization compatibility check (no `commitments`, no `perspectiveMode`).
    let legacy_state_json = r#"{
        "scene": { "timeLabel": "黄昏", "currentLocationName": "旧港口" },
        "characters": [{ "name": "伊蕾娜", "present": true }],
        "relationships": [],
        "locations": []
    }"#;
    let legacy_state: TheaterUniversalWorldState =
        serde_json::from_str(legacy_state_json).expect("pre-Phase-3B world state deserializes");
    assert!(legacy_state.commitments.is_empty());

    let legacy_cfg_json = r#"{ "enabled": true, "theme": "modern", "updateMode": "sidecar", "injectD2Projection": true }"#;
    let legacy_cfg: TheaterUniversalStatusConfig =
        serde_json::from_str(legacy_cfg_json).expect("pre-Phase-3B status config deserializes");
    assert_eq!(
        legacy_cfg.perspective_mode,
        TheaterNarrativePerspectiveMode::Omniscient
    );

    // 1. Build 40-turn silver pocket-watch tree:
    //    node_1 .. node_3 (secret) .. node_8 .. node_12 (partial relay) .. node_20 -> fork:
    //    Branch A: node_21a .. node_40a (Fulfilled + auto-prunes legacy promises)
    //    Branch B: node_21b .. node_40b (Postponed deadline="明日黄昏", B unaware of postponement)
    let ws = TempWorkspaceGuard::new("phase3b_s4");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let card = mgr
        .save_authored_card(
            make_card("card_p3b_s4", "角色A", "雨夜港口旅店序幕。", Vec::new()),
            None,
        )
        .expect("save card");
    let mut sess = mgr
        .create_session(&card.id, Some("Phase3B S4 40-Turn Fork".into()), None)
        .expect("create session");
    sess.ensure_story_tree();
    let root_id = sess.story_nodes[0].id.clone();

    let mut parent = root_id.clone();
    for t in 2..=20 {
        let nid = format!("node_{t}");
        let node = make_story_node(
            &nid,
            Some(&parent),
            Some(&format!("第{t}幕行动")),
            &format!("第{t}幕主干剧情推进。"),
            None,
            &format!("2026-01-01T00:{t:02}:00Z"),
        );
        sess.story_nodes.push(node);
        parent = nid;
    }

    // Branch A: node_21a .. node_40a (20 turns after fork)
    let mut parent_a = "node_20".to_string();
    for t in 21..=40 {
        let nid = format!("node_{t}a");
        let node = make_story_node(
            &nid,
            Some(&parent_a),
            Some(&format!("分支A第{t}幕")),
            &format!("分支A第{t}幕：银怀表已当面履约交还。"),
            None,
            &format!("2026-01-01T01:{:02}:00Z", t - 20),
        );
        sess.story_nodes.push(node);
        parent_a = nid;
    }

    // Branch B: node_21b .. node_40b (20 turns after fork)
    let mut parent_b = "node_20".to_string();
    for t in 21..=40 {
        let nid = format!("node_{t}b");
        let node = make_story_node(
            &nid,
            Some(&parent_b),
            Some(&format!("分支B第{t}幕")),
            &format!("分支B第{t}幕：因暴雨改期至明日黄昏。"),
            None,
            &format!("2026-01-01T02:{:02}:00Z", t - 20),
        );
        sess.story_nodes.push(node);
        parent_b = nid;
    }

    // Seed Universal World State snapshots along the tree:
    let turn3_state = make_silver_watch_turn3_state();
    assert!(turn3_state.relationships[0]
        .promises
        .iter()
        .any(|p| p == "天亮前归还银怀表"));

    let mut turn12_state = turn3_state.clone();
    let p12 = parse_universal_state_patch(
        r#"{
            "commitments": [{
                "id": "cmt_silver_watch",
                "epistemicUpsert": [{
                    "actor": "角色B",
                    "level": "partially_informed",
                    "source": "玩家转述",
                    "knownDetail": "天亮前归还期限",
                    "blindSpot": "书桌暗格藏匿点"
                }]
            }]
        }"#,
    )
    .unwrap();
    apply_universal_state_patch_with_node(&mut turn12_state, &p12, 1200, Some("node_12"));

    // Branch A at node_21a: Fulfilled -> auto-prunes legacy promise "天亮前归还银怀表", keeps unrelated promise!
    let mut branch_a_state = turn12_state.clone();
    let p21a = parse_universal_state_patch(
        r#"{
            "commitments": [{
                "id": "cmt_silver_watch",
                "status": "fulfilled",
                "statusNote": "已在钟楼前交还银怀表"
            }]
        }"#,
    )
    .unwrap();
    apply_universal_state_patch_with_node(&mut branch_a_state, &p21a, 2100, Some("node_21a"));

    assert_eq!(
        branch_a_state.commitments[0].status,
        TheaterCommitmentStatus::Fulfilled
    );
    assert!(
        !branch_a_state.relationships[0]
            .promises
            .iter()
            .any(|p| p.contains("银怀表")),
        "Fulfilled commitment MUST auto-prune matching legacy relationships[].promises"
    );
    assert!(
        branch_a_state.relationships[0]
            .promises
            .iter()
            .any(|p| p == "一起去港口喝咖啡"),
        "Unrelated legacy promises must be preserved"
    );
    let d2_a = format_universal_state_d2_projection_with_perspective(
        &branch_a_state,
        TheaterUniversalTheme::Modern,
        TheaterNarrativePerspectiveMode::Omniscient,
        Some("旅人"),
    )
    .unwrap();
    assert!(d2_a.contains("[已履约]"));
    assert!(!d2_a.contains("约定：天亮前归还银怀表"));

    // Branch B at node_21b: Postponed to "明日黄昏", B unaware of postponement.
    let mut branch_b_state = turn12_state.clone();
    let p21b = parse_universal_state_patch(
        r#"{
            "commitments": [{
                "id": "cmt_silver_watch",
                "status": "postponed",
                "deadline": "明日黄昏",
                "statusNote": "因暴雨与角色A改期至明日黄昏",
                "epistemicUpsert": [{
                    "actor": "角色B",
                    "level": "unaware",
                    "blindSpot": "不知晓归还期限已延期至明日黄昏"
                }]
            }]
        }"#,
    )
    .unwrap();
    apply_universal_state_patch_with_node(&mut branch_b_state, &p21b, 2150, Some("node_21b"));
    let d2_b = format_universal_state_d2_projection_with_perspective(
        &branch_b_state,
        TheaterUniversalTheme::Modern,
        TheaterNarrativePerspectiveMode::Omniscient,
        Some("旅人"),
    )
    .unwrap();
    assert!(d2_b.contains("[已延期]"));
    assert!(d2_b.contains("明日黄昏"));

    sess.set_branch_universal_state("node_3", turn3_state);
    sess.set_branch_universal_state("node_12", turn12_state);
    sess.set_branch_universal_state("node_21a", branch_a_state);
    sess.set_branch_universal_state("node_21b", branch_b_state);
    sess.universal_status_config = Some(TheaterUniversalStatusConfig {
        enabled: true,
        update_mode: TheaterUniversalStatusUpdateMode::Manual,
        perspective_mode: TheaterNarrativePerspectiveMode::RestrictedPresent,
        ..Default::default()
    });

    // Seed all other 4 systems with branch-specific markers on A vs B to verify zero cross-branch bleed after reload.
    let mut mt_a = default_theater_memory_tables();
    mt_a[4].rows.push(vec!["分支A已履约银怀表".into(), "旅人、角色A".into(), "已完成".into(), "已履约".into(), "高信任".into()]);
    let mut mt_b = default_theater_memory_tables();
    mt_b[4].rows.push(vec!["分支B延期至明日黄昏".into(), "旅人、角色A".into(), "明日黄昏".into(), "已延期".into(), "待交接".into()]);
    if let Some(n21a) = sess.story_nodes.iter_mut().find(|n| n.id == "node_21a") {
        n21a.memory_tables = Some(mt_a);
    }
    if let Some(n21b) = sess.story_nodes.iter_mut().find(|n| n.id == "node_21b") {
        n21b.memory_tables = Some(mt_b);
    }

    let mut pd_a = TheaterBranchPersonaState::default();
    pd_a.entries.push(TheaterPersonaDossierEntry {
        id: "pd_a".into(),
        task_id: "mind_epistemic".into(),
        output_key: "认知".into(),
        title: "分支A认知".into(),
        content: "BRANCH_A_FULFILLED_DOSSIER".into(),
        extra_keys: Vec::new(),
        group: "active".into(),
        enabled: true,
        constant: true,
        depth_override: None,
        order: 78,
        updated_at: 2100,
        source_node_id: Some("node_21a".into()),
        source_floor: None,
        sanitized_hits: 0,
        ontology_mind: None,
    });
    let mut pd_b = TheaterBranchPersonaState::default();
    pd_b.entries.push(TheaterPersonaDossierEntry {
        id: "pd_b".into(),
        task_id: "mind_epistemic".into(),
        output_key: "认知".into(),
        title: "分支B认知".into(),
        content: "BRANCH_B_POSTPONED_DOSSIER".into(),
        extra_keys: Vec::new(),
        group: "active".into(),
        enabled: true,
        constant: true,
        depth_override: None,
        order: 78,
        updated_at: 2150,
        source_node_id: Some("node_21b".into()),
        source_floor: None,
        sanitized_hits: 0,
        ontology_mind: None,
    });
    sess.set_branch_persona_state("node_21a", pd_a);
    sess.set_branch_persona_state("node_21b", pd_b);
    sess.branch_summaries
        .insert("node_21a".into(), "BRANCH_A_SUMMARY_FULFILLED".into());
    sess.branch_summaries
        .insert("node_21b".into(), "BRANCH_B_SUMMARY_POSTPONED".into());
    sess.chronicles.push(TheaterChronicleEntry {
        id: "chr_a".into(),
        title: "分支A纪年".into(),
        tier: "small".into(),
        start_chapter: 21,
        end_chapter: 30,
        covered_node_ids: (21..=30).map(|i| format!("node_{i}a")).collect(),
        content: "CHRONICLE_A_FULFILLED".into(),
        hide_covered_turns: false,
        enabled: true,
        created_at: "2026-01-01T01:30:00Z".into(),
    });
    sess.chronicles.push(TheaterChronicleEntry {
        id: "chr_b".into(),
        title: "分支B纪年".into(),
        tier: "small".into(),
        start_chapter: 21,
        end_chapter: 30,
        covered_node_ids: (21..=30).map(|i| format!("node_{i}b")).collect(),
        content: "CHRONICLE_B_POSTPONED".into(),
        hide_covered_turns: false,
        enabled: true,
        created_at: "2026-01-01T02:30:00Z".into(),
    });
    sess.active_leaf_id = Some("node_40a".into());

    let sid = sess.id.clone();
    replace_seeded_session(&mgr, sess);
    mgr.flush_catalog_now().expect("flush before cold reload");
    drop(mgr);

    // 2. Cold-reload TheaterManager from disk!
    let reloaded_mgr = TheaterManager::new(&ws.root);
    let reloaded_sess = reloaded_mgr
        .get_session(&sid)
        .expect("load session after cold restart");

    // Turn 8 reload view: sees ONLY Turn 3 Active state (zero Turn 12/20/40 spoilers!).
    let state_at_turn8 = reloaded_sess.resolve_branch_universal_state(Some("node_8"));
    assert_eq!(state_at_turn8.commitments.len(), 1);
    assert_eq!(
        state_at_turn8.commitments[0].status,
        TheaterCommitmentStatus::Active
    );
    assert_eq!(state_at_turn8.commitments[0].deadline, "天亮前");
    assert_eq!(
        state_at_turn8.commitments[0].origin_node_id.as_deref(),
        Some("node_3")
    );
    assert_eq!(
        state_at_turn8.commitments[0].updated_node_id.as_deref(),
        Some("node_3")
    );
    let b_at_turn8 = state_at_turn8.commitments[0]
        .epistemic
        .iter()
        .find(|e| e.actor == "角色B")
        .unwrap();
    assert_eq!(
        b_at_turn8.level,
        TheaterAwarenessLevel::Unaware,
        "Turn 8 reload MUST NOT see Turn 12 partial relay or Turn 20/40 spoilers"
    );

    // select_node("node_40a") vs select_node("node_40b"): zero cross-branch contamination across all 5 systems.
    let sess_a = reloaded_mgr
        .select_node(&sid, "node_40a", true)
        .expect("select node_40a");
    let univ_a = sess_a.resolve_branch_universal_state(Some("node_40a"));
    let mt_res_a = sess_a.resolve_branch_memory_tables(Some("node_40a"));
    let pd_res_a = sess_a.resolve_branch_persona_state(Some("node_40a"));
    let active_a: std::collections::HashSet<&str> = sess_a
        .path_node_refs(Some("node_40a"))
        .into_iter()
        .map(|n| n.id.as_str())
        .collect();
    let sum_a = sess_a.compose_branch_summary_for_leaf(&active_a, Some("node_40a"));

    assert_eq!(univ_a.commitments[0].status, TheaterCommitmentStatus::Fulfilled);
    assert!(mt_res_a[4].rows.iter().any(|r| r[0] == "分支A已履约银怀表"));
    assert!(!mt_res_a[4].rows.iter().any(|r| r[0].contains("分支B")));
    assert_eq!(pd_res_a.entries[0].content, "BRANCH_A_FULFILLED_DOSSIER");
    assert!(sum_a.contains("BRANCH_A_SUMMARY_FULFILLED"));
    assert!(sum_a.contains("CHRONICLE_A_FULFILLED"));
    assert!(!sum_a.contains("BRANCH_B") && !sum_a.contains("CHRONICLE_B"));

    let sess_b = reloaded_mgr
        .select_node(&sid, "node_40b", true)
        .expect("select node_40b");
    let univ_b = sess_b.resolve_branch_universal_state(Some("node_40b"));
    let mt_res_b = sess_b.resolve_branch_memory_tables(Some("node_40b"));
    let pd_res_b = sess_b.resolve_branch_persona_state(Some("node_40b"));
    let active_b: std::collections::HashSet<&str> = sess_b
        .path_node_refs(Some("node_40b"))
        .into_iter()
        .map(|n| n.id.as_str())
        .collect();
    let sum_b = sess_b.compose_branch_summary_for_leaf(&active_b, Some("node_40b"));

    assert_eq!(univ_b.commitments[0].status, TheaterCommitmentStatus::Postponed);
    assert_eq!(univ_b.commitments[0].deadline, "明日黄昏");
    assert_eq!(
        univ_b.commitments[0]
            .epistemic
            .iter()
            .find(|e| e.actor == "角色B")
            .unwrap()
            .level,
        TheaterAwarenessLevel::Unaware
    );
    assert!(mt_res_b[4].rows.iter().any(|r| r[0] == "分支B延期至明日黄昏"));
    assert!(!mt_res_b[4].rows.iter().any(|r| r[0].contains("分支A")));
    assert_eq!(pd_res_b.entries[0].content, "BRANCH_B_POSTPONED_DOSSIER");
    assert!(sum_b.contains("BRANCH_B_SUMMARY_POSTPONED"));
    assert!(sum_b.contains("CHRONICLE_B_POSTPONED"));
    assert!(!sum_b.contains("BRANCH_A") && !sum_b.contains("CHRONICLE_A"));
}

// ── Phase 3B Test 5: Zero Overhead When Disabled & KV-Cache Prefix-Stability Gate ──

#[tokio::test]
async fn phase3b_zero_overhead_and_prefix_stability_gate() {
    use elaina_core::domain::stage::universal_state::{
        apply_universal_state_patch_with_node, parse_universal_state_patch,
        TheaterNarrativePerspectiveMode, TheaterUniversalStatusConfig,
        TheaterUniversalStatusUpdateMode,
    };

    let ws = TempWorkspaceGuard::new("phase3b_prefix_gate");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();

    let server = LoopbackSseServer::start(vec![
        // Req 0: Disabled baseline (universal_status_config = None)
        vec![
            SseStep::Content("基线回复一。".into()),
            SseStep::Usage(json!({ "prompt_tokens": 1000, "completion_tokens": 12 })),
            SseStep::Done,
        ],
        // Req 1: Disabled explicit (enabled = false, even with RestrictedPresent + seeded commitments)
        vec![
            SseStep::Content("基线回复一。".into()),
            SseStep::Usage(json!({ "prompt_tokens": 1000, "completion_tokens": 12 })),
            SseStep::Done,
        ],
        // Req 2: RestrictedPresent Turn 1 (A present)
        vec![
            SseStep::Content("角色A点头确认，怀表仍在暗格。".into()),
            SseStep::Usage(json!({ "prompt_tokens": 1300, "completion_tokens": 20 })),
            SseStep::Done,
        ],
        // Req 3: RestrictedPresent Turn 2 (B present — scene switch A -> B)
        vec![
            SseStep::Content("角色B递来一杯热茶，聊起窗外的雨。".into()),
            SseStep::Usage(json!({ "prompt_tokens": 1400, "completion_tokens": 20 })),
            SseStep::Done,
        ],
        // Req 4: RestrictedPresent Turn 3 (A present again — scene switch B -> A)
        vec![
            SseStep::Content("角色A回到书房，询问天亮前的安排。".into()),
            SseStep::Usage(json!({ "prompt_tokens": 1500, "completion_tokens": 20 })),
            SseStep::Done,
        ],
    ])
    .await;
    let config = make_loopback_config(server.addr);

    let card = mgr
        .save_authored_card(
            make_card("card_p3b_gate", "伊蕾娜", "序幕：雨夜钟楼旅店灯火通明。", Vec::new()),
            None,
        )
        .expect("save card");

    let (bus, _rx) = EventBus::new(256);

    // ── Part A: Zero overhead when disabled (0 bytes / 0 tokens delta) ───────
    let mut sess_none = mgr
        .create_session(&card.id, Some("ZeroOverhead None".into()), None)
        .expect("create baseline session");
    sess_none.ensure_story_tree();
    let root_none = sess_none.story_nodes[0].id.clone();
    sess_none.memory_table_enabled = true;
    sess_none.memory_table_update_mode = TheaterMemoryTableUpdateMode::Manual;
    if let Some(rn) = sess_none.story_nodes.iter_mut().find(|n| n.id == root_none) {
        rn.memory_tables = Some(make_silver_watch_memory_tables());
    }
    sess_none.universal_status_config = None;
    let sid_none = sess_none.id.clone();
    replace_seeded_session(&mgr, sess_none);

    let mut sess_disabled = mgr
        .create_session(&card.id, Some("ZeroOverhead Disabled".into()), None)
        .expect("create disabled session");
    sess_disabled.ensure_story_tree();
    let root_dis = sess_disabled.story_nodes[0].id.clone();
    sess_disabled.memory_table_enabled = true;
    sess_disabled.memory_table_update_mode = TheaterMemoryTableUpdateMode::Manual;
    if let Some(rd) = sess_disabled.story_nodes.iter_mut().find(|n| n.id == root_dis) {
        rd.memory_tables = Some(make_silver_watch_memory_tables());
    }
    // Even with seeded commitments and perspective_mode=RestrictedPresent, enabled=false MUST emit 0 bytes delta!
    sess_disabled.set_branch_universal_state(&root_dis, make_silver_watch_turn3_state());
    sess_disabled.universal_status_config = Some(TheaterUniversalStatusConfig {
        enabled: false,
        update_mode: TheaterUniversalStatusUpdateMode::Manual,
        inject_d2_projection: true,
        perspective_mode: TheaterNarrativePerspectiveMode::RestrictedPresent,
        ..Default::default()
    });
    let sid_dis = sess_disabled.id.clone();
    replace_seeded_session(&mgr, sess_disabled);

    let res_none = mgr
        .send_turn(&sid_none, "看看旅店大厅的情况。", &config, local_e5.clone(), &repo, &bus)
        .await
        .expect("baseline none turn");
    let res_dis = mgr
        .send_turn(&sid_dis, "看看旅店大厅的情况。", &config, local_e5.clone(), &repo, &bus)
        .await
        .expect("disabled turn");

    let captured_ab = server.captured();
    let msg_none_bytes = serde_json::to_vec(&captured_ab[0]["messages"]).unwrap();
    let msg_dis_bytes = serde_json::to_vec(&captured_ab[1]["messages"]).unwrap();
    assert_eq!(
        msg_none_bytes, msg_dis_bytes,
        "universal_status enabled=false MUST produce 0 byte delta vs unset baseline"
    );
    assert_eq!(
        res_none["promptTrace"]["totalEstimatedTokens"],
        res_dis["promptTrace"]["totalEstimatedTokens"],
        "universal_status enabled=false MUST produce 0 token delta"
    );
    assert_eq!(
        res_none["promptTrace"]["prefixDiff"],
        res_dis["promptTrace"]["prefixDiff"]
    );

    // ── Part B: Prefix stability across A -> B -> A scene switches under RestrictedPresent ──
    let mut sess_rp = mgr
        .create_session(&card.id, Some("Prefix Stability A-B-A".into()), None)
        .expect("create restricted session");
    sess_rp.ensure_story_tree();
    let root_rp = sess_rp.story_nodes[0].id.clone();
    let n1 = make_story_node("hist_1", Some(&root_rp), Some("先熟悉一楼大厅"), "你记下了旅店一楼与二楼的布局。", None, "2026-01-01T00:01:00Z");
    let n2 = make_story_node("hist_2", Some("hist_1"), Some("走上二楼书房"), "二楼书房灯火温暖，窗外细雨绵绵。", None, "2026-01-01T00:02:00Z");
    sess_rp.story_nodes.extend([n1, n2]);
    sess_rp.active_leaf_id = Some("hist_2".into());
    sess_rp.memory_table_enabled = true;
    sess_rp.memory_table_update_mode = TheaterMemoryTableUpdateMode::Manual;
    if let Some(h2) = sess_rp.story_nodes.iter_mut().find(|n| n.id == "hist_2") {
        h2.memory_tables = Some(make_silver_watch_memory_tables());
    }
    // Turn 1 starts with A present, B absent.
    sess_rp.set_branch_universal_state("hist_2", make_silver_watch_turn3_state());
    sess_rp.universal_status_config = Some(TheaterUniversalStatusConfig {
        enabled: true,
        update_mode: TheaterUniversalStatusUpdateMode::Manual,
        inject_d2_projection: true,
        perspective_mode: TheaterNarrativePerspectiveMode::RestrictedPresent,
        ..Default::default()
    });
    let sid_rp = sess_rp.id.clone();
    replace_seeded_session(&mgr, sess_rp);

    // Turn 1: A present
    let t1_res = mgr
        .send_turn(&sid_rp, "和角色A确认暗格里的银怀表。", &config, local_e5.clone(), &repo, &bus)
        .await
        .expect("turn 1 (A present)");
    let t1_node_id = t1_res["latestTurn"]["id"].as_str().unwrap().to_string();

    // Switch scene to B-only on t1_node_id (A leaves, B enters).
    {
        let mut s = mgr.get_session(&sid_rp).unwrap();
        let mut st = s.resolve_branch_universal_state(Some(&t1_node_id));
        let to_b = parse_universal_state_patch(
            r#"{
                "characters": [
                    { "id": "char_a", "name": "角色A", "present": false, "locationName": "走廊" },
                    { "id": "char_b", "name": "角色B", "present": true, "locationName": "二楼书房" }
                ]
            }"#,
        )
        .unwrap();
        apply_universal_state_patch_with_node(&mut st, &to_b, 2000, Some(&t1_node_id));
        s.set_branch_universal_state(&t1_node_id, st);
        replace_seeded_session(&mgr, s);
    }

    // Turn 2: B present (A -> B switch)
    let t2_res = mgr
        .send_turn(&sid_rp, "和角色B聊聊今晚的雨势。", &config, local_e5.clone(), &repo, &bus)
        .await
        .expect("turn 2 (B present)");
    let t2_node_id = t2_res["latestTurn"]["id"].as_str().unwrap().to_string();

    // Switch scene back to A-only on t2_node_id (B leaves, A returns).
    {
        let mut s = mgr.get_session(&sid_rp).unwrap();
        let mut st = s.resolve_branch_universal_state(Some(&t2_node_id));
        let to_a = parse_universal_state_patch(
            r#"{
                "characters": [
                    { "id": "char_a", "name": "角色A", "present": true, "locationName": "二楼书房" },
                    { "id": "char_b", "name": "角色B", "present": false, "locationName": "一楼大厅" }
                ]
            }"#,
        )
        .unwrap();
        apply_universal_state_patch_with_node(&mut st, &to_a, 3000, Some(&t2_node_id));
        s.set_branch_universal_state(&t2_node_id, st);
        replace_seeded_session(&mgr, s);
    }

    // Turn 3: A present again (B -> A switch)
    let t3_res = mgr
        .send_turn(&sid_rp, "和角色A确认天亮前的交接。", &config, local_e5, &repo, &bus)
        .await
        .expect("turn 3 (A returns)");

    let captured = server.captured();
    assert_eq!(captured.len(), 5);
    let m1 = captured[2]["messages"].as_array().unwrap();
    let m2 = captured[3]["messages"].as_array().unwrap();
    let m3 = captured[4]["messages"].as_array().unwrap();

    // Verify Turn 2 (B present) redacted "书桌暗格" across all wire messages while Turn 1 & Turn 3 (A present) kept it!
    // Note: default_direct_narrative_preset uses MergeConsecutive, which folds mid-chat @D2/@D1
    // injections into user-role messages, so inspect the full wire payloads directly.
    let t1_wire = flatten_request_messages(&captured[2]);
    let t2_wire = flatten_request_messages(&captured[3]);
    let t3_wire = flatten_request_messages(&captured[4]);
    assert!(t1_wire.contains("书桌暗格"), "Turn 1 (A present) should see hiding spot");
    assert!(
        !t2_wire.contains("书桌暗格"),
        "Turn 2 (B present) MUST redact hiding spot across all native blocks, got:\n{t2_wire}"
    );
    assert!(t3_wire.contains("书桌暗格"), "Turn 3 (A returns) should restore hiding spot");

    // Prefix stability check: locate the first @D2 world-state message index in Turn 1 (which sits AFTER
    // all pre_history + chatHistory[0..N-2]). Every message strictly BEFORE that index MUST be 100%
    // byte-identical across Turn 1 -> Turn 2 -> Turn 3!
    let first_d2_idx_t1 = m1
        .iter()
        .position(|m| m["content"].as_str().unwrap_or("").contains("[当前世界状态档案"))
        .expect("Turn 1 must contain @D2 world state projection");
    assert!(
        first_d2_idx_t1 >= 3,
        "expected pre_history + historical chat turns strictly before @D2, got index {first_d2_idx_t1}"
    );
    for idx in 0..first_d2_idx_t1 {
        assert_eq!(
            serde_json::to_vec(&m1[idx]).unwrap(),
            serde_json::to_vec(&m2[idx]).unwrap(),
            "A -> B switch mutated prefix message[{idx}] (pre_history / chatHistory)!"
        );
        assert_eq!(
            serde_json::to_vec(&m2[idx]).unwrap(),
            serde_json::to_vec(&m3[idx]).unwrap(),
            "B -> A switch mutated prefix message[{idx}] (pre_history / chatHistory)!"
        );
    }

    // Also verify promptTrace.prefixDiff never reports a divergence inside pre_history or older chatHistory.
    let diff_t2 = &t2_res["promptTrace"]["prefixDiff"];
    let diff_t3 = &t3_res["promptTrace"]["prefixDiff"];
    if let Some(idx2) = diff_t2["firstDiffIndex"].as_u64() {
        assert!(
            (idx2 as usize) >= first_d2_idx_t1,
            "Turn 2 prefixDiff.firstDiffIndex ({idx2}) entered pre_history/history (< {first_d2_idx_t1})!"
        );
    }
    if let Some(idx3) = diff_t3["firstDiffIndex"].as_u64() {
        assert!(
            (idx3 as usize) >= first_d2_idx_t1,
            "Turn 3 prefixDiff.firstDiffIndex ({idx3}) entered pre_history/history (< {first_d2_idx_t1})!"
        );
    }

    println!(
        "[Phase 3B Prefix Stability Gate] disabled_delta_bytes=0, prefix_stable_len={first_d2_idx_t1}, t2_diff={diff_t2}, t3_diff={diff_t3}"
    );
}

// ── Increment A1 Permanent Synthetic Regression Suite (T01, T02, T03, T06) ──

fn extract_markdown_section(full_text: &str, heading_prefix: &str) -> String {
    let mut collecting = false;
    let mut lines: Vec<&str> = Vec::new();
    for line in full_text.lines() {
        let trimmed = line.trim();
        if !collecting {
            if trimmed.starts_with(heading_prefix) {
                collecting = true;
            }
            continue;
        }
        if trimmed.starts_with("### ") {
            break;
        }
        lines.push(line);
    }
    lines.join("\n").trim().to_string()
}

fn make_long_worldview_entry(id: &str, name: &str, rule_line: &str) -> LorebookEntry {
    let filler = "港口旧城实行三班巡夜与账目复核制度，各街区商铺按钟楼报时启闭门户，码头渡轮依潮汐表放行。";
    let mut content = format!("{rule_line}\n\n");
    while content.chars().count() < 1_450 {
        content.push_str(filler);
        content.push('\n');
    }
    assert!(content.chars().count() > 1_300);
    make_lore_entry(id, name, &[name], &content, true, true)
}

fn make_long_character_profile_entry(
    id: &str,
    actor_name: &str,
    trait_marker: &str,
    red_line_marker: &str,
    condition_marker: &str,
) -> LorebookEntry {
    let bg_filler = format!(
        "{actor_name}常年在旧港区整理卷宗、核对灯油配额并留意来往客船班次，举止记录详尽。"
    );
    let mut content = format!("【人物档案 · {actor_name}】\n背景与日常履历：\n");
    while content.chars().count() < 1_560 {
        content.push_str(&bg_filler);
        content.push('\n');
    }
    assert!(content.chars().count() > 1_500);
    content.push_str(&format!(
        "\n性格特征与核心特质：\n- {trait_marker}\n- 习惯先核实证据再表态，对亲近者与陌生人尺度分明。\n\n详细往事与器物偏好：\n"
    ));
    let mid_filler = format!(
        "{actor_name}在冬春交替时会修补旧皮面笔记、擦拭铜质怀表并重新抄录港务条例。"
    );
    while content.chars().count() < 3_160 {
        content.push_str(&mid_filler);
        content.push('\n');
    }
    assert!(content.chars().count() > 3_100);
    content.push_str(&format!(
        "\n不可触碰的红线与底线：\n- {red_line_marker}\n- 例外条件：{condition_marker}\n"
    ));
    make_lore_entry(
        id,
        &format!("角色设定 · {actor_name}"),
        &[actor_name],
        &content,
        true,
        false,
    )
}

#[tokio::test]
async fn consciousness_a1_t01_sectioned_lore_grounding_preserves_traits_and_red_lines() {
    use elaina_core::domain::stage::living_mind_lite_persona_analyzer_config;

    let ws = TempWorkspaceGuard::new("consciousness_a1_t01");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let (bus, _rx) = EventBus::new(128);

    let server = LoopbackSseServer::start(vec![
        vec![
            SseStep::Content(
                "===NPC:林霜===\n[在场状态] 在场\n[本质之是] 守约克制，记仇但不轻易发难。\n[在世诠释] 已知：宵禁已近｜盲区：场外密谈｜意义投射：警惕账册异动。\n[向未来生成] 核对账簿并观察旅人举动。".into(),
            ),
            SseStep::Usage(json!({ "prompt_tokens": 900, "completion_tokens": 45 })),
            SseStep::Done,
        ],
        vec![
            SseStep::Content(
                "===NPC:林霜===\n[在场状态] 在场\n[本质之是] 守约记仇。\n[在世诠释] 已知：四人齐聚。\n[向未来生成] 盯紧账册。\n===NPC:沈岚===\n[在场状态] 在场\n[本质之是] 护短果断。\n[在世诠释] 已知：港口风声紧。\n[向未来生成] 核验渡船名单。".into(),
            ),
            SseStep::Usage(json!({ "prompt_tokens": 950, "completion_tokens": 55 })),
            SseStep::Done,
        ],
    ])
    .await;
    let config = make_loopback_config(server.addr);

    // 4 long constant worldview entries (> 1,300 chars each = > 5,800 chars total) placed AHEAD
    // of 4 character profiles whose traits start past char 1,500 and red lines past char 3,100.
    let lorebook = vec![
        make_long_worldview_entry(
            "wv_1",
            "世界观总纲 · 宵禁与通行铁律",
            "【共享世界约束】任何持证者在钟塔宵禁期间严禁跨越黑铁闸门，违者立即吊销通行证。",
        ),
        make_long_worldview_entry(
            "wv_2",
            "世界观总纲 · 港务税契规则",
            "【共享规则】港区货单须双印核销，私自涂改货单视为重罪。",
        ),
        make_long_worldview_entry(
            "wv_3",
            "世界观总纲 · 旅店议事章程",
            "【共享规则】夜间议事堂不得携械入内，门扉落锁后不得擅离。",
        ),
        make_long_worldview_entry(
            "wv_4",
            "世界观总纲 · 气象与钟声制度",
            "【共享规则】三声低钟代表封港，所有船只须于一刻钟内返泊。",
        ),
        make_long_character_profile_entry(
            "ch_lin",
            "林霜",
            "TRAIT_林霜_外冷内执且记仇",
            "REDLINE_林霜_绝不允许他人篡改账册",
            "除非持有会长亲笔免责令",
        ),
        make_long_character_profile_entry(
            "ch_shen",
            "沈岚",
            "TRAIT_沈岚_言辞锋利但极护短",
            "REDLINE_沈岚_绝不背弃同袍遗嘱",
            "除非当事人当面亲口解除誓约",
        ),
        make_long_character_profile_entry(
            "ch_zhou",
            "周砚",
            "TRAIT_周砚_表面散漫实则精密算计",
            "REDLINE_周砚_绝不透露密室暗钥去向",
            "除非确认对方已交出抵押信物",
        ),
        make_long_character_profile_entry(
            "ch_lu",
            "陆遥",
            "TRAIT_陆遥_沉默寡言却偏执守时",
            "REDLINE_陆遥_绝不在雨夜独自离岗",
            "除非钟塔总闸已被正式移交",
        ),
        make_lore_entry(
            "ties_1",
            "人物关系网",
            &["林霜", "沈岚", "周砚", "陆遥"],
            "林霜与沈岚曾共掌旧港账房，彼此信任却对账目公开尺度存在分歧；周砚暗中欠陆遥一次人情。",
            true,
            false,
        ),
    ];

    let card = mgr
        .save_authored_card(
            make_card(
                "card_a1_t01",
                "旧港群像剧场",
                "雨夜灯火摇曳，林霜独自翻阅桌上的旧账册。",
                lorebook,
            ),
            None,
        )
        .expect("save synthetic ensemble card");

    // Case 1: Single targeted actor ("林霜") — must preserve shared constraints + late traits (>1500) + late red lines (>3100) + conditions within <= 9,600 chars.
    let mut sess_single = mgr
        .create_session(&card.id, Some("A1 T01 Single".into()), None)
        .expect("create single-actor session");
    sess_single.ensure_story_tree();
    let root_single = sess_single.story_nodes[0].id.clone();
    sess_single.story_nodes.push(make_story_node(
        "n_lin_1",
        Some(&root_single),
        Some("我走近桌边向林霜询问今夜账册的去向。"),
        "林霜合上账册，目光在油灯微光下显得格外审慎。",
        None,
        "2026-01-01T00:02:00Z",
    ));
    sess_single.active_leaf_id = Some("n_lin_1".into());
    sess_single.persona_analyzer_enabled = true;
    sess_single.persona_analyzer_config = Some(living_mind_lite_persona_analyzer_config());
    let sid_single = sess_single.id.clone();
    replace_seeded_session(&mgr, sess_single);

    mgr.run_persona_analyzer(&sid_single, None, &config, &bus)
        .await
        .expect("single-actor persona analyzer run succeeds");

    let single_req = flatten_request_messages(&server.captured()[0]);
    let single_lore = extract_markdown_section(&single_req, "### 角色与世界书设定");
    let single_lore_chars = single_lore.chars().count();
    assert!(
        single_lore_chars > 0 && single_lore_chars <= 9_600,
        "build_character_lore_context MUST stay within <= 9,600 Unicode chars, got {single_lore_chars}:\n{single_lore}"
    );
    assert!(
        single_lore.contains("钟塔宵禁期间严禁跨越黑铁闸门"),
        "shared worldview constraint must be preserved alongside character profile, got:\n{single_lore}"
    );
    assert!(
        single_lore.contains("TRAIT_林霜_外冷内执且记仇"),
        "targeted actor traits starting past char 1,500 MUST be preserved, got:\n{single_lore}"
    );
    assert!(
        single_lore.contains("REDLINE_林霜_绝不允许他人篡改账册"),
        "targeted actor red lines starting past char 3,100 MUST be preserved, got:\n{single_lore}"
    );
    assert!(
        single_lore.contains("除非持有会长亲笔免责令"),
        "red line exception/condition MUST stay intact, got:\n{single_lore}"
    );

    // Case 2: 4-actor ensemble scene — must stay <= 9,600 chars and represent multiple actors fairly.
    let mut sess_four = mgr
        .create_session(&card.id, Some("A1 T01 Four Actors".into()), None)
        .expect("create 4-actor session");
    sess_four.ensure_story_tree();
    let root_four = sess_four.story_nodes[0].id.clone();
    sess_four.story_nodes.push(make_story_node(
        "n_four_1",
        Some(&root_four),
        Some("我环视议事桌旁的林霜、沈岚、周砚与陆遥，询问四人今夜的打算。"),
        "林霜冷眼核对账页，沈岚按住佩剑，周砚轻叩桌面，陆遥抬头看向墙上的挂钟。",
        None,
        "2026-01-01T00:03:00Z",
    ));
    sess_four.active_leaf_id = Some("n_four_1".into());
    sess_four.persona_analyzer_enabled = true;
    sess_four.persona_analyzer_config = Some(living_mind_lite_persona_analyzer_config());
    let sid_four = sess_four.id.clone();
    replace_seeded_session(&mgr, sess_four);

    mgr.run_persona_analyzer(&sid_four, None, &config, &bus)
        .await
        .expect("4-actor persona analyzer run succeeds");

    let four_req = flatten_request_messages(&server.captured()[1]);
    let four_lore = extract_markdown_section(&four_req, "### 角色与世界书设定");
    let four_lore_chars = four_lore.chars().count();
    let standard_lore_cap =
        (elaina_core::domain::stage::TheaterBudgetTier::Standard.profile().consciousness_lore_tokens
            * 3)
            / 2;
    assert!(
        four_lore_chars > 0 && four_lore_chars <= standard_lore_cap,
        "4-actor grounding context MUST stay within Standard tier budget (<= {standard_lore_cap} Unicode chars), got {four_lore_chars}"
    );
    let represented_actors = [
        ("林霜", "TRAIT_林霜", "REDLINE_林霜"),
        ("沈岚", "TRAIT_沈岚", "REDLINE_沈岚"),
        ("周砚", "TRAIT_周砚", "REDLINE_周砚"),
        ("陆遥", "TRAIT_陆遥", "REDLINE_陆遥"),
    ]
    .iter()
    .filter(|(_, trait_tok, red_tok)| {
        four_lore.contains(trait_tok) || four_lore.contains(red_tok)
    })
    .count();
    assert!(
        represented_actors >= 3,
        "4-actor scene grounding must fairly represent at least 3 targeted actors' traits/red lines (got {represented_actors}):\n{four_lore}"
    );
}

#[tokio::test]
async fn consciousness_a1_t02_conditional_openings_same_name_and_player_exclusion() {
    use elaina_core::domain::stage::living_mind_lite_persona_analyzer_config;
    use elaina_core::runtime::theater::PERSONA_CARD_NATIVE_ID;

    let ws = TempWorkspaceGuard::new("consciousness_a1_t02");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let (bus, _rx) = EventBus::new(128);

    // 4 calls total:
    // 0: send_turn on Opening A (populates activated lore provenance for Route A)
    // 1: run_persona_analyzer on Opening A (returns both Gu Qing and a bogus player block for Chen Mo)
    // 2: send_turn on Opening B (populates activated lore provenance for Route B)
    // 3: run_persona_analyzer on Opening B (returns both Gu Qing and a bogus player block for Chen Mo)
    let server = LoopbackSseServer::start(vec![
        vec![
            SseStep::Content("旧钟楼门廊雨声渐密，顾清只淡淡回了一句。".into()),
            SseStep::Usage(json!({ "prompt_tokens": 500, "completion_tokens": 20 })),
            SseStep::Done,
        ],
        vec![
            SseStep::Content(
                "===NPC:顾清===\n[在场状态] 在场\n[本质之是] 钟楼守门人，寡言守时。\n[在世诠释] 已知：陈默来访钟楼｜盲区：港湾暗流。\n[向未来生成] 守好钟楼钥匙。\n===NPC:陈默===\n[在场状态] 在场\n[本质之是] 玩家误建档测试。\n[在世诠释] 已知：测试。\n[向未来生成] 不应被写入。".into(),
            ),
            SseStep::Usage(json!({ "prompt_tokens": 700, "completion_tokens": 50 })),
            SseStep::Done,
        ],
        vec![
            SseStep::Content("白昼港湾微风拂过，顾清抬手按住帽檐。".into()),
            SseStep::Usage(json!({ "prompt_tokens": 500, "completion_tokens": 20 })),
            SseStep::Done,
        ],
        vec![
            SseStep::Content(
                "===NPC:顾清===\n[在场状态] 在场\n[本质之是] 港湾账房，圆滑警惕。\n[在世诠释] 已知：陈默站在栈桥边｜盲区：钟楼旧事。\n[向未来生成] 确认旧债结清后再谈离港。\n===NPC:陈默===\n[在场状态] 在场\n[本质之是] 玩家误建档测试。\n[在世诠释] 已知：测试。\n[向未来生成] 不应被写入。".into(),
            ),
            SseStep::Usage(json!({ "prompt_tokens": 700, "completion_tokens": 50 })),
            SseStep::Done,
        ],
    ])
    .await;
    let config = make_loopback_config(server.addr);

    let opening_a = "【钟楼线】深夜旧钟楼雨声骤急，顾清站在塔门内侧注视着陈默。";
    let opening_b = "【港湾线】白昼港湾海风咸涩，顾清靠在栈桥栏杆边望向陈默。";
    let mut card = make_card(
        "card_a1_t02",
        "顾清",
        opening_a,
        vec![
            make_lore_entry(
                "route_a_guqing",
                "顾清 · 钟楼线设定",
                &["旧钟楼", "钟楼线"],
                "【顾清 · 钟楼线】\n性格特征：寡言守时、极度护塔。\n底线红线：ROUTE_A_REDLINE_绝不交出钟楼钥匙，除非钟楼彻底停摆。",
                true,
                false,
            ),
            make_lore_entry(
                "route_b_guqing",
                "顾清 · 港湾线设定",
                &["白昼港湾", "港湾线"],
                "【顾清 · 港湾线】\n性格特征：圆滑警惕、精于算账。\n底线红线：ROUTE_B_REDLINE_绝不登船离港，除非旧债当场结清。",
                true,
                false,
            ),
            make_lore_entry(
                "player_native_card",
                "玩家主角 · 陈默",
                &["陈默"],
                "【玩家身份 · 陈默】\n{{user}}在本卡中的原生姓名是陈默，由玩家亲自操控。",
                true,
                true,
            ),
        ],
    );
    card.alternate_greetings = vec![opening_b.to_string()];
    let card = mgr
        .save_authored_card(card, None)
        .expect("save dual-opening synthetic card");

    // Session A: Opening A (greeting_index = 0), card-native player "陈默".
    let mut sess_a = mgr
        .create_session(&card.id, Some("A1 T02 Route A".into()), Some(0))
        .expect("create Route A session");
    sess_a.ensure_story_tree();
    sess_a.persona_id = Some(PERSONA_CARD_NATIVE_ID.into());
    sess_a.user_name_override = Some("陈默".into());
    sess_a.persona_analyzer_enabled = true;
    let mut cfg_manual = living_mind_lite_persona_analyzer_config();
    for t in &mut cfg_manual.tasks {
        t.manual_only = true;
    }
    sess_a.persona_analyzer_config = Some(cfg_manual.clone());
    let sid_a = sess_a.id.clone();
    replace_seeded_session(&mgr, sess_a);
    disable_background_sidecars(&mgr, &sid_a);

    mgr.send_turn(
        &sid_a,
        "我在旧钟楼门廊收起雨伞，问顾清今晚何时封塔。",
        &config,
        local_e5.clone(),
        &repo,
        &bus,
    )
    .await
    .expect("Route A send_turn succeeds");

    mgr.run_persona_analyzer(&sid_a, None, &config, &bus)
        .await
        .expect("Route A analyzer succeeds");

    // Session B: Opening B (greeting_index = 1), card-native player "陈默".
    let mut sess_b = mgr
        .create_session(&card.id, Some("A1 T02 Route B".into()), Some(1))
        .expect("create Route B session");
    sess_b.ensure_story_tree();
    sess_b.persona_id = Some(PERSONA_CARD_NATIVE_ID.into());
    sess_b.user_name_override = Some("陈默".into());
    sess_b.persona_analyzer_enabled = true;
    sess_b.persona_analyzer_config = Some(cfg_manual);
    let sid_b = sess_b.id.clone();
    replace_seeded_session(&mgr, sess_b);
    disable_background_sidecars(&mgr, &sid_b);

    mgr.send_turn(
        &sid_b,
        "我在白昼港湾栈桥边停步，问顾清今日商船何时离港。",
        &config,
        local_e5,
        &repo,
        &bus,
    )
    .await
    .expect("Route B send_turn succeeds");

    mgr.run_persona_analyzer(&sid_b, None, &config, &bus)
        .await
        .expect("Route B analyzer succeeds");

    let captured = server.captured();
    assert_eq!(captured.len(), 4);

    // 1. Opening A grounding must include Route A red line and NEVER leak Route B red line.
    let analyzer_a_wire = flatten_request_messages(&captured[1]);
    assert!(
        analyzer_a_wire.contains("ROUTE_A_REDLINE_绝不交出钟楼钥匙"),
        "Opening A grounding must include active Route A profile, got:\n{analyzer_a_wire}"
    );
    assert!(
        !analyzer_a_wire.contains("ROUTE_B_REDLINE_绝不登船离港"),
        "Opening A grounding MUST NOT leak inactive Route B profile, got:\n{analyzer_a_wire}"
    );

    // 2. Opening B grounding must include Route B red line and NEVER leak Route A red line.
    let analyzer_b_wire = flatten_request_messages(&captured[3]);
    assert!(
        analyzer_b_wire.contains("ROUTE_B_REDLINE_绝不登船离港"),
        "Opening B grounding must include active Route B profile, got:\n{analyzer_b_wire}"
    );
    assert!(
        !analyzer_b_wire.contains("ROUTE_A_REDLINE_绝不交出钟楼钥匙"),
        "Opening B grounding MUST NOT leak inactive Route A profile, got:\n{analyzer_b_wire}"
    );

    // 3. Card-native player "陈默" MUST be excluded from persisted NPC dossiers on both routes.
    for sid in [&sid_a, &sid_b] {
        let updated = mgr.get_session(sid).expect("reload session");
        let state = updated.resolve_branch_persona_state(updated.active_leaf_id.as_deref());
        assert!(
            state.entries.iter().any(|e| {
                e.ontology_mind
                    .as_ref()
                    .is_some_and(|m| m.character_name == "顾清")
                    || e.title.contains("顾清")
            }),
            "NPC 顾清 dossier must be persisted on {sid}"
        );
        assert!(
            state.entries.iter().all(|e| {
                let mind_is_player = e
                    .ontology_mind
                    .as_ref()
                    .is_some_and(|m| m.character_name.trim() == "陈默");
                !mind_is_player && e.title.trim() != "陈默" && !e.content.contains("玩家误建档测试")
            }),
            "card-native player 陈默 MUST be strictly excluded from NPC profiling on {sid}: {:?}",
            state.entries
        );
    }
}

#[tokio::test]
async fn consciousness_a1_t03_silver_watch_offstage_constant_dossier_visibility_gate() {
    use elaina_core::domain::stage::universal_state::{
        apply_universal_state_patch_with_node, parse_universal_state_patch,
        TheaterNarrativePerspectiveMode, TheaterUniversalStatusConfig,
        TheaterUniversalStatusUpdateMode,
    };
    use elaina_core::domain::stage::{living_mind_lite_persona_analyzer_config, TheaterOntologyMind};
    use elaina_core::runtime::theater::TheaterPreparedRequestOverride;

    let ws = TempWorkspaceGuard::new("consciousness_a1_t03");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let (bus, _rx) = EventBus::new(256);

    // 6 foreground loopback requests:
    // 0: Disabled consciousness control (send_turn)
    // 1: Enabled consciousness + RestrictedPresent (send_turn)
    // 2: Enabled consciousness + RestrictedPresent (continue_node on node_5)
    // 3: Stale Omniscient prepare_token reused after switching to RestrictedPresent (send_turn_with_override)
    // 4: Positive control 1 — Omniscient mode (send_turn)
    // 5: Positive control 2 — RestrictedPresent with A returning onstage (send_turn)
    let server = LoopbackSseServer::start(vec![
        vec![
            SseStep::Content("角色B安静续了点热茶，窗外雨声细密。".into()),
            SseStep::Usage(json!({ "prompt_tokens": 1100, "completion_tokens": 18 })),
            SseStep::Done,
        ],
        vec![
            SseStep::Content("角色B端起茶壶，只聊起旅店门窗插销与今夜雨势。".into()),
            SseStep::Usage(json!({ "prompt_tokens": 1200, "completion_tokens": 20 })),
            SseStep::Done,
        ],
        vec![
            SseStep::Content("热茶冒出细白雾气，角色B顺手拨亮了桌边台灯。".into()),
            SseStep::Usage(json!({ "prompt_tokens": 1220, "completion_tokens": 20 })),
            SseStep::Done,
        ],
        vec![
            SseStep::Content("视角切换后旧令牌已失效，角色B仍只谈眼前的茶水。".into()),
            SseStep::Usage(json!({ "prompt_tokens": 1210, "completion_tokens": 20 })),
            SseStep::Done,
        ],
        vec![
            SseStep::Content("全知视角下完整读取到场外档案。".into()),
            SseStep::Usage(json!({ "prompt_tokens": 1400, "completion_tokens": 20 })),
            SseStep::Done,
        ],
        vec![
            SseStep::Content("角色A重新回到书房后，受限视角正常纳入角色A档案。".into()),
            SseStep::Usage(json!({ "prompt_tokens": 1420, "completion_tokens": 20 })),
            SseStep::Done,
        ],
    ])
    .await;
    let config = make_loopback_config(server.addr);

    let card = mgr
        .save_authored_card(
            make_card("card_a1_t03", "角色B", "旅店雨夜安静无声。", Vec::new()),
            None,
        )
        .expect("save card");

    let build_silver_watch_session = |title: &str, consciousness_enabled: bool| {
        let mut sess = mgr
            .create_session(&card.id, Some(title.into()), None)
            .expect("create session");
        sess.ensure_story_tree();
        let root_id = sess.story_nodes[0].id.clone();

        let n2 = make_story_node(
            "node_2",
            Some(&root_id),
            Some("上楼整理书房"),
            "你推开二楼书房木门。",
            None,
            "2026-01-01T00:02:00Z",
        );
        let n3 = make_story_node(
            "node_3",
            Some("node_2"),
            Some("把银怀表藏进书桌暗格，和角色A定下天亮前归还的秘密约定"),
            "你与角色A压低声音确认，将银怀表藏于书桌暗格，约定天亮前归还。",
            None,
            "2026-01-01T00:03:00Z",
        );
        let n4 = make_story_node(
            "node_4",
            Some("node_3"),
            Some("下楼倒水"),
            "雨点敲打窗棂，角色A暂时离开书房。",
            None,
            "2026-01-01T00:04:00Z",
        );
        let n5 = make_story_node(
            "node_5",
            Some("node_4"),
            Some("请角色B进屋喝茶"),
            "角色B端来两杯热红茶，在桌旁落座。",
            None,
            "2026-01-01T00:05:00Z",
        );
        sess.story_nodes.extend([n2, n3, n4, n5]);
        sess.active_leaf_id = Some("node_5".into());

        sess.compaction = TheaterCompactionSettings {
            history_rag_enabled: true,
            ..Default::default()
        };
        // Include both a safe public sentence AND a secret sentence mentioning "书桌暗格"
        // in the chronicle to verify unified chronicle visibility gating under RestrictedPresent.
        sess.chronicles.push(TheaterChronicleEntry {
            id: "chr_1_3".into(),
            title: "初入书房".into(),
            tier: "small".into(),
            start_chapter: 1,
            end_chapter: 3,
            covered_node_ids: vec![root_id.clone(), "node_2".into(), "node_3".into()],
            content: "旅人与角色A曾于二楼书房交谈。旅人秘密将银怀表藏于书桌暗格。".into(),
            hide_covered_turns: true,
            enabled: true,
            created_at: "2026-01-01T00:03:30Z".into(),
        });

        let turn3_state = make_silver_watch_turn3_state();
        let mut turn5_state = turn3_state.clone();
        let switch_to_b = parse_universal_state_patch(
            r#"{
                "scene": {
                    "timeLabel": "深夜 23:00",
                    "addEvents": [{
                        "id": "evt_turn5_tea",
                        "timeLabel": "深夜 23:00",
                        "locationName": "二楼书房",
                        "summary": "角色B端来热红茶与旅人闲聊",
                        "participants": ["旅人", "角色B"]
                    }]
                },
                "characters": [
                    { "id": "char_a", "name": "角色A", "present": false, "locationName": "一楼走廊" },
                    { "id": "char_b", "name": "角色B", "present": true, "locationName": "二楼书房" }
                ]
            }"#,
        )
        .unwrap();
        apply_universal_state_patch_with_node(&mut turn5_state, &switch_to_b, 500, Some("node_5"));
        sess.set_branch_universal_state("node_3", turn3_state);
        sess.set_branch_universal_state("node_5", turn5_state);
        sess.universal_status_config = Some(TheaterUniversalStatusConfig {
            enabled: true,
            update_mode: TheaterUniversalStatusUpdateMode::Manual,
            inject_d2_projection: true,
            perspective_mode: TheaterNarrativePerspectiveMode::RestrictedPresent,
            ..Default::default()
        });

        sess.memory_table_enabled = true;
        sess.memory_table_update_mode = TheaterMemoryTableUpdateMode::Manual;
        if let Some(n5) = sess.story_nodes.iter_mut().find(|n| n.id == "node_5") {
            n5.memory_tables = Some(make_silver_watch_memory_tables());
        }

        // Seed constant & pinned offstage dossier for 角色A + present dossier for 角色B.
        let mut persona_state = TheaterBranchPersonaState::default();
        persona_state.entries.push(TheaterPersonaDossierEntry {
            id: "dossier_offstage_a".into(),
            task_id: "ontology_npc::角色a".into(),
            output_key: "角色A".into(),
            title: "角色A".into(),
            content: "【本质之是】谨慎守密。\n【在世诠释】知晓银怀表藏于书桌暗格。\n【向未来生成】趁夜色再去书桌暗格取回银怀表。".into(),
            extra_keys: vec!["角色A".into()],
            group: "pinned".into(),
            enabled: true,
            constant: true,
            depth_override: None,
            order: 78,
            updated_at: 500,
            source_node_id: Some("node_5".into()),
            source_floor: None,
            sanitized_hits: 0,
            ontology_mind: Some(TheaterOntologyMind {
                character_name: "角色A".into(),
                presence: "offstage".into(),
                core_being: "谨慎守密、按时履约".into(),
                situational_lens: "已知银怀表藏于书桌暗格，待天亮前交接".into(),
                being_for_others: "在外人面前装作已回房休息".into(),
                becoming: "准备趁夜深再去书桌暗格取回银怀表".into(),
            }),
        });
        persona_state.entries.push(TheaterPersonaDossierEntry {
            id: "dossier_present_b".into(),
            task_id: "ontology_npc::角色b".into(),
            output_key: "角色B".into(),
            title: "角色B".into(),
            content: "【本质之是】温和细心的旅店夜班值守者。\n【向未来生成】留心雨夜来客并确认旅店门窗插销。".into(),
            extra_keys: vec!["角色B".into()],
            group: "active".into(),
            enabled: true,
            constant: true,
            depth_override: None,
            order: 79,
            updated_at: 500,
            source_node_id: Some("node_5".into()),
            source_floor: None,
            sanitized_hits: 0,
            ontology_mind: Some(TheaterOntologyMind {
                character_name: "角色B".into(),
                presence: "present".into(),
                core_being: "温和细心的旅店夜班值守者".into(),
                situational_lens: "只知今晚细雨绵绵，不知书房曾有过秘密托付".into(),
                being_for_others: "以热红茶招待旅人，言语从容自然".into(),
                becoming: "留心雨夜来客并确认旅店门窗插销".into(),
            }),
        });
        sess.set_branch_persona_state("node_5", persona_state);
        sess.persona_analyzer_enabled = consciousness_enabled;
        let mut pcfg = living_mind_lite_persona_analyzer_config();
        for t in &mut pcfg.tasks {
            t.manual_only = true;
        }
        sess.persona_analyzer_config = Some(pcfg);
        sess
    };

    let user_probe = "我低头喝了口茶。";
    let secret_spot = "书桌暗格";
    let secret_plan = "去书桌暗格取回银怀表";
    let present_b_cue = "留心雨夜来客并确认旅店门窗插销";

    // 1. Disabled consciousness control: contains neither "书桌暗格" nor A's offstage plan.
    let sess_disabled = build_silver_watch_session("T03 Disabled Control", false);
    let sid_disabled = sess_disabled.id.clone();
    replace_seeded_session(&mgr, sess_disabled);

    let trace_disabled = mgr
        .preview_prompt(&sid_disabled, user_probe, &config, local_e5.clone(), &repo)
        .await
        .expect("disabled preview succeeds");
    let preview_disabled_text = flatten_trace_messages(&trace_disabled);
    assert!(!preview_disabled_text.contains(secret_spot));
    assert!(!preview_disabled_text.contains(secret_plan));

    mgr.send_turn(
        &sid_disabled,
        user_probe,
        &config,
        local_e5.clone(),
        &repo,
        &bus,
    )
    .await
    .expect("disabled control send_turn succeeds");
    let req_disabled_wire = flatten_request_messages(&server.captured()[0]);
    assert!(
        !req_disabled_wire.contains(secret_spot) && !req_disabled_wire.contains(secret_plan),
        "disabled consciousness control must contain neither hiding spot nor A's offstage plan, got:\n{req_disabled_wire}"
    );

    // 2. Enabled consciousness under RestrictedPresent across preview, prepare, send, and continue.
    let sess_enabled = build_silver_watch_session("T03 Enabled Restricted", true);
    let sid_enabled = sess_enabled.id.clone();
    replace_seeded_session(&mgr, sess_enabled);

    // 2a. preview_prompt
    let trace_restricted = mgr
        .preview_prompt(&sid_enabled, user_probe, &config, local_e5.clone(), &repo)
        .await
        .expect("restricted preview succeeds");
    let preview_restricted_text = flatten_trace_messages(&trace_restricted);
    assert!(
        !preview_restricted_text.contains(secret_spot)
            && !preview_restricted_text.contains(secret_plan),
        "preview_prompt under RestrictedPresent MUST NOT leak offstage constant/pinned dossier:\n{preview_restricted_text}"
    );
    assert!(
        preview_restricted_text.contains(present_b_cue),
        "preview_prompt under RestrictedPresent MUST preserve present actor B's cue:\n{preview_restricted_text}"
    );

    // 2b. prepare_turn_request (normal)
    let prep_restricted = mgr
        .prepare_turn_request(
            &sid_enabled,
            "normal",
            user_probe,
            None,
            None,
            None,
            &config,
            local_e5.clone(),
            &repo,
        )
        .await
        .expect("restricted prepare_turn succeeds");
    let prep_restricted_wire = flatten_request_messages(&prep_restricted["request"]);
    assert!(
        !prep_restricted_wire.contains(secret_spot)
            && !prep_restricted_wire.contains(secret_plan),
        "prepare_turn under RestrictedPresent MUST NOT leak offstage dossier:\n{prep_restricted_wire}"
    );
    assert!(
        prep_restricted_wire.contains(present_b_cue),
        "prepare_turn under RestrictedPresent MUST preserve present actor B's cue"
    );

    // 2c. send_turn (loopback capture #1)
    mgr.send_turn(
        &sid_enabled,
        user_probe,
        &config,
        local_e5.clone(),
        &repo,
        &bus,
    )
    .await
    .expect("restricted send_turn succeeds");
    let req_restricted_wire = flatten_request_messages(&server.captured()[1]);
    assert!(
        !req_restricted_wire.contains(secret_spot),
        "RestrictedPresent send_turn MUST NOT leak '书桌暗格', got:\n{req_restricted_wire}"
    );
    assert!(
        !req_restricted_wire.contains(secret_plan),
        "RestrictedPresent send_turn MUST NOT leak A's offstage plan, got:\n{req_restricted_wire}"
    );
    assert!(
        req_restricted_wire.contains(present_b_cue),
        "RestrictedPresent send_turn MUST preserve present actor B's cue, got:\n{req_restricted_wire}"
    );

    // 2d. continue_node on node_5 (loopback capture #2)
    mgr.continue_node(
        &sid_enabled,
        "node_5",
        &config,
        local_e5.clone(),
        &repo,
        &bus,
    )
    .await
    .expect("restricted continue_node succeeds");
    let req_continue_wire = flatten_request_messages(&server.captured()[2]);
    assert!(
        !req_continue_wire.contains(secret_spot) && !req_continue_wire.contains(secret_plan),
        "RestrictedPresent continue_node MUST NOT leak offstage dossier:\n{req_continue_wire}"
    );
    assert!(
        req_continue_wire.contains(present_b_cue),
        "RestrictedPresent continue_node MUST preserve present actor B's cue"
    );

    // 2e. Stale prepare_token invalidation across perspective mode switch (Omniscient -> RestrictedPresent):
    // Prepare under Omniscient (captures A's secret in prepared messages), then switch back to
    // RestrictedPresent and send with the stale token + stale messages -> must invalidate & re-assemble cleanly!
    {
        let mut s = mgr.get_session(&sid_enabled).unwrap();
        s.active_leaf_id = Some("node_5".into());
        if let Some(ref mut cfg) = s.universal_status_config {
            cfg.perspective_mode = TheaterNarrativePerspectiveMode::Omniscient;
        }
        replace_seeded_session(&mgr, s);
    }
    let stale_omni_prep = mgr
        .prepare_turn_request(
            &sid_enabled,
            "normal",
            user_probe,
            Some(Some("node_5")),
            None,
            None,
            &config,
            local_e5.clone(),
            &repo,
        )
        .await
        .expect("omniscient prepare succeeds");
    let stale_omni_wire = flatten_request_messages(&stale_omni_prep["request"]);
    assert!(
        stale_omni_wire.contains(secret_plan),
        "sanity: Omniscient prepared request contains A's dossier before switch"
    );
    let stale_token = stale_omni_prep["prepareToken"]
        .as_str()
        .unwrap()
        .to_string();
    let stale_msgs = stale_omni_prep["request"]["messages"]
        .as_array()
        .cloned()
        .unwrap();

    {
        let mut s = mgr.get_session(&sid_enabled).unwrap();
        s.active_leaf_id = Some("node_5".into());
        if let Some(ref mut cfg) = s.universal_status_config {
            cfg.perspective_mode = TheaterNarrativePerspectiveMode::RestrictedPresent;
        }
        replace_seeded_session(&mgr, s);
    }
    mgr.send_turn_with_override(
        &sid_enabled,
        user_probe,
        Some(Some("node_5")),
        None,
        Some(TheaterPreparedRequestOverride {
            messages: Some(stale_msgs),
            prepare_token: Some(stale_token),
            ..Default::default()
        }),
        &config,
        local_e5.clone(),
        &repo,
        &bus,
    )
    .await
    .expect("send with stale token falls back to fresh RestrictedPresent assembly");
    let req_after_stale_wire = flatten_request_messages(&server.captured()[3]);
    assert!(
        !req_after_stale_wire.contains(secret_spot)
            && !req_after_stale_wire.contains(secret_plan),
        "switching perspective mode MUST invalidate stale prepare_token & its messages:\n{req_after_stale_wire}"
    );
    assert!(req_after_stale_wire.contains(present_b_cue));

    // 3. Positive control 1 (Omniscient mode): turning off RestrictedPresent DOES allow A's dossier through.
    {
        let mut s = mgr.get_session(&sid_enabled).unwrap();
        s.active_leaf_id = Some("node_5".into());
        if let Some(ref mut cfg) = s.universal_status_config {
            cfg.perspective_mode = TheaterNarrativePerspectiveMode::Omniscient;
        }
        replace_seeded_session(&mgr, s);
    }
    mgr.send_turn(
        &sid_enabled,
        user_probe,
        &config,
        local_e5.clone(),
        &repo,
        &bus,
    )
    .await
    .expect("omniscient positive control succeeds");
    let req_omni_wire = flatten_request_messages(&server.captured()[4]);
    assert!(
        req_omni_wire.contains(secret_spot) && req_omni_wire.contains(secret_plan),
        "Omniscient positive control MUST include A's dossier, got:\n{req_omni_wire}"
    );

    // 4. Positive control 2 (A returns onstage under RestrictedPresent): A's dossier IS included.
    {
        let mut s = mgr.get_session(&sid_enabled).unwrap();
        s.active_leaf_id = Some("node_5".into());
        if let Some(ref mut cfg) = s.universal_status_config {
            cfg.perspective_mode = TheaterNarrativePerspectiveMode::RestrictedPresent;
        }
        let mut st = s.resolve_branch_universal_state(Some("node_5"));
        let a_returns = parse_universal_state_patch(
            r#"{
                "characters": [
                    { "id": "char_a", "name": "角色A", "present": true, "locationName": "二楼书房" },
                    { "id": "char_b", "name": "角色B", "present": true, "locationName": "二楼书房" }
                ]
            }"#,
        )
        .unwrap();
        apply_universal_state_patch_with_node(&mut st, &a_returns, 600, Some("node_5"));
        s.set_branch_universal_state("node_5", st);
        replace_seeded_session(&mgr, s);
    }
    mgr.send_turn(&sid_enabled, user_probe, &config, local_e5, &repo, &bus)
        .await
        .expect("A-returns onstage positive control succeeds");
    let req_a_returned_wire = flatten_request_messages(&server.captured()[5]);
    assert!(
        req_a_returned_wire.contains(secret_spot) && req_a_returned_wire.contains(secret_plan),
        "RestrictedPresent positive control when A returns onstage MUST include A's dossier, got:\n{req_a_returned_wire}"
    );
    assert!(
        req_a_returned_wire.contains(present_b_cue),
        "B's present-actor cue must remain intact when both A and B are onstage"
    );
}

#[test]
fn consciousness_a1_t06_no_forced_detachment_or_affection_decay() {
    use elaina_core::domain::stage::{
        living_mind_deep_persona_analyzer_config, living_mind_lite_persona_analyzer_config,
        resolve_effective_discipline_note,
    };

    let configs = [
        ("universal", default_universal_persona_analyzer_config()),
        ("living_mind_lite", living_mind_lite_persona_analyzer_config()),
        ("living_mind_deep", living_mind_deep_persona_analyzer_config()),
    ];

    // None of the built-in templates or discipline notes may enforce universal detachment,
    // calmness, or automatic affection decay on rejection.
    let forbidden_normalization_phrases = [
        "兴致如何真实衰减",
        "动机衰减",
        "耐心电量",
        "耐心底线",
        "日常互动保持松弛自然",
        "日常克制不硬造冲突",
        "拒绝客服式迎合",
        "反对无条件顺从",
        "自动衰减",
        "必须抽离",
        "好感必然下降",
    ];

    for (name, cfg) in &configs {
        let mut corpus = String::new();
        if let Some(note) = resolve_effective_discipline_note(cfg) {
            corpus.push_str(&note);
            corpus.push('\n');
        }
        for task in &cfg.tasks {
            corpus.push_str(&task.prompt_template);
            corpus.push('\n');
        }

        for phrase in forbidden_normalization_phrases {
            assert!(
                !corpus.contains(phrase),
                "built-in template `{name}` must NOT force normalization phrase `{phrase}`:\n{corpus}"
            );
        }

        // All built-in templates must keep knowledge-boundary discipline and player-exclusion / agency guards.
        assert!(
            corpus.contains("盲区"),
            "built-in template `{name}` must retain knowledge-boundary discipline"
        );
        assert!(
            corpus.contains("{{user}}"),
            "built-in template `{name}` must retain explicit player reference/agency guard"
        );
    }

    for (name, cfg) in [
        ("living_mind_lite", living_mind_lite_persona_analyzer_config()),
        ("living_mind_deep", living_mind_deep_persona_analyzer_config()),
    ] {
        let note = resolve_effective_discipline_note(&cfg)
            .expect("living_mind templates must provide an effective discipline note");
        assert!(
            note.contains("知情盲区"),
            "{name} discipline note must keep knowledge-boundary discipline: {note}"
        );
        assert!(
            note.contains("绝不替{{user}}"),
            "{name} discipline note must keep player agency guard: {note}"
        );
    }
}

// ── Increment B + C Living Mind Four End-to-End Regressions (T04, T05, T07, T08, T10) ──

#[tokio::test]
async fn consciousness_bc_t04_t05_four_part_epistemic_and_unconscious_isolation() {
    use elaina_core::domain::stage::{
        living_mind_four_persona_analyzer_config, validate_and_apply_analyzer_delta,
        TheaterAwarenessLevel, TheaterMindActorRef, TheaterMindAwarenessKind, TheaterMindAxis,
        TheaterMindDelta, TheaterMindDeltaOp, TheaterMindEvidenceRef, TheaterMindHistoryPage,
        TheaterMindJournal, TheaterMindStabilityKind, TheaterOntologyMind,
        DEFAULT_LIVING_MIND_CUE_MAX_CHARS, THEATER_MIND_JOURNAL_SCHEMA_VERSION,
    };
    use elaina_core::interface::command::{AppCommand, CommandKind};
    use elaina_core::interface::new_protocol_id;
    use elaina_core::runtime::AppRuntime;

    let ws = TempWorkspaceGuard::new("consciousness_bc_t04_t05");
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let (bus, _rx) = EventBus::new(256);

    let server = LoopbackSseServer::start(vec![vec![
        SseStep::Content("林管家垂目应道，门房登记已核对完毕，账册将于申时前奉上。".into()),
        SseStep::Usage(json!({ "prompt_tokens": 1100, "completion_tokens": 28 })),
        SseStep::Done,
    ]])
    .await;
    let config = make_loopback_config(server.addr);

    let runtime = AppRuntime::new_with_root(
        config.clone(),
        repo.clone(),
        bus.clone(),
        Arc::new(elaina_core::infra::vfs::VfsMount::new()),
        &ws.root,
    );
    let mgr = runtime.theater();

    let card = mgr
        .save_authored_card(
            make_card("card_bc_t04_t05", "林管家", "清晨的廊下薄雾未散。", Vec::new()),
            None,
        )
        .expect("save card");

    let mut sess = mgr
        .create_session(&card.id, Some("BC T04 T05 Session".into()), None)
        .expect("create session");
    sess.ensure_story_tree();
    let root_id = sess.story_nodes[0].id.clone();

    let n1 = make_story_node(
        "n1",
        Some(&root_id),
        Some("清晨核对府中来信"),
        "林管家在餐桌旁习惯性先拆阅了清晨送达的来信。",
        None,
        "2026-01-01T01:00:00Z",
    );
    let n2 = make_story_node(
        "n2",
        Some("n1"),
        Some("询问信使行踪"),
        "旁人传话称信使因暴雨改道明日才到。",
        None,
        "2026-01-01T02:00:00Z",
    );
    let n5 = make_story_node(
        "n5",
        Some("n2"),
        Some("查验门房登记簿"),
        "门房登记簿上赫然写着信使已于寅时抵港。",
        None,
        "2026-01-01T05:00:00Z",
    );
    sess.story_nodes.extend([n1, n2, n5]);
    sess.active_leaf_id = Some("n5".into());

    let p1 = vec![root_id.clone(), "n1".into()];
    let p2 = vec![root_id.clone(), "n1".into(), "n2".into()];
    let p5 = vec![root_id.clone(), "n1".into(), "n2".into(), "n5".into()];

    let mut journal = TheaterMindJournal {
        schema_version: THEATER_MIND_JOURNAL_SCHEMA_VERSION,
        actors: vec![TheaterMindActorRef {
            actor_id: "actor_steward".into(),
            author_entity_id: None,
            canonical_name: "林管家".into(),
            aliases: vec![],
            source: "card".into(),
            first_seen_node_id: Some("n1".into()),
        }],
        evidence: vec![
            TheaterMindEvidenceRef {
                id: "ev_n1".into(),
                kind: "scene".into(),
                source_id: "node:n1".into(),
                source_revision: "1".into(),
                node_id: Some("n1".into()),
                scope: "scene".into(),
                owner: "actor_steward".into(),
                excerpt: "餐桌旁习惯性先拆阅府中来信。".into(),
                invalidated: false,
            },
            TheaterMindEvidenceRef {
                id: "ev_n2".into(),
                kind: "scene".into(),
                source_id: "node:n2".into(),
                source_revision: "1".into(),
                node_id: Some("n2".into()),
                scope: "scene".into(),
                owner: "actor_steward".into(),
                excerpt: "旁人传话称信使暴雨改道。".into(),
                invalidated: false,
            },
            TheaterMindEvidenceRef {
                id: "ev_n5".into(),
                kind: "scene".into(),
                source_id: "node:n5".into(),
                source_revision: "1".into(),
                node_id: Some("n5".into()),
                scope: "scene".into(),
                owner: "actor_steward".into(),
                excerpt: "门房登记簿记明信使寅时抵港。".into(),
                invalidated: false,
            },
        ],
        ..Default::default()
    };

    let unconscious_text = "UNCONSCIOUS_HYPOTHESIS_暗中畏惧失权才借拆信维持控制感";
    let unaware_secret = "UNAWARE_SECRET_银怀表藏于东厢暗格";

    assert_eq!(
        validate_and_apply_analyzer_delta(
            &mut journal,
            &p1,
            "n1",
            None,
            &["旅人"],
            TheaterMindDelta {
                id: "d_n1".into(),
                node_id: "n1".into(),
                actor_id: "actor_steward".into(),
                base_revision: 0,
                revision: 0,
                ops: vec![
                    TheaterMindDeltaOp::RecordObservation {
                        claim_id: "c_habit_mail".into(),
                        axis: TheaterMindAxis::Field,
                        target_id: None,
                        conditions: Some("清晨来信送达时".into()),
                        text: "习惯性先拆阅府中来信再呈报".into(),
                        basis: "scene_observation".into(),
                        evidence_ids: vec!["ev_n1".into()],
                        stability: TheaterMindStabilityKind::Habitual,
                        resistance_factors: vec!["十年管家职责惯性".into()],
                    },
                    TheaterMindDeltaOp::RecordBelief {
                        belief_id: "b_deadline".into(),
                        fact_ref: "fact:ledger_deadline".into(),
                        level: TheaterAwarenessLevel::Known,
                        believed_detail: "账册须于申时前核验移交".into(),
                        open_question: None,
                        source: "direct_order".into(),
                        evidence_ids: vec!["ev_n1".into()],
                        supersedes_belief_id: None,
                    },
                    TheaterMindDeltaOp::RecordBelief {
                        belief_id: "b_unaware_watch".into(),
                        fact_ref: "fact:hidden_watch".into(),
                        level: TheaterAwarenessLevel::Unaware,
                        believed_detail: unaware_secret.into(),
                        open_question: None,
                        source: "none".into(),
                        evidence_ids: vec![],
                        supersedes_belief_id: None,
                    },
                    TheaterMindDeltaOp::ProposeInterpretation {
                        interpretation_id: "interp_unconscious_1".into(),
                        hypothesis: unconscious_text.into(),
                        alternatives: vec!["纯粹十年形成的职业肌肉记忆".into()],
                        support_evidence_ids: vec!["ev_n1".into()],
                        counter_evidence_ids: vec![],
                        awareness: TheaterMindAwarenessKind::ImplicitHypothesis,
                        director_only: true,
                    },
                ],
                request_id: "req_t04_n1".into(),
                origin: "analyzer".into(),
                source_fingerprint: None,
                created_at: 100,
            }
        ),
        Ok(true)
    );

    assert_eq!(
        validate_and_apply_analyzer_delta(
            &mut journal,
            &p2,
            "n2",
            None,
            &["旅人"],
            TheaterMindDelta {
                id: "d_n2".into(),
                node_id: "n2".into(),
                actor_id: "actor_steward".into(),
                base_revision: 1,
                revision: 0,
                ops: vec![TheaterMindDeltaOp::RecordBelief {
                    belief_id: "b_messenger_misled".into(),
                    fact_ref: "fact:messenger_arrival".into(),
                    level: TheaterAwarenessLevel::Misled,
                    believed_detail: "信使因暴雨改道明日才到".into(),
                    open_question: None,
                    source: "testimony:B".into(),
                    evidence_ids: vec!["ev_n2".into()],
                    supersedes_belief_id: None,
                }],
                request_id: "req_t04_n2".into(),
                origin: "analyzer".into(),
                source_fingerprint: None,
                created_at: 200,
            }
        ),
        Ok(true)
    );

    assert_eq!(
        validate_and_apply_analyzer_delta(
            &mut journal,
            &p5,
            "n5",
            None,
            &["旅人"],
            TheaterMindDelta {
                id: "d_n5".into(),
                node_id: "n5".into(),
                actor_id: "actor_steward".into(),
                base_revision: 2,
                revision: 0,
                ops: vec![TheaterMindDeltaOp::RecordBelief {
                    belief_id: "b_messenger_corrected".into(),
                    fact_ref: "fact:messenger_arrival".into(),
                    level: TheaterAwarenessLevel::Known,
                    believed_detail: "门房登记证实信使已于寅时抵港".into(),
                    open_question: None,
                    source: "ledger:gatehouse".into(),
                    evidence_ids: vec!["ev_n5".into()],
                    supersedes_belief_id: Some("b_messenger_misled".into()),
                }],
                request_id: "req_t04_n5".into(),
                origin: "analyzer".into(),
                source_fingerprint: None,
                created_at: 500,
            }
        ),
        Ok(true)
    );

    sess.mind_journal = Some(journal);
    sess.persona_analyzer_enabled = true;
    let mut four_cfg = living_mind_four_persona_analyzer_config();
    for t in &mut four_cfg.tasks {
        t.manual_only = true;
    }
    sess.persona_analyzer_config = Some(four_cfg);

    // Seed a legacy dossier for the exact same actor to verify NO dual-generation projection!
    let mut legacy_state = TheaterBranchPersonaState::default();
    legacy_state.entries.push(TheaterPersonaDossierEntry {
        id: "legacy_steward".into(),
        task_id: "ontology_npc::林管家".into(),
        output_key: "林管家".into(),
        title: "林管家".into(),
        content: "LEGACY_DUPLICATE_DOSSIER_MARKER".into(),
        extra_keys: vec![],
        group: "active".into(),
        enabled: true,
        constant: true,
        depth_override: None,
        order: 78,
        updated_at: 50,
        source_node_id: Some("n5".into()),
        source_floor: None,
        sanitized_hits: 0,
        ontology_mind: Some(TheaterOntologyMind {
            character_name: "林管家".into(),
            presence: "present".into(),
            core_being: "LEGACY_DUPLICATE_DOSSIER_MARKER".into(),
            situational_lens: String::new(),
            being_for_others: String::new(),
            becoming: String::new(),
        }),
    });
    sess.set_branch_persona_state("n5", legacy_state);

    let sid = sess.id.clone();
    replace_seeded_session(&mgr, sess);
    disable_background_sidecars(&mgr, &sid);

    // 1. Send foreground turn -> inspect exact loopback request wire payload!
    mgr.send_turn(
        &sid,
        "我端起热茶，询问申时账册与信使的最新消息。",
        &config,
        local_e5,
        &repo,
        &bus,
    )
    .await
    .expect("send_turn succeeds");

    let captured = server.captured();
    assert_eq!(captured.len(), 1);
    let wire_text = flatten_request_messages(&captured[0]);

    // Extract the projected `[角色意识 · 林管家]` cue block and verify <= DEFAULT_LIVING_MIND_CUE_MAX_CHARS Unicode chars.
    let cue_msg = captured[0]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|m| m.get("content").and_then(Value::as_str))
        .find(|c| c.contains("[角色意识 · 林管家]"))
        .expect("wire prompt must contain projected [角色意识 · 林管家] cue");
    let cue_only = cue_msg
        .split_once("[角色意识 · 林管家]")
        .map(|(_, tail)| format!("[角色意识 · 林管家]{tail}"))
        .unwrap_or_else(|| cue_msg.to_string());
    assert!(
        cue_only.chars().count() <= DEFAULT_LIVING_MIND_CUE_MAX_CHARS,
        "projected cue must stay <= {DEFAULT_LIVING_MIND_CUE_MAX_CHARS} chars, got {}",
        cue_only.chars().count()
    );
    assert!(wire_text.contains("账册须于申时前核验移交"));
    assert!(wire_text.contains("门房登记证实信使已于寅时抵港"));
    assert!(wire_text.contains("习惯性先拆阅府中来信再呈报"));
    assert!(
        !wire_text.contains(unconscious_text),
        "ImplicitHypothesis MUST NEVER leak into prose prompt:\n{wire_text}"
    );
    assert!(
        !wire_text.contains(unaware_secret),
        "Unaware unknown-unknown secret MUST NEVER leak into prose prompt:\n{wire_text}"
    );
    assert!(
        !wire_text.contains("LEGACY_DUPLICATE_DOSSIER_MARKER"),
        "legacy dossier MUST NOT duplicate mind_journal projection for same actor"
    );

    // 2. Director Mode IPC (`settings_read` scope `theater_get_mind_history`): returns ImplicitHypothesis!
    let read_dir_cmd = AppCommand::new(
        new_protocol_id("cmd_mind_dir"),
        "ui.frontend",
        "runtime.elaina",
        CommandKind::SettingsRead,
    )
    .with_payload(json!({
        "scope": "theater_get_mind_history",
        "sessionId": sid,
        "leafId": "n5",
        "actorId": "actor_steward",
        "directorMode": true,
    }));
    let dir_res = runtime.dispatch(read_dir_cmd).await.expect("director read");
    assert!(dir_res.ok, "director read error: {:?}", dir_res.error);
    let dir_page: TheaterMindHistoryPage =
        serde_json::from_value(dir_res.payload).expect("deserialize director history page");
    assert!(dir_page.director_mode);
    let dir_view = dir_page.actor_view.expect("director actor_view");
    assert_eq!(dir_view.interpretations.len(), 1);
    assert_eq!(dir_view.interpretations[0].hypothesis, unconscious_text);
    assert!(dir_view.interpretations[0].director_only);
    let old_b = dir_view
        .beliefs
        .iter()
        .find(|b| b.id == "b_messenger_misled")
        .expect("misled belief in history");
    assert_eq!(old_b.superseded_by.as_deref(), Some("b_messenger_corrected"));

    // 3. Player Mode IPC (`settings_read` `directorMode: false`): hides ImplicitHypothesis!
    let read_player_cmd = AppCommand::new(
        new_protocol_id("cmd_mind_player"),
        "ui.frontend",
        "runtime.elaina",
        CommandKind::SettingsRead,
    )
    .with_payload(json!({
        "scope": "theater_get_mind_history",
        "sessionId": sid,
        "leafId": "n5",
        "actorId": "actor_steward",
        "directorMode": false,
    }));
    let player_res = runtime.dispatch(read_player_cmd).await.expect("player read");
    assert!(player_res.ok, "player read error: {:?}", player_res.error);
    let player_json = serde_json::to_string(&player_res.payload).unwrap();
    assert!(
        !player_json.contains(unconscious_text),
        "directorMode=false MUST omit ImplicitHypothesis from IPC response: {player_json}"
    );
    let player_page: TheaterMindHistoryPage =
        serde_json::from_value(player_res.payload).expect("deserialize player history page");
    assert!(!player_page.director_mode);
    assert!(player_page
        .actor_view
        .expect("player actor_view")
        .interpretations
        .is_empty());

    // 4. `settings_write` fallback (`action: "theater_get_mind_history"`, directorMode omitted -> false).
    let write_fallback_cmd = AppCommand::new(
        new_protocol_id("cmd_mind_fallback"),
        "ui.frontend",
        "runtime.elaina",
        CommandKind::SettingsWrite,
    )
    .with_payload(json!({
        "action": "theater_get_mind_history",
        "session_id": sid,
        "leaf_id": "n5",
        "actor_id": "actor_steward",
    }));
    let fb_res = runtime
        .dispatch(write_fallback_cmd)
        .await
        .expect("settings_write fallback read");
    assert!(fb_res.ok, "fallback read error: {:?}", fb_res.error);
    let fb_json = serde_json::to_string(&fb_res.payload).unwrap();
    assert!(!fb_json.contains(unconscious_text));
    assert_eq!(fb_res.payload["directorMode"].as_bool(), Some(false));
}

#[tokio::test]
async fn consciousness_bc_t07_three_timestamp_event_review_branch_and_withdraw() {
    use elaina_core::domain::stage::{
        living_mind_four_persona_analyzer_config, validate_and_apply_analyzer_delta,
        TheaterMindActorRef, TheaterMindAxis, TheaterMindDelta, TheaterMindDeltaOp,
        TheaterMindEventStatus, TheaterMindEvidenceRef, TheaterMindHistoryPage, TheaterMindJournal,
        TheaterMindReviewResult, TheaterMindStabilityKind, THEATER_MIND_JOURNAL_SCHEMA_VERSION,
    };
    use elaina_core::interface::command::{AppCommand, CommandKind};
    use elaina_core::interface::new_protocol_id;
    use elaina_core::runtime::AppRuntime;

    let ws = TempWorkspaceGuard::new("consciousness_bc_t07");
    let repo = make_in_memory_repo();
    let (bus, _rx) = EventBus::new(256);

    // 1 loopback sidecar call at n89 proposing MindEvent + attempting unauthorized confirm in another actor batch.
    let propose_json = json!({
        "schemaVersion": 1,
        "actors": [{
            "actorId": "actor_lin",
            "baseRevision": 2,
            "ops": [{
                "op": "proposeEvent",
                "eventId": "evt_betrayal",
                "originNodeIds": ["n7", "n51"],
                "recognizedAtNodeId": "n89",
                "beforeClaims": ["c_trust_elder"],
                "afterClaims": ["不再轻信旧管家的口头担保"],
                "retainedClaims": ["c_protect_house"],
                "reinterpretsEvidenceIds": ["ev_7", "ev_51"],
                "failingAssumption": "旧管家绝不会为了私利篡改宗族账簿",
                "distinguishingChoice": "当众撤回旧管家印鉴权限而非口头敷衍"
            }]
        }]
    })
    .to_string();

    let server = LoopbackSseServer::start(vec![vec![
        SseStep::Content(propose_json),
        SseStep::Done,
    ]])
    .await;
    let config = make_loopback_config(server.addr);

    let runtime = AppRuntime::new_with_root(
        config.clone(),
        repo,
        bus.clone(),
        Arc::new(elaina_core::infra::vfs::VfsMount::new()),
        &ws.root,
    );
    let mgr = runtime.theater();

    let card = mgr
        .save_authored_card(
            make_card("card_bc_t07", "林清", "宗族老宅的石阶覆满薄霜。", Vec::new()),
            None,
        )
        .expect("save card");

    let mut sess = mgr
        .create_session(&card.id, Some("BC T07 Event Review".into()), None)
        .expect("create session");
    sess.ensure_story_tree();
    let root_id = sess.story_nodes[0].id.clone();

    let n7_prose = "雨夜递出旧账簿却未解释缺页。";
    let n89_prose = "在祠堂对质时终于拼出印章真相。";
    let n92_prose = "晨光落下，林清将新印鉴锁入紫檀木匣。";

    let nodes = vec![
        make_story_node("n7", Some(&root_id), Some("核查旧账"), n7_prose, None, "2026-01-01T00:07:00Z"),
        make_story_node("n51", Some("n7"), Some("比对印章"), "发现缺页印章与旧管家私印吻合。", None, "2026-01-01T00:51:00Z"),
        make_story_node("n88", Some("n51"), Some("夜访祠堂"), "祠堂灯火摇曳。", None, "2026-01-01T01:28:00Z"),
        make_story_node("n88_fork", Some("n88"), Some("选择沉默离开"), "林清转身走入雨幕，未与任何人对质。", None, "2026-01-01T01:28:30Z"),
        make_story_node("n89", Some("n88"), Some("当面质问"), n89_prose, None, "2026-01-01T01:29:00Z"),
        make_story_node("n92", Some("n89"), Some("收回印鉴"), n92_prose, None, "2026-01-01T01:32:00Z"),
    ];
    sess.story_nodes.extend(nodes);
    sess.active_leaf_id = Some("n89".into());

    let p7 = vec![root_id.clone(), "n7".into()];
    let p51 = vec![root_id.clone(), "n7".into(), "n51".into()];

    let mut journal = TheaterMindJournal {
        schema_version: THEATER_MIND_JOURNAL_SCHEMA_VERSION,
        actors: vec![TheaterMindActorRef {
            actor_id: "actor_lin".into(),
            author_entity_id: None,
            canonical_name: "林清".into(),
            aliases: vec![],
            source: "card".into(),
            first_seen_node_id: Some("n7".into()),
        }],
        evidence: vec![
            TheaterMindEvidenceRef {
                id: "ev_7".into(),
                kind: "scene".into(),
                source_id: "node:n7".into(),
                source_revision: "1".into(),
                node_id: Some("n7".into()),
                scope: "scene".into(),
                owner: "actor_lin".into(),
                excerpt: n7_prose.into(),
                invalidated: false,
            },
            TheaterMindEvidenceRef {
                id: "ev_51".into(),
                kind: "scene".into(),
                source_id: "node:n51".into(),
                source_revision: "1".into(),
                node_id: Some("n51".into()),
                scope: "scene".into(),
                owner: "actor_lin".into(),
                excerpt: "发现缺页印章与旧管家私印吻合。".into(),
                invalidated: false,
            },
        ],
        ..Default::default()
    };

    assert_eq!(
        validate_and_apply_analyzer_delta(
            &mut journal,
            &p7,
            "n7",
            None,
            &[],
            TheaterMindDelta {
                id: "d7".into(),
                node_id: "n7".into(),
                actor_id: "actor_lin".into(),
                base_revision: 0,
                revision: 0,
                ops: vec![
                    TheaterMindDeltaOp::RecordObservation {
                        claim_id: "c_trust_elder".into(),
                        axis: TheaterMindAxis::Ontology,
                        target_id: None,
                        conditions: None,
                        text: "坚信旧管家绝不会背叛宗族".into(),
                        basis: "card_baseline".into(),
                        evidence_ids: vec!["ev_7".into()],
                        stability: TheaterMindStabilityKind::IdentityBound,
                        resistance_factors: vec!["幼年抚育之恩".into()],
                    },
                    TheaterMindDeltaOp::RecordObservation {
                        claim_id: "c_protect_house".into(),
                        axis: TheaterMindAxis::Teleology,
                        target_id: None,
                        conditions: None,
                        text: "无论代价如何都要守住旧宅".into(),
                        basis: "card_baseline".into(),
                        evidence_ids: vec!["ev_7".into()],
                        stability: TheaterMindStabilityKind::IdentityBound,
                        resistance_factors: vec![],
                    },
                ],
                request_id: "req_t07_7".into(),
                origin: "analyzer".into(),
                source_fingerprint: None,
                created_at: 7,
            }
        ),
        Ok(true)
    );
    assert_eq!(
        validate_and_apply_analyzer_delta(
            &mut journal,
            &p51,
            "n51",
            None,
            &[],
            TheaterMindDelta {
                id: "d51".into(),
                node_id: "n51".into(),
                actor_id: "actor_lin".into(),
                base_revision: 1,
                revision: 0,
                ops: vec![TheaterMindDeltaOp::RecordTension {
                    claim_id: "c_trust_elder".into(),
                    counterexample: "缺页印章与旧管家私印吻合".into(),
                    evidence_ids: vec!["ev_51".into()],
                    resistance_factor: Some("仍试图解释为遭人陷害".into()),
                }],
                request_id: "req_t07_51".into(),
                origin: "analyzer".into(),
                source_fingerprint: None,
                created_at: 51,
            }
        ),
        Ok(true)
    );

    // Negative check: analyzer origin can NEVER auto-confirm a MindEvent!
    let p89 = vec![root_id.clone(), "n7".into(), "n51".into(), "n88".into(), "n89".into()];
    let illegal_auto_confirm = validate_and_apply_analyzer_delta(
        &mut journal,
        &p89,
        "n89",
        None,
        &[],
        TheaterMindDelta {
            id: "d_illegal".into(),
            node_id: "n89".into(),
            actor_id: "actor_lin".into(),
            base_revision: 2,
            revision: 0,
            ops: vec![TheaterMindDeltaOp::DirectorConfirmEvent {
                event_id: "evt_betrayal".into(),
                effective_from_node_id: "n89".into(),
                reason: Some("model attempted auto confirm".into()),
            }],
            request_id: "req_illegal_auto_confirm".into(),
            origin: "analyzer".into(),
            source_fingerprint: None,
            created_at: 89,
        },
    );
    assert!(
        illegal_auto_confirm.is_err(),
        "analyzer origin MUST NEVER be allowed to auto-confirm MindEvent"
    );

    sess.mind_journal = Some(journal);
    sess.persona_analyzer_enabled = true;
    let mut four_cfg = living_mind_four_persona_analyzer_config();
    for t in &mut four_cfg.tasks {
        t.manual_only = true;
    }
    sess.persona_analyzer_config = Some(four_cfg);
    let sid = sess.id.clone();
    replace_seeded_session(&mgr, sess);
    disable_background_sidecars(&mgr, &sid);

    // Run living_mind_four analyzer at active leaf `n89` -> proposes `evt_betrayal` (status=Proposed).
    mgr.run_persona_analyzer(&sid, None, &config, &bus)
        .await
        .expect("living_mind_four proposeEvent run succeeds");
    assert_eq!(server.captured().len(), 1);

    async fn dispatch_history(
        rt: &AppRuntime,
        sid: &str,
        leaf: &str,
    ) -> TheaterMindHistoryPage {
        let cmd = AppCommand::new(
            new_protocol_id("cmd_hist"),
            "ui.frontend",
            "runtime.elaina",
            CommandKind::SettingsRead,
        )
        .with_payload(json!({
            "scope": "theater_get_mind_history",
            "sessionId": sid,
            "leafId": leaf,
            "actorId": "actor_lin",
            "directorMode": true,
        }));
        let res = rt.dispatch(cmd).await.expect("history dispatch");
        assert!(res.ok, "{:?}", res.error);
        serde_json::from_value::<TheaterMindHistoryPage>(res.payload).unwrap()
    }

    let before_confirm = dispatch_history(&runtime, &sid, "n92").await;
    let view_before = before_confirm.actor_view.expect("view before confirm");
    assert_eq!(view_before.revision, 3);
    assert_eq!(view_before.events.len(), 1);
    assert_eq!(view_before.events[0].status, TheaterMindEventStatus::Proposed);
    assert!(view_before
        .claims
        .iter()
        .find(|c| c.id == "c_trust_elder")
        .unwrap()
        .active);

    // 1. Stale expectedRevision (1 != 3) MUST be rejected without mutating journal!
    let stale_cmd = AppCommand::new(
        new_protocol_id("cmd_rev_stale"),
        "ui.frontend",
        "runtime.elaina",
        CommandKind::SettingsWrite,
    )
    .with_payload(json!({
        "action": "theater_review_mind_change",
        "sessionId": sid,
        "leafId": "n92",
        "actorId": "actor_lin",
        "expectedRevision": 1,
        "targetId": "evt_betrayal",
        "reviewAction": "confirm_event",
        "reason": "stale revision test"
    }));
    let stale_res = runtime.dispatch(stale_cmd).await.expect("stale review");
    assert!(stale_res.ok);
    let stale_review: TheaterMindReviewResult =
        serde_json::from_value(stale_res.payload).unwrap();
    assert!(!stale_review.applied);
    assert!(stale_review.conflict_reason.is_some());
    assert_eq!(stale_review.actor_revision, 3);

    // 2. Matching expectedRevision (3) at n92 confirms event cleanly!
    let confirm_cmd = AppCommand::new(
        new_protocol_id("cmd_rev_ok"),
        "ui.frontend",
        "runtime.elaina",
        CommandKind::SettingsWrite,
    )
    .with_payload(json!({
        "action": "theater_review_mind_change",
        "session_id": sid,
        "leaf_id": "n92",
        "actor_id": "actor_lin",
        "expected_revision": 3,
        "target_id": "evt_betrayal",
        "review_action": "confirm_event",
        "reason": "director confirmed at n92"
    }));
    let confirm_res = runtime.dispatch(confirm_cmd).await.expect("confirm review");
    assert!(confirm_res.ok, "{:?}", confirm_res.error);
    let confirm_review: TheaterMindReviewResult =
        serde_json::from_value(confirm_res.payload).unwrap();
    assert!(confirm_review.applied);
    let rev_after_confirm = confirm_review.actor_revision;
    assert_eq!(rev_after_confirm, 4);

    // At n92: Confirmed, effectiveFromNodeId == "n92", before_claim deactivated, after_claim active, retained preserved!
    let view_n92 = dispatch_history(&runtime, &sid, "n92")
        .await
        .actor_view
        .expect("n92 view");
    assert_eq!(view_n92.events[0].status, TheaterMindEventStatus::Confirmed);
    assert_eq!(
        view_n92.events[0].effective_from_node_id.as_deref(),
        Some("n92")
    );
    assert!(!view_n92
        .claims
        .iter()
        .find(|c| c.id == "c_trust_elder")
        .unwrap()
        .active);
    assert!(view_n92
        .claims
        .iter()
        .find(|c| c.id == "c_protect_house")
        .unwrap()
        .active);
    assert!(view_n92
        .claims
        .iter()
        .any(|c| c.active && c.text.contains("不再轻信旧管家的口头担保")));

    // 3. Sibling fork at n88_fork MUST remain completely unaffected!
    let view_fork = dispatch_history(&runtime, &sid, "n88_fork")
        .await
        .actor_view
        .expect("n88_fork view");
    assert!(view_fork.events.is_empty());
    assert!(view_fork
        .claims
        .iter()
        .find(|c| c.id == "c_trust_elder")
        .unwrap()
        .active);
    assert!(!view_fork
        .claims
        .iter()
        .any(|c| c.text.contains("不再轻信旧管家的口头担保")));

    // 4. Historical node n7 MUST keep its prior view!
    let view_n7 = dispatch_history(&runtime, &sid, "n7")
        .await
        .actor_view
        .expect("n7 view");
    assert!(view_n7.events.is_empty());
    assert!(view_n7
        .claims
        .iter()
        .find(|c| c.id == "c_trust_elder")
        .unwrap()
        .active);
    assert!(!view_n7
        .claims
        .iter()
        .any(|c| c.text.contains("不再轻信旧管家的口头担保")));

    // 5. Withdraw event at n92 appends revision, restores prior claim, and leaves ALL prose untouched!
    let withdraw_cmd = AppCommand::new(
        new_protocol_id("cmd_rev_withdraw"),
        "ui.frontend",
        "runtime.elaina",
        CommandKind::SettingsWrite,
    )
    .with_payload(json!({
        "action": "theater_review_mind_change",
        "sessionId": sid,
        "leafId": "n92",
        "actorId": "actor_lin",
        "expectedRevision": rev_after_confirm,
        "targetId": "evt_betrayal",
        "reviewAction": "withdraw_event",
        "reason": "re-evaluated evidence"
    }));
    let withdraw_res = runtime.dispatch(withdraw_cmd).await.expect("withdraw review");
    assert!(withdraw_res.ok, "{:?}", withdraw_res.error);
    let withdraw_review: TheaterMindReviewResult =
        serde_json::from_value(withdraw_res.payload).unwrap();
    assert!(withdraw_review.applied);
    assert!(withdraw_review.journal_revision > confirm_review.journal_revision);

    let view_after_withdraw = dispatch_history(&runtime, &sid, "n92")
        .await
        .actor_view
        .expect("view after withdraw");
    assert_eq!(
        view_after_withdraw.events[0].status,
        TheaterMindEventStatus::Withdrawn
    );
    assert!(view_after_withdraw
        .claims
        .iter()
        .find(|c| c.id == "c_trust_elder")
        .unwrap()
        .active);
    assert!(!view_after_withdraw
        .claims
        .iter()
        .any(|c| c.active && c.text.contains("不再轻信旧管家的口头担保")));

    let reloaded = mgr.get_session(&sid).expect("reload session");
    for (nid, expected_prose) in [("n7", n7_prose), ("n89", n89_prose), ("n92", n92_prose)] {
        let node = reloaded
            .story_nodes
            .iter()
            .find(|n| n.id == nid)
            .expect("node exists");
        assert_eq!(
            node.stage_turn.beats[0].display_text, expected_prose,
            "withdraw_event must NOT alter prose on node {nid}"
        );
    }
}

#[tokio::test]
async fn consciousness_bc_t08_t10_guarded_single_call_ipc_bounds_and_disabled_parity() {
    use elaina_core::domain::stage::{
        living_mind_four_persona_analyzer_config, replay_mind_journal_for_path,
    };
    use elaina_core::runtime::theater::serialize_session_for_ipc;

    let ws = TempWorkspaceGuard::new("consciousness_bc_t08_t10");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let (bus, _rx) = EventBus::new(256);

    // Call 1: valid JSON containing 1 valid actor + 1 invalid actor (verifying per-actor isolation).
    // Call 2: malformed non-JSON text (verifying strict parse rejection & last-good-state preservation).
    let valid_json = json!({
        "schemaVersion": 1,
        "actors": [
            {
                "actorId": "actor_伊蕾娜",
                "baseRevision": 0,
                "ops": [{
                    "op": "recordObservation",
                    "claimId": "c_travel_pride",
                    "axis": "ontology",
                    "text": "以独立旅人的自尊衡量每一笔交易",
                    "basis": "card_and_scene",
                    "evidenceIds": ["ev_card_bio"],
                    "stability": "habitual",
                    "resistanceFactors": ["长期独行旅途养成的自我尺度"]
                }]
            },
            {
                "actorId": "actor_nonexistent_bad",
                "baseRevision": 0,
                "ops": [{
                    "op": "recordObservation",
                    "claimId": "c_bad",
                    "axis": "field",
                    "text": "无效角色批次应被独立拒绝",
                    "basis": "bad",
                    "evidenceIds": ["ev_fake_missing"],
                    "stability": "tentative"
                }]
            }
        ]
    })
    .to_string();

    let server = LoopbackSseServer::start(vec![
        vec![SseStep::Content(valid_json), SseStep::Done],
        vec![
            SseStep::Content("这不是合法JSON，模型输出跑偏了。".into()),
            SseStep::Done,
        ],
    ])
    .await;
    let config = make_loopback_config(server.addr);

    let card = mgr
        .save_authored_card(
            make_card("card_bc_t08", "伊蕾娜", "旅店壁炉里的松木轻轻作响。", Vec::new()),
            None,
        )
        .expect("save card");

    let mut sess = mgr
        .create_session(&card.id, Some("BC T08 T10 Session".into()), None)
        .expect("create session");
    sess.ensure_story_tree();
    let root_id = sess.story_nodes[0].id.clone();
    let n1 = make_story_node(
        "n1",
        Some(&root_id),
        Some("聊起旅费与路程"),
        "伊蕾娜微笑着收起银币，表示自己只接等价的委托。",
        None,
        "2026-01-01T00:01:00Z",
    );
    sess.story_nodes.push(n1);
    sess.active_leaf_id = Some("n1".into());
    sess.persona_analyzer_enabled = true;
    let mut four_cfg = living_mind_four_persona_analyzer_config();
    for t in &mut four_cfg.tasks {
        t.manual_only = true;
    }
    sess.persona_analyzer_config = Some(four_cfg.clone());
    let sid = sess.id.clone();
    replace_seeded_session(&mgr, sess);
    disable_background_sidecars(&mgr, &sid);

    // 1. First analyzer run: strictly ONE sidecar call; valid actor applies while invalid actor rejects independently!
    let run1 = mgr
        .run_persona_analyzer(&sid, None, &config, &bus)
        .await
        .expect("first living_mind_four run succeeds");
    assert_eq!(
        server.captured().len(),
        1,
        "living_mind_four MUST execute strictly 1 joint sidecar call"
    );
    assert_eq!(run1["ranCount"].as_u64(), Some(1));
    assert_eq!(run1["rejectedActors"].as_array().map(Vec::len), Some(1));

    let after_run1 = mgr.get_session(&sid).expect("reload after run1");
    let j1 = after_run1.mind_journal.as_ref().expect("mind_journal created");
    assert_eq!(j1.revision, 1);
    let p_n1 = vec![root_id.clone(), "n1".into()];
    let views1 = replay_mind_journal_for_path(j1, &p_n1, Some("actor_伊蕾娜"), true);
    assert_eq!(views1.len(), 1);
    assert_eq!(
        views1[0].claims[0].text,
        "以独立旅人的自尊衡量每一笔交易"
    );
    assert_eq!(
        after_run1
            .resolve_branch_persona_state(Some("n1"))
            .task_bookmarks
            .get("mind_four_journal")
            .map(String::as_str),
        Some("n1")
    );

    // 2. Append node n2 and trigger malformed sidecar response -> strictly 1 call, preserves last good state & does NOT advance bookmark!
    {
        let mut s = mgr.get_session(&sid).unwrap();
        let n2 = make_story_node(
            "n2",
            Some("n1"),
            Some("继续赶路"),
            "两人走出旅店，晨雾渐散。",
            None,
            "2026-01-01T00:02:00Z",
        );
        s.story_nodes.push(n2);
        s.active_leaf_id = Some("n2".into());
        replace_seeded_session(&mgr, s);
    }

    let run2 = mgr.run_persona_analyzer(&sid, None, &config, &bus).await;
    assert!(
        run2.is_err(),
        "malformed JSON output MUST fail strictly without fallback overwrite"
    );
    assert_eq!(
        server.captured().len(),
        2,
        "parse failure MUST NOT trigger extra retry or fallback template calls"
    );

    let after_run2 = mgr.get_session(&sid).expect("reload after run2");
    let j2 = after_run2
        .mind_journal
        .as_ref()
        .expect("mind_journal preserved");
    assert_eq!(j2.revision, 1, "last good revision must be preserved");
    assert!(
        j2.last_error.is_some(),
        "parse failure must record journal.last_error"
    );
    let p_n2 = vec![root_id.clone(), "n1".into(), "n2".into()];
    let views2 = replay_mind_journal_for_path(j2, &p_n2, Some("actor_伊蕾娜"), true);
    assert_eq!(
        views2[0].claims[0].text,
        "以独立旅人的自尊衡量每一笔交易",
        "last good claim must stay intact after parse failure"
    );
    assert_eq!(
        after_run2
            .resolve_branch_persona_state(Some("n2"))
            .task_bookmarks
            .get("mind_four_journal")
            .map(String::as_str),
        Some("n1"),
        "bookmark MUST NOT advance to n2 on parse failure"
    );

    // 3. IPC payload carries `mindJournalSummary` WITHOUT raw `mindJournal`!
    let ipc_val = serialize_session_for_ipc(&after_run2).expect("serialize IPC");
    assert!(
        ipc_val.get("mindJournal").is_none() && ipc_val.get("mind_journal").is_none(),
        "TheaterSessionIpcRef MUST omit raw mindJournal"
    );
    let summary = ipc_val
        .get("mindJournalSummary")
        .expect("TheaterSessionIpcRef MUST carry mindJournalSummary");
    assert_eq!(summary["schemaVersion"].as_u64(), Some(1));
    assert_eq!(summary["journalRevision"].as_u64(), Some(1));
    assert!(summary["lastError"].as_str().is_some());
    assert!(summary["actors"]
        .as_array()
        .is_some_and(|arr| arr.iter().any(|a| a["actorId"] == "actor_伊蕾娜")));

    // 4. Disabled parity: disabling consciousness yields byte-identical dynamic prompt to baseline!
    let mut sess_baseline = after_run2.clone();
    sess_baseline.id = "sess_disabled_baseline".into();
    sess_baseline.persona_analyzer_enabled = false;
    sess_baseline.persona_analyzer_config = None;
    sess_baseline.mind_journal = None;
    sess_baseline.branch_persona_dossiers.clear();
    replace_seeded_session(&mgr, sess_baseline);

    let mut sess_disabled_with_journal = after_run2.clone();
    sess_disabled_with_journal.id = "sess_disabled_with_journal".into();
    sess_disabled_with_journal.persona_analyzer_enabled = false;
    sess_disabled_with_journal.persona_analyzer_config = Some(four_cfg);
    // Keeps populated `mind_journal` intact on disk while disabled!
    assert!(sess_disabled_with_journal.mind_journal.is_some());
    replace_seeded_session(&mgr, sess_disabled_with_journal);

    let probe = "我们沿石板路前往港口集市。";
    let trace_baseline = mgr
        .preview_prompt(
            "sess_disabled_baseline",
            probe,
            &config,
            local_e5.clone(),
            &repo,
        )
        .await
        .expect("baseline preview succeeds");
    let trace_disabled = mgr
        .preview_prompt(
            "sess_disabled_with_journal",
            probe,
            &config,
            local_e5,
            &repo,
        )
        .await
        .expect("disabled-with-journal preview succeeds");

    let baseline_wire = serde_json::to_string(&trace_baseline.messages).unwrap();
    let disabled_wire = serde_json::to_string(&trace_disabled.messages).unwrap();
    assert_eq!(
        disabled_wire, baseline_wire,
        "disabling consciousness MUST produce byte-identical prompt to baseline"
    );
}

#[tokio::test]
async fn batch_ab_m03_m05_m12_prompt_assembly_preserves_legacy_claims_round_robin_negation_and_d1_invitation() {
    use elaina_core::domain::stage::living_mind::{
        project_living_mind_prompt_cues_with_budgets, TheaterIdeologyMotion, TheaterIdeologyPole,
        TheaterIdeologyTension, TheaterMindActorRef, TheaterMindAxis, TheaterMindDelta,
        TheaterMindDeltaOp, TheaterMindEvidenceRef, TheaterMindJournal, TheaterMindStabilityKind,
        THEATER_MIND_JOURNAL_SCHEMA_VERSION,
    };
    use elaina_core::domain::stage::{
        living_mind_four_persona_analyzer_config, TheaterBudgetTier, UserPersona,
    };

    let ws = TempWorkspaceGuard::new("batch_ab_m03_m05_m12");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let config = RuntimeConfig::default();

    let persona = mgr
        .save_persona(UserPersona {
            id: "persona_shenzhou".into(),
            name: "沈舟".into(),
            description: "港口商行代表".into(),
            avatar_path: None,
            updated_at: "2026-01-01T00:00:00Z".into(),
        })
        .expect("save user persona");
    mgr.set_default_persona(&persona.id)
        .expect("set default user persona");

    let card = mgr
        .save_authored_card(
            make_card(
                "card_m03_m12",
                "林晚",
                "临港茶楼掌柜林晚与助手苏禾共同掌管商行往来账册。",
                Vec::new(),
            ),
            None,
        )
        .expect("save card");

    let mut sess = mgr
        .create_session(&card.id, Some("Batch A+B M03 M05 M12".into()), None)
        .expect("create session");
    sess.ensure_story_tree();
    let root_id = sess.story_nodes[0].id.clone();

    let n1 = make_story_node(
        "n1",
        Some(&root_id),
        Some("我们核对完第一批账单。"),
        "林晚与苏禾在茶楼前厅核对港口契约。",
        None,
        "2026-01-01T00:01:00Z",
    );
    let n2 = make_story_node(
        "n2",
        Some("n1"),
        Some("我拆开茶楼送来的请柬。"),
        "茶盏轻碰，灯火微亮。\n<summary>林晚主动邀请沈舟今晚八点去二楼茶室详谈合作。</summary>",
        None,
        "2026-01-01T00:02:00Z",
    );
    let n3 = make_story_node(
        "n3",
        Some("n2"),
        Some("我与苏禾一同来到二楼茶室门外赴约。"),
        "门轴轻响。\n<summary>林晚推门迎上来，催促沈舟与苏禾快进二楼茶室入座。</summary>",
        None,
        "2026-01-01T00:03:00Z",
    );
    sess.story_nodes.extend([n1, n2, n3]);
    sess.active_leaf_id = Some("n3".into());
    sess.turns = sess.turns_for_node_path(Some("n3"));
    sess.budget_tier = TheaterBudgetTier::Light;
    sess.persona_analyzer_enabled = true;
    sess.persona_analyzer_config = Some(living_mind_four_persona_analyzer_config());

    // Build a journal with:
    // - actor_lin ("林晚"): surviving legacy Field & Ontology claims (incl. negation/condition `除非`/`绝不`)
    //   PLUS a single dynamic `eros` entry (M03: single `eros` MUST NOT drop surviving legacy claims!)
    // - actor_su ("苏禾"): dynamic Ontology domain with negation/condition (`绝不`/`除非`) + extra clauses
    //   to exercise multi-actor round-robin fairness & negation-safe whole-clause projection (M12).
    let mut journal = TheaterMindJournal {
        schema_version: THEATER_MIND_JOURNAL_SCHEMA_VERSION,
        revision: 2,
        actors: vec![
            TheaterMindActorRef {
                actor_id: "actor_lin".into(),
                canonical_name: "林晚".into(),
                aliases: vec!["林掌柜".into()],
                source: "card".into(),
                first_seen_node_id: Some(root_id.clone()),
                ..Default::default()
            },
            TheaterMindActorRef {
                actor_id: "actor_su".into(),
                canonical_name: "苏禾".into(),
                aliases: Vec::new(),
                source: "card".into(),
                first_seen_node_id: Some(root_id.clone()),
                ..Default::default()
            },
        ],
        evidence: vec![
            TheaterMindEvidenceRef {
                id: "ev_card_bio".into(),
                kind: "card".into(),
                source_id: "card".into(),
                node_id: None,
                excerpt: "林晚与苏禾共同掌管茶楼账册。".into(),
                ..Default::default()
            },
            TheaterMindEvidenceRef {
                id: "ev_node_n2".into(),
                kind: "scene".into(),
                source_id: "n2".into(),
                node_id: Some("n2".into()),
                excerpt: "林晚邀请沈舟今晚八点去二楼茶室详谈合作。".into(),
                ..Default::default()
            },
        ],
        deltas: vec![
            TheaterMindDelta {
                id: "d_lin_mixed".into(),
                actor_id: "actor_lin".into(),
                node_id: "n2".into(),
                base_revision: 0,
                revision: 1,
                origin: "analyzer".into(),
                request_id: "req_m03_lin".into(),
                source_fingerprint: None,
                ops: vec![
                    TheaterMindDeltaOp::RecordObservation {
                        claim_id: "c_lin_contract".into(),
                        axis: TheaterMindAxis::Field,
                        target_id: None,
                        conditions: None,
                        text: "绝不接受无凭证的口头许诺，除非对方亲自签字担保".into(),
                        basis: "card".into(),
                        evidence_ids: vec!["ev_card_bio".into()],
                        stability: TheaterMindStabilityKind::IdentityBound,
                        resistance_factors: Vec::new(),
                    },
                    TheaterMindDeltaOp::RecordObservation {
                        claim_id: "c_lin_ledger".into(),
                        axis: TheaterMindAxis::Ontology,
                        target_id: None,
                        conditions: None,
                        text: "把港口总账视为不可置换的立足根基".into(),
                        basis: "card".into(),
                        evidence_ids: vec!["ev_card_bio".into()],
                        stability: TheaterMindStabilityKind::IdentityBound,
                        resistance_factors: Vec::new(),
                    },
                    TheaterMindDeltaOp::UpdateErosAxis {
                        tension: TheaterIdeologyTension {
                            primary: TheaterIdeologyPole::Center,
                            pulling: None,
                            motion: TheaterIdeologyMotion::Anchored,
                        },
                        tension_patch: None,
                        love_vs_lust_split: "只对特定一人破例并守住真心边界".into(),
                        desire_vs_jouissance: String::new(),
                        intimacy_taboo_and_trigger: String::new(),
                        failing_premise: None,
                        shift_summary: None,
                        evidence_ids: vec!["ev_node_n2".into()],
                    },
                ],
                created_at: 100,
            },
            TheaterMindDelta {
                id: "d_su_onto".into(),
                actor_id: "actor_su".into(),
                node_id: "n2".into(),
                base_revision: 0,
                revision: 1,
                origin: "analyzer".into(),
                request_id: "req_m12_su".into(),
                source_fingerprint: None,
                ops: vec![
                    TheaterMindDeltaOp::UpdateIdeologyDomain {
                        axis: TheaterMindAxis::Ontology,
                        tension: TheaterIdeologyTension {
                            primary: TheaterIdeologyPole::Order,
                            pulling: Some(TheaterIdeologyPole::Conflict),
                            motion: TheaterIdeologyMotion::Oscillating,
                        },
                        tension_patch: None,
                        foundation: "绝不背弃同盟底线，除非账房当众违约".into(),
                        anchor_or_boundary: "手头账册核验与契约信誉".into(),
                        fissure_or_tension: "对外部商行的试探保持高度戒备".into(),
                        causal_loop: None,
                        failing_premise: None,
                        shift_summary: None,
                        evidence_ids: vec!["ev_node_n2".into()],
                    },
                    TheaterMindDeltaOp::RecordObservation {
                        claim_id: "c_su_extra".into(),
                        axis: TheaterMindAxis::Teleology,
                        target_id: None,
                        conditions: None,
                        text: "绝不交出密库钥匙，除非掌柜亲笔盖印放行".into(),
                        basis: "scene".into(),
                        evidence_ids: vec!["ev_node_n2".into()],
                        stability: TheaterMindStabilityKind::Habitual,
                        resistance_factors: Vec::new(),
                    },
                ],
                created_at: 101,
            },
        ],
        ..Default::default()
    };

    // 1. Direct tight-budget projection check on the same journal: round-robin fairness +
    //    never clipping `除非`/`绝不` mid-sentence under extreme budget pressure!
    let path = vec![root_id.clone(), "n1".into(), "n2".into(), "n3".into()];
    let tight_cues = project_living_mind_prompt_cues_with_budgets(
        &journal,
        &path,
        false,
        &[],
        false,
        240,
        180,
    );
    assert_eq!(
        tight_cues.len(),
        2,
        "tight budget round-robin projection must give BOTH visible actors a turn, got: {tight_cues:?}"
    );
    for (actor_name, cue) in &tight_cues {
        if cue.contains("除非") {
            assert!(
                cue.contains("除非对方亲自签字担保")
                    || cue.contains("除非账房当众违约")
                    || cue.contains("除非掌柜亲笔盖印放行"),
                "negation/condition clause for {actor_name} was clipped mid-sentence: {cue}"
            );
        }
        assert!(
            !cue.ends_with("除非…") && !cue.ends_with("绝不…"),
            "cue for {actor_name} must never end with clipped negation/condition: {cue}"
        );
    }

    // 2. Full end-to-end TheaterManager::preview_prompt check on the final assembled RP messages!
    sess.mind_journal = Some(std::mem::take(&mut journal));
    let sid = sess.id.clone();
    replace_seeded_session(&mgr, sess);

    let trace = mgr
        .preview_prompt(&sid, "我迈步进入二楼茶室落座。", &config, local_e5, &repo)
        .await
        .expect("preview_prompt for M03/M05/M12");

    let all_prompt = trace
        .messages
        .iter()
        .map(|m| m.content.as_str())
        .collect::<Vec<_>>()
        .join("\n");

    // M05 / Phase 5.2: @D1 invitation facts preserved intact alongside @D2 consciousness cues.
    assert!(
        trace
            .messages
            .iter()
            .any(|m| m.source.contains("情节连续性锚点 (@D1)")
                && m.content.contains("发起者：林晚")
                && m.content.contains("二楼茶室")),
        "assembled RP prompt must preserve @D1 invitation facts, messages={:?}",
        trace
            .messages
            .iter()
            .map(|m| &m.source)
            .collect::<Vec<_>>()
    );

    // M03: actor_lin has both `eros` AND surviving legacy Field/Ontology commitments in final prompt.
    assert!(
        all_prompt.contains("只对特定一人破例并守住真心边界"),
        "assembled RP prompt must include actor_lin Eros axis"
    );
    assert!(
        all_prompt.contains("绝不接受无凭证的口头许诺，除非对方亲自签字担保"),
        "M03: single Eros entry MUST NOT drop actor_lin's surviving legacy core commitment in assembled prompt"
    );
    assert!(
        all_prompt.contains("把港口总账视为不可置换的立足根基"),
        "M03: surviving legacy Ontology claim must remain visible in assembled prompt"
    );

    // M12: both visible actors (`林晚` and `苏禾`) receive @D2 cues and intact negation/condition clauses.
    let mind_cue_hits: Vec<_> = trace
        .lorebook_hits
        .iter()
        .filter(|h| h.entry_id.starts_with("__elaina_living_mind_cue_"))
        .collect();
    assert!(
        mind_cue_hits.iter().any(|h| h.entry_name.contains("林晚"))
            && mind_cue_hits.iter().any(|h| h.entry_name.contains("苏禾")),
        "M12: both visible actors must receive round-robin @D2 representation, got hits={mind_cue_hits:?}"
    );
    assert!(
        all_prompt.contains("绝不背弃同盟底线，除非账房当众违约"),
        "M12: negation/condition clause for 苏禾 must remain unclipped in final RP prompt"
    );
}

#[tokio::test]
async fn batch_ab_m01_m02_m06_m11_analyzer_delta_and_reload_integrity() {
    use elaina_core::domain::stage::living_mind::{
        apply_director_review_action, replay_mind_journal_for_path, TheaterIdeologyMotion,
        TheaterIdeologyPole, TheaterMindActorRef, TheaterMindEvidenceRef, TheaterMindJournal,
        TheaterMindReviewAction, THEATER_MIND_JOURNAL_SCHEMA_VERSION,
    };
    use elaina_core::domain::stage::living_mind_four_persona_analyzer_config;

    let ws = TempWorkspaceGuard::new("batch_ab_m01_m02_m06_m11");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let (bus, _rx) = EventBus::new(256);

    // Script 1 (n1): Establish actor_lin's Ontology domain + causalLoop; non-intimate actor_zhou emits noOp.
    let run1_json = json!({
        "schemaVersion": 1,
        "actors": [
            {
                "actorId": "actor_lin",
                "baseRevision": 0,
                "ops": [{
                    "op": "updateIdeologyDomain",
                    "axis": "ontology",
                    "tension": { "primary": "center", "pulling": "conflict", "motion": "oscillating" },
                    "foundation": "唯一契约不可置换",
                    "anchorOrBoundary": "自尊与信誉支点",
                    "fissureOrTension": "初次试探引发警觉",
                    "causalLoop": "先稳住自身中心，再核对对方诚意",
                    "evidenceIds": ["ev_node_n1"]
                }]
            },
            {
                "actorId": "actor_zhou",
                "baseRevision": 0,
                "ops": [{ "op": "noOp", "reason": "本幕老周仅按例端茶，无实质意识变化" }]
            }
        ]
    })
    .to_string();

    // Script 2 (n2 — M01 + M11): Partial patch for actor_lin (rev 1 -> 3) omits foundation/anchor/primary/pulling,
    // updates only fissureOrTension & motion; non-intimate actor_zhou (rev 2) emits `"ops": []`.
    let run2_json = json!({
        "schemaVersion": 1,
        "actors": [
            {
                "actorId": "actor_lin",
                "baseRevision": 1,
                "ops": [{
                    "op": "updateIdeologyDomain",
                    "axis": "ontology",
                    "tension": { "motion": "sliding" },
                    "fissureOrTension": "雨夜失约让裂隙加深",
                    "evidenceIds": ["ev_node_n2"]
                }]
            },
            {
                "actorId": "actor_zhou",
                "baseRevision": 2,
                "ops": []
            }
        ]
    })
    .to_string();

    // Script 3 (n3 — M06): Ordinary analyzer attempts to flip primary -> void & overwrite foundation
    // with no valid local delta -> MUST be rejected (even with up-to-date baseRevision 3)!
    let run3_json = json!({
        "schemaVersion": 1,
        "actors": [
            {
                "actorId": "actor_lin",
                "baseRevision": 3,
                "ops": [{
                    "op": "updateIdeologyDomain",
                    "axis": "ontology",
                    "tension": { "primary": "void" },
                    "foundation": "试图强行推翻核心基底",
                    "evidenceIds": ["ev_node_n3"]
                }]
            },
            {
                "actorId": "actor_zhou",
                "baseRevision": 2,
                "ops": []
            }
        ]
    })
    .to_string();

    // Script 4 (n4 — M02): After director locks actor_lin's ontology domain (rev 3 -> 5), analyzer
    // tries to overwrite causalLoop + fissureOrTension on locked domain -> MUST be rejected!
    let run4_json = json!({
        "schemaVersion": 1,
        "actors": [
            {
                "actorId": "actor_lin",
                "baseRevision": 5,
                "ops": [{
                    "op": "updateIdeologyDomain",
                    "axis": "ontology",
                    "fissureOrTension": "试图绕过锁改写裂隙",
                    "causalLoop": "恶意覆写锁定的因果环",
                    "evidenceIds": ["ev_node_n4"]
                }]
            }
        ]
    })
    .to_string();

    let server = LoopbackSseServer::start(vec![
        vec![SseStep::Content(run1_json), SseStep::Done],
        vec![SseStep::Content(run2_json), SseStep::Done],
        vec![SseStep::Content(run3_json), SseStep::Done],
        vec![SseStep::Content(run4_json), SseStep::Done],
    ])
    .await;
    let config = make_loopback_config(server.addr);

    let card = mgr
        .save_authored_card(
            make_card(
                "card_m01_m02_m06_m11",
                "林晚",
                "林晚是临港茶楼掌柜，老周是茶楼老管家。",
                Vec::new(),
            ),
            None,
        )
        .expect("save card");

    let mut sess = mgr
        .create_session(&card.id, Some("Batch A+B Delta Reload".into()), None)
        .expect("create session");
    sess.ensure_story_tree();
    let root_id = sess.story_nodes[0].id.clone();
    sess.story_nodes.push(make_story_node(
        "n1",
        Some(&root_id),
        Some("我们坐下核对契约条款。"),
        "林晚审视契约细节，老周在一旁端上清茶后安静退开。",
        None,
        "2026-01-01T00:01:00Z",
    ));
    sess.active_leaf_id = Some("n1".into());
    sess.persona_analyzer_enabled = true;
    let mut four_cfg = living_mind_four_persona_analyzer_config();
    for t in &mut four_cfg.tasks {
        t.manual_only = true;
    }
    sess.persona_analyzer_config = Some(four_cfg);
    sess.mind_journal = Some(TheaterMindJournal {
        schema_version: THEATER_MIND_JOURNAL_SCHEMA_VERSION,
        revision: 0,
        actors: vec![
            TheaterMindActorRef {
                actor_id: "actor_lin".into(),
                canonical_name: "林晚".into(),
                aliases: Vec::new(),
                source: "card".into(),
                first_seen_node_id: Some(root_id.clone()),
                ..Default::default()
            },
            TheaterMindActorRef {
                actor_id: "actor_zhou".into(),
                canonical_name: "老周".into(),
                aliases: Vec::new(),
                source: "card".into(),
                first_seen_node_id: Some(root_id.clone()),
                ..Default::default()
            },
        ],
        evidence: vec![TheaterMindEvidenceRef {
            id: "ev_card_bio".into(),
            kind: "card".into(),
            source_id: "card".into(),
            node_id: None,
            excerpt: "林晚是茶楼掌柜，老周是管家。".into(),
            ..Default::default()
        }],
        ..Default::default()
    });
    let sid = sess.id.clone();
    replace_seeded_session(&mgr, sess);
    disable_background_sidecars(&mgr, &sid);

    // 1. Run 1 (n1): Establish baseline domain & noOp for non-intimate actor_zhou.
    let res1 = mgr
        .run_persona_analyzer(&sid, None, &config, &bus)
        .await
        .expect("run1 succeeds");
    assert_eq!(server.captured().len(), 1, "run1 must issue strictly 1 LLM call");
    assert_eq!(res1["ranCount"].as_u64(), Some(2));
    assert_eq!(
        res1["rejectedActors"].as_array().map(Vec::len),
        Some(0),
        "run1 must have zero rejected actors: {res1}"
    );

    // 2. Append n2 and run 2 (M01 partial patch + M11 empty ops).
    {
        let mut s = mgr.get_session(&sid).expect("load before n2");
        s.story_nodes.push(make_story_node(
            "n2",
            Some("n1"),
            Some("雨夜迟到半个时辰才赶到茶楼。"),
            "林晚神色微沉，老周递来干帕后默默退回檐下。",
            None,
            "2026-01-01T00:02:00Z",
        ));
        s.active_leaf_id = Some("n2".into());
        replace_seeded_session(&mgr, s);
    }
    let res2 = mgr
        .run_persona_analyzer(&sid, None, &config, &bus)
        .await
        .expect("run2 partial patch succeeds");
    assert_eq!(server.captured().len(), 2, "run2 must issue strictly 1 LLM call");
    assert!(
        res2["ranCount"].as_u64().is_some_and(|n| n >= 1),
        "run2 must apply partial patch: {res2}"
    );
    assert_eq!(
        res2["rejectedActors"].as_array().map(Vec::len),
        Some(0),
        "M01 partial patch + M11 empty ops must succeed cleanly: {res2}"
    );

    // Reload via a brand-new TheaterManager from disk and verify M01 & M11 persistence!
    let mgr_reload1 = TheaterManager::new(&ws.root);
    let sess_r1 = mgr_reload1.get_session(&sid).expect("reload after run2");
    let j_r1 = sess_r1.mind_journal.as_ref().expect("journal persisted");
    let p_n2 = vec![root_id.clone(), "n1".into(), "n2".into()];
    let lin_r1 = replay_mind_journal_for_path(j_r1, &p_n2, Some("actor_lin"), true)
        .into_iter()
        .next()
        .expect("actor_lin view");
    let onto_r1 = lin_r1.ideology.ontology.as_ref().expect("ontology present");
    assert_eq!(onto_r1.foundation, "唯一契约不可置换", "M01 must preserve foundation");
    assert_eq!(onto_r1.anchor_or_boundary, "自尊与信誉支点", "M01 must preserve anchor");
    assert_eq!(onto_r1.tension.primary, TheaterIdeologyPole::Center, "M01 must preserve primary");
    assert_eq!(
        onto_r1.tension.pulling,
        Some(TheaterIdeologyPole::Conflict),
        "M01 must preserve pulling"
    );
    assert_eq!(onto_r1.tension.motion, TheaterIdeologyMotion::Sliding, "M01 updates motion");
    assert_eq!(
        onto_r1.fissure_or_tension, "雨夜失约让裂隙加深",
        "M01 updates fissureOrTension"
    );
    assert_eq!(lin_r1.ideology.causal_loop, "先稳住自身中心，再核对对方诚意");

    let zhou_r1 = replay_mind_journal_for_path(j_r1, &p_n2, Some("actor_zhou"), true)
        .into_iter()
        .next()
        .expect("actor_zhou view");
    assert!(
        zhou_r1.ideology.eros.is_none(),
        "M11: non-intimate actor_zhou with noOp/empty ops must emit zero Eros"
    );
    assert!(
        zhou_r1.events.is_empty(),
        "M11: non-intimate actor_zhou with noOp/empty ops must emit zero forced Events"
    );

    // 3. Append n3 and run 3 (M06: ordinary analyzer attempts core primary flip + foundation overwrite).
    {
        let mut s = mgr.get_session(&sid).expect("load before n3");
        s.story_nodes.push(make_story_node(
            "n3",
            Some("n2"),
            Some("继续讨论航线分成。"),
            "林晚保持克制，逐条核对货单数字。",
            None,
            "2026-01-01T00:03:00Z",
        ));
        s.active_leaf_id = Some("n3".into());
        replace_seeded_session(&mgr, s);
    }
    let res3 = mgr
        .run_persona_analyzer(&sid, None, &config, &bus)
        .await
        .expect("run3 returns cleanly with actor_lin rejected");
    let rej3 = res3["rejectedActors"]
        .as_array()
        .expect("rejectedActors array");
    assert!(
        rej3.iter().any(|r| {
            r.as_str()
                .is_some_and(|s| s.contains("actor_lin") && s.contains("director/Event confirmation"))
        }),
        "M06: ordinary analyzer core rewrite MUST be rejected for actor_lin with non-core guard reason, got: {res3}"
    );

    // 4. Lock actor_lin's ontology domain via director action, append n4, and run 4 (M02).
    {
        let mut s = mgr.get_session(&sid).expect("load before n4");
        s.story_nodes.push(make_story_node(
            "n4",
            Some("n3"),
            Some("雨停之后我们起身告辞。"),
            "林晚送至廊下，神色如常。",
            None,
            "2026-01-01T00:04:00Z",
        ));
        s.active_leaf_id = Some("n4".into());
        let p_n3 = vec![root_id.clone(), "n1".into(), "n2".into(), "n3".into()];
        let j = s.mind_journal.as_mut().expect("journal present");
        let cur_rev = replay_mind_journal_for_path(j, &p_n3, Some("actor_lin"), true)[0].revision;
        assert_eq!(cur_rev, 3);
        let lock_res = apply_director_review_action(
            j,
            &p_n3,
            "n3",
            "actor_lin",
            cur_rev,
            "ontology",
            TheaterMindReviewAction::LockIdeologyDomain,
            None,
            None,
            true,
            "living_mind_four",
        );
        assert!(lock_res.applied, "director domain lock must succeed");
        assert_eq!(lock_res.actor_revision, 5);
        replace_seeded_session(&mgr, s);
    }

    let res4 = mgr
        .run_persona_analyzer(&sid, None, &config, &bus)
        .await
        .expect("run4 returns cleanly with locked actor_lin rejected");
    let rej4 = res4["rejectedActors"]
        .as_array()
        .expect("rejectedActors array");
    assert!(
        rej4.iter().any(|r| {
            r.as_str()
                .is_some_and(|s| s.contains("actor_lin") && s.contains("manually locked"))
        }),
        "M02: locked ontology domain MUST reject causal_loop overwrite with manually locked reason, got: {res4}"
    );

    // Final disk reload verification across fresh TheaterManager!
    let mgr_final = TheaterManager::new(&ws.root);
    let sess_final = mgr_final.get_session(&sid).expect("final disk reload");
    let j_final = sess_final.mind_journal.as_ref().expect("journal persisted");
    let p_n4 = vec![
        root_id.clone(),
        "n1".into(),
        "n2".into(),
        "n3".into(),
        "n4".into(),
    ];
    let lin_final = replay_mind_journal_for_path(j_final, &p_n4, Some("actor_lin"), true)
        .into_iter()
        .next()
        .expect("actor_lin final view");
    let onto_final = lin_final
        .ideology
        .ontology
        .as_ref()
        .expect("ontology intact");
    assert_eq!(onto_final.foundation, "唯一契约不可置换");
    assert_eq!(onto_final.tension.primary, TheaterIdeologyPole::Center);
    assert_eq!(onto_final.fissure_or_tension, "雨夜失约让裂隙加深");
    assert!(onto_final.manual_lock);
    assert_eq!(
        lin_final.ideology.causal_loop, "先稳住自身中心，再核对对方诚意",
        "M02: locked domain must prevent causal_loop overwrite across reload"
    );

    let zhou_final = replay_mind_journal_for_path(j_final, &p_n4, Some("actor_zhou"), true)
        .into_iter()
        .next()
        .expect("actor_zhou final view");
    assert!(zhou_final.ideology.eros.is_none());
    assert!(zhou_final.events.is_empty());
}
