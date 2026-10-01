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
  MemoryProfile,
  ModelCatalogProvider,
  ModelCatalogSnapshot,
  ProactiveModeId,
  ProactiveOsSnapshot,
  ProactiveVisualRoastGrantState,
  ReadinessGate,
  SchedulerJob,
  SchedulerState,
  SecurityAuditEntry,
  SecurityGrant,
  ServiceLogTail,
  TaskRecord,
  V3ReleaseGateSnapshot,
} from "../commandBus";
import type { TtsServiceStatus, TtsModelCatalogEntry, TtsActivationState } from "../tts";
import type { VoiceRuntimeMode, VoiceRuntimeModeStatus } from "../tts";
import type { RouteKey } from "../settingsTypes";
import type { ModelChoiceGroup } from "./modelRoutePolicy";
import type {
  CompanionConfig,
  MemoryConfig,
  ModelRoute,
  ProviderConfig,
  ProactiveTopicResearchMode,
  TravelerConfig,
} from "../tts";
import type { WardrobeStatus } from "../../UI/Settings/SettingsTabAppearance";
import type { OutfitProfileData, ProfileEditorStatus } from "./appearanceSettings";
import type {
  StartSessionForm,
  SendMessageForm,
  ApproveStepForm,
} from "./codingAgentSettings";

// ── Models Section ──────────────────────────────────────────────────

export interface SettingsModelsSection {
  catalog: ModelCatalogSnapshot | null;
  catalogLoading: boolean;
  syncingState: Record<string, boolean>;
  syncingAll: boolean;
  loadCatalog: () => Promise<void>;
  catalogEntryFor: (provider: string) => ModelCatalogProvider | undefined;
  syncProvider: (provider: string) => Promise<void>;
  syncAllProviders: () => Promise<void>;
  commitManualModel: (provider: string, model: string) => Promise<void>;
  mergeTtsCatalog: (entries: TtsModelCatalogEntry[]) => void;
  updateRoute: (key: RouteKey, patch: Partial<ModelRoute>) => void;
  routeProviderOptions: (key: RouteKey) => string[];
  routeModelOptions: (key: RouteKey) => string[];
  routeModelGroups: (key: RouteKey) => ModelChoiceGroup[];
  routeModelWarnings: (key: RouteKey) => Record<string, string>;
  getTtsCatalogEntry: (provider: string) => TtsModelCatalogEntry | undefined;
}

// ── Providers Section ───────────────────────────────────────────────

export interface SettingsProvidersSection {
  updateProvider: (name: string, patch: Partial<ProviderConfig>) => void;
  addProvider: () => void;
  deleteProvider: (name: string) => void;
  renameProvider: (oldName: string, newName: string) => void;
}

// ── TTS Section ─────────────────────────────────────────────────────

export interface SettingsTtsSection {
  runtimeMode: VoiceRuntimeModeSection;
  serviceLogTail: ServiceLogTail | null;
  activationState: TtsActivationState | null;
  refreshTtsServiceStatus: () => Promise<TtsServiceStatus[]>;
  startAllTtsServices: () => Promise<void>;
  startTtsService: (service: string) => Promise<void>;
  stopTtsService: (service: string) => Promise<void>;
  restartTtsService: (service: string) => Promise<void>;
  recoverFailedTtsServices: () => Promise<void>;
  readTtsServiceLogs: (service: string) => Promise<void>;
  ensureCurrentTtsServiceReady: () => Promise<TtsServiceStatus | null>;
  selectTtsProvider: (provider: string) => Promise<void>;
  activateTtsProvider: (provider: string, model: string, language: string) => Promise<void>;
}

export interface VoiceRuntimeModeSection {
  status: VoiceRuntimeModeStatus | null;
  busy: boolean;
  error: string | null;
  refresh: (service: string) => Promise<void>;
  save: (mode: VoiceRuntimeMode, service: string) => Promise<void>;
  restart: (service: string) => Promise<void>;
}

