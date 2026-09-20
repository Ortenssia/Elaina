import { useCallback, useEffect, useRef, useState } from "react";
import {
  commandBus,
  type ModelCatalogProvider,
  type ModelCatalogSnapshot,
  type ProviderDescriptor,
} from "../commandBus";
import type { RouteKey } from "../settingsTypes";
import {
  LOCAL_TTS_PROVIDERS,
  TTS_MODEL_PRESETS,
  normalizeTtsProvider,
  preferredModelForProvider,
  type ModelRoute,
  type RuntimeConfig,
  type TtsModelCatalogEntry,
} from "../tts";
import type { NoticeFn, RuntimeConfigSetter } from "./settingsControllerTypes";
import { patchProviderScopedModelRoute } from "./modelRoutePolicy";

/**
 * Offline seed lists. These are only used to give a provider *some* options
 * before its first successful `/models` refresh; the persisted backend model
 * catalog is the source of truth. Vendor lists here are deliberately small.
 */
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

const resolveModelPresets = (providerName: string): string[] => {
  const direct = MODEL_PRESETS[providerName];
  if (direct) return [...direct];
  const aliasTarget = MODEL_PRESET_ALIASES[providerName];
  if (aliasTarget && MODEL_PRESETS[aliasTarget]) {
    return [...MODEL_PRESETS[aliasTarget]];
  }
  return [];
};

// ── Capability hints ────────────────────────────────────────────────
// The backend catalog owns capability classification. These helpers only turn
// the returned capability list into ordering and a user-visible warning; they
// never hide a model from a route, so a brand new upstream model cannot become
// unreachable just because its name is unfamiliar.

export const CAPABILITY_VISION = "capability.vision_analysis";
export const CAPABILITY_ASR = "capability.speech_recognition";
export const CAPABILITY_TEXT = "capability.text_generation";

export const isVisionCapableModel = (capabilities: readonly string[]) =>
  capabilities.includes(CAPABILITY_VISION);

export const isAsrCapableModel = (capabilities: readonly string[]) =>
  capabilities.includes(CAPABILITY_ASR);

export const isTextCapableModel = (capabilities: readonly string[]) =>
  capabilities.includes(CAPABILITY_TEXT);

export const CAPABILITY_BY_ROUTE: Partial<Record<RouteKey, string>> = {
  reason_primary: CAPABILITY_TEXT,
  reason_backup: CAPABILITY_TEXT,
  vision_primary: CAPABILITY_VISION,
  asr_primary: CAPABILITY_ASR,
};

const CAPABILITY_PREDICATE_BY_ROUTE: Partial<
  Record<RouteKey, (capabilities: readonly string[]) => boolean>
> = {
  reason_primary: isTextCapableModel,
  reason_backup: isTextCapableModel,
  vision_primary: isVisionCapableModel,
  asr_primary: isAsrCapableModel,
};

