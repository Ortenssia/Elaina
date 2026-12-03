import type { SettingsSaveState } from "../Service/settings/settingsAutosave";
import { useState } from "react";
import type { TtsProviderMatrixEntry } from "../Service/tts";
import type { RuntimeSnapshot } from "../Service/runtimeSnapshot";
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
  SettingsSystemSection,
  SettingsLumosSection,
} from "../Service/settings/settingsSectionTypes";
import { SettingsTabGeneral } from "./Settings/SettingsTabGeneral";
import { SettingsTabMemory } from "./Settings/SettingsTabMemory";
import { SettingsTabAppearance } from "./Settings/SettingsTabAppearance";
import { SettingsTabSecurity } from "./Settings/SettingsTabSecurity";
import { SettingsTabLumosHub } from "./Settings/SettingsTabLumosHub";
import { SettingsTabSystemCore } from "./Settings/SettingsTabSystemCore";
import { SettingsTabExtensions } from "./Settings/SettingsTabExtensions";
import { SettingsTabSocialAccounts } from "./Settings/SettingsTabSocialAccounts";
import { useNavigationConfig } from "./Settings/useNavigationConfig";

// ── Domain sections ──────────────────────────────────────────────────

export interface SettingsSections {
  models: SettingsModelsSection;
  providers: SettingsProvidersSection;
  tts: SettingsTtsSection;
  memory: SettingsMemorySection;
  security: SettingsSecuritySection;
  appearance: SettingsAppearanceSection;
  system: SettingsSystemSection;
  lumos: SettingsLumosSection;
}

// ── Runtime snapshot data (not owned by any section) ─────────────────