// ── Memory Section ──────────────────────────────────────────────────

export interface SettingsMemorySection {
  updateBudget: (patch: Partial<MemoryConfig>) => void;
  updateAgentLimit: (limit: number) => void;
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
  wardrobeStatus: WardrobeStatus;
  wardrobeStatusText: string;
  hasWardrobePreview: boolean;
  profileDraft: OutfitProfileData | null;
  profileStatus: ProfileEditorStatus;
  profileErrorText: string;
  currentProvider: string;
  setCharacters: import("react").Dispatch<import("react").SetStateAction<CharacterSummary[]>>;
  setActiveCharacterId: (id: string) => void;
  forceMood: (newMood: string) => Promise<void>;
  previewSkin: (path: string) => Promise<void>;
  cancelWardrobePreview: () => Promise<void>;
  commitWardrobePreview: () => Promise<string>;
  refreshSkinCache: (path: string) => Promise<void>;
  switchCharacter: (characterId: string) => Promise<void>;
  updateTraveler: (patch: Partial<TravelerConfig>) => void;
  updateProfileDraft: (patch: Partial<OutfitProfileData>) => void;
  updateProfileVoiceDraft: (patch: Partial<NonNullable<OutfitProfileData["voice"]>>) => void;
  saveOutfitProfile: () => Promise<void>;
  discardProfileDraft: () => void;
}

// ── Coding Agent Section ────────────────────────────────────────────

export interface SettingsCodingAgentSection {
  codingAgentSessionsStatus: "unavailable" | "loading" | "ready" | "error";
  codingAgentSessionsError: string;
  codingAgentSessions: CodingAgentSessionList | null;
  codingAgentSessionDetail: CodingAgentSessionDetail | null;
  codingAgentDiff: CodingAgentDiffSummary | null;
  codingAgentArtifacts: CodingAgentArtifactsResult | null;
  startSessionForm: StartSessionForm | null;
  sendMessageForm: SendMessageForm | null;
  approveStepForm: ApproveStepForm | null;
  setCodingAgentSessions: import("react").Dispatch<import("react").SetStateAction<CodingAgentSessionList | null>>;
  refreshCodingAgentSessions: () => Promise<void>;
  inspectCodingAgentSession: (sessionId: string) => Promise<void>;
  cancelCodingAgentSession: (session: CodingAgentSession) => void;
  discardCodingAgentSession: (session: CodingAgentSession) => void;
  openStartSessionForm: () => void;
  closeStartSessionForm: () => void;
  submitStartSession: (form: StartSessionForm) => void;
  openSendMessageForm: (session: CodingAgentSession) => void;
  closeSendMessageForm: () => void;
  submitSendMessage: (form: SendMessageForm) => void;
  openApproveStepForm: (session: CodingAgentSession, granted: boolean) => void;
  closeApproveStepForm: () => void;
  submitApproveStep: (form: ApproveStepForm) => void;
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
  refreshSystem: () => Promise<void>;
}

// ── Lumos Section ───────────────────────────────────────────────────

export interface SettingsLumosSection {
  lifeState: LifeStateSnapshot | null;
  lifeNarrative: LifeNarrativeSnapshot | null;
  environmentState: EnvironmentStateSnapshot | null;
  lifeIntents: LifeIntentSnapshot | null;
  internalMonologue: InternalMonologueSnapshot | null;
  setEnvironmentState: import("react").Dispatch<import("react").SetStateAction<EnvironmentStateSnapshot | null>>;
  load: () => Promise<void>;
  handleSetEnvironmentPermission: (granted: boolean) => Promise<void>;
  updateCompanion: (patch: Partial<CompanionConfig>) => void;
  updateRoast: (patch: Partial<CompanionConfig["roast"]>) => void;
  visualRoastGrant: ProactiveVisualRoastGrantState | null;
  toggleVisualRoastGrant: (enabled: boolean) => void;
  updateProactiveTopicResearch: (mode: ProactiveTopicResearchMode) => void;
}
