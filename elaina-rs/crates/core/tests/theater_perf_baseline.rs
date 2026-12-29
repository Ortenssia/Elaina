//! Repeatable, zero-side-effect performance baseline & behavioral invariant suite
//! for Surface B (VN RP Theater) — Step 2 of the Theater Performance Baseline &
//! Architecture Governance Program.
//!
//! Run with:
//! `cargo test -p elaina-core --test theater_perf_baseline -- --nocapture`

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use elaina_core::domain::stage::{
    default_direct_narrative_preset, CameraCue, CharacterCard, CharacterVisualKind,
    InjectionPosition, LorebookEntryTemporal, LorebookMatch, LorebookPosition,
    LorebookTemporalState, MemoryScope, PromptBlock, PromptRole, SceneDirective, StageBeat,
    StageSurface, TheaterBranchPersonaState, TheaterPersonaDossierEntry,
    TheaterUniversalCharacterState, TheaterUniversalLocationNode, TheaterUniversalSceneState,
    TheaterUniversalWorldState, STAGE_BEAT_SCHEMA_ID,
};
use elaina_core::runtime::theater::{
    TheaterCompactionSettings, TheaterDrawingConfig, TheaterManager,
    TheaterMemoryTableUpdateMode, TheaterSession, TheaterStoryNode, TheaterTurn,
};
use elaina_core::service::performance::{
    assemble_theater_prompt, default_theater_memory_tables, AttributedLoreHit, CbsContext,
    CbsRuntimeState, HistoryTurnPair, PromptAssemblyInput, TheaterMemoryTable,
};
use serde_json::{json, Value};

/// RAII temporary workspace directory that guarantees cleanup on drop so tests
/// never leak files or mutate user `Data/Theater`.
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
            "elaina_theater_perf_{tag}_{}_{}",
            std::process::id(),
            nanos
        ));
        std::fs::create_dir_all(&root).expect("create temp workspace dir");
        Self { root }
    }
}

impl Drop for TempWorkspaceGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn make_stage_beat(seq: u64, speaker: &str, display_text: String, scene_tag: &str) -> StageBeat {
    StageBeat {
        schema_id: STAGE_BEAT_SCHEMA_ID.into(),
        sequence: seq,
        surface: StageSurface::Theater,
        speaker_id: speaker.into(),
        display_text,
        speech_text: String::new(),
        speech_language: "zh".into(),
        emotion: "calm".into(),
        motion: "none".into(),
        posture: None,
        pause_after_ms: 250,
        presence_level: Default::default(),
        camera: Some(CameraCue::Center),
        scene_directive: Some(SceneDirective {
            scene_tag: scene_tag.into(),
            lighting: Some("warm_lamp".into()),
            bgm_mood: Some("quiet_rain".into()),
            prompt_hint: None,
            generate_cg: false,
        }),
        final_beat: true,
    }
}

fn make_empty_session(id: &str, card_id: &str) -> TheaterSession {
    TheaterSession {
        id: id.into(),
        title: format!("Baseline Session {id}"),
        card_id: card_id.into(),
        greeting_index: Some(0),
        memory_scope: MemoryScope::Isolated,
        flowback_opt_in: false,
        current_scene_tag: Some("rainy_inn".into()),
        current_lighting: Some("warm_lamp".into()),
        current_bgm_mood: Some("quiet_rain".into()),
        current_background_path: None,
        turns: Vec::new(),
        story_nodes: Vec::new(),
        active_leaf_id: None,
        preset_id: None,
        persona_id: None,
        user_name_override: None,
        author_note: String::new(),
        author_note_depth: 4,
        author_note_role: PromptRole::System,
        scene_constraints: Vec::new(),
        story_summary: String::new(),
        branch_summaries: BTreeMap::new(),
        chronicles: Vec::new(),
        memory_tables: Vec::new(),
        memory_table_enabled: true,
        memory_table_auto_extract: true,
        memory_table_update_mode: TheaterMemoryTableUpdateMode::Sidecar,
        compaction: TheaterCompactionSettings::default(),
        stream_output: true,
        drawing: TheaterDrawingConfig::default(),
        provider_override: None,
        model_override: None,
        worldbook_ids: Vec::new(),
        variables: BTreeMap::new(),
        chat_metadata: serde_json::Map::new(),
        hidden_turn_ids: Vec::new(),
        history_window_anchor_node_id: None,
        branch_history_window_anchors: BTreeMap::new(),
        persona_analyzer_enabled: false,
        persona_analyzer_config: None,
        branch_persona_dossiers: BTreeMap::new(),
        mind_journal: None,
        resource_ledger: None,
        universal_status_config: None,
        branch_universal_states: BTreeMap::new(),
        world_inference_enabled: false,
        play_mode: Default::default(),
        budget_tier: Default::default(),
        guest_card_ids: Vec::new(),
        speaker_voice_map: BTreeMap::new(),
        prompt_injections: Vec::new(),
        last_prompt_trace: None,
        updated_at: "2026-12-26T00:00:00Z".into(),
    }
}

fn make_heavy_memory_tables(node_idx: usize) -> Vec<TheaterMemoryTable> {
    let mut tables = default_theater_memory_tables();
    // Populate realistic rows across all 6 sheets (~18 KiB serialized per node).
    let pad = "旅店雨夜长廊壁炉红茶怀表古籍线索";
    for (sheet_idx, tbl) in tables.iter_mut().enumerate() {
        let col_count = tbl.columns.len().max(1);
        for row_idx in 0..4 {
            let mut row = Vec::with_capacity(col_count);
            for c in 0..col_count {
                row.push(format!(
                    "n{node_idx:03}_s{sheet_idx}_r{row_idx}_c{c}:{pad}"
                ));
            }
            tbl.rows.push(row);
        }
    }
    tables
}

fn make_heavy_stat_data(node_idx: usize) -> Value {
    // Realistic ~20 KiB MVU stat_data payload per node.
    let mut inventory = Vec::with_capacity(24);
    for item_idx in 0..24 {
        inventory.push(json!({
            "id": format!("item_{item_idx:02}"),
            "name": format!("旅途遗物#{item_idx:02}"),
            "count": (node_idx + item_idx) % 9 + 1,
            "quality": "fine",
            "note": "银质纹章与手绘星图刻痕，微弱魔力残留，需在月相交汇前完成鉴定与校核。".repeat(3),
        }));
    }
    let mut relations = serde_json::Map::new();
    for npc_idx in 0..16 {
        relations.insert(
            format!("npc_{npc_idx:02}"),
            json!({
                "affinity": (node_idx as i64 + npc_idx as i64) % 100,
                "trust": 65,
                "location": format!("港镇区域_{npc_idx:02}"),
                "status": "在场并密切留意旅店大厅内的对话动向与茶杯温度变化。".repeat(4),
            }),
        );
    }
    json!({
        "chapter": node_idx + 1,
        "time": format!("第{}日 黄昏 18:{:02}", (node_idx / 24) + 1, node_idx % 60),
        "location": format!("港口旅店·第{}幕大厅", node_idx + 1),
        "weather": "细雨微风",
        "stats": {
            "hp": 100,
            "mp": 84,
            "stamina": 72,
            "gold": 1250 + node_idx * 5,
            "reputation": node_idx,
        },
        "inventory": inventory,
        "relations": relations,
    })
}

fn make_heavy_variables(node_idx: usize) -> BTreeMap<String, String> {
    let mut vars = BTreeMap::new();
    vars.insert("active_chapter".into(), format!("chapter_{node_idx:03}"));
    vars.insert("leaf_marker".into(), format!("marker_for_node_{node_idx:03}"));
    for k in 0..38 {
        vars.insert(
            format!("var_slot_{k:02}"),
            format!("val_{node_idx:03}_{k:02}_剧情变量追踪记录状态快照"),
        );
    }
    vars
}

fn make_heavy_lorebook_state(node_idx: usize) -> LorebookTemporalState {
    let mut entries = BTreeMap::new();
    for idx in 0..24 {
        entries.insert(
            format!("card::lore_entry_{idx:02}"),
            LorebookEntryTemporal {
                sticky_until_turn: node_idx + (idx % 5) + 1,
                cooldown_until_turn: node_idx + (idx % 3),
            },
        );
    }
    LorebookTemporalState { entries }
}

