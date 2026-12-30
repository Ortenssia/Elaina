
export const NATIVE_TTS_PROVIDER = "elaina-native-tts";

export const LOCAL_TTS_PROVIDERS = [
  NATIVE_TTS_PROVIDER,
];

export const TTS_MODEL_PRESETS: Record<string, string[]> = {
  [NATIVE_TTS_PROVIDER]: ["default"],
};

export type InteractionLanguage = "zh" | "ja" | "bilingual";
export type EmotionDecorationStyle = "restrained" | "natural" | "lively";


export interface LanguageOption<T extends string> {
  value: T;
  label: string;
}

export const INTERACTION_LANGUAGE_OPTIONS: LanguageOption<InteractionLanguage>[] = [
  { value: "zh", label: "中文" },
  { value: "ja", label: "日语" },
  { value: "bilingual", label: "中日双语" },
];

export const EMOTION_DECORATION_STYLE_OPTIONS: LanguageOption<EmotionDecorationStyle>[] = [
  { value: "restrained", label: "克制" },
  { value: "natural", label: "自然" },
  { value: "lively", label: "活泼" },
];

export function normalizeEmotionDecorationStyle(
  style?: string,
  legacyEnabled: boolean = true,
): EmotionDecorationStyle {
  if (style === "restrained" || style === "natural" || style === "lively") {
    return style;
  }
  return legacyEnabled ? "natural" : "restrained";
}

export interface ModelRoute {
  provider: string;
  model: string;
  thinking_mode?: "enabled" | "disabled" | null;
  streaming_tools?: boolean;
}

export type ProviderApiType = "openai_chat" | "openai_responses" | "anthropic" | "gemini" | "vertex_ai" | "ollama" | "azure_openai" | "comfyui";

export interface ModelRequestParameters {
  max_tokens?: number;
  timeout_seconds?: number;
  temperature?: number;
}

export type ApiKeyRotationStrategy = "failover" | "round_robin";

export interface ProviderConfig {
  model_parameters?: Record<string, ModelRequestParameters>;
  /** Empty / omitted = all discovered models enabled; non-empty = explicit curated allowlist. */
  enabled_models?: string[];
  api_type?: ProviderApiType;
  base_url: string;
  api_key: string;
  /** Additional backup/pool keys for the same provider URL. */
  api_keys?: string[];
  /** Multi-key scheduling strategy (`failover` default, or `round_robin`). */
  api_key_strategy?: ApiKeyRotationStrategy;
  /** When true, permanently prune a key from this provider after 3 consecutive quota-exhausted failures. */
  auto_prune_exhausted_keys?: boolean;
  timeout_seconds: number;
  max_tokens: number;
  temperature: number;
}

export type ProactiveTopicResearchMode = "off" | "search_only" | "search_and_read";

interface ProactiveTopicResearchConfig {
  mode: ProactiveTopicResearchMode;
  max_tool_calls: number;
}

export type CompanionExpansionBias = "concise" | "balanced" | "rich";

export interface CompanionDialogueConfig {
  expansionBias: CompanionExpansionBias;
  speechLookahead: number;
}

export interface CompanionConfig {
  mic_mode: string;
  tts_speech_language: string;
  tts_provider_language_preferences: Record<string, string>;
  response_display_mode: string;
  interaction_language: string;
  voice_thoughts: boolean;
  interactive_mode: boolean;
  proactive_companion?: boolean;
  /**
   * Proactive web-research policy for eligible proactive topic turns.
   * Default `off`; never widens AgentProfile capability exposure. The
   * visual-roast grant is NOT stored here — it lives in the SecurityGrant
   * ledger and is read via the proactive grant state command.
   */
  proactive_topic_research?: ProactiveTopicResearchConfig;
  skin: string;
  session_id: string;
  alarm_sound: string;
  always_on_top?: boolean;
  window_size?: string;
  escape_action?: "minimize" | "hide";
  linux_window_mode?: string;
  display_primary_language?: string;
  display_subtitle_enabled?: boolean;
  display_subtitle_language?: string;
  display_emotion_decoration?: boolean;
  emotion_decoration_style?: EmotionDecorationStyle;
  tts_cross_engine_fallback?: boolean;
  mascot_render_scale?: number;
  dialogue: CompanionDialogueConfig;
  prewarm_tts: boolean;
  /** Minutes a warm voice engine may stay idle before it is stopped. 0 keeps it resident. */
  tts_idle_unload_minutes?: number;
  roast: {
    intervalMinutes: number;
    style: string;
    length: string;
  };
}

