import type {
  ActionPlan,
  CharacterSummary,
  ClearMemoryPayload,
  CodingAgentArtifactsResult,
  CodingAgentDiffSummary,
  CodingAgentSession,
  CodingAgentSessionDetail,
  CodingAgentSessionList,
  DiagnosticsBundle,
  EnvironmentStateSnapshot,
  InternalMonologueSnapshot,
  LifeIntentSnapshot,
  LifeNarrativeSnapshot,
  LifeStateSnapshot,
  LoreEntry,
  MemoryCounts,
  MemoryProfile,
  PlatformSupportSnapshot,
  ProactiveModeId,
  ProactiveOsSnapshot,
  ReadinessGate,
  SchedulerJob,
  SchedulerState,
  SecurityAuditEntry,
  SecurityGrant,
  ServiceLogTail,
  SkinInfo,
  TaskRecord,
  V3ReleaseGateSnapshot,
} from "../commandBus";
import type { RouteKey } from "../settingsTypes";
import type {
  CompanionConfig,
  ModelRoute,
  ProviderConfig,
  RuntimeConfig,
  TravelerConfig,
} from "../tts";

// ── Models Section ──────────────────────────────────────────────────

export interface SettingsModelsSection {
  fetchingState: Record<string, boolean>;
  updateRoute: (key: RouteKey, patch: Partial<ModelRoute>) => void;
  routeProviderOptions: (key: RouteKey) => string[];
  routeModelOptions: (key: RouteKey) => string[];
  handleFetchModels: (name: string, baseUrl: string, apiKey: string) => void;
  mergeFetchedModels: (models: Record<string, string[]>) => void;
}

// ── Providers Section ───────────────────────────────────────────────

export interface SettingsProvidersSection {
  updateProvider: (name: string, patch: Partial<ProviderConfig>) => void;
  addProvider: (name: string) => void;
  deleteProvider: (name: string) => void;
  renameProvider: (oldName: string, newName: string) => void;
}

// ── TTS Section ─────────────────────────────────────────────────────

export interface SettingsTtsSection {
  serviceLogTail: ServiceLogTail | null;
  refreshTtsServiceStatus: () => Promise<import("../commandBus").TtsServiceStatus[]>;
  startAllTtsServices: () => Promise<void>;
  startTtsService: (service: string) => Promise<void>;
  stopTtsService: (service: string) => Promise<void>;
  restartTtsService: (service: string) => Promise<void>;
  recoverFailedTtsServices: () => Promise<void>;
  readTtsServiceLogs: (service: string) => Promise<void>;
  ensureCurrentTtsServiceReady: () => Promise<import("../commandBus").TtsServiceStatus | null>;
  selectTtsProvider: (provider: string) => Promise<void>;
}

// ── Memory Section ──────────────────────────────────────────────────

export interface SettingsMemorySection {
  clearScopes: ClearMemoryPayload;
  newLore: import("../settingsTypes").NewLoreDraft;
  memoryProfile: MemoryProfile | null;
  setClearScopes: (scopes: ClearMemoryPayload) => void;
  setNewLore: (lore: import("../settingsTypes").NewLoreDraft) => void;
  setMemoryProfile: import("react").Dispatch<import("react").SetStateAction<MemoryProfile | null>>;
  loadMemorySlice: () => Promise<void>;
  clearMemory: () => Promise<void>;
  saveLore: () => Promise<void>;
  deleteLore: (key: string) => Promise<void>;
}

// ── Security Section ────────────────────────────────────────────────

export interface SettingsSecuritySection {
  securityAuditLog: SecurityAuditEntry[];
  securityGrants: SecurityGrant[];
  setSecurityAuditLog: import("react").Dispatch<import("react").SetStateAction<SecurityAuditEntry[]>>;
  setSecurityGrants: import("react").Dispatch<import("react").SetStateAction<SecurityGrant[]>>;
  refreshSecurityAuditLog: () => Promise<void>;
  grantSecurityCapability: (source: string, target: string, reason: string) => Promise<void>;
  revokeSecurityCapability: (source: string, target: string) => Promise<void>;
}

// ── Appearance Section ──────────────────────────────────────────────

export interface SettingsAppearanceSection {
  characters: CharacterSummary[];
  activeCharacterId: string;
  setCharacters: import("react").Dispatch<import("react").SetStateAction<CharacterSummary[]>>;
  setActiveCharacterId: (id: string) => void;
  forceState: (newIntimacy: number | null, newMood: string | null) => Promise<void>;
  setSkin: () => Promise<void>;
  switchCharacter: (characterId: string) => Promise<void>;
  updateTraveler: (patch: Partial<TravelerConfig>) => void;
}

// ── Social Section ──────────────────────────────────────────────────

export interface SettingsSocialSection {
  updateCompanion: (patch: Partial<CompanionConfig>) => void;
  updateRoast: (patch: Partial<CompanionConfig["roast"]>) => void;
}

// ── Coding Agent Section ────────────────────────────────────────────

export interface SettingsCodingAgentSection {
  codingAgentSessions: CodingAgentSessionList | null;
  codingAgentSessionDetail: CodingAgentSessionDetail | null;
  codingAgentDiff: CodingAgentDiffSummary | null;
  codingAgentArtifacts: CodingAgentArtifactsResult | null;
  setCodingAgentSessions: import("react").Dispatch<import("react").SetStateAction<CodingAgentSessionList | null>>;
  refreshCodingAgentSessions: () => Promise<void>;
  inspectCodingAgentSession: (sessionId: string) => Promise<void>;
  startCodingAgentSession: () => void;
  cancelCodingAgentSession: (session: CodingAgentSession) => void;
  discardCodingAgentSession: (session: CodingAgentSession) => void;
  sendCodingAgentMessage: (session: CodingAgentSession) => void;
  approveCodingAgentStep: (session: CodingAgentSession, granted: boolean) => void;
}

// ── System Section ──────────────────────────────────────────────────

export interface SettingsSystemSection {
  readinessGate: ReadinessGate | null;
  tasks: TaskRecord[];
  actionPlans: ActionPlan[];
  schedulerJobs: SchedulerJob[];
  schedulerState: SchedulerState | null;
  proactiveOs: ProactiveOsSnapshot | null;
  diagnosticsBundle: DiagnosticsBundle | null;
  v3ReleaseGate: V3ReleaseGateSnapshot | null;
  setProactiveMode: (mode: ProactiveModeId) => Promise<void>;
  writeDiagnosticsBundle: () => Promise<void>;
  writeV3ReleaseEvidence: () => Promise<void>;
  runSchedulerJob: (id: string) => Promise<void>;
  enableSchedulerJob: (id: string) => Promise<void>;
  disableSchedulerJob: (id: string) => Promise<void>;
  tickScheduler: () => Promise<void>;
}

// ── Lumos Section ───────────────────────────────────────────────────

export interface SettingsLumosSection {
  lifeState: LifeStateSnapshot | null;
  lifeNarrative: LifeNarrativeSnapshot | null;
  environmentState: EnvironmentStateSnapshot | null;
  lifeIntents: LifeIntentSnapshot | null;
  internalMonologue: InternalMonologueSnapshot | null;
}
