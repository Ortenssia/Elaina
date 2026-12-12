import type { SettingsSaveState } from "../Service/settings/settingsAutosave";
import React, { useEffect, useState } from "react";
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
const SettingsTabMemory = React.lazy(() =>
  import("./Settings/SettingsTabMemory").then((m) => ({ default: m.SettingsTabMemory })),
);
const SettingsTabAppearance = React.lazy(() =>
  import("./Settings/SettingsTabAppearance").then((m) => ({ default: m.SettingsTabAppearance })),
);
const SettingsTabLumosHub = React.lazy(() =>
  import("./Settings/SettingsTabLumosHub").then((m) => ({ default: m.SettingsTabLumosHub })),
);
const SettingsTabSystemCore = React.lazy(() =>
  import("./Settings/SettingsTabSystemCore").then((m) => ({ default: m.SettingsTabSystemCore })),
);
import { useNavigationConfig } from "./Settings/useNavigationConfig";
import { CanonBroochEngraving, SettingsTabIcon } from "./Settings/SettingsIcons";
import {
  elainaLineartFace,
  elainaLineartRobed,
  elainaLineartBust,
  elainaPropHat,
  elainaPropBroom,
  elainaPropWand,
} from "../assets/grimoireAssets";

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

const TAB_FOLIO_META: Record<SettingsTab, { numeral: string; latin: string }> = {
  life: { numeral: "I", latin: "Chapter I · Lumos Companion" },
  wardrobe: { numeral: "II", latin: "Chapter II · Wardrobe & Voice" },
  memory: { numeral: "III", latin: "Chapter III · Memory & World Book" },
  models: { numeral: "IV", latin: "Chapter IV · Arcana Circuits" },
  preferences: { numeral: "V", latin: "Chapter V · Astrolabe Tuning" },
  system: { numeral: "VI", latin: "Chapter VI · Grimoire Diagnostics" },
};

function ChapterHeaderPropArtwork({ tab }: { tab: SettingsTab }) {
  const propStyle = {
    mixBlendMode: "multiply" as const,
    filter: "sepia(0.15) saturate(0.90) contrast(1.04)",
  };
  if (tab === "wardrobe") {
    return (
      <img
        src={elainaPropHat}
        alt=""
        aria-hidden="true"
        className="pointer-events-none absolute right-[116px] top-1/2 -translate-y-1/2 z-0 hidden w-[92px] h-auto select-none opacity-[0.34] sm:block"
        style={propStyle}
      />
    );
  }
  if (tab === "life") {
    return (
      <img
        src={elainaPropBroom}
        alt=""
        aria-hidden="true"
        className="pointer-events-none absolute right-[112px] top-1/2 -translate-y-1/2 z-0 hidden w-[156px] h-auto rotate-[3deg] select-none opacity-[0.40] sm:block"
        style={propStyle}
      />
    );
  }
  return (
    <img
      src={elainaPropWand}
      alt=""
      aria-hidden="true"
      className="pointer-events-none absolute right-[116px] top-1/2 -translate-y-1/2 z-0 hidden w-[144px] h-auto -rotate-[10deg] select-none opacity-[0.36] sm:block"
      style={propStyle}
    />
  );
}

