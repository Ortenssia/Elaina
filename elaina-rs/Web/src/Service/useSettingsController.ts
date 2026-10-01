import { useEffect, useRef, useState } from "react";
import { createSettingsReadRegistry, refreshSettingsSlices } from "./settings/refreshSettingsSlices";
import {
  commandBus,
  type CapabilityDescriptor,
  type PlatformSupportSnapshot,
  type ProviderDescriptor,
} from "./commandBus";
import type { SettingsTab } from "./settingsTypes";
import { normalizeRuntimeConfig, type TtsProviderMatrixEntry } from "./tts";
import { useAppearanceSettings } from "./settings/appearanceSettings";
import { useCodingAgentSettings } from "./settings/codingAgentSettings";
import { useLumosSettings } from "./settings/lumosSettings";
import { useSettingsAutosave } from "./settings/useSettingsAutosave";
import { useMemorySettings } from "./settings/memorySettings";
import { useModelSettings, MODEL_PRESETS } from "./settings/modelSettings";
import { useProviderSettings } from "./settings/providerSettings";
import { useSecuritySettings } from "./settings/securitySettings";
import { useSystemSettings } from "./settings/systemSettings";
import type { UseSettingsControllerParams } from "./settings/settingsControllerTypes";
import { useTtsServiceSettings } from "./settings/ttsServiceSettings";

export { MODEL_PRESETS };

