//! Universal, cross-genre per-card World Laws distillation, sanitization, caching,
//! and zero-LLM-overhead projection into `WorldCuratedRule`.
//!
//! Design invariants:
//! - Pure domain logic: zero I/O, zero network calls, zero single-card hardcoding.
//! - Works across Xianxia, Modern Slice-of-Life, Fantasy, Sci-Fi, Historical, and custom genres.
//! - Strict source grounding (`valid_source_ids`), fail-closed secrecy classification
//!   (`WorldAudienceScope::Restricted`), and deterministic SHA-256 source fingerprinting.
//! - Projects enabled, scene-relevant laws into `WorldCuratedRule` entries within
//!   `WORLD_INFERENCE_MAX_CUE_CHARS` (120) / `WORLD_INFERENCE_MAX_CUE_TOKENS` (160) so
//!   `world_inference.rs` evaluates them natively with 0 extra per-turn LLM calls.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::budget::{estimate_domain_tokens, TheaterBudgetTier, TheaterTokenBudgetProfile};
use super::character::{CharacterCard, LorebookEntry};
use super::world_inference::{
    estimate_world_cue_tokens, WorldAudienceScope, WorldCuratedPremise, WorldCuratedRule,
    WorldCuratedRuleScope, WORLD_INFERENCE_MAX_CUE_CHARS, WORLD_INFERENCE_MAX_CUE_TOKENS,
};

pub const WORLD_LAWS_SCHEMA_VERSION: u32 = 2;
pub const WORLD_LAWS_MAX_PER_CARD: usize = 12;

const WORLD_LAWS_MAX_KEYWORDS: usize = 8;
const WORLD_LAWS_MAX_SOURCE_IDS: usize = 6;
const WORLD_LAWS_MAX_TITLE_CHARS: usize = 56;
const WORLD_LAWS_MAX_PREMISE_CHARS: usize = 220;
const WORLD_LAWS_MAX_CONSEQUENCE_CHARS: usize = 360;
const WORLD_LAWS_MAX_KEYWORD_CHARS: usize = 32;
const WORLD_LAWS_CURATED_CONSEQUENCE_MAX_CHARS: usize = 360;

const PRIVATE_SECRECY_MARKERS_ZH: &[&str] = &[
    "暗中",
    "秘密",
    "私下",
    "隐瞒",
    "不公开",
    "机密",
    "绝密",
    "密谋",
    "私密",
];

const PRIVATE_SECRECY_MARKERS_EN: &[&str] = &[
    "secretly",
    "in secret",
    "confidential",
    "hidden from public",
    "clandestine",
    "covertly",
    "undisclosed",
];

fn default_true() -> bool {
    true
}