function RightPageChapterArtwork({ tab }: { tab: SettingsTab }) {
  const propStyle = {
    mixBlendMode: "multiply" as const,
    filter: "sepia(0.15) saturate(0.90) contrast(1.04)",
  };
  return (
    <img
      src={tab === "models" || tab === "life" ? elainaLineartRobed : elainaLineartBust}
      alt=""
      aria-hidden="true"
      className="pointer-events-none absolute right-2 bottom-1 z-0 w-[192px] h-auto select-none opacity-[0.17]"
      style={propStyle}
    />
  );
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
          activeCharacter={appearance.characters.find((c) => c.id === appearance.activeCharacterId) || null}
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
          onImportAvatarPackage={appearance.importAvatarPackage}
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
          runtimeConfig={runtimeConfig}
          ttsServices={ttsServices}
          onRefreshTtsServices={tts.refreshTtsServiceStatus}
          onUpdateCompanion={lumos.updateCompanion}
          onGoToModels={() => controllerActions.onSetSettingsTab("models")}
        />
      );

    case "memory":
      return (
        <SettingsTabMemory
          developerMode={developerMode}
          memoryCounts={memoryCounts}
          memoryProfile={memory.memoryProfile}
          lifeState={lumos.lifeState}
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

  useEffect(() => {
    if (!developerMode && (settingsTab === "preferences" || settingsTab === "system")) {
      actions.onSetSettingsTab("life");
    }
  }, [developerMode, settingsTab, actions]);

  if (!runtimeConfig) return null;

  const { chapters, getTabDef } = navigationProps;
  const currentTab = getTabDef(settingsTab);
  const currentFolio = TAB_FOLIO_META[settingsTab] ?? { numeral: "I", latin: "Grimoire" };

  return (
    <div
      className="elaina-settings parchment-page w-full h-full border border-[#C5A265]/58 p-3.5 shadow-[inset_0_0_0_1px_rgba(255,253,246,0.75),0_20px_48px_rgba(52,38,24,0.22)] flex flex-col gap-3 relative text-[#2F2722] font-sans rounded-2xl overflow-hidden"
      onMouseDown={(event) => event.stopPropagation()}
    >
      {/* Delicate single brass inner frame & corner ticks */}
      <div
        aria-hidden="true"
        className="pointer-events-none absolute inset-[6px] rounded-[12px] border border-[#C5A265]/28"
      />

      <header
        data-tauri-drag-region
        className="relative z-10 flex items-center justify-between border-b border-[#C5A265]/30 pb-2.5 px-1.5 text-[#2F2722] cursor-move select-none flex-wrap gap-2"
      >
        <div className="flex items-center gap-2.5" data-tauri-drag-region>
          <span className="relative flex h-9 w-9 shrink-0 items-center justify-center rounded-full border border-[#C5A265]/65 bg-[#FBF7EE] shadow-[0_1px_4px_rgba(72,54,34,0.10)] overflow-hidden">
            <img
              src={elainaLineartFace}
              alt=""
              aria-hidden="true"
              className="h-full w-full object-cover pointer-events-none"
              style={{ mixBlendMode: "multiply" }}
            />
          </span>
          <div className="flex items-baseline gap-2" data-tauri-drag-region>
            <span
              data-tauri-drag-region
              style={{ fontFamily: "var(--font-display)" }}
              className="text-[19px] font-semibold tracking-[0.14em] text-[#2B231E]"
            >
              星相仪
            </span>
            <span className="h-3.5 w-px bg-[#C5A265]/42 self-center" aria-hidden="true" />
            <span className="text-[11.5px] font-normal tracking-[0.08em] text-[#7D6E5F]" data-tauri-drag-region>
              魔女设定书 · Grimoire
            </span>
          </div>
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
                    ? "border-[#38487E]/65 bg-[#38487E]"
                    : "border-[#C5A265]/55 bg-[#E7DEC9]"
                }`}
              />
              <span
                aria-hidden="true"
                className={`pointer-events-none absolute left-[2px] top-1/2 -translate-y-1/2 h-[14px] w-[14px] rounded-full shadow-sm transition-transform ${
                  developerMode ? "translate-x-[16px] bg-[#FBF7EE]" : "translate-x-0 bg-[#9C7B47]"
                }`}
              />
            </span>
            <span className="text-[11px] font-medium text-[#6C5E50]">开发者模式</span>
          </label>
          <button
            type="button"
            onClick={actions.onClose}
            data-no-drag
            aria-label="关闭设定书"
            title="关闭设定书"
            className="flex h-7 w-7 items-center justify-center rounded-full border border-transparent text-[#6C5E50] hover:border-[#C5A265]/50 hover:bg-[#EFE7D6] hover:text-[#2B231E] transition-colors cursor-pointer"
          >
            <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" className="h-3.5 w-3.5">
              <path d="M4 4 L12 12 M12 4 L4 12" />
            </svg>
          </button>
        </div>
      </header>

      <div className="relative z-10 grid min-h-0 flex-1 grid-cols-[clamp(268px,26%,320px)_minmax(0,1fr)] gap-3.5">
        <aside className="parchment-spine relative min-h-0 overflow-hidden rounded-xl border border-[#C5A265]/36 flex flex-col">
          {/* Separated Canon Spine Engravings (Hat top-right, Star Brooch mid, Hooded Broom bottom) */}
          <div aria-hidden="true" className="pointer-events-none absolute inset-0 overflow-hidden select-none z-0">
            <img
              src={elainaPropHat}
              alt=""
              className="absolute -right-2 top-20 w-[132px] h-auto opacity-[0.22]"
              style={{ mixBlendMode: "multiply", filter: "sepia(0.18) saturate(0.88)" }}
            />
            <div className="absolute left-1/2 -translate-x-1/2 bottom-[118px] opacity-[0.21]">
              <CanonBroochEngraving className="w-[122px] h-[142px]" />
            </div>
            <img
              src={elainaPropBroom}
              alt=""
              className="absolute left-1/2 -translate-x-1/2 bottom-[16px] w-[228px] h-auto rotate-[2deg] opacity-[0.38]"
              style={{ mixBlendMode: "multiply", filter: "sepia(0.15) saturate(0.90)" }}
            />
          </div>

          <div className="relative z-10 min-h-0 flex-1 overflow-y-auto p-3.5 flex flex-col gap-4">
            {chapters.map((chapter) => (
              <section key={chapter.title} className="flex flex-col gap-1">
                <div className="mb-1 flex items-center gap-2 px-2">
                  <span
                    style={{ fontFamily: "var(--font-display)" }}
                    className="text-[11.5px] font-semibold tracking-[0.14em] text-[#8E6F42]"
                  >
                    {chapter.title}
                  </span>
                  <span className="h-px flex-1 bg-[#C5A265]/32" aria-hidden="true" />
                </div>
                {chapter.tabs.map((tabKey) => {
                  const tabDef = getTabDef(tabKey);
                  const active = settingsTab === tabKey;
                  const numeral = TAB_FOLIO_META[tabKey]?.numeral ?? "";
                  return (
                    <button
                      type="button"
                      key={tabKey}
                      onClick={() => actions.onSetSettingsTab(tabKey)}
                      className={`group relative flex items-center gap-3 rounded-xl border px-3 py-2.5 text-left transition-all cursor-pointer ${
                        active
                          ? "border-[#C5A265]/62 bg-[#FBF7EE]/96 text-[#26201B] shadow-[inset_3px_0_0_#38487E,0_3px_10px_rgba(72,54,34,0.08)]"
                          : "border-transparent bg-transparent text-[#574B41] hover:border-[#C5A265]/30 hover:bg-[#F9F4E8]/68 hover:text-[#26201B]"
                      }`}
                    >
                      <span
                        className={`grid h-8 w-8 flex-shrink-0 place-items-center rounded-full border transition-colors ${
                          active
                            ? "border-[#38487E]/85 bg-[#38487E] text-[#FBF7EE]"
                            : "border-[#C5A265]/42 bg-[#FBF7EE]/85 text-[#7A6345] group-hover:border-[#B08A4E]/70 group-hover:text-[#38487E]"
                        }`}
                      >
                        <SettingsTabIcon tab={tabKey} className="h-4 w-4" />
                      </span>
                      <span className="min-w-0 flex-1">
                        <span className="flex items-baseline gap-1.5">
                          <span
                            style={{ fontFamily: "var(--font-display)" }}
                            className="truncate text-[13.5px] font-semibold tracking-[0.04em]"
                          >
                            {tabDef.label}
                          </span>
                          {numeral ? (
                            <span className="text-[10px] font-medium text-[#9A7E56]" style={{ fontFamily: "var(--font-grimoire)" }}>
                              {numeral}
                            </span>
                          ) : null}
                        </span>
                        <span className="block truncate text-[10.5px] text-[#7D6E5F] group-hover:text-[#5F5246]">
                          {tabDef.hint || tabDef.subtitle}
                        </span>
                      </span>
                      {active ? (
                        <span aria-hidden="true" className="h-1.5 w-1.5 rotate-45 bg-[#38487E] shrink-0" />
                      ) : null}
                    </button>
                  );
                })}
              </section>
            ))}
          </div>
        </aside>

        <main className="parchment-page relative flex min-h-0 flex-col overflow-hidden rounded-xl border border-[#C5A265]/36">
          <RightPageChapterArtwork tab={settingsTab} />

          <div className="relative z-10 flex items-center justify-between gap-3 overflow-hidden border-b border-[#C5A265]/28 bg-[#FAF5E9]/86 px-5 py-3.5">
            <ChapterHeaderPropArtwork tab={settingsTab} />
            <div className="relative z-10 min-w-0">
              <div className="flex items-center gap-2.5 text-[18px] font-semibold text-[#2B231E]">
                <span className="grid h-8 w-8 shrink-0 place-items-center rounded-full border border-[#C5A265]/52 bg-[#FBF7EE] text-[#38487E] shadow-[0_1px_3px_rgba(72,54,34,0.08)]">
                  <SettingsTabIcon tab={settingsTab} className="h-[17px] w-[17px]" />
                </span>
                <span style={{ fontFamily: "var(--font-display)" }} className="tracking-[0.08em]">
                  {currentTab.title}
                </span>
              </div>
              <div className="mt-0.5 text-[11.5px] leading-5 text-[#6F6256]">{currentTab.subtitle}</div>
            </div>
            {runtimeConfig && (
              <div className="relative z-10 hidden shrink-0 items-center gap-1.5 rounded-full border border-[#C5A265]/42 bg-[#FBF7EE]/92 px-3 py-1 text-[11px] font-medium text-[#7A5E38] md:inline-flex">
                <span className="h-1.5 w-1.5 rotate-45 bg-[#38487E]" aria-hidden="true" />
                <span style={{ fontFamily: "var(--font-grimoire)" }} className="tracking-[0.12em]">
                  Fol. {currentFolio.numeral}
                </span>
              </div>
            )}
          </div>

          <div key={settingsTab} className="relative z-10 min-h-0 flex-1 overflow-y-auto px-5 py-4">
            <React.Suspense
              fallback={
                <div className="flex h-40 items-center justify-center text-xs text-[#7D6E5F]">
                  正在翻阅卷页…
                </div>
              }
            >
              {renderTabContent(
                settingsTab, sections, runtime, developerMode, navigationProps,
                registeredProviders, registeredCapabilities,
                platformCompatibility, ttsProviderMatrix, actions,
              )}
            </React.Suspense>
          </div>
        </main>
      </div>

      {noticeText ? (
        <div
          className="pointer-events-none absolute bottom-[4.5rem] left-1/2 z-30 max-w-[80%] -translate-x-1/2 rounded-xl border border-[#C5A265]/55 bg-[#FBF7EE]/98 px-4 py-2 text-center text-xs font-medium text-[#2F2722] shadow-[0_10px_24px_rgba(68,50,30,0.16)]"
          role="status"
        >
          {noticeText}
        </div>
      ) : null}

      <footer className="relative z-20 flex border-t border-[#C5A265]/30 pt-2.5 mt-auto items-center justify-between gap-3 px-1.5" data-no-drag>
        <div className="min-w-0 text-xs" role="status" aria-live="polite">
          <span className={actions.autoSaveState.phase === "error" || actions.autoSaveState.phase === "invalid" ? "text-[#A13E4C] font-medium" : "text-[#7B6D5F]"}>
            {actions.autoSaveState.message}
          </span>
          {actions.autoSaveState.phase === "error" && (
            <button type="button" onClick={actions.onRetryAutoSave} className="ml-3 text-[#38487E] underline hover:text-[#273461] cursor-pointer">
              重试
            </button>
          )}
        </div>
        <div className="flex items-center gap-2.5">
          {!platformCompatibility?.tray_online && actions.onQuitApp && (
            <button
              type="button"
              onClick={actions.onQuitApp}
              className="px-4 py-1.5 text-xs font-semibold text-[#9B3B48] bg-[#A13E4C]/08 hover:bg-[#A13E4C]/16 border border-[#A13E4C]/35 hover:border-[#A13E4C]/55 active:scale-[0.98] rounded-xl transition-all duration-150 tracking-[0.06em] cursor-pointer"
            >
              退出应用
            </button>
          )}
          <button
            type="button"
            onClick={actions.onClose}
            className="px-5 py-1.5 text-xs font-semibold text-[#FBF7EE] bg-[#38487E] hover:bg-[#2F3D6E] active:scale-[0.98] rounded-xl border border-[#2C3966] transition-all duration-150 shadow-[0_3px_10px_rgba(44,57,102,0.22)] tracking-[0.08em] cursor-pointer"
          >
            合上书本
          </button>
        </div>
      </footer>
    </div>
  );
}
