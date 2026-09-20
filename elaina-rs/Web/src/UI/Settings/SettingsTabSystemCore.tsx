import { useState } from "react";
import type {
  ActionPlan,
  DiagnosticsBundle,
  MemoryProfile,
  ReadinessGate,
  SchedulerJob,
  SchedulerState,
  SecurityAuditEntry,
  TaskRecord,
  ServiceLogTail,
  V3ReleaseGateSnapshot,
  PlatformSupportSnapshot,
  MemoryReleaseReport,
} from "../../Service/commandBus";
import { commandBus } from "../../Service/commandBus";
import type { TtsServiceStatus } from "../../Service/tts";
import type { CharacterSummary } from "../../Service/commandBus";
import {
  Panel,
  MiniStat,
  ServiceButton,
  EmptyLine,
  statusTone,
  lifecycleTone,
  CollapsibleLog,
} from "./SettingsComponents";

interface SettingsTabSystemCoreProps {
  developerMode: boolean;
  readinessGate: ReadinessGate | null;
  platformCompatibility: PlatformSupportSnapshot | null;
  activeCharacter: CharacterSummary | null;
  activeCharacterId: string;
  characters: any[];
  memoryCounts: { user_facts?: number; dialogue_history?: number; episodic_milestones?: number };
  memoryProfile: MemoryProfile | null;
  schedulerState: SchedulerState | null;
  schedulerJobs: SchedulerJob[];
  autoSchedulerJobs: number;
  diagnosticsBundle: DiagnosticsBundle | null;
  v3ReleaseGate: V3ReleaseGateSnapshot | null;
  ttsServices: TtsServiceStatus[];
  ttsServiceBusy: string | null;
  serviceLogTail: ServiceLogTail | null;
  tasks: TaskRecord[];
  actionPlans: ActionPlan[];
  securityAuditLog: SecurityAuditEntry[];
  deniedSecurity: number;
  securityGrants: string[];
  
  onTickScheduler: () => void;
  onRunSchedulerJob: (jobId: string) => void;
  onDisableSchedulerJob: (jobId: string) => void;
  onEnableSchedulerJob: (jobId: string) => void;
  onWriteDiagnosticsBundle: () => void;
  onWriteV3ReleaseEvidence: () => void;
  onRefreshTtsServices: () => void;
  onRecoverFailedTtsServices: () => void;
  onStopTtsService: (service: string) => void;
  onRestartTtsService: (service: string) => void;
  onReadTtsServiceLogs: (service: string) => void;
}

