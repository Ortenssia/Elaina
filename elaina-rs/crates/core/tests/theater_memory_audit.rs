//! Permanent Phase 5.2B Synthetic Integration Suite:
//! Memory Accuracy, Double-Escaped Regex Repair, Tier-Aware Evicted RAG & Per-Turn Memory Audit.
//!
//! Strictly synthetic data only — zero private card text or real user saves.
//! Covers all 5 Phase 5.2B fixes end-to-end:
//! 1. P0-1: `<details><summary>` UI foldout exclusion + bounded prose signal retention alongside
//!    sibling top-level `<summary>` tags.
//! 2. P0-2: Initiator-only non-merge guard (disjoint targets / locations / schedules stay distinct)
//!    and softened `@D1` episodic cue framing deferring to latest prose.
//! 3. P0-3: Conservative double-escaped JS regex repair (`修剪小总结`, `minDepth=24`) leaving
//!    `<details><summary>` foldouts untouched and never corrupting literal-backslash regexes.
//! 4. P1-1: Tier-aware evicted-history RAG budgets (`Light` 3/1800, `Standard` 5/3600, `Deep`
//!    7/5400) and head+tail preservation on >2,500-char evicted turns.
//! 5. P1-2: Per-turn `memoryAudit` telemetry on `PromptAssemblyTrace` (retained, evicted,
//!    depth-compressed, RAG-recalled, episodic source floors, dossier count, history token budget
//!    & usage, and exact camelCase JSON contract).
//!
//! Run with:
//! `cargo test --manifest-path E:\Elaina\elaina-rs\Cargo.toml -p elaina-core --test theater_memory_audit`

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use elaina_core::domain::stage::{
    default_direct_narrative_preset, extract_inline_summary_tag, sanitize_scene_constraints,
    strip_details_blocks, CharacterCard, CharacterVisualKind, EpisodicEventKind, MemoryScope,
    PresenceLevel, RegexPlacement, RegexScript, StageBeat, StageSurface,
    TheaterBranchPersonaState, TheaterBudgetTier, TheaterPersonaDossierEntry, UserPersona,
    SCENE_CONSTRAINTS_MAX_ITEMS, SCENE_CONSTRAINT_MAX_CHARS, STAGE_BEAT_SCHEMA_ID,
};
use elaina_core::infra::database::sqlite_memory::SqliteMemoryRepository;
use elaina_core::infra::database::MemoryRepo;
use elaina_core::infra::embedding::local_e5::LocalE5Embedder;
use elaina_core::infra::loader::config::RuntimeConfig;
use elaina_core::runtime::theater::{TheaterManager, TheaterStoryNode, TheaterTurn};
use elaina_core::service::performance::history_rag::{
    truncate_head_tail_chars, HistoryRagBudget, HistoryRagCandidate, HistoryRagConfig,
    HybridHistoryRetriever, RecalledHistoryExcerpt,
};
use elaina_core::service::performance::regex_engine::{
    apply_regex_scripts, apply_regex_scripts_with_depth, repair_double_escaped_js_regex_pattern,
};
use serde_json::Value;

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
            "elaina_p52b_{tag}_{}_{}",
            std::process::id(),
            nanos
        ));
        std::fs::create_dir_all(&root).expect("create isolated phase5.2b temp workspace");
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
        description: format!("{name}是临江旧书斋的掌柜，行事克制谨慎。"),
        personality: "冷静、克制、守信".into(),
        scenario: "雨雾中的临江古街书斋".into(),
        first_mes: format!("{name}合上手中的旧账簿，抬眼望向檐外的雨幕。"),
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

fn seed_session_with_player(
    mgr: &TheaterManager,
    card: CharacterCard,
    player_name: &str,
    custom_preset: Option<elaina_core::domain::stage::TheaterPreset>,
) -> elaina_core::runtime::theater::TheaterSession {
    let card_id = card.id.clone();
    mgr.save_authored_card(card, None)
        .expect("save synthetic card");
    let persona = UserPersona {
        id: format!("persona_{player_name}"),
        name: player_name.into(),
        description: "受托查账的商行顾问".into(),
        avatar_path: None,
        updated_at: "2026-01-01T00:00:00Z".into(),
    };
    let saved_persona = mgr.save_persona(persona).expect("save user persona");
    mgr.set_default_persona(&saved_persona.id)
        .expect("set default user persona");
    let preset_id = if let Some(preset) = custom_preset {
        Some(
            mgr.save_preset(preset)
                .expect("save custom synthetic preset")
                .id,
        )
    } else {
        None
    };
    let mut sess = mgr
        .create_session(&card_id, None, None)
        .expect("create synthetic session");
    if let Some(pid) = preset_id {
        sess.preset_id = Some(pid);
        let _ = mgr.delete_session(&sess.id);
        mgr.merge_and_save_sync_session(sess.clone())
            .expect("bind custom preset to synthetic session");
    }
    sess
}

fn double_escaped_summary_pruner_script(min_depth: usize) -> RegexScript {
    RegexScript {
        id: "prune_summary_double_escaped".into(),
        name: "修剪小总结".into(),
        enabled: true,
        find_regex:
            "/[\\\\s\\\\S]*?(?<!<details>\\\\s*)<summary>([\\\\s\\\\S]*?)<\\\\/summary>[\\\\s\\\\S]*/g"
                .into(),
        replace_string: "<summary>$1</summary>".into(),
        placement: vec![RegexPlacement::AiOutput],
        markdown_only: false,
        prompt_only: true,
        run_on_edit: false,
        min_depth: Some(min_depth),
        max_depth: None,
        trim_strings: Vec::new(),
        substitute_regex: 0,
    }
}

