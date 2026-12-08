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
  SettingsAppearanceSection,
  SettingsSystemSection,
  SettingsLumosSection,
} from "../Service/settings/settingsSectionTypes";
import { SettingsTabGeneral } from "./Settings/SettingsTabGeneral";
import { SettingsTabMemory } from "./Settings/SettingsTabMemory";
import { SettingsTabAppearance } from "./Settings/SettingsTabAppearance";
import { SettingsTabLumosHub } from "./Settings/SettingsTabLumosHub";
import { SettingsTabSystemCore } from "./Settings/SettingsTabSystemCore";
import { useNavigationConfig } from "./Settings/useNavigationConfig";
import { AstrolabeCrestIcon, SettingsTabIcon } from "./Settings/SettingsIcons";

// ── Domain sections ──────────────────────────────────────────────────

export interface SettingsSections {
  models: SettingsModelsSection;
  providers: SettingsProvidersSection;
  tts: SettingsTtsSection;
  memory: SettingsMemorySection;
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
    models, providers, tts, memory, appearance,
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
          platformCompatibility={platformCompatibility}
          activeCharacter={appearance.characters.find(c => c.id === appearance.activeCharacterId) || null}
          activeCharacterId={appearance.activeCharacterId}
          memoryCounts={memoryCounts}
          memoryProfile={memory.memoryProfile}
          schedulerState={system.schedulerState}
          schedulerJobs={system.schedulerJobs}
          autoSchedulerJobs={system.schedulerJobs.filter((job) => job.status === "enabled").length}
          onTickScheduler={system.tickScheduler}
          onRunSchedulerJob={system.runSchedulerJob}
          onDisableSchedulerJob={system.disableSchedulerJob}
          onEnableSchedulerJob={system.enableSchedulerJob}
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
      className="elaina-settings w-full h-full bg-[#1B1721] border border-[#C4A265]/38 p-4 shadow-[inset_0_0_0_1px_rgba(223,192,134,0.12),0_20px_52px_rgba(10,8,15,0.76)] flex flex-col gap-3.5 relative text-[var(--elaina-text-main)] font-sans rounded-2xl overflow-hidden"
      onMouseDown={(event) => event.stopPropagation()}
    >
      {/* Subtle inner gilded frame hairline */}
      <div
        aria-hidden="true"
        className="pointer-events-none absolute inset-[5px] rounded-[13px] border border-[#DFC086]/12"
      />

      <header
        data-tauri-drag-region
        className="relative z-10 flex items-center justify-between border-b border-[#C4A265]/22 pb-3 px-1 text-[#F6F1E7] cursor-move select-none flex-wrap gap-2"
      >
        <div className="flex items-center gap-2.5" data-tauri-drag-region>
          <AstrolabeCrestIcon className="h-[22px] w-[22px] shrink-0" />
          <span
            data-tauri-drag-region
            style={{ fontFamily: "var(--font-display)" }}
            className="text-[18px] font-semibold tracking-[0.14em] text-[#F2DFB6]"
          >
            星相仪
          </span>
          <span className="h-3.5 w-px bg-[#C4A265]/28" aria-hidden="true" />
          <span className="text-xs font-normal tracking-[0.06em] text-[#B9B0C4]" data-tauri-drag-region>
            魔女设定书
          </span>
        </div>
        <div className="flex items-center gap-3.5">
          <label className="inline-flex items-center gap-2 cursor-pointer select-none" data-no-drag>
            <span className="relative inline-flex h-[18px] w-[34px] shrink-0 items-center">
              <input
                id="settings-developer-mode"
                name="settings_developer_mode"
                type="checkbox"
                className="sr-only"
                checked={developerMode}
                onChange={(e) => setDeveloperMode(e.target.checked)}
              />
              <span
                aria-hidden="true"
                className={`block h-[18px] w-[34px] rounded-full border transition-colors ${
                  developerMode
                    ? "border-[#DFC086]/65 bg-[#464A87]"
                    : "border-[#C4A265]/32 bg-[#272130]"
                }`}
              />
              <span
                aria-hidden="true"
                className={`pointer-events-none absolute left-[2px] top-1/2 -translate-y-1/2 h-[14px] w-[14px] rounded-full shadow-sm transition-transform ${
                  developerMode ? "translate-x-[16px] bg-[#F5DFB0]" : "translate-x-0 bg-[#DDD5E4]"
                }`}
              />
            </span>
            <span className="text-[11px] font-medium text-[#BDB4C6]">开发者模式</span>
          </label>
          <button
            type="button"
            onClick={actions.onClose}
            data-no-drag
            aria-label="关闭设定书"
            title="关闭设定书"
            className="flex h-7 w-7 items-center justify-center rounded-full border border-transparent text-[#BDB4C6] hover:border-[#C4A265]/38 hover:bg-[#C4A265]/12 hover:text-[#F2DFB6] transition-colors cursor-pointer"
          >
            <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" className="h-3.5 w-3.5">
              <path d="M4 4 L12 12 M12 4 L4 12" />
            </svg>
          </button>
        </div>
      </header>

