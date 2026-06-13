import { useCallback } from "react";
import { MODEL_PRESETS } from "./useSettingsController";
import type {
  SettingsPanelActions,
  SettingsPanelModel,
} from "../UI/SettingsPanel";
import type { useSettingsController } from "./useSettingsController";

type SettingsController = ReturnType<typeof useSettingsController>;

interface UseSettingsPanelBindingParams {
  onClose: () => void;
  onSetSelectedSkinPath: (path: string) => void;
  settings: SettingsController;
  showSettings: boolean;
  snapshot: import("./runtimeSnapshot").RuntimeSnapshot;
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

  // Close coordinator handles preview cancellation and terminal destruction.
  // This binding only routes to the coordinator — no duplicate cancellation.
  const handleClose = useCallback(() => {
    onClose();
  }, [onClose]);

  const model: SettingsPanelModel = {
    showSettings: showSettings || windowTarget === "settings",
    settingsTab: settings.settingsTab,
    runtimeConfig: snapshot.runtimeConfig,
    modelPresets: MODEL_PRESETS,
    skins: snapshot.skins,
    currentSkinPath: snapshot.currentSkinPath,
    selectedSkinPath: snapshot.selectedSkinPath,
    memoryCounts: snapshot.memoryCounts,
    clearScopes: settings.memory.clearScopes,
    loreEntries: snapshot.loreEntries,
    newLore: settings.memory.newLore,
    levelDesc: snapshot.levelDesc,
    currentMood: snapshot.currentMood,
    intimacy: snapshot.intimacy,
    ttsServices: snapshot.ttsServices,
    ttsServiceBusy: snapshot.ttsServiceBusy,
    registeredProviders: settings.registeredProviders,
    registeredCapabilities: settings.registeredCapabilities,
    fetchingState: settings.models.fetchingState,
    characters: settings.appearance.characters,
    activeCharacterId: settings.appearance.activeCharacterId,
    securityAuditLog: settings.security.securityAuditLog,
    securityGrants: settings.security.securityGrants,
    readinessGate: settings.system.readinessGate,
    platformCompatibility: settings.platformCompatibility,
    schedulerJobs: settings.system.schedulerJobs,
    schedulerState: settings.system.schedulerState,
    proactiveOs: settings.system.proactiveOs,
    diagnosticsBundle: settings.system.diagnosticsBundle,
    lifeState: settings.lumos.lifeState,
    lifeNarrative: settings.lumos.lifeNarrative,
    environmentState: settings.lumos.environmentState,
    lifeIntents: settings.lumos.lifeIntents,
    internalMonologue: settings.lumos.internalMonologue,
    v3ReleaseGate: settings.system.v3ReleaseGate,
    codingAgentSessions: settings.codingAgent.codingAgentSessions,
    codingAgentSessionDetail: settings.codingAgent.codingAgentSessionDetail,
    codingAgentDiff: settings.codingAgent.codingAgentDiff,
    codingAgentArtifacts: settings.codingAgent.codingAgentArtifacts,
    startSessionForm: settings.codingAgent.startSessionForm,
    sendMessageForm: settings.codingAgent.sendMessageForm,
    approveStepForm: settings.codingAgent.approveStepForm,
    tasks: settings.system.tasks,
    actionPlans: settings.system.actionPlans,
    memoryProfile: settings.memory.memoryProfile,
    serviceLogTail: settings.tts.serviceLogTail,
    ttsProviderMatrix: settings.ttsProviderMatrix,
    ttsActivationState: settings.tts.activationState,
    wardrobeStatus: settings.appearance.wardrobeStatus,
    wardrobeStatusText: settings.appearance.wardrobeStatusText,
    // Outfit profile
    profileDraft: settings.appearance.profileDraft,
    profileStatus: settings.appearance.profileStatus,
    profileErrorText: settings.appearance.profileErrorText,
    currentProvider: settings.appearance.currentProvider,
  };

