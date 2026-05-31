import StatusTab from "./StatusTab";
import type {
  CompanionConfig,
  ModelRoute,
  ProviderConfig,
  RuntimeConfig,
  TtsServiceStatus,
} from "../Service/tts";
import type { ClearScopes, NewLoreDraft, RouteKey, SettingsTab } from "../Service/settingsTypes";
import type {
  ActionPlan,
  ProviderDescriptor,
  CapabilityDescriptor,
  CharacterSummary,
  DiagnosticsBundle,
  MemoryProfile,
  ProactiveModeId,
  ProactiveOsSnapshot,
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
import { SettingsTabSecurity } from "./Settings/SettingsTabSecurity";
import { SettingsTabOSConsole } from "./Settings/SettingsTabOSConsole";
import { SettingsTabExtensions } from "./Settings/SettingsTabExtensions";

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
  schedulerJobs: SchedulerJob[];
  schedulerState: SchedulerState | null;
  proactiveOs: ProactiveOsSnapshot | null;
  diagnosticsBundle: DiagnosticsBundle | null;
  v3ReleaseGate: V3ReleaseGateSnapshot | null;
  tasks: TaskRecord[];
  actionPlans: ActionPlan[];
  memoryProfile: MemoryProfile | null;
  serviceLogTail: ServiceLogTail | null;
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
  onUpdateRoast: (patch: Partial<CompanionConfig["roast"]>) => void;
  onSaveRuntimeConfig: () => void;
  onSelectTtsProvider: (provider: string) => void;
  onRefreshTtsServices: () => void;
  onStartAllTtsServices: () => void;
  onStartTtsService: (service: string) => void;
  onStopTtsService: (service: string) => void;
  onRestartTtsService: (service: string) => void;
  onRecoverFailedTtsServices: () => void;
  onReadTtsServiceLogs: (service: string) => void;
  onRefreshOsConsole: () => void;
  onRunSchedulerJob: (id: string) => void;
  onEnableSchedulerJob: (id: string) => void;
  onDisableSchedulerJob: (id: string) => void;
  onTickScheduler: () => void;
  onSetProactiveMode: (mode: ProactiveModeId) => void;
  onWriteDiagnosticsBundle: () => void;
  onWriteV3ReleaseEvidence: () => void;
  onForceState: (newIntimacy: number | null, newMood: string | null) => void;
  onSetSkin: () => void;
  onClearMemory: () => void;
  onSaveLore: () => void;
  onDeleteLore: (key: string) => void;
  onSwitchCharacter: (characterId: string) => void;
  onRefreshSecurityAuditLog: () => void;
  onGrantSecurityCapability: (source: string, target: string, reason: string) => void;
  onRevokeSecurityCapability: (source: string, target: string) => void;
}

interface SettingsPanelProps {
  actions: SettingsPanelActions;
  model: SettingsPanelModel;
}

