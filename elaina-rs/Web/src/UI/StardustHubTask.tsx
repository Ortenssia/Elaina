import { useState } from "react";
import type { StardustHub } from "../Service/useStardustHub";
import {
  hubRunStatusLabels, hubTaskStatusLabels, hubToolOutcomeLabels, isHubRunActive, isHubTaskOpen,
  type HubInboxItem, type HubRun, type HubRunEvent, type HubTaskDetail, type HubToolOutcome,
} from "../Service/stardustHubTypes";
import { Button } from "./ui/button";
import { Textarea } from "./ui/input";
import { Select } from "./ui/select";

type Shown =
  | { kind: "prompt" | "text" | "error" | "exit" | "settled" | "truncated"; key: number; text: string }
  | { kind: "tool"; key: number; callId: string; tool: string; input: string; outcome: HubToolOutcome | null; output: string }
  | { kind: "inbox"; key: number; itemId: string };

/** Transcript rows, with each tool call's end folded into its start. */
function shown(events: HubRunEvent[]): Shown[] {
  const rows: Shown[] = [];
  const tools = new Map<string, Extract<Shown, { kind: "tool" }>>();
  for (const { seq, event } of events) {
    switch (event.kind) {
      case "prompt": case "text": rows.push({ kind: event.kind, key: seq, text: event.text }); break;
      case "tool_start": {
        const row = { kind: "tool" as const, key: seq, callId: event.callId, tool: event.tool, input: event.input, outcome: null, output: "" };
        tools.set(event.callId, row);
        rows.push(row);
        break;
      }
      case "tool_end": {
        const row = tools.get(event.callId);
        if (row) { row.outcome = event.outcome; row.output = event.output; }
        else rows.push({ kind: "tool", key: seq, callId: event.callId, tool: "工具", input: "", outcome: event.outcome, output: event.output });
        break;
      }
      case "inbox": rows.push({ kind: "inbox", key: seq, itemId: event.itemId }); break;
      case "settled": rows.push({ kind: "settled", key: seq, text: event.stopReason ?? "" }); break;
      case "error": rows.push({ kind: "error", key: seq, text: event.message }); break;
      case "exit": rows.push({ kind: "exit", key: seq, text: event.message }); break;
      case "truncated": rows.push({ kind: "truncated", key: seq, text: "" }); break;
    }
  }
  return rows;
}

function InboxCard({ hub, item, live }: { hub: StardustHub; item: HubInboxItem; live: boolean }) {
  const chosen = item.request.options.find((option) => option.id === item.answer?.optionId);
  return <div data-hub-inbox={item.id} data-hub-inbox-status={item.status} className="space-y-2.5 rounded-xl border border-warning/30 bg-warning/10 p-3.5">
    <p className="text-xs font-medium text-warning">请求权限：{item.request.title}</p>
    {item.request.detail && <pre className="max-h-40 overflow-auto whitespace-pre-wrap break-words text-[11px] leading-5 text-zinc-300">{item.request.detail}</pre>}
    {item.status === "pending" && live
      ? <div className="flex flex-wrap gap-2">{item.request.options.map((option) =>
        <Button key={option.id} size="sm" variant={option.kind.startsWith("allow") ? "warning" : "secondary"} data-hub-option={option.id} disabled={hub.busy} onClick={() => void hub.answer(item, option.id)}>{option.name}</Button>)}</div>
      : <p className="text-[11px] text-zinc-400">{item.status === "answered" ? `已回答：${chosen?.name ?? item.answer?.optionId ?? ""}`
        : item.status === "delivery_failed" ? `已回答（${chosen?.name ?? ""}），但没能送达编码插件。`
          : item.status === "expired" ? "请求已过期。" : "插件进程已经结束。"}</p>}
  </div>;
}

