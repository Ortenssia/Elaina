import { useEffect, useState } from "react";
import {
  commandBus,
  type ProviderDescriptor,
} from "../commandBus";
import type { RouteKey } from "../settingsTypes";
import {
  LOCAL_TTS_PROVIDERS,
  TTS_MODEL_PRESETS,
  fetchedModelsForProvider,
  normalizeTtsProvider,
  preferredModelForProvider,
  type ModelRoute,
  type RuntimeConfig,
  type TtsModelCatalogEntry,
} from "../tts";
import type { NoticeFn, RuntimeConfigSetter } from "./settingsControllerTypes";
import { patchProviderScopedModelRoute } from "./modelRoutePolicy";

export const MODEL_PRESETS: Record<string, string[]> = {
  DeepSeek: ["deepseek-v4-flash", "deepseek-v4-pro"],
  Bailian: [
    "qwen3.7-max-2026-06-08",
    "qwen3.7-plus-2026-05-26",
    "qwen3.5-omni-plus-2026-03-15",
    "qwen-vl-plus",
    "qwen-vl-max",
    "qwen3-asr-flash",
  ],
  "Alibaba Cloud": ["qwen3.5-omni-plus-2026-03-15", "qwen3-asr-flash", "qwen3-tts-vd-2026-01-26"],
  OpenAI: ["gpt-4o", "gpt-4o-mini", "gpt-4-turbo"],
  Anthropic: ["claude-sonnet-4-20250514", "claude-3-5-sonnet-20241022", "claude-3-haiku-20240307"],
  "Zhipu AI": ["glm-4-plus", "glm-4-flash", "glm-4v-plus"],
  Moonshot: ["moonshot-v1-8k", "moonshot-v1-32k", "moonshot-v1-128k"],
  LMStudio: ["local-model"],
  ...TTS_MODEL_PRESETS,
};

const MODEL_PRESET_ALIASES: Record<string, string> = {
  MainmodelAPI: "DeepSeek",
  MultimodelAPI: "Bailian",
};

const isVisionCapableModel = (model: string) => {
  const normalized = model.trim().toLowerCase();
  return (
    normalized === "qwen3.7-max-2026-06-08" ||
    normalized.startsWith("qwen3.7-plus") ||
    normalized.startsWith("qwen-vl-") ||
    normalized.includes("omni") ||
    normalized.startsWith("gpt-4o") ||
    normalized.startsWith("gpt-4-turbo") ||
    normalized.startsWith("glm-4v")
  );
};

const isAsrCapableModel = (model: string) => {
  const normalized = model.trim().toLowerCase();
  return (
    normalized.startsWith("qwen3-asr-") ||
    normalized.includes("omni") ||
    normalized.startsWith("whisper-")
  );
};

const resolveModelPresets = (providerName: string): string[] => {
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
  const [fetchedTtsModels, setFetchedTtsModels] = useState<TtsModelCatalogEntry[]>([]);
  const [fetchingState, setFetchingState] = useState<Record<string, boolean>>({});

  const getTtsCatalogEntry = (provider: string) => {
    return fetchedTtsModels.find((entry) => normalizeTtsProvider(entry.provider) === normalizeTtsProvider(provider));
  };

  const modelOptionsForProvider = (provider: string, currentModel?: string) => {
    const ttsEntry = getTtsCatalogEntry(provider);
    if (ttsEntry) {
      if (ttsEntry.type === "style-bert") {
        return Array.from(new Set([...ttsEntry.models, currentModel].filter(Boolean) as string[]));
      }
      if (ttsEntry.type === "gpt-sovits") {
        // Fallback for logic that still calls this
        return [currentModel].filter(Boolean) as string[];
      }
    }
    const fetched = fetchedModelsForProvider(fetchedModels, provider);
    const presets = resolveModelPresets(provider);
    return Array.from(new Set([...fetched, ...presets, currentModel].filter(Boolean) as string[]));
  };

  const updateRoute = (key: RouteKey, patch: Partial<ModelRoute>) => {
    setRuntimeConfig((current) => {
      if (!current) return current;
      const currentRoute = current[key];
      const nextRoute = patchProviderScopedModelRoute(currentRoute, patch);
      if (key === "tts_primary" && patch.provider) {
        const provider = normalizeTtsProvider(patch.provider);
        const ttsEntry = getTtsCatalogEntry(provider);
        
        let model = "default";
        if (ttsEntry) {
          if (ttsEntry.type === "style-bert") {
            model = ttsEntry.models.find(m => m !== "default") ?? ttsEntry.models[0] ?? "default";
          } else if (ttsEntry.type === "gpt-sovits" && ttsEntry.default_or_recommended_pair) {
            model = `${ttsEntry.default_or_recommended_pair[0]} | ${ttsEntry.default_or_recommended_pair[1]}`;
          }
        } else {
          const options = modelOptionsForProvider(provider);
          model = preferredModelForProvider(provider, options);
        }
        
        nextRoute.provider = provider;
        nextRoute.model = model;
      }
      const nextConfig = { ...current, [key]: nextRoute };
      if (key !== "tts_primary" || !patch.provider) return nextConfig;
      // Provider switch: language preferences are managed per-provider via
      // tts_provider_language_preferences in SettingsTabGeneral.
      return nextConfig;
    });
  };

  useEffect(() => {
    if (!runtimeConfig || !isLocalGptRoute(runtimeConfig.tts_primary)) return;

    const provider = normalizeTtsProvider(runtimeConfig.tts_primary.provider);
    const ttsEntry = getTtsCatalogEntry(provider);
    
    let model = runtimeConfig.tts_primary.model;
    if (ttsEntry && ttsEntry.type === "gpt-sovits" && (model === "default" || !model.includes("|"))) {
      if (ttsEntry.default_or_recommended_pair) {
        model = `${ttsEntry.default_or_recommended_pair[0]} | ${ttsEntry.default_or_recommended_pair[1]}`;
      }
    } else if (!ttsEntry) {
      const options = modelOptionsForProvider(provider);
      model = preferredModelForProvider(provider, options, runtimeConfig.tts_primary.model);
    }
    
    if (model === runtimeConfig.tts_primary.model || model === "default") return;

    const migrated = {
      ...runtimeConfig,
      tts_primary: { provider, model },
    };
    setRuntimeConfig(migrated);
    void commandBus.saveRuntimeConfig(migrated).catch((err) => {
      console.error("Failed to persist explicit GPT-SoVITS weights:", err);
    });
  }, [fetchedModels, fetchedTtsModels, runtimeConfig?.tts_primary.model, runtimeConfig?.tts_primary.provider]);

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

    if (key === "reason_primary" || key === "reason_backup") {
      filtered = [...filtered, ...Object.keys(runtimeConfig.providers)];
    }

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
    const options = modelOptionsForProvider(route.provider, route.model);
    if (key === "vision_primary") return options.filter(isVisionCapableModel);
    if (key === "asr_primary") return options.filter(isAsrCapableModel);
    return options;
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

  const mergeFetchedModels = (models: Record<string, string[]> | TtsModelCatalogEntry[]) => {
    if (Array.isArray(models)) {
      setFetchedTtsModels([...models]);
    } else {
      setFetchedModels((prev) => ({ ...prev, ...models }));
    }
  };

  return {
    fetchingState,
    updateRoute,
    routeProviderOptions,
    routeModelOptions,
    handleFetchModels,
    mergeFetchedModels,
    getTtsCatalogEntry,
  };
}

const isLocalGptRoute = (route: ModelRoute) =>
  normalizeTtsProvider(route.provider).startsWith("GPT-SoVITS");
