//! Domain contracts for Theater Presets, Prompt Stacks, Worldbooks, Regex Scripts,
//! and Prompt Assembly Diagnostics (SillyTavern-compatible Codex).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::world_inference::WorldInferenceDiagnostic;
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
    #[serde(rename = "an_top", alias = "ANTop", alias = "before_an")]
    ANTop,
    #[serde(rename = "an_bottom", alias = "ANBottom", alias = "after_an")]
    ANBottom,
    AtDepth,
    #[serde(rename = "em_top", alias = "EMTop", alias = "before_em")]
    EMTop,
    #[serde(rename = "em_bottom", alias = "EMBottom", alias = "after_em")]
    EMBottom,
    #[serde(rename = "outlet", alias = "Outlet")]
    Outlet,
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
    /// SillyTavern Semi-Strict: keep leading system, convert mid-chat system to user, merge adjacent same-role.
    MergeConsecutive,
    /// SillyTavern Strict: keep leading system, convert mid-chat system to user with boundary marker, alternate roles.
    StrictAlternating,
    /// SillyTavern Single-User: fold all conversation blocks into one user prompt under leading system.
    SingleUser,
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
    pub repetition_penalty: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_p: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u32>,
    #[serde(default = "default_context_budget_chars")]
    pub context_budget_chars: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_budget_tokens: Option<usize>,
    #[serde(default)]
    pub stop: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include_stream_usage: Option<bool>,
}

fn default_context_budget_chars() -> usize {
    192_000
}

