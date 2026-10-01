import type { SettingsSaveState } from "../Service/settings/settingsAutosave";
import { useState } from "react";
import type {
  RuntimeConfig,
  TtsServiceStatus,
  TtsProviderMatrixEntry,
} from "../Service/tts";
import type { SettingsTab } from "../Service/settingsTypes";
import type {
  ProviderDescriptor,
  CapabilityDescriptor,
  PlatformSupportSnapshot,
} from "../Service/commandBus";
import type {
  SettingsModelsSection,
  SettingsProvidersSection,
  SettingsTtsSection,
  SettingsMemorySection,
  SettingsSecuritySection,
  SettingsAppearanceSection,
  SettingsCodingAgentSection,
  SettingsSystemSection,
  SettingsLumosSection,
} from "../Service/settings/settingsSectionTypes";
import { SettingsTabGeneral } from "./Settings/SettingsTabGeneral";
import { SettingsTabMemory } from "./Settings/SettingsTabMemory";
import { SettingsTabAppearance } from "./Settings/SettingsTabAppearance";
import { SettingsTabSecurity } from "./Settings/SettingsTabSecurity";
import { SettingsTabCodingAgent } from "./Settings/SettingsTabCodingAgent";
import { SettingsTabLumosHub } from "./Settings/SettingsTabLumosHub";
import { SettingsTabSystemCore } from "./Settings/SettingsTabSystemCore";
import { SettingsTabExtensions } from "./Settings/SettingsTabExtensions";
import { SettingsTabSocialAccounts } from "./Settings/SettingsTabSocialAccounts";
import { useNavigationConfig } from "./Settings/useNavigationConfig";

// ── Shared data types (exported for the binding layer) ───────────────

interface MemoryCounts {
  dialogue_history: number;
  user_facts: number;
  episodic_milestones: number;
  world_book_total: number;
  world_book_custom: number;
  security_audit_log?: number;
  security_grants?: number;
}

interface LoreEntry {
  key: string;
  value: string;
  is_active: boolean;
  source: string;
  secondary_keys: string;
  priority: number;
  insertion_position: string;
  scan_depth: number;
  scope: string;
  match_mode: string;
  case_sensitive: boolean;
}

interface SkinOption {
  name: string;
  path: string;
}

// ── Domain sections ──────────────────────────────────────────────────

export interface SettingsSections {
  models: SettingsModelsSection;
  providers: SettingsProvidersSection;
  tts: SettingsTtsSection;
  memory: SettingsMemorySection;
  security: SettingsSecuritySection;
  appearance: SettingsAppearanceSection;
  codingAgent: SettingsCodingAgentSection;
  system: SettingsSystemSection;
  lumos: SettingsLumosSection;
}

// ── Runtime snapshot data (not owned by any section) ─────────────────

export interface SettingsRuntimeData {
  runtimeConfig: RuntimeConfig | null;
  modelPresets: Record<string, string[]>;
  skins: SkinOption[];
  currentSkinPath: string;
  selectedSkinPath: string;
  memoryCounts: MemoryCounts;
  loreEntries: LoreEntry[];
  levelDesc: string;
  currentMood: string;
  intimacy: number;
  ttsServices: TtsServiceStatus[];
  ttsServiceBusy: string | null;
}

// ── Controller-level actions and shared read-only state ──────────────

export interface SettingsControllerActions {
  onClose: () => void;
  onOpenLumosHandbook: () => void;
  onSetSettingsTab: (tab: SettingsTab) => void;
  onSetSelectedSkinPath: (path: string) => void;
  autoSaveState: SettingsSaveState;
  onRetryAutoSave: () => void;
  onQuitApp?: () => void;
  onRefreshAll: () => Promise<void>;
  onForceLifeTick: () => Promise<void>;
  onResetLifeState: () => Promise<void>;
}

