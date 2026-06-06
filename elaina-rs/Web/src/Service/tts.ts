export const LOCAL_TTS_PROVIDERS = [
  "GPT-SoVITS-V2ProPlus",
  "GPT-SoVITS-V4",
  "Style-Bert-VITS2-JPEXTRA",
  "Higgs-Audio-V3",
];

export const TTS_MODEL_PRESETS: Record<string, string[]> = {
  "GPT-SoVITS-V2ProPlus": ["default"],
  "GPT-SoVITS-V4": ["default"],
  "Style-Bert-VITS2-JPEXTRA": ["Elaina/Elaina_e100_s41000", "default"],
  "Higgs-Audio-V3": ["default"],
};

export type TtsSpeechMode = "ja_only" | "zh_only" | "bilingual";
export type InteractionLanguage = "zh" | "ja" | "bilingual";

export interface LanguageOption<T extends string> {
  value: T;
  label: string;
}

const TTS_SPEECH_MODE_VALUES: TtsSpeechMode[] = ["ja_only", "zh_only", "bilingual"];

export const INTERACTION_LANGUAGE_OPTIONS: LanguageOption<InteractionLanguage>[] = [
  { value: "zh", label: "中文" },
  { value: "ja", label: "日语" },
  { value: "bilingual", label: "中日双语" },
];

export const TTS_SPEECH_MODE_LABELS: Record<TtsSpeechMode, string> = {
  ja_only: "日语",
  zh_only: "中文",
  bilingual: "自动（中日混合）",
};

export interface ModelRoute {
  provider: string;
  model: string;
}

export interface ProviderConfig {
  base_url: string;
  api_key: string;
  timeout_seconds: number;
  max_tokens: number;
  temperature: number;
}

export interface CompanionConfig {
  mic_mode: string;
  tts_speech_mode: string;
  tts_speech_language: string;
  tts_provider_language_preferences: Record<string, string>;
  response_display_mode: string;
  interaction_language: string;
  voice_thoughts: boolean;
  interactive_mode: boolean;
  proactive_companion?: boolean;
  skin: string;
  session_id: string;
  alarm_sound: string;
  always_on_top?: boolean;
  window_size?: string;
  linux_window_mode?: string;
  roast: {
    interval_minutes: number;
    style: string;
    length: string;
  };
}

export interface MemoryConfig {
  contextWindowTokens: number;
  reservedOutputTokens: number;
  systemPromptTokens: number;
  factsRatio: number;
  loreRatio: number;
  relevantHistoryRatio: number;
  minDialogueTokens: number;
  maxLoreChars: number;
  maxLoreEntries: number;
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
  tts_primary: ModelRoute;
  providers: Record<string, ProviderConfig>;
  companion: CompanionConfig;
  traveler: TravelerConfig;
  memory?: MemoryConfig;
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
  if (normalized === "gpt-sovits-v4") return "GPT-SoVITS-V4";
  if (normalized === "gpt-sovits-v2proplus" || normalized === "gpt-sovits-v2-pro-plus") {
    return "GPT-SoVITS-V2ProPlus";
  }
  if (normalized === "higgs-audio-v3" || normalized === "higgs-audio") {
    return "Higgs-Audio-V3";
  }
  if (
    normalized === "style-bert-vits2-jpextra" ||
    normalized === "style-bert-vits2-extra" ||
    normalized === "style-bert-vits2" ||
    normalized === "style-bert-vits" ||
    normalized === "speechapi"
  ) {
    return "Style-Bert-VITS2-JPEXTRA";
  }
  return provider;
}

export function isJapaneseOnlyTtsProvider(provider?: string) {
  const normalized = normalizeTtsProvider(provider ?? "").toLowerCase();
  return normalized.includes("style-bert-vits2");
}

export function ttsSpeechModeLabel(mode?: string) {
  if (mode && TTS_SPEECH_MODE_VALUES.includes(mode as TtsSpeechMode)) {
    return TTS_SPEECH_MODE_LABELS[mode as TtsSpeechMode];
  }
  return "日语";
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

export function interactionLanguageLabel(language?: string) {
  const option = INTERACTION_LANGUAGE_OPTIONS.find((item) => item.value === language);
  return option?.label ?? "中文";
}

export function ttsSpeechModeOptionsForProvider(provider?: string): LanguageOption<TtsSpeechMode>[] {
  if (isJapaneseOnlyTtsProvider(provider)) {
    return [{ value: "ja_only", label: TTS_SPEECH_MODE_LABELS.ja_only }];
  }

  return [
    { value: "ja_only", label: TTS_SPEECH_MODE_LABELS.ja_only },
    { value: "zh_only", label: TTS_SPEECH_MODE_LABELS.zh_only },
    { value: "bilingual", label: TTS_SPEECH_MODE_LABELS.bilingual },
  ];
}

export function normalizeTtsSpeechModeForProvider(
  provider: string | undefined,
  mode: string | undefined,
): TtsSpeechMode {
  const normalizedMode = TTS_SPEECH_MODE_VALUES.includes(mode as TtsSpeechMode)
    ? mode as TtsSpeechMode
    : "ja_only";
  const allowed = ttsSpeechModeOptionsForProvider(provider).map((option) => option.value);
  return allowed.includes(normalizedMode) ? normalizedMode : (allowed[0] ?? "ja_only");
}

export function normalizeRuntimeConfig(config: RuntimeConfig): RuntimeConfig {
  const ttsProvider = normalizeTtsProvider(config.tts_primary.provider);

  const companion = {
    ...config.companion,
    tts_speech_language: config.companion.tts_speech_language || "ja",
    tts_provider_language_preferences: config.companion.tts_provider_language_preferences || {},
    response_display_mode: config.companion.response_display_mode || "instant",
  };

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
  const normalized = normalizeTtsProvider(provider).toLowerCase();
  if (normalized === "style-bert-vits2-jpextra") return "style-bert-vits2-jpextra";
  if (normalized === "gpt-sovits-v2proplus") return "gpt-sovits-v2proplus";
  if (normalized === "gpt-sovits-v4") return "gpt-sovits-v4";
  if (normalized === "higgs-audio-v3") return "higgs-audio-v3";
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

export interface TtsProviderCapability {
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

export interface TtsProviderRuntimeStatus {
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