#[tokio::test]
async fn p0_1_details_summary_excluded_while_prose_and_sibling_summary_preserved() {
    // 1. Direct pure-domain check: `<details><summary>` never counts as story summary,
    //    while a sibling top-level `<summary>` is extracted cleanly without UI header bleed.
    let foldout_only = concat!(
        "林晚合上折扇，轻声邀请沈舟今晚八点去临江茶馆商议航线。\n",
        "<details><summary>点击展开角色状态</summary><div>好感：65 / 精力：90</div></details>"
    );
    assert_eq!(
        extract_inline_summary_tag(foldout_only),
        None,
        "<details><summary> UI foldout must NOT produce a bogus story summary"
    );
    assert!(
        !strip_details_blocks(foldout_only).contains("点击展开角色状态"),
        "strip_details_blocks must remove UI foldout headers"
    );
    assert!(
        strip_details_blocks(foldout_only).contains("临江茶馆"),
        "strip_details_blocks must keep surrounding story prose intact"
    );

    let foldout_plus_sibling = concat!(
        "<details open><summary>点击展开角色状态</summary>",
        "<details><summary>嵌套背包面板</summary><div>铜钥匙 x1</div></details>",
        "</details>\n",
        "林晚答应沈舟明天上午在码头归还银怀表。\n",
        "<summary>众人清点行李，准备次日出行。</summary>"
    );
    assert_eq!(
        extract_inline_summary_tag(foldout_plus_sibling).as_deref(),
        Some("众人清点行李，准备次日出行。"),
        "sibling top-level <summary> must be extracted cleanly without foldout header bleed"
    );

    // 2. End-to-end TheaterManager::preview_prompt check:
    //    - Floor 1 has `<details><summary>点击展开角色状态</summary>...</details>` + invitation prose.
    //    - Floor 2 has `<details><summary>点击展开角色状态</summary>...</details>` + short top-level
    //      `<summary>` + promise prose (verifying prose extraction is NOT skipped when `<summary>` exists).
    let ws = TempWorkspaceGuard::new("p0_1_details");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let cfg = RuntimeConfig::default();

    let sess = seed_session_with_player(&mgr, make_synthetic_card("card_p01", "林晚"), "沈舟", None);
    {
        let mut s = mgr.get_session(&sess.id).expect("load session");
        s.story_nodes = vec![
            make_story_node("n1", None, Some("我走进书斋打招呼。"), foldout_only),
            make_story_node(
                "n2",
                Some("n1"),
                Some("我询问怀表的下落。"),
                foldout_plus_sibling,
            ),
        ];
        s.active_leaf_id = Some("n2".into());
        s.turns = s.turns_for_node_path(Some("n2"));
        let _ = mgr.delete_session(&s.id);
        mgr.merge_and_save_sync_session(s)
            .expect("save p0_1 session");
    }

    let trace = mgr
        .preview_prompt(&sess.id, "我点头记下明天的安排。", &cfg, local_e5, &repo)
        .await
        .expect("preview_prompt for P0-1");

    let ep = trace
        .episodic_continuity
        .as_ref()
        .expect("episodic_continuity trace present");
    assert!(ep.injected, "prose events should inject @D1 episodic cue");

    // UI foldout text must NEVER bleed into any extracted event or the @D1 cue.
    for ev in &ep.events {
        assert!(
            !ev.title.contains("点击展开角色状态")
                && !ev
                    .latest_update
                    .as_deref()
                    .unwrap_or("")
                    .contains("点击展开角色状态")
                && !ev.title.contains("嵌套背包面板"),
            "foldout UI header leaked into episodic event: {ev:?}"
        );
    }

    // Floor 1 invitation in prose (despite `<details><summary>`) must be extracted.
    assert!(
        ep.events
            .iter()
            .any(|e| e.kind == EpisodicEventKind::Invitation && e.evidence_floors.contains(&1)),
        "expected Invitation extracted from Floor 1 prose alongside <details><summary>, got: {:?}",
        ep.events
    );
    // Floor 2 promise in prose (despite sibling short `<summary>`) must ALSO be extracted.
    assert!(
        ep.events
            .iter()
            .any(|e| e.kind == EpisodicEventKind::Promise && e.evidence_floors.contains(&2)),
        "prose extraction must NOT be skipped when a sibling <summary> exists, got: {:?}",
        ep.events
    );

    let cue_msg = trace
        .messages
        .iter()
        .find(|m| m.source.contains("情节连续性锚点 (@D1)"))
        .expect("@D1 cue message present");
    assert!(!cue_msg.content.contains("点击展开角色状态"));
    assert!(!cue_msg.content.contains("嵌套背包面板"));
}

#[tokio::test]
async fn p0_2_initiator_only_non_merge_and_soft_d1_cue_framing() {
    let ws = TempWorkspaceGuard::new("p0_2_non_merge");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let cfg = RuntimeConfig::default();

    let sess = seed_session_with_player(&mgr, make_synthetic_card("card_p02", "林晚"), "沈舟", None);

    // 8-floor branch:
    // - Floor 5: 林晚 invites 沈舟 to 餐厅 on 周一
    // - Floor 8: 林晚 invites 苏禾 to 图书馆 on 周五
    {
        let mut s = mgr.get_session(&sess.id).expect("load session");
        let mut nodes = Vec::new();
        for f in 1..=8usize {
            let id = format!("n{f}");
            let parent = (f > 1).then(|| format!("n{}", f - 1));
            let (ui, text) = match f {
                5 => (
                    Some("我核对了下周的日程安排。"),
                    "书斋窗外飘过一阵晚风。\n<summary>林晚邀请沈舟周一去餐厅共进晚餐。</summary>",
                ),
                8 => (
                    Some("苏禾顺路来书斋还书。"),
                    "桌上的煤油灯轻轻摇曳。\n<summary>林晚邀请苏禾周五去图书馆查资料。</summary>",
                ),
                _ => (
                    Some("继续整理书架。"),
                    "临江街市渐次安静下来，远处传来更声。",
                ),
            };
            nodes.push(make_story_node(&id, parent.as_deref(), ui, text));
        }
        s.story_nodes = nodes;
        s.active_leaf_id = Some("n8".into());
        s.turns = s.turns_for_node_path(Some("n8"));

        // Register 苏禾 as a known actor on the branch (disabled dossier so she doesn't inject noise).
        let mut ps = TheaterBranchPersonaState::default();
        ps.entries.push(TheaterPersonaDossierEntry {
            id: "d_suhe".into(),
            task_id: "ruby_suhe".into(),
            output_key: "苏禾档案".into(),
            title: "苏禾档案".into(),
            content: "苏禾是书斋常客，精于文献整理。".into(),
            extra_keys: Vec::new(),
            group: "active".into(),
            enabled: false,
            constant: false,
            depth_override: None,
            order: 79,
            updated_at: 100,
            source_node_id: Some("n8".into()),
            source_floor: Some(8),
            sanitized_hits: 0,
            ontology_mind: None,
        });
        s.set_branch_persona_state("n8", ps);
        let _ = mgr.delete_session(&s.id);
        mgr.merge_and_save_sync_session(s)
            .expect("save p0_2 8-floor session");
    }

    let trace = mgr
        .preview_prompt(&sess.id, "我整理好笔记准备离开。", &cfg, local_e5, &repo)
        .await
        .expect("preview_prompt for P0-2");

    let ep = trace
        .episodic_continuity
        .as_ref()
        .expect("episodic_continuity present");
    assert!(ep.injected);
    assert_eq!(
        ep.active_event_count, 2,
        "same initiator A inviting B (restaurant/Mon) and C (library/Fri) MUST stay 2 distinct events, got: {:?}",
        ep.events
    );
    assert_eq!(ep.events.len(), 2);

    let has_monday_restaurant = ep.events.iter().any(|e| {
        e.kind == EpisodicEventKind::Invitation
            && e.initiator.as_deref() == Some("林晚")
            && e.targets.contains(&"沈舟".to_string())
            && !e.targets.contains(&"苏禾".to_string())
            && e.location.as_deref() == Some("餐厅")
            && e.scheduled_time.as_deref() == Some("周一")
            && e.evidence_floors == vec![5]
    });
    let has_friday_library = ep.events.iter().any(|e| {
        e.kind == EpisodicEventKind::Invitation
            && e.initiator.as_deref() == Some("林晚")
            && e.targets.contains(&"苏禾".to_string())
            && !e.targets.contains(&"沈舟".to_string())
            && e.location.as_deref() == Some("图书馆")
            && e.scheduled_time.as_deref() == Some("周五")
            && e.evidence_floors == vec![8]
    });
    assert!(
        has_monday_restaurant,
        "missing Floor 5 Monday restaurant invitation: {:?}",
        ep.events
    );
    assert!(
        has_friday_library,
        "missing Floor 8 Friday library invitation: {:?}",
        ep.events
    );

    // Verify softened `@D1` cue framing explicitly defers to latest story prose.
    let cue_msg = trace
        .messages
        .iter()
        .find(|m| m.source.contains("情节连续性锚点 (@D1)"))
        .expect("@D1 cue message present");
    assert!(
        cue_msg.content.contains("近期情节线索参考")
            && cue_msg.content.contains("仅供连贯性参考")
            && cue_msg.content.contains("一律以最新正文为准"),
        "expected softened reference-only @D1 cue header deferring to latest prose, got: {}",
        cue_msg.content
    );
}

