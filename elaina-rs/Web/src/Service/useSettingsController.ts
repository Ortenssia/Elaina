import { useEffect, useRef, useState } from "react";
import {
  commandBus,
  type ActionPlan,
  type CodingAgentApprovalKind,
  type CodingAgentArtifactsResult,
  type CodingAgentDiffSummary,
  type CodingAgentSession,
  type CodingAgentSessionDetail,
  type CodingAgentSessionList,
  type InternalMonologueSnapshot,
  type LifeIntentSnapshot,
  type LoreEntry,
  type LifeStateSnapshot,
  type LifeNarrativeSnapshot,
  type EnvironmentStateSnapshot,
  type MemoryCounts,
  type MemoryProfile,
  type ProviderDescriptor,
  type ProactiveModeId,
  type ProactiveOsSnapshot,
  type ReadinessGate,
  type PlatformSupportSnapshot,
  type SchedulerJob,
  type SchedulerState,
  type SecurityAuditEntry,
  type SecurityGrant,
  type ServiceLogTail,
  type SkinInfo,
  type TaskRecord,
  type CapabilityDescriptor,
  type CharacterSummary,
  type DiagnosticsBundle,
  type V3ReleaseGateSnapshot,
} from "./commandBus";
import type { RuntimeSnapshotUpdate } from "./runtimeSnapshot";
import type { ClearScopes, NewLoreDraft, RouteKey, SettingsTab } from "./settingsTypes";
import {
  LOCAL_TTS_PROVIDERS,
  TTS_MODEL_PRESETS,
  normalizeRuntimeConfig,
  normalizeTtsProvider,
  ttsServiceIdForProvider,
  type CompanionConfig,
  type ModelRoute,
  type ProviderConfig,
  type RuntimeConfig,
  type TravelerConfig,
  type TtsServiceStatus,
} from "./tts";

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

const resolveModelPresets = (providerName: string): string[] => {
  const direct = MODEL_PRESETS[providerName];
  if (direct) return [...direct];
  const aliasTarget = MODEL_PRESET_ALIASES[providerName];
  if (aliasTarget && MODEL_PRESETS[aliasTarget]) {
    return [...MODEL_PRESETS[aliasTarget]];
  }
  return [];
};

interface SettingsRuntimeSnapshot {
  runtimeConfig: RuntimeConfig | null;
  selectedSkinPath: string;
}

interface SettingsRuntimeController {
  snapshot: SettingsRuntimeSnapshot;
  setCharacterState: (intimacy?: number | null, mood?: string | null) => void;
  setRuntimeConfig: (update: RuntimeSnapshotUpdate<RuntimeConfig | null>) => void;
  setSkins: (skins: SkinInfo[]) => void;
  setCurrentSkinPath: (currentSkinPath: string) => void;
  setSelectedSkinPath: (selectedSkinPath: string) => void;
  setMemoryCounts: (memoryCounts: MemoryCounts) => void;
  setLoreEntries: (loreEntries: LoreEntry[]) => void;
  setTtsServices: (ttsServices: TtsServiceStatus[]) => void;
  setTtsServiceBusy: (ttsServiceBusy: string | null) => void;
}

interface UseSettingsControllerParams {
  runtime: SettingsRuntimeController;
  showSettings: boolean;
  setMascotMood: (mood: string) => void;
  showSystemNotice: (text: string, durationMs?: number) => void;
}

const createDefaultClearScopes = (): ClearScopes => ({
  dialogue_history: true,
  user_facts: true,
  episodic_milestones: true,
  custom_lore: true,
  reset_character_state: true,
});

const createEmptyLoreDraft = (): NewLoreDraft => ({
  key: "",
  value: "",
  secondary_keys: "",
  priority: 100,
  is_active: true,
  insertion_position: "in_context",
  scan_depth: 5,
  scope: "global",
  match_mode: "substring",
  case_sensitive: false,
});

const CODING_AGENT_APPROVAL_KINDS: CodingAgentApprovalKind[] = [
  "start_session",
  "merge_to_base",
  "commit",
  "push",
  "reset",
  "delete",
  "dependency_install",
  "dangerous_command",
];

const asRecord = (value: unknown): Record<string, unknown> | null =>
  value && typeof value === "object" && !Array.isArray(value) ? value as Record<string, unknown> : null;

const stringField = (value: unknown, keys: string[]) => {
  const record = asRecord(value);
  if (!record) return "";
  for (const key of keys) {
    const candidate = record[key];
    if (typeof candidate === "string" && candidate.trim()) return candidate.trim();
  }
  return "";
};

const normalizeApprovalKind = (value: string): CodingAgentApprovalKind =>
  CODING_AGENT_APPROVAL_KINDS.includes(value as CodingAgentApprovalKind)
    ? value as CodingAgentApprovalKind
    : "dangerous_command";

