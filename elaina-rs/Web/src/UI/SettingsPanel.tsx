import { useState } from "react";
import type {
  CompanionConfig,
  ModelRoute,
  ProviderConfig,
  RuntimeConfig,
  TtsServiceStatus,
  TravelerConfig,
} from "../Service/tts";
import type { ClearScopes, NewLoreDraft, RouteKey, SettingsTab } from "../Service/settingsTypes";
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
import { SettingsTabTraveler } from "./Settings/SettingsTabTraveler";
import { SettingsTabCompanion } from "./Settings/SettingsTabCompanion";
import { SettingsTabSecurity } from "./Settings/SettingsTabSecurity";
import { SettingsTabCodingAgent } from "./Settings/SettingsTabCodingAgent";
import { SettingsTabLifeEngine } from "./Settings/SettingsTabLifeEngine";
import { SettingsTabSystemCore } from "./Settings/SettingsTabSystemCore";
import { SettingsTabExtensions } from "./Settings/SettingsTabExtensions";
import { SettingsTabSocialAccounts } from "./Settings/SettingsTabSocialAccounts";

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
  onUpdateTraveler: (patch: Partial<TravelerConfig>) => void;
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
  onRefreshCodingAgentSessions: () => void;
  onInspectCodingAgentSession: (sessionId: string) => void;
  onStartCodingAgentSession: () => void;
  onCancelCodingAgentSession: (session: CodingAgentSession) => void;
  onDiscardCodingAgentSession: (session: CodingAgentSession) => void;
  onSendCodingAgentMessage: (session: CodingAgentSession) => void;
  onApproveCodingAgentStep: (session: CodingAgentSession, granted: boolean) => void;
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
  onSetEnvironmentPermission: (granted: boolean) => void;
  onForceLifeTick: () => void;
  onResetLifeState: () => void;
  onQuitApp?: () => void;
}

interface SettingsPanelProps {
  actions: SettingsPanelActions;
  model: SettingsPanelModel;
}

const settingsChapters: {
  title: string;
  hint: string;
  items: [SettingsTab, string, string][];
}[] = [
  {
    title: "星相中枢",
    hint: "运行、模型与人格",
    items: [
      ["coding", "编程使魔", "代码助手、会话与规划"],
      ["life", "生命引擎", "环境感知、作息与记忆手札"],
      ["system", "系统内核", "调度器、诊断与服务"],
      ["models", "魔力源流", "模型与路由"],
      ["preferences", "旅伴偏好", "语言、窗口、主动陪伴"],
    ],
  },
  {
    title: "契约工房",
    hint: "接口、权限与扩展",
    items: [
      ["providers", "接口契约", "提供商与密钥"],
      ["security", "权限结界", "授权与审计"],
      ["extensions", "使魔扩展", "插件与能力"],
      ["social", "社交账号", "社交平台连接"],
    ],
  },
  {
    title: "旅行手札",
    hint: "角色、记忆与状态",
    items: [
      ["wardrobe", "衣装间", "角色与外观"],
      ["traveler", "用户身份", "定制您在魔女眼中的身份称呼"],
      ["memory", "记忆书库", "世界书与记忆"],
      ["status", "观测镜", "状态与语音服务"],
    ],
  },
];