fn default_world_laws_schema_version() -> u32 {
    WORLD_LAWS_SCHEMA_VERSION
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldLawItem {
    pub id: String,
    pub title: String,
    pub premise: String,
    pub consequence_pattern: String,
    #[serde(default)]
    pub trigger_keywords: Vec<String>,
    #[serde(default)]
    pub audience: WorldAudienceScope,
    #[serde(default)]
    pub source_ids: Vec<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub user_edited: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldLawsDistillationPreview {
    pub budget_tier: TheaterBudgetTier,
    pub eligible_entry_count: usize,
    pub included_entry_count: usize,
    #[serde(default)]
    pub full_entry_count: usize,
    #[serde(default)]
    pub truncated_entry_count: usize,
    pub skipped_noise_count: usize,
    pub estimated_input_tokens: usize,
    pub budget_tokens: usize,
    pub output_max_tokens: u32,
    pub target_laws_min: usize,
    pub target_laws_max: usize,
    pub coverage_pct: u8,
    #[serde(default)]
    pub full_coverage_pct: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterCardWorldLawsCache {
    #[serde(default = "default_world_laws_schema_version")]
    pub schema_version: u32,
    pub card_id: String,
    pub source_fingerprint: String,
    pub generated_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_used: Option<String>,
    #[serde(default)]
    pub laws: Vec<WorldLawItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eligible_entry_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub included_entry_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimated_input_tokens: Option<usize>,
}

fn hash_str_field(hasher: &mut Sha256, tag: &str, value: &str) {
    let trimmed = value.trim();
    hasher.update(tag.as_bytes());
    hasher.update([0u8]);
    hasher.update((trimmed.len() as u64).to_le_bytes());
    hasher.update(trimmed.as_bytes());
    hasher.update([0xffu8]);
}

/// Deterministic SHA-256 hex fingerprint over the card's core world-building fields
/// and sorted eligible lorebook entries.
///
/// Order-independent with respect to `eligible_lore_entries`: permuting the slice
/// produces the exact same digest.
pub fn compute_world_laws_source_fingerprint(
    card: &CharacterCard,
    eligible_lore_entries: &[(String, &LorebookEntry)],
) -> String {
    let mut hasher = Sha256::new();
    hash_str_field(&mut hasher, "schema", "world-laws-v1");
    hash_str_field(&mut hasher, "card.id", &card.id);
    hash_str_field(&mut hasher, "card.name", &card.name);
    hash_str_field(&mut hasher, "card.description", &card.description);
    hash_str_field(&mut hasher, "card.scenario", &card.scenario);
    hash_str_field(&mut hasher, "card.personality", &card.personality);

    let mut sorted: Vec<(&str, &str, &str)> = eligible_lore_entries
        .iter()
        .map(|(source_id, entry)| {
            (
                entry.id.trim(),
                source_id.trim(),
                entry.content.trim(),
            )
        })
        .collect();
    sorted.sort_unstable();

    hasher.update((sorted.len() as u64).to_le_bytes());
    for (entry_id, source_id, content) in sorted {
        hash_str_field(&mut hasher, "lore.id", entry_id);
        hash_str_field(&mut hasher, "lore.source", source_id);
        hash_str_field(&mut hasher, "lore.content", content);
    }

    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

fn collapse_and_clip(raw: &str, max_chars: usize) -> String {
    let collapsed: String = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let trimmed = collapsed.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    if max_chars <= 1 {
        return trimmed.chars().take(max_chars).collect();
    }
    let clipped: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{}…", clipped.trim_end())
}

fn clip_plain_chars(raw: &str, max_chars: usize) -> String {
    let trimmed = raw.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(max_chars).collect();
    // Prefer breaking cleanly on a newline or sentence punctuation near the tail.
    let window_start = out
        .char_indices()
        .rev()
        .nth(80)
        .map(|(idx, _)| idx)
        .unwrap_or(0);
    if let Some(rel) = out[window_start..].rfind(['\n', '。', '！', '？', '.', '!', '?']) {
        let cut = window_start + rel;
        let ch_len = out[cut..].chars().next().map(char::len_utf8).unwrap_or(0);
        let candidate = out[..cut + ch_len].trim_end();
        if !candidate.is_empty() {
            out = candidate.to_string();
        }
    }
    out.trim_end().to_string()
}

fn sanitize_law_id(raw: &str, fallback_index: usize) -> String {
    let mut slug = String::new();
    let mut prev_sep = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_sep = false;
        } else if matches!(ch, '_' | '-' | ':' | '.' | ' ') {
            if !slug.is_empty() && !prev_sep {
                slug.push('_');
                prev_sep = true;
            }
        } else if !ch.is_control() && !ch.is_whitespace() {
            // Preserve non-ASCII identifiers (e.g. concise Chinese slugs) safely.
            slug.push(ch);
            prev_sep = false;
        }
        if slug.chars().count() >= 40 {
            break;
        }
    }
    let cleaned = slug.trim_matches('_').to_string();
    if cleaned.is_empty() {
        format!("world_law_{fallback_index}")
    } else {
        cleaned
    }
}

fn has_private_secrecy_marker(text: &str) -> bool {
    if PRIVATE_SECRECY_MARKERS_ZH.iter().any(|m| text.contains(m)) {
        return true;
    }
    let lower = text.to_ascii_lowercase();
    PRIVATE_SECRECY_MARKERS_EN.iter().any(|m| lower.contains(m))
}

fn sanitize_single_world_law_item(
    item: WorldLawItem,
    fallback_index: usize,
) -> Option<WorldLawItem> {
    let title = collapse_and_clip(&item.title, WORLD_LAWS_MAX_TITLE_CHARS);
    let premise = collapse_and_clip(&item.premise, WORLD_LAWS_MAX_PREMISE_CHARS);
    let consequence_pattern =
        collapse_and_clip(&item.consequence_pattern, WORLD_LAWS_MAX_CONSEQUENCE_CHARS);
    if title.is_empty() || premise.is_empty() || consequence_pattern.is_empty() {
        return None;
    }

    let id = sanitize_law_id(&item.id, fallback_index);

    let mut seen_kw = HashSet::new();
    let mut trigger_keywords = Vec::new();
    for kw in item.trigger_keywords {
        if trigger_keywords.len() >= WORLD_LAWS_MAX_KEYWORDS {
            break;
        }
        let cleaned = collapse_and_clip(&kw, WORLD_LAWS_MAX_KEYWORD_CHARS);
        if cleaned.is_empty() {
            continue;
        }
        if seen_kw.insert(cleaned.to_ascii_lowercase()) {
            trigger_keywords.push(cleaned);
        }
    }

    let mut seen_src = HashSet::new();
    let mut source_ids = Vec::new();
    for src in item.source_ids {
        if source_ids.len() >= WORLD_LAWS_MAX_SOURCE_IDS {
            break;
        }
        let trimmed = src.trim();
        if trimmed.is_empty() {
            continue;
        }
        if seen_src.insert(trimmed.to_ascii_lowercase()) {
            source_ids.push(trimmed.to_string());
        }
    }

    Some(WorldLawItem {
        id,
        title,
        premise,
        consequence_pattern,
        trigger_keywords,
        audience: item.audience,
        source_ids,
        enabled: item.enabled,
        user_edited: item.user_edited,
    })
}

/// Sanitize, trim, deduplicate, and bound `WorldLawItem` entries for a card.
///
/// - Caps count to `WORLD_LAWS_MAX_PER_CARD` (6).
/// - Drops items with empty `title`, `premise`, or `consequence_pattern`.
/// - Deduplicates IDs (case-insensitive) and assigns deterministic fallback IDs if empty.
/// - Caps `trigger_keywords` (`<= 8`), `source_ids` (`<= 6`), and field lengths cleanly.
pub fn sanitize_world_law_items(items: Vec<WorldLawItem>) -> Vec<WorldLawItem> {
    let mut out = Vec::with_capacity(items.len().min(WORLD_LAWS_MAX_PER_CARD));
    let mut seen_ids = HashSet::new();

    for (idx, item) in items.into_iter().enumerate() {
        if out.len() >= WORLD_LAWS_MAX_PER_CARD {
            break;
        }
        let Some(cleaned) = sanitize_single_world_law_item(item, idx + 1) else {
            continue;
        };
        let norm_id = cleaned.id.to_ascii_lowercase();
        if !seen_ids.insert(norm_id) {
            continue;
        }
        out.push(cleaned);
    }

    out
}

fn strip_tag_block_case_insensitive(input: &str, tag: &str) -> String {
    let mut out = input.to_string();
    let open_pat = format!("<{}", tag.to_ascii_lowercase());
    let close_pat = format!("</{}>", tag.to_ascii_lowercase());
    loop {
        let lower = out.to_ascii_lowercase();
        let Some(start) = lower.find(&open_pat) else {
            break;
        };
        let after_open = start + open_pat.len();
        if let Some(next_ch) = lower[after_open..].chars().next() {
            if next_ch.is_ascii_alphanumeric() || next_ch == '_' || next_ch == '-' {
                break;
            }
        }
        if let Some(rel_close) = lower[after_open..].find(&close_pat) {
            let end = after_open + rel_close + close_pat.len();
            out.replace_range(start..end, "\n");
        } else {
            out.truncate(start);
            break;
        }
    }
    out
}

/// Remove HTML/CSS/JS/MVU-protocol noise while keeping natural-language world lore intact.
pub fn clean_text_for_world_laws(raw: &str) -> String {
    let mut text = raw.to_string();
    for tag in ["script", "style", "svg", "updatevariable", "statusplaceholderimpl", "openingplaceholder"] {
        text = strip_tag_block_case_insensitive(&text, tag);
    }
    let mut plain = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '<' {
            let mut lookahead = chars.clone();
            let first = lookahead.next();
            let looks_like_tag = matches!(first, Some(c) if c.is_ascii_alphabetic() || c == '/' || c == '!');
            if looks_like_tag {
                let mut closed = false;
                let mut consumed = 0usize;
                for c2 in lookahead {
                    consumed += 1;
                    if c2 == '>' {
                        closed = true;
                        break;
                    }
                    if consumed > 260 {
                        break;
                    }
                }
                if closed {
                    for _ in 0..=consumed {
                        chars.next();
                    }
                    plain.push(' ');
                    continue;
                }
            }
        }
        plain.push(ch);
    }

    let mut lines: Vec<&str> = Vec::new();
    for line in plain.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with("```")
            || trimmed.starts_with("<!DOCTYPE")
            || trimmed.starts_with("@media ")
            || trimmed.starts_with("@keyframes ")
        {
            continue;
        }
        lines.push(trimmed);
    }
    lines.join("\n")
}

