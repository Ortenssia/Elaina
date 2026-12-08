import { useMemoryConsolidationJobs } from "../../Service/useMemoryConsolidationJobs";
import { useConfirmable } from "./useConfirmable";

export function MemoryJobsPanel() {
  const { snapshot, error, busy, reload, resolve } = useMemoryConsolidationJobs();
  const { confirmAction, ConfirmDialog } = useConfirmable();
  return <section className="rounded-xl border border-[#C5A265]/36 bg-[#FBF7EE]/92 p-3 space-y-2" aria-label="记忆整理任务">
    <div className="flex items-center justify-between"><strong>记忆整理</strong>
      <button type="button" disabled={busy !== null} onClick={() => void reload()} className="rounded-lg border border-[#C5A265]/46 bg-[#FDFBF6] px-2.5 py-0.5 text-[11px] font-medium text-[#38487E] hover:bg-[#EFE7D6] cursor-pointer">刷新</button></div>
    <p className="text-[var(--elaina-text-muted)]">原始对话会保留。整理失败时可在这里重试，无需重启。</p>
    {snapshot && <p>等待处理 {snapshot.counts.pending} · 失败 {snapshot.counts.failed} · 已跳过 {snapshot.counts.skipped}</p>}
    {error && <p role="alert" className="text-[#9A3342] break-all">{error}</p>}
    {!snapshot && !error && <p role="status">正在读取任务…</p>}
    {snapshot?.jobs.filter(job => job.status === "failed").map(job => <div key={job.id} className="rounded-lg border border-[#A13E4C]/30 bg-[#A13E4C]/06 p-2.5 space-y-2">
      <p>任务 #{job.id} · 已尝试 {job.attempts} 次</p>
      <p className="break-all text-[#8E2F3D]">{job.last_error}</p>
      <div className="flex gap-4">
        <button type="button" disabled={busy !== null} onClick={() => void resolve(job.id, "retry", "用户在记忆设置中请求重试")}>{busy === job.id ? "处理中…" : "重试整理"}</button>
        <button type="button" disabled={busy !== null} onClick={async () => {
          if (await confirmAction("跳过这条失败的记忆整理？原始对话会保留，后续任务将继续。为保持记忆顺序，此条整理不能再重试。", { confirmLabel: "跳过整理" })) {
            void resolve(job.id, "skip", "用户选择保留原文并跳过本条整理");
          }
        }}>跳过此条整理</button>
      </div>
    </div>)}
    {snapshot?.counts.failed === 0 && <p className="text-[var(--elaina-text-muted)]">没有需要处理的失败任务。</p>}
    {ConfirmDialog}
  </section>;
}