#[tokio::test]
async fn p0_3_double_escaped_depth_compression_regex_repairs_safely_end_to_end() {
    // 1. Direct verification of repair helper + depth-bounded script execution + literal-backslash safety.
    let double_escaped_inner =
        r"[\\s\\S]*?(?<!<details>\\s*)<summary>([\\s\\S]*?)<\\/summary>[\\s\\S]*";
    let expected_single_escaped =
        r"[\s\S]*?(?<!<details>\s*)<summary>([\s\S]*?)<\/summary>[\s\S]*";
    assert_eq!(
        repair_double_escaped_js_regex_pattern(double_escaped_inner).as_deref(),
        Some(expected_single_escaped)
    );
    assert_eq!(
        repair_double_escaped_js_regex_pattern(expected_single_escaped),
        None,
        "already single-escaped pattern must not be rewritten"
    );
    assert_eq!(
        repair_double_escaped_js_regex_pattern(r"C:\\Users\\\w+"),
        None,
        "legitimate Windows literal-backslash regex must NEVER be corrupted"
    );
    assert_eq!(
        repair_double_escaped_js_regex_pattern(r"\\\\"),
        None,
        "literal backslash pattern must NEVER be corrupted"
    );

    let pruner = double_escaped_summary_pruner_script(24);
    let scripts = vec![pruner.clone()];

    let deep_turn_text = concat!(
        "这是一段较长的历史剧情描写，详述了港口夜雾与账簿核对过程。\n",
        "<details><summary>点击展开角色状态</summary><div>心情：平静</div></details>\n",
        "<summary>第2幕摘要：林晚交付港口旧图。</summary>\n",
        "余韵尾声。"
    );
    // Depth 23 (< minDepth=24): untouched.
    let rep_shallow = apply_regex_scripts_with_depth(
        deep_turn_text,
        &scripts,
        RegexPlacement::AiOutput,
        false,
        Some(23),
    );
    assert!(rep_shallow.warnings.is_empty());
    assert_eq!(rep_shallow.output, deep_turn_text);
    assert!(rep_shallow.applied_names.is_empty());

    // Depth 24 (>= minDepth=24): repairs & compresses to standalone `<summary>`, ignoring `<details><summary>`.
    let rep_deep = apply_regex_scripts_with_depth(
        deep_turn_text,
        &scripts,
        RegexPlacement::AiOutput,
        false,
        Some(24),
    );
    assert!(rep_deep.warnings.is_empty());
    assert_eq!(
        rep_deep.output,
        "<summary>第2幕摘要：林晚交付港口旧图。</summary>"
    );
    assert_eq!(rep_deep.applied_names, vec!["修剪小总结"]);

    // Foldout-only turn at depth 26: untouched!
    let foldout_only = "长段正文描写。\n<details>\n  <summary>点击展开角色状态</summary>\n  <div>体力：88</div>\n</details>";
    let rep_foldout = apply_regex_scripts_with_depth(
        foldout_only,
        &scripts,
        RegexPlacement::AiOutput,
        false,
        Some(26),
    );
    assert!(rep_foldout.warnings.is_empty());
    assert_eq!(rep_foldout.output, foldout_only);
    assert!(rep_foldout.applied_names.is_empty());

    // Literal-backslash regexes continue matching real backslashes cleanly.
    let literal_scripts = vec![
        RegexScript {
            id: "lit_win_path".into(),
            name: "WinPath".into(),
            enabled: true,
            find_regex: r"/C:\\Users\\\w+/g".into(),
            replace_string: "<USER_DIR>".into(),
            placement: vec![RegexPlacement::PromptOnly],
            markdown_only: false,
            prompt_only: true,
            run_on_edit: false,
            min_depth: None,
            max_depth: None,
            trim_strings: Vec::new(),
            substitute_regex: 0,
        },
        RegexScript {
            id: "lit_double_bs".into(),
            name: "DoubleBS".into(),
            enabled: true,
            find_regex: r"/\\\\/g".into(),
            replace_string: "/".into(),
            placement: vec![RegexPlacement::PromptOnly],
            markdown_only: false,
            prompt_only: true,
            run_on_edit: false,
            min_depth: None,
            max_depth: None,
            trim_strings: Vec::new(),
            substitute_regex: 0,
        },
    ];
    let rep_lit = apply_regex_scripts(
        r"dir=C:\Users\elaina raw=\\",
        &literal_scripts,
        RegexPlacement::PromptOnly,
        false,
    );
    assert!(rep_lit.warnings.is_empty());
    assert_eq!(rep_lit.output, "dir=<USER_DIR> raw=/");

    // 2. End-to-end TheaterManager::preview_prompt with 16 turns (32 history messages, so Floor 1..3
    //    exceed ST depth >= 24) and the double-escaped `修剪小总结` script enabled in the preset.
    let ws = TempWorkspaceGuard::new("p0_3_e2e");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let cfg = RuntimeConfig::default();

    let mut preset = default_direct_narrative_preset();
    preset.id = "preset_p03_double_escaped".into();
    preset.builtin = false;
    preset.name = "P0-3 Double-Escaped Pruner Preset".into();
    preset.sampling.context_budget_tokens = Some(64_000);
    preset.regex_scripts = vec![double_escaped_summary_pruner_script(24)];

    let sess = seed_session_with_player(
        &mgr,
        make_synthetic_card("card_p03", "林晚"),
        "沈舟",
        Some(preset),
    );
    {
        let mut s = mgr.get_session(&sess.id).expect("load session");
        let mut nodes = Vec::new();
        for f in 1..=16usize {
            let id = format!("n{f}");
            let parent = (f > 1).then(|| format!("n{}", f - 1));
            let text = match f {
                1 => concat!(
                    "第1幕冗长铺垫正文，用于验证深层正则压缩是否成功生效。\n",
                    "<details><summary>点击展开角色状态</summary><div>值：10</div></details>\n",
                    "<summary>第1幕真实小总结：取得北门通行印信。</summary>"
                )
                .to_string(),
                2 => concat!(
                    "第2幕纯折叠状态栏正文，没有任何顶层剧情摘要，深层压缩不得误伤此幕。\n",
                    "<details><summary>点击展开角色状态</summary><div>值：20</div></details>"
                )
                .to_string(),
                _ => format!("第{f}幕常规推进正文，街道灯火渐明。"),
            };
            nodes.push(make_story_node(
                &id,
                parent.as_deref(),
                Some(&format!("第{f}幕行动。")),
                &text,
            ));
        }
        s.story_nodes = nodes;
        s.active_leaf_id = Some("n16".into());
        s.turns = s.turns_for_node_path(Some("n16"));
        let _ = mgr.delete_session(&s.id);
        mgr.merge_and_save_sync_session(s)
            .expect("save p0_3 16-floor session");
    }

    let trace = mgr
        .preview_prompt(&sess.id, "继续前行。", &cfg, local_e5, &repo)
        .await
        .expect("preview_prompt for P0-3");

    let all_prompt_text = trace
        .messages
        .iter()
        .map(|m| m.content.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        all_prompt_text.contains("<summary>第1幕真实小总结：取得北门通行印信。</summary>"),
        "deep Floor 1 summary must survive compression"
    );
    assert!(
        !all_prompt_text.contains("第1幕冗长铺垫正文，用于验证深层正则压缩是否成功生效"),
        "deep Floor 1 surrounding prose must be compressed away by repaired 修剪小总结"
    );
    assert!(
        all_prompt_text.contains("第2幕纯折叠状态栏正文，没有任何顶层剧情摘要"),
        "deep Floor 2 containing only <details><summary> must remain untouched"
    );

    let audit = trace
        .memory_audit
        .as_ref()
        .expect("memory_audit present in P0-3 trace");
    assert!(
        audit.compressed_floors.contains(&1),
        "Floor 1 must be recorded in compressedFloors, got: {:?}",
        audit.compressed_floors
    );
    assert!(
        !audit.compressed_floors.contains(&2),
        "Floor 2 (foldout-only) must NOT be recorded in compressedFloors, got: {:?}",
        audit.compressed_floors
    );
}