fn make_persona_state(node_id: &str, marker: &str) -> TheaterBranchPersonaState {
    let mut task_bookmarks = BTreeMap::new();
    task_bookmarks.insert("persona_arc_default".into(), node_id.into());
    TheaterBranchPersonaState {
        entries: vec![TheaterPersonaDossierEntry {
            id: format!("dossier_{node_id}"),
            task_id: "persona_arc_default".into(),
            output_key: "动态人设档案".into(),
            title: format!("心理档案 {marker}"),
            content: format!("角色心境与关系演进快照：{marker}。保持克制试探与温和观察。"),
            extra_keys: Vec::new(),
            group: "active".into(),
            enabled: true,
            constant: true,
            depth_override: Some(2),
            order: 78,
            updated_at: 1_735_200_000,
            source_node_id: Some(node_id.into()),
            source_floor: None,
            sanitized_hits: 0,
            ontology_mind: None,
        }],
        task_bookmarks,
        last_run_at: Some(1_735_200_000),
        last_error: None,
    }
}

fn make_universal_state(node_id: &str, marker: &str) -> TheaterUniversalWorldState {
    TheaterUniversalWorldState {
        scene: TheaterUniversalSceneState {
            time_label: format!("黄昏 · {marker}"),
            weather_label: "细雨".into(),
            atmosphere: format!("壁炉微暖 ({marker})"),
            current_location_id: format!("loc_{marker}"),
            current_location_name: format!("港镇旅店 ({marker})"),
            recent_events: Vec::new(),
        },
        characters: vec![TheaterUniversalCharacterState {
            id: "elaina".into(),
            name: "伊蕾娜".into(),
            present: true,
            location_id: format!("loc_{marker}"),
            location_name: format!("港镇旅店 ({marker})"),
            mood: format!("从容 ({marker})"),
            outfit_outer: "黑色魔女长袍".into(),
            ..Default::default()
        }],
        relationships: Vec::new(),
        commitments: Vec::new(),
        locations: vec![TheaterUniversalLocationNode {
            id: format!("loc_{marker}"),
            name: format!("港镇旅店 ({marker})"),
            kind: "room".into(),
            persistent_desc: format!("场景标记 {marker}"),
            ..Default::default()
        }],
        last_updated_at: Some(1_735_200_000),
        last_analyzed_node_id: Some(node_id.into()),
        last_error: None,
    }
}

/// Test 1: Synthetic 500-node heavy session (~100 KiB/node) timing 5 consecutive
/// branch state queries + `turns_for_node_path` on the leaf node.
#[test]
fn baseline_500_heavy_node_branch_queries() {
    const NODE_COUNT: usize = 500;
    let mut session = make_empty_session("sess_perf_500", "card_perf_500");

    // Pre-build base prose chunks so each node serializes to ~100 KiB.
    let raw_prose_unit = "黄昏细雨敲打在异国港镇旅店的木格窗棂上，炉火投下柔和暖光，桌上的红茶升起细密白雾，旅人翻开泛黄的旅行手记记录沿途见闻与奇谭。".repeat(325);
    let display_prose_unit = "细雨落窗，红茶微温，旅途的故事在炉火光影间缓缓铺陈。".repeat(160);

    let mut total_node_bytes: usize = 0;
    let mut prev_id: Option<String> = None;

    for i in 0..NODE_COUNT {
        let node_id = format!("node_{i:03}");
        let raw_output = format!("[turn:{i:03}] {raw_prose_unit}");
        let display_text = format!("[beat:{i:03}] {display_prose_unit}");
        let stat_data = make_heavy_stat_data(i);
        let memory_tables = make_heavy_memory_tables(i);
        let variables = make_heavy_variables(i);
        let lorebook_state = make_heavy_lorebook_state(i);

        let stage_turn = TheaterTurn {
            id: node_id.clone(),
            role: "stage".into(),
            user_input: None,
            user_attachments: Vec::new(),
            beats: vec![make_stage_beat(
                (i + 1) as u64,
                "elaina",
                display_text,
                "rainy_inn",
            )],
            suggested_actions: vec!["续杯红茶".into(), "翻阅手记".into()],
            background_path: Some("backgrounds/rainy_inn.webp".into()),
            cg_path: None,
            cg_prompt: None,
            inline_illustrations: Vec::new(),
            thinking_text: None,
            metrics: None,
            stat_data: None,
            raw_output: Some(raw_output),
            extra: serde_json::Map::new(),
            created_at: format!("2026-12-26T00:{:02}:{:02}Z", (i / 60) % 60, i % 60),
        };

        let node = TheaterStoryNode {
            id: node_id.clone(),
            parent_id: prev_id.clone(),
            user_input: if i == 0 {
                None
            } else {
                Some(format!("第 {i} 幕行动：推开旅店木门并询问近况。"))
            },
            user_attachments: Vec::new(),
            stage_turn,
            stat_data: Some(stat_data),
            memory_tables: Some(memory_tables),
            variables: Some(variables),
            lorebook_state: Some(lorebook_state),
            chat_metadata: None,
            extra: serde_json::Map::new(),
            content_revision: 0,
            created_at: format!("2026-12-26T00:{:02}:{:02}Z", (i / 60) % 60, i % 60),
        };

        if i == 0 || i == NODE_COUNT - 1 {
            total_node_bytes += serde_json::to_vec(&node).expect("serialize node").len();
        }
        session.story_nodes.push(node);
        prev_id = Some(node_id);
    }

    let leaf_id = format!("node_{:03}", NODE_COUNT - 1);
    session.active_leaf_id = Some(leaf_id.clone());
    session.set_branch_persona_state("node_000", make_persona_state("node_000", "root"));
    session.set_branch_persona_state(&leaf_id, make_persona_state(&leaf_id, "leaf_499"));
    session.set_branch_universal_state("node_000", make_universal_state("node_000", "root"));
    session.set_branch_universal_state(&leaf_id, make_universal_state(&leaf_id, "leaf_499"));

    let avg_node_bytes = total_node_bytes / 2;
    assert!(
        avg_node_bytes >= 80 * 1024,
        "expected synthetic node size ~100 KiB (>= 80 KiB), got {avg_node_bytes} bytes"
    );

    // Time the 5 consecutive branch queries on the leaf node.
    let t_queries_start = Instant::now();

    let t0 = Instant::now();
    let vars = session.resolve_branch_variables(Some(&leaf_id));
    let vars_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let t1 = Instant::now();
    let mem_tables = session.resolve_branch_memory_tables(Some(&leaf_id));
    let mem_ms = t1.elapsed().as_secs_f64() * 1000.0;

    let t2 = Instant::now();
    let lore_state = session.resolve_branch_lorebook_state(Some(&leaf_id));
    let lore_ms = t2.elapsed().as_secs_f64() * 1000.0;

    let t3 = Instant::now();
    let persona_state = session.resolve_branch_persona_state(Some(&leaf_id));
    let persona_ms = t3.elapsed().as_secs_f64() * 1000.0;

    let t4 = Instant::now();
    let universal_state = session.resolve_branch_universal_state(Some(&leaf_id));
    let universal_ms = t4.elapsed().as_secs_f64() * 1000.0;

    let five_queries_ms = t_queries_start.elapsed().as_secs_f64() * 1000.0;

    let t5 = Instant::now();
    let turns = session.turns_for_node_path(Some(&leaf_id));
    let turns_ms = t5.elapsed().as_secs_f64() * 1000.0;

    let combined_ms = five_queries_ms + turns_ms;

    // Correctness assertions for all 5 branch queries + turns projection.
    assert_eq!(
        vars.get("leaf_marker").map(String::as_str),
        Some("marker_for_node_499")
    );
    assert_eq!(vars.len(), 40);

    assert_eq!(mem_tables.len(), 6);
    assert!(
        mem_tables[0].rows[0][0].starts_with("n499_s0_r0_c0:"),
        "expected leaf memory table row prefix n499_s0_r0_c0"
    );

    assert_eq!(lore_state.entries.len(), 24);
    assert_eq!(
        lore_state
            .entries
            .get("card::lore_entry_00")
            .map(|e| e.sticky_until_turn),
        Some(500)
    );

    assert_eq!(persona_state.entries.len(), 1);
    assert_eq!(
        persona_state.entries[0].source_node_id.as_deref(),
        Some("node_499")
    );
    assert!(persona_state.entries[0].content.contains("leaf_499"));

    assert_eq!(
        universal_state.last_analyzed_node_id.as_deref(),
        Some("node_499")
    );
    assert!(universal_state.scene.time_label.contains("leaf_499"));

    // Node 0 has no user_input; nodes 1..=499 have user_input -> 499 user + 500 stage = 999 turns.
    assert_eq!(turns.len(), 2 * NODE_COUNT - 1);
    assert_eq!(turns.first().map(|t| t.id.as_str()), Some("node_000"));
    assert_eq!(turns.last().map(|t| t.id.as_str()), Some("node_499"));
    assert_eq!(
        turns
            .last()
            .and_then(|t| t.stat_data.as_ref())
            .and_then(|v| v.get("chapter"))
            .and_then(Value::as_u64),
        Some(NODE_COUNT as u64)
    );

    println!(
        "BASELINE_500_NODE_MS={five_queries_ms:.2} (combined_with_turns_ms={combined_ms:.2}, turns_for_node_path_ms={turns_ms:.2}, avg_node_bytes={avg_node_bytes}, avg_node_kib={:.1})",
        avg_node_bytes as f64 / 1024.0
    );
    println!(
        "BASELINE_500_NODE_BREAKDOWN={}",
        json!({
            "nodeCount": NODE_COUNT,
            "avgNodeBytes": avg_node_bytes,
            "fiveBranchQueriesMs": (five_queries_ms * 100.0).round() / 100.0,
            "turnsForNodePathMs": (turns_ms * 100.0).round() / 100.0,
            "combinedMs": (combined_ms * 100.0).round() / 100.0,
            "perQueryMs": {
                "resolveBranchVariables": (vars_ms * 100.0).round() / 100.0,
                "resolveBranchMemoryTables": (mem_ms * 100.0).round() / 100.0,
                "resolveBranchLorebookState": (lore_ms * 100.0).round() / 100.0,
                "resolveBranchPersonaState": (persona_ms * 100.0).round() / 100.0,
                "resolveBranchUniversalState": (universal_ms * 100.0).round() / 100.0,
            }
        })
    );
}

