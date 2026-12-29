//! Permanent T09 Noodle-Shop Regression Suite (Increment D: Offstage Autonomous Agendas,
//! Story-Time Crossing & Single-Settlement Engine).
//!
//! Verifies all 4 required T09 scenarios plus negative controls across both the pure
//! domain engine (`domain::stage::offstage_agenda`) and the runtime `TheaterSession` /
//! `UniversalWorldState` hook (`evaluate_story_time_offstage_agendas_for_node`).
//!
//! Run with:
//! `cargo test -p elaina-core --test theater_offstage_agenda`

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::time::Duration;

use elaina_core::domain::stage::{
    compare_story_time_labels, evaluate_offstage_agendas, replay_mind_journal_for_path,
    MemoryScope, OffstageEvaluationContext, OffstageLifecycleStage, OffstageNodeEvaluationOptions,
    OffstageTriggerKind, StageBeat, StageSurface, TheaterAwarenessLevel, TheaterMindActorRef,
    TheaterMindAgendaStatus, TheaterMindDelta, TheaterMindDeltaOp, TheaterMindJournal,
    TheaterUniversalCharacterState, TheaterUniversalLocationNode, TheaterUniversalSceneState,
    TheaterUniversalStatusConfig, TheaterUniversalStatusUpdateMode, TheaterUniversalWorldState,
    STAGE_BEAT_SCHEMA_ID, THEATER_MIND_JOURNAL_SCHEMA_VERSION,
};
use elaina_core::runtime::theater::{TheaterSession, TheaterStoryNode, TheaterTurn};

// ── Shared Noodle-Shop Fixture Builders ──────────────────────────────────────

const SHOPKEEPER_ID: &str = "actor_shopkeeper";
const REGULAR_ID: &str = "actor_regular";
const AGENDA_SHOP_CLOSE: &str = "agenda_noodle_shop_close";
const AGENDA_DEBT_SETTLE: &str = "agenda_regular_debt_settle";

const OBSERVABLE_SHUTTER_CLOSED: &str = "老街面馆卷帘门降了一半，门口挂着已打烊木牌";
const OBSERVABLE_LEDGER_CROSSED: &str = "柜台旧账本上老主顾的赊账记录已被红笔划掉";
const PRIVATE_OFFSTAGE_DIALOGUE: &str = "老板与老主顾在灶台后压低声音聊起三年前码头那笔旧账";

fn build_noodle_shop_journal(root_node_id: &str) -> TheaterMindJournal {
    TheaterMindJournal {
        schema_version: THEATER_MIND_JOURNAL_SCHEMA_VERSION,
        actors: vec![
            TheaterMindActorRef {
                actor_id: SHOPKEEPER_ID.into(),
                author_entity_id: None,
                canonical_name: "面馆老板".into(),
                aliases: vec!["老陈".into(), "掌柜".into()],
                source: "card".into(),
                first_seen_node_id: Some(root_node_id.into()),
            },
            TheaterMindActorRef {
                actor_id: REGULAR_ID.into(),
                author_entity_id: None,
                canonical_name: "老主顾".into(),
                aliases: vec!["老周".into()],
                source: "card".into(),
                first_seen_node_id: Some(root_node_id.into()),
            },
        ],
        deltas: vec![
            TheaterMindDelta {
                id: "d_seed_shop_close".into(),
                node_id: root_node_id.into(),
                actor_id: SHOPKEEPER_ID.into(),
                base_revision: 0,
                revision: 1,
                ops: vec![TheaterMindDeltaOp::SuggestAction {
                    agenda_id: AGENDA_SHOP_CLOSE.into(),
                    target_ids: vec!["loc_noodle_shop".into()],
                    intent: "两小时后（20:00）准时打烊收摊".into(),
                    preconditions: vec![
                        "rule:story_time_deadline".into(),
                        "rule:player_absent".into(),
                        "location:loc_noodle_shop".into(),
                        format!("observable:{OBSERVABLE_SHUTTER_CLOSED}"),
                        format!("witness_summary:面馆准时打烊；{PRIVATE_OFFSTAGE_DIALOGUE}"),
                    ],
                    authority: "world_rule".into(),
                    time_window: Some("18:00-20:00".into()),
                    story_deadline: Some("2小时".into()),
                    status: TheaterMindAgendaStatus::Intent,
                    evidence_ids: vec![],
                    disclosed_to: vec![],
                }],
                request_id: "req_seed_shop_close".into(),
                origin: "director".into(),
                source_fingerprint: None,
                created_at: 100,
            },
            TheaterMindDelta {
                id: "d_seed_debt_settle".into(),
                node_id: root_node_id.into(),
                actor_id: REGULAR_ID.into(),
                base_revision: 0,
                revision: 2,
                ops: vec![TheaterMindDeltaOp::SuggestAction {
                    agenda_id: AGENDA_DEBT_SETTLE.into(),
                    target_ids: vec![SHOPKEEPER_ID.into()],
                    intent: "趁打烊前把赊欠的面钱结清给老板".into(),
                    preconditions: vec![
                        "rule:story_time_deadline".into(),
                        "rule:player_absent".into(),
                        "rule:npc_transaction".into(),
                        "location:loc_noodle_shop".into(),
                        format!("observable:{OBSERVABLE_LEDGER_CROSSED}"),
                        format!("witness_summary:老主顾还清欠账并与老板核算旧账；{PRIVATE_OFFSTAGE_DIALOGUE}"),
                    ],
                    authority: "npc_transaction".into(),
                    time_window: Some("18:00-20:00".into()),
                    story_deadline: Some("2小时".into()),
                    status: TheaterMindAgendaStatus::Intent,
                    evidence_ids: vec![],
                    disclosed_to: vec![],
                }],
                request_id: "req_seed_debt_settle".into(),
                origin: "director".into(),
                source_fingerprint: None,
                created_at: 101,
            },
        ],
        revision: 2,
        ..Default::default()
    }
}