const tabMeta: Record<SettingsTab, { title: string; subtitle: string; sigil: string }> = {
  coding: { title: "编程使魔", subtitle: "管理自动编程会话、审查操作与代码差异。", sigil: "💻" },
  life: { title: "生命引擎", subtitle: "查看心智模型、作息规律与私人独白。", sigil: "🧬" },
  system: { title: "系统内核", subtitle: "检查运行核心、调度任务、诊断证据与安全。", sigil: "⚙️" },
  models: { title: "魔力源流", subtitle: "把思考、感知、听写与声音炼成绑定到各自的模型契约。", sigil: "✧" },
  providers: { title: "接口契约", subtitle: "管理 OpenAI-compatible 端点、本地服务和模型清单来源。", sigil: "◇" },
  preferences: { title: "旅伴偏好", subtitle: "调整交互语言、窗口行为、主动陪伴和日常语气。", sigil: "☽" },
  status: { title: "观测镜", subtitle: "查看亲密度、心情、语音服务和当前运行状态。", sigil: "◈" },
  wardrobe: { title: "衣装间", subtitle: "切换角色、服装与当前外观。", sigil: "✿" },
  traveler: { title: "用户身份", subtitle: "定制您在魔女眼中的身份称呼与背景设定。", sigil: "♙" },
  companion: { title: "羁绊回响", subtitle: "配置 Elaina 的主动陪伴、围观吐槽与灵魂共鸣交互。", sigil: "★" },
  memory: { title: "记忆书库", subtitle: "整理世界书、记忆计数和清理范围。", sigil: "▣" },
  security: { title: "权限结界", subtitle: "审计能力调用，授予或撤销插件权限。", sigil: "⬖" },
  extensions: { title: "使魔扩展", subtitle: "查看插件能力、运行时绑定和扩展授权。", sigil: "⬗" },
  social: { title: "社交账号", subtitle: "管理 Elaina 的社交平台连接器、收发消息与待发审批。", sigil: "◉" },
};

