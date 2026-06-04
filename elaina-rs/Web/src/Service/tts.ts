export const LOCAL_TTS_PROVIDERS = [
  "GPT-SoVITS-V2ProPlus",
  "GPT-SoVITS-V4",
  "Style-Bert-VITS2-JPEXTRA",
  "CosyVoice3",
];

export const TTS_MODEL_PRESETS: Record<string, string[]> = {
  "GPT-SoVITS-V2ProPlus": ["default"],
  "GPT-SoVITS-V4": ["default"],
  "Style-Bert-VITS2-JPEXTRA": ["Elaina/Elaina_e100_s41000", "default"],
  CosyVoice3: ["Fun-CosyVoice3-0.5B"],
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
  if (
    normalized === "style-bert-vits2-jpextra" ||
    normalized === "style-bert-vits2-extra" ||
    normalized === "style-bert-vits2" ||
    normalized === "style-bert-vits"
  ) {
    return "Style-Bert-VITS2-JPEXTRA";
  }
  if (normalized === "cosyvoice3" || normalized === "cosy-voice3" || normalized === "cosyvoice") {
    return "CosyVoice3";
  }
  return provider;
}

export function normalizeRuntimeConfig(config: RuntimeConfig): RuntimeConfig {
  const ttsProvider = normalizeTtsProvider(config.tts_primary.provider);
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
    };
  }

  return {
    ...config,
    tts_primary: {
      provider: config.tts_primary.provider,
      model: config.tts_primary.model,
    },
  };
}

export function ttsServiceIdForProvider(provider: string) {
  const normalized = normalizeTtsProvider(provider).toLowerCase();
  if (normalized === "style-bert-vits2-jpextra") return "style-bert-vits2-jpextra";
  if (normalized === "gpt-sovits-v2proplus") return "gpt-sovits-v2proplus";
  if (normalized === "gpt-sovits-v4") return "gpt-sovits-v4";
  if (normalized === "cosyvoice3") return "cosyvoice3";
  return "style-bert-vits2-jpextra";
}
