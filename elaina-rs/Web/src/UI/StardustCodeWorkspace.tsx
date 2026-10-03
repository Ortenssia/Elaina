import { useState } from "react";
import { useStardustCode } from "../Service/useStardustCode";
import { isStardustCodeSessionLive, type StardustCodeHistoryEntry, type StardustCodeSessionStatus, type StardustCodeTurnStatus, type StardustCodeWorkspaceRequest } from "../Service/stardustCodeTypes";
import { ModelRouteSelect } from "./Settings/ModelRouteSelect";
import StardustCodePluginSettings, { codeButton, codeInput, codePrimary } from "./StardustCodePluginSettings";
import StardustSelect from "./StardustSelect";

const statuses: Record<StardustCodeSessionStatus, string> = { planned: "计划已保存", starting: "正在初始化", ready: "会话就绪", running: "本轮正在执行", waiting_permission: "等待权限选择", stopping: "正在停止进程", stopped: "会话已停止", failed: "会话失败", interrupted: "会话已中断" };
const turnStatuses: Record<StardustCodeTurnStatus, string> = { queued: "本轮已排队", running: "本轮正在执行", completed: "本轮已完成", failed: "本轮失败", cancelled: "本轮已取消", interrupted: "本轮已中断" };
const toolStatuses = { proposed: "已提出", running: "正在执行", succeeded: "已完成", failed: "失败", unknown_outcome: "结果未确认", not_executed: "未执行" };
const toolName = (name: string) => ({ write: "写入文件", edit: "修改文件", read: "读取文件", bash: "运行命令", powershell: "运行 PowerShell 命令" }[name] ?? name);
const logText = (entry: StardustCodeHistoryEntry) => {
  const payload = entry.payload;
  if (typeof payload === "string") return payload;
  if (!payload || typeof payload !== "object") return "";
  const row = payload as Record<string, unknown>;
  return ["message", "text", "diagnostic", "error", "stderr"].flatMap((key) => typeof row[key] === "string" ? [row[key] as string] : []).join("\n");
};

