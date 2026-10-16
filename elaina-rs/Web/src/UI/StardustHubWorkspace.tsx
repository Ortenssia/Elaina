import { useState } from "react";
import { useStardustHub } from "../Service/useStardustHub";
import { hubTaskStatusLabels, type HubTaskDraft } from "../Service/stardustHubTypes";
import StardustHubTask from "./StardustHubTask";
import StardustHubWorkers from "./StardustHubWorkers";
import { Button } from "./ui/button";
import { Input, Textarea } from "./ui/input";
import { Select } from "./ui/select";
import { StardustIcon } from "./ui/stardust-icons";

const blankTask = { title: "", goal: "", repository: "", baseRef: "main", acceptance: "", pluginId: "" };
const statusTone: Record<string, string> = {
  needs_input: "border-warning/40 bg-warning/15 text-warning",
  review: "border-emerald-400/40 bg-emerald-500/10 text-emerald-200",
  running: "border-sky-400/40 bg-sky-500/10 text-sky-200",
  failed: "border-danger/40 bg-danger/10 text-danger",
};

/** The Coding Hub: tasks handed to external coding agents, each in its own worktree. */
export default function StardustHubWorkspace({ onBusyChange }: { onBusyChange?: (busy: boolean) => void }) {
  const hub = useStardustHub(onBusyChange);
  const [tab, setTab] = useState<"tasks" | "workers">("tasks");
  const [form, setForm] = useState<typeof blankTask | null>(null);
  const enabled = hub.workers.filter((worker) => worker.choice.enabled);
  const update = (patch: Partial<typeof blankTask>) => setForm((previous) => previous && { ...previous, ...patch });
  const submit = async () => {
    if (!form) return;
    const draft: HubTaskDraft = {
      title: form.title.trim(), goal: form.goal.trim(), repository: form.repository.trim(), baseRef: form.baseRef.trim(),
      acceptance: form.acceptance.split("\n").map((line) => line.trim()).filter(Boolean),
    };
    if (await hub.createTask(draft, form.pluginId)) setForm(null);
  };
  const waiting = (taskId: string) => hub.inbox.filter((item) => item.taskId === taskId).length;

  return <section data-stardust-hub className="flex h-full min-h-0 flex-col overflow-hidden bg-[#0d0d10] font-sans text-sm text-ink">
    <div className="flex shrink-0 flex-wrap items-center gap-2 border-b border-line bg-[#111115] px-4 py-2.5">
      <Button size="sm" data-hub-tab="tasks" variant={tab === "tasks" ? "accent" : "secondary"} onClick={() => setTab("tasks")}>编码任务</Button>
      <Button size="sm" data-hub-tab="workers" variant={tab === "workers" ? "accent" : "secondary"} onClick={() => setTab("workers")}>编码插件</Button>
      {hub.inbox.length > 0 && <span data-hub-inbox-count className="rounded-md border border-warning/40 bg-warning/15 px-2 py-0.5 text-xs text-warning">{hub.inbox.length} 个请求等你回答</span>}
      {(hub.message || hub.loading) && <p role="status" aria-live="polite" className="ml-auto truncate text-xs text-violet-300">{hub.message || (hub.loading ? "正在读取编码中枢…" : "")}</p>}
    </div>
    {!(hub.message || hub.loading) && <p role="status" aria-live="polite" className="sr-only" />}
    <div hidden={tab !== "workers"} className="min-h-0 flex-1 overflow-y-auto p-5 sm:p-6"><div className="mx-auto max-w-4xl"><StardustHubWorkers hub={hub} /></div></div>
    <div hidden={tab !== "tasks"} className="flex min-h-0 flex-1 flex-col lg:flex-row">
      <aside className="flex max-h-64 shrink-0 flex-col border-b border-line bg-[#111115] p-3 lg:max-h-none lg:w-72 lg:border-b-0 lg:border-r">
        <div className="flex items-center justify-between gap-2 border-b border-line pb-2.5">
          <h2 className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wider text-ink-muted"><StardustIcon glyph="⌘" className="h-3.5 w-3.5 text-violet-300" /><span>编码任务</span></h2>
          <Button size="sm" variant="primary" data-hub-new-task disabled={hub.busy} onClick={() => { hub.selectTask(null); setForm({ ...blankTask, pluginId: enabled[0]?.id ?? "" }); }}><StardustIcon glyph="plus" className="h-3.5 w-3.5" /><span>新任务</span></Button>
        </div>
        <div className="min-h-0 flex-1 space-y-1.5 overflow-y-auto pt-2.5 pr-0.5">
          {hub.tasks.map(({ task, status, latestRun }) => {
            const selected = hub.detail?.overview.task.id === task.id;
            return <button key={task.id} type="button" data-hub-task={task.id} data-hub-task-status={status} aria-current={selected ? "true" : undefined}
              onClick={() => { setForm(null); hub.selectTask(task.id); }}
              className={`block w-full cursor-pointer rounded-lg border p-2.5 text-left transition duration-150 ${selected ? "border-line-strong bg-accent-soft text-white" : "border-line bg-surface-raised/60 text-ink-muted hover:border-white/15 hover:bg-surface-raised hover:text-ink"}`}>
              <span className="block truncate text-xs font-medium text-ink">{task.title}</span>
              <span className="mt-1 block truncate font-mono text-[10px] text-ink-subtle">{task.repository} · {task.baseRef}{latestRun ? ` · ${latestRun.pluginId}` : ""}</span>
              <span className="mt-1.5 flex flex-wrap gap-1.5">
                <span className={`rounded border px-1.5 py-0.5 text-[10px] ${statusTone[status] ?? "border-line-strong bg-accent-soft text-violet-200"}`}>{hubTaskStatusLabels[status]}</span>
                {waiting(task.id) > 0 && <span className="rounded border border-warning/40 px-1.5 py-0.5 text-[10px] text-warning">{waiting(task.id)} 个请求</span>}
              </span>
            </button>;
          })}
          {!hub.loading && hub.tasks.length === 0 && <p className="p-3 text-center text-xs leading-5 text-ink-subtle">还没有编码任务。先在「编码插件」里启用一个插件，再新建任务。</p>}
        </div>
      </aside>
      <main className="min-h-0 min-w-0 flex-1 overflow-y-auto p-5 sm:p-6"><div className="mx-auto max-w-4xl space-y-5">
        {form && <fieldset data-hub-task-form disabled={hub.busy} className="space-y-4 rounded-xl border border-line bg-surface-raised/85 p-5">
          <h3 className="flex items-center gap-2 text-sm font-semibold text-ink"><StardustIcon glyph="⌘" className="h-4 w-4 text-violet-300" /><span>新编码任务</span></h3>
          <label className="block space-y-1"><span className="text-xs text-ink-muted">标题</span><Input aria-label="任务标题" value={form.title} onChange={(event) => update({ title: event.target.value })} /></label>
          <label className="block space-y-1"><span className="text-xs text-ink-muted">目标（原样发给编码插件）</span><Textarea aria-label="任务目标" rows={6} value={form.goal} onChange={(event) => update({ goal: event.target.value })} /></label>
          <div className="grid gap-3 md:grid-cols-2">
            <label className="block space-y-1"><span className="text-xs text-ink-muted">仓库目录（Git 仓库根目录）</span><Input aria-label="仓库目录" value={form.repository} onChange={(event) => update({ repository: event.target.value })} placeholder={"E:\\Projects\\app"} /></label>
            <label className="block space-y-1"><span className="text-xs text-ink-muted">基础分支（合并到这里）</span><Input aria-label="基础分支" value={form.baseRef} onChange={(event) => update({ baseRef: event.target.value })} /></label>
          </div>
          <label className="block space-y-1"><span className="text-xs text-ink-muted">验收命令（每行一条，完成后在工作区里运行）</span><Textarea aria-label="验收命令" rows={3} value={form.acceptance} onChange={(event) => update({ acceptance: event.target.value })} placeholder="cargo test" /></label>
          <div className="space-y-1"><span className="block text-xs text-ink-muted">编码插件</span>
            <Select aria-label="任务的编码插件" value={form.pluginId} onChange={(pluginId) => update({ pluginId })} className="w-full"
              options={[{ value: "", label: enabled.length ? "请选择" : "没有已启用的插件", disabled: true }, ...enabled.map((worker) => ({ value: worker.id, label: worker.name }))]} />
          </div>
          <p className="text-xs leading-6 text-ink-subtle">每次运行都在独立的 Git worktree 和分支里进行，源目录不受影响；合并只在你确认后进行。编码插件以你的系统权限运行，worktree 不是沙箱。</p>
          <div className="flex flex-wrap gap-2">
            <Button variant="primary" disabled={!form.pluginId || !form.title.trim() || !form.goal.trim() || !form.repository.trim()} onClick={() => void submit()}>创建并开始</Button>
            <Button variant="ghost" onClick={() => setForm(null)}>取消</Button>
          </div>
        </fieldset>}
        {!form && hub.detail && <StardustHubTask key={hub.detail.overview.task.id} hub={hub} detail={hub.detail} />}
        {!form && !hub.detail && !hub.loading && <p className="pt-12 text-center text-xs text-ink-subtle">选择左侧的任务，或新建一个。</p>}
      </div></main>
    </div>
  </section>;
}