#[tokio::test]
async fn p1_1_tier_aware_evicted_history_rag_and_head_tail_preservation() {
    // 1. Verify Light / Standard / Deep RAG budget specs & Default parity.
    let light = HistoryRagConfig::for_budget_tier(TheaterBudgetTier::Light);
    let standard = HistoryRagConfig::for_budget_tier(TheaterBudgetTier::Standard);
    let deep = HistoryRagConfig::for_budget_tier(TheaterBudgetTier::Deep);

    assert_eq!(
        (light.max_excerpts, light.max_total_chars, light.encode_max_chars),
        (3, 1_800, 1_200)
    );
    assert_eq!(
        (
            standard.max_excerpts,
            standard.max_total_chars,
            standard.encode_max_chars
        ),
        (5, 3_600, 1_800)
    );
    assert_eq!(
        (deep.max_excerpts, deep.max_total_chars, deep.encode_max_chars),
        (7, 5_400, 2_400)
    );
    assert_eq!(HistoryRagBudget::default(), standard);

    // 2. Verify head+tail preservation on a >2,500-char evicted turn.
    let filler = "潮湿的海风掠过旧钟楼回廊，石阶上积满青苔与落叶。".repeat(130); // > 2,800 chars
    let long_turn = format!(
        "开篇线索：林晚在书桌夹层留下泛黄海图。{filler}尾声关键线索：青岚灯塔密室暗语是『霜月渡口』！"
    );
    assert!(long_turn.chars().count() > 2_500);

    let encoded_std = standard.encode_passage(&long_turn);
    assert!(encoded_std.chars().count() <= 1_800);
    assert!(encoded_std.contains("\n…\n"));
    assert!(encoded_std.contains("开篇线索：林晚在书桌夹层留下泛黄海图"));
    assert!(encoded_std.contains("尾声关键线索：青岚灯塔密室暗语是『霜月渡口』！"));
    let (head_part, tail_part) = encoded_std
        .split_once("\n…\n")
        .expect("head+tail separator must exist");
    assert!(
        tail_part.chars().count() > head_part.chars().count(),
        "tail (~55%) should exceed head (~45%) to preserve ending cliffhangers"
    );
    assert_eq!(truncate_head_tail_chars("短文不变", 1_800), "短文不变");

    // 3. Verify lexical retriever recalls 3 / 5 / 7 >2,500-char evicted turns with ending clues intact.
    let retriever = HybridHistoryRetriever::lexical_only();
    let candidates: Vec<HistoryRagCandidate> = (1..=8)
        .map(|idx| HistoryRagCandidate {
            node_id: format!("ev_{idx}"),
            chapter_index: idx,
            time_label: Some(format!("第{idx}幕")),
            user_text: format!("查看第{idx}号旧档案卷宗。"),
            assistant_text: format!(
                "第{idx}幕开篇铺垫。{filler}尾声线索：青岚灯塔密室第{idx}把铜钥匙藏在北岸礁石洞！"
            ),
        })
        .collect();
    for c in &candidates {
        assert!(c.combined_text().chars().count() > 2_500);
    }

    let query = "青岚灯塔密室的铜钥匙藏在哪里？";
    let hits_light = retriever.recall(&candidates, query, light).await;
    let hits_std = retriever.recall(&candidates, query, standard).await;
    let hits_deep = retriever.recall(&candidates, query, deep).await;

    assert_eq!(hits_light.len(), 3);
    assert_eq!(hits_std.len(), 5);
    assert_eq!(hits_deep.len(), 7);

    let sum_chars = |hits: &[RecalledHistoryExcerpt]| -> usize {
        hits.iter().map(|h| h.excerpt.chars().count()).sum()
    };
    assert!(sum_chars(&hits_light) <= 1_800);
    assert!(sum_chars(&hits_std) <= 3_600);
    assert!(sum_chars(&hits_deep) <= 5_400);

    for hit in hits_light
        .iter()
        .chain(hits_std.iter())
        .chain(hits_deep.iter())
    {
        assert!(
            hit.excerpt.contains("青岚灯塔密室") && hit.excerpt.contains("北岸礁石洞"),
            "ending clue from >2,500-char evicted turn must survive recall: {}",
            hit.excerpt
        );
    }

    // 4. End-to-end TheaterManager::preview_prompt verification across Light / Standard / Deep:
    //    Evict 8 >2,500-char early turns (`n1..=n8`, sliding window anchored at `n9`) and confirm
    //    `preview_prompt` scales RAG recall to 3 / 5 / 7 evicted floors across Light / Standard / Deep
    //    while injecting the ending clue from those >2,500-char turns.
    let ws = TempWorkspaceGuard::new("p1_1_e2e_rag");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let cfg = RuntimeConfig::default();

    let mut rag_preset = default_direct_narrative_preset();
    rag_preset.id = "preset_p11_tier_rag".into();
    rag_preset.builtin = false;
    rag_preset.name = "P1-1 Tier-Aware RAG Preset".into();
    rag_preset.sampling.context_budget_tokens = Some(16_000);
    rag_preset.sampling.max_tokens = Some(600);

    let sess = seed_session_with_player(
        &mgr,
        make_synthetic_card("card_p11", "林晚"),
        "沈舟",
        Some(rag_preset),
    );
    {
        let mut s = mgr.get_session(&sess.id).expect("load session");
        let long_pad = "临江细雨连绵，茶肆外车马声渐稀，案头茶烟缓缓散开。".repeat(120); // > 2,700 chars
        let mut nodes = Vec::new();
        for f in 1..=12usize {
            let id = format!("n{f}");
            let parent = (f > 1).then(|| format!("n{}", f - 1));
            let text = if f <= 8 {
                format!(
                    "第{f}幕开场叙述。{long_pad}尾声关键线索：琥珀钟塔暗格口令『归潮星盘』与青铜罗盘密匙编号第{f}号！"
                )
            } else {
                format!("第{f}幕近期普通对话。{}", "日常寒暄与整理文书。".repeat(12))
            };
            nodes.push(make_story_node(
                &id,
                parent.as_deref(),
                Some(&format!("推进第{f}幕。")),
                &text,
            ));
        }
        s.story_nodes = nodes;
        s.active_leaf_id = Some("n12".into());
        s.turns = s.turns_for_node_path(Some("n12"));
        s.set_branch_history_window_anchor(Some("n9".into()));
        s.budget_tier = TheaterBudgetTier::Light;
        let _ = mgr.delete_session(&s.id);
        mgr.merge_and_save_sync_session(s)
            .expect("save p1_1 session (Light)");
    }

    let query_prompt = "请回忆琥珀钟塔暗格口令『归潮星盘』与青铜罗盘密匙的具体记录！";
    let trace_light = mgr
        .preview_prompt(&sess.id, query_prompt, &cfg, local_e5.clone(), &repo)
        .await
        .expect("preview_prompt under Light tier");
    let audit_light = trace_light
        .memory_audit
        .as_ref()
        .expect("memory_audit present (Light)");
    assert_eq!(
        audit_light.evicted_raw_floors,
        vec![1, 2, 3, 4, 5, 6, 7, 8],
        "anchor at n9 must evict floors 1..=8"
    );
    assert_eq!(
        audit_light.rag_recalled_floors.len(),
        3,
        "Light tier must cap RAG recall to 3 evicted floors, got: {:?}",
        audit_light.rag_recalled_floors
    );
    assert!(audit_light.rag_injected_chars > 0 && audit_light.rag_injected_chars <= 2_400);
    assert!(
        trace_light
            .messages
            .iter()
            .any(|m| m.content.contains("尾声关键线索") && m.content.contains("归潮星盘") && m.content.contains("青铜罗盘密匙")),
        "ending clue from >2,500-char evicted turn must be injected via RAG block (not just user input)"
    );

    // Switch session to Standard tier -> recalls 5 evicted floors.
    {
        let mut s = mgr.get_session(&sess.id).expect("load session");
        s.budget_tier = TheaterBudgetTier::Standard;
        let _ = mgr.delete_session(&s.id);
        mgr.merge_and_save_sync_session(s)
            .expect("save p1_1 session (Standard)");
    }
    let trace_std = mgr
        .preview_prompt(&sess.id, query_prompt, &cfg, local_e5.clone(), &repo)
        .await
        .expect("preview_prompt under Standard tier");
    let audit_std = trace_std
        .memory_audit
        .as_ref()
        .expect("memory_audit present (Standard)");
    assert_eq!(
        audit_std.rag_recalled_floors.len(),
        5,
        "Standard tier must recall 5 evicted floors, got: {:?}",
        audit_std.rag_recalled_floors
    );
    assert!(audit_std.rag_injected_chars > audit_light.rag_injected_chars);

    // Switch session to Deep tier -> recalls 7 evicted floors.
    {
        let mut s = mgr.get_session(&sess.id).expect("load session");
        s.budget_tier = TheaterBudgetTier::Deep;
        let _ = mgr.delete_session(&s.id);
        mgr.merge_and_save_sync_session(s)
            .expect("save p1_1 session (Deep)");
    }
    let trace_deep = mgr
        .preview_prompt(&sess.id, query_prompt, &cfg, local_e5, &repo)
        .await
        .expect("preview_prompt under Deep tier");
    let audit_deep = trace_deep
        .memory_audit
        .as_ref()
        .expect("memory_audit present (Deep)");
    assert_eq!(
        audit_deep.rag_recalled_floors.len(),
        7,
        "Deep tier must recall 7 evicted floors, got: {:?}",
        audit_deep.rag_recalled_floors
    );
    assert!(audit_deep.rag_injected_chars > audit_std.rag_injected_chars);
}