fn find_local_theater_dir() -> Option<PathBuf> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let candidates = [
        // elaina-rs/crates/core -> ../../../Data/Theater
        manifest_dir.join("../../..").join("Data").join("Theater"),
        // fallback if workspace layout is one level shallower
        manifest_dir.join("../..").join("Data").join("Theater"),
    ];
    candidates.into_iter().find(|p| {
        p.is_dir() && (p.join("catalog_meta.json").is_file() || p.join("catalog.json").is_file())
    })
}

fn copy_json_dir_readonly(src_dir: &Path, dst_dir: &Path) -> std::io::Result<usize> {
    if !src_dir.is_dir() {
        return Ok(0);
    }
    std::fs::create_dir_all(dst_dir)?;
    let mut copied = 0usize;
    for entry in std::fs::read_dir(src_dir)?.flatten() {
        let src_path = entry.path();
        if src_path.is_file() && src_path.extension().and_then(|e| e.to_str()) == Some("json") {
            if let Some(name) = src_path.file_name() {
                std::fs::copy(&src_path, dst_dir.join(name))?;
                copied += 1;
            }
        }
    }
    Ok(copied)
}

/// Copy only catalog metadata + split JSON entities + migration marker files into
/// an isolated temp workspace so `TheaterManager::lock_catalog()` can NEVER write
/// to the real `Data/Theater` directory.
fn clone_theater_catalog_to_temp(src_theater_dir: &Path, dst_root: &Path) -> std::io::Result<()> {
    let dst_theater = dst_root.join("Data").join("Theater");
    std::fs::create_dir_all(&dst_theater)?;

    for filename in [
        "catalog_meta.json",
        "catalog.json",
        ".tavern_helper_backfill_v1.done",
        ".ruby_analyzer_backfill_v1.done",
    ] {
        let src_file = src_theater_dir.join(filename);
        if src_file.is_file() {
            std::fs::copy(&src_file, dst_theater.join(filename))?;
        }
    }
    // Always ensure backfill markers exist in the temp copy so avatar backfill does not
    // scan absent Avatars/ or rewrite cards unnecessarily.
    for marker in [
        ".tavern_helper_backfill_v1.done",
        ".ruby_analyzer_backfill_v1.done",
    ] {
        let dst_marker = dst_theater.join(marker);
        if !dst_marker.is_file() {
            std::fs::write(&dst_marker, "backfilled=0\n")?;
        }
    }

    copy_json_dir_readonly(&src_theater_dir.join("cards"), &dst_theater.join("cards"))?;
    copy_json_dir_readonly(
        &src_theater_dir.join("sessions"),
        &dst_theater.join("sessions"),
    )?;
    copy_json_dir_readonly(
        &src_theater_dir.join("presets"),
        &dst_theater.join("presets"),
    )?;
    Ok(())
}

