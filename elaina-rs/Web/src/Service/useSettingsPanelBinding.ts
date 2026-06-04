import type {
  ActionPlan,
  CapabilityDescriptor,
  CharacterSummary,
  CodingAgentArtifactsResult,
  CodingAgentDiffSummary,
  CodingAgentSession,
  CodingAgentSessionDetail,
  CodingAgentSessionList,
  DiagnosticsBundle,
  InternalMonologueSnapshot,
  LifeIntentSnapshot,
  LifeStateSnapshot,
  LifeNarrativeSnapshot,
  EnvironmentStateSnapshot,
  MemoryProfile,
  ProactiveModeId,
  ProactiveOsSnapshot,
  ProviderDescriptor,
  PlatformSupportSnapshot,
  ReadinessGate,
  SchedulerJob,
  SchedulerState,
  SecurityAuditEntry,
  SecurityGrant,
  ServiceLogTail,
  TaskRecord,
  V3ReleaseGateSnapshot,
} from "./commandBus";
import type { RuntimeSnapshot } from "./runtimeSnapshot";
import type {
  ClearScopes,
  NewLoreDraft,
  RouteKey,
  SettingsTab,
} from "./settingsTypes";
import type {
  CompanionConfig,
  ModelRoute,
  ProviderConfig,
  TravelerConfig,
} from "./tts";
import { MODEL_PRESETS } from "./useSettingsController";
import type {
  SettingsPanelActions,
  SettingsPanelModel,
} from "../UI/SettingsPanel";

interface SettingsControllerForPanel {
  activeCharacterId: string;
  actionPlans: ActionPlan[];
  characters: CharacterSummary[];
  clearMemory: () => void;
  clearScopes: ClearScopes;
  deleteLore: (key: string) => void;
  deleteProvider: (name: string) => void;
  fetchingState: Record<string, boolean>;
  forceState: (newIntimacy: number | null, newMood: string | null) => void;
  handleFetchModels: (name: string, baseUrl: string, apiKey: string) => void;
  newLore: NewLoreDraft;
  memoryProfile: MemoryProfile | null;
  readinessGate: ReadinessGate | null;
  platformCompatibility: PlatformSupportSnapshot | null;
  schedulerJobs: SchedulerJob[];
  schedulerState: SchedulerState | null;
  proactiveOs: ProactiveOsSnapshot | null;
  diagnosticsBundle: DiagnosticsBundle | null;
  lifeState: LifeStateSnapshot | null;
  lifeNarrative: LifeNarrativeSnapshot | null;
  environmentState: EnvironmentStateSnapshot | null;
  lifeIntents: LifeIntentSnapshot | null;
  internalMonologue: InternalMonologueSnapshot | null;
  v3ReleaseGate: V3ReleaseGateSnapshot | null;
  codingAgentSessions: CodingAgentSessionList | null;
  codingAgentSessionDetail: CodingAgentSessionDetail | null;
  codingAgentDiff: CodingAgentDiffSummary | null;
  codingAgentArtifacts: CodingAgentArtifactsResult | null;
  refreshOsConsole: () => void;
  refreshCodingAgentSessions: () => void;
  inspectCodingAgentSession: (sessionId: string) => void;
  startCodingAgentSession: () => void;
  cancelCodingAgentSession: (session: CodingAgentSession) => void;
  discardCodingAgentSession: (session: CodingAgentSession) => void;
  sendCodingAgentMessage: (session: CodingAgentSession) => void;
  approveCodingAgentStep: (session: CodingAgentSession, granted: boolean) => void;
  runSchedulerJob: (id: string) => void;
  enableSchedulerJob: (id: string) => void;
  disableSchedulerJob: (id: string) => void;
  tickScheduler: () => void;
  setProactiveMode: (mode: ProactiveModeId) => void;
  writeDiagnosticsBundle: () => void;
  writeV3ReleaseEvidence: () => void;
  refreshTtsServiceStatus: () => void;
  registeredCapabilities: CapabilityDescriptor[];
  registeredProviders: ProviderDescriptor[];
  renameProvider: (oldName: string, newName: string) => void;
  routeModelOptions: (key: RouteKey) => string[];
  routeProviderOptions: (key: RouteKey) => string[];
  saveLore: () => void;
  saveRuntimeConfig: () => void;
  setClearScopes: (scopes: ClearScopes) => void;
  setNewLore: (lore: NewLoreDraft) => void;
  setSettingsTab: (tab: SettingsTab) => void;
  setSkin: () => void;
  settingsTab: SettingsTab;
  startAllTtsServices: () => void;
  startTtsService: (service: string) => void;
  switchCharacter: (characterId: string) => void;
  updateCompanion: (patch: Partial<CompanionConfig>) => void;
  updateTraveler: (patch: Partial<TravelerConfig>) => void;
  updateProvider: (name: string, patch: Partial<ProviderConfig>) => void;
  updateRoast: (patch: Partial<CompanionConfig["roast"]>) => void;
  updateRoute: (key: RouteKey, patch: Partial<ModelRoute>) => void;
  addProvider: (name: string) => void;
  selectTtsProvider: (provider: string) => void;
  securityAuditLog: SecurityAuditEntry[];
  securityGrants: SecurityGrant[];
  serviceLogTail: ServiceLogTail | null;
  tasks: TaskRecord[];
  stopTtsService: (service: string) => void;
  restartTtsService: (service: string) => void;
  recoverFailedTtsServices: () => void;
  readTtsServiceLogs: (service: string) => void;
  refreshSecurityAuditLog: () => void;
  grantSecurityCapability: (source: string, target: string, reason: string) => void;
  revokeSecurityCapability: (source: string, target: string) => void;
  handleSetEnvironmentPermission: (granted: boolean) => void;
  handleForceLifeTick: () => void;
  handleResetLifeState: () => void;
}