fn make_story_node(id: &str, parent_id: Option<&str>, text: &str) -> TheaterStoryNode {
    TheaterStoryNode {
        id: id.into(),
        parent_id: parent_id.map(ToOwned::to_owned),
        user_input: Some(text.into()),
        user_attachments: vec![],
        stage_turn: TheaterTurn {
            id: id.into(),
            role: "assistant".into(),
            user_input: Some(text.into()),
            user_attachments: vec![],
            beats: vec![StageBeat {
                schema_id: STAGE_BEAT_SCHEMA_ID.into(),
                sequence: 1,
                surface: StageSurface::Theater,
                speaker_id: "narrator".into(),
                display_text: text.into(),
                speech_text: String::new(),
                speech_language: "zh".into(),
                emotion: "calm".into(),
                motion: "none".into(),
                posture: None,
                pause_after_ms: 0,
                presence_level: Default::default(),
                camera: None,
                scene_directive: None,
                final_beat: true,
            }],
            suggested_actions: vec![],
            background_path: None,
            cg_path: None,
            cg_prompt: None,
            inline_illustrations: vec![],
            thinking_text: None,
            metrics: None,
            stat_data: None,
            raw_output: Some(text.into()),
            extra: serde_json::Map::new(),
            created_at: "2026-01-01T18:00:00Z".into(),
        },
        stat_data: None,
        memory_tables: None,
        variables: None,
        lorebook_state: None,
        chat_metadata: None,
        extra: serde_json::Map::new(),
        content_revision: 0,
        created_at: "2026-01-01T18:00:00Z".into(),
    }
}

