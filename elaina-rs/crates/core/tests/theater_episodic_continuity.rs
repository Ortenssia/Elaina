//! Permanent Phase 5.2 Synthetic Integration Suite:
//! Episodic Continuity & Character Perspective Integrity.
//!
//! Strictly synthetic data only — zero private card text or real user saves.
//! Reproduces all 4 Phase 5.2 failure modes end-to-end:
//! 1. P0-1: Character subject & perspective binding + write-side & legacy read-side contamination firewall.
//! 2. P0-2 & P0-3: Zero-LLM multi-floor invitation arc extraction + compact `@D1` cue (`<= 800` tokens).
//! 3. P0-4: Background dossier staleness lag stamping + commit-time monotonicity against slower older-floor runs.
//! 4. P0-2: Settled resource-ledger obligations & resolved events drop out of active cue injection (0 tokens).
//!
//! Run with:
//! `cargo test -p elaina-core --test theater_episodic_continuity`

use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc, Mutex,
};
use std::time::{SystemTime, UNIX_EPOCH};

use elaina_core::domain::stage::{
    default_direct_narrative_preset, detect_persona_perspective_contamination,
    infer_task_subject_actor, CharacterCard, CharacterVisualKind, EpisodicEventKind,
    EpisodicEventStatus, LedgerObligationKind, LedgerOp, LedgerQuantityState, MemoryScope,
    PresenceLevel, StageBeat, StageSurface, TheaterBranchPersonaState,
    TheaterPersonaAnalyzerConfig, TheaterPersonaAnalyzerTask, TheaterPersonaDossierEntry,
    TheaterPersonaFormatProtection, UserPersona, STAGE_BEAT_SCHEMA_ID,
};
use elaina_core::infra::database::sqlite_memory::SqliteMemoryRepository;
use elaina_core::infra::database::MemoryRepo;
use elaina_core::infra::embedding::local_e5::LocalE5Embedder;
use elaina_core::infra::loader::config::{ProviderConfig, RuntimeConfig};
use elaina_core::interface::bus::EventBus;
use elaina_core::runtime::theater::{TheaterManager, TheaterStoryNode, TheaterTurn};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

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
            "elaina_p52_{tag}_{}_{}",
            std::process::id(),
            nanos
        ));
        std::fs::create_dir_all(&root).expect("create isolated phase5.2 temp workspace");
        Self { root }
    }
}

impl Drop for TempWorkspaceGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn make_in_memory_repo() -> Arc<dyn MemoryRepo> {
    Arc::new(SqliteMemoryRepository::open_in_memory().expect("open in-memory sqlite repo"))
}

fn make_synthetic_card(id: &str, name: &str) -> CharacterCard {
    CharacterCard {
        id: id.into(),
        name: name.into(),
        description: format!("{name}是港口茶楼的主事人，沉稳克制，善于周旋。"),
        personality: "冷静、谨慎、讲求分寸".into(),
        scenario: "暮色中的临港旧茶楼".into(),
        first_mes: format!("{name}轻轻推开窗棂，望向楼下渐亮的灯火。"),
        visual_kind: CharacterVisualKind::CardAvatar,
        memory_scope: MemoryScope::Isolated,
        tags: vec!["synthetic".into()],
        ..Default::default()
    }
}