export const useSettingsController = ({
  runtime,
  showSettings,
  setMascotMood,
  showSystemNotice,
  confirmAction,
}: UseSettingsControllerParams) => {
  const {
    setCharacterState,
    setRuntimeConfig,
    setSkins,
    setCurrentSkinPath,
    setSelectedSkinPath,
    setMemoryCounts,
    setLoreEntries,
    setTtsServices,
    setTtsServiceBusy,
  } = runtime;
  const { runtimeConfig, selectedSkinPath } = runtime.snapshot;

  const [settingsTab, setSettingsTab] = useState<SettingsTab>("models");
  const [registeredProviders, setRegisteredProviders] = useState<ProviderDescriptor[]>([]);
  const [registeredCapabilities, setRegisteredCapabilities] = useState<CapabilityDescriptor[]>([]);
  const [platformCompatibility, setPlatformCompatibility] = useState<PlatformSupportSnapshot | null>(null);
  const [ttsProviderMatrix, setTtsProviderMatrix] = useState<TtsProviderMatrixEntry[]>([]);
  const settingsReads = useRef(createSettingsReadRegistry()).current;
  const refreshNoticeRevision = useRef(0);
  const loadedSettingsSlicesRef = useRef<Record<string, boolean>>({});

  const autoSave = useSettingsAutosave(runtimeConfig, showSettings);

  // ── Domain hooks ──────────────────────────────────────────────────

  const models = useModelSettings({
    runtimeConfig,
    registeredProviders,
    setRuntimeConfig,
    showSystemNotice,
  });

  const providers = useProviderSettings({
    runtimeConfig,
    setRuntimeConfig,
    showSystemNotice,
    onCatalogChanged: models.loadCatalog,
    persistProvider: autoSave.flush,
    confirmAction,
  });

  const tts = useTtsServiceSettings({
    runtimeConfig,
    setRuntimeConfig,
    setTtsServices,
    setTtsServiceBusy,
    showSystemNotice,
  });

  const memory = useMemorySettings({
    setRuntimeConfig,
    setCharacterState,
    setLoreEntries,
    setMemoryCounts,
    setMascotMood,
    showSystemNotice,
    confirmAction,
  });

  const security = useSecuritySettings({
    setMemoryCounts,
    showSystemNotice,
  });

  const appearance = useAppearanceSettings({
    selectedSkinPath,
    runtimeConfig,
    setCharacterState,
    setRuntimeConfig,
    setCurrentSkinPath,
    setSelectedSkinPath,
    setSkins,
    setMascotMood,
    showSystemNotice,
  });

  const codingAgent = useCodingAgentSettings({
    platformCompatibility,
    showSystemNotice,
    confirmAction,
  });

  const system = useSystemSettings({
    showSystemNotice,
  });

  const lumos = useLumosSettings({
    setRuntimeConfig,
    showSystemNotice,
  });

  // ── Cross-domain refresh orchestration ────────────────────────────

  const refreshSchedulerCrossDomain = async () => refreshSettingsSlices([
    { name: "记忆档案", refresh: () => settingsReads.read("记忆档案", () => commandBus.getMemoryProfile(), memory.setMemoryProfile) },
    { name: "安全审计", refresh: () => settingsReads.read("安全审计", () => commandBus.getSecurityAuditLog(), security.setSecurityAuditLog) },
    { name: "安全授权", refresh: () => settingsReads.read("安全授权", () => commandBus.getSecurityGrants(), security.setSecurityGrants) },
    { name: "记忆统计", refresh: () => settingsReads.read("记忆统计", commandBus.getMemoryInfo, (data) => setMemoryCounts(data.counts)) },
    { name: "Coding Agents", refresh: codingAgent.loadCodingAgentSessions },
  ]);

  const refreshAll = async () => {
    const noticeRevision = ++refreshNoticeRevision.current;
    const [ownerFailures, sharedFailures] = await Promise.all([
      refreshSettingsSlices([
        { name: "系统", refresh: system.refreshSystem },
        { name: "Lumos", refresh: lumos.load },
        { name: "语音服务", refresh: () => settingsReads.read("语音服务", () => commandBus.getTtsServiceStatus(), setTtsServices) },
        { name: "平台支持", refresh: () => settingsReads.read("平台支持", () => commandBus.getPlatformCompatibility(), setPlatformCompatibility) },
      ]),
      refreshSchedulerCrossDomain(),
    ]);
    const failures = [...ownerFailures, ...sharedFailures];
    if (noticeRevision !== refreshNoticeRevision.current) return;
    showSystemNotice(failures.length
      ? `已刷新可用状态；读取失败：${failures.join("；")}`
      : "OS 控制台状态已刷新。", failures.length ? 5000 : 2500);
  };

  // ── Cross-domain actions ──────────────────────────────────────────

  const handleForceLifeTick = async () => {
    const approved = await confirmAction("强制触发一次 Lumos 状态演化与事件处理？", { confirmLabel: "强制 Tick" });
    if (!approved) return;
    try {
      const updated = await commandBus.forceLifeTick();
      lumos.setEnvironmentState(updated);
      await system.refreshSystem();
      await refreshSchedulerCrossDomain();
      showSystemNotice("已强制触发 Lumos 状态演化与事件处理。", 3000);
    } catch (err) {
      showSystemNotice(`强制 Lumos tick 失败: ${err}`, 5000);
    }
  };

  const handleResetLifeState = async () => {
    const approved = await confirmAction("确定将 Lumos 状态重置为出厂设定？所有生命状态数据将被清除。", { confirmLabel: "重置", danger: true });
    if (!approved) return;
    try {
      const res = await commandBus.resetLifeState();
      if (res.success) {
        await system.refreshSystem();
        await refreshSchedulerCrossDomain();
        showSystemNotice("已将 Lumos 状态重置为出厂设定。", 3000);
      }
    } catch (err) {
      showSystemNotice(`重置 Lumos 失败: ${err}`, 5000);
    }
  };

  // ── Effects ───────────────────────────────────────────────────────

  useEffect(() => {
    const hash = window.location.hash.replace(/^#/, "");
    const windowTarget = hash || new URLSearchParams(window.location.search).get("window") || "main";
    if (!showSettings && windowTarget !== "settings") return;

    const fetchSettingsData = async () => {
      const failures = await refreshSettingsSlices([
        { name: "设置", refresh: () => settingsReads.read("设置", commandBus.getRuntimeConfig, (data) => setRuntimeConfig(normalizeRuntimeConfig(data))) },
        { name: "衣装", refresh: () => settingsReads.read("衣装", commandBus.getSkins, (skins) => {
          setSkins(skins.skins);
          setCurrentSkinPath(skins.current_skin);
          setSelectedSkinPath(skins.current_skin);
        }) },
        { name: "记忆统计", refresh: () => settingsReads.read("记忆统计", commandBus.getMemoryInfo, (data) => setMemoryCounts(data.counts)) },
        { name: "语音服务", refresh: () => settingsReads.read("语音服务", () => commandBus.getTtsServiceStatus(), setTtsServices) },
        { name: "提供方", refresh: () => settingsReads.read("提供方", () => commandBus.getRegisteredProviders(), setRegisteredProviders) },
        { name: "能力目录", refresh: () => settingsReads.read("能力目录", () => commandBus.getRegisteredCapabilities(), setRegisteredCapabilities) },
        { name: "角色", refresh: () => settingsReads.read("角色", commandBus.listCharacters, (characters) => {
          appearance.setCharacters(characters.characters);
          appearance.setActiveCharacterId(characters.active_character_id);
        }) },
        { name: "语音提供方", refresh: () => settingsReads.read("语音提供方", () => commandBus.getTtsProviderMatrix(), setTtsProviderMatrix) },
      ]);
      if (failures.length) showSystemNotice(`部分设置读取失败：${failures.join("；")}`, 5000);
      void commandBus.getTtsModels()
        .then((data) => models.mergeTtsCatalog(data))
        .catch((err) => console.error("Failed to fetch local TTS models:", err));
    };

    fetchSettingsData();
  }, [showSettings]);

  useEffect(() => {
    if (!showSettings && window.location.hash.replace(/^#/, "") !== "settings") return;

    const loadSystemSlice = async () => {
      if (loadedSettingsSlicesRef.current.system) return;
      loadedSettingsSlicesRef.current.system = true;
      try {
        await refreshAll();
      } catch (err) {
        console.error("Failed to lazy-load system console:", err);
      }
    };
    const loadLumosSlice = async () => {
      if (loadedSettingsSlicesRef.current.lumos) return;
      loadedSettingsSlicesRef.current.lumos = true;
      try {
        await lumos.load();
      } catch (err) {
        console.error("Failed to lazy-load lumos:", err);
      }
    };
    const loadMemorySlice = async () => {
      if (loadedSettingsSlicesRef.current.memory) return;
      loadedSettingsSlicesRef.current.memory = true;
      try {
        await memory.loadMemorySlice();
      } catch (err) {
        console.error("Failed to lazy-load memory settings:", err);
      }
    };
    const loadSecuritySlice = async () => {
      if (loadedSettingsSlicesRef.current.security) return;
      loadedSettingsSlicesRef.current.security = true;
      try {
        await security.refreshSecurityAuditLog();
      } catch (err) {
        console.error("Failed to lazy-load security settings:", err);
      }
    };

    if (settingsTab === "system") void loadSystemSlice();
    if (settingsTab === "life") void loadLumosSlice();
    if (settingsTab === "memory") void loadMemorySlice();
    if (settingsTab === "security" || settingsTab === "extensions") void loadSecuritySlice();
  }, [showSettings, settingsTab]);

  // ── Return section objects ────────────────────────────────────────

  return {
    // Section objects
    models,
    providers,
    tts,
    memory,
    security,
    appearance,
    codingAgent,
    system,
    lumos,

    // Controller-level orchestration
    refreshAll,
    refreshSchedulerCrossDomain,
    autoSave,
    handleForceLifeTick,
    handleResetLifeState,

    // Controller-owned state
    settingsTab,
    setSettingsTab,
    registeredProviders,
    registeredCapabilities,
    platformCompatibility,
    ttsProviderMatrix,
  };
};
