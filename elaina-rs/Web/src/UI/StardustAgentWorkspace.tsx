import { useState } from "react";
import { useStardustAgent } from "../Service/useStardustAgent";
import { isStardustAgentActive, type StardustAgentModelRoute, type StardustAgentTaskStatus } from "../Service/stardustAgentTypes";
import { ModelRouteSelect } from "./Settings/ModelRouteSelect";
import StardustAgentReceipt, { stardustAgentToolName } from "./StardustAgentReceipt";
import StardustSelect from "./StardustSelect";

const input = "w-full min-w-0 rounded-xl border border-white/10 bg-black/40 px-3.5 py-2.5 text-sm text-zinc-100 placeholder-zinc-500 shadow-inner outline-none transition focus:border-purple-400/50 focus:bg-black/60 focus:ring-1 focus:ring-purple-400/30 disabled:opacity-40";
const button = "inline-flex items-center justify-center rounded-xl border border-white/10 bg-white/[0.04] px-3.5 py-2 text-xs font-medium text-zinc-200 shadow-sm backdrop-blur-sm transition hover:border-purple-400/30 hover:bg-white/[0.08] hover:text-white active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-40";
const primary = `${button} border-purple-400/40 bg-gradient-to-r from-purple-600 to-indigo-600 text-white font-medium hover:from-purple-500 hover:to-indigo-500 shadow-lg shadow-purple-950/30`;
const statuses: Record<StardustAgentTaskStatus, string> = { queued: "已排队", running: "正在运行", completed: "已完成", failed: "运行失败", cancelled: "已取消", interrupted: "运行已中断", needs_input: "需要补充输入", pending_approval: "等待授权", unknown_outcome: "结果未确认", budget_exhausted: "已达到运行上限" };
const numeric = (value: string) => value === "" ? NaN : Number(value);

const getAgentStatusBadge = (status: StardustAgentTaskStatus) => {
  switch (status) {
    case "completed":
      return "border-emerald-400/30 bg-emerald-500/10 text-emerald-300";
    case "running":
      return "border-purple-400/40 bg-purple-500/20 text-purple-200 animate-pulse";
    case "failed":
    case "budget_exhausted":
      return "border-rose-400/30 bg-rose-500/10 text-rose-300";
    case "interrupted":
      return "border-amber-400/30 bg-amber-500/10 text-amber-300";
    default:
      return "border-zinc-500/30 bg-zinc-500/10 text-zinc-400";
  }
};