  const actions: SettingsPanelActions = {
    onClose: handleClose,
    onSetSettingsTab: settings.setSettingsTab,
    onSetSelectedSkinPath,
    onSetClearScopes: settings.memory.setClearScopes,
    onSetNewLore: settings.memory.setNewLore,
    onUpdateRoute: settings.models.updateRoute,
    onRouteProviderOptions: settings.models.routeProviderOptions,
    onRouteModelOptions: settings.models.routeModelOptions,
    onUpdateProvider: settings.providers.updateProvider,
    onAddProvider: settings.providers.addProvider,
    onDeleteProvider: settings.providers.deleteProvider,
    onRenameProvider: settings.providers.renameProvider,
    onFetchModels: settings.models.handleFetchModels,
    onUpdateCompanion: settings.social.updateCompanion,
    onUpdateTraveler: settings.appearance.updateTraveler,
    onUpdateRoast: settings.social.updateRoast,
    onSaveRuntimeConfig: settings.saveRuntimeConfig,
    onSelectTtsProvider: settings.tts.selectTtsProvider,
    onActivateTtsProvider: settings.tts.activateTtsProvider,
    onRefreshTtsServices: settings.tts.refreshTtsServiceStatus,
    onStartAllTtsServices: settings.tts.startAllTtsServices,
    onStartTtsService: settings.tts.startTtsService,
    onStopTtsService: settings.tts.stopTtsService,
    onRestartTtsService: settings.tts.restartTtsService,
    onRecoverFailedTtsServices: settings.tts.recoverFailedTtsServices,
    onReadTtsServiceLogs: settings.tts.readTtsServiceLogs,
    onRefreshOsConsole: settings.refreshAll,
    onRefreshCodingAgentSessions: settings.codingAgent.refreshCodingAgentSessions,
    onInspectCodingAgentSession: settings.codingAgent.inspectCodingAgentSession,
    onStartCodingAgentSession: settings.codingAgent.openStartSessionForm,
    onCancelCodingAgentSession: settings.codingAgent.cancelCodingAgentSession,
    onDiscardCodingAgentSession: settings.codingAgent.discardCodingAgentSession,
    onSendCodingAgentMessage: settings.codingAgent.openSendMessageForm,
    onApproveCodingAgentStep: settings.codingAgent.openApproveStepForm,
    onSubmitStartSession: settings.codingAgent.submitStartSession,
    onCloseStartSessionForm: settings.codingAgent.closeStartSessionForm,
    onSubmitSendMessage: settings.codingAgent.submitSendMessage,
    onCloseSendMessageForm: settings.codingAgent.closeSendMessageForm,
    onSubmitApproveStep: settings.codingAgent.submitApproveStep,
    onCloseApproveStepForm: settings.codingAgent.closeApproveStepForm,
    onRunSchedulerJob: settings.system.runSchedulerJob,
    onEnableSchedulerJob: settings.system.enableSchedulerJob,
    onDisableSchedulerJob: settings.system.disableSchedulerJob,
    onTickScheduler: settings.system.tickScheduler,
    onSetProactiveMode: settings.system.setProactiveMode,
    onWriteDiagnosticsBundle: settings.system.writeDiagnosticsBundle,
    onWriteV3ReleaseEvidence: settings.system.writeV3ReleaseEvidence,
    onForceState: settings.appearance.forceState,
    onSetSkin: settings.appearance.previewSkin,
    onRefreshSkinCache: settings.appearance.refreshSkinCache,
    onQuitApp: () => {
      import("./commandBus").then(({ commandBus }) => commandBus.quitApp());
    },
    onClearMemory: settings.memory.clearMemory,
    onSaveLore: settings.memory.saveLore,
    onDeleteLore: settings.memory.deleteLore,
    onSwitchCharacter: settings.appearance.switchCharacter,
    onUpdateProfileDraft: settings.appearance.updateProfileDraft,
    onUpdateProfileVoiceDraft: settings.appearance.updateProfileVoiceDraft,
    onSaveOutfitProfile: settings.appearance.saveOutfitProfile,
    onDiscardProfileDraft: settings.appearance.discardProfileDraft,
    onRefreshSecurityAuditLog: settings.security.refreshSecurityAuditLog,
    onGrantSecurityCapability: settings.security.grantSecurityCapability,
    onRevokeSecurityCapability: settings.security.revokeSecurityCapability,
    onSetEnvironmentPermission: settings.lumos.handleSetEnvironmentPermission,
    onForceLifeTick: settings.handleForceLifeTick,
    onResetLifeState: settings.handleResetLifeState,
    getTtsCatalogEntry: settings.models.getTtsCatalogEntry,
  };

  return {
    actions,
    model,
  };
};