/// Test 2: STRICTLY READ-ONLY baseline against local `Data/Theater` (cloned into
/// an isolated temp directory before instantiating `TheaterManager`).
/// Skips cleanly on CI or environments without a local library.
#[test]
fn baseline_local_library_slim_and_session_ipc() {
    let Some(src_theater_dir) = find_local_theater_dir() else {
        println!("SKIPPED (no local Data/Theater)");
        return;
    };

    let temp_ws = TempWorkspaceGuard::new("local_lib");
    clone_theater_catalog_to_temp(&src_theater_dir, &temp_ws.root)
        .expect("clone Data/Theater JSON catalog into isolated temp dir");

    let manager = TheaterManager::new(&temp_ws.root);

    // Prewarm catalog so snapshot & IPC serialization timings reflect warm steady-state
    // IPC cost (and also report cold load time separately).
    let t_load = Instant::now();
    let _ = manager.prewarm_catalog();
    let cold_load_ms = t_load.elapsed().as_secs_f64() * 1000.0;

    let t_slim = Instant::now();
    let slim_val = manager
        .snapshot_with_options(true, None)
        .expect("slim snapshot");
    let slim_bytes = serde_json::to_vec(&slim_val).expect("serialize slim snapshot");
    let slim_ms = t_slim.elapsed().as_secs_f64() * 1000.0;
    let slim_total_bytes = slim_bytes.len();
    assert!(slim_total_bytes > 0);

    let obj = slim_val
        .as_object()
        .expect("slim snapshot must be JSON object");
    let key_size = |k: &str| -> usize {
        obj.get(k)
            .map(|v| serde_json::to_vec(v).expect("serialize key").len())
            .unwrap_or(0)
    };
    let cards_bytes = key_size("cards");
    let sessions_bytes = key_size("sessions");
    let presets_bytes = key_size("presets");
    let worldbooks_bytes = key_size("worldbooks");

    let mut other_bytes = 0usize;
    let mut other_breakdown: BTreeMap<String, usize> = BTreeMap::new();
    for (k, v) in obj {
        if matches!(
            k.as_str(),
            "cards" | "sessions" | "presets" | "worldbooks"
        ) {
            continue;
        }
        let sz = serde_json::to_vec(v).expect("serialize other key").len();
        other_bytes += sz;
        other_breakdown.insert(k.clone(), sz);
    }

    let card_count = obj
        .get("cards")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    let session_list = obj
        .get("sessions")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let preset_count = obj
        .get("presets")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    let worldbook_count = obj
        .get("worldbooks")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);

    println!(
        "COLD_CATALOG_LOAD_MS={cold_load_ms:.2} (cards={card_count}, sessions={}, presets={preset_count}, worldbooks={worldbook_count})",
        session_list.len()
    );
    println!(
        "SLIM_SNAPSHOT_BYTES={slim_total_bytes} ({:.2} KiB / {:.3} MiB, slim_snapshot_ms={slim_ms:.2})",
        slim_total_bytes as f64 / 1024.0,
        slim_total_bytes as f64 / (1024.0 * 1024.0)
    );
    println!(
        "SLIM_SNAPSHOT_BREAKDOWN={}",
        json!({
            "totalBytes": slim_total_bytes,
            "cardsBytes": cards_bytes,
            "sessionsBytes": sessions_bytes,
            "presetsBytes": presets_bytes,
            "worldbooksBytes": worldbooks_bytes,
            "otherBytes": other_bytes,
            "otherKeys": other_breakdown,
        })
    );

    if session_list.is_empty() {
        println!("LARGEST_SESSION_ID=NONE (0 sessions in local Data/Theater)");
        return;
    }

    // Locate largest session by serialized IPC payload size (matching `theater_session` read).
    let mut largest: Option<(String, usize, usize, usize, usize, usize, f64)> = None;
    for s_summary in &session_list {
        let Some(sid) = s_summary.get("id").and_then(Value::as_str) else {
            continue;
        };
        let t_ipc = Instant::now();
        let val = manager
            .get_session_payload(sid)
            .expect("get_session_payload");
        let raw_bytes = serde_json::to_vec(&val).expect("to_vec session");
        let serialize_ms = t_ipc.elapsed().as_secs_f64() * 1000.0;
        let total_bytes = raw_bytes.len();
        let node_count = val
            .get("storyNodes")
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0);
        let turn_count = s_summary
            .get("turnCount")
            .and_then(Value::as_u64)
            .map(|n| n as usize)
            .unwrap_or_else(|| {
                val.get("turns")
                    .and_then(Value::as_array)
                    .map(Vec::len)
                    .unwrap_or(0)
            });
        if node_count > 0 {
            assert_eq!(
                val.get("turnsDerivedFromStoryNodes").and_then(Value::as_bool),
                Some(true),
                "non-empty story-tree session IPC payload must deduplicate turns"
            );
            assert!(
                val.get("turns")
                    .and_then(Value::as_array)
                    .is_some_and(Vec::is_empty),
                "deduplicated session IPC payload must emit empty turns array"
            );
        }

        let is_bigger = largest
            .as_ref()
            .map(|prev| total_bytes > prev.1)
            .unwrap_or(true);
        if is_bigger {
            let turns_bytes = val
                .get("turns")
                .map(|v| serde_json::to_vec(v).expect("serialize turns").len())
                .unwrap_or(0);
            let story_nodes_bytes = val
                .get("storyNodes")
                .map(|v| serde_json::to_vec(v).expect("serialize storyNodes").len())
                .unwrap_or(0);
            largest = Some((
                sid.to_string(),
                total_bytes,
                turns_bytes,
                story_nodes_bytes,
                node_count,
                turn_count,
                serialize_ms,
            ));
        }
    }

    let (
        largest_id,
        total_bytes,
        turns_bytes,
        story_nodes_bytes,
        node_count,
        turn_count,
        serialize_ms,
    ) = largest.expect("at least one session measured");
    assert!(total_bytes > 0);

    // Re-time zero-clone IPC serialization of the largest session once more for a clean warm reading.
    let t_warm = Instant::now();
    let warm_val = manager
        .get_session_payload(&largest_id)
        .expect("warm get_session_payload");
    let warm_bytes = serde_json::to_vec(&warm_val).expect("warm to_vec");
    let warm_serialize_ms = t_warm.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(warm_bytes.len(), total_bytes);

    let dedup_blob_count = warm_val
        .get("ipcDedupBlobs")
        .and_then(Value::as_object)
        .map(serde_json::Map::len)
        .unwrap_or(0);
    let dedup_blobs_bytes = warm_val
        .get("ipcDedupBlobs")
        .map(|v| serde_json::to_vec(v).expect("serialize ipcDedupBlobs").len())
        .unwrap_or(0);

    let turns_pct = (turns_bytes as f64 / total_bytes as f64) * 100.0;
    let nodes_pct = (story_nodes_bytes as f64 / total_bytes as f64) * 100.0;
    println!("LARGEST_SESSION_ID={largest_id}");
    println!(
        "LARGEST_SESSION_TOTAL_BYTES={total_bytes} ({:.2} KiB / {:.3} MiB)",
        total_bytes as f64 / 1024.0,
        total_bytes as f64 / (1024.0 * 1024.0)
    );
    println!(
        "LARGEST_SESSION_TURNS_BYTES={turns_bytes} ({:.2} KiB / {:.3} MiB, {turns_pct:.1}%)",
        turns_bytes as f64 / 1024.0,
        turns_bytes as f64 / (1024.0 * 1024.0)
    );
    println!(
        "LARGEST_SESSION_STORY_NODES_BYTES={story_nodes_bytes} ({:.2} KiB / {:.3} MiB, {nodes_pct:.1}%)",
        story_nodes_bytes as f64 / 1024.0,
        story_nodes_bytes as f64 / (1024.0 * 1024.0)
    );
    println!(
        "LARGEST_SESSION_IPC_DEDUP_BLOBS={dedup_blob_count} (bytes={dedup_blobs_bytes}, {:.2} KiB)",
        dedup_blobs_bytes as f64 / 1024.0
    );
    println!(
        "LARGEST_SESSION_SERIALIZE_MS={warm_serialize_ms:.2} (with_clone_ms={serialize_ms:.2}, node_count={node_count}, turn_count={turn_count})"
    );
    // Transport-only omission invariant: backend-only `catgod_oracle` must never leak
    // across IPC in root `chatMetadata`, `storyNodes[*].chatMetadata`, `storyNodes[*].extra`,
    // or `storyNodes[*].stageTurn.extra`.
    assert!(
        warm_val
            .get("chatMetadata")
            .and_then(Value::as_object)
            .is_none_or(|m| !m.contains_key("catgod_oracle")),
        "IPC root chatMetadata must omit backend-only catgod_oracle"
    );
    if let Some(nodes) = warm_val.get("storyNodes").and_then(Value::as_array) {
        for (idx, node) in nodes.iter().enumerate() {
            assert!(
                node.get("chatMetadata")
                    .and_then(Value::as_object)
                    .is_none_or(|m| !m.contains_key("catgod_oracle")),
                "IPC storyNodes[{idx}].chatMetadata must omit backend-only catgod_oracle"
            );
            assert!(
                node.get("extra")
                    .and_then(Value::as_object)
                    .is_none_or(|m| !m.contains_key("catgod_oracle")),
                "IPC storyNodes[{idx}].extra must omit backend-only catgod_oracle"
            );
            assert!(
                node.get("stageTurn")
                    .and_then(|t| t.get("extra"))
                    .and_then(Value::as_object)
                    .is_none_or(|m| !m.contains_key("catgod_oracle")),
                "IPC storyNodes[{idx}].stageTurn.extra must omit backend-only catgod_oracle"
            );
        }
    }

    if node_count <= 40 && dedup_blob_count > 0 {
        const MAX_DEDUP_SESSION_IPC_BYTES: usize = 2_621_440; // 2.5 MiB
        assert!(
            total_bytes <= MAX_DEDUP_SESSION_IPC_BYTES,
            "deduplicated {node_count}-node session IPC payload ({total_bytes} bytes / {:.3} MiB) must stay <= 2.5 MiB",
            total_bytes as f64 / (1024.0 * 1024.0)
        );
    }
}