#[tokio::test]
async fn p1_2_per_turn_memory_audit_telemetry_reports_all_floor_buckets_and_camel_case_json() {
    let ws = TempWorkspaceGuard::new("p1_2_memory_audit");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let cfg = RuntimeConfig::default();

    // Preset with tight context budget (to force eviction of early floors) AND double-escaped
    // depth compression regex (`min_depth = 6`) so older RETAINED floors get compressed!
    let mut preset = default_direct_narrative_preset();
    preset.id = "preset_p12_memory_audit".into();
    preset.builtin = false;
    preset.name = "P1-2 Full Memory Audit Preset".into();
    preset.sampling.context_budget_tokens = Some(5_200);
    preset.sampling.max_tokens = Some(600);
    preset.regex_scripts = vec![double_escaped_summary_pruner_script(6)];

    let sess = seed_session_with_player(
        &mgr,
        make_synthetic_card("card_p12", "林晚"),
        "沈舟",
        Some(preset),
    );

    // Build a 16-floor branch combining:
    // - Floors 1..=5: long turns (~2,700 chars) -> evicted under 5,200-token budget; Floor 2 carries
    //   distinctive ending clue `翡翠钟楼暗语『霜月回响』` for evicted-history RAG recall.
    // - Floors 6..=13: medium turns with `<summary>...</summary>` -> retained AND depth >= 6 ->
    //   compressed by repaired double-escaped `修剪小总结` (`compressedFloors` non-empty!).
    // - Floors 14 & 16: active invitation arc (`林晚` invites `沈舟` to `二楼茶室`) -> `@D1`
    //   episodic cue (`episodicSourceFloors` includes 14 & 16).
    // - Active character dossier -> `activeDossierCount >= 1`.
    {
        let mut s = mgr.get_session(&sess.id).expect("load session");
        let early_pad = "雨滴敲打着临江青石板路，远岸灯塔在雾中明灭不定。".repeat(120); // > 2,600 chars
        let mid_pad = "茶楼内炉火轻响，众人低声议论着近日航运账目与商船调度。".repeat(10);
        let mut nodes = Vec::new();
        for f in 1..=16usize {
            let id = format!("n{f}");
            let parent = (f > 1).then(|| format!("n{}", f - 1));
            let text = match f {
                2 => format!(
                    "第2幕开篇记录。{early_pad}尾声秘密线索：翡翠钟楼暗门暗号是『霜月回响』！"
                ),
                1 | 3..=5 => format!("第{f}幕早期长段剧情。{early_pad}本幕暂告一段落。"),
                6..=13 => format!(
                    "第{f}幕详细经过：{mid_pad}\n<summary>第{f}幕摘要：推进港口线索核查。</summary>"
                ),
                14 => "书斋茶香袅袅。\n<summary>林晚主动邀请沈舟今晚八点去二楼茶室详谈合作。</summary>".into(),
                15 => "天色渐暗，街灯逐一亮起。".into(),
                16 => "门轴轻响，暖光倾泻而出。\n<summary>林晚推门迎上来，催促沈舟快进二楼茶室入座。</summary>".into(),
                _ => unreachable!(),
            };
            nodes.push(make_story_node(
                &id,
                parent.as_deref(),
                Some(&format!("第{f}幕玩家回应。")),
                &text,
            ));
        }
        s.story_nodes = nodes;
        s.active_leaf_id = Some("n16".into());
        s.turns = s.turns_for_node_path(Some("n16"));
        s.budget_tier = TheaterBudgetTier::Standard;
        s.persona_analyzer_enabled = true;

        let mut ps = TheaterBranchPersonaState::default();
        ps.entries.push(TheaterPersonaDossierEntry {
            id: "d_linwan_active".into(),
            task_id: "ruby_linwan".into(),
            output_key: "林晚近况".into(),
            title: "林晚近况".into(),
            content: "林晚正等候沈舟进入二楼茶室详谈合作事宜。".into(),
            extra_keys: Vec::new(),
            group: "active".into(),
            enabled: true,
            constant: true,
            depth_override: None,
            order: 78,
            updated_at: 200,
            source_node_id: Some("n16".into()),
            source_floor: Some(16),
            sanitized_hits: 0,
            ontology_mind: None,
        });
        s.set_branch_persona_state("n16", ps);
        let _ = mgr.delete_session(&s.id);
        mgr.merge_and_save_sync_session(s)
            .expect("save p1_2 16-floor session");
    }

    let trace = mgr
        .preview_prompt(
            &sess.id,
            "我迈步进入二楼茶室，顺便回想翡翠钟楼暗门暗号『霜月回响』。",
            &cfg,
            local_e5,
            &repo,
        )
        .await
        .expect("preview_prompt for P1-2");

    let audit = trace
        .memory_audit
        .as_ref()
        .expect("PromptAssemblyTrace.memory_audit must be populated");

    assert_eq!(audit.total_branch_floors, 16);
    assert!(
        !audit.retained_raw_floors.is_empty(),
        "expected retainedRawFloors to be non-empty"
    );
    assert!(
        !audit.evicted_raw_floors.is_empty(),
        "expected evictedRawFloors to be non-empty under tight budget"
    );
    assert_eq!(
        audit.retained_raw_floors.len() + audit.evicted_raw_floors.len(),
        audit.total_branch_floors,
        "retained + evicted must partition totalBranchFloors (retained={:?}, evicted={:?})",
        audit.retained_raw_floors,
        audit.evicted_raw_floors
    );
    for f in &audit.retained_raw_floors {
        assert!(
            !audit.evicted_raw_floors.contains(f),
            "floor {f} cannot appear in both retained and evicted"
        );
    }
    assert!(
        audit.evicted_raw_floors.contains(&2),
        "Floor 2 (early long turn) must be evicted, got evicted={:?}",
        audit.evicted_raw_floors
    );
    assert!(
        !audit.compressed_floors.is_empty(),
        "expected depth-compressed retained floors to be reported in compressedFloors"
    );
    for f in &audit.compressed_floors {
        assert!(
            audit.retained_raw_floors.contains(f),
            "compressed floor {f} must be among retained raw floors {:?}",
            audit.retained_raw_floors
        );
    }
    assert!(
        audit.rag_recalled_floors.contains(&2),
        "RAG recall must report evicted clue Floor 2, got: {:?}",
        audit.rag_recalled_floors
    );
    assert!(
        audit.rag_injected_chars > 0,
        "ragInjectedChars must be > 0 when RAG recalled Floor 2"
    );
    assert!(
        audit.episodic_source_floors.contains(&14) && audit.episodic_source_floors.contains(&16),
        "episodicSourceFloors must report invitation evidence floors 14 & 16, got: {:?}",
        audit.episodic_source_floors
    );
    assert!(
        audit.active_dossier_count >= 1,
        "activeDossierCount must reflect enabled branch dossier, got {}",
        audit.active_dossier_count
    );
    assert!(
        audit.history_budget_tokens > 0 && audit.history_used_tokens > 0,
        "history budget ({}) and used ({}) tokens must be positive",
        audit.history_budget_tokens,
        audit.history_used_tokens
    );
    assert!(
        audit.history_used_tokens <= audit.history_budget_tokens,
        "retained history tokens ({}) should stay within history budget ({})",
        audit.history_used_tokens,
        audit.history_budget_tokens
    );

    // Verify exact camelCase JSON wire contract shared with Web Inspector (`InspectorTab.tsx`).
    let serialized: Value = serde_json::to_value(&trace).expect("serialize PromptAssemblyTrace");
    let ma = serialized
        .get("memoryAudit")
        .expect("PromptAssemblyTrace must serialize under camelCase key `memoryAudit`");
    assert_eq!(ma["totalBranchFloors"].as_u64(), Some(16));
    assert!(ma["retainedRawFloors"]
        .as_array()
        .is_some_and(|a| !a.is_empty()));
    assert!(ma["evictedRawFloors"]
        .as_array()
        .is_some_and(|a| a.iter().any(|v| v.as_u64() == Some(2))));
    assert!(ma["compressedFloors"]
        .as_array()
        .is_some_and(|a| !a.is_empty()));
    assert!(ma["chronicleCoveredFloors"].is_array());
    assert!(ma["ragRecalledFloors"]
        .as_array()
        .is_some_and(|a| a.iter().any(|v| v.as_u64() == Some(2))));
    assert!(ma["ragInjectedChars"].as_u64().is_some_and(|n| n > 0));
    assert!(ma["episodicSourceFloors"]
        .as_array()
        .is_some_and(|a| {
            a.iter().any(|v| v.as_u64() == Some(14)) && a.iter().any(|v| v.as_u64() == Some(16))
        }));
    assert!(ma["activeDossierCount"].as_u64().is_some_and(|n| n >= 1));
    assert!(ma["historyBudgetTokens"].as_u64().is_some_and(|n| n > 0));
    assert!(ma["historyUsedTokens"].as_u64().is_some_and(|n| n > 0));
}

