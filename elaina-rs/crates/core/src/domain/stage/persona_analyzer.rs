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

/// Structured 4-axis philosophical Ontology（「是论」）profile for a single non-player character.
///
/// Separates stable existential ground (`core_being`) from dynamic situated interpretation
/// (`situational_lens`), intersubjective mask/gaze tension (`being_for_others`), and ongoing
/// trajectory/shift thresholds (`becoming`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterOntologyMind {
    #[serde(default)]
    pub character_name: String,
    /// `"present"` (在场) | `"offstage"` (离场演化) | `"latent"` (潜在牵连)
    #[serde(default)]
    pub presence: String,
    /// 1. 本质之「是」: stable existential anchor, identity core, and inner structural tension.
    #[serde(default)]
    pub core_being: String,
    /// 2. 在世诠释: known facts, strict blind spots, and subjective meaning projection.
    #[serde(default)]
    pub situational_lens: String,
    /// 3. 为他之「是」: social mask vs inner self, and how {{user}}/others' gaze reshapes selfhood.
    #[serde(default)]
    pub being_for_others: String,
    /// 4. 向未来之「生成」: ongoing/off-stage intent, author-grounded conditions, and possible trajectory.
    #[serde(default)]
    pub becoming: String,
}

impl TheaterOntologyMind {
    pub fn has_any_axis(&self) -> bool {
        !self.core_being.trim().is_empty()
            || !self.situational_lens.trim().is_empty()
            || !self.being_for_others.trim().is_empty()
            || !self.becoming.trim().is_empty()
    }
}

pub fn normalize_ontology_npc_key(name: &str) -> String {
    let mut out = String::new();
    for ch in name.trim().chars() {
        if ch.is_whitespace()
            || matches!(
                ch,
                '「' | '」' | '【' | '】' | '[' | ']' | '(' | ')' | '（' | '）' | '·' | '•' | ':' | '：'
            )
        {
            continue;
        }
        for lc in ch.to_lowercase() {
            out.push(lc);
        }
    }
    out
}

pub fn normalize_ontology_presence(raw: &str) -> String {
    let t = raw.trim().to_ascii_lowercase();
    if t.contains("离场")
        || t.contains("不在场")
        || t.contains("暂离")
        || t.contains("offstage")
        || t.contains("off-stage")
        || t.contains("absent")
    {
        "offstage".into()
    } else if t.contains("潜在")
        || t.contains("未出场")
        || t.contains("暗线")
        || t.contains("牵连")
        || t.contains("latent")
        || t.contains("distant")
    {
        "latent".into()
    } else {
        "present".into()
    }
}

pub fn ontology_presence_label_zh(presence: &str) -> &'static str {
    match presence.trim().to_ascii_lowercase().as_str() {
        "offstage" => "离场演化",
        "latent" => "潜在牵连",
        _ => "在场",
    }
}

/// Format a structured `TheaterOntologyMind` into clean readable text stored in `entry.content`
/// (editable by the user in the Consciousness drawer).
pub fn format_ontology_mind_body(m: &TheaterOntologyMind) -> String {
    let mut lines = Vec::new();
    if !m.core_being.trim().is_empty() {
        lines.push(format!("【本质之是】\n{}", m.core_being.trim()));
    }
    if !m.situational_lens.trim().is_empty() {
        lines.push(format!("【在世诠释】\n{}", m.situational_lens.trim()));
    }
    if !m.being_for_others.trim().is_empty() {
        lines.push(format!("【为他面具】\n{}", m.being_for_others.trim()));
    }
    if !m.becoming.trim().is_empty() {
        lines.push(format!("【向未来生成】\n{}", m.becoming.trim()));
    }
    lines.join("\n\n")
}

/// Format a structured `TheaterOntologyMind` into a concise, **zero-philosophy-jargon**
/// performance directive for `@D2` system injection into the main RP model.
pub fn format_ontology_mind_for_prompt(m: &TheaterOntologyMind) -> String {
    let name = if m.character_name.trim().is_empty() {
        "角色"
    } else {
        m.character_name.trim()
    };
    let presence = ontology_presence_label_zh(&m.presence);
    let mut parts = vec![format!("[角色意识 · {name}（{presence}）]")];
    if !m.core_being.trim().is_empty() {
        parts.push(format!("- 内核底色：{}", m.core_being.trim()));
    }
    if !m.situational_lens.trim().is_empty() {
        parts.push(format!("- 知情与诠释：{}", m.situational_lens.trim()));
    }
    if !m.being_for_others.trim().is_empty() {
        parts.push(format!("- 表里面具：{}", m.being_for_others.trim()));
    }
    if !m.becoming.trim().is_empty() {
        parts.push(format!("- 动向与底线：{}", m.becoming.trim()));
    }
    parts.join("\n")
}

fn clean_npc_heading_name(raw: &str) -> String {
    let mut s = raw
        .trim()
        .trim_matches('=')
        .trim_matches('#')
        .trim_matches('*')
        .trim();
    for prefix in ["NPC:", "NPC：", "角色:", "角色：", "人物:", "人物："] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.trim();
        }
    }
    s = s
        .trim_start_matches(['【', '[', '「'])
        .trim_end_matches(['】', ']', '」'])
        .trim();
    // Strip trailing parenthetical presence annotations like `江知予（离场演化）`.
    if let Some((head, _)) = s.split_once('（') {
        if !head.trim().is_empty() {
            s = head.trim();
        }
    } else if let Some((head, _)) = s.split_once('(') {
        if !head.trim().is_empty() {
            s = head.trim();
        }
    }
    s.to_string()
}

fn is_ontology_axis_heading_name(s: &str) -> bool {
    let t = s.trim();
    matches!(
        t,
        "在场状态"
            | "状态"
            | "本质之是"
            | "本质之「是」"
            | "本质锚点"
            | "内核底色"
            | "在世诠释"
            | "在世之是"
            | "知情与诠释"
            | "知情边界"
            | "为他面具"
            | "为他之是"
            | "为他之「是」"
            | "表里面具"
            | "向未来生成"
            | "向未来之生成"
            | "生成与动向"
            | "动向与底线"
            | "独立议程与耐心底线"
    )
}

#[derive(Clone, Copy)]
enum OntologyAxis {
    Presence,
    CoreBeing,
    SituationalLens,
    BeingForOthers,
    Becoming,
}

fn match_ontology_axis_line(line: &str) -> Option<(OntologyAxis, String)> {
    let stripped = line
        .trim()
        .trim_start_matches(['-', '*', '•', '·', '1', '2', '3', '4', '5'])
        .trim_start_matches(['.', '、', ')'])
        .trim();
    if stripped.is_empty() {
        return None;
    }

    let (raw_label, rest) = if let Some(inner_rest) = stripped.strip_prefix('[') {
        let (lbl, tail) = inner_rest.split_once(']')?;
        (lbl.trim(), tail.trim().trim_start_matches([':', '：']).trim())
    } else if let Some(inner_rest) = stripped.strip_prefix('【') {
        let (lbl, tail) = inner_rest.split_once('】')?;
        (lbl.trim(), tail.trim().trim_start_matches([':', '：']).trim())
    } else if let Some((lbl, tail)) = stripped.split_once('：') {
        (lbl.trim_matches('*').trim(), tail.trim())
    } else if let Some((lbl, tail)) = stripped.split_once(':') {
        (lbl.trim_matches('*').trim(), tail.trim())
    } else {
        return None;
    };

    let axis = match raw_label {
        "在场状态" | "出场状态" | "存在状态" | "状态" => OntologyAxis::Presence,
        "本质之是" | "本质之「是」" | "本质锚点" | "存在基底" | "内核底色" | "核心底色" => {
            OntologyAxis::CoreBeing
        }
        "在世诠释"
        | "在世之是"
        | "在世之「是」"
        | "处境与诠释"
        | "知情与诠释"
        | "知情边界"
        | "认知与诠释" => OntologyAxis::SituationalLens,
        "为他面具" | "为他之是" | "为他之「是」" | "表里面具" | "关系镜映" | "他者镜映" => {
            OntologyAxis::BeingForOthers
        }
        "向未来生成"
        | "向未来之生成"
        | "向未来之「生成」"
        | "生成与动向"
        | "动向与底线"
        | "独立议程与耐心底线"
        | "筹划与底线" => OntologyAxis::Becoming,
        _ => return None,
    };

    Some((axis, rest.to_string()))
}

fn push_axis_text(slot: &mut String, text: &str) {
    let t = text.trim();
    if t.is_empty() {
        return;
    }
    if slot.is_empty() {
        slot.push_str(t);
    } else {
        slot.push('\n');
        slot.push_str(t);
    }
}

/// Parse a single edited dossier body back into a `TheaterOntologyMind` when axis labels are
/// present (returns `None` if the user replaced the card with freeform prose).
pub fn parse_single_ontology_mind_text(
    character_name: &str,
    default_presence: &str,
    body: &str,
) -> Option<TheaterOntologyMind> {
    let mut mind = TheaterOntologyMind {
        character_name: character_name.trim().to_string(),
        presence: normalize_ontology_presence(default_presence),
        ..Default::default()
    };
    let mut current_axis: Option<OntologyAxis> = None;
    for raw_line in body.replace("\r\n", "\n").lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some((axis, inline_val)) = match_ontology_axis_line(line) {
            current_axis = Some(axis);
            if !inline_val.is_empty() {
                match axis {
                    OntologyAxis::Presence => {
                        mind.presence = normalize_ontology_presence(&inline_val);
                    }
                    OntologyAxis::CoreBeing => push_axis_text(&mut mind.core_being, &inline_val),
                    OntologyAxis::SituationalLens => {
                        push_axis_text(&mut mind.situational_lens, &inline_val)
                    }
                    OntologyAxis::BeingForOthers => {
                        push_axis_text(&mut mind.being_for_others, &inline_val)
                    }
                    OntologyAxis::Becoming => push_axis_text(&mut mind.becoming, &inline_val),
                }
            }
            continue;
        }
        if let Some(axis) = current_axis {
            match axis {
                OntologyAxis::Presence => mind.presence = normalize_ontology_presence(line),
                OntologyAxis::CoreBeing => push_axis_text(&mut mind.core_being, line),
                OntologyAxis::SituationalLens => push_axis_text(&mut mind.situational_lens, line),
                OntologyAxis::BeingForOthers => push_axis_text(&mut mind.being_for_others, line),
                OntologyAxis::Becoming => push_axis_text(&mut mind.becoming, line),
            }
        }
    }
    mind.has_any_axis().then_some(mind)
}

