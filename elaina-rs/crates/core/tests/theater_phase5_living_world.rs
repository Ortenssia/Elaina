//! Permanent Phase 5 End-to-End Living-World Integration Regression Suite.
//!
//! Covers:
//! 1. Cross-genre Phase 5A World Laws (Xianxia / Modern / Fantasy JSON parse,
//!    deterministic `source_fingerprint` cache hit, `user_edited` preservation on refresh,
//!    keyword-scoped projection into `WorldCuratedRule` firing inside `evaluate_world_inference`
//!    and `TheaterManager::preview_prompt` within `<= 120` chars / `<= 160` tokens with 0 extra LLM calls).
//! 2. Lean Phase 5B Obligation & Checked-`i64` Quantity State Machine (5 《真心为你》 branches,
//!    `Unknown != 0`, `receipt_id` idempotency, `ReverseReceipt`, `CardMvu` single-writer guard,
//!    branch-fork isolation, slim IPC `resource_ledger_summary` <= 32 KiB, and end-to-end
//!    extinguishing across both `evaluate_world_inference` and `evaluate_offstage_agendas`).
//! 3. Phase 5C/5D Hardening (8-active-agenda cap, `(evidence, recipient)` news dedup across
//!    reordered/multi-node evaluations, `ResourceShortage` cue emission from depleted ledger
//!    account, and asset-disposition authority guard).
//! 4. P0 Tail Fix (unconsumed `Outlet` lorebook entry containing `<UpdateVariable>` does NOT
//!    trigger `maybe_build_mvu_drift_reminder` in a multi-turn session).
//!
//! Strictly synthetic data only — zero private card text or real user saves.
//!
//! Run with:
//! `cargo test -p elaina-core --test theater_phase5_living_world`

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use elaina_core::domain::stage::{
    build_resource_ledger_summary, canonical_news_evidence_key,
    collect_extinguished_rule_and_agenda_ids, compute_world_laws_source_fingerprint,
    default_direct_narrative_preset, estimate_world_cue_tokens, evaluate_offstage_agendas,
    evaluate_world_inference, is_asset_disposition_intent, merge_user_edited_world_laws,
    parse_world_laws_distillation_json, project_ledger_world_premises,
    project_world_laws_to_curated_rules, replay_mind_journal_for_path,
    replay_resource_ledger_for_path, validate_and_append_ledger_entry, CharacterCard,
    CharacterVisualKind, InjectionPosition, LedgerEntry, LedgerObligationKind,
    LedgerObligationStatus, LedgerOp, LedgerOwner, LedgerQuantityState, LorebookEntry,
    LorebookPosition, LorebookSelectiveLogic, MemoryScope, OffstageEvaluationContext,
    OffstageTriggerKind, PresenceLevel, PromptBlock, PromptRole, StageBeat, StageSurface,
    TheaterMindActorRef, TheaterMindAgendaStatus, TheaterMindDelta, TheaterMindDeltaOp,
    TheaterMindJournal, TheaterResourceLedgerJournal, WorldAudienceScope, WorldCuratedPremise,
    WorldCuratedRule, WorldCuratedRuleScope, WorldInferenceInput, WorldInferenceKind,
    WorldLawItem, WorldPremiseKind, WorldPremiseRecord,
    OFFSTAGE_ACTIVE_AGENDA_CAP, RESOURCE_LEDGER_MAX_RECENT_RECEIPTS_IPC, STAGE_BEAT_SCHEMA_ID,
    THEATER_MIND_JOURNAL_SCHEMA_VERSION, WORLD_INFERENCE_MAX_CUE_CHARS,
    WORLD_INFERENCE_MAX_CUE_TOKENS,
};
use elaina_core::infra::database::sqlite_memory::SqliteMemoryRepository;
use elaina_core::infra::database::MemoryRepo;
use elaina_core::infra::embedding::local_e5::LocalE5Embedder;
use elaina_core::infra::loader::config::{
    ApiKeyRotationStrategy, ProviderApiType, ProviderConfig, RuntimeConfig,
};
use elaina_core::runtime::theater::{
    serialize_session_for_ipc, TheaterManager, TheaterMemoryTableUpdateMode, TheaterStoryNode,
    TheaterTurn,
};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

// ============================================================================
// Shared Isolated Fixtures & Loopback Mock OpenAI Server
// ============================================================================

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
            "elaina_phase5_{tag}_{}_{}",
            std::process::id(),
            nanos
        ));
        std::fs::create_dir_all(&root).expect("create isolated phase5 temp workspace");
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

fn disable_background_sidecars(mgr: &TheaterManager, session_id: &str) {
    let mut sess = mgr.get_session(session_id).expect("load session");
    sess.memory_table_enabled = false;
    sess.memory_table_auto_extract = false;
    sess.memory_table_update_mode = TheaterMemoryTableUpdateMode::Manual;
    sess.compaction.auto_archive_enabled = false;
    sess.compaction.history_rag_enabled = false;
    sess.persona_analyzer_enabled = false;
    sess.universal_status_config = None;
    let _ = mgr.delete_session(&sess.id);
    mgr.merge_and_save_sync_session(sess)
        .expect("persist sidecar-disabled session");
}

fn make_lore(
    id: &str,
    name: &str,
    keys: &[&str],
    content: &str,
    position: LorebookPosition,
    outlet_name: Option<&str>,
) -> LorebookEntry {
    LorebookEntry {
        id: id.into(),
        name: name.into(),
        keys: keys.iter().map(|k| (*k).to_string()).collect(),
        secondary_keys: Vec::new(),
        content: content.into(),
        priority: 20,
        order: 100,
        position,
        depth: 2,
        role: PromptRole::System,
        enabled: true,
        constant: keys.is_empty(),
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
        outlet_name: outlet_name.map(ToOwned::to_owned),
        delay_until_recursion: None,
        extensions: None,
    }
}

fn make_card(
    id: &str,
    name: &str,
    description: &str,
    scenario: &str,
    lorebook: Vec<LorebookEntry>,
) -> CharacterCard {
    CharacterCard {
        id: id.into(),
        name: name.into(),
        description: description.into(),
        scenario: scenario.into(),
        first_mes: format!("{name}整理好手头的记录，抬头看向来人。"),
        visual_kind: CharacterVisualKind::CardAvatar,
        memory_scope: MemoryScope::Isolated,
        lorebook,
        ..Default::default()
    }
}

fn make_story_node(
    id: &str,
    parent_id: Option<&str>,
    user_input: Option<&str>,
    assistant_display: &str,
    raw_output: Option<&str>,
    stat_data: Option<Value>,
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
                display_text: assistant_display.into(),
                speech_text: assistant_display.into(),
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
            stat_data: stat_data.clone(),
            raw_output: Some(raw_output.unwrap_or(assistant_display).to_string()),
            extra: serde_json::Map::new(),
            created_at: "2026-12-28T10:00:00Z".into(),
        },
        stat_data,
        memory_tables: None,
        variables: None,
        lorebook_state: None,
        chat_metadata: None,
        extra: serde_json::Map::new(),
        content_revision: 0,
        created_at: "2026-12-28T10:00:00Z".into(),
    }
}

fn mk_entry(receipt_id: &str, node_id: &str, op: LedgerOp) -> LedgerEntry {
    LedgerEntry {
        receipt_id: receipt_id.to_string(),
        node_id: node_id.to_string(),
        node_revision: 1,
        created_at: 1_760_000_000,
        op,
        note: String::new(),
    }
}

fn path_ids(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|s| (*s).to_string()).collect()
}

struct LoopbackJsonServer {
    addr: SocketAddr,
    captured_requests: Arc<Mutex<Vec<Value>>>,
    task: tokio::task::JoinHandle<()>,
}