export default function StardustCodeWorkspace({ onBusyChange }: { onBusyChange?: (busy: boolean) => void }) {
  const code = useStardustCode(onBusyChange), session = code.session;
  const [pane, setPane] = useState<"sessions" | "plugins">("sessions"), [workspaceDraft, setWorkspaceDraft] = useState<StardustCodeWorkspaceRequest>({ name: "", sourceRoot: "", baseRef: null }), [deleteConfirm, setDeleteConfirm] = useState(false);
  const plugin = code.plugins.find((item) => item.id === code.pluginId), workspace = code.workspaces.find((item) => item.id === code.workspaceId);
  const configOptions = session?.configOptions.filter((option) => option.category === "thought_level" || option.category === "reasoning" || /reason|think/i.test(option.id)) ?? [];

  return <section data-stardust-code className="flex h-full min-h-0 flex-col overflow-hidden text-sm text-zinc-300 bg-gradient-to-b from-purple-950/10 via-black/20 to-black/40">
    <div className="flex shrink-0 flex-wrap items-center gap-2.5 border-b border-white/10 bg-black/25 px-4 py-3 backdrop-blur-md">
      <button type="button" className={pane === "sessions" ? codePrimary : codeButton} onClick={() => setPane("sessions")}>编码会话</button>
      <button type="button" className={pane === "plugins" ? codePrimary : codeButton} onClick={() => setPane("plugins")}>插件与运行环境</button>
      <button type="button" className={codeButton} onClick={() => void code.loadOptions()}>读取编码模型与目录</button>
    </div>
    <p role="status" aria-live="polite" className="shrink-0 whitespace-pre-wrap break-words px-5 py-2.5 text-xs leading-6 text-purple-200">{code.message}</p>
    <div hidden={pane !== "plugins"} className="min-h-0 flex-1 overflow-y-auto p-5 sm:p-6"><div className="mx-auto max-w-4xl"><StardustCodePluginSettings code={code} /></div></div>
    <div hidden={pane !== "sessions"} className="flex min-h-0 flex-1 flex-col lg:flex-row">
      <aside className="flex max-h-60 shrink-0 flex-col border-b border-white/10 bg-black/25 p-3.5 backdrop-blur-md lg:max-h-none lg:w-72 lg:border-b-0 lg:border-r">
        <div className="flex items-center justify-between gap-2 pb-3 border-b border-white/5">
          <h2 className="flex items-center gap-1.5 text-sm font-semibold tracking-wide text-zinc-100">
            <span className="text-purple-400">✦</span> 编码历史
          </h2>
          <button type="button" disabled={code.busy} onClick={() => { code.newSession(); setDeleteConfirm(false); }} className={codeButton}>新会话</button>
        </div>
        <div className="min-h-0 flex-1 space-y-2 overflow-y-auto pr-1 pt-3">
          <button type="button" className={`${codeButton} w-full`} onClick={() => void code.refreshSessions()}>刷新编码历史</button>
          {code.sessions.map((item) => <button key={item.id} type="button" data-code-session={item.id} disabled={code.busy} aria-current={session?.id === item.id ? "true" : undefined} onClick={() => { code.selectSession(item.id); setDeleteConfirm(false); }} className={`group block w-full rounded-xl border p-3 text-left transition-all ${session?.id === item.id ? "border-purple-400/40 bg-purple-500/15 text-zinc-100 shadow-[0_0_15px_rgba(168,85,247,0.12)] ring-1 ring-purple-400/20" : "border-white/5 bg-white/[0.02] text-zinc-400 hover:border-white/15 hover:bg-white/[0.05] hover:text-zinc-200"} disabled:opacity-40`}>
            <span className="block truncate text-xs font-medium group-hover:text-white">{item.title}</span>
            <span className="mt-1 block truncate text-[10px] text-zinc-500 group-hover:text-zinc-400">{item.pluginId} · {item.route.model} · {item.turnCount} 轮</span>
            <span className="mt-1.5 inline-block rounded-md border border-purple-400/30 bg-purple-500/10 px-1.5 py-0.5 text-[10px] font-medium text-purple-200">{statuses[item.status]}</span>
          </button>)}
          {!code.sessions.length && <p className="p-3 text-center text-xs leading-6 text-zinc-500">先安装并启用编码插件，再准备一个 Git 工作区。</p>}
        </div>
      </aside>
      <main className="min-h-0 min-w-0 flex-1 overflow-y-auto p-5 sm:p-6"><div className="mx-auto max-w-4xl space-y-6">
        {!session && !code.loading && <>
          <details className="rounded-2xl border border-white/10 bg-white/[0.03] p-5.5 shadow-xl backdrop-blur-md transition hover:border-purple-400/20"><summary className="cursor-pointer text-base font-semibold tracking-wide text-zinc-100">准备 Git 工作区</summary><fieldset disabled={code.busy} className="mt-4.5 space-y-4">
            {(["name", "sourceRoot", "baseRef"] as const).map((key) => <label key={key} className="block space-y-1"><span className="text-xs font-medium text-zinc-300">{key === "name" ? "工作区名称" : key === "sourceRoot" ? "Git 项目目录" : "起始 Git 引用（留空使用 HEAD）"}</span><input aria-label={key === "name" ? "工作区名称" : key === "sourceRoot" ? "Git 项目目录" : "起始 Git 引用"} value={workspaceDraft[key] ?? ""} onChange={(event) => setWorkspaceDraft({ ...workspaceDraft, [key]: event.target.value || (key === "baseRef" ? null : "") })} className={codeInput} /></label>)}
            <p className="text-xs leading-6 text-zinc-400">在所选 Git 引用上创建独立 worktree。源目录中的未提交更改不会自动复制；准备失败时不会改在源目录执行。</p><button type="button" onClick={() => void code.prepareWorkspace(workspaceDraft)} className={codePrimary}>准备独立工作区</button>
          </fieldset></details>
          <fieldset disabled={code.busy} className="space-y-4.5 rounded-2xl border border-white/10 bg-white/[0.03] p-5.5 shadow-xl backdrop-blur-md"><h3 className="flex items-center gap-2 text-base font-semibold tracking-wide text-zinc-100"><span className="text-purple-400">✦</span> 新编码会话</h3>
            <label className="block space-y-1.5"><span className="text-xs font-medium text-zinc-300">本次编码插件</span><StardustSelect aria-label="本次编码插件" value={code.pluginId} onChange={(val) => code.selectPlugin(val)} buttonClassName={codeInput} options={[{ value: "", label: "请选择插件" }, ...code.plugins.map((item) => ({ value: item.id, label: `${item.name} · ${item.enabled && item.installationStatus === "ready" && item.probe?.ready ? "已启用且检查通过" : "尚不可运行"}` })), ...(code.pluginId && !plugin ? [{ value: code.pluginId, label: "默认插件尚未安装", disabled: true }] : [])]} /></label>
            <label className="block space-y-1.5"><span className="text-xs font-medium text-zinc-300">本次 Git 工作区</span><StardustSelect aria-label="本次 Git 工作区" value={code.workspaceId} onChange={(val) => code.setWorkspaceId(val)} buttonClassName={codeInput} options={[{ value: "", label: "请选择已准备的工作区" }, ...code.workspaces.map((item) => ({ value: item.id, label: `${item.name} · ${item.status === "ready" ? "就绪" : item.status === "preparing" ? "准备中" : "准备失败"}` }))]} /></label>
            <button type="button" className={codeButton} onClick={() => { void code.refreshPlugins(); void code.refreshWorkspaces(); }}>刷新插件与工作区</button>
            {workspace && <div data-code-workspace-state className="space-y-2 rounded-xl border border-white/5 bg-black/20 p-3.5 text-xs"><p className="break-all font-mono text-zinc-400">源项目：{workspace.sourceRoot}</p>{workspace.prepared && <><p className="break-all font-mono text-zinc-400">独立工作区：{workspace.prepared.worktreePath}</p><p className="font-mono text-zinc-500">{workspace.prepared.branch} · {workspace.prepared.baseRef}</p></>}{workspace.error && <p className="whitespace-pre-wrap text-rose-300">{workspace.error}</p>}</div>}
            <p className="text-xs leading-6 text-zinc-400">外部插件使用所选工作区与运行环境权限；独立 worktree 不构成操作系统沙箱。Pi 托管工具按次请求许可；DeepSeek Harness 按其原生 required-operation 策略请求许可，不代表所有文件写入都会询问。</p>
          </fieldset>
        </>}
        {code.loading && <p className="text-xs text-zinc-400 animate-pulse">正在读取所选编码会话…</p>}
        {session && <section data-code-selected={session.id} className="space-y-5 rounded-2xl border border-purple-500/20 bg-gradient-to-b from-purple-950/20 via-black/30 to-black/50 p-5.5 shadow-2xl backdrop-blur-md"><div className="flex flex-wrap items-center justify-between gap-3 border-b border-white/10 pb-4"><h3 data-code-status className="rounded-md border border-purple-400/30 bg-purple-500/10 px-2.5 py-1 text-xs font-semibold text-purple-200">{statuses[session.status]}</h3><div className="flex flex-wrap gap-2"><button type="button" className={codeButton} onClick={() => void code.readSession()}>读取编码会话</button>
          {code.activeTurn && <button type="button" disabled={code.busy} className={codeButton} onClick={() => void code.cancel()}>停止本轮</button>}
          {isStardustCodeSessionLive(session) && <button type="button" disabled={code.busy} className={codeButton} onClick={() => void code.close()}>停止编码会话</button>}
          {["stopped", "interrupted", "failed"].includes(session.status) && <><button type="button" disabled={code.busy} className={codePrimary} onClick={() => void code.resume()}>显式恢复会话</button><button type="button" disabled={code.busy} className={`${codeButton} border-rose-500/30 text-rose-300 hover:bg-rose-500/10`} onClick={() => setDeleteConfirm(true)}>删除会话记录</button></>}
        </div></div><p className="text-xs font-medium text-zinc-300">{session.plugin.name} · {session.route.model} · {session.route.provider}</p><p className="break-all font-mono text-[11px] text-zinc-400">{session.workspace.prepared?.worktreePath}</p>
          {session.error && <p className="whitespace-pre-wrap rounded-xl border border-rose-500/30 bg-rose-950/20 p-3 text-xs text-rose-200">{session.error}</p>}
          {session.status === "interrupted" && <p className="rounded-xl border border-amber-500/30 bg-amber-950/20 p-3 text-xs leading-6 text-amber-200">已有输出与更改保留。恢复只重新打开原生会话，不会重放历史描述；未确认的工具结果需先检查。</p>}
          {session.turns.map((turn) => <article key={turn.id} data-code-turn={turn.id} className="space-y-3.5 border-t border-white/10 pt-4.5"><h4 data-code-turn-status className="text-xs font-semibold text-purple-200">{turnStatuses[turn.status]} · {turn.route.model}</h4><p className="whitespace-pre-wrap break-words rounded-xl border border-white/5 bg-black/20 p-3 text-xs leading-6 text-zinc-300">{turn.prompt}</p>{turn.output && <div data-code-answer className="whitespace-pre-wrap break-words rounded-2xl border border-white/10 bg-black/30 p-4.5 text-sm leading-7 text-zinc-200 shadow-inner">{turn.output}</div>}{turn.error && <p className="whitespace-pre-wrap rounded-xl border border-rose-500/30 bg-rose-950/20 p-3 text-xs text-rose-300">{turn.error}</p>}
            {[...turn.toolRecords].sort((a, b) => a.sequence - b.sequence).map((record) => <div key={record.callId} data-code-tool={record.callId} data-code-tool-status={record.status} className="space-y-2 rounded-xl border border-white/10 bg-black/30 p-3.5 font-mono shadow-inner"><p className="text-xs font-semibold text-zinc-200">{record.sequence}. {toolName(record.tool)} · <span className={record.status === "succeeded" ? "text-emerald-300" : record.status === "failed" ? "text-rose-300" : "text-amber-300"}>{toolStatuses[record.status]}</span></p>{record.output && <pre className="whitespace-pre-wrap break-words text-xs leading-6 text-zinc-400">{record.output}</pre>}{record.arguments.trim() === "null" ? <p className="text-xs text-zinc-500">未提供原生参数</p> : record.arguments && <details><summary className="cursor-pointer text-xs text-zinc-400 hover:text-zinc-200">调用参数</summary><pre className="mt-2 whitespace-pre-wrap break-words rounded-lg bg-black/40 p-2.5 text-xs leading-6 text-zinc-400">{record.arguments}</pre></details>}{record.status === "unknown_outcome" && <p className="rounded-lg border border-amber-500/30 bg-amber-950/20 p-2 text-xs leading-6 text-amber-200">结果未确认。记录会保留，不会自动重放这次调用。</p>}</div>)}
            {turn.permissions.map((ticket) => <div key={ticket.id} data-code-permission={ticket.id} data-code-permission-status={ticket.status} className="space-y-3 rounded-xl border border-amber-400/30 bg-amber-950/25 p-4 shadow-md"><p className="whitespace-pre-wrap break-words text-xs font-medium leading-6 text-amber-100">{ticket.description}</p>
              {ticket.status === "pending" && ticket.processGeneration === session.processGeneration ? <div className="flex flex-wrap gap-2.5">{ticket.options.map((option) => <button key={option.id} type="button" data-code-permission-option={option.id} disabled={code.busy} className={`${codeButton} border-amber-400/40 bg-amber-500/20 text-amber-100 hover:bg-amber-500/30`} onClick={() => void code.answerPermission(ticket, option.id)}>{option.name}</button>)}</div> : <p className="text-xs text-zinc-400">{ticket.status === "consumed" ? `选择已记录：${ticket.options.find((option) => option.id === ticket.selectedOption)?.name ?? "已消费"}` : ticket.status === "delivery_failed" ? "选择已消费，发送到插件失败；不会重复回答。" : ticket.status === "cancelled" ? "此请求已取消。" : "此请求所属进程已改变，请读取当前状态。"}</p>}
            </div>)}
          </article>)}
          <details className="border-t border-white/10 pt-4"><summary className="cursor-pointer text-xs text-zinc-400 hover:text-zinc-200">进程诊断记录</summary><button type="button" className={`${codeButton} mt-3`} onClick={() => void code.readHistory()}>读取进程记录</button>{code.history.map((entry) => { const text = logText(entry); return text ? <pre key={entry.seq} className="mt-3 whitespace-pre-wrap break-words rounded-xl border border-white/5 bg-black/40 p-3 font-mono text-[11px] leading-5 text-zinc-400">{entry.timestamp}{"\n"}{text}</pre> : null; })}{code.historyNext != null && <button type="button" className={`${codeButton} mt-3`} onClick={() => void code.readHistory(code.historyNext!)}>读取后续记录</button>}</details>
        </section>}
        <form className="space-y-4 rounded-2xl border border-white/10 bg-white/[0.03] p-5.5 shadow-xl backdrop-blur-md transition hover:border-purple-400/20" onSubmit={(event) => { event.preventDefault(); void (session ? code.send() : code.start()); }}><fieldset disabled={code.busy || code.loading} className="space-y-4.5"><h3 className="flex items-center gap-2 text-base font-semibold tracking-wide text-zinc-100"><span className="text-purple-400">✦</span> {session ? "继续此编码会话" : "任务与模型"}</h3>
          <ModelRouteSelect name="stardust-code-run-model" route={code.route} groups={code.groups} className={codeInput} onChange={code.setRoute} />
          {configOptions.length ? configOptions.map((option) => <label key={option.id} className="block space-y-1"><span className="text-xs font-medium text-zinc-300">{option.name}</span><StardustSelect aria-label="本轮编码推理选项" value={code.reasoning ?? ""} buttonClassName={codeInput} onChange={(val) => code.setReasoning(val || null)} options={[{ value: "", label: "插件默认" }, ...option.options.map((choice) => ({ value: choice.value, label: choice.name }))]} /></label>) : <label className="block space-y-1"><span className="text-xs font-medium text-zinc-300">本轮编码推理选项（可选）</span><input aria-label="本轮编码推理选项" value={code.reasoning ?? ""} className={codeInput} onChange={(event) => code.setReasoning(event.target.value || null)} /></label>}
          <p className="text-xs leading-6 text-zinc-400">留空采用插件默认。会话初始化后的选项以插件实际声明为准；每轮保存明确的模型与推理设置。</p>
          <label className="block space-y-1"><span className="text-xs font-medium text-zinc-300">编码任务描述</span><textarea aria-label="编码任务描述" rows={4} value={code.prompt} className={codeInput} onChange={(event) => code.setPrompt(event.target.value)} /></label><div className="flex items-center justify-between gap-3 pt-1"><span className="text-xs text-zinc-400">{Array.from(code.prompt).length} / 12000 字符</span><button type="submit" className={codePrimary}>{session ? "提交新一轮" : "启动编码会话"}</button></div>
        </fieldset></form>
        {deleteConfirm && <div role="alert" className="flex flex-wrap items-center gap-3 rounded-xl border border-rose-500/30 bg-rose-950/25 p-3.5 text-xs text-rose-200"><span>删除此会话的历史记录？文件更改不会自动回滚。</span><button type="button" disabled={code.busy} className={`${codeButton} border-rose-500/40 bg-rose-500/20 text-rose-200`} onClick={() => void code.deleteSession().then((success) => { if (success) setDeleteConfirm(false); })}>确认删除编码记录</button><button type="button" className={codeButton} onClick={() => setDeleteConfirm(false)}>保留记录</button></div>}
      </div></main>
    </div>
  </section>;
}
