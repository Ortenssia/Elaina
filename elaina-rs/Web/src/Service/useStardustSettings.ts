import { useCallback, useEffect, useRef, useState } from "react";
import { commandBus, type ModelCatalogSnapshot } from "./commandBus";
import { normalizeStardustConfig, type ProviderConfig, type StardustConfig } from "./tts";
import { connectionKey, matchingCatalog, modelCatalogSourceId } from "./settings/modelCatalogState";
import type { ModelChoiceGroup } from "./settings/modelRoutePolicy";
import { stardustBackupConfigError } from "./stardustBackupTypes";
import { quickAskConfigError } from "./quickAskTypes";

const copy = <T,>(value: T): T => structuredClone(value);
const hasProvider = (providers: Record<string, ProviderConfig>, id: string) => Object.prototype.hasOwnProperty.call(providers, id);
const newProvider = (): ProviderConfig => ({
  api_type: "openai_chat", base_url: "", api_key: "", timeout_seconds: 60,
  max_tokens: 4096, temperature: 0.7,
});

export function useStardustSettings(onBusyChange?: (busy: boolean) => void) {
  const [draft, setDraft] = useState<StardustConfig | null>(null);
  const [providers, setProviders] = useState<Record<string, ProviderConfig>>({});
  const [providerId, setProviderId] = useState("");
  const [providerDraft, setProviderDraft] = useState<ProviderConfig | null>(null);
  const [newProviderId, setNewProviderId] = useState("");
  const [catalog, setCatalog] = useState<ModelCatalogSnapshot | null>(null);
  const [identity, setIdentity] = useState<Record<string, { key: string; id: string }>>({});
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [catalogBusy, setCatalogBusy] = useState(false);
  const [message, setMessage] = useState("");
  const authoritativeStardust = useRef<StardustConfig | null>(null);
  const selectedRef = useRef({ id: providerId, draft: providerDraft });
  const alive = useRef(true);
  const writeLock = useRef(false);
  const loadingRef = useRef(true);
  const readRevision = useRef(0);
  const catalogRevision = useRef(0);
  selectedRef.current = { id: providerId, draft: providerDraft };

  const reload = useCallback(async () => {
    if (writeLock.current) return;
    const revision = ++readRevision.current;
    loadingRef.current = true;
    setLoading(true);
    setMessage("");
    try {
      const config = await commandBus.getRuntimeConfig();
      if (!alive.current || revision !== readRevision.current) return;
      authoritativeStardust.current = copy(config.stardust);
      setDraft(normalizeStardustConfig(copy(config.stardust)));
      setProviders(copy(config.providers));
      const selected = hasProvider(config.providers, selectedRef.current.id)
        ? selectedRef.current.id : Object.keys(config.providers)[0] ?? "";
      setProviderId(selected);
      setProviderDraft(selected ? copy(config.providers[selected]) : null);
      setMessage("已读取平台配置。");
    } catch (error) {
      if (alive.current && revision === readRevision.current) setMessage(`平台设置读取失败：${String(error)}`);
    } finally {
      if (alive.current && revision === readRevision.current) {
        loadingRef.current = false;
        setLoading(false);
      }
    }
  }, []);

  useEffect(() => {
    alive.current = true;
    void reload();
    const catalogLoadRevision = ++catalogRevision.current;
    void commandBus.getModelCatalog().then((snapshot) => {
      if (alive.current && catalogLoadRevision === catalogRevision.current) setCatalog(snapshot);
    }).catch((error) => {
      if (alive.current && catalogLoadRevision === catalogRevision.current) setMessage(`模型目录读取失败：${String(error)}`);
    });
    return () => { alive.current = false; ++readRevision.current; ++catalogRevision.current; onBusyChange?.(false); };
  }, [reload, onBusyChange]);

  // Endpoint, key and API type are part of catalog identity. A changed connection
  // cannot offer models returned by its previous endpoint or credentials.
  const effectiveProviders = providerId && providerDraft
    ? { ...providers, [providerId]: providerDraft } : providers;
  const identityKey = JSON.stringify(Object.entries(effectiveProviders).map(([id, config]) => [id, connectionKey(config)]));
  useEffect(() => {
    let active = true;
    void Promise.all(Object.entries(effectiveProviders).map(async ([id, config]) =>
      [id, { key: connectionKey(config), id: await modelCatalogSourceId(config) }] as const,
    )).then((entries) => { if (active) setIdentity(Object.fromEntries(entries)); })
      .catch((error) => active && setMessage(`模型目录来源校验失败：${String(error)}`));
    return () => { active = false; };
    // The serialized connection keys represent exactly the identity inputs.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [identityKey]);

  const groups: ModelChoiceGroup[] = Object.keys(providers).map((id) => ({
    provider: id,
    models: (matchingCatalog(catalog?.providers[id], effectiveProviders[id], identity[id])?.models ?? []).map((model) => ({
      id: model.id,
      warning: model.capabilities.includes("capability.text_generation") ? undefined : "可能不支持文本生成",
    })),
  }));
  const selectedCatalog = providerDraft
    ? matchingCatalog(catalog?.providers[providerId], providerDraft, identity[providerId]) : undefined;

  const selectProvider = (id: string) => {
    if (writeLock.current) return;
    ++catalogRevision.current;
    setCatalogBusy(false);
    setProviderId(id);
    setProviderDraft(providers[id] ? copy(providers[id]) : null);
    setMessage("");
  };
  const createProvider = () => {
    if (writeLock.current) return;
    const id = newProviderId.trim();
    if (!id || hasProvider(providers, id)) {
      setMessage(id ? "连接标识已存在，请选择该连接。" : "请填写新的连接标识。");
      return;
    }
    ++catalogRevision.current;
    setCatalogBusy(false);
    setProviderId(id);
    setProviderDraft(newProvider());
    setNewProviderId("");
    setMessage("新连接尚未保存，请填写接口地址和凭据。");
  };
  const updateProvider = (patch: Partial<ProviderConfig>) => {
    setProviderDraft((current) => current ? { ...current, ...patch } : current);
  };
  const update = (patch: Partial<StardustConfig>) => {
    setDraft((current) => current ? { ...current, ...patch } : current);
  };
  const updateDirector = (patch: Partial<StardustConfig["director"]>) => {
    setDraft((current) => current ? { ...current, director: { ...current.director, ...patch } } : current);
  };

  const saveProvider = async () => {
    if (writeLock.current || loadingRef.current || !providerDraft || !providerId) return;
    writeLock.current = true;
    onBusyChange?.(true);
    setSaving(true);
    setMessage("");
    try {
      const result = await commandBus.upsertProviderConfig(
        providerId, copy(providerDraft), copy(hasProvider(providers, providerId) ? providers[providerId] : null),
      );
      if (!alive.current) return;
      setProviders(copy(result.providers));
      setProviderDraft(copy(result.providers[providerId]));
      setMessage("共享连接已保存；使用此连接的工作区将在下一次请求时读取新配置。");
    } catch (error) {
      if (alive.current) setMessage(`连接保存失败：${String(error)}。草稿已保留；若其他窗口更新了连接，请重新读取后编辑。`);
    } finally {
      writeLock.current = false;
      onBusyChange?.(false);
      if (alive.current) setSaving(false);
    }
  };

  const saveDefaults = async () => {
    if (writeLock.current || loadingRef.current || !draft || !authoritativeStardust.current) return;
    const backupError = stardustBackupConfigError(draft.workbench.backup) || quickAskConfigError(draft.workbench.quickAsk);
    if (backupError) { setMessage(backupError); return; }
    writeLock.current = true;
    onBusyChange?.(true);
    setSaving(true);
    setMessage("");
    let written = false;
    try {
      await commandBus.saveStardustConfig(copy(draft), copy(authoritativeStardust.current));
      written = true;
      const latest = await commandBus.getRuntimeConfig();
      if (!alive.current) return;
      authoritativeStardust.current = copy(latest.stardust);
      setDraft(normalizeStardustConfig(copy(latest.stardust)));
      setMessage("Stardust 默认设置已保存；下一次请求生效。");
    } catch (error) {
      if (alive.current) setMessage(written
        ? `设置已写入，但读取保存结果失败：${String(error)}。请重新读取配置。`
        : `默认设置保存失败：${String(error)}。草稿已保留；若篇章设置已改变，请重新读取后编辑。`);
    } finally {
      writeLock.current = false;
      onBusyChange?.(false);
      if (alive.current) setSaving(false);
    }
  };

  const requestCatalog = async (manualModel?: string) => {
    if (catalogBusy || !providerId || !providerDraft) return;
    const model = manualModel?.trim();
    if (manualModel !== undefined && !model) return;
    const revision = ++catalogRevision.current;
    const id = providerId;
    const config = copy(providerDraft);
    const key = connectionKey(config);
    setCatalogBusy(true);
    setMessage("");
    const isCurrent = () => alive.current && revision === catalogRevision.current
      && selectedRef.current.id === id && connectionKey(selectedRef.current.draft ?? undefined) === key;
    try {
      const entry = model
        ? await commandBus.upsertManualModel(id, model, config)
        : await commandBus.refreshProviderModels(id, config);
      if (!isCurrent()) return;
      setCatalog((current) => ({ version: current?.version ?? 1, providers: { ...current?.providers, [id]: entry } }));
      setMessage(model ? `已登记模型 ${model}。连接与默认模型需分别保存。`
        : entry.status === "ok" ? `已读取此接口的 ${entry.models.length} 个模型。`
          : `模型读取失败：${entry.last_error ?? "未知原因"}`);
    } catch (error) {
      if (isCurrent()) setMessage(`模型目录更新失败：${String(error)}。连接草稿已保留。`);
    } finally {
      if (alive.current && revision === catalogRevision.current) setCatalogBusy(false);
    }
  };

  return {
    draft, providers, providerId, providerDraft, newProviderId, setNewProviderId,
    loading, saving, catalogBusy, message, groups, selectedCatalog,
    reload, selectProvider, createProvider, updateProvider, update, updateDirector,
    saveProvider, saveDefaults, requestCatalog,
  };
}