fn make_story_node(
    id: &str,
    parent_id: Option<&str>,
    user_input: Option<&str>,
    assistant_text: &str,
) -> TheaterStoryNode {
    TheaterStoryNode {
        id: id.into(),
        parent_id: parent_id.map(ToOwned::to_owned),
        user_input: user_input.map(ToOwned::to_owned),
        user_attachments: Vec::new(),
        stage_turn: TheaterTurn {
            id: id.into(),
            role: "stage".into(),
            user_input: user_input.map(ToOwned::to_owned),
            user_attachments: Vec::new(),
            beats: vec![StageBeat {
                schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                sequence: 1,
                surface: StageSurface::Theater,
                speaker_id: "旁白".into(),
                display_text: assistant_text.into(),
                speech_text: assistant_text.into(),
                speech_language: "zh".into(),
                emotion: "calm".into(),
                motion: "none".into(),
                posture: None,
                pause_after_ms: 0,
                presence_level: PresenceLevel::L3Dialogue,
                camera: None,
                scene_directive: None,
                final_beat: true,
            }],
            suggested_actions: Vec::new(),
            background_path: None,
            cg_path: None,
            cg_prompt: None,
            inline_illustrations: Vec::new(),
            thinking_text: None,
            metrics: None,
            stat_data: None,
            raw_output: Some(assistant_text.into()),
            extra: serde_json::Map::new(),
            created_at: "2026-01-01T00:00:00Z".into(),
        },
        stat_data: None,
        memory_tables: None,
        variables: None,
        lorebook_state: None,
        chat_metadata: None,
        extra: serde_json::Map::new(),
        content_revision: 1,
        created_at: "2026-01-01T00:00:00Z".into(),
    }
}

fn make_single_subject_ruby_config(task_id: &str, title: &str) -> TheaterPersonaAnalyzerConfig {
    TheaterPersonaAnalyzerConfig {
        enabled_by_default: true,
        cycle_length: 1,
        use_kv_safe_depth: true,
        kv_safe_depth: 2,
        sanitize_cliches: false,
        provider_override: Some("MockSidecar".into()),
        model_override: Some("mock-sidecar-model".into()),
        source_label: "synthetic-ruby".into(),
        template_id: Some("custom_ruby".into()),
        discipline_note: None,
        format_protection: TheaterPersonaFormatProtection::default(),
        tasks: vec![TheaterPersonaAnalyzerTask {
            id: task_id.into(),
            enabled: true,
            display_name: title.into(),
            cycle_positions: vec![1],
            prompt_key: String::new(),
            prompt_template: format!("请根据最新剧情更新《{title}》档案。"),
            output_key: title.into(),
            extra_keys: Vec::new(),
            output_var_name: String::new(),
            output_constant: true,
            position: 4,
            depth: 2,
            order: 78,
            manual_only: false,
            read_chat_vars: false,
            read_tag_mode: String::new(),
            read_tags: Vec::new(),
        }],
    }
}

async fn spawn_mock_sidecar_server(
    reply_content: String,
    delay_ms: u64,
) -> (
    std::net::SocketAddr,
    Arc<AtomicUsize>,
    Arc<Mutex<Vec<String>>>,
) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");
    let hits = Arc::new(AtomicUsize::new(0));
    let bodies = Arc::new(Mutex::new(Vec::new()));
    let hits_srv = Arc::clone(&hits);
    let bodies_srv = Arc::clone(&bodies);

    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            hits_srv.fetch_add(1, Ordering::SeqCst);
            let mut buf = Vec::new();
            let mut tmp = [0u8; 4096];
            loop {
                match tokio::time::timeout(
                    std::time::Duration::from_millis(250),
                    stream.read(&mut tmp),
                )
                .await
                {
                    Ok(Ok(0)) | Err(_) => break,
                    Ok(Ok(n)) => {
                        buf.extend_from_slice(&tmp[..n]);
                        if let Some(hdr_end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            let hdr = String::from_utf8_lossy(&buf[..hdr_end]);
                            let content_len: usize = hdr
                                .lines()
                                .find_map(|l| {
                                    let (k, v) = l.split_once(':')?;
                                    k.eq_ignore_ascii_case("content-length")
                                        .then(|| v.trim().parse::<usize>().ok())
                                        .flatten()
                                })
                                .unwrap_or(0);
                            if buf.len() >= hdr_end + 4 + content_len {
                                break;
                            }
                        }
                    }
                    Ok(Err(_)) => break,
                }
            }
            let raw_req = String::from_utf8_lossy(&buf).to_string();
            bodies_srv.lock().unwrap().push(raw_req);

            if delay_ms > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
            }
            let sse_payload = json!({
                "id": "chatcmpl-mock",
                "object": "chat.completion.chunk",
                "choices": [{
                    "index": 0,
                    "delta": { "content": reply_content },
                    "finish_reason": "stop"
                }]
            });
            let body = format!("data: {sse_payload}\n\ndata: [DONE]\n\n");
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(resp.as_bytes()).await;
        }
    });

    (addr, hits, bodies)
}