impl LoopbackJsonServer {
    async fn start(replies: Vec<String>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind loopback json server");
        let addr = listener.local_addr().expect("loopback local_addr");
        let queue = Arc::new(Mutex::new(VecDeque::from(replies)));
        let captured_requests = Arc::new(Mutex::new(Vec::new()));
        let captured_clone = Arc::clone(&captured_requests);

        let task = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let _ = socket.set_nodelay(true);
                let reply_opt = queue.lock().unwrap().pop_front();
                let captured = Arc::clone(&captured_clone);
                tokio::spawn(async move {
                    let mut buf = Vec::with_capacity(8192);
                    let mut tmp = [0u8; 4096];
                    let mut header_end = None;
                    let mut content_len = 0usize;
                    loop {
                        let Ok(n) = socket.read(&mut tmp).await else {
                            return;
                        };
                        if n == 0 {
                            break;
                        }
                        buf.extend_from_slice(&tmp[..n]);
                        if header_end.is_none() {
                            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                                header_end = Some(pos + 4);
                                let header_str = String::from_utf8_lossy(&buf[..pos]);
                                for line in header_str.lines() {
                                    if let Some((k, v)) = line.split_once(':') {
                                        if k.trim().eq_ignore_ascii_case("content-length") {
                                            content_len = v.trim().parse::<usize>().unwrap_or(0);
                                        }
                                    }
                                }
                            }
                        }
                        if let Some(h_end) = header_end {
                            if buf.len() >= h_end + content_len {
                                break;
                            }
                        }
                    }
                    let body_json = header_end
                        .and_then(|h| serde_json::from_slice::<Value>(&buf[h..]).ok())
                        .unwrap_or_else(|| json!({}));
                    captured.lock().unwrap().push(body_json);

                    let (status_line, body) = match reply_opt {
                        Some(content) => (
                            "HTTP/1.1 200 OK",
                            json!({
                                "id": "chatcmpl-phase5-mock",
                                "object": "chat.completion",
                                "choices": [{
                                    "index": 0,
                                    "message": {
                                        "role": "assistant",
                                        "content": content
                                    },
                                    "finish_reason": "stop"
                                }]
                            })
                            .to_string(),
                        ),
                        None => (
                            "HTTP/1.1 500 Internal Server Error",
                            json!({"error": {"message": "mock reply queue exhausted"}}).to_string(),
                        ),
                    };
                    let resp = format!(
                        "{status_line}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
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

    fn request_count(&self) -> usize {
        self.captured_requests.lock().unwrap().len()
    }

    fn base_url(&self) -> String {
        format!("http://{}/v1", self.addr)
    }
}

impl Drop for LoopbackJsonServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn mock_sidecar_runtime_config(base_url: String) -> RuntimeConfig {
    let mut cfg = RuntimeConfig::default();
    cfg.providers.insert(
        "mock_phase5".to_string(),
        ProviderConfig {
            model_parameters: HashMap::new(),
            enabled_models: vec!["mock-sidecar-v1".to_string()],
            api_type: ProviderApiType::OpenaiChat,
            base_url,
            api_key: "sk-phase5-mock".to_string(),
            api_keys: Vec::new(),
            api_key_strategy: ApiKeyRotationStrategy::Failover,
            auto_prune_exhausted_keys: false,
            timeout_seconds: 15,
            max_tokens: 2048,
            temperature: 0.2,
        },
    );
    cfg.memory_primary.provider = "mock_phase5".to_string();
    cfg.memory_primary.model = "mock-sidecar-v1".to_string();
    cfg
}

// ============================================================================
// 1. Cross-Genre Phase 5A World Laws
// ============================================================================

#[test]
fn phase5a_cross_genre_world_laws_parse_fingerprint_user_edit_and_zero_llm_projection() {
    // --- Genre 1: Xianxia sect hierarchy ---
    let xianxia_lore_a = make_lore(
        "lore_sect_gate",
        "青云宗门规",
        &["内峰", "丹房"],
        "外门弟子未持长老玉牌不得擅入内峰丹房，违者罚没本月灵石配给。",
        LorebookPosition::BeforeChar,
        None,
    );
    let xianxia_lore_b = make_lore(
        "lore_spirit_stone",
        "灵石与筑基",
        &["筑基", "灵石"],
        "宗门大比前需上缴百枚下品灵石换取筑基丹凭证；长老暗中筛选亲传弟子名额。",
        LorebookPosition::BeforeChar,
        None,
    );
    let xianxia_card = make_card(
        "card_xianxia",
        "沈清秋",
        "青云宗外门执事，负责核验弟子玉牌与灵石配给。",
        "宗门秋试前夕，外门弟子陆续前往内峰报备。",
        vec![xianxia_lore_a.clone(), xianxia_lore_b.clone()],
    );

    // Order-independent deterministic SHA-256 fingerprint
    let fp_order_1 = compute_world_laws_source_fingerprint(
        &xianxia_card,
        &[
            ("lore:lore_sect_gate".into(), &xianxia_lore_a),
            ("lore:lore_spirit_stone".into(), &xianxia_lore_b),
        ],
    );
    let fp_order_2 = compute_world_laws_source_fingerprint(
        &xianxia_card,
        &[
            ("lore:lore_spirit_stone".into(), &xianxia_lore_b),
            ("lore:lore_sect_gate".into(), &xianxia_lore_a),
        ],
    );
    assert_eq!(fp_order_1, fp_order_2, "fingerprint must be order-independent");
    assert_eq!(fp_order_1.len(), 64, "SHA-256 hex digest must be 64 chars");

    let xianxia_raw = r#"```json
    {
      "laws": [
        {
          "id": "sect_inner_peak_gate",
          "title": "内峰玉牌禁制",
          "premise": "外门弟子未持长老玉牌不得擅入内峰丹房",
          "consequencePattern": "无玉牌强闯内峰丹房会被值守弟子拦下并扣罚本月灵石配给",
          "triggerKeywords": ["内峰", "丹房", "玉牌"],
          "audience": "public",
          "sourceIds": ["card:card_xianxia", "lore:lore_sect_gate"]
        },
        {
          "id": "elder_secret_quota",
          "title": "长老暗中定额",
          "premise": "宗门长老暗中预先拟定了亲传弟子名额",
          "consequencePattern": "外门大比结果以外的亲传归属仅在长老间暗中传阅",
          "triggerKeywords": ["大比", "亲传"],
          "audience": "public",
          "sourceIds": ["lore:lore_spirit_stone"]
        }
      ]
    }
    ```"#;
    let xianxia_valid_sources = vec![
        "card:card_xianxia".to_string(),
        "lore:lore_sect_gate".to_string(),
        "lore:lore_spirit_stone".to_string(),
    ];
    let xianxia_laws = parse_world_laws_distillation_json(xianxia_raw, &xianxia_valid_sources)
        .expect("parse xianxia world laws");
    assert_eq!(xianxia_laws.len(), 2);
    assert_eq!(xianxia_laws[0].audience, WorldAudienceScope::Public);
    assert_eq!(
        xianxia_laws[1].audience,
        WorldAudienceScope::Restricted,
        "secrecy marker '暗中' must force fail-closed Restricted audience"
    );

    // --- Genre 2: Modern city rent / workplace ---
    let modern_raw = r#"{
      "laws": [
        {
          "id": "city_rent_grace",
          "title": "月租账单宽限",
          "premise": "合租公寓房租每月5日结算，逾期3日将自动计收违约金",
          "consequencePattern": "房东会在结算日前后催核房租流水，逾期将触发违约提醒",
          "triggerKeywords": ["房租", "房东", "违约金"],
          "audience": "public",
          "sourceIds": ["card:card_modern", "lore:lore_apartment_lease"]
        },
        {
          "id": "office_attendance_rule",
          "title": "打卡与加班审批",
          "premise": "科技园区要求工作日9:30前刷卡，加班餐补需主管当日审批",
          "consequencePattern": "迟到未报备或未提交审批单将无法计入考勤与加班补贴",
          "triggerKeywords": ["打卡", "加班", "考勤"],
          "audience": "public",
          "sourceIds": ["lore:lore_company_handbook"]
        }
      ]
    }"#;
    let modern_laws = parse_world_laws_distillation_json(
        modern_raw,
        &[
            "card:card_modern".into(),
            "lore:lore_apartment_lease".into(),
            "lore:lore_company_handbook".into(),
        ],
    )
    .expect("parse modern world laws");
    assert_eq!(modern_laws.len(), 2);

    // --- Genre 3: Fantasy magic / longevity / property rights ---
    let fantasy_raw = r#"{
      "laws": [
        {
          "id": "arcane_recoil_cost",
          "title": "高阶施法媒介代价",
          "premise": "高阶星辉法术必须消耗对应纯度魔晶，否则反噬施法者魔力回路",
          "consequencePattern": "魔晶不足时强行施放高阶法术会引发魔力透支与短暂失能",
          "triggerKeywords": ["魔晶", "星辉法术", "高阶施法"],
          "audience": "public",
          "sourceIds": ["card:card_fantasy", "lore:lore_magic_cost"]
        },
        {
          "id": "elf_longevity_inheritance",
          "title": "长生种地产继承契约",
          "premise": "精灵长生种名下庄园百年才复核一次产权，短生种租户须持公证契约",
          "consequencePattern": "未办理市政公证的地产转让在长生种领主复核时不被承认",
          "triggerKeywords": ["庄园", "产权", "公证契约"],
          "audience": "public",
          "sourceIds": ["lore:lore_elf_charter"]
        }
      ]
    }"#;
    let fantasy_laws = parse_world_laws_distillation_json(
        fantasy_raw,
        &[
            "card:card_fantasy".into(),
            "lore:lore_magic_cost".into(),
            "lore:lore_elf_charter".into(),
        ],
    )
    .expect("parse fantasy world laws");
    assert_eq!(fantasy_laws.len(), 2);

    // --- User-edited preservation across refresh ---
    let mut edited_existing = modern_laws.clone();
    edited_existing[0].consequence_pattern = "用户自定义：房租可提前与房东协商分期，但不超过月底".into();
    edited_existing[0].user_edited = true;
    let refreshed_modern = vec![
        WorldLawItem {
            id: "city_rent_grace".into(),
            title: "月租账单宽限".into(),
            premise: "AI刷新后的新前提".into(),
            consequence_pattern: "AI刷新后的覆盖后果（不应覆盖 user_edited）".into(),
            trigger_keywords: vec!["房租".into()],
            audience: WorldAudienceScope::Public,
            source_ids: vec!["card:card_modern".into()],
            enabled: true,
            user_edited: false,
        },
        WorldLawItem {
            id: "metro_last_train".into(),
            title: "末班地铁时刻".into(),
            premise: "23:30 后地铁停运，跨区返程仅剩夜班巴士或网约车".into(),
            consequence_pattern: "深夜错失末班车需改乘夜班车或打车返程".into(),
            trigger_keywords: vec!["末班车".into(), "地铁".into()],
            audience: WorldAudienceScope::Public,
            source_ids: vec!["card:card_modern".into()],
            enabled: true,
            user_edited: false,
        },
    ];
    let merged = merge_user_edited_world_laws(&edited_existing, refreshed_modern);
    assert!(
        merged.iter().any(|l| l.id == "city_rent_grace"
            && l.user_edited
            && l.consequence_pattern.contains("用户自定义")),
        "user_edited law must survive refresh intact"
    );
    assert!(
        merged.iter().any(|l| l.id == "metro_last_train"),
        "new refreshed law must be appended alongside preserved user_edited law"
    );

    // --- Keyword-scoped projection + evaluate_world_inference within <=120 chars / <=160 tokens, 0 LLM calls ---
    let genre_cases: [(&str, &[WorldLawItem], &str, &str, &str); 3] = [
        (
            "xianxia",
            &xianxia_laws,
            "弟子走到内峰丹房门口，却发现没带玉牌。",
            "山脚集市今天卖糖葫芦，天气晴朗。",
            "灵石",
        ),
        (
            "modern",
            &modern_laws,
            "房东在群里发来本月房租账单，提醒别忘了核对。",
            "周末在公园散步喂鸽子。",
            "房租",
        ),
        (
            "fantasy",
            &fantasy_laws,
            "她掏出黯淡的魔晶准备强行咏唱高阶施法。",
            "港口酒馆里吟游诗人正在唱民谣。",
            "魔力",
        ),
    ];

    for (genre_name, laws, matching_scene, unrelated_scene, expected_fragment) in genre_cases {
        let matched_rules = project_world_laws_to_curated_rules(laws, matching_scene);
        assert!(
            !matched_rules.is_empty(),
            "{genre_name}: matching scene must project at least 1 curated rule"
        );
        let unrelated_rules = project_world_laws_to_curated_rules(laws, unrelated_scene);
        assert!(
            unrelated_rules.is_empty(),
            "{genre_name}: unrelated scene must NOT project keyword-gated laws"
        );

        let eval = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            node_id: format!("n_{genre_name}"),
            branch_origin: "n_0".into(),
            source_revision: "rev_1".into(),
            scene_text: matching_scene.into(),
            curated_rules: matched_rules,
            strict_token_budget: Some(WORLD_INFERENCE_MAX_CUE_TOKENS),
            ..Default::default()
        });
        assert!(
            eval.diagnostic.adopted,
            "{genre_name}: projected World Law must fire inside evaluate_world_inference, diag={:?}",
            eval.diagnostic
        );
        assert_eq!(eval.diagnostic.extra_model_requests, 0);
        let cue = &eval.candidate.as_ref().expect("emitted candidate").cue;
        assert!(
            cue.contains(expected_fragment),
            "{genre_name}: cue `{cue}` should contain `{expected_fragment}`"
        );
        assert!(
            cue.chars().count() <= WORLD_INFERENCE_MAX_CUE_CHARS,
            "{genre_name}: cue exceeds 120 chars: {}",
            cue.chars().count()
        );
        assert!(
            estimate_world_cue_tokens(cue) <= WORLD_INFERENCE_MAX_CUE_TOKENS,
            "{genre_name}: cue exceeds 160 tokens: {}",
            estimate_world_cue_tokens(cue)
        );
    }
}

#[tokio::test]
async fn phase5a_runtime_distill_fingerprint_cache_hit_user_edit_and_preview_zero_llm() {
    let ws = TempWorkspaceGuard::new("world_laws_runtime");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();

    let first_reply = json!({
        "laws": [
            {
                "id": "guild_curfew_gate",
                "title": "港务宵禁铁门",
                "premise": "日落后码头内港铁门落锁，无通行证的货车不得出港",
                "consequencePattern": "夜间无通行证前往内港会被门卫拦查并延迟装卸",
                "triggerKeywords": ["内港", "铁门", "通行证"],
                "audience": "public",
                "sourceIds": ["card:card_harbor_law", "lore:lore_harbor_gate"]
            }
        ]
    })
    .to_string();
    let refresh_reply = json!({
        "laws": [
            {
                "id": "guild_curfew_gate",
                "title": "港务宵禁铁门",
                "premise": "AI 刷新后的覆盖版本",
                "consequencePattern": "AI 刷新后的覆盖后果（不应覆盖已编辑条目）",
                "triggerKeywords": ["内港"],
                "audience": "public",
                "sourceIds": ["card:card_harbor_law"]
            },
            {
                "id": "tide_berth_window",
                "title": "潮汐靠泊窗口",
                "premise": "浅水码头仅在涨潮前后两小时允许深吃水货船靠岸",
                "consequencePattern": "退潮时大型货船只能在外锚地等待下一轮涨潮",
                "triggerKeywords": ["涨潮", "货船", "靠岸"],
                "audience": "public",
                "sourceIds": ["card:card_harbor_law"]
            }
        ]
    })
    .to_string();

    let mock_server = LoopbackJsonServer::start(vec![first_reply, refresh_reply]).await;
    let config = mock_sidecar_runtime_config(mock_server.base_url());

    let card = mgr
        .save_authored_card(
            make_card(
                "card_harbor_law",
                "港务巡检",
                "星港码头执勤官员，熟悉内港宵禁与潮汐调度。",
                "暮色降临，商队正赶往内港铁门。",
                vec![make_lore(
                    "lore_harbor_gate",
                    "星港码头条例",
                    &["内港", "铁门"],
                    "日落后内港铁门落锁，无通行证的货车一律禁止出港。",
                    LorebookPosition::BeforeChar,
                    None,
                )],
            ),
            None,
        )
        .expect("save card");

    // 1. First distill -> calls sidecar LLM once, caches with source_fingerprint.
    let res1 = mgr
        .distill_card_world_laws(&card.id, None, false, &config)
        .await
        .expect("first distill");
    assert_eq!(res1["cached"], false);
    assert_eq!(res1["generatedCount"], 1);
    assert_eq!(mock_server.request_count(), 1);

    let inspect = mgr.get_card_world_laws(&card.id).expect("get_card_world_laws");
    assert_eq!(inspect["isStale"], false);
    assert_eq!(inspect["cache"]["laws"].as_array().unwrap().len(), 1);

    // 2. Second distill without force_refresh -> fingerprint cache hit, 0 extra LLM calls!
    let res2 = mgr
        .distill_card_world_laws(&card.id, None, false, &config)
        .await
        .expect("cached distill");
    assert_eq!(res2["cached"], true);
    assert_eq!(
        mock_server.request_count(),
        1,
        "fingerprint cache hit must make 0 extra LLM calls"
    );

    // 3. Director edits the law via save_card_world_laws -> marks user_edited = true.
    let mut saved_laws: Vec<WorldLawItem> =
        serde_json::from_value(res2["cache"]["laws"].clone()).expect("deserialize laws");
    saved_laws[0].consequence_pattern = "导演自定义：无通行证进出内港铁门需登记担保人".into();
    let saved_res = mgr
        .save_card_world_laws(&card.id, saved_laws)
        .expect("save_card_world_laws");
    assert_eq!(saved_res["cache"]["laws"][0]["userEdited"], true);

    // 4. Force refresh -> makes 1 sidecar call, preserves user_edited law & appends new law.
    let res3 = mgr
        .distill_card_world_laws(&card.id, None, true, &config)
        .await
        .expect("force refresh distill");
    assert_eq!(res3["cached"], false);
    assert_eq!(mock_server.request_count(), 2);
    let merged_laws: Vec<WorldLawItem> =
        serde_json::from_value(res3["cache"]["laws"].clone()).expect("deserialize merged laws");
    assert!(
        merged_laws
            .iter()
            .any(|l| l.id == "guild_curfew_gate" && l.user_edited && l.consequence_pattern.contains("导演自定义")),
        "force_refresh must preserve user_edited law: {merged_laws:?}"
    );
    assert!(
        merged_laws.iter().any(|l| l.id == "tide_berth_window"),
        "force_refresh must include newly distilled law"
    );

    // 5. Per-turn preview_prompt projects cached World Law with ZERO extra LLM calls.
    let preset = mgr
        .save_preset(default_direct_narrative_preset())
        .expect("save builtin preset");
    let sess = mgr
        .create_session(&card.id, Some("World Laws Runtime Preview"), None)
        .expect("create session");
    disable_background_sidecars(&mgr, &sess.id);
    {
        let mut s = mgr.get_session(&sess.id).expect("load session");
        s.story_nodes = vec![
            make_story_node(
                "n0",
                None,
                None,
                "开场：暮色降临在星港码头。",
                None,
                None,
            ),
            make_story_node(
                "n1",
                Some("n0"),
                Some("商队已经把货车装满了。"),
                "港务巡检点亮铁灯，看向通往内港铁门的石道。",
                None,
                None,
            ),
        ];
        s.active_leaf_id = Some("n1".into());
        s.turns = s.turns_for_node_path(Some("n1"));
        s.preset_id = Some(preset.id.clone());
        s.world_inference_enabled = true;
        let _ = mgr.delete_session(&s.id);
        mgr.merge_and_save_sync_session(s)
            .expect("save session with world_inference_enabled");
    }

    let trace = mgr
        .preview_prompt(
            &sess.id,
            "我推着货车走向内港铁门，准备试着直接出去。",
            &config,
            local_e5,
            &repo,
        )
        .await
        .expect("preview_prompt with cached world laws");
    assert_eq!(
        mock_server.request_count(),
        2,
        "preview_prompt must NEVER call sidecar LLM"
    );
    let diag = trace
        .world_inference_trace
        .as_ref()
        .expect("world_inference_trace present");
    assert!(
        diag.adopted,
        "cached World Law must fire inside runtime preview_prompt, diag={diag:?}"
    );
    assert_eq!(diag.extra_model_requests, 0);
    let cue = diag.cue_preview.as_deref().expect("cue_preview");
    assert!(
        cue.contains("导演自定义") && cue.contains("通行证"),
        "projected cue must reflect preserved user-edited World Law: {cue}"
    );
    assert!(cue.chars().count() <= WORLD_INFERENCE_MAX_CUE_CHARS);
    assert!(estimate_world_cue_tokens(cue) <= WORLD_INFERENCE_MAX_CUE_TOKENS);
}

// ============================================================================
// 2. Lean Phase 5B Obligation & Checked-i64 Quantity State Machine
// ============================================================================

fn build_zhenxin_weini_trunk_journal() -> TheaterResourceLedgerJournal {
    let mut journal = TheaterResourceLedgerJournal::default();
    let trunk = path_ids(&["n0", "n1"]);

    validate_and_append_ledger_entry(
        &mut journal,
        &trunk,
        mk_entry(
            "rcpt_init_cash",
            "n0",
            LedgerOp::UpsertResource {
                id: "player_gold".into(),
                label: "手头资金".into(),
                unit: "G".into(),
                scale: 0,
                owner: LedgerOwner::TheaterManaged,
                balance: LedgerQuantityState::Known {
                    amount: 13_500,
                    scale: 0,
                },
                shortage_threshold: Some(1_000),
            },
        ),
    )
    .expect("init 13,500 G");

    validate_and_append_ledger_entry(
        &mut journal,
        &trunk,
        mk_entry(
            "rcpt_init_debt",
            "n1",
            LedgerOp::UpsertObligation {
                id: "ob_tavern_debt".into(),
                title: "酒馆债务".into(),
                kind: LedgerObligationKind::Debt,
                creditor: "银行代表".into(),
                debtor: "玩家".into(),
                unit: "G".into(),
                scale: 0,
                remaining: LedgerQuantityState::Known {
                    amount: 15_000,
                    scale: 0,
                },
                due_hint: Some("本月底前".into()),
                extinguishes_rule_ids: vec![
                    "rule_bank_debt_collection".into(),
                    "law:debt_deadline_law".into(),
                ],
                extinguishes_agenda_tags: vec!["debt_collect".into()],
                evidence_note: "酒馆翻修借款 15,000 G".into(),
            },
        ),
    )
    .expect("init 15,000 G debt");

    journal
}

#[test]
fn phase5b_zhenxin_weini_five_branches_invariants_and_slim_ipc() {
    let base = build_zhenxin_weini_trunk_journal();

    // --- Branch 1: 5,000 G partial pay ---
    let mut b1 = base.clone();
    let path_b1 = path_ids(&["n0", "n1", "b1_pay_5k"]);
    let (st1, applied1) = validate_and_append_ledger_entry(
        &mut b1,
        &path_b1,
        mk_entry(
            "rcpt_b1_5k",
            "b1_pay_5k",
            LedgerOp::RecordSettlement {
                obligation_id: "ob_tavern_debt".into(),
                resource_id: Some("player_gold".into()),
                amount: 5_000,
                mark_fulfilled: false,
            },
        ),
    )
    .expect("branch 1: 5,000 G partial pay");
    assert!(applied1);
    assert_eq!(st1.resources[0].balance.known_amount(), Some(8_500));
    assert_eq!(st1.obligations[0].remaining.known_amount(), Some(10_000));
    assert_eq!(st1.obligations[0].settled_total, 5_000);
    assert_eq!(
        st1.obligations[0].status,
        LedgerObligationStatus::PartiallySettled
    );

    // --- Branch 2: Extension ---
    let mut b2 = base.clone();
    let path_b2 = path_ids(&["n0", "n1", "b2_extend"]);
    let (st2, _) = validate_and_append_ledger_entry(
        &mut b2,
        &path_b2,
        mk_entry(
            "rcpt_b2_extend",
            "b2_extend",
            LedgerOp::ExtendDue {
                obligation_id: "ob_tavern_debt".into(),
                new_due_hint: "下月中旬".into(),
            },
        ),
    )
    .expect("branch 2: extension");
    assert_eq!(st2.resources[0].balance.known_amount(), Some(13_500));
    assert_eq!(st2.obligations[0].due_hint.as_deref(), Some("下月中旬"));
    assert_eq!(st2.obligations[0].status, LedgerObligationStatus::Open);

    // --- Branch 3: 10,000 G pay ---
    let mut b3 = base.clone();
    let path_b3 = path_ids(&["n0", "n1", "b3_pay_10k"]);
    let (st3, _) = validate_and_append_ledger_entry(
        &mut b3,
        &path_b3,
        mk_entry(
            "rcpt_b3_10k",
            "b3_pay_10k",
            LedgerOp::RecordSettlement {
                obligation_id: "ob_tavern_debt".into(),
                resource_id: Some("player_gold".into()),
                amount: 10_000,
                mark_fulfilled: false,
            },
        ),
    )
    .expect("branch 3: 10,000 G pay");
    assert_eq!(st3.resources[0].balance.known_amount(), Some(3_500));
    assert_eq!(st3.obligations[0].remaining.known_amount(), Some(5_000));
    assert_eq!(
        st3.obligations[0].status,
        LedgerObligationStatus::PartiallySettled
    );

    // --- Branch 4: 14,000 G overdraft against 13,500 G -> rejected atomically ---
    let mut b4 = base.clone();
    let path_b4 = path_ids(&["n0", "n1", "b4_overdraft"]);
    let before_len = b4.entries.len();
    let overdraft_err = validate_and_append_ledger_entry(
        &mut b4,
        &path_b4,
        mk_entry(
            "rcpt_b4_14k",
            "b4_overdraft",
            LedgerOp::RecordSettlement {
                obligation_id: "ob_tavern_debt".into(),
                resource_id: Some("player_gold".into()),
                amount: 14_000,
                mark_fulfilled: false,
            },
        ),
    )
    .expect_err("14,000 G overdraft against 13,500 G must be rejected");
    assert!(
        overdraft_err.contains("overdraft"),
        "expected overdraft error, got: {overdraft_err}"
    );
    assert_eq!(
        b4.entries.len(),
        before_len,
        "rejected overdraft must not mutate journal"
    );
    let st4 = replay_resource_ledger_for_path(&b4, &path_b4).expect("replay after overdraft");
    assert_eq!(st4.resources[0].balance.known_amount(), Some(13_500));
    assert_eq!(st4.obligations[0].remaining.known_amount(), Some(15_000));

    // --- Branch 5: Full discharge (earn 1,500 G + settle 15,000 G -> Fulfilled) ---
    let mut b5 = base.clone();
    let path_b5 = path_ids(&["n0", "n1", "b5_earn", "b5_discharge"]);
    validate_and_append_ledger_entry(
        &mut b5,
        &path_b5,
        mk_entry(
            "rcpt_b5_earn",
            "b5_earn",
            LedgerOp::AdjustResource {
                resource_id: "player_gold".into(),
                delta: 1_500,
            },
        ),
    )
    .expect("earn 1,500 G");
    let (st5, _) = validate_and_append_ledger_entry(
        &mut b5,
        &path_b5,
        mk_entry(
            "rcpt_b5_full",
            "b5_discharge",
            LedgerOp::RecordSettlement {
                obligation_id: "ob_tavern_debt".into(),
                resource_id: Some("player_gold".into()),
                amount: 15_000,
                mark_fulfilled: true,
            },
        ),
    )
    .expect("full discharge");
    assert_eq!(st5.resources[0].balance.known_amount(), Some(0));
    assert_eq!(st5.obligations[0].remaining.known_amount(), Some(0));
    assert_eq!(st5.obligations[0].status, LedgerObligationStatus::Fulfilled);

    // --- receipt_id idempotency ---
    let (st1_dup, applied_dup) = validate_and_append_ledger_entry(
        &mut b1,
        &path_b1,
        mk_entry(
            "rcpt_b1_5k",
            "b1_pay_5k",
            LedgerOp::RecordSettlement {
                obligation_id: "ob_tavern_debt".into(),
                resource_id: Some("player_gold".into()),
                amount: 5_000,
                mark_fulfilled: false,
            },
        ),
    )
    .expect("idempotent duplicate receipt");
    assert!(!applied_dup, "duplicate receipt_id must return applied_new = false");
    assert_eq!(st1_dup.resources[0].balance.known_amount(), Some(8_500));
    assert_eq!(st1_dup.obligations[0].remaining.known_amount(), Some(10_000));

    // --- ReverseReceipt ---
    let path_b1_rev = path_ids(&["n0", "n1", "b1_pay_5k", "b1_reverse"]);
    let (st1_rev, applied_rev) = validate_and_append_ledger_entry(
        &mut b1,
        &path_b1_rev,
        mk_entry(
            "rcpt_b1_rev",
            "b1_reverse",
            LedgerOp::ReverseReceipt {
                target_receipt_id: "rcpt_b1_5k".into(),
            },
        ),
    )
    .expect("reverse 5k settlement");
    assert!(applied_rev);
    assert_eq!(st1_rev.resources[0].balance.known_amount(), Some(13_500));
    assert_eq!(st1_rev.obligations[0].remaining.known_amount(), Some(15_000));
    assert_eq!(st1_rev.obligations[0].status, LedgerObligationStatus::Open);

    // --- Unknown != 0 & CardMvu single-writer guard ---
    let mut inv_journal = TheaterResourceLedgerJournal::default();
    let inv_path = path_ids(&["n0", "n1"]);
    validate_and_append_ledger_entry(
        &mut inv_journal,
        &inv_path,
        mk_entry(
            "rcpt_unknown_res",
            "n0",
            LedgerOp::UpsertResource {
                id: "mystery_purse".into(),
                label: "未清点钱袋".into(),
                unit: "G".into(),
                scale: 0,
                owner: LedgerOwner::TheaterManaged,
                balance: LedgerQuantityState::Unknown,
                shortage_threshold: Some(100),
            },
        ),
    )
    .expect("upsert Unknown balance");
    assert_eq!(LedgerQuantityState::Unknown.format_display("G"), "未知");
    assert_ne!(
        LedgerQuantityState::Unknown,
        LedgerQuantityState::Known {
            amount: 0,
            scale: 0
        }
    );
    assert!(
        validate_and_append_ledger_entry(
            &mut inv_journal,
            &inv_path,
            mk_entry(
                "rcpt_debit_unknown",
                "n1",
                LedgerOp::AdjustResource {
                    resource_id: "mystery_purse".into(),
                    delta: -10,
                },
            ),
        )
        .is_err(),
        "Unknown balance must reject direct debit"
    );
    let st_unknown = replay_resource_ledger_for_path(&inv_journal, &inv_path).unwrap();
    let (unknown_premises, _) = project_ledger_world_premises(&st_unknown, "n1");
    assert!(
        unknown_premises.is_empty(),
        "Unknown balance must NEVER emit ResourceShortage"
    );

    // CardMvu resource: ObserveMvuBalance allowed, direct AdjustResource/RecordSettlement rejected.
    validate_and_append_ledger_entry(
        &mut inv_journal,
        &inv_path,
        mk_entry(
            "rcpt_mvu_res",
            "n0",
            LedgerOp::UpsertResource {
                id: "mvu_gold".into(),
                label: "角色卡MVU金币".into(),
                unit: "G".into(),
                scale: 0,
                owner: LedgerOwner::CardMvu {
                    path: "玩家.持有金币".into(),
                },
                balance: LedgerQuantityState::Unknown,
                shortage_threshold: None,
            },
        ),
    )
    .expect("upsert CardMvu resource");
    let (st_mvu, _) = validate_and_append_ledger_entry(
        &mut inv_journal,
        &inv_path,
        mk_entry(
            "rcpt_mvu_obs",
            "n1",
            LedgerOp::ObserveMvuBalance {
                resource_id: "mvu_gold".into(),
                amount: 9_800,
            },
        ),
    )
    .expect("ObserveMvuBalance must succeed");
    assert_eq!(
        st_mvu
            .resources
            .iter()
            .find(|r| r.id == "mvu_gold")
            .unwrap()
            .balance
            .known_amount(),
        Some(9_800)
    );
    assert!(
        validate_and_append_ledger_entry(
            &mut inv_journal,
            &inv_path,
            mk_entry(
                "rcpt_mvu_debit",
                "n1",
                LedgerOp::AdjustResource {
                    resource_id: "mvu_gold".into(),
                    delta: -500,
                },
            ),
        )
        .is_err(),
        "CardMvu single-writer guard must reject AdjustResource"
    );
    validate_and_append_ledger_entry(
        &mut inv_journal,
        &inv_path,
        mk_entry(
            "rcpt_mvu_ob",
            "n1",
            LedgerOp::UpsertObligation {
                id: "ob_mvu_fee".into(),
                title: "行会税款".into(),
                kind: LedgerObligationKind::Debt,
                creditor: "税务官".into(),
                debtor: "玩家".into(),
                unit: "G".into(),
                scale: 0,
                remaining: LedgerQuantityState::Known {
                    amount: 500,
                    scale: 0,
                },
                due_hint: None,
                extinguishes_rule_ids: vec![],
                extinguishes_agenda_tags: vec![],
                evidence_note: String::new(),
            },
        ),
    )
    .expect("upsert obligation for CardMvu guard test");
    assert!(
        validate_and_append_ledger_entry(
            &mut inv_journal,
            &inv_path,
            mk_entry(
                "rcpt_mvu_settle_debit",
                "n1",
                LedgerOp::RecordSettlement {
                    obligation_id: "ob_mvu_fee".into(),
                    resource_id: Some("mvu_gold".into()),
                    amount: 500,
                    mark_fulfilled: true,
                },
            ),
        )
        .is_err(),
        "CardMvu single-writer guard must reject RecordSettlement debit"
    );

    // --- Branch-fork isolation ---
    let mut forked = build_zhenxin_weini_trunk_journal();
    let fork_a = path_ids(&["n0", "n1", "fork_a"]);
    let fork_b = path_ids(&["n0", "n1", "fork_b"]);
    validate_and_append_ledger_entry(
        &mut forked,
        &fork_a,
        mk_entry(
            "rcpt_fork_a_pay",
            "fork_a",
            LedgerOp::RecordSettlement {
                obligation_id: "ob_tavern_debt".into(),
                resource_id: Some("player_gold".into()),
                amount: 5_000,
                mark_fulfilled: false,
            },
        ),
    )
    .expect("fork A settlement");
    validate_and_append_ledger_entry(
        &mut forked,
        &fork_b,
        mk_entry(
            "rcpt_fork_b_ext",
            "fork_b",
            LedgerOp::ExtendDue {
                obligation_id: "ob_tavern_debt".into(),
                new_due_hint: "延至秋分".into(),
            },
        ),
    )
    .expect("fork B extension");

    let st_a = replay_resource_ledger_for_path(&forked, &fork_a).unwrap();
    let st_b = replay_resource_ledger_for_path(&forked, &fork_b).unwrap();
    assert_eq!(st_a.resources[0].balance.known_amount(), Some(8_500));
    assert_eq!(st_a.obligations[0].due_hint.as_deref(), Some("本月底前"));
    assert_eq!(st_b.resources[0].balance.known_amount(), Some(13_500));
    assert_eq!(st_b.obligations[0].due_hint.as_deref(), Some("延至秋分"));

    // --- Slim IPC resource_ledger_summary size <= 32 KiB after 120 entries ---
    let mut large_journal = build_zhenxin_weini_trunk_journal();
    let mut long_path = path_ids(&["n0", "n1"]);
    for i in 0..120 {
        let nid = format!("n_bulk_{i}");
        long_path.push(nid.clone());
        validate_and_append_ledger_entry(
            &mut large_journal,
            &long_path,
            mk_entry(
                &format!("rcpt_bulk_{i}"),
                &nid,
                LedgerOp::AdjustResource {
                    resource_id: "player_gold".into(),
                    delta: 10,
                },
            ),
        )
        .expect("bulk ledger entry");
    }
    let summary = build_resource_ledger_summary(&large_journal, &long_path);
    assert_eq!(summary.total_entry_count, 122);
    assert_eq!(
        summary.recent_entries.len(),
        RESOURCE_LEDGER_MAX_RECENT_RECEIPTS_IPC
    );
    let summary_bytes = serde_json::to_vec(&summary).expect("serialize summary").len();
    assert!(
        summary_bytes <= 32 * 1024,
        "IPC resource_ledger_summary exceeded 32 KiB: {summary_bytes} bytes"
    );

    // Also verify serialize_session_for_ipc emits slim `resourceLedgerSummary` and omits full journal.
    let ws = TempWorkspaceGuard::new("ledger_ipc_slim");
    let mgr = TheaterManager::new(&ws.root);
    let slim_card = mgr
        .save_authored_card(
            make_card("card_slim_ipc", "账房", "账房先生。", "酒馆。", Vec::new()),
            None,
        )
        .expect("save slim ipc card");
    let mut sess = mgr
        .create_session(&slim_card.id, Some("Slim Ledger IPC"), None)
        .expect("create session");
    sess.story_nodes = long_path
        .iter()
        .enumerate()
        .map(|(idx, nid)| {
            let parent = if idx == 0 {
                None
            } else {
                Some(long_path[idx - 1].as_str())
            };
            make_story_node(nid, parent, None, "推进一幕。", None, None)
        })
        .collect();
    sess.active_leaf_id = long_path.last().cloned();
    sess.resource_ledger = Some(large_journal);
    let ipc_val = serialize_session_for_ipc(&sess).expect("serialize_session_for_ipc");
    assert!(
        ipc_val.get("resourceLedger").is_none(),
        "full resourceLedger journal must NOT be sent over IPC"
    );
    let ipc_summary = ipc_val
        .get("resourceLedgerSummary")
        .expect("resourceLedgerSummary must be present on IPC session");
    let ipc_summary_bytes = serde_json::to_vec(ipc_summary).unwrap().len();
    assert!(
        ipc_summary_bytes <= 32 * 1024,
        "IPC session resourceLedgerSummary exceeded 32 KiB: {ipc_summary_bytes} bytes"
    );
    assert_eq!(
        ipc_summary["recentEntries"].as_array().unwrap().len(),
        RESOURCE_LEDGER_MAX_RECENT_RECEIPTS_IPC
    );
}

#[tokio::test]
async fn phase5b_end_to_end_obligation_fulfillment_extinguishes_world_inference_and_offstage_agendas()
{
    let ws = TempWorkspaceGuard::new("ledger_extinguish_e2e");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let config = RuntimeConfig::default();

    let preset = mgr
        .save_preset(default_direct_narrative_preset())
        .expect("save preset");
    let card = mgr
        .save_authored_card(
            make_card(
                "card_debt_e2e",
                "银行代表",
                "银行外勤代表，负责跟进酒馆欠款催收。",
                "酒馆正厅，欠款到期日临近。",
                vec![make_lore(
                    "lore_debt_notice",
                    "酒馆欠款通知",
                    &["酒馆", "债务"],
                    "酒馆欠款 15,000 G 尚未结清，银行代表将按约上门催收。",
                    LorebookPosition::BeforeChar,
                    None,
                )],
            ),
            None,
        )
        .expect("save card");

    // Cache a World Law tied to the debt obligation (`law:debt_pressure`).
    mgr.save_card_world_laws(
        &card.id,
        vec![WorldLawItem {
            id: "debt_pressure".into(),
            title: "银行上门催收".into(),
            premise: "酒馆债务逾期未清时银行代表会派人上门核催".into(),
            consequence_pattern: "只要酒馆债务未结清，银行代表就会照约上门催收欠款".into(),
            trigger_keywords: vec!["酒馆".into(), "债务".into(), "银行".into()],
            audience: WorldAudienceScope::Public,
            source_ids: vec!["card:card_debt_e2e".into(), "lore:lore_debt_notice".into()],
            enabled: true,
            user_edited: true,
        }],
    )
    .expect("save world law");

    // Also configure a manual curated rule (`rule_bank_debt_collection`).
    let manual_debt_rule = WorldCuratedRule {
        id: "rule_bank_debt_collection".into(),
        card_revision: String::new(),
        title: "酒馆催收规则".into(),
        premise_a: WorldCuratedPremise {
            id: "pa_debt".into(),
            source_id: "card:card_debt_e2e".into(),
            text: "酒馆存在未结清借款".into(),
        },
        premise_b: WorldCuratedPremise {
            id: "pb_debt".into(),
            source_id: "lore:lore_debt_notice".into(),
            text: "银行代表按约催收".into(),
        },
        scope: WorldCuratedRuleScope {
            audience: WorldAudienceScope::Public,
            place: None,
            era: None,
        },
        triggers: vec!["酒馆".into(), "债务".into()],
        weakest_consequence: "未结清的酒馆债务仍会引来银行代表催款。".into(),
        invalidating_evidence: Vec::new(),
        enabled: true,
        approved_by_director: true,
    };
    mgr.set_card_world_rules(&card.id, vec![manual_debt_rule.clone()])
        .expect("set manual curated rule");

    let sess = mgr
        .create_session(&card.id, Some("Debt Extinguish E2E"), None)
        .expect("create session");
    disable_background_sidecars(&mgr, &sess.id);

    // Seed 2-node branch + an active offstage debt-collection agenda tagged with `debt_collect`.
    let mind_journal = TheaterMindJournal {
        schema_version: THEATER_MIND_JOURNAL_SCHEMA_VERSION,
        actors: vec![TheaterMindActorRef {
            actor_id: "actor_bank_rep".into(),
            author_entity_id: None,
            canonical_name: "银行代表".into(),
            aliases: vec!["催收代表".into()],
            source: "card".into(),
            first_seen_node_id: Some("n0".into()),
        }],
        deltas: vec![TheaterMindDelta {
            id: "d_debt_agenda".into(),
            node_id: "n1".into(),
            actor_id: "actor_bank_rep".into(),
            base_revision: 0,
            revision: 1,
            ops: vec![TheaterMindDeltaOp::SuggestAction {
                agenda_id: "agenda_bank_debt_collect".into(),
                target_ids: vec!["loc_tavern".into()],
                intent: "前往酒馆上门催收未结清的欠款".into(),
                preconditions: vec![
                    "rule:story_time_deadline".into(),
                    "rule:player_absent".into(),
                    "tag:debt_collect".into(),
                    "observable:银行代表在酒馆门前留下催缴通知单".into(),
                ],
                authority: "world_rule".into(),
                time_window: Some("18:00-20:00".into()),
                story_deadline: Some("2小时".into()),
                status: TheaterMindAgendaStatus::Intent,
                evidence_ids: vec![],
                disclosed_to: vec![],
            }],
            request_id: "req_debt_agenda".into(),
            origin: "director".into(),
            source_fingerprint: None,
            created_at: 1_760_000_000,
        }],
        revision: 1,
        ..Default::default()
    };

    {
        let mut s = mgr.get_session(&sess.id).expect("load session");
        s.story_nodes = vec![
            make_story_node("n0", None, None, "开场：酒馆迎来月底核算。", None, None),
            make_story_node(
                "n1",
                Some("n0"),
                Some("我打开账本查看酒馆债务。"),
                "账本显示酒馆尚欠银行 15,000 G。",
                None,
                None,
            ),
        ];
        s.active_leaf_id = Some("n1".into());
        s.turns = s.turns_for_node_path(Some("n1"));
        s.preset_id = Some(preset.id.clone());
        s.world_inference_enabled = true;
        s.mind_journal = Some(mind_journal.clone());
        let _ = mgr.delete_session(&s.id);
        mgr.merge_and_save_sync_session(s)
            .expect("persist seeded debt session");
    }

    // Seed the open obligation via runtime IPC `apply_ledger_op`.
    let seed_res = mgr
        .apply_ledger_op(
            &sess.id,
            "rcpt_e2e_open_debt".into(),
            LedgerOp::UpsertObligation {
                id: "ob_tavern_debt".into(),
                title: "酒馆债务".into(),
                kind: LedgerObligationKind::Debt,
                creditor: "银行代表".into(),
                debtor: "玩家".into(),
                unit: "G".into(),
                scale: 0,
                remaining: LedgerQuantityState::Known {
                    amount: 15_000,
                    scale: 0,
                },
                due_hint: Some("本月底".into()),
                extinguishes_rule_ids: vec![
                    "rule_bank_debt_collection".into(),
                    "law:debt_pressure".into(),
                ],
                extinguishes_agenda_tags: vec!["debt_collect".into()],
                evidence_note: "酒馆借款合同".into(),
            },
            "登记酒馆债务".into(),
        )
        .expect("seed open obligation");
    assert_eq!(seed_res["appliedNew"], true);

    // BEFORE fulfillment: runtime preview_prompt MUST adopt the debt rule cue!
    let trace_before = mgr
        .preview_prompt(
            &sess.id,
            "我们今天在酒馆讨论银行债务催收的问题。",
            &config,
            local_e5.clone(),
            &repo,
        )
        .await
        .expect("preview before fulfillment");
    let diag_before = trace_before
        .world_inference_trace
        .as_ref()
        .expect("trace before fulfillment");
    assert!(
        diag_before.adopted,
        "open obligation must allow debt collection rule to fire, diag={diag_before:?}"
    );

    // FULFILL the obligation via `apply_ledger_op`!
    let fulfill_res = mgr
        .apply_ledger_op(
            &sess.id,
            "rcpt_e2e_fulfill".into(),
            LedgerOp::TransitionObligation {
                obligation_id: "ob_tavern_debt".into(),
                next_status: LedgerObligationStatus::Fulfilled,
            },
            "债务已全部结清".into(),
        )
        .expect("fulfill obligation");
    assert_eq!(fulfill_res["appliedNew"], true);
    assert_eq!(
        fulfill_res["summary"]["openObligations"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert_eq!(
        fulfill_res["summary"]["closedObligations"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // Duplicate receipt via `apply_ledger_op` is idempotent.
    let dup_res = mgr
        .apply_ledger_op(
            &sess.id,
            "rcpt_e2e_fulfill".into(),
            LedgerOp::TransitionObligation {
                obligation_id: "ob_tavern_debt".into(),
                next_status: LedgerObligationStatus::Fulfilled,
            },
            "重复点击".into(),
        )
        .expect("duplicate receipt idempotency");
    assert_eq!(dup_res["appliedNew"], false);

    // 1) Pure domain check: extinguished rule IDs & agenda tags collected cleanly.
    let updated_session = mgr.get_session(&sess.id).expect("reload session");
    let ledger_journal = updated_session
        .resource_ledger
        .as_ref()
        .expect("resource_ledger present");
    let ledger_state =
        replay_resource_ledger_for_path(ledger_journal, &path_ids(&["n0", "n1"])).unwrap();
    let (ext_rules, ext_tags) = collect_extinguished_rule_and_agenda_ids(&ledger_state);
    assert!(ext_rules.iter().any(|r| r == "rule_bank_debt_collection"));
    assert!(ext_rules.iter().any(|r| r == "law:debt_pressure"));
    assert!(ext_tags.iter().any(|t| t == "debt_collect"));

    // 2) Pure `evaluate_world_inference` with `extinguished_rule_ids`: immediately stops firing!
    let pure_wi_after = evaluate_world_inference(&WorldInferenceInput {
        enabled: true,
        node_id: "n1".into(),
        branch_origin: "n0".into(),
        source_revision: "rev_2".into(),
        scene_text: "我们今天在酒馆讨论银行债务催收的问题。".into(),
        curated_rules: vec![manual_debt_rule],
        extinguished_rule_ids: ext_rules.clone(),
        ..Default::default()
    });
    assert!(
        !pure_wi_after.diagnostic.adopted,
        "extinguished_rule_ids must stop curated debt rule from firing"
    );

    // 3) Runtime `preview_prompt` AFTER fulfillment: BOTH manual rule AND cached World Law stop firing!
    let trace_after = mgr
        .preview_prompt(
            &sess.id,
            "我们今天在酒馆讨论银行债务催收的问题。",
            &config,
            local_e5,
            &repo,
        )
        .await
        .expect("preview after fulfillment");
    let diag_after = trace_after
        .world_inference_trace
        .as_ref()
        .expect("trace after fulfillment");
    assert!(
        !diag_after.adopted,
        "fulfilled obligation must immediately extinguish both manual & World Law debt cues in runtime preview_prompt, diag={diag_after:?}"
    );

    // 4) Runtime offstage agenda cancellation triggered automatically by `apply_ledger_op`:
    let updated_mind = updated_session
        .mind_journal
        .as_ref()
        .expect("mind_journal present");
    let replayed_views = replay_mind_journal_for_path(
        updated_mind,
        &path_ids(&["n0", "n1"]),
        Some("actor_bank_rep"),
        true,
    );
    let debt_agenda = replayed_views
        .iter()
        .flat_map(|v| v.agendas.iter())
        .find(|a| a.id == "agenda_bank_debt_collect")
        .expect("debt collection agenda present");
    assert_eq!(
        debt_agenda.status,
        TheaterMindAgendaStatus::Cancelled,
        "apply_ledger_op must immediately cancel dependent debt-collection offstage agenda"
    );

    // 5) Pure `evaluate_offstage_agendas` with `extinguished_obligation_tags` even with a crossing story clock:
    let mut pure_mind = mind_journal;
    let report = evaluate_offstage_agendas(
        &mut pure_mind,
        &path_ids(&["n0", "n1", "n2"]),
        &OffstageEvaluationContext {
            node_id: "n2".into(),
            triggers: vec![OffstageTriggerKind::StoryTimeCrossed {
                previous_story_time: Some("18:00".into()),
                current_story_time: "20:30".into(),
                elapsed_story_minutes: Some(150),
            }],
            player_present: false,
            extinguished_obligation_tags: ext_tags,
            ..Default::default()
        },
    );
    assert!(
        report.settled.is_empty(),
        "extinguished obligation agenda must NEVER settle"
    );
    assert!(
        report.interrupted.iter().any(|i| {
            i.agenda_id == "agenda_bank_debt_collect"
                && i.status == TheaterMindAgendaStatus::Cancelled
                && i.reason == "obligation_extinguished"
        }),
        "expected obligation_extinguished cancellation, report={report:?}"
    );
}

// ============================================================================
// 3. Phase 5C/5D Hardening
// ============================================================================

#[test]
fn phase5cd_hardening_agenda_cap_news_dedup_resource_shortage_and_asset_disposition_guard() {
    // --- 3A. 8-active-agenda cap ---
    let mut cap_journal = TheaterMindJournal {
        schema_version: THEATER_MIND_JOURNAL_SCHEMA_VERSION,
        actors: vec![TheaterMindActorRef {
            actor_id: "actor_guild".into(),
            author_entity_id: None,
            canonical_name: "行会执事".into(),
            aliases: vec![],
            source: "card".into(),
            first_seen_node_id: Some("n0".into()),
        }],
        deltas: Vec::new(),
        revision: 0,
        ..Default::default()
    };
    for idx in 1..=11 {
        cap_journal.revision += 1;
        cap_journal.deltas.push(TheaterMindDelta {
            id: format!("d_cap_{idx}"),
            node_id: "n0".into(),
            actor_id: "actor_guild".into(),
            base_revision: cap_journal.revision - 1,
            revision: cap_journal.revision,
            ops: vec![TheaterMindDeltaOp::SuggestAction {
                agenda_id: format!("agenda_routine_{idx:02}"),
                target_ids: vec!["loc_hall".into()],
                intent: format!("例行商坊巡检与灯火核查 #{idx}"),
                preconditions: vec![
                    "rule:story_time_deadline".into(),
                    "rule:player_absent".into(),
                    format!("observable:商坊第 {idx} 号货栈挂起巡检木牌"),
                ],
                authority: "world_rule".into(),
                time_window: Some("18:00-20:00".into()),
                story_deadline: Some("2小时".into()),
                status: TheaterMindAgendaStatus::Intent,
                evidence_ids: vec![],
                disclosed_to: vec![],
            }],
            request_id: format!("req_cap_{idx}"),
            origin: "director".into(),
            source_fingerprint: None,
            created_at: 1_760_000_000 + idx as u64,
        });
    }

    let cap_report = evaluate_offstage_agendas(
        &mut cap_journal,
        &path_ids(&["n0", "n1"]),
        &OffstageEvaluationContext {
            node_id: "n1".into(),
            triggers: vec![OffstageTriggerKind::StoryTimeCrossed {
                previous_story_time: Some("18:00".into()),
                current_story_time: "20:15".into(),
                elapsed_story_minutes: Some(135),
            }],
            player_present: false,
            ..Default::default()
        },
    );
    assert_eq!(OFFSTAGE_ACTIVE_AGENDA_CAP, 8);
    assert_eq!(
        cap_report.settled.len(),
        OFFSTAGE_ACTIVE_AGENDA_CAP,
        "at most 8 active agendas may settle per evaluation"
    );
    let overflow_deferred: Vec<_> = cap_report
        .deferred
        .iter()
        .filter(|d| d.reason == "active_agenda_cap_exceeded")
        .collect();
    assert_eq!(
        overflow_deferred.len(),
        3,
        "remaining 3 agendas must be deferred with active_agenda_cap_exceeded"
    );

    // --- 3B. (evidence, recipient) news dedup across reordered & multi-node evaluations ---
    let mut news_journal = TheaterMindJournal {
        schema_version: THEATER_MIND_JOURNAL_SCHEMA_VERSION,
        actors: vec![TheaterMindActorRef {
            actor_id: "actor_merchant".into(),
            author_entity_id: None,
            canonical_name: "老周".into(),
            aliases: vec!["周掌柜".into()],
            source: "card".into(),
            first_seen_node_id: Some("n0".into()),
        }],
        ..Default::default()
    };
    assert_eq!(
        canonical_news_evidence_key("北门粮仓  已补齐小麦。"),
        canonical_news_evidence_key("北门粮仓 已补齐小麦!"),
        "canonical_news_evidence_key must normalize whitespace & trailing punctuation"
    );

    // Node n1: two equivalent triggers + one distinct trigger in order [A, B, A_variant]
    let r1 = evaluate_offstage_agendas(
        &mut news_journal,
        &path_ids(&["n0", "n1"]),
        &OffstageEvaluationContext {
            node_id: "n1".into(),
            triggers: vec![
                OffstageTriggerKind::NewsDelivered {
                    sender: "码头伙计".into(),
                    recipient: "老周".into(),
                    detail: "北门粮仓  已补齐小麦。".into(),
                    reliable: true,
                },
                OffstageTriggerKind::NewsDelivered {
                    sender: "巡夜更夫".into(),
                    recipient: "老周".into(),
                    detail: "东桥修缮完毕".into(),
                    reliable: true,
                },
                OffstageTriggerKind::NewsDelivered {
                    sender: "商行学徒".into(),
                    recipient: "周掌柜".into(),
                    detail: "北门粮仓 已补齐小麦！".into(),
                    reliable: true,
                },
            ],
            ..Default::default()
        },
    );
    assert_eq!(
        r1.news_propagations.len(),
        2,
        "duplicate (evidence, recipient) within same pass must dedup to 2 unique items"
    );

    // Node n2: reversed order of the same two news items -> 0 new duplicate beliefs!
    let r2 = evaluate_offstage_agendas(
        &mut news_journal,
        &path_ids(&["n0", "n1", "n2"]),
        &OffstageEvaluationContext {
            node_id: "n2".into(),
            triggers: vec![
                OffstageTriggerKind::NewsDelivered {
                    sender: "路人".into(),
                    recipient: "老周".into(),
                    detail: "东桥修缮完毕。".into(),
                    reliable: true,
                },
                OffstageTriggerKind::NewsDelivered {
                    sender: "码头伙计".into(),
                    recipient: "老周".into(),
                    detail: "北门粮仓 已补齐小麦".into(),
                    reliable: true,
                },
            ],
            ..Default::default()
        },
    );
    assert!(
        r2.news_propagations.is_empty(),
        "reordered multi-node evaluation must NOT emit duplicate (evidence, recipient) beliefs: {r2:?}"
    );
    let replayed_news = replay_mind_journal_for_path(
        &news_journal,
        &path_ids(&["n0", "n1", "n2"]),
        Some("actor_merchant"),
        true,
    );
    let total_beliefs: usize = replayed_news.iter().map(|v| v.beliefs.len()).sum();
    assert_eq!(
        total_beliefs,
        2,
        "total beliefs for actor_merchant must stay exactly 2 across multi-node replay"
    );

    // --- 3C. ResourceShortage cue emission from depleted ledger account ---
    let mut depleted_journal = TheaterResourceLedgerJournal::default();
    let dep_path = path_ids(&["n0", "n1"]);
    validate_and_append_ledger_entry(
        &mut depleted_journal,
        &dep_path,
        mk_entry(
            "rcpt_dep_res",
            "n0",
            LedgerOp::UpsertResource {
                id: "lantern_oil".into(),
                label: "备用灯油".into(),
                unit: "桶".into(),
                scale: 0,
                owner: LedgerOwner::TheaterManaged,
                balance: LedgerQuantityState::Known {
                    amount: 0,
                    scale: 0,
                },
                shortage_threshold: Some(1),
            },
        ),
    )
    .expect("upsert depleted resource");
    validate_and_append_ledger_entry(
        &mut depleted_journal,
        &dep_path,
        mk_entry(
            "rcpt_dep_ob",
            "n1",
            LedgerOp::UpsertObligation {
                id: "ob_lighthouse_oil".into(),
                title: "灯塔供油契约".into(),
                kind: LedgerObligationKind::SupplyContract,
                creditor: "灯塔守卫".into(),
                debtor: "玩家".into(),
                unit: "桶".into(),
                scale: 0,
                remaining: LedgerQuantityState::Known {
                    amount: 4,
                    scale: 0,
                },
                due_hint: Some("明晚前".into()),
                extinguishes_rule_ids: vec![],
                extinguishes_agenda_tags: vec![],
                evidence_note: "需按期供应4桶灯油".into(),
            },
        ),
    )
    .expect("upsert open supply obligation");
    let dep_state = replay_resource_ledger_for_path(&depleted_journal, &dep_path).unwrap();
    let (shortage_records, _) = project_ledger_world_premises(&dep_state, "n1");
    assert_eq!(shortage_records.len(), 1);
    assert_eq!(shortage_records[0].kind, WorldPremiseKind::ResourceShortage);

    let mut records = shortage_records.clone();
    records.push(WorldPremiseRecord {
        id: "cmt_lighthouse_oil".into(),
        source_id: "lore:lighthouse_contract".into(),
        source_revision: "n1".into(),
        subject_id: Some("ob_lighthouse_oil".into()),
        kind: WorldPremiseKind::PublicCommitment,
        audience: WorldAudienceScope::Public,
        disclosed_to: vec![],
        place: Some("灯塔".into()),
        entity_ids: vec!["ob_lighthouse_oil".into(), "灯塔守卫".into(), "桶".into()],
        year: None,
        month: None,
        day: None,
        end_month: None,
        end_day: None,
        weekday: None,
        resolved: false,
        text: "明晚前需向灯塔守卫交付 4 桶灯油".into(),
    });
    let active_sources = vec![
        shortage_records[0].source_id.clone(),
        "lore:lighthouse_contract".into(),
    ];
    let shortage_eval = evaluate_world_inference(&WorldInferenceInput {
        enabled: true,
        node_id: "n1".into(),
        branch_origin: "n0".into(),
        source_revision: "n1".into(),
        scene_place: Some("灯塔".into()),
        scene_text: "灯塔守卫询问明天交货的备用灯油准备得怎么样了。".into(),
        records,
        active_source_ids: active_sources,
        strict_token_budget: Some(WORLD_INFERENCE_MAX_CUE_TOKENS),
        ..Default::default()
    });
    assert!(
        shortage_eval.diagnostic.adopted,
        "depleted ledger ResourceShortage must adopt a world inference cue, diag={:?}",
        shortage_eval.diagnostic
    );
    assert!(matches!(
        shortage_eval.diagnostic.kind,
        Some(WorldInferenceKind::Obligation | WorldInferenceKind::Dependency)
    ));
    let shortage_cue = &shortage_eval
        .candidate
        .as_ref()
        .expect("shortage candidate")
        .cue;
    assert!(shortage_cue.chars().count() <= WORLD_INFERENCE_MAX_CUE_CHARS);
    assert!(estimate_world_cue_tokens(shortage_cue) <= WORLD_INFERENCE_MAX_CUE_TOKENS);

    // --- 3D. Asset-disposition authority guard ---
    assert!(is_asset_disposition_intent("直接扣除玩家 5000 金币抵债", "world_rule"));
    assert!(is_asset_disposition_intent("常规催收", "direct_debit"));
    assert!(is_asset_disposition_intent("seize asset from player vault", "world_rule"));
    assert!(!is_asset_disposition_intent("傍晚按时打烊并挂起休息木牌", "world_rule"));

    let mut asset_journal = TheaterMindJournal {
        schema_version: THEATER_MIND_JOURNAL_SCHEMA_VERSION,
        actors: vec![TheaterMindActorRef {
            actor_id: "actor_bailiff".into(),
            author_entity_id: None,
            canonical_name: "执达官".into(),
            aliases: vec![],
            source: "card".into(),
            first_seen_node_id: Some("n0".into()),
        }],
        deltas: vec![TheaterMindDelta {
            id: "d_asset_seize".into(),
            node_id: "n0".into(),
            actor_id: "actor_bailiff".into(),
            base_revision: 0,
            revision: 1,
            ops: vec![TheaterMindDeltaOp::SuggestAction {
                agenda_id: "agenda_seize_player_gold".into(),
                target_ids: vec!["player".into()],
                intent: "趁玩家不在强行扣除玩家账户 5,000 G 存款".into(),
                preconditions: vec![
                    "rule:story_time_deadline".into(),
                    "rule:player_absent".into(),
                    "observable:账簿少了一笔资金".into(),
                ],
                authority: "world_rule".into(),
                time_window: Some("18:00-20:00".into()),
                story_deadline: Some("2小时".into()),
                status: TheaterMindAgendaStatus::Intent,
                evidence_ids: vec![],
                disclosed_to: vec![],
            }],
            request_id: "req_asset_seize".into(),
            origin: "director".into(),
            source_fingerprint: None,
            created_at: 1_760_000_000,
        }],
        revision: 1,
        ..Default::default()
    };
    let asset_report = evaluate_offstage_agendas(
        &mut asset_journal,
        &path_ids(&["n0", "n1"]),
        &OffstageEvaluationContext {
            node_id: "n1".into(),
            triggers: vec![OffstageTriggerKind::StoryTimeCrossed {
                previous_story_time: Some("18:00".into()),
                current_story_time: "20:30".into(),
                elapsed_story_minutes: Some(150),
            }],
            player_present: false,
            ..Default::default()
        },
    );
    assert!(
        asset_report.settled.is_empty(),
        "asset-disposition agenda must NEVER settle"
    );
    assert!(
        asset_report.deferred.iter().any(|d| {
            d.agenda_id == "agenda_seize_player_gold" && d.reason == "asset_disposition_blocked"
        }),
        "expected asset_disposition_blocked deferral, report={asset_report:?}"
    );
}

// ============================================================================
// 4. P0 Tail Fix: Unconsumed Outlet <UpdateVariable> Does Not Trigger Drift Reminder
// ============================================================================

#[tokio::test]
async fn p0_tail_fix_unconsumed_outlet_update_variable_does_not_trigger_mvu_drift_reminder() {
    let ws = TempWorkspaceGuard::new("mvu_outlet_p0");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let config = RuntimeConfig::default();

    // Card has ONLY an `Outlet` lorebook entry containing `<UpdateVariable>`.
    let outlet_mvu_entry = make_lore(
        "lore_mvu_outlet_only",
        "MVU 变量更新规则（Outlet）",
        &[],
        "每次回复末尾必须输出 <UpdateVariable>_.set('状态.地点', '广场');</UpdateVariable> <StatusPlaceHolderImpl/>",
        LorebookPosition::Outlet,
        Some("mvu_rules"),
    );
    let card = mgr
        .save_authored_card(
            make_card(
                "card_mvu_outlet",
                "见微",
                "记录城镇日常的书吏。",
                "静谧的午后书房。",
                vec![outlet_mvu_entry],
            ),
            None,
        )
        .expect("save mvu outlet card");

    // Preset A: does NOT reference `{{outlet::mvu_rules}}` anywhere -> Outlet is unconsumed!
    let mut preset_unconsumed = default_direct_narrative_preset();
    preset_unconsumed.id = "preset_mvu_unconsumed".into();
    preset_unconsumed.name = "Preset Without Outlet Macro".into();
    let preset_unconsumed = mgr
        .save_preset(preset_unconsumed)
        .expect("save unconsumed preset");

    // Preset B (positive control): explicitly consumes `{{outlet::mvu_rules}}` in a prompt block!
    let mut preset_consumed = default_direct_narrative_preset();
    preset_consumed.id = "preset_mvu_consumed".into();
    preset_consumed.name = "Preset With Outlet Macro".into();
    preset_consumed.prompts.push(PromptBlock {
        id: "blk_consume_mvu_outlet".into(),
        name: "Consume MVU Outlet".into(),
        identifier: "consumeMvuOutlet".into(),
        role: PromptRole::System,
        content: "{{outlet::mvu_rules}}".into(),
        enabled: true,
        marker: false,
        injection_position: InjectionPosition::Relative,
        injection_depth: 0,
        injection_order: 100,
        forbid_overrides: false,
    });
    let preset_consumed = mgr
        .save_preset(preset_consumed)
        .expect("save consumed preset");

    let sess = mgr
        .create_session(&card.id, Some("MVU Outlet P0 Multi-Turn"), None)
        .expect("create session");
    disable_background_sidecars(&mgr, &sess.id);

    let active_stat = Some(json!({
        "状态": {
            "地点": "书房",
            "心情": "平静"
        }
    }));

    // Multi-turn session (3 stage turns) where the latest turn's `raw_output` omitted `<UpdateVariable>`.
    let seed_with_preset = |preset_id: &str| {
        let mut s = mgr.get_session(&sess.id).expect("load session");
        s.story_nodes = vec![
            make_story_node(
                "n0",
                None,
                None,
                "第1幕：书房里墨香淡淡。",
                Some("第1幕：书房里墨香淡淡。"),
                active_stat.clone(),
            ),
            make_story_node(
                "n1",
                Some("n0"),
                Some("今天整理了哪些卷宗？"),
                "第2幕：我把上午收到的商队清单归档好了。",
                Some("第2幕：我把上午收到的商队清单归档好了。"),
                active_stat.clone(),
            ),
            make_story_node(
                "n2",
                Some("n1"),
                Some("那我们去院子里透透气吧。"),
                "第3幕：她合上册子，随你一同推开木门。",
                Some("第3幕：她合上册子，随你一同推开木门。"),
                active_stat.clone(),
            ),
        ];
        s.active_leaf_id = Some("n2".into());
        s.turns = s.turns_for_node_path(Some("n2"));
        s.preset_id = Some(preset_id.to_string());
        s.world_inference_enabled = false;
        let _ = mgr.delete_session(&s.id);
        mgr.merge_and_save_sync_session(s)
            .expect("persist multi-turn mvu outlet session");
    };

    // Case A: Unconsumed Outlet -> MUST NOT trigger MVU drift reminder!
    seed_with_preset(&preset_unconsumed.id);
    let trace_unconsumed = mgr
        .preview_prompt(
            &sess.id,
            "院子里的风很轻，我们继续聊。",
            &config,
            local_e5.clone(),
            &repo,
        )
        .await
        .expect("preview with unconsumed outlet");
    let full_unconsumed: String = trace_unconsumed
        .messages
        .iter()
        .map(|m| m.content.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        !full_unconsumed.contains("[系统协议补强]")
            && !trace_unconsumed
                .lorebook_hits
                .iter()
                .any(|h| h.entry_id == "__elaina_mvu_drift_reminder__"),
        "unconsumed Outlet <UpdateVariable> entry MUST NOT trigger maybe_build_mvu_drift_reminder"
    );

    // Case B (positive control): Consumed Outlet (`{{outlet::mvu_rules}}`) -> DOES trigger MVU drift reminder!
    seed_with_preset(&preset_consumed.id);
    let trace_consumed = mgr
        .preview_prompt(
            &sess.id,
            "院子里的风很轻，我们继续聊。",
            &config,
            local_e5,
            &repo,
        )
        .await
        .expect("preview with consumed outlet");
    let full_consumed: String = trace_consumed
        .messages
        .iter()
        .map(|m| m.content.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        full_consumed.contains("[系统协议补强]")
            && trace_consumed
                .lorebook_hits
                .iter()
                .any(|h| h.entry_id == "__elaina_mvu_drift_reminder__"),
        "consumed Outlet <UpdateVariable> entry SHOULD trigger maybe_build_mvu_drift_reminder when latest turn drifted"
    );
}

#[tokio::test]
async fn phase51_play_mode_inheritance_budget_tiers_and_inspector_runtime_status() {
    let ws = TempWorkspaceGuard::new("phase51_play_mode_runtime");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let config = RuntimeConfig::default();

    let debt_entry = make_lore(
        "lore_debt_1",
        "债务规则",
        &["酒庄"],
        "银行每月十五日核查30万G遗留到期债务。",
        LorebookPosition::AfterChar,
        None,
    );
    let card = mgr
        .save_authored_card(
            make_card(
                "card_phase51_manor",
                "庄园测试卡",
                "中世纪酒庄背景",
                "静谧账房。",
                vec![debt_entry],
            ),
            None,
        )
        .expect("save phase51 card");

    // 1. Existing session starts in Original mode with Standard budget.
    let existing = mgr
        .create_session(&card.id, Some("既有存档"), None)
        .expect("create existing session");
    assert_eq!(existing.play_mode, elaina_core::domain::stage::TheaterPlayMode::Original);
    assert_eq!(existing.budget_tier, elaina_core::domain::stage::TheaterBudgetTier::Standard);
    assert!(!existing.world_inference_enabled);

    // 2. Switch a second session to Immersive mode -> enables world & 4-part consciousness (cycle 4)
    //    and persists per-card inheritance without mutating `existing`.
    let active = mgr
        .create_session(&card.id, Some("新开体验"), None)
        .expect("create second session");
    let updated = mgr
        .update_session_play_mode_and_budget(
            &active.id,
            Some(elaina_core::domain::stage::TheaterPlayMode::Immersive),
            None,
        )
        .expect("switch to immersive");
    assert_eq!(updated.play_mode, elaina_core::domain::stage::TheaterPlayMode::Immersive);
    assert_eq!(updated.budget_tier, elaina_core::domain::stage::TheaterBudgetTier::Standard);
    assert!(updated.world_inference_enabled);
    assert!(updated.persona_analyzer_enabled);
    assert_eq!(
        updated
            .persona_analyzer_config
            .as_ref()
            .and_then(|c| c.template_id.as_deref()),
        Some("living_mind_four")
    );
    assert_eq!(
        updated.persona_analyzer_config.as_ref().map(|c| c.cycle_length),
        Some(4)
    );

    // Existing session MUST remain untouched!
    let existing_after = mgr.get_session(&existing.id).expect("reload existing");
    assert_eq!(existing_after.play_mode, elaina_core::domain::stage::TheaterPlayMode::Original);
    assert!(!existing_after.world_inference_enabled);

    // 3. A brand-new session on the same card automatically inherits Immersive + Standard!
    let inherited = mgr
        .create_session(&card.id, Some("继承新档"), None)
        .expect("create inherited session");
    assert_eq!(inherited.play_mode, elaina_core::domain::stage::TheaterPlayMode::Immersive);
    assert_eq!(inherited.budget_tier, elaina_core::domain::stage::TheaterBudgetTier::Standard);
    assert!(inherited.world_inference_enabled);
    assert!(inherited.persona_analyzer_enabled);

    // 4. `preview_prompt` populates `trace.runtime_status` and `trace.output_reserve_tokens`.
    let trace = mgr
        .preview_prompt(&inherited.id, "今天账房情况如何？", &config, local_e5, &repo)
        .await
        .expect("preview prompt with runtime_status");
    let rs = trace
        .runtime_status
        .as_ref()
        .expect("runtime_status must be populated");
    assert_eq!(rs.play_mode, elaina_core::domain::stage::TheaterPlayMode::Immersive);
    assert_eq!(rs.budget_tier, elaina_core::domain::stage::TheaterBudgetTier::Standard);
    assert!(rs.world_enabled);
    assert!(rs.consciousness_enabled);
    assert_eq!(rs.consciousness_cycle, 4);
    assert_eq!(rs.extra_model_calls, 0);
    assert!(rs.context_budget_tokens >= 64_000);
    assert!(rs.output_reserve_tokens >= 1_024);

    // 5. `get_card_world_laws_with_options` returns zero-cost distillation preview.
    let laws_payload = mgr
        .get_card_world_laws_with_options(&card.id, Some(&inherited.id), None)
        .expect("get_card_world_laws_with_options");
    assert_eq!(laws_payload["preview"]["eligibleEntryCount"].as_u64(), Some(1));
    assert_eq!(laws_payload["preview"]["includedEntryCount"].as_u64(), Some(1));
    assert_eq!(laws_payload["preview"]["coveragePct"].as_u64(), Some(100));

    // 6. Card-native RUBY tasks MUST NOT be overwritten when switching Play Modes.
    let mut ruby_card = make_card(
        "card_ruby_protect",
        "RUBY 保护测试卡",
        "带内嵌 RUBY 面板的角色卡",
        "初始场景",
        vec![],
    );
    let mut ruby_cfg = elaina_core::domain::stage::default_universal_persona_analyzer_config();
    ruby_cfg.template_id = None;
    ruby_cfg.enabled_by_default = true;
    ruby_cfg.source_label = "自定义 RUBY 方案".into();
    ruby_cfg.tasks = vec![elaina_core::domain::stage::TheaterPersonaAnalyzerTask {
        id: "ruby_task_28".into(),
        enabled: true,
        display_name: "关系台账".into(),
        cycle_positions: vec![4],
        prompt_key: "【关系台账分析】".into(),
        prompt_template: String::new(),
        output_key: "关系台账".into(),
        extra_keys: vec![],
        output_var_name: "task_28_Output".into(),
        output_constant: true,
        position: 0,
        depth: 4,
        order: 140,
        manual_only: false,
        read_chat_vars: true,
        read_tag_mode: String::new(),
        read_tags: vec![],
    }];
    ruby_card.ruby_analyzer_config = Some(ruby_cfg);
    let saved_ruby = mgr
        .save_authored_card(ruby_card, None)
        .expect("save ruby card");
    let ruby_sess = mgr
        .create_session(&saved_ruby.id, Some("RUBY 保护会话"), None)
        .expect("create ruby session");
    assert!(ruby_sess.persona_analyzer_enabled);

    let ruby_immersive = mgr
        .update_session_play_mode_and_budget(
            &ruby_sess.id,
            Some(elaina_core::domain::stage::TheaterPlayMode::Immersive),
            None,
        )
        .expect("switch ruby session to immersive");
    assert!(ruby_immersive.world_inference_enabled);
    assert!(ruby_immersive.persona_analyzer_enabled);
    assert_eq!(
        ruby_immersive
            .persona_analyzer_config
            .as_ref()
            .and_then(|c| c.tasks.first())
            .map(|t| t.id.as_str()),
        Some("ruby_task_28"),
        "switching to Immersive must preserve card-native RUBY tasks"
    );

    let ruby_back_orig = mgr
        .update_session_play_mode_and_budget(
            &ruby_sess.id,
            Some(elaina_core::domain::stage::TheaterPlayMode::Original),
            None,
        )
        .expect("switch ruby session back to original");
    assert!(!ruby_back_orig.world_inference_enabled);
    assert!(
        ruby_back_orig.persona_analyzer_enabled,
        "switching RUBY card back to Original must keep its native RUBY analyzer enabled"
    );
}
