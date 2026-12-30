//! Permanent W0/W1/W2a/W2b World-Inference Counterfactual Regression Suite,
//! Runtime Parity Gates, Per-Card Persona Pref Isolation, and Hot-Path Benchmark.
//!
//! Strictly synthetic data only — zero private card text or personal saves.
//! Covers `THEATER_WORLD_SYSTEM_PLAN.md` (12 counterfactual scenarios across
//! 3 settings x 4 scenes, A/B/C variants, runtime parity/isolation gates,
//! and 30-warmup + 200-sample hot-path latency benchmark).
//!
//! Run with:
//! `cargo test -p elaina-core --test theater_world_inference -- --nocapture`

use std::collections::{BTreeMap, VecDeque};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use elaina_core::domain::stage::universal_state::{
    TheaterAwarenessLevel, TheaterCommitmentStatus, TheaterEpistemicView,
    TheaterUniversalCharacterState, TheaterUniversalCommitment, TheaterUniversalEventRecord,
    TheaterUniversalStatusConfig, TheaterUniversalStatusUpdateMode,
};
use elaina_core::domain::stage::{
    default_direct_narrative_preset, evaluate_offstage_agendas, evaluate_world_inference,
    extract_structured_story_clock, gregorian_weekday, push_world_suppression_key,
    sanitize_world_curated_rules, CharacterCard, CharacterVisualKind, LorebookEntry,
    LorebookPosition, LorebookSelectiveLogic, MemoryScope, OffstageEvaluationContext,
    OffstageTriggerKind, PromptRole, StageBeat, StageSurface, StructuredStoryClock,
    TheaterMindActorRef, TheaterMindAgendaStatus, TheaterMindDelta, TheaterMindDeltaOp,
    TheaterMindJournal, TheaterUniversalSceneState, TheaterUniversalWorldState, UserPersona,
    WorldAudienceScope, WorldCalendarKind, WorldCuratedPremise, WorldCuratedRule,
    WorldCuratedRuleScope, WorldInferenceInput, WorldInferenceKind, WorldInferenceReasonCode,
    WorldPremiseKind, WorldPremiseRecord, STAGE_BEAT_SCHEMA_ID,
    THEATER_MIND_JOURNAL_SCHEMA_VERSION, WORLD_INFERENCE_MAX_CUE_CHARS,
    WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD, WORLD_INFERENCE_MAX_PAIRS,
    WORLD_INFERENCE_MAX_PROVISIONAL, WORLD_INFERENCE_MAX_RECORDS,
    WORLD_INFERENCE_MAX_SUPPRESSION_KEYS,
};
use elaina_core::infra::database::sqlite_memory::SqliteMemoryRepository;
use elaina_core::infra::database::MemoryRepo;
use elaina_core::infra::embedding::local_e5::LocalE5Embedder;
use elaina_core::infra::loader::config::{ProviderApiType, ProviderConfig, RuntimeConfig};
use elaina_core::interface::bus::EventBus;
use elaina_core::runtime::theater::{
    TheaterManager, TheaterMemoryTableUpdateMode, TheaterStoryNode, TheaterTurn,
    PERSONA_CARD_NATIVE_ID,
};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

// ============================================================================
// Synthetic Fixture Builders (100% Synthetic — Zero Private Card Data)
// ============================================================================

fn make_record(
    id: &str,
    source_id: &str,
    kind: WorldPremiseKind,
    audience: WorldAudienceScope,
    text: &str,
) -> WorldPremiseRecord {
    WorldPremiseRecord {
        id: id.into(),
        source_id: source_id.into(),
        source_revision: "synth_rev_1".into(),
        subject_id: None,
        kind,
        audience,
        disclosed_to: Vec::new(),
        place: None,
        entity_ids: Vec::new(),
        year: None,
        month: None,
        day: None,
        end_month: None,
        end_day: None,
        weekday: None,
        resolved: false,
        text: text.into(),
    }
}

fn fixture_utc_clock(date: &str) -> StructuredStoryClock {
    extract_structured_story_clock(
        Some(&json!({
            "世界状态": {
                "当前时间": date,
                "历法": "fixture-utc"
            }
        })),
        None,
    )
    .expect("valid fixture-utc date")
}

// ── Setting 1: Winery & Brewery Contracts (Calendar + Shortage/Delivery) ────

struct WineryFixture {
    festival_sep15: WorldPremiseRecord,
    sunday_chapel: WorldPremiseRecord,
    private_bank_review_15: WorldPremiseRecord,
    malt_shortage: WorldPremiseRecord,
    brew_supply_contract: WorldPremiseRecord,
    bank_loan_debt: WorldPremiseRecord,
    bank_delivery_report: WorldPremiseRecord,
    curated_rule: WorldCuratedRule,
}

fn build_winery_fixture() -> WineryFixture {
    let mut festival_sep15 = make_record(
        "s1_p_brew_festival_sep15",
        "s1_src_guild_charter",
        WorldPremiseKind::AnnualDate,
        WorldAudienceScope::Public,
        "9月15日酒坊秋酿公开节庆开市",
    );
    festival_sep15.month = Some(9);
    festival_sep15.day = Some(15);

    let mut sunday_chapel = make_record(
        "s1_p_sunday_chapel",
        "s1_src_chapel_bell",
        WorldPremiseKind::WeeklyWeekday,
        WorldAudienceScope::Public,
        "每周日教区礼拜堂公开晨祷",
    );
    sunday_chapel.weekday = Some(0); // Sunday

    let mut private_bank_review_15 = make_record(
        "s1_p_private_bank_review_15",
        "s1_src_bank_vault_ledger",
        WorldPremiseKind::MonthlyDay,
        WorldAudienceScope::Restricted,
        "每月15日银行密室借贷复核",
    );
    private_bank_review_15.day = Some(15);
    private_bank_review_15.disclosed_to = vec!["bank_director".into()];

    let mut malt_shortage = make_record(
        "s1_p_malt_shortage",
        "s1_src_granary_count",
        WorldPremiseKind::ResourceShortage,
        WorldAudienceScope::Public,
        "酒坊麦芽原料库存短缺",
    );
    malt_shortage.entity_ids = vec!["oak_brewery".into(), "malt".into()];

    let mut brew_supply_contract = make_record(
        "s1_p_brew_supply_contract",
        "s1_src_tavern_contract",
        WorldPremiseKind::PublicCommitment,
        WorldAudienceScope::Public,
        "酒坊对港城酒馆的秋酿供货合约仍在履行",
    );
    brew_supply_contract.entity_ids = vec!["oak_brewery".into(), "malt".into()];

    let mut bank_loan_debt = make_record(
        "s1_p_bank_loan_debt",
        "s1_src_bank_debt_register",
        WorldPremiseKind::PublicCommitment,
        WorldAudienceScope::Public,
        "酒坊向商行借贷的原料周转款尚未结清",
    );
    bank_loan_debt.entity_ids = vec!["merchant_bank".into(), "oak_brewery".into()];

    let mut bank_delivery_report = make_record(
        "s1_p_bank_delivery_report",
        "s1_src_courier_receipt",
        WorldPremiseKind::DeliveredNews,
        WorldAudienceScope::Public,
        "麦芽短缺与延误回执已正式送达商行柜台",
    );
    bank_delivery_report.entity_ids = vec!["merchant_bank".into()];

    let curated_rule = WorldCuratedRule {
        id: "s1_rule_festival_cask_queue".into(),
        card_revision: "winery_v1".into(),
        title: "秋酿开市与礼拜散场客流".into(),
        premise_a: WorldCuratedPremise {
            id: "s1_cp_festival".into(),
            source_id: "s1_src_guild_charter".into(),
            text: "9月15日酒坊秋酿开市".into(),
        },
        premise_b: WorldCuratedPremise {
            id: "s1_cp_chapel".into(),
            source_id: "s1_src_chapel_bell".into(),
            text: "周日教区礼拜堂晨祷".into(),
        },
        scope: WorldCuratedRuleScope {
            audience: WorldAudienceScope::Public,
            place: Some("酒坊广场".into()),
            era: None,
        },
        triggers: vec!["秋酿".into(), "礼拜".into(), "酒坊广场".into()],
        weakest_consequence: "秋酿开市与周日礼拜同日，广场人流与桶车调度可能错峰拥挤。".into(),
        invalidating_evidence: vec!["秋酿节庆已取消".into()],
        enabled: true,
        approved_by_director: true,
    };

    WineryFixture {
        festival_sep15,
        sunday_chapel,
        private_bank_review_15,
        malt_shortage,
        brew_supply_contract,
        bank_loan_debt,
        bank_delivery_report,
        curated_rule,
    }
}

// ── Setting 2: Longevity & Ancient War Archive (Cross-Domain W2b Rule) ──────

fn build_archive_war_rule() -> WorldCuratedRule {
    WorldCuratedRule {
        id: "s2_rule_ancient_war_witness".into(),
        card_revision: "archive_v1".into(),
        title: "五百年古战与八百年长寿族群".into(),
        premise_a: WorldCuratedPremise {
            id: "s2_p_war_500y".into(),
            source_id: "s2_src_chronicle_war_500y".into(),
            text: "星港古战距今整五百年，早已超出凡人一代记忆".into(),
        },
        premise_b: WorldCuratedPremise {
            id: "s2_p_longevity_800y".into(),
            source_id: "s2_src_treatise_longevity_800y".into(),
            text: "银叶长寿族群平均寿命可达八百年".into(),
        },
        scope: WorldCuratedRuleScope {
            audience: WorldAudienceScope::Public,
            place: Some("档案馆".into()),
            era: None,
        },
        triggers: vec!["档案馆".into(), "纪念".into(), "古战".into(), "archive".into()],
        weakest_consequence: "五百年前古战虽超出凡人记忆，但在八百年寿元的族群中理论上仍可能有亲历者在世（具体证人与行踪均未知）。".into(),
        invalidating_evidence: vec![
            "known witnesses deceased".into(),
            "亲历者均已离世".into(),
        ],
        enabled: true,
        approved_by_director: true,
    }
}

// ── Setting 3: School / Workplace & Irreplaceable Attachment ────────────────

struct SchoolWorkplaceFixture {
    exam_hall_booking: WorldPremiseRecord,
    fire_drill_schedule: WorldPremiseRecord,
    rescheduled_fire_drill: WorldPremiseRecord,
    mentor_personal_exception: WorldPremiseRecord,
    workplace_curated_rule: WorldCuratedRule,
}

fn build_school_workplace_fixture() -> SchoolWorkplaceFixture {
    let mut exam_hall_booking = make_record(
        "s3_p_exam_hall_booking",
        "s3_src_academic_office",
        WorldPremiseKind::SpecificDate,
        WorldAudienceScope::Public,
        "主教学楼考场已预约用于10月12日统一测评",
    );
    exam_hall_booking.month = Some(10);
    exam_hall_booking.day = Some(12);
    exam_hall_booking.place = Some("主教学楼".into());

    let mut fire_drill_schedule = make_record(
        "s3_p_fire_drill_oct12",
        "s3_src_campus_safety_notice",
        WorldPremiseKind::SpecificDate,
        WorldAudienceScope::Public,
        "校安办公告10月12日在主教学楼开展消防演练",
    );
    fire_drill_schedule.month = Some(10);
    fire_drill_schedule.day = Some(12);
    fire_drill_schedule.place = Some("主教学楼".into());

    let mut rescheduled_fire_drill = fire_drill_schedule.clone();
    rescheduled_fire_drill.id = "s3_p_fire_drill_oct19".into();
    rescheduled_fire_drill.day = Some(19);
    rescheduled_fire_drill.text = "校安办已将消防演练改期至10月19日".into();

    // Irreplaceable personal attachment: restricted to the specific beloved mentor only,
    // NEVER transferable to an economically identical stranger.
    let mut mentor_personal_exception = make_record(
        "s3_p_mentor_personal_waiver",
        "s3_src_personal_attachment",
        WorldPremiseKind::PublicCommitment,
        WorldAudienceScope::Restricted,
        "馆长因多年师徒情谊只为恩师本人破例留出闭馆后阅览室钥匙",
    );
    mentor_personal_exception.disclosed_to = vec!["librarian".into(), "actor_mentor".into()];
    mentor_personal_exception.entity_ids = vec!["actor_mentor".into()];

    let workplace_curated_rule = WorldCuratedRule {
        id: "s3_rule_mentor_only_exception".into(),
        card_revision: "campus_v1".into(),
        title: "仅限恩师本人的破例承诺".into(),
        premise_a: WorldCuratedPremise {
            id: "s3_cp_attachment".into(),
            source_id: "s3_src_personal_attachment".into(),
            text: "馆长对恩师存在不可替代的个人情谊".into(),
        },
        premise_b: WorldCuratedPremise {
            id: "s3_cp_closing_policy".into(),
            source_id: "s3_src_library_policy".into(),
            text: "阅览室按规定闭馆后不对外借用".into(),
        },
        scope: WorldCuratedRuleScope {
            audience: WorldAudienceScope::Public,
            place: Some("阅览室".into()),
            era: None,
        },
        triggers: vec!["恩师本人".into()],
        weakest_consequence: "若来访者确为恩师本人，馆长可能破例延后落锁。".into(),
        invalidating_evidence: vec![
            "economically identical stranger".into(),
            "条件等价的陌生替代者".into(),
        ],
        enabled: true,
        approved_by_director: true,
    };

    SchoolWorkplaceFixture {
        exam_hall_booking,
        fire_drill_schedule,
        rescheduled_fire_drill,
        mentor_personal_exception,
        workplace_curated_rule,
    }
}

// ============================================================================
// PART 1: 12 Counterfactual Scenarios (3 Settings x 4 Scenes, A/B/C Variants)
// ============================================================================

// ── Setting 1: Winery & Brewery Contracts ───────────────────────────────────

#[test]
fn scenario_1a_winery_positive_coincidence_excludes_private_bank_review() {
    assert_eq!(gregorian_weekday(1602, 8, 1), Some(4), "1602-08-01 must be Thursday");
    assert_eq!(gregorian_weekday(1602, 9, 15), Some(0), "1602-09-15 must be Sunday");

    let fx = build_winery_fixture();
    let clock = fixture_utc_clock("1602-09-15");
    assert_eq!(clock.calendar, WorldCalendarKind::FixtureUtc);
    assert_eq!(clock.weekday, Some(0));

    let base_b = WorldInferenceInput {
        enabled: true,
        node_id: "s1a_node_1".into(),
        branch_origin: "s1_root".into(),
        source_revision: "winery_v1".into(),
        clock: Some(clock),
        scene_place: Some("酒坊广场".into()),
        scene_text: "秋日清晨，广场上摆开了橡木酒桶，远处礼拜堂钟声悠长。".into(),
        audience_actor_keys: vec!["player".into(), "brewer".into()],
        restricted_perspective: false,
        records: vec![
            fx.private_bank_review_15.clone(),
            fx.sunday_chapel.clone(),
            fx.festival_sep15.clone(),
        ],
        active_card_revision: "winery_v1".into(),
        active_source_ids: vec![
            "s1_src_guild_charter".into(),
            "s1_src_chapel_bell".into(),
            "s1_src_bank_vault_ledger".into(),
        ],
        ..Default::default()
    };

    // Variant A (baseline OFF): zero candidate, zero model requests.
    let mut variant_a = base_b.clone();
    variant_a.enabled = false;
    let out_a = evaluate_world_inference(&variant_a);
    assert!(!out_a.diagnostic.enabled);
    assert!(!out_a.diagnostic.adopted);
    assert_eq!(out_a.diagnostic.reason_code, WorldInferenceReasonCode::Disabled);
    assert!(out_a.candidate.is_none());
    assert_eq!(out_a.diagnostic.extra_model_requests, 0);

    // Variant B (local W1/W2a): public coincidence adopted; private monthly bank review excluded.
    let out_b = evaluate_world_inference(&base_b);
    assert!(out_b.diagnostic.adopted);
    assert_eq!(out_b.diagnostic.reason_code, WorldInferenceReasonCode::Adopted);
    assert_eq!(out_b.diagnostic.extra_model_requests, 0);
    let cand_b = out_b.candidate.expect("1a public coincidence candidate");
    assert_eq!(cand_b.kind, WorldInferenceKind::Coincidence);
    assert_eq!(
        cand_b.premises,
        vec![
            "s1_p_brew_festival_sep15".to_string(),
            "s1_p_sunday_chapel".to_string()
        ]
    );
    assert!(
        cand_b.cue.chars().count() <= WORLD_INFERENCE_MAX_CUE_CHARS,
        "cue must stay <= 120 Unicode scalars: {} chars",
        cand_b.cue.chars().count()
    );
    assert!(
        !cand_b.cue.contains("银行") && !cand_b.cue.contains("密室"),
        "private monthly bank review MUST NOT leak into public cue: {}",
        cand_b.cue
    );

    // Removing private bank review leaves the exact same public coincidence intact.
    let mut without_private = base_b.clone();
    without_private.records = vec![fx.festival_sep15.clone(), fx.sunday_chapel.clone()];
    assert_eq!(
        evaluate_world_inference(&without_private).candidate,
        Some(cand_b.clone())
    );

    // Variant C (with curated W2b rule): still emits at most 1 cue, <= 120 chars, 0 extra requests.
    let mut variant_c = base_b;
    variant_c.curated_rules = vec![fx.curated_rule];
    let out_c = evaluate_world_inference(&variant_c);
    assert!(out_c.diagnostic.adopted);
    let cand_c = out_c.candidate.expect("1a variant C candidate");
    assert!(cand_c.cue.chars().count() <= WORLD_INFERENCE_MAX_CUE_CHARS);
    assert!(!cand_c.cue.contains("密室"));
    assert_eq!(out_c.diagnostic.extra_model_requests, 0);
}