interface UseSettingsPanelBindingParams {
  onClose: () => void;
  onSetSelectedSkinPath: (path: string) => void;
  settings: SettingsControllerForPanel;
  showSettings: boolean;
  snapshot: RuntimeSnapshot;
}

export const useSettingsPanelBinding = ({
  onClose,
  onSetSelectedSkinPath,
  settings,
  showSettings,
  snapshot,
}: UseSettingsPanelBindingParams) => {
  const hash = window.location.hash.replace(/^#/, "");
  const searcher = new URLSearchParams(window.location.search);
  const windowTarget = hash || searcher.get("window") || "main";

  const model: SettingsPanelModel = {
    showSettings: showSettings || windowTarget === "settings",
    settingsTab: settings.settingsTab,
    runtimeConfig: snapshot.runtimeConfig,
    modelPresets: MODEL_PRESETS,
    skins: snapshot.skins,
    currentSkinPath: snapshot.currentSkinPath,
    selectedSkinPath: snapshot.selectedSkinPath,
    memoryCounts: snapshot.memoryCounts,
    clearScopes: settings.clearScopes,
    loreEntries: snapshot.loreEntries,
    newLore: settings.newLore,
    levelDesc: snapshot.levelDesc,
    currentMood: snapshot.currentMood,
    intimacy: snapshot.intimacy,
    ttsServices: snapshot.ttsServices,
    ttsServiceBusy: snapshot.ttsServiceBusy,
    registeredProviders: settings.registeredProviders,
    registeredCapabilities: settings.registeredCapabilities,
    fetchingState: settings.fetchingState,
    characters: settings.characters,
    activeCharacterId: settings.activeCharacterId,
    securityAuditLog: settings.securityAuditLog,
    securityGrants: settings.securityGrants,
    readinessGate: settings.readinessGate,
    platformCompatibility: settings.platformCompatibility,
    schedulerJobs: settings.schedulerJobs,
    schedulerState: settings.schedulerState,
    proactiveOs: settings.proactiveOs,
    diagnosticsBundle: settings.diagnosticsBundle,
    lifeState: settings.lifeState,
    lifeNarrative: settings.lifeNarrative,
    environmentState: settings.environmentState,
    lifeIntents: settings.lifeIntents,
    internalMonologue: settings.internalMonologue,
    v3ReleaseGate: settings.v3ReleaseGate,
    codingAgentSessions: settings.codingAgentSessions,
    codingAgentSessionDetail: settings.codingAgentSessionDetail,
    codingAgentDiff: settings.codingAgentDiff,
    codingAgentArtifacts: settings.codingAgentArtifacts,
    tasks: settings.tasks,
    actionPlans: settings.actionPlans,
    memoryProfile: settings.memoryProfile,
    serviceLogTail: settings.serviceLogTail,
  };

  const actions: SettingsPanelActions = {
    onClose,
    onSetSettingsTab: settings.setSettingsTab,
    onSetSelectedSkinPath,
    onSetClearScopes: settings.setClearScopes,
    onSetNewLore: settings.setNewLore,
    onUpdateRoute: settings.updateRoute,
    onRouteProviderOptions: settings.routeProviderOptions,
    onRouteModelOptions: settings.routeModelOptions,
    onUpdateProvider: settings.updateProvider,
    onAddProvider: settings.addProvider,
    onDeleteProvider: settings.deleteProvider,
    onRenameProvider: settings.renameProvider,
    onFetchModels: settings.handleFetchModels,
    onUpdateCompanion: settings.updateCompanion,
    onUpdateTraveler: settings.updateTraveler,
    onUpdateRoast: settings.updateRoast,
    onSaveRuntimeConfig: settings.saveRuntimeConfig,
    onSelectTtsProvider: settings.selectTtsProvider,
    onRefreshTtsServices: settings.refreshTtsServiceStatus,
    onStartAllTtsServices: settings.startAllTtsServices,
    onStartTtsService: settings.startTtsService,
    onStopTtsService: settings.stopTtsService,
    onRestartTtsService: settings.restartTtsService,
    onRecoverFailedTtsServices: settings.recoverFailedTtsServices,
    onReadTtsServiceLogs: settings.readTtsServiceLogs,
    onRefreshOsConsole: settings.refreshOsConsole,
    onRefreshCodingAgentSessions: settings.refreshCodingAgentSessions,
    onInspectCodingAgentSession: settings.inspectCodingAgentSession,
    onStartCodingAgentSession: settings.startCodingAgentSession,
    onCancelCodingAgentSession: settings.cancelCodingAgentSession,
    onDiscardCodingAgentSession: settings.discardCodingAgentSession,
    onSendCodingAgentMessage: settings.sendCodingAgentMessage,
    onApproveCodingAgentStep: settings.approveCodingAgentStep,
    onRunSchedulerJob: settings.runSchedulerJob,
    onEnableSchedulerJob: settings.enableSchedulerJob,
    onDisableSchedulerJob: settings.disableSchedulerJob,
    onTickScheduler: settings.tickScheduler,
    onSetProactiveMode: settings.setProactiveMode,
    onWriteDiagnosticsBundle: settings.writeDiagnosticsBundle,
    onWriteV3ReleaseEvidence: settings.writeV3ReleaseEvidence,
    onForceState: settings.forceState,
    onSetSkin: settings.setSkin,
    onQuitApp: () => {
      import("./commandBus").then(({ commandBus }) => commandBus.quitApp());
    },
    onClearMemory: settings.clearMemory,
    onSaveLore: settings.saveLore,
    onDeleteLore: settings.deleteLore,
    onSwitchCharacter: settings.switchCharacter,
    onRefreshSecurityAuditLog: settings.refreshSecurityAuditLog,
    onGrantSecurityCapability: settings.grantSecurityCapability,
    onRevokeSecurityCapability: settings.revokeSecurityCapability,
    onSetEnvironmentPermission: settings.handleSetEnvironmentPermission,
    onForceLifeTick: settings.handleForceLifeTick,
    onResetLifeState: settings.handleResetLifeState,
  };

  return {
    actions,
    model,
  };
};