fn mock_runtime_config(addr: std::net::SocketAddr) -> RuntimeConfig {
    let mut cfg = RuntimeConfig::default();
    cfg.providers.clear();
    let prov: ProviderConfig = serde_json::from_value(json!({
        "api_type": "openai_chat",
        "base_url": format!("http://{addr}/v1"),
        "api_key": "k-test",
        "enabled_models": ["mock-sidecar-model"]
    }))
    .expect("provider config");
    cfg.providers.insert("MockSidecar".into(), prov);
    cfg.reason_primary.provider = "MockSidecar".into();
    cfg.reason_primary.model = "mock-sidecar-model".into();
    cfg
}

fn seed_session_with_player(
    mgr: &TheaterManager,
    card: CharacterCard,
    player_name: &str,
) -> (elaina_core::runtime::theater::TheaterSession, String) {
    let card_id = card.id.clone();
    mgr.save_authored_card(card, None).expect("save synthetic card");
    let persona = UserPersona {
        id: format!("persona_{player_name}"),
        name: player_name.into(),
        description: "受邀赴约的商行代表".into(),
        avatar_path: None,
        updated_at: "2026-01-01T00:00:00Z".into(),
    };
    let saved_persona = mgr.save_persona(persona).expect("save user persona");
    mgr.set_default_persona(&saved_persona.id)
        .expect("set default user persona");
    let preset = default_direct_narrative_preset();
    let preset_id = preset.id.clone();
    let sess = mgr
        .create_session(&card_id, Some(&preset_id), None)
        .expect("create synthetic session");
    (sess, preset_id)
}