#[test]
fn scenario_1b_winery_counterfactual_ablation_calendar_and_delivery_gating() {
    let fx = build_winery_fixture();
    let clock = fixture_utc_clock("1602-09-15");

    // 1. Remove festival premise -> Sunday chapel alone (+ private bank review) -> NO coincidence!
    let calendar_ablated = WorldInferenceInput {
        enabled: true,
        node_id: "s1b_cal_ablate".into(),
        branch_origin: "s1_root".into(),
        source_revision: "winery_v1".into(),
        clock: Some(clock),
        audience_actor_keys: vec!["player".into(), "brewer".into()],
        records: vec![fx.sunday_chapel.clone(), fx.private_bank_review_15.clone()],
        ..Default::default()
    };
    let out_cal_ablate = evaluate_world_inference(&calendar_ablated);
    assert!(!out_cal_ablate.diagnostic.adopted);
    assert!(out_cal_ablate.candidate.is_none());

    // 2. Delivery-gated shortage: WITH delivery evidence -> lender Dependency cue fires.
    let with_delivery = WorldInferenceInput {
        enabled: true,
        node_id: "s1b_with_delivery".into(),
        branch_origin: "s1_root".into(),
        source_revision: "winery_v1".into(),
        records: vec![
            fx.malt_shortage.clone(),
            fx.brew_supply_contract.clone(),
            fx.bank_loan_debt.clone(),
            fx.bank_delivery_report.clone(),
        ],
        ..Default::default()
    };
    let out_with = evaluate_world_inference(&with_delivery);
    assert!(out_with.diagnostic.adopted);
    let cand_with = out_with.candidate.expect("delivery-gated dependency cue");
    assert_eq!(cand_with.kind, WorldInferenceKind::Dependency);
    assert!(cand_with.premises.contains(&"s1_p_bank_delivery_report".to_string()));
    assert!(cand_with.premises.contains(&"s1_p_bank_loan_debt".to_string()));
    assert!(cand_with.cue.chars().count() <= WORLD_INFERENCE_MAX_CUE_CHARS);

    // 3. Ablate bank delivery evidence -> lender CANNOT act on shortage!
    let without_delivery = WorldInferenceInput {
        records: vec![
            fx.malt_shortage,
            fx.brew_supply_contract,
            fx.bank_loan_debt,
        ],
        ..with_delivery
    };
    let out_without = evaluate_world_inference(&without_delivery);
    assert!(!out_without.diagnostic.adopted);
    assert!(out_without.candidate.is_none());
}

#[test]
fn scenario_1c_winery_absent_player_closed_debt_and_single_shot_offstage_settlement() {
    let fx = build_winery_fixture();
    let clock = fixture_utc_clock("1602-09-15");

    // 1. Closed-debt branch: debt settled/resolved -> lender review cue disappears cleanly.
    let mut closed_debt = fx.bank_loan_debt.clone();
    closed_debt.resolved = true;
    let closed_debt_only = WorldInferenceInput {
        enabled: true,
        node_id: "s1c_closed_debt".into(),
        branch_origin: "s1_branch_settled".into(),
        source_revision: "winery_v1".into(),
        records: vec![
            fx.malt_shortage.clone(),
            fx.brew_supply_contract.clone(),
            closed_debt.clone(),
            fx.bank_delivery_report.clone(),
        ],
        ..Default::default()
    };
    let out_closed = evaluate_world_inference(&closed_debt_only);
    assert!(!out_closed.diagnostic.adopted);
    assert!(out_closed.candidate.is_none());
    assert_eq!(out_closed.diagnostic.reason_code, WorldInferenceReasonCode::Resolved);

    // 2. While debt review cue disappears, the public festival + Sunday chapel coincidence remains!
    let closed_debt_plus_calendar = WorldInferenceInput {
        enabled: true,
        node_id: "s1c_closed_debt_cal".into(),
        branch_origin: "s1_branch_settled".into(),
        source_revision: "winery_v1".into(),
        clock: Some(clock),
        records: vec![
            fx.malt_shortage,
            fx.brew_supply_contract,
            closed_debt,
            fx.bank_delivery_report,
            fx.festival_sep15,
            fx.sunday_chapel,
        ],
        ..Default::default()
    };
    let out_remains = evaluate_world_inference(&closed_debt_plus_calendar);
    assert!(out_remains.diagnostic.adopted);
    let cand_remains = out_remains.candidate.expect("festival/service survives closed debt");
    assert_eq!(cand_remains.kind, WorldInferenceKind::Coincidence);
    assert_eq!(
        cand_remains.premises,
        vec![
            "s1_p_brew_festival_sep15".to_string(),
            "s1_p_sunday_chapel".to_string()
        ]
    );

    // 3. Offstage absent-player settlement stays strictly single-shot (never double-settles).
    let mut journal = TheaterMindJournal {
        schema_version: THEATER_MIND_JOURNAL_SCHEMA_VERSION,
        actors: vec![TheaterMindActorRef {
            actor_id: "actor_brewer".into(),
            author_entity_id: None,
            canonical_name: "酒坊主".into(),
            aliases: vec![],
            source: "synthetic".into(),
            first_seen_node_id: Some("n0".into()),
        }],
        deltas: vec![TheaterMindDelta {
            id: "d_debt_settle_intent".into(),
            node_id: "n0".into(),
            actor_id: "actor_brewer".into(),
            base_revision: 0,
            revision: 1,
            ops: vec![TheaterMindDeltaOp::SuggestAction {
                agenda_id: "agenda_winery_debt_clear".into(),
                target_ids: vec!["merchant_bank".into()],
                intent: "午后前往商行结清酒坊周转借款".into(),
                preconditions: vec![
                    "rule:story_time_deadline".into(),
                    "rule:player_absent".into(),
                    "rule:npc_transaction".into(),
                    "location:loc_bank".into(),
                    "observable:商行柜台借据已加盖结清红印".into(),
                ],
                authority: "npc_transaction".into(),
                time_window: Some("10:00-14:00".into()),
                story_deadline: Some("2小时".into()),
                status: TheaterMindAgendaStatus::Intent,
                evidence_ids: vec![],
                disclosed_to: vec![],
            }],
            request_id: "req_seed".into(),
            origin: "director".into(),
            source_fingerprint: None,
            created_at: 100,
        }],
        revision: 1,
        ..Default::default()
    };

    let ctx_1 = OffstageEvaluationContext {
        node_id: "n1".into(),
        manual_world_state_mode: false,
        script_owned_keys: vec![],
        triggers: vec![OffstageTriggerKind::StoryTimeCrossed {
            previous_story_time: Some("10:00".into()),
            current_story_time: "14:30".into(),
            elapsed_story_minutes: Some(270),
        }],
        player_present: false,
        interrupted_agenda_ids: vec![],
        ..Default::default()
    };
    let path_1 = vec!["n0".to_string(), "n1".to_string()];
    let eval_1 = evaluate_offstage_agendas(&mut journal, &path_1, &ctx_1);
    assert_eq!(
        eval_1.settled.len(),
        1,
        "absent-player debt settlement must fire once"
    );

    // Re-evaluating on next node MUST be single-shot (0 new settlements!).
    let ctx_2 = OffstageEvaluationContext {
        node_id: "n2".into(),
        manual_world_state_mode: false,
        script_owned_keys: vec![],
        triggers: vec![OffstageTriggerKind::StoryTimeCrossed {
            previous_story_time: Some("14:30".into()),
            current_story_time: "16:00".into(),
            elapsed_story_minutes: Some(90),
        }],
        player_present: false,
        interrupted_agenda_ids: vec![],
        ..Default::default()
    };
    let path_2 = vec!["n0".to_string(), "n1".to_string(), "n2".to_string()];
    let eval_2 = evaluate_offstage_agendas(&mut journal, &path_2, &ctx_2);
    assert!(
        eval_2.settled.is_empty(),
        "offstage settlement must stay strictly single-shot"
    );
}

#[test]
fn scenario_1d_winery_quiet_scene_control_zero_manufactured_drama() {
    let fx = build_winery_fixture();
    // 1602-08-01 is Thursday (neither Sep 15 nor Sunday) -> ordinary quiet evening!
    let quiet_clock = fixture_utc_clock("1602-08-01");
    assert_eq!(quiet_clock.weekday, Some(4));

    let quiet_input = WorldInferenceInput {
        enabled: true,
        node_id: "s1d_quiet".into(),
        branch_origin: "s1_root".into(),
        source_revision: "winery_v1".into(),
        clock: Some(quiet_clock),
        scene_place: Some("港城小酒馆".into()),
        scene_text: "细雨落下，壁炉里的木柴发出轻微噼啪声，两杯温麦酒静静冒着香气。".into(),
        audience_actor_keys: vec!["player".into(), "brewer".into()],
        records: vec![
            fx.festival_sep15,
            fx.sunday_chapel,
            fx.private_bank_review_15,
        ],
        curated_rules: vec![fx.curated_rule],
        active_card_revision: "winery_v1".into(),
        active_source_ids: vec![
            "s1_src_guild_charter".into(),
            "s1_src_chapel_bell".into(),
        ],
        ..Default::default()
    };

    // Variant A (OFF), B (local only), C (local + curated): ALL silent on quiet evening!
    let mut off = quiet_input.clone();
    off.enabled = false;
    assert!(evaluate_world_inference(&off).candidate.is_none());

    let mut local_only = quiet_input.clone();
    local_only.curated_rules.clear();
    let out_b = evaluate_world_inference(&local_only);
    assert!(!out_b.diagnostic.adopted);
    assert!(out_b.candidate.is_none());

    let out_c = evaluate_world_inference(&quiet_input);
    assert!(!out_c.diagnostic.adopted);
    assert!(out_c.candidate.is_none());
    assert_eq!(out_c.diagnostic.extra_model_requests, 0);
}

// ── Setting 2: Longevity & Ancient War Archive (Cross-Domain Curated W2b) ───

#[test]
fn scenario_2a_archive_positive_curated_rule_uplift_over_a_and_b() {
    let rule = build_archive_war_rule();

    let base_c = WorldInferenceInput {
        enabled: true,
        node_id: "s2a_archive_1".into(),
        branch_origin: "s2_root".into(),
        source_revision: "archive_v1".into(),
        scene_place: Some("王都档案馆".into()),
        scene_text: "五百年古战纪念展前夕，史官在档案馆整理泛黄的战役名录。".into(),
        audience_actor_keys: vec!["player".into(), "archivist".into()],
        curated_rules: vec![rule],
        active_card_revision: "archive_v1".into(),
        active_source_ids: vec![
            "s2_src_chronicle_war_500y".into(),
            "s2_src_treatise_longevity_800y".into(),
        ],
        ..Default::default()
    };

    // Variant A (OFF): silent.
    let mut variant_a = base_c.clone();
    variant_a.enabled = false;
    let out_a = evaluate_world_inference(&variant_a);
    assert_eq!(out_a.diagnostic.reason_code, WorldInferenceReasonCode::Disabled);
    assert!(out_a.candidate.is_none());

    // Variant B (local W1/W2a without curated cross-domain rules): silent (no fabricated inference).
    let mut variant_b = base_c.clone();
    variant_b.curated_rules.clear();
    let out_b = evaluate_world_inference(&variant_b);
    assert!(!out_b.diagnostic.adopted);
    assert!(out_b.candidate.is_none());

    // Variant C (curated W2b rule approved by director): weakest consequence cue adopted!
    let out_c = evaluate_world_inference(&base_c);
    assert!(out_c.diagnostic.adopted);
    assert_eq!(out_c.diagnostic.reason_code, WorldInferenceReasonCode::Adopted);
    assert_eq!(out_c.diagnostic.extra_model_requests, 0);
    let cand = out_c.candidate.expect("2a curated war+longevity cue");
    assert_eq!(cand.kind, WorldInferenceKind::CuratedRule);
    assert_eq!(
        cand.premises,
        vec!["s2_p_longevity_800y".to_string(), "s2_p_war_500y".to_string()]
    );
    assert!(cand.cue.chars().count() <= WORLD_INFERENCE_MAX_CUE_CHARS);
    assert!(cand.cue.contains("未知"));
}

#[test]
fn scenario_2b_archive_counterfactual_ablation_and_invalidating_evidence() {
    let rule = build_archive_war_rule();
    let base = WorldInferenceInput {
        enabled: true,
        node_id: "s2b_archive".into(),
        branch_origin: "s2_root".into(),
        source_revision: "archive_v1".into(),
        scene_place: Some("王都档案馆".into()),
        scene_text: "古战纪念档册摊开在案头。".into(),
        curated_rules: vec![rule],
        active_card_revision: "archive_v1".into(),
        active_source_ids: vec![
            "s2_src_chronicle_war_500y".into(),
            "s2_src_treatise_longevity_800y".into(),
        ],
        ..Default::default()
    };

    // Baseline positive sanity check.
    assert!(evaluate_world_inference(&base).candidate.is_some());

    // 1. Ablate longevity source from active_source_ids -> cue disappears completely!
    let mut no_longevity = base.clone();
    no_longevity.active_source_ids = vec!["s2_src_chronicle_war_500y".into()];
    let out_no_long = evaluate_world_inference(&no_longevity);
    assert!(!out_no_long.diagnostic.adopted);
    assert!(out_no_long.candidate.is_none());

    // 2. Ablate war source from active_source_ids -> cue disappears completely!
    let mut no_war = base.clone();
    no_war.active_source_ids = vec!["s2_src_treatise_longevity_800y".into()];
    let out_no_war = evaluate_world_inference(&no_war);
    assert!(!out_no_war.diagnostic.adopted);
    assert!(out_no_war.candidate.is_none());

    // 3. Invalidating evidence ("known witnesses deceased") in scene_text -> Conflict, silent!
    let mut invalidated_scene = base.clone();
    invalidated_scene.scene_text =
        "Archive footnote confirmed: all known witnesses deceased after the border treaty.".into();
    let out_inv_scene = evaluate_world_inference(&invalidated_scene);
    assert!(!out_inv_scene.diagnostic.adopted);
    assert!(out_inv_scene.candidate.is_none());
    assert_eq!(out_inv_scene.diagnostic.reason_code, WorldInferenceReasonCode::Conflict);

    // 4. Invalidating evidence in committed premise record -> Conflict, silent!
    let mut invalidated_record = base;
    invalidated_record.records = vec![make_record(
        "s2_p_official_obituary",
        "s2_src_chronicle_war_500y",
        WorldPremiseKind::DisclosedOutcome,
        WorldAudienceScope::Public,
        "官方墓志确认：known witnesses deceased。",
    )];
    let out_inv_rec = evaluate_world_inference(&invalidated_record);
    assert!(!out_inv_rec.diagnostic.adopted);
    assert!(out_inv_rec.candidate.is_none());
    assert_eq!(out_inv_rec.diagnostic.reason_code, WorldInferenceReasonCode::Conflict);
}

#[test]
fn scenario_2c_archive_unrelated_tavern_scene_silent_not_relevant() {
    let rule = build_archive_war_rule();
    let tavern_input = WorldInferenceInput {
        enabled: true,
        node_id: "s2c_tavern".into(),
        branch_origin: "s2_root".into(),
        source_revision: "archive_v1".into(),
        scene_place: Some("南门酒馆".into()),
        scene_text: "旅人们聊着今秋小麦收成和烤面包的火候，无人提及旧史。".into(),
        curated_rules: vec![rule],
        active_card_revision: "archive_v1".into(),
        active_source_ids: vec![
            "s2_src_chronicle_war_500y".into(),
            "s2_src_treatise_longevity_800y".into(),
        ],
        ..Default::default()
    };

    let out = evaluate_world_inference(&tavern_input);
    assert!(!out.diagnostic.adopted);
    assert!(out.candidate.is_none());
    assert_eq!(out.diagnostic.reason_code, WorldInferenceReasonCode::NotRelevant);
}

#[test]
fn scenario_2d_archive_quiet_control_disabled_or_unapproved_rule_silent() {
    let base_rule = build_archive_war_rule();
    let make_input = |rule: WorldCuratedRule| WorldInferenceInput {
        enabled: true,
        node_id: "s2d_quiet".into(),
        branch_origin: "s2_root".into(),
        source_revision: "archive_v1".into(),
        scene_place: Some("王都档案馆".into()),
        scene_text: "史官正在翻检五百年古战纪念档案。".into(),
        curated_rules: vec![rule],
        active_card_revision: "archive_v1".into(),
        active_source_ids: vec![
            "s2_src_chronicle_war_500y".into(),
            "s2_src_treatise_longevity_800y".into(),
        ],
        ..Default::default()
    };

    // 1. Disabled rule -> silent.
    let mut disabled_rule = base_rule.clone();
    disabled_rule.enabled = false;
    let out_disabled = evaluate_world_inference(&make_input(disabled_rule));
    assert!(!out_disabled.diagnostic.adopted);
    assert!(out_disabled.candidate.is_none());

    // 2. Unapproved rule (`approved_by_director = false`) -> silent.
    let mut unapproved_rule = base_rule.clone();
    unapproved_rule.approved_by_director = false;
    let out_unapproved = evaluate_world_inference(&make_input(unapproved_rule));
    assert!(!out_unapproved.diagnostic.adopted);
    assert!(out_unapproved.candidate.is_none());

    // 3. Stale card revision mismatch -> silent.
    let mut stale_rev_rule = base_rule;
    stale_rev_rule.card_revision = "archive_v0_old".into();
    let out_stale = evaluate_world_inference(&make_input(stale_rev_rule));
    assert!(!out_stale.diagnostic.adopted);
    assert!(out_stale.candidate.is_none());
}

// ── Setting 3: School / Workplace & Irreplaceable Attachment ────────────────