export const useSettingsController = ({
  runtime,
  showSettings,
  setMascotMood,
  showSystemNotice,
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
  const [settingsTab, setSettingsTab] = useState<SettingsTab>("system");
  const [clearScopes, setClearScopes] = useState(createDefaultClearScopes);
  const [newLore, setNewLore] = useState(createEmptyLoreDraft);
  const [registeredProviders, setRegisteredProviders] = useState<ProviderDescriptor[]>([]);
  const [registeredCapabilities, setRegisteredCapabilities] = useState<CapabilityDescriptor[]>([]);
  const [characters, setCharacters] = useState<CharacterSummary[]>([]);
  const [activeCharacterId, setActiveCharacterId] = useState<string>("");
  const [securityAuditLog, setSecurityAuditLog] = useState<SecurityAuditEntry[]>([]);
  const [securityGrants, setSecurityGrants] = useState<SecurityGrant[]>([]);
  const [readinessGate, setReadinessGate] = useState<ReadinessGate | null>(null);
  const [platformCompatibility, setPlatformCompatibility] = useState<PlatformSupportSnapshot | null>(null);
  const [tasks, setTasks] = useState<TaskRecord[]>([]);
  const [actionPlans, setActionPlans] = useState<ActionPlan[]>([]);
  const [schedulerJobs, setSchedulerJobs] = useState<SchedulerJob[]>([]);
  const [schedulerState, setSchedulerState] = useState<SchedulerState | null>(null);
  const [proactiveOs, setProactiveOs] = useState<ProactiveOsSnapshot | null>(null);
  const [diagnosticsBundle, setDiagnosticsBundle] = useState<DiagnosticsBundle | null>(null);
  const [lifeState, setLifeState] = useState<LifeStateSnapshot | null>(null);
  const [lifeNarrative, setLifeNarrative] = useState<LifeNarrativeSnapshot | null>(null);
  const [environmentState, setEnvironmentState] = useState<EnvironmentStateSnapshot | null>(null);
  const [lifeIntents, setLifeIntents] = useState<LifeIntentSnapshot | null>(null);
  const [internalMonologue, setInternalMonologue] = useState<InternalMonologueSnapshot | null>(null);
  const [v3ReleaseGate, setV3ReleaseGate] = useState<V3ReleaseGateSnapshot | null>(null);
  const [memoryProfile, setMemoryProfile] = useState<MemoryProfile | null>(null);
  const [serviceLogTail, setServiceLogTail] = useState<ServiceLogTail | null>(null);
  const [codingAgentSessions, setCodingAgentSessions] = useState<CodingAgentSessionList | null>(null);
  const [codingAgentSessionDetail, setCodingAgentSessionDetail] = useState<CodingAgentSessionDetail | null>(null);
  const [codingAgentDiff, setCodingAgentDiff] = useState<CodingAgentDiffSummary | null>(null);
  const [codingAgentArtifacts, setCodingAgentArtifacts] = useState<CodingAgentArtifactsResult | null>(null);
  const loadedSettingsSlicesRef = useRef<Record<string, boolean>>({});

  const [fetchedModels, setFetchedModels] = useState<Record<string, string[]>>({});
  const [fetchingState, setFetchingState] = useState<Record<string, boolean>>({});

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
        ] = await Promise.all([
          commandBus.getRuntimeConfig(),
          commandBus.getSkins(),
          commandBus.getMemoryInfo(),
          commandBus.getTtsServiceStatus(),
          commandBus.getRegisteredProviders(),
          commandBus.getRegisteredCapabilities(),
          commandBus.listCharacters(),
        ]);
        setRuntimeConfig(normalizeRuntimeConfig(runtimeData));
        setSkins(skinsData.skins);
        setCurrentSkinPath(skinsData.current_skin);
        setSelectedSkinPath(skinsData.current_skin);
        setMemoryCounts(memoryData.counts);
        setTtsServices(ttsServiceData);
        setRegisteredProviders(providersData);
        setRegisteredCapabilities(capabilitiesData);
        setCharacters(charactersData.characters);
        setActiveCharacterId(charactersData.active_character_id);

        void commandBus.getTtsModels()
          .then((ttsModelsData) => setFetchedModels((prev) => ({ ...prev, ...ttsModelsData })))
          .catch((err) => console.error("Failed to fetch local TTS models:", err));
      } catch (err) {
        console.error("Failed to fetch settings info:", err);
      }
    };

    fetchSettingsData();
  }, [showSettings]);

  useEffect(() => {
    if (!showSettings && window.location.hash.replace(/^#/, "") !== "settings") return;

    const loadOsSlice = async () => {
      if (loadedSettingsSlicesRef.current.os) return;
      loadedSettingsSlicesRef.current.os = true;
      try {
        await refreshOsConsole();
      } catch (err) {
        console.error("Failed to lazy-load OS console:", err);
      }
    };
    const loadMemorySlice = async () => {
      if (loadedSettingsSlicesRef.current.memory) return;
      loadedSettingsSlicesRef.current.memory = true;
      try {
        const [memoryProfileData, loreData] = await Promise.all([
          commandBus.getMemoryProfile(),
          commandBus.getLoreEntries(),
        ]);
        setMemoryProfile(memoryProfileData);
        setLoreEntries(loreData);
      } catch (err) {
        console.error("Failed to lazy-load memory settings:", err);
      }
    };
    const loadSecuritySlice = async () => {
      if (loadedSettingsSlicesRef.current.security) return;
      loadedSettingsSlicesRef.current.security = true;
      try {
        await refreshSecurityAuditLog();
      } catch (err) {
        console.error("Failed to lazy-load security settings:", err);
      }
    };

    if (settingsTab === "system") void loadOsSlice();
    if (settingsTab === "memory") void loadMemorySlice();
    if (settingsTab === "security" || settingsTab === "extensions") void loadSecuritySlice();
  }, [showSettings, settingsTab]);

  const updateRoute = (key: RouteKey, patch: Partial<ModelRoute>) => {
    setRuntimeConfig((current) =>
      current ? { ...current, [key]: { ...current[key], ...patch } } : current,
    );
  };

  const routeProviderOptions = (key: RouteKey) => {
    if (!runtimeConfig) return [];
    let filtered: string[] = [];
    if (key === "tts_primary") {
      filtered = registeredProviders
        .filter(p => {
          if (p.kind === "tts" || p.supported_capabilities.includes("capability.speech_synthesis")) return true;
          if (p.kinds && p.kinds.includes("tts")) return true;
          return false;
        })
        .map(p => normalizeTtsProvider(p.name));
      if (filtered.length === 0) return LOCAL_TTS_PROVIDERS;
    } else if (key === "asr_primary") {
      filtered = registeredProviders
        .filter(p => {
          if (p.kind === "asr" || p.supported_capabilities.includes("capability.speech_recognition")) return true;
          if (p.kinds && p.kinds.includes("asr")) return true;
          return false;
        })
        .map(p => p.name);
    } else if (key === "vision_primary") {
      filtered = registeredProviders
        .filter(p => {
          if (p.kind === "vision" || p.supported_capabilities.includes("capability.vision_analysis")) return true;
          if (p.kinds && p.kinds.includes("vision")) return true;
          return false;
        })
        .map(p => p.name);
    } else if (key === "reason_primary" || key === "reason_backup") {
      filtered = registeredProviders
        .filter(p => {
          if (p.kind === "llm" || p.supported_capabilities.includes("capability.dialogue") || p.supported_capabilities.includes("capability.text_generation")) return true;
          if (p.kinds && (p.kinds.includes("llm") || p.kinds.includes("multimodal"))) return true;
          return false;
        })
        .map(p => p.name);
    }
    
    // Always include any custom providers defined by the user in runtimeConfig.providers
    const customProviders = Object.keys(runtimeConfig.providers);
    filtered = [...filtered, ...customProviders];
    
    // Always include whatever is in config to avoid empty lists
    const current = runtimeConfig[key]?.provider;
    if (current) {
      filtered.push(current);
    }
    
    // Fallback to the provider keys in config if none found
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

  const updateProvider = (name: string, patch: Partial<ProviderConfig>) => {
    setRuntimeConfig((current) =>
      current
        ? {
            ...current,
            providers: {
              ...current.providers,
              [name]: { ...current.providers[name], ...patch },
            },
          }
        : current,
    );
  };

  const addProvider = (name: string) => {
    if (!name.trim()) return;
    if (runtimeConfig?.providers[name]) {
      showSystemNotice("该提供商名称已存在！", 3000);
      return;
    }
    setRuntimeConfig((current) => {
      if (!current) return current;
      return {
        ...current,
        providers: {
          ...current.providers,
          [name]: {
            base_url: "",
            api_key: "",
            timeout_seconds: 30,
            max_tokens: 2048,
            temperature: 0.7,
          },
        },
      };
    });
  };

  const deleteProvider = (name: string) => {
    if (!confirm(`确定要删除提供商「${name}」吗？`)) return;
    setRuntimeConfig((current) => {
      if (!current) return current;
      const nextProviders = { ...current.providers };
      delete nextProviders[name];
      
      const nextConfig = { ...current, providers: nextProviders };
      const routes: RouteKey[] = ["reason_primary", "reason_backup", "vision_primary", "asr_primary", "tts_primary"];
      for (const routeKey of routes) {
        if (nextConfig[routeKey]?.provider === name) {
          nextConfig[routeKey] = { ...nextConfig[routeKey], provider: "" };
        }
      }
      return nextConfig;
    });
  };

  const renameProvider = (oldName: string, newName: string) => {
    if (!newName.trim() || oldName === newName) return;
    if (runtimeConfig?.providers[newName]) {
      showSystemNotice("该名称已存在！", 3000);
      return;
    }
    setRuntimeConfig((current) => {
      if (!current) return current;
      const nextProviders = { ...current.providers };
      const config = nextProviders[oldName];
      delete nextProviders[oldName];
      nextProviders[newName] = config;
      
      const nextConfig = { ...current, providers: nextProviders };
      const routes: RouteKey[] = ["reason_primary", "reason_backup", "vision_primary", "asr_primary", "tts_primary"];
      for (const routeKey of routes) {
        if (nextConfig[routeKey]?.provider === oldName) {
          nextConfig[routeKey] = { ...nextConfig[routeKey], provider: newName };
        }
      }
      return nextConfig;
    });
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

  const updateCompanion = (patch: Partial<CompanionConfig>) => {
    setRuntimeConfig((current) =>
      current
        ? {
            ...current,
            companion: { ...current.companion, ...patch },
          }
        : current,
    );
  };

  const updateRoast = (patch: Partial<CompanionConfig["roast"]>) => {
    setRuntimeConfig((current) =>
      current
        ? {
            ...current,
            companion: {
              ...current.companion,
              roast: { ...current.companion.roast, ...patch },
            },
          }
        : current,
    );
  };

  const updateTraveler = (patch: Partial<TravelerConfig>) => {
    setRuntimeConfig((current) =>
      current
        ? {
            ...current,
            traveler: { ...current.traveler, ...patch },
          }
        : current,
    );
  };

  const saveRuntimeConfig = async () => {
    if (!runtimeConfig) return;
    try {
      const config = normalizeRuntimeConfig(runtimeConfig);
      setRuntimeConfig(config);
      await commandBus.saveRuntimeConfig(config);
      showSystemNotice("设置已经写入 setting.yaml，部分模型/服务改动重启后会完全生效。", 5000);
    } catch (err) {
      alert("保存设置失败: " + err);
    }
  };

  const selectTtsProvider = async (provider: string) => {
    if (!runtimeConfig) return;
    const normalized = normalizeTtsProvider(provider);
    const presetModels = TTS_MODEL_PRESETS[normalized] ?? [];
    const model = presetModels[0] ?? "default";
    const updatedConfig = {
      ...runtimeConfig,
      tts_primary: {
        provider: normalized,
        model,
      },
    };
    const finalConfig = normalizeRuntimeConfig(updatedConfig);
    setRuntimeConfig(finalConfig);
    try {
      await commandBus.saveRuntimeConfig(finalConfig);
      showSystemNotice(`已将语音合成引擎切换为「${normalized}」，默认模型「${model}」`, 5000);
    } catch (err) {
      alert("切换语音服务失败: " + err);
    }
  };

  const refreshTtsServiceStatus = async () => {
    try {
      const services = await commandBus.getTtsServiceStatus();
      setTtsServices(services);
      return services;
    } catch (err) {
      console.error("Failed to read TTS service status:", err);
      showSystemNotice("语音服务状态读取失败：" + err, 5000);
      return [];
    }
  };

  const refreshOsConsole = async () => {
    try {
      const [
        readinessData,
        memoryProfileData,
        taskData,
        actionPlanData,
        schedulerData,
        proactiveData,
        diagnosticsData,
        lifeData,
        intentData,
        monologueData,
        v3ReleaseData,
        services,
        auditData,
        grantData,
        memoryData,
        codingAgentData,
        lifeNarrativeData,
        environmentData,
        platformData,
      ] = await Promise.all([
        commandBus.getReadinessGate(),
        commandBus.getMemoryProfile(),
        commandBus.listTasks(),
        commandBus.listActionPlans(),
        commandBus.getSchedulerState(),
        commandBus.getProactiveOs(),
        commandBus.getDiagnosticsBundle(),
        commandBus.getLifeState(),
        commandBus.getLifeIntents(12),
        commandBus.getInternalMonologue(12),
        commandBus.getV3ReleaseGate(),
        commandBus.getTtsServiceStatus(),
        commandBus.getSecurityAuditLog(),
        commandBus.getSecurityGrants(),
        commandBus.getMemoryInfo(),
        commandBus.readCodingAgentSessions({ limit: 20, includeArchived: true }),
        commandBus.getLifeNarrative(),
        commandBus.getEnvironmentAwareness(),
        commandBus.getPlatformCompatibility(),
      ]);
      setReadinessGate(readinessData);
      setPlatformCompatibility(platformData);
      setMemoryProfile(memoryProfileData);
      setTasks(taskData);
      setActionPlans(actionPlanData);
      setSchedulerState(schedulerData);
      setSchedulerJobs(schedulerData.jobs);
      setProactiveOs(proactiveData);
      setDiagnosticsBundle(diagnosticsData);
      setLifeState(lifeData);
      setLifeNarrative(lifeNarrativeData);
      setEnvironmentState(environmentData);
      setLifeIntents(intentData);
      setInternalMonologue(monologueData);
      setV3ReleaseGate(v3ReleaseData);
      setTtsServices(services);
      setSecurityAuditLog(auditData);
      setSecurityGrants(grantData);
      setMemoryCounts(memoryData.counts);
      setCodingAgentSessions(codingAgentData);
      showSystemNotice("OS 控制台状态已刷新。", 2500);
    } catch (err) {
      showSystemNotice(`OS 控制台刷新失败: ${err}`, 5000);
    }
  };

  const refreshCodingAgentSessions = async () => {
    try {
      const sessions = await commandBus.readCodingAgentSessions({ limit: 20, includeArchived: true });
      setCodingAgentSessions(sessions);
      showSystemNotice("Coding-agent sessions 已刷新。", 2500);
    } catch (err) {
      showSystemNotice(`Coding-agent sessions 刷新失败: ${err}`, 5000);
    }
  };

  const inspectCodingAgentSession = async (sessionId: string) => {
    try {
      const [detail, diff, artifacts] = await Promise.all([
        commandBus.readCodingAgentSession(sessionId),
        commandBus.collectCodingAgentDiff(sessionId),
        commandBus.collectCodingAgentArtifacts(sessionId),
      ]);
      setCodingAgentSessionDetail(detail);
      setCodingAgentDiff(diff);
      setCodingAgentArtifacts(artifacts);
      showSystemNotice(`已读取 coding session ${sessionId}。`, 2500);
    } catch (err) {
      showSystemNotice(`读取 coding session 失败: ${err}`, 5000);
    }
  };

  const startCodingAgentSession = async () => {
    const goal = window.prompt("Coding agent goal", "Inspect the workspace and report status.");
    if (!goal?.trim()) return;
    const defaultRoot = platformCompatibility?.asset_scope_root || 
      (platformCompatibility?.os === "linux" ? "~/Elaina" : "F:/Elaina");
    const workspaceRoot = window.prompt("Workspace root", defaultRoot) ?? defaultRoot;
    const adapterInput = window.prompt("Adapter", "fake") ?? "fake";
    const adapter = adapterInput.trim() || "fake";
    if (adapter !== "fake") {
      const approved = window.confirm(
        `Start ${adapter} from a dedicated coding-agent worktree? Mutation still uses ask_before_mutation.`,
      );
      if (!approved) return;
    }
    try {
      await commandBus.startCodingAgentSession({
        adapter,
        goal: goal.trim(),
        workspaceRoot: workspaceRoot.trim() || defaultRoot,
        approvalPolicy: "ask_before_mutation",
      });
      const sessions = await commandBus.readCodingAgentSessions({ limit: 20, includeArchived: true });
      setCodingAgentSessions(sessions);
      showSystemNotice(`${adapter} coding-agent session 已启动。`, 3000);
    } catch (err) {
      showSystemNotice(`启动 coding-agent session 失败: ${err}`, 6000);
    }
  };

  const cancelCodingAgentSession = async (session: CodingAgentSession) => {
    if (!window.confirm(`Cancel coding session ${session.session_id}?`)) return;
    try {
      await commandBus.cancelCodingAgentSession(session.session_id, session.adapter);
      await refreshCodingAgentSessions();
      showSystemNotice(`已取消 ${session.session_id}。`, 3000);
    } catch (err) {
      showSystemNotice(`取消 coding session 失败: ${err}`, 6000);
    }
  };

  const discardCodingAgentSession = async (session: CodingAgentSession) => {
    if (!window.confirm(`Discard coding session ${session.session_id}?`)) return;
    try {
      await commandBus.discardCodingAgentSession(
        session.session_id,
        session.adapter,
        session.workspace_root,
      );
      await refreshCodingAgentSessions();
      showSystemNotice(`已归档 ${session.session_id}。`, 3000);
    } catch (err) {
      showSystemNotice(`归档 coding session 失败: ${err}`, 6000);
    }
  };

  const sendCodingAgentMessage = async (session: CodingAgentSession) => {
    const text = window.prompt("Message for coding agent", "");
    if (!text?.trim()) return;
    try {
      await commandBus.sendCodingAgentMessage(session.session_id, session.adapter, text.trim());
      await inspectCodingAgentSession(session.session_id);
      showSystemNotice(`已发送消息到 ${session.session_id}。`, 3000);
    } catch (err) {
      showSystemNotice(`发送 coding-agent 消息失败: ${err}`, 6000);
    }
  };

  const approveCodingAgentStep = async (session: CodingAgentSession, granted: boolean) => {
    if (!session.pending_approval) {
      showSystemNotice("当前 session 没有 pending approval。", 4000);
      return;
    }

    const inferredApprovalId = stringField(session.pending_approval, ["approval_id", "id"]);
    const approvalId = inferredApprovalId || window.prompt("Approval ID", "")?.trim() || "";
    if (!approvalId) return;

    const inferredKind = normalizeApprovalKind(stringField(session.pending_approval, ["action_kind", "kind"]));
    const kindInput = window.prompt("Approval action kind", inferredKind) ?? inferredKind;
    const actionKind = normalizeApprovalKind(kindInput.trim());
    const targetRoot = actionKind === "merge_to_base"
      ? session.workspace_root
      : session.worktree_path ?? session.workspace_root;
    const decisionLabel = granted ? "approve" : "reject";
    if (!window.confirm(`${decisionLabel} ${actionKind} for ${session.session_id}?`)) return;
    const note = window.prompt("Approval note", granted ? "Approved from OS Console." : "Rejected from OS Console.") ?? undefined;

    try {
      await commandBus.approveCodingAgentStep({
        sessionId: session.session_id,
        adapter: session.adapter,
        approvalId,
        granted,
        actionKind,
        workspaceRoot: targetRoot,
        note: note?.trim() || undefined,
        context: session.pending_approval,
      });
      await inspectCodingAgentSession(session.session_id);
      showSystemNotice(`已${granted ? "批准" : "拒绝"} ${approvalId}。`, 3500);
    } catch (err) {
      showSystemNotice(`处理 coding-agent approval 失败: ${err}`, 7000);
    }
  };

  const refreshSchedulerQueues = async () => {
    const [schedulerData, proactiveData, diagnosticsData, lifeData, intentData, monologueData, v3ReleaseData, taskData, actionPlanData, lifeNarrativeData, environmentData] = await Promise.all([
      commandBus.getSchedulerState(),
      commandBus.getProactiveOs(),
      commandBus.getDiagnosticsBundle(),
      commandBus.getLifeState(),
      commandBus.getLifeIntents(12),
      commandBus.getInternalMonologue(12),
      commandBus.getV3ReleaseGate(),
      commandBus.listTasks(),
      commandBus.listActionPlans(),
      commandBus.getLifeNarrative(),
      commandBus.getEnvironmentAwareness(),
    ]);
    setSchedulerState(schedulerData);
    setSchedulerJobs(schedulerData.jobs);
    setProactiveOs(proactiveData);
    setDiagnosticsBundle(diagnosticsData);
    setLifeState(lifeData);
    setLifeNarrative(lifeNarrativeData);
    setEnvironmentState(environmentData);
    setLifeIntents(intentData);
    setInternalMonologue(monologueData);
    setV3ReleaseGate(v3ReleaseData);
    setTasks(taskData);
    setActionPlans(actionPlanData);
  };

  const setProactiveMode = async (mode: ProactiveModeId) => {
    try {
      const snapshot = await commandBus.setProactiveMode(mode);
      setProactiveOs(snapshot);
      showSystemNotice(`主动模式已切换为 ${mode}。`, 2500);
    } catch (err) {
      showSystemNotice(`主动模式切换失败: ${err}`, 5000);
    }
  };

  const writeDiagnosticsBundle = async () => {
    try {
      const result = await commandBus.writeDiagnosticsBundle();
      setDiagnosticsBundle(result.bundle);
      showSystemNotice(`诊断包已写入: ${result.path}`, 6000);
    } catch (err) {
      showSystemNotice(`诊断包导出失败: ${err}`, 6000);
    }
  };

  const writeV3ReleaseEvidence = async () => {
    try {
      const result = await commandBus.writeV3ReleaseEvidence();
      setV3ReleaseGate(result.snapshot);
      showSystemNotice(`v3 release evidence 已写入: ${result.path}`, 7000);
    } catch (err) {
      showSystemNotice(`v3 release evidence 写入失败: ${err}`, 7000);
    }
  };

  const runSchedulerJob = async (id: string) => {
    try {
      await commandBus.runSchedulerJob(id);
      await refreshSchedulerQueues();
      showSystemNotice("调度任务已投递到行动队列。", 3500);
    } catch (err) {
      showSystemNotice(`调度任务投递失败: ${err}`, 5000);
    }
  };

  const enableSchedulerJob = async (id: string) => {
    try {
      await commandBus.enableSchedulerJob(id);
      await refreshSchedulerQueues();
      showSystemNotice("调度任务已启用。", 2500);
    } catch (err) {
      showSystemNotice(`启用调度任务失败: ${err}`, 5000);
    }
  };

  const disableSchedulerJob = async (id: string) => {
    try {
      await commandBus.disableSchedulerJob(id);
      await refreshSchedulerQueues();
      showSystemNotice("调度任务已停用。", 2500);
    } catch (err) {
      showSystemNotice(`停用调度任务失败: ${err}`, 5000);
    }
  };

  const tickScheduler = async () => {
    try {
      const result = await commandBus.tickScheduler("all", 60);
      await refreshSchedulerQueues();
      showSystemNotice(`调度 tick 完成，触发 ${result.triggered.length} 个任务。`, 3500);
    } catch (err) {
      showSystemNotice(`调度 tick 失败: ${err}`, 5000);
    }
  };

  const startTtsService = async (service: string) => {
    setTtsServiceBusy(service);
    try {
      await commandBus.startTtsService(service);
      showSystemNotice("语音服务启动命令已发出。加载模型可能需要几十秒，请稍后刷新端口状态。", 6000);
      window.setTimeout(() => void refreshTtsServiceStatus(), 5000);
    } catch (err) {
      showSystemNotice("语音服务启动失败：" + err, 7000);
    } finally {
      setTtsServiceBusy(null);
    }
  };

  const startAllTtsServices = async () => {
    setTtsServiceBusy("all");
    try {
      await commandBus.startAllTtsServices();
      showSystemNotice("全部语音服务启动命令已发出。它们会分别打开日志窗口，显存占用会比较高。", 7000);
      window.setTimeout(() => void refreshTtsServiceStatus(), 8000);
    } catch (err) {
      showSystemNotice("启动全部语音服务失败：" + err, 7000);
    } finally {
      setTtsServiceBusy(null);
    }
  };

  const stopTtsService = async (service: string) => {
    setTtsServiceBusy(service);
    try {
      await commandBus.stopTtsService(service);
      showSystemNotice("语音服务停止命令已发出。", 3000);
      await refreshTtsServiceStatus();
    } catch (err) {
      showSystemNotice(`语音服务停止失败: ${err}`, 5000);
    } finally {
      setTtsServiceBusy(null);
    }
  };

  const restartTtsService = async (service: string) => {
    setTtsServiceBusy(service);
    try {
      await commandBus.restartTtsService(service);
      showSystemNotice("语音服务重启命令已发出。", 4000);
      window.setTimeout(() => void refreshTtsServiceStatus(), 5000);
    } catch (err) {
      showSystemNotice(`语音服务重启失败: ${err}`, 6000);
    } finally {
      setTtsServiceBusy(null);
    }
  };

  const recoverFailedTtsServices = async () => {
    setTtsServiceBusy("recover");
    try {
      const services = await commandBus.recoverFailedTtsServices();
      setTtsServices(services);
      showSystemNotice("已请求恢复失败的语音服务。", 4000);
    } catch (err) {
      showSystemNotice(`恢复语音服务失败: ${err}`, 6000);
    } finally {
      setTtsServiceBusy(null);
    }
  };

  const readTtsServiceLogs = async (service: string) => {
    try {
      const logs = await commandBus.getTtsServiceLogs(service);
      setServiceLogTail(logs);
    } catch (err) {
      showSystemNotice(`读取服务日志失败: ${err}`, 5000);
    }
  };

  const waitForTtsServiceOnline = async (serviceId: string, timeoutMs: number = 60000) => {
    const deadline = Date.now() + timeoutMs;
    while (Date.now() < deadline) {
      const services = await commandBus.getTtsServiceStatus();
      setTtsServices(services);
      const service = services.find((item) => item.service === serviceId);
      if (service?.online) return service;
      await new Promise((resolve) => window.setTimeout(resolve, 1500));
    }
    return null;
  };

  const ensureCurrentTtsServiceReady = async () => {
    const provider = runtimeConfig?.tts_primary.provider ?? "Style-Bert-VITS2-JPEXTRA";
    const serviceId = ttsServiceIdForProvider(provider);
    const services = await commandBus.getTtsServiceStatus();
    setTtsServices(services);
    const current = services.find((item) => item.service === serviceId);
    if (current?.online) return current;

    await commandBus.startTtsService(serviceId);
    showSystemNotice(`正在启动 ${current?.label ?? normalizeTtsProvider(provider)} 语音服务，请稍等模型加载...`, 7000);
    const online = await waitForTtsServiceOnline(serviceId, 70000);
    if (!online) {
      throw new Error(
        `${current?.label ?? normalizeTtsProvider(provider)} 没有在端口 ${current?.port ?? "?"} 监听。请看刚打开的服务窗口错误日志。`,
      );
    }
    return online;
  };

  const forceState = async (newIntimacy: number | null, newMood: string | null) => {
    try {
      await commandBus.forceState(newIntimacy, newMood);
      setCharacterState(newIntimacy, newMood);
      if (newMood !== null) {
        setMascotMood(newMood);
      }
    } catch (err) {
      console.error("Failed to update character state:", err);
    }
  };

  const setSkin = async () => {
    if (!selectedSkinPath) return;
    try {
      await commandBus.setSkin(selectedSkinPath);
      window.location.reload();
    } catch (err) {
      alert("更换皮肤出错: " + err);
    }
  };

  const clearMemory = async () => {
    if (!confirm("这会删除所选类别的记忆，操作无法撤销。确定要清除吗？")) return;
    try {
      await commandBus.clearMemory(clearScopes);
      alert("清理成功！");
      const memoryData = await commandBus.getMemoryInfo();
      setMemoryCounts(memoryData.counts);
      if (clearScopes.reset_character_state) {
        setCharacterState(20, "Normal");
        setMascotMood("Normal");
      }
    } catch (err) {
      alert("清理出错: " + err);
    }
  };

  const refreshLoreEntries = async () => {
    const loreData = await commandBus.getLoreEntries();
    setLoreEntries(loreData);
  };

  const refreshSecurityAuditLog = async () => {
    const auditData = await commandBus.getSecurityAuditLog();
    setSecurityAuditLog(auditData);
    const grantData = await commandBus.getSecurityGrants();
    setSecurityGrants(grantData);
    const memoryData = await commandBus.getMemoryInfo();
    setMemoryCounts(memoryData.counts);
  };

  const grantSecurityCapability = async (source: string, target: string, reason: string) => {
    try {
      await commandBus.grantSecurityCapability(source, target, reason);
      await refreshSecurityAuditLog();
      showSystemNotice(`已授权 ${source} 调用 ${target}`, 3000);
    } catch (err) {
      showSystemNotice(`授权失败: ${err}`, 5000);
    }
  };

  const revokeSecurityCapability = async (source: string, target: string) => {
    try {
      await commandBus.revokeSecurityCapability(source, target);
      await refreshSecurityAuditLog();
      showSystemNotice(`已撤销 ${source} 对 ${target} 的授权`, 3000);
    } catch (err) {
      showSystemNotice(`撤销授权失败: ${err}`, 5000);
    }
  };

  const saveLore = async () => {
    if (!newLore.key.trim() || !newLore.value.trim()) {
      alert("关键词和设定内容都要填。");
      return;
    }
    try {
      await commandBus.upsertLoreEntry({
        ...newLore,
        source: "manual",
      });
      setNewLore(createEmptyLoreDraft());
      await refreshLoreEntries();
      const memoryData = await commandBus.getMemoryInfo();
      setMemoryCounts(memoryData.counts);
    } catch (err) {
      alert("保存世界书失败: " + err);
    }
  };

  const deleteLore = async (key: string) => {
    if (!confirm(`删除世界书条目「${key}」？`)) return;
    await commandBus.deleteLoreEntry(key);
    await refreshLoreEntries();
  };

  const switchCharacter = async (characterId: string) => {
    try {
      await commandBus.switchCharacter(characterId);
      setActiveCharacterId(characterId);
      showSystemNotice(`已切换到角色「${characters.find(c => c.id === characterId)?.display_name ?? characterId}」`, 3000);
      const skinsData = await commandBus.getSkins();
      setSkins(skinsData.skins);
      setCurrentSkinPath(skinsData.current_skin);
      setSelectedSkinPath(skinsData.current_skin);
    } catch (err) {
      showSystemNotice(`切换角色失败: ${err}`, 3000);
    }
  };

  const handleSetEnvironmentPermission = async (granted: boolean) => {
    try {
      const updated = await commandBus.setEnvironmentPermission(granted);
      setEnvironmentState(updated);
      showSystemNotice(`已${granted ? "开启" : "关闭"}环境感知权限。`, 3000);
    } catch (err) {
      showSystemNotice(`更新环境感知权限失败: ${err}`, 5000);
    }
  };

  const handleForceLifeTick = async () => {
    try {
      const updated = await commandBus.forceLifeTick();
      setEnvironmentState(updated);
      await refreshSchedulerQueues();
      showSystemNotice("已强制触发 LifeEngine 状态演化与事件处理。", 3000);
    } catch (err) {
      showSystemNotice(`强制 LifeEngine tick 失败: ${err}`, 5000);
    }
  };

  const handleResetLifeState = async () => {
    try {
      const res = await commandBus.resetLifeState();
      if (res.success) {
        await refreshSchedulerQueues();
        showSystemNotice("已将 LifeEngine 状态重置为出厂设定。", 3000);
      }
    } catch (err) {
      showSystemNotice(`重置 LifeEngine 失败: ${err}`, 5000);
    }
  };

  return {
    handleForceLifeTick,
    handleResetLifeState,
    handleSetEnvironmentPermission,
    readinessGate,
    platformCompatibility,
    tasks,
    actionPlans,
    schedulerJobs,
    schedulerState,
    proactiveOs,
    diagnosticsBundle,
    lifeState,
    lifeIntents,
    lifeNarrative,
    environmentState,
    internalMonologue,
    v3ReleaseGate,
    memoryProfile,
    serviceLogTail,
    codingAgentSessions,
    codingAgentSessionDetail,
    codingAgentDiff,
    codingAgentArtifacts,
    registeredProviders,
    registeredCapabilities,
    characters,
    activeCharacterId,
    securityAuditLog,
    securityGrants,
    settingsTab,
    clearScopes,
    newLore,
    fetchingState,
    setSettingsTab,
    setClearScopes,
    setNewLore,
    refreshOsConsole,
    refreshCodingAgentSessions,
    inspectCodingAgentSession,
    startCodingAgentSession,
    cancelCodingAgentSession,
    discardCodingAgentSession,
    sendCodingAgentMessage,
    approveCodingAgentStep,
    runSchedulerJob,
    enableSchedulerJob,
    disableSchedulerJob,
    tickScheduler,
    setProactiveMode,
    writeDiagnosticsBundle,
    writeV3ReleaseEvidence,
    updateRoute,
    routeProviderOptions,
    routeModelOptions,
    updateProvider,
    addProvider,
    deleteProvider,
    renameProvider,
    handleFetchModels,
    updateCompanion,
    updateTraveler,
    updateRoast,
    saveRuntimeConfig,
    selectTtsProvider,
    refreshTtsServiceStatus,
    startAllTtsServices,
    startTtsService,
    stopTtsService,
    restartTtsService,
    recoverFailedTtsServices,
    readTtsServiceLogs,
    ensureCurrentTtsServiceReady,
    forceState,
    setSkin,
    clearMemory,
    saveLore,
    deleteLore,
    switchCharacter,
    refreshSecurityAuditLog,
    grantSecurityCapability,
    revokeSecurityCapability,
  };
};