#[tokio::test]
async fn p0_1_perspective_contamination_blocked_on_write_and_legacy_read_injection() {
    let ws = TempWorkspaceGuard::new("p0_1_perspective");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();

    // 1. Pure domain verification: A ("林晚") as subject, B ("沈舟") as player.
    let contaminated_text = "她递手机问我怎么赴约…我决定逼她当着林晚的面把话说清楚。";
    assert_eq!(
        infer_task_subject_actor("林晚行动", "ruby_linwan", &["林晚".into()], "沈舟").as_deref(),
        Some("林晚")
    );
    assert!(
        detect_persona_perspective_contamination("林晚", "沈舟", contaminated_text).is_some(),
        "must detect first-person voice treating subject 林晚 as external third party"
    );
    assert!(
        detect_persona_perspective_contamination(
            "林晚",
            "沈舟",
            "林晚保持着克制的自我防备，静观沈舟如何应对。"
        )
        .is_none(),
        "pure third-person dossier must never false-positive"
    );
    assert!(
        detect_persona_perspective_contamination(
            "林晚",
            "沈舟",
            "林晚冷声复述刚才的对话：“你别当着林晚的面胡说，我可不会配合。”"
        )
        .is_none(),
        "quoted direct dialogue must never false-positive"
    );

    // 2. Write-side gate: sidecar returns contaminated text -> rejected, clean prior dossier preserved,
    //    zero extra LLM calls, and outgoing sidecar prompt carries explicit perspective anchor.
    let (sess, _preset_id) =
        seed_session_with_player(&mgr, make_synthetic_card("card_linwan", "林晚"), "沈舟");
    let (addr, req_count, req_bodies) =
        spawn_mock_sidecar_server(contaminated_text.to_string(), 0).await;
    let cfg = mock_runtime_config(addr);
    let analyzer_cfg = make_single_subject_ruby_config("ruby_linwan", "林晚行动");

    {
        let mut s = mgr.get_session(&sess.id).expect("load session");
        s.story_nodes = vec![
            make_story_node("n1", None, None, "开场：暮色渐沉。"),
            make_story_node(
                "n2",
                Some("n1"),
                Some("我收到消息，决定先看看她的反应。"),
                "林晚站在茶楼阶前，目光沉静地看着你。",
            ),
        ];
        s.active_leaf_id = Some("n2".into());
        s.turns = s.turns_for_node_path(Some("n2"));
        s.persona_analyzer_enabled = true;
        s.persona_analyzer_config = Some(analyzer_cfg);
        let mut state = TheaterBranchPersonaState::default();
        state.entries.push(TheaterPersonaDossierEntry {
            id: "d_clean".into(),
            task_id: "ruby_linwan".into(),
            output_key: "林晚行动".into(),
            title: "林晚行动".into(),
            content: "林晚冷静观察沈舟是否如约现身，暂不显露底牌。".into(),
            extra_keys: Vec::new(),
            group: "active".into(),
            enabled: true,
            constant: true,
            depth_override: None,
            order: 78,
            updated_at: 100,
            source_node_id: Some("n1".into()),
            source_floor: Some(1),
            sanitized_hits: 0,
            ontology_mind: None,
        });
        s.set_branch_persona_state("n2", state);
        let _ = mgr.delete_session(&s.id);
        mgr.merge_and_save_sync_session(s)
            .expect("save seeded session");
    }

    let (bus, _rx) = EventBus::new(16);
    let run_res = mgr
        .run_persona_analyzer(&sess.id, None, &cfg, &bus)
        .await
        .expect("run_persona_analyzer completes cleanly even when contaminated output is blocked");
    assert_eq!(
        req_count.load(Ordering::SeqCst),
        1,
        "write-side block must make ZERO extra retry LLM calls"
    );
    assert_eq!(run_res["ranCount"].as_u64(), Some(0));

    let captured_reqs = req_bodies.lock().unwrap().clone();
    assert!(
        captured_reqs
            .iter()
            .any(|b| b.contains("严格主语与视角绑定") && b.contains("林晚") && b.contains("沈舟")),
        "sidecar analyzer prompt must include explicit subject/player perspective binding"
    );

    let after_write = mgr.get_session(&sess.id).expect("reload session");
    let persisted = after_write.resolve_branch_persona_state(Some("n2"));
    assert_eq!(
        persisted.entries[0].content,
        "林晚冷静观察沈舟是否如约现身，暂不显露底牌。",
        "contaminated output must NOT overwrite previous clean dossier"
    );

    // 3. Read/injection-side self-healing gate: persist a legacy contaminated dossier directly,
    //    then call `preview_prompt` and confirm it is blocked & recorded in `episodicContinuity`.
    {
        let mut s = mgr.get_session(&sess.id).expect("load session");
        let mut poisoned_state = TheaterBranchPersonaState::default();
        poisoned_state.entries.push(TheaterPersonaDossierEntry {
            id: "d_legacy_poison".into(),
            task_id: "ruby_linwan".into(),
            output_key: "林晚行动".into(),
            title: "林晚行动".into(),
            content: contaminated_text.into(),
            extra_keys: Vec::new(),
            group: "active".into(),
            enabled: true,
            constant: true,
            depth_override: None,
            order: 78,
            updated_at: 150,
            source_node_id: Some("n2".into()),
            source_floor: Some(2),
            sanitized_hits: 0,
            ontology_mind: None,
        });
        s.set_branch_persona_state("n2", poisoned_state);
        let _ = mgr.delete_session(&s.id);
        mgr.merge_and_save_sync_session(s)
            .expect("save legacy poisoned session");
    }

    let trace = mgr
        .preview_prompt(&sess.id, "我走进茶楼前厅。", &cfg, local_e5, &repo)
        .await
        .expect("preview_prompt");
    assert!(
        trace
            .messages
            .iter()
            .all(|m| !m.content.contains("逼她当着林晚的面")),
        "legacy contaminated dossier must be filtered before prompt assembly"
    );
    let ep_trace = trace
        .episodic_continuity
        .as_ref()
        .expect("episodic_continuity trace present");
    assert_eq!(ep_trace.blocked_perspective_dossiers.len(), 1);
    assert_eq!(ep_trace.blocked_perspective_dossiers[0].task_id, "ruby_linwan");
    assert_eq!(ep_trace.blocked_perspective_dossiers[0].subject_actor, "林晚");
    assert_eq!(ep_trace.blocked_perspective_dossiers[0].source_floor, Some(2));

    // Confirm locked camelCase JSON wire shape shared with Web Inspector.
    let serialized: Value = serde_json::to_value(&trace).expect("serialize trace");
    assert!(
        serialized.get("episodicContinuity").is_some(),
        "PromptAssemblyTrace must serialize under camelCase key `episodicContinuity`"
    );
    assert_eq!(
        serialized["episodicContinuity"]["blockedPerspectiveDossiers"][0]["subjectActor"]
            .as_str(),
        Some("林晚")
    );
}

