import { useState } from "react";
import type {
  CompanionConfig,
  ModelRoute,
  ProviderConfig,
  RuntimeConfig,
  TtsServiceStatus,
  TtsModelCatalogEntry,
  TravelerConfig,
  TtsProviderMatrixEntry,
  TtsActivationState,
} from "../Service/tts";
import type { ClearScopes, NewLoreDraft, RouteKey, SettingsTab } from "../Service/settingsTypes";
import type {
  StartSessionForm,
  SendMessageForm,
  ApproveStepForm,
} from "../Service/settings/codingAgentSettings";
import type {
  ActionPlan,
  ProviderDescriptor,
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
  PlatformSupportSnapshot,
  ReadinessGate,
  SchedulerJob,
  SchedulerState,
  SecurityAuditEntry,
  SecurityGrant,
  ServiceLogTail,
  TaskRecord,
  V3ReleaseGateSnapshot,
} from "../Service/commandBus";
import { SettingsTabGeneral } from "./Settings/SettingsTabGeneral";
import { SettingsTabMemory } from "./Settings/SettingsTabMemory";
import { SettingsTabAppearance } from "./Settings/SettingsTabAppearance";
import StatusTab from "./StatusTab";
import { SettingsTabCompanion } from "./Settings/SettingsTabCompanion";
import { SettingsTabSecurity } from "./Settings/SettingsTabSecurity";
import { SettingsTabCodingAgent } from "./Settings/SettingsTabCodingAgent";
import { SettingsTabLumos } from "./Settings/SettingsTabLumos";
import { SettingsTabSystemCore } from "./Settings/SettingsTabSystemCore";
import { SettingsTabExtensions } from "./Settings/SettingsTabExtensions";
import { SettingsTabSocialAccounts } from "./Settings/SettingsTabSocialAccounts";
import { useNavigationConfig } from "./Settings/useNavigationConfig";

export interface MemoryCounts {
  dialogue_history: number;
  user_facts: number;
  episodic_milestones: number;
  world_book_total: number;
  world_book_custom: number;
  security_audit_log?: number;
  security_grants?: number;
}

