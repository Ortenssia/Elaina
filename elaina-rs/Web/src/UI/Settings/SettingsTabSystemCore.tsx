import { useState } from "react";
import type {
  MemoryProfile,
  SchedulerJob,
  SchedulerState,
  PlatformSupportSnapshot,
  MemoryReleaseReport,
} from "../../Service/commandBus";
import { commandBus } from "../../Service/commandBus";
import type { CharacterSummary } from "../../Service/commandBus";
import {
  Panel,
  MiniStat,
  ServiceButton,
  EmptyLine,
  statusTone,
} from "./SettingsComponents";

interface SettingsTabSystemCoreProps {
  developerMode: boolean;
  platformCompatibility: PlatformSupportSnapshot | null;
  activeCharacter: CharacterSummary | null;
  activeCharacterId: string;
  memoryCounts: { user_facts?: number; dialogue_history?: number; episodic_milestones?: number };
  memoryProfile: MemoryProfile | null;
  schedulerState: SchedulerState | null;
  schedulerJobs: SchedulerJob[];
  autoSchedulerJobs: number;

  onTickScheduler: () => void;
  onRunSchedulerJob: (jobId: string) => void;
  onDisableSchedulerJob: (jobId: string) => void;
  onEnableSchedulerJob: (jobId: string) => void;
}

export const SettingsTabSystemCore = ({
  developerMode,
  platformCompatibility,
  activeCharacter,
  activeCharacterId,
  memoryCounts,
  memoryProfile,
  schedulerState,
  schedulerJobs,
  autoSchedulerJobs,

  onTickScheduler,
  onRunSchedulerJob,
  onDisableSchedulerJob,
  onEnableSchedulerJob,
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
      <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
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
                    Trigger: <span className="text-[#38487E] font-semibold">{job.trigger}</span> · {job.auto_execute ? "Auto" : "Queue"}
                  </div>
                  {developerMode && (
                    <div className="mt-1 truncate font-mono text-[10px] text-[var(--elaina-text-muted)]">
                      {job.id} · pri {job.priority} · last {job.last_run_at ?? "never"}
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
                      <span className={`text-[10px] font-semibold ${status.available ? "text-[#2E6248]" : "text-[#9A3342]"}`}>
                        {status.available ? "可用" : "缺失"}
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
                        <span className={`rounded-full border px-2 py-0.5 text-[9px] font-semibold ${
                          status.status === "supported" ? "border-[#4A8064]/38 bg-[#4A8064]/10 text-[#2E5E46]" :
                          status.status === "degraded" ? "border-[#B08A4E]/44 bg-[#C5A265]/14 text-[#7A5926]" :
                          status.status === "unsupported" ? "border-[#A13E4C]/38 bg-[#A13E4C]/10 text-[#8E2F3D]" :
                          "border-[#38487E]/30 bg-[#38487E]/10 text-[#38487E]"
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

      <div className="grid grid-cols-1 gap-4">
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
          <div className="mt-3 rounded-xl border border-[#A13E4C]/38 bg-[#A13E4C]/08 p-3 text-[#8E2F3D]">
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
    </div>
  );
};