export default function SettingsPanel(props: SettingsPanelProps) {
  const [developerMode, setDeveloperMode] = useState(false);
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
    platformCompatibility,
    schedulerJobs,
    schedulerState,
    diagnosticsBundle,
    lifeState,
    lifeNarrative,
    environmentState,
    lifeIntents,
    internalMonologue,
    v3ReleaseGate,
    codingAgentSessions,
    codingAgentSessionDetail,
    codingAgentDiff,
    codingAgentArtifacts,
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
    onUpdateTraveler,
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
    onRefreshCodingAgentSessions,
    onInspectCodingAgentSession,
    onStartCodingAgentSession,
    onCancelCodingAgentSession,
    onDiscardCodingAgentSession,
    onSendCodingAgentMessage,
    onApproveCodingAgentStep,
    onRunSchedulerJob,
    onEnableSchedulerJob,
    onDisableSchedulerJob,
    onTickScheduler,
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
    onSetEnvironmentPermission,
    onForceLifeTick,
    onResetLifeState,
    onQuitApp,
  } = actions;

  if (!showSettings) return null;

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
            onClick={onClose}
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
            {settingsChapters.map((chapter) => (
              <section key={chapter.title} className="flex flex-col gap-1.5">
                <div className="px-2">
                  <div className="text-[11px] font-bold tracking-[0.18em] text-[var(--elaina-gold)]/80">
                    {chapter.title}
                  </div>
                  <div className="text-[10px] text-[var(--elaina-text-muted)]">{chapter.hint}</div>
                </div>
                {chapter.items.map(([tab, label, hint]) => {
                  const active = settingsTab === tab;
                  return (
                    <button
                      key={tab}
                      onClick={() => onSetSettingsTab(tab)}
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
                        {tabMeta[tab].sigil}
                      </span>
                      <span className="min-w-0">
                        <span className="block truncate text-sm font-bold">{label}</span>
                        <span className="block truncate text-[10px] opacity-75">{hint}</span>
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
                <span>{tabMeta[settingsTab].sigil}</span>
                <span>{tabMeta[settingsTab].title}</span>
              </div>
              <div className="mt-1 text-xs leading-5 text-[var(--elaina-text-muted)]">{tabMeta[settingsTab].subtitle}</div>
            </div>
            {runtimeConfig && (
              <div className="hidden rounded-full border border-emerald-300/25 bg-emerald-400/10 px-3 py-1 text-xs font-bold text-emerald-100 md:block">
                当前设定已载入
              </div>
            )}
          </div>

          <div className="min-h-0 flex-1 overflow-y-auto p-5 pr-4 scrollbar-none">
            <SettingsTabCodingAgent
              settingsTab={settingsTab}
              developerMode={developerMode}
              codingAgentSessions={codingAgentSessions}
              codingAgentSessionDetail={codingAgentSessionDetail}
              codingAgentDiff={codingAgentDiff}
              codingAgentArtifacts={codingAgentArtifacts}
              onRefreshCodingAgentSessions={onRefreshCodingAgentSessions}
              onInspectCodingAgentSession={onInspectCodingAgentSession}
              onStartCodingAgentSession={onStartCodingAgentSession}
              onCancelCodingAgentSession={onCancelCodingAgentSession}
              onDiscardCodingAgentSession={onDiscardCodingAgentSession}
              onSendCodingAgentMessage={onSendCodingAgentMessage}
              onApproveCodingAgentStep={onApproveCodingAgentStep}
            />

            <SettingsTabLifeEngine
              settingsTab={settingsTab}
              developerMode={developerMode}
              environmentState={environmentState}
              lifeState={lifeState}
              lifeIntents={lifeIntents}
              internalMonologue={internalMonologue}
              lifeNarrative={lifeNarrative}
              onSetEnvironmentPermission={onSetEnvironmentPermission}
              onForceLifeTick={onForceLifeTick}
              onResetLifeState={onResetLifeState}
            />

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
              onTickScheduler={onTickScheduler}
              onRunSchedulerJob={onRunSchedulerJob}
              onDisableSchedulerJob={onDisableSchedulerJob}
              onEnableSchedulerJob={onEnableSchedulerJob}
              onWriteDiagnosticsBundle={onWriteDiagnosticsBundle}
              onWriteV3ReleaseEvidence={onWriteV3ReleaseEvidence}
              onRefreshTtsServices={onRefreshTtsServices}
              onRecoverFailedTtsServices={onRecoverFailedTtsServices}
              onStartTtsService={onStartTtsService}
              onStopTtsService={onStopTtsService}
              onRestartTtsService={onRestartTtsService}
              onReadTtsServiceLogs={onReadTtsServiceLogs}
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
              fetchingState={fetchingState}
              onAddProvider={onAddProvider}
              onDeleteProvider={onDeleteProvider}
              onRenameProvider={onRenameProvider}
              onFetchModels={onFetchModels}
            />

            <SettingsTabCompanion
              settingsTab={settingsTab}
              runtimeConfig={runtimeConfig}
              onUpdateCompanion={onUpdateCompanion}
              onUpdateRoast={onUpdateRoast}
            />

            {settingsTab === "traveler" && runtimeConfig && (
              <SettingsTabTraveler
                config={runtimeConfig}
                onUpdateTraveler={onUpdateTraveler}
              />
            )}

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

            <SettingsTabSocialAccounts
              settingsTab={settingsTab}
              onRefresh={onRefreshOsConsole}
            />
          </div>
        </main>
      </div>

      <div className="flex border-t border-[var(--elaina-border-glass)] pt-4 mt-auto justify-between gap-3">
        <button
          onClick={onSaveRuntimeConfig}
          disabled={!runtimeConfig}
          className="px-6 py-2 text-sm font-bold text-white bg-emerald-600/90 hover:bg-emerald-500 disabled:opacity-50 rounded-xl transition-all shadow-[0_4px_12px_rgba(5,150,105,0.3)] tracking-wider"
        >
          铭刻设定
          <span className="ml-2 text-xs opacity-75">保存</span>
        </button>
        <div className="flex gap-2">
          {!platformCompatibility?.tray_online && onQuitApp && (
            <button
              onClick={onQuitApp}
              className="px-6 py-2 text-sm font-bold text-white bg-red-700/90 hover:bg-red-600 rounded-xl transition-all shadow-[0_4px_12px_rgba(220,38,38,0.3)] tracking-wider"
            >
              退出系统
              <span className="ml-2 text-xs opacity-75">退出</span>
            </button>
          )}
          <button
            onClick={onClose}
            className="px-6 py-2 text-sm font-bold text-white bg-gradient-to-r from-[var(--elaina-primary)] to-[var(--elaina-primary-light)] hover:opacity-90 rounded-xl transition-all shadow-[0_4px_12px_rgba(124,92,191,0.4)] tracking-wider"
          >
            合上书本
            <span className="ml-2 text-xs opacity-75">关闭</span>
          </button>
        </div>
      </div>
    </div>
  );
}