export interface LoreEntry {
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

export interface SkinOption {
  name: string;
  path: string;
}

export interface SettingsPanelModel {
  showSettings: boolean;
  settingsTab: SettingsTab;
  runtimeConfig: RuntimeConfig | null;
  modelPresets: Record<string, string[]>;
  skins: SkinOption[];
  currentSkinPath: string;
  selectedSkinPath: string;
  memoryCounts: MemoryCounts;
  clearScopes: ClearScopes;
  loreEntries: LoreEntry[];
  newLore: NewLoreDraft;
  levelDesc: string;
  currentMood: string;
  intimacy: number;
  ttsServices: TtsServiceStatus[];
  ttsServiceBusy: string | null;
  registeredProviders: ProviderDescriptor[];
  registeredCapabilities: CapabilityDescriptor[];
  fetchingState: Record<string, boolean>;
  characters: CharacterSummary[];
  activeCharacterId: string;
  securityAuditLog: SecurityAuditEntry[];
  securityGrants: SecurityGrant[];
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
  startSessionForm: StartSessionForm | null;
  sendMessageForm: SendMessageForm | null;
  approveStepForm: ApproveStepForm | null;
  tasks: TaskRecord[];
  actionPlans: ActionPlan[];
  memoryProfile: MemoryProfile | null;
  serviceLogTail: ServiceLogTail | null;
  ttsProviderMatrix: TtsProviderMatrixEntry[];
  ttsActivationState: TtsActivationState | null;
  wardrobeStatus?: string;
  wardrobeStatusText?: string;
  // Outfit profile
  profileDraft?: {
    skin_prompt: string;
    description: string;
    voice?: {
      default_mood: string;
      speed: number;
      style_weight: number;
    } | null;
  } | null;
  profileStatus?: string;
  profileErrorText?: string;
  currentProvider?: string;
}

export interface SettingsPanelActions {
    onClose: () => void;
    onSetSettingsTab: (tab: SettingsTab) => void;
    onSetSelectedSkinPath: (path: string) => void;
    onSetClearScopes: (scopes: ClearScopes) => void;
    onSetNewLore: (lore: NewLoreDraft) => void;
    onUpdateRoute: (key: RouteKey, patch: Partial<ModelRoute>) => void;
    onRouteProviderOptions: (key: RouteKey) => string[];
    onRouteModelOptions: (key: RouteKey) => string[];
    onUpdateProvider: (name: string, patch: Partial<ProviderConfig>) => void;
    onAddProvider: (name: string) => void;
    onDeleteProvider: (name: string) => void;
    onRenameProvider: (oldName: string, newName: string) => void;
    onFetchModels: (name: string, baseUrl: string, apiKey: string) => void;
    onUpdateCompanion: (patch: Partial<CompanionConfig>) => void;
    onUpdateTraveler: (patch: Partial<TravelerConfig>) => void;
    onUpdateRoast: (patch: Partial<CompanionConfig["roast"]>) => void;
    onSaveRuntimeConfig: () => void;
    onSelectTtsProvider: (provider: string) => void;
    onActivateTtsProvider: (provider: string, model: string, language: string) => void;
    onRefreshTtsServices: () => void;
    onStartAllTtsServices: () => void;
    onStartTtsService: (service: string) => void;
    onStopTtsService: (service: string) => void;
    onRestartTtsService: (service: string) => void;
    onRecoverFailedTtsServices: () => void;
    onReadTtsServiceLogs: (service: string) => void;
    onRefreshOsConsole: () => void;
    onRefreshCodingAgentSessions: () => void;
    onInspectCodingAgentSession: (sessionId: string) => void;
    onStartCodingAgentSession: () => void;
    onCancelCodingAgentSession: (session: CodingAgentSession) => void;
    onDiscardCodingAgentSession: (session: CodingAgentSession) => void;
    onSendCodingAgentMessage: (session: CodingAgentSession) => void;
    onApproveCodingAgentStep: (session: CodingAgentSession, granted: boolean) => void;
    onSubmitStartSession: (form: StartSessionForm) => void;
    onCloseStartSessionForm: () => void;
    onSubmitSendMessage: (form: SendMessageForm) => void;
    onCloseSendMessageForm: () => void;
    onSubmitApproveStep: (form: ApproveStepForm) => void;
    onCloseApproveStepForm: () => void;
    onRunSchedulerJob: (id: string) => void;
    onEnableSchedulerJob: (id: string) => void;
    onDisableSchedulerJob: (id: string) => void;
    onTickScheduler: () => void;
    onSetProactiveMode: (mode: ProactiveModeId) => void;
    onWriteDiagnosticsBundle: () => void;
    onWriteV3ReleaseEvidence: () => void;
    onForceState: (newIntimacy: number | null, newMood: string | null) => void;
    onSetSkin: (path: string) => void;
    onRefreshSkinCache: (path: string) => Promise<void>;
    onClearMemory: () => void;
    onSaveLore: () => void;
    onDeleteLore: (key: string) => void;
    onSwitchCharacter: (characterId: string) => void;
    onRefreshSecurityAuditLog: () => void;
    onGrantSecurityCapability: (source: string, target: string, reason: string) => void;
    onRevokeSecurityCapability: (source: string, target: string) => void;
    onSetEnvironmentPermission: (granted: boolean) => void;
    onForceLifeTick: () => void;
    onResetLifeState: () => void;
    onQuitApp?: () => void;
    // Outfit profile
    onUpdateProfileDraft?: (patch: Partial<{ skin_prompt: string; description: string }>) => void;
    onUpdateProfileVoiceDraft?: (patch: Partial<{ default_mood: string; speed: number; style_weight: number }>) => void;
    onSaveOutfitProfile?: () => void;
    onDiscardProfileDraft?: () => void;
    getTtsCatalogEntry: (provider: string) => TtsModelCatalogEntry | undefined;
}

interface SettingsPanelProps {
  actions: SettingsPanelActions;
  model: SettingsPanelModel;
}

// ── Conditional tab renderer ────────────────────────────────────────
// Only the active tab is rendered — no more "render all, return null" pattern.

function renderTabContent(
  tab: SettingsTab,
  model: SettingsPanelModel,
  actions: SettingsPanelActions,
  developerMode: boolean,
  navigationProps: ReturnType<typeof useNavigationConfig>,
) {
  const {
    runtimeConfig, skins, currentSkinPath, selectedSkinPath,
    memoryCounts, clearScopes, loreEntries, newLore, levelDesc, currentMood,
    intimacy, ttsServices, ttsServiceBusy, registeredProviders, registeredCapabilities,
    fetchingState, characters, activeCharacterId, securityAuditLog, securityGrants,
    readinessGate, platformCompatibility, schedulerJobs, schedulerState,
    diagnosticsBundle, lifeState, lifeNarrative, environmentState, lifeIntents,
    internalMonologue, v3ReleaseGate, codingAgentSessions, codingAgentSessionDetail,
    codingAgentDiff, codingAgentArtifacts, tasks, actionPlans, memoryProfile,
    serviceLogTail, settingsTab,
  } = model;

  switch (tab) {
    case "coding":
      return (
        <SettingsTabCodingAgent
          settingsTab={settingsTab}
          developerMode={developerMode}
          codingAgentSessions={codingAgentSessions}
          codingAgentSessionDetail={codingAgentSessionDetail}
          codingAgentDiff={codingAgentDiff}
          codingAgentArtifacts={codingAgentArtifacts}
          startSessionForm={model.startSessionForm}
          sendMessageForm={model.sendMessageForm}
          approveStepForm={model.approveStepForm}
          onRefreshCodingAgentSessions={actions.onRefreshCodingAgentSessions}
          onInspectCodingAgentSession={actions.onInspectCodingAgentSession}
          onStartCodingAgentSession={actions.onStartCodingAgentSession}
          onCancelCodingAgentSession={actions.onCancelCodingAgentSession}
          onDiscardCodingAgentSession={actions.onDiscardCodingAgentSession}
          onSendCodingAgentMessage={actions.onSendCodingAgentMessage}
          onApproveCodingAgentStep={actions.onApproveCodingAgentStep}
          onSubmitStartSession={actions.onSubmitStartSession}
          onCloseStartSessionForm={actions.onCloseStartSessionForm}
          onSubmitSendMessage={actions.onSubmitSendMessage}
          onCloseSendMessageForm={actions.onCloseSendMessageForm}
          onSubmitApproveStep={actions.onSubmitApproveStep}
          onCloseApproveStepForm={actions.onCloseApproveStepForm}
        />
      );

    case "life":
      return (
        <SettingsTabLumos
          settingsTab={settingsTab}
          developerMode={developerMode}
          environmentState={environmentState}
          lifeState={lifeState}
          lifeIntents={lifeIntents}
          internalMonologue={internalMonologue}
          lifeNarrative={lifeNarrative}
          onSetEnvironmentPermission={actions.onSetEnvironmentPermission}
          onForceLifeTick={actions.onForceLifeTick}
          onResetLifeState={actions.onResetLifeState}
        />
      );

    case "system":
      return (
        <SettingsTabSystemCore
          settingsTab={settingsTab}
          developerMode={developerMode}
          readinessGate={readinessGate}
          platformCompatibility={platformCompatibility}
          activeCharacter={characters.find(c => c.id === activeCharacterId) || null}
          activeCharacterId={activeCharacterId}
          characters={characters}
          memoryCounts={memoryCounts}
          memoryProfile={memoryProfile}
          schedulerState={schedulerState}
          schedulerJobs={schedulerJobs}
          autoSchedulerJobs={schedulerJobs.filter((job) => job.status === "enabled").length}
          diagnosticsBundle={diagnosticsBundle}
          v3ReleaseGate={v3ReleaseGate}
          ttsServices={ttsServices}
          ttsServiceBusy={ttsServiceBusy}
          serviceLogTail={serviceLogTail}
          tasks={tasks}
          actionPlans={actionPlans}
          securityAuditLog={securityAuditLog}
          deniedSecurity={securityAuditLog.filter((e) => !e.allowed).length}
          securityGrants={securityGrants.map(g => g.target)}
          onTickScheduler={actions.onTickScheduler}
          onRunSchedulerJob={actions.onRunSchedulerJob}
          onDisableSchedulerJob={actions.onDisableSchedulerJob}
          onEnableSchedulerJob={actions.onEnableSchedulerJob}
          onWriteDiagnosticsBundle={actions.onWriteDiagnosticsBundle}
          onWriteV3ReleaseEvidence={actions.onWriteV3ReleaseEvidence}
          onRefreshTtsServices={actions.onRefreshTtsServices}
          onRecoverFailedTtsServices={actions.onRecoverFailedTtsServices}
          onStopTtsService={actions.onStopTtsService}
          onRestartTtsService={actions.onRestartTtsService}
          onReadTtsServiceLogs={actions.onReadTtsServiceLogs}
        />
      );

    case "models":
    case "providers":
    case "preferences":
      return (
        <SettingsTabGeneral
          settingsTab={settingsTab}
          runtimeConfig={runtimeConfig}
          registeredProviders={registeredProviders}
          registeredCapabilities={registeredCapabilities}
          ttsProviderMatrix={model.ttsProviderMatrix || []}
          ttsActivationState={model.ttsActivationState}
          onUpdateRoute={actions.onUpdateRoute}
          onRouteProviderOptions={actions.onRouteProviderOptions}
          onRouteModelOptions={actions.onRouteModelOptions}
          onUpdateProvider={actions.onUpdateProvider}
          onUpdateCompanion={actions.onUpdateCompanion}
          onUpdateTraveler={actions.onUpdateTraveler}
          fetchingState={fetchingState}
          onAddProvider={actions.onAddProvider}
          onDeleteProvider={actions.onDeleteProvider}
          onRenameProvider={actions.onRenameProvider}
          onFetchModels={actions.onFetchModels}
          getTtsCatalogEntry={actions.getTtsCatalogEntry}
          onActivateTtsProvider={actions.onActivateTtsProvider}
          navigationProps={navigationProps}
        />
      );

    case "companion":
      return runtimeConfig ? (
        <SettingsTabCompanion
          settingsTab={settingsTab}
          runtimeConfig={runtimeConfig}
          onUpdateCompanion={actions.onUpdateCompanion}
          onUpdateRoast={actions.onUpdateRoast}
        />
      ) : null;

    case "status":
      return (
        <StatusTab
          levelDesc={levelDesc}
          currentMood={currentMood}
          intimacy={intimacy}
          ttsServices={ttsServices}
          activeTtsProvider={runtimeConfig?.tts_primary.provider}
          onRefreshTtsServices={actions.onRefreshTtsServices}
          onForceState={actions.onForceState}
        />
      );

    case "wardrobe":
      return (
        <SettingsTabAppearance
          settingsTab={settingsTab}
          skins={skins}
          currentSkinPath={currentSkinPath}
          selectedSkinPath={selectedSkinPath}
          onSetSelectedSkinPath={actions.onSetSelectedSkinPath}
          onSetSkin={actions.onSetSkin}
          onRefreshSkinCache={actions.onRefreshSkinCache}
          characters={characters}
          activeCharacterId={activeCharacterId}
          onSwitchCharacter={actions.onSwitchCharacter}
          wardrobeStatus={model.wardrobeStatus as any}
          wardrobeStatusText={model.wardrobeStatusText}
          profileDraft={model.profileDraft}
          profileStatus={model.profileStatus as any}
          profileErrorText={model.profileErrorText}
          currentProvider={model.currentProvider}
          onUpdateProfileDraft={actions.onUpdateProfileDraft}
          onUpdateProfileVoiceDraft={actions.onUpdateProfileVoiceDraft}
          onSaveOutfitProfile={actions.onSaveOutfitProfile}
          onDiscardProfileDraft={actions.onDiscardProfileDraft}
        />
      );

    case "memory":
      return (
        <SettingsTabMemory
          settingsTab={settingsTab}
          memoryCounts={memoryCounts}
          clearScopes={clearScopes}
          loreEntries={loreEntries}
          newLore={newLore}
          onSetClearScopes={actions.onSetClearScopes}
          onSetNewLore={actions.onSetNewLore}
          onClearMemory={actions.onClearMemory}
          onSaveLore={actions.onSaveLore}
          onDeleteLore={actions.onDeleteLore}
        />
      );

    case "security":
      return (
        <SettingsTabSecurity
          settingsTab={settingsTab}
          auditLog={securityAuditLog}
          auditCount={memoryCounts.security_audit_log ?? 0}
          grantCount={memoryCounts.security_grants ?? 0}
          grants={securityGrants}
          capabilities={registeredCapabilities}
          onRefresh={actions.onRefreshSecurityAuditLog}
          onGrant={actions.onGrantSecurityCapability}
          onRevoke={actions.onRevokeSecurityCapability}
        />
      );

    case "extensions":
      return (
        <SettingsTabExtensions
          settingsTab={settingsTab}
          providers={registeredProviders}
          capabilities={registeredCapabilities}
          grants={securityGrants}
          onGrant={actions.onGrantSecurityCapability}
          onRevoke={actions.onRevokeSecurityCapability}
        />
      );

    case "social":
      return (
        <SettingsTabSocialAccounts
          settingsTab={settingsTab}
          onRefresh={actions.onRefreshOsConsole}
        />
      );

    default:
      return null;
  }
}

// ── Main component ──────────────────────────────────────────────────

export default function SettingsPanel(props: SettingsPanelProps) {
  const [developerMode, setDeveloperMode] = useState(false);
  const { actions, model } = props;
  const {
    showSettings, settingsTab, runtimeConfig, platformCompatibility,
  } = model;

  if (!showSettings) return null;

  const navigationProps = useNavigationConfig(developerMode);
  const { chapters, getTabDef } = navigationProps;

  const currentTab = getTabDef(settingsTab);

  return (
    <div
      className="w-full h-full bg-[linear-gradient(135deg,rgba(20,13,33,0.88),rgba(32,20,48,0.76)_52%,rgba(15,10,28,0.86))] backdrop-blur-2xl border border-[var(--elaina-border-glass)] p-5 shadow-[0_12px_40px_rgba(0,0,0,0.65)] flex flex-col gap-4 relative text-[var(--elaina-text-main)] font-serif rounded-2xl overflow-hidden"
      onMouseDown={(event) => event.stopPropagation()}
    >
      <h3
        data-tauri-drag-region
        className="text-lg font-bold flex items-center justify-between border-b border-[var(--elaina-border-glass)] pb-3 text-[var(--elaina-gold)] drop-shadow-[0_0_8px_var(--elaina-gold-glow)] cursor-move select-none"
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
            {renderTabContent(settingsTab, model, actions, developerMode, navigationProps)}
          </div>
        </main>
      </div>

      <div className="flex border-t border-[var(--elaina-border-glass)] pt-4 mt-auto justify-between gap-3">
        <button
          onClick={actions.onSaveRuntimeConfig}
          disabled={!runtimeConfig}
          className="px-6 py-2 text-sm font-bold text-white bg-emerald-600/90 hover:bg-emerald-500 hover:scale-[1.02] active:scale-[0.98] disabled:opacity-50 disabled:hover:scale-100 rounded-xl transition-all duration-300 shadow-[0_4px_12px_rgba(5,150,105,0.3)] hover:shadow-[0_0_16px_rgba(16,185,129,0.5)] tracking-wider"
        >
          铭刻设定
          <span className="ml-2 text-xs opacity-75">保存</span>
        </button>
        <div className="flex gap-2">
          {!platformCompatibility?.tray_online && actions.onQuitApp && (
            <button
              onClick={actions.onQuitApp}
              className="px-6 py-2 text-sm font-bold text-white bg-red-700/90 hover:bg-red-600 hover:scale-[1.02] active:scale-[0.98] rounded-xl transition-all duration-300 shadow-[0_4px_12px_rgba(220,38,38,0.3)] hover:shadow-[0_0_16px_rgba(239,68,68,0.5)] tracking-wider"
            >
              退出系统
              <span className="ml-2 text-xs opacity-75">退出</span>
            </button>
          )}
          <button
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