#[tokio::test]
async fn p0_2_p0_3_multi_floor_invitation_arc_injects_compact_d1_cue_with_zero_llm_calls() {
    let ws = TempWorkspaceGuard::new("p0_2_p0_3_arc");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let cfg = RuntimeConfig::default();

    let (sess, _preset_id) =
        seed_session_with_player(&mgr, make_synthetic_card("card_arc", "林晚"), "沈舟");

    // Build a 28-floor branch:
    // - Floor 22: 林晚 invites 沈舟 to 二楼茶室
    // - Floor 27: 沈舟 arrives with companion 苏禾
    // - Floor 28: 林晚 urges entering 二楼茶室
    {
        let mut s = mgr.get_session(&sess.id).expect("load session");
        let mut nodes = Vec::new();
        for f in 1..=28usize {
            let id = format!("n{f}");
            let parent = (f > 1).then(|| format!("n{}", f - 1));
            let (ui, text) = match f {
                22 => (
                    Some("我查收了茶楼送来的便笺。"),
                    "信封里有一张简短的字条。\n<summary>林晚主动邀请沈舟今晚八点去二楼茶室详谈合作。</summary>",
                ),
                27 => (
                    Some("我与苏禾一同来到二楼茶室门外赴约。"),
                    "走廊尽头的灯笼微微晃动。\n<summary>沈舟在苏禾陪同下抵达二楼茶室门外，准备赴林晚的约。</summary>",
                ),
                28 => (
                    Some("我抬手轻叩茶室木门。"),
                    "门轴轻响，室内暖光透了出来。\n<summary>林晚推门迎上来，催促沈舟快进二楼茶室入座。</summary>",
                ),
                _ => (
                    Some("继续日常行程。"),
                    "港口的风穿过石阶，街市熙攘如常。",
                ),
            };
            nodes.push(make_story_node(&id, parent.as_deref(), ui, text));
        }
        s.story_nodes = nodes;
        s.active_leaf_id = Some("n28".into());
        s.turns = s.turns_for_node_path(Some("n28"));
        // Seed 苏禾 in branch persona entries so she is a known actor on the branch.
        let mut ps = TheaterBranchPersonaState::default();
        ps.entries.push(TheaterPersonaDossierEntry {
            id: "d_suhe".into(),
            task_id: "ruby_suhe".into(),
            output_key: "苏禾档案".into(),
            title: "苏禾档案".into(),
            content: "苏禾是沈舟的同行伙伴，行事机警。".into(),
            extra_keys: Vec::new(),
            group: "active".into(),
            enabled: false,
            constant: false,
            depth_override: None,
            order: 79,
            updated_at: 100,
            source_node_id: Some("n28".into()),
            source_floor: Some(28),
            sanitized_hits: 0,
            ontology_mind: None,
        });
        s.set_branch_persona_state("n28", ps);
        let _ = mgr.delete_session(&s.id);
        mgr.merge_and_save_sync_session(s)
            .expect("save 28-floor session");
    }

    // Floor 29 prompt preview (strictly zero LLM calls!).
    let trace = mgr
        .preview_prompt(
            &sess.id,
            "我迈步进入二楼茶室落座。",
            &cfg,
            local_e5,
            &repo,
        )
        .await
        .expect("preview_prompt at floor 29");

    let ep = trace
        .episodic_continuity
        .as_ref()
        .expect("episodic_continuity present");
    assert!(ep.injected, "active invitation arc must inject @D1 cue");
    assert!(
        ep.estimated_tokens > 0 && ep.estimated_tokens <= 800,
        "episodic cue must stay within <= 800 token cap, got {}",
        ep.estimated_tokens
    );
    let inv = ep
        .events
        .iter()
        .find(|e| e.kind == EpisodicEventKind::Invitation)
        .expect("invitation event present in trace");
    assert_eq!(inv.status, EpisodicEventStatus::InProgress);
    assert_eq!(inv.initiator.as_deref(), Some("林晚"));
    assert!(inv.targets.contains(&"沈舟".to_string()));
    assert!(inv.companions.contains(&"苏禾".to_string()));
    assert_eq!(inv.evidence_floors, vec![22, 27, 28]);

    // Verify the cue is injected near the tail (`@D1`) right before the current user input
    // (either as the immediately preceding message, or merged directly before the user text
    // inside the trailing message under role-merge strategies).
    let cue_idx = trace
        .messages
        .iter()
        .position(|m| m.source.contains("情节连续性锚点 (@D1)"))
        .expect("@D1 episodic continuity message must be present");
    assert!(
        cue_idx >= trace.messages.len().saturating_sub(2),
        "@D1 cue should land near the prompt tail, got idx={cue_idx} / len={}",
        trace.messages.len()
    );
    let cue_msg = &trace.messages[cue_idx];
    if let Some(user_pos) = cue_msg.content.find("我迈步进入二楼茶室落座。") {
        let cue_pos = cue_msg
            .content
            .find("近期情节连续性锚点")
            .expect("cue header inside merged trailing message");
        assert!(
            cue_pos < user_pos,
            "@D1 cue must appear before the current user input"
        );
    }
    assert!(cue_msg.content.contains("发起者：林晚"));
    assert!(cue_msg.content.contains("苏禾"));
    assert!(cue_msg.content.contains("22/27/28"));
}