export default function SettingsPanel(props: SettingsPanelProps) {
  const {
    actions,
    model,
  } = props;
  const {
    showSettings,
    settingsTab,
    runtimeConfig,
    modelPresets,
    skins,
    currentSkinPath,
    selectedSkinPath,
    memoryCounts,
    clearScopes,
    loreEntries,
    newLore,
    levelDesc,
    currentMood,
    intimacy,
    ttsServices,
    ttsServiceBusy,
    registeredProviders,
    registeredCapabilities,
    fetchingState,
    characters,
    activeCharacterId,
    securityAuditLog,
    securityGrants,
    readinessGate,
    schedulerJobs,
    schedulerState,
    proactiveOs,
    diagnosticsBundle,
    v3ReleaseGate,
    tasks,
    actionPlans,
    memoryProfile,
    serviceLogTail,
  } = model;
  const {
    onClose,
    onSetSettingsTab,
    onSetSelectedSkinPath,
    onSetClearScopes,
    onSetNewLore,
    onUpdateRoute,
    onRouteProviderOptions,
    onRouteModelOptions,
    onUpdateProvider,
    onAddProvider,
    onDeleteProvider,
    onRenameProvider,
    onFetchModels,
    onUpdateCompanion,
    onUpdateRoast,
    onSaveRuntimeConfig,
    onSelectTtsProvider,
    onRefreshTtsServices,
    onStartAllTtsServices,
    onStartTtsService,
    onStopTtsService,
    onRestartTtsService,
    onRecoverFailedTtsServices,
    onReadTtsServiceLogs,
    onRefreshOsConsole,
    onRunSchedulerJob,
    onEnableSchedulerJob,
    onDisableSchedulerJob,
    onTickScheduler,
    onSetProactiveMode,
    onWriteDiagnosticsBundle,
    onWriteV3ReleaseEvidence,
    onForceState,
    onSetSkin,
    onClearMemory,
    onSaveLore,
    onDeleteLore,
    onSwitchCharacter,
    onRefreshSecurityAuditLog,
    onGrantSecurityCapability,
    onRevokeSecurityCapability,
  } = actions;

  if (!showSettings) return null;

  return (
    <div
      className="w-full h-full bg-[var(--elaina-bg-surface)]/80 backdrop-blur-2xl border border-[var(--elaina-border-glass)] p-6 shadow-[0_12px_40px_rgba(0,0,0,0.65)] flex flex-col gap-4 relative text-[var(--elaina-text-main)] font-serif rounded-2xl overflow-hidden"
      onMouseDown={(event) => event.stopPropagation()}
    >
      <h3
        data-tauri-drag-region
        className="text-lg font-bold flex items-center justify-between border-b border-[var(--elaina-border-glass)] pb-3 text-[var(--elaina-gold)] drop-shadow-[0_0_8px_var(--elaina-gold-glow)] cursor-move select-none"
      >
        <div className="flex items-center gap-2" data-tauri-drag-region>
          <span className="text-[20px] animate-starShimmer" data-tauri-drag-region>✨</span>
          <span data-tauri-drag-region>星相仪 (魔女设定)</span>
        </div>
        <button
          onClick={onClose}
          data-no-drag
          className="text-[var(--elaina-text-muted)] hover:text-white transition-colors text-2xl px-2 leading-none cursor-pointer"
        >
          ×
        </button>
      </h3>

      <div className="flex flex-wrap gap-1 border-b border-white/10 text-sm font-semibold">
        {[
          ["os", "OS 控制台"],
          ["models", "🤖 模型与路由"],
          ["providers", "🔌 提供商"],
          ["preferences", "⚙️ 偏好"],
          ["status", "🔮 状态"],
          ["wardrobe", "👘 衣柜"],
          ["memory", "🧹 记忆"],
          ["security", "🛡️ 安全"],
          ["extensions", "🧩 扩展"],
        ].map(([tab, label]) => (
          <button
            key={tab}
            onClick={() => onSetSettingsTab(tab as SettingsTab)}
            className={`px-4 py-2.5 rounded-t-lg border-b-2 transition-all font-bold tracking-wider ${
              settingsTab === tab
                ? "bg-[var(--elaina-bg-deep)] border-[var(--elaina-gold)] text-[var(--elaina-gold)] shadow-[inset_0_-4px_12px_rgba(248,216,122,0.1)]"
                : "border-transparent text-[var(--elaina-text-muted)] hover:text-white hover:bg-white/5"
            }`}
          >
            {label}
          </button>
        ))}
      </div>

      <div className="flex-1 overflow-y-auto max-h-[calc(100vh-170px)] pr-1 scrollbar-none">
        <SettingsTabOSConsole
          settingsTab={settingsTab}
          readinessGate={readinessGate}
          schedulerJobs={schedulerJobs}
          schedulerState={schedulerState}
          proactiveOs={proactiveOs}
          diagnosticsBundle={diagnosticsBundle}
          v3ReleaseGate={v3ReleaseGate}
          tasks={tasks}
          actionPlans={actionPlans}
          memoryProfile={memoryProfile}
          memoryCounts={memoryCounts}
          ttsServices={ttsServices}
          ttsServiceBusy={ttsServiceBusy}
          securityAuditLog={securityAuditLog}
          securityGrants={securityGrants}
          characters={characters}
          activeCharacterId={activeCharacterId}
          serviceLogTail={serviceLogTail}
          onRefresh={onRefreshOsConsole}
          onRefreshTtsServices={onRefreshTtsServices}
          onStartTtsService={onStartTtsService}
          onStopTtsService={onStopTtsService}
          onRestartTtsService={onRestartTtsService}
          onRecoverFailedTtsServices={onRecoverFailedTtsServices}
          onReadTtsServiceLogs={onReadTtsServiceLogs}
          onRunSchedulerJob={onRunSchedulerJob}
          onEnableSchedulerJob={onEnableSchedulerJob}
          onDisableSchedulerJob={onDisableSchedulerJob}
          onTickScheduler={onTickScheduler}
          onSetProactiveMode={onSetProactiveMode}
          onWriteDiagnosticsBundle={onWriteDiagnosticsBundle}
          onWriteV3ReleaseEvidence={onWriteV3ReleaseEvidence}
        />

        <SettingsTabGeneral
          settingsTab={settingsTab}
          runtimeConfig={runtimeConfig}
          modelPresets={modelPresets}
          registeredProviders={registeredProviders}
          registeredCapabilities={registeredCapabilities}
          onUpdateRoute={onUpdateRoute}
          onRouteProviderOptions={onRouteProviderOptions}
          onRouteModelOptions={onRouteModelOptions}
          onUpdateProvider={onUpdateProvider}
          onUpdateCompanion={onUpdateCompanion}
          onUpdateRoast={onUpdateRoast}
          fetchingState={fetchingState}
          onAddProvider={onAddProvider}
          onDeleteProvider={onDeleteProvider}
          onRenameProvider={onRenameProvider}
          onFetchModels={onFetchModels}
        />

        {settingsTab === "status" && (
          <StatusTab
            levelDesc={levelDesc}
            currentMood={currentMood}
            intimacy={intimacy}
            ttsServices={ttsServices}
            ttsServiceBusy={ttsServiceBusy}
            activeTtsProvider={runtimeConfig?.tts_primary.provider}
            onRefreshTtsServices={onRefreshTtsServices}
            onStartAllTtsServices={onStartAllTtsServices}
            onStartTtsService={onStartTtsService}
            onForceState={onForceState}
            onSelectTtsProvider={onSelectTtsProvider}
          />
        )}

        <SettingsTabAppearance
          settingsTab={settingsTab}
          skins={skins}
          currentSkinPath={currentSkinPath}
          selectedSkinPath={selectedSkinPath}
          onSetSelectedSkinPath={onSetSelectedSkinPath}
          onSetSkin={onSetSkin}
          characters={characters}
          activeCharacterId={activeCharacterId}
          onSwitchCharacter={onSwitchCharacter}
        />

        <SettingsTabMemory
          settingsTab={settingsTab}
          memoryCounts={memoryCounts}
          clearScopes={clearScopes}
          loreEntries={loreEntries}
          newLore={newLore}
          onSetClearScopes={onSetClearScopes}
          onSetNewLore={onSetNewLore}
          onClearMemory={onClearMemory}
          onSaveLore={onSaveLore}
          onDeleteLore={onDeleteLore}
        />

        <SettingsTabSecurity
          settingsTab={settingsTab}
          auditLog={securityAuditLog}
          auditCount={memoryCounts.security_audit_log ?? 0}
          grantCount={memoryCounts.security_grants ?? 0}
          grants={securityGrants}
          capabilities={registeredCapabilities}
          onRefresh={onRefreshSecurityAuditLog}
          onGrant={onGrantSecurityCapability}
          onRevoke={onRevokeSecurityCapability}
        />

        <SettingsTabExtensions
          settingsTab={settingsTab}
          providers={registeredProviders}
          capabilities={registeredCapabilities}
          grants={securityGrants}
          onGrant={onGrantSecurityCapability}
          onRevoke={onRevokeSecurityCapability}
        />
      </div>

      <div className="flex border-t border-[var(--elaina-border-glass)] pt-4 mt-auto justify-between gap-3">
        <button
          onClick={onSaveRuntimeConfig}
          disabled={!runtimeConfig}
          className="px-6 py-2 text-sm font-bold text-white bg-emerald-600/90 hover:bg-emerald-500 disabled:opacity-50 rounded-xl transition-all shadow-[0_4px_12px_rgba(5,150,105,0.3)] tracking-wider"
        >
          铭刻设定
        </button>
        <button
          onClick={onClose}
          className="px-6 py-2 text-sm font-bold text-white bg-gradient-to-r from-[var(--elaina-primary)] to-[var(--elaina-primary-light)] hover:opacity-90 rounded-xl transition-all shadow-[0_4px_12px_rgba(124,92,191,0.4)] tracking-wider"
        >
          合上书本
        </button>
      </div>
    </div>
  );
}