#[tokio::test]
async fn p52c_player_directive_extracted_and_injected_with_anti_repeat_guardrail() {
    let ws = TempWorkspaceGuard::new("p52c_directive_expiry");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let cfg = RuntimeConfig::default();

    let sess = seed_session_with_player(&mgr, make_synthetic_card("card_p52c_dir", "林晚"), "沈舟", None);

    let seed_known_staff = |s: &mut elaina_core::runtime::theater::TheaterSession, leaf: &str, floor: usize| {
        let mut ps = TheaterBranchPersonaState::default();
        ps.entries.push(TheaterPersonaDossierEntry {
            id: "d_grey".into(),
            task_id: "ruby_grey".into(),
            output_key: "老管家格雷".into(),
            title: "老管家格雷".into(),
            content: "老管家格雷负责庄园日常起居与门禁传话。".into(),
            extra_keys: Vec::new(),
            group: "active".into(),
            enabled: false,
            constant: false,
            depth_override: None,
            order: 79,
            updated_at: 100,
            source_node_id: Some(leaf.into()),
            source_floor: Some(floor),
            sanitized_hits: 0,
            ontology_mind: None,
        });
        ps.entries.push(TheaterPersonaDossierEntry {
            id: "d_lilith".into(),
            task_id: "ruby_lilith".into(),
            output_key: "莉莉丝".into(),
            title: "莉莉丝".into(),
            content: "莉莉丝是负责书房杂务的侍女。".into(),
            extra_keys: Vec::new(),
            group: "active".into(),
            enabled: false,
            constant: false,
            depth_override: None,
            order: 80,
            updated_at: 100,
            source_node_id: Some(leaf.into()),
            source_floor: Some(floor),
            sanitized_hits: 0,
            ontology_mind: None,
        });
        s.set_branch_persona_state(leaf, ps);
    };

    // 1. Build a 10-floor branch:
    //    - Floor 7: doorway butler `老管家格雷` knocks outside.
    //    - Floor 8: player explicitly dismisses/defers to door (`我对门外说，我们已经吃完了，待会让莉莉丝送下去就行`).
    //    - Floors 9..=10: quiet continuation (within 6-floor rolling recency window: 10 - 8 = 2 <= 6).
    {
        let mut s = mgr.get_session(&sess.id).expect("load session");
        let mut nodes = Vec::new();
        for f in 1..=10usize {
            let id = format!("n{f}");
            let parent = (f > 1).then(|| format!("n{}", f - 1));
            let (ui, text) = match f {
                7 => (
                    Some("我们放下餐具，在灯下闲谈。"),
                    "书房外廊传来脚步声，老管家格雷在门外轻敲两下，低声询问是否需要立刻收走餐盘。",
                ),
                8 => (
                    Some("我对门外说，我们已经吃完了，待会让莉莉丝送下去就行"),
                    "门外沉默片刻，老管家格雷低声应了一句便缓步退离走廊。",
                ),
                _ => (
                    Some("继续翻阅旧航图。"),
                    "雨声敲打窗棂，室内壁炉暖意融融。",
                ),
            };
            nodes.push(make_story_node(&id, parent.as_deref(), ui, text));
        }
        s.story_nodes = nodes;
        s.active_leaf_id = Some("n10".into());
        s.turns = s.turns_for_node_path(Some("n10"));
        seed_known_staff(&mut s, "n10", 10);
        let _ = mgr.delete_session(&s.id);
        mgr.merge_and_save_sync_session(s)
            .expect("save p52c 10-floor session");
    }

    let trace_f10 = mgr
        .preview_prompt(&sess.id, "我顺手合上账簿，看向林晚。", &cfg, local_e5.clone(), &repo)
        .await
        .expect("preview_prompt at floor 10");
    let ep_f10 = trace_f10
        .episodic_continuity
        .as_ref()
        .expect("episodic_continuity present at floor 10");
    assert!(ep_f10.injected, "active player directive must inject @D1");
    assert!(
        ep_f10.active_directive_count >= 1,
        "expected active_directive_count >= 1 at floor 10, got {:?}",
        ep_f10
    );
    assert_eq!(ep_f10.pinned_constraint_count, 0);

    let dir_ev = ep_f10
        .events
        .iter()
        .find(|e| e.kind == EpisodicEventKind::Directive && e.evidence_floors.contains(&8))
        .expect("Floor 8 Directive event must be present in trace");
    assert!(
        dir_ev.targets.iter().any(|t| t == "老管家格雷"),
        "doorway directive on Floor 8 must link preceding turn actor 老管家格雷, got targets={:?}",
        dir_ev.targets
    );

    let cue_msg = trace_f10
        .messages
        .iter()
        .find(|m| m.source.contains("情节连续性锚点 (@D1)"))
        .expect("@D1 cue message present at floor 10");
    assert!(
        cue_msg.content.contains("【近期玩家指令与退场安排】"),
        "missing directive header in @D1 cue: {}",
        cue_msg.content
    );
    assert!(
        cue_msg.content.contains("老管家格雷")
            && cue_msg.content.contains("待会让莉莉丝送下去就行"),
        "missing doorway actor or directive quote in @D1 cue: {}",
        cue_msg.content
    );
    assert!(
        cue_msg
            .content
            .contains("纪律：已被玩家明确支开、谢绝或交代暂缓处理的角色必须切实服从"),
        "missing anti-repetitive-interruption discipline line in @D1 cue: {}",
        cue_msg.content
    );

    let serialized_f10: Value =
        serde_json::to_value(&trace_f10).expect("serialize floor 10 trace");
    assert!(
        serialized_f10["episodicContinuity"]["activeDirectiveCount"]
            .as_u64()
            .is_some_and(|n| n >= 1),
        "camelCase activeDirectiveCount must serialize >= 1"
    );
    assert!(
        serialized_f10["episodicContinuity"]["events"]
            .as_array()
            .is_some_and(|arr| arr.iter().any(|e| e["kind"].as_str() == Some("directive"))),
        "directive event must serialize with kind == \"directive\""
    );

    // 2. Advance > 6 floors past Floor 8 (to Floor 16: 16 - 8 = 8 > 6) without renewing ->
    //    Floor 8 directive expires cleanly!
    {
        let mut s = mgr.get_session(&sess.id).expect("load session");
        for f in 11..=16usize {
            let id = format!("n{f}");
            let parent = format!("n{}", f - 1);
            s.story_nodes.push(make_story_node(
                &id,
                Some(&parent),
                Some("继续翻阅旧书页。"),
                "窗外雨势渐小，书房里静悄悄的。",
            ));
        }
        s.active_leaf_id = Some("n16".into());
        s.turns = s.turns_for_node_path(Some("n16"));
        seed_known_staff(&mut s, "n16", 16);
        let _ = mgr.delete_session(&s.id);
        mgr.merge_and_save_sync_session(s)
            .expect("save p52c 16-floor session");
    }

    let trace_f16 = mgr
        .preview_prompt(&sess.id, "我沏了一杯新茶。", &cfg, local_e5, &repo)
        .await
        .expect("preview_prompt at floor 16");
    let ep_f16 = trace_f16
        .episodic_continuity
        .as_ref()
        .expect("episodic_continuity present at floor 16");
    assert_eq!(
        ep_f16.active_directive_count, 0,
        "Floor 8 directive must expire after > 6 floors (at floor 16), got: {:?}",
        ep_f16.events
    );
    assert!(
        !ep_f16
            .events
            .iter()
            .any(|e| e.kind == EpisodicEventKind::Directive),
        "expired Floor 8 directive must no longer be active at floor 16"
    );
    assert!(!ep_f16.injected);
    assert_eq!(ep_f16.estimated_tokens, 0);
}