export const SettingsTabSystemCore = ({
  developerMode,
  readinessGate,
  platformCompatibility,
  activeCharacter,
  activeCharacterId,
  characters,
  memoryCounts,
  memoryProfile,
  schedulerState,
  schedulerJobs,
  autoSchedulerJobs,
  diagnosticsBundle,
  v3ReleaseGate,
  ttsServices,
  ttsServiceBusy,
  serviceLogTail,
  tasks,
  actionPlans,
  securityAuditLog,
  deniedSecurity,
  securityGrants,
  
  onTickScheduler,
  onRunSchedulerJob,
  onDisableSchedulerJob,
  onEnableSchedulerJob,
  onWriteDiagnosticsBundle,
  onWriteV3ReleaseEvidence,
  onRefreshTtsServices,
  onRecoverFailedTtsServices,
  onStopTtsService,
  onRestartTtsService,
  onReadTtsServiceLogs,
}: SettingsTabSystemCoreProps) => {
  const [memoryReleaseBusy, setMemoryReleaseBusy] = useState(false);
  const [memoryRelease, setMemoryRelease] = useState<MemoryReleaseReport | null>(null);
  const [memoryReleaseError, setMemoryReleaseError] = useState<string | null>(null);

  const releaseMemory = async () => {
    if (memoryReleaseBusy) return;
    setMemoryReleaseBusy(true);
    setMemoryReleaseError(null);
    try {
      setMemoryRelease(await commandBus.releaseMemory());
    } catch (error) {
      setMemoryReleaseError(error instanceof Error ? error.message : String(error));
    } finally {
      setMemoryReleaseBusy(false);
    }
  };

  const toMiB = (bytes: number | null | undefined) =>
    bytes == null ? "不可用" : `${(bytes / 1024 / 1024).toFixed(1)} MiB`;

  return (
    <div className="flex flex-col gap-4 text-xs text-[var(--elaina-text-main)]">
      <div className="grid grid-cols-1 gap-4 xl:grid-cols-[1.1fr_0.9fr_1fr]">
        <Panel title="内核自检 (Readiness Gate)">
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
                  {developerMode && (
                    <div className="mt-1 truncate font-mono text-[10px] text-[var(--elaina-text-muted)]">
                      {JSON.stringify(check.details)}
                    </div>
                  )}
                </div>
                <span className={`self-start rounded-full border px-2 py-0.5 text-[9px] font-black ${statusTone(check.ok)}`}>
                  {check.ok ? "OK" : "FAIL"}
                </span>
              </div>
            ))}
            {!readinessGate && <EmptyLine text="还没有读取 readiness gate。" />}
          </div>
        </Panel>

        <Panel title="系统调度器 (Scheduler)">
          <div className="mb-3 flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 px-3 py-2">
            <div className="min-w-0 text-[10px] text-[var(--elaina-text-muted)]">
              <div>自动执行 {autoSchedulerJobs} 个安全 job。后台每 60 秒 tick 一次。</div>
              {developerMode && (
                <div className="mt-1 truncate font-mono">
                  state: {schedulerState?.state_path ?? "not loaded"}
                </div>
              )}
            </div>
            <button
              className="rounded-lg border border-[var(--elaina-gold)]/30 bg-[var(--elaina-gold)]/10 px-3 py-1.5 text-[10px] font-black text-[var(--elaina-gold)] hover:bg-[var(--elaina-gold)]/20"
              onClick={onTickScheduler}
            >
              手动 Tick
            </button>
          </div>
          <div className="grid gap-2 max-h-64 overflow-auto">
            {schedulerJobs.map((job) => (
              <div key={job.id} className="grid gap-3 rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3 md:grid-cols-[1fr_auto]">
                <div className="min-w-0">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="font-black">{job.title}</span>
                    <span className={`rounded-full border px-2 py-0.5 text-[9px] font-black ${statusTone(job.status === "enabled")}`}>
                      {job.status.toUpperCase()}
                    </span>
                  </div>
                  <div className="mt-1 font-mono text-[10px] text-[var(--elaina-text-muted)]">
                    Trigger: <span className="text-sky-300">{job.trigger}</span> · {job.auto_execute ? "Auto" : "Queue"}
                  </div>
                  {developerMode && (
                    <div className="mt-1 truncate font-mono text-[10px] text-[var(--elaina-text-muted)]">
                      {job.id} · pri {job.priority} · {job.steps.length} steps · last {job.last_run_at ?? "never"}
                    </div>
                  )}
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

        <Panel title="平台兼容性 (Platform Compatibility)">
          {platformCompatibility ? (
            <div className="grid gap-3">
              <div className="grid grid-cols-2 gap-2">
                <MiniStat label="Operating System" value={platformCompatibility.os} />
                <MiniStat label="CPU Architecture" value={platformCompatibility.arch} />
                <MiniStat label="WebView Family" value={platformCompatibility.webview_family} />
                <MiniStat label="Tauri Shell" value={platformCompatibility.tauri_shell_supported ? "Supported" : "Unsupported"} />
              </div>
              <div className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/30 p-3">
                <div className="font-bold text-[10px] text-[var(--elaina-text-muted)] uppercase tracking-wider mb-2">Required Tools</div>
                <div className="grid grid-cols-2 gap-2">
                  {Object.entries(platformCompatibility.tools).map(([name, status]: [string, any]) => (
                    <div key={name} className="flex items-center justify-between text-[11px]">
                      <span className="font-mono">{name}</span>
                      <span className={`text-[10px] font-black ${status.available ? "text-emerald-300" : "text-rose-300"}`}>
                        {status.available ? "AVAILABLE" : "MISSING"}
                      </span>
                    </div>
                  ))}
                </div>
              </div>
              <div className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/30 p-3">
                <div className="font-bold text-[10px] text-[var(--elaina-text-muted)] uppercase tracking-wider mb-2">Capability Support Status</div>
                <div className="grid gap-2 max-h-64 overflow-auto">
                  {Object.entries(platformCompatibility.capabilities).map(([name, status]: [string, any]) => (
                    <div key={name} className="flex flex-col gap-0.5 border-b border-[var(--elaina-border-glass)]/30 pb-2 last:border-0 last:pb-0">
                      <div className="flex items-center justify-between">
                        <span className="font-bold font-mono text-[10px]">{name}</span>
                        <span className={`rounded-full border px-2 py-0.5 text-[8px] font-black ${
                          status.status === "supported" ? "border-emerald-500/30 bg-emerald-950/40 text-emerald-300" :
                          status.status === "degraded" ? "border-amber-500/30 bg-amber-950/40 text-amber-300" :
                          status.status === "unsupported" ? "border-rose-500/30 bg-rose-950/40 text-rose-300" :
                          "border-sky-500/30 bg-sky-950/40 text-sky-300"
                        }`}>
                          {status.status.toUpperCase()}
                        </span>
                      </div>
                      <div className="text-[10px] text-[var(--elaina-text-muted)]">{status.detail}</div>
                    </div>
                  ))}
                </div>
              </div>
              <div className="truncate font-mono text-[9px] text-[var(--elaina-text-muted)] mt-1">
                asset root: {platformCompatibility.asset_scope_root}
              </div>
            </div>
          ) : (
            <EmptyLine text="还没有读取平台兼容性数据。" />
          )}
        </Panel>
      </div>

      <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
        <Panel title="角色档案与记忆体 (Memory)">
          <div className="grid grid-cols-2 gap-2">
            <MiniStat label="Active Character" value={activeCharacter?.display_name ?? (activeCharacterId || "unknown")} />
            <MiniStat label="Intimacy State" value={`${memoryCounts.user_facts ?? 0} facts`} />
            <MiniStat label="Dialogue" value={`${memoryCounts.dialogue_history ?? 0}`} />
            <MiniStat label="Milestones" value={`${memoryCounts.episodic_milestones ?? 0}`} />
          </div>
          <div className="mt-3 grid gap-2">
            {(memoryProfile?.layers ?? []).map((layer: any) => (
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

        <Panel title="服务主管 (Supervisor)">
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
                  {developerMode && (
                    <div className="mt-1 truncate font-mono text-[10px] text-[var(--elaina-text-muted)]">
                      127.0.0.1:{service.port} · pid {service.managed_pid ?? "-"} · {service.log_path ?? "no log path"}
                    </div>
                  )}
                  <div className="mt-1 text-[10px] text-[var(--elaina-text-muted)]">
                    restart {service.restart_attempts ?? 0}/{service.max_restart_attempts ?? 0}
                    {service.restart_limited ? " · limit reached" : ""}
                  </div>
                </div>
                <div className="flex flex-wrap items-center gap-1.5">
                  <ServiceButton label="Stop" disabled={!service.online || ttsServiceBusy !== null} onClick={() => onStopTtsService(service.service)} />
                  <ServiceButton label="Restart" disabled={ttsServiceBusy !== null} onClick={() => onRestartTtsService(service.service)} />
                  {developerMode && (
                    <ServiceButton label="Logs" onClick={() => onReadTtsServiceLogs(service.service)} />
                  )}
                </div>
              </div>
            ))}
          </div>
          {serviceLogTail && developerMode && (
            <CollapsibleLog 
              title={`Service Log: ${serviceLogTail.id}`}
              content={serviceLogTail.tail || "(empty log)"}
              type="default"
              expanded={true}
            />
          )}
        </Panel>
      </div>

      <Panel title="Elaina 内存整理 (Self Memory Release)">
        <div className="grid gap-3 xl:grid-cols-[1fr_auto]">
          <div>
            <div className="font-bold text-[var(--elaina-gold)]">只整理 Elaina 自身，不触碰其他程序</div>
            <div className="mt-1 leading-relaxed text-[var(--elaina-text-muted)]">
              清空可重建缓存、卸载闲置语音服务，并在 Windows 上整理当前主进程的驻留工作集。长期记忆、对话、关系、用户事实与世界书不会被删除。
            </div>
          </div>
          <button
            className="self-start rounded-lg border border-[var(--elaina-gold)]/30 bg-[var(--elaina-gold)]/10 px-4 py-2 text-[10px] font-black text-[var(--elaina-gold)] hover:bg-[var(--elaina-gold)]/20 disabled:cursor-wait disabled:opacity-50"
            disabled={memoryReleaseBusy}
            onClick={releaseMemory}
          >
            {memoryReleaseBusy ? "正在整理…" : "立即整理"}
          </button>
        </div>
        {memoryReleaseError && (
          <div className="mt-3 rounded-xl border border-rose-500/30 bg-rose-950/30 p-3 text-rose-300">
            {memoryReleaseError}
          </div>
        )}
        {memoryRelease && (
          <div className="mt-3 grid gap-3">
            <div className="grid grid-cols-2 gap-2 md:grid-cols-4">
              <MiniStat label="Elaina 进程驻留" value={toMiB(memoryRelease.before.working_set_bytes)} />
              <MiniStat label="整理后驻留" value={toMiB(memoryRelease.after.working_set_bytes)} />
              <MiniStat label="驻留下降" value={toMiB(memoryRelease.working_set_reduced_bytes)} />
              <MiniStat label="状态" value={memoryRelease.status.toUpperCase()} />
            </div>
            <div className="grid grid-cols-2 gap-2 md:grid-cols-4">
              <MiniStat
                label="子进程驻留"
                value={`${toMiB(memoryRelease.group_before.descendant_working_set_bytes)} / ${memoryRelease.group_before.descendant_count} 个`}
              />
              <MiniStat
                label="其中 WebView2"
                value={`${memoryRelease.group_before.webview2_descendant_count} 个渲染进程`}
              />
              <MiniStat
                label="其中 Python"
                value={`${toMiB(memoryRelease.group_before.python_descendant_working_set_bytes)} / ${memoryRelease.group_before.python_descendant_count} 个`}
              />
              <MiniStat label="整体合计" value={toMiB(memoryRelease.group_before.total_working_set_bytes)} />
            </div>
            <div className="grid grid-cols-2 gap-2 md:grid-cols-4">
              <MiniStat label="Embedding 缓存" value={`${memoryRelease.embedding_entries_cleared} 项`} />
              <MiniStat label="世界书快照" value={memoryRelease.lore_cache_cleared ? "已清空" : "原本为空"} />
              <MiniStat label="语音服务" value={`${memoryRelease.tts_services_stopped} 个停止`} />
              <MiniStat label="正在说话" value={memoryRelease.active_speech_skipped ? "已保护" : "无"} />
            </div>
            <div className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/30 p-3">
              {memoryRelease.actions.map((action) => <div key={action}>· {action}</div>)}
              <div className="mt-2 border-t border-[var(--elaina-border-glass)]/40 pt-2 text-[10px] text-[var(--elaina-text-muted)]">
                {memoryRelease.limitations.map((limitation) => <div key={limitation}>· {limitation}</div>)}
                <div className="mt-1">缓存会在后续使用中重建，语音下次启用可能有冷启动延迟。</div>
                <div className="mt-1">看板娘清晰度、窗口数量与语音服务是整体占用最大的三项；语音引擎作为子进程计入合计，可在星仪调律调整引擎保温时间。</div>
              </div>
            </div>
          </div>
        )}
      </Panel>

      <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
        <Panel title="任务与行动队列 (Tasks)">
          <div className="grid gap-2 max-h-44 overflow-auto">
            {tasks.slice(0, 8).map((task) => (
              <div key={task.id} className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
                <div className="flex items-center justify-between gap-2">
                  <span className="font-bold">{task.title}</span>
                  <span className={`text-[10px] font-black ${lifecycleTone(task.status)}`}>{task.status}</span>
                </div>
                {developerMode && (
                  <div className="mt-1 font-mono text-[10px] text-[var(--elaina-text-muted)]">
                    {task.id} · priority {task.priority} · {task.required_capabilities.length} caps
                  </div>
                )}
              </div>
            ))}
            {tasks.length === 0 && <EmptyLine text="暂无任务记录。" />}
          </div>
          <div className="mt-3 border-t border-[var(--elaina-border-glass)] pt-3">
            <div className="mb-2 text-[10px] font-black uppercase tracking-[0.2em] text-[var(--elaina-text-muted)]">Action Plans</div>
            <div className="grid gap-2">
              {actionPlans.slice(0, 6).map((plan) => (
                <div key={plan.id} className="flex items-center justify-between rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/30 px-3 py-2">
                  <span className="font-mono text-[10px]">{developerMode ? plan.id : "Plan Active"}</span>
                  <span className={`text-[10px] font-black ${lifecycleTone(plan.status)}`}>
                    {plan.status} · {plan.cursor}/{plan.steps.length}
                  </span>
                </div>
              ))}
              {actionPlans.length === 0 && <EmptyLine text="暂无行动计划。" />}
            </div>
          </div>
        </Panel>

        <Panel title="系统安全 (Security)">
          <div className="grid grid-cols-3 gap-2">
            <MiniStat label="Audit" value={`${securityAuditLog.length}`} />
            <MiniStat label="Denied" value={`${deniedSecurity}`} />
            <MiniStat label="Grants" value={`${securityGrants.length}`} />
          </div>
          <div className="mt-3 grid gap-2 max-h-44 overflow-auto">
            {securityAuditLog.slice(0, 7).map((entry) => (
              <div key={entry.id} className="grid grid-cols-[1fr_auto] gap-3 rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/30 p-3">
                <div className="min-w-0">
                  <div className="truncate font-bold text-[10px]">{entry.source} → {entry.target}</div>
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

      {developerMode && (
        <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
          <Panel title="可靠性与诊断 (Diagnostics)">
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
                <MiniStat label="Recovered Jobs" value={`${diagnosticsBundle?.scheduler_recovery.recovered_job_count ?? schedulerJobs.length}`} />
              </div>
              <button
                className="mt-3 rounded-lg border border-[var(--elaina-gold)]/30 bg-[var(--elaina-gold)]/10 px-3 py-1.5 text-[10px] font-black text-[var(--elaina-gold)] hover:bg-[var(--elaina-gold)]/20"
                onClick={onWriteDiagnosticsBundle}
              >
                导出诊断包
              </button>
            </div>
            
            <div className="grid gap-2 mt-3">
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
          </Panel>

          <Panel title="v3.0 发布闸 (Release Gate)">
            <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="font-black text-[var(--elaina-gold)]">
                  {v3ReleaseGate?.version ?? "object-architecture-v3.0.0"}
                </span>
                <span className={`rounded-full border px-2 py-0.5 text-[9px] font-black ${statusTone(Boolean(v3ReleaseGate?.ready))}`}>
                  {v3ReleaseGate ? "READY" : "CHECK"}
                </span>
              </div>
              <div className="mt-3 grid grid-cols-2 gap-2">
                <MiniStat label="Profiles" value={`${characters.length}`} />
                <MiniStat label="Commands" value={`${v3ReleaseGate?.release_evidence.required_commands.length ?? 0}`} />
              </div>
              <button
                className="mt-3 rounded-lg border border-[var(--elaina-gold)]/30 bg-[var(--elaina-gold)]/10 px-3 py-1.5 text-[10px] font-black text-[var(--elaina-gold)] hover:bg-[var(--elaina-gold)]/20"
                onClick={onWriteV3ReleaseEvidence}
              >
                写入 v3 evidence
              </button>
            </div>
            <div className="grid gap-2 mt-3 max-h-44 overflow-auto">
              {(v3ReleaseGate?.final_checks ?? []).map((check: any) => (
                <div key={check.id} className="grid grid-cols-[1fr_auto] gap-3 rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
                  <div className="min-w-0">
                    <div className="font-bold">{check.id}</div>
                  </div>
                  <span className={`self-start rounded-full border px-2 py-0.5 text-[9px] font-black ${statusTone(check.ok)}`}>
                    {check.ok ? "OK" : "FAIL"}
                  </span>
                </div>
              ))}
            </div>
          </Panel>
        </div>
      )}
    </div>
  );
};