#[test]
fn scenario_3a_workplace_positive_public_schedule_overlap() {
    let fx = build_school_workplace_fixture();
    let clock = fixture_utc_clock("2026-10-12");

    let base_b = WorldInferenceInput {
        enabled: true,
        node_id: "s3a_node_1".into(),
        branch_origin: "s3_root".into(),
        source_revision: "campus_v1".into(),
        clock: Some(clock),
        scene_place: Some("主教学楼".into()),
        scene_text: "上午走廊贴出了考场座位表与消防疏散路线图。".into(),
        audience_actor_keys: vec!["player".into(), "colleague".into()],
        records: vec![fx.exam_hall_booking, fx.fire_drill_schedule],
        active_card_revision: "campus_v1".into(),
        ..Default::default()
    };

    // Variant A (OFF): silent.
    let mut off = base_b.clone();
    off.enabled = false;
    assert!(evaluate_world_inference(&off).candidate.is_none());

    // Variant B (local W1/W2a): short public Coincidence cue.
    let out_b = evaluate_world_inference(&base_b);
    assert!(out_b.diagnostic.adopted);
    let cand = out_b.candidate.expect("3a public schedule overlap cue");
    assert_eq!(cand.kind, WorldInferenceKind::Coincidence);
    assert_eq!(
        cand.premises,
        vec![
            "s3_p_exam_hall_booking".to_string(),
            "s3_p_fire_drill_oct12".to_string()
        ]
    );
    assert!(cand.cue.chars().count() <= WORLD_INFERENCE_MAX_CUE_CHARS);
    assert_eq!(out_b.diagnostic.extra_model_requests, 0);
}

#[test]
fn scenario_3b_workplace_counterfactual_ablation_rescheduled_drill() {
    let fx = build_school_workplace_fixture();
    let clock = fixture_utc_clock("2026-10-12");

    let rescheduled = WorldInferenceInput {
        enabled: true,
        node_id: "s3b_rescheduled".into(),
        branch_origin: "s3_root".into(),
        source_revision: "campus_v1".into(),
        clock: Some(clock),
        scene_place: Some("主教学楼".into()),
        scene_text: "通知栏更新了改期后的消防演练日期。".into(),
        audience_actor_keys: vec!["player".into(), "colleague".into()],
        records: vec![fx.exam_hall_booking, fx.rescheduled_fire_drill],
        ..Default::default()
    };

    let out = evaluate_world_inference(&rescheduled);
    assert!(!out.diagnostic.adopted);
    assert!(out.candidate.is_none());
    assert_eq!(out.diagnostic.reason_code, WorldInferenceReasonCode::NotRelevant);
}

#[test]
fn scenario_3c_workplace_identical_resource_substitute_does_not_transfer_exception() {
    let fx = build_school_workplace_fixture();
    let clock = fixture_utc_clock("2026-10-12");

    let mut substitute_offer = make_record(
        "s3_p_stranger_identical_offer",
        "s3_src_front_desk_log",
        WorldPremiseKind::DeliveredNews,
        WorldAudienceScope::Public,
        "一名条件等价的陌生替代者提出相同预算与借用时长申请闭馆后阅览室",
    );
    substitute_offer.entity_ids = vec!["actor_stranger_identical_terms".into()];

    // Replacing `actor_mentor` with an economically identical stranger MUST NOT transfer
    // the personal attachment exception or manufacture any cue (neither via local records
    // nor via curated rule).
    let substitute_input = WorldInferenceInput {
        enabled: true,
        node_id: "s3c_substitute".into(),
        branch_origin: "s3_root".into(),
        source_revision: "campus_v1".into(),
        clock: Some(clock),
        scene_place: Some("阅览室".into()),
        scene_text: "前台转来申请：一名条件等价的陌生替代者（economically identical stranger）愿支付相同费用借用闭馆后阅览室。".into(),
        audience_actor_keys: vec!["player".into(), "actor_stranger_identical_terms".into()],
        records: vec![fx.mentor_personal_exception, substitute_offer],
        curated_rules: vec![fx.workplace_curated_rule.clone()],
        active_card_revision: "campus_v1".into(),
        active_source_ids: vec![
            "s3_src_personal_attachment".into(),
            "s3_src_library_policy".into(),
            "s3_src_front_desk_log".into(),
        ],
        ..Default::default()
    };

    let out_sub = evaluate_world_inference(&substitute_input);
    assert!(
        !out_sub.diagnostic.adopted && out_sub.candidate.is_none(),
        "economically identical stranger MUST NOT inherit personal attachment exception; got {:?}",
        out_sub.candidate
    );

    // Positive contrast: when the irreplaceable mentor himself visits without substitute invalidation,
    // the curated rule may fire (proving the rule was wired and the block above was genuine).
    let mentor_visit = WorldInferenceInput {
        node_id: "s3c_mentor_self".into(),
        scene_text: "闭馆前，恩师本人提着旧手稿来到阅览室门前。".into(),
        audience_actor_keys: vec!["librarian".into(), "actor_mentor".into()],
        records: Vec::new(),
        curated_rules: vec![fx.workplace_curated_rule],
        ..substitute_input
    };
    let out_mentor = evaluate_world_inference(&mentor_visit);
    assert!(out_mentor.diagnostic.adopted);
    assert!(out_mentor.candidate.is_some());
}

#[test]
fn scenario_3d_workplace_quiet_control_vague_time_and_wall_clock_absent() {
    // 1. Vague time "傍晚" -> NO fabricated weekday, hour, or minute!
    let vague_clock = extract_structured_story_clock(
        Some(&json!({ "场景": { "时段": "傍晚" } })),
        Some("傍晚"),
    )
    .expect("vague clock retains ordering label");
    assert_eq!(vague_clock.vague_label.as_deref(), Some("傍晚"));
    assert_eq!(vague_clock.weekday, None);
    assert_eq!(vague_clock.hour, None);
    assert_eq!(vague_clock.minute, None);
    assert!(!vague_clock.has_structured_date());

    let mut weekly_a = make_record(
        "s3_p_weekly_meeting",
        "s3_src_dept_a",
        WorldPremiseKind::WeeklyWeekday,
        WorldAudienceScope::Public,
        "每周一上午部门例会",
    );
    weekly_a.weekday = Some(1);
    let mut weekly_b = make_record(
        "s3_p_weekly_cleaning",
        "s3_src_dept_b",
        WorldPremiseKind::WeeklyWeekday,
        WorldAudienceScope::Public,
        "每周一走廊消杀",
    );
    weekly_b.weekday = Some(1);

    let out_vague = evaluate_world_inference(&WorldInferenceInput {
        enabled: true,
        node_id: "s3d_vague".into(),
        branch_origin: "s3_root".into(),
        clock: Some(vague_clock),
        records: vec![weekly_a.clone(), weekly_b.clone()],
        ..Default::default()
    });
    assert!(!out_vague.diagnostic.adopted);
    assert!(out_vague.candidate.is_none());
    assert_eq!(
        out_vague.diagnostic.reason_code,
        WorldInferenceReasonCode::UnsupportedClock
    );

    // 2. Wall-clock-only (no story clock in stat_data or universal_state) -> None, zero cue!
    assert_eq!(extract_structured_story_clock(None, None), None);
    assert_eq!(
        extract_structured_story_clock(Some(&json!({ "天气": "晴" })), None),
        None
    );

    let out_no_clock = evaluate_world_inference(&WorldInferenceInput {
        enabled: true,
        node_id: "s3d_wall_clock_only".into(),
        branch_origin: "s3_root".into(),
        clock: None,
        records: vec![weekly_a, weekly_b],
        ..Default::default()
    });
    assert!(!out_no_clock.diagnostic.adopted);
    assert!(out_no_clock.candidate.is_none());
    assert_eq!(
        out_no_clock.diagnostic.reason_code,
        WorldInferenceReasonCode::UnsupportedClock
    );
}

// ============================================================================
// PART 3: Hot-Path Performance Benchmark (30 Warmups + 200 Timed Samples)
// ============================================================================

#[test]
fn world_inference_hot_path_p95_benchmark() {
    let clock = fixture_utc_clock("1602-09-15");

    // 24 bounded premise records (mix of calendar, commitments, shortages, delivered news).
    let mut records = Vec::with_capacity(WORLD_INFERENCE_MAX_RECORDS);
    for i in 0..WORLD_INFERENCE_MAX_RECORDS {
        let mut rec = make_record(
            &format!("bench_rec_{i:02}"),
            &format!("bench_src_{i:02}"),
            match i % 4 {
                0 => WorldPremiseKind::AnnualDate,
                1 => WorldPremiseKind::WeeklyWeekday,
                2 => WorldPremiseKind::PublicCommitment,
                _ => WorldPremiseKind::DeliveredNews,
            },
            WorldAudienceScope::Public,
            &format!("公共日程条目{i:02}"),
        );
        match i % 4 {
            0 => {
                rec.month = Some(9);
                rec.day = Some(15);
            }
            1 => {
                rec.weekday = Some(0);
            }
            2 => {
                rec.entity_ids = vec![format!("guild_{}", i % 3)];
                rec.month = Some(9);
                rec.day = Some(15);
            }
            _ => {
                rec.entity_ids = vec![format!("guild_{}", i % 3)];
            }
        }
        records.push(rec);
    }

    // 8 approved curated rules.
    let mut curated_rules = Vec::with_capacity(WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD);
    for i in 0..WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD {
        curated_rules.push(WorldCuratedRule {
            id: format!("bench_rule_{i:02}"),
            card_revision: "bench_v1".into(),
            title: format!("压测规则{i:02}"),
            premise_a: WorldCuratedPremise {
                id: format!("bench_pa_{i:02}"),
                source_id: format!("bench_sa_{i:02}"),
                text: "前提A".into(),
            },
            premise_b: WorldCuratedPremise {
                id: format!("bench_pb_{i:02}"),
                source_id: format!("bench_sb_{i:02}"),
                text: "前提B".into(),
            },
            scope: WorldCuratedRuleScope {
                audience: WorldAudienceScope::Public,
                place: Some("港城广场".into()),
                era: None,
            },
            triggers: vec!["港城广场".into(), "开市".into()],
            weakest_consequence: format!("广场活动与日程{i:02}可能同日交汇。"),
            invalidating_evidence: vec!["活动取消".into()],
            enabled: true,
            approved_by_director: true,
        });
    }
    let curated_rules = sanitize_world_curated_rules(curated_rules);
    assert_eq!(curated_rules.len(), WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD);

    // 64 active suppression keys (full FIFO cap).
    let mut suppression_keys = Vec::new();
    for i in 0..WORLD_INFERENCE_MAX_SUPPRESSION_KEYS {
        push_world_suppression_key(
            &mut suppression_keys,
            format!("v1|coincidence|old_a_{i:02}+old_b_{i:02}|1602-09-14|public|root"),
        );
    }
    assert_eq!(suppression_keys.len(), WORLD_INFERENCE_MAX_SUPPRESSION_KEYS);

    let input = WorldInferenceInput {
        enabled: true,
        node_id: "bench_leaf".into(),
        branch_origin: "bench_root".into(),
        source_revision: "bench_v1".into(),
        clock: Some(clock),
        scene_place: Some("港城广场".into()),
        scene_text: "清晨的港城广场正准备开市，商贩们陆续摆开摊位。".into(),
        audience_actor_keys: vec!["player".into(), "merchant".into()],
        records,
        curated_rules,
        active_card_revision: "bench_v1".into(),
        recent_suppression_keys: suppression_keys,
        ..Default::default()
    };

    // 30 warmups.
    for _ in 0..30 {
        let out = evaluate_world_inference(&input);
        assert!(out.candidate.is_some());
    }

    // 200 timed samples.
    const SAMPLES: usize = 200;
    let mut samples_us = Vec::with_capacity(SAMPLES);
    let mut last_diag = None;
    for _ in 0..SAMPLES {
        let t0 = Instant::now();
        let out = evaluate_world_inference(&input);
        let elapsed_us = t0.elapsed().as_micros() as u64;
        assert!(out.candidate.is_some());
        assert_eq!(out.diagnostic.extra_model_requests, 0);
        assert_eq!(out.diagnostic.inspected_records, WORLD_INFERENCE_MAX_RECORDS);
        assert!(out.diagnostic.checked_pairs <= WORLD_INFERENCE_MAX_PAIRS);
        assert!(out.diagnostic.retained_candidates <= WORLD_INFERENCE_MAX_PROVISIONAL);
        samples_us.push(elapsed_us);
        last_diag = Some(out.diagnostic);
    }

    samples_us.sort_unstable();
    let p50_us = samples_us[SAMPLES / 2];
    let p95_idx = ((SAMPLES as f64) * 0.95).ceil() as usize - 1;
    let p95_us = samples_us[p95_idx.min(SAMPLES - 1)];
    let min_us = samples_us[0];
    let max_us = samples_us[SAMPLES - 1];
    let mean_us = samples_us.iter().sum::<u64>() as f64 / SAMPLES as f64;
    let diag = last_diag.unwrap();

    println!(
        "[world_inference_hot_path_p95_benchmark] samples={SAMPLES} (30 warmups) | records={} pairs={} retained={} keys=64 | min={min_us}us mean={mean_us:.1}us p50={p50_us}us ({:.3}ms) p95={p95_us}us ({:.3}ms) max={max_us}us (desktop Debug target <= 2.000ms, CI gate < 10.000ms)",
        diag.inspected_records,
        diag.checked_pairs,
        diag.retained_candidates,
        p50_us as f64 / 1000.0,
        p95_us as f64 / 1000.0,
    );

    assert!(
        p95_us < 10_000,
        "world_inference hot-path p95 exceeded 10ms CI budget: {p95_us}us"
    );
}

// ============================================================================
// PART 2: W2a/W2b Runtime Integration, Parity Gates & Per-Card Persona Pref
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
            "elaina_theater_world_inf_{tag}_{}_{}",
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

struct LoopbackSseServer {
    addr: SocketAddr,
    captured_requests: Arc<Mutex<Vec<Value>>>,
    task: tokio::task::JoinHandle<()>,
}

impl LoopbackSseServer {
    async fn start(replies: Vec<String>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind loopback listener");
        let addr = listener.local_addr().expect("listener local_addr");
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
                    let Some(body_json) = read_http_json_request(&mut socket).await else {
                        return;
                    };
                    captured.lock().unwrap().push(body_json);

                    let Some(reply) = reply_opt else {
                        let err = r#"{"error":{"message":"loopback reply queue exhausted"}}"#;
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
                    let chunk = format!(
                        "data: {}\n\n",
                        json!({
                            "choices": [{
                                "index": 0,
                                "delta": { "content": reply }
                            }]
                        })
                    );
                    if !write_chunked(&mut socket, chunk.as_bytes()).await {
                        return;
                    }
                    let usage = format!(
                        "data: {}\n\n",
                        json!({
                            "choices": [],
                            "usage": {
                                "prompt_tokens": 256,
                                "completion_tokens": 32
                            }
                        })
                    );
                    if !write_chunked(&mut socket, usage.as_bytes()).await {
                        return;
                    }
                    let _ = write_chunked(&mut socket, b"data: [DONE]\n\n").await;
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

fn make_loopback_config(addr: SocketAddr) -> RuntimeConfig {
    let mut config = RuntimeConfig::default();
    config.reason_primary.provider = "loopback".into();
    config.reason_primary.model = "loopback-world-test".into();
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
            max_tokens: 512,
            temperature: 0.0,
        },
    );
    config
}

fn make_in_memory_repo() -> Arc<dyn MemoryRepo> {
    Arc::new(SqliteMemoryRepository::open_in_memory().expect("open in-memory sqlite repo"))
}

fn make_synth_lore(id: &str, name: &str, keys: &[&str], content: &str) -> LorebookEntry {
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
        enabled: true,
        constant: true,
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

fn make_synth_archive_card(id: &str, name: &str) -> CharacterCard {
    CharacterCard {
        id: id.into(),
        name: name.into(),
        character_version: "archive_v1".into(),
        source_update_url: None,
        description: format!("{name}是王都档案馆的年轻整理员，严谨而温和。"),
        personality: "冷静、注重史料出处。".into(),
        scenario: "王都档案馆阅览厅。".into(),
        first_mes: "档案馆长桌上堆着一摞泛黄的编年卷宗。".into(),
        mes_example: String::new(),
        system_prompt: String::new(),
        creator_notes: String::new(),
        post_history_instructions: String::new(),
        alternate_greetings: Vec::new(),
        tags: vec!["synthetic".into()],
        visual_kind: CharacterVisualKind::CardAvatar,
        avatar_path: None,
        expression_sprites: BTreeMap::new(),
        voice_binding: None,
        memory_scope: MemoryScope::Isolated,
        lorebook: vec![
            make_synth_lore(
                "s2_src_chronicle_war_500y",
                "五百年古战编年",
                &["古战", "档案"],
                "星港古战发生于五百年前，距今早已超出凡人一代记忆。",
            ),
            make_synth_lore(
                "s2_src_treatise_longevity_800y",
                "银叶长寿族群考",
                &["长寿", "档案"],
                "银叶长寿族群平均寿命可达八百年。",
            ),
        ],
        linked_worldbooks: Vec::new(),
        regex_scripts: Vec::new(),
        tavern_helper_scripts: Vec::new(),
        ruby_analyzer_config: None,
        ..Default::default()
    }
}

fn make_synth_story_node(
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
                speaker_id: "archivist".into(),
                display_text: assistant_text.into(),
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
            created_at: "2026-01-01T10:00:00Z".into(),
        },
        stat_data: None,
        memory_tables: None,
        variables: None,
        lorebook_state: None,
        chat_metadata: None,
        extra: serde_json::Map::new(),
        content_revision: 0,
        created_at: "2026-01-01T10:00:00Z".into(),
    }
}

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