/** One task: its attempts, transcript, inbox, results and actions. */
export default function StardustHubTask({ hub, detail }: { hub: StardustHub; detail: HubTaskDetail }) {
  const { task, status } = detail.overview;
  const [followUp, setFollowUp] = useState("");
  const [confirm, setConfirm] = useState<"discard" | "delete" | null>(null);
  const [pluginId, setPluginId] = useState(detail.runs[detail.runs.length - 1]?.pluginId ?? "");
  const run = detail.runs.find((item) => item.id === hub.runId) ?? null;
  const latest = detail.runs[detail.runs.length - 1] ?? null;
  const open = isHubTaskOpen(task);
  const active = detail.runs.some(isHubRunActive);
  const live = (item: HubRun) => detail.liveRuns.includes(item.id);
  const checking = run ? detail.checkingRuns.includes(run.id) : false;
  const enabled = hub.workers.filter((worker) => worker.choice.enabled);
  const inboxOf = (id: string) => detail.inbox.find((item) => item.id === id);
  const pending = run ? detail.inbox.filter((item) => item.runId === run.id && item.status === "pending") : [];
  const canFollow = !!run && open && run.id === latest?.id && run.status === "settled" && !checking;
  const canResume = !!latest && open && !active && (latest.status === "cancelled" || latest.status === "interrupted") && !!latest.nativeSessionId;
  const result = run?.result ?? null;
  const report = hub.mergeReport;

  return <section data-hub-detail={task.id} className="space-y-5">
    <header className="space-y-2 rounded-2xl border border-white/10 bg-white/[0.03] p-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h3 className="text-base font-semibold text-zinc-100">{task.title}</h3>
        <span data-hub-status={status} className="rounded-md border border-purple-400/30 bg-purple-500/10 px-2.5 py-1 text-xs text-purple-200">{hubTaskStatusLabels[status]}</span>
      </div>
      <p className="break-all font-mono text-[11px] text-zinc-500">{task.repository} → {task.baseRef}</p>
      <details><summary className="cursor-pointer text-xs text-zinc-400">任务目标</summary><p className="mt-2 whitespace-pre-wrap break-words text-xs leading-6 text-zinc-300">{task.goal}</p></details>
      {task.acceptance.length > 0 && <p className="text-[11px] text-zinc-500">验收命令：{task.acceptance.join(" · ")}</p>}
      {task.merged && <p data-hub-merged className="text-xs text-emerald-300">已合并为提交 <span className="font-mono">{task.merged.commit.slice(0, 12)}</span></p>}
    </header>

    {detail.runs.length > 1 && <div className="flex flex-wrap gap-2">{detail.runs.map((item) =>
      <Button key={item.id} size="sm" data-hub-run={item.id} variant={item.id === run?.id ? "accent" : "secondary"} onClick={() => hub.selectRun(item.id)}>
        第 {item.attempt} 次 · {item.pluginId} · {hubRunStatusLabels[item.status]}</Button>)}</div>}

    {run && <article data-hub-run-detail={run.id} data-hub-run-status={run.status} className="space-y-4 rounded-2xl border border-purple-500/20 bg-gradient-to-b from-purple-950/20 via-black/30 to-black/50 p-5">
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-white/10 pb-3">
        <p className="text-xs text-zinc-300">第 {run.attempt} 次运行 · {run.pluginId} · <span className="text-purple-200">{hubRunStatusLabels[run.status]}</span>{run.resumeOf ? " · 续接" : ""}</p>
        <div className="flex flex-wrap gap-2">
          {isHubRunActive(run) && <Button size="sm" variant="danger" disabled={hub.busy} onClick={() => void hub.cancelRun(run)}>停止运行</Button>}
          {run.status === "settled" && open && !checking && <Button size="sm" disabled={hub.busy} onClick={() => void hub.checkRun(run)}>重新检查</Button>}
        </div>
      </div>
      {run.worktree && <p className="break-all font-mono text-[11px] text-zinc-500">{run.worktree.path} · {run.worktree.branch}</p>}
      {run.error && <p className="whitespace-pre-wrap rounded-xl border border-danger/30 bg-danger/10 p-3 text-xs text-danger">{run.error}</p>}
      <div data-hub-transcript className="space-y-3">
        {shown(hub.events).map((row) => {
          switch (row.kind) {
            case "prompt": return <p key={row.key} data-hub-event="prompt" className="ml-auto max-w-[85%] whitespace-pre-wrap break-words rounded-xl border border-purple-400/20 bg-purple-500/10 p-3 text-xs leading-6 text-zinc-200">{row.text}</p>;
            case "text": return <div key={row.key} data-hub-event="text" className="whitespace-pre-wrap break-words text-sm leading-7 text-zinc-200">{row.text}</div>;
            case "tool": return <div key={row.key} data-hub-event="tool" data-hub-tool-outcome={row.outcome ?? "running"} className="space-y-1.5 rounded-xl border border-white/10 bg-black/30 p-3 font-mono text-xs">
              <p className="text-zinc-200">{row.tool} · <span className={row.outcome === "succeeded" ? "text-emerald-300" : row.outcome ? "text-rose-300" : "text-amber-300"}>{row.outcome ? hubToolOutcomeLabels[row.outcome] : "进行中"}</span></p>
              {row.input && row.input !== "null" && <details><summary className="cursor-pointer text-zinc-500">输入</summary><pre className="mt-1 whitespace-pre-wrap break-words text-[11px] text-zinc-400">{row.input}</pre></details>}
              {row.output && <pre className="max-h-48 overflow-auto whitespace-pre-wrap break-words text-[11px] text-zinc-400">{row.output}</pre>}
            </div>;
            case "inbox": { const item = inboxOf(row.itemId); return item ? <InboxCard key={row.key} hub={hub} item={item} live={live(run)} /> : null; }
            case "settled": return <p key={row.key} data-hub-event="settled" className="text-[11px] text-zinc-500">— 本轮完成 —</p>;
            case "error": return <p key={row.key} data-hub-event="error" className="whitespace-pre-wrap text-xs text-rose-300">{row.text}</p>;
            case "exit": return <p key={row.key} data-hub-event="exit" className="whitespace-pre-wrap text-xs text-amber-300">进程已结束：{row.text}</p>;
            case "truncated": return <p key={row.key} data-hub-event="truncated" className="text-[11px] text-zinc-500">记录已达上限，之后的过程未保存。</p>;
            default: return null;
          }
        })}
        {pending.filter((item) => !hub.events.some((event) => event.event.kind === "inbox" && event.event.itemId === item.id))
          .map((item) => <InboxCard key={item.id} hub={hub} item={item} live={live(run)} />)}
      </div>
      {(result || checking) && <div data-hub-result className="space-y-2.5 rounded-xl border border-white/10 bg-black/25 p-4">
        <p className="text-xs font-medium text-zinc-200">结果{checking ? "（检查中…）" : ""}</p>
        {result?.summary && <p className="whitespace-pre-wrap break-words text-xs leading-6 text-zinc-300">{result.summary}</p>}
        {result?.diff && <p data-hub-diff className="text-xs text-zinc-300">{result.diff.files} 个文件 · <span className="text-emerald-300">+{result.diff.insertions}</span> <span className="text-rose-300">−{result.diff.deletions}</span></p>}
        {result?.acceptance.map((check, index) => <details key={index} data-hub-acceptance={check.exitCode === 0 ? "passed" : "failed"} open={check.exitCode !== 0}>
          <summary className="cursor-pointer text-xs"><span className={check.exitCode === 0 ? "text-emerald-300" : "text-rose-300"}>{check.exitCode === 0 ? "通过" : `未通过（${check.exitCode ?? "超时"}）`}</span> <span className="font-mono text-zinc-400">{check.command}</span></summary>
          <pre className="mt-1.5 max-h-64 overflow-auto whitespace-pre-wrap break-words text-[11px] text-zinc-400">{check.output || "（无输出）"}</pre>
        </details>)}
      </div>}
      {canFollow && <div className="space-y-2">
        <Textarea aria-label="追问内容" rows={3} value={followUp} onChange={(event) => setFollowUp(event.target.value)} placeholder={live(run) ? "继续告诉编码插件要做什么" : "插件进程已结束，发送时会续接原生会话"} />
        <div className="flex flex-wrap gap-2">
          <Button variant="primary" size="sm" disabled={hub.busy || !followUp.trim()} onClick={() => void hub.promptRun(run, followUp).then((sent) => { if (sent) setFollowUp(""); })}>发送追问</Button>
          <Button size="sm" variant="accent" disabled={hub.busy} onClick={() => void hub.merge(task, run)}>合并到 {task.baseRef}</Button>
        </div>
      </div>}
    </article>}

    {report && report.outcome === "conflicts" && <div data-hub-merge-report="conflicts" className="space-y-1.5 rounded-xl border border-warning/30 bg-warning/10 p-3.5 text-xs text-warning">
      <p>合并有冲突，基础分支没有任何改动。可以追问让编码插件合并 {task.baseRef} 并解决冲突：</p>
      <ul className="list-disc pl-5 font-mono">{report.files.map((file) => <li key={file}>{file}</li>)}</ul>
    </div>}
    {report && report.outcome === "nothing_to_merge" && <p data-hub-merge-report="nothing" className="text-xs text-zinc-400">这次运行没有需要合并的改动。</p>}

    {open && !active && <div className="flex flex-wrap items-center gap-2 rounded-2xl border border-white/10 bg-white/[0.03] p-4">
      {canResume && <Button variant="accent" disabled={hub.busy} onClick={() => void hub.startRun(task, latest!.pluginId, latest!.id)}>续接这次运行</Button>}
      <Select aria-label="再运行使用的插件" value={pluginId} onChange={setPluginId} options={[{ value: "", label: "选择插件", disabled: true }, ...enabled.map((worker) => ({ value: worker.id, label: worker.name }))]} />
      <Button disabled={hub.busy || !pluginId} onClick={() => void hub.startRun(task, pluginId, null)}>再运行一次</Button>
    </div>}

    <div className="flex flex-wrap items-center gap-2">
      {open && !active && (confirm === "discard"
        ? <><span className="text-xs text-rose-200">放弃会删除所有运行的工作区和分支。</span><Button variant="danger" disabled={hub.busy} onClick={() => void hub.discard(task).then(() => setConfirm(null))}>确认放弃</Button><Button variant="ghost" onClick={() => setConfirm(null)}>保留</Button></>
        : <Button variant="ghost" onClick={() => setConfirm("discard")}>放弃任务</Button>)}
      {!open && (confirm === "delete"
        ? <><span className="text-xs text-rose-200">删除任务和它的运行记录？</span><Button variant="danger" disabled={hub.busy} onClick={() => void hub.deleteTask(task).then(() => setConfirm(null))}>确认删除</Button><Button variant="ghost" onClick={() => setConfirm(null)}>保留</Button></>
        : <Button variant="ghost" onClick={() => setConfirm("delete")}>删除记录</Button>)}
    </div>
  </section>;
}
