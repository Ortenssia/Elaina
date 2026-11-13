
export const LOCAL_TTS_PROVIDERS = [
  "GPT-SoVITS-V5Dev",
  "GPT-SoVITS-V5Turbo",
  "Style-Bert-VITS2-JPEXTRA",
];

export type VoiceRuntimeMode = "balanced" | "performance";

export interface VoiceRuntimeModeStatus {
  service: string;
  available: boolean;
  unavailable_reason: string | null;
  policy: {
    saved_mode: VoiceRuntimeMode;
    requested_mode: VoiceRuntimeMode;
    effective_mode: VoiceRuntimeMode;
    performance_available: boolean;
    reason: string | null;
    override_mode: VoiceRuntimeMode | null;
  } | null;
  running_mode: VoiceRuntimeMode | null;
  running_reason: string | null;
  online: boolean;
  restart_required: boolean;
  restart_available: boolean;
}

export const TTS_MODEL_PRESETS: Record<string, string[]> = {
  "GPT-SoVITS-V5Dev": [],
  "GPT-SoVITS-V5Turbo": [],
  "Style-Bert-VITS2-JPEXTRA": ["Elaina/Elaina_e100_s41000", "default"],
};

export type TtsModelCatalogEntry =
  | {
      type: "style-bert";
      provider: string;
      models: string[];
      runtime?: "onnx" | "torch" | "unavailable";
      unavailable_models?: string[];
      convertible_models?: string[];
      unavailable_reason?: string | null;
      supported_languages: string[];
      is_ready: boolean;
    }
  | {
      type: "gpt-sovits";
      provider: string;
      gpt_weights: string[];
      sovits_weights: string[];
      supported_languages: string[];
      default_or_recommended_pair: [string, string] | null;
      is_ready: boolean;
      missing_folders: string[];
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

export type ProviderApiType = "openai_chat" | "openai_responses" | "anthropic" | "gemini" | "ollama" | "azure_openai";

export interface ModelRequestParameters {
  max_tokens?: number;
  timeout_seconds?: number;
  temperature?: number;
}

export interface ProviderConfig {
  model_parameters?: Record<string, ModelRequestParameters>;
  api_type?: ProviderApiType;
  base_url: string;
  api_key: string;
  timeout_seconds: number;
  max_tokens: number;
  temperature: number;
}

export type ProactiveTopicResearchMode = "off" | "search_only" | "search_and_read";

interface ProactiveTopicResearchConfig {
  mode: ProactiveTopicResearchMode;
  max_tool_calls: number;
}

export interface ConversationDirectorSettings {
  pace: "slow" | "natural" | "fast";
  initiative: "restrained" | "natural" | "active";
  narration: "dialogue_only" | "light" | "novel";
  perspective: "first_person" | "second_person" | "third_person";
  allowUserActions: boolean;
}

export interface ConversationPromptPreset {
  id: string;
  name: string;
  mainPrompt: string;
  postHistoryInstructions: string;
}

export interface ConversationPromptPresetsSettings {
  enabled: boolean;
  selectedPresetId: string;
  presets: ConversationPromptPreset[];
  preferCharacterPrompts: boolean;
}

export interface StardustChatDefaults {
  defaultModels: ModelRoute[];
  systemPrompt: string;
  maxContextMessages: number;
}

export interface StardustTranslationDefaults {
  defaultModels: ModelRoute[];
  sourceLanguage: string;
  targetLanguage: string;
}

export interface StardustDrawingDefaults {
  defaultModel: { provider: string; model: string } | null;
}

/** How many Coding Hub runs work at once, and how long one turn may take. */
export interface StardustHubDefaults {
  maxParallelRuns: number;
  turnTimeoutMinutes: number;
}

export interface StardustBackupConfig {
  schedule: "off" | "daily" | "weekly";
  directory: string;
  keep: number;
}

export interface StardustQuickAskConfig {
  shortcut: string;
  assistantId: string;
}

export interface StardustWorkbenchConfig {
  chat: StardustChatDefaults;
  translation: StardustTranslationDefaults;
  drawing: StardustDrawingDefaults;
  hub: StardustHubDefaults;
  backup: StardustBackupConfig;
  quickAsk: StardustQuickAskConfig;
}

export interface StardustConfig {
  modelPrimary: ModelRoute;
  modelBackup: ModelRoute | null;
  persona: string;
  director: ConversationDirectorSettings;
  voiceEnabled: boolean;
  maxBeats: number;
  worldBookMaxEntries: number;
  worldBookMaxChars: number;
  styleExampleMax: number;
  speechLookahead: number;
  cardImportEnabled: boolean;
  promptPresets: ConversationPromptPresetsSettings;
  workbench: StardustWorkbenchConfig;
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
  stardust: StardustConfig;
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

export interface TtsActivationState {
  operation_id: string;
  target_provider: string;
  previous_provider?: string;
  phase: string;
  active_provider?: string;
  model_status: string;
  switch_allowed: boolean;
  rollback_status?: string;
  error_code?: string;
  error_message?: string;
}

export interface TtsActivationResult {
  operation_id: string;
  provider: string;
  model: string;
  voice_language: string;
}

export function normalizeTtsProvider(provider: string) {
  const normalized = provider.trim().toLowerCase().replace(/_/g, "-");
  if (normalized === "gpt-sovits-v5dev" || normalized === "gpt-sovits-v5-dev") {
    return "GPT-SoVITS-V5Dev";
  }
  if (normalized === "gpt-sovits-v5turbo" || normalized === "gpt-sovits-v5-turbo") {
    return "GPT-SoVITS-V5Turbo";
  }
  if (
    normalized === "style-bert-vits2-jpextra" ||
    normalized === "style-bert-vits2-extra" ||
    normalized === "style-bert-vits2" ||
    normalized === "style-bert-vits"
  ) {
    return "Style-Bert-VITS2-JPEXTRA";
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
  provider: string,
  modelOptions: string[],
  currentModel?: string,
): string {
  if (currentModel && currentModel !== "default" && modelOptions.includes(currentModel)) {
    return currentModel;
  }
  if (isGptSovitsProvider(provider)) {
    return modelOptions.find((model) => model.includes("|")) ?? "default";
  }
  return modelOptions.find((model) => model !== "default") ?? modelOptions[0] ?? "default";
}

export function isStyleBertProvider(provider?: string) {
  const normalized = normalizeTtsProvider(provider ?? "").toLowerCase();
  return normalized.includes("style-bert-vits2");
}

export function isJapaneseOnlyTtsProvider(provider?: string) {
  return isStyleBertProvider(provider);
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

export function normalizeStardustConfig(config: StardustConfig): StardustConfig {
  return {
    ...config,
    workbench: {
      ...config.workbench,
      chat: {
        ...config.workbench?.chat,
        defaultModels: (config.workbench?.chat?.defaultModels ?? []).map((route) => ({ ...route })),
        systemPrompt: config.workbench?.chat?.systemPrompt ?? "",
        maxContextMessages: boundedInteger(config.workbench?.chat?.maxContextMessages, 2, 200, 40),
      },
      translation: {
        ...config.workbench?.translation,
        defaultModels: (config.workbench?.translation?.defaultModels ?? []).map((route) => ({ ...route })),
        sourceLanguage: config.workbench?.translation?.sourceLanguage ?? "auto",
        targetLanguage: config.workbench?.translation?.targetLanguage ?? "zh",
      },
      drawing: {
        ...config.workbench?.drawing,
        defaultModel: config.workbench?.drawing?.defaultModel ? { ...config.workbench.drawing.defaultModel } : null,
      },
      hub: {
        ...config.workbench?.hub,
        maxParallelRuns: config.workbench?.hub?.maxParallelRuns ?? 2,
        turnTimeoutMinutes: config.workbench?.hub?.turnTimeoutMinutes ?? 60,
      },
      backup: {
        ...config.workbench?.backup,
        schedule: config.workbench?.backup?.schedule ?? "off",
        directory: config.workbench?.backup?.directory ?? "",
        keep: config.workbench?.backup?.keep ?? 7,
      },
      quickAsk: {
        ...config.workbench?.quickAsk,
        shortcut: config.workbench?.quickAsk?.shortcut ?? "Ctrl+Shift+Space",
        assistantId: config.workbench?.quickAsk?.assistantId ?? "",
      },
    },
    promptPresets: {
      enabled: config.promptPresets?.enabled ?? false,
      selectedPresetId: config.promptPresets?.selectedPresetId ?? "",
      presets: (config.promptPresets?.presets ?? []).map((preset) => ({
        ...preset,
        mainPrompt: preset.mainPrompt ?? "",
        postHistoryInstructions: preset.postHistoryInstructions ?? "",
      })),
      preferCharacterPrompts: config.promptPresets?.preferCharacterPrompts ?? false,
    },
    maxBeats: boundedInteger(config.maxBeats, 1, 8, 4),
    worldBookMaxEntries: boundedInteger(config.worldBookMaxEntries, 0, 16, 6),
    worldBookMaxChars: boundedInteger(config.worldBookMaxChars, 0, 6000, 1800),
    styleExampleMax: boundedInteger(config.styleExampleMax, 0, 4, 2),
    speechLookahead: boundedInteger(config.speechLookahead, 1, 3, 2),
  };
}

/**
 * The main Settings window does not own the Stardust domain. Always merge its
 * draft with the latest backend Stardust snapshot so an older main-Webview
 * draft cannot revert settings saved from the dedicated Stardust room.
 */
export function mergeMainSettingsDraft(
  draft: RuntimeConfig,
  latest: RuntimeConfig,
): RuntimeConfig {
  return {
    ...normalizeRuntimeConfig(draft),
    stardust: normalizeStardustConfig(latest.stardust),
  };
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
      stardust: normalizeStardustConfig(config.stardust),
    };
  }

  return {
    ...config,
    tts_primary: {
      provider: config.tts_primary.provider,
      model: config.tts_primary.model,
    },
    companion,
    stardust: normalizeStardustConfig(config.stardust),
  };
}

export function ttsServiceIdForProvider(provider: string) {
  const normalized = normalizeTtsProvider(provider).toLowerCase();
  if (normalized === "style-bert-vits2-jpextra") return "style-bert-vits2-jpextra";
  if (normalized === "gpt-sovits-v5dev") return "gpt-sovits-v5dev";
  if (normalized === "gpt-sovits-v5turbo") return "gpt-sovits-v5turbo";
  return "style-bert-vits2-jpextra";
}

// ── GPT-SoVITS model helpers ──

export function isGptSovitsProvider(provider?: string): boolean {
  const normalized = normalizeTtsProvider(provider ?? "").toLowerCase();
  return normalized.startsWith("gpt-sovits");
}

export interface GptSovitsWeights {
  gptWeight: string;
  sovitsWeight: string;
}

export function parseGptSovitsModel(model: string): GptSovitsWeights {
  if (!model || model === "default" || !model.includes("|")) {
    return { gptWeight: "default", sovitsWeight: "default" };
  }
  const parts = model.split("|").map((s) => s.trim());
  return {
    gptWeight: parts[0] || "default",
    sovitsWeight: parts[1] || "default",
  };
}

export function joinGptSovitsModel(gptWeight: string, sovitsWeight: string): string {
  if (gptWeight === "default" && sovitsWeight === "default") return "default";
  if (!gptWeight || gptWeight === "default") return "default";
  if (!sovitsWeight || sovitsWeight === "default") return "default";
  return `${gptWeight} | ${sovitsWeight}`;
}

export function gptWeightOptions(modelOptions: string[]): string[] {
  const set = new Set<string>();
  for (const opt of modelOptions) {
    if (opt === "default" || !opt.includes("|")) continue;
    const gpt = opt.split("|")[0].trim();
    if (gpt) set.add(gpt);
  }
  return Array.from(set);
}

export function sovitsWeightOptions(modelOptions: string[]): string[] {
  const set = new Set<string>();
  for (const opt of modelOptions) {
    if (opt === "default" || !opt.includes("|")) continue;
    const sovits = opt.split("|")[1]?.trim();
    if (sovits) set.add(sovits);
  }
  return Array.from(set);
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

export interface TtsExportStatus {
  id: string;
  model: string;
  status: "running" | "finished" | "failed" | "cancelled";
  phase: string;
  message: string;
  log_path: string;
  log_tail: string;
}