fn is_world_laws_ui_or_protocol_noise(title: &str, raw_content: &str) -> bool {
    let title_lc = title.trim().to_ascii_lowercase();
    const NOISE_TITLE_TOKENS: &[&str] = &[
        "输出格式",
        "输出协议",
        "变量输出",
        "变量更新",
        "状态栏界面",
        "前端美化",
        "开局表单",
        "格式规范",
        "mvu_update",
        "updatevariable",
    ];
    if NOISE_TITLE_TOKENS.iter().any(|t| title_lc.contains(t)) {
        return true;
    }
    let cleaned = clean_text_for_world_laws(raw_content);
    cleaned.chars().count() < 12
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LoreTopicBucket {
    WorldRules = 0,
    EconomyContracts = 1,
    SpaceTime = 2,
    CharactersRelations = 3,
    General = 4,
}

fn classify_lore_topic_bucket(title: &str, content: &str) -> LoreTopicBucket {
    let probe = format!("{} {}", title, content.chars().take(480).collect::<String>());
    let lower = probe.to_ascii_lowercase();
    if [
        "经济", "银行", "债务", "借款", "利息", "契约", "合同", "租约", "账单", "商会",
        "贸易", "产权", "收益权", "质押", "展期", "供货", "灵石", "货币", "税", "资金",
        "预算", "薪资", "debt", "bank", "contract", "economy", "trade", "lease", "tax",
    ]
    .iter()
    .any(|k| probe.contains(k) || lower.contains(k))
    {
        return LoreTopicBucket::EconomyContracts;
    }
    if [
        "历法", "日期", "时间", "节日", "祭典", "礼拜", "周日", "每月", "日程", "周期",
        "地理", "地图", "城", "镇", "区域", "交通", "季节", "作息", "宵禁", "calendar",
        "festival", "schedule", "geography", "timeline",
    ]
    .iter()
    .any(|k| probe.contains(k) || lower.contains(k))
    {
        return LoreTopicBucket::SpaceTime;
    }
    if [
        "法则", "规则", "制度", "世界观", "魔法", "修仙", "境界", "宗门", "门规", "律法",
        "等级", "禁忌", "种族", "寿命", "社会", "秩序", "机构", "协议", "法术", "系统",
        "law", "magic", "rule", "institution", "species", "society", "order",
    ]
    .iter()
    .any(|k| probe.contains(k) || lower.contains(k))
    {
        return LoreTopicBucket::WorldRules;
    }
    if [
        "人物", "角色", "势力", "家族", "关系", "阵营", "动机", "背景", "档案", "简介",
        "character", "faction", "family", "relationship", "profile",
    ]
    .iter()
    .any(|k| probe.contains(k) || lower.contains(k))
    {
        return LoreTopicBucket::CharactersRelations;
    }
    LoreTopicBucket::General
}

fn clip_to_token_budget(raw: &str, max_tokens: usize) -> String {
    if max_tokens == 0 {
        return String::new();
    }
    let trimmed = raw.trim();
    if estimate_domain_tokens(trimmed) <= max_tokens {
        return trimmed.to_string();
    }
    let mut char_cap = ((max_tokens as f64) * 1.4).round() as usize;
    let total_chars = trimmed.chars().count();
    char_cap = char_cap.min(total_chars);
    let mut candidate = clip_plain_chars(trimmed, char_cap);
    while !candidate.is_empty() && estimate_domain_tokens(&candidate) > max_tokens {
        let cur = candidate.chars().count();
        let next = (cur * 4) / 5;
        if next < 24 {
            break;
        }
        candidate = clip_plain_chars(trimmed, next);
    }
    candidate
}

/// Build the dedicated sidecar prompt messages and coverage preview for distilling
/// per-card structural World Laws using the active `TheaterTokenBudgetProfile`.
pub fn build_world_laws_distillation_request_with_budget(
    card: &CharacterCard,
    eligible_lore_snippets: &[(String /* source_id */, String /* title */, String /* content */)],
    profile: TheaterTokenBudgetProfile,
) -> (Vec<Value>, WorldLawsDistillationPreview) {
    let min_laws = profile.world_laws_min;
    let max_laws = profile.world_laws_max;
    let max_consequence_hint = profile.world_cue_max_chars.min(240);
    let system_prompt = format!(
        r#"你是一名跨题材的「世界基本规律」提炼助手。你的任务是从给定的角色卡设定、开场情境与全部生效世界书条目中，提炼出 {min_laws} 至 {max_laws} 条最具解释力的**结构性世界规律（World Laws）**，供后续剧情在零额外调用的前提下作为逻辑约束与因果提醒使用。

适用题材示例（不限于以下题材，严格依据给定文本提炼，禁止套用与文本无关的刻板设定）：
- 仙侠/武侠：宗门门规、灵石/丹药消耗与修为境界限制、天劫与誓言反噬、江湖帮派规矩。
- 现代日常/都市：租约与账单周期、职场/校园作息与考勤制度、邻里与社交礼仪边界、预算与交通限制。
- 奇幻/西幻：魔法代价与施法媒介、长生种与短生种时间观差异、行会/契约/财产与收益权分离、季节祭典与债务核查规矩。
- 科幻/赛博：义体维护与能源配给、公司管辖权与信用评级、轨道通讯延迟、AI 协议限制。
- 历史/架空：等级礼法禁忌、赋税徭役与宵禁时令、驿传通讯周期、商帮垄断规矩。

严格硬性要求：
1. **绝对忠实原文**：每条规律必须直接立足于下方提供的资料块，优先覆盖不同领域的结构性规则（制度、经济/契约/债务、时空/历法、种族/超自然代价、社会关系边界），禁止凭空编造未出现的设定。
2. **明确出处**：`sourceIds` 必须从下方 `[sourceId]` 标签中逐字复制 1–3 个最相关的来源 ID。
3. **保密边界（知情隔离）**：若某条规律涉及「暗中 / 秘密 / 私下 / 隐瞒 / 不公开 / 机密」等非公开内幕，必须将 `audience` 设为 `"restricted"`；仅全社会或公众普遍知晓的常理/制度才设为 `"public"`。
4. **中性克制的后果表述**：`consequencePattern` 必须用简练、客观、不剧透、不强行推动剧情的陈述（不超过 {max_consequence_hint} 字符），描述在该情境下自然产生的影响、限制或常识性后果。
5. **精准触发词**：`triggerKeywords` 提供 2–6 个具体名词或场景关键词（避免「今天」「说话」等宽泛词），用于决定何时激活该规律。
6. **严格 JSON 输出**：只输出一个合法 JSON 对象，不要附加任何解释文字或思维过程。格式如下：
{{"laws":[{{"id":"short_snake_id","title":"简短规律名","premise":"世界设定的前提条件","consequencePattern":"触发该前提时的中性常识性后果","triggerKeywords":["关键词1","关键词2"],"audience":"public","sourceIds":["card:xxx","lore:yyy"]}}]}}"#
    );

    let card_source_id = if card.id.trim().is_empty() {
        "card:default".to_string()
    } else {
        format!("card:{}", card.id.trim())
    };

    let mut card_sections = Vec::new();
    if !card.name.trim().is_empty() {
        card_sections.push(format!("角色/世界标题：{}", card.name.trim()));
    }
    if !card.description.trim().is_empty() {
        let cleaned = clean_text_for_world_laws(&card.description);
        if !cleaned.is_empty() {
            card_sections.push(format!("【描述】\n{cleaned}"));
        }
    }
    if !card.scenario.trim().is_empty() {
        let cleaned = clean_text_for_world_laws(&card.scenario);
        if !cleaned.is_empty() {
            card_sections.push(format!("【初始情境】\n{cleaned}"));
        }
    }
    if !card.personality.trim().is_empty() {
        let cleaned = clean_text_for_world_laws(&card.personality);
        if !cleaned.is_empty() {
            card_sections.push(format!("【性格/补充设定】\n{cleaned}"));
        }
    }
    if !card.first_mes.trim().is_empty() {
        let cleaned_opening = clip_plain_chars(
            &clean_text_for_world_laws(&card.first_mes),
            profile.world_distill_opening_chars,
        );
        if !cleaned_opening.is_empty() {
            card_sections.push(format!("【开场情境（已清洗）】\n{cleaned_opening}"));
        }
    }
    let card_body = clip_plain_chars(&card_sections.join("\n\n"), profile.world_distill_card_chars);

    let mut user_content = String::new();
    let _ = writeln!(
        user_content,
        "请仅基于以下带 `[sourceId]` 标记的设定资料，提炼 {min_laws}–{max_laws} 条结构性世界基本规律并按要求输出 JSON。\n"
    );
    if !card_body.is_empty() {
        let _ = writeln!(user_content, "[{card_source_id}] 角色卡核心设定");
        user_content.push_str(&card_body);
        user_content.push_str("\n\n");
    }

    let system_tokens = estimate_domain_tokens(&system_prompt);
    let base_user_tokens = estimate_domain_tokens(&user_content);
    let lore_token_budget = profile
        .world_distill_input_tokens
        .saturating_sub(system_tokens + base_user_tokens + 256);

    struct CleanLoreItem {
        orig_idx: usize,
        source_id: String,
        title: String,
        body: String,
        tokens: usize,
        bucket: LoreTopicBucket,
    }

    let mut cleaned_items: Vec<CleanLoreItem> = Vec::new();
    let mut skipped_noise_count = 0usize;
    for (orig_idx, (source_id, title, content)) in eligible_lore_snippets.iter().enumerate() {
        let sid = source_id.trim();
        if sid.is_empty() || content.trim().is_empty() {
            continue;
        }
        if is_world_laws_ui_or_protocol_noise(title, content) {
            skipped_noise_count += 1;
            continue;
        }
        let body = clean_text_for_world_laws(content);
        if body.is_empty() {
            skipped_noise_count += 1;
            continue;
        }
        let title_trimmed = title.trim().to_string();
        let header_toks = estimate_domain_tokens(&format!("[{sid}] {title_trimmed}\n"));
        let body_toks = estimate_domain_tokens(&body);
        let bucket = classify_lore_topic_bucket(&title_trimmed, &body);
        cleaned_items.push(CleanLoreItem {
            orig_idx,
            source_id: sid.to_string(),
            title: title_trimmed,
            body,
            tokens: header_toks + body_toks + 4,
            bucket,
        });
    }

    let eligible_entry_count = cleaned_items.len();
    let total_lore_tokens: usize = cleaned_items.iter().map(|it| it.tokens).sum();

    let mut selected_blocks: Vec<(usize, String, bool)> = Vec::new();
    if !cleaned_items.is_empty() && lore_token_budget >= 64 {
        if total_lore_tokens <= lore_token_budget {
            for item in &cleaned_items {
                let block = if item.title.is_empty() {
                    format!("[{}]\n{}\n\n", item.source_id, item.body)
                } else {
                    format!("[{}] {}\n{}\n\n", item.source_id, item.title, item.body)
                };
                selected_blocks.push((item.orig_idx, block, true));
            }
        } else {
            const BUCKET_WEIGHTS: [usize; 5] = [28, 24, 18, 18, 12];
            let mut buckets: [Vec<&CleanLoreItem>; 5] = Default::default();
            for item in &cleaned_items {
                buckets[item.bucket as usize].push(item);
            }
            let active_weight_sum: usize = (0..5)
                .filter(|&b| !buckets[b].is_empty())
                .map(|b| BUCKET_WEIGHTS[b])
                .sum();
            let mut bucket_budgets = [0usize; 5];
            let mut bucket_used = [0usize; 5];
            if active_weight_sum > 0 {
                for b in 0..5 {
                    if !buckets[b].is_empty() {
                        bucket_budgets[b] =
                            (lore_token_budget * BUCKET_WEIGHTS[b]) / active_weight_sum;
                    }
                }
            }

            let mut included_orig: HashSet<usize> = HashSet::new();
            let mut total_used = 0usize;

            for b in 0..5 {
                let cap = bucket_budgets[b];
                let per_item_soft_cap = (cap / 2).max(1_024);
                for item in &buckets[b] {
                    let rem = cap.saturating_sub(bucket_used[b]);
                    if rem < 48 {
                        break;
                    }
                    let allowed_toks = if item.tokens <= rem && item.tokens <= per_item_soft_cap {
                        item.tokens
                    } else if buckets[b].len() == 1 {
                        rem
                    } else {
                        rem.min(per_item_soft_cap)
                    };
                    let header = if item.title.is_empty() {
                        format!("[{}]\n", item.source_id)
                    } else {
                        format!("[{}] {}\n", item.source_id, item.title)
                    };
                    let header_toks = estimate_domain_tokens(&header);
                    if header_toks + 16 >= allowed_toks {
                        continue;
                    }
                    let body_budget = allowed_toks.saturating_sub(header_toks + 4);
                    let clipped = clip_to_token_budget(&item.body, body_budget);
                    if clipped.is_empty() {
                        continue;
                    }
                    let is_full = clipped == item.body.trim();
                    let block = format!("{header}{clipped}\n\n");
                    let used = estimate_domain_tokens(&block);
                    bucket_used[b] = bucket_used[b].saturating_add(used);
                    total_used = total_used.saturating_add(used);
                    included_orig.insert(item.orig_idx);
                    selected_blocks.push((item.orig_idx, block, is_full));
                }
            }

            let mut surplus = lore_token_budget.saturating_sub(total_used);
            if surplus >= 64 {
                for b in [0, 1, 2, 3, 4] {
                    for item in &buckets[b] {
                        if surplus < 64 {
                            break;
                        }
                        if included_orig.contains(&item.orig_idx) {
                            continue;
                        }
                        let header = if item.title.is_empty() {
                            format!("[{}]\n", item.source_id)
                        } else {
                            format!("[{}] {}\n", item.source_id, item.title)
                        };
                        let header_toks = estimate_domain_tokens(&header);
                        if header_toks + 24 >= surplus {
                            continue;
                        }
                        let body_budget = surplus.saturating_sub(header_toks + 4);
                        let clipped = clip_to_token_budget(&item.body, body_budget);
                        if clipped.is_empty() {
                            continue;
                        }
                        let is_full = clipped == item.body.trim();
                        let block = format!("{header}{clipped}\n\n");
                        let used = estimate_domain_tokens(&block);
                        surplus = surplus.saturating_sub(used);
                        included_orig.insert(item.orig_idx);
                        selected_blocks.push((item.orig_idx, block, is_full));
                    }
                }
            }

            selected_blocks.sort_by_key(|(idx, _, _)| *idx);
        }
    }

    let included_entry_count = selected_blocks.len();
    let full_entry_count = selected_blocks.iter().filter(|(_, _, full)| *full).count();
    let truncated_entry_count = included_entry_count.saturating_sub(full_entry_count);
    if !selected_blocks.is_empty() {
        user_content.push_str("=== 生效世界书条目 ===\n");
        for (_, block, _) in selected_blocks {
            user_content.push_str(&block);
        }
    }

    let final_user = user_content.trim_end().to_string();
    let estimated_input_tokens = system_tokens + estimate_domain_tokens(&final_user);
    let coverage_pct = if eligible_entry_count == 0 {
        100
    } else {
        ((included_entry_count * 100) / eligible_entry_count).min(100) as u8
    };
    let full_coverage_pct = if eligible_entry_count == 0 {
        100
    } else {
        ((full_entry_count * 100) / eligible_entry_count).min(100) as u8
    };

    let preview = WorldLawsDistillationPreview {
        budget_tier: profile.tier,
        eligible_entry_count,
        included_entry_count,
        full_entry_count,
        truncated_entry_count,
        skipped_noise_count,
        estimated_input_tokens,
        budget_tokens: profile.world_distill_input_tokens,
        output_max_tokens: profile.world_distill_output_tokens,
        target_laws_min: min_laws,
        target_laws_max: max_laws,
        coverage_pct,
        full_coverage_pct,
    };

    let messages = vec![
        json!({ "role": "system", "content": system_prompt }),
        json!({ "role": "user", "content": final_user }),
    ];
    (messages, preview)
}

/// Build the cross-genre sidecar distillation prompt messages using the Standard (96K) budget tier.
pub fn build_world_laws_distillation_messages(
    card: &CharacterCard,
    eligible_lore_snippets: &[(String /* source_id */, String /* title */, String /* content */)],
) -> Vec<Value> {
    build_world_laws_distillation_request_with_budget(
        card,
        eligible_lore_snippets,
        TheaterBudgetTier::Standard.profile(),
    )
    .0
}

fn extract_json_object_from_raw(raw: &str) -> Result<Value, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("distillation output is empty".to_string());
    }

    // 1. Try fenced markdown code block first (```json ... ``` or ``` ... ```).
    if let Some(fence_start) = trimmed.find("```") {
        let after_fence = &trimmed[fence_start + 3..];
        let body_start = after_fence
            .find('\n')
            .map(|i| i + 1)
            .unwrap_or(0);
        let rest = &after_fence[body_start..];
        if let Some(fence_end) = rest.find("```") {
            let candidate = rest[..fence_end].trim();
            if let Ok(val) = serde_json::from_str::<Value>(candidate) {
                if val.is_object() {
                    return Ok(val);
                }
            }
        }
    }

    // 2. Try direct JSON parse.
    if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
        if val.is_object() {
            return Ok(val);
        }
    }

    // 3. Fallback: scan balanced `{ ... }` slices (handling strings & escapes).
    let bytes = trimmed.as_bytes();
    let mut start_idx = 0;
    while let Some(rel_open) = trimmed[start_idx..].find('{') {
        let open = start_idx + rel_open;
        let mut depth = 0usize;
        let mut in_string = false;
        let mut escaped = false;
        let mut matched_end = None;
        for (offset, &b) in bytes[open..].iter().enumerate() {
            if in_string {
                if escaped {
                    escaped = false;
                } else if b == b'\\' {
                    escaped = true;
                } else if b == b'"' {
                    in_string = false;
                }
                continue;
            }
            match b {
                b'"' => in_string = true,
                b'{' => depth += 1,
                b'}' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        matched_end = Some(open + offset);
                        break;
                    }
                }
                _ => {}
            }
        }
        if let Some(end) = matched_end {
            if let Ok(val) = serde_json::from_str::<Value>(&trimmed[open..=end]) {
                if val.is_object() {
                    return Ok(val);
                }
            }
            start_idx = end + 1;
        } else {
            break;
        }
    }

    Err("no valid JSON object found in distillation output".to_string())
}