/// Test 3: Golden structural contract for `TheaterSession::turns_for_node_path`
/// across root node, multi-branch tree, user attachments, `stat_data`, `stage_turn` beats,
/// and sibling switching (guards Step 4 IPC `turns` deduplication).
#[test]
fn baseline_turns_for_node_path_contract_parity() {
    let mut session = make_empty_session("sess_contract", "card_contract");

    let mut root_extra = serde_json::Map::new();
    root_extra.insert("openingTag".into(), json!("prologue"));

    let root_node = TheaterStoryNode {
        id: "node_root".into(),
        parent_id: None,
        user_input: None,
        user_attachments: Vec::new(),
        stage_turn: TheaterTurn {
            id: "node_root".into(),
            role: "stage".into(),
            user_input: None,
            user_attachments: Vec::new(),
            beats: vec![
                make_stage_beat(1, "elaina", "序幕第一拍：细雨初落。".into(), "inn_hall"),
                make_stage_beat(2, "elaina", "序幕第二拍：红茶端上木桌。".into(), "inn_hall"),
            ],
            suggested_actions: vec!["落座".into()],
            background_path: Some("bg/inn_hall.png".into()),
            cg_path: None,
            cg_prompt: None,
            inline_illustrations: Vec::new(),
            thinking_text: None,
            metrics: None,
            // Legacy stat_data on stage_turn only (node.stat_data = None) must survive projection.
            stat_data: Some(json!({ "hp": 100, "source": "legacy_stage_turn" })),
            raw_output: Some("raw_root".into()),
            extra: serde_json::Map::new(),
            created_at: "2026-12-26T01:00:00Z".into(),
        },
        stat_data: None,
        memory_tables: None,
        variables: None,
        lorebook_state: None,
        chat_metadata: None,
        extra: root_extra.clone(),
        content_revision: 0,
        created_at: "2026-12-26T01:00:00Z".into(),
    };

    let mut a1_user_extra = serde_json::Map::new();
    a1_user_extra.insert("clientTag".into(), json!("branch_a1_user"));
    let branch_a1 = TheaterStoryNode {
        id: "node_a1".into(),
        parent_id: Some("node_root".into()),
        user_input: Some("我向伊蕾娜递出一张泛黄地图。".into()),
        user_attachments: vec!["data:image/png;base64,AAAA".into()],
        stage_turn: TheaterTurn {
            id: "node_a1".into(),
            role: "stage".into(),
            user_input: None,
            user_attachments: Vec::new(),
            beats: vec![make_stage_beat(
                3,
                "elaina",
                "分支A1：她接过地图仔细端详。".into(),
                "inn_table",
            )],
            suggested_actions: vec!["追问路线".into()],
            background_path: Some("bg/inn_table.png".into()),
            cg_path: None,
            cg_prompt: None,
            inline_illustrations: Vec::new(),
            thinking_text: None,
            metrics: None,
            // Node-level stat_data must take precedence over stale stage_turn.stat_data.
            stat_data: Some(json!({ "hp": 50, "source": "stale_stage_turn" })),
            raw_output: Some("raw_a1".into()),
            extra: serde_json::Map::new(),
            created_at: "2026-12-26T01:01:00Z".into(),
        },
        stat_data: Some(json!({ "hp": 95, "source": "canonical_node_a1" })),
        memory_tables: None,
        variables: None,
        lorebook_state: None,
        chat_metadata: None,
        extra: a1_user_extra.clone(),
        content_revision: 0,
        created_at: "2026-12-26T01:01:00Z".into(),
    };

    // Attachment-only user turn (user_input = None, user_attachments non-empty) must still emit user turn.
    let branch_a2 = TheaterStoryNode {
        id: "node_a2".into(),
        parent_id: Some("node_a1".into()),
        user_input: None,
        user_attachments: vec!["data:image/webp;base64,BBBB".into()],
        stage_turn: TheaterTurn {
            id: "node_a2".into(),
            role: "stage".into(),
            user_input: None,
            user_attachments: Vec::new(),
            beats: vec![make_stage_beat(
                4,
                "elaina",
                "分支A2：她抬头看向你展示的徽章。".into(),
                "inn_table",
            )],
            suggested_actions: Vec::new(),
            background_path: Some("bg/inn_table.png".into()),
            cg_path: None,
            cg_prompt: None,
            inline_illustrations: Vec::new(),
            thinking_text: None,
            metrics: None,
            stat_data: None,
            raw_output: Some("raw_a2".into()),
            extra: serde_json::Map::new(),
            created_at: "2026-12-26T01:02:00Z".into(),
        },
        stat_data: Some(json!({ "hp": 90, "badgeShown": true })),
        memory_tables: None,
        variables: None,
        lorebook_state: None,
        chat_metadata: None,
        extra: serde_json::Map::new(),
        content_revision: 0,
        created_at: "2026-12-26T01:02:00Z".into(),
    };

    // Sibling branch B1 directly under root.
    let branch_b1 = TheaterStoryNode {
        id: "node_b1".into(),
        parent_id: Some("node_root".into()),
        user_input: Some("我转身离开旅店走入雨巷。".into()),
        user_attachments: Vec::new(),
        stage_turn: TheaterTurn {
            id: "node_b1".into(),
            role: "stage".into(),
            user_input: None,
            user_attachments: Vec::new(),
            beats: vec![make_stage_beat(
                3,
                "elaina",
                "分支B1：她在门口轻轻叹息。".into(),
                "rainy_alley",
            )],
            suggested_actions: Vec::new(),
            background_path: Some("bg/rainy_alley.png".into()),
            cg_path: None,
            cg_prompt: None,
            inline_illustrations: Vec::new(),
            thinking_text: None,
            metrics: None,
            stat_data: None,
            raw_output: Some("raw_b1".into()),
            extra: serde_json::Map::new(),
            created_at: "2026-12-26T01:03:00Z".into(),
        },
        stat_data: Some(json!({ "hp": 80, "branch": "B1" })),
        memory_tables: None,
        variables: None,
        lorebook_state: None,
        chat_metadata: None,
        extra: serde_json::Map::new(),
        content_revision: 0,
        created_at: "2026-12-26T01:03:00Z".into(),
    };

    session.story_nodes = vec![root_node, branch_a1, branch_a2, branch_b1];

    // 1. Empty / unknown leaf handling.
    assert!(session.turns_for_node_path(None).is_empty());
    assert!(session.turns_for_node_path(Some("missing_node")).is_empty());

    // 2. Root-only path: 1 stage turn, no user turn, inherits node.extra & legacy stage_turn.stat_data.
    let root_turns = session.turns_for_node_path(Some("node_root"));
    assert_eq!(root_turns.len(), 1);
    assert_eq!(root_turns[0].id, "node_root");
    assert_eq!(root_turns[0].role, "stage");
    assert_eq!(root_turns[0].beats.len(), 2);
    assert_eq!(root_turns[0].extra, root_extra);
    assert_eq!(
        root_turns[0].stat_data,
        Some(json!({ "hp": 100, "source": "legacy_stage_turn" }))
    );

    // 3. Branch A2 path: root(stage) + user_a1 + a1(stage) + user_a2 + a2(stage) = 5 turns.
    let turns_a = session.turns_for_node_path(Some("node_a2"));
    let ids_a: Vec<&str> = turns_a.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(
        ids_a,
        vec![
            "node_root",
            "user_node_a1",
            "node_a1",
            "user_node_a2",
            "node_a2"
        ]
    );
    // Verify synthesized user_node_a1 contract.
    assert_eq!(turns_a[1].role, "user");
    assert_eq!(
        turns_a[1].user_input.as_deref(),
        Some("我向伊蕾娜递出一张泛黄地图。")
    );
    assert_eq!(
        turns_a[1].user_attachments,
        vec!["data:image/png;base64,AAAA".to_string()]
    );
    assert_eq!(
        turns_a[1].background_path.as_deref(),
        Some("bg/inn_table.png")
    );
    assert!(turns_a[1].beats.is_empty());
    assert!(turns_a[1].stat_data.is_none());
    assert_eq!(turns_a[1].extra, a1_user_extra);

    // Verify canonical node.stat_data overrides legacy stage_turn.stat_data on node_a1.
    assert_eq!(
        turns_a[2].stat_data,
        Some(json!({ "hp": 95, "source": "canonical_node_a1" }))
    );
    assert_eq!(turns_a[2].beats[0].display_text, "分支A1：她接过地图仔细端详。");

    // Verify attachment-only user_node_a2 turn.
    assert_eq!(turns_a[3].role, "user");
    assert!(turns_a[3].user_input.is_none());
    assert_eq!(
        turns_a[3].user_attachments,
        vec!["data:image/webp;base64,BBBB".to_string()]
    );
    assert_eq!(
        turns_a[4].stat_data,
        Some(json!({ "hp": 90, "badgeShown": true }))
    );

    // 4. Sibling switch to branch B1: root(stage) + user_b1 + b1(stage) = 3 turns, zero leakage from A.
    let turns_b = session.turns_for_node_path(Some("node_b1"));
    let ids_b: Vec<&str> = turns_b.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids_b, vec!["node_root", "user_node_b1", "node_b1"]);
    assert_eq!(
        turns_b[1].background_path.as_deref(),
        Some("bg/rainy_alley.png")
    );
    assert_eq!(
        turns_b[2].stat_data,
        Some(json!({ "hp": 80, "branch": "B1" }))
    );

    // 5. Parity with `ensure_story_tree()` hydration when `turns` is omitted (e.g. from disk/IPC).
    session.active_leaf_id = Some("node_a2".into());
    session.turns.clear();
    session.ensure_story_tree();
    assert_eq!(
        serde_json::to_value(&session.turns).unwrap(),
        serde_json::to_value(&turns_a).unwrap()
    );
}