export interface SettingsRuntimeData extends RuntimeSnapshot {
  modelPresets: Record<string, string[]>;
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
    system, lumos,
  } = sections;

  switch (tab) {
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
          memoryCounts={memoryCounts}
          memoryProfile={memory.memoryProfile}
          schedulerState={system.schedulerState}
          schedulerJobs={system.schedulerJobs}
          autoSchedulerJobs={system.schedulerJobs.filter((job) => job.status === "enabled").length}
          diagnosticsBundle={system.diagnosticsBundle}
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
      className="elaina-settings w-full h-full bg-[#141821] border border-[#2B3548] p-5 shadow-[0_18px_48px_rgba(6,10,18,0.68)] flex flex-col gap-4 relative text-[var(--elaina-text-main)] font-sans rounded-2xl overflow-hidden"
      onMouseDown={(event) => event.stopPropagation()}
    >
      <h3
        data-tauri-drag-region
        className="text-lg font-bold flex items-center justify-between border-b border-[#2B3548] pb-3 text-[#E6ECF7] cursor-move select-none flex-wrap gap-2"
      >
        <div className="flex items-center gap-3" data-tauri-drag-region>
          <span className="text-[20px] text-[#6B9CE8]" data-tauri-drag-region>✦</span>
          <span data-tauri-drag-region>星相仪</span>
          <span className="text-xs font-medium text-[#8C9AB2]" data-tauri-drag-region>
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
              <div className={`block w-8 h-4.5 rounded-full transition-colors ${developerMode ? "bg-[#3B6CC4]" : "bg-[#222938] border border-[#354159]"}`}></div>
              <div className={`absolute left-0.5 top-0.5 bg-[#EDF2FA] w-3.5 h-3.5 rounded-full transition-transform ${developerMode ? "translate-x-3.5" : ""}`}></div>
            </div>
            <span className="text-[10.5px] font-medium text-[#8C9AB2]">开发者模式</span>
          </label>
          <button
            onClick={actions.onClose}
            data-no-drag
            className="text-[#8C9AB2] hover:text-[#F4F7FC] transition-colors text-2xl px-2 leading-none cursor-pointer"
          >
            ×
          </button>
        </div>
      </h3>

      <div className="grid min-h-0 flex-1 grid-cols-[230px_minmax(0,1fr)] gap-4">
        <aside className="min-h-0 overflow-y-auto rounded-2xl border border-[#273042] bg-[#1A1F2B] p-3">
          <div className="mb-3 rounded-xl border border-[#3B6CC4]/30 bg-[#20293B] px-3 py-2">
            <div className="text-xs font-bold text-[#8BB4F2]">设定章节</div>
            <div className="text-[11px] leading-5 text-[#95A3BA]">像翻书一样切换，不把所有咒式摊在一页。</div>
          </div>
          <div className="flex flex-col gap-3">
            {chapters.map((chapter) => (
              <section key={chapter.title} className="flex flex-col gap-1.5">
                <div className="px-2">
                  <div className="text-[11px] font-bold tracking-[0.16em] text-[#7CA7EB]">
                    {chapter.title}
                  </div>
                  <div className="text-[10px] text-[#7D8BA3]">{chapter.hint}</div>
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
                          ? "border-[#4E7FD1]/65 bg-[#23324D] text-[#F4F7FC] shadow-[0_2px_12px_rgba(32,68,136,0.28)]"
                          : "border-transparent bg-[#1F2533] text-[#98A6BC] hover:border-[#34425C] hover:bg-[#242C3D] hover:text-[#EDF2FA]"
                      }`}
                    >
                      <span
                        className={`grid h-8 w-8 flex-shrink-0 place-items-center rounded-lg border text-sm ${
                          active
                            ? "border-[#5A8BE0]/55 bg-[#1B273D] text-[#8BB4F2]"
                            : "border-[#2D374B] bg-[#161B26] text-[#8C9AB2]"
                        }`}
                      >
                        {tabDef.sigil}
                      </span>
                      <span className="min-w-0">
                        <span className="block truncate text-sm font-bold flex items-center gap-1.5">
                          {tabDef.label}
                          <span className="text-[9px] font-mono text-[#7CA7EB]/70 uppercase scale-90 origin-left">
                            [{tabDef.key}]
                          </span>
                        </span>
                        <span className="block truncate text-[10px] opacity-80">{tabDef.hint || tabDef.subtitle}</span>
                      </span>
                    </button>
                  );
                })}
              </section>
            ))}
          </div>
        </aside>

        <main className="flex min-h-0 flex-col overflow-hidden rounded-2xl border border-[#273042] bg-[#1A1F2B]">
          <div className="flex items-center justify-between border-b border-[#273042] bg-[#1D2331] px-5 py-4">
            <div>
              <div className="flex items-center gap-2 text-xl font-bold text-[#EDF2FA]">
                <span className="text-[#6B9CE8]">{currentTab.sigil}</span>
                <span>{currentTab.title}</span>
              </div>
              <div className="mt-1 text-xs leading-5 text-[#95A3BA]">{currentTab.subtitle}</div>
            </div>
            {runtimeConfig && (
              <div className="hidden rounded-full border border-emerald-400/30 bg-emerald-500/12 px-3 py-1 text-xs font-medium text-emerald-200 md:block">
                当前设定已载入
              </div>
            )}
          </div>

          <div key={settingsTab} className="min-h-0 flex-1 overflow-y-auto bg-[#1A1F2B] p-5 pr-4 scrollbar-none animate-fadeInUp">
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
          className="pointer-events-none absolute bottom-[4.75rem] left-1/2 z-30 max-w-[80%] -translate-x-1/2 rounded-xl border border-[#4E7FD1]/40 bg-[#121620] px-4 py-2 text-center text-xs font-semibold text-[#EDF2FA] shadow-xl"
          role="status"
        >
          {noticeText}
        </div>
      ) : null}

      <div className="relative z-20 flex border-t border-[#2B3548] pt-4 mt-auto justify-between gap-3" data-no-drag>
        <div className="min-w-0 self-center text-xs" role="status" aria-live="polite">
          <span className={actions.autoSaveState.phase === "error" || actions.autoSaveState.phase === "invalid" ? "text-rose-300" : "text-[#95A3BA]"}>
            {actions.autoSaveState.message}
          </span>
          {actions.autoSaveState.phase === "error" && <button type="button" onClick={actions.onRetryAutoSave} className="ml-3 text-[#7CA7EB] underline">重试</button>}
        </div>
        <div className="flex gap-2">
          {!platformCompatibility?.tray_online && actions.onQuitApp && (
            <button
              type="button"
              onClick={actions.onQuitApp}
              className="px-6 py-2 text-sm font-bold text-white bg-[#B83B48] hover:bg-[#C94452] active:scale-[0.98] rounded-xl transition-all duration-200 shadow-[0_4px_12px_rgba(184,59,72,0.3)] tracking-wider"
            >
              退出系统
              <span className="ml-2 text-xs opacity-75">退出</span>
            </button>
          )}
          <button
            type="button"
            onClick={actions.onClose}
            className="px-6 py-2 text-sm font-bold text-[#F4F7FC] bg-[#3B6CC4] hover:bg-[#497BD4] active:scale-[0.98] rounded-xl transition-all duration-200 shadow-[0_4px_14px_rgba(59,108,196,0.35)] tracking-wider"
          >
            合上书本
            <span className="ml-2 text-xs opacity-80">关闭</span>
          </button>
        </div>
      </div>
    </div>
  );
}
