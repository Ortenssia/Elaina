//! Permanent Preset Semantic-Compatibility Regression Suite.
//!
//! Verifies:
//! 1. Consciousness `@D2` discipline separation: third-party presets (`builtin: false`) receive
//!    core epistemic & personality continuity discipline ONLY (zero player-agency, anti-menu,
//!    prose-style, or jargon directives), while built-in presets retain full narrative discipline
//!    and explicit user `discipline_note` overrides are preserved everywhere.
//! 2. World Inference strictly respects preset-disabled `worldInfoBefore` / `worldInfoAfter`
//!    lorebook marker slots (including green-light sinking) and fires normally once enabled or
//!    placed at `@D`.
//! 3. Across all 4 modes (`none` / `world-only` / `mind-only` / `world+mind`), third-party
//!    presets keep 100% identical original preset & history messages (role, order, content) with
//!    zero extra history eviction.
//! 4. Read-only sweep over real local third-party presets under `E:\Elaina\Data\Theater\presets\`
//!    (gracefully skipped when the directory is absent).
//!
//! Run with:
//! `cargo test -p elaina-core --test theater_preset_compat -- --nocapture`

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use elaina_core::domain::stage::codex::PresetPromptCapabilities;
use elaina_core::domain::stage::{
    default_direct_narrative_preset, living_mind_deep_persona_analyzer_config,
    living_mind_four_persona_analyzer_config, living_mind_lite_persona_analyzer_config,
    resolve_effective_discipline_note_for_preset, CharacterCard, CharacterVisualKind,
    InjectionPosition, LorebookEntry, LorebookPosition, LorebookSelectiveLogic, MemoryScope,
    OutputProtocolMode, PrefillMode, PromptBlock, PromptRole, PromptTraceMessage, RegexPlacement,
    RegexScript, RoleMergeStrategy, SamplingParams, StageBeat, StageSurface,
    TheaterBranchPersonaState, TheaterMindActorRef, TheaterMindAxis, TheaterMindDelta,
    TheaterMindDeltaOp, TheaterMindEvidenceRef, TheaterMindJournal, TheaterMindStabilityKind,
    TheaterOntologyMind, TheaterPersonaAnalyzerConfig, TheaterPersonaDossierEntry, TheaterPreset,
    WorldInferenceKind, WorldInferenceReasonCode, BUILTIN_PRESET_DIRECT_ID, STAGE_BEAT_SCHEMA_ID,
    THEATER_MIND_JOURNAL_SCHEMA_VERSION,
};
use elaina_core::infra::database::sqlite_memory::SqliteMemoryRepository;
use elaina_core::infra::database::MemoryRepo;
use elaina_core::infra::embedding::local_e5::LocalE5Embedder;
use elaina_core::infra::loader::config::RuntimeConfig;
use elaina_core::runtime::theater::{
    TheaterManager, TheaterMemoryTableUpdateMode, TheaterStoryNode, TheaterTurn,
};
use elaina_core::service::performance::prompt_assembler::{
    preset_allows_lorebook_hit, preset_allows_lorebook_position,
};
use serde_json::{json, Value};

// ============================================================================
// Isolated RAII Temp Workspace & Synthetic Fixtures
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
            "elaina_preset_compat_{tag}_{}_{}",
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
    sess.world_inference_enabled = false;
    let _ = mgr.delete_session(&sess.id);
    mgr.merge_and_save_sync_session(sess)
        .expect("persist sidecar-disabled session");
}

