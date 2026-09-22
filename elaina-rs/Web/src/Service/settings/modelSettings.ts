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
import { patchProviderScopedModelRoute, type ModelChoiceGroup } from "./modelRoutePolicy";
import { connectionKey, matchingCatalog, modelCatalogSourceId } from "./modelCatalogState";

// Cloud inventories come only from the selected endpoint. Local TTS keeps its
// provider-specific presets because it has a separate discovery contract.
export const MODEL_PRESETS = TTS_MODEL_PRESETS;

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
  const configRef = useRef(runtimeConfig);
  configRef.current = runtimeConfig;
  const mutationRef = useRef(0);
  const catalogLoadRef = useRef(0);
  const requestsRef = useRef<Record<string, number>>({});
  const [identities, setIdentities] = useState<Record<string, { key: string; id: string }>>({});
  useEffect(() => {
    let cancelled = false;
    void Promise.all(Object.entries(runtimeConfig?.providers ?? {}).map(async ([name, config]) =>
      [name, { key: connectionKey(config), id: await modelCatalogSourceId(config) }] as const,
    )).then((entries) => { if (!cancelled) setIdentities(Object.fromEntries(entries)); })
      .catch((error) => showSystemNotice(`模型目录来源校验失败：${error}`, 5000));
    return () => { cancelled = true; };
  }, [runtimeConfig?.providers, showSystemNotice]);

  const getTtsCatalogEntry = useCallback((provider: string) => {
    return fetchedTtsModels.find(
      (entry) => normalizeTtsProvider(entry.provider) === normalizeTtsProvider(provider),
    );
  }, [fetchedTtsModels]);

  const catalogEntryFor = useCallback(
    (provider: string): ModelCatalogProvider | undefined => matchingCatalog(
      catalog?.providers?.[provider], runtimeConfig?.providers[provider], identities[provider],
    ),
    [catalog, runtimeConfig?.providers, identities],
  );

  const loadCatalog = useCallback(async () => {
    setCatalogLoading(true);
    const revision = mutationRef.current;
    const loadId = ++catalogLoadRef.current;
    try {
      const snapshot = await commandBus.getModelCatalog();
      if (revision === mutationRef.current && loadId === catalogLoadRef.current) setCatalog(snapshot);
    } catch (err) {
      console.error("Failed to load model catalog:", err);
      showSystemNotice(`读取模型目录失败：${err}`, 5000);
    } finally {
      if (loadId === catalogLoadRef.current) setCatalogLoading(false);
    }
  }, [showSystemNotice]);

  useEffect(() => {
    void loadCatalog();
  }, [loadCatalog]);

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
    if (LOCAL_TTS_PROVIDERS.includes(normalizeTtsProvider(provider))) {
      return Array.from(new Set([...(TTS_MODEL_PRESETS[provider] ?? []), currentModel].filter(Boolean) as string[]));
    }
    return (catalogEntryFor(provider)?.models ?? []).map((model) => model.id);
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
    if (!entry) return runtimeConfig[key].model
      ? { [runtimeConfig[key].model]: "尚未验证当前接口的模型列表，请刷新后确认模型" } : {};
    const label = ROUTE_CAPABILITY_LABEL[key] ?? "该能力";
    const warnings: Record<string, string> = {};
    for (const model of entry.models) {
      if (!predicate(model.capabilities)) {
        warnings[model.id] = `可能不支持${label}`;
      }
    }
    const selected = runtimeConfig[key].model;
    if (selected && !entry.models.some((model) => model.id === selected)) {
      warnings[selected] = "当前接口未返回此模型，请重新选择或确认手动模型 ID";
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
      if (key === "tts_primary" && patch.provider && patch.model === undefined) {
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
    } else {
      // Editable providers are authoritative; boot-time descriptors may describe
      // the previous connection and must not hide a newly configured endpoint.
      filtered = Object.keys(runtimeConfig.providers);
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

  const routeModelGroups = (key: RouteKey): ModelChoiceGroup[] => routeProviderOptions(key).map((provider) => {
    if (key === "tts_primary") {
      const entry = getTtsCatalogEntry(provider);
      const pair = entry?.type === "gpt-sovits" ? entry.default_or_recommended_pair : undefined;
      const current = runtimeConfig?.tts_primary;
      const options = pair ? [`${pair[0]} | ${pair[1]}`] : modelOptionsForProvider(provider);
      if (current?.provider === provider && current.model) options.push(current.model);
      return { provider, models: [...new Set(options)].map((id) => ({ id })) };
    }
    const predicate = CAPABILITY_PREDICATE_BY_ROUTE[key];
    const models = (catalogEntryFor(provider)?.models ?? []).map((model) => ({
      id: model.id,
      warning: predicate && !predicate(model.capabilities) ? `可能不支持${ROUTE_CAPABILITY_LABEL[key]}` : undefined,
    }));
    models.sort((a, b) => Number(Boolean(a.warning)) - Number(Boolean(b.warning)));
    return { provider, models };
  });

  const syncProvider = useCallback(async (provider: string) => {
    const config = configRef.current?.providers[provider];
    if (!config) return;
    const key = connectionKey(config);
    const revision = ++mutationRef.current;
    requestsRef.current[provider] = revision;
    const isCurrent = () => requestsRef.current[provider] === revision
      && connectionKey(configRef.current?.providers[provider]) === key;
    setSyncingState((prev) => ({ ...prev, [provider]: true }));
    try {
      const entry = await commandBus.refreshProviderModels(provider, { ...config });
      if (!isCurrent()) return;
      ++mutationRef.current;
      setCatalog((prev) => ({ version: prev?.version ?? 1, providers: { ...prev?.providers, [provider]: entry } }));
      showSystemNotice(entry.status === "ok"
        ? `已从当前接口刷新 ${provider} 的 ${entry.models.length} 个模型。连接改动请保存后重启应用。`
        : `${provider} 刷新失败：${entry.last_error ?? "未知原因"}${entry.models.length ? `（保留同一接口的 ${entry.models.length} 个模型）` : ""}`,
        entry.status === "ok" ? 3500 : 6000);
    } catch (err) {
      if (!isCurrent()) return;
      ++mutationRef.current;
      setCatalog((prev) => ({ version: prev?.version ?? 1, providers: { ...prev?.providers, [provider]: {
        host: "", endpoint: config.base_url.trim().replace(/\/+$/, ""),
        source_id: identities[provider]?.id, status: "error", models: [], last_error: String(err),
      } } }));
      showSystemNotice(`刷新 ${provider} 模型失败: ${err}`, 5000);
    } finally {
      if (requestsRef.current[provider] === revision) {
        setSyncingState((prev) => ({ ...prev, [provider]: false }));
      }
    }
  }, [identities, showSystemNotice]);

  const syncAllProviders = useCallback(async () => {
    if (syncingAll) return;
    const providers = Object.keys(configRef.current?.providers ?? {});
    setSyncingAll(true);
    try {
      // Use the same draft-aware, race-safe path as an individual refresh.
      for (let index = 0; index < providers.length; index += 3) {
        await Promise.all(providers.slice(index, index + 3).map(syncProvider));
      }
    } finally { setSyncingAll(false); }
  }, [syncProvider, syncingAll]);

  const commitManualModel = useCallback(async (provider: string, model: string) => {
    const config = configRef.current?.providers[provider];
    const trimmed = model.trim();
    if (!config || !trimmed) return;
    const key = connectionKey(config);
    ++mutationRef.current;
    try {
      const entry = await commandBus.upsertManualModel(provider, trimmed, { ...config });
      if (connectionKey(configRef.current?.providers[provider]) !== key) return;
      ++mutationRef.current;
      setCatalog((prev) => ({ version: prev?.version ?? 1, providers: { ...prev?.providers, [provider]: entry } }));
      showSystemNotice(`已添加 ${provider} 的模型 ${trimmed}，可在模型下拉列表中选择。`, 4000);
    } catch (err) {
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
    routeModelGroups,
    routeModelWarnings,
    getTtsCatalogEntry,
  };
}

const isLocalGptRoute = (route: ModelRoute) =>
  normalizeTtsProvider(route.provider).startsWith("GPT-SoVITS");