#[tokio::test]
async fn p0_4_stale_dossier_lag_stamping_and_commit_monotonicity() {
    let ws = TempWorkspaceGuard::new("p0_4_stale_monotonic");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();

    let (sess, _preset_id) =
        seed_session_with_player(&mgr, make_synthetic_card("card_stale", "林晚"), "沈舟");

    // 1. Stale dossier lag stamping: floor-27 dossier injected while branch is at floor 29.
    {
        let mut s = mgr.get_session(&sess.id).expect("load session");
        let mut nodes = Vec::new();
        for f in 1..=29usize {
            let id = format!("n{f}");
            let parent = (f > 1).then(|| format!("n{}", f - 1));
            nodes.push(make_story_node(
                &id,
                parent.as_deref(),
                Some("推进一幕。"),
                &format!("第{f}幕正文推进。"),
            ));
        }
        s.story_nodes = nodes;
        s.active_leaf_id = Some("n29".into());
        s.turns = s.turns_for_node_path(Some("n29"));
        s.persona_analyzer_enabled = true;
        s.persona_analyzer_config = Some(make_single_subject_ruby_config("ruby_linwan", "林晚行动"));

        let mut st = TheaterBranchPersonaState::default();
        st.entries.push(TheaterPersonaDossierEntry {
            id: "d_f27".into(),
            task_id: "ruby_linwan".into(),
            output_key: "林晚行动".into(),
            title: "林晚行动".into(),
            content: "林晚在第27幕仍在等待消息。".into(),
            extra_keys: Vec::new(),
            group: "active".into(),
            enabled: true,
            constant: true,
            depth_override: None,
            order: 78,
            updated_at: 270,
            source_node_id: Some("n27".into()),
            source_floor: Some(27),
            sanitized_hits: 0,
            ontology_mind: None,
        });
        s.set_branch_persona_state("n27", st);
        let _ = mgr.delete_session(&s.id);
        mgr.merge_and_save_sync_session(s)
            .expect("save 29-floor session with stale floor-27 dossier");
    }

    let cfg_default = RuntimeConfig::default();
    let trace = mgr
        .preview_prompt(&sess.id, "继续交谈。", &cfg_default, local_e5, &repo)
        .await
        .expect("preview_prompt with stale dossier");
    let ep = trace
        .episodic_continuity
        .as_ref()
        .expect("episodic_continuity trace present");
    assert_eq!(ep.stale_dossier_count, 1);
    assert_eq!(ep.max_dossier_lag_floors, 2);
    assert!(
        trace.messages.iter().any(|m| {
            m.content.contains("[档案水位：第 27 幕，滞后最新第 29 幕 2 幕")
                && m.content.contains("一律以最新正文为准")
        }),
        "stale dossier injected at floor 29 must carry explicit staleness precedence banner"
    );

    // 2. Commit-time monotonicity: start a slow sidecar run at floor 27 (delays 350ms);
    //    while it is in flight, a newer floor-28 dossier is persisted on `n28`.
    //    When the slow floor-27 run finishes, `n28`'s floor-28 dossier MUST NOT be overwritten!
    let (addr, _hits, _bodies) =
        spawn_mock_sidecar_server("林晚在第27幕的旧分析结果。".into(), 350).await;
    let cfg_slow = mock_runtime_config(addr);
    {
        let mut s = mgr.get_session(&sess.id).expect("load session");
        s.active_leaf_id = Some("n27".into());
        s.turns = s.turns_for_node_path(Some("n27"));
        let _ = mgr.delete_session(&s.id);
        mgr.merge_and_save_sync_session(s)
            .expect("rewind active leaf to n27 for slow run");
    }

    let (bus, _rx) = EventBus::new(16);
    let mgr_bg = Arc::clone(&mgr);
    let sid_bg = sess.id.clone();
    let cfg_bg = cfg_slow.clone();
    let bus_bg = bus.clone();
    let slow_f27_handle = tokio::spawn(async move {
        mgr_bg
            .run_persona_analyzer(&sid_bg, None, &cfg_bg, &bus_bg)
            .await
    });

    // Give slow floor-27 run 80ms to enter HTTP flight, then advance branch & persist floor-28 dossier.
    tokio::time::sleep(std::time::Duration::from_millis(80)).await;
    {
        let mut s = mgr.get_session(&sess.id).expect("load session");
        s.active_leaf_id = Some("n28".into());
        s.turns = s.turns_for_node_path(Some("n28"));
        let mut st28 = TheaterBranchPersonaState::default();
        st28.entries.push(TheaterPersonaDossierEntry {
            id: "d_f28".into(),
            task_id: "ruby_linwan".into(),
            output_key: "林晚行动".into(),
            title: "林晚行动".into(),
            content: "林晚在第28幕已经当面澄清并邀约入座。".into(),
            extra_keys: Vec::new(),
            group: "active".into(),
            enabled: true,
            constant: true,
            depth_override: None,
            order: 78,
            updated_at: 280,
            source_node_id: Some("n28".into()),
            source_floor: Some(28),
            sanitized_hits: 0,
            ontology_mind: None,
        });
        s.set_branch_persona_state("n28", st28);
        let _ = mgr.delete_session(&s.id);
        mgr.merge_and_save_sync_session(s)
            .expect("persist newer floor-28 dossier");
    }

    let _ = slow_f27_handle.await.expect("join slow run");
    let final_sess = mgr.get_session(&sess.id).expect("reload final session");
    let n28_state = final_sess.resolve_branch_persona_state(Some("n28"));
    let entry_n28 = n28_state
        .entries
        .iter()
        .find(|e| e.task_id == "ruby_linwan")
        .expect("entry present on n28");
    assert_eq!(
        entry_n28.content,
        "林晚在第28幕已经当面澄清并邀约入座。",
        "slower earlier-floor (27) run must NEVER overwrite newer floor-28 dossier"
    );
    assert_eq!(entry_n28.source_floor, Some(28));
}