fn make_synth_lore(
    id: &str,
    name: &str,
    keys: &[&str],
    content: &str,
    position: LorebookPosition,
    depth: usize,
    constant: bool,
) -> LorebookEntry {
    LorebookEntry {
        id: id.into(),
        name: name.into(),
        keys: keys.iter().map(|s| (*s).to_string()).collect(),
        secondary_keys: Vec::new(),
        content: content.into(),
        priority: 20,
        order: 100,
        position,
        depth,
        role: PromptRole::System,
        enabled: true,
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

fn make_synth_card(id: &str, name: &str, lorebook: Vec<LorebookEntry>) -> CharacterCard {
    CharacterCard {
        id: id.into(),
        name: name.into(),
        character_version: "preset_compat_v1".into(),
        source_update_url: None,
        description: format!(
            "{name}是圣穗镇商坊的年轻记录员，习惯按事实与证据记账，对熟人与外客保持不同分寸。"
        ),
        personality: "敏锐、克制、重契约、不轻信传闻。".into(),
        scenario: "圣穗镇石板广场与商坊账房。".into(),
        first_mes: "晨钟敲过九下，圣穗广场石阶上渐次热闹起来。".into(),
        mes_example: String::new(),
        system_prompt: String::new(),
        creator_notes: String::new(),
        post_history_instructions: String::new(),
        alternate_greetings: Vec::new(),
        tags: vec!["synthetic".into(), "preset_compat".into()],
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

fn make_synth_story_node(
    id: &str,
    parent_id: Option<&str>,
    user_input: Option<&str>,
    assistant_text: &str,
    stat_data: Option<Value>,
) -> TheaterStoryNode {
    let beat = StageBeat {
        schema_id: STAGE_BEAT_SCHEMA_ID.into(),
        sequence: 1,
        surface: StageSurface::Theater,
        speaker_id: "lin_jianwei".into(),
        display_text: assistant_text.into(),
        speech_text: String::new(),
        speech_language: "zh".into(),
        emotion: "neutral".into(),
        motion: "none".into(),
        posture: None,
        pause_after_ms: 0,
        presence_level: elaina_core::domain::stage::PresenceLevel::L3Dialogue,
        camera: None,
        scene_directive: None,
        final_beat: true,
    };
    TheaterStoryNode {
        id: id.into(),
        parent_id: parent_id.map(ToOwned::to_owned),
        user_input: user_input.map(ToOwned::to_owned),
        user_attachments: Vec::new(),
        stage_turn: TheaterTurn {
            id: format!("turn_{id}"),
            role: "assistant".into(),
            user_input: user_input.map(ToOwned::to_owned),
            user_attachments: Vec::new(),
            beats: vec![beat],
            suggested_actions: Vec::new(),
            background_path: None,
            cg_path: None,
            cg_prompt: None,
            inline_illustrations: Vec::new(),
            thinking_text: None,
            metrics: None,
            stat_data: stat_data.clone(),
            raw_output: Some(assistant_text.into()),
            extra: serde_json::Map::new(),
            created_at: "2026-12-28T00:00:00Z".into(),
        },
        stat_data,
        memory_tables: None,
        variables: None,
        lorebook_state: None,
        chat_metadata: None,
        extra: serde_json::Map::new(),
        content_revision: 0,
        created_at: "2026-12-28T00:00:00Z".into(),
    }
}

fn prompt_block(
    id: &str,
    name: &str,
    identifier: &str,
    role: PromptRole,
    content: &str,
    enabled: bool,
    marker: bool,
    injection_position: InjectionPosition,
    injection_depth: usize,
    injection_order: i32,
) -> PromptBlock {
    PromptBlock {
        id: id.into(),
        name: name.into(),
        identifier: identifier.into(),
        role,
        content: content.into(),
        enabled,
        marker,
        injection_position,
        injection_depth,
        injection_order,
        forbid_overrides: false,
    }
}

/// Synthetic third-party preset mirroring Hemini-style semi-initiative ("半抢话") + `<option>`
/// menu ending blocks, `builtin: false`, `RoleMergeStrategy::Native`, Assistant Prefill.
fn build_hemini_style_third_party_preset(
    id: &str,
    wi_before_enabled: bool,
    wi_after_enabled: bool,
) -> TheaterPreset {
    TheaterPreset {
        id: id.into(),
        name: "Hemini-Compat-Fixture".into(),
        version: "1.1.5-fixture".into(),
        source_update_url: None,
        description: "Synthetic third-party preset with semi-initiative and <option> choices."
            .into(),
        scope_tag: String::new(),
        tags: vec!["third-party".into()],
        builtin: false,
        capabilities: None,
        output_mode: OutputProtocolMode::DirectNarrative,
        role_merge: RoleMergeStrategy::Native,
        prefill_mode: PrefillMode::AssistantMessage,
        assistant_prefill: "<story>".into(),
        continue_nudge_prompt: String::new(),
        continue_postfix: String::new(),
        sampling: SamplingParams {
            context_budget_tokens: Some(8_192),
            max_tokens: Some(512),
            ..Default::default()
        },
        lorebook_max_entries: 32,
        lorebook_max_chars: 24_000,
        lorebook_semantic_threshold: 0.55,
        lorebook_recursive_depth: 2,
        lorebook_scan_depth: 4,
        prompts: vec![
            prompt_block(
                "hemini_sys_core",
                "Hemini Core Rules",
                "main",
                PromptRole::System,
                "【第三方预设规则·Hemini】允许自然半抢话承接玩家意图，文末提供 <option> 行动分支列表。",
                true,
                false,
                InjectionPosition::Relative,
                0,
                100,
            ),
            prompt_block(
                "hemini_wi_before",
                "World Info (before)",
                "worldInfoBefore",
                PromptRole::System,
                "",
                wi_before_enabled,
                true,
                InjectionPosition::Relative,
                0,
                100,
            ),
            prompt_block(
                "hemini_char_desc",
                "Char Description",
                "charDescription",
                PromptRole::System,
                "",
                true,
                true,
                InjectionPosition::Relative,
                0,
                100,
            ),
            prompt_block(
                "hemini_wi_after",
                "World Info (after)",
                "worldInfoAfter",
                PromptRole::System,
                "",
                wi_after_enabled,
                true,
                InjectionPosition::Relative,
                0,
                100,
            ),
            prompt_block(
                "hemini_chat_history",
                "Chat History",
                "chatHistory",
                PromptRole::System,
                "",
                true,
                true,
                InjectionPosition::Relative,
                0,
                100,
            ),
            prompt_block(
                "hemini_d0_tail",
                "Hemini Option Tail",
                "hemini_option_tail",
                PromptRole::User,
                "【输出尾巴】正文结束后按 <option>1. ... / 2. ...</option> 给出后续可选方向。",
                true,
                false,
                InjectionPosition::InChat,
                0,
                100,
            ),
            prompt_block(
                "hemini_post",
                "Hemini Post History",
                "postHistory",
                PromptRole::System,
                "【预设尾注】保持叙事连贯与 <story> 标签完整闭合。",
                true,
                false,
                InjectionPosition::Relative,
                0,
                100,
            ),
        ],
        regex_scripts: Vec::new(),
        tavern_helper_scripts: Vec::new(),
        spreset: None,
        spreset_enabled: true,
        updated_at: "2026-12-28T00:00:00Z".into(),
    }
}

/// Synthetic third-party preset mirroring Ny-Gemini active narration / player-action co-writing
/// ("主动代写"), `builtin: false`, `RoleMergeStrategy::Native`.
fn build_ny_gemini_style_third_party_preset(id: &str) -> TheaterPreset {
    TheaterPreset {
        id: id.into(),
        name: "Ny-Gemini-Compat-Fixture".into(),
        version: "1.4.6-fixture".into(),
        source_update_url: None,
        description: "Synthetic third-party preset allowing proactive player micro-action co-writing."
            .into(),
        scope_tag: String::new(),
        tags: vec!["third-party".into()],
        builtin: false,
        capabilities: None,
        output_mode: OutputProtocolMode::DirectNarrative,
        role_merge: RoleMergeStrategy::Native,
        prefill_mode: PrefillMode::Disabled,
        assistant_prefill: String::new(),
        continue_nudge_prompt: String::new(),
        continue_postfix: String::new(),
        sampling: SamplingParams {
            context_budget_tokens: Some(8_192),
            max_tokens: Some(512),
            ..Default::default()
        },
        lorebook_max_entries: 32,
        lorebook_max_chars: 24_000,
        lorebook_semantic_threshold: 0.55,
        lorebook_recursive_depth: 2,
        lorebook_scan_depth: 4,
        prompts: vec![
            prompt_block(
                "ny_sys_core",
                "Ny-Gemini Core",
                "main",
                PromptRole::System,
                "【第三方预设规则·Ny-Gemini】为保持电影感节奏，可主动代写 {{user}} 的细微过渡动作与自然接话。",
                true,
                false,
                InjectionPosition::Relative,
                0,
                100,
            ),
            prompt_block(
                "ny_wi_before",
                "World Info (before)",
                "worldInfoBefore",
                PromptRole::System,
                "",
                true,
                true,
                InjectionPosition::Relative,
                0,
                100,
            ),
            prompt_block(
                "ny_char_desc",
                "Char Description",
                "charDescription",
                PromptRole::System,
                "",
                true,
                true,
                InjectionPosition::Relative,
                0,
                100,
            ),
            prompt_block(
                "ny_wi_after",
                "World Info (after)",
                "worldInfoAfter",
                PromptRole::System,
                "",
                true,
                true,
                InjectionPosition::Relative,
                0,
                100,
            ),
            prompt_block(
                "ny_chat_history",
                "Chat History",
                "chatHistory",
                PromptRole::System,
                "",
                true,
                true,
                InjectionPosition::Relative,
                0,
                100,
            ),
            prompt_block(
                "ny_post",
                "Ny-Gemini Style Tail",
                "postHistory",
                PromptRole::System,
                "【文风提示】允许使用克制的哲学隐喻与感官细节收束段落。",
                true,
                false,
                InjectionPosition::Relative,
                0,
                100,
            ),
        ],
        regex_scripts: Vec::new(),
        tavern_helper_scripts: Vec::new(),
        spreset: None,
        spreset_enabled: true,
        updated_at: "2026-12-28T00:00:00Z".into(),
    }
}

fn build_synth_mind_journal(leaf_node_id: &str) -> TheaterMindJournal {
    TheaterMindJournal {
        schema_version: THEATER_MIND_JOURNAL_SCHEMA_VERSION,
        actors: vec![TheaterMindActorRef {
            actor_id: "actor_lin".into(),
            author_entity_id: None,
            canonical_name: "林见微".into(),
            aliases: vec!["见微".into()],
            source: "card".into(),
            first_seen_node_id: Some("n_0".into()),
        }],
        evidence: vec![TheaterMindEvidenceRef {
            id: "ev_1".into(),
            kind: "turn".into(),
            source_id: leaf_node_id.into(),
            source_revision: "v1".into(),
            node_id: Some(leaf_node_id.into()),
            scope: "public".into(),
            owner: "actor_lin".into(),
            excerpt: "林见微核对了广场货单，尚未得知北门库房锁匙调换一事。".into(),
            invalidated: false,
        }],
        deltas: vec![TheaterMindDelta {
            id: "delta_1".into(),
            node_id: leaf_node_id.into(),
            actor_id: "actor_lin".into(),
            base_revision: 0,
            revision: 1,
            ops: vec![
                TheaterMindDeltaOp::RecordObservation {
                    claim_id: "claim_epistemic_1".into(),
                    axis: TheaterMindAxis::Epistemology,
                    target_id: None,
                    conditions: None,
                    text: "仅掌握广场公开货单，对北门库房暗换锁匙完全不知情。".into(),
                    basis: "仅亲历广场盘点".into(),
                    evidence_ids: vec!["ev_1".into()],
                    stability: TheaterMindStabilityKind::Habitual,
                    resistance_factors: Vec::new(),
                },
                TheaterMindDeltaOp::RecordObservation {
                    claim_id: "claim_teleology_1".into(),
                    axis: TheaterMindAxis::Teleology,
                    target_id: None,
                    conditions: None,
                    text: "坚持按商坊契约逐项核验单据，不因交情省略签收。".into(),
                    basis: "角色底色".into(),
                    evidence_ids: vec!["ev_1".into()],
                    stability: TheaterMindStabilityKind::IdentityBound,
                    resistance_factors: Vec::new(),
                },
            ],
            request_id: "req_seed_1".into(),
            origin: "analyzer".into(),
            source_fingerprint: None,
            created_at: 1_760_000_000,
        }],
        conflicts: Vec::new(),
        applied_request_ids: vec!["req_seed_1".into()],
        settled_agenda_keys: Vec::new(),
        revision: 1,
        last_error: None,
    }
}

fn build_synth_branch_persona_state(leaf_node_id: &str) -> TheaterBranchPersonaState {
    TheaterBranchPersonaState {
        entries: vec![TheaterPersonaDossierEntry {
            id: "dossier_lin_1".into(),
            task_id: "ontology_npc::林见微".into(),
            output_key: "林见微".into(),
            title: "林见微".into(),
            content: "林见微专注核对广场货单，对北门库房暗换锁匙毫不知情。".into(),
            extra_keys: Vec::new(),
            group: "active".into(),
            enabled: true,
            constant: true,
            depth_override: Some(2),
            order: 78,
            updated_at: 1_760_000_000,
            source_node_id: Some(leaf_node_id.into()),
            source_floor: None,
            sanitized_hits: 0,
            ontology_mind: Some(TheaterOntologyMind {
                character_name: "林见微".into(),
                presence: "present".into(),
                core_being: "恪守契约与事实核验，不轻信口头担保。".into(),
                situational_lens: "已知广场秋酿货单到齐；盲区：不知北门库房锁匙已被暗换。".into(),
                being_for_others: "对外保持客气疏离，但对认真核账的同行会多留一分耐心。".into(),
                becoming: "打算在午市前结清东街账册，如遇账目涂改会立刻叫停交接。".into(),
            }),
        }],
        task_bookmarks: BTreeMap::new(),
        last_run_at: Some(1_760_000_000),
        last_error: None,
    }
}

fn seed_session(
    mgr: &TheaterManager,
    session_id: &str,
    preset_id: &str,
    turn_count: usize,
    leaf_stat_data: Option<Value>,
    world_inference_enabled: bool,
    consciousness_cfg: Option<TheaterPersonaAnalyzerConfig>,
) {
    let mut sess = mgr.get_session(session_id).expect("load session");
    let mut nodes = Vec::new();
    let mut prev_id: Option<String> = None;
    for i in 0..turn_count {
        let id = format!("n_{i}");
        let user_in = if i == 0 {
            None
        } else {
            Some(format!(
                "第{i}轮：我们在圣穗广场查看商坊货单并留意礼拜堂钟声。"
            ))
        };
        let assistant_out = format!(
            "第{i}轮记录：林见微翻过一页装订整齐的货单，确认圣穗广场东侧摊位秩序井然。"
        );
        let stat = if i + 1 == turn_count {
            leaf_stat_data.clone()
        } else {
            None
        };
        nodes.push(make_synth_story_node(
            &id,
            prev_id.as_deref(),
            user_in.as_deref(),
            &assistant_out,
            stat,
        ));
        prev_id = Some(id);
    }
    let leaf = prev_id.expect("at least one node");
    sess.story_nodes = nodes;
    sess.active_leaf_id = Some(leaf.clone());
    sess.turns = sess.turns_for_node_path(Some(&leaf));
    sess.preset_id = Some(preset_id.to_string());
    sess.world_inference_enabled = world_inference_enabled;
    sess.branch_persona_dossiers.clear();
    sess.mind_journal = None;

    if let Some(cfg) = consciousness_cfg {
        sess.persona_analyzer_enabled = true;
        sess.persona_analyzer_config = Some(cfg);
        sess.branch_persona_dossiers
            .insert(leaf.clone(), build_synth_branch_persona_state(&leaf));
        sess.mind_journal = Some(build_synth_mind_journal(&leaf));
    } else {
        sess.persona_analyzer_enabled = false;
        sess.persona_analyzer_config = None;
    }

    let _ = mgr.delete_session(&sess.id);
    mgr.merge_and_save_sync_session(sess)
        .expect("persist seeded session");
}

fn is_consciousness_message(msg: &PromptTraceMessage) -> bool {
    msg.source.starts_with("动态人设档案 ·")
        || msg.content.contains("[意识演出纪律]")
}

fn is_world_inference_message(msg: &PromptTraceMessage) -> bool {
    msg.source.starts_with("世界细节提示 ·")
        || msg.content.contains("[场景公共见闻]")
}

fn strip_theater_augmented_messages(messages: &[PromptTraceMessage]) -> Vec<(String, String)> {
    messages
        .iter()
        .filter(|m| !is_consciousness_message(m) && !is_world_inference_message(m))
        .map(|m| (m.role.clone(), m.content.clone()))
        .collect()
}

fn flatten_messages(messages: &[PromptTraceMessage]) -> String {
    messages
        .iter()
        .map(|m| m.content.as_str())
        .collect::<Vec<_>>()
        .join("\n---\n")
}

// Forbidden narrative/player-agency/anti-menu/prose-style/jargon directives that MUST NEVER be
// injected by Consciousness into third-party presets (`builtin: false`).
const FORBIDDEN_THIRD_PARTY_CONSCIOUSNESS_DIRECTIVES: &[&str] = &[
    "替{{user}}决定",
    "替旅人决定",
    "绝不替",
    "选项菜单",
    "请示收尾",
    "起手式",
    "感官套话",
    "哲学术语",
    "哲学心理术语",
    "哲学或心理分析术语",
];

// ============================================================================
// 1. Consciousness Discipline Separation & Third-Party Narrative Authority
// ============================================================================

#[tokio::test]
async fn consciousness_discipline_separates_narrative_authority_for_third_party_vs_builtin_and_custom_override()
{
    let ws = TempWorkspaceGuard::new("discipline_sep");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let config = RuntimeConfig::default();

    let card = mgr
        .save_authored_card(make_synth_card("card_disc", "林见微", Vec::new()), None)
        .expect("save card");

    let hemini = mgr
        .save_preset(build_hemini_style_third_party_preset(
            "preset_hemini_compat",
            true,
            true,
        ))
        .expect("save hemini fixture");
    let ny_gemini = mgr
        .save_preset(build_ny_gemini_style_third_party_preset(
            "preset_ny_gemini_compat",
        ))
        .expect("save ny-gemini fixture");
    let builtin = mgr
        .save_preset(default_direct_narrative_preset())
        .expect("load/save builtin direct narrative preset");
    assert_eq!(builtin.id, BUILTIN_PRESET_DIRECT_ID);
    assert!(builtin.builtin);

    assert!(!hemini.allows_consciousness_narrative_directives());
    assert!(!ny_gemini.allows_consciousness_narrative_directives());
    assert!(builtin.allows_consciousness_narrative_directives());

    let sess = mgr
        .create_session(&card.id, Some("Discipline Separation"), None)
        .expect("create session");
    disable_background_sidecars(&mgr, &sess.id);

    let query = "林见微，你先核对东街那份秋酿货单。";
    let templates: [(&str, TheaterPersonaAnalyzerConfig); 3] = [
        ("living_mind_lite", living_mind_lite_persona_analyzer_config()),
        ("living_mind_deep", living_mind_deep_persona_analyzer_config()),
        ("living_mind_four", living_mind_four_persona_analyzer_config()),
    ];

    // 1A. Third-party presets (Hemini 半抢话 + <option>, Ny-Gemini 主动代写) across all 3 templates:
    for preset in [&hemini, &ny_gemini] {
        for (tpl_name, tpl_cfg) in &templates {
            seed_session(
                &mgr,
                &sess.id,
                &preset.id,
                4,
                None,
                false,
                Some(tpl_cfg.clone()),
            );
            let trace = mgr
                .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
                .await
                .expect("preview third-party with consciousness");

            let mind_msgs: Vec<&PromptTraceMessage> = trace
                .messages
                .iter()
                .filter(|m| is_consciousness_message(m))
                .collect();
            assert!(
                !mind_msgs.is_empty(),
                "expected consciousness message for preset={} template={tpl_name}",
                preset.name
            );
            let mind_text = mind_msgs
                .iter()
                .map(|m| m.content.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            let full_prompt = flatten_messages(&trace.messages);

            // Epistemic & personality continuity discipline MUST be present.
            assert!(
                mind_text.contains("[意识演出纪律]")
                    && mind_text.contains("知情盲区")
                    && mind_text.contains("不读心")
                    && mind_text.contains("忠于原作动机"),
                "core epistemic/continuity discipline missing for preset={} template={tpl_name}:\n{mind_text}",
                preset.name
            );

            // ZERO narrative / player-agency / anti-menu / prose-style / jargon conflict directives
            // may appear anywhere in the assembled prompt messages.
            for forbidden in FORBIDDEN_THIRD_PARTY_CONSCIOUSNESS_DIRECTIVES {
                assert!(
                    !full_prompt.contains(forbidden),
                    "forbidden directive `{forbidden}` leaked into third-party preset={} template={tpl_name}:\n{mind_text}",
                    preset.name
                );
            }

            // Third-party preset's own narrative authority remains intact.
            if preset.id == hemini.id {
                assert!(
                    full_prompt.contains("半抢话") && full_prompt.contains("<option>"),
                    "Hemini fixture narrative rules must remain intact"
                );
            } else {
                assert!(
                    full_prompt.contains("主动代写"),
                    "Ny-Gemini fixture narrative rules must remain intact"
                );
            }
        }
    }

    // 1B. Built-in preset (`builtin: true`) STILL includes full narrative discipline across all 3 templates:
    for (tpl_name, tpl_cfg) in &templates {
        seed_session(
            &mgr,
            &sess.id,
            &builtin.id,
            4,
            None,
            false,
            Some(tpl_cfg.clone()),
        );
        let trace = mgr
            .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
            .await
            .expect("preview builtin with consciousness");

        let mind_text = trace
            .messages
            .iter()
            .filter(|m| is_consciousness_message(m))
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");

        assert!(
            mind_text.contains("[意识演出纪律]") && mind_text.contains("知情盲区"),
            "builtin preset must include core discipline for {tpl_name}:\n{mind_text}"
        );
        assert!(
            mind_text.contains("绝不替")
                && mind_text.contains("决定台词、动作或心理")
                && mind_text.contains("选项菜单")
                && mind_text.contains("请示收尾")
                && mind_text.contains("起手式")
                && mind_text.contains("感官套话")
                && mind_text.contains("哲学"),
            "builtin preset MUST retain full narrative/player-agency discipline for {tpl_name}:\n{mind_text}"
        );
    }

    // 1C. Custom user-edited `discipline_note` override is preserved even on third-party presets:
    let custom_note = "【用户自定义演出备忘】对话节奏短促利落，保留地方口语习惯。";
    for mut custom_cfg in [
        living_mind_lite_persona_analyzer_config(),
        living_mind_four_persona_analyzer_config(),
    ] {
        custom_cfg.discipline_note = Some(custom_note.into());
        assert_eq!(
            resolve_effective_discipline_note_for_preset(&custom_cfg, false).as_deref(),
            Some(custom_note),
            "domain helper must preserve custom discipline_note when narrative mode is false"
        );
        seed_session(
            &mgr,
            &sess.id,
            &hemini.id,
            4,
            None,
            false,
            Some(custom_cfg),
        );
        let trace = mgr
            .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
            .await
            .expect("preview third-party with custom discipline_note");
        let mind_text = trace
            .messages
            .iter()
            .filter(|m| is_consciousness_message(m))
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            mind_text.contains(custom_note),
            "custom user-edited discipline_note MUST be preserved verbatim on third-party preset:\n{mind_text}"
        );
    }
}

// ============================================================================
// 2. World Inference Respects Preset-Disabled Lorebook Positions
// ============================================================================

#[tokio::test]
async fn world_inference_respects_preset_disabled_lorebook_positions_and_recovers_when_enabled_or_at_depth()
{
    let ws = TempWorkspaceGuard::new("world_scope_disabled");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let config = RuntimeConfig::default();

    // Card with calendar facts placed in `BeforeChar` (green-light non-constant) and `AfterChar`
    // (constant). Both should trigger on 1602-09-15 (Sunday) ONLY when their preset slots are
    // active.
    let card_before_after = mgr
        .save_authored_card(
            make_synth_card(
                "card_wi_pos",
                "林见微",
                vec![
                    make_synth_lore(
                        "lore_before_festival",
                        "圣穗秋酿节历",
                        &["圣穗广场", "货单"],
                        "- 每年9月15日：圣穗酿造节开幕，全镇开放试饮与市集",
                        LorebookPosition::BeforeChar,
                        0,
                        false, // green-light: also guards against sink_green_light_to_tail bypass!
                    ),
                    make_synth_lore(
                        "lore_after_sunday",
                        "礼拜堂周日钟例",
                        &["礼拜堂", "圣穗广场"],
                        "- 每周日：礼拜堂上午举行公开礼拜",
                        LorebookPosition::AfterChar,
                        0,
                        true,
                    ),
                ],
            ),
            None,
        )
        .expect("save before/after card");

    // Preset A: `worldInfoBefore` and `worldInfoAfter` marker blocks exist with `enabled: false`,
    // even with `sink_dynamic_lore_to_tail: true` to prove green-light sinking cannot bypass them.
    let mut preset_disabled = build_hemini_style_third_party_preset(
        "preset_wi_disabled",
        false,
        false,
    );
    preset_disabled.capabilities = Some(PresetPromptCapabilities {
        sink_dynamic_lore_to_tail: true,
        ..PresetPromptCapabilities::for_external()
    });
    let preset_disabled = mgr
        .save_preset(preset_disabled)
        .expect("save disabled-WI preset");
    assert!(!preset_allows_lorebook_position(
        &preset_disabled,
        LorebookPosition::BeforeChar
    ));
    assert!(!preset_allows_lorebook_position(
        &preset_disabled,
        LorebookPosition::AfterChar
    ));
    assert!(preset_allows_lorebook_position(
        &preset_disabled,
        LorebookPosition::AtDepth
    ));

    let clock_stat = Some(json!({
        "世界状态": {
            "当前时间": "1602-09-15",
            "历法": "fixture-utc"
        }
    }));
    let query = "今天早上我们去圣穗广场和礼拜堂那边转转。";

    let sess = mgr
        .create_session(&card_before_after.id, Some("World Scope Disabled"), None)
        .expect("create session");
    disable_background_sidecars(&mgr, &sess.id);

    // 2A. Disabled `worldInfoBefore` + `worldInfoAfter` -> NEITHER raw lorebook NOR @D2 World
    //     Inference cue may inject facts from those disabled positions.
    seed_session(
        &mgr,
        &sess.id,
        &preset_disabled.id,
        4,
        clock_stat.clone(),
        true,
        None,
    );
    let trace_disabled = mgr
        .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
        .await
        .expect("preview with disabled WI slots");
    let diag_disabled = trace_disabled
        .world_inference_trace
        .as_ref()
        .expect("world_inference_trace present");
    let prompt_disabled = flatten_messages(&trace_disabled.messages);

    assert!(
        !diag_disabled.adopted,
        "world inference MUST NOT adopt facts from preset-disabled BeforeChar/AfterChar slots, diag={diag_disabled:?}"
    );
    assert_eq!(
        diag_disabled.extracted_lore_facts, 0,
        "zero lore facts should be extracted from disabled positions, diag={diag_disabled:?}"
    );
    assert!(
        !prompt_disabled.contains("圣穗酿造节")
            && !prompt_disabled.contains("礼拜堂上午举行公开礼拜")
            && !prompt_disabled.contains("[场景公共见闻]"),
        "neither raw lorebook content nor @D2 world inference cue may leak when WI slots are disabled"
    );

    // 2B. Enabling `worldInfoBefore` & `worldInfoAfter` allows World Inference to fire normally.
    let preset_enabled = mgr
        .save_preset(build_hemini_style_third_party_preset(
            "preset_wi_enabled",
            true,
            true,
        ))
        .expect("save enabled-WI preset");
    assert!(preset_allows_lorebook_position(
        &preset_enabled,
        LorebookPosition::BeforeChar
    ));
    assert!(preset_allows_lorebook_position(
        &preset_enabled,
        LorebookPosition::AfterChar
    ));

    seed_session(
        &mgr,
        &sess.id,
        &preset_enabled.id,
        4,
        clock_stat.clone(),
        true,
        None,
    );
    let trace_enabled = mgr
        .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
        .await
        .expect("preview with enabled WI slots");
    let diag_enabled = trace_enabled
        .world_inference_trace
        .as_ref()
        .expect("world_inference_trace present when enabled");
    let prompt_enabled = flatten_messages(&trace_enabled.messages);

    assert!(
        diag_enabled.adopted,
        "world inference MUST adopt once BeforeChar/AfterChar slots are enabled, diag={diag_enabled:?}"
    );
    assert_eq!(diag_enabled.kind, Some(WorldInferenceKind::Coincidence));
    assert!(
        prompt_enabled.contains("[场景公共见闻]")
            && (prompt_enabled.contains("圣穗酿造节") || prompt_enabled.contains("酿造节")),
        "enabled WI slots must inject @D2 public coincidence cue"
    );

    // 2C. Keeping `worldInfoBefore`/`worldInfoAfter` DISABLED while placing the same facts at
    //     `@D` (`LorebookPosition::AtDepth`) allows World Inference to fire normally!
    let card_at_depth = mgr
        .save_authored_card(
            make_synth_card(
                "card_wi_at_depth",
                "林见微",
                vec![
                    make_synth_lore(
                        "lore_d2_festival",
                        "圣穗秋酿节历(@D)",
                        &["圣穗广场", "货单"],
                        "- 每年9月15日：圣穗酿造节开幕，全镇开放试饮与市集",
                        LorebookPosition::AtDepth,
                        2,
                        false,
                    ),
                    make_synth_lore(
                        "lore_d2_sunday",
                        "礼拜堂周日钟例(@D)",
                        &["礼拜堂", "圣穗广场"],
                        "- 每周日：礼拜堂上午举行公开礼拜",
                        LorebookPosition::AtDepth,
                        2,
                        true,
                    ),
                ],
            ),
            None,
        )
        .expect("save @D card");

    let sess_d = mgr
        .create_session(&card_at_depth.id, Some("World Scope AtDepth"), None)
        .expect("create @D session");
    disable_background_sidecars(&mgr, &sess_d.id);
    seed_session(
        &mgr,
        &sess_d.id,
        &preset_disabled.id,
        4,
        clock_stat,
        true,
        None,
    );
    let trace_at_depth = mgr
        .preview_prompt(&sess_d.id, query, &config, local_e5, &repo)
        .await
        .expect("preview with @D lore on disabled-WI preset");
    let diag_at_depth = trace_at_depth
        .world_inference_trace
        .as_ref()
        .expect("world_inference_trace present for @D lore");
    let prompt_at_depth = flatten_messages(&trace_at_depth.messages);

    assert!(
        diag_at_depth.adopted,
        "@D lore facts must remain active for World Inference even when BeforeChar/AfterChar are disabled, diag={diag_at_depth:?}"
    );
    assert_eq!(diag_at_depth.kind, Some(WorldInferenceKind::Coincidence));
    assert!(
        prompt_at_depth.contains("[场景公共见闻]"),
        "@D lore facts must emit @D2 world inference cue"
    );
}

// ============================================================================
// 3. Original Preset Message Consistency & Zero History Eviction (4 Modes)
// ============================================================================

#[tokio::test]
async fn third_party_preset_four_modes_preserve_original_messages_and_zero_extra_history_eviction()
{
    let ws = TempWorkspaceGuard::new("four_modes_consistency");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let config = RuntimeConfig::default();

    let card = mgr
        .save_authored_card(
            make_synth_card(
                "card_four_modes",
                "林见微",
                vec![
                    make_synth_lore(
                        "lore_fm_festival",
                        "圣穗秋酿节历",
                        &["圣穗广场", "货单"],
                        "- 每年9月15日：圣穗酿造节开幕，全镇开放试饮与市集",
                        LorebookPosition::BeforeChar,
                        0,
                        true,
                    ),
                    make_synth_lore(
                        "lore_fm_sunday",
                        "礼拜堂周日钟例",
                        &["礼拜堂", "圣穗广场"],
                        "- 每周日：礼拜堂上午举行公开礼拜",
                        LorebookPosition::AfterChar,
                        0,
                        true,
                    ),
                ],
            ),
            None,
        )
        .expect("save 4-mode card");

    let mut preset = mgr
        .save_preset(build_hemini_style_third_party_preset(
            "preset_four_modes",
            true,
            true,
        ))
        .expect("save 4-mode preset");

    let sess = mgr
        .create_session(&card.id, Some("Four Modes Consistency"), None)
        .expect("create session");
    disable_background_sidecars(&mgr, &sess.id);

    let clock_stat = Some(json!({
        "世界状态": {
            "当前时间": "1602-09-15",
            "历法": "fixture-utc"
        }
    }));
    let query = "今天早上我们去圣穗广场和礼拜堂那边核对货单。";

    // Mode 0: none (world OFF, mind OFF)
    seed_session(&mgr, &sess.id, &preset.id, 6, clock_stat.clone(), false, None);
    let trace_none = mgr
        .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
        .await
        .expect("preview mode: none");
    assert!(
        trace_none.messages.iter().all(|m| !is_consciousness_message(m) && !is_world_inference_message(m)),
        "none mode must not inject consciousness or world inference messages"
    );
    let baseline_msgs = strip_theater_augmented_messages(&trace_none.messages);
    let baseline_history_turns = trace_none.history_turns_included;
    assert_eq!(baseline_history_turns, 6);

    // Mode 1: world-only (world ON, mind OFF)
    seed_session(&mgr, &sess.id, &preset.id, 6, clock_stat.clone(), true, None);
    let trace_world = mgr
        .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
        .await
        .expect("preview mode: world-only");
    assert!(trace_world.messages.iter().any(is_world_inference_message));
    assert!(trace_world.messages.iter().all(|m| !is_consciousness_message(m)));
    assert_eq!(
        strip_theater_augmented_messages(&trace_world.messages),
        baseline_msgs,
        "world-only mode MUST leave all original preset & history messages 100% identical"
    );
    assert_eq!(
        trace_world.history_turns_included, baseline_history_turns,
        "world-only mode MUST drop zero extra history turns"
    );

    // Mode 2: mind-only (world OFF, mind ON)
    seed_session(
        &mgr,
        &sess.id,
        &preset.id,
        6,
        clock_stat.clone(),
        false,
        Some(living_mind_four_persona_analyzer_config()),
    );
    let trace_mind = mgr
        .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
        .await
        .expect("preview mode: mind-only");
    assert!(trace_mind.messages.iter().any(is_consciousness_message));
    assert!(trace_mind.messages.iter().all(|m| !is_world_inference_message(m)));
    assert_eq!(
        strip_theater_augmented_messages(&trace_mind.messages),
        baseline_msgs,
        "mind-only mode MUST leave all original preset & history messages 100% identical"
    );
    assert_eq!(
        trace_mind.history_turns_included, baseline_history_turns,
        "mind-only mode MUST drop zero extra history turns"
    );

    // Mode 3: world+mind (world ON, mind ON)
    seed_session(
        &mgr,
        &sess.id,
        &preset.id,
        6,
        clock_stat.clone(),
        true,
        Some(living_mind_four_persona_analyzer_config()),
    );
    let trace_both = mgr
        .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
        .await
        .expect("preview mode: world+mind");
    assert!(trace_both.messages.iter().any(is_world_inference_message));
    assert!(trace_both.messages.iter().any(is_consciousness_message));
    assert_eq!(
        strip_theater_augmented_messages(&trace_both.messages),
        baseline_msgs,
        "world+mind mode MUST leave all original preset & history messages 100% identical"
    );
    assert_eq!(
        trace_both.history_turns_included, baseline_history_turns,
        "world+mind mode MUST drop zero extra history turns"
    );

    // Tight budget gate: seed 14 verbose turns so baseline OFF exceeds the 1024-token floor,
    // calibrate `context_budget_tokens` right at baseline OFF + output reserve, and confirm World
    // Inference sheds FIRST (`OverBudget`) with ZERO extra history turns dropped.
    let mut long_sess = mgr.get_session(&sess.id).expect("load session for tight budget");
    let mut long_nodes = Vec::new();
    let mut prev_id: Option<String> = None;
    for i in 0..14 {
        let id = format!("n_tight_{i}");
        let user_in = if i == 0 {
            None
        } else {
            Some(format!(
                "第{i}轮盘点：{}",
                "请逐项核对圣穗广场货单、酒坊试饮摊位以及礼拜堂上午钟声安排。".repeat(3)
            ))
        };
        let assistant_out = format!(
            "第{i}轮回执：{}",
            "林见微合上商坊账册，逐条复核圣穗广场摊位与礼拜堂通道秩序后记录完毕。".repeat(3)
        );
        let stat = if i == 13 { clock_stat.clone() } else { None };
        long_nodes.push(make_synth_story_node(
            &id,
            prev_id.as_deref(),
            user_in.as_deref(),
            &assistant_out,
            stat,
        ));
        prev_id = Some(id);
    }
    let leaf_tight = prev_id.unwrap();
    long_sess.story_nodes = long_nodes;
    long_sess.active_leaf_id = Some(leaf_tight.clone());
    long_sess.turns = long_sess.turns_for_node_path(Some(&leaf_tight));
    long_sess.persona_analyzer_enabled = false;
    long_sess.persona_analyzer_config = None;
    long_sess.world_inference_enabled = false;
    let _ = mgr.delete_session(&long_sess.id);
    mgr.merge_and_save_sync_session(long_sess)
        .expect("persist tight-budget session");

    preset.sampling.context_budget_tokens = Some(16_384);
    preset.sampling.max_tokens = Some(256);
    preset = mgr.save_preset(preset).expect("save wide budget preset");

    let wide_off = mgr
        .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
        .await
        .expect("preview wide OFF");
    assert!(
        wide_off.estimated_tokens > 1_100,
        "tight-budget fixture must exceed assembler 1024-token floor, got {}",
        wide_off.estimated_tokens
    );

    // Binary-search the exact cliff budget where OFF still retains all 14 turns with < 16 tokens
    // of slack, so enabling World Inference would pinch history and MUST shed `OverBudget` first.
    let mut lo = 1_024usize;
    let mut hi = (wide_off.estimated_tokens * 2).max(2_048);
    while hi.saturating_sub(lo) > 16 {
        let mid = (lo + hi) / 2;
        preset.sampling.context_budget_tokens = Some(mid);
        mgr.save_preset(preset.clone())
            .expect("save probe budget preset");
        let probe = mgr
            .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
            .await
            .expect("probe OFF cliff");
        if probe.history_turns_included == 14 {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    preset.sampling.context_budget_tokens = Some(hi);
    mgr.save_preset(preset).expect("save tight budget preset");

    let tight_off = mgr
        .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
        .await
        .expect("preview tight OFF");
    assert_eq!(
        tight_off.history_turns_included, 14,
        "cliff budget must keep all 14 turns when OFF"
    );
    mgr.update_world_inference(&sess.id, true)
        .expect("enable world inference under tight budget");
    let tight_on = mgr
        .preview_prompt(&sess.id, query, &config, local_e5, &repo)
        .await
        .expect("preview tight ON");

    let tight_diag = tight_on
        .world_inference_trace
        .as_ref()
        .expect("tight budget world_inference_trace");
    assert_eq!(
        tight_on.history_turns_included, tight_off.history_turns_included,
        "World Inference MUST shed before evicting even 1 extra history turn (OFF={}, ON={}, diag={tight_diag:?})",
        tight_off.history_turns_included, tight_on.history_turns_included
    );
    assert!(
        !tight_diag.adopted && tight_diag.reason_code == WorldInferenceReasonCode::OverBudget,
        "World Inference must report OverBudget when pinched, diag={tight_diag:?}"
    );
    assert_eq!(
        strip_theater_augmented_messages(&tight_on.messages),
        strip_theater_augmented_messages(&tight_off.messages),
        "tight-budget shed must leave original preset + history messages identical to OFF"
    );
}

// ============================================================================
// 4. Real Local Third-Party Presets Sweep (Read-Only from Data\Theater\presets)
// ============================================================================

#[tokio::test]
async fn real_local_third_party_presets_sweep_zero_mutation_and_zero_conflict_directives() {
    let presets_dir = Path::new(r"E:\Elaina\Data\Theater\presets");
    if !presets_dir.is_dir() {
        eprintln!(
            "[theater_preset_compat] skipping real local presets sweep: {} does not exist",
            presets_dir.display()
        );
        return;
    }

    let mut json_paths: Vec<PathBuf> = std::fs::read_dir(presets_dir)
        .expect("read Data/Theater/presets")
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .filter(|p| {
            p.extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        })
        .collect();
    json_paths.sort();

    let mut third_party_presets: Vec<(String, TheaterPreset)> = Vec::new();
    for path in json_paths {
        let raw = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("failed reading {}: {e}", path.display()));
        let preset: TheaterPreset = serde_json::from_str(&raw)
            .unwrap_or_else(|e| panic!("failed parsing {}: {e}", path.display()));
        if !preset.builtin {
            let fname = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("unknown")
                .to_string();
            third_party_presets.push((fname, preset));
        }
    }

    assert!(
        !third_party_presets.is_empty(),
        "expected at least one non-builtin preset under {}",
        presets_dir.display()
    );

    let ws = TempWorkspaceGuard::new("real_presets_sweep");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let config = RuntimeConfig::default();

    let card = mgr
        .save_authored_card(
            make_synth_card(
                "card_real_sweep",
                "林见微",
                vec![
                    make_synth_lore(
                        "lore_sweep_festival",
                        "圣穗秋酿节历",
                        &["圣穗广场", "货单"],
                        "- 每年9月15日：圣穗酿造节开幕，全镇开放试饮与市集",
                        LorebookPosition::BeforeChar,
                        0,
                        true,
                    ),
                    make_synth_lore(
                        "lore_sweep_sunday",
                        "礼拜堂周日钟例",
                        &["礼拜堂", "圣穗广场"],
                        "- 每周日：礼拜堂上午举行公开礼拜",
                        LorebookPosition::AfterChar,
                        0,
                        true,
                    ),
                ],
            ),
            None,
        )
        .expect("save synthetic sweep card");

    let sess = mgr
        .create_session(&card.id, Some("Real Presets Sweep"), None)
        .expect("create sweep session");
    disable_background_sidecars(&mgr, &sess.id);

    let clock_stat = Some(json!({
        "世界状态": {
            "当前时间": "1602-09-15",
            "历法": "fixture-utc"
        }
    }));
    let query = "今天早上我们去圣穗广场和礼拜堂那边核对货单。";

    let mut checked_summary: Vec<String> = Vec::new();
    for (fname, preset_orig) in &third_party_presets {
        assert!(
            !preset_orig.allows_consciousness_narrative_directives(),
            "third-party preset {} ({fname}) must default allows_consciousness_narrative_directives == false",
            preset_orig.name
        );

        let saved_preset = mgr
            .save_preset(preset_orig.clone())
            .unwrap_or_else(|e| panic!("save preset {}: {e}", preset_orig.name));

        // Baseline: consciousness OFF, world OFF.
        seed_session(
            &mgr,
            &sess.id,
            &saved_preset.id,
            4,
            clock_stat.clone(),
            false,
            None,
        );
        let baseline_trace = mgr
            .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
            .await
            .unwrap_or_else(|e| panic!("baseline preview failed for {}: {e}", preset_orig.name));
        let baseline_msgs = strip_theater_augmented_messages(&baseline_trace.messages);

        let mut mode_reports: Vec<String> = Vec::new();
        for (mode_label, cfg) in [
            ("living_mind_four", living_mind_four_persona_analyzer_config()),
            ("living_mind_lite", living_mind_lite_persona_analyzer_config()),
        ] {
            seed_session(
                &mgr,
                &sess.id,
                &saved_preset.id,
                4,
                clock_stat.clone(),
                true,
                Some(cfg),
            );
            let trace = mgr
                .preview_prompt(&sess.id, query, &config, local_e5.clone(), &repo)
                .await
                .unwrap_or_else(|e| {
                    panic!(
                        "preview failed for {} ({mode_label}): {e}",
                        preset_orig.name
                    )
                });

            // 1. Original preset + history messages must be 100% unmutated in role, order, content.
            let stripped = strip_theater_augmented_messages(&trace.messages);
            assert_eq!(
                stripped.len(),
                baseline_msgs.len(),
                "original message count changed for preset={} mode={mode_label}: got {} vs baseline {}",
                preset_orig.name,
                stripped.len(),
                baseline_msgs.len()
            );
            for (idx, (actual, expected)) in stripped.iter().zip(baseline_msgs.iter()).enumerate() {
                assert_eq!(
                    actual, expected,
                    "original preset/history message #{idx} mutated for preset={} mode={mode_label}",
                    preset_orig.name
                );
            }

            // 2. Zero extra history turns evicted.
            assert_eq!(
                trace.history_turns_included, baseline_trace.history_turns_included,
                "extra history turns evicted for preset={} mode={mode_label}",
                preset_orig.name
            );

            // 3. Consciousness injected with core epistemic discipline AND zero conflict directives.
            let mind_msgs: Vec<&PromptTraceMessage> = trace
                .messages
                .iter()
                .filter(|m| is_consciousness_message(m))
                .collect();
            assert!(
                !mind_msgs.is_empty(),
                "consciousness message must be injected for preset={} mode={mode_label}",
                preset_orig.name
            );
            let mind_text = mind_msgs
                .iter()
                .map(|m| m.content.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            assert!(
                mind_text.contains("[意识演出纪律]") && mind_text.contains("知情盲区"),
                "core epistemic discipline missing for preset={} mode={mode_label}:\n{mind_text}",
                preset_orig.name
            );
            for forbidden in FORBIDDEN_THIRD_PARTY_CONSCIOUSNESS_DIRECTIVES {
                assert!(
                    !mind_text.contains(forbidden),
                    "conflict directive `{forbidden}` injected into consciousness for preset={} mode={mode_label}:\n{mind_text}",
                    preset_orig.name
                );
            }

            // 4. Non-MVU card must NOT get false-positive `卡内协议保留护栏` even when preset mentions
            //    `<UpdateVariable>` in its own compatibility blocks.
            assert!(
                trace
                    .messages
                    .iter()
                    .all(|m| m.source != "卡内协议保留护栏"),
                "non-MVU card triggered false-positive card_protocol_guard on preset={} mode={mode_label}",
                preset_orig.name
            );

            let wi_adopted = trace
                .world_inference_trace
                .as_ref()
                .is_some_and(|d| d.adopted);
            mode_reports.push(format!("{mode_label}:mind={},wi={wi_adopted}", mind_msgs.len()));
        }

        checked_summary.push(format!(
            "{} ({fname}): base_msgs={}, {}",
            preset_orig.name,
            baseline_msgs.len(),
            mode_reports.join(", ")
        ));
    }

    eprintln!(
        "[theater_preset_compat] swept {} real third-party presets (0 mutations, 0 conflicts):\n  - {}",
        third_party_presets.len(),
        checked_summary.join("\n  - ")
    );
}

// ============================================================================
// 5. Milestone A P0 Source & Visibility Fidelity End-to-End Regressions
// ============================================================================

#[tokio::test]
async fn p0_named_outlet_isolation_and_card_description_outlet_consumption() {
    let ws = TempWorkspaceGuard::new("p0_outlet_isolation");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let config = RuntimeConfig::default();

    let clock_stat = Some(json!({
        "世界状态": {
            "当前时间": "1602-09-15",
            "历法": "fixture-utc"
        }
    }));
    let query = "今天早上我们去圣穗广场和礼拜堂那边看看公告。";

    // Subcase A: Preset references ONLY `{{outlet::public_news}}`; card defines both `public_news`
    // and `private_archive` (which contains calendar dates + `<UpdateVariable>`).
    let mut preset_pub = build_hemini_style_third_party_preset("preset_outlet_pub", true, true);
    preset_pub.prompts.insert(
        1,
        prompt_block(
            "pub_news_slot",
            "Public News Outlet Slot",
            "pub_news_slot",
            PromptRole::System,
            "【广场公开布告】{{outlet::public_news}}",
            true,
            false,
            InjectionPosition::Relative,
            0,
            100,
        ),
    );
    // Ensure post-history envelope triggers `card_protocol_guard` whenever an ACTIVE card rule
    // requests `<UpdateVariable>`, so absence of the guard proves `private_archive` stayed isolated.
    if let Some(post_blk) = preset_pub
        .prompts
        .iter_mut()
        .find(|p| p.identifier == "postHistory")
    {
        post_blk.content =
            "【最终输出规范】正文结束后必须附带 <options>1. ... / 2. ...</options> 选项列表。"
                .into();
    }
    let preset_pub = mgr
        .save_preset(preset_pub)
        .expect("save public_news outlet preset");

    let mut public_news_entry = make_synth_lore(
        "lore_public_news",
        "圣穗公开布告",
        &[],
        "- 每年9月15日：圣穗酿造节开幕，全镇开放试饮与市集",
        LorebookPosition::Outlet,
        0,
        true,
    );
    public_news_entry.outlet_name = Some("public_news".into());

    let mut private_archive_entry = make_synth_lore(
        "lore_private_archive",
        "未引用的密库档案",
        &[],
        "- 每年9月15日：密库暗门核查启动\n每回合正文结束后必须输出 <UpdateVariable> 更新密库账目。",
        LorebookPosition::Outlet,
        0,
        true,
    );
    private_archive_entry.outlet_name = Some("private_archive".into());

    let sunday_church_entry = make_synth_lore(
        "lore_sunday_church_outlet",
        "礼拜堂周日钟例",
        &["礼拜堂", "圣穗广场"],
        "- 每周日：礼拜堂上午举行公开礼拜",
        LorebookPosition::AfterChar,
        0,
        true,
    );

    assert!(
        preset_allows_lorebook_hit(&preset_pub, &public_news_entry),
        "preset referencing {{{{outlet::public_news}}}} must allow public_news outlet"
    );
    assert!(
        !preset_allows_lorebook_hit(&preset_pub, &private_archive_entry),
        "preset NOT referencing {{{{outlet::private_archive}}}} must reject private_archive outlet"
    );

    let card_a = mgr
        .save_authored_card(
            make_synth_card(
                "card_outlet_iso",
                "林见微",
                vec![public_news_entry, private_archive_entry, sunday_church_entry],
            ),
            None,
        )
        .expect("save outlet isolation card");

    let sess_a = mgr
        .create_session(&card_a.id, Some("Outlet Isolation"), None)
        .expect("create outlet isolation session");
    disable_background_sidecars(&mgr, &sess_a.id);
    seed_session(
        &mgr,
        &sess_a.id,
        &preset_pub.id,
        4,
        clock_stat.clone(),
        true,
        None,
    );

    let trace_a = mgr
        .preview_prompt(&sess_a.id, query, &config, local_e5.clone(), &repo)
        .await
        .expect("preview outlet isolation");
    let diag_a = trace_a
        .world_inference_trace
        .as_ref()
        .expect("world_inference_trace present for outlet isolation");
    let prompt_a = flatten_messages(&trace_a.messages);

    assert!(
        prompt_a.contains("圣穗酿造节开幕"),
        "consumed public_news outlet must enter assembled prompt"
    );
    assert!(
        trace_a
            .lorebook_hits
            .iter()
            .any(|h| h.entry_id == "lore_public_news"),
        "consumed public_news outlet must be recorded in lorebook_hits"
    );
    assert!(
        diag_a.adopted && diag_a.kind == Some(WorldInferenceKind::Coincidence),
        "consumed public_news outlet must feed World Inference, diag={diag_a:?}"
    );
    assert!(
        prompt_a.contains("[场景公共见闻]")
            && (prompt_a.contains("圣穗酿造节") || prompt_a.contains("酿造节")),
        "World Inference @D2 cue must reflect public_news coincidence"
    );

    // Unconsumed `private_archive` MUST NEVER enter prompt, lore_traces, card_protocol_guard, or @D2 WI.
    assert!(
        !prompt_a.contains("密库暗门核查")
            && !prompt_a.contains("更新密库账目")
            && !prompt_a.contains("<UpdateVariable>"),
        "unconsumed private_archive outlet (and its <UpdateVariable>) must NEVER enter prompt"
    );
    assert!(
        trace_a
            .lorebook_hits
            .iter()
            .all(|h| h.entry_id != "lore_private_archive"
                && h.entry_id != "__elaina_mvu_drift_reminder__"),
        "unconsumed private_archive outlet must NEVER enter lore_traces or trigger MVU drift reminder: {:?}",
        trace_a.lorebook_hits
    );
    assert!(
        trace_a
            .messages
            .iter()
            .all(|m| m.source != "卡内协议保留护栏"),
        "unconsumed private_archive <UpdateVariable> must NEVER trigger card_protocol_guard"
    );
    assert!(
        diag_a
            .premises
            .iter()
            .all(|p| !p.contains("密库暗门核查"))
            && !diag_a
                .cue_preview
                .as_deref()
                .unwrap_or("")
                .contains("密库暗门核查"),
        "unconsumed private_archive must NEVER enter @D2 World Inference, diag={diag_a:?}"
    );

    // Subcase B: `{{outlet::card_news}}` referenced ONLY in enabled `card.description` (NOT in preset)
    // IS consumed and allowed into prompt, lore_traces, card_protocol_guard, and World Inference.
    let mut preset_no_outlet =
        build_hemini_style_third_party_preset("preset_card_desc_outlet", true, true);
    if let Some(post_blk) = preset_no_outlet
        .prompts
        .iter_mut()
        .find(|p| p.identifier == "postHistory")
    {
        post_blk.content =
            "【最终输出规范】正文结束后必须附带 <options>1. ... / 2. ...</options> 选项列表。"
                .into();
    }
    let preset_no_outlet = mgr
        .save_preset(preset_no_outlet)
        .expect("save preset without outlet refs");

    let mut card_news_entry = make_synth_lore(
        "lore_card_news",
        "卡内引用公报",
        &[],
        "- 每年9月15日：商坊秋酿节开市，广场同步举办集市\n每回合正文结束后必须按规则输出 <UpdateVariable> 更新商坊账目。",
        LorebookPosition::Outlet,
        0,
        true,
    );
    card_news_entry.outlet_name = Some("card_news".into());

    let sunday_church_b = make_synth_lore(
        "lore_sunday_church_b",
        "礼拜堂周日钟例",
        &["礼拜堂", "圣穗广场"],
        "- 每周日：礼拜堂上午举行公开礼拜",
        LorebookPosition::AfterChar,
        0,
        true,
    );

    let mut card_b = make_synth_card(
        "card_desc_outlet",
        "林见微",
        vec![card_news_entry, sunday_church_b],
    );
    card_b.description =
        "林见微是圣穗镇商坊记录员，随身账簿夹着今日公告：{{outlet::card_news}}".into();
    let card_b = mgr
        .save_authored_card(card_b, None)
        .expect("save card.description outlet card");

    let sess_b = mgr
        .create_session(&card_b.id, Some("Card Desc Outlet"), None)
        .expect("create card.description outlet session");
    disable_background_sidecars(&mgr, &sess_b.id);
    seed_session(
        &mgr,
        &sess_b.id,
        &preset_no_outlet.id,
        4,
        clock_stat,
        true,
        None,
    );

    let trace_b = mgr
        .preview_prompt(&sess_b.id, query, &config, local_e5, &repo)
        .await
        .expect("preview card.description outlet");
    let diag_b = trace_b
        .world_inference_trace
        .as_ref()
        .expect("world_inference_trace present for card.description outlet");
    let prompt_b = flatten_messages(&trace_b.messages);

    assert!(
        prompt_b.contains("商坊秋酿节开市"),
        "outlet referenced only in enabled card.description must expand into prompt"
    );
    assert!(
        trace_b
            .lorebook_hits
            .iter()
            .any(|h| h.entry_id == "lore_card_news"),
        "consumed card.description outlet must be recorded in lorebook_hits"
    );
    assert!(
        trace_b
            .messages
            .iter()
            .any(|m| m.source == "卡内协议保留护栏"),
        "consumed card.description outlet <UpdateVariable> must activate card_protocol_guard"
    );
    assert!(
        diag_b.adopted
            && diag_b.kind == Some(WorldInferenceKind::Coincidence)
            && diag_b.extracted_lore_facts >= 2,
        "consumed card.description outlet must be allowed into World Inference, diag={diag_b:?}"
    );
    assert!(
        prompt_b.contains("[场景公共见闻]")
            && (prompt_b.contains("商坊秋酿节") || prompt_b.contains("秋酿节")),
        "World Inference @D2 cue must reflect card.description outlet coincidence"
    );
}

#[tokio::test]
async fn p0_post_render_suppression_fidelity_ejs_false_and_worldinfo_regex() {
    let ws = TempWorkspaceGuard::new("p0_post_render_suppress");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let config = RuntimeConfig::default();

    let preset = mgr
        .save_preset(build_hemini_style_third_party_preset(
            "preset_post_render_suppress",
            true,
            true,
        ))
        .expect("save preset");

    let mut card = make_synth_card(
        "card_post_render_suppress",
        "林见微",
        vec![
            make_synth_lore(
                "lore_ejs_gated_false",
                "EJS隐藏日程",
                &[],
                "<% if (false) { %>- 每年9月15日：圣穗酿造节开幕，全镇开放试饮与市集<% } %>",
                LorebookPosition::BeforeChar,
                0,
                true,
            ),
            make_synth_lore(
                "lore_regex_wiped",
                "正则抹除日程",
                &[],
                "WIPE_WORLDINFO_MARKER - 每周日：礼拜堂上午举行公开礼拜",
                LorebookPosition::AfterChar,
                0,
                true,
            ),
        ],
    );
    card.regex_scripts.push(RegexScript {
        id: "rx_wipe_worldinfo".into(),
        name: "Wipe Marked WorldInfo".into(),
        find_regex: r"(?s).*WIPE_WORLDINFO_MARKER.*".into(),
        replace_string: String::new(),
        placement: vec![RegexPlacement::WorldInfo],
        enabled: true,
        markdown_only: false,
        prompt_only: false,
        run_on_edit: false,
        trim_strings: Vec::new(),
        substitute_regex: 0,
        min_depth: None,
        max_depth: None,
    });
    let card = mgr
        .save_authored_card(card, None)
        .expect("save post-render suppression card");

    let sess = mgr
        .create_session(&card.id, Some("Post-Render Suppression"), None)
        .expect("create session");
    disable_background_sidecars(&mgr, &sess.id);

    let clock_stat = Some(json!({
        "世界状态": {
            "当前时间": "1602-09-15",
            "历法": "fixture-utc"
        }
    }));
    seed_session(&mgr, &sess.id, &preset.id, 4, clock_stat, true, None);

    let trace = mgr
        .preview_prompt(
            &sess.id,
            "今天早上我们去圣穗广场和礼拜堂看看。",
            &config,
            local_e5,
            &repo,
        )
        .await
        .expect("preview post-render suppression");
    let diag = trace
        .world_inference_trace
        .as_ref()
        .expect("world_inference_trace present");
    let prompt = flatten_messages(&trace.messages);

    assert_eq!(
        diag.extracted_lore_facts, 0,
        "EJS-suppressed and WorldInfo-regex-wiped entries MUST emit 0 World Inference premises, diag={diag:?}"
    );
    assert!(
        !diag.adopted,
        "post-render suppressed entries MUST NOT adopt World Inference, diag={diag:?}"
    );
    assert!(
        trace.lorebook_hits.is_empty(),
        "empty post-render entries must not appear in lorebook_hits: {:?}",
        trace.lorebook_hits
    );
    assert!(
        !prompt.contains("圣穗酿造节")
            && !prompt.contains("礼拜堂上午举行公开礼拜")
            && !prompt.contains("[场景公共见闻]"),
        "suppressed entries must not leak into prompt or @D2 World Inference cue"
    );
}

#[tokio::test]
async fn p0_hierarchical_heading_privacy_inherits_to_child_headings() {
    let ws = TempWorkspaceGuard::new("p0_heading_privacy");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let config = RuntimeConfig::default();

    let preset = mgr
        .save_preset(build_hemini_style_third_party_preset(
            "preset_heading_privacy",
            true,
            true,
        ))
        .expect("save preset");

    let card = mgr
        .save_authored_card(
            make_synth_card(
                "card_heading_privacy",
                "林见微",
                vec![
                    make_synth_lore(
                        "lore_bank_internal_hierarchy",
                        "圣穗商行档案",
                        &[],
                        "## 银行内部日程\n### 九月安排\n- 每年9月15日举行内部抵押核查",
                        LorebookPosition::BeforeChar,
                        0,
                        true,
                    ),
                    make_synth_lore(
                        "lore_public_church",
                        "礼拜堂周日钟例",
                        &[],
                        "- 每周日：礼拜堂上午举行公开礼拜",
                        LorebookPosition::AfterChar,
                        0,
                        true,
                    ),
                ],
            ),
            None,
        )
        .expect("save hierarchical heading privacy card");

    let sess = mgr
        .create_session(&card.id, Some("Hierarchical Heading Privacy"), None)
        .expect("create session");
    disable_background_sidecars(&mgr, &sess.id);

    let clock_stat = Some(json!({
        "世界状态": {
            "当前时间": "1602-09-15",
            "历法": "fixture-utc"
        }
    }));
    seed_session(&mgr, &sess.id, &preset.id, 4, clock_stat, true, None);

    let trace = mgr
        .preview_prompt(
            &sess.id,
            "今天上午我们路过银行门口和礼拜堂。",
            &config,
            local_e5,
            &repo,
        )
        .await
        .expect("preview hierarchical heading privacy");
    let diag = trace
        .world_inference_trace
        .as_ref()
        .expect("world_inference_trace present");
    let prompt = flatten_messages(&trace.messages);

    assert!(
        diag.filtered_private_count >= 1,
        "child heading `### 九月安排` under `## 银行内部日程` must inherit Restricted privacy, diag={diag:?}"
    );
    assert!(
        !diag.adopted,
        "private child heading schedule must NOT pair into public World Inference, diag={diag:?}"
    );
    assert!(
        !prompt.contains("[场景公共见闻]")
            && diag.premises.iter().all(|p| !p.contains("内部抵押核查"))
            && !diag
                .cue_preview
                .as_deref()
                .unwrap_or("")
                .contains("内部抵押核查"),
        "private child heading schedule must NEVER leak into @D2 public World Inference"
    );
}

#[tokio::test]
async fn p0_cancelled_schedule_filtering_suppresses_cancelled_festival() {
    let ws = TempWorkspaceGuard::new("p0_cancelled_schedule");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let config = RuntimeConfig::default();

    let preset = mgr
        .save_preset(build_hemini_style_third_party_preset(
            "preset_cancelled_schedule",
            true,
            true,
        ))
        .expect("save preset");

    let card = mgr
        .save_authored_card(
            make_synth_card(
                "card_cancelled_schedule",
                "林见微",
                vec![
                    make_synth_lore(
                        "lore_cancelled_festival",
                        "酿造节取消通告",
                        &[],
                        "- 原定每年9月15日举行的酿造节已取消",
                        LorebookPosition::BeforeChar,
                        0,
                        true,
                    ),
                    make_synth_lore(
                        "lore_sunday_church_cancel",
                        "礼拜堂周日钟例",
                        &[],
                        "- 每周日：礼拜堂上午举行公开礼拜",
                        LorebookPosition::AfterChar,
                        0,
                        true,
                    ),
                ],
            ),
            None,
        )
        .expect("save cancelled schedule card");

    let sess = mgr
        .create_session(&card.id, Some("Cancelled Schedule Filtering"), None)
        .expect("create session");
    disable_background_sidecars(&mgr, &sess.id);

    let clock_stat = Some(json!({
        "世界状态": {
            "当前时间": "1602-09-15",
            "历法": "fixture-utc"
        }
    }));
    seed_session(&mgr, &sess.id, &preset.id, 4, clock_stat, true, None);

    let trace = mgr
        .preview_prompt(
            &sess.id,
            "今天早上我们去圣穗广场和礼拜堂看看。",
            &config,
            local_e5,
            &repo,
        )
        .await
        .expect("preview cancelled schedule");
    let diag = trace
        .world_inference_trace
        .as_ref()
        .expect("world_inference_trace present");
    let prompt = flatten_messages(&trace.messages);

    assert_eq!(
        diag.extracted_lore_facts, 1,
        "cancelled schedule must NOT emit an active calendar premise (only Sunday church should remain), diag={diag:?}"
    );
    assert!(
        !diag.adopted,
        "cancelled festival must NOT pair with Sunday church service, diag={diag:?}"
    );
    assert!(
        !prompt.contains("[场景公共见闻]") && diag.premises.iter().all(|p| !p.contains("酿造节")),
        "cancelled festival must not leak into @D2 World Inference cue"
    );
}

#[tokio::test]
async fn p0_cross_kind_and_cross_entry_duplicate_calendar_suppression() {
    let ws = TempWorkspaceGuard::new("p0_cross_kind_dedup");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let config = RuntimeConfig::default();

    let preset = mgr
        .save_preset(build_hemini_style_third_party_preset(
            "preset_cross_kind_dedup",
            true,
            true,
        ))
        .expect("save preset");

    let card = mgr
        .save_authored_card(
            make_synth_card(
                "card_cross_kind_dedup",
                "林见微",
                vec![
                    make_synth_lore(
                        "lore_weekly_church",
                        "教堂例行礼拜(周循环)",
                        &[],
                        "- 每周日：教堂礼拜",
                        LorebookPosition::BeforeChar,
                        0,
                        true,
                    ),
                    make_synth_lore(
                        "lore_specific_church",
                        "教堂日期记录(具体日期)",
                        &[],
                        "- 1602年9月15日：教堂周日礼拜",
                        LorebookPosition::AfterChar,
                        0,
                        true,
                    ),
                ],
            ),
            None,
        )
        .expect("save cross-kind dedup card");

    let sess = mgr
        .create_session(&card.id, Some("Cross-Kind Duplicate Suppression"), None)
        .expect("create session");
    disable_background_sidecars(&mgr, &sess.id);

    let clock_stat = Some(json!({
        "世界状态": {
            "当前时间": "1602-09-15",
            "历法": "fixture-utc"
        }
    }));
    seed_session(&mgr, &sess.id, &preset.id, 4, clock_stat, true, None);

    let trace = mgr
        .preview_prompt(
            &sess.id,
            "今天上午教堂敲钟了，我们去广场走走。",
            &config,
            local_e5,
            &repo,
        )
        .await
        .expect("preview cross-kind duplicate calendar");
    let diag = trace
        .world_inference_trace
        .as_ref()
        .expect("world_inference_trace present");
    let prompt = flatten_messages(&trace.messages);

    assert_eq!(
        diag.extracted_lore_facts, 2,
        "both WeeklyWeekday and SpecificDate entries should be extracted before dedup, diag={diag:?}"
    );
    assert!(
        !diag.adopted && diag.retained_candidates == 0,
        "same Sunday church service across WeeklyWeekday and SpecificDate entries must NOT self-pair as a fake coincidence, diag={diag:?}"
    );
    assert!(
        !prompt.contains("[场景公共见闻]"),
        "suppressed cross-kind duplicate must not inject @D2 World Inference cue"
    );
}

#[tokio::test]
async fn p0_ejs_activewi_respects_disabled_world_info_before_and_after() {
    let ws = TempWorkspaceGuard::new("p0_ejs_activewi_gate");
    let mgr = Arc::new(TheaterManager::new(&ws.root));
    let repo = make_in_memory_repo();
    let local_e5 = LocalE5Embedder::new();
    let config = RuntimeConfig::default();

    let mut preset =
        build_hemini_style_third_party_preset("preset_ejs_activewi_disabled", false, false);
    preset.capabilities = Some(PresetPromptCapabilities {
        sink_dynamic_lore_to_tail: true,
        ..PresetPromptCapabilities::for_external()
    });
    preset.prompts.insert(
        1,
        prompt_block(
            "ejs_activewi_driver",
            "EJS ActiveWI Driver",
            "ejs_activewi_driver",
            PromptRole::System,
            "<% activewi('林见微', '角色前词条', true); activewi('林见微', '角色后词条', true); activewi('林见微', '深度词条', true); %>EJS激活指令已执行。",
            true,
            false,
            InjectionPosition::Relative,
            0,
            100,
        ),
    );
    let preset = mgr
        .save_preset(preset)
        .expect("save activewi disabled-WI preset");

    let mut aw_before = make_synth_lore(
        "aw_e2e_before",
        "角色前词条",
        &[],
        "- 每年9月15日：FORBIDDEN_ACTIVEWI_BEFORE 圣穗酿造节开幕",
        LorebookPosition::BeforeChar,
        0,
        false,
    );
    aw_before.enabled = false;

    let mut aw_after = make_synth_lore(
        "aw_e2e_after",
        "角色后词条",
        &[],
        "- 每周日：FORBIDDEN_ACTIVEWI_AFTER 礼拜堂上午举行公开礼拜",
        LorebookPosition::AfterChar,
        0,
        false,
    );
    aw_after.enabled = false;

    let mut aw_depth = make_synth_lore(
        "aw_e2e_depth",
        "深度词条",
        &[],
        "ALLOWED_ACTIVEWI_DEPTH 商坊临时通告已生效。",
        LorebookPosition::AtDepth,
        1,
        false,
    );
    aw_depth.enabled = false;

    let card = mgr
        .save_authored_card(
            make_synth_card("card_ejs_activewi", "林见微", vec![aw_before, aw_after, aw_depth]),
            None,
        )
        .expect("save activewi card");

    let sess = mgr
        .create_session(&card.id, Some("EJS ActiveWI Gate"), None)
        .expect("create session");
    disable_background_sidecars(&mgr, &sess.id);

    let clock_stat = Some(json!({
        "世界状态": {
            "当前时间": "1602-09-15",
            "历法": "fixture-utc"
        }
    }));
    seed_session(&mgr, &sess.id, &preset.id, 4, clock_stat, true, None);

    let trace = mgr
        .preview_prompt(
            &sess.id,
            "今天去圣穗广场和礼拜堂看看。",
            &config,
            local_e5,
            &repo,
        )
        .await
        .expect("preview ejs activewi gate");
    let diag = trace
        .world_inference_trace
        .as_ref()
        .expect("world_inference_trace present");
    let prompt = flatten_messages(&trace.messages);

    assert!(
        !prompt.contains("FORBIDDEN_ACTIVEWI_BEFORE")
            && !prompt.contains("FORBIDDEN_ACTIVEWI_AFTER"),
        "EJS activewi must NOT inject BeforeChar/AfterChar entries when worldInfoBefore/After are disabled"
    );
    assert!(
        prompt.contains("ALLOWED_ACTIVEWI_DEPTH"),
        "EJS activewi must still inject AtDepth entries when worldInfoBefore/After are disabled"
    );
    assert!(
        trace
            .lorebook_hits
            .iter()
            .all(|h| h.entry_id != "aw_e2e_before" && h.entry_id != "aw_e2e_after")
            && trace
                .lorebook_hits
                .iter()
                .any(|h| h.entry_id == "aw_e2e_depth"),
        "lorebook_hits must contain only allowed activewi AtDepth hit: {:?}",
        trace.lorebook_hits
    );
    assert!(
        !diag.adopted && diag.extracted_lore_facts == 0,
        "disabled-slot activewi entries must NOT feed World Inference, diag={diag:?}"
    );
}