fn parse_string_list_field(val: Option<&Value>) -> Vec<String> {
    match val {
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        Some(Value::String(s)) => s
            .split([',', '，', '、', ';', '；'])
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

/// Parse sidecar distillation JSON into grounded, fail-closed, sanitized `WorldLawItem`s.
///
/// - Extracts JSON from raw text or fenced ```json blocks.
/// - Validates the `laws` array.
/// - Filters `sourceIds` against `valid_source_ids`; if empty after filtering while
///   `valid_source_ids` is non-empty, falls back to the first `card:` source ID if present,
///   otherwise drops the ungrounded item.
/// - Auto-marks `audience = WorldAudienceScope::Restricted` when title/premise/consequence
///   contains private secrecy markers (`暗中`/`秘密`/`私下`/`隐瞒`/`不公开`/`机密`, etc.).
pub fn parse_world_laws_distillation_json(
    raw: &str,
    valid_source_ids: &[String],
) -> Result<Vec<WorldLawItem>, String> {
    let root = extract_json_object_from_raw(raw)?;
    let laws_arr = root
        .get("laws")
        .and_then(Value::as_array)
        .ok_or_else(|| "distillation JSON missing required 'laws' array".to_string())?;

    let mut canonical_lookup: HashMap<String, String> = HashMap::new();
    let mut bare_lookup: HashMap<String, String> = HashMap::new();
    let mut first_card_source: Option<String> = None;

    for raw_sid in valid_source_ids {
        let trimmed = raw_sid.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if first_card_source.is_none() && lower.starts_with("card:") {
            first_card_source = Some(trimmed.to_string());
        }
        canonical_lookup
            .entry(lower.clone())
            .or_insert_with(|| trimmed.to_string());
        if let Some(bare) = lower
            .strip_prefix("lore:")
            .or_else(|| lower.strip_prefix("card:"))
        {
            if !bare.is_empty() {
                bare_lookup
                    .entry(bare.to_string())
                    .or_insert_with(|| trimmed.to_string());
            }
        }
    }

    let mut parsed = Vec::with_capacity(laws_arr.len());
    for (idx, item) in laws_arr.iter().enumerate() {
        let Some(obj) = item.as_object() else {
            continue;
        };

        let id = obj
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| format!("law_{}", idx + 1));

        let title = obj
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let premise = obj
            .get("premise")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let consequence_pattern = obj
            .get("consequencePattern")
            .or_else(|| obj.get("consequence_pattern"))
            .or_else(|| obj.get("consequence"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();

        if title.is_empty() || premise.is_empty() || consequence_pattern.is_empty() {
            continue;
        }

        let trigger_keywords = parse_string_list_field(
            obj.get("triggerKeywords")
                .or_else(|| obj.get("trigger_keywords")),
        );

        let raw_sources = parse_string_list_field(
            obj.get("sourceIds").or_else(|| obj.get("source_ids")),
        );

        let source_ids = if valid_source_ids.is_empty() {
            raw_sources
        } else {
            let mut matched = Vec::new();
            let mut seen = HashSet::new();
            for candidate in raw_sources {
                let norm = candidate.trim().to_ascii_lowercase();
                let resolved = canonical_lookup.get(&norm).or_else(|| {
                    let bare = norm
                        .strip_prefix("lore:")
                        .or_else(|| norm.strip_prefix("card:"))
                        .unwrap_or(&norm);
                    bare_lookup.get(bare)
                });
                if let Some(canon) = resolved {
                    if seen.insert(canon.to_ascii_lowercase()) {
                        matched.push(canon.clone());
                    }
                }
            }
            if matched.is_empty() {
                if let Some(ref card_src) = first_card_source {
                    matched.push(card_src.clone());
                } else {
                    // Ungrounded law with no valid card fallback: drop cleanly.
                    continue;
                }
            }
            matched
        };

        let mut audience = match obj
            .get("audience")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("restricted" | "private" | "secret") => WorldAudienceScope::Restricted,
            _ => WorldAudienceScope::Public,
        };

        // Fail-closed secrecy guard: private/secret markers ALWAYS force Restricted scope.
        if has_private_secrecy_marker(&title)
            || has_private_secrecy_marker(&premise)
            || has_private_secrecy_marker(&consequence_pattern)
        {
            audience = WorldAudienceScope::Restricted;
        }

        parsed.push(WorldLawItem {
            id,
            title,
            premise,
            consequence_pattern,
            trigger_keywords,
            audience,
            source_ids,
            enabled: true,
            user_edited: false,
        });
    }

    Ok(sanitize_world_law_items(parsed))
}

/// Merge refreshed AI-distilled laws with existing laws while strictly preserving
/// all `user_edited == true` entries first (avoiding duplicate IDs or titles) up to
/// `WORLD_LAWS_MAX_PER_CARD`.
pub fn merge_user_edited_world_laws(
    existing: &[WorldLawItem],
    refreshed: Vec<WorldLawItem>,
) -> Vec<WorldLawItem> {
    let preserved: Vec<WorldLawItem> = sanitize_world_law_items(
        existing
            .iter()
            .filter(|law| law.user_edited)
            .cloned()
            .collect(),
    );

    let mut out = Vec::with_capacity(WORLD_LAWS_MAX_PER_CARD);
    let mut seen_ids = HashSet::new();
    let mut seen_titles = HashSet::new();

    for law in preserved {
        if out.len() >= WORLD_LAWS_MAX_PER_CARD {
            break;
        }
        seen_ids.insert(law.id.trim().to_ascii_lowercase());
        seen_titles.insert(law.title.trim().to_ascii_lowercase());
        out.push(law);
    }

    for (idx, raw_law) in refreshed.into_iter().enumerate() {
        if out.len() >= WORLD_LAWS_MAX_PER_CARD {
            break;
        }
        let Some(law) = sanitize_single_world_law_item(raw_law, out.len() + idx + 1) else {
            continue;
        };
        let norm_id = law.id.trim().to_ascii_lowercase();
        let norm_title = law.title.trim().to_ascii_lowercase();
        if seen_ids.contains(&norm_id) || seen_titles.contains(&norm_title) {
            continue;
        }
        seen_ids.insert(norm_id);
        seen_titles.insert(norm_title);
        out.push(law);
    }

    sanitize_world_law_items(out)
}

fn canonical_source_key(source_id: &str) -> String {
    let trimmed = source_id.trim();
    trimmed
        .strip_prefix("lore:")
        .unwrap_or(trimmed)
        .trim()
        .to_ascii_lowercase()
}

fn clip_consequence_to_budget(raw: &str, max_chars: usize, max_tokens: usize) -> String {
    let char_cap = max_chars.max(16);
    let tok_cap = max_tokens.max(16);
    let mut candidate = collapse_and_clip(raw, char_cap);
    while !candidate.is_empty()
        && (candidate.chars().count() > char_cap
            || estimate_world_cue_tokens(&candidate) > tok_cap)
    {
        let next_cap = candidate.chars().count().saturating_sub(8);
        if next_cap < 8 {
            break;
        }
        candidate = collapse_and_clip(raw, next_cap);
    }
    candidate
}

fn general_law_trigger_token(scene_context: &str, fallback_title: &str) -> String {
    let trimmed_scene = scene_context.trim();
    if !trimmed_scene.is_empty() {
        if let Some(first_word) = trimmed_scene.split_whitespace().next() {
            let token: String = first_word.chars().take(16).collect();
            if !token.is_empty() {
                return token;
            }
        }
    }
    let title_token: String = fallback_title.trim().chars().take(24).collect();
    if title_token.is_empty() {
        "world_law".to_string()
    } else {
        title_token
    }
}

/// Project cached, enabled `WorldLawItem`s into `WorldCuratedRule`s scoped to `scene_context`.
///
/// - Only includes `enabled == true` laws.
/// - Includes keyword-gated laws whose `trigger_keywords` match `scene_context`
///   (case-insensitive substring).
/// - Includes at most 1 general law (empty `trigger_keywords`).
/// - Guarantees `weakest_consequence` fits `<= 110` chars (`<= 120` chars & `<= 160` tokens)
///   and populates distinct `premise_a` / `premise_b` grounded in `source_ids` so
///   `world_inference::evaluate_world_inference` evaluates them natively with 0 LLM calls.
pub fn project_world_laws_to_curated_rules(
    laws: &[WorldLawItem],
    scene_context: &str,
) -> Vec<WorldCuratedRule> {
    project_world_laws_to_curated_rules_with_budget(
        laws,
        scene_context,
        WORLD_INFERENCE_MAX_CUE_CHARS,
        WORLD_INFERENCE_MAX_CUE_TOKENS,
    )
}

pub fn project_world_laws_to_curated_rules_with_budget(
    laws: &[WorldLawItem],
    scene_context: &str,
    max_cue_chars: usize,
    max_cue_tokens: usize,
) -> Vec<WorldCuratedRule> {
    let scene_lower = scene_context.trim().to_ascii_lowercase();
    let mut matched_rules: Vec<WorldCuratedRule> = Vec::new();
    let mut general_law_used = false;
    let effective_chars = max_cue_chars.min(WORLD_LAWS_CURATED_CONSEQUENCE_MAX_CHARS).max(40);
    let effective_tokens = max_cue_tokens.max(40);

    for law in laws {
        if matched_rules.len() >= WORLD_LAWS_MAX_PER_CARD {
            break;
        }
        if !law.enabled {
            continue;
        }
        let id_clean = law.id.trim();
        let title_clean = law.title.trim();
        let premise_clean = law.premise.trim();
        let consequence = clip_consequence_to_budget(
            &law.consequence_pattern,
            effective_chars,
            effective_tokens,
        );
        if id_clean.is_empty()
            || title_clean.is_empty()
            || premise_clean.is_empty()
            || consequence.is_empty()
        {
            continue;
        }

        let clean_keywords: Vec<String> = law
            .trigger_keywords
            .iter()
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty())
            .collect();

        let triggers = if clean_keywords.is_empty() {
            if general_law_used {
                continue;
            }
            general_law_used = true;
            vec![general_law_trigger_token(scene_context, title_clean)]
        } else {
            if scene_lower.is_empty() {
                continue;
            }
            let any_match = clean_keywords
                .iter()
                .any(|kw| scene_lower.contains(&kw.to_ascii_lowercase()));
            if !any_match {
                continue;
            }
            clean_keywords
        };

        // Deduplicate `source_ids` by canonical key so `premise_a` and `premise_b`
        // always satisfy `canonical_source_id(pa_src) != canonical_source_id(pb_src)`
        // while staying compatible with `world_inference::source_is_active`.
        let mut distinct_sources: Vec<String> = Vec::new();
        let mut seen_canon = HashSet::new();
        for src in &law.source_ids {
            let trimmed = src.trim();
            if trimmed.is_empty() {
                continue;
            }
            if seen_canon.insert(canonical_source_key(trimmed)) {
                distinct_sources.push(trimmed.to_string());
            }
        }

        let (src_a, src_b) = match distinct_sources.as_slice() {
            [a, b, ..] => (a.clone(), b.clone()),
            [only] => {
                let partner = if let Some(bare_card) = only.strip_prefix("card:") {
                    let bare = bare_card.trim();
                    if !bare.is_empty() && canonical_source_key(bare) != canonical_source_key(only) {
                        bare.to_string()
                    } else {
                        format!("{only}#law")
                    }
                } else {
                    format!("{only}#law")
                };
                (only.clone(), partner)
            }
            [] => (
                format!("world_law:{id_clean}:a"),
                format!("world_law:{id_clean}:b"),
            ),
        };

        matched_rules.push(WorldCuratedRule {
            id: format!("law:{id_clean}"),
            card_revision: String::new(),
            title: title_clean.to_string(),
            premise_a: WorldCuratedPremise {
                id: format!("law:{id_clean}:premise"),
                source_id: src_a,
                text: premise_clean.to_string(),
            },
            premise_b: WorldCuratedPremise {
                id: format!("law:{id_clean}:pattern"),
                source_id: src_b,
                text: title_clean.to_string(),
            },
            scope: WorldCuratedRuleScope {
                audience: law.audience,
                place: None,
                era: None,
            },
            triggers,
            weakest_consequence: consequence,
            invalidating_evidence: Vec::new(),
            enabled: true,
            approved_by_director: true,
        });
    }

    matched_rules
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::stage::world_inference::{
        evaluate_world_inference, WorldInferenceInput, WorldInferenceReasonCode,
    };

    fn sample_card(id: &str, name: &str, desc: &str, scenario: &str) -> CharacterCard {
        CharacterCard {
            id: id.to_string(),
            name: name.to_string(),
            description: desc.to_string(),
            scenario: scenario.to_string(),
            personality: "克制、务实".to_string(),
            ..Default::default()
        }
    }

    fn sample_lore(id: &str, name: &str, content: &str) -> LorebookEntry {
        LorebookEntry {
            id: id.to_string(),
            name: name.to_string(),
            keys: vec![name.to_string()],
            secondary_keys: Vec::new(),
            content: content.to_string(),
            priority: 10,
            order: 100,
            position: Default::default(),
            depth: 4,
            role: Default::default(),
            enabled: true,
            constant: false,
            selective: false,
            use_regex: false,
            recursive: false,
            prevent_recursion: false,
            case_sensitive: false,
            match_whole_words: false,
            scan_depth: None,
            selective_logic: Default::default(),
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

    #[test]
    fn sha256_fingerprint_is_deterministic_order_independent_and_sensitive_to_edits() {
        let card = sample_card("card_xianxia", "青云宗", "外门弟子按月领俸禄", "山门试炼");
        let e1 = sample_lore("e1", "宗门规矩", "未经长老许可不得私闯藏经阁。");
        let e2 = sample_lore("e2", "灵石配给", "外门每月仅发放三块下品灵石。");

        let fp_ab = compute_world_laws_source_fingerprint(
            &card,
            &[
                ("lore:e1".to_string(), &e1),
                ("lore:e2".to_string(), &e2),
            ],
        );
        let fp_ba = compute_world_laws_source_fingerprint(
            &card,
            &[
                ("lore:e2".to_string(), &e2),
                ("lore:e1".to_string(), &e1),
            ],
        );
        assert_eq!(fp_ab.len(), 64);
        assert_eq!(fp_ab, fp_ba);

        let mut card_modified = card.clone();
        card_modified.scenario = "内门大比".to_string();
        let fp_mod = compute_world_laws_source_fingerprint(
            &card_modified,
            &[
                ("lore:e1".to_string(), &e1),
                ("lore:e2".to_string(), &e2),
            ],
        );
        assert_ne!(fp_ab, fp_mod);

        let e2_edited = sample_lore("e2", "灵石配给", "外门每月发放五块下品灵石。");
        let fp_lore_mod = compute_world_laws_source_fingerprint(
            &card,
            &[
                ("lore:e1".to_string(), &e1),
                ("lore:e2".to_string(), &e2_edited),
            ],
        );
        assert_ne!(fp_ab, fp_lore_mod);
    }

    #[test]
    fn parse_cross_genre_xianxia_modern_fantasy_json_and_fences() {
        let raw = r#"
以下是提炼结果：
```json
{
  "laws": [
    {
      "id": "sect_curfew",
      "title": "宗门子时禁令",
      "premise": "外门弟子子时后无令牌不得离开居所",
      "consequencePattern": "夜间在山门走动若无执事令牌，易被巡山弟子盘查并记过。",
      "triggerKeywords": ["子时", "巡山", "令牌"],
      "audience": "public",
      "sourceIds": ["card:multi_1", "lore:sect_rules"]
    },
    {
      "id": "rent_due_day",
      "title": "合租房租结算日",
      "premise": "公寓每月五号前需结清房租与水电费",
      "consequencePattern": "逾期未付房租会收到房东催缴提醒，影响续租信用。",
      "triggerKeywords": ["房租", "水电", "房东"],
      "audience": "public",
      "sourceIds": ["lore:lease_terms"]
    },
    {
      "id": "elven_longevity",
      "title": "精灵与凡人的时间尺度差",
      "premise": "高阶精灵寿命逾千年，常以十年为单位衡量约定",
      "consequencePattern": "精灵口中的「不久之后」对凡人而言可能意味着数年等待。",
      "triggerKeywords": ["精灵", "约定", "寿命"],
      "audience": "public",
      "sourceIds": ["unknown_hallucinated_source"]
    }
  ]
}
```
"#;
        let valid_sources = vec![
            "card:multi_1".to_string(),
            "lore:sect_rules".to_string(),
            "lore:lease_terms".to_string(),
        ];
        let laws = parse_world_laws_distillation_json(raw, &valid_sources)
            .expect("should parse cross-genre laws");
        assert_eq!(laws.len(), 3);
        assert_eq!(laws[0].id, "sect_curfew");
        assert_eq!(laws[0].audience, WorldAudienceScope::Public);
        assert_eq!(laws[0].source_ids, vec!["card:multi_1", "lore:sect_rules"]);
        assert_eq!(laws[1].id, "rent_due_day");
        assert_eq!(laws[1].source_ids, vec!["lore:lease_terms"]);
        // Hallucinated source falls back cleanly to first `card:` source.
        assert_eq!(laws[2].id, "elven_longevity");
        assert_eq!(laws[2].source_ids, vec!["card:multi_1"]);

        // Without any `card:` fallback in valid_source_ids, ungrounded entries are dropped.
        let lore_only_sources = vec!["lore:sect_rules".to_string()];
        let strict_laws = parse_world_laws_distillation_json(raw, &lore_only_sources)
            .expect("should parse and drop ungrounded");
        assert_eq!(strict_laws.len(), 1);
        assert_eq!(strict_laws[0].id, "sect_curfew");
        assert_eq!(strict_laws[0].source_ids, vec!["lore:sect_rules"]);
    }

    #[test]
    fn parse_forces_restricted_audience_on_private_secrecy_markers() {
        let raw = r#"{
            "laws": [
                {
                    "id": "guild_ledger",
                    "title": "商会税率",
                    "premise": "商会暗中对城主府隐瞒了两成真实营收",
                    "consequencePattern": "若公开核对账簿，易暴露账目差额。",
                    "triggerKeywords": ["商会", "账簿"],
                    "audience": "public",
                    "sourceIds": ["card:c1"]
                },
                {
                    "id": "public_market",
                    "title": "早市开市时间",
                    "premise": "港口早市每日卯时开市",
                    "consequencePattern": "过午之后新鲜渔获通常已售罄。",
                    "triggerKeywords": ["早市", "港口"],
                    "audience": "public",
                    "sourceIds": ["card:c1"]
                }
            ]
        }"#;
        let laws = parse_world_laws_distillation_json(raw, &["card:c1".to_string()])
            .expect("should parse");
        assert_eq!(laws.len(), 2);
        assert_eq!(laws[0].audience, WorldAudienceScope::Restricted);
        assert_eq!(laws[1].audience, WorldAudienceScope::Public);
    }

    #[test]
    fn merge_preserves_user_edited_laws_first_and_deduplicates() {
        let existing = vec![
            WorldLawItem {
                id: "custom_rent".into(),
                title: "房租规则".into(),
                premise: "用户手工修正的房租前提".into(),
                consequence_pattern: "每月一日交租".into(),
                trigger_keywords: vec!["房租".into()],
                audience: WorldAudienceScope::Public,
                source_ids: vec!["card:modern".into()],
                enabled: true,
                user_edited: true,
            },
            WorldLawItem {
                id: "old_ai".into(),
                title: "旧AI规律".into(),
                premise: "旧前提".into(),
                consequence_pattern: "旧后果".into(),
                trigger_keywords: vec!["旧".into()],
                audience: WorldAudienceScope::Public,
                source_ids: vec!["card:modern".into()],
                enabled: true,
                user_edited: false,
            },
        ];

        let refreshed: Vec<WorldLawItem> = vec![
            WorldLawItem {
                id: "custom_rent".into(),
                title: "重复ID".into(),
                premise: "不应覆盖".into(),
                consequence_pattern: "不应覆盖".into(),
                trigger_keywords: vec!["房租".into()],
                audience: WorldAudienceScope::Public,
                source_ids: vec!["card:modern".into()],
                enabled: true,
                user_edited: false,
            },
            WorldLawItem {
                id: "dup_title".into(),
                title: "房租规则".into(),
                premise: "重复标题不应追加".into(),
                consequence_pattern: "重复标题".into(),
                trigger_keywords: vec!["房租".into()],
                audience: WorldAudienceScope::Public,
                source_ids: vec!["card:modern".into()],
                enabled: true,
                user_edited: false,
            },
        ]
        .into_iter()
        .chain((1..=(WORLD_LAWS_MAX_PER_CARD + 3)).map(|i| WorldLawItem {
            id: format!("fresh_{i}"),
            title: format!("新规律{i}"),
            premise: format!("新前提{i}"),
            consequence_pattern: format!("新后果{i}"),
            trigger_keywords: vec![format!("词{i}")],
            audience: WorldAudienceScope::Public,
            source_ids: vec!["card:modern".into()],
            enabled: true,
            user_edited: false,
        }))
        .collect();

        let merged = merge_user_edited_world_laws(&existing, refreshed);
        assert_eq!(merged.len(), WORLD_LAWS_MAX_PER_CARD);
        assert_eq!(merged[0].id, "custom_rent");
        assert!(merged[0].user_edited);
        assert_eq!(merged[0].premise, "用户手工修正的房租前提");
        assert!(merged.iter().all(|l| l.id != "old_ai" && l.id != "dup_title"));
        assert_eq!(merged[1].id, "fresh_1");
    }

    #[test]
    fn project_world_laws_scopes_by_keywords_limits_general_laws_and_evaluates_in_engine() {
        let laws = vec![
            WorldLawItem {
                id: "mana_backlash".into(),
                title: "过度施法反噬".into(),
                premise: "连续动用高阶法术会耗空魔力回路".into(),
                consequence_pattern: "魔力透支后短时间内难以再次稳定咏唱，易出现眩晕与法术失控。".into(),
                trigger_keywords: vec!["法术".into(), "咏唱".into()],
                audience: WorldAudienceScope::Public,
                source_ids: vec!["card:mage".into(), "lore:magic_sys".into()],
                enabled: true,
                user_edited: false,
            },
            WorldLawItem {
                id: "disabled_law".into(),
                title: "已禁用规律".into(),
                premise: "前提".into(),
                consequence_pattern: "后果".into(),
                trigger_keywords: vec!["法术".into()],
                audience: WorldAudienceScope::Public,
                source_ids: vec!["card:mage".into()],
                enabled: false,
                user_edited: false,
            },
            WorldLawItem {
                id: "unrelated_law".into(),
                title: "港口关税".into(),
                premise: "商船入港需缴税".into(),
                consequence_pattern: "未缴税货物不得卸船。".into(),
                trigger_keywords: vec!["港口".into(), "商船".into()],
                audience: WorldAudienceScope::Public,
                source_ids: vec!["card:mage".into()],
                enabled: true,
                user_edited: false,
            },
            WorldLawItem {
                id: "general_1".into(),
                title: "通用规律一".into(),
                premise: "城内通用银币结算".into(),
                consequence_pattern: "大额交易通常以银币或商会票据结算。".into(),
                trigger_keywords: Vec::new(),
                audience: WorldAudienceScope::Public,
                source_ids: vec!["card:mage".into()],
                enabled: true,
                user_edited: false,
            },
            WorldLawItem {
                id: "general_2".into(),
                title: "通用规律二".into(),
                premise: "第二条通用规律应被限流".into(),
                consequence_pattern: "不应同时注入两条无关键词规律。".into(),
                trigger_keywords: Vec::new(),
                audience: WorldAudienceScope::Public,
                source_ids: vec!["card:mage".into()],
                enabled: true,
                user_edited: false,
            },
        ];

        let rules = project_world_laws_to_curated_rules(&laws, "她低声开始咏唱高阶法术");
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0].id, "law:mana_backlash");
        assert_eq!(rules[1].id, "law:general_1");
        assert!(rules[0].weakest_consequence.chars().count() <= 110);
        assert!(
            estimate_world_cue_tokens(&rules[0].weakest_consequence)
                <= WORLD_INFERENCE_MAX_CUE_TOKENS
        );

        // Verify direct end-to-end evaluation inside `world_inference::evaluate_world_inference`
        // with 0 extra LLM calls!
        let output = evaluate_world_inference(&WorldInferenceInput {
            enabled: true,
            node_id: "n1".into(),
            branch_origin: "root".into(),
            source_revision: "v1".into(),
            scene_text: "她低声开始咏唱高阶法术".into(),
            curated_rules: rules,
            active_source_ids: vec![
                "mage".into(),
                "card:mage".into(),
                "lore:magic_sys".into(),
            ],
            strict_token_budget: Some(WORLD_INFERENCE_MAX_CUE_TOKENS),
            ..Default::default()
        });
        assert_eq!(output.diagnostic.reason_code, WorldInferenceReasonCode::Adopted);
        assert_eq!(output.diagnostic.extra_model_requests, 0);
        assert!(output.candidate.is_some());
    }

    #[test]
    fn build_distillation_messages_truncates_huge_lore_cleanly() {
        let card = sample_card("c_scifi", "轨道站", "空间站实行严格氧气配给", "舱段维修");
        let huge = "氧气配给制度要求每个舱段每日记录消耗量。".repeat(1000);
        let snippets = vec![(
            "lore:o2".to_string(),
            "氧气配给".to_string(),
            huge,
        )];
        let msgs = build_world_laws_distillation_messages(&card, &snippets);
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0]["role"], "system");
        assert_eq!(msgs[1]["role"], "user");
        let user_text = msgs[1]["content"].as_str().unwrap_or("");
        assert!(user_text.contains("[card:c_scifi]"));
        assert!(user_text.contains("[lore:o2]"));
        assert!(user_text.chars().count() <= 140_000);
    }

    #[test]
    fn phase51_topic_stratified_distillation_covers_deep_economy_entries_and_filters_ui_noise() {
        let mut card = sample_card(
            "c_manor",
            "庄园",
            "简短描述",
            "庄园继承",
        );
        card.first_mes = "<div>装饰框</div>庄园面临30万G遗留到期债务与圣穗酿造节开幕。".into();

        // Simulate a card with a huge lore_0 preface followed by UI noise and deep critical entries
        // (lore_4 debt/festival, lore_6 70% pledge, lore_20 Howard's motive) far past 10,000 chars.
        let mut snippets = vec![
            (
                "lore:lore_0".to_string(),
                "序章世界观背景".to_string(),
                "世界历法与帝国概况说明。".repeat(800),
            ),
            (
                "lore:lore_ui".to_string(),
                "前端状态栏美化规则".to_string(),
                "<style>.bar{color:red}</style><script>window.x=1</script>".repeat(50),
            ),
            (
                "lore:lore_4".to_string(),
                "历法与银行核查".to_string(),
                "1602年9月15日圣穗酿造节开幕，银行每月核查30万G到期债务与展期利息。".to_string(),
            ),
            (
                "lore:lore_6".to_string(),
                "酒坊质押与独供契约".to_string(),
                "七成收益权质押给商会，三年原汁独供协议约束运力。".to_string(),
            ),
            (
                "lore:lore_20".to_string(),
                "霍华德的人物档案".to_string(),
                "银行代理人霍华德关注庄园偿债能力与资产清算窗口。".to_string(),
            ),
        ];
        // Add extra filler entries
        for i in 1..=6 {
            snippets.push((
                format!("lore:filler_{i}"),
                format!("杂项条目{i}"),
                "一些零散环境背景描述。".repeat(40),
            ));
        }

        let std_profile = crate::domain::stage::TheaterBudgetTier::Standard.profile();
        let (msgs, preview) =
            build_world_laws_distillation_request_with_budget(&card, &snippets, std_profile);
        let user_text = msgs[1]["content"].as_str().unwrap_or("");

        // UI/script noise entry excluded from eligible entries; all deep critical entries included!
        assert!(user_text.contains("[lore:lore_4]"), "deep lore_4 debt/calendar must be included");
        assert!(user_text.contains("[lore:lore_6]"), "deep lore_6 pledge contract must be included");
        assert!(user_text.contains("[lore:lore_20]"), "deep lore_20 actor motive must be included");
        assert!(user_text.contains("庄园面临30万G遗留到期债务"), "cleaned first_mes must be included");
        assert!(!user_text.contains("window.x=1"), "script UI noise must be filtered out");
        assert_eq!(preview.target_laws_min, 6);
        assert_eq!(preview.target_laws_max, 12);
        assert_eq!(preview.output_max_tokens, 8_192);
        assert_eq!(preview.coverage_pct, 100);
        assert_eq!(preview.full_entry_count, preview.included_entry_count);
        assert_eq!(preview.truncated_entry_count, 0);
        assert_eq!(preview.full_coverage_pct, 100);
        assert!(preview.estimated_input_tokens > 0);
    }

    #[test]
    fn world_laws_preview_distinguishes_full_and_truncated_lorebook_entries() {
        let card = CharacterCard {
            id: "card_trunc".into(),
            name: "测试庄园".into(),
            ..Default::default()
        };
        let mut snippets: Vec<(String, String, String)> = vec![(
            "lore:short_rule".into(),
            "简短债务规则".into(),
            "银行每月初核查到期债务，逾期将冻结酒坊收益权。".into(),
        )];
        // Add oversized entries to exceed Light's 32K input token budget and trigger bucket clipping.
        for i in 1..=8 {
            snippets.push((
                format!("lore:huge_{i}"),
                format!("帝国法典卷{i} · 制度契约与历法"),
                format!("卷{i}细则：凡领地契约、关税、债务展期、酿造节令与祭典皆按帝国法典核验执行。").repeat(450),
            ));
        }

        let light_profile = crate::domain::stage::TheaterBudgetTier::Light.profile();
        let (_, preview) =
            build_world_laws_distillation_request_with_budget(&card, &snippets, light_profile);
        assert_eq!(
            preview.included_entry_count,
            preview.full_entry_count + preview.truncated_entry_count
        );
        assert!(
            preview.truncated_entry_count > 0,
            "expected oversized entries under Light tier to be marked truncated: {preview:?}"
        );
        assert!(
            preview.full_entry_count >= 1,
            "expected short entry to remain fully included: {preview:?}"
        );
        assert!(preview.full_coverage_pct <= preview.coverage_pct);
    }
}
