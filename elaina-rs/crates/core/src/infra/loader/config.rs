use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

use crate::infra::loader::env::env_expand;
use crate::Result;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConfig {
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default = "default_timeout")]
    pub timeout_seconds: u32,
    #[serde(default = "default_max_tokens")]
    pub max_tokens: u32,
    #[serde(default = "default_temperature")]
    pub temperature: f64,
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
    /// Explicit opt-in for the OpenAI-compatible streamed tool-call loop.
    /// Absent/false routes retain the two-request planner/final path.
    #[serde(default, skip_serializing_if = "is_false")]
    pub streaming_tools: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl ModelRoute {
    pub fn effective_thinking_mode(&self) -> Option<&str> {
        match self.thinking_mode.as_deref().map(str::trim) {
            Some("enabled") => Some("enabled"),
            Some("disabled") => Some("disabled"),
            _ => None,
        }
    }

    pub fn supports_streaming_tools(&self) -> bool {
        self.streaming_tools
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

#[derive(Debug, Clone, Serialize, Deserialize)]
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

impl Default for LumosConfig {
    fn default() -> Self {
        Self {
            timezone_offset_minutes: None,
            custom_time_enabled: false,
            custom_hour: None,
            custom_day_of_week: None,
            custom_season: None,
            weather_units_imperial: false,
            weather_latitude: None,
            weather_longitude: None,
        }
    }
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

pub const PRESENTATION_LAYOUT_SCHEMA_ID: &str = "elaina.renderer.presentation_layout";
pub const PRESENTATION_LAYOUT_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CompanionPresentationLayout {
    pub revision: u64,
    pub window: PresentationWindowLayout,
    pub character: PresentationCharacterLayout,
    pub bubble: PresentationBubbleLayout,
}

impl Default for CompanionPresentationLayout {
    fn default() -> Self {
        Self {
            revision: 0,
            window: PresentationWindowLayout::default(),
            character: PresentationCharacterLayout::default(),
            bubble: PresentationBubbleLayout::default(),
        }
    }
}

impl CompanionPresentationLayout {
    pub fn validate(&self) -> std::result::Result<(), String> {
        if self.window.anchor_x.is_some() != self.window.anchor_y.is_some() {
            return Err("window anchors must either both be set or both be omitted".into());
        }
        if !(240..=3840).contains(&self.window.width) {
            return Err("window width must be between 240 and 3840 pixels".into());
        }
        if !(240..=2160).contains(&self.window.height) {
            return Err("window height must be between 240 and 2160 pixels".into());
        }
        if !(-4096..=4096).contains(&self.character.offset_x)
            || !(-4096..=4096).contains(&self.character.offset_y)
        {
            return Err("character offsets must be between -4096 and 4096 pixels".into());
        }
        if !(250..=3000).contains(&self.character.scale_permille) {
            return Err("character scale must be between 250 and 3000 permille".into());
        }
        if !(-4096..=4096).contains(&self.bubble.offset_x)
            || !(-4096..=4096).contains(&self.bubble.offset_y)
        {
            return Err("bubble offsets must be between -4096 and 4096 pixels".into());
        }
        if !(160..=1600).contains(&self.bubble.max_width) {
            return Err("bubble max width must be between 160 and 1600 pixels".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PresentationWindowLayout {
    pub anchor_x: Option<i32>,
    pub anchor_y: Option<i32>,
    pub width: u32,
    pub height: u32,
}

impl Default for PresentationWindowLayout {
    fn default() -> Self {
        Self {
            anchor_x: None,
            anchor_y: None,
            width: 720,
            height: 720,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PresentationCharacterLayout {
    pub offset_x: i32,
    pub offset_y: i32,
    pub scale_permille: u32,
}

impl Default for PresentationCharacterLayout {
    fn default() -> Self {
        Self {
            offset_x: 0,
            offset_y: 0,
            scale_permille: 1000,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PresentationBubbleLayout {
    pub offset_x: i32,
    pub offset_y: i32,
    pub max_width: u32,
}

impl Default for PresentationBubbleLayout {
    fn default() -> Self {
        Self {
            offset_x: 0,
            offset_y: 0,
            max_width: 360,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RpConfig {
    pub default_mode: String,
    pub director: crate::domain::rp::RpDirectorSettings,
    pub max_beats: usize,
    pub world_book_max_entries: usize,
    pub world_book_max_chars: usize,
    pub style_example_max: usize,
    pub speech_lookahead: usize,
    pub voice_narration: bool,
    pub prewarm_tts: bool,
    pub dialogue_queue_capacity: usize,
    pub card_import_enabled: bool,
}

impl Default for RpConfig {
    fn default() -> Self {
        Self {
            default_mode: "companion".into(),
            director: crate::domain::rp::RpDirectorSettings::default(),
            max_beats: 4,
            world_book_max_entries: 6,
            world_book_max_chars: 1800,
            style_example_max: 2,
            speech_lookahead: 2,
            voice_narration: false,
            prewarm_tts: true,
            dialogue_queue_capacity: 4,
            card_import_enabled: true,
        }
    }
}

impl RpConfig {
    pub fn normalize(&mut self) {
        self.default_mode = match self.default_mode.trim() {
            "roleplay" => "roleplay".into(),
            _ => "companion".into(),
        };
        self.director.normalize();
        self.max_beats = self.max_beats.clamp(1, 8);
        self.world_book_max_entries = self.world_book_max_entries.clamp(0, 16);
        self.world_book_max_chars = self.world_book_max_chars.clamp(0, 6000);
        self.style_example_max = self.style_example_max.clamp(0, 4);
        self.speech_lookahead = self.speech_lookahead.clamp(1, 3);
        self.dialogue_queue_capacity = self.dialogue_queue_capacity.clamp(1, 16);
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
    /// Proactive web-research policy for eligible proactive topic turns.
    /// Default `off`; never widens AgentProfile capability exposure.
    #[serde(default)]
    pub proactive_topic_research: ProactiveTopicResearchConfig,
    #[serde(default)]
    pub skin: String,
    #[serde(default = "default_session")]
    pub session_id: String,
    #[serde(default)]
    pub alarm_sound: String,
    #[serde(default)]
    pub roast: RoastConfig,
    #[serde(default = "default_always_on_top")]
    pub always_on_top: bool,
    #[serde(default = "default_window_size")]
    pub window_size: String,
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
    /// Selected realtime renderer backend: `"web_canvas"` (default, WebView +
    /// React + Canvas2D) or `"native_wgpu"` (open native RendererCore, gated
    /// behind the `native-renderer` cargo feature and the Slice 10 acceptance
    /// gates). Unknown values resolve to `"web_canvas"`. See
    /// NATIVE_REALTIME_RENDERER_EXECUTION_PLAN.md Slice 8/10.
    #[serde(default = "default_renderer_backend")]
    pub renderer_backend: String,
    /// Backing-store scale used by the Web Canvas mascot renderer.
    #[serde(default = "default_mascot_render_scale")]
    pub mascot_render_scale: f64,
    /// Shared durable layout edited by the Web control shell and applied by
    /// either renderer backend.
    #[serde(default)]
    pub presentation_layout: CompanionPresentationLayout,
    /// Real-time role-play and sentence-first speech policy.
    #[serde(default)]
    pub rp: RpConfig,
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
            proactive_topic_research: ProactiveTopicResearchConfig::default(),
            skin: String::new(),
            session_id: default_session(),
            alarm_sound: String::new(),
            roast: RoastConfig::default(),
            always_on_top: default_always_on_top(),
            window_size: default_window_size(),
            linux_window_mode: default_linux_window_mode(),
            display_primary_language: default_display_primary_language(),
            display_subtitle_enabled: true,
            display_subtitle_language: default_display_subtitle_language(),
            display_emotion_decoration: true,
            emotion_decoration_style: Some("natural".into()),
            tts_cross_engine_fallback: true,
            renderer_backend: default_renderer_backend(),
            mascot_render_scale: default_mascot_render_scale(),
            presentation_layout: CompanionPresentationLayout::default(),
            rp: RpConfig::default(),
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

    /// Normalize the renderer backend selection. Unknown values resolve to
    /// `"web_canvas"` so a malformed config never silently selects native.
    /// `"native_wgpu"` is only honored when the `native-renderer` cargo
    /// feature is compiled in; otherwise it degrades to `"web_canvas"`.
    pub fn effective_renderer_backend(&self) -> &'static str {
        match self.renderer_backend.as_str() {
            "native_wgpu" => {
                if cfg!(feature = "native-renderer") {
                    "native_wgpu"
                } else {
                    "web_canvas"
                }
            }
            _ => "web_canvas",
        }
    }

    /// Whether the native renderer backend is selected after normalization.
    pub fn native_renderer_selected(&self) -> bool {
        self.effective_renderer_backend() == "native_wgpu"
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
fn default_always_on_top() -> bool {
    true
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
/// Default renderer backend. The legacy WebView + React + Canvas2D path stays
/// the production default until the native renderer acceptance gates close
/// (see NATIVE_REALTIME_RENDERER_EXECUTION_PLAN.md Slice 10). Never change
/// this default without an explicit product-owner sign-off recorded in the
/// planning record.
fn default_renderer_backend() -> String {
    "web_canvas".into()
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

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RuntimeConfig {
    pub reason_primary: ModelRoute,
    pub reason_backup: ModelRoute,
    pub vision_primary: ModelRoute,
    pub asr_primary: ModelRoute,
    pub tts_primary: ModelRoute,
    #[serde(default)]
    pub tts_backup: Option<ModelRoute>,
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

    /// SQLite database path, relative to project root (default
    /// "Config/agent_memory.db").
    #[serde(default = "default_memory_db_path")]
    pub db_path: String,
}

impl Default for AgentMemoryConfig {
    fn default() -> Self {
        Self {
            max_entries: default_memory_max_entries(),
            db_path: default_memory_db_path(),
        }
    }
}

fn default_memory_max_entries() -> usize {
    1000
}

fn default_memory_db_path() -> String {
    "Config/agent_memory.db".into()
}

#[derive(Debug, Deserialize, Default)]
struct ConfigFile {
    #[serde(default)]
    runtime: RuntimeSection,
    #[serde(default)]
    companion: CompanionConfig,
    #[serde(default)]
    reason_primary: Option<ModelRoute>,
    #[serde(default)]
    reason_backup: Option<ModelRoute>,
    #[serde(default)]
    vision_primary: Option<ModelRoute>,
    #[serde(default)]
    asr_primary: Option<ModelRoute>,
    #[serde(default)]
    tts_primary: Option<ModelRoute>,
    #[serde(default)]
    tts_backup: Option<ModelRoute>,
    #[serde(default)]
    providers: HashMap<String, ProviderConfig>,
    #[serde(default)]
    traveler: TravelerConfig,
    #[serde(default)]
    memory: Option<MemoryConfig>,
}

#[derive(Debug, Deserialize, Default)]
struct RuntimeSection {
    #[serde(default)]
    models: RuntimeModels,
    #[serde(default)]
    providers: HashMap<String, ProviderConfig>,
    #[serde(default)]
    memory: Option<MemoryConfig>,
}

#[derive(Debug, Deserialize, Default)]
struct RuntimeModels {
    #[serde(default)]
    reason_primary: Option<ModelRoute>,
    #[serde(default)]
    reason_backup: Option<ModelRoute>,
    #[serde(default)]
    vision_primary: Option<ModelRoute>,
    #[serde(default)]
    asr_primary: Option<ModelRoute>,
    #[serde(default)]
    tts_primary: Option<ModelRoute>,
    #[serde(default)]
    tts_backup: Option<ModelRoute>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MemoryConfig {
    pub context_window_tokens: u32,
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
            reserved_output_tokens: 1200,
            system_prompt_tokens: 1200,
            facts_ratio: 0.15,
            lore_ratio: 0.25,
            relevant_history_ratio: 0.30,
            min_dialogue_tokens: 500,
            max_lore_chars: 3500,
            max_lore_entries: 16,
            embedding_provider: None,
            embedding_model: "text-embedding-3-small".into(),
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
        }
        self.companion.rp.normalize();
    }
}

impl ConfigFile {
    fn into_runtime_config(self) -> Result<RuntimeConfig> {
        let models = self.runtime.models;
        let providers = if self.runtime.providers.is_empty() {
            self.providers
        } else {
            self.runtime.providers
        };
        let memory = self.runtime.memory.or(self.memory).unwrap_or_default();

        Ok(RuntimeConfig {
            reason_primary: route_or_err(
                models.reason_primary.or(self.reason_primary),
                "reason_primary",
            )?,
            reason_backup: route_or_err(
                models.reason_backup.or(self.reason_backup),
                "reason_backup",
            )?,
            vision_primary: route_or_err(
                models.vision_primary.or(self.vision_primary),
                "vision_primary",
            )?,
            asr_primary: route_or_err(models.asr_primary.or(self.asr_primary), "asr_primary")?,
            tts_primary: route_or_err(models.tts_primary.or(self.tts_primary), "tts_primary")?,
            tts_backup: models.tts_backup.or(self.tts_backup),
            providers,
            companion: self.companion,
            traveler: self.traveler,
            memory,
            lumos: LumosConfig::default(),
            agent_runtime: AgentRuntimeConfig::default(),
        })
    }
}

fn route_or_err(route: Option<ModelRoute>, name: &str) -> Result<ModelRoute> {
    route.ok_or_else(|| crate::AppError::Config(format!("Missing model route: {name}")))
}

/// Load RuntimeConfig from `Config/setting.yaml`, falling back to legacy files.
pub fn load_runtime_config(config_dir: &Path) -> Result<RuntimeConfig> {
    let candidates = [
        config_dir.join("setting.yaml"),
        config_dir.join("runtime.yaml"),
        config_dir.join("runtime.config.yaml"),
    ];

    for candidate in &candidates {
        if candidate.exists() {
            let content = std::fs::read_to_string(candidate)?;
            let raw: ConfigFile = serde_yaml::from_str(&content)?;
            let mut config = raw.into_runtime_config()?;
            config.resolve();
            return Ok(config);
        }
    }

    Err(crate::AppError::Config(
        "No config file found in Config/ directory".into(),
    ))
}

/// Save RuntimeConfig to `Config/setting.yaml`
pub fn save_runtime_config(config: &RuntimeConfig) -> crate::Result<()> {
    let doc = serde_json::json!({
        "runtime": {
            "providers": config.providers,
            "models": {
                "reason_primary": config.reason_primary,
                "reason_backup": config.reason_backup,
                "vision_primary": config.vision_primary,
                "asr_primary": config.asr_primary,
                "tts_primary": config.tts_primary,
                "tts_backup": config.tts_backup,
            },
            "memory": config.memory,
        },
        "companion": config.companion,
        "traveler": config.traveler,
    });
    let yaml = serde_yaml::to_string(&doc).map_err(|e| crate::AppError::Config(e.to_string()))?;
    let setting_path = crate::infra::loader::paths::get_config_dir().join("setting.yaml");
    if let Some(parent) = setting_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&setting_path, yaml)?;
    Ok(())
}

/// Default setting.yaml content generated on first run.
/// All API keys reference environment variables so the user only needs a `.env` file.
pub const DEFAULT_SETTING_YAML: &str = r##"# =============================================================================
# Elaina Desktop Companion — Runtime Configuration
# =============================================================================
# Generated on first run. Edit via the setup wizard (recommended) or directly.
# API keys use ${ENV_VAR} syntax — resolved from environment or .env file.
#
# Minimal .env file (copy .env.example):
#   MAINMODELAPI_BASE_URL="https://api.deepseek.com"
#   MAINMODELAPI_API_KEY="sk-your-key-here"
#   MULTIMODELAPI_BASE_URL="https://dashscope.aliyuncs.com/compatible-mode/v1"
#   MULTIMODELAPI_API_KEY="sk-your-key-here"
#   SPEECHAPI_BASE_URL="https://dashscope.aliyuncs.com/compatible-mode/v1"
#   SPEECHAPI_API_KEY="sk-your-key-here"
# =============================================================================

companion:
  alarm_sound: 小自恋的得意之声.wav
  always_on_top: true
  display_primary_language: zh        # Main bubble text language (zh/ja/en)
  display_subtitle_enabled: true      # Show subtitle in bubble
  display_subtitle_language: ja       # Subtitle language (zh/ja/en)
  display_emotion_decoration: true    # Allow emoji/kaomoji in bubble
  emotion_decoration_style: natural   # restrained/natural/lively
  interaction_language: zh
  interactive_mode: false
  mic_mode: quick
  roast:
    intervalMinutes: 5
    length: medium
    style: sarcastic
  session_id: default
  skin: ""
  tts_cross_engine_fallback: true     # Fallback to backup TTS engine on failure
  tts_speech_language: ja
  tts_provider_language_preferences: {}
  response_display_mode: instant
  voice_thoughts: false
  window_size: 850x650
  linux_window_mode: desktop_overlay
  rp:
    defaultMode: companion
    director:
      pace: natural
      initiative: natural
      narration: light
      perspective: second_person
      allowUserActions: false
    maxBeats: 4
    worldBookMaxEntries: 6
    worldBookMaxChars: 1800
    styleExampleMax: 2
    speechLookahead: 2
    voiceNarration: false
    prewarmTts: true
    dialogueQueueCapacity: 4
    cardImportEnabled: true

traveler:
  name: 旅行者
  persona: ""

runtime:
  memory:
    contextWindowTokens: 8192
    # Semantic lore retrieval is opt-in. Configure both fields only when the
    # selected provider exposes an OpenAI-compatible /embeddings endpoint.
    embeddingProvider: null
    embeddingModel: text-embedding-3-small
    factsRatio: 0.15
    loreRatio: 0.25
    maxLoreChars: 3500
    maxLoreEntries: 16
    minDialogueTokens: 500
    relevantHistoryRatio: 0.3
    reservedOutputTokens: 1200
    systemPromptTokens: 1200

  models:
    reason_primary:
      provider: MainmodelAPI
      model: deepseek-v4-flash
      thinking_mode: disabled
      # Enable only after this provider's streamed tool deltas pass acceptance.
      streaming_tools: false
    reason_backup:
      provider: MainmodelAPI
      model: deepseek-v4-pro
      thinking_mode: disabled
      streaming_tools: false
    vision_primary:
      provider: MultimodelAPI
      model: qwen-vl-plus
    asr_primary:
      provider: SpeechAPI
      model: qwen3.5-omni-plus-2026-03-15
    tts_primary:
      provider: Style-Bert-VITS2-JPEXTRA
      model: Elaina/Elaina_e100_s41000
    # tts_backup (optional): model used when cross-engine fallback engages.
    # Leave unset or model empty to use engine defaults.
    # tts_backup:
    #   provider: GPT-SoVITS-V2ProPlus
    #   model: Elaina_GPT.ckpt | Elaina_SoVITS.pth

  providers:
    MainmodelAPI:
      base_url: ${MAINMODELAPI_BASE_URL}
      api_key: ${MAINMODELAPI_API_KEY}
      max_tokens: 3000
      temperature: 0.5
      timeout_seconds: 60

    MultimodelAPI:
      base_url: ${MULTIMODELAPI_BASE_URL}
      api_key: ${MULTIMODELAPI_API_KEY}
      max_tokens: 3000
      temperature: 0.2
      timeout_seconds: 45

    SpeechAPI:
      base_url: ${SPEECHAPI_BASE_URL}
      api_key: ${SPEECHAPI_API_KEY}
      max_tokens: 960
      temperature: 0.2
      timeout_seconds: 45
"##;

/// Update companion skin in settings yaml directly
pub fn update_skin_in_settings(skin_path: &str) -> crate::Result<()> {
    let setting_path = crate::infra::loader::paths::get_config_dir().join("setting.yaml");
    if setting_path.exists() {
        let content = std::fs::read_to_string(&setting_path)?;
        let mut lines: Vec<String> = content.lines().map(|l| l.to_string()).collect();
        for line in &mut lines {
            if line.trim().starts_with("skin:") {
                let indent = line.len() - line.trim_start().len();
                *line = format!("{}skin: \"{}\"", " ".repeat(indent), skin_path);
                break;
            }
        }
        std::fs::write(&setting_path, lines.join("\n"))?;
    }
    Ok(())
}

/// Save RuntimeConfig through VFS
pub async fn save_runtime_config_vfs(
    vfs: &crate::infra::vfs::VfsMount,
    config: &RuntimeConfig,
) -> crate::Result<()> {
    use crate::infra::vfs::VfsNode;
    let doc = serde_json::json!({
        "runtime": {
            "providers": config.providers,
            "models": {
                "reason_primary": config.reason_primary,
                "reason_backup": config.reason_backup,
                "vision_primary": config.vision_primary,
                "asr_primary": config.asr_primary,
                "tts_primary": config.tts_primary,
                "tts_backup": config.tts_backup,
            },
            "memory": config.memory,
        },
        "companion": config.companion,
        "traveler": config.traveler,
    });
    let yaml = serde_yaml::to_string(&doc).map_err(|e| crate::AppError::Config(e.to_string()))?;
    vfs.write(
        &crate::infra::vfs::VfsPath::new("/sys/setting.yaml"),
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
    let vfs_path = crate::infra::vfs::VfsPath::new("/sys/setting.yaml");
    if vfs.exists(&vfs_path).await.unwrap_or(false) {
        let content = vfs.read_to_string(&vfs_path).await?;
        let mut lines: Vec<String> = content.lines().map(|l| l.to_string()).collect();
        for line in &mut lines {
            if line.trim().starts_with("skin:") {
                let indent = line.len() - line.trim_start().len();
                *line = format!("{}skin: \"{}\"", " ".repeat(indent), skin_path);
                break;
            }
        }
        vfs.write(&vfs_path, lines.join("\n").as_bytes()).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_env_expand_url() {
        std::env::set_var("TEST_BASE_URL", "https://api.example.com");
        let result = env_expand("${TEST_BASE_URL}");
        assert_eq!(result, "https://api.example.com");
    }

    #[test]
    fn test_env_expand_inline_key() {
        let result = env_expand("${sk-abc123}");
        assert_eq!(result, "sk-abc123");
    }

    #[test]
    fn model_route_thinking_mode_is_explicit_and_validated() {
        let absent: ModelRoute = serde_yaml::from_str("provider: example\nmodel: chat\n").unwrap();
        assert_eq!(absent.effective_thinking_mode(), None);

        let disabled: ModelRoute =
            serde_yaml::from_str("provider: example\nmodel: chat\nthinking_mode: disabled\n")
                .unwrap();
        assert_eq!(disabled.effective_thinking_mode(), Some("disabled"));

        let invalid: ModelRoute =
            serde_yaml::from_str("provider: example\nmodel: chat\nthinking_mode: sometimes\n")
                .unwrap();
        assert_eq!(invalid.effective_thinking_mode(), None);

        let roundtrip: ModelRoute =
            serde_yaml::from_str(&serde_yaml::to_string(&disabled).unwrap()).unwrap();
        assert_eq!(roundtrip.effective_thinking_mode(), Some("disabled"));
    }

    #[test]
    fn rp_config_uses_camel_case_and_clamps_realtime_limits() {
        let mut parsed: RpConfig = serde_yaml::from_str(
            "defaultMode: roleplay\nmaxBeats: 99\nspeechLookahead: 0\ndialogueQueueCapacity: 99\n",
        )
        .unwrap();
        parsed.normalize();
        assert_eq!(parsed.default_mode, "roleplay");
        assert_eq!(parsed.max_beats, 8);
        assert_eq!(parsed.speech_lookahead, 1);
        assert_eq!(parsed.dialogue_queue_capacity, 16);
        let wire = serde_json::to_value(parsed).unwrap();
        assert_eq!(wire["defaultMode"], "roleplay");
        assert_eq!(wire["speechLookahead"], 1);
    }

    #[test]
    fn model_route_streaming_tools_requires_explicit_opt_in() {
        let absent: ModelRoute = serde_yaml::from_str("provider: example\nmodel: chat\n").unwrap();
        assert!(!absent.supports_streaming_tools());

        let enabled: ModelRoute =
            serde_yaml::from_str("provider: example\nmodel: chat\nstreaming_tools: true\n")
                .unwrap();
        assert!(enabled.supports_streaming_tools());

        let roundtrip: ModelRoute =
            serde_yaml::from_str(&serde_yaml::to_string(&enabled).unwrap()).unwrap();
        assert!(roundtrip.supports_streaming_tools());
    }

    #[test]
    fn embedded_defaults_use_supported_fast_and_backup_reasoning_routes() {
        let defaults: serde_yaml::Value =
            serde_yaml::from_str(DEFAULT_SETTING_YAML).expect("embedded settings must parse");
        let primary = &defaults["runtime"]["models"]["reason_primary"];
        let backup = &defaults["runtime"]["models"]["reason_backup"];

        assert_eq!(primary["model"].as_str(), Some("deepseek-v4-flash"));
        assert_eq!(backup["model"].as_str(), Some("deepseek-v4-pro"));
        assert_eq!(primary["thinking_mode"].as_str(), Some("disabled"));
        assert_eq!(backup["thinking_mode"].as_str(), Some("disabled"));
        assert_eq!(primary["streaming_tools"].as_bool(), Some(false));
        assert_eq!(backup["streaming_tools"].as_bool(), Some(false));
    }

    #[test]
    fn semantic_embeddings_require_an_explicit_provider() {
        let default_config = MemoryConfig::default();
        assert_eq!(default_config.effective_embedding_provider(), None);

        let blank: MemoryConfig = serde_yaml::from_str("embeddingProvider: '  '\n").unwrap();
        assert_eq!(blank.effective_embedding_provider(), None);

        let configured: MemoryConfig = serde_yaml::from_str(
            "embeddingProvider: EmbeddingsAPI\nembeddingModel: text-embedding-v4\n",
        )
        .unwrap();
        assert_eq!(
            configured.effective_embedding_provider(),
            Some("EmbeddingsAPI")
        );
        let roundtrip: MemoryConfig =
            serde_yaml::from_str(&serde_yaml::to_string(&configured).unwrap()).unwrap();
        assert_eq!(
            roundtrip.effective_embedding_provider(),
            Some("EmbeddingsAPI")
        );
        assert_eq!(roundtrip.embedding_model, "text-embedding-v4");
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
    fn new_config_fields_deserialize_with_defaults() {
        // YAML with only legacy fields — new fields should get defaults
        let yaml = "mic_mode: quick\ntts_speech_language: en\n";
        let config: CompanionConfig = serde_yaml::from_str(yaml).unwrap();

        assert_eq!(config.tts_speech_language, "en");
        assert_eq!(config.display_primary_language, "zh");
        assert!(config.display_subtitle_enabled);
        assert_eq!(config.display_subtitle_language, "ja");
        assert!(config.display_emotion_decoration);
        assert_eq!(config.emotion_decoration_style, None);
        assert_eq!(config.effective_emotion_decoration_style(), "natural");
        assert!(config.tts_cross_engine_fallback);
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

    #[test]
    fn invalid_emotion_decoration_style_uses_legacy_boolean() {
        let yaml = "display_emotion_decoration: true\nemotion_decoration_style: excessive\n";
        let config: CompanionConfig = serde_yaml::from_str(yaml).unwrap();

        assert_eq!(config.effective_emotion_decoration_style(), "natural");
    }

    #[test]
    fn renderer_backend_defaults_to_web_canvas() {
        let config = CompanionConfig::default();
        assert_eq!(config.renderer_backend, "web_canvas");
        assert_eq!(config.effective_renderer_backend(), "web_canvas");
        assert!(!config.native_renderer_selected());
    }

    #[test]
    fn renderer_backend_unknown_value_resolves_to_web_canvas() {
        let yaml = "renderer_backend: mystery-mode\n";
        let config: CompanionConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(config.effective_renderer_backend(), "web_canvas");
        assert!(!config.native_renderer_selected());
    }

    #[test]
    fn renderer_backend_native_wgpu_degrades_without_feature() {
        // Without the native-renderer cargo feature compiled in, native_wgpu
        // degrades to web_canvas so a config never silently selects a backend
        // the binary cannot honor.
        let yaml = "renderer_backend: native_wgpu\n";
        let config: CompanionConfig = serde_yaml::from_str(yaml).unwrap();
        if cfg!(feature = "native-renderer") {
            assert_eq!(config.effective_renderer_backend(), "native_wgpu");
            assert!(config.native_renderer_selected());
        } else {
            assert_eq!(config.effective_renderer_backend(), "web_canvas");
            assert!(!config.native_renderer_selected());
        }
    }

    #[test]
    fn renderer_backend_legacy_yaml_without_field_still_loads() {
        // A legacy setting.yaml written before this field existed must keep
        // loading with the default value.
        let yaml = "skin: Characters/Elaina/Clothing/书店/书店.psd\n";
        let config: CompanionConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(config.renderer_backend, "web_canvas");
    }

    #[test]
    fn renderer_backend_roundtrips_through_yaml() {
        let mut config = CompanionConfig::default();
        config.renderer_backend = "native_wgpu".into();
        let yaml = serde_yaml::to_string(&config).unwrap();
        let reloaded: CompanionConfig = serde_yaml::from_str(&yaml).unwrap();
        assert_eq!(reloaded.renderer_backend, "native_wgpu");
    }

    #[test]
    fn mascot_render_scale_defaults_to_clear_quality() {
        let config: CompanionConfig =
            serde_yaml::from_str("renderer_backend: web_canvas\n").unwrap();
        assert_eq!(config.mascot_render_scale, 2.0);
        assert_eq!(config.effective_mascot_render_scale(), 2.0);
    }

    #[test]
    fn mascot_render_scale_clamps_to_supported_range() {
        let low: CompanionConfig = serde_yaml::from_str("mascot_render_scale: 0.5\n").unwrap();
        let high: CompanionConfig = serde_yaml::from_str("mascot_render_scale: 4.0\n").unwrap();
        assert_eq!(low.effective_mascot_render_scale(), 2.0);
        assert_eq!(high.effective_mascot_render_scale(), 3.0);
    }

    #[test]
    fn presentation_layout_legacy_yaml_uses_stable_defaults() {
        let config: CompanionConfig =
            serde_yaml::from_str("renderer_backend: web_canvas\n").unwrap();
        assert_eq!(
            config.presentation_layout,
            CompanionPresentationLayout::default()
        );
        assert_eq!(config.presentation_layout.window.anchor_x, None);
        assert!(config.presentation_layout.validate().is_ok());
    }

    #[test]
    fn presentation_layout_roundtrips_through_yaml() {
        let mut config = CompanionConfig::default();
        config.presentation_layout.revision = 4;
        config.presentation_layout.window.anchor_x = Some(120);
        config.presentation_layout.window.anchor_y = Some(240);
        config.presentation_layout.character.scale_permille = 1250;
        config.presentation_layout.bubble.max_width = 480;

        let yaml = serde_yaml::to_string(&config).unwrap();
        let reloaded: CompanionConfig = serde_yaml::from_str(&yaml).unwrap();
        assert_eq!(reloaded.presentation_layout, config.presentation_layout);
    }

    #[test]
    fn presentation_layout_validation_rejects_partial_anchor_and_bad_scale() {
        let mut layout = CompanionPresentationLayout::default();
        layout.window.anchor_x = Some(10);
        assert!(layout.validate().is_err());

        layout.window.anchor_y = Some(20);
        layout.character.scale_permille = 0;
        assert!(layout.validate().is_err());
    }

    #[test]
    fn new_config_fields_roundtrip() {
        let config = CompanionConfig::default();
        let yaml = serde_yaml::to_string(&config).unwrap();
        let reloaded: CompanionConfig = serde_yaml::from_str(&yaml).unwrap();

        assert_eq!(
            reloaded.display_primary_language,
            config.display_primary_language
        );
        assert_eq!(
            reloaded.display_subtitle_enabled,
            config.display_subtitle_enabled
        );
        assert_eq!(
            reloaded.display_subtitle_language,
            config.display_subtitle_language
        );
        assert_eq!(
            reloaded.display_emotion_decoration,
            config.display_emotion_decoration
        );
        assert_eq!(
            reloaded.emotion_decoration_style,
            config.emotion_decoration_style
        );
        assert_eq!(
            reloaded.effective_emotion_decoration_style(),
            config.effective_emotion_decoration_style()
        );
        assert_eq!(
            reloaded.tts_cross_engine_fallback,
            config.tts_cross_engine_fallback
        );
    }

    #[test]
    fn proactive_topic_research_defaults_to_off_and_zero_budget() {
        let config = CompanionConfig::default();
        assert_eq!(config.proactive_topic_research.mode, "off");
        assert_eq!(config.proactive_topic_research.max_tool_calls, 0);
        assert_eq!(config.proactive_topic_research.effective_mode(), "off");
        assert_eq!(
            config.proactive_topic_research.effective_max_tool_calls(),
            0
        );
    }

    #[test]
    fn legacy_companion_config_without_research_field_still_loads_off() {
        // A YAML file written before this field existed must still load.
        let yaml = "mic_mode: quick\ntts_speech_language: en\n";
        let config: CompanionConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(config.proactive_topic_research.effective_mode(), "off");
        assert_eq!(
            config.proactive_topic_research.effective_max_tool_calls(),
            0
        );
    }

    #[test]
    fn proactive_topic_research_mode_roundtrips() {
        let mut config = CompanionConfig::default();
        config.proactive_topic_research = ProactiveTopicResearchConfig {
            mode: "search_and_read".into(),
            max_tool_calls: 2,
        };
        let yaml = serde_yaml::to_string(&config).unwrap();
        let reloaded: CompanionConfig = serde_yaml::from_str(&yaml).unwrap();
        assert_eq!(
            reloaded.proactive_topic_research.effective_mode(),
            "search_and_read"
        );
        assert_eq!(
            reloaded.proactive_topic_research.effective_max_tool_calls(),
            2
        );
    }

    #[test]
    fn proactive_topic_research_unknown_mode_resolves_off() {
        let config = ProactiveTopicResearchConfig {
            mode: "totally_open".into(),
            max_tool_calls: 5,
        };
        assert_eq!(config.effective_mode(), "off");
        assert_eq!(config.effective_max_tool_calls(), 0);
    }

    #[test]
    fn proactive_topic_research_search_only_clamps_to_one_call() {
        let over = ProactiveTopicResearchConfig {
            mode: "search_only".into(),
            max_tool_calls: 9,
        };
        let under = ProactiveTopicResearchConfig {
            mode: "search_only".into(),
            max_tool_calls: 0,
        };
        assert_eq!(over.effective_max_tool_calls(), 1);
        assert_eq!(under.effective_max_tool_calls(), 1);
    }

    #[test]
    fn proactive_topic_research_search_and_read_clamps_to_two_calls() {
        let over = ProactiveTopicResearchConfig {
            mode: "search_and_read".into(),
            max_tool_calls: 9,
        };
        let under = ProactiveTopicResearchConfig {
            mode: "search_and_read".into(),
            max_tool_calls: 0,
        };
        assert_eq!(over.effective_max_tool_calls(), 2);
        assert_eq!(under.effective_max_tool_calls(), 1);
    }

    #[test]
    fn full_companion_config_roundtrips_research_field() {
        let mut config = CompanionConfig::default();
        config.proactive_topic_research = ProactiveTopicResearchConfig {
            mode: "search_only".into(),
            max_tool_calls: 1,
        };
        let yaml = serde_yaml::to_string(&config).unwrap();
        let reloaded: CompanionConfig = serde_yaml::from_str(&yaml).unwrap();
        assert_eq!(reloaded.proactive_topic_research.mode, "search_only");
        assert_eq!(
            reloaded.proactive_topic_research.effective_max_tool_calls(),
            1
        );
    }
}
