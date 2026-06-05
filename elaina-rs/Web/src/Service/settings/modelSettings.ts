import { useState } from "react";
import {
  commandBus,
  type ProviderDescriptor,
} from "../commandBus";
import type { RouteKey } from "../settingsTypes";
import {
  LOCAL_TTS_PROVIDERS,
  TTS_MODEL_PRESETS,
  normalizeTtsProvider,
  normalizeTtsSpeechModeForProvider,
  type ModelRoute,
  type RuntimeConfig,
} from "../tts";
import type { NoticeFn, RuntimeConfigSetter } from "./settingsControllerTypes";

export const MODEL_PRESETS: Record<string, string[]> = {
  DeepSeek: ["deepseek-v4-flash", "deepseek-chat", "deepseek-reasoner"],
  Bailian: ["qwen3.5-omni-plus-2026-03-15", "qwen-vl-plus", "qwen-vl-max"],
  "Alibaba Cloud": ["qwen3.5-omni-plus-2026-03-15", "qwen3-asr-flash", "qwen3-tts-vd-2026-01-26"],
  OpenAI: ["gpt-4o", "gpt-4o-mini", "gpt-4-turbo"],
  Anthropic: ["claude-sonnet-4-20250514", "claude-3-5-sonnet-20241022", "claude-3-haiku-20240307"],
  "Zhipu AI": ["glm-4-plus", "glm-4-flash", "glm-4v-plus"],
  Moonshot: ["moonshot-v1-8k", "moonshot-v1-32k", "moonshot-v1-128k"],
  LMStudio: ["local-model"],
  ...TTS_MODEL_PRESETS,
};

export const MODEL_PRESET_ALIASES: Record<string, string> = {
  MainmodelAPI: "DeepSeek",
  MultimodelAPI: "Bailian",
  SpeechAPI: "Alibaba Cloud",
};

export const resolveModelPresets = (providerName: string): string[] => {
  const direct = MODEL_PRESETS[providerName];
  if (direct) return [...direct];
  const aliasTarget = MODEL_PRESET_ALIASES[providerName];
  if (aliasTarget && MODEL_PRESETS[aliasTarget]) {
    return [...MODEL_PRESETS[aliasTarget]];
  }
  return [];
};

interface UseModelSettingsParams {
  runtimeConfig: RuntimeConfig | null;
  registeredProviders: ProviderDescriptor[];
  setRuntimeConfig: RuntimeConfigSetter;
  showSystemNotice: NoticeFn;
}

export function useModelSettings({
  runtimeConfig,
  registeredProviders,
  setRuntimeConfig,
  showSystemNotice,
}: UseModelSettingsParams) {
  const [fetchedModels, setFetchedModels] = useState<Record<string, string[]>>({});
  const [fetchingState, setFetchingState] = useState<Record<string, boolean>>({});

  const updateRoute = (key: RouteKey, patch: Partial<ModelRoute>) => {
    setRuntimeConfig((current) => {
      if (!current) return current;
      const nextRoute = { ...current[key], ...patch };
      const nextConfig = { ...current, [key]: nextRoute };
      if (key !== "tts_primary" || !patch.provider) return nextConfig;
      return {
        ...nextConfig,
        companion: {
          ...current.companion,
          tts_speech_mode: normalizeTtsSpeechModeForProvider(
            patch.provider,
            current.companion.tts_speech_mode,
          ),
        },
      };
    });
  };

  const routeProviderOptions = (key: RouteKey) => {
    if (!runtimeConfig) return [];
    let filtered: string[] = [];
    if (key === "tts_primary") {
      filtered = registeredProviders
        .filter((provider) => {
          if (provider.kind === "tts" || provider.supported_capabilities.includes("capability.speech_synthesis")) return true;
          if (provider.kinds && provider.kinds.includes("tts")) return true;
          return false;
        })
        .map((provider) => normalizeTtsProvider(provider.name));
      if (filtered.length === 0) return LOCAL_TTS_PROVIDERS;
    } else if (key === "asr_primary") {
      filtered = registeredProviders
        .filter((provider) => {
          if (provider.kind === "asr" || provider.supported_capabilities.includes("capability.speech_recognition")) return true;
          if (provider.kinds && provider.kinds.includes("asr")) return true;
          return false;
        })
        .map((provider) => provider.name);
    } else if (key === "vision_primary") {
      filtered = registeredProviders
        .filter((provider) => {
          if (provider.kind === "vision" || provider.supported_capabilities.includes("capability.vision_analysis")) return true;
          if (provider.kinds && provider.kinds.includes("vision")) return true;
          return false;
        })
        .map((provider) => provider.name);
    } else if (key === "reason_primary" || key === "reason_backup") {
      filtered = registeredProviders
        .filter((provider) => {
          if (
            provider.kind === "llm" ||
            provider.supported_capabilities.includes("capability.dialogue") ||
            provider.supported_capabilities.includes("capability.text_generation")
          ) {
            return true;
          }
          if (provider.kinds && (provider.kinds.includes("llm") || provider.kinds.includes("multimodal"))) return true;
          return false;
        })
        .map((provider) => provider.name);
    }

    filtered = [...filtered, ...Object.keys(runtimeConfig.providers)];

    const current = runtimeConfig[key]?.provider;
    if (current) filtered.push(current);

    if (filtered.length === 0) {
      const options = Object.keys(runtimeConfig.providers);
      options.push(runtimeConfig[key].provider);
      return Array.from(new Set(options.filter(Boolean)));
    }

    return Array.from(new Set(filtered.filter(Boolean)));
  };

  const routeModelOptions = (key: RouteKey) => {
    if (!runtimeConfig) return [];
    const route = runtimeConfig[key];
    const fetched = fetchedModels[route.provider] || [];
    const presets = resolveModelPresets(route.provider);
    const options = Array.from(new Set([...fetched, ...presets]));
    options.push(route.model);
    return Array.from(new Set(options.filter(Boolean)));
  };

  const handleFetchModels = async (name: string, baseUrl: string, apiKey: string) => {
    setFetchingState((prev) => ({ ...prev, [name]: true }));
    try {
      const models = await commandBus.fetchModelsFromProvider(baseUrl, apiKey);
      setFetchedModels((prev) => ({ ...prev, [name]: models }));
      showSystemNotice(`成功获取 ${name} 的模型列表！`, 3000);
    } catch (err) {
      console.error(`Failed to fetch models for provider ${name}:`, err);
      showSystemNotice(`获取 ${name} 模型失败: ${err}`, 5000);
    } finally {
      setFetchingState((prev) => ({ ...prev, [name]: false }));
    }
  };

  const mergeFetchedModels = (models: Record<string, string[]>) => {
    setFetchedModels((prev) => ({ ...prev, ...models }));
  };

  return {
    fetchingState,
    updateRoute,
    routeProviderOptions,
    routeModelOptions,
    handleFetchModels,
    mergeFetchedModels,
  };
}