#[tokio::test]
async fn p0_2_settled_obligation_drops_out_of_active_episodic_cue_injection() {
    let ws = TempWorkspaceGuard::new("p0_2_settled_ob");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let cfg = RuntimeConfig::default();

    let (sess, _preset_id) =
        seed_session_with_player(&mgr, make_synthetic_card("card_ledger", "霍华德"), "沈舟");

    {
        let mut s = mgr.get_session(&sess.id).expect("load session");
        s.story_nodes = vec![
            make_story_node("n1", None, None, "开场：庄园账房灯火通明。"),
            make_story_node("n2", Some("n1"), Some("清点账册。"), "窗外雨声渐歇。"),
        ];
        s.active_leaf_id = Some("n2".into());
        s.turns = s.turns_for_node_path(Some("n2"));
        let _ = mgr.delete_session(&s.id);
        mgr.merge_and_save_sync_session(s)
            .expect("save ledger session");
    }

    // 1. Seed an open obligation on active branch.
    mgr.apply_ledger_op(
        &sess.id,
        "rcpt_ob_open".into(),
        LedgerOp::UpsertObligation {
            id: "ob_winery_loan".into(),
            title: "酒庄货款借据".into(),
            kind: LedgerObligationKind::Debt,
            creditor: "霍华德".into(),
            debtor: "沈舟".into(),
            unit: "G".into(),
            scale: 0,
            remaining: LedgerQuantityState::Known {
                amount: 300_000,
                scale: 0,
            },
            due_hint: Some("月底前".into()),
            extinguishes_rule_ids: Vec::new(),
            extinguishes_agenda_tags: Vec::new(),
            evidence_note: "签字确认30万G货款".into(),
        },
        "登记酒庄货款借据".into(),
    )
    .expect("seed open obligation");

    let trace_open = mgr
        .preview_prompt(&sess.id, "翻开账本下一页。", &cfg, local_e5.clone(), &repo)
        .await
        .expect("preview with open obligation");
    let ep_open = trace_open
        .episodic_continuity
        .as_ref()
        .expect("episodic trace open");
    assert!(ep_open.injected);
    assert_eq!(ep_open.active_event_count, 1);
    assert_eq!(ep_open.resolved_event_count, 0);
    assert!(trace_open
        .messages
        .iter()
        .any(|m| m.source.contains("情节连续性锚点 (@D1)") && m.content.contains("酒庄货款借据")));

    // 2. Fulfill/settle the obligation on active branch.
    mgr.apply_ledger_op(
        &sess.id,
        "rcpt_ob_settled".into(),
        LedgerOp::RecordSettlement {
            obligation_id: "ob_winery_loan".into(),
            resource_id: None,
            amount: 300_000,
            mark_fulfilled: true,
        },
        "全额汇款结清".into(),
    )
    .expect("settle obligation");

    let trace_settled = mgr
        .preview_prompt(&sess.id, "合上账本起身离开。", &cfg, local_e5, &repo)
        .await
        .expect("preview after obligation settled");
    let ep_settled = trace_settled
        .episodic_continuity
        .as_ref()
        .expect("episodic trace settled");
    assert!(
        !ep_settled.injected,
        "settled obligation must drop out of active episodic cue"
    );
    assert_eq!(ep_settled.estimated_tokens, 0);
    assert_eq!(ep_settled.active_event_count, 0);
    assert_eq!(ep_settled.resolved_event_count, 1);
    assert!(
        trace_settled
            .messages
            .iter()
            .all(|m| !m.source.contains("情节连续性锚点 (@D1)")),
        "no @D1 episodic cue message should be injected when zero active events remain"
    );
}