      <div className="relative z-10 grid min-h-0 flex-1 grid-cols-[230px_minmax(0,1fr)] gap-3.5">
        <aside className="min-h-0 overflow-y-auto rounded-xl border border-[#C4A265]/20 bg-[#211C28] p-3">
          <div className="flex flex-col gap-4">
            {chapters.map((chapter) => (
              <section key={chapter.title} className="flex flex-col gap-1">
                <div className="mb-1 flex items-center gap-2 px-2">
                  <span
                    style={{ fontFamily: "var(--font-display)" }}
                    className="text-[11.5px] font-semibold tracking-[0.14em] text-[#C4A265]"
                  >
                    {chapter.title}
                  </span>
                  <span className="h-px flex-1 bg-[#C4A265]/18" aria-hidden="true" />
                </div>
                {chapter.tabs.map((tabKey) => {
                  const tabDef = getTabDef(tabKey);
                  const active = settingsTab === tabKey;
                  return (
                    <button
                      type="button"
                      key={tabKey}
                      onClick={() => actions.onSetSettingsTab(tabKey)}
                      className={`group relative flex items-center gap-2.5 rounded-xl border px-2.5 py-2.5 text-left transition-all cursor-pointer ${
                        active
                          ? "border-[#C4A265]/52 bg-[linear-gradient(135deg,rgba(49,42,61,0.96),rgba(38,32,48,0.92))] text-[#FAF5EB] shadow-[inset_2.5px_0_0_#DFC086,0_4px_14px_rgba(10,8,16,0.34)]"
                          : "border-transparent bg-transparent text-[#B8AFC2] hover:border-[#C4A265]/22 hover:bg-[#2A2334]/75 hover:text-[#F4EFE6]"
                      }`}
                    >
                      <span
                        className={`grid h-8 w-8 flex-shrink-0 place-items-center rounded-lg border transition-colors ${
                          active
                            ? "border-[#DFC086]/46 bg-[#1C1823] text-[#E6C98F]"
                            : "border-[#C4A265]/16 bg-[#1B1722] text-[#A89EB5] group-hover:border-[#C4A265]/32 group-hover:text-[#DFC086]"
                        }`}
                      >
                        <SettingsTabIcon tab={tabKey} className="h-4 w-4" />
                      </span>
                      <span className="min-w-0 flex-1">
                        <span className="block truncate text-[13px] font-semibold tracking-[0.02em]">
                          {tabDef.label}
                        </span>
                        <span className="block truncate text-[10.5px] text-[#9A90A6] group-hover:text-[#B5ACC0]">
                          {tabDef.hint || tabDef.subtitle}
                        </span>
                      </span>
                    </button>
                  );
                })}
              </section>
            ))}
          </div>
        </aside>

        <main className="flex min-h-0 flex-col overflow-hidden rounded-xl border border-[#C4A265]/20 bg-[#201B27]">
          <div className="flex items-center justify-between gap-3 border-b border-[#C4A265]/18 bg-[#251F2E]/90 px-5 py-3.5">
            <div className="min-w-0">
              <div className="flex items-center gap-2 text-[17px] font-semibold text-[#F6F1E7]">
                <span className="text-[#DFC086]">
                  <SettingsTabIcon tab={settingsTab} className="h-[18px] w-[18px]" />
                </span>
                <span style={{ fontFamily: "var(--font-display)" }} className="tracking-[0.08em]">
                  {currentTab.title}
                </span>
              </div>
              <div className="mt-0.5 text-[11.5px] leading-5 text-[#B4ABC0]">{currentTab.subtitle}</div>
            </div>
            {runtimeConfig && (
              <div className="hidden shrink-0 items-center gap-1.5 rounded-full border border-[#C4A265]/28 bg-[#C4A265]/10 px-3 py-1 text-[11px] font-medium text-[#DFC086] md:inline-flex">
                <span className="h-1.5 w-1.5 rounded-full bg-[#DFC086]" aria-hidden="true" />
                <span>当前设定已载入</span>
              </div>
            )}
          </div>

          <div key={settingsTab} className="min-h-0 flex-1 overflow-y-auto bg-[#201B27] px-5 py-4">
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
          className="pointer-events-none absolute bottom-[4.5rem] left-1/2 z-30 max-w-[80%] -translate-x-1/2 rounded-xl border border-[#C4A265]/42 bg-[#18141E]/96 px-4 py-2 text-center text-xs font-medium text-[#F6F1E7] shadow-[0_12px_28px_rgba(8,6,14,0.58)]"
          role="status"
        >
          {noticeText}
        </div>
      ) : null}

      <footer className="relative z-20 flex border-t border-[#C4A265]/20 pt-3 mt-auto items-center justify-between gap-3 px-1" data-no-drag>
        <div className="min-w-0 text-xs" role="status" aria-live="polite">
          <span className={actions.autoSaveState.phase === "error" || actions.autoSaveState.phase === "invalid" ? "text-[#EAB6BE]" : "text-[#AFA6B9]"}>
            {actions.autoSaveState.message}
          </span>
          {actions.autoSaveState.phase === "error" && (
            <button type="button" onClick={actions.onRetryAutoSave} className="ml-3 text-[#DFC086] underline hover:text-[#F2DFB6] cursor-pointer">
              重试
            </button>
          )}
        </div>
        <div className="flex items-center gap-2.5">
          {!platformCompatibility?.tray_online && actions.onQuitApp && (
            <button
              type="button"
              onClick={actions.onQuitApp}
              className="px-4 py-1.5 text-xs font-semibold text-[#EAB6BE] bg-[#9E3B49]/14 hover:bg-[#9E3B49]/26 border border-[#C46F7C]/38 hover:border-[#D98894]/55 active:scale-[0.98] rounded-xl transition-all duration-150 tracking-[0.06em] cursor-pointer"
            >
              退出应用
            </button>
          )}
          <button
            type="button"
            onClick={actions.onClose}
            className="px-5 py-1.5 text-xs font-semibold text-[#FAF5EB] bg-[linear-gradient(145deg,#464B89_0%,#322F61_100%)] hover:brightness-112 active:scale-[0.98] rounded-xl border border-[#DFC086]/48 transition-all duration-150 shadow-[inset_0_1px_0_rgba(223,192,134,0.22),0_4px_14px_rgba(32,28,60,0.42)] tracking-[0.08em] cursor-pointer"
          >
            合上书本
          </button>
        </div>
      </footer>
    </div>
  );
}