#[tokio::test]
async fn p52c_player_countermand_resolves_prior_directive() {
    let ws = TempWorkspaceGuard::new("p52c_countermand");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let cfg = RuntimeConfig::default();

    let sess = seed_session_with_player(&mgr, make_synthetic_card("card_p52c_cm", "林晚"), "沈舟", None);

    let seed_butler = |s: &mut elaina_core::runtime::theater::TheaterSession, leaf: &str, floor: usize| {
        let mut ps = TheaterBranchPersonaState::default();
        ps.entries.push(TheaterPersonaDossierEntry {
            id: "d_grey".into(),
            task_id: "ruby_grey".into(),
            output_key: "老管家格雷".into(),
            title: "老管家格雷".into(),
            content: "老管家格雷在走廊候命。".into(),
            extra_keys: Vec::new(),
            group: "active".into(),
            enabled: false,
            constant: false,
            depth_override: None,
            order: 79,
            updated_at: 100,
            source_node_id: Some(leaf.into()),
            source_floor: Some(floor),
            sanitized_hits: 0,
            ontology_mind: None,
        });
        s.set_branch_persona_state(leaf, ps);
    };

    // 1. Floor 5: dismiss 老管家格雷. Floor 6: negated summon (`别进来`) -> MUST NOT countermand!
    {
        let mut s = mgr.get_session(&sess.id).expect("load session");
        let mut nodes = Vec::new();
        for f in 1..=6usize {
            let id = format!("n{f}");
            let parent = (f > 1).then(|| format!("n{}", f - 1));
            let (ui, text) = match f {
                4 => (
                    Some("整理书桌上的契约文书。"),
                    "老管家格雷站在书房门外轻声候命。",
                ),
                5 => (
                    Some("不必了，老管家格雷先退下，别打扰"),
                    "老管家格雷闻言躬身退后，轻轻带上了门扉。",
                ),
                6 => (
                    Some("别进来"),
                    "走廊里彻底安静下来，无人靠近书房。",
                ),
                _ => (
                    Some("翻阅文书。"),
                    "室内灯火安稳，书页轻响。",
                ),
            };
            nodes.push(make_story_node(&id, parent.as_deref(), ui, text));
        }
        s.story_nodes = nodes;
        s.active_leaf_id = Some("n6".into());
        s.turns = s.turns_for_node_path(Some("n6"));
        seed_butler(&mut s, "n6", 6);
        let _ = mgr.delete_session(&s.id);
        mgr.merge_and_save_sync_session(s)
            .expect("save p52c 6-floor session");
    }

    let trace_f6 = mgr
        .preview_prompt(&sess.id, "我继续审阅账目。", &cfg, local_e5.clone(), &repo)
        .await
        .expect("preview_prompt at floor 6");
    let ep_f6 = trace_f6
        .episodic_continuity
        .as_ref()
        .expect("episodic_continuity present at floor 6");
    assert!(
        ep_f6.injected && ep_f6.active_directive_count >= 1,
        "negated summon `别进来` on Floor 6 must NOT resolve Floor 5 dismissal, got: {:?}",
        ep_f6
    );
    assert!(
        ep_f6
            .events
            .iter()
            .any(|e| e.kind == EpisodicEventKind::Directive
                && e.targets.iter().any(|t| t == "老管家格雷")),
        "dismissal targeting 老管家格雷 must remain active after `别进来`"
    );

    // 2. Floor 7: explicit summon (`让老管家格雷进来把文件拿走`) -> resolves prior directive!
    //    Verify on Floor 8 preview_prompt that active_directive_count == 0.
    {
        let mut s = mgr.get_session(&sess.id).expect("load session");
        s.story_nodes.push(make_story_node(
            "n7",
            Some("n6"),
            Some("让老管家格雷进来把文件拿走"),
            "老管家格雷听见召唤后推门步入书房，安静收起文件。",
        ));
        s.story_nodes.push(make_story_node(
            "n8",
            Some("n7"),
            Some("我点头示意他可以去归档了。"),
            "书房重新恢复平静，桌案整洁如初。",
        ));
        s.active_leaf_id = Some("n8".into());
        s.turns = s.turns_for_node_path(Some("n8"));
        seed_butler(&mut s, "n8", 8);
        let _ = mgr.delete_session(&s.id);
        mgr.merge_and_save_sync_session(s)
            .expect("save p52c 8-floor countermanded session");
    }

    let trace_f8 = mgr
        .preview_prompt(&sess.id, "我端起茶杯望向窗外。", &cfg, local_e5, &repo)
        .await
        .expect("preview_prompt at floor 8");
    let ep_f8 = trace_f8
        .episodic_continuity
        .as_ref()
        .expect("episodic_continuity present at floor 8");
    assert_eq!(
        ep_f8.active_directive_count, 0,
        "explicit summon on Floor 7 must resolve prior dismissal directive, got: {:?}",
        ep_f8.events
    );
    assert!(
        ep_f8.resolved_event_count >= 1,
        "resolved_event_count should record the countermanded directive, got: {:?}",
        ep_f8
    );
    assert!(
        ep_f8
            .events
            .iter()
            .all(|e| e.kind != EpisodicEventKind::Directive),
        "no active dismissal directive should remain after countermand, got: {:?}",
        ep_f8.events
    );
    assert!(
        trace_f8
            .messages
            .iter()
            .all(|m| !m.content.contains("【近期玩家指令与退场安排】")),
        "countermanded dismissal must not render in @D1 prompt messages"
    );
}

