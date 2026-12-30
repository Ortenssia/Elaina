use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

use crate::infra::loader::env::env_expand;
use crate::Result;

mod model_parameters;
pub use model_parameters::ModelRequestParameters;

mod api_type;
pub use api_type::ProviderApiType;

mod atomic;
mod budgets;
mod document;

const SETTING_FILE_NAME: &str = "setting.yaml";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApiKeyRotationStrategy {
    #[default]
    Failover,
    RoundRobin,
}

impl ApiKeyRotationStrategy {
    fn is_default(&self) -> bool {
        matches!(self, Self::Failover)
    }
}

fn is_false(v: &bool) -> bool {
    !*v
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConfig {
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub model_parameters: HashMap<String, ModelRequestParameters>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub enabled_models: Vec<String>,
    #[serde(default)]
    pub api_type: ProviderApiType,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub api_keys: Vec<String>,
    #[serde(default, skip_serializing_if = "ApiKeyRotationStrategy::is_default")]
    pub api_key_strategy: ApiKeyRotationStrategy,
    /// When enabled (e.g. for disposable one-time-quota relays), permanently prune a key from
    /// this provider's persisted pool after repeated consecutive quota-exhausted failures.
    #[serde(default, skip_serializing_if = "is_false")]
    pub auto_prune_exhausted_keys: bool,
    #[serde(default = "default_timeout")]
    pub timeout_seconds: u32,
    #[serde(default = "default_max_tokens")]
    pub max_tokens: u32,
    #[serde(default = "default_temperature")]
    pub temperature: f64,
}

impl ProviderConfig {
    /// Returns the ordered, deduplicated list of non-empty API keys (`api_key` first, then `api_keys`).
    pub fn effective_api_keys(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut push = |raw: &str| {
            let trimmed = raw.trim();
            if !trimmed.is_empty() && !out.iter().any(|existing: &String| existing == trimmed) {
                out.push(trimmed.to_string());
            }
        };
        push(&self.api_key);
        for key in &self.api_keys {
            push(key);
        }
        out
    }

    pub fn primary_api_key(&self) -> &str {
        let primary = self.api_key.trim();
        if !primary.is_empty() {
            return primary;
        }
        self.api_keys
            .iter()
            .map(String::as_str)
            .map(str::trim)
            .find(|s| !s.is_empty())
            .unwrap_or("")
    }

    /// Removes `exhausted_key` from `api_key` and `api_keys`, promoting the first remaining
    /// backup key into `api_key` when the primary key was removed. Returns `true` if modified.
    pub fn prune_api_key(&mut self, exhausted_key: &str) -> bool {
        let target = exhausted_key.trim();
        if target.is_empty() {
            return false;
        }
        let mut changed = false;
        let before_len = self.api_keys.len();
        self.api_keys.retain(|k| k.trim() != target);
        if self.api_keys.len() != before_len {
            changed = true;
        }
        if self.api_key.trim() == target {
            changed = true;
            if let Some(pos) = self.api_keys.iter().position(|k| !k.trim().is_empty()) {
                self.api_key = self.api_keys.remove(pos).trim().to_string();
            } else {
                self.api_key.clear();
            }
        }
        changed
    }
}

/// Remove `exhausted_key` from every provider matching `base_url` that has
/// `auto_prune_exhausted_keys == true`. Returns `(provider_name, remaining_key_count)` for each
/// mutated provider (never returning plaintext secrets).
pub fn prune_exhausted_api_key_in_config(
    config: &mut RuntimeConfig,
    base_url: &str,
    exhausted_key: &str,
) -> Vec<(String, usize)> {
    let target_scope = base_url.trim().trim_end_matches('/').to_ascii_lowercase();
    let target_key = exhausted_key.trim();
    if target_scope.is_empty() || target_key.is_empty() {
        return Vec::new();
    }
    let mut updated = Vec::new();
    let mut names: Vec<String> = config.providers.keys().cloned().collect();
    names.sort();
    for name in names {
        if let Some(provider) = config.providers.get_mut(&name) {
            if !provider.auto_prune_exhausted_keys {
                continue;
            }
            let scope = provider
                .base_url
                .trim()
                .trim_end_matches('/')
                .to_ascii_lowercase();
            if scope != target_scope {
                continue;
            }
            if provider.prune_api_key(target_key) {
                let remaining = provider.effective_api_keys().len();
                updated.push((name, remaining));
            }
        }
    }
    updated
}

fn default_timeout() -> u32 {
    60
}
fn default_max_tokens() -> u32 {
    1200
}
fn default_temperature() -> f64 {
    0.5
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ModelRoute {
    pub provider: String,
    pub model: String,
    /// Optional provider-specific thinking-mode control. When absent, no
    /// proprietary request field is emitted and the provider keeps its own
    /// default behavior.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking_mode: Option<String>,
    /// Optional override for the OpenAI-compatible fused streaming tool-call loop.
    /// `None` (default) auto-enables fused streaming tools for compatible API types
    /// with automatic session fallback to the two-pass planner; `Some(false)` forces
    /// the two-pass planner; `Some(true)` explicitly enables fused streaming tools.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub streaming_tools: Option<bool>,
}
impl ModelRoute {
    /// Empty perception bindings explicitly disable the corresponding feature.
    pub fn is_enabled(&self) -> bool {
        !self.provider.trim().is_empty() && !self.model.trim().is_empty()
    }

    pub fn effective_thinking_mode(&self) -> Option<&str> {
        match self.thinking_mode.as_deref().map(str::trim) {
            Some("enabled") => Some("enabled"),
            Some("disabled") => Some("disabled"),
            _ => None,
        }
    }

    pub fn supports_streaming_tools(&self) -> bool {
        self.streaming_tools != Some(false)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoastConfig {
    #[serde(default = "default_roast_interval")]
    pub interval_minutes: u32,
    #[serde(default)]
    pub style: String,
    #[serde(default)]
    pub length: String,
}

fn default_roast_interval() -> u32 {
    5
}

impl Default for RoastConfig {
    fn default() -> Self {
        RoastConfig {
            interval_minutes: 5,
            style: "sarcastic".into(),
            length: "medium".into(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LumosConfig {
    /// UTC offset override in minutes. None = auto-detect from system.
    #[serde(default)]
    pub timezone_offset_minutes: Option<i32>,
    /// When enabled, custom_hour / custom_day_of_week / custom_season override system time.
    #[serde(default)]
    pub custom_time_enabled: bool,
    /// Custom hour (0-23) for otherworld time.
    #[serde(default)]
    pub custom_hour: Option<u8>,
    /// Custom day of week (0=Mon..6=Sun).
    #[serde(default)]
    pub custom_day_of_week: Option<u8>,
    /// Custom season: "spring" | "summer" | "autumn" | "winter".
    #[serde(default)]
    pub custom_season: Option<String>,
    /// Weather: use Fahrenheit instead of Celsius.
    #[serde(default)]
    pub weather_units_imperial: bool,
    /// Weather: latitude for location-based query.
    #[serde(default)]
    pub weather_latitude: Option<f64>,
    /// Weather: longitude for location-based query.
    #[serde(default)]
    pub weather_longitude: Option<f64>,
}

/// Proactive web-research policy for eligible proactive topic turns.
///
/// This is the durable configuration knob. The actual per-turn capability
/// exposure is the intersection of this policy with the active AgentProfile
/// and runtime governance; the policy can only reduce capability exposure.
///
/// `max_tool_calls` is the upper bound enforced by the dialogue service; it
/// must stay within `0..=2` to keep proactive research bounded.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ProactiveTopicResearchConfig {
    /// Research mode. Default `off` so no proactive web tools are exposed
    /// until the user explicitly opts in.
    pub mode: String,
    /// Per-turn upper bound on web tool calls. Clamped to `0..=2` at use.
    pub max_tool_calls: u32,
}

impl Default for ProactiveTopicResearchConfig {
    fn default() -> Self {
        Self {
            mode: String::from("off"),
            max_tool_calls: 0,
        }
    }
}

impl ProactiveTopicResearchConfig {
    /// Resolved, validated mode. Unknown values resolve to `off` so a
    /// corrupted or hand-edited config never widens capability exposure.
    pub fn effective_mode(&self) -> &'static str {
        match self.mode.as_str() {
            "search_only" => "search_only",
            "search_and_read" => "search_and_read",
            _ => "off",
        }
    }

    /// Resolved, clamped per-turn budget enforced by the dialogue service.
    /// `off` always yields zero tool calls; `search_only` is capped at one
    /// (one governed `web_search`); `search_and_read` is capped at two (one
    /// `web_search` plus at most one `read_web_page`).
    pub fn effective_max_tool_calls(&self) -> u32 {
        match self.effective_mode() {
            "off" => 0,
            "search_only" => self.max_tool_calls.clamp(1, 1),
            "search_and_read" => self.max_tool_calls.clamp(1, 2),
            _ => 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CompanionDialogueConfig {
    /// A semantic tendency, not a fixed length. Explicit user wording and the
    /// detected conversational intent always take precedence.
    pub expansion_bias: String,
    /// Number of already validated spoken beats allowed to synthesize ahead.
    pub speech_lookahead: usize,
}

impl Default for CompanionDialogueConfig {
    fn default() -> Self {
        Self {
            expansion_bias: "balanced".into(),
            speech_lookahead: 2,
        }
    }
}

impl CompanionDialogueConfig {
    pub fn normalize(&mut self) {
        self.expansion_bias = match self.expansion_bias.trim() {
            "concise" => "concise",
            "rich" => "rich",
            _ => "balanced",
        }
        .into();
        self.speech_lookahead = self.speech_lookahead.clamp(1, 3);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanionConfig {
    #[serde(default = "default_mic_mode")]
    pub mic_mode: String,
    #[serde(default = "default_tts_speech_language")]
    pub tts_speech_language: String,
    #[serde(default)]
    pub tts_provider_language_preferences: HashMap<String, String>,
    #[serde(default = "default_response_display_mode")]
    pub response_display_mode: String,
    #[serde(default = "default_interaction_language")]
    pub interaction_language: String,
    #[serde(default)]
    pub voice_thoughts: bool,
    #[serde(default)]
    pub interactive_mode: bool,
    #[serde(default)]
    pub proactive_companion: bool,
    /// Explicit user opt-in for proactive desktop capture during timed visual roast / gated glance.
    /// Defaults to `false` (fail-closed) and is mutated only via `set_proactive_visual_roast_grant`.
    #[serde(default)]
    pub proactive_visual_roast_granted: bool,
    /// Proactive web-research policy for eligible proactive topic turns.
    /// Default `off`; never widens AgentProfile capability exposure.
    #[serde(default)]
    pub proactive_topic_research: ProactiveTopicResearchConfig,
    #[serde(default)]
    pub skin: String,
    #[serde(
        default = "default_session",
        deserialize_with = "deserialize_canonical_session_id"
    )]
    pub session_id: String,
    #[serde(default)]
    pub alarm_sound: String,
    #[serde(default)]
    pub roast: RoastConfig,
    #[serde(default = "default_always_on_top")]
    pub always_on_top: bool,
    #[serde(default = "default_window_size")]
    pub window_size: String,
    #[serde(default)]
    pub escape_action: EscapeAction,
    #[serde(default = "default_linux_window_mode")]
    pub linux_window_mode: String,
    /// Language for the main dialogue bubble text ("zh", "ja", "en").
    #[serde(default = "default_display_primary_language")]
    pub display_primary_language: String,
    /// Whether to show a subtitle in a second language below the main text.
    #[serde(default = "default_true_bool")]
    pub display_subtitle_enabled: bool,
    /// Language for the subtitle text ("zh", "ja", "en").
    #[serde(default = "default_display_subtitle_language")]
    pub display_subtitle_language: String,
    /// Whether to include emoji/kaomoji/emotional decorations in bubble text.
    #[serde(default = "default_true_bool")]
    pub display_emotion_decoration: bool,
    /// Product-level emotion decoration style. Missing values use the legacy
    /// display_emotion_decoration boolean for backward compatibility.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emotion_decoration_style: Option<String>,
    /// Whether to attempt fallback to a backup TTS engine when the primary fails.
    #[serde(default = "default_true_bool")]
    pub tts_cross_engine_fallback: bool,
    /// Backing-store scale used by the Web Canvas mascot renderer.
    #[serde(default = "default_mascot_render_scale")]
    pub mascot_render_scale: f64,
    /// Daily desktop conversation semantics and sentence-first speech policy.
    #[serde(default)]
    pub dialogue: CompanionDialogueConfig,
    /// Preload the configured character voice during normal application boot.
    #[serde(default)]
    pub prewarm_tts: bool,
    /// Minutes a managed voice engine may stay warm without synthesis before it
    /// is stopped. `0` keeps engines resident until they are stopped explicitly.
    /// Each warm engine holds a full torch runtime plus its model, so this is
    /// the main lever on voice-engine memory for idle-ish sessions.
    #[serde(default = "default_tts_idle_unload_minutes")]
    pub tts_idle_unload_minutes: u64,
    /// Native ONNX TTS execution provider preference: `"cuda"` (default),
    /// `"directml"` (Windows low-RAM GPU, zero CUDA/cuDNN DLLs), `"auto"`, or `"cpu"`.
    #[serde(default = "default_tts_native_device")]
    pub tts_native_device: String,
}

pub const MAX_TTS_IDLE_UNLOAD_MINUTES: u64 = 240;

pub fn default_tts_idle_unload_minutes() -> u64 {
    10
}

pub fn default_tts_native_device() -> String {
    "auto".into()
}

impl Default for CompanionConfig {
    fn default() -> Self {
        Self {
            mic_mode: default_mic_mode(),
            tts_speech_language: default_tts_speech_language(),
            tts_provider_language_preferences: HashMap::new(),
            response_display_mode: default_response_display_mode(),
            interaction_language: default_interaction_language(),
            voice_thoughts: false,
            interactive_mode: false,
            proactive_companion: false,
            proactive_visual_roast_granted: false,
            proactive_topic_research: ProactiveTopicResearchConfig::default(),
            skin: String::new(),
            session_id: default_session(),
            alarm_sound: String::new(),
            roast: RoastConfig::default(),
            always_on_top: default_always_on_top(),
            window_size: default_window_size(),
            escape_action: EscapeAction::default(),
            linux_window_mode: default_linux_window_mode(),
            display_primary_language: default_display_primary_language(),
            display_subtitle_enabled: true,
            display_subtitle_language: default_display_subtitle_language(),
            display_emotion_decoration: true,
            emotion_decoration_style: Some("natural".into()),
            tts_cross_engine_fallback: true,
            mascot_render_scale: default_mascot_render_scale(),
            dialogue: CompanionDialogueConfig::default(),
            prewarm_tts: false,
            tts_idle_unload_minutes: default_tts_idle_unload_minutes(),
            tts_native_device: default_tts_native_device(),
        }
    }
}

impl CompanionConfig {
    pub fn effective_emotion_decoration_style(&self) -> &'static str {
        match self.emotion_decoration_style.as_deref() {
            Some("restrained") => "restrained",
            Some("natural") => "natural",
            Some("lively") => "lively",
            _ if self.display_emotion_decoration => "natural",
            _ => "restrained",
        }
    }

    pub fn effective_mascot_render_scale(&self) -> f64 {
        if self.mascot_render_scale.is_finite() {
            self.mascot_render_scale.clamp(2.0, 3.0)
        } else {
            default_mascot_render_scale()
        }
    }
}

fn default_mic_mode() -> String {
    "quick".into()
}
fn default_tts_speech_language() -> String {
    "ja".into()
}
fn default_response_display_mode() -> String {
    "instant".into()
}
fn default_interaction_language() -> String {
    "zh".into()
}
fn default_session() -> String {
    "default".into()
}
fn deserialize_canonical_session_id<'de, D>(
    deserializer: D,
) -> std::result::Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = String::deserialize(deserializer)?;
    if crate::interface::is_canonical_route_id(&value) {
        Ok(value)
    } else {
        Err(serde::de::Error::custom(
            "companion.session_id must be a canonical ASCII route id",
        ))
    }
}
fn default_always_on_top() -> bool {
    true
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EscapeAction {
    #[default]
    Minimize,
    Hide,
}

fn default_window_size() -> String {
    "850x650".into()
}
fn default_linux_window_mode() -> String {
    "desktop_overlay".into()
}
fn default_display_primary_language() -> String {
    "zh".into()
}
fn default_display_subtitle_language() -> String {
    "ja".into()
}
fn default_true_bool() -> bool {
    true
}
fn default_mascot_render_scale() -> f64 {
    2.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TravelerConfig {
    #[serde(default = "default_traveler_name")]
    pub name: String,
    #[serde(default)]
    pub persona: String,
}

fn default_traveler_name() -> String {
    "旅行者".into()
}

impl Default for TravelerConfig {
    fn default() -> Self {
        TravelerConfig {
            name: "旅行者".into(),
            persona: "".into(),
        }
    }
}

/// Lumos language-model roles, divided by function. Each non-chat role
/// follows the chat model until a route is assigned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelRole {
    /// Speak as Elaina (daily replies, greetings, fused tool stream).
    Chat,
    /// Plan and run tools with the neutral planner prompt.
    Agent,
    /// Turn conversations into durable knowledge.
    Memory,
    /// Write Elaina's own texts (diary, offline journeys).
    Narrative,
}

impl ModelRole {
    /// Settings key of the route that serves this role.
    pub fn route_key(self) -> &'static str {
        match self {
            Self::Chat => "reason_primary",
            Self::Agent => "agent_primary",
            Self::Memory => "memory_primary",
            Self::Narrative => "narrative_primary",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RuntimeConfig {
    pub reason_primary: ModelRoute,
    pub reason_backup: ModelRoute,
    pub vision_primary: ModelRoute,
    pub asr_primary: ModelRoute,
    /// Optional image generation route; absent in older settings means disabled.
    #[serde(default)]
    pub image_primary: ModelRoute,
    pub tts_primary: ModelRoute,
    #[serde(default)]
    pub tts_backup: Option<ModelRoute>,
    /// Lumos Agent role: plans and runs tools with the neutral planner
    /// prompt. Empty means "follow the chat model" (`reason_primary`).
    #[serde(default)]
    pub agent_primary: ModelRoute,
    /// Lumos Memory role: consolidation, lore extraction and maintenance.
    #[serde(default)]
    pub memory_primary: ModelRoute,
    /// Lumos Narrative role: diary and offline journey stories.
    #[serde(default)]
    pub narrative_primary: ModelRoute,
    #[serde(default)]
    pub providers: HashMap<String, ProviderConfig>,
    #[serde(default)]
    pub companion: CompanionConfig,
    #[serde(default)]
    pub traveler: TravelerConfig,
    #[serde(default)]
    pub memory: MemoryConfig,
    #[serde(default)]
    pub lumos: LumosConfig,
    /// V7 Agent Runtime configuration. Optional during migration; missing
    /// config falls back to sensible defaults at the call site.
    #[serde(default)]
    pub agent_runtime: AgentRuntimeConfig,
}

/// Configuration for the V7 Unified Agent Runtime.
///
/// Controls the agent loop iteration budget, sandbox directories for
/// execution capabilities, execution timeouts, and agent memory settings.
/// All fields have sensible defaults so the config section is optional.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentRuntimeConfig {
    /// Maximum iterations the agent loop will run per turn (default 10).
    /// The actual limit is `min(max_iterations, turn_budget)` when a
    /// per-turn budget is set by dialogue policy.
    #[serde(default = "default_max_iterations")]
    pub max_iterations: u32,

    /// Sandbox directories for execute_command / execute_code.
    /// Paths are relative to project root or absolute. Default: `["."]`
    /// (project root).
    #[serde(default = "default_sandbox_dirs")]
    pub sandbox_dirs: Vec<String>,

    /// Execution resource limits.
    #[serde(default)]
    pub execution: ExecutionConfig,

    /// Agent memory persistence settings.
    #[serde(default)]
    pub memory: AgentMemoryConfig,
}

impl Default for AgentRuntimeConfig {
    fn default() -> Self {
        Self {
            max_iterations: default_max_iterations(),
            sandbox_dirs: default_sandbox_dirs(),
            execution: ExecutionConfig::default(),
            memory: AgentMemoryConfig::default(),
        }
    }
}

fn default_max_iterations() -> u32 {
    10
}

fn default_sandbox_dirs() -> Vec<String> {
    vec![".".into()]
}

/// Resource limits for execute_command and execute_code.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionConfig {
    /// Timeout for execute_command in seconds (default 30).
    #[serde(default = "default_command_timeout")]
    pub command_timeout_secs: u64,

    /// Timeout for execute_code in seconds (default 60).
    #[serde(default = "default_code_timeout")]
    pub code_timeout_secs: u64,

    /// Maximum output bytes captured per stream (stdout/stderr, default 50 KB).
    #[serde(default = "default_max_output_bytes")]
    pub max_output_bytes: usize,

    /// Maximum command string length (default 4096).
    #[serde(default = "default_max_command_length")]
    pub max_command_length: usize,

    /// Maximum code string length (default 32768).
    #[serde(default = "default_max_code_length")]
    pub max_code_length: usize,
}

impl Default for ExecutionConfig {
    fn default() -> Self {
        Self {
            command_timeout_secs: default_command_timeout(),
            code_timeout_secs: default_code_timeout(),
            max_output_bytes: default_max_output_bytes(),
            max_command_length: default_max_command_length(),
            max_code_length: default_max_code_length(),
        }
    }
}

fn default_command_timeout() -> u64 {
    30
}

fn default_code_timeout() -> u64 {
    60
}

fn default_max_output_bytes() -> usize {
    50 * 1024
}

fn default_max_command_length() -> usize {
    4096
}

fn default_max_code_length() -> usize {
    32768
}

/// Agent memory persistence settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentMemoryConfig {
    /// Maximum number of entries before LRU eviction (default 1000).
    #[serde(default = "default_memory_max_entries")]
    pub max_entries: usize,
}

impl Default for AgentMemoryConfig {
    fn default() -> Self {
        Self {
            max_entries: default_memory_max_entries(),
        }
    }
}

fn default_memory_max_entries() -> usize {
    1000
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MemoryConfig {
    /// Recall-selection envelope; this is not the selected model's capacity.
    pub context_window_tokens: u32,
    /// Optional operator-specified ceiling for the complete provider request.
    /// Absent means the provider enforces its actual model limit; estimates alone
    /// must not reject ordinary Talk for unknown compatible model aliases.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_context_window_tokens: Option<u32>,
    pub reserved_output_tokens: u32,
    pub system_prompt_tokens: u32,
    pub facts_ratio: f64,
    pub lore_ratio: f64,
    pub relevant_history_ratio: f64,
    pub min_dialogue_tokens: u32,
    pub max_lore_chars: usize,
    pub max_lore_entries: usize,
    /// Provider used for semantic lore embeddings. No provider means semantic
    /// retrieval is disabled; the reasoning provider is never reused
    /// implicitly because chat-compatible endpoints may not support embeddings.
    pub embedding_provider: Option<String>,
    pub embedding_model: String,
}

impl Default for MemoryConfig {
    fn default() -> Self {
        Self {
            context_window_tokens: 8192,
            request_context_window_tokens: None,
            reserved_output_tokens: 1200,
            system_prompt_tokens: 1200,
            facts_ratio: 0.15,
            lore_ratio: 0.25,
            relevant_history_ratio: 0.30,
            min_dialogue_tokens: 500,
            max_lore_chars: 3500,
            max_lore_entries: 16,
            embedding_provider: Some("local_e5_small".into()),
            embedding_model: "intfloat/multilingual-e5-small".into(),
        }
    }
}

impl MemoryConfig {
    pub fn input_budget_tokens(&self) -> usize {
        self.context_window_tokens
            .saturating_sub(self.reserved_output_tokens)
            .max(self.min_dialogue_tokens) as usize
    }

    pub fn effective_embedding_provider(&self) -> Option<&str> {
        self.embedding_provider
            .as_deref()
            .map(str::trim)
            .filter(|provider| !provider.is_empty())
    }
}

impl RuntimeConfig {
    pub fn resolve(&mut self) {
        for provider in self.providers.values_mut() {
            provider.base_url = env_expand(&provider.base_url);
            provider.api_key = env_expand(&provider.api_key);
            for key in &mut provider.api_keys {
                *key = env_expand(key);
            }
        }
        self.companion.dialogue.normalize();
    }

    /// The route that serves a Lumos role. Unassigned roles follow the chat
    /// model, so configurations without role routes behave as before.
    pub fn route_for(&self, role: ModelRole) -> &ModelRoute {
        let assigned = match role {
            ModelRole::Chat => return &self.reason_primary,
            ModelRole::Agent => &self.agent_primary,
            ModelRole::Memory => &self.memory_primary,
            ModelRole::Narrative => &self.narrative_primary,
        };
        if assigned.is_enabled() {
            assigned
        } else {
            &self.reason_primary
        }
    }

    /// Whether a role has its own model rather than following the chat model.
    pub fn role_is_assigned(&self, role: ModelRole) -> bool {
        match role {
            ModelRole::Chat => false,
            ModelRole::Agent => self.agent_primary.is_enabled(),
            ModelRole::Memory => self.memory_primary.is_enabled(),
            ModelRole::Narrative => self.narrative_primary.is_enabled(),
        }
    }
}

/// Load RuntimeConfig from the single authoritative `Config/setting.yaml`.
pub fn load_runtime_config(config_dir: &Path) -> Result<RuntimeConfig> {
    let setting_path = config_dir.join(SETTING_FILE_NAME);
    let content = std::fs::read_to_string(setting_path)?;
    document::decode(&content)
}

/// Initialize only a missing file; invalid or unreadable settings remain intact.
pub fn load_or_create_runtime_config(config_dir: &Path) -> Result<RuntimeConfig> {
    match load_runtime_config(config_dir) {
        Err(crate::AppError::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => {
            use std::io::Write;
            std::fs::create_dir_all(config_dir)?;
            let path = config_dir.join(SETTING_FILE_NAME);
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut file) => {
                    file.write_all(DEFAULT_SETTING_YAML.as_bytes())?;
                    file.sync_all()?;
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error.into()),
            }
            load_runtime_config(config_dir)
        }
        result => result,
    }
}

/// Serialize every in-process read-modify-write transaction for setting.yaml.
///
/// Callers must acquire this before loading the authoritative document and
/// hold it until their scoped write has completed. Keeping the lock beside the
/// persistence helpers prevents independent runtime services from reintroducing
/// whole-document last-writer-wins races.
pub fn runtime_config_write_lock() -> &'static tokio::sync::Mutex<()> {
    static LOCK: std::sync::OnceLock<tokio::sync::Mutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

/// Save RuntimeConfig to `Config/setting.yaml`
pub fn save_runtime_config(config: &RuntimeConfig) -> crate::Result<()> {
    let setting_path = crate::infra::loader::paths::get_config_dir().join(SETTING_FILE_NAME);
    save_runtime_config_to(config, &setting_path)
}

pub(crate) fn save_runtime_config_to(config: &RuntimeConfig, setting_path: &Path) -> Result<()> {
    let yaml = document::encode(config)?;
    atomic::replace(setting_path, yaml.as_bytes())
}

/// Default setting.yaml content generated on first run.
/// All API keys reference environment variables so the user only needs a `.env` file.
pub const DEFAULT_SETTING_YAML: &str = include_str!("defaults/setting.yaml");

/// Update companion skin in settings yaml directly
pub fn update_skin_in_settings(skin_path: &str) -> crate::Result<()> {
    let setting_path = crate::infra::loader::paths::get_config_dir().join(SETTING_FILE_NAME);
    update_skin_in_file(&setting_path, skin_path)
}

fn update_skin_in_file(setting_path: &Path, skin_path: &str) -> Result<()> {
    if setting_path.exists() {
        let content = std::fs::read_to_string(&setting_path)?;
        atomic::replace(
            setting_path,
            document::with_skin(&content, skin_path)?.as_bytes(),
        )?;
    }
    Ok(())
}

/// Save RuntimeConfig through VFS
pub async fn save_runtime_config_vfs(
    vfs: &crate::infra::vfs::VfsMount,
    config: &RuntimeConfig,
) -> crate::Result<()> {
    let yaml = document::encode(config)?;
    write_settings_vfs(
        vfs,
        &crate::infra::vfs::VfsPath::new("/sys").join(SETTING_FILE_NAME),
        yaml.as_bytes(),
    )
    .await?;
    Ok(())
}

/// Update companion skin in settings yaml directly via VFS
pub async fn update_skin_in_settings_vfs(
    vfs: &crate::infra::vfs::VfsMount,
    skin_path: &str,
) -> crate::Result<()> {
    use crate::infra::vfs::VfsNode;
    let vfs_path = crate::infra::vfs::VfsPath::new("/sys").join(SETTING_FILE_NAME);
    if vfs.exists(&vfs_path).await? {
        let content = vfs.read_to_string(&vfs_path).await?;
        write_settings_vfs(
            vfs,
            &vfs_path,
            document::with_skin(&content, skin_path)?.as_bytes(),
        )
        .await?;
    }
    Ok(())
}

async fn write_settings_vfs(
    vfs: &crate::infra::vfs::VfsMount,
    path: &crate::infra::vfs::VfsPath,
    bytes: &[u8],
) -> Result<()> {
    use crate::infra::vfs::VfsNode;
    if let Some(local_path) = vfs.resolve_local_path(path)? {
        let bytes = bytes.to_vec();
        tokio::task::spawn_blocking(move || atomic::replace(&local_path, &bytes))
            .await
            .map_err(|error| crate::AppError::Other(error.to_string()))?
    } else {
        vfs.write(path, bytes).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_action_defaults_and_round_trips() {
        let default: CompanionConfig = serde_yaml::from_str("{}").unwrap();
        assert_eq!(default.escape_action, EscapeAction::Minimize);
        let hidden: CompanionConfig = serde_yaml::from_str("escape_action: hide").unwrap();
        assert_eq!(hidden.escape_action, EscapeAction::Hide);
        let saved = serde_yaml::to_string(&hidden).unwrap();
        assert_eq!(
            serde_yaml::from_str::<CompanionConfig>(&saved)
                .unwrap()
                .escape_action,
            EscapeAction::Hide
        );
        assert!(serde_yaml::from_str::<CompanionConfig>("escape_action: invalid").is_err());
    }

    struct SettingsFixture(std::path::PathBuf);

    impl SettingsFixture {
        fn new() -> Self {
            Self(std::env::temp_dir().join(crate::interface::new_protocol_id("settings-codec")))
        }

        fn vfs(&self) -> crate::infra::vfs::VfsMount {
            let vfs = crate::infra::vfs::VfsMount::new();
            vfs.mount(
                "/sys",
                std::sync::Arc::new(crate::infra::vfs::LocalFsBackend::new(self.0.join("vfs"))),
            );
            vfs
        }
    }

    impl Drop for SettingsFixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn first_run_only_initializes_missing_settings() {
        let fixture = SettingsFixture::new();
        load_or_create_runtime_config(&fixture.0).unwrap();
        let path = fixture.0.join(SETTING_FILE_NAME);
        for invalid in ["companion: [", "companion:\n  rp: {}\n"] {
            std::fs::write(&path, invalid).unwrap();
            assert!(load_or_create_runtime_config(&fixture.0).is_err());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), invalid);
        }
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert!(load_or_create_runtime_config(&fixture.0).is_err());
        assert!(path.is_dir());
    }

    #[tokio::test]
    async fn settings_roundtrip_preserves_policy_values_in_native_and_vfs() {
        let fixture = SettingsFixture::new();
        let mut config = RuntimeConfig::default();
        config.agent_runtime.max_iterations = 17;
        config.agent_runtime.execution.command_timeout_secs = 73;
        config.agent_runtime.memory.max_entries = 321;
        config.lumos.custom_time_enabled = true;
        config.lumos.custom_hour = Some(22);
        config.lumos.timezone_offset_minutes = Some(480);
        config.companion.skin = "Clothing/quoted \"skin\".psd".into();
        let native = fixture.0.join("native");
        save_runtime_config_to(&config, &native.join(SETTING_FILE_NAME)).unwrap();
        save_runtime_config_vfs(&fixture.vfs(), &config)
            .await
            .unwrap();
        for directory in [&native, &fixture.0.join("vfs")] {
            let loaded = load_runtime_config(directory).unwrap();
            assert_eq!(
                serde_json::to_value(loaded).unwrap(),
                serde_json::to_value(&config).unwrap()
            );
        }
        assert_eq!(
            std::fs::read(native.join(SETTING_FILE_NAME)).unwrap(),
            std::fs::read(fixture.0.join("vfs").join(SETTING_FILE_NAME)).unwrap(),
        );
    }

    #[tokio::test]
    async fn skin_updates_are_scoped_escaped_and_equivalent_on_both_backends() {
        use crate::infra::vfs::{VfsNode, VfsPath};
        let fixture = SettingsFixture::new();
        let vfs = fixture.vfs();
        let content = "other:\n  skin: keep-me\ncompanion:\n  skin: old\n  extension: preserved\n";
        let path = VfsPath::new("/sys").join(SETTING_FILE_NAME);
        vfs.write(&path, content.as_bytes()).await.unwrap();
        let native = fixture.0.join("native.yaml");
        std::fs::write(&native, content).unwrap();
        let skin = "Clothing/quoted \"skin\"\\衣装.psd";
        update_skin_in_file(&native, skin).unwrap();
        update_skin_in_settings_vfs(&vfs, skin).await.unwrap();
        let saved = vfs.read_to_string(&path).await.unwrap();
        assert_eq!(std::fs::read_to_string(native).unwrap(), saved);
        let saved: serde_yaml::Value = serde_yaml::from_str(&saved).unwrap();
        assert_eq!(saved["companion"]["skin"].as_str(), Some(skin));
        assert_eq!(saved["other"]["skin"].as_str(), Some("keep-me"));
        assert_eq!(saved["companion"]["extension"].as_str(), Some("preserved"));
        assert_eq!(
            document::with_skin("other: value\n", skin).unwrap(),
            document::with_skin("other: value\ncompanion: {}\n", skin).unwrap()
        );
    }

    #[test]
    fn legacy_tts_mode_is_ignored_and_not_written_back() {
        let legacy_key = ["tts_speech_", "mode"].concat();
        let yaml = format!("{legacy_key}: zh_only\nmic_mode: quick\n");
        let config: CompanionConfig = serde_yaml::from_str(&yaml).unwrap();

        assert_eq!(config.tts_speech_language, "ja");
        let saved = serde_yaml::to_string(&config).unwrap();
        assert!(!saved.contains(&legacy_key));
    }

    #[test]
    fn legacy_emotion_decoration_false_resolves_to_restrained() {
        let yaml = "display_emotion_decoration: false\n";
        let config: CompanionConfig = serde_yaml::from_str(yaml).unwrap();

        assert_eq!(config.emotion_decoration_style, None);
        assert_eq!(config.effective_emotion_decoration_style(), "restrained");
    }

    #[test]
    fn explicit_emotion_decoration_style_overrides_legacy_boolean() {
        let yaml = "display_emotion_decoration: false\nemotion_decoration_style: lively\n";
        let config: CompanionConfig = serde_yaml::from_str(yaml).unwrap();

        assert_eq!(config.effective_emotion_decoration_style(), "lively");
    }
}

#[cfg(test)]
mod model_role_tests {
    use super::{ModelRole, ModelRoute, RuntimeConfig};

    fn route(provider: &str, model: &str) -> ModelRoute {
        ModelRoute {
            provider: provider.into(),
            model: model.into(),
            ..Default::default()
        }
    }

    #[test]
    fn unassigned_roles_follow_the_chat_model() {
        let mut config = RuntimeConfig::default();
        config.reason_primary = route("main", "chat");
        for role in [
            ModelRole::Chat,
            ModelRole::Agent,
            ModelRole::Memory,
            ModelRole::Narrative,
        ] {
            assert_eq!(config.route_for(role).model, "chat", "{role:?}");
            assert!(!config.role_is_assigned(role));
        }
        // A half-filled route is not an assignment.
        config.memory_primary = route("cheap", "");
        assert_eq!(config.route_for(ModelRole::Memory).model, "chat");
    }

    #[test]
    fn assigned_roles_use_their_own_model_independently() {
        let mut config = RuntimeConfig::default();
        config.reason_primary = route("main", "chat");
        config.memory_primary = route("cheap", "memory-model");
        config.narrative_primary = route("writer", "story-model");
        assert_eq!(config.route_for(ModelRole::Memory).provider, "cheap");
        assert_eq!(config.route_for(ModelRole::Narrative).model, "story-model");
        assert_eq!(config.route_for(ModelRole::Agent).model, "chat");
        assert_eq!(config.route_for(ModelRole::Chat).model, "chat");
        assert!(config.role_is_assigned(ModelRole::Memory));
        assert!(!config.role_is_assigned(ModelRole::Agent));
        assert_eq!(ModelRole::Narrative.route_key(), "narrative_primary");
    }

    #[test]
    fn prune_exhausted_api_key_promotes_backup_and_respects_opt_in_flag() {
        use super::{prune_exhausted_api_key_in_config, ApiKeyRotationStrategy, ProviderApiType, ProviderConfig};
        let mut config = RuntimeConfig::default();
        config.providers.insert(
            "Ortensia".into(),
            ProviderConfig {
                model_parameters: Default::default(),
                enabled_models: Vec::new(),
                api_type: ProviderApiType::OpenaiChat,
                base_url: "https://ortensia.example/v1/".into(),
                api_key: "sk-dead".into(),
                api_keys: vec!["sk-alive-2".into(), "sk-alive-3".into()],
                api_key_strategy: ApiKeyRotationStrategy::Failover,
                auto_prune_exhausted_keys: true,
                timeout_seconds: 60,
                max_tokens: 4096,
                temperature: 0.7,
            },
        );
        config.providers.insert(
            "ProtectedMain".into(),
            ProviderConfig {
                model_parameters: Default::default(),
                enabled_models: Vec::new(),
                api_type: ProviderApiType::OpenaiChat,
                base_url: "https://ortensia.example/v1".into(),
                api_key: "sk-dead".into(),
                api_keys: vec!["sk-keep".into()],
                api_key_strategy: ApiKeyRotationStrategy::Failover,
                auto_prune_exhausted_keys: false,
                timeout_seconds: 60,
                max_tokens: 4096,
                temperature: 0.7,
            },
        );

        let updated = prune_exhausted_api_key_in_config(
            &mut config,
            "https://ortensia.example/v1",
            "sk-dead",
        );
        assert_eq!(updated, vec![("Ortensia".to_string(), 2)]);
        let ort = config.providers.get("Ortensia").unwrap();
        assert_eq!(ort.api_key, "sk-alive-2");
        assert_eq!(ort.api_keys, vec!["sk-alive-3".to_string()]);
        // Provider without `auto_prune_exhausted_keys` must remain untouched.
        let prot = config.providers.get("ProtectedMain").unwrap();
        assert_eq!(prot.api_key, "sk-dead");
        assert_eq!(prot.api_keys, vec!["sk-keep".to_string()]);
    }
}