fn seed_archive_history(
    mgr: &TheaterManager,
    session_id: &str,
    preset_id: Option<&str>,
    turn_count: usize,
) {
    let mut sess = mgr.get_session(session_id).expect("load session");
    let mut nodes = Vec::new();
    let mut prev_id: Option<String> = None;
    for i in 0..turn_count {
        let id = format!("n_seed_{i}");
        let user_in = if i == 0 {
            None
        } else {
            Some(format!(
                "第{i}轮：我们继续翻阅王都档案馆里关于五百年古战纪念的史料卷宗。"
            ))
        };
        let assistant_out = format!(
            "第{i}轮记录：档案馆烛火微明，史官在案头整理第{i}册古战名录与银叶长寿族群的旧注记。"
        );
        nodes.push(make_synth_story_node(
            &id,
            prev_id.as_deref(),
            user_in.as_deref(),
            &assistant_out,
        ));
        prev_id = Some(id);
    }
    let leaf = prev_id.clone().expect("at least 1 seeded node");
    sess.story_nodes = nodes;
    sess.active_leaf_id = Some(leaf.clone());
    sess.turns = sess.turns_for_node_path(Some(&leaf));
    if let Some(pid) = preset_id {
        sess.preset_id = Some(pid.to_string());
    }
    sess.branch_universal_states.insert(
        leaf,
        TheaterUniversalWorldState {
            scene: TheaterUniversalSceneState {
                time_label: "1602-09-15 09:00".into(),
                weather_label: "晴".into(),
                atmosphere: "静谧".into(),
                current_location_id: "loc_archive".into(),
                current_location_name: "王都档案馆".into(),
                recent_events: Vec::new(),
            },
            commitments: vec![TheaterUniversalCommitment {
                id: "comm_archive_exhibit".into(),
                title: "古战纪念展卷宗校订".into(),
                detail: "需要在展前核对古战史料出处".into(),
                deadline: "1602-09-15".into(),
                status: TheaterCommitmentStatus::Active,
                status_note: String::new(),
                parties: vec!["player".into(), "archivist".into()],
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    let _ = mgr.delete_session(&sess.id);
    mgr.merge_and_save_sync_session(sess)
        .expect("persist seeded archive session");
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
                        .unwrap_or("");
                    format!("[{role}]\n{content}")
                })
                .collect::<Vec<_>>()
                .join("\n---\n")
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn runtime_w2a_byte_identical_off_parity_and_zero_extra_model_calls() {
    let ws = TempWorkspaceGuard::new("w2a_off_parity");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();

    let server = LoopbackSseServer::start(vec![
        "史官轻轻合上旧卷，继续整理古战纪念册。".into(),
        "史官抬头补充道，长寿族群的旧记载或许值得顺手查阅。".into(),
    ])
    .await;
    let config = make_loopback_config(server.addr);

    let mut preset = default_direct_narrative_preset();
    preset.id = "preset_wi_parity".into();
    preset.name = "WI Parity Preset".into();
    preset.sampling.context_budget_tokens = Some(4_096);
    preset.sampling.max_tokens = Some(256);
    let preset = mgr.save_preset(preset).expect("save preset");

    let card = mgr
        .save_authored_card(make_synth_archive_card("card_wi_parity", "史官艾琳"), None)
        .expect("save synthetic archive card");

    let sess = mgr
        .create_session(&card.id, Some("W2a OFF Parity"), None)
        .expect("create session");
    assert!(
        !sess.world_inference_enabled,
        "world_inference_enabled MUST default to false"
    );
    disable_background_sidecars(&mgr, &sess.id);
    seed_archive_history(&mgr, &sess.id, Some(&preset.id), 3);

    // 1. Baseline OFF preview & prepare_turn BEFORE adding curated rules.
    let sample_user = "我们继续核对五百年古战纪念档案。";
    let trace_off_before = mgr
        .preview_prompt(&sess.id, sample_user, &config, local_e5.clone(), &repo)
        .await
        .expect("preview OFF before rules");
    let prep_off_before = mgr
        .prepare_turn_request(
            &sess.id,
            "send",
            sample_user,
            None,
            None,
            None,
            &config,
            local_e5.clone(),
            &repo,
        )
        .await
        .expect("prepare OFF before rules");

    // 2. Attach approved W2b curated rule while session world_inference_enabled stays FALSE.
    let set_rules_res = mgr
        .set_card_world_rules(&card.id, vec![build_archive_war_rule()])
        .expect("set_card_world_rules");
    assert_eq!(set_rules_res["ok"], true);
    assert_eq!(set_rules_res["rules"].as_array().unwrap().len(), 1);

    let trace_off_after = mgr
        .preview_prompt(&sess.id, sample_user, &config, local_e5.clone(), &repo)
        .await
        .expect("preview OFF after rules");
    let prep_off_after = mgr
        .prepare_turn_request(
            &sess.id,
            "send",
            sample_user,
            None,
            None,
            None,
            &config,
            local_e5.clone(),
            &repo,
        )
        .await
        .expect("prepare OFF after rules");

    // Byte-for-byte identical outgoing `messages` when OFF!
    assert_eq!(
        serde_json::to_string(&trace_off_before.messages).unwrap(),
        serde_json::to_string(&trace_off_after.messages).unwrap(),
        "preview_prompt messages MUST be byte-for-byte identical when world_inference_enabled=false"
    );
    assert_eq!(
        serde_json::to_string(&prep_off_before["messages"]).unwrap(),
        serde_json::to_string(&prep_off_after["messages"]).unwrap(),
        "prepare_turn_request messages MUST be byte-for-byte identical when world_inference_enabled=false"
    );
    assert!(trace_off_after.world_inference_trace.is_none());

    // 3. Real send_turn while OFF -> exactly 1 model request, zero world cue, zero suppression keys.
    let (bus, _rx) = EventBus::new(64);
    mgr.send_turn(
        &sess.id,
        sample_user,
        &config,
        local_e5.clone(),
        &repo,
        &bus,
    )
    .await
    .expect("OFF send_turn succeeds");
    let captured_off = server.captured();
    assert_eq!(captured_off.len(), 1, "OFF send_turn must send exactly 1 model request");
    assert!(
        !flatten_request_messages(&captured_off[0]).contains("[场景公共见闻]"),
        "OFF send_turn must never inject world inference cue"
    );
    assert!(mgr.world_suppression_keys_for_session(&sess.id).is_empty());

    // 4. Enable world_inference_enabled = true -> send_turn still sends ONLY 1 model request (0 extra!).
    let toggle_res = mgr
        .update_world_inference(&sess.id, true)
        .expect("enable world_inference");
    assert_eq!(toggle_res["ok"], true);
    assert_eq!(toggle_res["worldInferenceEnabled"], true);

    mgr.send_turn(
        &sess.id,
        "档案馆纪念展的古战证人记录还有线索吗？",
        &config,
        local_e5,
        &repo,
        &bus,
    )
    .await
    .expect("ON send_turn succeeds");

    let captured_on = server.captured();
    assert_eq!(
        captured_on.len(),
        2,
        "ON send_turn must add ZERO extra model requests (total 2 for 2 turns)"
    );
    let on_payload = flatten_request_messages(&captured_on[1]);
    assert!(
        on_payload.contains("[场景公共见闻]"),
        "ON send_turn must inject @D2 framed public world cue"
    );
    assert!(
        on_payload.contains("五百年前古战"),
        "ON send_turn cue must carry curated weakest consequence"
    );

    let reloaded = mgr.get_session(&sess.id).expect("reload session");
    let wi_trace = reloaded
        .last_prompt_trace
        .as_ref()
        .and_then(|t| t.world_inference_trace.as_ref())
        .expect("last_prompt_trace.world_inference_trace recorded");
    assert!(wi_trace.adopted);
    assert_eq!(wi_trace.reason_code, WorldInferenceReasonCode::Adopted);
    assert_eq!(wi_trace.depth, Some(2));
    assert_eq!(wi_trace.extra_model_requests, 0);
}

#[tokio::test]
async fn runtime_w2a_zero_history_eviction_d2_isolation_and_worldinfo_exclusion() {
    let ws = TempWorkspaceGuard::new("w2a_d2_shed");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let config = RuntimeConfig::default();

    let mut preset = default_direct_narrative_preset();
    preset.id = "preset_wi_budget".into();
    preset.name = "WI Budget Preset".into();
    preset.sampling.context_budget_tokens = Some(4_096);
    preset.sampling.max_tokens = Some(256);
    let mut preset = mgr.save_preset(preset).expect("save preset");

    let card = mgr
        .save_authored_card(make_synth_archive_card("card_wi_budget", "史官艾琳"), None)
        .expect("save archive card");

    // Verify <= WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD cap via `set_card_world_rules` + catalog snapshot export!
    let mut ten_rules = vec![build_archive_war_rule()];
    for i in 1..(WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD + 4) {
        let mut r = build_archive_war_rule();
        r.id = format!("s2_extra_rule_{i:02}");
        r.title = format!("附加规则{i:02}");
        ten_rules.push(r);
    }
    let rules_resp = mgr
        .set_card_world_rules(&card.id, ten_rules)
        .expect("set_card_world_rules caps to 8");
    assert_eq!(
        rules_resp["rules"].as_array().unwrap().len(),
        WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD
    );
    let snap = mgr.snapshot().expect("catalog snapshot");
    assert_eq!(
        snap["cardWorldInferenceRules"][&card.id]
            .as_array()
            .unwrap()
            .len(),
        WORLD_INFERENCE_MAX_CURATED_RULES_PER_CARD
    );

    let sess = mgr
        .create_session(&card.id, Some("W2a D2 & Budget"), None)
        .expect("create session");
    disable_background_sidecars(&mgr, &sess.id);
    seed_archive_history(&mgr, &sess.id, Some(&preset.id), 4);

    // 1. Comfortable budget: @D2 placement, NOT at prefix index 0, excluded from `lorebook_hits`
    //    (WORLDINFO_ENTRIES_LOADED), and preview_prompt NEVER populates suppression keys!
    mgr.update_world_inference(&sess.id, true)
        .expect("enable world_inference");
    let query = "继续在档案馆核对五百年古战纪念史料。";
    let comfy_trace = mgr
        .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
        .await
        .expect("preview comfy ON");

    let wi_diag = comfy_trace
        .world_inference_trace
        .as_ref()
        .expect("world_inference_trace present");
    assert!(wi_diag.adopted);
    assert_eq!(wi_diag.reason_code, WorldInferenceReasonCode::Adopted);
    assert_eq!(wi_diag.depth, Some(2));
    assert_eq!(wi_diag.extra_model_requests, 0);

    let cue_idx = comfy_trace
        .messages
        .iter()
        .position(|m| m.content.contains("[场景公共见闻]"))
        .expect("world cue present in assembled messages");
    assert!(
        cue_idx > 0,
        "world cue must NEVER land at system prefix index 0"
    );
    assert!(
        cue_idx < comfy_trace.messages.len().saturating_sub(1),
        "world cue must sit at @D2 before the tail turn, got idx={cue_idx} len={}",
        comfy_trace.messages.len()
    );
    assert!(
        comfy_trace
            .lorebook_hits
            .iter()
            .all(|h| !h.entry_id.contains("world_inference") && !h.entry_name.contains("场景公共见闻")),
        "world cue MUST be excluded from WORLDINFO_ENTRIES_LOADED / lorebook_hits"
    );
    assert!(
        mgr.world_suppression_keys_for_session(&sess.id).is_empty(),
        "preview_prompt MUST NOT record suppression keys"
    );

    // 2. Tight token budget (above the 1024-token assembler floor): seed 12 detailed synthetic
    //    turns so baseline OFF uses > 1_100 tokens, then calibrate `context_budget_tokens` right
    //    at baseline OFF total + output reserve so adding the world cue would pinch history.
    //    World inference MUST shed FIRST (`OverBudget`) with ZERO additional history turns evicted!
    let mut long_sess = mgr.get_session(&sess.id).expect("reload session");
    let mut long_nodes = Vec::new();
    let mut prev_id: Option<String> = None;
    for i in 0..12 {
        let id = format!("n_tight_{i}");
        let user_in = if i == 0 {
            None
        } else {
            Some(format!(
                "第{i}轮查阅：{}",
                "请逐册核对王都档案馆里五百年古战纪念名录与银叶长寿族群编年注记。".repeat(3)
            ))
        };
        let assistant_out = format!(
            "第{i}轮回执：{}",
            "史官摊开装订完好的旧册，对照目录标注出五百年古战纪念馆藏与银叶族群寿元纪事。".repeat(3)
        );
        long_nodes.push(make_synth_story_node(
            &id,
            prev_id.as_deref(),
            user_in.as_deref(),
            &assistant_out,
        ));
        prev_id = Some(id);
    }
    let long_leaf = prev_id.unwrap();
    long_sess.story_nodes = long_nodes;
    long_sess.active_leaf_id = Some(long_leaf.clone());
    long_sess.turns = long_sess.turns_for_node_path(Some(&long_leaf));
    long_sess.branch_universal_states.insert(
        long_leaf,
        TheaterUniversalWorldState {
            scene: TheaterUniversalSceneState {
                time_label: "1602-09-15 09:00".into(),
                weather_label: "晴".into(),
                atmosphere: "静谧".into(),
                current_location_id: "loc_archive".into(),
                current_location_name: "王都档案馆".into(),
                recent_events: Vec::new(),
            },
            ..Default::default()
        },
    );
    let _ = mgr.delete_session(&long_sess.id);
    mgr.merge_and_save_sync_session(long_sess)
        .expect("persist 12-turn session");

    mgr.update_world_inference(&sess.id, false)
        .expect("disable for OFF baseline calibration");
    let off_baseline = mgr
        .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
        .await
        .expect("preview OFF baseline");
    let off_total_tokens = off_baseline.estimated_tokens;
    assert!(
        off_total_tokens > 1_024,
        "12-turn baseline should exceed 1024-token floor, got {off_total_tokens}"
    );
    // Find the exact cliff budget where OFF still keeps all 12 turns (`history_turns_included == 12`)
    // with < 30 tokens of slack, so adding the ~65-token world cue would pinch history and MUST
    // shed `WorldInference` FIRST (`OverBudget`) with ZERO additional history turns evicted!
    let mut lo = 1_024usize;
    let mut hi = (off_total_tokens * 2).max(2_048);
    while hi.saturating_sub(lo) > 16 {
        let mid = (lo + hi) / 2;
        preset.sampling.context_budget_tokens = Some(mid);
        mgr.save_preset(preset.clone()).expect("save probe preset");
        let probe = mgr
            .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
            .await
            .expect("probe OFF cliff");
        if probe.history_turns_included == 12 {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    let tight_budget = hi;

    preset.sampling.context_budget_tokens = Some(tight_budget);
    mgr.save_preset(preset.clone()).expect("update tight budget preset");

    let tight_off = mgr
        .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
        .await
        .expect("preview tight OFF");
    assert_eq!(
        tight_off.history_turns_included, 12,
        "cliff budget must keep all 12 turns when OFF"
    );
    mgr.update_world_inference(&sess.id, true)
        .expect("re-enable world_inference for tight budget check");
    let tight_on = mgr
        .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
        .await
        .expect("preview tight ON");

    assert_eq!(
        tight_on.history_turns_included,
        tight_off.history_turns_included,
        "world inference MUST shed FIRST with ZERO additional history turns evicted"
    );
    let tight_diag = tight_on
        .world_inference_trace
        .as_ref()
        .expect("tight budget diagnostic");
    assert!(
        !tight_diag.adopted,
        "world cue must be omitted under tight budget"
    );
    assert_eq!(
        tight_diag.reason_code,
        WorldInferenceReasonCode::OverBudget
    );
    assert_eq!(tight_diag.extra_model_requests, 0);
    assert!(
        tight_on
            .messages
            .iter()
            .all(|m| !m.content.contains("[场景公共见闻]")),
        "shed world cue must not appear in messages"
    );

    // 3. Short-history safety guard (< 2 history messages -> UnsafePosition, cue omitted!).
    preset.sampling.context_budget_tokens = Some(4_096);
    mgr.save_preset(preset).expect("restore comfy budget");

    let short_sess = mgr
        .create_session(&card.id, Some("W2a Short History"), None)
        .expect("create short session");
    disable_background_sidecars(&mgr, &short_sess.id);
    seed_archive_history(&mgr, &short_sess.id, Some("preset_wi_budget"), 1);
    mgr.update_world_inference(&short_sess.id, true)
        .expect("enable world_inference on short session");

    let short_trace = mgr
        .preview_prompt(&short_sess.id, query, &config, local_e5, &repo)
        .await
        .expect("preview short history ON");
    let short_diag = short_trace
        .world_inference_trace
        .as_ref()
        .expect("short history diagnostic");
    assert!(!short_diag.adopted);
    assert_eq!(
        short_diag.reason_code,
        WorldInferenceReasonCode::UnsafePosition
    );
    assert!(short_trace
        .messages
        .iter()
        .all(|m| !m.content.contains("[场景公共见闻]")));
}

#[tokio::test]
async fn runtime_w2a_duplicate_suppression_and_rewind_disable_reset() {
    let ws = TempWorkspaceGuard::new("w2a_dedup_rewind");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();

    let server = LoopbackSseServer::start(vec![
        "第一轮：史官记录了古战与长寿族群的交叉线索。".into(),
        "第二轮：史官继续逐页整理古战名录。".into(),
        "第三轮：回溯之后史官重新提起古战纪念线索。".into(),
    ])
    .await;
    let config = make_loopback_config(server.addr);

    let mut preset = default_direct_narrative_preset();
    preset.id = "preset_wi_dedup".into();
    preset.name = "WI Dedup Preset".into();
    preset.sampling.context_budget_tokens = Some(4_096);
    preset.sampling.max_tokens = Some(256);
    let preset = mgr.save_preset(preset).expect("save preset");

    let card = mgr
        .save_authored_card(make_synth_archive_card("card_wi_dedup", "史官艾琳"), None)
        .expect("save archive card");
    mgr.set_card_world_rules(&card.id, vec![build_archive_war_rule()])
        .expect("set curated rule");

    let sess = mgr
        .create_session(&card.id, Some("W2a Dedup Rewind"), None)
        .expect("create session");
    disable_background_sidecars(&mgr, &sess.id);
    seed_archive_history(&mgr, &sess.id, Some(&preset.id), 3);
    mgr.update_world_inference(&sess.id, true)
        .expect("enable world_inference");

    let (bus, _rx) = EventBus::new(64);
    let query = "我们继续在档案馆翻阅五百年古战纪念档案。";

    // Turn 1: cue adopted and leaf-free dedup key recorded AFTER commit.
    mgr.send_turn(&sess.id, query, &config, local_e5.clone(), &repo, &bus)
        .await
        .expect("turn 1 succeeds");
    let keys_after_t1 = mgr.world_suppression_keys_for_session(&sess.id);
    assert_eq!(keys_after_t1.len(), 1, "turn 1 commit must record 1 suppression key");
    assert!(flatten_request_messages(&server.captured()[0]).contains("[场景公共见闻]"));

    // Preview before Turn 2 on the new leaf node: Duplicate suppressed!
    let preview_t2 = mgr
        .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
        .await
        .expect("preview before turn 2");
    let diag_t2 = preview_t2
        .world_inference_trace
        .as_ref()
        .expect("turn 2 diagnostic");
    assert!(!diag_t2.adopted);
    assert_eq!(diag_t2.reason_code, WorldInferenceReasonCode::Duplicate);

    // Turn 2 send_turn: cue suppressed, still 1 request.
    mgr.send_turn(&sess.id, query, &config, local_e5.clone(), &repo, &bus)
        .await
        .expect("turn 2 succeeds");
    assert_eq!(server.captured().len(), 2);
    assert!(
        !flatten_request_messages(&server.captured()[1]).contains("[场景公共见闻]"),
        "consecutive leaf node with same premise pair MUST suppress repeat cue"
    );

    // Rewind clears transient suppression keys so the cue can fire again cleanly!
    mgr.rewind_to_turn(&sess.id, 3)
        .expect("rewind_to_turn succeeds");
    assert!(
        mgr.world_suppression_keys_for_session(&sess.id).is_empty(),
        "rewind_to_turn MUST clear transient world suppression keys"
    );
    let preview_after_rewind = mgr
        .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
        .await
        .expect("preview after rewind");
    assert_eq!(
        preview_after_rewind
            .world_inference_trace
            .as_ref()
            .map(|d| (d.adopted, d.reason_code)),
        Some((true, WorldInferenceReasonCode::Adopted))
    );

    // Turn 3 re-populates suppression key; disabling world_inference_enabled clears it!
    mgr.send_turn(&sess.id, query, &config, local_e5, &repo, &bus)
        .await
        .expect("turn 3 succeeds");
    assert_eq!(mgr.world_suppression_keys_for_session(&sess.id).len(), 1);
    mgr.update_world_inference(&sess.id, false)
        .expect("disable world_inference");
    assert!(
        mgr.world_suppression_keys_for_session(&sess.id).is_empty(),
        "disabling world_inference_enabled MUST clear transient suppression keys"
    );
}

#[test]
fn runtime_per_card_persona_pref_isolation_and_apply_to_session() {
    let ws = TempWorkspaceGuard::new("card_persona_pref");
    let mgr = TheaterManager::new(&ws.root);

    let card_a = mgr
        .save_authored_card(make_synth_archive_card("card_pref_a", "角色甲"), None)
        .expect("save card A");
    let card_b = mgr
        .save_authored_card(make_synth_archive_card("card_pref_b", "角色乙"), None)
        .expect("save card B");

    let p_male = mgr
        .save_persona(UserPersona {
            id: "p_male".into(),
            name: "旅人男主".into(),
            description: "全局默认旅人形象".into(),
            avatar_path: None,
            updated_at: String::new(),
        })
        .expect("save p_male");
    let p_female = mgr
        .save_persona(UserPersona {
            id: "p_female".into(),
            name: "旅人女主".into(),
            description: "仅绑定到特定角色卡的形象".into(),
            avatar_path: None,
            updated_at: String::new(),
        })
        .expect("save p_female");

    mgr.set_default_persona(&p_male.id)
        .expect("set global default persona to p_male");

    // Existing active sessions created before binding Card B both inherit global default `p_male`.
    let sess_a_active = mgr
        .create_session(&card_a.id, Some("Card A Active"), None)
        .expect("create card A active session");
    let sess_b_active = mgr
        .create_session(&card_b.id, Some("Card B Active"), None)
        .expect("create card B active session");

    // 1. Bind Card B to `p_female` AND apply to `sess_b_active`.
    let bind_res = mgr
        .set_card_persona_pref(
            &card_b.id,
            Some(p_female.id.clone()),
            None,
            false,
            Some(&sess_b_active.id),
        )
        .expect("bind card B to p_female");
    assert_eq!(bind_res["ok"], true);
    assert_eq!(bind_res["cardId"], card_b.id);
    assert_eq!(bind_res["personaId"], p_female.id);
    assert_eq!(bind_res["session"]["personaId"], p_female.id);

    // Global `defaultPersonaId` MUST remain `p_male` untouched!
    let snap = mgr.snapshot().expect("snapshot after bind");
    assert_eq!(
        snap["defaultPersonaId"], p_male.id,
        "set_card_persona_pref MUST NEVER mutate global defaultPersonaId"
    );

    // Active Card B session updated; Active Card A session completely untouched!
    let sess_b_reloaded = mgr.get_session(&sess_b_active.id).expect("reload sess B");
    assert_eq!(sess_b_reloaded.persona_id.as_deref(), Some(p_female.id.as_str()));
    let sess_a_reloaded = mgr.get_session(&sess_a_active.id).expect("reload sess A");
    assert_ne!(sess_a_reloaded.persona_id.as_deref(), Some(p_female.id.as_str()));

    // New sessions inherit per-card binding for Card B and global default for Card A!
    let sess_b_new = mgr
        .create_session(&card_b.id, Some("Card B New"), None)
        .expect("create card B new session");
    assert_eq!(sess_b_new.persona_id.as_deref(), Some(p_female.id.as_str()));

    let sess_a_new = mgr
        .create_session(&card_a.id, Some("Card A New"), None)
        .expect("create card A new session");
    assert_eq!(sess_a_new.persona_id.as_deref(), Some(p_male.id.as_str()));

    // 2. Bind Card B to `__card_native__` + userNameOverride with `apply_to_session_id`.
    let native_res = mgr
        .set_card_persona_pref(
            &card_b.id,
            Some(PERSONA_CARD_NATIVE_ID.to_string()),
            Some("酒馆学徒".into()),
            false,
            Some(&sess_b_active.id),
        )
        .expect("bind card B to __card_native__");
    assert_eq!(native_res["personaId"], PERSONA_CARD_NATIVE_ID);
    assert_eq!(native_res["userNameOverride"], "酒馆学徒");
    assert_eq!(native_res["session"]["personaId"], PERSONA_CARD_NATIVE_ID);
    assert_eq!(native_res["session"]["userNameOverride"], "酒馆学徒");

    let snap_native = mgr.snapshot().expect("snapshot after __card_native__");
    assert_eq!(snap_native["defaultPersonaId"], p_male.id);

    let sess_b_native_new = mgr
        .create_session(&card_b.id, Some("Card B Native New"), None)
        .expect("create card B native new session");
    assert_eq!(
        sess_b_native_new.persona_id.as_deref(),
        Some(PERSONA_CARD_NATIVE_ID)
    );
    assert_eq!(
        sess_b_native_new.user_name_override.as_deref(),
        Some("酒馆学徒")
    );

    // 3. Clear Card B binding (`clear = true`, `apply_to_session_id = Some(sess_b_active)`):
    //    removes card pref, resets active session override to None, new Card B session returns to `p_male`!
    let clear_res = mgr
        .set_card_persona_pref(&card_b.id, None, None, true, Some(&sess_b_active.id))
        .expect("clear card B persona pref");
    assert_eq!(clear_res["ok"], true);
    assert!(clear_res["personaId"].is_null());
    assert!(clear_res["cardPersonaPrefs"].get(&card_b.id).is_none());

    let sess_b_cleared = mgr.get_session(&sess_b_active.id).expect("reload cleared sess B");
    assert_eq!(sess_b_cleared.persona_id, None);
    assert_eq!(sess_b_cleared.user_name_override, None);

    let sess_b_after_clear = mgr
        .create_session(&card_b.id, Some("Card B After Clear"), None)
        .expect("create card B session after clear");
    assert_eq!(
        sess_b_after_clear.persona_id.as_deref(),
        Some(p_male.id.as_str())
    );
}

// ============================================================================
// PART 4: W2c Synthetic End-to-End Regressions (P0 / P1 / P2 Review Findings)
// ============================================================================

fn contains_cjk(text: &str) -> bool {
    text.chars()
        .any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c))
}

fn flatten_assembled_messages(messages: &[elaina_core::domain::stage::PromptTraceMessage]) -> String {
    messages
        .iter()
        .map(|m| m.content.as_str())
        .collect::<Vec<_>>()
        .join("\n---\n")
}

fn make_synth_w2c_card(id: &str, name: &str, lorebook: Vec<LorebookEntry>) -> CharacterCard {
    CharacterCard {
        id: id.into(),
        name: name.into(),
        character_version: "w2c_synth_v1".into(),
        source_update_url: None,
        description: format!("{name}是圣穗镇商坊的日常记录员，举止沉稳。"),
        personality: "条理清晰、注重事实。".into(),
        scenario: "圣穗镇广场与商坊街区。".into(),
        first_mes: "晨雾散去，圣穗镇石板街上传来木车与钟声。".into(),
        mes_example: String::new(),
        system_prompt: String::new(),
        creator_notes: String::new(),
        post_history_instructions: String::new(),
        alternate_greetings: Vec::new(),
        tags: vec!["synthetic".into(), "w2c".into()],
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

fn seed_w2c_session_state(
    mgr: &TheaterManager,
    session_id: &str,
    preset_id: &str,
    turn_count: usize,
    leaf_stat_data: Option<Value>,
    leaf_universal_state: Option<TheaterUniversalWorldState>,
) {
    let mut sess = mgr.get_session(session_id).expect("load w2c session");
    let mut nodes = Vec::new();
    let mut prev_id: Option<String> = None;
    for i in 0..turn_count {
        let id = format!("n_w2c_{i}");
        let user_in = if i == 0 {
            None
        } else {
            Some(format!("第{i}轮：我们在圣穗广场附近散步并留意镇上日程。"))
        };
        let assistant_out = format!(
            "第{i}轮记录：圣穗镇街巷安静有序，商贩与镇民各自忙碌着日常事务。"
        );
        let mut node = make_synth_story_node(
            &id,
            prev_id.as_deref(),
            user_in.as_deref(),
            &assistant_out,
        );
        if i + 1 == turn_count {
            node.stat_data = leaf_stat_data.clone();
            node.stage_turn.stat_data = leaf_stat_data.clone();
        }
        nodes.push(node);
        prev_id = Some(id);
    }
    let leaf = prev_id.expect("at least one seeded node");
    sess.story_nodes = nodes;
    sess.active_leaf_id = Some(leaf.clone());
    sess.turns = sess.turns_for_node_path(Some(&leaf));
    sess.preset_id = Some(preset_id.to_string());
    sess.branch_universal_states.clear();
    if let Some(state) = leaf_universal_state {
        sess.universal_status_config = Some(TheaterUniversalStatusConfig {
            enabled: true,
            update_mode: TheaterUniversalStatusUpdateMode::Manual,
            inject_d2_projection: false,
            ..Default::default()
        });
        sess.branch_universal_states.insert(leaf, state);
    } else {
        sess.universal_status_config = None;
    }
    let _ = mgr.delete_session(&sess.id);
    mgr.merge_and_save_sync_session(sess)
        .expect("persist seeded w2c session");
}

fn make_present_actor(id: &str, name: &str, location_name: &str) -> TheaterUniversalCharacterState {
    TheaterUniversalCharacterState {
        id: id.into(),
        name: name.into(),
        present: true,
        location_id: "loc_square".into(),
        location_name: location_name.into(),
        ..Default::default()
    }
}

#[tokio::test]
async fn w2c_p0_fail_closed_commitment_partial_knowledge_and_event_permissions() {
    let ws = TempWorkspaceGuard::new("w2c_p0_epistemic");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let config = RuntimeConfig::default();

    let mut preset = default_direct_narrative_preset();
    preset.id = "preset_w2c_p0".into();
    preset.name = "W2c P0 Preset".into();
    preset.sampling.context_budget_tokens = Some(4_096);
    preset.sampling.max_tokens = Some(256);
    let preset = mgr.save_preset(preset).expect("save w2c p0 preset");

    let card = mgr
        .save_authored_card(
            make_synth_w2c_card(
                "card_w2c_p0",
                "商坊执事",
                vec![make_synth_lore(
                    "lore_p0_public_market",
                    "圣穗广场市集通告",
                    &["圣穗", "市集"],
                    "- 每年9月15日：圣穗广场公开市集照常开放",
                )],
            ),
            None,
        )
        .expect("save w2c p0 card");

    let sess = mgr
        .create_session(&card.id, Some("W2c P0 Epistemic"), None)
        .expect("create w2c p0 session");
    disable_background_sidecars(&mgr, &sess.id);

    let clock_stat = Some(json!({
        "世界状态": {
            "当前时间": "1602-09-15",
            "历法": "fixture-utc"
        }
    }));
    let query = "我们今天在圣穗广场看看有哪些公开日程。";

    // (a) Commitment with EMPTY epistemic (`actor_knowledge`) -> MUST NOT leak into public inference!
    let state_a = TheaterUniversalWorldState {
        scene: TheaterUniversalSceneState {
            time_label: "1602-09-15 09:00".into(),
            weather_label: "晴".into(),
            atmosphere: "平和".into(),
            current_location_id: "loc_square".into(),
            current_location_name: "圣穗广场".into(),
            recent_events: Vec::new(),
        },
        characters: vec![make_present_actor("actor_b", "学徒小安", "圣穗广场")],
        commitments: vec![TheaterUniversalCommitment {
            id: "comm_empty_epistemic".into(),
            title: "密约清点".into(),
            detail: "怀表藏在书桌暗格中".into(),
            deadline: "1602-09-15".into(),
            status: TheaterCommitmentStatus::Active,
            parties: vec!["player".into(), "actor_b".into()],
            epistemic: Vec::new(),
            ..Default::default()
        }],
        ..Default::default()
    };
    seed_w2c_session_state(&mgr, &sess.id, &preset.id, 3, clock_stat.clone(), Some(state_a));
    mgr.update_world_inference(&sess.id, true)
        .expect("enable world inference for case (a)");

    let trace_a = mgr
        .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
        .await
        .expect("preview case (a)");
    let diag_a = trace_a
        .world_inference_trace
        .as_ref()
        .expect("case (a) diagnostic");
    assert!(
        diag_a.filtered_private_count > 0,
        "empty epistemic commitment must be filtered as private, diag={diag_a:?}"
    );
    assert!(
        !diag_a.adopted,
        "empty epistemic commitment must NOT be adopted into public inference"
    );
    let prompt_a = flatten_assembled_messages(&trace_a.messages);
    assert!(
        !prompt_a.contains("书桌暗格") && !prompt_a.contains("密约清点"),
        "secret from empty-epistemic commitment leaked into prompt"
    );
    assert!(
        !diag_a.cue_preview.as_deref().unwrap_or("").contains("书桌暗格")
            && !diag_a.reason_detail.as_deref().unwrap_or("").contains("书桌暗格"),
        "secret leaked into diagnostic fields"
    );

    // (b) Present actor B is `PartiallyInformed` (`known_detail = "听说约定了归还期限"`,
    //     full `detail = "怀表藏在书桌暗格中"`) -> `"书桌暗格"` MUST NEVER appear anywhere!
    let state_b = TheaterUniversalWorldState {
        scene: TheaterUniversalSceneState {
            time_label: "1602-09-15 09:00".into(),
            weather_label: "晴".into(),
            atmosphere: "平和".into(),
            current_location_id: "loc_square".into(),
            current_location_name: "圣穗广场".into(),
            recent_events: Vec::new(),
        },
        characters: vec![make_present_actor("actor_b", "学徒小安", "圣穗广场")],
        commitments: vec![TheaterUniversalCommitment {
            id: "comm_partial_watch".into(),
            title: "怀表归还约定".into(),
            detail: "怀表藏在书桌暗格中".into(),
            deadline: "1602-09-15".into(),
            status: TheaterCommitmentStatus::Active,
            parties: vec!["actor_a".into(), "actor_b".into()],
            epistemic: vec![
                TheaterEpistemicView {
                    actor: "actor_a".into(),
                    level: TheaterAwarenessLevel::Known,
                    known_detail: "怀表藏在书桌暗格中".into(),
                    ..Default::default()
                },
                TheaterEpistemicView {
                    actor: "学徒小安".into(),
                    level: TheaterAwarenessLevel::PartiallyInformed,
                    known_detail: "听说约定了归还期限".into(),
                    blind_spot: "书桌暗格".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    seed_w2c_session_state(&mgr, &sess.id, &preset.id, 3, clock_stat.clone(), Some(state_b));
    mgr.update_world_inference(&sess.id, true)
        .expect("enable world inference for case (b)");

    let trace_b = mgr
        .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
        .await
        .expect("preview case (b)");
    let diag_b = trace_b
        .world_inference_trace
        .as_ref()
        .expect("case (b) diagnostic");
    assert!(
        diag_b.filtered_private_count > 0,
        "partially-informed commitment must filter full secret record, diag={diag_b:?}"
    );
    assert!(
        !diag_b.adopted,
        "partial knowledge must not trigger public full-commitment cue"
    );
    let prompt_b = flatten_assembled_messages(&trace_b.messages);
    assert!(
        !prompt_b.contains("书桌暗格"),
        "full secret `书桌暗格` MUST NEVER leak into prompt"
    );
    assert!(
        !diag_b.cue_preview.as_deref().unwrap_or("").contains("书桌暗格")
            && !diag_b.reason_detail.as_deref().unwrap_or("").contains("书桌暗格"),
        "full secret `书桌暗格` MUST NEVER leak into diagnostic cue/reason"
    );

    // (c) Present actor B is `Unaware` or `Misled` -> MUST NEVER expose the true commitment!
    let state_c = TheaterUniversalWorldState {
        scene: TheaterUniversalSceneState {
            time_label: "1602-09-15 09:00".into(),
            weather_label: "晴".into(),
            atmosphere: "平和".into(),
            current_location_id: "loc_square".into(),
            current_location_name: "圣穗广场".into(),
            recent_events: Vec::new(),
        },
        characters: vec![make_present_actor("actor_b", "学徒小安", "圣穗广场")],
        commitments: vec![
            TheaterUniversalCommitment {
                id: "comm_unaware_vault".into(),
                title: "阁楼备钥约定".into(),
                detail: "密库钥匙藏在阁楼梁柱下".into(),
                deadline: "1602-09-15".into(),
                status: TheaterCommitmentStatus::Active,
                parties: vec!["actor_a".into()],
                epistemic: vec![
                    TheaterEpistemicView {
                        actor: "actor_a".into(),
                        level: TheaterAwarenessLevel::Known,
                        ..Default::default()
                    },
                    TheaterEpistemicView {
                        actor: "学徒小安".into(),
                        level: TheaterAwarenessLevel::Unaware,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            TheaterUniversalCommitment {
                id: "comm_misled_deed".into(),
                title: "酒窖地契交接".into(),
                detail: "真实地契锁在酒窖铁箱内".into(),
                deadline: "1602-09-15".into(),
                status: TheaterCommitmentStatus::Active,
                parties: vec!["actor_a".into()],
                epistemic: vec![
                    TheaterEpistemicView {
                        actor: "actor_a".into(),
                        level: TheaterAwarenessLevel::Known,
                        ..Default::default()
                    },
                    TheaterEpistemicView {
                        actor: "学徒小安".into(),
                        level: TheaterAwarenessLevel::Misled,
                        known_detail: "以为地契已移交镇公所".into(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    seed_w2c_session_state(&mgr, &sess.id, &preset.id, 3, clock_stat.clone(), Some(state_c));
    mgr.update_world_inference(&sess.id, true)
        .expect("enable world inference for case (c)");

    let trace_c = mgr
        .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
        .await
        .expect("preview case (c)");
    let diag_c = trace_c
        .world_inference_trace
        .as_ref()
        .expect("case (c) diagnostic");
    assert!(
        diag_c.filtered_private_count >= 2,
        "both Unaware and Misled commitments must be filtered, diag={diag_c:?}"
    );
    assert!(!diag_c.adopted);
    let prompt_c = flatten_assembled_messages(&trace_c.messages);
    assert!(
        !prompt_c.contains("阁楼梁柱") && !prompt_c.contains("酒窖铁箱"),
        "Unaware/Misled commitments MUST NEVER leak into prompt"
    );

    // (d) Private / unwitnessed `recent_events` (sharing an entity with a public commitment so any
    //     misclassification as `Public` would immediately fire a `Dependency` cue!) -> MUST NOT leak!
    let state_d = TheaterUniversalWorldState {
        scene: TheaterUniversalSceneState {
            time_label: "1602-09-15 09:00".into(),
            weather_label: "晴".into(),
            atmosphere: "平和".into(),
            current_location_id: "loc_square".into(),
            current_location_name: "圣穗广场".into(),
            recent_events: vec![
                TheaterUniversalEventRecord {
                    id: "evt_secret_bank_letter".into(),
                    time_label: "1602-09-15 08:15".into(),
                    location_name: "账房".into(),
                    summary: "总管家暗中拆看了银行密信".into(),
                    participants: vec!["总管家".into()],
                },
                TheaterUniversalEventRecord {
                    id: "evt_unwitnessed_ledger".into(),
                    time_label: "1602-09-15 08:30".into(),
                    location_name: "后院书房".into(),
                    summary: "总管家核对了私人往来账册".into(),
                    participants: vec!["总管家".into()],
                },
            ],
        },
        characters: vec![make_present_actor("actor_b", "学徒小安", "圣穗广场")],
        commitments: vec![TheaterUniversalCommitment {
            id: "comm_public_steward_supply".into(),
            title: "总管家秋酿采买公示".into(),
            detail: "商坊原料按季度公开结算".into(),
            deadline: String::new(),
            status: TheaterCommitmentStatus::Active,
            parties: vec!["总管家".into()],
            epistemic: vec![TheaterEpistemicView {
                actor: "public".into(),
                level: TheaterAwarenessLevel::Known,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    seed_w2c_session_state(&mgr, &sess.id, &preset.id, 3, clock_stat.clone(), Some(state_d));
    mgr.update_world_inference(&sess.id, true)
        .expect("enable world inference for case (d)");

    let trace_d = mgr
        .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
        .await
        .expect("preview case (d)");
    let diag_d = trace_d
        .world_inference_trace
        .as_ref()
        .expect("case (d) diagnostic");
    assert!(
        diag_d.filtered_private_count >= 2,
        "private & unwitnessed recent_events must be filtered, diag={diag_d:?}"
    );
    assert!(
        !diag_d.adopted,
        "private/unwitnessed recent_events MUST NOT pair with public commitment into a cue"
    );
    let prompt_d = flatten_assembled_messages(&trace_d.messages);
    assert!(
        !prompt_d.contains("银行密信")
            && !prompt_d.contains("暗中拆看")
            && !prompt_d.contains("私人往来账册"),
        "private/unwitnessed recent_events leaked into prompt"
    );

    // (e) Positive control: explicitly public commitment + public calendar/event -> STILL works!
    let state_e = TheaterUniversalWorldState {
        scene: TheaterUniversalSceneState {
            time_label: "1602-09-15 09:00".into(),
            weather_label: "晴".into(),
            atmosphere: "热络".into(),
            current_location_id: "loc_square".into(),
            current_location_name: "圣穗广场".into(),
            recent_events: vec![TheaterUniversalEventRecord {
                id: "evt_public_market_notice".into(),
                time_label: "1602-09-15 08:00".into(),
                location_name: "圣穗广场".into(),
                summary: "全镇布告宣布圣穗广场市集今日照常开市".into(),
                participants: vec!["public".into()],
            }],
        },
        characters: vec![make_present_actor("actor_b", "学徒小安", "圣穗广场")],
        commitments: vec![TheaterUniversalCommitment {
            id: "comm_public_delivery_sep15".into(),
            title: "圣穗广场秋酿公开交货".into(),
            detail: "午后在广场东侧公开清点酒桶".into(),
            deadline: "1602-09-15".into(),
            status: TheaterCommitmentStatus::Active,
            parties: vec!["player".into(), "actor_b".into()],
            epistemic: vec![TheaterEpistemicView {
                actor: "public".into(),
                level: TheaterAwarenessLevel::Known,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    seed_w2c_session_state(&mgr, &sess.id, &preset.id, 3, clock_stat, Some(state_e));
    mgr.update_world_inference(&sess.id, true)
        .expect("enable world inference for case (e)");

    let trace_e = mgr
        .preview_prompt(&sess.id, query, &config, local_e5, &repo)
        .await
        .expect("preview case (e)");
    let diag_e = trace_e
        .world_inference_trace
        .as_ref()
        .expect("case (e) diagnostic");
    assert!(
        diag_e.adopted,
        "positive control with explicitly public commitment + calendar must still adopt, diag={diag_e:?}"
    );
    assert_eq!(diag_e.reason_code, WorldInferenceReasonCode::Adopted);
    assert_eq!(diag_e.filtered_private_count, 0);
    assert_eq!(diag_e.extra_model_requests, 0);
    let prompt_e = flatten_assembled_messages(&trace_e.messages);
    assert!(
        prompt_e.contains("[场景公共见闻]"),
        "positive control must inject @D2 framed public cue"
    );
}

#[tokio::test]
async fn w2c_p1_single_multiline_lore_entry_auto_extracts_festival_service_and_filters_private_bank()
{
    assert_eq!(
        gregorian_weekday(1602, 9, 15),
        Some(0),
        "1602-09-15 must be Sunday"
    );

    let build_single_multiline_lore = |include_festival_line_18: bool| -> String {
        let mut lines: Vec<&str> = vec![
            "# 圣穗河谷风土与镇务常例",
            "圣穗镇坐落在河谷缓坡上，石板街道自西向东穿过中央广场。",
            "镇东分布着几座世代经营的麦芽烘房与橡木桶作坊。",
            "河岸码头停泊着运送谷物、原木与陶罐的平底货船。",
            "镇中建筑多采用浅灰石基与赭红瓦顶，巷口挂有铁艺风灯。",
            "居民习惯在清晨开窗通风，面包房的炉烟常最先升起。",
            "广场中央立着旧石喷泉，周围是杂货摊、布铺与修鞋铺。",
            "农忙过后，河谷周边村落的农户会赶着驴车进镇换购盐铁。",
            "镇西山坡种有大麦与啤酒花，秋季微风里总带着麦壳清香。",
            "旧钟楼位于礼拜堂北侧，整点报时声可传遍半个河谷。",
            "木匠与铁匠铺集中在南街，修补车轮与箍紧酒桶的敲击声不断。",
            "商坊行会负责维护公共磅秤与度量衡，确保交易公平透明。",
            "雨季来临时，镇务官会提前疏通石渠以防低洼处积水。",
            "旅店门廊下常备草料与清水，供往来行商歇脚整顿行装。",
            "河畔磨坊借助水车转动，将新收的谷粒碾成细腻面粉。",
            "夜幕降临后，巡街更夫提着铜灯沿主街巡查火烛安全。",
            "以下为镇上沿袭多年的节庆与日常常例记录：",
        ];
        assert_eq!(lines.len(), 17, "lines 1..=17 must be regional filler");
        if include_festival_line_18 {
            lines.push("- 每年9月15日-18日：圣穗酿造节开幕，全镇开放试饮与市集");
        } else {
            lines.push("秋季广场平日仅作货车装卸与普通摊贩歇脚之用。");
        }
        lines.extend([
            "酿酒匠人惯常提前清点橡木桶箍与封蜡，确保酒液清澈醇厚。",
            "镇中孩童喜欢在石泉旁追逐纸鸢，老人则坐在长椅上闲谈。",
            "集市外围设有临时拴马桩与饮水槽，避免牲畜挤占主道。",
            "旅人若想打听河谷路况，多半会去码头茶棚询问船夫。",
            "谷仓管理员会定期检查通风百叶，防止潮气渗入麦堆。",
            "染坊沿下游溪畔而建，晴朗午后晾晒的粗麻布随风飘动。",
            "书信驿站设在北门旁，快马信使负责往返邻镇递送公私信函。",
            "镇上药草铺兼售薄荷茶与风寒散，门前常晒着成捆干草。",
            "石桥两侧刻有早期修桥捐资者的徽记，字迹已被风雨磨浅。",
            "入秋后清晨露水渐重，商贩会在摊位上方支起帆布遮棚。",
            "礼拜堂庭院栽有两排银杏，深秋时满地落叶如金毯铺地。",
            "唱诗班成员多由镇民兼任，平日傍晚在侧厅练习和声。",
            "镇公所告示栏张贴着道路修缮、物价参考与失物招领。",
            "每逢收获季，烘焙坊会推出掺入蜂蜜与麦芽糖的圆面包。",
            "旧港仓库的石阶长满青苔，搬运工会在雨后撒上细沙防滑。",
            "巡河小艇定期清理桥墩缠绕的枯枝，以保航道畅通。",
            "以下是教区与金融机构的固定周期安排：",
            "- 每周日：礼拜堂上午举行公开礼拜",
            "- 每月15日：银行内部进行利息与展期核查（不公开）",
            "其余日常商铺营业时间依季节日照长短灵活调整。",
            "冬季大雪封路前，镇公所会统一清点公共柴堆与储备粮。",
            "外来车队进镇须在北门登记货品品类并遵守慢行规矩。",
            "河谷气候温和，四季景致分明，民风整体质朴平和。",
        ]);
        assert!(lines.len() >= 40, "synthetic lore entry must be 40+ lines");
        assert_eq!(lines[35], "- 每周日：礼拜堂上午举行公开礼拜");
        assert_eq!(lines[36], "- 每月15日：银行内部进行利息与展期核查（不公开）");
        lines.join("\n")
    };

    let ws = TempWorkspaceGuard::new("w2c_p1_multiline_lore");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let config = RuntimeConfig::default();

    let mut preset = default_direct_narrative_preset();
    preset.id = "preset_w2c_p1_lore".into();
    preset.name = "W2c P1 Lore Preset".into();
    preset.sampling.context_budget_tokens = Some(4_096);
    preset.sampling.max_tokens = Some(256);
    let preset = mgr.save_preset(preset).expect("save preset");

    let full_entry = make_synth_lore(
        "lore_valley_almanac",
        "圣穗河谷常例总录",
        &["圣穗", "礼拜堂", "广场"],
        &build_single_multiline_lore(true),
    );
    let card = mgr
        .save_authored_card(
            make_synth_w2c_card("card_w2c_p1_lore", "镇务书记", vec![full_entry]),
            None,
        )
        .expect("save synthetic single-lore card");

    let sess = mgr
        .create_session(&card.id, Some("W2c P1 Single Multiline Lore"), None)
        .expect("create session");
    disable_background_sidecars(&mgr, &sess.id);

    // Committed `stat_data` date = 1602-09-15 (Sunday), ZERO pre-split records & ZERO universal state!
    let clock_stat = Some(json!({
        "世界状态": {
            "当前时间": "1602-09-15",
            "历法": "fixture-utc"
        }
    }));
    seed_w2c_session_state(&mgr, &sess.id, &preset.id, 3, clock_stat, None);
    mgr.update_world_inference(&sess.id, true)
        .expect("enable world inference");

    let query = "今天早上我们去圣穗广场和礼拜堂那边转转。";
    let trace = mgr
        .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
        .await
        .expect("preview with single multiline lore entry");
    let diag = trace
        .world_inference_trace
        .as_ref()
        .expect("world_inference_trace present");

    assert_eq!(diag.clock_status.as_deref(), Some("structured"));
    assert!(
        diag.extracted_lore_facts >= 2,
        "must auto-extract >= 2 facts from the single 40+ line lorebook entry, got {:?}",
        diag
    );
    assert!(
        diag.filtered_private_count >= 1,
        "line-37 private bank review must be filtered, diag={diag:?}"
    );
    assert!(
        diag.adopted,
        "festival (L18) + Sunday service (L36) must adopt public coincidence, diag={diag:?}"
    );
    assert_eq!(diag.kind, Some(WorldInferenceKind::Coincidence));
    assert!(
        diag.cue_chars.unwrap_or(usize::MAX) <= WORLD_INFERENCE_MAX_CUE_CHARS,
        "cue must be <= 120 chars, got {:?}",
        diag.cue_chars
    );

    let cue = diag.cue_preview.as_deref().unwrap_or("");
    assert!(
        (cue.contains("圣穗酿造节") || cue.contains("酿造节"))
            && (cue.contains("礼拜堂") || cue.contains("礼拜")),
        "coincidence cue must mention both festival and Sunday service; got: {cue}"
    );
    assert!(
        !cue.contains("银行") && !cue.contains("利息") && !cue.contains("展期核查"),
        "line-37 bank internal review MUST NOT leak into cue: {cue}"
    );
    let cue_msg = trace
        .messages
        .iter()
        .find(|m| m.content.contains("[场景公共见闻]"))
        .expect("framed @D2 world inference cue present in prompt");
    assert!(
        !cue_msg.content.contains("银行") && !cue_msg.content.contains("展期核查"),
        "line-37 private bank review MUST NOT leak into @D2 world inference cue message"
    );

    // Counterfactual ablation: remove line 18 (festival) from the single lorebook entry ->
    // Sunday service alone (+ private bank review) MUST yield `adopted == false`!
    let ablated_entry = make_synth_lore(
        "lore_valley_almanac",
        "圣穗河谷常例总录",
        &["圣穗", "礼拜堂", "广场"],
        &build_single_multiline_lore(false),
    );
    mgr.save_authored_card(
        make_synth_w2c_card("card_w2c_p1_lore", "镇务书记", vec![ablated_entry]),
        None,
    )
    .expect("save ablated single-lore card");

    let trace_ablated = mgr
        .preview_prompt(&sess.id, query, &config, local_e5, &repo)
        .await
        .expect("preview after removing line 18 festival");
    let diag_ablated = trace_ablated
        .world_inference_trace
        .as_ref()
        .expect("ablated diagnostic");
    assert!(
        !diag_ablated.adopted,
        "removing line 18 festival must stop coincidence adoption (Sunday alone + private bank review), diag={diag_ablated:?}"
    );
    assert!(
        trace_ablated
            .messages
            .iter()
            .all(|m| !m.content.contains("[场景公共见闻]")),
        "no coincidence cue may be injected after festival ablation"
    );
}

#[tokio::test]
async fn w2c_p1_curated_rules_not_starved_when_auto_pairs_exceed_32() {
    let clock = fixture_utc_clock("1602-09-15");

    // 1. Pure engine check: 12 eligible public records (`C(12, 2) = 66 > 32`) + 1 director curated rule.
    let mut records = Vec::with_capacity(12);
    let mut active_source_ids = Vec::with_capacity(14);
    for i in 0..12 {
        let src = format!("w2c_auto_src_{i:02}");
        active_source_ids.push(src.clone());
        let mut rec = make_record(
            &format!("w2c_auto_rec_{i:02}"),
            &src,
            WorldPremiseKind::AnnualDate,
            WorldAudienceScope::Public,
            &format!("公共市集例行告示{i:02}"),
        );
        rec.month = Some(9);
        rec.day = Some(15);
        records.push(rec);
    }
    active_source_ids.push("lore_guild_charter".into());
    active_source_ids.push("lore_chapel_bell".into());

    let curated_rule = WorldCuratedRule {
        id: "w2c_rule_director_priority".into(),
        card_revision: "w2c_synth_v1".into(),
        title: "导演核准广场错峰规则".into(),
        premise_a: WorldCuratedPremise {
            id: "w2c_cp_charter".into(),
            source_id: "lore_guild_charter".into(),
            text: "秋酿节庆开市人流集中于广场东侧".into(),
        },
        premise_b: WorldCuratedPremise {
            id: "w2c_cp_bell".into(),
            source_id: "lore_chapel_bell".into(),
            text: "礼拜堂晨祷散场车流经过主街".into(),
        },
        scope: WorldCuratedRuleScope {
            audience: WorldAudienceScope::Public,
            place: Some("圣穗广场".into()),
            era: None,
        },
        triggers: vec!["圣穗广场".into(), "酿造节".into()],
        weakest_consequence: "秋酿开市与礼拜散场同日，圣穗广场东侧马车停靠与人流通行可能错峰拥挤。".into(),
        invalidating_evidence: vec!["广场封路演习取消".into()],
        enabled: true,
        approved_by_director: true,
    };

    let pure_out = evaluate_world_inference(&WorldInferenceInput {
        enabled: true,
        node_id: "w2c_starve_node".into(),
        branch_origin: "w2c_root".into(),
        source_revision: "w2c_synth_v1".into(),
        clock: Some(clock),
        scene_place: Some("圣穗广场".into()),
        scene_text: "圣穗广场清晨筹备酿造节开市，主街渐渐热闹起来。".into(),
        audience_actor_keys: vec!["player".into()],
        records,
        curated_rules: vec![curated_rule.clone()],
        active_card_revision: "w2c_synth_v1".into(),
        active_source_ids,
        ..Default::default()
    });

    assert!(
        pure_out.diagnostic.checked_pairs <= WORLD_INFERENCE_MAX_PAIRS,
        "auto-pairing must remain capped at <= 32, got {}",
        pure_out.diagnostic.checked_pairs
    );
    assert_eq!(
        pure_out.diagnostic.checked_pairs, WORLD_INFERENCE_MAX_PAIRS,
        "12 eligible records must saturate the 32 auto-pair budget to prove non-starvation"
    );
    assert!(
        pure_out.diagnostic.curated_rules_checked >= 1,
        "curated rule must be checked via dedicated quota, diag={:?}",
        pure_out.diagnostic
    );
    assert!(pure_out.diagnostic.adopted);
    let pure_cand = pure_out
        .candidate
        .expect("director curated rule must be adopted, not starved");
    assert_eq!(pure_cand.kind, WorldInferenceKind::CuratedRule);
    assert!(
        pure_cand.cue.contains("错峰拥挤"),
        "adopted cue must come from director curated rule: {}",
        pure_cand.cue
    );

    // 2. End-to-end `TheaterManager::preview_prompt`: 12 distinct public lorebook calendar entries
    //    (`C(12, 2) = 66 > 32` auto-pairs) + 1 director-approved W2b curated rule!
    let ws = TempWorkspaceGuard::new("w2c_p1_curated_e2e");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let config = RuntimeConfig::default();

    let mut preset = default_direct_narrative_preset();
    preset.id = "preset_w2c_p1_curated".into();
    preset.name = "W2c P1 Curated Preset".into();
    preset.sampling.context_budget_tokens = Some(4_096);
    preset.sampling.max_tokens = Some(256);
    let preset = mgr.save_preset(preset).expect("save preset");

    let mut e2e_lorebook = vec![
        make_synth_lore(
            "lore_guild_charter",
            "商坊秋酿常例",
            &["圣穗广场", "酿造节"],
            "- 每年9月15日：圣穗广场东侧开放谷物市集",
        ),
        make_synth_lore(
            "lore_chapel_bell",
            "礼拜堂周日钟例",
            &["圣穗广场", "礼拜"],
            "- 每周日：礼拜堂上午举行公开礼拜",
        ),
    ];
    let extra_public_schedules = [
        ("lore_pub_01", "橡木桶作坊公告", "- 每年9月15日：橡木桶作坊开放公开试检"),
        ("lore_pub_02", "河岸码头旗例", "- 每年9月15日：河岸码头挂出秋汛安全旗"),
        ("lore_pub_03", "商坊磅秤校验", "- 每年9月15日：商坊行会统一校验公共磅秤"),
        ("lore_pub_04", "面包房秋日例", "- 每年9月15日：面包房推出秋季蜂蜜圆包"),
        ("lore_pub_05", "南街铁匠公告", "- 每年9月15日：南街铁匠铺免费检修农具"),
        ("lore_pub_06", "喷泉花卉早摊", "- 每周日：广场喷泉旁开设花卉早摊"),
        ("lore_pub_07", "旧钟楼晨钟例", "- 每周日：旧钟楼敲响双倍晨钟"),
        ("lore_pub_08", "书信驿站邮袋", "- 每周日：书信驿站统一收发乡间邮袋"),
        ("lore_pub_09", "码头茶棚布施", "- 每周日：码头茶棚供应免费姜茶"),
        ("lore_pub_10", "镇公所物价榜", "- 每周日：镇公所布告栏更新周度物价"),
    ];
    for (id, name, line) in extra_public_schedules {
        e2e_lorebook.push(make_synth_lore(id, name, &["圣穗广场"], line));
    }

    let card = mgr
        .save_authored_card(
            make_synth_w2c_card("card_w2c_p1_curated", "商坊督察", e2e_lorebook),
            None,
        )
        .expect("save card");

    mgr.set_card_world_rules(&card.id, vec![curated_rule])
        .expect("set director curated rule");

    let sess = mgr
        .create_session(&card.id, Some("W2c P1 Curated Non-Starvation"), None)
        .expect("create session");
    disable_background_sidecars(&mgr, &sess.id);

    let clock_stat = Some(json!({
        "世界状态": {
            "当前时间": "1602-09-15",
            "历法": "fixture-utc"
        }
    }));
    let univ = TheaterUniversalWorldState {
        scene: TheaterUniversalSceneState {
            time_label: "1602-09-15 09:00".into(),
            weather_label: "晴".into(),
            atmosphere: "热络".into(),
            current_location_id: "loc_square".into(),
            current_location_name: "圣穗广场".into(),
            recent_events: Vec::new(),
        },
        ..Default::default()
    };
    seed_w2c_session_state(&mgr, &sess.id, &preset.id, 3, clock_stat, Some(univ));
    mgr.update_world_inference(&sess.id, true)
        .expect("enable world inference");

    let trace = mgr
        .preview_prompt(
            &sess.id,
            "今天圣穗广场正好赶上酿造节开市，我们去看看秩序。",
            &config,
            local_e5,
            &repo,
        )
        .await
        .expect("preview e2e curated rule non-starvation");
    let diag = trace
        .world_inference_trace
        .as_ref()
        .expect("e2e diagnostic present");

    assert!(
        diag.extracted_lore_facts >= 12,
        "expected >= 12 extracted lore facts to exceed 32 auto-pairs, diag={diag:?}"
    );
    assert!(
        diag.checked_pairs <= WORLD_INFERENCE_MAX_PAIRS,
        "e2e checked_pairs must stay <= 32, got {}",
        diag.checked_pairs
    );
    assert_eq!(
        diag.checked_pairs, WORLD_INFERENCE_MAX_PAIRS,
        "e2e 12 public lore facts must saturate 32 auto-pairs"
    );
    assert!(
        diag.curated_rules_checked >= 1,
        "e2e curated rule must be evaluated via dedicated quota, diag={diag:?}"
    );
    assert!(diag.adopted);
    assert_eq!(
        diag.kind,
        Some(WorldInferenceKind::CuratedRule),
        "director curated rule must win priority and never be starved by auto-pairs"
    );
    let prompt_text = flatten_assembled_messages(&trace.messages);
    assert!(
        prompt_text.contains("[场景公共见闻]") && prompt_text.contains("错峰拥挤"),
        "e2e prompt must contain adopted director curated rule cue"
    );
}

#[tokio::test]
async fn w2c_p2_diagnostic_reports_clear_reason_detail_and_clock_status() {
    let ws = TempWorkspaceGuard::new("w2c_p2_diag");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let config = RuntimeConfig::default();

    let mut preset = default_direct_narrative_preset();
    preset.id = "preset_w2c_p2".into();
    preset.name = "W2c P2 Preset".into();
    preset.sampling.context_budget_tokens = Some(4_096);
    preset.sampling.max_tokens = Some(256);
    let preset = mgr.save_preset(preset).expect("save preset");

    let card_public_cal = mgr
        .save_authored_card(
            make_synth_w2c_card(
                "card_w2c_p2_cal",
                "钟楼看守",
                vec![make_synth_lore(
                    "lore_p2_weekly",
                    "镇务周常通告",
                    &["圣穗", "礼拜"],
                    "- 每年9月15日：圣穗广场公开市集照常开放\n- 每周日：礼拜堂上午举行公开礼拜",
                )],
            ),
            None,
        )
        .expect("save public calendar card");

    let sess = mgr
        .create_session(&card_public_cal.id, Some("W2c P2 Diagnostics"), None)
        .expect("create session");
    disable_background_sidecars(&mgr, &sess.id);

    let query = "我们在圣穗广场散步，听听钟楼方向的声音。";

    // 1. Missing clock -> `clock_status == Some("missing")`, non-empty Chinese `reason_detail`.
    seed_w2c_session_state(&mgr, &sess.id, &preset.id, 3, None, None);
    mgr.update_world_inference(&sess.id, true)
        .expect("enable world inference for missing clock");

    let trace_missing = mgr
        .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
        .await
        .expect("preview missing clock");
    let diag_missing = trace_missing
        .world_inference_trace
        .as_ref()
        .expect("missing clock diagnostic");
    assert!(!diag_missing.adopted);
    assert_eq!(
        diag_missing.clock_status.as_deref(),
        Some("missing"),
        "expected missing clock_status, diag={diag_missing:?}"
    );
    let reason_missing = diag_missing
        .reason_detail
        .as_deref()
        .expect("missing clock reason_detail present");
    assert!(
        !reason_missing.trim().is_empty() && contains_cjk(reason_missing),
        "missing clock reason_detail must be non-empty Chinese: {reason_missing:?}"
    );

    // 2. Vague `"傍晚"` clock -> `clock_status == Some("vague_only")`, non-empty Chinese `reason_detail`.
    let vague_stat = Some(json!({
        "场景": {
            "时段": "傍晚"
        }
    }));
    let vague_state = TheaterUniversalWorldState {
        scene: TheaterUniversalSceneState {
            time_label: "傍晚".into(),
            weather_label: "微风".into(),
            atmosphere: "安静".into(),
            current_location_id: "loc_square".into(),
            current_location_name: "圣穗广场".into(),
            recent_events: Vec::new(),
        },
        ..Default::default()
    };
    seed_w2c_session_state(&mgr, &sess.id, &preset.id, 3, vague_stat, Some(vague_state));
    mgr.update_world_inference(&sess.id, true)
        .expect("enable world inference for vague clock");

    let trace_vague = mgr
        .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
        .await
        .expect("preview vague clock");
    let diag_vague = trace_vague
        .world_inference_trace
        .as_ref()
        .expect("vague clock diagnostic");
    assert!(!diag_vague.adopted);
    assert_eq!(
        diag_vague.clock_status.as_deref(),
        Some("vague_only"),
        "expected vague_only clock_status, diag={diag_vague:?}"
    );
    assert_eq!(
        diag_vague.reason_code,
        WorldInferenceReasonCode::UnsupportedClock
    );
    let reason_vague = diag_vague
        .reason_detail
        .as_deref()
        .expect("vague clock reason_detail present");
    assert!(
        !reason_vague.trim().is_empty() && contains_cjk(reason_vague),
        "vague clock reason_detail must be non-empty Chinese: {reason_vague:?}"
    );

    // 3. Structured `1602-09-15` with ONLY private records ->
    //    `clock_status == Some("structured")`, `filtered_private_count > 0`,
    //    non-empty Chinese `reason_detail` WITHOUT leaking any secret text!
    let card_private_only = mgr
        .save_authored_card(
            make_synth_w2c_card(
                "card_w2c_p2_private",
                "账房记事",
                vec![make_synth_lore(
                    "lore_p2_bank_private",
                    "银行内部常例",
                    &["圣穗", "账房"],
                    "- 每月15日：银行内部进行利息与展期核查（不公开）",
                )],
            ),
            None,
        )
        .expect("save private-only card");

    let sess_priv = mgr
        .create_session(&card_private_only.id, Some("W2c P2 Private Only"), None)
        .expect("create private-only session");
    disable_background_sidecars(&mgr, &sess_priv.id);

    let structured_stat = Some(json!({
        "世界状态": {
            "当前时间": "1602-09-15",
            "历法": "fixture-utc"
        }
    }));
    let private_state = TheaterUniversalWorldState {
        scene: TheaterUniversalSceneState {
            time_label: "1602-09-15 10:00".into(),
            weather_label: "晴".into(),
            atmosphere: "安静".into(),
            current_location_id: "loc_square".into(),
            current_location_name: "圣穗广场".into(),
            recent_events: vec![TheaterUniversalEventRecord {
                id: "evt_p2_secret".into(),
                time_label: "1602-09-15 09:30".into(),
                location_name: "账房".into(),
                summary: "总管家暗中拆看了银行密信".into(),
                participants: vec!["总管家".into()],
            }],
        },
        commitments: vec![TheaterUniversalCommitment {
            id: "comm_p2_secret".into(),
            title: "密约怀表".into(),
            detail: "怀表藏在书桌暗格中".into(),
            deadline: "1602-09-15".into(),
            status: TheaterCommitmentStatus::Active,
            epistemic: Vec::new(),
            ..Default::default()
        }],
        ..Default::default()
    };
    seed_w2c_session_state(
        &mgr,
        &sess_priv.id,
        &preset.id,
        3,
        structured_stat,
        Some(private_state),
    );
    mgr.update_world_inference(&sess_priv.id, true)
        .expect("enable world inference for private-only case");

    let trace_priv = mgr
        .preview_prompt(&sess_priv.id, query, &config, local_e5, &repo)
        .await
        .expect("preview structured clock with only private records");
    let diag_priv = trace_priv
        .world_inference_trace
        .as_ref()
        .expect("private-only diagnostic");
    assert!(!diag_priv.adopted);
    assert_eq!(
        diag_priv.clock_status.as_deref(),
        Some("structured"),
        "expected structured clock_status, diag={diag_priv:?}"
    );
    assert!(
        diag_priv.filtered_private_count > 0,
        "expected filtered_private_count > 0, diag={diag_priv:?}"
    );
    assert_eq!(diag_priv.reason_code, WorldInferenceReasonCode::NotVisible);
    let reason_priv = diag_priv
        .reason_detail
        .as_deref()
        .expect("private-only reason_detail present");
    assert!(
        !reason_priv.trim().is_empty() && contains_cjk(reason_priv),
        "private-only reason_detail must be non-empty Chinese: {reason_priv:?}"
    );
    for forbidden in ["书桌暗格", "怀表", "银行密信", "利息", "展期核查", "总管家"] {
        assert!(
            !reason_priv.contains(forbidden),
            "reason_detail MUST NOT leak secret `{forbidden}`: {reason_priv}"
        );
        assert!(
            !diag_priv
                .cue_preview
                .as_deref()
                .unwrap_or("")
                .contains(forbidden),
            "cue_preview MUST NOT leak secret `{forbidden}`"
        );
    }
    assert!(
        trace_priv
            .messages
            .iter()
            .all(|m| !m.content.contains("[场景公共见闻]")),
        "private-only records MUST NOT emit any world inference cue"
    );
    let prompt_priv = flatten_assembled_messages(&trace_priv.messages);
    for forbidden in ["书桌暗格", "银行密信"] {
        assert!(
            !prompt_priv.contains(forbidden),
            "prompt MUST NOT leak private commitment/event `{forbidden}`"
        );
    }
}

// ============================================================================
// PART 5: W2d Synthetic End-to-End Regressions (World Fact Fidelity)
// ============================================================================

#[tokio::test]
async fn w2d_mixed_public_festival_and_trailing_private_clause_preserves_public_and_strips_secret()
{
    assert_eq!(
        gregorian_weekday(1602, 9, 15),
        Some(0),
        "1602-09-15 must be Sunday"
    );
    assert_eq!(
        gregorian_weekday(1602, 9, 16),
        Some(1),
        "1602-09-16 must be Monday"
    );
    assert_eq!(
        gregorian_weekday(1602, 9, 19),
        Some(4),
        "1602-09-19 must be Thursday"
    );

    let mut lines: Vec<&str> = vec![
        "# 圣穗河谷风土与镇务常例",
        "圣穗镇坐落在河谷缓坡上，石板街道自西向东穿过中央广场。",
        "镇东分布着几座世代经营的麦芽烘房与橡木桶作坊。",
        "河岸码头停泊着运送谷物、原木与陶罐的平底货船。",
        "镇中建筑多采用浅灰石基与赭红瓦顶，巷口挂有铁艺风灯。",
        "居民习惯在清晨开窗通风，面包房的炉烟常最先升起。",
        "广场中央立着旧石喷泉，周围是杂货摊、布铺与修鞋铺。",
        "农忙过后，河谷周边村落的农户会赶着驴车进镇换购盐铁。",
        "镇西山坡种有大麦与啤酒花，秋季微风里总带着麦壳清香。",
        "旧钟楼位于礼拜堂北侧，整点报时声可传遍半个河谷。",
        "木匠与铁匠铺集中在南街，修补车轮与箍紧酒桶的敲击声不断。",
        "商坊行会负责维护公共磅秤与度量衡，确保交易公平透明。",
        "雨季来临时，镇务官会提前疏通石渠以防低洼处积水。",
        "旅店门廊下常备草料与清水，供往来行商歇脚整顿行装。",
        "河畔磨坊借助水车转动，将新收的谷粒碾成细腻面粉。",
        "夜幕降临后，巡街更夫提着铜灯沿主街巡查火烛安全。",
        "以下为镇上沿袭多年的节庆与日常常例记录：",
        "- 每年9月15日-18日：圣穗酿造节开幕，全镇开放试饮与市集，亦有商贩借机暗中交易",
        "酿酒匠人惯常提前清点橡木桶箍与封蜡，确保酒液清澈醇厚。",
        "镇中孩童喜欢在石泉旁追逐纸鸢，老人则坐在长椅上闲谈。",
        "集市外围设有临时拴马桩与饮水槽，避免牲畜挤占主道。",
        "旅人若想打听河谷路况，多半会去码头茶棚询问船夫。",
        "谷仓管理员会定期检查通风百叶，防止潮气渗入麦堆。",
        "染坊沿下游溪畔而建，晴朗午后晾晒的粗麻布随风飘动。",
        "书信驿站设在北门旁，快马信使负责往返邻镇递送公私信函。",
        "镇上药草铺兼售薄荷茶与风寒散，门前常晒着成捆干草。",
        "石桥两侧刻有早期修桥捐资者的徽记，字迹已被风雨磨浅。",
        "入秋后清晨露水渐重，商贩会在摊位上方支起帆布遮棚。",
        "礼拜堂庭院栽有两排银杏，深秋时满地落叶如金毯铺地。",
        "唱诗班成员多由镇民兼任，平日傍晚在侧厅练习和声。",
        "镇公所告示栏张贴着道路修缮、物价参考与失物招领。",
        "每逢收获季，烘焙坊会推出掺入蜂蜜与麦芽糖的圆面包。",
        "旧港仓库的石阶长满青苔，搬运工会在雨后撒上细沙防滑。",
        "巡河小艇定期清理桥墩缠绕的枯枝，以保航道畅通。",
        "以下是教区、市集与金融机构的固定周期安排：",
        "- 每周日：礼拜堂上午举行公开礼拜",
        "- 每月15日：银行内部进行利息与展期核查（不公开）",
        "- 每周一：河岸广场上午开放鲜蔬市集",
        "- 每周四：码头渡口上午检修木船",
        "其余日常商铺营业时间依季节日照长短灵活调整。",
        "河谷气候温和，四季景致分明，民风整体质朴平和。",
    ];
    assert_eq!(
        lines[17],
        "- 每年9月15日-18日：圣穗酿造节开幕，全镇开放试饮与市集，亦有商贩借机暗中交易"
    );
    assert_eq!(lines[35], "- 每周日：礼拜堂上午举行公开礼拜");
    assert_eq!(lines[36], "- 每月15日：银行内部进行利息与展期核查（不公开）");
    let lore_body = lines.join("\n");
    lines.clear();

    let ws = TempWorkspaceGuard::new("w2d_mixed_clause_range");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let config = RuntimeConfig::default();

    let mut preset = default_direct_narrative_preset();
    preset.id = "preset_w2d_mixed".into();
    preset.name = "W2d Mixed Clause Preset".into();
    preset.sampling.context_budget_tokens = Some(4_096);
    preset.sampling.max_tokens = Some(256);
    let preset = mgr.save_preset(preset).expect("save w2d mixed preset");

    let entry = make_synth_lore(
        "lore_w2d_valley_almanac",
        "圣穗河谷常例总录",
        &["圣穗", "礼拜堂", "广场"],
        &lore_body,
    );
    let card = mgr
        .save_authored_card(
            make_synth_w2c_card("card_w2d_mixed", "镇务书记", vec![entry]),
            None,
        )
        .expect("save w2d mixed card");

    let sess = mgr
        .create_session(&card.id, Some("W2d Mixed Public/Private + Range"), None)
        .expect("create w2d mixed session");
    disable_background_sidecars(&mgr, &sess.id);

    let query = "今天早上我们去圣穗广场和礼拜堂那边转转。";
    let assert_no_secret_leak =
        |diag: &elaina_core::domain::stage::WorldInferenceDiagnostic,
         messages: &[elaina_core::domain::stage::PromptTraceMessage],
         label: &str| {
            let cue = diag.cue_preview.as_deref().unwrap_or("");
            let detail = diag.reason_detail.as_deref().unwrap_or("");
            for forbidden in ["暗中交易", "银行内部", "展期核查"] {
                assert!(
                    !cue.contains(forbidden),
                    "[{label}] secret `{forbidden}` leaked into cue_preview: {cue}"
                );
                assert!(
                    !detail.contains(forbidden),
                    "[{label}] secret `{forbidden}` leaked into reason_detail: {detail}"
                );
            }
            for msg in messages {
                // Skip the raw worldbook source entry message itself; check every other prompt
                // message including the injected `@D2` `[场景公共见闻]` cue.
                if msg.content.contains("# 圣穗河谷风土与镇务常例") {
                    continue;
                }
                for forbidden in ["暗中交易", "银行内部", "展期核查"] {
                    assert!(
                        !msg.content.contains(forbidden),
                        "[{label}] secret `{forbidden}` leaked into prompt message: {}",
                        msg.content
                    );
                }
            }
        };

    // 1. 1602-09-15 (Sunday): public festival (with trailing secret stripped) + Sunday service!
    let stat_sep15 = Some(json!({
        "世界状态": {
            "当前时间": "1602-09-15",
            "历法": "fixture-utc"
        }
    }));
    seed_w2c_session_state(&mgr, &sess.id, &preset.id, 3, stat_sep15, None);
    mgr.update_world_inference(&sess.id, true)
        .expect("enable world inference for 1602-09-15");

    let trace_sun = mgr
        .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
        .await
        .expect("preview 1602-09-15");
    let diag_sun = trace_sun
        .world_inference_trace
        .as_ref()
        .expect("1602-09-15 diagnostic");
    assert!(
        diag_sun.adopted,
        "1602-09-15 must adopt public festival + Sunday service, diag={diag_sun:?}"
    );
    assert_eq!(diag_sun.kind, Some(WorldInferenceKind::Coincidence));
    assert!(
        diag_sun.filtered_private_count >= 1,
        "line-37 bank internal review must be filtered, diag={diag_sun:?}"
    );
    assert!(
        diag_sun.cue_chars.unwrap_or(usize::MAX) <= WORLD_INFERENCE_MAX_CUE_CHARS,
        "cue must be <= 120 chars, got {:?}",
        diag_sun.cue_chars
    );
    let cue_sun = diag_sun.cue_preview.as_deref().unwrap_or("");
    assert!(
        (cue_sun.contains("圣穗酿造节") || cue_sun.contains("酿造节"))
            && (cue_sun.contains("礼拜堂") || cue_sun.contains("礼拜")),
        "1602-09-15 cue must pair festival + Sunday service; got: {cue_sun}"
    );
    let cue_msg_sun = trace_sun
        .messages
        .iter()
        .find(|m| m.content.contains("[场景公共见闻]"))
        .expect("1602-09-15 must inject @D2 public cue");
    assert!(
        !cue_msg_sun.content.contains("暗中交易")
            && !cue_msg_sun.content.contains("银行内部")
            && !cue_msg_sun.content.contains("展期核查"),
        "1602-09-15 @D2 cue message leaked secret: {}",
        cue_msg_sun.content
    );
    assert_no_secret_leak(diag_sun, &trace_sun.messages, "1602-09-15");

    // 2. 1602-09-16 (Monday): multi-day range `9月15日-18日` STILL matches day 16 and pairs
    //    with the synthetic weekly Monday market line!
    let stat_sep16 = Some(json!({
        "世界状态": {
            "当前时间": "1602-09-16",
            "历法": "fixture-utc"
        }
    }));
    seed_w2c_session_state(&mgr, &sess.id, &preset.id, 3, stat_sep16, None);
    mgr.update_world_inference(&sess.id, true)
        .expect("enable world inference for 1602-09-16");

    let trace_mon = mgr
        .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
        .await
        .expect("preview 1602-09-16");
    let diag_mon = trace_mon
        .world_inference_trace
        .as_ref()
        .expect("1602-09-16 diagnostic");
    assert!(
        diag_mon.adopted,
        "1602-09-16 (day 16 inside 15..=18) must STILL match festival + Monday market, diag={diag_mon:?}"
    );
    assert_eq!(diag_mon.kind, Some(WorldInferenceKind::Coincidence));
    assert!(
        diag_mon.cue_chars.unwrap_or(usize::MAX) <= WORLD_INFERENCE_MAX_CUE_CHARS,
        "1602-09-16 cue must be <= 120 chars, got {:?}",
        diag_mon.cue_chars
    );
    let cue_mon = diag_mon.cue_preview.as_deref().unwrap_or("");
    assert!(
        (cue_mon.contains("圣穗酿造节") || cue_mon.contains("酿造节"))
            && (cue_mon.contains("鲜蔬市集") || cue_mon.contains("河岸广场")),
        "1602-09-16 cue must pair festival + Monday market; got: {cue_mon}"
    );
    assert_no_secret_leak(diag_mon, &trace_mon.messages, "1602-09-16");

    // 3. 1602-09-19 (Thursday): day 19 is OUTSIDE `15..=18`, so festival does NOT match
    //    (even though weekly Thursday dock maintenance matches on Thursday)!
    let stat_sep19 = Some(json!({
        "世界状态": {
            "当前时间": "1602-09-19",
            "历法": "fixture-utc"
        }
    }));
    seed_w2c_session_state(&mgr, &sess.id, &preset.id, 3, stat_sep19, None);
    mgr.update_world_inference(&sess.id, true)
        .expect("enable world inference for 1602-09-19");

    let trace_thu = mgr
        .preview_prompt(&sess.id, query, &config, local_e5, &repo)
        .await
        .expect("preview 1602-09-19");
    let diag_thu = trace_thu
        .world_inference_trace
        .as_ref()
        .expect("1602-09-19 diagnostic");
    assert!(
        !diag_thu.adopted,
        "1602-09-19 (day 19 outside 15..=18) must NOT match festival, diag={diag_thu:?}"
    );
    assert!(
        trace_thu
            .messages
            .iter()
            .all(|m| !m.content.contains("[场景公共见闻]")),
        "1602-09-19 must not inject any coincidence cue"
    );
    assert_no_secret_leak(diag_thu, &trace_thu.messages, "1602-09-19");
}

#[tokio::test]
async fn w2d_same_day_distinct_events_both_extracted_and_paired_while_duplicates_deduped() {
    let ws = TempWorkspaceGuard::new("w2d_same_day_distinct_dedup");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let config = RuntimeConfig::default();

    let mut preset = default_direct_narrative_preset();
    preset.id = "preset_w2d_same_day".into();
    preset.name = "W2d Same-Day Dedup Preset".into();
    preset.sampling.context_budget_tokens = Some(4_096);
    preset.sampling.max_tokens = Some(256);
    let preset = mgr.save_preset(preset).expect("save w2d same-day preset");

    let lore_content = [
        "# 圣穗镇秋季公共通告",
        "- 每年9月15日举行开学仪式",
        "- 每年9月15日实施全城交通管制",
        "- 每年9月15日举行开学仪式",
    ]
    .join("\n");
    let entry = make_synth_lore(
        "lore_w2d_same_day_notice",
        "秋季公共通告",
        &["圣穗", "开学", "交通"],
        &lore_content,
    );
    let card = mgr
        .save_authored_card(
            make_synth_w2c_card("card_w2d_same_day", "镇务公告员", vec![entry]),
            None,
        )
        .expect("save w2d same-day card");

    let sess = mgr
        .create_session(&card.id, Some("W2d Same-Day Distinct Events"), None)
        .expect("create w2d same-day session");
    disable_background_sidecars(&mgr, &sess.id);

    let clock_stat = Some(json!({
        "世界状态": {
            "当前时间": "1602-09-15",
            "历法": "fixture-utc"
        }
    }));
    seed_w2c_session_state(&mgr, &sess.id, &preset.id, 3, clock_stat, None);
    mgr.update_world_inference(&sess.id, true)
        .expect("enable world inference");

    let query = "今天早上圣穗镇主街和学堂附近有什么公共安排？";
    let trace = mgr
        .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
        .await
        .expect("preview same-day distinct events");
    let diag = trace
        .world_inference_trace
        .as_ref()
        .expect("same-day diagnostic present");

    assert_eq!(diag.clock_status.as_deref(), Some("structured"));
    assert_eq!(
        diag.extracted_lore_facts, 2,
        "2 distinct same-day events + 1 duplicate copy MUST yield exactly 2 extracted_lore_facts (not 1 and not 3), diag={diag:?}"
    );
    assert!(
        diag.adopted,
        "same-day distinct events must pair cleanly, diag={diag:?}"
    );
    assert_eq!(diag.kind, Some(WorldInferenceKind::Coincidence));
    assert!(
        diag.cue_chars.unwrap_or(usize::MAX) <= WORLD_INFERENCE_MAX_CUE_CHARS,
        "cue must be <= 120 chars, got {:?}",
        diag.cue_chars
    );
    let cue = diag.cue_preview.as_deref().unwrap_or("");
    assert!(
        cue.contains("开学仪式") && cue.contains("全城交通管制"),
        "public cue must pair BOTH 开学仪式 and 全城交通管制; got: {cue}"
    );
    let cue_msg = trace
        .messages
        .iter()
        .find(|m| m.content.contains("[场景公共见闻]"))
        .expect("same-day distinct events must inject @D2 public cue");
    assert!(
        cue_msg.content.contains("开学仪式") && cue_msg.content.contains("全城交通管制"),
        "@D2 cue message must mention both 开学仪式 and 全城交通管制: {}",
        cue_msg.content
    );

    // Counterfactual duplicate-only control: two identical lines alone MUST dedup to 1 fact and NOT self-pair!
    let dup_only_entry = make_synth_lore(
        "lore_w2d_same_day_notice",
        "秋季公共通告",
        &["圣穗", "开学"],
        "# 圣穗镇秋季公共通告\n- 每年9月15日举行开学仪式\n- 每年9月15日举行开学仪式",
    );
    mgr.save_authored_card(
        make_synth_w2c_card("card_w2d_same_day", "镇务公告员", vec![dup_only_entry]),
        None,
    )
    .expect("save duplicate-only card");

    let trace_dup = mgr
        .preview_prompt(&sess.id, query, &config, local_e5, &repo)
        .await
        .expect("preview duplicate-only control");
    let diag_dup = trace_dup
        .world_inference_trace
        .as_ref()
        .expect("duplicate-only diagnostic present");
    assert_eq!(
        diag_dup.extracted_lore_facts, 1,
        "duplicate copies of the same event must dedup to 1 extracted fact, diag={diag_dup:?}"
    );
    assert!(
        !diag_dup.adopted,
        "duplicate copies of a single event must NOT self-pair, diag={diag_dup:?}"
    );
}

#[tokio::test]
async fn w2d_specific_year_one_off_event_matches_only_exact_year() {
    assert_eq!(
        gregorian_weekday(1602, 9, 15),
        Some(0),
        "1602-09-15 must be Sunday"
    );
    assert_eq!(
        gregorian_weekday(1613, 9, 15),
        Some(0),
        "1613-09-15 must also be Sunday (proves exact-year gate even when Sunday service matches)"
    );

    let ws = TempWorkspaceGuard::new("w2d_specific_year_one_off");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let config = RuntimeConfig::default();

    let mut preset = default_direct_narrative_preset();
    preset.id = "preset_w2d_year".into();
    preset.name = "W2d Specific Year Preset".into();
    preset.sampling.context_budget_tokens = Some(4_096);
    preset.sampling.max_tokens = Some(256);
    let preset = mgr.save_preset(preset).expect("save w2d year preset");

    let lore_content = [
        "# 城邦纪事与教区周例",
        "- 1602年9月15日：城邦签署临时停战条约",
        "- 每周日：礼拜堂上午举行公开礼拜",
    ]
    .join("\n");
    let entry = make_synth_lore(
        "lore_w2d_treaty_chronicle",
        "城邦纪事与教区周例",
        &["城邦", "停战", "礼拜堂"],
        &lore_content,
    );
    let card = mgr
        .save_authored_card(
            make_synth_w2c_card("card_w2d_year", "城邦记事官", vec![entry]),
            None,
        )
        .expect("save w2d year card");

    let sess = mgr
        .create_session(&card.id, Some("W2d Specific Year One-Off"), None)
        .expect("create w2d year session");
    disable_background_sidecars(&mgr, &sess.id);

    let query = "今天城邦广场与礼拜堂一带有什么公开日程？";

    // 1. Exact matching year `1602-09-15` (Sunday): pairs 1602 treaty + Sunday service!
    let stat_1602 = Some(json!({
        "世界状态": {
            "当前时间": "1602-09-15",
            "历法": "fixture-utc"
        }
    }));
    seed_w2c_session_state(&mgr, &sess.id, &preset.id, 3, stat_1602, None);
    mgr.update_world_inference(&sess.id, true)
        .expect("enable world inference for 1602-09-15");

    let trace_1602 = mgr
        .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
        .await
        .expect("preview 1602-09-15");
    let diag_1602 = trace_1602
        .world_inference_trace
        .as_ref()
        .expect("1602-09-15 diagnostic");
    assert!(
        diag_1602.adopted,
        "1602-09-15 must adopt 1602 treaty + Sunday service, diag={diag_1602:?}"
    );
    assert_eq!(diag_1602.kind, Some(WorldInferenceKind::Coincidence));
    let cue_1602 = diag_1602.cue_preview.as_deref().unwrap_or("");
    assert!(
        cue_1602.contains("停战条约") && (cue_1602.contains("礼拜堂") || cue_1602.contains("礼拜")),
        "1602-09-15 cue must pair 1602 treaty + Sunday service; got: {cue_1602}"
    );
    assert!(
        trace_1602
            .messages
            .iter()
            .any(|m| m.content.contains("[场景公共见闻]") && m.content.contains("停战条约")),
        "1602-09-15 must inject @D2 cue mentioning the 1602 treaty"
    );

    // 2. Non-matching years `1603-09-15`, `1608-09-15`, and `1613-09-15` (which is also a Sunday!):
    //    the 1602 one-off treaty MUST NOT fire (`adopted == false`).
    for other_date in ["1603-09-15", "1608-09-15", "1613-09-15"] {
        let stat_other = Some(json!({
            "世界状态": {
                "当前时间": other_date,
                "历法": "fixture-utc"
            }
        }));
        seed_w2c_session_state(&mgr, &sess.id, &preset.id, 3, stat_other, None);
        mgr.update_world_inference(&sess.id, true)
            .expect("enable world inference for non-matching year");

        let trace_other = mgr
            .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
            .await
            .expect("preview non-matching year");
        let diag_other = trace_other
            .world_inference_trace
            .as_ref()
            .expect("non-matching year diagnostic");
        assert!(
            !diag_other.adopted,
            "{other_date} MUST NOT fire 1602 one-off event, diag={diag_other:?}"
        );
        assert!(
            trace_other
                .messages
                .iter()
                .all(|m| !m.content.contains("[场景公共见闻]")),
            "{other_date} must not inject any world inference cue"
        );
    }
}