export interface MemoryConfig {
  /** Absent/null lets the provider enforce its real context capacity. */
  requestContextWindowTokens?: number | null;
  contextWindowTokens: number;
  reservedOutputTokens: number;
  systemPromptTokens: number;
  factsRatio: number;
  loreRatio: number;
  relevantHistoryRatio: number;
  minDialogueTokens: number;
  maxLoreChars: number;
  maxLoreEntries: number;
  embeddingProvider?: string | null;
  embeddingModel: string;
}

export interface TravelerConfig {
  name: string;
  persona: string;
}

export interface RuntimeConfig {
  reason_primary: ModelRoute;
  reason_backup: ModelRoute;
  vision_primary: ModelRoute;
  asr_primary: ModelRoute;
  image_primary: ModelRoute;
  tts_primary: ModelRoute;
  tts_backup?: ModelRoute | null;
  /** Lumos roles; an empty route follows reason_primary. */
  agent_primary: ModelRoute;
  memory_primary: ModelRoute;
  narrative_primary: ModelRoute;
  providers: Record<string, ProviderConfig>;
  companion: CompanionConfig;
  traveler: TravelerConfig;
  memory?: MemoryConfig;
  agent_runtime?: { max_iterations: number; [key: string]: unknown };
}

export interface TtsServiceStatus {
  service: string;
  label: string;
  port: number;
  online: boolean;
  supervisor_status?: string;
  /** Model readiness: "unloaded" | "loading" | "ready" | "unknown" | "failed" */
  model_status?: string;
  /** Sanitized last error from supervisor */
  last_error?: string | null;
  managed_pid?: number | null;
  restart_attempts?: number;
  max_restart_attempts?: number;
  restart_limited?: boolean;
  log_path?: string | null;
}

export function normalizeTtsProvider(provider: string) {
  const normalized = provider.trim().toLowerCase().replace(/_/g, "-");
  if (
    normalized === "elaina-native-tts" ||
    normalized === "elaina-trt" ||
    normalized === "tts-trt" ||
    normalized === "elaina-native"
  ) {
    return NATIVE_TTS_PROVIDER;
  }
  return provider;
}

export function ttsProviderLookupKeys(provider: string): string[] {
  const normalized = normalizeTtsProvider(provider);
  return Array.from(new Set([provider, normalized, normalized.toLowerCase()].filter(Boolean)));
}

export function fetchedModelsForProvider(
  fetchedModels: Record<string, string[]>,
  provider: string,
): string[] {
  return Array.from(new Set(
    ttsProviderLookupKeys(provider).flatMap((key) => fetchedModels[key] ?? []),
  ));
}

export function preferredModelForProvider(
  _provider: string,
  modelOptions: string[],
  currentModel?: string,
): string {
  if (currentModel && currentModel !== "default" && modelOptions.includes(currentModel)) {
    return currentModel;
  }
  return modelOptions.find((model) => model !== "default") ?? modelOptions[0] ?? "default";
}

export function isJapaneseOnlyTtsProvider(provider?: string) {
  return normalizeTtsProvider(provider ?? "") === NATIVE_TTS_PROVIDER;
}

const TTS_SPEECH_LANGUAGE_LABELS: Record<string, string> = {
  zh: "中文",
  en: "英语",
  ja: "日语",
};