fn make_test_card() -> CharacterCard {
    CharacterCard {
        id: "card_invariant_test".into(),
        name: "伊蕾娜".into(),
        character_version: "1.0".into(),
        source_update_url: None,
        description: "旅途中的灰之魔女，银灰长发与琉璃眼眸。".into(),
        personality: "从容、聪慧、略带调皮。".into(),
        scenario: "雨夜港口小镇旅店。".into(),
        first_mes: "外面的雨看来一时半会儿停不了呢。".into(),
        mes_example: String::new(),
        system_prompt: String::new(),
        creator_notes: String::new(),
        post_history_instructions: String::new(),
        alternate_greetings: Vec::new(),
        tags: vec!["测试".into()],
        visual_kind: CharacterVisualKind::CardAvatar,
        avatar_path: None,
        expression_sprites: BTreeMap::new(),
        voice_binding: None,
        memory_scope: MemoryScope::Isolated,
        lorebook: Vec::new(),
        linked_worldbooks: Vec::new(),
        regex_scripts: Vec::new(),
        tavern_helper_scripts: Vec::new(),
        ruby_analyzer_config: None,
        ..Default::default()
    }
}

/// Test 4: Deterministic prompt assembly, disabled preset slot suppression (P1-01),
/// and strict branch isolation for variables, memory tables, lorebook state,
/// persona dossiers, and universal world state across divergent branches.
#[test]
fn baseline_rp_prompt_and_branch_invariants() {
    let mut preset = default_direct_narrative_preset();
    // Insert an enabled sentinel slot and a disabled sentinel slot (P1-01 guard).
    preset.prompts.push(PromptBlock {
        id: "blk_enabled_sentinel".into(),
        name: "Enabled Sentinel".into(),
        identifier: "enabled_sentinel".into(),
        role: PromptRole::System,
        content: "SENTINEL_ENABLED_SLOT_PRESENT_42".into(),
        enabled: true,
        marker: false,
        injection_position: InjectionPosition::Relative,
        injection_depth: 0,
        injection_order: 900,
        forbid_overrides: false,
    });
    preset.prompts.push(PromptBlock {
        id: "blk_disabled_sentinel".into(),
        name: "Disabled Sentinel".into(),
        identifier: "disabled_sentinel".into(),
        role: PromptRole::System,
        content: "SENTINEL_DISABLED_SLOT_MUST_NOT_LEAK_99".into(),
        enabled: false,
        marker: false,
        injection_position: InjectionPosition::Relative,
        injection_depth: 0,
        injection_order: 901,
        forbid_overrides: false,
    });
    // Also add a disabled InChat (@D1) block to ensure both Relative and InChat disabled slots are suppressed.
    preset.prompts.push(PromptBlock {
        id: "blk_disabled_inchat_sentinel".into(),
        name: "Disabled InChat Sentinel".into(),
        identifier: "disabled_inchat_sentinel".into(),
        role: PromptRole::System,
        content: "SENTINEL_DISABLED_INCHAT_MUST_NOT_LEAK_77".into(),
        enabled: false,
        marker: false,
        injection_position: InjectionPosition::InChat,
        injection_depth: 1,
        injection_order: 50,
        forbid_overrides: false,
    });

    let card = make_test_card();
    let history = vec![
        HistoryTurnPair {
            node_id: Some("n0".into()),
            user_text: None,
            assistant_text: "外面的雨看来一时半会儿停不了呢。".into(),
            attachments: Vec::new(),
        },
        HistoryTurnPair {
            node_id: Some("n1".into()),
            user_text: Some("那我们点两杯热红茶吧。".into()),
            assistant_text: "正合我意，旅店的红茶配黄油面包最合适不过了。".into(),
            attachments: Vec::new(),
        },
    ];
    let lore_hits = vec![
        AttributedLoreHit {
            worldbook_name: "旅途设定集".into(),
            hit: LorebookMatch {
                id: "wb::port_town".into(),
                name: "港镇旅店".into(),
                content: "海港小镇的石砌旅店以炉火与红茶闻名。".into(),
                priority: 10,
                order: 10,
                position: LorebookPosition::BeforeChar,
                depth: 0,
                role: PromptRole::System,
                outlet_name: None,
                score: 1.0,
                matched_by_keyword: true,
                matched_by_semantic: false,
                matched_by_recursion: false,
                matched_by_sticky: false,
                constant: true,
            },
        },
        AttributedLoreHit {
            worldbook_name: "旅途设定集".into(),
            hit: LorebookMatch {
                id: "wb::silver_brooch".into(),
                name: "银质胸针".into(),
                content: "星纹银质胸针是魔女协会的正式凭证。".into(),
                priority: 20,
                order: 20,
                position: LorebookPosition::AtDepth,
                depth: 1,
                role: PromptRole::System,
                outlet_name: None,
                score: 0.95,
                matched_by_keyword: true,
                matched_by_semantic: false,
                matched_by_recursion: false,
                matched_by_sticky: false,
                constant: false,
            },
        },
    ];

    let run_assemble = || {
        let mut local_vars = BTreeMap::new();
        local_vars.insert("mood".into(), "calm".into());
        let mut global_vars = BTreeMap::new();
        global_vars.insert("world".into(), "wandering_witch".into());
        let cbs_ctx = CbsContext {
            char_name: "伊蕾娜",
            user_name: "旅人",
            session_id: "sess_invariant",
            turn_index: 3,
        };
        let mut cbs_state = CbsRuntimeState {
            local_vars: &mut local_vars,
            card_vars: None,
            global_vars: &mut global_vars,
            last_user_message: "那我们点两杯热红茶吧。",
            last_char_message: "正合我意，旅店的红茶配黄油面包最合适不过了。",
            stat_data: None,
            generation_type: "normal",
            model_name: "test-model",
        };
        let input = PromptAssemblyInput {
            preset: &preset,
            card: &card,
            history: &history,
            current_user_text: "今晚打算先讲哪一段见闻？",
            lore_hits: &lore_hits,
            companion_facts: &[],
            stage_state_note: "scene=rainy_inn",
            voice_lang: "zh",
            regex_scripts: &[],
            user_persona_name: "旅人",
            user_persona_description: "四处游历的学者。",
            story_summary: "两人在雨夜港镇旅店相遇。",
            author_note: "保持细腻克制的奇幻旅途叙事。",
            author_note_depth: 2,
            author_note_role: PromptRole::System,
            prune_old_status_blocks: true,
            keep_recent_status_turns: 2,
            hidden_archived_turns: 0,
            stat_data: None,
            all_lorebook_entries: &[],
            all_lorebook_book_names: &[],
            guided_instruction: None,
            memory_tables: &[],
            memory_table_enabled: false,
            memory_table_auto_extract: false,
            recalled_memories: &[],
            inject_typography_guide: false,
            history_window_anchor_node_id: None,
            sink_green_light_to_tail: true,
            current_user_attachments: &[],
            extra_d0_injections: &[],
            guest_character_bios: &[],
        };
        assemble_theater_prompt(input, &cbs_ctx, &mut cbs_state)
    };

    // 1. Determinism: byte-identical messages & lorebook hit order across repeated calls.
    let first = run_assemble();
    let second = run_assemble();
    let first_json = serde_json::to_string(&first.messages).expect("serialize first messages");
    let second_json = serde_json::to_string(&second.messages).expect("serialize second messages");
    assert_eq!(
        first_json, second_json,
        "prompt assembly must be byte-identical for identical inputs"
    );
    assert_eq!(first.prefill_prefix, second.prefill_prefix);
    let first_lore_ids: Vec<&str> = first
        .trace
        .lorebook_hits
        .iter()
        .map(|h| h.entry_id.as_str())
        .collect();
    let second_lore_ids: Vec<&str> = second
        .trace
        .lorebook_hits
        .iter()
        .map(|h| h.entry_id.as_str())
        .collect();
    assert_eq!(first_lore_ids, second_lore_ids);
    assert_eq!(first_lore_ids, vec!["wb::port_town", "wb::silver_brooch"]);

    // 2. Disabled preset slot suppression (P1-01).
    assert!(
        first_json.contains("SENTINEL_ENABLED_SLOT_PRESENT_42"),
        "enabled custom prompt block must be present"
    );
    assert!(
        !first_json.contains("SENTINEL_DISABLED_SLOT_MUST_NOT_LEAK_99"),
        "disabled relative preset slot leaked into assembled messages"
    );
    assert!(
        !first_json.contains("SENTINEL_DISABLED_INCHAT_MUST_NOT_LEAK_77"),
        "disabled in-chat preset slot leaked into assembled messages"
    );

    // 3. Branch-isolated variables, memory tables, lorebook state, persona state, and universal state.
    let mut session = make_empty_session("sess_branch_iso", "card_invariant_test");

    let make_node = |id: &str,
                     parent_id: Option<&str>,
                     vars: Option<BTreeMap<String, String>>,
                     mem: Option<Vec<TheaterMemoryTable>>,
                     lore: Option<LorebookTemporalState>| TheaterStoryNode {
        id: id.into(),
        parent_id: parent_id.map(ToOwned::to_owned),
        user_input: parent_id.map(|_| format!("input_{id}")),
        user_attachments: Vec::new(),
        stage_turn: TheaterTurn {
            id: id.into(),
            role: "stage".into(),
            user_input: None,
            user_attachments: Vec::new(),
            beats: vec![make_stage_beat(1, "elaina", format!("text_{id}"), "inn")],
            suggested_actions: Vec::new(),
            background_path: None,
            cg_path: None,
            cg_prompt: None,
            inline_illustrations: Vec::new(),
            thinking_text: None,
            metrics: None,
            stat_data: None,
            raw_output: Some(format!("raw_{id}")),
            extra: serde_json::Map::new(),
            created_at: "2026-12-26T02:00:00Z".into(),
        },
        stat_data: None,
        memory_tables: mem,
        variables: vars,
        lorebook_state: lore,
        chat_metadata: None,
        extra: serde_json::Map::new(),
        content_revision: 0,
        created_at: "2026-12-26T02:00:00Z".into(),
    };

    let mut vars_alpha = BTreeMap::new();
    vars_alpha.insert("route".into(), "alpha".into());
    vars_alpha.insert("alpha_only".into(), "yes".into());
    let mut mem_alpha = default_theater_memory_tables();
    mem_alpha[0].rows.push(vec!["alpha_row".into(); 5]);
    let mut lore_alpha = LorebookTemporalState::default();
    lore_alpha.entries.insert(
        "card::alpha_lore".into(),
        LorebookEntryTemporal {
            sticky_until_turn: 9,
            cooldown_until_turn: 2,
        },
    );

    let mut vars_beta = BTreeMap::new();
    vars_beta.insert("route".into(), "beta".into());
    vars_beta.insert("beta_only".into(), "yes".into());
    let mut mem_beta = default_theater_memory_tables();
    mem_beta[0].rows.push(vec!["beta_row".into(); 5]);
    let mut lore_beta = LorebookTemporalState::default();
    lore_beta.entries.insert(
        "card::beta_lore".into(),
        LorebookEntryTemporal {
            sticky_until_turn: 15,
            cooldown_until_turn: 4,
        },
    );

    // Tree: root (no snapshots) -> alpha_1 (snapshots) -> alpha_2 (inherits alpha_1)
    //                           -> beta_1  (snapshots)
    session.story_nodes = vec![
        make_node("root", None, None, None, None),
        make_node(
            "alpha_1",
            Some("root"),
            Some(vars_alpha),
            Some(mem_alpha),
            Some(lore_alpha),
        ),
        make_node("alpha_2", Some("alpha_1"), None, None, None),
        make_node(
            "beta_1",
            Some("root"),
            Some(vars_beta),
            Some(mem_beta),
            Some(lore_beta),
        ),
    ];
    session.set_branch_persona_state("alpha_1", make_persona_state("alpha_1", "ALPHA"));
    session.set_branch_persona_state("beta_1", make_persona_state("beta_1", "BETA"));
    session.set_branch_universal_state("alpha_1", make_universal_state("alpha_1", "ALPHA"));
    session.set_branch_universal_state("beta_1", make_universal_state("beta_1", "BETA"));

    // Branch Alpha (resolved at descendant `alpha_2`) inherits `alpha_1` and never sees `beta_1`.
    let alpha_vars = session.resolve_branch_variables(Some("alpha_2"));
    assert_eq!(alpha_vars.get("route").map(String::as_str), Some("alpha"));
    assert!(!alpha_vars.contains_key("beta_only"));

    let alpha_mem = session.resolve_branch_memory_tables(Some("alpha_2"));
    assert_eq!(alpha_mem[0].rows[0][0], "alpha_row");

    let alpha_lore = session.resolve_branch_lorebook_state(Some("alpha_2"));
    assert!(alpha_lore.entries.contains_key("card::alpha_lore"));
    assert!(!alpha_lore.entries.contains_key("card::beta_lore"));

    let alpha_persona = session.resolve_branch_persona_state(Some("alpha_2"));
    assert!(alpha_persona.entries[0].content.contains("ALPHA"));
    assert!(!alpha_persona.entries[0].content.contains("BETA"));

    let alpha_univ = session.resolve_branch_universal_state(Some("alpha_2"));
    assert!(alpha_univ.scene.time_label.contains("ALPHA"));
    assert!(!alpha_univ.scene.time_label.contains("BETA"));

    // Branch Beta sees ONLY `beta_1` and never sees `alpha_1`.
    let beta_vars = session.resolve_branch_variables(Some("beta_1"));
    assert_eq!(beta_vars.get("route").map(String::as_str), Some("beta"));
    assert!(!beta_vars.contains_key("alpha_only"));

    let beta_mem = session.resolve_branch_memory_tables(Some("beta_1"));
    assert_eq!(beta_mem[0].rows[0][0], "beta_row");

    let beta_lore = session.resolve_branch_lorebook_state(Some("beta_1"));
    assert!(beta_lore.entries.contains_key("card::beta_lore"));
    assert!(!beta_lore.entries.contains_key("card::alpha_lore"));

    let beta_persona = session.resolve_branch_persona_state(Some("beta_1"));
    assert!(beta_persona.entries[0].content.contains("BETA"));
    assert!(!beta_persona.entries[0].content.contains("ALPHA"));

    let beta_univ = session.resolve_branch_universal_state(Some("beta_1"));
    assert!(beta_univ.scene.time_label.contains("BETA"));
    assert!(!beta_univ.scene.time_label.contains("ALPHA"));

    // Root (ancestor-less) resets cleanly without leaking either branch.
    assert!(session.resolve_branch_variables(Some("root")).is_empty());
    assert!(session
        .resolve_branch_lorebook_state(Some("root"))
        .entries
        .is_empty());
    assert!(session
        .resolve_branch_persona_state(Some("root"))
        .entries
        .is_empty());
    assert!(session
        .resolve_branch_universal_state(Some("root"))
        .is_empty_world());
}

