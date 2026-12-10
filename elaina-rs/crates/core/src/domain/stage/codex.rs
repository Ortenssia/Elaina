//! Domain contracts for Theater Presets, Prompt Stacks, Worldbooks, Regex Scripts,
//! and Prompt Assembly Diagnostics (SillyTavern-compatible Codex).

use serde::{Deserialize, Serialize};

use super::LorebookEntry;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromptRole {
    System,
    User,
    Assistant,
}

impl Default for PromptRole {
    fn default() -> Self {
        Self::System
    }
}

impl PromptRole {
    pub fn as_api_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::User => "user",
            Self::Assistant => "assistant",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LorebookPosition {
    BeforeChar,
    AfterChar,
    AtDepth,
}

impl Default for LorebookPosition {
    fn default() -> Self {
        Self::AfterChar
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InjectionPosition {
    Relative,
    InChat,
}

impl Default for InjectionPosition {
    fn default() -> Self {
        Self::Relative
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputProtocolMode {
    /// Natural prose output with optional trailing `<stage .../>` metadata tag.
    /// Recommended for SillyTavern cards and community presets.
    DirectNarrative,
    /// Structured NDJSON multi-beat director output used by native companion theater.
    DirectorNdjson,
}

impl Default for OutputProtocolMode {
    fn default() -> Self {
        Self::DirectNarrative
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoleMergeStrategy {
    /// Send messages as assembled (system/user/assistant roles preserved).
    Native,
    /// Merge adjacent messages with the same role into one message.
    MergeConsecutive,
    /// Merge all leading system messages into one system prompt and alternate user/assistant.
    StrictAlternating,
}

impl Default for RoleMergeStrategy {
    fn default() -> Self {
        Self::MergeConsecutive
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrefillMode {
    Disabled,
    /// Append a trailing `assistant` message with `assistant_prefill` content.
    AssistantMessage,
    /// Append `assistant_prefill` as a trailing user continuation hint for providers
    /// that reject trailing assistant messages.
    FallbackUserHint,
}

impl Default for PrefillMode {
    fn default() -> Self {
        Self::Disabled
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SamplingParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_p: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_k: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frequency_penalty: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presence_penalty: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    #[serde(default = "default_context_budget_chars")]
    pub context_budget_chars: usize,
    #[serde(default)]
    pub stop: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include_stream_usage: Option<bool>,
}

fn default_context_budget_chars() -> usize {
    24_000
}

impl Default for SamplingParams {
    fn default() -> Self {
        Self {
            temperature: Some(0.9),
            top_p: Some(0.95),
            top_k: None,
            frequency_penalty: None,
            presence_penalty: None,
            max_tokens: Some(2400),
            context_budget_chars: default_context_budget_chars(),
            stop: Vec::new(),
            thinking_mode: None,
            include_stream_usage: None,
        }
    }
}

/// Per-model dedicated overrides (`ModelProfile > Preset > Global`) persisted in Theater catalog.
/// Every optional field means "inherit from active preset/global" when `None`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterModelProfile {
    pub id: String,
    #[serde(default)]
    pub provider: String,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vendor_logo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_p: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_k: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frequency_penalty: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presence_penalty: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_budget_chars: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role_merge_strategy: Option<RoleMergeStrategy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefill_mode: Option<PrefillMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include_stream_usage: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_input_per_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_cached_input_per_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_output_per_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_currency: Option<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub updated_at: String,
}

/// Overlay non-empty fields from a `TheaterModelProfile` onto an effective `TheaterPreset`.
pub fn apply_model_profile_to_preset(
    preset: &TheaterPreset,
    profile: &TheaterModelProfile,
) -> TheaterPreset {
    let mut out = preset.clone();
    if let Some(v) = profile.temperature {
        out.sampling.temperature = Some(v);
    }
    if let Some(v) = profile.top_p {
        out.sampling.top_p = Some(v);
    }
    if let Some(v) = profile.top_k {
        out.sampling.top_k = Some(v);
    }
    if let Some(v) = profile.frequency_penalty {
        out.sampling.frequency_penalty = Some(v);
    }
    if let Some(v) = profile.presence_penalty {
        out.sampling.presence_penalty = Some(v);
    }
    if let Some(v) = profile.max_tokens {
        out.sampling.max_tokens = Some(v);
    }
    if let Some(v) = profile.context_budget_chars {
        if v >= 2000 {
            out.sampling.context_budget_chars = v;
        }
    }
    if let Some(ref mode) = profile.thinking_mode {
        let normalized = match mode.trim().to_ascii_lowercase().as_str() {
            "on" | "enabled" => Some("enabled".to_string()),
            "off" | "disabled" => Some("disabled".to_string()),
            _ => None,
        };
        if normalized.is_some() {
            out.sampling.thinking_mode = normalized;
        }
    }
    if let Some(v) = profile.include_stream_usage {
        out.sampling.include_stream_usage = Some(v);
    }
    if let Some(strategy) = profile.role_merge_strategy {
        out.role_merge = strategy;
    }
    if let Some(prefill) = profile.prefill_mode {
        out.prefill_mode = prefill;
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegexPlacement {
    UserInput,
    AiOutput,
    PromptOnly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegexScript {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub find_regex: String,
    #[serde(default)]
    pub replace_string: String,
    #[serde(default = "default_regex_placement")]
    pub placement: Vec<RegexPlacement>,
    #[serde(default)]
    pub markdown_only: bool,
    #[serde(default)]
    pub prompt_only: bool,
    #[serde(default)]
    pub run_on_edit: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_depth: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_depth: Option<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trim_strings: Vec<String>,
}

fn default_true() -> bool {
    true
}

fn default_regex_placement() -> Vec<RegexPlacement> {
    vec![RegexPlacement::AiOutput]
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptBlock {
    pub id: String,
    pub name: String,
    /// Stable identifier (e.g. `main`, `worldInfoBefore`, `charDescription`, `chatHistory`,
    /// `postHistory`, or custom block identifier).
    #[serde(default)]
    pub identifier: String,
    #[serde(default)]
    pub role: PromptRole,
    #[serde(default)]
    pub content: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Marker blocks expand dynamic runtime sections (character card, worldbook, history).
    #[serde(default)]
    pub marker: bool,
    #[serde(default)]
    pub injection_position: InjectionPosition,
    #[serde(default)]
    pub injection_depth: usize,
    #[serde(default = "default_order")]
    pub injection_order: i32,
}

fn default_order() -> i32 {
    100
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterPreset {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub builtin: bool,
    #[serde(default)]
    pub output_mode: OutputProtocolMode,
    #[serde(default)]
    pub role_merge: RoleMergeStrategy,
    #[serde(default)]
    pub prefill_mode: PrefillMode,
    #[serde(default)]
    pub assistant_prefill: String,
    #[serde(default)]
    pub sampling: SamplingParams,
    #[serde(default = "default_lore_max_entries")]
    pub lorebook_max_entries: usize,
    #[serde(default = "default_lore_max_chars")]
    pub lorebook_max_chars: usize,
    #[serde(default = "default_lore_semantic_threshold")]
    pub lorebook_semantic_threshold: f32,
    #[serde(default = "default_lore_recursive_depth")]
    pub lorebook_recursive_depth: usize,
    #[serde(default = "default_lore_scan_depth")]
    pub lorebook_scan_depth: usize,
    #[serde(default)]
    pub prompts: Vec<PromptBlock>,
    #[serde(default)]
    pub regex_scripts: Vec<RegexScript>,
    #[serde(default)]
    pub updated_at: String,
}

fn default_lore_max_entries() -> usize {
    32
}

fn default_lore_max_chars() -> usize {
    24_000
}

fn default_lore_semantic_threshold() -> f32 {
    0.42
}

fn default_lore_recursive_depth() -> usize {
    2
}

fn default_lore_scan_depth() -> usize {
    4
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Worldbook {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub enabled_globally: bool,
    #[serde(default = "default_true")]
    pub use_semantic: bool,
    #[serde(default = "default_scan_depth")]
    pub scan_depth: usize,
    #[serde(default = "default_lore_max_entries")]
    pub max_entries: usize,
    #[serde(default = "default_lore_max_chars")]
    pub max_chars: usize,
    #[serde(default)]
    pub entries: Vec<LorebookEntry>,
    #[serde(default)]
    pub updated_at: String,
}

fn default_scan_depth() -> usize {
    8
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LorebookHitTrace {
    pub worldbook_name: String,
    pub entry_id: String,
    pub entry_name: String,
    pub position: LorebookPosition,
    pub depth: usize,
    pub reason: String,
    pub score: f32,
    pub chars: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptTraceMessage {
    pub role: String,
    pub source: String,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterTurnMetrics {
    pub provider: String,
    pub model: String,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub cached_tokens: u64,
    pub total_tokens: u64,
    pub cache_hit_ratio: f32,
    pub ttft_ms: u64,
    pub total_ms: u64,
    pub tps: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimated_cost_usd: Option<f64>,
    #[serde(default)]
    pub usage_estimated: bool,
}

/// Normalize provider usage payloads (OpenAI / DeepSeek / Anthropic / Gemini) into unified
/// metrics with cache hit ratio, TTFT, TPS, and reference USD cost estimation.
#[allow(clippy::too_many_arguments)]
pub fn build_theater_turn_metrics(
    raw_usage: Option<&serde_json::Value>,
    prompt_chars: usize,
    output_chars: usize,
    provider: &str,
    model: &str,
    ttft_ms: u64,
    total_ms: u64,
    gen_ms: u64,
    model_profile: Option<&TheaterModelProfile>,
) -> TheaterTurnMetrics {
    let mut prompt_tokens = 0u64;
    let mut completion_tokens = 0u64;
    let mut cached_tokens = 0u64;
    let mut usage_estimated = true;

    if let Some(u) = raw_usage {
        let raw_p = u
            .get("prompt_tokens")
            .or_else(|| u.get("input_tokens"))
            .or_else(|| u.get("promptTokenCount"))
            .and_then(|v| v.as_u64());
        let raw_c = u
            .get("completion_tokens")
            .or_else(|| u.get("output_tokens"))
            .or_else(|| u.get("candidatesTokenCount"))
            .and_then(|v| v.as_u64());
        // Gemini reports internal thinking tokens separately from candidatesTokenCount.
        let gemini_thoughts = u
            .get("thoughtsTokenCount")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let anthropic_cache_read = u
            .get("cache_read_input_tokens")
            .and_then(|v| v.as_u64());
        let anthropic_cache_create = u
            .get("cache_creation_input_tokens")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let cached = u
            .get("prompt_tokens_details")
            .and_then(|d| d.get("cached_tokens"))
            .or_else(|| {
                u.get("input_tokens_details")
                    .and_then(|d| d.get("cached_tokens"))
            })
            .or_else(|| u.get("prompt_cache_hit_tokens"))
            .or_else(|| u.get("cache_read_input_tokens"))
            .or_else(|| u.get("cachedContentTokenCount"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);

        if raw_p.is_some() || raw_c.is_some() {
            usage_estimated = false;
            // Anthropic's `input_tokens` excludes cached read/creation tokens; fold them in
            // so total prompt tokens and cache_hit_ratio reflect the full prompt.
            let total_in = if u.get("input_tokens").is_some()
                && (anthropic_cache_read.is_some() || anthropic_cache_create > 0)
            {
                raw_p
                    .unwrap_or(0)
                    .saturating_add(anthropic_cache_read.unwrap_or(0))
                    .saturating_add(anthropic_cache_create)
            } else {
                raw_p.unwrap_or(0)
            };
            prompt_tokens = total_in;
            completion_tokens = raw_c.unwrap_or(0).saturating_add(gemini_thoughts);
            cached_tokens = cached.min(prompt_tokens);
        }
    }

    if usage_estimated {
        // Approximate CJK-heavy token count (~2.1 chars per token)
        prompt_tokens = ((prompt_chars as f64) / 2.1).ceil() as u64;
        completion_tokens = ((output_chars as f64) / 2.1).ceil().max(1.0) as u64;
    }

    let total_tokens = prompt_tokens.saturating_add(completion_tokens);
    let cache_hit_ratio = if prompt_tokens > 0 {
        (cached_tokens as f32 / prompt_tokens as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let effective_gen_ms = if gen_ms > 0 { gen_ms } else { total_ms.max(1) };
    let tps = if completion_tokens > 0 {
        (completion_tokens as f32) / (effective_gen_ms as f32 / 1000.0)
    } else {
        0.0
    };
    let estimated_cost_usd = estimate_profile_cost_usd(
        model_profile,
        prompt_tokens,
        cached_tokens,
        completion_tokens,
    )
    .or_else(|| {
        estimate_reference_cost_usd(model, prompt_tokens, cached_tokens, completion_tokens)
    });

    TheaterTurnMetrics {
        provider: provider.to_string(),
        model: model.to_string(),
        prompt_tokens,
        completion_tokens,
        cached_tokens,
        total_tokens,
        cache_hit_ratio,
        ttft_ms,
        total_ms,
        tps,
        estimated_cost_usd,
        usage_estimated,
    }
}

/// Compute USD cost from a user's `TheaterModelProfile` custom relay pricing if configured.
fn estimate_profile_cost_usd(
    profile: Option<&TheaterModelProfile>,
    prompt_tokens: u64,
    cached_tokens: u64,
    completion_tokens: u64,
) -> Option<f64> {
    let p = profile?;
    if p.price_input_per_m.is_none()
        && p.price_cached_input_per_m.is_none()
        && p.price_output_per_m.is_none()
    {
        return None;
    }
    let in_p = p.price_input_per_m.unwrap_or(0.0).max(0.0);
    let cache_p = p
        .price_cached_input_per_m
        .unwrap_or(in_p * 0.25)
        .max(0.0);
    let out_p = p.price_output_per_m.unwrap_or(0.0).max(0.0);
    let uncached_in = prompt_tokens.saturating_sub(cached_tokens) as f64;
    let raw_cost = (uncached_in * in_p
        + (cached_tokens as f64) * cache_p
        + (completion_tokens as f64) * out_p)
        / 1_000_000.0;
    let is_cny = p
        .price_currency
        .as_deref()
        .map(|c| c.eq_ignore_ascii_case("CNY"))
        .unwrap_or(false);
    Some(if is_cny { raw_cost / 7.25 } else { raw_cost })
}

/// Reference USD pricing per 1M tokens `(input_uncached, input_cached, output)`.
/// Returns `None` for unknown/local models so the UI never displays fabricated prices.
fn estimate_reference_cost_usd(
    model: &str,
    prompt_tokens: u64,
    cached_tokens: u64,
    completion_tokens: u64,
) -> Option<f64> {
    let m = model.trim().to_ascii_lowercase();
    let (in_p, cache_p, out_p): (f64, f64, f64) = if m.contains("deepseek-reasoner") || m.contains("deepseek-r1") {
        (0.55, 0.14, 2.19)
    } else if m.contains("deepseek") {
        (0.27, 0.07, 1.10)
    } else if m.contains("claude") && m.contains("opus") {
        (15.0, 1.50, 75.0)
    } else if m.contains("claude") && m.contains("haiku") {
        (0.80, 0.08, 4.0)
    } else if m.contains("claude") {
        (3.0, 0.30, 15.0)
    } else if m.contains("gemini-2.5-pro") || m.contains("gemini-pro") {
        (1.25, 0.31, 10.0)
    } else if m.contains("gemini") && m.contains("flash-lite") {
        (0.10, 0.025, 0.40)
    } else if m.contains("gemini") && m.contains("flash") {
        (0.30, 0.075, 2.50)
    } else if m.contains("gpt-4o-mini") || m.contains("gpt-4.1-mini") || m.contains("gpt-5-mini") {
        (0.40, 0.10, 1.60)
    } else if m.contains("gpt-4.1") || m.contains("gpt-4o") || m.contains("gpt-5") {
        (2.50, 1.25, 10.0)
    } else if m.contains("qwen") && (m.contains("max") || m.contains("plus")) {
        (0.40, 0.10, 1.20)
    } else if m.contains("glm-4") {
        (0.70, 0.18, 2.10)
    } else {
        return None;
    };

    let uncached_in = prompt_tokens.saturating_sub(cached_tokens) as f64;
    let cost = (uncached_in * in_p + (cached_tokens as f64) * cache_p + (completion_tokens as f64) * out_p)
        / 1_000_000.0;
    Some(cost)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptAssemblyTrace {
    pub preset_id: String,
    pub preset_name: String,
    pub output_mode: OutputProtocolMode,
    pub total_chars: usize,
    #[serde(default)]
    pub estimated_tokens: usize,
    #[serde(default)]
    pub context_budget_tokens: usize,
    pub history_turns_included: usize,
    #[serde(default)]
    pub lorebook_hits: Vec<LorebookHitTrace>,
    #[serde(default)]
    pub applied_regex_names: Vec<String>,
    #[serde(default)]
    pub warnings: Vec<String>,
    #[serde(default)]
    pub messages: Vec<PromptTraceMessage>,
}

pub const BUILTIN_PRESET_DIRECT_ID: &str = "preset_builtin_tavern_direct";
pub const BUILTIN_PRESET_DIRECTOR_ID: &str = "preset_builtin_vn_director";
pub const BUILTIN_PERSONA_TRAVELER_ID: &str = "persona_builtin_traveler";

/// Player identity profile (`{{user}}` name override + `personaDescription` slot).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserPersona {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_path: Option<String>,
    #[serde(default)]
    pub updated_at: String,
}

pub fn default_user_persona() -> UserPersona {
    UserPersona {
        id: BUILTIN_PERSONA_TRAVELER_ID.to_string(),
        name: "旅人".to_string(),
        description: String::new(),
        avatar_path: None,
        updated_at: String::new(),
    }
}

pub fn default_direct_narrative_preset() -> TheaterPreset {
    TheaterPreset {
        id: BUILTIN_PRESET_DIRECT_ID.to_string(),
        name: "酒馆叙事直出（默认）".to_string(),
        description: "自然长文直出，完整兼容酒馆角色卡、富文本与状态栏，末尾附轻量舞台标签驱动表情与切景。".to_string(),
        builtin: true,
        output_mode: OutputProtocolMode::DirectNarrative,
        role_merge: RoleMergeStrategy::MergeConsecutive,
        prefill_mode: PrefillMode::Disabled,
        assistant_prefill: String::new(),
        sampling: SamplingParams::default(),
        lorebook_max_entries: 32,
        lorebook_max_chars: 24_000,
        lorebook_semantic_threshold: 0.42,
        lorebook_recursive_depth: 2,
        lorebook_scan_depth: 4,
        prompts: vec![
            PromptBlock {
                id: "blk_main".into(),
                name: "主叙事指令 (Main Prompt)".into(),
                identifier: "main".into(),
                role: PromptRole::System,
                content: "请以沉浸、细腻、忠于人物设定的小说笔法推进 {{char}} 与 {{user}} 之间的互动剧情。自然融合动作描写、神态、心理与对白，保持角色口吻与性格连贯，不要代替 {{user}} 做出决定或说出未表达的台词。如果角色卡或世界书约定了状态栏格式，请严格保留并更新最新数值。".into(),
                enabled: true,
                marker: false,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 10,
            },
            PromptBlock {
                id: "blk_typography_guide".into(),
                name: "文稿标点排版约定（可选）".into(),
                identifier: "typography_guide".into(),
                role: PromptRole::System,
                content: "排版建议：角色说出口的台词用“”或「」包裹，动作神态与心理描写可用（）或 *斜体*，关键物品、法术或专有名词用『』标出，地点或场景切换抬头可用【】单独成行。".into(),
                enabled: true,
                marker: false,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 15,
            },
            PromptBlock {
                id: "blk_wi_before".into(),
                name: "世界书 · 角色设定前".into(),
                identifier: "worldInfoBefore".into(),
                role: PromptRole::System,
                content: String::new(),
                enabled: true,
                marker: true,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 20,
            },
            PromptBlock {
                id: "blk_persona_desc".into(),
                name: "玩家人设档案 (Persona)".into(),
                identifier: "personaDescription".into(),
                role: PromptRole::System,
                content: String::new(),
                enabled: true,
                marker: true,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 25,
            },
            PromptBlock {
                id: "blk_char_desc".into(),
                name: "角色卡 · 外观与背景".into(),
                identifier: "charDescription".into(),
                role: PromptRole::System,
                content: String::new(),
                enabled: true,
                marker: true,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 30,
            },
            PromptBlock {
                id: "blk_char_pers".into(),
                name: "角色卡 · 性格特征".into(),
                identifier: "charPersonality".into(),
                role: PromptRole::System,
                content: String::new(),
                enabled: true,
                marker: true,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 40,
            },
            PromptBlock {
                id: "blk_scenario".into(),
                name: "角色卡 · 初始场景".into(),
                identifier: "scenario".into(),
                role: PromptRole::System,
                content: String::new(),
                enabled: true,
                marker: true,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 50,
            },
            PromptBlock {
                id: "blk_wi_after".into(),
                name: "世界书 · 角色设定后".into(),
                identifier: "worldInfoAfter".into(),
                role: PromptRole::System,
                content: String::new(),
                enabled: true,
                marker: true,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 60,
            },
            PromptBlock {
                id: "blk_examples".into(),
                name: "角色卡 · 对话范例".into(),
                identifier: "dialogueExamples".into(),
                role: PromptRole::System,
                content: String::new(),
                enabled: true,
                marker: true,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 70,
            },
            PromptBlock {
                id: "blk_history".into(),
                name: "历史对话记录 (Chat History)".into(),
                identifier: "chatHistory".into(),
                role: PromptRole::System,
                content: String::new(),
                enabled: true,
                marker: true,
                injection_position: InjectionPosition::Relative,
                injection_depth: 0,
                injection_order: 80,
            },
            PromptBlock {
                id: "blk_post_history".into(),
                name: "角色卡 · 后置指令 (Post-History)".into(),
                identifier: "postHistory".into(),
                role: PromptRole::System,
                content: String::new(),
                enabled: true,
                marker: true,
                injection_position: InjectionPosition::InChat,
                injection_depth: 0,
                injection_order: 90,
            },
            PromptBlock {
                id: "blk_author_tail".into(),
                name: "尾部补充约束 / 文风提醒 (@D0)".into(),
                identifier: "custom_tail_guard".into(),
                role: PromptRole::System,
                content: String::new(),
                enabled: false,
                marker: false,
                injection_position: InjectionPosition::InChat,
                injection_depth: 0,
                injection_order: 100,
            },
        ],
        regex_scripts: Vec::new(),
        updated_at: String::new(),
    }
}

pub fn default_director_ndjson_preset() -> TheaterPreset {
    let mut preset = default_direct_narrative_preset();
    preset.id = BUILTIN_PRESET_DIRECTOR_ID.to_string();
    preset.name = "视觉小说导演（NDJSON 多节拍）".to_string();
    preset.description = "结构化 NDJSON 多节拍演出协议，适合原生伊蕾娜伴侣剧场与精细镜头/TTS 节拍编排。".to_string();
    preset.output_mode = OutputProtocolMode::DirectorNdjson;
    preset.sampling.temperature = Some(0.82);
    preset.sampling.max_tokens = Some(1400);
    preset
}