const ROUTE_CAPABILITY_LABEL: Partial<Record<RouteKey, string>> = {
  reason_primary: "文本生成",
  reason_backup: "文本生成",
  vision_primary: "视觉理解",
  asr_primary: "语音听写",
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
  const [catalog, setCatalog] = useState<ModelCatalogSnapshot | null>(null);
  const [catalogLoading, setCatalogLoading] = useState(false);
  const [syncingState, setSyncingState] = useState<Record<string, boolean>>({});
  const [syncingAll, setSyncingAll] = useState(false);
  const [fetchedTtsModels, setFetchedTtsModels] = useState<TtsModelCatalogEntry[]>([]);
  const seededProvidersRef = useRef<Set<string>>(new Set());

  const getTtsCatalogEntry = useCallback((provider: string) => {
    return fetchedTtsModels.find(
      (entry) => normalizeTtsProvider(entry.provider) === normalizeTtsProvider(provider),
    );
  }, [fetchedTtsModels]);

  const catalogEntryFor = useCallback(
    (provider: string): ModelCatalogProvider | undefined => catalog?.providers?.[provider],
    [catalog],
  );

  const loadCatalog = useCallback(async () => {
    setCatalogLoading(true);
    try {
      setCatalog(await commandBus.getModelCatalog());
    } catch (err) {
      console.error("Failed to load model catalog:", err);
    } finally {
      setCatalogLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadCatalog();
  }, [loadCatalog]);

  // Seed offline presets once per provider so a fresh install still has
  // something to select before the first live refresh.
  useEffect(() => {
    if (!runtimeConfig || !catalog) return;
    const pending = Object.keys(runtimeConfig.providers).filter((name) => {
      if (seededProvidersRef.current.has(name)) return false;
      if (catalog.providers?.[name]?.models?.length) return false;
      return resolveModelPresets(name).length > 0;
    });
    if (pending.length === 0) return;
    pending.forEach((name) => seededProvidersRef.current.add(name));
    void (async () => {
      try {
        for (const name of pending) {
          await commandBus.seedProviderPresets(name, resolveModelPresets(name));
        }
        await loadCatalog();
      } catch (err) {
        console.error("Failed to seed model presets:", err);
      }
    })();
  }, [runtimeConfig, catalog, loadCatalog]);

  const modelOptionsForProvider = (provider: string, currentModel?: string) => {
    const ttsEntry = getTtsCatalogEntry(provider);
    if (ttsEntry) {
      if (ttsEntry.type === "style-bert") {
        return Array.from(new Set([...ttsEntry.models, currentModel].filter(Boolean) as string[]));
      }
      if (ttsEntry.type === "gpt-sovits") {
        return [currentModel].filter(Boolean) as string[];
      }
    }
    const catalogModels = (catalog?.providers?.[provider]?.models ?? []).map((model) => model.id);
    const presets = resolveModelPresets(provider);
    return Array.from(
      new Set([...catalogModels, ...presets, currentModel].filter(Boolean) as string[]),
    );
  };

  /**
   * Per-model capability warnings for a route. A model that looks unsupported
   * stays selectable and is annotated instead of being removed, so a brand new
   * upstream model can never be silently unreachable.
   */
  const routeModelWarnings = (key: RouteKey): Record<string, string> => {
    const required = CAPABILITY_BY_ROUTE[key];
    const predicate = CAPABILITY_PREDICATE_BY_ROUTE[key];
    if (!required || !predicate || !runtimeConfig) return {};
    const provider = runtimeConfig[key]?.provider;
    const entry = provider ? catalogEntryFor(provider) : undefined;
    if (!entry) return {};
    const label = ROUTE_CAPABILITY_LABEL[key] ?? "该能力";
    const warnings: Record<string, string> = {};
    for (const model of entry.models) {
      if (model.confidence === "declared") continue;
      if (!predicate(model.capabilities)) {
        warnings[model.id] = `可能不支持${label}`;
      }
    }
    return warnings;
  };

  const routeCapabilityMatches = (key: RouteKey, provider: string, modelId: string): boolean => {
    const required = CAPABILITY_BY_ROUTE[key];
    const predicate = CAPABILITY_PREDICATE_BY_ROUTE[key];
    if (!required || !predicate) return true;
    const entry = catalogEntryFor(provider);
    if (!entry) return true;
    const model = entry.models.find((candidate) => candidate.id === modelId);
    if (!model) return true;
    return predicate(model.capabilities);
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
  }, [fetchedTtsModels, catalog, runtimeConfig?.tts_primary.model, runtimeConfig?.tts_primary.provider]);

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
    if (!CAPABILITY_BY_ROUTE[key]) return options;
    // Capability-matching models are listed first for the vision/ASR routes.
    // Everything else stays selectable and is annotated by routeModelWarnings
    // instead of being filtered out.
    const matching = options.filter((model) =>
      routeCapabilityMatches(key, route.provider, model),
    );
    const remaining = options.filter((model) => !matching.includes(model));
    return [...matching, ...remaining];
  };

  const syncProvider = useCallback(async (provider: string) => {
    if (!provider) return;
    setSyncingState((prev) => ({ ...prev, [provider]: true }));
    try {
      const entry = await commandBus.refreshProviderModels(provider);
      setCatalog((prev) => {
        if (!prev) return prev;
        return { ...prev, providers: { ...prev.providers, [provider]: entry } };
      });
      if (entry.status === "ok") {
        showSystemNotice(`已同步 ${provider} 的模型列表（${entry.models.length} 个模型）。`, 3000);
      } else {
        showSystemNotice(
          `${provider} 同步失败，仍保留上次的 ${entry.models.length} 个模型：${entry.last_error ?? "未知原因"}`,
          5000,
        );
      }
    } catch (err) {
      console.error(`Failed to refresh models for provider ${provider}:`, err);
      showSystemNotice(`同步 ${provider} 模型失败: ${err}`, 5000);
    } finally {
      setSyncingState((prev) => ({ ...prev, [provider]: false }));
    }
  }, [showSystemNotice]);

  const syncAllProviders = useCallback(async () => {
    const providers = Object.keys(runtimeConfig?.providers ?? {});
    if (providers.length === 0) return;
    setSyncingAll(true);
    setSyncingState(Object.fromEntries(providers.map((name) => [name, true])));
    try {
      const snapshot = await commandBus.refreshAllProviderModels();
      setCatalog({ version: snapshot.version, providers: snapshot.providers });
      const failed = (snapshot.refreshed ?? []).filter((entry) => entry.status !== "ok").length;
      showSystemNotice(
        failed === 0
          ? `已同步 ${providers.length} 个提供商的模型列表。`
          : `模型同步完成，其中 ${failed} 个提供商失败并保留上次结果。`,
        failed === 0 ? 3000 : 5000,
      );
    } catch (err) {
      console.error("Failed to refresh all provider models:", err);
      showSystemNotice(`同步全部模型失败: ${err}`, 5000);
    } finally {
      setSyncingAll(false);
      setSyncingState({});
    }
  }, [runtimeConfig, showSystemNotice]);

  const commitManualModel = useCallback(async (provider: string, model: string) => {
    const trimmed = model.trim();
    if (!provider || !trimmed) return;
    try {
      const entry = await commandBus.upsertManualModel(provider, trimmed);
      setCatalog((prev) => {
        if (!prev) return prev;
        return { ...prev, providers: { ...prev.providers, [provider]: entry } };
      });
    } catch (err) {
      console.error("Failed to record manual model:", err);
      showSystemNotice(`记录手动模型失败: ${err}`, 5000);
    }
  }, [showSystemNotice]);

  const mergeTtsCatalog = useCallback((entries: TtsModelCatalogEntry[]) => {
    setFetchedTtsModels([...entries]);
  }, []);

  return {
    catalog,
    catalogLoading,
    syncingState,
    syncingAll,
    loadCatalog,
    catalogEntryFor,
    syncProvider,
    syncAllProviders,
    commitManualModel,
    mergeTtsCatalog,
    updateRoute,
    routeProviderOptions,
    routeModelOptions,
    routeModelWarnings,
    getTtsCatalogEntry,
  };
}

const isLocalGptRoute = (route: ModelRoute) =>
  normalizeTtsProvider(route.provider).startsWith("GPT-SoVITS");