impl Default for SamplingParams {
    fn default() -> Self {
        Self {
            temperature: Some(0.9),
            top_p: Some(0.95),
            top_k: None,
            frequency_penalty: None,
            presence_penalty: None,
            repetition_penalty: None,
            min_p: None,
            max_tokens: Some(2400),
            context_budget_chars: default_context_budget_chars(),
            context_budget_tokens: None,
            stop: Vec::new(),
            thinking_mode: None,
            reasoning_effort: None,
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
    pub context_budget_tokens: Option<usize>,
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
    if let Some(v) = profile.context_budget_tokens {
        if v >= 1_024 {
            out.sampling.context_budget_tokens = Some(v);
        }
    } else if let Some(v) = profile.context_budget_chars {
        if v >= 2000 {
            out.sampling.context_budget_chars = v;
            out.sampling.context_budget_tokens = None;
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
    SlashCommand,
    PromptOnly,
    WorldInfo,
    Reasoning,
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
    /// SillyTavern `substituteRegex`: 0 = None, 1 = Raw macro substitution in `findRegex`,
    /// 2 = Escaped regex macro substitution in `findRegex`.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub substitute_regex: u8,
}

fn is_zero_u8(v: &u8) -> bool {
    *v == 0
}

fn is_false(v: &bool) -> bool {
    !*v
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
    #[serde(default)]
    pub id: String,
    #[serde(default)]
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
    /// SillyTavern `forbid_overrides`: when true, prevents character card `system_prompt` /
    /// `post_history_instructions` from overriding this preset block.
    #[serde(default, skip_serializing_if = "is_false")]
    pub forbid_overrides: bool,
}

fn default_order() -> i32 {
    100
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SPresetScriptHook {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub script: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SPresetToolBinding {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameters: Option<Value>,
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub stealth: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SPresetOutputPreprocessing {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub script: String,
    #[serde(default)]
    pub consume_tool_calls: bool,
    #[serde(default)]
    pub tool_call_formatter: SPresetScriptHook,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SPresetChatSquash {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub user_prefix: String,
    #[serde(default)]
    pub user_suffix: String,
    #[serde(default)]
    pub char_prefix: String,
    #[serde(default)]
    pub char_suffix: String,
    #[serde(default)]
    pub enable_stop_string: bool,
    #[serde(default)]
    pub stop_string: String,
    #[serde(default)]
    pub enable_squashed_separator: bool,
    #[serde(default)]
    pub squashed_separator_string: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub separate_chat_history: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub user_role_system: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub prefix_system: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub suffix_system: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub conditional_enabled: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub conditional_tag: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub squashed_post_script_enable: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub squashed_post_script: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SPresetForcedPostProcessing {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub mode: String,
}

/// Preserved `extensions.SPreset` runtime contract imported from SillyTavern presets
/// (executed inside Elaina's isolated `elaina-sandbox` V8 preset runtime).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterSPresetConfig {
    #[serde(default)]
    pub chat_squash: SPresetChatSquash,
    #[serde(default)]
    pub tool_bindings: BTreeMap<String, SPresetToolBinding>,
    #[serde(default)]
    pub final_request_processing: SPresetScriptHook,
    #[serde(default)]
    pub output_preprocessing: SPresetOutputPreprocessing,
    #[serde(default)]
    pub forced_post_processing: SPresetForcedPostProcessing,
}

impl TheaterSPresetConfig {
    pub fn has_any_feature(&self) -> bool {
        self.chat_squash.enabled
            || !self.tool_bindings.is_empty()
            || !self.final_request_processing.script.trim().is_empty()
            || !self.output_preprocessing.script.trim().is_empty()
            || !self.output_preprocessing.tool_call_formatter.script.trim().is_empty()
            || self.effective_forced_role_merge().is_some()
    }

    pub fn effective_forced_role_merge(&self) -> Option<RoleMergeStrategy> {
        if !self.forced_post_processing.enabled {
            return None;
        }
        match self
            .forced_post_processing
            .mode
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "strict" | "strict-tools" | "strict_alternating" => {
                Some(RoleMergeStrategy::StrictAlternating)
            }
            // ST `merge`/`merge-tools` merges adjacent same-role without converting mid-chat system;
            // mapped to the closest supported `MergeConsecutive` strategy while keeping the 4-variant enum intact.
            "semi" | "semi-tools" | "merge" | "merge-tools" | "merge_consecutive" => {
                Some(RoleMergeStrategy::MergeConsecutive)
            }
            "single" | "single-tools" | "single_user" => Some(RoleMergeStrategy::SingleUser),
            // In SillyTavern, empty string `""` is the canonical value for "None" (`RoleMergeStrategy::Native`).
            "" | "none" | "native" => Some(RoleMergeStrategy::Native),
            _ => None,
        }
    }

    pub fn is_request_hook_active(&self) -> bool {
        (self.final_request_processing.enabled
            && !self.final_request_processing.script.trim().is_empty())
            || self.chat_squash.enabled
            || self.tool_bindings.values().any(|t| t.enabled)
    }

    pub fn is_output_hook_active(&self) -> bool {
        self.output_preprocessing.enabled
            && (!self.output_preprocessing.script.trim().is_empty()
                || (self.output_preprocessing.consume_tool_calls
                    && self.output_preprocessing.tool_call_formatter.enabled
                    && !self
                        .output_preprocessing
                        .tool_call_formatter
                        .script
                        .trim()
                        .is_empty()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TavernHelperButton {
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_true")]
    pub visible: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TavernHelperScript {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub content: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub info: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buttons: Vec<TavernHelperButton>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_json: Option<String>,
}

/// Extract SillyTavern `extensions.tavern_helper` scripts from either object (`{ scripts: [...] }`)
/// or tuple-array (`[["scripts", [...]]]`) representations.
pub fn extract_tavern_helper_scripts(extensions: Option<&serde_json::Value>) -> Vec<TavernHelperScript> {
    let Some(ext) = extensions else {
        return Vec::new();
    };
    let Some(th) = ext.get("tavern_helper") else {
        return Vec::new();
    };
    let scripts_val = if let Some(arr) = th.as_array() {
        arr.iter().find_map(|pair| {
            let items = pair.as_array()?;
            (items.first()?.as_str() == Some("scripts")).then(|| items.get(1))?
        })
    } else if let Some(obj) = th.as_object() {
        obj.get("scripts")
    } else {
        None
    };
    let Some(list) = scripts_val.and_then(serde_json::Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (idx, item) in list.iter().enumerate() {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let item_type = obj.get("type").and_then(serde_json::Value::as_str).unwrap_or("script");
        if item_type == "folder" {
            // Flatten folder scripts cleanly so nested script bundles also run.
            if let Some(children) = obj.get("scripts").and_then(serde_json::Value::as_array) {
                for (cidx, child) in children.iter().enumerate() {
                    if let Some(parsed) = parse_single_tavern_helper_script(child, idx * 100 + cidx) {
                        out.push(parsed);
                    }
                }
            }
            continue;
        }
        if let Some(parsed) = parse_single_tavern_helper_script(item, idx) {
            out.push(parsed);
        }
    }
    out
}

fn parse_single_tavern_helper_script(
    item: &serde_json::Value,
    idx: usize,
) -> Option<TavernHelperScript> {
    let obj = item.as_object()?;
    let content = obj
        .get("content")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_string();
    if content.trim().is_empty() {
        return None;
    }
    let id = obj
        .get("id")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| format!("th_script_{idx}"));
    let name = obj
        .get("name")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| format!("卡内脚本 #{idx}"));
    let info = obj
        .get("info")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_string();
    let enabled = obj
        .get("enabled")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    let buttons = obj
        .get("button")
        .and_then(|b| b.get("buttons"))
        .or_else(|| obj.get("buttons"))
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|b| {
                    let bobj = b.as_object()?;
                    let bname = bobj.get("name")?.as_str()?.trim().to_string();
                    if bname.is_empty() {
                        return None;
                    }
                    let visible = bobj
                        .get("visible")
                        .and_then(serde_json::Value::as_bool)
                        .unwrap_or(true);
                    Some(TavernHelperButton {
                        name: bname,
                        visible,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let data_json = obj
        .get("data")
        .filter(|v| !v.is_null() && v.as_object().is_none_or(|m| !m.is_empty()))
        .and_then(|v| serde_json::to_string(v).ok());
    Some(TavernHelperScript {
        id,
        name,
        content,
        info,
        enabled,
        buttons,
        data_json,
    })
}

/// Explicit prompt-assembly capabilities for a `TheaterPreset`.
/// Replaces scattered `if preset.builtin` checks across prompt assembly and history projection
/// while preserving 100% behavioral isolation between builtin and external SillyTavern presets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetPromptCapabilities {
    /// Governs `# 舞台直出协议`, `# 当前舞台状态 (@D1)`, and builtin continue nudge/anchor.
    pub inject_stage_protocol: bool,
    /// Governs synthetic `# 角色档案` / `# 世界观设定` headers around marker blocks.
    pub wrap_marker_headers: bool,
    /// Governs feeding `raw_output` vs clean `display_text` in history & `continue`.
    pub prefer_raw_history: bool,
    /// Governs sinking non-constant `BeforeChar`/`AfterChar` lorebooks to `@D1`.
    pub sink_dynamic_lore_to_tail: bool,
    /// Governs whether Consciousness `@D2` discipline notes append narrative/player-agency/ending/style
    /// directives (`Some(true)` for built-in presets, `Some(false)` for third-party presets so they
    /// retain full narrative and player-agency ownership; `None` falls back to `preset.builtin`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_consciousness_narrative_directives: Option<bool>,
}

impl PresetPromptCapabilities {
    pub fn for_builtin() -> Self {
        Self {
            inject_stage_protocol: true,
            wrap_marker_headers: true,
            prefer_raw_history: false,
            sink_dynamic_lore_to_tail: true,
            allow_consciousness_narrative_directives: Some(true),
        }
    }

    pub fn for_external() -> Self {
        Self {
            inject_stage_protocol: false,
            wrap_marker_headers: false,
            prefer_raw_history: true,
            sink_dynamic_lore_to_tail: false,
            allow_consciousness_narrative_directives: Some(false),
        }
    }

    pub fn default_for_builtin(builtin: bool) -> Self {
        if builtin {
            Self::for_builtin()
        } else {
            Self::for_external()
        }
    }

    pub fn allows_consciousness_narrative_directives(&self, preset_builtin: bool) -> bool {
        self.allow_consciousness_narrative_directives
            .unwrap_or(preset_builtin)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TheaterPreset {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_update_url: Option<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub scope_tag: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default)]
    pub builtin: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<PresetPromptCapabilities>,
    #[serde(default)]
    pub output_mode: OutputProtocolMode,
    #[serde(default)]
    pub role_merge: RoleMergeStrategy,
    #[serde(default)]
    pub prefill_mode: PrefillMode,
    #[serde(default)]
    pub assistant_prefill: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub continue_nudge_prompt: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub continue_postfix: String,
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tavern_helper_scripts: Vec<TavernHelperScript>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spreset: Option<TheaterSPresetConfig>,
    #[serde(default = "default_true")]
    pub spreset_enabled: bool,
    #[serde(default)]
    pub updated_at: String,
}

impl TheaterPreset {
    /// Resolve effective prompt-assembly capabilities, falling back to builtin/external defaults
    /// when `capabilities` is `None` (including legacy persisted presets).
    pub fn effective_capabilities(&self) -> PresetPromptCapabilities {
        self.capabilities
            .clone()
            .unwrap_or_else(|| PresetPromptCapabilities::default_for_builtin(self.builtin))
    }

    /// Resolve whether Consciousness `@D2` discipline injection may append narrative/player-agency
    /// directives for this preset (`true` for built-in presets, `false` for third-party presets
    /// unless explicitly overridden on `capabilities`).
    pub fn allows_consciousness_narrative_directives(&self) -> bool {
        self.effective_capabilities()
            .allows_consciousness_narrative_directives(self.builtin)
    }

    /// Effective `RoleMergeStrategy`, honoring SPreset `ForcedPostProcessing` when active.
    pub fn effective_role_merge(&self) -> RoleMergeStrategy {
        if self.spreset_enabled {
            if let Some(forced) = self
                .spreset
                .as_ref()
                .and_then(TheaterSPresetConfig::effective_forced_role_merge)
            {
                return forced;
            }
        }
        self.role_merge
    }
}

fn default_lore_max_entries() -> usize {
    32
}

fn default_lore_max_chars() -> usize {
    24_000
}

fn default_lore_semantic_threshold() -> f32 {
    crate::domain::stage::lorebook::MIN_SEMANTIC_ACTIVATION_THRESHOLD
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
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub scope_tag: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default)]
    pub enabled_globally: bool,
    #[serde(default)]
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cached_tokens: Option<u64>,
    pub total_tokens: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_hit_ratio: Option<f32>,
    pub ttft_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_prose_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_assemble_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script_ms: Option<u64>,
    pub total_ms: u64,
    pub tps: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimated_cost_usd: Option<f64>,
    #[serde(default)]
    pub usage_estimated: bool,
}

impl TheaterTurnMetrics {
    pub fn with_stage_timings(
        mut self,
        first_prose_ms: Option<u64>,
        prompt_assemble_ms: Option<u64>,
        script_ms: Option<u64>,
    ) -> Self {
        self.first_prose_ms = first_prose_ms;
        self.prompt_assemble_ms = prompt_assemble_ms;
        self.script_ms = script_ms;
        self
    }
}

/// Normalize provider usage payloads (OpenAI / DeepSeek / Anthropic / Gemini) into unified
/// metrics with honest cache accounting (`None` when unreported vs `Some(0)` when reported zero),
/// TTFT, TPS, and reference USD cost estimation.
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
    let mut cached_tokens: Option<u64> = None;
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
        let raw_cached = u
            .get("prompt_tokens_details")
            .and_then(|d| d.get("cached_tokens"))
            .or_else(|| {
                u.get("input_tokens_details")
                    .and_then(|d| d.get("cached_tokens"))
            })
            .or_else(|| u.get("prompt_cache_hit_tokens"))
            .or_else(|| u.get("cache_read_input_tokens"))
            .or_else(|| u.get("cachedContentTokenCount"))
            .and_then(|v| v.as_u64());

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
            } else if let Some(p) = raw_p {
                p
            } else {
                // Provider reported completion tokens without prompt tokens: estimate prompt
                // tokens from prompt_chars rather than fabricating 0.
                ((prompt_chars as f64) / 2.1).ceil() as u64
            };
            prompt_tokens = total_in;
            completion_tokens = raw_c.unwrap_or(0).saturating_add(gemini_thoughts);
            cached_tokens = raw_cached.map(|val| val.min(prompt_tokens));
        }
    }

    if usage_estimated {
        // Approximate CJK-heavy token count (~2.1 chars per token)
        prompt_tokens = ((prompt_chars as f64) / 2.1).ceil() as u64;
        completion_tokens = ((output_chars as f64) / 2.1).ceil().max(1.0) as u64;
        cached_tokens = None;
    }

    let total_tokens = prompt_tokens.saturating_add(completion_tokens);
    let cache_hit_ratio = if !usage_estimated && prompt_tokens > 0 {
        cached_tokens.map(|ct| (ct as f32 / prompt_tokens as f32).clamp(0.0, 1.0))
    } else {
        None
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
        first_prose_ms: None,
        prompt_assemble_ms: None,
        script_ms: None,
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
    cached_tokens: Option<u64>,
    completion_tokens: u64,
) -> Option<f64> {
    let p = profile?;
    if p.price_input_per_m.is_none()
        && p.price_cached_input_per_m.is_none()
        && p.price_output_per_m.is_none()
    {
        return None;
    }
    let cached = cached_tokens.unwrap_or(0);
    let in_p = p.price_input_per_m.unwrap_or(0.0).max(0.0);
    let cache_p = p
        .price_cached_input_per_m
        .unwrap_or(in_p * 0.25)
        .max(0.0);
    let out_p = p.price_output_per_m.unwrap_or(0.0).max(0.0);
    let uncached_in = prompt_tokens.saturating_sub(cached) as f64;
    let raw_cost = (uncached_in * in_p
        + (cached as f64) * cache_p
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
    cached_tokens: Option<u64>,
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

    let cached = cached_tokens.unwrap_or(0);
    let uncached_in = prompt_tokens.saturating_sub(cached) as f64;
    let cost = (uncached_in * in_p + (cached as f64) * cache_p + (completion_tokens as f64) * out_p)
        / 1_000_000.0;
    Some(cost)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptDispatchedMeta {
    pub provider: String,
    pub model: String,
    pub stream: bool,
    pub tools_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_choice: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
    #[serde(default)]
    pub fallback_retried: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptPrefixDiff {
    /// `"append" | "continue" | "regenerate" | "branch_switch" | "initial"`
    pub comparison_kind: String,
    pub prev_message_count: usize,
    pub curr_message_count: usize,
    pub stable_prefix_messages: usize,
    pub stable_prefix_chars: usize,
    pub prev_total_chars: usize,
    pub prefix_reuse_ratio: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_diff_index: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_diff_role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_diff_source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prev_snippet: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curr_snippet: Option<String>,
}

/// Phase 5.2B (P1-2): Per-turn Memory Audit telemetry attached to `PromptAssemblyTrace`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryAuditTrace {
    pub total_branch_floors: usize,
    #[serde(default)]
    pub retained_raw_floors: Vec<usize>,
    #[serde(default)]
    pub evicted_raw_floors: Vec<usize>,
    #[serde(default)]
    pub compressed_floors: Vec<usize>,
    #[serde(default)]
    pub chronicle_covered_floors: Vec<usize>,
    #[serde(default)]
    pub rag_recalled_floors: Vec<usize>,
    pub rag_injected_chars: usize,
    #[serde(default)]
    pub episodic_source_floors: Vec<usize>,
    pub active_dossier_count: usize,
    pub history_budget_tokens: usize,
    pub history_used_tokens: usize,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_reserve_tokens: Option<usize>,
    pub history_turns_included: usize,
    #[serde(default)]
    pub lorebook_hits: Vec<LorebookHitTrace>,
    #[serde(default)]
    pub applied_regex_names: Vec<String>,
    #[serde(default)]
    pub warnings: Vec<String>,
    #[serde(default)]
    pub messages: Vec<PromptTraceMessage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spreset_messages: Option<Vec<PromptTraceMessage>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dispatched_messages: Option<Vec<PromptTraceMessage>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dispatched_meta: Option<PromptDispatchedMeta>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix_diff: Option<PromptPrefixDiff>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub world_inference_trace: Option<WorldInferenceDiagnostic>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_status: Option<super::budget::TheaterRuntimeStatusSummary>,
    #[serde(
        default,
        rename = "episodicContinuity",
        skip_serializing_if = "Option::is_none"
    )]
    pub episodic_continuity: Option<super::episodic_memory::EpisodicContinuityTrace>,
    #[serde(
        default,
        rename = "memoryAudit",
        skip_serializing_if = "Option::is_none"
    )]
    pub memory_audit: Option<MemoryAuditTrace>,
}

const PREFIX_DIFF_SNIPPET_MAX_CHARS: usize = 160;

fn trace_effective_messages(trace: &PromptAssemblyTrace) -> &[PromptTraceMessage] {
    trace
        .dispatched_messages
        .as_deref()
        .filter(|msgs| !msgs.is_empty())
        .unwrap_or(&trace.messages)
}

fn build_diff_snippet(text: &str, diff_char_offset: usize, max_chars: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return String::new();
    }
    let start = if diff_char_offset > 24 && chars.len() > max_chars {
        diff_char_offset
            .saturating_sub(24)
            .min(chars.len().saturating_sub(max_chars))
    } else {
        0
    };
    let end = (start + max_chars).min(chars.len());
    let mut out = String::new();
    if start > 0 {
        out.push('…');
    }
    for &ch in &chars[start..end] {
        out.push(ch);
    }
    if end < chars.len() {
        out.push('…');
    }
    out
}

/// Compare the previous turn's effective prompt messages (preferring `dispatched_messages`,
/// falling back to raw `messages`) against the current turn to report KV-cache prefix reuse
/// and pinpoint the first diverging slot & snippets.
pub fn compute_prompt_prefix_diff(
    prev: Option<&PromptAssemblyTrace>,
    curr: &PromptAssemblyTrace,
    comparison_kind: &str,
) -> PromptPrefixDiff {
    let curr_msgs = trace_effective_messages(curr);
    let Some(prev_trace) = prev else {
        return PromptPrefixDiff {
            comparison_kind: "initial".to_string(),
            prev_message_count: 0,
            curr_message_count: curr_msgs.len(),
            stable_prefix_messages: 0,
            stable_prefix_chars: 0,
            prev_total_chars: 0,
            prefix_reuse_ratio: 0.0,
            first_diff_index: None,
            first_diff_role: None,
            first_diff_source: None,
            prev_snippet: None,
            curr_snippet: None,
        };
    };

    let prev_msgs = trace_effective_messages(prev_trace);
    let prev_total_chars: usize = prev_msgs.iter().map(|m| m.content.chars().count()).sum();
    let min_len = prev_msgs.len().min(curr_msgs.len());

    let mut stable_prefix_messages = 0usize;
    let mut stable_prefix_chars = 0usize;
    while stable_prefix_messages < min_len {
        let pm = &prev_msgs[stable_prefix_messages];
        let cm = &curr_msgs[stable_prefix_messages];
        if pm.role == cm.role && pm.content == cm.content {
            stable_prefix_chars = stable_prefix_chars.saturating_add(pm.content.chars().count());
            stable_prefix_messages += 1;
        } else {
            break;
        }
    }

    let (first_diff_index, first_diff_role, first_diff_source, prev_snippet, curr_snippet) =
        if stable_prefix_messages < min_len {
            let pm = &prev_msgs[stable_prefix_messages];
            let cm = &curr_msgs[stable_prefix_messages];
            let common_chars = if pm.role == cm.role {
                pm.content
                    .chars()
                    .zip(cm.content.chars())
                    .take_while(|(a, b)| a == b)
                    .count()
            } else {
                0
            };
            stable_prefix_chars = stable_prefix_chars.saturating_add(common_chars);
            let source = if !cm.source.trim().is_empty() {
                cm.source.clone()
            } else {
                pm.source.clone()
            };
            (
                Some(stable_prefix_messages),
                Some(cm.role.clone()),
                (!source.trim().is_empty()).then_some(source),
                Some(build_diff_snippet(
                    &pm.content,
                    common_chars,
                    PREFIX_DIFF_SNIPPET_MAX_CHARS,
                )),
                Some(build_diff_snippet(
                    &cm.content,
                    common_chars,
                    PREFIX_DIFF_SNIPPET_MAX_CHARS,
                )),
            )
        } else if prev_msgs.len() != curr_msgs.len() {
            let idx = stable_prefix_messages;
            if let Some(cm) = curr_msgs.get(idx) {
                (
                    Some(idx),
                    Some(cm.role.clone()),
                    (!cm.source.trim().is_empty()).then_some(cm.source.clone()),
                    None,
                    Some(build_diff_snippet(
                        &cm.content,
                        0,
                        PREFIX_DIFF_SNIPPET_MAX_CHARS,
                    )),
                )
            } else if let Some(pm) = prev_msgs.get(idx) {
                (
                    Some(idx),
                    Some(pm.role.clone()),
                    (!pm.source.trim().is_empty()).then_some(pm.source.clone()),
                    Some(build_diff_snippet(
                        &pm.content,
                        0,
                        PREFIX_DIFF_SNIPPET_MAX_CHARS,
                    )),
                    None,
                )
            } else {
                (None, None, None, None, None)
            }
        } else {
            (None, None, None, None, None)
        };

    let prefix_reuse_ratio = if prev_total_chars > 0 {
        (stable_prefix_chars as f32 / prev_total_chars as f32).clamp(0.0, 1.0)
    } else if prev_msgs.is_empty() && curr_msgs.is_empty() {
        1.0
    } else {
        0.0
    };

    PromptPrefixDiff {
        comparison_kind: comparison_kind.to_string(),
        prev_message_count: prev_msgs.len(),
        curr_message_count: curr_msgs.len(),
        stable_prefix_messages,
        stable_prefix_chars,
        prev_total_chars,
        prefix_reuse_ratio,
        first_diff_index,
        first_diff_role,
        first_diff_source,
        prev_snippet,
        curr_snippet,
    }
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
        version: String::new(),
        source_update_url: None,
        description: "自然长文直出，完整兼容酒馆角色卡、富文本与状态栏，末尾附轻量舞台标签驱动表情与切景。".to_string(),
        scope_tag: "通用内置".to_string(),
        tags: Vec::new(),
        builtin: true,
        capabilities: None,
        output_mode: OutputProtocolMode::DirectNarrative,
        role_merge: RoleMergeStrategy::MergeConsecutive,
        prefill_mode: PrefillMode::Disabled,
        assistant_prefill: String::new(),
        continue_nudge_prompt: String::new(),
        continue_postfix: String::new(),
        sampling: SamplingParams {
            context_budget_tokens: Some(128_000),
            ..SamplingParams::default()
        },
        lorebook_max_entries: 48,
        lorebook_max_chars: 48_000,
        lorebook_semantic_threshold: crate::domain::stage::lorebook::MIN_SEMANTIC_ACTIVATION_THRESHOLD,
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
                forbid_overrides: false,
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
                forbid_overrides: false,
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
                forbid_overrides: false,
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
                forbid_overrides: false,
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
                forbid_overrides: false,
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
                forbid_overrides: false,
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
                forbid_overrides: false,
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
                forbid_overrides: false,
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
                forbid_overrides: false,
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
                forbid_overrides: false,
            },
            PromptBlock {
                id: "blk_scene_momentum".into(),
                name: "自然推进与去问句收尾 (@D1)".into(),
                identifier: "scene_momentum_guard".into(),
                role: PromptRole::System,
                content: "叙事推进准则：严禁每轮末尾把场景定格成“全员停手、众人目光齐刷刷落在{{user}}身上等表态”，严禁以选项菜单式发问（如“今天打算做A、做B还是做C？”“怎么说？你觉得呢？”）作为收尾。各角色应按自身性格与手头事务直接行动、先做出自己的决定或自然引发具体动向，将本幕自然停在正在流动的动作、细节或具体局面切片上，把介入空间留给{{user}}而非逐事请示。".into(),
                enabled: true,
                marker: false,
                injection_position: InjectionPosition::InChat,
                injection_depth: 1,
                injection_order: 88,
                forbid_overrides: false,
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
                forbid_overrides: false,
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
                forbid_overrides: false,
            },
        ],
        regex_scripts: Vec::new(),
        tavern_helper_scripts: Vec::new(),
        spreset: None,
        spreset_enabled: true,
        updated_at: String::new(),
    }
}

pub fn default_director_ndjson_preset() -> TheaterPreset {
    let mut preset = default_direct_narrative_preset();
    preset.id = BUILTIN_PRESET_DIRECTOR_ID.to_string();
    preset.name = "视觉小说导演（NDJSON 多节拍）".to_string();
    preset.description = "结构化 NDJSON 多节拍演出协议，适合原生伊蕾娜伴侣剧场与精细镜头/TTS 节拍编排。".to_string();
    preset.scope_tag = "原生伊蕾娜专用".to_string();
    preset.output_mode = OutputProtocolMode::DirectorNdjson;
    preset.sampling.temperature = Some(0.82);
    preset.sampling.max_tokens = Some(1400);
    // NDJSON director output must not receive Markdown punctuation/typography prose instructions.
    if let Some(typo) = preset
        .prompts
        .iter_mut()
        .find(|p| p.id == "blk_typography_guide" || p.identifier == "typography_guide")
    {
        typo.enabled = false;
    }
    preset
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worldbook_defaults_use_semantic_to_false() {
        let wb: Worldbook = serde_json::from_value(serde_json::json!({
            "id": "wb_test",
            "name": "External Lore"
        }))
        .expect("deserialize worldbook");
        assert!(
            !wb.use_semantic,
            "external worldbooks must default use_semantic to false for deterministic matching"
        );
    }

    #[test]
    fn sampling_params_roundtrip_repetition_penalty_and_min_p() {
        let params = SamplingParams {
            repetition_penalty: Some(1.12),
            min_p: Some(0.05),
            ..Default::default()
        };
        let encoded = serde_json::to_value(&params).expect("serialize SamplingParams");
        assert_eq!(encoded["repetitionPenalty"], serde_json::json!(1.12));
        assert_eq!(encoded["minP"], serde_json::json!(0.05));
        let decoded: SamplingParams =
            serde_json::from_value(encoded).expect("deserialize SamplingParams");
        assert_eq!(decoded.repetition_penalty, Some(1.12));
        assert_eq!(decoded.min_p, Some(0.05));

        let legacy: SamplingParams = serde_json::from_value(serde_json::json!({}))
            .expect("deserialize legacy SamplingParams");
        assert_eq!(legacy.repetition_penalty, None);
        assert_eq!(legacy.min_p, None);
        assert_eq!(legacy.context_budget_tokens, None);
    }

    #[test]
    fn context_budget_tokens_roundtrips_and_model_profile_precedence_works() {
        let params = SamplingParams {
            context_budget_tokens: Some(128_000),
            ..Default::default()
        };
        let encoded = serde_json::to_value(&params).expect("serialize SamplingParams");
        assert_eq!(encoded["contextBudgetTokens"], serde_json::json!(128_000));
        let decoded: SamplingParams =
            serde_json::from_value(encoded).expect("deserialize SamplingParams");
        assert_eq!(decoded.context_budget_tokens, Some(128_000));

        let mut preset = default_direct_narrative_preset();
        preset.sampling.context_budget_tokens = Some(128_000);

        let prof_tokens: TheaterModelProfile = serde_json::from_value(serde_json::json!({
            "id": "mp_tok",
            "provider": "openai",
            "model": "gpt-4.1",
            "contextBudgetTokens": 64000
        }))
        .expect("deserialize profile with tokens");
        let applied_tok = apply_model_profile_to_preset(&preset, &prof_tokens);
        assert_eq!(applied_tok.sampling.context_budget_tokens, Some(64_000));

        let prof_chars: TheaterModelProfile = serde_json::from_value(serde_json::json!({
            "id": "mp_chars",
            "provider": "openai",
            "model": "gpt-4.1",
            "contextBudgetChars": 48000
        }))
        .expect("deserialize profile with chars");
        let applied_chars = apply_model_profile_to_preset(&preset, &prof_chars);
        assert_eq!(applied_chars.sampling.context_budget_chars, 48_000);
        assert_eq!(applied_chars.sampling.context_budget_tokens, None);
    }

    #[test]
    fn prompt_block_missing_id_or_name_deserializes_without_dropping_preset() {
        let mut preset = default_direct_narrative_preset();
        let mut val = serde_json::to_value(&preset).unwrap();
        val["prompts"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({
                "identifier": "custom-without-id",
                "role": "system",
                "content": "hello",
                "enabled": true,
                "marker": false,
                "injectionPosition": "relative",
                "injectionDepth": 4,
                "injectionOrder": 100
            }));
        let decoded: TheaterPreset = serde_json::from_value(val).unwrap();
        assert_eq!(decoded.prompts.len(), preset.prompts.len() + 1);
        assert_eq!(decoded.prompts.last().unwrap().identifier, "custom-without-id");
        assert_eq!(decoded.prompts.last().unwrap().id, "");
        preset.prompts.clear();
        assert!(preset.prompts.is_empty());
    }

    #[test]
    fn builtin_presets_use_128k_budget_and_disable_typography_in_ndjson() {
        let direct = default_direct_narrative_preset();
        assert_eq!(direct.sampling.context_budget_chars, 192_000);
        assert_eq!(direct.sampling.context_budget_tokens, Some(128_000));
        assert_eq!(direct.lorebook_max_entries, 48);
        assert_eq!(direct.lorebook_max_chars, 48_000);
        assert!(direct
            .prompts
            .iter()
            .any(|p| p.identifier == "personaDescription" && p.marker && p.enabled));
        let direct_typo = direct
            .prompts
            .iter()
            .find(|p| p.id == "blk_typography_guide")
            .unwrap();
        assert!(direct_typo.enabled);
        let scene_momentum = direct
            .prompts
            .iter()
            .find(|p| p.id == "blk_scene_momentum")
            .expect("default_direct_narrative_preset must include blk_scene_momentum");
        assert_eq!(scene_momentum.identifier, "scene_momentum_guard");
        assert_eq!(scene_momentum.role, PromptRole::System);
        assert!(scene_momentum.enabled);
        assert!(!scene_momentum.marker);
        assert_eq!(scene_momentum.injection_position, InjectionPosition::InChat);
        assert_eq!(scene_momentum.injection_depth, 1);
        assert_eq!(scene_momentum.injection_order, 88);
        assert!(scene_momentum.content.contains("选项菜单式发问"));
        assert!(scene_momentum.content.contains("{{user}}"));

        let director = default_director_ndjson_preset();
        assert_eq!(director.sampling.context_budget_chars, 192_000);
        assert_eq!(director.sampling.context_budget_tokens, Some(128_000));
        assert_eq!(director.lorebook_max_entries, 48);
        assert_eq!(director.lorebook_max_chars, 48_000);
        let director_typo = director
            .prompts
            .iter()
            .find(|p| p.id == "blk_typography_guide")
            .unwrap();
        assert!(
            !director_typo.enabled,
            "NDJSON director preset must not enable Markdown typography guide by default"
        );
    }

    #[test]
    fn spreset_forced_post_processing_empty_mode_maps_to_native() {
        let cfg = TheaterSPresetConfig {
            forced_post_processing: SPresetForcedPostProcessing {
                enabled: true,
                mode: String::new(),
            },
            ..Default::default()
        };
        assert!(cfg.has_any_feature());
        assert_eq!(
            cfg.effective_forced_role_merge(),
            Some(RoleMergeStrategy::Native)
        );

        let mut preset = default_direct_narrative_preset();
        preset.role_merge = RoleMergeStrategy::StrictAlternating;
        preset.spreset = Some(cfg);
        preset.spreset_enabled = true;
        assert_eq!(preset.effective_role_merge(), RoleMergeStrategy::Native);

        let disabled_cfg = TheaterSPresetConfig {
            forced_post_processing: SPresetForcedPostProcessing {
                enabled: false,
                mode: String::new(),
            },
            ..Default::default()
        };
        assert!(!disabled_cfg.has_any_feature());
        assert_eq!(disabled_cfg.effective_forced_role_merge(), None);
    }

    #[test]
    fn prompt_block_forbid_overrides_defaults_false_and_roundtrips() {
        let legacy: PromptBlock = serde_json::from_value(serde_json::json!({
            "id": "blk_main",
            "name": "Main",
            "identifier": "main"
        }))
        .expect("deserialize legacy PromptBlock");
        assert!(!legacy.forbid_overrides);
        let serialized_false = serde_json::to_value(&legacy).unwrap();
        assert!(serialized_false.get("forbidOverrides").is_none());

        let mut strict = legacy;
        strict.forbid_overrides = true;
        let serialized_true = serde_json::to_value(&strict).unwrap();
        assert_eq!(serialized_true["forbidOverrides"], serde_json::json!(true));
        let decoded: PromptBlock = serde_json::from_value(serialized_true).unwrap();
        assert!(decoded.forbid_overrides);
    }

    #[test]
    fn preset_prompt_capabilities_serde_roundtrip_and_effective_fallback() {
        assert_eq!(
            PresetPromptCapabilities::default_for_builtin(true),
            PresetPromptCapabilities {
                inject_stage_protocol: true,
                wrap_marker_headers: true,
                prefer_raw_history: false,
                sink_dynamic_lore_to_tail: true,
                allow_consciousness_narrative_directives: Some(true),
            }
        );
        assert_eq!(
            PresetPromptCapabilities::default_for_builtin(false),
            PresetPromptCapabilities {
                inject_stage_protocol: false,
                wrap_marker_headers: false,
                prefer_raw_history: true,
                sink_dynamic_lore_to_tail: false,
                allow_consciousness_narrative_directives: Some(false),
            }
        );

        // Legacy JSON without `capabilities` deserializes cleanly with `None` and falls back by `builtin`.
        let legacy_builtin: TheaterPreset = serde_json::from_value(serde_json::json!({
            "id": "p_legacy_builtin",
            "name": "Legacy Builtin",
            "builtin": true
        }))
        .expect("deserialize legacy builtin preset");
        assert_eq!(legacy_builtin.capabilities, None);
        assert_eq!(
            legacy_builtin.effective_capabilities(),
            PresetPromptCapabilities::for_builtin()
        );
        assert!(legacy_builtin.allows_consciousness_narrative_directives());
        let serialized_none = serde_json::to_value(&legacy_builtin).unwrap();
        assert!(
            serialized_none.get("capabilities").is_none(),
            "capabilities=None must be omitted when serializing"
        );

        let legacy_external: TheaterPreset = serde_json::from_value(serde_json::json!({
            "id": "p_legacy_ext",
            "name": "Legacy External",
            "builtin": false
        }))
        .expect("deserialize legacy external preset");
        assert_eq!(legacy_external.capabilities, None);
        assert_eq!(
            legacy_external.effective_capabilities(),
            PresetPromptCapabilities::for_external()
        );
        assert!(!legacy_external.allows_consciousness_narrative_directives());

        // Legacy capabilities object without `allowConsciousnessNarrativeDirectives` falls back to `preset.builtin`.
        let legacy_caps_external: TheaterPreset = serde_json::from_value(serde_json::json!({
            "id": "p_legacy_caps_ext",
            "name": "Legacy Caps External",
            "builtin": false,
            "capabilities": {
                "injectStageProtocol": false,
                "wrapMarkerHeaders": false,
                "preferRawHistory": true,
                "sinkDynamicLoreToTail": false
            }
        }))
        .expect("deserialize legacy capabilities without narrative directive flag");
        assert_eq!(
            legacy_caps_external
                .capabilities
                .as_ref()
                .unwrap()
                .allow_consciousness_narrative_directives,
            None
        );
        assert!(!legacy_caps_external.allows_consciousness_narrative_directives());
        let legacy_caps_builtin = TheaterPreset {
            builtin: true,
            ..legacy_caps_external.clone()
        };
        assert!(legacy_caps_builtin.allows_consciousness_narrative_directives());

        // Explicit capabilities override `builtin` default and roundtrip in camelCase.
        let custom = PresetPromptCapabilities {
            inject_stage_protocol: false,
            wrap_marker_headers: true,
            prefer_raw_history: true,
            sink_dynamic_lore_to_tail: false,
            allow_consciousness_narrative_directives: None,
        };
        let mut overridden = default_direct_narrative_preset();
        overridden.capabilities = Some(custom.clone());
        let encoded = serde_json::to_value(&overridden).unwrap();
        assert_eq!(
            encoded["capabilities"],
            serde_json::json!({
                "injectStageProtocol": false,
                "wrapMarkerHeaders": true,
                "preferRawHistory": true,
                "sinkDynamicLoreToTail": false
            })
        );
        let decoded: TheaterPreset = serde_json::from_value(encoded).unwrap();
        assert_eq!(decoded.capabilities, Some(custom.clone()));
        assert_eq!(decoded.effective_capabilities(), custom);
        assert!(decoded.allows_consciousness_narrative_directives());

        // Explicit `Some(false)` overrides `builtin = true`, and `Some(true)` overrides `builtin = false`.
        let mut builtin_disabled = default_direct_narrative_preset();
        builtin_disabled.capabilities = Some(PresetPromptCapabilities {
            allow_consciousness_narrative_directives: Some(false),
            ..PresetPromptCapabilities::for_builtin()
        });
        assert!(!builtin_disabled.allows_consciousness_narrative_directives());
        let encoded_explicit = serde_json::to_value(&builtin_disabled).unwrap();
        assert_eq!(
            encoded_explicit["capabilities"]["allowConsciousnessNarrativeDirectives"],
            serde_json::json!(false)
        );
        let decoded_explicit: TheaterPreset = serde_json::from_value(encoded_explicit).unwrap();
        assert!(!decoded_explicit.allows_consciousness_narrative_directives());

        let mut external_enabled = legacy_external;
        external_enabled.capabilities = Some(PresetPromptCapabilities {
            allow_consciousness_narrative_directives: Some(true),
            ..PresetPromptCapabilities::for_external()
        });
        assert!(external_enabled.allows_consciousness_narrative_directives());
    }

    #[test]
    fn preset_update_metadata_is_backward_compatible_and_roundtrips() {
        let legacy: TheaterPreset = serde_json::from_value(serde_json::json!({
            "id": "preset_legacy",
            "name": "Old Preset"
        }))
        .expect("legacy preset JSON without version/sourceUpdateUrl must deserialize");
        assert!(legacy.version.is_empty());
        assert_eq!(legacy.source_update_url, None);
        let encoded_empty = serde_json::to_value(&legacy).unwrap();
        assert!(encoded_empty.get("version").is_none());
        assert!(encoded_empty.get("sourceUpdateUrl").is_none());

        let mut with_meta = legacy;
        with_meta.version = "1.1.5".into();
        with_meta.source_update_url =
            Some("https://raw.githubusercontent.com/360478712scy-gif/Hemini/main/manifest.json".into());
        let encoded = serde_json::to_value(&with_meta).unwrap();
        assert_eq!(encoded["version"], serde_json::json!("1.1.5"));
        assert_eq!(
            encoded["sourceUpdateUrl"],
            serde_json::json!(
                "https://raw.githubusercontent.com/360478712scy-gif/Hemini/main/manifest.json"
            )
        );
        let decoded: TheaterPreset = serde_json::from_value(encoded).unwrap();
        assert_eq!(decoded.version, "1.1.5");
        assert_eq!(decoded.source_update_url, with_meta.source_update_url);
    }

    #[test]
    fn turn_metrics_honest_cache_accounting_and_legacy_serde() {
        // 1. Omitted cache field -> None (unreported), never fabricated 0%
        let unreported = build_theater_turn_metrics(
            Some(&serde_json::json!({
                "prompt_tokens": 12_000,
                "completion_tokens": 350
            })),
            24_000,
            700,
            "relay",
            "deepseek-chat",
            400,
            3000,
            2600,
            None,
        );
        assert!(!unreported.usage_estimated);
        assert_eq!(unreported.cached_tokens, None);
        assert_eq!(unreported.cache_hit_ratio, None);
        let serialized_unreported = serde_json::to_value(&unreported).unwrap();
        assert!(serialized_unreported.get("cachedTokens").is_none());
        assert!(serialized_unreported.get("cacheHitRatio").is_none());

        // 2. Estimated usage (raw_usage = None) -> None cache metrics
        let estimated = build_theater_turn_metrics(
            None,
            4200,
            420,
            "ollama",
            "local-model",
            300,
            1500,
            1200,
            None,
        );
        assert!(estimated.usage_estimated);
        assert_eq!(estimated.cached_tokens, None);
        assert_eq!(estimated.cache_hit_ratio, None);

        // 3. Explicit 0 cache hit -> Some(0) and Some(0.0)
        let explicit_zero = build_theater_turn_metrics(
            Some(&serde_json::json!({
                "prompt_tokens": 10_000,
                "completion_tokens": 200,
                "prompt_tokens_details": { "cached_tokens": 0 }
            })),
            20_000,
            400,
            "openai",
            "gpt-4o",
            350,
            2000,
            1650,
            None,
        );
        assert_eq!(explicit_zero.cached_tokens, Some(0));
        assert_eq!(explicit_zero.cache_hit_ratio, Some(0.0));

        // 4. Explicit 40000 / 50000 cache hit -> Some(40000) and Some(0.8)
        let cached = build_theater_turn_metrics(
            Some(&serde_json::json!({
                "prompt_tokens": 50_000,
                "completion_tokens": 1000,
                "prompt_tokens_details": { "cached_tokens": 40_000 }
            })),
            100_000,
            2000,
            "deepseek",
            "deepseek-chat",
            500,
            5000,
            4500,
            None,
        )
        .with_stage_timings(Some(620), Some(18), Some(45));
        assert_eq!(cached.cached_tokens, Some(40_000));
        assert!((cached.cache_hit_ratio.unwrap() - 0.8).abs() < 1e-4);
        assert_eq!(cached.first_prose_ms, Some(620));
        assert_eq!(cached.prompt_assemble_ms, Some(18));
        assert_eq!(cached.script_ms, Some(45));
        let encoded_cached = serde_json::to_value(&cached).unwrap();
        assert_eq!(encoded_cached["cachedTokens"], serde_json::json!(40_000));
        assert_eq!(encoded_cached["firstProseMs"], serde_json::json!(620));
        assert_eq!(encoded_cached["promptAssembleMs"], serde_json::json!(18));
        assert_eq!(encoded_cached["scriptMs"], serde_json::json!(45));

        // 5. Completion-only usage without prompt_tokens does not fabricate 0 prompt_tokens
        let comp_only = build_theater_turn_metrics(
            Some(&serde_json::json!({ "completion_tokens": 250 })),
            2100,
            500,
            "relay",
            "deepseek-chat",
            300,
            2000,
            1700,
            None,
        );
        assert_eq!(comp_only.prompt_tokens, 1000);
        assert_eq!(comp_only.completion_tokens, 250);
        assert_eq!(comp_only.cached_tokens, None);
        assert_eq!(comp_only.cache_hit_ratio, None);

        // 6. Legacy saved JSON with numeric `cachedTokens: 0` deserializes seamlessly to Some(0)
        let legacy: TheaterTurnMetrics = serde_json::from_value(serde_json::json!({
            "provider": "openai",
            "model": "gpt-4o",
            "promptTokens": 5000,
            "completionTokens": 300,
            "cachedTokens": 0,
            "totalTokens": 5300,
            "cacheHitRatio": 0.0,
            "ttftMs": 500,
            "totalMs": 3200,
            "tps": 90.0,
            "usageEstimated": false
        }))
        .expect("deserialize legacy TheaterTurnMetrics");
        assert_eq!(legacy.cached_tokens, Some(0));
        assert_eq!(legacy.cache_hit_ratio, Some(0.0));
        assert_eq!(legacy.first_prose_ms, None);
        assert_eq!(legacy.prompt_assemble_ms, None);
        assert_eq!(legacy.script_ms, None);
    }

    #[test]
    fn compute_prompt_prefix_diff_tracks_append_and_mid_prefix_mutation() {
        let mk_trace = |msgs: Vec<(&str, &str, &str)>| PromptAssemblyTrace {
            preset_id: "p1".into(),
            preset_name: "P1".into(),
            output_mode: OutputProtocolMode::DirectNarrative,
            total_chars: msgs.iter().map(|(_, _, c)| c.chars().count()).sum(),
            estimated_tokens: 100,
            context_budget_tokens: 8000,
            output_reserve_tokens: None,
            history_turns_included: 2,
            lorebook_hits: Vec::new(),
            applied_regex_names: Vec::new(),
            warnings: Vec::new(),
            messages: Vec::new(),
            spreset_messages: None,
            dispatched_messages: Some(
                msgs.into_iter()
                    .map(|(role, source, content)| PromptTraceMessage {
                        role: role.into(),
                        source: source.into(),
                        content: content.into(),
                    })
                    .collect(),
            ),
            dispatched_meta: None,
            prefix_diff: None,
            world_inference_trace: None,
            runtime_status: None,
            episodic_continuity: None,
            memory_audit: None,
        };

        let turn1 = mk_trace(vec![
            ("system", "main", "System prompt header"),
            ("system", "charDescription", "Elaina is a wandering witch."),
            ("system", "worldInfoAfter", "Kingdom of Magic: stable rule v1."),
            ("user", "current_input", "Turn 1 hello"),
        ]);

        // 0. Initial turn (no prev)
        let init_diff = compute_prompt_prefix_diff(None, &turn1, "append");
        assert_eq!(init_diff.comparison_kind, "initial");
        assert_eq!(init_diff.prev_message_count, 0);
        assert_eq!(init_diff.curr_message_count, 4);
        assert_eq!(init_diff.first_diff_index, None);

        // 1. Identical prefix + appended message -> 100% reuse of prev_total_chars
        let turn2_append = mk_trace(vec![
            ("system", "main", "System prompt header"),
            ("system", "charDescription", "Elaina is a wandering witch."),
            ("system", "worldInfoAfter", "Kingdom of Magic: stable rule v1."),
            ("user", "current_input", "Turn 1 hello"),
            ("assistant", "history", "Turn 1 reply"),
            ("user", "current_input", "Turn 2 follow-up"),
        ]);
        let append_diff = compute_prompt_prefix_diff(Some(&turn1), &turn2_append, "append");
        assert_eq!(append_diff.comparison_kind, "append");
        assert_eq!(append_diff.stable_prefix_messages, 4);
        assert_eq!(append_diff.stable_prefix_chars, append_diff.prev_total_chars);
        assert!((append_diff.prefix_reuse_ratio - 1.0).abs() < 1e-6);
        assert_eq!(append_diff.first_diff_index, Some(4));
        assert_eq!(append_diff.first_diff_role.as_deref(), Some("assistant"));
        assert_eq!(append_diff.prev_snippet, None);
        assert_eq!(append_diff.curr_snippet.as_deref(), Some("Turn 1 reply"));

        // 2. Mid-prefix worldbook mutation at index 2 -> reports index 2, exact source & snippets
        let turn2_mutated = mk_trace(vec![
            ("system", "main", "System prompt header"),
            ("system", "charDescription", "Elaina is a wandering witch."),
            ("system", "worldInfoAfter", "Kingdom of Magic: UPDATED rule v2 with new secret."),
            ("user", "current_input", "Turn 1 hello"),
        ]);
        let mut_diff = compute_prompt_prefix_diff(Some(&turn1), &turn2_mutated, "append");
        assert_eq!(mut_diff.stable_prefix_messages, 2);
        assert_eq!(mut_diff.first_diff_index, Some(2));
        assert_eq!(mut_diff.first_diff_role.as_deref(), Some("system"));
        assert_eq!(mut_diff.first_diff_source.as_deref(), Some("worldInfoAfter"));
        assert!(mut_diff.prefix_reuse_ratio < 1.0 && mut_diff.prefix_reuse_ratio > 0.5);
        assert!(mut_diff
            .prev_snippet
            .as_deref()
            .unwrap()
            .contains("stable rule v1"));
        assert!(mut_diff
            .curr_snippet
            .as_deref()
            .unwrap()
            .contains("UPDATED rule v2"));
    }
}