#[derive(Debug, Clone, Copy)]
struct ProcessMemSnapshot {
    working_set_bytes: u64,
    private_bytes: u64,
}

#[cfg(windows)]
fn read_process_memory_snapshot() -> Option<ProcessMemSnapshot> {
    #[repr(C)]
    struct ProcessMemoryCountersEx {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
        private_usage: usize,
    }
    extern "system" {
        fn GetCurrentProcess() -> *mut core::ffi::c_void;
        fn K32GetProcessMemoryInfo(
            process: *mut core::ffi::c_void,
            ppsmem_counters: *mut ProcessMemoryCountersEx,
            cb: u32,
        ) -> i32;
    }
    let mut counters = ProcessMemoryCountersEx {
        cb: std::mem::size_of::<ProcessMemoryCountersEx>() as u32,
        page_fault_count: 0,
        peak_working_set_size: 0,
        working_set_size: 0,
        quota_peak_paged_pool_usage: 0,
        quota_paged_pool_usage: 0,
        quota_peak_non_paged_pool_usage: 0,
        quota_non_paged_pool_usage: 0,
        pagefile_usage: 0,
        peak_pagefile_usage: 0,
        private_usage: 0,
    };
    let ok = unsafe {
        K32GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut counters as *mut ProcessMemoryCountersEx,
            counters.cb,
        )
    };
    if ok != 0 {
        Some(ProcessMemSnapshot {
            working_set_bytes: counters.working_set_size as u64,
            private_bytes: counters.private_usage as u64,
        })
    } else {
        None
    }
}