export default function StardustAgentWorkspace({ onBusyChange }: { onBusyChange?: (busy: boolean) => void }) {
  const agent = useStardustAgent(onBusyChange);
  const [deleteKind, setDeleteKind] = useState<"assistant" | "task" | null>(null);
  const { assistant, draft, selectedTask: task } = agent;
  const locked = agent.busy || agent.assistantLoading;
  const thinking = (label: string, route: StardustAgentModelRoute, change: (route: StardustAgentModelRoute) => void) => (
    <label className="block space-y-1">
      <span className="text-xs font-medium text-zinc-300">{label}</span>
      <StardustSelect
        aria-label={label}
        value={route.thinkingMode ?? ""}
        onChange={(val) => change({ ...route, thinkingMode: val || null })}
        buttonClassName={input}
        options={[
          { value: "", label: "服务商默认" },
          { value: "enabled", label: "开启" },
          { value: "disabled", label: "关闭" },
        ]}
      />
    </label>
  );


  return <section data-stardust-agent className="flex h-full min-h-0 flex-col overflow-hidden text-sm text-zinc-300 bg-gradient-to-b from-purple-950/10 via-black/20 to-black/40">
    <div className="flex min-h-0 flex-1 flex-col lg:flex-row">
      <aside className="flex max-h-60 shrink-0 flex-col border-b border-white/10 bg-black/25 p-3.5 backdrop-blur-md lg:max-h-none lg:w-72 lg:border-b-0 lg:border-r">
        <div className="flex items-center justify-between gap-2 pb-3 border-b border-white/5">
          <h2 className="flex items-center gap-1.5 text-sm font-semibold tracking-wide text-zinc-100">
            <span className="text-purple-400">✦</span> Stardust 助手
          </h2>
          <button type="button" disabled={agent.busy} onClick={agent.newAssistant} className={button}>新助手</button>
        </div>
        <div className="min-h-0 flex-1 space-y-4 overflow-y-auto pr-1 pt-3">
          <div className="space-y-2">
            {agent.assistants.map((item) => <button key={item.id} type="button" data-agent-assistant={item.id} disabled={agent.busy} aria-current={item.id === assistant?.id ? "true" : undefined}
              onClick={() => { setDeleteKind(null); void agent.readAssistant(item.id); }} className={`group block w-full rounded-xl border p-3 text-left transition-all ${item.id === assistant?.id ? "border-purple-400/40 bg-purple-500/15 text-zinc-100 shadow-[0_0_15px_rgba(168,85,247,0.12)] ring-1 ring-purple-400/20" : "border-white/5 bg-white/[0.02] text-zinc-400 hover:border-white/15 hover:bg-white/[0.05] hover:text-zinc-200"} disabled:opacity-40`}>
              <span className="block truncate text-xs font-medium group-hover:text-white">{item.name}</span>
              <span className="mt-1 block truncate text-[10px] text-zinc-500 group-hover:text-zinc-400">{item.route.model} · {item.route.provider} · v{item.revision}</span>
            </button>)}
            {!agent.assistants.length && <p className="px-2 py-3 text-xs leading-6 text-zinc-500">先创建助手，保存它的模型、提示词和允许工具。</p>}
            <button type="button" className={`${button} w-full`} onClick={() => void agent.refreshAssistants()}>刷新助手列表</button>
          </div>
          <div className="space-y-2 border-t border-white/10 pt-4">
            <div className="flex items-center justify-between gap-2 pb-1">
              <h3 className="text-xs font-semibold text-zinc-300">运行历史</h3>
              <button type="button" className={button} onClick={() => void agent.refreshTasks()}>刷新任务</button>
            </div>
            {agent.loading && <p className="px-2 py-3 text-center text-xs text-zinc-500">正在读取任务…</p>}
            {agent.tasks.map((item) => <button key={item.id} type="button" data-agent-task={item.id} disabled={agent.busy} aria-current={task?.id === item.id ? "true" : undefined} onClick={() => { setDeleteKind(null); agent.selectTask(item.id); }}
              className={`group block w-full rounded-xl border p-3 text-left transition-all ${task?.id === item.id ? "border-purple-400/40 bg-purple-500/15 text-zinc-100 shadow-[0_0_15px_rgba(168,85,247,0.12)] ring-1 ring-purple-400/20" : "border-white/5 bg-white/[0.02] text-zinc-400 hover:border-white/15 hover:bg-white/[0.05] hover:text-zinc-200"} disabled:opacity-40`}>
              <span className="block truncate text-xs font-medium group-hover:text-white">{item.prompt}</span>
              <span className="mt-1 block truncate text-[10px] text-zinc-500">{item.assistant.name} · {item.route.model}</span>
              <span data-agent-status className={`mt-1.5 inline-block rounded-md px-1.5 py-0.5 text-[10px] border ${getAgentStatusBadge(item.status)}`}>{statuses[item.status]}</span>
            </button>)}
          </div>
        </div>
      </aside>
      <main className="min-h-0 min-w-0 flex-1 overflow-y-auto p-5 sm:p-6"><div className="mx-auto max-w-4xl space-y-6">
        <details data-agent-editor className="rounded-2xl border border-white/10 bg-white/[0.03] p-5.5 shadow-xl backdrop-blur-md transition hover:border-purple-400/20" open={!assistant}>
          <summary className="cursor-pointer text-base font-semibold tracking-wide text-zinc-100">{assistant ? `助手配置 · ${assistant.name} · v${assistant.revision}` : "创建新助手"}</summary>
          <fieldset disabled={locked} className="mt-4.5 space-y-4">
            <label className="block space-y-1"><span className="text-xs font-medium text-zinc-300">助手名称</span><input aria-label="助手名称" value={draft.name} onChange={(event) => agent.setDraft({ name: event.target.value })} className={input} /></label>
            <ModelRouteSelect name="stardust-agent-assistant-model" route={draft.route} groups={agent.groups} className={input} onChange={(route) => agent.setDraft({ route: { ...draft.route, ...route } })} />
            {thinking("助手默认思考", draft.route, (route) => agent.setDraft({ route }))}
            <label className="block space-y-1"><span className="text-xs font-medium text-zinc-300">助手系统提示词</span><textarea aria-label="助手系统提示词" value={draft.systemPrompt} onChange={(event) => agent.setDraft({ systemPrompt: event.target.value })} rows={4} className={input} /></label>
            <div className="grid gap-3 sm:grid-cols-2">
              <label className="space-y-1"><span className="text-xs font-medium text-zinc-300">最大运行轮数</span><input aria-label="最大运行轮数" type="number" min={1} max={32} value={Number.isFinite(draft.maxIterations) ? draft.maxIterations : ""} onChange={(event) => agent.setDraft({ maxIterations: numeric(event.target.value) })} className={input} /></label>
              <label className="space-y-1"><span className="text-xs font-medium text-zinc-300">助手上下文消息数</span><input aria-label="助手上下文消息数" type="number" min={2} max={200} value={Number.isFinite(draft.maxContextMessages) ? draft.maxContextMessages : ""} onChange={(event) => agent.setDraft({ maxContextMessages: numeric(event.target.value) })} className={input} /></label>
            </div>
            <div className="space-y-2.5 rounded-2xl border border-white/5 bg-black/20 p-4"><h3 className="text-xs font-semibold text-zinc-200">允许工具</h3><p className="text-xs leading-6 text-zinc-400">默认不启用工具。保存后，运行时仍须明确选择要使用的子集。</p>
              <div className="grid gap-2 sm:grid-cols-2">
                {agent.catalog.map((tool) => <label key={tool.id} className="flex items-start gap-3 rounded-xl border border-white/5 bg-white/[0.02] p-3 transition hover:border-white/15 cursor-pointer"><input type="checkbox" aria-label={`助手允许工具 ${tool.id}`} checked={draft.tools.includes(tool.id)} onChange={(event) => agent.setDraft({ tools: event.target.checked ? [...draft.tools, tool.id] : draft.tools.filter((id) => id !== tool.id) })} className="mt-1 rounded accent-purple-500" />
                  <span><span className="block text-xs font-medium text-zinc-200">{stardustAgentToolName(tool.id, tool.name)}</span><span className="mt-1 block text-[11px] leading-5 text-zinc-500">{tool.description}</span></span>
                </label>)}
              </div>
            </div>
            <div className="space-y-3 border-t border-white/10 pt-4"><h3 className="text-xs font-semibold text-zinc-200">网页搜索连接（可选）</h3>
              <ModelRouteSelect name="stardust-agent-search-model" route={draft.searchRoute ?? { provider: "", model: "" }} groups={agent.groups} optional emptyLabel="不使用网页搜索" emptyHint="网页搜索需显式选择支持搜索的 DeepSeek 官方连接。" className={input}
                onChange={(route) => agent.setDraft({ searchRoute: route.provider && route.model ? { ...draft.searchRoute, ...route } : null })} />
              <p className="text-xs leading-6 text-zinc-400">通用兼容模型不会自动获得网页搜索能力。搜索工具需要有效的独立搜索连接，保存时会验证。</p>
            </div>
            <div className="flex flex-wrap gap-2.5 pt-2">
              <button type="button" onClick={() => void agent.saveAssistant()} className={primary}>保存助手</button>
              {assistant && <><button type="button" onClick={() => void agent.readAssistant()} className={button}>重新读取助手</button><button type="button" onClick={() => setDeleteKind("assistant")} className={`${button} border-rose-500/30 text-rose-300 hover:bg-rose-500/10`}>删除助手</button></>}
              <button type="button" onClick={() => void agent.loadOptions()} className={button}>读取 Agent 模型与工具</button>
            </div>
          </fieldset>
        </details>
        <form className="rounded-2xl border border-white/10 bg-white/[0.03] p-5.5 shadow-xl backdrop-blur-md transition hover:border-purple-400/20" onSubmit={(event) => { event.preventDefault(); void agent.start(); }}>
          <fieldset disabled={locked} className="space-y-4.5"><h3 className="flex items-center gap-2 text-base font-semibold tracking-wide text-zinc-100">
            <span className="text-purple-400">✦</span> {assistant ? `运行 · ${assistant.name}` : "新任务"}
          </h3>
            <p className="text-xs leading-6 text-zinc-400">运行使用已保存的助手提示词和允许工具。未保存的配置不会加入任务；模型和工具子集以下方选择为准。</p>
            <ModelRouteSelect name="stardust-agent-run-model" route={agent.route} groups={agent.groups} className={input} onChange={(route) => agent.setRoute({ ...agent.route, ...route })} />
            <p className="text-xs leading-6 text-zinc-400">OpenAI 兼容聊天或 Azure 连接支持工具调用；其他连接可用于无工具任务。实际模型支持与请求结果由服务商决定。</p>
            {thinking("本次运行思考", agent.route, agent.setRoute)}
            {assistant && <div className="space-y-2 rounded-2xl border border-white/5 bg-black/20 p-4"><h4 className="text-xs font-semibold text-zinc-200">本次使用工具</h4>
              <div className="flex flex-wrap gap-3">
                {agent.catalog.filter((tool) => assistant.tools.includes(tool.id)).map((tool) => <label key={tool.id} className="flex items-center gap-2 rounded-lg border border-white/10 bg-white/[0.03] px-3 py-1.5 text-xs text-zinc-300 cursor-pointer"><input type="checkbox" aria-label={`运行工具 ${tool.id}`} checked={agent.tools.includes(tool.id)} className="rounded accent-purple-500"
                  onChange={(event) => agent.setTools(event.target.checked ? [...agent.tools, tool.id] : agent.tools.filter((id) => id !== tool.id))} />{stardustAgentToolName(tool.id, tool.name)}</label>)}
              </div>
              {!assistant.tools.length && <p className="text-xs text-zinc-500">此助手未允许任何工具，本次只生成回答。</p>}
            </div>}
            {agent.parentId && <div className="flex items-center justify-between gap-2 rounded-xl border border-purple-500/20 bg-purple-950/20 p-3 text-xs text-purple-200"><span>将继续你选定的已完成任务。</span><button type="button" onClick={() => agent.setParentId(null)} className={button}>清除继续上下文</button></div>}
            <label className="block space-y-1"><span className="text-xs font-medium text-zinc-300">任务描述</span><textarea aria-label="Agent 任务描述" value={agent.prompt} onChange={(event) => agent.setPrompt(event.target.value)} rows={4} className={input} /></label>
            <div className="flex items-center justify-between gap-3 pt-1"><span className="text-xs text-zinc-400">{Array.from(agent.prompt).length} / 12000 字符</span><button type="submit" className={primary}>{agent.busy ? "正在提交…" : "运行任务"}</button></div>
          </fieldset>
        </form>
        <p role="status" aria-live="polite" className="min-h-5 text-xs leading-6 text-purple-200">{agent.message}</p>
        {task && <article data-agent-selected={task.id} className="rounded-2xl border border-purple-500/20 bg-gradient-to-b from-purple-950/20 via-black/30 to-black/50 p-5.5 shadow-2xl backdrop-blur-md">
          <div className="flex flex-wrap items-center justify-between gap-3 border-b border-white/10 pb-4">
            <span className={`inline-block rounded-md px-2.5 py-1 text-xs font-semibold border ${getAgentStatusBadge(task.status)}`}>
              <h3>{statuses[task.status]}</h3>
            </span>
            <div className="flex flex-wrap gap-2">
              <button type="button" disabled={agent.busy} onClick={() => void agent.readTask()} className={button}>读取任务状态</button>
              {isStardustAgentActive(task) && <button type="button" disabled={agent.busy} onClick={() => void agent.cancel()} className={button}>停止任务</button>}
              {!isStardustAgentActive(task) && <button type="button" disabled={locked} onClick={agent.reusePrompt} className={button}>使用此描述新建任务</button>}
              {task.status === "completed" && task.assistantId === assistant?.id && <button type="button" disabled={locked} onClick={agent.continueTask} className={button}>从此任务继续</button>}
              {!isStardustAgentActive(task) && <button type="button" disabled={agent.busy} onClick={() => setDeleteKind("task")} className={`${button} border-rose-500/30 text-rose-300 hover:bg-rose-500/10`}>删除任务记录</button>}
            </div>
          </div>
          <p className="mt-3.5 text-xs text-zinc-400">{task.assistant.name} · 助手 v{task.assistantRevision} · {task.route.model} · {task.route.provider}</p>
          <p className="mt-3 whitespace-pre-wrap break-words rounded-xl border border-white/5 bg-black/20 p-3 text-xs leading-6 text-zinc-300">{task.prompt}</p>
          {task.output && <div data-agent-answer className="mt-5 whitespace-pre-wrap break-words rounded-2xl border border-white/10 bg-black/30 p-4.5 text-sm leading-7 text-zinc-200 shadow-inner">{task.output}</div>}
          {task.error && <p className="mt-4 whitespace-pre-wrap break-words rounded-xl border border-rose-500/30 bg-rose-950/20 p-3 text-xs text-rose-200">{task.error}</p>}
          {task.status === "interrupted" && <p className="mt-3 rounded-xl border border-amber-500/30 bg-amber-950/20 p-3 text-xs leading-6 text-amber-200">上次运行被中断，已有回答和工具记录已保留，不会自动重放。</p>}
          {!!task.toolRecords.length && <div className="mt-5 space-y-3 border-t border-white/10 pt-4"><h4 className="text-xs font-semibold text-zinc-200">工具执行记录</h4>{[...task.toolRecords].sort((a, b) => a.sequence - b.sequence).map((record) => <StardustAgentReceipt key={record.callId} record={record} name={agent.catalog.find((tool) => tool.id === record.tool)?.name} />)}</div>}
        </article>}
        {deleteKind && <div role="alert" className="flex flex-wrap items-center gap-3 rounded-xl border border-rose-500/30 bg-rose-950/25 p-3.5 text-xs text-rose-200"><span>{deleteKind === "assistant" ? "删除此助手？已保存的任务历史仍会保留。" : "删除当前任务记录？"}</span>
          <button type="button" disabled={locked} onClick={() => void (deleteKind === "assistant" ? agent.deleteAssistant() : agent.deleteTask()).then((success) => { if (success) setDeleteKind(null); })} className={`${button} border-rose-500/40 bg-rose-500/20 text-rose-200`}>{deleteKind === "assistant" ? "确认删除助手" : "确认删除任务"}</button>
          <button type="button" disabled={agent.busy} onClick={() => setDeleteKind(null)} className={button}>保留</button>
        </div>}
      </div></main>
    </div>
  </section>;
}
