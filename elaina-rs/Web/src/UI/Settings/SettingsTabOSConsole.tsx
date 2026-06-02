import type {
  ActionPlan,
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
  MemoryCounts,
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
} from "../../Service/commandBus";
import { commandBus } from "../../Service/commandBus";
import type { SettingsTab } from "../../Service/settingsTypes";
import type { TtsServiceStatus } from "../../Service/tts";
import { useState, useEffect, type ReactNode } from "react";

interface SettingsTabOSConsoleProps {
  settingsTab: SettingsTab;
  readinessGate: ReadinessGate | null;
  proactiveOs: ProactiveOsSnapshot | null;
  diagnosticsBundle: DiagnosticsBundle | null;
  lifeState: LifeStateSnapshot | null;
  environmentState: EnvironmentStateSnapshot | null;
  lifeNarrative: LifeNarrativeSnapshot | null;
  lifeIntents: LifeIntentSnapshot | null;
  internalMonologue: InternalMonologueSnapshot | null;
  v3ReleaseGate: V3ReleaseGateSnapshot | null;
  codingAgentSessions: CodingAgentSessionList | null;
  codingAgentSessionDetail: CodingAgentSessionDetail | null;
  codingAgentDiff: CodingAgentDiffSummary | null;
  codingAgentArtifacts: CodingAgentArtifactsResult | null;
  schedulerJobs: SchedulerJob[];
  schedulerState: SchedulerState | null;
  tasks: TaskRecord[];
  actionPlans: ActionPlan[];
  memoryProfile: MemoryProfile | null;
  memoryCounts: MemoryCounts;
  ttsServices: TtsServiceStatus[];
  ttsServiceBusy: string | null;
  securityAuditLog: SecurityAuditEntry[];
  securityGrants: SecurityGrant[];
  characters: CharacterSummary[];
  activeCharacterId: string;
  serviceLogTail: ServiceLogTail | null;
  onRefresh: () => void;
  onRefreshCodingAgentSessions: () => void;
  onInspectCodingAgentSession: (sessionId: string) => void;
  onStartCodingAgentSession: () => void;
  onCancelCodingAgentSession: (session: CodingAgentSession) => void;
  onDiscardCodingAgentSession: (session: CodingAgentSession) => void;
  onSendCodingAgentMessage: (session: CodingAgentSession) => void;
  onApproveCodingAgentStep: (session: CodingAgentSession, granted: boolean) => void;
  onRefreshTtsServices: () => void;
  onStartTtsService: (service: string) => void;
  onStopTtsService: (service: string) => void;
  onRestartTtsService: (service: string) => void;
  onRecoverFailedTtsServices: () => void;
  onReadTtsServiceLogs: (service: string) => void;
  onRunSchedulerJob: (id: string) => void;
  onEnableSchedulerJob: (id: string) => void;
  onDisableSchedulerJob: (id: string) => void;
  onTickScheduler: () => void;
  onSetProactiveMode: (mode: ProactiveModeId) => void;
  onWriteDiagnosticsBundle: () => void;
  onWriteV3ReleaseEvidence: () => void;
  onSetEnvironmentPermission: (granted: boolean) => void;
  onForceLifeTick: () => void;
  onResetLifeState: () => void;
}

const statusTone = (ok: boolean) =>
  ok
    ? "border-emerald-400/30 bg-emerald-950/30 text-emerald-300"
    : "border-rose-400/30 bg-rose-950/30 text-rose-300";

const lifecycleTone = (status: string) => {
  if (status === "completed" || status === "healthy" || status === "finished") return "text-emerald-300";
  if (status === "running" || status === "started") return "text-sky-300";
  if (status === "failed" || status === "degraded") return "text-rose-300";
  if (status === "cancelled" || status === "stopped") return "text-zinc-400";
  return "text-amber-300";
};

const countByStatus = <T extends { status: string }>(items: T[], status: string) =>
  items.filter((item) => item.status === status).length;

const isActiveCodingStatus = (status: string) =>
  status === "planned" || status === "starting" || status === "running" || status === "waiting_approval";

const compactPath = (path?: string | null) => {
  if (!path) return "-";
  const normalized = path.replace(/\\/g, "/");
  const parts = normalized.split("/").filter(Boolean);
  return parts.slice(-3).join("/") || normalized;
};

// ── PlanCardPreview ──────────────────────────────────────────────────

interface PlanCardData {
  title?: string;
  adapter_label?: string;
  adapter_icon?: string;
  risk_badge?: string;
  estimated_duration?: string;
  may_do?: string[];
  will_not_do?: string[];
  network_badge?: string;
  approval_context?: Record<string, unknown>;
}

function PlanCardPreview({ card }: { card: PlanCardData }) {
  const riskTone =
    card.risk_badge === "dangerous"
      ? "border-rose-400/40 bg-rose-950/25 text-rose-200"
      : "border-amber-400/40 bg-amber-950/25 text-amber-200";

  return (
    <div className="rounded-xl border border-[var(--elaina-gold)]/40 bg-[var(--elaina-gold)]/5 p-3">
      {/* Header */}
      <div className="flex items-center gap-2">
        <span className="text-lg">{card.adapter_icon ?? "💻"}</span>
        <span className="font-black text-[var(--elaina-gold)]">{card.title ?? "Coding Session Plan"}</span>
        <span className={`rounded-full px-2 py-0.5 text-[10px] font-black ${riskTone}`}>
          {card.risk_badge ?? "sensitive"}
        </span>
      </div>

      {/* Metadata */}
      <div className="mt-2 grid grid-cols-2 gap-1 text-[10px]">
        <span className="text-[var(--elaina-text-muted)]">
          Adapter: <span className="text-[var(--elaina-text)]">{card.adapter_label ?? "—"}</span>
        </span>
        <span className="text-[var(--elaina-text-muted)]">
          Est. duration: <span className="text-[var(--elaina-text)]">{card.estimated_duration ?? "—"}</span>
        </span>
      </div>

      {/* May do */}
      {card.may_do && card.may_do.length > 0 && (
        <div className="mt-2">
          <span className="text-[10px] font-black text-emerald-300">✅ May do:</span>
          <ul className="mt-1 grid gap-0.5 text-[10px] text-[var(--elaina-text-muted)]">
            {card.may_do.slice(0, 4).map((item, i) => (
              <li key={`may-${i}`}>· {item}</li>
            ))}
          </ul>
        </div>
      )}

      {/* Will NOT do */}
      {card.will_not_do && card.will_not_do.length > 0 && (
        <div className="mt-2">
          <span className="text-[10px] font-black text-rose-300">🚫 Will NOT do:</span>
          <ul className="mt-1 grid gap-0.5 text-[10px] text-[var(--elaina-text-muted)]">
            {card.will_not_do.slice(0, 4).map((item, i) => (
              <li key={`wont-${i}`}>· {item}</li>
            ))}
          </ul>
        </div>
      )}

      {/* Network badge */}
      {card.network_badge && (
        <div className="mt-2 rounded-lg border border-sky-400/25 bg-sky-950/20 px-2 py-1 text-[10px] text-sky-200">
          🌐 {card.network_badge}
        </div>
      )}
    </div>
  );
}

const formatUnknown = (value: unknown) => {
  if (value === null || value === undefined) return "none";
  try {
    return JSON.stringify(value);
  } catch {
    return String(value);
  }
};