interface SettingsPanelProps {
  sections: SettingsSections;
  runtime: SettingsRuntimeData;
  settingsTab: SettingsTab;
  noticeText?: string;
  registeredProviders: ProviderDescriptor[];
  registeredCapabilities: CapabilityDescriptor[];
  platformCompatibility: PlatformSupportSnapshot | null;
  ttsProviderMatrix: TtsProviderMatrixEntry[];
  actions: SettingsControllerActions;
}

// ── Conditional tab renderer ────────────────────────────────────────
// Only the active tab is rendered.

function renderTabContent(
  tab: SettingsTab,
  sections: SettingsSections,
  runtime: SettingsRuntimeData,
  developerMode: boolean,
  navigationProps: ReturnType<typeof useNavigationConfig>,
  registeredProviders: ProviderDescriptor[],
  registeredCapabilities: CapabilityDescriptor[],
  platformCompatibility: PlatformSupportSnapshot | null,
  ttsProviderMatrix: TtsProviderMatrixEntry[],
  controllerActions: SettingsControllerActions,
) {
  const {
    runtimeConfig, skins, currentSkinPath, selectedSkinPath,
    memoryCounts, loreEntries, levelDesc, currentMood,
    intimacy, ttsServices, ttsServiceBusy,
  } = runtime;

  const {
    models, providers, tts, memory, security, appearance,
    codingAgent, system, lumos,
  } = sections;

  switch (tab) {
    case "coding":
      return (
        <SettingsTabCodingAgent
          developerMode={developerMode}
          codingAgentSessions={codingAgent.codingAgentSessions}
          codingAgentSessionsStatus={codingAgent.codingAgentSessionsStatus}
          codingAgentSessionsError={codingAgent.codingAgentSessionsError}
          codingAgentSessionDetail={codingAgent.codingAgentSessionDetail}
          codingAgentDiff={codingAgent.codingAgentDiff}
          codingAgentArtifacts={codingAgent.codingAgentArtifacts}
          startSessionForm={codingAgent.startSessionForm}
          sendMessageForm={codingAgent.sendMessageForm}
          approveStepForm={codingAgent.approveStepForm}
          onRefreshCodingAgentSessions={codingAgent.refreshCodingAgentSessions}
          onInspectCodingAgentSession={codingAgent.inspectCodingAgentSession}
          onStartCodingAgentSession={codingAgent.openStartSessionForm}
          onCancelCodingAgentSession={codingAgent.cancelCodingAgentSession}
          onDiscardCodingAgentSession={codingAgent.discardCodingAgentSession}
          onSendCodingAgentMessage={codingAgent.openSendMessageForm}
          onApproveCodingAgentStep={codingAgent.openApproveStepForm}
          onSubmitStartSession={codingAgent.submitStartSession}
          onCloseStartSessionForm={codingAgent.closeStartSessionForm}
          onSubmitSendMessage={codingAgent.submitSendMessage}
          onCloseSendMessageForm={codingAgent.closeSendMessageForm}
          onSubmitApproveStep={codingAgent.submitApproveStep}
          onCloseApproveStepForm={codingAgent.closeApproveStepForm}
        />
      );

    case "life":
      return runtimeConfig ? (
        <SettingsTabLumosHub
          onOpenHandbook={controllerActions.onOpenLumosHandbook}
          developerMode={developerMode}
          runtimeConfig={runtimeConfig}
          environmentState={lumos.environmentState}
          lifeState={lumos.lifeState}
          lifeIntents={lumos.lifeIntents}
          internalMonologue={lumos.internalMonologue}
          lifeNarrative={lumos.lifeNarrative}
          onSetEnvironmentPermission={lumos.handleSetEnvironmentPermission}
          onForceLifeTick={controllerActions.onForceLifeTick}
          onResetLifeState={controllerActions.onResetLifeState}
          levelDesc={levelDesc}
          currentMood={currentMood}
          intimacy={intimacy}
          ttsServices={ttsServices}
          visualRoastGrant={lumos.visualRoastGrant}
          onUpdateCompanion={lumos.updateCompanion}
          onUpdateRoast={lumos.updateRoast}
          onToggleVisualRoastGrant={lumos.toggleVisualRoastGrant}
          onUpdateProactiveTopicResearch={lumos.updateProactiveTopicResearch}
          onUpdateTraveler={appearance.updateTraveler}
          onRefreshTtsServices={tts.refreshTtsServiceStatus}
          onForceMood={appearance.forceMood}
        />
      ) : null;

    case "system":
      return (
        <SettingsTabSystemCore
          developerMode={developerMode}
          readinessGate={system.readinessGate}
          platformCompatibility={platformCompatibility}
          activeCharacter={appearance.characters.find(c => c.id === appearance.activeCharacterId) || null}
          activeCharacterId={appearance.activeCharacterId}
          characters={appearance.characters}
          memoryCounts={memoryCounts}
          memoryProfile={memory.memoryProfile}
          schedulerState={system.schedulerState}
          schedulerJobs={system.schedulerJobs}
          autoSchedulerJobs={system.schedulerJobs.filter((job) => job.status === "enabled").length}
          diagnosticsBundle={system.diagnosticsBundle}
          v3ReleaseGate={system.v3ReleaseGate}
          ttsServices={ttsServices}
          ttsServiceBusy={ttsServiceBusy}
          serviceLogTail={tts.serviceLogTail}
          tasks={system.tasks}
          actionPlans={system.actionPlans}
          securityAuditLog={security.securityAuditLog}
          deniedSecurity={security.securityAuditLog.filter((e) => !e.allowed).length}
          securityGrants={security.securityGrants.map(g => g.target)}
          onTickScheduler={system.tickScheduler}
          onRunSchedulerJob={system.runSchedulerJob}
          onDisableSchedulerJob={system.disableSchedulerJob}
          onEnableSchedulerJob={system.enableSchedulerJob}
          onWriteDiagnosticsBundle={system.writeDiagnosticsBundle}
          onWriteV3ReleaseEvidence={system.writeV3ReleaseEvidence}
          onRefreshTtsServices={tts.refreshTtsServiceStatus}
          onRecoverFailedTtsServices={tts.recoverFailedTtsServices}
          onStopTtsService={tts.stopTtsService}
          onRestartTtsService={tts.restartTtsService}
          onReadTtsServiceLogs={tts.readTtsServiceLogs}
        />
      );

    case "models":
    case "preferences":
      return (
        <SettingsTabGeneral
          tab={tab}
          runtimeConfig={runtimeConfig}
          registeredProviders={registeredProviders}
          registeredCapabilities={registeredCapabilities}
          ttsProviderMatrix={ttsProviderMatrix || []}
          ttsActivationState={tts.activationState}
          voiceRuntimeMode={tts.runtimeMode}
          ttsServiceBusy={Boolean(ttsServiceBusy)}
          catalog={models.catalog}
          catalogLoading={models.catalogLoading}
          syncingState={models.syncingState}
          syncingAll={models.syncingAll}
          onUpdateRoute={models.updateRoute}
          onRouteModelGroups={models.routeModelGroups}
          onRouteModelOptions={models.routeModelOptions}
          onUpdateMemoryBudget={memory.updateBudget}
          onUpdateAgentLimit={memory.updateAgentLimit}
          onUpdateProvider={providers.updateProvider}
          onUpdateCompanion={lumos.updateCompanion}
          onAddProvider={providers.addProvider}
          onDeleteProvider={providers.deleteProvider}
          onRenameProvider={providers.renameProvider}
          onSyncProvider={models.syncProvider}
          onSyncAllProviders={models.syncAllProviders}
          onCommitManualModel={models.commitManualModel}
          catalogEntryFor={models.catalogEntryFor}
          getTtsCatalogEntry={models.getTtsCatalogEntry}
          onTtsCatalogChange={models.mergeTtsCatalog}
          onActivateTtsProvider={tts.activateTtsProvider}
          navigationProps={navigationProps}
        />
      );

    case "wardrobe":
      return (
        <SettingsTabAppearance
          skins={skins}
          currentSkinPath={currentSkinPath}
          selectedSkinPath={selectedSkinPath}
          onSetSelectedSkinPath={controllerActions.onSetSelectedSkinPath}
          onSetSkin={appearance.previewSkin}
          onRefreshSkinCache={appearance.refreshSkinCache}
          characters={appearance.characters}
          activeCharacterId={appearance.activeCharacterId}
          onSwitchCharacter={appearance.switchCharacter}
          wardrobeStatus={appearance.wardrobeStatus as any}
          wardrobeStatusText={appearance.wardrobeStatusText}
          profileDraft={appearance.profileDraft}
          profileStatus={appearance.profileStatus as any}
          profileErrorText={appearance.profileErrorText}
          currentProvider={appearance.currentProvider}
          onUpdateProfileDraft={appearance.updateProfileDraft}
          onUpdateProfileVoiceDraft={appearance.updateProfileVoiceDraft}
          onSaveOutfitProfile={appearance.saveOutfitProfile}
          onDiscardProfileDraft={appearance.discardProfileDraft}
        />
      );

    case "memory":
      return (
        <SettingsTabMemory
          memoryCounts={memoryCounts}
          clearScopes={memory.clearScopes}
          loreEntries={loreEntries}
          newLore={memory.newLore}
          onSetClearScopes={memory.setClearScopes}
          onSetNewLore={memory.setNewLore}
          onClearMemory={memory.clearMemory}
          onSaveLore={memory.saveLore}
          onDeleteLore={memory.deleteLore}
        />
      );

    case "security":
      return (
        <SettingsTabSecurity
          auditLog={security.securityAuditLog}
          auditCount={memoryCounts.security_audit_log ?? 0}
          grantCount={memoryCounts.security_grants ?? 0}
          grants={security.securityGrants}
          capabilities={registeredCapabilities}
          onRefresh={security.refreshSecurityAuditLog}
          onGrant={security.grantSecurityCapability}
          onRevoke={security.revokeSecurityCapability}
        />
      );

    case "extensions":
      return (
        <SettingsTabExtensions
          providers={registeredProviders}
          capabilities={registeredCapabilities}
          grants={security.securityGrants}
          onGrant={security.grantSecurityCapability}
          onRevoke={security.revokeSecurityCapability}
        />
      );

    case "social":
      return (
        <SettingsTabSocialAccounts
          onRefresh={controllerActions.onRefreshAll}
        />
      );

    default:
      return null;
  }
}