#[tokio::test]
async fn p52c_pinned_scene_constraints_persist_and_inject_at_d1_even_without_events() {
    let ws = TempWorkspaceGuard::new("p52c_pinned_constraints");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let cfg = RuntimeConfig::default();

    let sess = seed_session_with_player(&mgr, make_synthetic_card("card_p52c_pin", "林晚"), "沈舟", None);

    // Seed 2 quiet turns with ZERO episodic events and ZERO player directives.
    {
        let mut s = mgr.get_session(&sess.id).expect("load session");
        s.story_nodes = vec![
            make_story_node("n1", None, None, "书斋窗外落着细雨，室内一片宁静。"),
            make_story_node(
                "n2",
                Some("n1"),
                Some("我翻开桌上的旧地图。"),
                "林晚安静地在一旁沏茶，没有多余声响。",
            ),
        ];
        s.active_leaf_id = Some("n2".into());
        s.turns = s.turns_for_node_path(Some("n2"));
        let _ = mgr.delete_session(&s.id);
        mgr.merge_and_save_sync_session(s)
            .expect("save quiet session");
    }

    // Fresh session without constraints omits `"sceneConstraints"` (0 bytes bloat).
    let initial_sess = mgr.get_session(&sess.id).expect("load initial session");
    assert!(initial_sess.scene_constraints.is_empty());
    let initial_json: Value = serde_json::to_value(&initial_sess).expect("serialize initial session");
    assert!(
        initial_json.get("sceneConstraints").is_none(),
        "empty scene_constraints must be omitted from serialized session JSON"
    );

    // Verify sanitization bounds (cap at 8 items, <= 160 chars each, trim/dedup).
    let long_rule = "约束条款：".to_string() + &"严禁场外角色无故打断当前独处场景。".repeat(20);
    let mut noisy_rules = vec![
        "   ".to_string(),
        long_rule,
        "已被支开的角色无召唤不得再来打扰".into(),
        "已被支开的角色无召唤不得再来打扰".into(),
    ];
    for idx in 1..=9 {
        noisy_rules.push(format!("自定义规则第{idx}条"));
    }
    let sanitized_check = sanitize_scene_constraints(&noisy_rules);
    assert_eq!(sanitized_check.len(), SCENE_CONSTRAINTS_MAX_ITEMS);
    assert!(sanitized_check
        .iter()
        .all(|s| !s.is_empty() && s.chars().count() <= SCENE_CONSTRAINT_MAX_CHARS));

    // Persist 2 pinned constraints (with whitespace, empty string, and duplicate to verify runtime sanitization).
    let updated = mgr
        .update_session_scene_constraints(
            &sess.id,
            vec![
                "  已被支开的角色无召唤不得再来打扰  ".into(),
                "   ".into(),
                "本场景禁止门外敲门或偷听打断".into(),
                "已被支开的角色无召唤不得再来打扰".into(),
            ],
        )
        .expect("update_session_scene_constraints");
    assert_eq!(
        updated.scene_constraints,
        vec![
            "已被支开的角色无召唤不得再来打扰".to_string(),
            "本场景禁止门外敲门或偷听打断".to_string(),
        ]
    );

    // Reload from disk via a brand-new TheaterManager instance to prove real persistence!
    let reloaded_mgr = Arc::new(TheaterManager::new(&ws.root));
    let reloaded_sess = reloaded_mgr
        .get_session(&sess.id)
        .expect("reload session from disk");
    assert_eq!(reloaded_sess.scene_constraints, updated.scene_constraints);
    let reloaded_json: Value =
        serde_json::to_value(&reloaded_sess).expect("serialize reloaded session");
    assert_eq!(
        reloaded_json["sceneConstraints"].as_array().map(Vec::len),
        Some(2),
        "populated scene_constraints must serialize under camelCase `sceneConstraints`"
    );

    // Preview prompt with 0 episodic events & 0 directives -> pinned constraints STILL inject at @D1!
    let trace_pinned = reloaded_mgr
        .preview_prompt(&sess.id, "我继续看图。", &cfg, local_e5.clone(), &repo)
        .await
        .expect("preview_prompt with pinned constraints");
    let ep_pinned = trace_pinned
        .episodic_continuity
        .as_ref()
        .expect("episodic_continuity present with pinned constraints");
    assert!(
        ep_pinned.injected,
        "pinned scene constraints must trigger @D1 injection even with 0 other episodic events"
    );
    assert_eq!(ep_pinned.pinned_constraint_count, 2);
    assert_eq!(ep_pinned.active_directive_count, 0);
    assert!(ep_pinned.estimated_tokens > 0 && ep_pinned.estimated_tokens <= 800);

    let cue_msg = trace_pinned
        .messages
        .iter()
        .find(|m| m.source.contains("情节连续性锚点 (@D1)"))
        .expect("@D1 cue message present for pinned constraints");
    assert!(
        cue_msg
            .content
            .contains("【本场硬约束（玩家钉选，须严格遵守）】"),
        "missing pinned constraints header in @D1: {}",
        cue_msg.content
    );
    assert!(cue_msg.content.contains("已被支开的角色无召唤不得再来打扰"));
    assert!(cue_msg.content.contains("本场景禁止门外敲门或偷听打断"));
    assert!(
        cue_msg
            .content
            .contains("纪律：已被玩家明确支开、谢绝或交代暂缓处理的角色必须切实服从"),
        "missing anti-repeat discipline line alongside pinned constraints: {}",
        cue_msg.content
    );

    let trace_json: Value =
        serde_json::to_value(&trace_pinned).expect("serialize pinned trace");
    assert_eq!(
        trace_json["episodicContinuity"]["pinnedConstraintCount"].as_u64(),
        Some(2)
    );
    assert_eq!(
        trace_json["episodicContinuity"]["activeDirectiveCount"].as_u64(),
        Some(0)
    );

    // Clear constraints -> reload from disk -> verify 0 bytes bloat and 0-token @D1 omission.
    reloaded_mgr
        .update_session_scene_constraints(&sess.id, Vec::new())
        .expect("clear scene constraints");
    let reloaded_cleared_mgr = Arc::new(TheaterManager::new(&ws.root));
    let cleared_sess = reloaded_cleared_mgr
        .get_session(&sess.id)
        .expect("reload cleared session from disk");
    assert!(cleared_sess.scene_constraints.is_empty());
    let cleared_json: Value =
        serde_json::to_value(&cleared_sess).expect("serialize cleared session");
    assert!(
        cleared_json.get("sceneConstraints").is_none(),
        "cleared scene_constraints must be omitted from serialized session JSON (0 bytes bloat)"
    );

    let trace_cleared = reloaded_cleared_mgr
        .preview_prompt(&sess.id, "我继续看图。", &cfg, local_e5, &repo)
        .await
        .expect("preview_prompt after clearing constraints");
    let ep_cleared = trace_cleared
        .episodic_continuity
        .as_ref()
        .expect("episodic_continuity present after clearing constraints");
    assert_eq!(ep_cleared.pinned_constraint_count, 0);
    assert_eq!(ep_cleared.active_directive_count, 0);
    assert!(!ep_cleared.injected);
    assert_eq!(ep_cleared.estimated_tokens, 0);
}