#[cfg(target_os = "linux")]
fn read_process_memory_snapshot() -> Option<ProcessMemSnapshot> {
    let raw = std::fs::read_to_string("/proc/self/statm").ok()?;
    let mut parts = raw.split_whitespace();
    let _size_pages: u64 = parts.next()?.parse().ok()?;
    let resident_pages: u64 = parts.next()?.parse().ok()?;
    let shared_pages: u64 = parts.next()?.parse().ok()?;
    let page_size: u64 = 4096;
    let working_set_bytes = resident_pages.saturating_mul(page_size);
    let private_bytes = resident_pages
        .saturating_sub(shared_pages)
        .saturating_mul(page_size);
    Some(ProcessMemSnapshot {
        working_set_bytes,
        private_bytes,
    })
}

#[cfg(not(any(windows, target_os = "linux")))]
fn read_process_memory_snapshot() -> Option<ProcessMemSnapshot> {
    None
}

/// Test 5 (Step 8): Repeatable warm-index cold load, bounded LRU hot-cache residency, and
/// process memory delta measurement against an isolated clone of local `Data/Theater`.
#[test]
fn baseline_warm_index_cold_load_and_memory_governance() {
    let Some(src_theater_dir) = find_local_theater_dir() else {
        println!("SKIPPED (no local Data/Theater)");
        return;
    };

    let temp_ws = TempWorkspaceGuard::new("warm_index_mem");
    clone_theater_catalog_to_temp(&src_theater_dir, &temp_ws.root)
        .expect("clone Data/Theater JSON catalog into isolated temp dir");

    // 1. Cold index build pass (builds `theater_index.db` once) then drop manager cleanly.
    let t_cold_build = Instant::now();
    {
        let warmup_mgr = TheaterManager::new(&temp_ws.root);
        let _ = warmup_mgr.prewarm_catalog();
        let build_stats = warmup_mgr.cache_stats();
        assert!(build_stats.index_db_exists, "theater_index.db must be created");
        assert_eq!(
            build_stats.hot_cards, 0,
            "cold index build must not retain full cards in hot cache"
        );
        assert_eq!(
            build_stats.hot_sessions, 0,
            "cold index build must not retain full sessions in hot cache"
        );
    }
    let cold_index_build_ms = t_cold_build.elapsed().as_secs_f64() * 1000.0;

    // 2. Measure fresh `TheaterManager` opening on the warm SQLite metadata index.
    let mem_before = read_process_memory_snapshot();
    let t_warm_load = Instant::now();
    let manager = TheaterManager::new(&temp_ws.root);
    let _ = manager.prewarm_catalog();
    let warm_cold_load_ms = t_warm_load.elapsed().as_secs_f64() * 1000.0;

    let t_slim = Instant::now();
    let slim_val = manager
        .snapshot_with_options(true, None)
        .expect("slim snapshot from warm index");
    let slim_bytes = serde_json::to_vec(&slim_val).expect("serialize slim snapshot");
    let slim_ms = t_slim.elapsed().as_secs_f64() * 1000.0;

    let stats_after_open = manager.cache_stats();
    let mem_after_open = read_process_memory_snapshot();

    assert!(
        stats_after_open.index_db_exists,
        "warm index db must exist"
    );
    assert_eq!(
        stats_after_open.hot_cards, 0,
        "opening Theater slim snapshot with no active card must load 0 full cards into RAM"
    );
    assert_eq!(
        stats_after_open.hot_sessions, 0,
        "opening Theater slim snapshot must load 0 full sessions into RAM"
    );
    assert!(
        slim_bytes.len() <= 300 * 1024,
        "slim snapshot must remain <= 300 KiB, got {} B",
        slim_bytes.len()
    );

    // 3. Exercise on-demand loading across >MAX_HOT cards and >MAX_HOT sessions to verify
    // bounded LRU eviction keeps hot residency capped.
    let card_ids: Vec<String> = slim_val["cards"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["id"].as_str().map(ToOwned::to_owned))
        .take(20)
        .collect();
    for cid in &card_ids {
        let payload = manager.get_card_payload(cid).expect("on-demand card load");
        assert_eq!(payload["ok"].as_bool(), Some(true));
        assert_eq!(payload["card"]["isSummary"].as_bool(), Some(false));
    }

    let session_ids: Vec<String> = slim_val["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|s| s["id"].as_str().map(ToOwned::to_owned))
        .take(12)
        .collect();
    for sid in &session_ids {
        let _ = manager
            .get_session_payload(sid)
            .expect("on-demand session load");
    }

    let stats_after_ondemand = manager.cache_stats();
    let mem_after_ondemand = read_process_memory_snapshot();

    assert!(
        stats_after_ondemand.hot_cards <= stats_after_ondemand.max_hot_cards,
        "hot_cards {} exceeded cap {}",
        stats_after_ondemand.hot_cards,
        stats_after_ondemand.max_hot_cards
    );
    assert!(
        stats_after_ondemand.hot_sessions <= stats_after_ondemand.max_hot_sessions,
        "hot_sessions {} exceeded cap {}",
        stats_after_ondemand.hot_sessions,
        stats_after_ondemand.max_hot_sessions
    );

    let (open_priv_delta_mib, open_ws_delta_mib, ondemand_priv_delta_mib, ondemand_ws_delta_mib) =
        match (mem_before, mem_after_open, mem_after_ondemand) {
            (Some(b), Some(a), Some(d)) => (
                a.private_bytes.saturating_sub(b.private_bytes) as f64 / (1024.0 * 1024.0),
                a.working_set_bytes.saturating_sub(b.working_set_bytes) as f64 / (1024.0 * 1024.0),
                d.private_bytes.saturating_sub(b.private_bytes) as f64 / (1024.0 * 1024.0),
                d.working_set_bytes.saturating_sub(b.working_set_bytes) as f64 / (1024.0 * 1024.0),
            ),
            _ => (0.0, 0.0, 0.0, 0.0),
        };

    println!(
        "STEP8_WARM_INDEX_LOAD_MS={warm_cold_load_ms:.2} (cold_index_build_ms={cold_index_build_ms:.2}, slim_snapshot_ms={slim_ms:.2}, slim_bytes={})",
        slim_bytes.len()
    );
    println!(
        "STEP8_HOT_CACHE_STATS={}",
        json!({
            "afterOpen": stats_after_open,
            "afterOnDemand20Cards12Sessions": stats_after_ondemand,
            "memoryDeltaOpenMiB": {
                "privateMiB": (open_priv_delta_mib * 100.0).round() / 100.0,
                "workingSetMiB": (open_ws_delta_mib * 100.0).round() / 100.0,
            },
            "memoryDeltaAfterOnDemandMiB": {
                "privateMiB": (ondemand_priv_delta_mib * 100.0).round() / 100.0,
                "workingSetMiB": (ondemand_ws_delta_mib * 100.0).round() / 100.0,
            },
        })
    );
    if let (Some(b), Some(a), Some(d)) = (mem_before, mem_after_open, mem_after_ondemand) {
        println!(
            "STEP8_MEMORY_MIB: before_priv={:.2} after_open_priv={:.2} (delta={open_priv_delta_mib:.2} MiB) after_ondemand_priv={:.2} (delta={ondemand_priv_delta_mib:.2} MiB) | working_set_delta_open={open_ws_delta_mib:.2} MiB",
            b.private_bytes as f64 / (1024.0 * 1024.0),
            a.private_bytes as f64 / (1024.0 * 1024.0),
            d.private_bytes as f64 / (1024.0 * 1024.0),
        );
    }
}