// ── Main component ──────────────────────────────────────────────────

export default function SettingsPanel(props: SettingsPanelProps) {
  const [developerMode, setDeveloperMode] = useState(false);
  const {
    sections, runtime, settingsTab, noticeText,
    registeredProviders, registeredCapabilities,
    platformCompatibility, ttsProviderMatrix, actions,
  } = props;
  const { runtimeConfig } = runtime;
  const navigationProps = useNavigationConfig(developerMode);

  if (!runtimeConfig) return null;

  const { chapters, getTabDef } = navigationProps;

  const currentTab = getTabDef(settingsTab);

  return (
    <div
      className="elaina-settings w-full h-full bg-[linear-gradient(135deg,rgba(20,13,33,0.88),rgba(32,20,48,0.76)_52%,rgba(15,10,28,0.86))] backdrop-blur-2xl border border-[var(--elaina-border-glass)] p-5 shadow-[0_12px_40px_rgba(0,0,0,0.65)] flex flex-col gap-4 relative text-[var(--elaina-text-main)] font-serif rounded-2xl overflow-hidden"
      onMouseDown={(event) => event.stopPropagation()}
    >
      <h3
        data-tauri-drag-region
        className="text-lg font-bold flex items-center justify-between border-b border-[var(--elaina-border-glass)] pb-3 text-[var(--elaina-gold)] drop-shadow-[0_0_8px_var(--elaina-gold-glow)] cursor-move select-none flex-wrap gap-2"
      >
        <div className="flex items-center gap-3" data-tauri-drag-region>
          <span className="text-[22px] animate-starShimmer" data-tauri-drag-region>✦</span>
          <span data-tauri-drag-region>星相仪</span>
          <span className="text-xs font-semibold text-[var(--elaina-text-muted)]" data-tauri-drag-region>
            魔女设定书
          </span>
        </div>
        <div className="flex items-center gap-4">
          <label className="flex items-center gap-1.5 cursor-pointer" data-no-drag>
            <div className="relative">
              <input
                id="settings-developer-mode"
                name="settings_developer_mode"
                type="checkbox"
                className="sr-only"
                checked={developerMode}
                onChange={(e) => setDeveloperMode(e.target.checked)}
              />
              <div className={`block w-8 h-4.5 rounded-full transition-colors ${developerMode ? "bg-rose-500" : "bg-black/40 border border-[var(--elaina-border-glass)]"}`}></div>
              <div className={`absolute left-0.5 top-0.5 bg-white w-3.5 h-3.5 rounded-full transition-transform ${developerMode ? "translate-x-3.5" : ""}`}></div>
            </div>
            <span className="text-[10px] font-bold text-[var(--elaina-text-muted)]">开发者模式</span>
          </label>
          <button
            onClick={actions.onClose}
            data-no-drag
            className="text-[var(--elaina-text-muted)] hover:text-white transition-colors text-2xl px-2 leading-none cursor-pointer"
          >
            ×
          </button>
        </div>
      </h3>

      <div className="grid min-h-0 flex-1 grid-cols-[230px_minmax(0,1fr)] gap-4">
        <aside className="min-h-0 overflow-y-auto rounded-2xl border border-white/10 bg-[#120d20]/55 p-3 shadow-[inset_0_0_24px_rgba(248,216,122,0.04)]">
          <div className="mb-3 rounded-xl border border-[var(--elaina-gold)]/20 bg-[var(--elaina-gold)]/10 px-3 py-2">
            <div className="text-xs font-bold text-[var(--elaina-gold)]">设定章节</div>
            <div className="text-[11px] leading-5 text-[var(--elaina-text-muted)]">像翻书一样切换，不把所有咒式摊在一页。</div>
          </div>
          <div className="flex flex-col gap-3">
            {chapters.map((chapter) => (
              <section key={chapter.title} className="flex flex-col gap-1.5">
                <div className="px-2">
                  <div className="text-[11px] font-bold tracking-[0.18em] text-[var(--elaina-gold)]/80">
                    {chapter.title}
                  </div>
                  <div className="text-[10px] text-[var(--elaina-text-muted)]">{chapter.hint}</div>
                </div>
                {chapter.tabs.map((tabKey) => {
                  const tabDef = getTabDef(tabKey);
                  const active = settingsTab === tabKey;
                  return (
                    <button
                      key={tabKey}
                      onClick={() => actions.onSetSettingsTab(tabKey)}
                      className={`group relative flex items-center gap-3 rounded-xl border px-3 py-2.5 text-left transition-all ${
                        active
                          ? "border-[var(--elaina-gold)]/60 bg-[linear-gradient(90deg,rgba(248,216,122,0.18),rgba(124,92,191,0.22))] text-white shadow-[0_0_18px_rgba(248,216,122,0.12)]"
                          : "border-transparent bg-white/[0.03] text-[var(--elaina-text-muted)] hover:border-white/15 hover:bg-white/[0.07] hover:text-white"
                      }`}
                    >
                      <span
                        className={`grid h-8 w-8 flex-shrink-0 place-items-center rounded-lg border text-sm ${
                          active
                            ? "border-[var(--elaina-gold)]/50 bg-black/20 text-[var(--elaina-gold)]"
                            : "border-white/10 bg-black/10 text-[var(--elaina-text-muted)]"
                        }`}
                      >
                        {tabDef.sigil}
                      </span>
                      <span className="min-w-0">
                        <span className="block truncate text-sm font-bold flex items-center gap-1.5">
                          {tabDef.label}
                          <span className="text-[9px] font-mono text-[var(--elaina-gold)]/50 uppercase scale-90 origin-left">
                            [{tabDef.key}]
                          </span>
                        </span>
                        <span className="block truncate text-[10px] opacity-75">{tabDef.hint || tabDef.subtitle}</span>
                      </span>
                    </button>
                  );
                })}
              </section>
            ))}
          </div>
        </aside>

        <main className="flex min-h-0 flex-col overflow-hidden rounded-2xl border border-white/10 bg-[#0f1428]/45 shadow-[inset_0_1px_0_rgba(255,255,255,0.06)]">
          <div className="flex items-center justify-between border-b border-white/10 px-5 py-4">
            <div>
              <div className="flex items-center gap-2 text-xl font-bold text-[var(--elaina-gold)]">
                <span>{currentTab.sigil}</span>
                <span>{currentTab.title}</span>
              </div>
              <div className="mt-1 text-xs leading-5 text-[var(--elaina-text-muted)]">{currentTab.subtitle}</div>
            </div>
            {runtimeConfig && (
              <div className="hidden rounded-full border border-emerald-300/25 bg-emerald-400/10 px-3 py-1 text-xs font-bold text-emerald-100 md:block">
                当前设定已载入
              </div>
            )}
          </div>

          <div key={settingsTab} className="min-h-0 flex-1 overflow-y-auto p-5 pr-4 scrollbar-none animate-fadeInUp">
            {renderTabContent(
              settingsTab, sections, runtime, developerMode, navigationProps,
              registeredProviders, registeredCapabilities,
              platformCompatibility, ttsProviderMatrix, actions,
            )}
          </div>
        </main>
      </div>

      {noticeText ? (
        <div
          className="pointer-events-none absolute bottom-[4.75rem] left-1/2 z-30 max-w-[80%] -translate-x-1/2 rounded-xl border border-[var(--elaina-border-glass)] bg-[#100b1d]/95 px-4 py-2 text-center text-xs font-semibold text-[var(--elaina-text-main)] shadow-xl"
          role="status"
        >
          {noticeText}
        </div>
      ) : null}

      <div className="relative z-20 flex border-t border-[var(--elaina-border-glass)] pt-4 mt-auto justify-between gap-3" data-no-drag>
        <div className="min-w-0 self-center text-xs" role="status" aria-live="polite">
          <span className={actions.autoSaveState.phase === "error" || actions.autoSaveState.phase === "invalid" ? "text-rose-200" : "text-[var(--elaina-text-muted)]"}>
            {actions.autoSaveState.message}
          </span>
          {actions.autoSaveState.phase === "error" && <button type="button" onClick={actions.onRetryAutoSave} className="ml-3 text-[var(--elaina-gold)] underline">重试</button>}
        </div>
        <div className="flex gap-2">
          {!platformCompatibility?.tray_online && actions.onQuitApp && (
            <button
              type="button"
              onClick={actions.onQuitApp}
              className="px-6 py-2 text-sm font-bold text-white bg-red-700/90 hover:bg-red-600 hover:scale-[1.02] active:scale-[0.98] rounded-xl transition-all duration-300 shadow-[0_4px_12px_rgba(220,38,38,0.3)] hover:shadow-[0_0_16px_rgba(239,68,68,0.5)] tracking-wider"
            >
              退出系统
              <span className="ml-2 text-xs opacity-75">退出</span>
            </button>
          )}
          <button
            type="button"
            onClick={actions.onClose}
            className="px-6 py-2 text-sm font-bold text-white bg-gradient-to-r from-[var(--elaina-primary)] to-[var(--elaina-primary-light)] hover:brightness-110 hover:scale-[1.02] active:scale-[0.98] rounded-xl transition-all duration-300 shadow-[0_4px_12px_rgba(124,92,191,0.4)] hover:shadow-[0_0_20px_rgba(196,168,245,0.6)] tracking-wider"
          >
            合上书本
            <span className="ml-2 text-xs opacity-75">关闭</span>
          </button>
        </div>
      </div>
    </div>
  );
}