export const SettingsTabOSConsole = ({
  settingsTab,
  readinessGate,
  proactiveOs,
  diagnosticsBundle,
  lifeState,
  environmentState,
  lifeNarrative,
  lifeIntents,
  internalMonologue,
  v3ReleaseGate,
  codingAgentSessions,
  codingAgentSessionDetail,
  codingAgentDiff,
  codingAgentArtifacts,
  schedulerJobs,
  schedulerState,
  tasks,
  actionPlans,
  memoryProfile,
  memoryCounts,
  ttsServices,
  ttsServiceBusy,
  securityAuditLog,
  securityGrants,
  characters,
  activeCharacterId,
  serviceLogTail,
  onRefresh,
  onRefreshCodingAgentSessions,
  onInspectCodingAgentSession,
  onStartCodingAgentSession,
  onCancelCodingAgentSession,
  onDiscardCodingAgentSession,
  onSendCodingAgentMessage,
  onApproveCodingAgentStep,
  onRefreshTtsServices,
  onStartTtsService,
  onStopTtsService,
  onRestartTtsService,
  onRecoverFailedTtsServices,
  onReadTtsServiceLogs,
  onRunSchedulerJob,
  onEnableSchedulerJob,
  onDisableSchedulerJob,
  onTickScheduler,
  onSetProactiveMode,
  onWriteDiagnosticsBundle,
  onWriteV3ReleaseEvidence,
  onSetEnvironmentPermission,
  onForceLifeTick,
  onResetLifeState,
}: SettingsTabOSConsoleProps) => {
  const [selectedDiaryPath, setSelectedDiaryPath] = useState<string | null>(null);
  const [diaryContent, setDiaryContent] = useState<string | null>(null);
  const [diaryLoading, setDiaryLoading] = useState(false);

  useEffect(() => {
    if (!selectedDiaryPath) {
      setDiaryContent(null);
      return;
    }
    setDiaryLoading(true);
    commandBus.readWorldArtifact(selectedDiaryPath)
      .then((res) => {
        const art = res.artifacts?.find((a) => a.path === selectedDiaryPath);
        setDiaryContent(art ? art.content : "无法读取日记内容。");
      })
      .catch((err) => {
        setDiaryContent(`加载失败: ${err}`);
      })
      .finally(() => {
        setDiaryLoading(false);
      });
  }, [selectedDiaryPath]);

  if (settingsTab !== "os") return null;

  const failedTasks = countByStatus(tasks, "failed");
  const runningTasks = countByStatus(tasks, "running");
  const failedPlans = countByStatus(actionPlans, "failed");
  const runningPlans = countByStatus(actionPlans, "running");
  const onlineServices = ttsServices.filter((service) => service.online).length;
  const deniedSecurity = securityAuditLog.filter((entry) => !entry.allowed).length;
  const enabledSchedulerJobs = schedulerJobs.filter((job) => job.status === "enabled").length;
  const autoSchedulerJobs = schedulerJobs.filter((job) => job.auto_execute).length;
  const activeCharacter = characters.find((character) => character.id === activeCharacterId);
  const lifePct = (value?: number | null) => `${Math.round((value ?? 0) * 100)}%`;
  const scorePct = (value?: number | null) => `${Math.round(value ?? 0)}%`;
  const monologueEntries = internalMonologue?.entries ?? [];
  const relationship = lifeState?.relationship;
  const relationshipMilestones = relationship?.milestones ?? [];
  const relationshipMemories = relationship?.key_shared_memories ?? [];
  const activeIntents = lifeIntents?.active ?? [];
  const intentHistory = lifeIntents?.history ?? [];
  const codingSessions = codingAgentSessions?.sessions ?? [];
  const activeCodingSessions = codingSessions.filter((session) => isActiveCodingStatus(session.status)).length;
  const selectedCodingSession = codingAgentSessionDetail?.session ?? null;
  const selectedCodingSessionId = selectedCodingSession?.session_id ?? "";
  const selectedHasPendingApproval = Boolean(selectedCodingSession?.pending_approval);
  const codingDiagnostics = [
    ...(codingAgentSessions?.diagnostics ?? []),
    ...(codingAgentSessionDetail?.diagnostics ?? []),
  ].filter(Boolean);

  return (
    <div className="flex flex-col gap-4 text-xs text-[var(--elaina-text-main)]">
      <div className="relative overflow-hidden rounded-3xl border border-[var(--elaina-border-glass)] bg-[radial-gradient(circle_at_12%_10%,rgba(248,216,122,0.18),transparent_28%),linear-gradient(135deg,rgba(9,13,24,0.92),rgba(34,27,49,0.82))] p-5 shadow-[0_18px_50px_rgba(0,0,0,0.38)]">
        <div className="absolute right-0 top-0 h-28 w-28 rounded-full bg-[var(--elaina-primary)]/20 blur-3xl" />
        <div className="relative flex flex-wrap items-start justify-between gap-3">
          <div>
            <div className="text-[10px] uppercase tracking-[0.28em] text-[var(--elaina-text-muted)]">
              Personal Role OS
            </div>
            <h4 className="mt-1 text-2xl font-black text-[var(--elaina-gold)] drop-shadow-[0_0_10px_var(--elaina-gold-glow)]">
              Elaina 系统控制台
            </h4>
            <p className="mt-2 max-w-[620px] text-[11px] leading-relaxed text-[var(--elaina-text-muted)]">
              这里聚合内核自检、行动队列、服务主管、主动模式、插件安全、记忆层和角色状态。v3.0 的目标是让 Elaina 能被观察、打断、授权和托管。
            </p>
          </div>
          <button
            onClick={onRefresh}
            className="rounded-xl border border-[var(--elaina-gold)]/30 bg-[var(--elaina-gold)]/15 px-4 py-2 text-[11px] font-black tracking-wider text-[var(--elaina-gold)] shadow-[0_0_18px_rgba(248,216,122,0.12)] transition-all hover:bg-[var(--elaina-gold)]/25"
          >
            刷新控制台
          </button>
        </div>

        <div className="relative mt-5 grid grid-cols-2 gap-3 md:grid-cols-3 xl:grid-cols-6">
          <MetricCard label="Readiness" value={readinessGate?.ready ? "READY" : "CHECK"} tone={readinessGate?.ready ? "ok" : "warn"} />
          <MetricCard label="Tasks" value={`${runningTasks}/${tasks.length}`} sub={`${failedTasks} failed`} tone={failedTasks ? "bad" : runningTasks ? "live" : "ok"} />
          <MetricCard label="Action Plans" value={`${runningPlans}/${actionPlans.length}`} sub={`${failedPlans} failed`} tone={failedPlans ? "bad" : runningPlans ? "live" : "ok"} />
          <MetricCard label="Scheduler" value={`${enabledSchedulerJobs}/${schedulerJobs.length}`} sub="daily os jobs" tone={enabledSchedulerJobs ? "live" : "warn"} />
          <MetricCard label="Coding" value={`${activeCodingSessions}/${codingSessions.length}`} sub={codingAgentSessions?.enabled ? "enabled" : "not loaded"} tone={activeCodingSessions ? "live" : codingAgentSessions?.enabled ? "ok" : "warn"} />
          <MetricCard label="TTS Services" value={`${onlineServices}/${ttsServices.length}`} sub={ttsServiceBusy ? `busy: ${ttsServiceBusy}` : "supervised"} tone={onlineServices ? "live" : "warn"} />
        </div>
      </div>

      <Panel title="Coding Agents">
        <div className="mb-3 flex flex-wrap items-center justify-between gap-3">
          <div className="grid flex-1 grid-cols-2 gap-2 md:grid-cols-4">
            <MiniStat label="Enabled" value={codingAgentSessions?.enabled ? "yes" : "no"} />
            <MiniStat label="Sessions" value={`${codingAgentSessions?.total ?? codingSessions.length}`} />
            <MiniStat label="Active" value={`${activeCodingSessions}`} />
            <MiniStat label="Selected" value={selectedCodingSession?.adapter ?? "none"} />
          </div>
          <div className="flex flex-wrap items-center gap-1.5">
            <ServiceButton label="Refresh" onClick={onRefreshCodingAgentSessions} />
            <ServiceButton label="Start" onClick={onStartCodingAgentSession} />
          </div>
        </div>

        <div className="grid gap-4 xl:grid-cols-[1.05fr_0.95fr]">
          <div className="grid gap-2">
            {codingSessions.slice(0, 10).map((session) => {
              const selected = selectedCodingSessionId === session.session_id;
              return (
                <div
                  key={session.session_id}
                  className={`grid gap-3 rounded-2xl border p-3 md:grid-cols-[1fr_auto] ${
                    selected
                      ? "border-[var(--elaina-gold)]/50 bg-[var(--elaina-gold)]/10"
                      : "border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20"
                  }`}
                >
                  <div className="min-w-0">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="font-black">{session.adapter}</span>
                      <span className={`text-[10px] font-black ${lifecycleTone(session.status)}`}>
                        {session.status}
                      </span>
                      {session.pid && (
                        <span className="font-mono text-[10px] text-sky-300">pid {session.pid}</span>
                      )}
                    </div>
                    <div className="mt-1 truncate font-mono text-[10px] text-[var(--elaina-text-muted)]">
                      {session.session_id} · {compactPath(session.worktree_path ?? session.workspace_root)}
                    </div>
                    <div className="mt-1 truncate text-[10px] text-[var(--elaina-text-muted)]">
                      {session.current_step ?? "idle"} · {session.updated_at}
                    </div>
                  </div>
                  <div className="flex flex-wrap items-center gap-1.5">
                    <ServiceButton label="Inspect" onClick={() => onInspectCodingAgentSession(session.session_id)} />
                    <ServiceButton
                      label="Cancel"
                      disabled={!isActiveCodingStatus(session.status)}
                      onClick={() => onCancelCodingAgentSession(session)}
                    />
                    <ServiceButton
                      label="Discard"
                      disabled={session.status === "archived"}
                      onClick={() => onDiscardCodingAgentSession(session)}
                    />
                  </div>
                </div>
              );
            })}
            {codingSessions.length === 0 && <EmptyLine text="暂无 coding-agent sessions。" />}
            {codingDiagnostics.length > 0 && (
              <div className="rounded-xl border border-amber-400/25 bg-amber-950/20 p-3 font-mono text-[10px] leading-relaxed text-amber-100/85">
                {codingDiagnostics.slice(0, 5).join("\n")}
              </div>
            )}
          </div>

          <div className="grid gap-3">
            {selectedCodingSession ? (
              <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="font-black text-[var(--elaina-gold)]">
                    {selectedCodingSession.adapter} / {selectedCodingSession.status}
                  </span>
                  <div className="flex flex-wrap items-center gap-1.5">
                    <span className="font-mono text-[10px] text-[var(--elaina-text-muted)]">
                      {selectedCodingSession.session_id}
                    </span>
                    <ServiceButton label="Message" onClick={() => onSendCodingAgentMessage(selectedCodingSession)} />
                    <ServiceButton
                      label="Approve"
                      disabled={!selectedHasPendingApproval}
                      onClick={() => onApproveCodingAgentStep(selectedCodingSession, true)}
                    />
                    <ServiceButton
                      label="Reject"
                      disabled={!selectedHasPendingApproval}
                      onClick={() => onApproveCodingAgentStep(selectedCodingSession, false)}
                    />
                  </div>
                </div>
                <div className="mt-3 grid grid-cols-2 gap-2">
                  <MiniStat label="Branch" value={selectedCodingSession.worktree_branch ?? "-"} />
                  <MiniStat label="Worktree" value={compactPath(selectedCodingSession.worktree_path)} />
                  <MiniStat label="PID" value={`${selectedCodingSession.pid ?? "-"}`} />
                  <MiniStat label="Exit" value={`${selectedCodingSession.exit_code ?? "-"}`} />
                </div>
                {(() => {
                  const pending = selectedCodingSession.pending_approval as Record<string, unknown> | null;
                  const ctx = pending?.context as PlanCardData | undefined;
                  const crd = pending?.card as PlanCardData | undefined;
                  const cardData = ctx ?? crd ?? null;
                  if (cardData?.adapter_icon || cardData?.adapter_label || cardData?.may_do || cardData?.will_not_do) {
                    return (
                      <div className="mt-3">
                        <PlanCardPreview card={cardData} />
                      </div>
                    );
                  }
                  return (
                    <pre className="mt-3 max-h-24 overflow-auto rounded-xl border border-[var(--elaina-border-glass)] bg-black/40 p-3 font-mono text-[10px] leading-relaxed text-amber-100/85">
                      pending: {formatUnknown(pending)}
                    </pre>
                  );
                })()}
                <pre className="mt-3 max-h-24 overflow-auto rounded-xl border border-[var(--elaina-border-glass)] bg-black/40 p-3 font-mono text-[10px] leading-relaxed text-sky-100/85">
                  control: {formatUnknown(selectedCodingSession.last_control_result)}
                </pre>
                <pre className="mt-3 max-h-44 overflow-auto rounded-xl border border-[var(--elaina-border-glass)] bg-black/45 p-3 font-mono text-[10px] leading-relaxed text-emerald-100/85">
                  {codingAgentSessionDetail?.log_tail || selectedCodingSession.last_stderr_tail || "(empty log)"}
                </pre>
              </div>
            ) : (
              <EmptyLine text="选择一个 coding session 查看详情。" />
            )}

            {codingAgentDiff && (
              <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="font-black text-[var(--elaina-gold)]">Diff</span>
                  <span className="font-mono text-[10px] text-sky-300">
                    {codingAgentDiff.file_count} files {codingAgentDiff.diff_truncated ? "· truncated" : ""}
                  </span>
                </div>
                <div className="mt-2 grid gap-1">
                  {codingAgentDiff.changed_files.slice(0, 6).map((file) => (
                    <div key={file} className="truncate rounded-lg border border-[var(--elaina-border-glass)] bg-black/20 px-2 py-1 font-mono text-[10px] text-[var(--elaina-text-muted)]">
                      {file}
                    </div>
                  ))}
                </div>
                <pre className="mt-3 max-h-44 overflow-auto rounded-xl border border-[var(--elaina-border-glass)] bg-black/45 p-3 font-mono text-[10px] leading-relaxed text-sky-100/85">
                  {codingAgentDiff.diff_text || codingAgentSessionDetail?.diff_summary || "(empty diff)"}
                </pre>
              </div>
            )}

            {codingAgentArtifacts && codingAgentArtifacts.artifacts.length > 0 && (
              <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
                <div className="mb-2 font-black text-[var(--elaina-gold)]">Artifacts</div>
                <div className="grid gap-1">
                  {codingAgentArtifacts.artifacts.slice(0, 8).map((artifact) => (
                    <div key={artifact} className="truncate rounded-lg border border-[var(--elaina-border-glass)] bg-black/20 px-2 py-1 font-mono text-[10px] text-[var(--elaina-text-muted)]">
                      {artifact}
                    </div>
                  ))}
                </div>
              </div>
            )}
          </div>
        </div>
      </Panel>

      <Panel title="主动 OS">
        <div className="grid gap-4 xl:grid-cols-[0.9fr_1.1fr]">
          <div className="space-y-3">
            <div className="grid grid-cols-2 gap-2 md:grid-cols-4">
              {(proactiveOs?.modes ?? []).map((mode) => {
                const active = proactiveOs?.current_mode === mode.id;
                return (
                  <button
                    key={mode.id}
                    onClick={() => onSetProactiveMode(mode.id)}
                    className={`min-h-[78px] rounded-2xl border px-3 py-2 text-left transition-all ${
                      active
                        ? "border-[var(--elaina-gold)] bg-[var(--elaina-gold)]/15 text-[var(--elaina-gold)] shadow-[0_0_18px_rgba(248,216,122,0.12)]"
                        : "border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 text-[var(--elaina-text-main)] hover:bg-white/5"
                    }`}
                  >
                    <div className="text-sm font-black">{mode.label}</div>
                    <div className="mt-1 text-[10px] leading-snug text-[var(--elaina-text-muted)]">
                      {mode.scheduler_behavior}
                    </div>
                  </button>
                );
              })}
            </div>
            {!proactiveOs && <EmptyLine text="还没有读取 proactive_os。" />}
            {proactiveOs && (
              <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="font-black text-[var(--elaina-gold)]">
                    {proactiveOs.current_mode.toUpperCase()} 策略
                  </span>
                  <span className={`rounded-full border px-2 py-0.5 text-[9px] font-black ${statusTone(proactiveOs.auto_execute_policy.auto_execute_allowed)}`}>
                    {proactiveOs.auto_execute_policy.auto_execute_allowed ? "AUTO READY" : "QUEUE ONLY"}
                  </span>
                </div>
                <div className="mt-3 grid grid-cols-3 gap-2">
                  <MiniStat label="Allowed" value={`${proactiveOs.auto_execute_policy.allowed_job_ids.length}`} />
                  <MiniStat label="Queue" value={`${proactiveOs.auto_execute_policy.queue_only_job_ids.length}`} />
                  <MiniStat label="Blocked" value={`${proactiveOs.auto_execute_policy.blocked_job_ids.length}`} />
                </div>
                <div className="mt-3 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">
                  review: {proactiveOs.auto_execute_policy.review_required_capabilities.join(", ")}
                </div>
              </div>
            )}
          </div>

          <div className="grid gap-3">
            <div className="grid grid-cols-2 gap-2 md:grid-cols-4">
              <MiniStat label="Active Grants" value={`${proactiveOs?.permission_center.active_grants ?? 0}`} />
              <MiniStat label="Expired" value={`${proactiveOs?.permission_center.expired_grants ?? 0}`} />
              <MiniStat label="Denied" value={`${proactiveOs?.permission_center.denied_audit_entries ?? 0}`} />
              <MiniStat label="Audit" value={`${proactiveOs?.permission_center.recent_audit_entries ?? 0}`} />
            </div>
            <div className="max-h-72 overflow-auto rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
              <div className="mb-2 text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">Task / Action Timeline</div>
              <div className="grid gap-2">
                {(proactiveOs?.timeline ?? []).slice(0, 8).map((item) => (
                  <div key={`${item.kind}:${item.id}`} className="grid grid-cols-[1fr_auto] gap-3 rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 px-3 py-2">
                    <div className="min-w-0">
                      <div className="truncate font-bold">{item.title}</div>
                      <div className="mt-0.5 truncate font-mono text-[10px] text-[var(--elaina-text-muted)]">
                        {item.kind} · {item.source} · {item.updated_at}
                      </div>
                    </div>
                    <span className={`self-start text-[10px] font-black ${lifecycleTone(item.status)}`}>{item.status}</span>
                  </div>
                ))}
                {(!proactiveOs || proactiveOs.timeline.length === 0) && <EmptyLine text="暂无任务时间线。" />}
              </div>
            </div>
          </div>
        </div>
      </Panel>

      <Panel title="Environmental OS / 环境感知">
        <div className="grid gap-4 xl:grid-cols-[0.95fr_1.05fr]">
          <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3 flex flex-col gap-3 justify-between">
            <div>
              <div className="flex flex-wrap items-center justify-between gap-2 border-b border-white/5 pb-2">
                <div>
                  <div className="text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">
                    Presence State
                  </div>
                  <div className="mt-1 text-base font-black text-[var(--elaina-gold)] font-serif">
                    {(() => {
                      const presence = environmentState?.presence || "away";
                      const presenceConfig: Record<string, { label: string, color: string, desc: string, pulse: boolean }> = {
                        active: { label: "活跃 / Active", color: "text-violet-400 border-violet-400/35 bg-violet-950/20", desc: "检测到近期用户输入，正处于专注互动状态。", pulse: true },
                        passive: { label: "消极 / Passive", color: "text-amber-400 border-amber-400/35 bg-amber-950/20", desc: "屏幕点亮但无输入。可能在阅读、看视频或短暂离开。", pulse: false },
                        away: { label: "暂离 / Away", color: "text-zinc-400 border-zinc-500/30 bg-zinc-900/10", desc: "无输入时间已达5分钟，判定用户目前已离开电脑前。", pulse: false },
                        returning: { label: "返回中 / Returning", color: "text-emerald-400 border-emerald-400/35 bg-emerald-950/20", desc: "刚从暂离状态恢复输入，正在重新连接交互。", pulse: true },
                      };
                      return presenceConfig[presence]?.label || presence;
                    })()}
                  </div>
                </div>
                {(() => {
                  const presence = environmentState?.presence || "away";
                  const presenceConfig: Record<string, { label: string, color: string, desc: string, pulse: boolean }> = {
                    active: { label: "活跃 / Active", color: "text-violet-400 border-violet-400/35 bg-violet-950/20", desc: "检测到近期用户输入，正处于专注互动状态。", pulse: true },
                    passive: { label: "消极 / Passive", color: "text-amber-400 border-amber-400/35 bg-amber-950/20", desc: "屏幕点亮但无输入。可能在阅读、看视频或短暂离开。", pulse: false },
                    away: { label: "暂离 / Away", color: "text-zinc-400 border-zinc-500/30 bg-zinc-900/10", desc: "无输入时间已达5分钟，判定用户目前已离开电脑前。", pulse: false },
                    returning: { label: "返回中 / Returning", color: "text-emerald-400 border-emerald-400/35 bg-emerald-950/20", desc: "刚从暂离状态恢复输入，正在重新连接交互。", pulse: true },
                  };
                  return (
                    <div className={`flex items-center gap-1.5 px-2.5 py-0.5 rounded-full border text-[10px] font-black ${presenceConfig[presence]?.color || ""}`}>
                      {presenceConfig[presence]?.pulse && (
                        <span className="relative flex h-2 w-2">
                          <span className="animate-ping absolute inline-flex h-full w-full rounded-full bg-current opacity-75"></span>
                          <span className="relative inline-flex rounded-full h-2 w-2 bg-current"></span>
                        </span>
                      )}
                      <span>{presence.toUpperCase()}</span>
                    </div>
                  );
                })()}
              </div>
              <p className="mt-2 text-[11px] leading-relaxed text-[var(--elaina-text-muted)] font-serif">
                {(() => {
                  const presence = environmentState?.presence || "away";
                  const presenceConfig: Record<string, { label: string, color: string, desc: string, pulse: boolean }> = {
                    active: { label: "活跃 / Active", color: "text-violet-400 border-violet-400/35 bg-violet-950/20", desc: "检测到近期用户输入，正处于专注互动状态。", pulse: true },
                    passive: { label: "消极 / Passive", color: "text-amber-400 border-amber-400/35 bg-amber-950/20", desc: "屏幕点亮但无输入。可能在阅读、看视频或短暂离开。", pulse: false },
                    away: { label: "暂离 / Away", color: "text-zinc-400 border-zinc-500/30 bg-zinc-900/10", desc: "无输入时间已达5分钟，判定用户目前已离开电脑前。", pulse: false },
                    returning: { label: "返回中 / Returning", color: "text-emerald-400 border-emerald-400/35 bg-emerald-950/20", desc: "刚从暂离状态恢复输入，正在重新连接交互。", pulse: true },
                  };
                  return presenceConfig[presence]?.desc || "";
                })()}
              </p>
              <div className="mt-2 text-[10px] text-[var(--elaina-text-muted)] font-mono">
                最近活跃时间: {environmentState?.last_active_at ? new Date(environmentState.last_active_at).toLocaleString() : "暂无记录"}
              </div>
            </div>

            <div className="border-t border-white/5 pt-3">
              <div className="text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)] mb-2">
                Foreground App Sensing / 前台窗口感知 (Opt-in)
              </div>
              {environmentState?.permission_granted ? (
                <div className="rounded-xl bg-black/20 border border-[var(--elaina-border-glass)] p-2.5 flex flex-col gap-1.5 mb-2">
                  <div className="flex items-center justify-between">
                    <span className="text-[10px] text-[var(--elaina-text-muted)] font-serif">当前前台分类:</span>
                    <span className="px-2 py-0.5 rounded bg-[var(--elaina-primary)]/20 text-[var(--elaina-gold)] font-bold text-[10px] font-mono">
                      {environmentState.screen_context || "Unknown"}
                    </span>
                  </div>
                  <div className="text-[10px] leading-relaxed text-slate-300 font-serif">
                    {environmentState.screen_context === "Editor" && "💻 Elaina 识别您在开发/写作，她会尽量保持安静不打扰您的专注。"}
                    {environmentState.screen_context === "Game" && "🎮 Elaina 识别您在游戏，她会在您游戏时默默陪伴，并触发趣味吐槽。"}
                    {environmentState.screen_context === "Browser" && "🌐 Elaina 识别您在浏览网页，她会乐于同您闲聊和互动。"}
                    {(environmentState.screen_context === "Other" || environmentState.screen_context === "Unknown" || !environmentState.screen_context) && "💼 混杂或日常办公前台，使用标准交互策略。"}
                  </div>
                </div>
              ) : (
                <div className="rounded-xl bg-rose-950/10 border border-rose-500/10 p-2.5 text-[10px] leading-relaxed text-[var(--elaina-text-muted)] mb-2 font-serif">
                  🔒 前台窗口标题收集权限未启用。Elaina 无法识别您的前台应用（仅在本地提取并自动分类，保障隐私安全）。
                </div>
              )}
              <div className="flex items-center justify-between gap-2">
                <span className="text-[9px] text-[var(--elaina-text-muted)] max-w-[200px] font-serif">
                  * 权限仅影响本地标题匹配，分类完全在本地运行，绝不上传任何隐私。
                </span>
                <button
                  onClick={() => onSetEnvironmentPermission(!environmentState?.permission_granted)}
                  className={`px-3 py-1.5 rounded-lg text-[10px] font-black transition-all border cursor-pointer ${
                    environmentState?.permission_granted
                      ? "bg-rose-500/10 border-rose-500/30 text-rose-300 hover:bg-rose-500/20"
                      : "bg-emerald-500/15 border-emerald-500/35 text-emerald-300 hover:bg-emerald-500/25"
                  }`}
                >
                  {environmentState?.permission_granted ? "禁用窗口嗅探" : "启用窗口嗅探"}
                </button>
              </div>
            </div>
          </div>

          <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3 flex flex-col justify-between min-h-[220px]">
            <div>
              <div className="text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">
                Hourly Active Routine / 每日活跃模式图谱
              </div>
              <p className="mt-1 text-[10px] leading-relaxed text-[var(--elaina-text-muted)] font-serif">
                记录在每个小时内，您保持活跃的 tick 次数。用于自动习得您的日常作息 routine。
              </p>
            </div>
            
            <div className="mt-3 flex items-end justify-between h-28 border-b border-white/10 pb-1 gap-1 px-1">
              {Array.from({ length: 24 }).map((_, i) => {
                const ticks = environmentState?.activity_patterns.hourly_active_ticks?.[i] || 0;
                const activeTicks = environmentState?.activity_patterns.hourly_active_ticks || [];
                const maxTick = activeTicks.length > 0 ? Math.max(...activeTicks) : 1;
                const pct = maxTick > 0 ? (ticks / maxTick) * 100 : 0;
                return (
                  <div key={i} className="group relative flex-1 flex flex-col justify-end h-full items-center">
                    <div 
                      className={`w-full bg-gradient-to-t from-[var(--elaina-primary)] to-[var(--elaina-gold)] rounded-t hover:brightness-125 transition-all duration-300 cursor-pointer ${ticks > 0 ? "shadow-[0_0_8px_rgba(248,216,122,0.15)]" : ""}`}
                      style={{ height: `${Math.max(pct, ticks > 0 ? 4 : 1)}%` }}
                    />
                    <div className="absolute bottom-full mb-1 hidden group-hover:block z-10 bg-slate-950/95 text-[9px] text-[var(--elaina-gold)] px-1.5 py-0.5 rounded border border-[var(--elaina-border-glass)] whitespace-nowrap shadow-xl font-mono">
                      {i}点: {ticks} ticks
                    </div>
                  </div>
                );
              })}
            </div>
            <div className="flex justify-between text-[9px] font-mono text-[var(--elaina-text-muted)] mt-1 px-1">
              <span>00:00</span>
              <span>06:00</span>
              <span>12:00</span>
              <span>18:00</span>
              <span>23:00</span>
            </div>
            <div className="mt-2 text-[9px] text-[var(--elaina-text-muted)] font-mono flex items-center justify-between border-t border-white/5 pt-2">
              <span>总观测点数: {environmentState?.activity_patterns.total_observed_ticks || 0}</span>
              <span>学习强度: {environmentState?.activity_patterns.total_observed_ticks ? "已建立心智模型" : "开始学习作息"}</span>
            </div>
          </div>
        </div>
      </Panel>

      <Panel title="Life OS">
        <div className="grid gap-4 xl:grid-cols-[0.9fr_1.1fr]">
          <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-white/5 pb-2">
              <div>
                <div className="text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">
                  Emotion & Drive
                </div>
                <div className="mt-1 text-lg font-black text-[var(--elaina-gold)]">
                  {lifeState?.emotion.mood ?? "unknown"} / {lifeState?.needs.dominant ?? "unknown"}
                </div>
              </div>
              <div className="flex items-center gap-1.5">
                <button
                  onClick={onForceLifeTick}
                  className="rounded bg-violet-600/30 hover:bg-violet-600/50 border border-violet-500/30 px-2 py-1 text-[9px] font-black text-violet-200 cursor-pointer"
                >
                  ⚡ 强制Tick
                </button>
                <button
                  onClick={onResetLifeState}
                  className="rounded bg-rose-600/20 hover:bg-rose-600/40 border border-rose-500/25 px-2 py-1 text-[9px] font-black text-rose-200 cursor-pointer"
                >
                  🔄 重置生命
                </button>
                <span className={`rounded-full border px-2 py-0.5 text-[9px] font-black ${statusTone(Boolean(lifeState?.energy.can_be_proactive))}`}>
                  {lifeState?.energy.can_be_proactive ? "PROACTIVE OK" : "LOW ENERGY"}
                </span>
              </div>
            </div>
            <div className="mt-2 font-mono text-[10px] text-[var(--elaina-text-muted)]">
              rhythm: {lifeState?.time.rhythm?.id ?? "unknown"} · raw need {lifeState?.needs.dominant_raw ?? "unknown"}
            </div>
            <div className="mt-3 grid grid-cols-2 gap-2 md:grid-cols-4">
              <MiniStat label="Curiosity" value={lifePct(lifeState?.needs.curiosity)} />
              <MiniStat label="Expression" value={lifePct(lifeState?.needs.expression)} />
              <MiniStat label="Connection" value={lifePct(lifeState?.needs.connection)} />
              <MiniStat label="Rest" value={lifePct(lifeState?.needs.rest)} />
            </div>
            <div className="mt-3 grid grid-cols-2 gap-2">
              <MiniStat label="Valence" value={lifePct((lifeState?.emotion.valence ?? 0) / 2 + 0.5)} />
              <MiniStat label="Arousal" value={lifePct(lifeState?.emotion.arousal)} />
              <MiniStat label="Energy" value={`${lifePct(lifeState?.energy.level)} ${lifeState?.energy.label ?? ""}`} />
              <MiniStat label="Ticks" value={`${lifeState?.tick_count ?? 0}`} />
            </div>
            <div className="mt-3 grid grid-cols-2 gap-2">
              <MiniStat label="Local Hour" value={`${lifeState?.time.local_hour ?? "--"}`} />
              <MiniStat label="Absence" value={lifeState?.time.absence ?? "unknown"} />
              <MiniStat label="Days Away" value={`${lifeState?.time.days_since_last_interaction ?? 0}`} />
              <MiniStat label="Proactive" value={lifePct(lifeState?.time.rhythm?.proactive_weight)} />
            </div>
            <div className="mt-3 rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">
              {lifeState?.needs.hint ?? "life_state 尚未读取。"}
            </div>
          </div>

          <div className="grid gap-3">
            <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="font-black text-[var(--elaina-gold)]">Expression Advice</span>
                <span className="font-mono text-[10px] text-sky-300">
                  {lifeState?.expression.expression_id ?? "idle"} · {lifeState?.expression.motion_group ?? "mood_normal"}
                </span>
              </div>
              <div className="mt-2 text-[11px] leading-relaxed text-[var(--elaina-text-muted)]">
                voice: {lifeState?.expression.voice_tone ?? "balanced"}
              </div>
              <div className="mt-1 text-[10px] leading-relaxed text-sky-300">
                rhythm: {lifeState?.time.rhythm?.label ?? "not loaded"} · greeting: {lifeState?.time.rhythm?.greeting_style ?? "unknown"}
              </div>
              <div className="mt-2 rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">
                {lifeState?.expression.dialogue_style ?? "no dialogue style advice loaded"}
              </div>
            </div>
            <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
              <div className="text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">Trace</div>
              <div className="mt-2 grid grid-cols-2 gap-2">
                <MiniStat label="Time" value={lifeState?.time.phase ?? "unknown"} />
                <MiniStat label="Season" value={lifeState?.time.season ?? "unknown"} />
              </div>
              <div className="mt-2 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">
                {lifeState?.time.description ?? "time context not loaded"}
              </div>
              <div className="mt-2 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">
                {lifeState?.time.absence_guidance ?? "absence guidance not loaded"}
              </div>
              <div className="mt-2 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">
                {lifeState?.time.season_hint ?? "season hint not loaded"}
              </div>
              <div className="mt-2 truncate font-mono text-[10px] text-[var(--elaina-text-muted)]">
                last event: {lifeState?.emotion.last_event?.kind ?? "none"} · {lifeState?.emotion.last_event?.effect ?? "no trigger yet"}
              </div>
            </div>
          </div>
        </div>
      </Panel>

      <Panel title="Relationship OS">
        <div className="grid gap-4 xl:grid-cols-[0.85fr_1.15fr]">
          <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div>
                <div className="text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">
                  Phase & Trust
                </div>
                <div className="mt-1 text-lg font-black text-[var(--elaina-gold)]">
                  {relationship?.phase ?? "unknown"}
                </div>
              </div>
              <span className={`rounded-full border px-2 py-0.5 text-[9px] font-black ${statusTone(Boolean(relationship))}`}>
                {relationship ? "PERSISTED" : "UNLOADED"}
              </span>
            </div>
            <div className="mt-3 grid grid-cols-2 gap-2">
              <MiniStat label="Intimacy" value={scorePct(relationship?.intimacy)} />
              <MiniStat label="Trust" value={scorePct(relationship?.trust)} />
              <MiniStat label="Shared" value={`${relationship?.shared_experience_count ?? 0}`} />
              <MiniStat label="Today" value={`${relationship?.interaction_density_today ?? 0}`} />
            </div>
            <div className="mt-3 grid grid-cols-2 gap-2">
              <MiniStat label="Streak" value={`${relationship?.interaction_streak_days ?? 0}d`} />
              <MiniStat label="Longest" value={`${relationship?.longest_interaction_streak_days ?? 0}d`} />
              <MiniStat label="Warmth" value={lifePct(relationship?.behavior.warmth)} />
              <MiniStat label="Proactive" value={`${relationship?.behavior.proactive_weight_multiplier ?? 0}x`} />
            </div>
            <div className="mt-3 rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">
              disclosure: {relationship?.behavior.self_disclosure ?? "unknown"} · teasing: {relationship?.behavior.teasing_allowed ? "allowed" : "locked"} · distance: {relationship?.behavior.physical_distance ?? "unknown"} · expression: {relationship?.behavior.expression_bias ?? "unknown"}
            </div>
            <div className="mt-2 rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3 text-[10px] leading-relaxed text-sky-300">
              {relationship?.behavior.dialogue_modifier ?? "relationship behavior not loaded"}
            </div>
          </div>

          <div className="grid gap-3">
            <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
              <div className="mb-2 text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">
                Milestones
              </div>
              <div className="grid max-h-44 gap-2 overflow-auto">
                {relationshipMilestones.slice(-5).reverse().map((milestone) => (
                  <div key={milestone.id} className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <span className="font-black text-[var(--elaina-gold)]">{milestone.title}</span>
                      <span className="font-mono text-[10px] text-[var(--elaina-text-muted)]">{milestone.kind}</span>
                    </div>
                    <div className="mt-1 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">
                      {milestone.description}
                    </div>
                  </div>
                ))}
                {relationshipMilestones.length === 0 && <EmptyLine text="暂无 relationship_milestone。" />}
              </div>
            </div>
            <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
              <div className="mb-2 text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">
                Key Shared Memories
              </div>
              <div className="grid gap-2">
                {relationshipMemories.slice(-4).reverse().map((memory) => (
                  <div key={memory.key} className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3">
                    <div className="font-mono text-[10px] text-sky-300">{memory.key}</div>
                    <div className="mt-1 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">
                      {memory.summary}
                    </div>
                  </div>
                ))}
                {relationshipMemories.length === 0 && <EmptyLine text="暂无共享记忆锚点。" />}
              </div>
            </div>
          </div>
        </div>
      </Panel>

      <Panel title="Life Intents">
        <div className="grid gap-4 xl:grid-cols-[0.85fr_1.15fr]">
          <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div>
                <div className="text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">
                  Autonomous Queue
                </div>
                <div className="mt-1 text-lg font-black text-[var(--elaina-gold)]">
                  {activeIntents.length} active / {lifeIntents?.total_history ?? 0} history
                </div>
              </div>
              <span className={`rounded-full border px-2 py-0.5 text-[9px] font-black ${statusTone(Boolean(lifeIntents))}`}>
                {lifeIntents ? "LIFEINTENT" : "UNLOADED"}
              </span>
            </div>
            <div className="mt-3 grid grid-cols-2 gap-2">
              <MiniStat label="Pending" value={`${activeIntents.filter((intent) => intent.status === "pending").length}`} />
              <MiniStat label="Queued" value={`${activeIntents.filter((intent) => intent.status === "queued").length}`} />
              <MiniStat label="Expired" value={`${intentHistory.filter((entry) => entry.intent.status === "expired").length}`} />
              <MiniStat label="Suppressed" value={`${intentHistory.filter((entry) => entry.intent.status === "suppressed").length}`} />
            </div>
            <div className="mt-3 rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3 font-mono text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">
              scope: settings_read/life_intents · source: LifeEngine tick · bridge: runtime.life_intent tasks · TTL expiry writes history
            </div>
          </div>

          <div className="grid gap-3">
            <div className="grid max-h-56 gap-2 overflow-auto rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
              {activeIntents.map((intent) => (
                <div key={intent.id} className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <span className="font-black text-[var(--elaina-gold)]">{intent.kind}</span>
                    <span className="font-mono text-[10px] text-sky-300">
                      {intent.status} · p{intent.priority}
                    </span>
                  </div>
                  <div className="mt-1 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">
                    {intent.source_state.reason}
                  </div>
                  <div className="mt-1 truncate font-mono text-[10px] text-[var(--elaina-text-muted)]">
                    task: {intent.scheduler_task_id ?? "none"} · expires {intent.expires_at}
                  </div>
                </div>
              ))}
              {activeIntents.length === 0 && <EmptyLine text="暂无 active life_intent。" />}
            </div>
            <div className="grid max-h-44 gap-2 overflow-auto rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
              {intentHistory.slice(0, 5).map((entry) => (
                <div key={`${entry.intent.id}:${entry.resolved_at}`} className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <span className="font-black">{entry.intent.kind}</span>
                    <span className="font-mono text-[10px] text-[var(--elaina-text-muted)]">
                      {entry.intent.status} · {entry.reason}
                    </span>
                  </div>
                </div>
              ))}
              {intentHistory.length === 0 && <EmptyLine text="暂无 life_intent history。" />}
            </div>
          </div>
        </div>
      </Panel>

      <Panel title="Internal Monologue">
        <div className="grid gap-4 xl:grid-cols-[0.75fr_1.25fr]">
          <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div>
                <div className="text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">
                  Private Thought Stream
                </div>
                <div className="mt-1 text-lg font-black text-[var(--elaina-gold)]">
                  {internalMonologue?.total_entries ?? 0}/{internalMonologue?.max_entries ?? 200}
                </div>
              </div>
              <span className={`rounded-full border px-2 py-0.5 text-[9px] font-black ${statusTone(Boolean(internalMonologue?.private))}`}>
                {internalMonologue?.private ? "PRIVATE" : "UNLOADED"}
              </span>
            </div>
            <div className="mt-3 grid grid-cols-2 gap-2">
              <MiniStat label="Recent" value={`${monologueEntries.length}`} />
              <MiniStat label="Dialogue" value={internalMonologue?.promoted_to_dialogue ? "promoted" : "not injected"} />
            </div>
            <div className="mt-3 rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3 font-mono text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">
              scope: settings_read/internal_monologue · privacy: local · dialogue: not injected
            </div>
          </div>

          <div className="grid max-h-80 gap-2 overflow-auto rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
            {monologueEntries.map((entry) => (
              <div key={entry.id} className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="font-black text-[var(--elaina-gold)]">{entry.kind}</span>
                  <span className="font-mono text-[10px] text-[var(--elaina-text-muted)]">
                    {entry.state.mood} · {entry.state.dominant_need} · {entry.state.energy_label}
                  </span>
                </div>
                <div className="mt-2 text-[11px] leading-relaxed text-[var(--elaina-text-main)]">
                  {entry.thought}
                </div>
                <div className="mt-2 truncate font-mono text-[10px] text-[var(--elaina-text-muted)]">
                  {entry.trigger} · {entry.state.time_phase} · tick {entry.state.tick_count} · {entry.created_at}
                </div>
              </div>
            ))}
            {monologueEntries.length === 0 && <EmptyLine text="暂无 internal_monologue。" />}
          </div>
        </div>
      </Panel>

      <Panel title="Life Story / 生命叙事">
        <div className="grid gap-4 xl:grid-cols-[1.15fr_0.85fr]">
          <div className="flex flex-col gap-3">
            {/* Self-Reflection Summary Section */}
            <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
              <div className="text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">
                Self-Reflection Summary / 每日心境反思
              </div>
              <div className="mt-2 text-[11px] leading-relaxed text-[var(--elaina-text-main)] italic">
                {lifeNarrative?.reflection_summary ? (
                  `“ ${lifeNarrative.reflection_summary} ”`
                ) : (
                  "今日尚未进行深度反思总结。"
                )}
              </div>
            </div>

            {/* Growth Markers Section */}
            <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3 flex-1 flex flex-col min-h-[220px]">
              <div className="mb-2 text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">
                Growth Markers / 旅途蜕变印记
              </div>
              <div className="grid gap-2 overflow-y-auto max-h-[300px] flex-1 pr-1">
                {lifeNarrative?.growth_markers && lifeNarrative.growth_markers.length > 0 ? (
                  lifeNarrative.growth_markers.map((marker) => (
                    <div key={marker.id} className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3 flex items-start gap-3 transition-all hover:bg-white/[0.02]">
                      <span className="text-amber-400 text-xs mt-0.5">✦</span>
                      <div className="flex-1">
                        <div className="text-[11px] leading-relaxed text-[var(--elaina-text-main)]">
                          {marker.text}
                        </div>
                        <div className="mt-1 font-mono text-[9px] text-[var(--elaina-text-muted)]">
                          印刻于 {marker.created_at}
                        </div>
                      </div>
                    </div>
                  ))
                ) : (
                  <EmptyLine text="尚未留存任何成长印记。在与 Elaina 共同经历更多故事后，这里会被填满。" />
                )}
              </div>
            </div>
          </div>

          {/* Diary Timeline Section */}
          <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3 flex flex-col min-h-[340px]">
            <div className="mb-2 text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)] flex items-center justify-between">
              <span>Diary Timeline / 独白手札</span>
              <span className={`rounded-full border px-2 py-0.5 text-[9px] font-black ${statusTone(Boolean(lifeNarrative))}`}>
                {lifeNarrative ? "SYNCHRONIZED" : "UNLOADED"}
              </span>
            </div>
            <div className="grid gap-2 overflow-y-auto max-h-[360px] flex-1 pr-1">
              {lifeNarrative?.diaries && lifeNarrative.diaries.length > 0 ? (
                lifeNarrative.diaries.map((diary) => {
                  const datePart = diary.path.split("/").pop()?.replace(".md", "") ?? diary.title;
                  return (
                    <button
                      key={diary.path}
                      onClick={() => setSelectedDiaryPath(diary.path)}
                      className="w-full text-left rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3 hover:bg-[var(--elaina-primary)]/10 hover:border-[var(--elaina-primary)]/40 transition-all flex flex-col gap-1 group cursor-pointer"
                    >
                      <div className="flex items-center justify-between gap-2">
                        <span className="font-black text-[var(--elaina-gold)] group-hover:text-white transition-colors">
                          {diary.title || "手札"}
                        </span>
                        <span className="font-mono text-[10px] text-sky-300">
                          {datePart}
                        </span>
                      </div>
                      <div className="mt-0.5 text-[9px] text-[var(--elaina-text-muted)] flex items-center justify-between">
                        <span>{compactPath(diary.path)}</span>
                        <span>{diary.modified ? new Date(diary.modified).toLocaleTimeString() : ""}</span>
                      </div>
                    </button>
                  );
                })
              ) : (
                <EmptyLine text="日记本空空如也。等 Elaina 经历一天的活动，在夜幕降临时（默认 21:00）便会执笔书写。" />
              )}
            </div>
          </div>
        </div>
      </Panel>

      <div className="grid grid-cols-1 gap-4 xl:grid-cols-[1.15fr_0.85fr]">
        <Panel title="内核自检">
          <div className="mb-3 flex items-center justify-between rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/25 px-3 py-2">
            <span className="font-bold text-[var(--elaina-text-muted)]">{readinessGate?.version ?? "unknown"}</span>
            <span className={`rounded-full border px-2 py-0.5 text-[10px] font-black ${statusTone(Boolean(readinessGate?.ready))}`}>
              {readinessGate?.ready ? "READY" : "NOT READY"}
            </span>
          </div>
          <div className="grid gap-2">
            {(readinessGate?.checks ?? []).map((check) => (
              <div key={check.id} className="grid grid-cols-[1fr_auto] gap-3 rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/30 p-3">
                <div className="min-w-0">
                  <div className="font-bold">{check.id}</div>
                  <div className="mt-1 truncate font-mono text-[10px] text-[var(--elaina-text-muted)]">
                    {JSON.stringify(check.details)}
                  </div>
                </div>
                <span className={`self-start rounded-full border px-2 py-0.5 text-[9px] font-black ${statusTone(check.ok)}`}>
                  {check.ok ? "OK" : "FAIL"}
                </span>
              </div>
            ))}
            {!readinessGate && <EmptyLine text="还没有读取 readiness gate。" />}
          </div>
        </Panel>

        <Panel title="角色与记忆">
          <div className="grid grid-cols-2 gap-2">
            <MiniStat label="Active Character" value={activeCharacter?.display_name ?? (activeCharacterId || "unknown")} />
            <MiniStat label="Intimacy State" value={`${memoryCounts.user_facts ?? 0} facts`} />
            <MiniStat label="Dialogue" value={`${memoryCounts.dialogue_history ?? 0}`} />
            <MiniStat label="Milestones" value={`${memoryCounts.episodic_milestones ?? 0}`} />
          </div>
          <div className="mt-3 grid gap-2">
            {(memoryProfile?.layers ?? []).map((layer) => (
              <div key={layer.id} className="flex items-center justify-between rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 px-3 py-2">
                <div>
                  <div className="font-bold">{layer.label}</div>
                  <div className="text-[10px] text-[var(--elaina-text-muted)]">{layer.description}</div>
                </div>
                <span className="font-black text-[var(--elaina-gold)]">{layer.count}</span>
              </div>
            ))}
            {!memoryProfile && <EmptyLine text="还没有读取 memory profile。" />}
          </div>
        </Panel>
      </div>

      <Panel title="系统调度器">
        <div className="mb-3 flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 px-3 py-2">
          <div className="min-w-0 text-[10px] text-[var(--elaina-text-muted)]">
            <div>
              后台每 60 秒 tick 一次：startup 只跑一次，interval 按间隔到期，idle 按无操作分钟数到期。自动执行 {autoSchedulerJobs} 个安全 job。
            </div>
            <div className="mt-1 truncate font-mono">
              state: {schedulerState?.state_path ?? "not loaded"}
            </div>
          </div>
          <button
            className="rounded-lg border border-[var(--elaina-gold)]/30 bg-[var(--elaina-gold)]/10 px-3 py-1.5 text-[10px] font-black text-[var(--elaina-gold)] hover:bg-[var(--elaina-gold)]/20"
            onClick={onTickScheduler}
          >
            手动 Tick
          </button>
        </div>
        <div className="grid gap-2">
          {schedulerJobs.map((job) => (
            <div key={job.id} className="grid gap-3 rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3 md:grid-cols-[1fr_auto]">
              <div className="min-w-0">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="font-black">{job.title}</span>
                  <span className={`rounded-full border px-2 py-0.5 text-[9px] font-black ${statusTone(job.status === "enabled")}`}>
                    {job.status.toUpperCase()}
                  </span>
                  <span className="text-[10px] font-bold text-sky-300">{job.trigger}</span>
                </div>
                <div className="mt-1 truncate font-mono text-[10px] text-[var(--elaina-text-muted)]">
                  {job.id} · priority {job.priority} · {job.steps.length} steps · {job.auto_execute ? "auto-exec" : "queue-only"} · last {job.last_run_at ?? "never"}
                </div>
                <div className="mt-1 truncate text-[10px] text-[var(--elaina-text-muted)]">
                  caps: {job.required_capabilities.length ? job.required_capabilities.join(", ") : "none"}
                </div>
              </div>
              <div className="flex flex-wrap items-center gap-1.5">
                <ServiceButton label="Run" disabled={job.status !== "enabled"} onClick={() => onRunSchedulerJob(job.id)} />
                {job.status === "enabled" ? (
                  <ServiceButton label="Disable" onClick={() => onDisableSchedulerJob(job.id)} />
                ) : (
                  <ServiceButton label="Enable" onClick={() => onEnableSchedulerJob(job.id)} />
                )}
              </div>
            </div>
          ))}
          {schedulerJobs.length === 0 && <EmptyLine text="暂无调度任务。" />}
        </div>
      </Panel>

      <Panel title="可靠性与诊断">
        <div className="grid gap-4 xl:grid-cols-[0.9fr_1.1fr]">
          <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="font-black text-[var(--elaina-gold)]">Diagnostics Bundle</span>
              <span className={`rounded-full border px-2 py-0.5 text-[9px] font-black ${statusTone(diagnosticsBundle?.degraded_state.status !== "degraded")}`}>
                {diagnosticsBundle?.degraded_state.status ?? "unknown"}
              </span>
            </div>
            <div className="mt-3 grid grid-cols-2 gap-2">
              <MiniStat label="Failed Tasks" value={`${diagnosticsBundle?.degraded_state.failed_tasks ?? 0}`} />
              <MiniStat label="Failed Plans" value={`${diagnosticsBundle?.degraded_state.failed_action_plans ?? 0}`} />
              <MiniStat label="Restart Limit" value={`${diagnosticsBundle?.degraded_state.supervisor_policy.restart_limit ?? 0}`} />
              <MiniStat label="Scheduler Jobs" value={`${diagnosticsBundle?.scheduler_recovery.recovered_job_count ?? schedulerJobs.length}`} />
            </div>
            <button
              className="mt-3 rounded-lg border border-[var(--elaina-gold)]/30 bg-[var(--elaina-gold)]/10 px-3 py-1.5 text-[10px] font-black text-[var(--elaina-gold)] hover:bg-[var(--elaina-gold)]/20"
              onClick={onWriteDiagnosticsBundle}
            >
              导出诊断包
            </button>
          </div>

          <div className="grid gap-2">
            <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
              <div className="text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">Scheduler Recovery</div>
              <div className="mt-2 truncate font-mono text-[10px] text-[var(--elaina-text-muted)]">
                {diagnosticsBundle?.scheduler_recovery.state_path ?? schedulerState?.state_path ?? "not loaded"}
              </div>
              <div className="mt-2 text-[11px] leading-relaxed text-[var(--elaina-text-muted)]">
                {diagnosticsBundle?.scheduler_recovery.corruption_recovery ?? "scheduler recovery report not loaded"}
              </div>
            </div>
            <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
              <div className="text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">Backup / Restore Smoke</div>
              <div className="mt-2 text-[11px] leading-relaxed text-[var(--elaina-text-muted)]">
                checkpoint: {diagnosticsBundle?.backup_restore.checkpoint_dir ?? "not loaded"}
              </div>
              <div className="mt-2 truncate font-mono text-[10px] text-[var(--elaina-text-muted)]">
                manifest: {(diagnosticsBundle?.backup_restore.smoke_manifest ?? []).join(", ") || "none"}
              </div>
            </div>
          </div>
        </div>
      </Panel>

      <Panel title="v3.0 发布闸">
        <div className="grid gap-4 xl:grid-cols-[0.9fr_1.1fr]">
          <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="font-black text-[var(--elaina-gold)]">
                {v3ReleaseGate?.version ?? "object-architecture-v3.0.0"}
              </span>
              <span className={`rounded-full border px-2 py-0.5 text-[9px] font-black ${statusTone(Boolean(v3ReleaseGate?.ready))}`}>
                {v3ReleaseGate?.ready ? "READY" : "CHECK"}
              </span>
            </div>
            <div className="mt-3 grid grid-cols-2 gap-2">
              <MiniStat label="Profiles" value={`${v3ReleaseGate?.profile_catalog.character_count ?? characters.length}`} />
              <MiniStat label="Active" value={v3ReleaseGate?.profile_catalog.active_character_id ?? (activeCharacterId || "unknown")} />
              <MiniStat label="Commands" value={`${v3ReleaseGate?.release_evidence.required_commands.length ?? 0}`} />
              <MiniStat label="Soak Targets" value={`${v3ReleaseGate?.release_evidence.soak_targets.length ?? 0}`} />
            </div>
            <button
              className="mt-3 rounded-lg border border-[var(--elaina-gold)]/30 bg-[var(--elaina-gold)]/10 px-3 py-1.5 text-[10px] font-black text-[var(--elaina-gold)] hover:bg-[var(--elaina-gold)]/20"
              onClick={onWriteV3ReleaseEvidence}
            >
              写入 v3 evidence
            </button>
          </div>
          <div className="grid gap-2">
            {(v3ReleaseGate?.final_checks ?? []).map((check) => (
              <div key={check.id} className="grid grid-cols-[1fr_auto] gap-3 rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
                <div className="min-w-0">
                  <div className="font-bold">{check.id}</div>
                  <div className="mt-1 truncate font-mono text-[10px] text-[var(--elaina-text-muted)]">
                    {JSON.stringify(check.details)}
                  </div>
                </div>
                <span className={`self-start rounded-full border px-2 py-0.5 text-[9px] font-black ${statusTone(check.ok)}`}>
                  {check.ok ? "OK" : "FAIL"}
                </span>
              </div>
            ))}
            {!v3ReleaseGate && <EmptyLine text="还没有读取 v3_release_gate。" />}
            {v3ReleaseGate && (
              <div className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/30 p-3 text-[10px] text-[var(--elaina-text-muted)]">
                update: {v3ReleaseGate.installer_update.update_manifest_path}
                <br />
                evidence: {v3ReleaseGate.release_evidence.evidence_dir}
              </div>
            )}
          </div>
        </div>
      </Panel>

      <Panel title="服务主管">
        <div className="mb-3 flex flex-wrap gap-2">
          <button className="rounded-lg border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/60 px-3 py-1.5 font-bold hover:bg-white/5" onClick={onRefreshTtsServices}>
            刷新服务
          </button>
          <button className="rounded-lg border border-sky-500/30 bg-sky-950/40 px-3 py-1.5 font-bold text-sky-300 hover:bg-sky-900/50" onClick={onRecoverFailedTtsServices}>
            恢复失败服务
          </button>
        </div>
        <div className="grid gap-2">
          {ttsServices.map((service) => (
            <div key={service.service} className="grid gap-3 rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/30 p-3 md:grid-cols-[1fr_auto]">
              <div className="min-w-0">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="font-black">{service.label}</span>
                  <span className={`text-[10px] font-black ${service.online ? "text-emerald-300" : "text-rose-300"}`}>
                    {service.online ? "ONLINE" : "OFFLINE"}
                  </span>
                  <span className={`text-[10px] font-bold ${lifecycleTone(service.supervisor_status ?? "unknown")}`}>
                    {service.supervisor_status ?? "unknown"}
                  </span>
                </div>
                <div className="mt-1 truncate font-mono text-[10px] text-[var(--elaina-text-muted)]">
                  127.0.0.1:{service.port} · pid {service.managed_pid ?? "-"} · {service.log_path ?? "no log path"}
                </div>
                <div className="mt-1 text-[10px] text-[var(--elaina-text-muted)]">
                  restart {service.restart_attempts ?? 0}/{service.max_restart_attempts ?? 0}
                  {service.restart_limited ? " · limit reached" : ""}
                </div>
              </div>
              <div className="flex flex-wrap items-center gap-1.5">
                <ServiceButton label="Start" disabled={service.online || ttsServiceBusy !== null} onClick={() => onStartTtsService(service.service)} />
                <ServiceButton label="Stop" disabled={!service.online || ttsServiceBusy !== null} onClick={() => onStopTtsService(service.service)} />
                <ServiceButton label="Restart" disabled={ttsServiceBusy !== null} onClick={() => onRestartTtsService(service.service)} />
                <ServiceButton label="Logs" onClick={() => onReadTtsServiceLogs(service.service)} />
              </div>
            </div>
          ))}
        </div>
        {serviceLogTail && (
          <pre className="mt-3 max-h-56 overflow-auto rounded-2xl border border-[var(--elaina-border-glass)] bg-black/45 p-3 font-mono text-[10px] leading-relaxed text-emerald-100/85">
            {serviceLogTail.log_path ?? serviceLogTail.id}
            {"\n\n"}
            {serviceLogTail.tail || "(empty log)"}
          </pre>
        )}
      </Panel>

      <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
        <Panel title="任务与行动队列">
          <div className="grid gap-2">
            {tasks.slice(0, 8).map((task) => (
              <div key={task.id} className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
                <div className="flex items-center justify-between gap-2">
                  <span className="font-bold">{task.title}</span>
                  <span className={`text-[10px] font-black ${lifecycleTone(task.status)}`}>{task.status}</span>
                </div>
                <div className="mt-1 font-mono text-[10px] text-[var(--elaina-text-muted)]">
                  {task.id} · priority {task.priority} · {task.required_capabilities.length} caps
                </div>
              </div>
            ))}
            {tasks.length === 0 && <EmptyLine text="暂无任务记录。" />}
          </div>
          <div className="mt-3 border-t border-[var(--elaina-border-glass)] pt-3">
            <div className="mb-2 text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">Action Plans</div>
            <div className="grid gap-2">
              {actionPlans.slice(0, 6).map((plan) => (
                <div key={plan.id} className="flex items-center justify-between rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/30 px-3 py-2">
                  <span className="font-mono text-[10px]">{plan.id}</span>
                  <span className={`text-[10px] font-black ${lifecycleTone(plan.status)}`}>
                    {plan.status} · {plan.cursor}/{plan.steps.length}
                  </span>
                </div>
              ))}
              {actionPlans.length === 0 && <EmptyLine text="暂无行动计划。" />}
            </div>
          </div>
        </Panel>

        <Panel title="插件与安全">
          <div className="grid grid-cols-3 gap-2">
            <MiniStat label="Audit" value={`${securityAuditLog.length}`} />
            <MiniStat label="Denied" value={`${deniedSecurity}`} />
            <MiniStat label="Grants" value={`${securityGrants.length}`} />
          </div>
          <div className="mt-3 grid gap-2">
            {securityAuditLog.slice(0, 7).map((entry) => (
              <div key={entry.id} className="grid grid-cols-[1fr_auto] gap-3 rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/30 p-3">
                <div className="min-w-0">
                  <div className="truncate font-bold">{entry.source} → {entry.target}</div>
                  <div className="mt-1 truncate text-[10px] text-[var(--elaina-text-muted)]">{entry.reason}</div>
                </div>
                <span className={`self-start rounded-full border px-2 py-0.5 text-[9px] font-black ${statusTone(Boolean(entry.allowed))}`}>
                  {entry.allowed ? "ALLOW" : "DENY"}
                </span>
              </div>
            ))}
            {securityAuditLog.length === 0 && <EmptyLine text="暂无安全审计记录。" />}
          </div>
        </Panel>
      </div>

      {/* Diary Reader Modal Overlay */}
      {selectedDiaryPath && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-sm animate-fadeIn">
          <div className="relative w-full max-w-2xl max-h-[85vh] rounded-3xl border border-[var(--elaina-border-glass)] bg-[linear-gradient(135deg,rgba(15,10,25,0.96),rgba(30,18,45,0.92))] p-6 shadow-[0_24px_64px_rgba(0,0,0,0.8)] backdrop-blur-2xl flex flex-col gap-4">
            <div className="flex items-center justify-between border-b border-white/10 pb-3">
              <div>
                <h3 className="text-lg font-black text-[var(--elaina-gold)]">
                  {selectedDiaryPath.split("/").pop()?.replace(".md", "") ?? "日记手札"}
                </h3>
                <p className="mt-0.5 text-[10px] font-mono text-[var(--elaina-text-muted)]">
                  {compactPath(selectedDiaryPath)}
                </p>
              </div>
              <button
                onClick={() => setSelectedDiaryPath(null)}
                className="text-[var(--elaina-text-muted)] hover:text-white transition-colors text-2xl px-2 cursor-pointer"
              >
                ×
              </button>
            </div>

            <div className="flex-1 min-h-0 overflow-y-auto pr-1">
              {diaryLoading ? (
                <div className="h-64 flex flex-col items-center justify-center gap-3">
                  <div className="w-8 h-8 rounded-full border-4 border-[var(--elaina-gold)] border-t-transparent animate-spin" />
                  <span className="text-xs text-[var(--elaina-text-muted)]">正以秘术载入手札...</span>
                </div>
              ) : (
                <div className="text-sm leading-relaxed text-slate-100 whitespace-pre-wrap font-serif selection:bg-[var(--elaina-primary)] selection:text-white p-2">
                  {diaryContent}
                </div>
              )}
            </div>

            <div className="border-t border-white/10 pt-3 flex justify-end">
              <button
                onClick={() => setSelectedDiaryPath(null)}
                className="px-5 py-1.5 text-xs font-bold text-white bg-gradient-to-r from-[var(--elaina-primary)] to-[var(--elaina-primary-light)] hover:opacity-90 rounded-xl transition-all shadow-[0_4px_12px_rgba(124,92,191,0.4)] cursor-pointer"
              >
                收起手札
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};

const MetricCard = ({ label, value, sub, tone }: { label: string; value: string; sub?: string; tone: "ok" | "warn" | "bad" | "live" }) => {
  const toneClass = {
    ok: "text-emerald-300",
    warn: "text-amber-300",
    bad: "text-rose-300",
    live: "text-sky-300",
  }[tone];
  return (
    <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-black/20 p-3 backdrop-blur-xl">
      <div className="text-[9px] font-black uppercase tracking-[0.18em] text-[var(--elaina-text-muted)]">{label}</div>
      <div className={`mt-1 text-xl font-black ${toneClass}`}>{value}</div>
      {sub && <div className="mt-0.5 text-[10px] text-[var(--elaina-text-muted)]">{sub}</div>}
    </div>
  );
};

const Panel = ({ title, children }: { title: string; children: ReactNode }) => (
  <section className="rounded-3xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-4 shadow-[0_12px_32px_rgba(0,0,0,0.22)] backdrop-blur-xl">
    <div className="mb-3 text-[11px] font-black uppercase tracking-[0.22em] text-[var(--elaina-gold)] drop-shadow-[0_0_6px_var(--elaina-gold-glow)]">
      {title}
    </div>
    {children}
  </section>
);

const MiniStat = ({ label, value }: { label: string; value: string }) => (
  <div className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
    <div className="truncate text-[9px] font-black uppercase tracking-[0.16em] text-[var(--elaina-text-muted)]">{label}</div>
    <div className="mt-1 truncate text-sm font-black text-[var(--elaina-text-main)]">{value}</div>
  </div>
);

const ServiceButton = ({ label, disabled, onClick }: { label: string; disabled?: boolean; onClick: () => void }) => (
  <button
    onClick={onClick}
    disabled={disabled}
    className="rounded-lg border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/40 px-2.5 py-1 text-[10px] font-bold transition-all hover:bg-white/10 disabled:cursor-not-allowed disabled:opacity-30"
  >
    {label}
  </button>
);

const EmptyLine = ({ text }: { text: string }) => (
  <div className="rounded-xl border border-dashed border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/20 p-3 text-center text-[var(--elaina-text-muted)]">
    {text}
  </div>
);
