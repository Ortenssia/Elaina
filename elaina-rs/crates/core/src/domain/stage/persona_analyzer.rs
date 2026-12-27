//! Pure domain models, RUBY JSON importer, mechanical anti-cliché sanitizer, and
//! idempotent format-protection tag wrapper for Elaina Native Dynamic Persona Analyzer.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

fn default_true() -> bool {
    true
}

fn default_cycle_length() -> u32 {
    4
}

fn default_kv_safe_depth() -> u32 {
    2
}

fn default_task_position() -> u32 {
    4
}

fn default_task_depth() -> u32 {
    2
}

fn default_task_order() -> i32 {
    78
}

fn default_group_active() -> String {
    "active".into()
}

fn default_source_label() -> String {
    "built-in".into()
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterPersonaFormatProtection {
    #[serde(default)]
    pub before_tags: Vec<String>,
    #[serde(default)]
    pub after_tags: Vec<String>,
}

impl TheaterPersonaFormatProtection {
    pub fn is_empty(&self) -> bool {
        self.before_tags.iter().all(|t| t.trim().is_empty())
            && self.after_tags.iter().all(|t| t.trim().is_empty())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterPersonaAnalyzerTask {
    pub id: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub display_name: String,
    /// 1-based positions within `1..=cycle_length` on which this task triggers.
    #[serde(default)]
    pub cycle_positions: Vec<u32>,
    /// Worldbook entry name/key holding the prompt instructions (optional).
    #[serde(default)]
    pub prompt_key: String,
    /// Inline fallback prompt template used when `prompt_key` is empty or unmatched.
    #[serde(default)]
    pub prompt_template: String,
    #[serde(default)]
    pub output_key: String,
    #[serde(default)]
    pub extra_keys: Vec<String>,
    #[serde(default)]
    pub output_var_name: String,
    #[serde(default = "default_true")]
    pub output_constant: bool,
    /// SillyTavern-compatible insertion position (`0=BeforeChar`, `1=AfterChar`, `4=AtDepth`).
    #[serde(default = "default_task_position")]
    pub position: u32,
    #[serde(default = "default_task_depth")]
    pub depth: u32,
    #[serde(default = "default_task_order")]
    pub order: i32,
    #[serde(default)]
    pub manual_only: bool,
    #[serde(default = "default_true")]
    pub read_chat_vars: bool,
    /// `""` (all text), `"include"` (only matching tags), or `"exclude"` (strip matching tags).
    #[serde(default)]
    pub read_tag_mode: String,
    #[serde(default)]
    pub read_tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterPersonaAnalyzerConfig {
    #[serde(default)]
    pub enabled_by_default: bool,
    #[serde(default = "default_cycle_length")]
    pub cycle_length: u32,
    #[serde(default = "default_true")]
    pub use_kv_safe_depth: bool,
    #[serde(default = "default_kv_safe_depth")]
    pub kv_safe_depth: u32,
    #[serde(default = "default_true")]
    pub sanitize_cliches: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_override: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_override: Option<String>,
    #[serde(default = "default_source_label")]
    pub source_label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discipline_note: Option<String>,
    #[serde(default)]
    pub format_protection: TheaterPersonaFormatProtection,
    #[serde(default)]
    pub tasks: Vec<TheaterPersonaAnalyzerTask>,
}

impl Default for TheaterPersonaAnalyzerConfig {
    fn default() -> Self {
        default_universal_persona_analyzer_config()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterPersonaDossierEntry {
    pub id: String,
    pub task_id: String,
    #[serde(default)]
    pub output_key: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub extra_keys: Vec<String>,
    /// `"active"` | `"history"` | `"pinned"`
    #[serde(default = "default_group_active")]
    pub group: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub constant: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth_override: Option<u32>,
    #[serde(default = "default_task_order")]
    pub order: i32,
    #[serde(default)]
    pub updated_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_node_id: Option<String>,
    #[serde(default)]
    pub sanitized_hits: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterBranchPersonaState {
    #[serde(default)]
    pub entries: Vec<TheaterPersonaDossierEntry>,
    /// Maps `task_id -> last_analyzed_node_id` on this story branch.
    #[serde(default)]
    pub task_bookmarks: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run_at: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

/// Built-in concise universal persona evolution analyzer template.
pub fn default_universal_persona_analyzer_config() -> TheaterPersonaAnalyzerConfig {
    TheaterPersonaAnalyzerConfig {
        enabled_by_default: false,
        cycle_length: 4,
        use_kv_safe_depth: true,
        kv_safe_depth: 2,
        sanitize_cliches: true,
        provider_override: None,
        model_override: None,
        source_label: "built-in".into(),
        template_id: Some("universal".into()),
        discipline_note: None,
        format_protection: TheaterPersonaFormatProtection::default(),
        tasks: vec![TheaterPersonaAnalyzerTask {
            id: "persona_arc_default".into(),
            enabled: true,
            display_name: "角色心理与关系演进".into(),
            cycle_positions: vec![3],
            prompt_key: String::new(),
            prompt_template: concat!(
                "你是剧情侧写档案官。请结合角色原始设定、既有档案与最新增量剧情，仅为当前在场或剧情强关联的 1~3 位主要非玩家角色（NPC，以「{{char}}」为主；若「{{char}}」为世界/系统/群像卡则追踪核心具体 NPC）更新一份精炼客观的《动态人设档案》。\n",
                "【严禁侧写玩家】「{{user}}」是真人操控的玩家角色，严禁为「{{user}}」建档或分析其心理，只记录 NPC 对「{{user}}」的态度与反应。\n",
                "输出要求（300~550字，按「【角色名】」分段，每位分条直陈）：\n",
                "1. 当前心境与情绪基调：概括该 NPC 此刻真实情绪、防备/松动程度及核心顾虑；\n",
                "2. 对「{{user}}」的态度变化：记录称呼、距离感、信任度或试探行为的具体转向；\n",
                "3. 潜台词与未明说动机：指出该 NPC 口是心非、刻意回避或正在权衡的隐性意图；\n",
                "4. 关系演化与后续伏笔：记录最新形成的约定、误解、情绪转折点与待爆发张力。\n",
                "严格约束：只记录客观心理与关系状态事实，严禁复述大段台词，严禁堆砌感官修辞、抒情比喻或“情感账户/心弦/涟漪”等套话。"
            )
            .into(),
            output_key: "动态人设档案".into(),
            extra_keys: Vec::new(),
            output_var_name: "persona_dossier".into(),
            output_constant: true,
            position: 4,
            depth: 2,
            order: 78,
            manual_only: false,
            read_chat_vars: true,
            read_tag_mode: String::new(),
            read_tags: Vec::new(),
        }],
    }
}

/// Built-in Living Mind Lite template (**「日常松弛」**): lightweight epistemic boundary +
/// independent agency tracker (~180-360 chars across 1-3 NPCs) designed to keep everyday RP natural without drama bloat.
pub fn living_mind_lite_persona_analyzer_config() -> TheaterPersonaAnalyzerConfig {
    TheaterPersonaAnalyzerConfig {
        enabled_by_default: false,
        cycle_length: 2,
        use_kv_safe_depth: true,
        kv_safe_depth: 2,
        sanitize_cliches: true,
        provider_override: None,
        model_override: None,
        source_label: "living-mind-lite".into(),
        template_id: Some("living_mind_lite".into()),
        discipline_note: Some(
            "严格遵守角色知情盲区，绝不提及、暗示或猜中角色未亲历的场外信息；日常互动保持松弛自然，不强造阴谋或过度戏剧化；尊重每位角色的独立作息、目标与耐心底线，拒绝客服式迎合。绝不替{{user}}决定台词、动作或心理，避免连续多轮重复相同的起手式、感官套话或微动作。"
                .into(),
        ),
        format_protection: TheaterPersonaFormatProtection::default(),
        tasks: vec![TheaterPersonaAnalyzerTask {
            id: "mind_lite_boundary".into(),
            enabled: true,
            display_name: "知情边界与主体议程".into(),
            cycle_positions: vec![2],
            prompt_key: String::new(),
            prompt_template: concat!(
                "你是虚构互动小说的非玩家角色（NPC）心智归档员。请根据设定与最新增量剧情，仅为当前在场或剧情强关联的 1~3 位主要非玩家角色（NPC，以「{{char}}」为核心；即使主角色刚暂离现场，只要仍是主线对象就必须继续追踪；若「{{char}}」是世界观/系统/群像卡名，则追踪当前最关键的 1~3 位具体 NPC）滚动覆盖重写一份精炼的《意识·日常松弛》笔记。\n",
                "【严禁侧写玩家】「{{user}}」是由真人操控的玩家角色，严禁为「{{user}}」撰写知情边界、盲区、独立议程或耐心底线！\n",
                "总字数控制在 180~360 字（每位 NPC 约 100~150 字），按「【角色名】」分段，每位只写以下两项：\n",
                "1. 知情边界：列出该 NPC 的「已知事实」与「认知盲区（严禁提及或猜中）」——杜绝全知视角与场外信息泄漏；\n",
                "2. 独立议程与耐心底线：记录该 NPC 此刻自己的正事/作息/真实兴致与耐心底线（反客服化、反无条件讨好），保持日常松弛节奏，严禁凭空编造阴谋、冲突或过度戏剧化。\n",
                "硬约束：滚动覆盖旧内容，直陈客观状态，严禁复述台词、严禁抒情修辞或客套寒暄；若旧档案误写了玩家「{{user}}」，必须直接丢弃并改为追踪主要 NPC。"
            )
            .into(),
            output_key: "意识·日常松弛".into(),
            extra_keys: Vec::new(),
            output_var_name: "mind_lite_boundary".into(),
            output_constant: true,
            position: 4,
            depth: 2,
            order: 78,
            manual_only: false,
            read_chat_vars: true,
            read_tag_mode: String::new(),
            read_tags: Vec::new(),
        }],
    }
}

/// Built-in Living Mind Deep template (**「深度博弈」**): 3-card structured consciousness ledger
/// (epistemic boundaries, subtext friction, independent agency) tracking 1-3 major NPCs.
pub fn living_mind_deep_persona_analyzer_config() -> TheaterPersonaAnalyzerConfig {
    TheaterPersonaAnalyzerConfig {
        enabled_by_default: false,
        cycle_length: 2,
        use_kv_safe_depth: true,
        kv_safe_depth: 2,
        sanitize_cliches: true,
        provider_override: None,
        model_override: None,
        source_label: "living-mind-deep".into(),
        template_id: Some("living_mind_deep".into()),
        discipline_note: Some(
            "严格遵守角色认知盲区，严禁提及、暗指或猜中未知事实；潜台词与真实意图绝不可在对话中直接说破，须通过表面策略与至多一处细微非语言破绽间接流露；日常桥段保持松弛克制，禁止无故煽情或硬造戏剧冲突；尊重各角色的独立诉求与耐心底线。绝不替{{user}}决定台词、动作或心理，避免连续多轮重复相同的起手式、感官套话或微动作。"
                .into(),
        ),
        format_protection: TheaterPersonaFormatProtection::default(),
        tasks: vec![
            TheaterPersonaAnalyzerTask {
                id: "mind_epistemic".into(),
                enabled: true,
                display_name: "认知与误判账本".into(),
                cycle_positions: vec![2],
                prompt_key: String::new(),
                prompt_template: concat!(
                    "请仅追踪当前在场或剧情强关联的 1~3 位主要非玩家角色（NPC，以「{{char}}」为主；即使主角色刚暂离现场也须继续追踪；严禁侧写玩家「{{user}}」），按「【角色名】」分段滚动覆盖更新《意识·认知账本》（每位 NPC ≤130字，单卡总计约 150~300 字）。\n",
                    "逐位只列三项：\n",
                    "- 已知事实：该 NPC 亲眼所见或已确凿得知的信息；\n",
                    "- 认知盲区（严禁提及或猜中）：场外发生或被隐瞒、该 NPC 绝不可能知晓的事实；\n",
                    "- 主观误判：该 NPC 基于有限线索对「{{user}}」或局势产生的偏差推论。\n",
                    "硬约束：直陈信息差，严禁复述台词或堆砌修辞；严禁为玩家「{{user}}」建档。"
                )
                .into(),
                output_key: "意识·认知账本".into(),
                extra_keys: Vec::new(),
                output_var_name: "mind_epistemic".into(),
                output_constant: true,
                position: 4,
                depth: 2,
                order: 78,
                manual_only: false,
                read_chat_vars: true,
                read_tag_mode: String::new(),
                read_tags: Vec::new(),
            },
            TheaterPersonaAnalyzerTask {
                id: "mind_subtext".into(),
                enabled: true,
                display_name: "内在摩擦与潜台词".into(),
                cycle_positions: vec![2],
                prompt_key: String::new(),
                prompt_template: concat!(
                    "请仅追踪当前在场或剧情强关联的 1~3 位主要非玩家角色（NPC，以「{{char}}」为主；即使主角色刚暂离现场也须继续追踪；严禁侧写玩家「{{user}}」），按「【角色名】」分段滚动覆盖更新《意识·潜台词》（每位 NPC ≤130字，单卡总计约 150~300 字）。\n",
                    "逐位只列五项：\n",
                    "- 当下矛盾拉扯：该 NPC 此刻内心冲突的两端；\n",
                    "- 自我合理化借口：该 NPC 说服自己所用的体面理由；\n",
                    "- 真实意图：未说出口的真实诉求或试探；\n",
                    "- 表面策略：准备在言行上呈现的态度与做法；\n",
                    "- 唯一允许露出的细微非语言破绽：仅限一处极克制的微动作/停顿/视线变化。\n",
                    "硬约束：严禁写台词草稿，严禁空泛抒情或网文套话；严禁为玩家「{{user}}」建档。"
                )
                .into(),
                output_key: "意识·潜台词".into(),
                extra_keys: Vec::new(),
                output_var_name: "mind_subtext".into(),
                output_constant: true,
                position: 4,
                depth: 2,
                order: 79,
                manual_only: false,
                read_chat_vars: true,
                read_tag_mode: String::new(),
                read_tags: Vec::new(),
            },
            TheaterPersonaAnalyzerTask {
                id: "mind_agency".into(),
                enabled: true,
                display_name: "主体性与动机审计".into(),
                cycle_positions: vec![2],
                prompt_key: String::new(),
                prompt_template: concat!(
                    "请仅追踪当前在场或剧情强关联的 1~3 位主要非玩家角色（NPC，以「{{char}}」为主；即使主角色刚暂离现场也须继续追踪；严禁侧写玩家「{{user}}」），按「【角色名】」分段滚动覆盖更新《意识·主体动机》（每位 NPC ≤130字，单卡总计约 150~300 字）。\n",
                    "逐位只列三项：\n",
                    "- 独立诉求：该 NPC 独立于「{{user}}」之外的自身事务、利益或日程；\n",
                    "- 耐心电量与不可逆底线：当前耐心余量、触发抽身/冷淡的阈值与不可退让原则；\n",
                    "- 上位者或侵入者的动机衰减：如某方抽离、冷处理或不配合时，对方的控制感与兴致如何真实衰减或转向。\n",
                    "硬约束：保持克制客观，反对无条件顺从，也不强行激化矛盾；严禁为玩家「{{user}}」建档。"
                )
                .into(),
                output_key: "意识·主体动机".into(),
                extra_keys: Vec::new(),
                output_var_name: "mind_agency".into(),
                output_constant: true,
                position: 4,
                depth: 2,
                order: 80,
                manual_only: false,
                read_chat_vars: true,
                read_tag_mode: String::new(),
                read_tags: Vec::new(),
            },
        ],
    }
}

/// Resolve a built-in persona analyzer / consciousness template by ID.
pub fn persona_analyzer_config_by_template(template_id: &str) -> Option<TheaterPersonaAnalyzerConfig> {
    match template_id.trim().to_ascii_lowercase().as_str() {
        "living_mind_lite" | "living-mind-lite" | "lite" => {
            Some(living_mind_lite_persona_analyzer_config())
        }
        "living_mind_deep" | "living-mind-deep" | "deep" => {
            Some(living_mind_deep_persona_analyzer_config())
        }
        "universal" | "default" | "built-in" => Some(default_universal_persona_analyzer_config()),
        _ => None,
    }
}

/// Resolve the effective `@D2` bundled performance discipline note for an analyzer config.
pub fn resolve_effective_discipline_note(cfg: &TheaterPersonaAnalyzerConfig) -> Option<String> {
    if let Some(note) = cfg
        .discipline_note
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(note.to_string());
    }
    cfg.template_id
        .as_deref()
        .and_then(persona_analyzer_config_by_template)
        .and_then(|tpl| tpl.discipline_note)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Extract RUBY analyzer config from SillyTavern character card `data` object
/// (`data.extensions.RubyAnalyzer` / `rubyAnalyzer` / `ruby`).
pub fn extract_ruby_analyzer_from_card_data(data: &Value) -> Option<TheaterPersonaAnalyzerConfig> {
    let ext = data.get("extensions")?.as_object()?;
    for key in ["RubyAnalyzer", "rubyAnalyzer", "ruby_analyzer", "ruby"] {
        if let Some(val) = ext.get(key) {
            if let Some(cfg) = parse_ruby_analyzer_json(val) {
                return Some(cfg);
            }
        }
    }
    None
}

/// Parse a raw JSON string into `TheaterPersonaAnalyzerConfig`.
pub fn parse_ruby_analyzer_json_str(raw: &str) -> Result<TheaterPersonaAnalyzerConfig, String> {
    let val: Value =
        serde_json::from_str(raw).map_err(|e| format!("Invalid RUBY analyzer JSON: {e}"))?;
    parse_ruby_analyzer_json(&val)
        .ok_or_else(|| "JSON does not contain a valid RUBY analyzer config or tasks".into())
}

/// Parse RUBY analyzer configuration from:
/// - full CCv2/v3 card JSON (`data.extensions.RubyAnalyzer` / `rubyAnalyzer` / `ruby`),
/// - standalone RUBY preset bundle (`{ presets: [...], activePresetId }`), or
/// - direct RUBY config object (`{ cycleLength, tasks: [...], formatProtection }`).
pub fn parse_ruby_analyzer_json(root: &Value) -> Option<TheaterPersonaAnalyzerConfig> {
    let target = unwrap_ruby_target(root)?;
    let obj = target.as_object()?;

    let tasks_val = obj.get("tasks").and_then(Value::as_array)?;
    if tasks_val.is_empty() {
        return None;
    }

    let cycle_length = obj
        .get("cycleLength")
        .or_else(|| obj.get("cycle_length"))
        .or_else(|| obj.get("cycle"))
        .and_then(val_as_u32)
        .filter(|&v| v > 0)
        .unwrap_or(4)
        .clamp(1, 60);

    let enabled_by_default = obj
        .get("enabledByDefault")
        .or_else(|| obj.get("enabled_by_default"))
        .or_else(|| obj.get("enabled"))
        .and_then(Value::as_bool)
        .unwrap_or(true);

    let use_kv_safe_depth = obj
        .get("useKvSafeDepth")
        .or_else(|| obj.get("use_kv_safe_depth"))
        .and_then(Value::as_bool)
        .unwrap_or(true);

    let kv_safe_depth = obj
        .get("kvSafeDepth")
        .or_else(|| obj.get("kv_safe_depth"))
        .and_then(val_as_u32)
        .unwrap_or(2);

    let sanitize_cliches = obj
        .get("sanitizeCliches")
        .or_else(|| obj.get("sanitize_cliches"))
        .and_then(Value::as_bool)
        .unwrap_or(true);

    let provider_override = obj
        .get("providerOverride")
        .or_else(|| obj.get("provider_override"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    let model_override = obj
        .get("modelOverride")
        .or_else(|| obj.get("model_override"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    let source_label = obj
        .get("sourceLabel")
        .or_else(|| obj.get("source_label"))
        .or_else(|| obj.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| "RUBY".into());

    let template_id = obj
        .get("templateId")
        .or_else(|| obj.get("template_id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| Some("ruby".into()));

    let discipline_note = obj
        .get("disciplineNote")
        .or_else(|| obj.get("discipline_note"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    let format_protection = parse_format_protection(
        obj.get("formatProtection")
            .or_else(|| obj.get("format_protection")),
    );

    let mut tasks = Vec::with_capacity(tasks_val.len());
    for (idx, item) in tasks_val.iter().enumerate() {
        if let Some(task) = normalize_ruby_task(item, idx, cycle_length) {
            tasks.push(task);
        }
    }
    if tasks.is_empty() {
        return None;
    }

    Some(TheaterPersonaAnalyzerConfig {
        enabled_by_default,
        cycle_length,
        use_kv_safe_depth,
        kv_safe_depth,
        sanitize_cliches,
        provider_override,
        model_override,
        source_label,
        template_id,
        discipline_note,
        format_protection,
        tasks,
    })
}

fn unwrap_ruby_target<'a>(root: &'a Value) -> Option<&'a Value> {
    let obj = root.as_object()?;

    // 1. Character card wrapper `{ data: { extensions: { RubyAnalyzer } } }`
    if let Some(data_ext) = obj
        .get("data")
        .and_then(|d| d.get("extensions"))
        .and_then(Value::as_object)
    {
        for key in ["RubyAnalyzer", "rubyAnalyzer", "ruby_analyzer", "ruby"] {
            if let Some(inner) = data_ext.get(key) {
                if let Some(found) = unwrap_ruby_target(inner) {
                    return Some(found);
                }
            }
        }
    }

    // 2. Direct extensions wrapper `{ extensions: { RubyAnalyzer } }` or `{ RubyAnalyzer }`
    if let Some(ext) = obj.get("extensions").and_then(Value::as_object) {
        for key in ["RubyAnalyzer", "rubyAnalyzer", "ruby_analyzer", "ruby"] {
            if let Some(inner) = ext.get(key) {
                if let Some(found) = unwrap_ruby_target(inner) {
                    return Some(found);
                }
            }
        }
    }
    for key in ["RubyAnalyzer", "rubyAnalyzer", "ruby_analyzer", "ruby"] {
        if let Some(inner) = obj.get(key) {
            if let Some(found) = unwrap_ruby_target(inner) {
                return Some(found);
            }
        }
    }

    // 3. Standalone RUBY preset collection `{ presets: [...], activePresetId }`
    if let Some(presets) = obj.get("presets").and_then(Value::as_array) {
        let active_id = obj
            .get("activePresetId")
            .or_else(|| obj.get("active_preset_id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if let Some(aid) = active_id {
            if let Some(matched) = presets.iter().find(|p| {
                p.get("id")
                    .and_then(Value::as_str)
                    .is_some_and(|id| id == aid)
            }) {
                if let Some(found) = unwrap_ruby_target(matched) {
                    return Some(found);
                }
            }
        }
        for preset in presets {
            if let Some(found) = unwrap_ruby_target(preset) {
                return Some(found);
            }
        }
    }

    // 4. Nested `{ config: { tasks: [...] } }`
    if let Some(cfg) = obj.get("config") {
        if let Some(found) = unwrap_ruby_target(cfg) {
            return Some(found);
        }
    }

    // 5. Direct config object containing `tasks`
    if obj.get("tasks").and_then(Value::as_array).is_some() {
        return Some(root);
    }

    None
}

fn normalize_ruby_task(
    item: &Value,
    idx: usize,
    cycle_length: u32,
) -> Option<TheaterPersonaAnalyzerTask> {
    let obj = item.as_object()?;
    let id = str_any(obj, &["id", "taskId", "task_id"])
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("ruby_task_{}", idx + 1));
    let enabled = obj
        .get("enabled")
        .and_then(Value::as_bool)
        .or_else(|| obj.get("disabled").and_then(Value::as_bool).map(|d| !d))
        .unwrap_or(true);
    let display_name = str_any(obj, &["displayName", "display_name", "name", "title"])
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("分析任务 #{}", idx + 1));
    let prompt_key = str_any(obj, &["promptKey", "prompt_key", "promptEntry", "prompt_entry"])
        .unwrap_or_default();
    let prompt_template = str_any(
        obj,
        &["promptTemplate", "prompt_template", "prompt", "systemPrompt"],
    )
    .unwrap_or_default();
    let output_key = str_any(obj, &["outputKey", "output_key", "targetKey", "entryKey"])
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| display_name.clone());
    let extra_keys = parse_string_list(
        obj.get("extraKeys")
            .or_else(|| obj.get("extra_keys"))
            .or_else(|| obj.get("keys")),
    );
    let output_var_name = str_any(obj, &["outputVarName", "output_var_name", "varName", "var_name"])
        .unwrap_or_default();
    let output_constant = obj
        .get("outputConstant")
        .or_else(|| obj.get("output_constant"))
        .or_else(|| obj.get("constant"))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let position = obj
        .get("position")
        .and_then(val_as_u32)
        .unwrap_or(4);
    let depth = obj
        .get("depth")
        .and_then(val_as_u32)
        .unwrap_or(2);
    let order = obj
        .get("order")
        .or_else(|| obj.get("insertionOrder"))
        .and_then(Value::as_i64)
        .unwrap_or(78) as i32;
    let manual_only = obj
        .get("manualOnly")
        .or_else(|| obj.get("manual_only"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let read_chat_vars = obj
        .get("readChatVars")
        .or_else(|| obj.get("read_chat_vars"))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let read_tag_mode = match str_any(obj, &["readTagMode", "read_tag_mode"])
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "include" => "include".into(),
        "exclude" => "exclude".into(),
        _ => String::new(),
    };
    let read_tags = parse_string_list(obj.get("readTags").or_else(|| obj.get("read_tags")));

    let mut cycle_positions = parse_cycle_positions(
        obj.get("cyclePositions")
            .or_else(|| obj.get("cycle_positions"))
            .or_else(|| obj.get("cyclePosition"))
            .or_else(|| obj.get("cycle_position"))
            .or_else(|| obj.get("triggerFloor"))
            .or_else(|| obj.get("trigger_floor")),
        cycle_length,
    );
    if cycle_positions.is_empty() && !manual_only {
        cycle_positions.push(cycle_length.min(3).max(1));
    }

    Some(TheaterPersonaAnalyzerTask {
        id,
        enabled,
        display_name,
        cycle_positions,
        prompt_key,
        prompt_template,
        output_key,
        extra_keys,
        output_var_name,
        output_constant,
        position,
        depth,
        order,
        manual_only,
        read_chat_vars,
        read_tag_mode,
        read_tags,
    })
}

fn parse_cycle_positions(val: Option<&Value>, cycle_length: u32) -> Vec<u32> {
    let mut out = Vec::new();
    let max_pos = cycle_length.max(1);
    let mut push_pos = |raw: u32| {
        if raw == 0 {
            return;
        }
        let clamped = raw.min(max_pos);
        if !out.contains(&clamped) {
            out.push(clamped);
        }
    };
    match val {
        Some(Value::Array(arr)) => {
            for item in arr {
                if let Some(n) = val_as_u32(item) {
                    push_pos(n);
                }
            }
        }
        Some(Value::Number(_)) => {
            if let Some(n) = val.and_then(val_as_u32) {
                push_pos(n);
            }
        }
        Some(Value::String(s)) => {
            for part in s.split(|c: char| c == ',' || c == '，' || c.is_whitespace()) {
                if let Ok(n) = part.trim().parse::<u32>() {
                    push_pos(n);
                }
            }
        }
        _ => {}
    }
    out.sort_unstable();
    out
}

fn parse_format_protection(val: Option<&Value>) -> TheaterPersonaFormatProtection {
    let Some(obj) = val.and_then(Value::as_object) else {
        return TheaterPersonaFormatProtection::default();
    };
    TheaterPersonaFormatProtection {
        before_tags: parse_tag_list(obj.get("beforeTags").or_else(|| obj.get("before_tags"))),
        after_tags: parse_tag_list(obj.get("afterTags").or_else(|| obj.get("after_tags"))),
    }
}

fn parse_tag_list(val: Option<&Value>) -> Vec<String> {
    match val {
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .collect(),
        Some(Value::String(s)) => s
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(ToOwned::to_owned)
            .collect(),
        _ => Vec::new(),
    }
}

fn parse_string_list(val: Option<&Value>) -> Vec<String> {
    match val {
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .collect(),
        Some(Value::String(s)) => s
            .split(|c: char| c == ',' || c == '，' || c == '\n')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(ToOwned::to_owned)
            .collect(),
        _ => Vec::new(),
    }
}

fn str_any(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(s) = obj.get(*key).and_then(Value::as_str) {
            return Some(s.trim().to_string());
        }
    }
    None
}

fn val_as_u32(val: &Value) -> Option<u32> {
    match val {
        Value::Number(n) => n.as_u64().and_then(|v| u32::try_from(v).ok()),
        Value::String(s) => s.trim().parse::<u32>().ok(),
        _ => None,
    }
}

/// Idempotently strip duplicate LLM-emitted copies of `before_tags` / `after_tags`
/// and wrap `raw_output` with each `before_tag` on its own line above and each
/// `after_tag` on its own line below.
pub fn apply_format_protection(raw_output: &str, fp: &TheaterPersonaFormatProtection) -> String {
    let before: Vec<&str> = fp
        .before_tags
        .iter()
        .map(String::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let after: Vec<&str> = fp
        .after_tags
        .iter()
        .map(String::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if before.is_empty() && after.is_empty() {
        return raw_output.to_string();
    }

    let mut body = raw_output.replace("\r\n", "\n");
    // Strip exact standalone lines matching any configured before/after tag.
    let mut kept_lines: Vec<&str> = Vec::new();
    for line in body.lines() {
        let t = line.trim();
        if before.iter().any(|&tag| t == tag) || after.iter().any(|&tag| t == tag) {
            continue;
        }
        kept_lines.push(line);
    }
    body = kept_lines.join("\n");

    // Also strip any inline leading/trailing exact occurrences attached to text without newline.
    loop {
        let trimmed = body.trim();
        let mut changed = false;
        let mut next = trimmed.to_string();
        for &tag in &before {
            if let Some(rest) = next.strip_prefix(tag) {
                next = rest.trim().to_string();
                changed = true;
            }
        }
        for &tag in &after {
            if let Some(rest) = next.strip_suffix(tag) {
                next = rest.trim().to_string();
                changed = true;
            }
        }
        body = next;
        if !changed {
            break;
        }
    }

    let mut parts: Vec<String> = Vec::with_capacity(before.len() + 1 + after.len());
    for tag in before {
        parts.push(tag.to_string());
    }
    if !body.is_empty() {
        parts.push(body);
    }
    for tag in after {
        parts.push(tag.to_string());
    }
    parts.join("\n")
}

static PERSONA_CLICHE_REGEXES: std::sync::LazyLock<Vec<regex::Regex>> =
    std::sync::LazyLock::new(|| {
        // Fixed phrases & regex patterns common in AI-generated character analysis slop.
        const REGEX_CLICHES: &[&str] = &[
            r"某种难以言喻的",
            r"一丝难以察觉的",
            r"眼底闪过一丝[^，。；\n]{0,12}",
            r"悄然拨动了[^，。；\n]{0,10}心弦",
            r"心中泛起(?:一阵|一丝|层层)?涟漪",
            r"空气仿佛(?:在此刻)?凝固(?:了)?",
            r"心跳(?:不由自主地)?漏了一拍",
            r"仿佛要将[^，。；\n]{1,10}吞噬",
            r"像一笔[^，。；\n]{0,12}账",
            r"(?:情感|情绪|信任|好感)(?:账户|账本|天平|筹码|债务)",
            r"心理债务",
            r"无形的(?:拉扯感|丝线|枷锁)",
            r"微妙的拉扯感",
            r"强烈的宿命感",
            r"像羽毛般轻柔(?:地)?",
            r"暗流涌动",
        ];
        REGEX_CLICHES
            .iter()
            .map(|pat| regex::Regex::new(pat).expect("valid persona cliche regex"))
            .collect()
    });

/// Mechanical anti-cliché sanitizer for **persona analyzer output ONLY** (never touches
/// story prose). Strips repetitive AI-slop / accounting-metaphor / melodramatic filler
/// phrases idempotently and returns `(cleaned_text, removed_hit_count)`.
pub fn sanitize_persona_cliches(input: &str) -> (String, u32) {
    let mut text = input.replace("\r\n", "\n");
    let mut hits = 0u32;
    for re in PERSONA_CLICHE_REGEXES.iter() {
        let count = re.find_iter(&text).count() as u32;
        if count > 0 {
            hits += count;
            text = re.replace_all(&text, "").into_owned();
        }
    }

    // Clean punctuation artifacts left after phrase removal (idempotent).
    let cleaned_lines: Vec<String> = text
        .lines()
        .map(|line| {
            let mut s = line.to_string();
            for (from, to) in [
                ("，，", "，"),
                ("。。", "。"),
                ("、、", "、"),
                ("，。", "。"),
                ("：，", "："),
                ("；。", "。"),
                ("  ", " "),
            ] {
                while s.contains(from) {
                    s = s.replace(from, to);
                }
            }
            s.trim_end().to_string()
        })
        .collect();
    let mut collapsed = Vec::with_capacity(cleaned_lines.len());
    let mut prev_empty = false;
    for line in cleaned_lines {
        let is_empty = line.trim().is_empty();
        if is_empty && prev_empty {
            continue;
        }
        prev_empty = is_empty;
        collapsed.push(line);
    }
    (collapsed.join("\n").trim().to_string(), hits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_persona_cliches_uses_cached_regexes_and_is_idempotent() {
        let raw = "她眼底闪过一丝复杂，心中泛起一阵涟漪，像是情感账户里的心理债务，暗流涌动。保持客观记录。";
        let (cleaned, hits) = sanitize_persona_cliches(raw);
        assert_eq!(hits, 5);
        assert!(!cleaned.contains("眼底闪过"));
        assert!(!cleaned.contains("涟漪"));
        assert!(!cleaned.contains("情感账户"));
        assert!(!cleaned.contains("心理债务"));
        assert!(!cleaned.contains("暗流涌动"));
        assert!(cleaned.contains("保持客观记录。"));

        let (second, second_hits) = sanitize_persona_cliches(&cleaned);
        assert_eq!(second_hits, 0);
        assert_eq!(second, cleaned);
    }

    #[test]
    fn living_mind_discipline_notes_include_player_agency_and_anti_repetition() {
        let lite = living_mind_lite_persona_analyzer_config();
        let lite_note = resolve_effective_discipline_note(&lite).expect("lite note");
        assert!(lite_note.contains("绝不替{{user}}决定台词、动作或心理"));
        assert!(lite_note.contains("避免连续多轮重复相同的起手式、感官套话或微动作"));
        assert!(lite_note.chars().count() <= 160, "lite note length: {}", lite_note.chars().count());

        let deep = living_mind_deep_persona_analyzer_config();
        let deep_note = resolve_effective_discipline_note(&deep).expect("deep note");
        assert!(deep_note.contains("绝不替{{user}}决定台词、动作或心理"));
        assert!(deep_note.contains("避免连续多轮重复相同的起手式、感官套话或微动作"));
        assert!(deep_note.chars().count() <= 180, "deep note length: {}", deep_note.chars().count());
    }

    #[test]
    fn builtin_templates_explicitly_target_npcs_and_forbid_profiling_user() {
        for cfg in [
            default_universal_persona_analyzer_config(),
            living_mind_lite_persona_analyzer_config(),
            living_mind_deep_persona_analyzer_config(),
        ] {
            for task in &cfg.tasks {
                assert!(
                    task.prompt_template.contains("非玩家角色")
                        && task.prompt_template.contains("【角色名】"),
                    "task {} should explicitly require NPC-only 【角色名】 sections",
                    task.id
                );
                assert!(
                    task.prompt_template.contains("严禁侧写玩家")
                        || task.prompt_template.contains("严禁为玩家"),
                    "task {} should explicitly ban profiling {{user}}",
                    task.id
                );
            }
        }
    }
}