export function ttsSpeechLanguageLabel(language?: string) {
  if (language && language in TTS_SPEECH_LANGUAGE_LABELS) {
    return TTS_SPEECH_LANGUAGE_LABELS[language];
  }
  return "日语";
}

export function normalizeMascotRenderScale(value?: number) {
  if (typeof value !== "number" || !Number.isFinite(value)) return 2;
  return Math.min(3, Math.max(2, value));
}

const boundedInteger = (
  value: number | undefined,
  minimum: number,
  maximum: number,
  fallback: number,
) => {
  if (typeof value !== "number" || !Number.isFinite(value)) return fallback;
  return Math.min(maximum, Math.max(minimum, Math.trunc(value)));
};

export function mergeMainSettingsDraft(
  draft: RuntimeConfig,
  _latest: RuntimeConfig,
): RuntimeConfig {
  return normalizeRuntimeConfig(draft);
}

export function normalizeRuntimeConfig(config: RuntimeConfig): RuntimeConfig {
  const unset = () => ({ provider: "", model: "" });
  config = {
    ...config,
    image_primary: config.image_primary ?? unset(),
    agent_primary: config.agent_primary ?? unset(),
    memory_primary: config.memory_primary ?? unset(),
    narrative_primary: config.narrative_primary ?? unset(),
  };
  const ttsProvider = normalizeTtsProvider(config.tts_primary.provider);

  const companion = {
    ...config.companion,
    tts_speech_language: config.companion.tts_speech_language || "ja",
    tts_provider_language_preferences: config.companion.tts_provider_language_preferences || {},
    response_display_mode: config.companion.response_display_mode || "instant",
    emotion_decoration_style: normalizeEmotionDecorationStyle(
      config.companion.emotion_decoration_style,
      config.companion.display_emotion_decoration ?? true,
    ),
    mascot_render_scale: normalizeMascotRenderScale(config.companion.mascot_render_scale),
    tts_idle_unload_minutes: boundedInteger(
      config.companion.tts_idle_unload_minutes,
      0,
      240,
      10,
    ),
    dialogue: {
      expansionBias: ["concise", "balanced", "rich"].includes(
        config.companion.dialogue?.expansionBias,
      )
        ? config.companion.dialogue.expansionBias
        : "balanced",
      speechLookahead: boundedInteger(
        config.companion.dialogue?.speechLookahead,
        1,
        3,
        2,
      ),
    } as CompanionDialogueConfig,
  };
  companion.display_emotion_decoration = companion.emotion_decoration_style !== "restrained";

  if (LOCAL_TTS_PROVIDERS.includes(ttsProvider)) {
    const presetModels = TTS_MODEL_PRESETS[ttsProvider] ?? [];
    const model = config.tts_primary.model 
      ? config.tts_primary.model 
      : (presetModels[0] ?? "default");
    return {
      ...config,
      tts_primary: {
        provider: ttsProvider,
        model,
      },
      companion,
    };
  }

  return {
    ...config,
    tts_primary: {
      provider: config.tts_primary.provider,
      model: config.tts_primary.model,
    },
    companion,
  };
}

export function ttsServiceIdForProvider(provider: string) {
  return normalizeTtsProvider(provider);
}

interface TtsProviderCapability {
  id: string;
  label: string;
  supported_languages: string[];
  default_language: string;
  normal_ui_languages: string[];
  supports_mixed_voice_output: boolean;
  required_inputs: string[];
  output_audio_contract: string;
  load_policy: string;
  supports_cancellation: boolean;
}

interface TtsProviderRuntimeStatus {
  id: string;
  online: boolean;
  process_status: string;
  model_status: string;
  last_error?: string | null;
}

export interface TtsProviderMatrixEntry {
  capability: TtsProviderCapability;
  status: TtsProviderRuntimeStatus;
}