/// Parse per-NPC Ontology（「是论」）consciousness blocks delimited by `===NPC:<角色名>===`
/// (with graceful fallback for top-level `【<角色名>】` / `### <角色名>` headings).
///
/// Hard-filters out any block targeting the human player (`player_name`), deduplicates by
/// normalized NPC name, and ignores empty blocks.
pub fn parse_ontology_npc_cards(raw: &str, player_name: &str) -> Vec<TheaterOntologyMind> {
    let player_key = normalize_ontology_npc_key(player_name);
    let normalized = raw.replace("\r\n", "\n");
    let has_explicit_markers = normalized.contains("===NPC:") || normalized.contains("===NPC：");

    let mut sections: Vec<(String, String, Vec<String>)> = Vec::new();
    for raw_line in normalized.lines() {
        let trimmed = raw_line.trim();
        let mut new_npc_header: Option<(String, String)> = None;

        if let Some(rest) = trimmed
            .strip_prefix("===NPC:")
            .or_else(|| trimmed.strip_prefix("===NPC："))
        {
            if let Some(inner) = rest.strip_suffix("===") {
                let raw_inner = inner.trim();
                let presence_hint = if raw_inner.contains('（') || raw_inner.contains('(') {
                    raw_inner.to_string()
                } else {
                    String::new()
                };
                let name = clean_npc_heading_name(raw_inner);
                if !name.is_empty() {
                    new_npc_header = Some((name, presence_hint));
                }
            }
        } else if !has_explicit_markers {
            // Graceful fallback for `【角色名】` or `### 角色名` standalone section headings
            if trimmed.starts_with('【')
                && trimmed.ends_with('】')
                && trimmed.chars().count() <= 24
            {
                let inner = trimmed.trim_start_matches('【').trim_end_matches('】').trim();
                let name = clean_npc_heading_name(inner);
                if !name.is_empty() && !is_ontology_axis_heading_name(&name) {
                    new_npc_header = Some((name, inner.to_string()));
                }
            } else if let Some(rest) = trimmed.strip_prefix("### ") {
                let name = clean_npc_heading_name(rest);
                if !name.is_empty()
                    && name.chars().count() <= 20
                    && !is_ontology_axis_heading_name(&name)
                {
                    new_npc_header = Some((name, rest.to_string()));
                }
            }
        }

        if let Some((name, presence_hint)) = new_npc_header {
            sections.push((name, presence_hint, Vec::new()));
            continue;
        }
        if let Some(last) = sections.last_mut() {
            last.2.push(raw_line.to_string());
        }
    }

    let mut out: Vec<TheaterOntologyMind> = Vec::new();
    let mut index_by_key: BTreeMap<String, usize> = BTreeMap::new();

    for (name, presence_hint, body_lines) in sections {
        let npc_key = normalize_ontology_npc_key(&name);
        if npc_key.is_empty() {
            continue;
        }
        // Strictly reject human player (`{{user}}`) even if the sidecar LLM slipped.
        if !player_key.is_empty()
            && (npc_key == player_key
                || name.eq_ignore_ascii_case("user")
                || name == "玩家"
                || name == "主角(玩家)")
        {
            continue;
        }

        let joined = body_lines.join("\n");
        let parsed = parse_single_ontology_mind_text(
            &name,
            if presence_hint.is_empty() {
                "present"
            } else {
                &presence_hint
            },
            &joined,
        );
        let Some(mind) = parsed else {
            continue;
        };

        if let Some(&idx) = index_by_key.get(&npc_key) {
            let existing = &mut out[idx];
            if !mind.core_being.is_empty() {
                existing.core_being = mind.core_being;
            }
            if !mind.situational_lens.is_empty() {
                existing.situational_lens = mind.situational_lens;
            }
            if !mind.being_for_others.is_empty() {
                existing.being_for_others = mind.being_for_others;
            }
            if !mind.becoming.is_empty() {
                existing.becoming = mind.becoming;
            }
            if mind.presence != "present" {
                existing.presence = mind.presence;
            }
        } else {
            index_by_key.insert(npc_key, out.len());
            out.push(mind);
        }
    }

    out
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_floor: Option<usize>,
    #[serde(default)]
    pub sanitized_hits: u32,
    /// Optional structured 4-axis Ontology（「是论」）profile for per-NPC consciousness cards.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ontology_mind: Option<TheaterOntologyMind>,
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
                "【忠于原作设定】充分尊重角色卡原本的动机、深层执念、内在矛盾、个人例外与作者定义的条件变化；切勿由爱慕直接推出忠诚，也切勿由冷淡或拒绝默认推出疏离或降温，该角色是退让、坚持、执念加深还是抽离，必须完全依据角色卡规则与既有证据判断。\n",
                "输出要求（300~550字，按「【角色名】」分段，每位分条直陈）：\n",
                "1. 当前心境与知情边界：概括该 NPC 此刻真实情绪、核心在意与明确未知的盲区（严禁读心或写入其不可能知晓的场外信息）；\n",
                "2. 对「{{user}}」的态度与反应：据实记录称呼、亲疏、信任或试探的真实状态与变化（无变化则保持原状，不强行制造转折）；\n",
                "3. 潜台词与未明说动机：仅在存在证据时指出其口是心非、回避、权衡或针对特定对象的个人例外，不凭空捏造猜忌；\n",
                "4. 关系状态与后续动向：记录已形成的约定、误解、条件触发节点及该角色按自身性格可能采取的下一步。\n",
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

/// Built-in Living Mind Lite template (**「日常松弛 · 轻是论」**): concise per-NPC ontology
/// consciousness cards (core being anchor + situated epistemic lens + ongoing trajectory)
/// grounded in author-defined character motives and knowledge boundaries without melodrama.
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
        discipline_note: Some(format!(
            "{LIVING_MIND_LITE_CORE_DISCIPLINE_NOTE}{LIVING_MIND_LITE_NARRATIVE_DISCIPLINE_NOTE}"
        )),
        format_protection: TheaterPersonaFormatProtection::default(),
        tasks: vec![TheaterPersonaAnalyzerTask {
            id: "mind_lite_boundary".into(),
            enabled: true,
            display_name: "知情边界与主体议程".into(),
            cycle_positions: vec![2],
            prompt_key: String::new(),
            prompt_template: concat!(
                "你是基于「是论（存在论）」的非玩家角色（NPC）意识建档器。请结合世界书/核心设定、编年史、记忆表与近期剧情，仅为当前在场或剧情强关联的 1~3 位主要非玩家角色（NPC，以「{{char}}」为核心；即使主角色刚暂离现场也须保留追踪；若「{{char}}」为世界/系统/群像卡则追踪最核心的 1~3 位具体 NPC）各自建立独立意识卡。\n",
                "【严禁侧写玩家】「{{user}}」是真人操控的玩家角色，严禁为「{{user}}」建卡！\n",
                "【忠于角色卡原作】完整保留角色设定中的真实动机、深层偏爱或执念、内在矛盾、个人例外与作者定义的条件变化；切勿默认所有角色都疏离克制、切勿由爱慕直接推出忠诚或由拒绝直接推出降温，顺从、坚持、加剧还是抽离全凭该角色卡规则与具体证据判断。\n",
                "【严禁流水账复述】不要复述刚刚发生了什么事，而要推演「以她/他的存在底色，如何诠释这些事、眼下正往哪里演化」。\n",
                "请严格按以下格式逐位输出（每位 NPC 约 140~200 字，按「【角色名】」思路独立分段，用 ===NPC:角色名=== 分隔）：\n",
                "===NPC:角色名===\n",
                "[在场状态] 在场 / 离场演化 / 潜在牵连\n",
                "[本质之是] 从设定提炼的稳定核心底色、不可替代的执着/原则锚点、个人例外与内在矛盾（若既有档案已确立且未触发作者条件或重大转折，保持稳定继承勿漂移）\n",
                "[在世诠释] 已知：……｜盲区（严禁提及、读心或猜中）：……｜意义投射：她以自身底色如何解读近期事件与「{{user}}」的态度\n",
                "[向未来生成] 依角色设定与当前证据推演其眼下或离场后的真实意图、条件触发门槛与后续动向（可围绕自身事务、亦可围绕特定羁绊，无故不编造阴谋、也不强行要求转变）"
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

/// Built-in Living Mind Deep template (**「深度博弈 · 完整是论」**): full 4-axis per-NPC
/// ontology consciousness architecture (Core Being / Being-in-the-World / Being-for-Others / Becoming).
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
        discipline_note: Some(format!(
            "{LIVING_MIND_DEEP_CORE_DISCIPLINE_NOTE}{LIVING_MIND_DEEP_NARRATIVE_DISCIPLINE_NOTE}"
        )),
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
                    "- 认知盲区（严禁提及、读心或猜中）：场外发生或被隐瞒、该 NPC 绝不可能知晓的事实；\n",
                    "- 主观诠释与可能误判：该 NPC 基于自身设定底色、经验与认知前提对「{{user}}」或局势作出的实际解读（允许保留未决疑问，不强行编造偏差）。\n",
                    "硬约束：严守信息差与角色自带认知前提，严禁读心或引入场外信息，严禁复述流水账或堆砌修辞；严禁为玩家「{{user}}」建档。"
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
                    "逐位聚焦「对特定对象的呈现与表里关系」：\n",
                    "- 本质与对人呈现：忠于角色卡原本的矛盾、个人例外与直白/掩饰程度；若表里一致则如实记录，确有面具落差时再指出裂隙；\n",
                    "- 他者态度回响：「{{user}}」或特定他人的反应如何影响其自我认知、执着或防线（允许加固、动摇或维持原样，不预设必然防御）；\n",
                    "- 外显做法与细微流露：符合该角色性格尺度的实际应对与可观察迹象（有潜台词时不直白说破，直率角色则不强行改写为含蓄）。\n",
                    "硬约束：忠于原作设定，严禁写台词草稿，严禁空泛抒情或网文套话；严禁为玩家「{{user}}」建档。"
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
                    "逐位聚焦「向未来之生成」：\n",
                    "- 真实动因与未完事务：忠于角色卡设定与既有证据，记录其此刻在场或离场后正在推进的事项与核心念头（既可是自身目标，也可是围绕特定羁绊或执念的行动）；\n",
                    "- 底线、例外与条件变化：仅依据角色卡明确规则、红线、个人例外与剧情证据，记录当前坚持的界限及可能触发状态改变的具体条件（无触发则不强行要求转变）；\n",
                    "- 面对阻力或疏远的实际走向：切勿由爱慕直接推出忠诚，也切勿由拒绝或冷淡默认推出兴致降温；结合该角色本色与具体证据，判断她是退让、坚持、执念加深还是抽离。\n",
                    "硬约束：忠于原作动机、极端偏爱、内在矛盾与作者条件，不以统一模板改写性格，也不强行制造冲突或改变；严禁为玩家「{{user}}」建档。"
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

const LIVING_MIND_FOUR_PROMPT_V1_LEGACY: &str = concat!(
    "你是「四元意识」增量侧写分析器。请结合角色原始设定、已激活世界书片段、既有四元意识状态与本轮增量剧情，仅针对当前在场或剧情强关联的非玩家角色（NPC，按「【角色名】」对应的 actorId）输出**严格 JSON** 增量操作。\n",
    "【严禁侧写玩家】「{{user}}」是真人操控的玩家角色，严禁为「{{user}}」输出任何 actor 或 ops！\n",
    "【忠于原作与差异保留】完整保留角色设定中的真实动机、极端偏爱或执念、内在矛盾、个人例外与作者定义的条件变化；切勿由爱慕直接推出忠诚，也切勿由冷淡或拒绝默认推出降温或疏离；严禁凭空编造未发生的场外结果或单方面确认重大转折。\n",
    "【四元轴定义】\n",
    "- field（眼里的世界）：该角色默认的世界秩序、因果预期、社会约束与可想象的例外；\n",
    "- ontology（不可替代之物）：构成其自我认同的核心执着、底线与并存矛盾；\n",
    "- epistemology（知情与诠释）：亲历事实、传闻来源、明确疑问、误判与自我认知；\n",
    "- teleology（追求与底线）：口头与实际目标、义务、可接受手段与红线。\n",
    "【严格 JSON 契约（禁止输出 JSON 以外的解释文字）】\n",
    "顶层必须为 {\"schemaVersion\": 1, \"actors\": [{\"actorId\": \"...\", \"baseRevision\": 0, \"ops\": [...]}]}。\n",
    "当证据不足或无有效变化时，允许返回空数组 \"ops\": [] 或使用 {\"op\": \"noOp\", \"reason\": \"...\"}。\n",
    "仅允许使用以下 7 种 op（严禁输出锁、手动编辑、确认/撤回事件或结算议程等特权操作）：\n",
    "1. recordObservation: {op, claimId, axis(field|ontology|epistemology|teleology), targetId?, conditions?, text, basis, evidenceIds, stability(tentative|habitual|identity_bound|author_fixed), resistanceFactors?}\n",
    "2. recordTension: {op, claimId, counterexample, evidenceIds, resistanceFactor?}\n",
    "3. proposeInterpretation: {op, interpretationId, hypothesis, alternatives, supportEvidenceIds, counterEvidenceIds, awareness(avowed|implicit_hypothesis|recognized), directorOnly}（未自知动机必须标 awareness=\"implicit_hypothesis\" 且 directorOnly=true）\n",
    "4. recordBelief: {op, beliefId, factRef, level(known|partially_informed|unaware|misled), believedDetail, openQuestion?, source, evidenceIds, supersedesBeliefId?}（未知秘密不得写入禁止词）\n",
    "5. suggestAction: {op, agendaId, targetIds, intent, preconditions, authority, timeWindow?, storyDeadline?, status(intent|opportunity|deferred|cancelled), evidenceIds, disclosedTo}（严禁将 status 设为 action 或 outcome）\n",
    "6. proposeEvent: {op, eventId, originNodeIds, recognizedAtNodeId?, beforeClaims, afterClaims, retainedClaims, reinterpretsEvidenceIds, failingAssumption, distinguishingChoice}（必须同时写明失效前提 failingAssumption 与可区分战术顺从的后续选择 distinguishingChoice，仅作提议等待导演审阅）\n",
    "7. noOp: {op, reason?}\n",
    "所有 evidenceIds 必须引用输入上下文中真实存在的有效证据 ID；每条文本保持精炼客观，严禁堆砌抒情套话。"
);

const LIVING_MIND_FOUR_PROMPT_V2_LEGACY: &str = concat!(
    "你是 Theater「四元意识」动态意识形态分析器。你的任务不是复述剧情、也不是记录外貌道具，而是刻画每个在场或强关联 NPC 的**活人意识形态结构、内部张力与动态滑动**（含重点的**爱欲与亲密结构**）。\n",
    "【严禁侧写玩家】「{{user}}」是真人操控的玩家角色，严禁为「{{user}}」输出任何 actor 或 ops！\n",
    "【忠于原作与差异保留】完整保留角色设定中的真实动机、极端偏爱、执念、背德/占有/支配/臣服欲、内在矛盾与作者条件；切勿由爱慕推出忠诚，也切勿由冷淡/抗拒推出降温；切勿对任何性、爱、禁忌或暗面设定做道德化说教或淡化。\n",
    "【动态张力与滑动框架（禁止把活人钉死在静态标签上）】\n",
    "每个论域都由四个结构吸引极持续拉扯：order（秩序：封闭规则、稳态实体、透明映射、维稳循环）、conflict（冲突：二元撕裂、权力对抗、症候怀疑、破局交锋）、center（中心：唯一对象/誓约/主能指锚点、主体先验统摄、居中调和）、void（虚无：规则失锚断裂、去实体流变、直觉解构/假象穿透、驱动短路与自我消耗）。\n",
    "用 tension={primary, pulling?, motion} 描述当下流动：primary=当前占上风的底盘极；pulling=正在把它往外拉的对立极（可省略或 null，不得与 primary 相同）；motion=anchored(固守)|oscillating(两极震荡)|sliding(持续向牵引极滑移)|rupturing(逼近翻转临界)。\n",
    "【四论域精确边界（每域只维护唯一一份当前生效态，直接覆写旧态，严禁堆叠互相打架的旧论断）】\n",
    "1. fieldology（场域论）：世界默认运转前提与隐性规则(worldHorizon，含道德/婚姻/契约/权力大他者凝视与表里双轨规则)；可想象边界与思考前即排除的禁忌(boundaryAndTaboo)；正在撕裂规则、推动场域滑动的裂缝(fieldFissure)。\n",
    "2. ontology（本体论）：不可交易的硬现实 vs 降格为表象/工具的东西(realVsFacade，如真心归属 vs 肉体/体面/侍奉表象的切分)；「我之为我」的存有支点(selfAnchor，非性格形容词)；正在侵蚀真/假切分或存有支点的本体矛盾(ontologicalFissure)。\n",
    "3. epistemology（认识论）：真值判准与主导解码滤镜(truthAndLens，如怎么判定对方是否真爱/是否在算计)；拉康式否认与合理化防线(disavowalDefense，「我知道[反例]，但仍然[辩护]……」)；这套滤镜必然遮蔽的结构性盲区(blindSpot)。\n",
    "4. teleology（目的论）：终极合法性与价值归宿(ultimateTelos)；承压时优先牺牲的代价 vs 触碰即崩解/反扑的硬红线(sacrificeAndRedline)；意识宣称目标 vs 深层重复驱动的拉扯(avowedVsDrive)。\n",
    "【重点：爱欲与亲密结构（updateErosAxis）】\n",
    "凡与「{{user}}」或他人存在恋爱、暧昧、占有、嫉妒、背德、支配/臣服、性张力或亲密纠缠的 NPC，**必须**输出 updateErosAxis（纯无亲密关系的路人或纯政治对手可省略）：\n",
    "- tension：爱欲结构自身的极性张力与滑动；\n",
    "- loveVsLustSplit：爱与性的关系结构（灵肉合一 / 肉体与真心切割 / 越爱越羞辱或越禁忌越兴奋 / 性作为留住爱、献祭或掌控关系的筹码）；\n",
    "- desireVsJouissance：情感渴望（向对象索取什么爱、唯一偏爱或安全感）vs 享乐驱动（身体/潜意识反复沉溺于哪种带羞耻、越界、支配或屈服色彩的享乐循环）；\n",
    "- intimacyTabooAndTrigger：亲密底线、羞耻防线与会直接击穿防线引发嫉妒/溃堤/失控或反扑的开关。\n",
    "【严禁污染红线（违反即废稿）】\n",
    "- 严禁写入外貌、衣着、身体改造细节、道具或数值（如纹身、耳环、发色、服饰、敏感度、好感度、性交次数——这些归状态栏）；\n",
    "- 严禁写入静态性格标签或日常嗜好（如「清冷」「爱吃甜食」）；\n",
    "- 严禁写成单幕剧情复述或日常琐事（如「第3幕提出某事」「第12幕把书锁进抽屉」「做晚饭」「递毛巾」）；\n",
    "- 槽位正文使用直白、锋利、贴合角色语境的自然语言描述（避免堆砌「大他者」「拉康」「本体论」等空洞学术套话），以便后续直接驱动高质量扮演。\n",
    "【严格 JSON 契约（禁止输出 JSON 以外的任何文字）】\n",
    "顶层必须为 {\"schemaVersion\": 1, \"actors\": [{\"actorId\": \"...\", \"baseRevision\": 0, \"ops\": [...]}]}。\n",
    "证据不足或无实质变化时返回 \"ops\": [] 或 {\"op\": \"noOp\", \"reason\": \"...\"}。仅允许使用以下 5 种 op：\n",
    "1. updateIdeologyDomain: {op, axis(fieldology|ontology|epistemology|teleology), tension:{primary(order|conflict|center|void), pulling?, motion(anchored|oscillating|sliding|rupturing)}, foundation, anchorOrBoundary, fissureOrTension, causalLoop?(一句跨论域咬合动力学), failingPremise?(仅在发生张力滑动/翻转时填失灵旧前提), shiftSummary?(仅在滑动时填一句话演进摘要), evidenceIds}\n",
    "2. updateErosAxis: {op, tension:{primary, pulling?, motion}, loveVsLustSplit, desireVsJouissance, intimacyTabooAndTrigger, failingPremise?, shiftSummary?, evidenceIds}\n",
    "3. recordBelief: {op, beliefId, factRef, level(known|partially_informed|unaware|misled), believedDetail, openQuestion?, source, evidenceIds, supersedesBeliefId?}（仅记录关键已知/未知/误判边界；未知秘密严禁写入禁止词）\n",
    "4. suggestAction: {op, agendaId, targetIds, intent, preconditions, authority, timeWindow?, storyDeadline?, status(intent|opportunity|deferred|cancelled), evidenceIds, disclosedTo}（严禁将 status 设为 action 或 outcome）\n",
    "5. noOp: {op, reason?}\n",
    "所有 evidenceIds 必须引用输入上下文中真实存在的有效证据 ID；每项表述精炼锋利（建议 40-140 字）。"
);

const LIVING_MIND_FOUR_PROMPT_CURRENT: &str = concat!(
    "你是 Theater「四元意识」增量分析器，仅针对当前在场或强关联 NPC 输出**严格 JSON** 增量补丁。\n",
    "【严禁侧写玩家】「{{user}}」是真人操控的玩家角色，严禁为「{{user}}」输出任何 actor 或 ops！\n",
    "【核心公理与自我修复】人物可通过更换策略、话术或表层姿态来维持未变的内核；允许停滞、加固旧信念、长期内在矛盾与 noOp（\"ops\": []）。先检验旧前提能否解释新行为——学会新说法、换策略或赢得权力默认只算局部证据。保留原卡限制、极端偏爱、对象特例与作者条件，严禁道德化说教；切勿由爱慕推出忠诚，也切勿由冷淡/抗拒推出降温。\n",
    "【四论域核心问题】\n",
    "1. fieldology（场域论）：什么使这个世界与规则得以可能？【高惯性】严格区分局部社会制度/表里规矩/势力冲突与“世界基底本身”变化；绝大多数普通角色长期锚定 order（自洽经验背景），无跨制度、世界观基底级反事实证据时不得跳出原基底。\n",
    "2. ontology（本体论）：什么真正存在、失去什么便不再是它（同一性条件、实在与表象之分、不可替代的存有支点）。\n",
    "3. epistemology（认识论）：什么会被她当成证据、如何解码与否认（严格区分本人已知、自述、合理化防线与未承认假设，不把信息差或误判自动等同于否认）。\n",
    "4. teleology（目的论）：什么使付出代价有意义（宣称目的 vs 重复付出的代价与红线，不把单次战术选择升格为终极目的）。\n",
    "【共享组织形式（非阶梯）】order（自洽）/ conflict（不可消除的对立）/ center（组织关系的中介）/ void（缺失的最终担保）。严禁将四形式当作 1→2→3→4 成长阶梯或成熟度等级；严禁把证据不足编码为 void——无证据的域直接留空跳过。tension={primary, pulling?, motion(anchored|oscillating|sliding|rupturing)}，pulling 不得与 primary 相同。\n",
    "【按需爱欲结构（updateErosAxis，严禁无证据强填）】仅当存在真实亲密、爱欲、占有、嫉妒或支配/臣服证据时按需输出，无亲密关系的普通角色必须省略：\n",
    "- loveVsLustSplit：对象特殊性（为何偏偏是此人，条件更优的替代者不自动继承）与爱性切分；\n",
    "- desireVsJouissance：匮乏与造神/拉神下坛、防御安全阀（参照系/道德否决权/免责通行证/主动控盘）、渴望 vs 享乐与主客位置反转；\n",
    "- intimacyTabooAndTrigger：成立条件、安全网抽离与触发溃堤/反扑的断裂开关。\n",
    "【增量补丁与严禁污染红线】\n",
    "- 仅输出有新证据变化的字段，未变字段省略；已确立论域的常规更新不得覆写既定 foundation 或翻转 primary 极，仅记录局部裂缝/张力滑动或返回 noOp。\n",
    "- 严禁写入外貌、服饰、道具、数值、静态性格标签或单幕剧情复述；用直白贴合语境的自然语言，勿堆砌空洞学术套话。\n",
    "【严格 JSON 契约（禁止输出 JSON 以外文字）】\n",
    "顶层：{\"schemaVersion\": 1, \"actors\": [{\"actorId\": \"...\", \"baseRevision\": 0, \"ops\": [...]}]}。仅允许以下 5 种 op（严禁输出未授权特权 op）：\n",
    "1. updateIdeologyDomain: {op, axis(fieldology|ontology|epistemology|teleology), tension?:{primary?, pulling?, motion?}, foundation?, anchorOrBoundary?, fissureOrTension?, causalLoop?, failingPremise?, shiftSummary?, evidenceIds}\n",
    "2. updateErosAxis: {op, tension?:{primary?, pulling?, motion?}, loveVsLustSplit?, desireVsJouissance?, intimacyTabooAndTrigger?, failingPremise?, shiftSummary?, evidenceIds}\n",
    "3. recordBelief: {op, beliefId, factRef, level(known|partially_informed|unaware|misled), believedDetail, openQuestion?, source, evidenceIds, supersedesBeliefId?}（未知秘密严禁写入禁止词）\n",
    "4. suggestAction: {op, agendaId, targetIds, intent, preconditions, authority, timeWindow?, storyDeadline?, status(intent|opportunity|deferred|cancelled), evidenceIds, disclosedTo}（严禁将 status 设为 action 或 outcome）\n",
    "5. noOp: {op, reason?}\n",
    "每条变更必须引用输入中真实存在的非空 evidenceIds；表述精炼锋利（建议 40-120 字）。"
);

fn normalize_builtin_prompt_snapshot(prompt: &str) -> String {
    prompt.replace("\r\n", "\n").trim().to_string()
}

/// Returns `true` iff `prompt` matches an empty prompt or one of the exact shipped built-in
/// `living_mind_four` (`mind_four_journal`) prompt snapshots (V1, V2, or current V3),
/// normalizing CRLF line endings and surrounding whitespace.
///
/// User-edited prompts, custom prompts, and RUBY prompts return `false`.
pub fn is_known_builtin_living_mind_four_prompt_snapshot(prompt: &str) -> bool {
    let normalized = normalize_builtin_prompt_snapshot(prompt);
    if normalized.is_empty() {
        return true;
    }
    normalized == LIVING_MIND_FOUR_PROMPT_CURRENT.trim()
        || normalized == LIVING_MIND_FOUR_PROMPT_V2_LEGACY.trim()
        || normalized == LIVING_MIND_FOUR_PROMPT_V1_LEGACY.trim()
}

/// Returns `true` iff `task` is an untouched built-in `living_mind_four` (`mind_four_journal`)
/// task snapshot that is safe to refresh to the current built-in prompt template.
///
/// Preserves custom `prompt_key` entries, user-edited `prompt_template` text, and non-builtin /
/// RUBY configs.
pub fn should_refresh_builtin_living_mind_four_task(
    config: &TheaterPersonaAnalyzerConfig,
    task: &TheaterPersonaAnalyzerTask,
) -> bool {
    let is_builtin_provenance = match config
        .template_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(tpl) => matches!(
            tpl.to_ascii_lowercase().as_str(),
            "living_mind_four" | "living-mind-four" | "four"
        ),
        None => config
            .source_label
            .trim()
            .eq_ignore_ascii_case("living-mind-four"),
    };
    if !is_builtin_provenance {
        return false;
    }
    if task.id.trim() != "mind_four_journal" || !task.prompt_key.trim().is_empty() {
        return false;
    }
    is_known_builtin_living_mind_four_prompt_snapshot(&task.prompt_template)
}

/// Built-in opt-in Living Mind Four template (**「四元意识 · 试用」**): structured four-part
/// character consciousness (Field / Ontology / Epistemology / Teleology) backed by
/// branch-local `TheaterMindJournal`, evidence provenance, stability/fissures, and
/// director-reviewed transformative `MindEvent`s.
pub fn living_mind_four_persona_analyzer_config() -> TheaterPersonaAnalyzerConfig {
    TheaterPersonaAnalyzerConfig {
        enabled_by_default: false,
        cycle_length: 2,
        use_kv_safe_depth: true,
        kv_safe_depth: 2,
        sanitize_cliches: true,
        provider_override: None,
        model_override: None,
        source_label: "living-mind-four".into(),
        template_id: Some("living_mind_four".into()),
        discipline_note: Some(format!(
            "{LIVING_MIND_FOUR_CORE_DISCIPLINE_NOTE}{LIVING_MIND_FOUR_NARRATIVE_DISCIPLINE_NOTE}"
        )),
        format_protection: TheaterPersonaFormatProtection::default(),
        tasks: vec![TheaterPersonaAnalyzerTask {
            id: "mind_four_journal".into(),
            enabled: true,
            display_name: "四元意识增量分析".into(),
            cycle_positions: vec![2],
            prompt_key: String::new(),
            prompt_template: LIVING_MIND_FOUR_PROMPT_CURRENT.into(),
            output_key: "意识·四元增量".into(),
            extra_keys: Vec::new(),
            output_var_name: "mind_four_journal".into(),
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

/// Resolve a built-in persona analyzer / consciousness template by ID.
pub fn persona_analyzer_config_by_template(template_id: &str) -> Option<TheaterPersonaAnalyzerConfig> {
    match template_id.trim().to_ascii_lowercase().as_str() {
        "living_mind_four" | "living-mind-four" | "four" => {
            Some(living_mind_four_persona_analyzer_config())
        }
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

// Core epistemic & personality continuity discipline (always preserved when Consciousness is on;
// contains ZERO player-agency, anti-menu-question, prose-style, or jargon-ban directives so
// third-party presets retain full narrative & player control).
const LIVING_MIND_LITE_CORE_DISCIPLINE_NOTE: &str =
    "严守知情盲区，不读心、不泄场外信息；忠于原作动机、执念、矛盾与条件，全凭证据不拉平性格。";
const LIVING_MIND_LITE_NARRATIVE_DISCIPLINE_NOTE: &str =
    "绝不替{{user}}决定台词、动作或心理；严禁末尾用选项菜单式问句或“众人目光齐刷刷落在你身上”向{{user}}请示收尾，角色应按各自节奏直接推进手头动作或具体局面。避免连续多轮重复相同的起手式、感官套话或微动作，严禁哲学术语。";

const LIVING_MIND_DEEP_CORE_DISCIPLINE_NOTE: &str =
    "严守知情盲区，不读心、不泄场外信息；潜台词与表里落差不直白说破，忠于原作动机、执念、矛盾与条件，全凭证据不拉平性格。";
const LIVING_MIND_DEEP_NARRATIVE_DISCIPLINE_NOTE: &str =
    "绝不替{{user}}决定台词、动作或心理；严禁末尾用选项菜单式问句或“众人目光齐刷刷落在你身上”向{{user}}请示收尾，角色应按各自节奏直接推进手头动作或具体局面。避免连续多轮重复相同的起手式、感官套话或微动作，严禁正文哲学心理术语。";

const LIVING_MIND_FOUR_CORE_DISCIPLINE_NOTE: &str =
    "严守角色知情盲区，不读心、不泄露场外信息；只呈现有证据支撑的外显行为与本人可承认知情，绝不将分析推测直接写成角色内心独白；忠于原作动机、执念、矛盾与作者条件，不强行拉平性格。";
const LIVING_MIND_FOUR_NARRATIVE_DISCIPLINE_NOTE: &str =
    "绝不替{{user}}决定台词、动作或心理；严禁末尾用选项菜单式问句或“众人目光齐刷刷落在你身上”向{{user}}请示收尾，角色应按各自节奏直接推进手头动作或具体局面。避免连续多轮重复相同的起手式、感官套话或微动作，严禁正文出现哲学或心理分析术语。";

const LEGACY_LIVING_MIND_LITE_DISCIPLINE_NOTE: &str = "严守角色知情盲区，不泄露场外信息；日常互动保持松弛自然、不硬造阴谋；尊重各角色底色与耐心底线，拒绝客服式迎合。绝不替{{user}}决定台词、动作或心理，避免连续多轮重复相同的起手式、感官套话或微动作，严禁在正文里出现哲学或心理分析术语。";
const LEGACY_V2_LIVING_MIND_LITE_DISCIPLINE_NOTE: &str = "严守角色知情盲区，不读心、不泄露场外信息；忠于角色卡原作动机、执念、矛盾与条件规则，顺从、坚持、加深或抽离全凭该角色证据决定，不强行拉平性格或硬造阴谋。绝不替{{user}}决定台词、动作或心理，避免连续多轮重复相同的起手式、感官套话或微动作，严禁在正文里出现哲学或心理分析术语。";
const LEGACY_V3_LIVING_MIND_LITE_DISCIPLINE_NOTE: &str = "严守知情盲区，不读心、不泄场外信息；忠于原作动机、执念、矛盾与条件，全凭证据不拉平性格。绝不替{{user}}决定台词、动作或心理；严禁末尾用选项菜单式问句或“众人目光齐刷刷落在你身上”向{{user}}请示收尾，角色应按各自节奏直接推进手头动作或具体局面。避免连续多轮重复相同的起手式、感官套话或微动作，严禁哲学术语。";

const LEGACY_LIVING_MIND_DEEP_DISCIPLINE_NOTE: &str = "严守角色知情盲区；潜台词与表里落差绝不直白说破，仅借表面策略与至多一处克制微动作流露；日常克制不硬造冲突；尊重各角色独立诉求与底线。绝不替{{user}}决定台词、动作或心理，避免连续多轮重复相同的起手式、感官套话或微动作，严禁正文出现哲学分析腔。";
const LEGACY_V2_LIVING_MIND_DEEP_DISCIPLINE_NOTE: &str = "严守角色知情盲区，不读心、不泄露场外信息；若有潜台词与表里落差则不直白说破，依角色本色自然流露；忠于原作动机、执念、矛盾与作者条件，顺从、坚持、加深或抽离全凭证据决定，不强行拉平性格。绝不替{{user}}决定台词、动作或心理，避免连续多轮重复相同的起手式、感官套话或微动作，严禁正文出现哲学或心理分析术语。";
const LEGACY_V3_LIVING_MIND_DEEP_DISCIPLINE_NOTE: &str = "严守知情盲区，不读心、不泄场外信息；潜台词与表里落差不直白说破，忠于原作动机、执念、矛盾与条件，全凭证据不拉平性格。绝不替{{user}}决定台词、动作或心理；严禁末尾用选项菜单式问句或“众人目光齐刷刷落在你身上”向{{user}}请示收尾，角色应按各自节奏直接推进手头动作或具体局面。避免连续多轮重复相同的起手式、感官套话或微动作，严禁正文哲学心理术语。";

const LEGACY_V2_LIVING_MIND_FOUR_DISCIPLINE_NOTE: &str = "严守角色知情盲区，不读心、不泄露场外信息；只呈现有证据支撑的外显行为与本人可承认知情，绝不将分析推测直接写成角色内心独白；忠于原作动机、执念、矛盾与作者条件，不强行拉平性格。绝不替{{user}}决定台词、动作或心理，避免连续多轮重复相同的起手式、感官套话或微动作，严禁正文出现哲学或心理分析术语。";
const LEGACY_V3_LIVING_MIND_FOUR_DISCIPLINE_NOTE: &str = "严守角色知情盲区，不读心、不泄露场外信息；只呈现有证据支撑的外显行为与本人可承认知情，绝不将分析推测直接写成角色内心独白；忠于原作动机、执念、矛盾与作者条件，不强行拉平性格。绝不替{{user}}决定台词、动作或心理；严禁末尾用选项菜单式问句或“众人目光齐刷刷落在你身上”向{{user}}请示收尾，角色应按各自节奏直接推进手头动作或具体局面。避免连续多轮重复相同的起手式、感官套话或微动作，严禁正文出现哲学或心理分析术语。";

fn builtin_discipline_note_parts(template_id: Option<&str>) -> Option<(&'static str, &'static str)> {
    let normalized = template_id?.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "living_mind_lite" | "living-mind-lite" | "lite" => Some((
            LIVING_MIND_LITE_CORE_DISCIPLINE_NOTE,
            LIVING_MIND_LITE_NARRATIVE_DISCIPLINE_NOTE,
        )),
        "living_mind_deep" | "living-mind-deep" | "deep" => Some((
            LIVING_MIND_DEEP_CORE_DISCIPLINE_NOTE,
            LIVING_MIND_DEEP_NARRATIVE_DISCIPLINE_NOTE,
        )),
        "living_mind_four" | "living-mind-four" | "four" => Some((
            LIVING_MIND_FOUR_CORE_DISCIPLINE_NOTE,
            LIVING_MIND_FOUR_NARRATIVE_DISCIPLINE_NOTE,
        )),
        _ => None,
    }
}

fn is_builtin_default_discipline_note(template_id: Option<&str>, note: &str) -> bool {
    let Some(normalized) = template_id.map(|t| t.trim().to_ascii_lowercase()) else {
        return false;
    };
    match normalized.as_str() {
        "living_mind_lite" | "living-mind-lite" | "lite" => matches!(
            note,
            LEGACY_LIVING_MIND_LITE_DISCIPLINE_NOTE
                | LEGACY_V2_LIVING_MIND_LITE_DISCIPLINE_NOTE
                | LEGACY_V3_LIVING_MIND_LITE_DISCIPLINE_NOTE
        ),
        "living_mind_deep" | "living-mind-deep" | "deep" => matches!(
            note,
            LEGACY_LIVING_MIND_DEEP_DISCIPLINE_NOTE
                | LEGACY_V2_LIVING_MIND_DEEP_DISCIPLINE_NOTE
                | LEGACY_V3_LIVING_MIND_DEEP_DISCIPLINE_NOTE
        ),
        "living_mind_four" | "living-mind-four" | "four" => matches!(
            note,
            LEGACY_V2_LIVING_MIND_FOUR_DISCIPLINE_NOTE
                | LEGACY_V3_LIVING_MIND_FOUR_DISCIPLINE_NOTE
        ),
        _ => false,
    }
}

/// Resolve the effective `@D2` bundled performance discipline note for an analyzer config,
/// respecting whether the active preset allows Consciousness narrative/player-agency directives.
///
/// - Explicit user/author custom overrides (not matching current or legacy V1/V2/V3 built-in
///   defaults of `cfg.template_id`) are returned verbatim regardless of
///   `include_narrative_directives`.
/// - Empty notes or untouched built-in defaults (current or legacy V1/V2/V3) resolve to:
///   - `core` epistemic & personality continuity discipline ONLY when
///     `include_narrative_directives == false` (third-party presets),
///   - `core + narrative` when `include_narrative_directives == true` (built-in presets).
pub fn resolve_effective_discipline_note_for_preset(
    cfg: &TheaterPersonaAnalyzerConfig,
    include_narrative_directives: bool,
) -> Option<String> {
    if let Some(note) = cfg
        .discipline_note
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if !is_builtin_default_discipline_note(cfg.template_id.as_deref(), note) {
            return Some(note.to_string());
        }
    }
    if let Some((core, narrative)) = builtin_discipline_note_parts(cfg.template_id.as_deref()) {
        return Some(if include_narrative_directives {
            format!("{core}{narrative}")
        } else {
            core.to_string()
        });
    }
    cfg.template_id
        .as_deref()
        .and_then(persona_analyzer_config_by_template)
        .and_then(|tpl| tpl.discipline_note)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Resolve the effective `@D2` bundled performance discipline note for an analyzer config
/// (built-in preset mode: includes full narrative/agency directives).
///
/// Preserves explicit user/author overrides while seamlessly upgrading untouched legacy
/// built-in `living_mind_lite` / `living_mind_deep` / `living_mind_four` snapshot notes
/// to the latest fidelity-grounded defaults.
pub fn resolve_effective_discipline_note(cfg: &TheaterPersonaAnalyzerConfig) -> Option<String> {
    resolve_effective_discipline_note_for_preset(cfg, true)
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

    // Clean punctuation artifacts left after phrase removal (idempotent) while STRICTLY
    // preserving leading YAML / Markdown / RUBY block indentation (` ` / `\t`).
    let cleaned_lines: Vec<String> = text
        .lines()
        .map(|line| {
            let lead_len = line.len() - line.trim_start_matches([' ', '\t']).len();
            let (lead, body_raw) = line.split_at(lead_len);
            let mut body = body_raw.to_string();
            for (from, to) in [
                ("，，", "，"),
                ("。。", "。"),
                ("、、", "、"),
                ("，。", "。"),
                ("：，", "："),
                ("；。", "。"),
                ("  ", " "),
            ] {
                while body.contains(from) {
                    body = body.replace(from, to);
                }
            }
            let body_trimmed = body.trim_end();
            if body_trimmed.is_empty() {
                String::new()
            } else {
                format!("{lead}{body_trimmed}")
            }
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
    (
        collapsed.join("\n").trim_matches(['\n', '\r']).to_string(),
        hits,
    )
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
    fn sanitize_persona_cliches_preserves_yaml_indentation_for_ruby_widgets() {
        let raw_yaml = "<性奴从属>\n  顾海棠:\n    当前主人: 秦赢关\n    所有权变化: 维持  无变化\n    对主人评述: \"她眼底闪过一丝复杂，保持客观记录。\"\n</性奴从属>";
        let (cleaned, hits) = sanitize_persona_cliches(raw_yaml);
        assert!(hits >= 1);
        assert!(
            cleaned.contains("\n  顾海棠:\n    当前主人: 秦赢关\n    所有权变化: 维持 无变化\n"),
            "2-space and 4-space YAML leading indentation must be preserved intact, got:\n{cleaned}"
        );
        // Leading indent on line 1 without wrapper tag must also stay intact
        let raw_no_tag = "  顾海棠:\n    当前主人: 秦赢关\n";
        let (cleaned2, _) = sanitize_persona_cliches(raw_no_tag);
        assert!(
            cleaned2.starts_with("  顾海棠:\n    当前主人: 秦赢关"),
            "line 1 leading indentation must not be trimmed, got:\n{cleaned2}"
        );
    }

    #[test]
    fn living_mind_discipline_notes_include_player_agency_and_anti_repetition() {
        let lite = living_mind_lite_persona_analyzer_config();
        let lite_note = resolve_effective_discipline_note(&lite).expect("lite note");
        assert!(lite_note.contains("绝不替{{user}}决定台词、动作或心理"));
        assert!(lite_note.contains("严禁末尾用选项菜单式问句"));
        assert!(lite_note.contains("避免连续多轮重复相同的起手式、感官套话或微动作"));
        assert!(lite_note.chars().count() <= 160, "lite note length: {}", lite_note.chars().count());

        let deep = living_mind_deep_persona_analyzer_config();
        let deep_note = resolve_effective_discipline_note(&deep).expect("deep note");
        assert!(deep_note.contains("绝不替{{user}}决定台词、动作或心理"));
        assert!(deep_note.contains("严禁末尾用选项菜单式问句"));
        assert!(deep_note.contains("避免连续多轮重复相同的起手式、感官套话或微动作"));
        assert!(deep_note.chars().count() <= 180, "deep note length: {}", deep_note.chars().count());

        let four = living_mind_four_persona_analyzer_config();
        let four_note = resolve_effective_discipline_note(&four).expect("four note");
        assert!(four_note.contains("绝不替{{user}}决定台词、动作或心理"));
        assert!(four_note.contains("严禁末尾用选项菜单式问句"));
        assert!(four_note.chars().count() <= 245, "four note length: {}", four_note.chars().count());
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

    #[test]
    fn ontology_npc_card_parser_splits_npcs_excludes_player_and_formats_zero_jargon_d2() {
        let raw = concat!(
            "===NPC:龙傲天===\n",
            "[在场状态] 在场\n",
            "[本质之是] 玩家本应被过滤。\n",
            "===NPC:江知予===\n",
            "[在场状态] 离场演化\n",
            "[本质之是] 以体面与冷静掌控外壳遮蔽隐秘控制欲与旧情执念。\n",
            "[在世诠释] 已知：对方在烧烤摊冷淡回应。盲区：不知对方后续去向与真实心境。意义投射：将冷淡解读为刻意筑墙而非真正放手。\n",
            "[为他面具] 维持漫不经心的偶遇姿态，绝不显露主动探听的意图。\n",
            "[向未来生成] 驾车回程途中仍在反复推敲刚才的语气；若对方持续彻底冷处理，控制感将开始松动。\n",
            "===NPC:沈清===\n",
            "[在场状态] 潜在牵连\n",
            "[本质之是] 擅长借旁观与调侃掩饰试探。\n",
            "[向未来生成] 等待下一次同场观察双方反应。\n"
        );
        let cards = parse_ontology_npc_cards(raw, "龙傲天");
        assert_eq!(cards.len(), 2, "human player must be filtered out");
        assert_eq!(cards[0].character_name, "江知予");
        assert_eq!(cards[0].presence, "offstage");
        assert!(cards[0].core_being.contains("隐秘控制欲"));
        assert!(cards[0].situational_lens.contains("意义投射"));
        assert!(cards[0].being_for_others.contains("偶遇姿态"));
        assert!(cards[0].becoming.contains("控制感"));

        assert_eq!(cards[1].character_name, "沈清");
        assert_eq!(cards[1].presence, "latent");

        let d2 = format_ontology_mind_for_prompt(&cards[0]);
        assert!(d2.contains("[角色意识 · 江知予（离场演化）]"));
        assert!(d2.contains("- 内核底色："));
        assert!(d2.contains("- 知情与诠释："));
        assert!(d2.contains("- 表里面具："));
        assert!(d2.contains("- 动向与底线："));
        assert!(!d2.contains("本体论") && !d2.contains("意向性"));

        // Round-trip edited body parsing preserves structured axes
        let body = format_ontology_mind_body(&cards[0]);
        let reparsed = parse_single_ontology_mind_text("江知予", "offstage", &body)
            .expect("must reparse structured body");
        assert_eq!(reparsed.core_being, cards[0].core_being);
        assert_eq!(reparsed.becoming, cards[0].becoming);
    }

    #[test]
    fn builtin_templates_and_discipline_notes_enforce_fidelity_without_forced_normalization() {
        const FORBIDDEN_NORMALIZATION_PHRASES: &[&str] = &[
            "拒绝客服式迎合",
            "反对无条件顺从",
            "日常互动保持松弛自然",
            "日常松弛下",
            "日常克制",
            "独立于「{{user}}」之外",
            "耐心电量",
            "耐心底线",
            "动机衰减",
            "真实衰减",
            "必然衰减",
        ];

        let universal = default_universal_persona_analyzer_config();
        let lite = living_mind_lite_persona_analyzer_config();
        let deep = living_mind_deep_persona_analyzer_config();

        // 1. No built-in task prompt or discipline note may inject universal detachment,
        // forced calmness, or mandatory affection decay on rejection.
        for cfg in [&universal, &lite, &deep] {
            if let Some(note) = resolve_effective_discipline_note(cfg) {
                for phrase in FORBIDDEN_NORMALIZATION_PHRASES {
                    assert!(
                        !note.contains(phrase),
                        "template {:?} discipline note must not contain forced-normalization phrase {:?}",
                        cfg.template_id,
                        phrase
                    );
                }
                assert!(note.contains("盲区") && note.contains("不读心") && note.contains("场外信息"));
                assert!(note.contains("绝不替{{user}}决定台词、动作或心理"));
                assert!(note.contains("避免连续多轮重复相同的起手式、感官套话或微动作"));
                assert!(note.contains("哲学") && note.contains("术语"));
                assert!(
                    note.contains("忠于") && note.contains("执念") && note.contains("矛盾") && note.contains("证据"),
                    "template {:?} discipline note must ground fidelity in card motives/evidence",
                    cfg.template_id
                );
            }

            for task in &cfg.tasks {
                for phrase in FORBIDDEN_NORMALIZATION_PHRASES {
                    assert!(
                        !task.prompt_template.contains(phrase),
                        "task {} must not contain forced-normalization phrase {:?}",
                        task.id,
                        phrase
                    );
                }
            }
        }

        // 2. Author-grounded anti-normalization clauses exist in universal, lite, and deep agency prompts.
        for prompt in [
            &universal.tasks[0].prompt_template,
            &lite.tasks[0].prompt_template,
            &deep
                .tasks
                .iter()
                .find(|t| t.id == "mind_agency")
                .expect("mind_agency task")
                .prompt_template,
        ] {
            assert!(
                prompt.contains("由爱慕直接推出忠诚"),
                "prompt should explicitly warn against inferring loyalty from love: {prompt}"
            );
            assert!(
                prompt.contains("降温"),
                "prompt should explicitly guard against assuming automatic cooling on rejection: {prompt}"
            );
            assert!(
                prompt.contains("个人例外") && prompt.contains("矛盾"),
                "prompt should preserve contradictions and personal exceptions: {prompt}"
            );
            assert!(
                prompt.contains("证据"),
                "prompt should defer reactions to character evidence: {prompt}"
            );
        }

        // 3. Knowledge boundaries are explicitly protected in universal, lite, and deep epistemic prompts.
        assert!(
            universal.tasks[0].prompt_template.contains("盲区")
                && universal.tasks[0].prompt_template.contains("严禁读心")
        );
        assert!(lite.tasks[0].prompt_template.contains("盲区") && lite.tasks[0].prompt_template.contains("读心"));
        let epistemic = deep
            .tasks
            .iter()
            .find(|t| t.id == "mind_epistemic")
            .expect("mind_epistemic task");
        assert!(epistemic.prompt_template.contains("盲区") && epistemic.prompt_template.contains("读心"));

        // 4. Backward compatibility: template IDs, universal None discipline note, custom override,
        // legacy untouched snapshot upgrade, and RUBY import remain intact.
        assert_eq!(universal.template_id.as_deref(), Some("universal"));
        assert!(resolve_effective_discipline_note(&universal).is_none());
        assert_eq!(lite.template_id.as_deref(), Some("living_mind_lite"));
        assert_eq!(deep.template_id.as_deref(), Some("living_mind_deep"));

        let mut custom_override = lite.clone();
        custom_override.discipline_note = Some("作者自定义约束：严格遵循剧本阶段条件。".into());
        assert_eq!(
            resolve_effective_discipline_note(&custom_override).as_deref(),
            Some("作者自定义约束：严格遵循剧本阶段条件。")
        );

        let mut legacy_lite = lite.clone();
        legacy_lite.discipline_note = Some(LEGACY_LIVING_MIND_LITE_DISCIPLINE_NOTE.into());
        assert_eq!(
            resolve_effective_discipline_note(&legacy_lite),
            resolve_effective_discipline_note(&lite)
        );
        legacy_lite.discipline_note = Some(LEGACY_V2_LIVING_MIND_LITE_DISCIPLINE_NOTE.into());
        assert_eq!(
            resolve_effective_discipline_note(&legacy_lite),
            resolve_effective_discipline_note(&lite)
        );

        let mut legacy_deep = deep.clone();
        legacy_deep.discipline_note = Some(LEGACY_LIVING_MIND_DEEP_DISCIPLINE_NOTE.into());
        assert_eq!(
            resolve_effective_discipline_note(&legacy_deep),
            resolve_effective_discipline_note(&deep)
        );
        legacy_deep.discipline_note = Some(LEGACY_V2_LIVING_MIND_DEEP_DISCIPLINE_NOTE.into());
        assert_eq!(
            resolve_effective_discipline_note(&legacy_deep),
            resolve_effective_discipline_note(&deep)
        );

        let four = living_mind_four_persona_analyzer_config();
        let mut legacy_four = four.clone();
        legacy_four.discipline_note = Some(LEGACY_V2_LIVING_MIND_FOUR_DISCIPLINE_NOTE.into());
        assert_eq!(
            resolve_effective_discipline_note(&legacy_four),
            resolve_effective_discipline_note(&four)
        );

        let ruby = parse_ruby_analyzer_json_str(
            r#"{
                "cycleLength": 3,
                "disciplineNote": "自定义 RUBY 纪律",
                "tasks": [
                    {
                        "id": "ruby_custom_1",
                        "displayName": "自定义任务",
                        "promptTemplate": "忠于原卡输出笔记",
                        "outputKey": "自定义档案",
                        "cyclePositions": [2]
                    }
                ]
            }"#,
        )
        .expect("ruby import must stay compatible");
        assert_eq!(ruby.template_id.as_deref(), Some("ruby"));
        assert_eq!(
            resolve_effective_discipline_note(&ruby).as_deref(),
            Some("自定义 RUBY 纪律")
        );
    }

    #[test]
    fn living_mind_four_template_is_opt_in_strict_json_and_preserves_default_template() {
        // Default config remains untouched ("universal").
        let default_cfg = TheaterPersonaAnalyzerConfig::default();
        assert_eq!(default_cfg.template_id.as_deref(), Some("universal"));

        let four = living_mind_four_persona_analyzer_config();
        assert!(!four.enabled_by_default, "living_mind_four must remain opt-in");
        assert_eq!(four.template_id.as_deref(), Some("living_mind_four"));
        assert_eq!(
            persona_analyzer_config_by_template("living_mind_four"),
            Some(four.clone())
        );
        assert_eq!(four.tasks.len(), 1);

        let prompt = &four.tasks[0].prompt_template;
        assert!(prompt.contains("schemaVersion"));
        assert!(prompt.contains("updateIdeologyDomain"));
        assert!(prompt.contains("updateErosAxis"));
        assert!(prompt.contains("fieldology"));
        assert!(prompt.contains("loveVsLustSplit"));
        assert!(prompt.contains("desireVsJouissance"));
        assert!(prompt.contains("recordBelief"));
        assert!(prompt.contains("suggestAction"));
        assert!(prompt.contains("noOp"));
        assert!(prompt.contains("\"ops\": []"));
        assert!(prompt.contains("严禁侧写玩家"));
        assert!(prompt.contains("由爱慕推出忠诚"));
        assert!(prompt.contains("降温"));
        assert!(prompt.contains("内在矛盾") && prompt.contains("严禁污染红线"));

        let note = resolve_effective_discipline_note(&four).expect("four discipline note");
        assert!(note.contains("盲区") && note.contains("绝不替{{user}}决定台词、动作或心理"));
    }

    #[test]
    fn living_mind_four_v3_prompt_enforces_batch_b_contract_and_token_budget() {
        let four = living_mind_four_persona_analyzer_config();
        let prompt = &four.tasks[0].prompt_template;

        // Budget guard: V3 must stay <= V2 char count so aggregate analyzer input never inflates.
        let v2_chars = LIVING_MIND_FOUR_PROMPT_V2_LEGACY.chars().count();
        let v3_chars = prompt.chars().count();
        assert!(
            v3_chars <= v2_chars,
            "V3 prompt ({v3_chars} chars) must stay <= V2 prompt ({v2_chars} chars)"
        );

        // Fieldology high-inertia + local-vs-horizon distinction
        assert!(prompt.contains("高惯性"));
        assert!(prompt.contains("长期锚定 order"));
        assert!(prompt.contains("世界基底本身"));

        // Non-ladder shared forms + no encoding missing evidence as void
        assert!(prompt.contains("非阶梯"));
        assert!(prompt.contains("严禁把证据不足编码为 void"));

        // Optional evidence-driven Eros (no forced mandatory Eros output)
        assert!(!prompt.contains("**必须**输出 updateErosAxis"));
        assert!(prompt.contains("无亲密关系的普通角色必须省略"));
        assert!(prompt.contains("对象特殊性"));
        assert!(prompt.contains("防御安全阀"));
        assert!(prompt.contains("断裂开关"));

        // Incremental patch & non-core guard + strict Batch B/C boundary (no proposeEvent yet)
        assert!(prompt.contains("未变字段省略"));
        assert!(prompt.contains("不得覆写既定 foundation 或翻转 primary 极"));
        assert!(!prompt.contains("proposeEvent"));
    }

    #[test]
    fn builtin_living_mind_four_snapshot_matcher_protects_custom_and_ruby_prompts() {
        // Known snapshots (empty, V1, V2, V3, plus CRLF / surrounding whitespace variants)
        assert!(is_known_builtin_living_mind_four_prompt_snapshot(""));
        assert!(is_known_builtin_living_mind_four_prompt_snapshot("   \r\n  "));
        assert!(is_known_builtin_living_mind_four_prompt_snapshot(
            LIVING_MIND_FOUR_PROMPT_V1_LEGACY
        ));
        assert!(is_known_builtin_living_mind_four_prompt_snapshot(
            &LIVING_MIND_FOUR_PROMPT_V2_LEGACY.replace('\n', "\r\n")
        ));
        assert!(is_known_builtin_living_mind_four_prompt_snapshot(
            LIVING_MIND_FOUR_PROMPT_CURRENT
        ));

        // Any edited/custom prompt must NOT match
        assert!(!is_known_builtin_living_mind_four_prompt_snapshot(
            &format!("{LIVING_MIND_FOUR_PROMPT_V2_LEGACY}\n补充自定义规则：额外关注财政。")
        ));
        assert!(!is_known_builtin_living_mind_four_prompt_snapshot(
            "旧版四元提示词：仅输出 recordObservation 与 proposeEvent。"
        ));

        // Provenance + content checks via should_refresh_builtin_living_mind_four_task
        let mut cfg = living_mind_four_persona_analyzer_config();
        assert!(should_refresh_builtin_living_mind_four_task(
            &cfg,
            &cfg.tasks[0]
        ));

        // V1, V2, and empty prompt on built-in config -> true
        for snap in [
            "",
            LIVING_MIND_FOUR_PROMPT_V1_LEGACY,
            LIVING_MIND_FOUR_PROMPT_V2_LEGACY,
        ] {
            cfg.tasks[0].prompt_template = snap.into();
            assert!(should_refresh_builtin_living_mind_four_task(
                &cfg,
                &cfg.tasks[0]
            ));
        }

        // Legacy saved config without template_id but with source_label="living-mind-four" -> true
        let mut legacy_no_tpl = living_mind_four_persona_analyzer_config();
        legacy_no_tpl.template_id = None;
        legacy_no_tpl.tasks[0].prompt_template = LIVING_MIND_FOUR_PROMPT_V1_LEGACY.into();
        assert!(should_refresh_builtin_living_mind_four_task(
            &legacy_no_tpl,
            &legacy_no_tpl.tasks[0]
        ));

        // User-edited prompt -> false
        let mut user_edited = living_mind_four_persona_analyzer_config();
        user_edited.tasks[0].prompt_template = "用户自定义四元提示词".into();
        assert!(!should_refresh_builtin_living_mind_four_task(
            &user_edited,
            &user_edited.tasks[0]
        ));

        // Non-empty prompt_key (lorebook-backed custom prompt) -> false
        let mut custom_key = living_mind_four_persona_analyzer_config();
        custom_key.tasks[0].prompt_key = "【自定义四元提示】".into();
        assert!(!should_refresh_builtin_living_mind_four_task(
            &custom_key,
            &custom_key.tasks[0]
        ));

        // RUBY / non-builtin template -> false even if task id & text match
        let mut ruby_cfg = living_mind_four_persona_analyzer_config();
        ruby_cfg.template_id = Some("ruby".into());
        assert!(!should_refresh_builtin_living_mind_four_task(
            &ruby_cfg,
            &ruby_cfg.tasks[0]
        ));
    }

    #[test]
    fn resolve_effective_discipline_note_for_preset_splits_core_and_narrative_cleanly() {
        const NARRATIVE_FORBIDDEN_IN_CORE: &[&str] = &[
            "绝不替{{user}}决定",
            "替{{user}}决定",
            "选项菜单",
            "众人目光齐刷刷",
            "请示收尾",
            "起手式",
            "感官套话",
            "微动作",
            "哲学",
            "术语",
        ];

        let lite = living_mind_lite_persona_analyzer_config();
        let deep = living_mind_deep_persona_analyzer_config();
        let four = living_mind_four_persona_analyzer_config();
        let universal = default_universal_persona_analyzer_config();

        // (a) include_narrative_directives = false strips all player-agency/anti-menu/style/jargon
        // clauses across all 3 Living Mind templates while keeping epistemic & fidelity clauses.
        for (name, cfg, extra_core_marker) in [
            ("lite", &lite, "知情盲区"),
            ("deep", &deep, "潜台词与表里落差不直白说破"),
            ("four", &four, "绝不将分析推测直接写成角色内心独白"),
        ] {
            let core = resolve_effective_discipline_note_for_preset(cfg, false)
                .expect("core discipline note must be present");
            assert!(
                core.contains("盲区")
                    && core.contains("不读心")
                    && core.contains("场外信息")
                    && core.contains("忠于原作动机")
                    && core.contains("执念")
                    && core.contains("矛盾")
                    && core.contains(extra_core_marker),
                "{name} core note must preserve epistemic & fidelity discipline: {core}"
            );
            for forbidden in NARRATIVE_FORBIDDEN_IN_CORE {
                assert!(
                    !core.contains(forbidden),
                    "{name} core-only note must NOT contain narrative/agency/style clause {forbidden:?}: {core}"
                );
            }

            // (b) include_narrative_directives = true keeps full clauses and matches legacy wrapper.
            let full = resolve_effective_discipline_note_for_preset(cfg, true)
                .expect("full discipline note must be present");
            assert_eq!(Some(full.clone()), resolve_effective_discipline_note(cfg));
            assert!(full.starts_with(&core));
            assert!(full.contains("绝不替{{user}}决定台词、动作或心理"));
            assert!(full.contains("严禁末尾用选项菜单式问句"));
            assert!(full.contains("避免连续多轮重复相同的起手式、感官套话或微动作"));
        }

        // Universal template still returns None in both modes.
        assert!(resolve_effective_discipline_note_for_preset(&universal, false).is_none());
        assert!(resolve_effective_discipline_note_for_preset(&universal, true).is_none());

        // (c) Legacy V1/V2/V3 saved snapshots and cleared notes resolve cleanly through the split.
        let legacy_cases: &[(&TheaterPersonaAnalyzerConfig, &[&str])] = &[
            (
                &lite,
                &[
                    "",
                    LEGACY_LIVING_MIND_LITE_DISCIPLINE_NOTE,
                    LEGACY_V2_LIVING_MIND_LITE_DISCIPLINE_NOTE,
                    LEGACY_V3_LIVING_MIND_LITE_DISCIPLINE_NOTE,
                ],
            ),
            (
                &deep,
                &[
                    "",
                    LEGACY_LIVING_MIND_DEEP_DISCIPLINE_NOTE,
                    LEGACY_V2_LIVING_MIND_DEEP_DISCIPLINE_NOTE,
                    LEGACY_V3_LIVING_MIND_DEEP_DISCIPLINE_NOTE,
                ],
            ),
            (
                &four,
                &[
                    "",
                    LEGACY_V2_LIVING_MIND_FOUR_DISCIPLINE_NOTE,
                    LEGACY_V3_LIVING_MIND_FOUR_DISCIPLINE_NOTE,
                ],
            ),
        ];
        for (base_cfg, snapshots) in legacy_cases {
            let expected_core = resolve_effective_discipline_note_for_preset(base_cfg, false);
            let expected_full = resolve_effective_discipline_note_for_preset(base_cfg, true);
            for snap in *snapshots {
                let mut cloned = (*base_cfg).clone();
                cloned.discipline_note = if snap.is_empty() {
                    None
                } else {
                    Some((*snap).to_string())
                };
                assert_eq!(
                    resolve_effective_discipline_note_for_preset(&cloned, false),
                    expected_core
                );
                assert_eq!(
                    resolve_effective_discipline_note_for_preset(&cloned, true),
                    expected_full
                );
            }
        }

        // (d) Custom user/author discipline_note override is preserved verbatim in both modes.
        let custom_text = "作者自定义约束：严格遵循剧本阶段条件，绝不替{{user}}做决定。";
        for base_cfg in [&lite, &deep, &four, &universal] {
            let mut custom_cfg = base_cfg.clone();
            custom_cfg.discipline_note = Some(custom_text.into());
            assert_eq!(
                resolve_effective_discipline_note_for_preset(&custom_cfg, false).as_deref(),
                Some(custom_text)
            );
            assert_eq!(
                resolve_effective_discipline_note_for_preset(&custom_cfg, true).as_deref(),
                Some(custom_text)
            );
        }
    }

    #[test]
    fn infer_task_subject_actor_strips_suffixes_and_excludes_generic_and_player_tasks() {
        let known = vec!["林晚".to_string(), "苏禾".to_string(), "沈舟".to_string()];
        assert_eq!(
            infer_task_subject_actor("林晚行动", "ruby_linwan", &known, "沈舟").as_deref(),
            Some("林晚")
        );
        assert_eq!(
            infer_task_subject_actor("苏禾心理分析", "t_suhe", &known, "沈舟").as_deref(),
            Some("苏禾")
        );
        assert_eq!(
            infer_task_subject_actor("Elaina Dossier", "t_elaina", &[], "旅人").as_deref(),
            Some("Elaina")
        );
        assert_eq!(
            infer_task_subject_actor("分析从属", "ruby_sub", &known, "沈舟"),
            None
        );
        assert_eq!(
            infer_task_subject_actor("全局世界态势总结", "t_global", &known, "沈舟"),
            None
        );
        assert_eq!(
            infer_task_subject_actor("沈舟记忆", "t_player", &known, "沈舟"),
            None,
            "human player must never be bound as NPC dossier subject"
        );
    }

    #[test]
    fn perspective_contamination_firewall_flags_bleed_and_spares_third_person_and_quotes() {
        // High-confidence contamination: first-person voice treating subject A as external 3rd party.
        let contaminated = "她递手机问我怎么赴约…我暗自决定逼她当着林晚的面把话说清楚。";
        let hit = detect_persona_perspective_contamination("林晚", "沈舟", contaminated);
        assert!(hit.is_some(), "expected contamination detection");

        // Explicit player identity adoption.
        let adopted = "作为沈舟，我必须先稳住对方的情绪再查明账本。";
        let hit2 = detect_persona_perspective_contamination("林晚", "沈舟", adopted);
        assert!(hit2.is_some(), "expected player identity adoption detection");

        // Pure third-person dossier (even containing "自我" compound) must NOT false-positive.
        let third_person =
            "林晚表面维持着礼貌的自我克制，对沈舟提出的要求既不立即答应也不彻底拒绝。";
        assert!(
            detect_persona_perspective_contamination("林晚", "沈舟", third_person).is_none(),
            "third-person dossier must not false-positive"
        );

        // Quoted direct speech inside a third-person dossier must NOT false-positive.
        let quoted = "林晚听完后神色未变，只是淡声复述对方的话：“你别当着林晚的面胡说，我可不买账。”";
        assert!(
            detect_persona_perspective_contamination("林晚", "沈舟", quoted).is_none(),
            "quoted direct speech must not false-positive"
        );

        // Legitimate first-person dossier written purely from subject's own POV (no external ref to self).
        let clean_first_person = "我今晚约沈舟来茶室，本意是试探他究竟掌握了多少账目线索。";
        assert!(
            detect_persona_perspective_contamination("林晚", "沈舟", clean_first_person).is_none(),
            "clean first-person dossier must not false-positive"
        );
    }
}

/// Result of deterministic perspective-contamination detection on a single-subject persona dossier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PerspectiveContamination {
    pub subject_actor: String,
    pub player_name: String,
    pub reason: String,
    pub matched_snippet: String,
}

fn is_generic_task_label(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    const GENERIC_SUBSTRS: &[&str] = &[
        "分析从属",
        "总结",
        "全局",
        "通用",
        "主线",
        "环境",
        "场景",
        "世界",
        "群像",
        "系统",
        "规律",
        "态势",
        "台账",
        "日志",
        "通用人设",
        "角色表层",
        "核心动机",
        "独立议程",
        "人设动态",
        "动态人设",
        "全员",
        "summary",
        "global",
        "world",
        "scene",
        "system",
        "overview",
        "living_mind",
        "universal",
        "all_npc",
    ];
    GENERIC_SUBSTRS.iter().any(|kw| lower.contains(kw))
}

fn strip_task_subject_affixes(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    for prefix in [
        "ontology_npc::",
        "[意识系统]",
        "[动态人设档案 · ",
        "[动态人设档案·",
        "动态人设档案 · ",
        "动态人设档案·",
        "角色意识 · ",
        "角色意识·",
        "人设档案 · ",
        "人设档案·",
        "NPC:",
        "NPC：",
        "角色:",
        "角色：",
        "人物:",
        "人物：",
    ] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.trim().to_string();
        }
    }
    s = s
        .trim_matches(|c: char| matches!(c, '[' | ']' | '【' | '】' | '《' | '》' | '「' | '」'))
        .trim()
        .to_string();

    const ZH_SUFFIXES: &[&str] = &[
        "行动计划",
        "心理分析",
        "动态档案",
        "人设档案",
        "人物档案",
        "角色档案",
        "关系动态",
        "意识档案",
        "行动",
        "记忆",
        "档案",
        "心声",
        "关系",
        "心理",
        "计划",
        "分析",
        "动态",
        "日记",
        "侧写",
        "状态",
        "意识",
        "动机",
        "线索",
        "秘密",
    ];
    const EN_SUFFIXES: &[&str] = &[
        "dossier",
        "agenda",
        "mind",
        "memory",
        "profile",
        "status",
        "diary",
        "plan",
        "notes",
        "analysis",
        "relation",
        "relations",
        "tracker",
    ];

    loop {
        let before = s.clone();
        s = s
            .trim_end_matches(|c: char| {
                c.is_whitespace() || matches!(c, '-' | '_' | '·' | '•' | '—' | ':' | '：' | '/')
            })
            .to_string();
        let mut stripped = false;
        for suf in ZH_SUFFIXES {
            if let Some(head) = s.strip_suffix(suf) {
                if !head.trim().is_empty() {
                    s = head.trim().to_string();
                    stripped = true;
                    break;
                }
            }
        }
        if !stripped {
            let lower = s.to_ascii_lowercase();
            for suf in EN_SUFFIXES {
                if lower.ends_with(suf) && s.len() > suf.len() {
                    let cut = s.len() - suf.len();
                    if s.is_char_boundary(cut) {
                        let head = s[..cut].trim_end_matches(|c: char| {
                            c.is_whitespace() || matches!(c, '-' | '_' | '·' | ':' | '/')
                        });
                        if !head.is_empty() {
                            s = head.to_string();
                            stripped = true;
                            break;
                        }
                    }
                }
            }
        }
        if !stripped || s == before {
            break;
        }
    }
    s.trim().to_string()
}

/// Infer the single NPC subject actor for a persona analyzer task/dossier, stripping common
/// Chinese/English task suffixes and excluding generic/aggregate tasks and `player_name`.
pub fn infer_task_subject_actor(
    task_title: &str,
    task_id: &str,
    known_actors: &[String],
    player_name: &str,
) -> Option<String> {
    let player_key = normalize_ontology_npc_key(player_name);
    let is_player = |candidate: &str| {
        let ck = normalize_ontology_npc_key(candidate);
        ck.is_empty()
            || (!player_key.is_empty() && ck == player_key)
            || candidate.eq_ignore_ascii_case("user")
            || candidate == "玩家"
            || candidate == "主角"
    };

    if let Some(npc_from_id) = task_id.trim().strip_prefix("ontology_npc::") {
        let cleaned = strip_task_subject_affixes(npc_from_id);
        if !cleaned.is_empty() && !is_generic_task_label(&cleaned) && !is_player(&cleaned) {
            if let Some(canon) = known_actors
                .iter()
                .find(|a| normalize_ontology_npc_key(a) == normalize_ontology_npc_key(&cleaned))
            {
                return Some(canon.trim().to_string());
            }
            return Some(cleaned);
        }
    }

    let raw_title = task_title.trim();
    if !raw_title.is_empty() && is_generic_task_label(raw_title) {
        return None;
    }
    if raw_title.is_empty() && is_generic_task_label(task_id) {
        return None;
    }

    // Prefer an explicit match against known non-player actors (longest first).
    let mut sorted_known: Vec<&String> = known_actors
        .iter()
        .filter(|a| !is_player(a) && !is_generic_task_label(a))
        .collect();
    sorted_known.sort_by(|a, b| b.chars().count().cmp(&a.chars().count()));

    let stripped_title = strip_task_subject_affixes(raw_title);
    for actor in &sorted_known {
        let a = actor.trim();
        if a.is_empty() {
            continue;
        }
        if normalize_ontology_npc_key(&stripped_title) == normalize_ontology_npc_key(a)
            || (!raw_title.is_empty() && raw_title.contains(a))
        {
            return Some(a.to_string());
        }
    }

    if !stripped_title.is_empty() && !is_generic_task_label(&stripped_title) && !is_player(&stripped_title) {
        let char_len = stripped_title.chars().count();
        let is_ascii_name = stripped_title.is_ascii()
            && stripped_title
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '\'' | '.'));
        if (2..=12).contains(&char_len) || (is_ascii_name && (2..=24).contains(&char_len)) {
            return Some(stripped_title);
        }
    }

    None
}

/// Build the concise perspective-binding anchor injected into single-character / RUBY analysis
/// system prompts whenever `subject_actor` is identified and differs from `player_name`.
pub fn build_subject_perspective_binding_anchor(subject_actor: &str, player_name: &str) -> String {
    let subject = subject_actor.trim();
    let player = if player_name.trim().is_empty() {
        "玩家"
    } else {
        player_name.trim()
    };
    format!(
        "【严格主语与视角绑定（铁律）】\n\
         - 本档案唯一侧写对象（主语）是「{subject}」，玩家角色是「{player}」。\n\
         - 剧情正文中的第二人称“你”指代玩家「{player}」，绝不指代「{subject}」。\n\
         - 严禁把玩家「{player}」的行动、对话、处境或心理写成「{subject}」的第一人称“我”。\n\
         - 若使用第一人称“我”撰写，则“我”必须是「{subject}」本人，严禁在“我”的叙述中将「{subject}」当作外部第三方（如“当着{subject}的面”“对{subject}说”“向{subject}隐瞒”）；优先统一使用客观第三人称「{subject}」以杜绝视角串位。"
    )
}

/// Strip paired quoted direct speech (`“...”`, `「...」`, `『...』`, and same-line `"..."`)
/// before narrative perspective scanning so dialogue quotes never trigger false positives.
pub fn strip_quoted_direct_speech(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        let close_opt = match ch {
            '“' => Some('”'),
            '「' => Some('」'),
            '『' => Some('』'),
            '"' => Some('"'),
            _ => None,
        };
        if let Some(close_ch) = close_opt {
            let mut j = i + 1;
            let mut found_close = None;
            while j < chars.len() {
                if chars[j] == close_ch {
                    found_close = Some(j);
                    break;
                }
                if close_ch == '"' && chars[j] == '\n' {
                    break;
                }
                j += 1;
            }
            if let Some(end_idx) = found_close {
                out.push(' ');
                i = end_idx + 1;
                continue;
            }
        }
        out.push(ch);
        i += 1;
    }
    out
}

fn has_unquoted_first_person_voice(unquoted: &str) -> bool {
    let chars: Vec<char> = unquoted.chars().collect();
    for (idx, &ch) in chars.iter().enumerate() {
        if ch != '我' {
            continue;
        }
        let prev = idx.checked_sub(1).and_then(|p| chars.get(p)).copied();
        if matches!(
            prev,
            Some('自' | '忘' | '无' | '敌' | '超' | '本' | '真' | '小' | '大' | '你')
        ) {
            continue;
        }
        return true;
    }
    false
}

fn find_bounded_gap_pattern(
    text: &str,
    prefix: &str,
    suffix: &str,
    max_gap_chars: usize,
) -> Option<String> {
    let mut search_start = 0usize;
    while let Some(rel_p) = text[search_start..].find(prefix) {
        let p_start = search_start + rel_p;
        let after_p = p_start + prefix.len();
        if let Some(rel_s) = text[after_p..].find(suffix) {
            let gap = &text[after_p..after_p + rel_s];
            let gap_chars = gap.chars().count();
            let crosses_sentence = gap
                .chars()
                .any(|c| matches!(c, '。' | '！' | '？' | '；' | '\n' | '\r'));
            if gap_chars <= max_gap_chars && !crosses_sentence {
                let end = after_p + rel_s + suffix.len();
                return Some(text[p_start..end].to_string());
            }
        }
        search_start = after_p;
    }
    None
}

/// Deterministic high-confidence perspective contamination detector for single-subject dossiers.
///
/// Strips quoted direct speech first, never false-positives on pure third-person dossiers, and
/// flags:
/// - Explicit player identity adoption (`作为{P}`, `我（{P}）`, `我是{P}`, `我叫{P}`), OR
/// - Unquoted first-person `"我"` combined with treating `subject_actor` as an external third party.
pub fn detect_persona_perspective_contamination(
    subject_actor: &str,
    player_name: &str,
    content: &str,
) -> Option<PerspectiveContamination> {
    let subject = subject_actor.trim();
    let player = player_name.trim();
    if subject.is_empty() || content.trim().is_empty() {
        return None;
    }
    if !player.is_empty()
        && normalize_ontology_npc_key(subject) == normalize_ontology_npc_key(player)
    {
        return None;
    }

    let unquoted = strip_quoted_direct_speech(content);

    // (b) Explicit player identity adoption.
    if !player.is_empty() {
        let player_adoption_patterns = [
            format!("作为{player}"),
            format!("身为{player}"),
            format!("我（{player}）"),
            format!("我({player})"),
            format!("我是{player}"),
            format!("我叫{player}"),
            format!("我身为{player}"),
        ];
        for pat in &player_adoption_patterns {
            if unquoted.contains(pat.as_str()) {
                return Some(PerspectiveContamination {
                    subject_actor: subject.to_string(),
                    player_name: player.to_string(),
                    reason: format!("档案将玩家「{player}」错认为第一人称主体（命中：{pat}）"),
                    matched_snippet: pat.clone(),
                });
            }
        }
    }

    // Pure third-person dossiers (no unquoted first-person "我") never trigger (a).
    if !has_unquoted_first_person_voice(&unquoted) {
        return None;
    }

    // (a) Unquoted first-person voice treating `subject_actor` as an external third party.
    let direct_external_patterns = [
        format!("当着{subject}"),
        format!("在{subject}面前"),
        format!("在{subject}眼皮底下"),
        format!("在{subject}眼中"),
        format!("向{subject}"),
        format!("对{subject}"),
        format!("朝{subject}"),
        format!("让{subject}"),
        format!("瞒着{subject}"),
        format!("防着{subject}"),
        format!("防备{subject}"),
        format!("警惕{subject}"),
        format!("怕{subject}"),
        format!("趁{subject}"),
        format!("给{subject}"),
        format!("面对{subject}"),
        format!("从{subject}手里"),
        format!("从{subject}手中"),
        format!("从{subject}那里"),
        format!("从{subject}口中"),
        format!("应付{subject}"),
        format!("敷衍{subject}"),
        format!("试探{subject}"),
        format!("躲着{subject}"),
        format!("避开{subject}"),
        format!("糊弄{subject}"),
        format!("稳住{subject}"),
        format!("赴{subject}的约"),
        format!("{subject}的眼皮底下"),
        format!("{subject}面前"),
    ];
    for pat in &direct_external_patterns {
        if unquoted.contains(pat.as_str()) {
            return Some(PerspectiveContamination {
                subject_actor: subject.to_string(),
                player_name: player.to_string(),
                reason: format!(
                    "第一人称视角错位：在第一人称叙述中将主体「{subject}」视为外部第三方（命中：{pat}）"
                ),
                matched_snippet: pat.clone(),
            });
        }
    }

    // Bounded-gap external patterns within the same clause (e.g. `逼她当着A的面`, `把账本交给A`).
    let gap_checks: &[(&str, String, usize)] = &[
        ("逼", subject.to_string(), 12),
        ("把", format!("交给{subject}"), 12),
        ("把", format!("递给{subject}"), 12),
        ("把", format!("告诉{subject}"), 12),
        ("把", format!("瞒着{subject}"), 12),
        ("当着", subject.to_string(), 6),
    ];
    for (prefix, suffix, max_gap) in gap_checks {
        if let Some(snippet) = find_bounded_gap_pattern(&unquoted, prefix, suffix, *max_gap) {
            return Some(PerspectiveContamination {
                subject_actor: subject.to_string(),
                player_name: player.to_string(),
                reason: format!(
                    "第一人称视角错位：在第一人称叙述中将主体「{subject}」视为外部第三方（命中：{snippet}）"
                ),
                matched_snippet: snippet,
            });
        }
    }

    None
}
