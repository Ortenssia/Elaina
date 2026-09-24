import { useEffect, useRef, useState } from "react";
import {
  commandBus,
  type CapabilityDescriptor,
  type PlatformSupportSnapshot,
  type ProviderDescriptor,
} from "./commandBus";
import type { SettingsTab } from "./settingsTypes";
import { mergeMainSettingsDraft, normalizeRuntimeConfig, type TtsProviderMatrixEntry } from "./tts";
import { useAppearanceSettings } from "./settings/appearanceSettings";
import { useCodingAgentSettings } from "./settings/codingAgentSettings";
import { useLumosSettings } from "./settings/lumosSettings";
import { budgetErrors } from "./settings/budgetSettings";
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
  const loadedSettingsSlicesRef = useRef<Record<string, boolean>>({});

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

  const refreshAll = async () => {
    try {
      const [
        , // system (refreshSystem returns void)
        , // lumos (load returns void)
        memoryProfileData,
        services,
        auditData,
        grantData,
        memoryData,
        codingAgentData,
        platformData,
      ] = await Promise.all([
        system.refreshSystem(),
        lumos.load(),
        commandBus.getMemoryProfile(),
        commandBus.getTtsServiceStatus(),
        commandBus.getSecurityAuditLog(),
        commandBus.getSecurityGrants(),
        commandBus.getMemoryInfo(),
        commandBus.readCodingAgentSessions({ limit: 20, includeArchived: true }),
        commandBus.getPlatformCompatibility(),
      ]);
      memory.setMemoryProfile(memoryProfileData);
      setTtsServices(services);
      security.setSecurityAuditLog(auditData);
      security.setSecurityGrants(grantData);
      setMemoryCounts(memoryData.counts);
      codingAgent.setCodingAgentSessions(codingAgentData);
      setPlatformCompatibility(platformData);
      showSystemNotice("OS 控制台状态已刷新。", 2500);
    } catch (err) {
      showSystemNotice(`OS 控制台刷新失败: ${err}`, 5000);
    }
  };

  const refreshSchedulerCrossDomain = async () => {
    const [
      memoryProfileData,
      auditData,
      grantData,
      memoryData,
      codingAgentData,
    ] = await Promise.all([
      commandBus.getMemoryProfile(),
      commandBus.getSecurityAuditLog(),
      commandBus.getSecurityGrants(),
      commandBus.getMemoryInfo(),
      commandBus.readCodingAgentSessions({ limit: 20, includeArchived: true }),
    ]);
    memory.setMemoryProfile(memoryProfileData);
    security.setSecurityAuditLog(auditData);
    security.setSecurityGrants(grantData);
    setMemoryCounts(memoryData.counts);
    codingAgent.setCodingAgentSessions(codingAgentData);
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

  // ── Save orchestration ────────────────────────────────────────────

  const saveRuntimeConfig = async () => {
    if (!runtimeConfig) return;
    const errors = budgetErrors(runtimeConfig);
    if (errors.length) {
      setSettingsTab("preferences");
      showSystemNotice(`预算设置未保存：${errors[0]}`, 5000);
      return;
    }
    let wardrobeCommitted = false;
    try {
      let config = normalizeRuntimeConfig(runtimeConfig);
      if (appearance.hasWardrobePreview) {
        const committedSkin = await appearance.commitWardrobePreview();
        wardrobeCommitted = true;
        config = {
          ...config,
          companion: {
            ...config.companion,
            skin: committedSkin,
          },
        };
      }
      const latest = await commandBus.getRuntimeConfig();
      config = mergeMainSettingsDraft(config, latest);
      await commandBus.saveRuntimeConfig(config);
      setRuntimeConfig(await commandBus.getRuntimeConfig());
      showSystemNotice("设置已经写入 setting.yaml，部分模型/服务改动重启后会完全生效。", 5000);
    } catch (err) {
      showSystemNotice(
        wardrobeCommitted
          ? "装扮已保存，但其他设置保存失败: " + err
          : "保存设置失败: " + err,
        5000,
      );
    }
  };

  // ── Effects ───────────────────────────────────────────────────────

  useEffect(() => {
    const hash = window.location.hash.replace(/^#/, "");
    const windowTarget = hash || new URLSearchParams(window.location.search).get("window") || "main";
    if (!showSettings && windowTarget !== "settings") return;

    const fetchSettingsData = async () => {
      try {
        const [
          runtimeData,
          skinsData,
          memoryData,
          ttsServiceData,
          providersData,
          capabilitiesData,
          charactersData,
          matrixData,
        ] = await Promise.all([
          commandBus.getRuntimeConfig(),
          commandBus.getSkins(),
          commandBus.getMemoryInfo(),
          commandBus.getTtsServiceStatus(),
          commandBus.getRegisteredProviders(),
          commandBus.getRegisteredCapabilities(),
          commandBus.listCharacters(),
          commandBus.getTtsProviderMatrix().catch((err) => {
            console.error("Failed to load tts provider matrix:", err);
            return [] as TtsProviderMatrixEntry[];
          }),
        ]);
        setRuntimeConfig(normalizeRuntimeConfig(runtimeData));
        setSkins(skinsData.skins);
        setCurrentSkinPath(skinsData.current_skin);
        setSelectedSkinPath(skinsData.current_skin);
        setMemoryCounts(memoryData.counts);
        setTtsServices(ttsServiceData);
        setRegisteredProviders(providersData);
        setRegisteredCapabilities(capabilitiesData);
        setTtsProviderMatrix(matrixData);
        appearance.setCharacters(charactersData.characters);
        appearance.setActiveCharacterId(charactersData.active_character_id);

        void commandBus.getTtsModels()
          .then((ttsModelsData) => models.mergeTtsCatalog(ttsModelsData))
          .catch((err) => console.error("Failed to fetch local TTS models:", err));
      } catch (err) {
        console.error("Failed to fetch settings info:", err);
      }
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
    saveRuntimeConfig,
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