fn make_world_state(
    time_label: &str,
    current_location_id: &str,
    current_location_name: &str,
    shopkeeper_present: bool,
    regular_present: bool,
) -> TheaterUniversalWorldState {
    TheaterUniversalWorldState {
        scene: TheaterUniversalSceneState {
            time_label: time_label.into(),
            weather_label: "微风".into(),
            atmosphere: "老街烟火气".into(),
            current_location_id: current_location_id.into(),
            current_location_name: current_location_name.into(),
            recent_events: vec![],
        },
        characters: vec![
            TheaterUniversalCharacterState {
                id: SHOPKEEPER_ID.into(),
                name: "面馆老板".into(),
                present: shopkeeper_present,
                location_id: "loc_noodle_shop".into(),
                location_name: "老街面馆".into(),
                ..Default::default()
            },
            TheaterUniversalCharacterState {
                id: REGULAR_ID.into(),
                name: "老主顾".into(),
                present: regular_present,
                location_id: "loc_noodle_shop".into(),
                location_name: "老街面馆".into(),
                ..Default::default()
            },
        ],
        locations: vec![
            TheaterUniversalLocationNode {
                id: "loc_noodle_shop".into(),
                name: "老街面馆".into(),
                kind: "building".into(),
                persistent_desc: "临街木门面馆，门前挂着蓝布帘与铁皮卷帘门。".into(),
                persistent_details: vec![],
                visited: true,
                ..Default::default()
            },
            TheaterUniversalLocationNode {
                id: "loc_inn".into(),
                name: "青石客栈".into(),
                kind: "building".into(),
                persistent_desc: "隔着两条街的小客栈。".into(),
                persistent_details: vec![],
                visited: true,
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

fn build_noodle_shop_session(
    update_mode: TheaterUniversalStatusUpdateMode,
) -> TheaterSession {
    let mut branch_universal_states = BTreeMap::new();
    branch_universal_states.insert(
        "n0".into(),
        make_world_state("18:00", "loc_noodle_shop", "老街面馆", true, true),
    );
    TheaterSession {
        id: "sess_t09_noodle".into(),
        title: "T09 老街面馆回归".into(),
        card_id: "card_noodle".into(),
        greeting_index: None,
        memory_scope: MemoryScope::Isolated,
        flowback_opt_in: false,
        current_scene_tag: None,
        current_lighting: None,
        current_bgm_mood: None,
        current_background_path: None,
        turns: vec![],
        story_nodes: vec![make_story_node(
            "n0",
            None,
            "18:00，面馆老板说两小时后打烊，老主顾在角落喝茶。",
        )],
        active_leaf_id: Some("n0".into()),
        preset_id: None,
        persona_id: None,
        user_name_override: None,
        author_note: String::new(),
        author_note_depth: 4,
        author_note_role: elaina_core::domain::stage::PromptRole::System,
        scene_constraints: Vec::new(),
        story_summary: String::new(),
        branch_summaries: BTreeMap::new(),
        chronicles: vec![],
        memory_tables: vec![],
        memory_table_enabled: false,
        memory_table_auto_extract: false,
        memory_table_update_mode: Default::default(),
        compaction: Default::default(),
        stream_output: false,
        drawing: Default::default(),
        provider_override: None,
        model_override: None,
        worldbook_ids: vec![],
        variables: BTreeMap::new(),
        chat_metadata: serde_json::Map::new(),
        hidden_turn_ids: vec![],
        history_window_anchor_node_id: None,
        branch_history_window_anchors: BTreeMap::new(),
        persona_analyzer_enabled: false,
        persona_analyzer_config: None,
        branch_persona_dossiers: BTreeMap::new(),
        mind_journal: Some(build_noodle_shop_journal("n0")),
        resource_ledger: None,
        universal_status_config: Some(TheaterUniversalStatusConfig {
            enabled: true,
            update_mode,
            ..Default::default()
        }),
        branch_universal_states,
        world_inference_enabled: false,
        play_mode: Default::default(),
        budget_tier: Default::default(),
        guest_card_ids: vec![],
        speaker_voice_map: BTreeMap::new(),
        prompt_injections: vec![],
        last_prompt_trace: None,
        updated_at: "2026-01-01T18:00:00Z".into(),
    }
}

// ── T09 Scenario 1: 10 turns in 2 story minutes ──────────────────────────────

#[test]
fn t09_scenario1_ten_turns_in_two_story_minutes_keep_shop_open_with_zero_settlements() {
    let mut session = build_noodle_shop_session(TheaterUniversalStatusUpdateMode::Sidecar);

    // Simulate 10 consecutive RP turns while player is at the inn and only 2 total story
    // minutes elapse (18:00 -> 18:02). Shop closes in 2 hours (120 minutes).
    let turn_times = [
        "18:00", "18:00", "18:00", "18:01", "18:01", "18:01", "18:01", "18:02", "18:02", "18:02",
    ];
    let mut prev_id = "n0".to_string();
    for (idx, time_label) in turn_times.iter().enumerate() {
        let node_id = format!("n_turn_{}", idx + 1);
        session.story_nodes.push(make_story_node(
            &node_id,
            Some(&prev_id),
            &format!("第{}轮闲聊，时间仅过去片刻（{time_label}）。", idx + 1),
        ));
        session.active_leaf_id = Some(node_id.clone());
        session.set_branch_universal_state(
            &node_id,
            make_world_state(time_label, "loc_inn", "青石客栈", false, false),
        );

        let report = session.evaluate_story_time_offstage_agendas_for_node(
            &node_id,
            &OffstageNodeEvaluationOptions::default(),
        );
        assert!(
            report.settled.is_empty(),
            "turn {} ({time_label}) must NOT close shop after <=2 story minutes",
            idx + 1
        );
        assert!(report.visible_consequences.is_empty());
        prev_id = node_id;
    }

    // Verify shop agenda and debt agenda remain `Intent` and `settled_agenda_keys` is empty.
    let journal = session.mind_journal.as_ref().unwrap();
    assert!(journal.settled_agenda_keys.is_empty());
    let path: Vec<String> = session
        .path_node_refs(Some("n_turn_10"))
        .into_iter()
        .map(|n| n.id.clone())
        .collect();
    let views = replay_mind_journal_for_path(journal, &path, None, true);
    let shop_agenda = views
        .iter()
        .flat_map(|v| v.agendas.iter())
        .find(|a| a.id == AGENDA_SHOP_CLOSE)
        .expect("shop agenda exists");
    assert_eq!(shop_agenda.status, TheaterMindAgendaStatus::Intent);
    assert!(shop_agenda.settled_key.is_none());

    // World state noodle shop has zero closed-shutter details.
    let ws = session.resolve_branch_universal_state(Some("n_turn_10"));
    let shop_loc = ws
        .locations
        .iter()
        .find(|l| l.id == "loc_noodle_shop")
        .unwrap();
    assert!(shop_loc.persistent_details.is_empty());
    assert!(ws.scene.recent_events.is_empty());
}

// ── T09 Scenario 2: Explicit 2-hour crossing while absent + idempotency ──────

#[test]
fn t09_scenario2_two_hour_crossing_while_absent_settles_once_and_hides_private_dialogue() {
    let mut session = build_noodle_shop_session(TheaterUniversalStatusUpdateMode::Sidecar);

    // n1: player leaves for the inn at 18:00; n2: explicit 2-hour crossing to 20:00 while absent.
    session
        .story_nodes
        .push(make_story_node("n1_leave", Some("n0"), "玩家离开面馆前往青石客栈。"));
    session.set_branch_universal_state(
        "n1_leave",
        make_world_state("18:00", "loc_inn", "青石客栈", false, false),
    );

    session.story_nodes.push(make_story_node(
        "n2_after_2h",
        Some("n1_leave"),
        "两小时过去，钟声敲响20:00。",
    ));
    session.active_leaf_id = Some("n2_after_2h".into());
    session.set_branch_universal_state(
        "n2_after_2h",
        make_world_state("20:00", "loc_inn", "青石客栈", false, false),
    );

    let report = session.evaluate_story_time_offstage_agendas_for_node(
        "n2_after_2h",
        &OffstageNodeEvaluationOptions::default(),
    );

    // Both shop close AND regular-shopkeeper debt settlement settle cleanly ONCE!
    assert_eq!(report.settled.len(), 2);
    let shop_settled = report
        .settled
        .iter()
        .find(|s| s.agenda_id == AGENDA_SHOP_CLOSE)
        .expect("shop closed");
    let debt_settled = report
        .settled
        .iter()
        .find(|s| s.agenda_id == AGENDA_DEBT_SETTLE)
        .expect("debt settled");

    assert_eq!(shop_settled.status, TheaterMindAgendaStatus::Outcome);
    assert_eq!(shop_settled.stage, OffstageLifecycleStage::Outcome);
    assert_eq!(shop_settled.visible_consequence, OBSERVABLE_SHUTTER_CLOSED);
    assert_eq!(debt_settled.status, TheaterMindAgendaStatus::Outcome);
    assert_eq!(debt_settled.visible_consequence, OBSERVABLE_LEDGER_CROSSED);

    // Direct witnesses contain ONLY direct participants, NEVER the absent player!
    assert!(debt_settled.direct_witnesses.iter().any(|w| w == REGULAR_ID));
    assert!(debt_settled.direct_witnesses.iter().any(|w| w == SHOPKEEPER_ID));
    assert!(!debt_settled
        .direct_witnesses
        .iter()
        .any(|w| w.eq_ignore_ascii_case("player") || w == "玩家"));

    // Returning player learns ONLY observable physical consequences, NEVER private offstage dialogue!
    let player_view_cues = report.knowledge_for_audience("player");
    assert!(player_view_cues.iter().any(|c| c.contains("卷帘门降了一半")));
    assert!(player_view_cues.iter().any(|c| c.contains("欠条已被划掉") || c.contains("赊账记录已被红笔划掉")));
    assert!(
        player_view_cues
            .iter()
            .all(|c| !c.contains(PRIVATE_OFFSTAGE_DIALOGUE)),
        "absent player must NEVER receive private offstage conversation"
    );

    // Direct witness (shopkeeper) DOES retain direct witness knowledge.
    let witness_view_cues = report.knowledge_for_audience(SHOPKEEPER_ID);
    assert!(witness_view_cues
        .iter()
        .any(|c| c.contains(PRIVATE_OFFSTAGE_DIALOGUE)));

    // UniversalWorldState records ONLY observable consequence on the noodle shop & recent_events.
    let ws_after = session.resolve_branch_universal_state(Some("n2_after_2h"));
    let shop_loc = ws_after
        .locations
        .iter()
        .find(|l| l.id == "loc_noodle_shop")
        .unwrap();
    assert!(shop_loc
        .persistent_details
        .iter()
        .any(|d| d.contains("卷帘门降了一半")));
    assert!(shop_loc
        .persistent_details
        .iter()
        .all(|d| !d.contains(PRIVATE_OFFSTAGE_DIALOGUE)));
    assert!(ws_after
        .scene
        .recent_events
        .iter()
        .all(|ev| !ev.summary.contains(PRIVATE_OFFSTAGE_DIALOGUE)));

    // Check settled_agenda_keys recorded once per agenda.
    let settled_keys_count = session
        .mind_journal
        .as_ref()
        .unwrap()
        .settled_agenda_keys
        .len();
    assert_eq!(settled_keys_count, 2);

    // Check direct-witness belief persisted in MindJournal for both shopkeeper and regular.
    let path_n2 = vec!["n0".into(), "n1_leave".into(), "n2_after_2h".into()];
    let views_n2 =
        replay_mind_journal_for_path(session.mind_journal.as_ref().unwrap(), &path_n2, None, true);
    let shopkeeper_view = views_n2
        .iter()
        .find(|v| v.actor.actor_id == SHOPKEEPER_ID)
        .unwrap();
    assert!(shopkeeper_view.beliefs.iter().any(|b| {
        b.level == TheaterAwarenessLevel::Known && b.fact_ref.contains(AGENDA_DEBT_SETTLE)
    }));

    // Idempotency check 1: repeating evaluation on the SAME node does NOT settle twice!
    let retry_same_node = session.evaluate_story_time_offstage_agendas_for_node(
        "n2_after_2h",
        &OffstageNodeEvaluationOptions {
            previous_state: Some(make_world_state(
                "18:00",
                "loc_inn",
                "青石客栈",
                false,
                false,
            )),
            ..Default::default()
        },
    );
    assert!(retry_same_node.settled.is_empty());
    assert!(retry_same_node
        .deferred
        .iter()
        .all(|d| d.reason == "already_settled"));
    assert_eq!(
        session
            .mind_journal
            .as_ref()
            .unwrap()
            .settled_agenda_keys
            .len(),
        settled_keys_count
    );

    // Idempotency check 2: player returns to noodle shop at n3 (20:10) -> repeated scene visit
    // NEVER closes the shop or settles the debt a second time!
    session.story_nodes.push(make_story_node(
        "n3_return",
        Some("n2_after_2h"),
        "20:10，玩家回到老街面馆门前，只见卷帘门已降了一半。",
    ));
    session.set_branch_universal_state(
        "n3_return",
        make_world_state("20:10", "loc_noodle_shop", "老街面馆", false, false),
    );
    let revisit_report = session.evaluate_story_time_offstage_agendas_for_node(
        "n3_return",
        &OffstageNodeEvaluationOptions::default(),
    );
    assert!(revisit_report.settled.is_empty());
    assert!(revisit_report
        .deferred
        .iter()
        .all(|d| d.reason == "already_settled"));
    assert_eq!(
        session
            .mind_journal
            .as_ref()
            .unwrap()
            .settled_agenda_keys
            .len(),
        settled_keys_count
    );
}

// ── T09 Scenario 3: Player present / intervenes + sibling branch isolation ───

#[test]
fn t09_scenario3_player_intervenes_keeps_shop_open_while_sibling_branch_closes_independently() {
    let mut session = build_noodle_shop_session(TheaterUniversalStatusUpdateMode::Sidecar);

    // Branch A: player stays at the noodle shop and intervenes before 20:00 (asks shopkeeper to keep open).
    session.story_nodes.push(make_story_node(
        "n1_branch_a_stay",
        Some("n0"),
        "19:50，玩家留在面馆包下夜宵席，请老板今晚推迟打烊。",
    ));
    session.set_branch_universal_state(
        "n1_branch_a_stay",
        make_world_state("20:00", "loc_noodle_shop", "老街面馆", true, true),
    );

    let rep_a = session.evaluate_story_time_offstage_agendas_for_node(
        "n1_branch_a_stay",
        &OffstageNodeEvaluationOptions {
            interrupted_agenda_ids: vec![AGENDA_SHOP_CLOSE.into()],
            ..Default::default()
        },
    );

    // Shop-close agenda was cleanly interrupted (Cancelled); shop stays OPEN on Branch A!
    assert!(rep_a.settled.is_empty());
    assert_eq!(rep_a.interrupted.len(), 1);
    assert_eq!(rep_a.interrupted[0].agenda_id, AGENDA_SHOP_CLOSE);
    assert_eq!(rep_a.interrupted[0].status, TheaterMindAgendaStatus::Cancelled);
    // Debt agenda did not auto-settle offstage because player was present!
    assert!(rep_a.deferred.iter().any(|d| {
        d.agenda_id == AGENDA_DEBT_SETTLE && d.reason == "player_present_blocks_offstage"
    }));
    let ws_a = session.resolve_branch_universal_state(Some("n1_branch_a_stay"));
    assert!(ws_a.scene.recent_events.is_empty());

    // Branch B (sibling fork from n0!): player left for the inn and 2 hours crossed.
    session.story_nodes.push(make_story_node(
        "n1_branch_b_leave",
        Some("n0"),
        "玩家离开面馆前往客栈，两小时后已到20:00。",
    ));
    session.set_branch_universal_state(
        "n1_branch_b_leave",
        make_world_state("20:00", "loc_inn", "青石客栈", false, false),
    );

    let rep_b = session.evaluate_story_time_offstage_agendas_for_node(
        "n1_branch_b_leave",
        &OffstageNodeEvaluationOptions::default(),
    );

    // Sibling Branch B still closes cleanly and independently!
    assert_eq!(rep_b.settled.len(), 2);
    assert!(rep_b
        .settled
        .iter()
        .any(|s| s.agenda_id == AGENDA_SHOP_CLOSE && s.status == TheaterMindAgendaStatus::Outcome));
    assert!(rep_b
        .settled
        .iter()
        .any(|s| s.agenda_id == AGENDA_DEBT_SETTLE && s.status == TheaterMindAgendaStatus::Outcome));

    // Re-verifying Branch A replay confirms Branch A is completely untouched by Branch B!
    let journal = session.mind_journal.as_ref().unwrap();
    let views_a = replay_mind_journal_for_path(
        journal,
        &["n0".into(), "n1_branch_a_stay".into()],
        Some(SHOPKEEPER_ID),
        true,
    );
    let shop_a = views_a[0]
        .agendas
        .iter()
        .find(|a| a.id == AGENDA_SHOP_CLOSE)
        .unwrap();
    assert_eq!(shop_a.status, TheaterMindAgendaStatus::Cancelled);

    let views_b = replay_mind_journal_for_path(
        journal,
        &["n0".into(), "n1_branch_b_leave".into()],
        Some(SHOPKEEPER_ID),
        true,
    );
    let shop_b = views_b[0]
        .agendas
        .iter()
        .find(|a| a.id == AGENDA_SHOP_CLOSE)
        .unwrap();
    assert_eq!(shop_b.status, TheaterMindAgendaStatus::Outcome);
}

// ── T09 Scenario 4: Script-owned clock/close & manual world-state mode ───────

#[test]
fn t09_scenario4_script_owned_keys_and_manual_mode_produce_zero_duplicate_settlements() {
    // Part A: Author script owns the clock/close via `script_owned_keys` AND via branch variable.
    let mut session = build_noodle_shop_session(TheaterUniversalStatusUpdateMode::Sidecar);
    let mut n1 = make_story_node(
        "n1_script_owned",
        Some("n0"),
        "两小时后20:00，作者脚本已自行结算面馆打烊与结账。",
    );
    let mut node_vars = BTreeMap::new();
    node_vars.insert(format!("script_agenda:{AGENDA_SHOP_CLOSE}"), "true".into());
    n1.variables = Some(node_vars);
    session.story_nodes.push(n1);
    session.set_branch_universal_state(
        "n1_script_owned",
        make_world_state("20:00", "loc_inn", "青石客栈", false, false),
    );

    let rep_script = session.evaluate_story_time_offstage_agendas_for_node(
        "n1_script_owned",
        &OffstageNodeEvaluationOptions {
            script_owned_keys: vec![AGENDA_DEBT_SETTLE.into()],
            ..Default::default()
        },
    );
    assert!(
        rep_script.settled.is_empty(),
        "script-owned agendas must NEVER be double-settled by native offstage engine"
    );
    assert_eq!(rep_script.deferred.len(), 2);
    assert!(rep_script.deferred.iter().all(|d| d.reason == "script_owned"));
    assert!(session
        .mind_journal
        .as_ref()
        .unwrap()
        .settled_agenda_keys
        .is_empty());

    // Part B: Manual world-state mode -> NEVER auto-settle.
    let mut manual_session = build_noodle_shop_session(TheaterUniversalStatusUpdateMode::Manual);
    manual_session.story_nodes.push(make_story_node(
        "n1_manual_2h",
        Some("n0"),
        "20:00，手动世界状态模式下推进两小时。",
    ));
    manual_session.set_branch_universal_state(
        "n1_manual_2h",
        make_world_state("20:00", "loc_inn", "青石客栈", false, false),
    );

    let rep_manual = manual_session.evaluate_story_time_offstage_agendas_for_node(
        "n1_manual_2h",
        &OffstageNodeEvaluationOptions::default(),
    );
    assert_eq!(rep_manual.skipped_reason.as_deref(), Some("manual_mode"));
    assert!(rep_manual.settled.is_empty());
    assert!(rep_manual.emitted_deltas.is_empty());
    assert!(manual_session
        .mind_journal
        .as_ref()
        .unwrap()
        .settled_agenda_keys
        .is_empty());
}

// ── T09 Scenario 5: Negative Controls ────────────────────────────────────────

#[test]
fn t09_scenario5_negative_controls_wall_clock_mere_mention_vague_time_and_no_speculative_inference() {
    let mut journal = build_noodle_shop_journal("n0");
    // Add extra agendas to exercise departure != arrival, uncertain payment intent, and irreversible guard.
    journal.deltas.push(TheaterMindDelta {
        id: "d_neg_agendas".into(),
        node_id: "n0".into(),
        actor_id: SHOPKEEPER_ID.into(),
        base_revision: 1,
        revision: 3,
        ops: vec![
            TheaterMindDeltaOp::SuggestAction {
                agenda_id: "agenda_depart_market".into(),
                target_ids: vec![],
                intent: "出发去城西集市买面粉".into(),
                preconditions: vec!["departure_only".into(), "rule:arrival_confirmed".into()],
                authority: "world_rule".into(),
                time_window: None,
                story_deadline: Some("2小时".into()),
                status: TheaterMindAgendaStatus::Action,
                evidence_ids: vec![],
                disclosed_to: vec![],
            },
            TheaterMindDeltaOp::SuggestAction {
                agenda_id: "agenda_uncertain_payment".into(),
                target_ids: vec![REGULAR_ID.into()],
                intent: "打算改天托人顺路结账".into(),
                preconditions: vec!["也许晚上有空".into()],
                authority: "intent_only".into(),
                time_window: None,
                story_deadline: Some("2小时".into()),
                status: TheaterMindAgendaStatus::Intent,
                evidence_ids: vec![],
                disclosed_to: vec![],
            },
            TheaterMindDeltaOp::SuggestAction {
                agenda_id: "agenda_irreversible_fire".into(),
                target_ids: vec![],
                intent: "面馆突发大火彻底毁灭".into(),
                preconditions: vec![
                    "rule:story_time_deadline".into(),
                    "irreversible".into(),
                ],
                authority: "world_rule".into(),
                time_window: None,
                story_deadline: Some("2小时".into()),
                status: TheaterMindAgendaStatus::Intent,
                evidence_ids: vec![],
                disclosed_to: vec![],
            },
        ],
        request_id: "req_neg_agendas".into(),
        origin: "director".into(),
        source_fingerprint: None,
        created_at: 102,
    });
    journal.revision = 3;

    let path_n1 = vec!["n0".to_string(), "n1".to_string()];

    // Negative Control 1: Wall-clock sleep with no reliable story-time trigger -> 0 settlements!
    std::thread::sleep(Duration::from_millis(25));
    let wall_clock_ctx = OffstageEvaluationContext {
        node_id: "n1".into(),
        manual_world_state_mode: false,
        script_owned_keys: vec![],
        triggers: vec![],
        present_actor_ids: vec![],
        player_present: false,
        interrupted_agenda_ids: vec![],
        extinguished_obligation_tags: vec![],
    };
    let rep_wall = evaluate_offstage_agendas(&mut journal, &path_n1, &wall_clock_ctx);
    assert_eq!(rep_wall.skipped_reason.as_deref(), Some("no_triggers"));
    assert!(rep_wall.settled.is_empty());

    // Negative Control 2: Mere mention / unreliable rumor about shopkeeper -> 0 premature settlements,
    // while Stage-5 news propagation records ONLY the transmitted rumor for the named recipient!
    let mention_ctx = OffstageEvaluationContext {
        node_id: "n1".into(),
        triggers: vec![OffstageTriggerKind::NewsDelivered {
            sender: "路人甲".into(),
            recipient: REGULAR_ID.into(),
            detail: "听说面馆老板今晚可能早点收摊".into(),
            reliable: false,
        }],
        player_present: false,
        ..Default::default()
    };
    let rep_mention = evaluate_offstage_agendas(&mut journal, &path_n1, &mention_ctx);
    assert!(rep_mention.settled.is_empty());
    assert_eq!(rep_mention.news_propagations.len(), 1);
    assert!(!rep_mention.news_propagations[0].reliable);
    assert_eq!(
        rep_mention.news_propagations[0].recorded_for_actor_id.as_deref(),
        Some(REGULAR_ID)
    );

    // Negative Control 3: Vague time label "傍晚" preserves ordering ("下午" < "傍晚")
    // with ZERO fabricated minutes and ZERO premature settlements!
    let cmp_vague = compare_story_time_labels("下午", "傍晚");
    assert_eq!(cmp_vague.ordering, Some(Ordering::Less));
    assert_eq!(cmp_vague.exact_minutes, None);
    assert!(cmp_vague.has_vague_endpoint);

    let vague_ctx = OffstageEvaluationContext {
        node_id: "n1".into(),
        triggers: vec![OffstageTriggerKind::StoryTimeCrossed {
            previous_story_time: Some("下午".into()),
            current_story_time: "傍晚".into(),
            elapsed_story_minutes: None,
        }],
        player_present: false,
        ..Default::default()
    };
    let rep_vague = evaluate_offstage_agendas(&mut journal, &path_n1, &vague_ctx);
    assert!(rep_vague.settled.is_empty());
    assert!(rep_vague.deferred.iter().any(|d| {
        d.agenda_id == AGENDA_SHOP_CLOSE && d.reason == "vague_time_no_exact_minutes"
    }));
    assert!(journal.settled_agenda_keys.is_empty());

    // Negative Control 4: Even when 2 hours DO cross, departure NEVER auto-implies arrival,
    // uncertain payment intent NEVER auto-implies payment, and irreversible events NEVER auto-settle!
    let path_n2 = vec!["n0".to_string(), "n1".to_string(), "n2".to_string()];
    let crossing_ctx = OffstageEvaluationContext {
        node_id: "n2".into(),
        triggers: vec![OffstageTriggerKind::StoryTimeCrossed {
            previous_story_time: Some("18:00".into()),
            current_story_time: "20:00".into(),
            elapsed_story_minutes: Some(120),
        }],
        player_present: false,
        ..Default::default()
    };
    let rep_cross = evaluate_offstage_agendas(&mut journal, &path_n2, &crossing_ctx);
    // Only the 2 rule-backed noodle-shop agendas settle; the 3 negative-control agendas stay deferred!
    assert_eq!(rep_cross.settled.len(), 2);
    assert!(rep_cross.deferred.iter().any(|d| {
        d.agenda_id == "agenda_depart_market" && d.reason == "departure_does_not_imply_arrival"
    }));
    assert!(rep_cross.deferred.iter().any(|d| {
        d.agenda_id == "agenda_uncertain_payment" && d.reason == "uncertain_plan"
    }));
    assert!(rep_cross.deferred.iter().any(|d| {
        d.agenda_id == "agenda_irreversible_fire" && d.reason == "major_irreversible_blocked"
    }));
}
