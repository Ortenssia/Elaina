import { useState } from "react";
import { useStardustAgent } from "../Service/useStardustAgent";
import { isStardustAgentActive, type StardustAgentModelRoute, type StardustAgentTaskStatus } from "../Service/stardustAgentTypes";
import { ModelRouteSelect } from "./Settings/ModelRouteSelect";
import StardustAgentReceipt, { stardustAgentToolName } from "./StardustAgentReceipt";

const input = "w-full min-w-0 rounded-lg border border-white/10 bg-black/30 px-3 py-2 text-sm text-zinc-100 outline-none focus:border-violet-300/50 disabled:opacity-40";
const button = "rounded-lg border border-white/10 px-3 py-2 text-xs text-zinc-200 hover:bg-white/10 disabled:cursor-not-allowed disabled:opacity-40";
const primary = `${button} border-violet-400/25 bg-violet-600/70 text-white hover:bg-violet-500/70`;
const statuses: Record<StardustAgentTaskStatus, string> = { queued: "已排队", running: "正在运行", completed: "已完成", failed: "运行失败", cancelled: "已取消", interrupted: "运行已中断", needs_input: "需要补充输入", pending_approval: "等待授权", unknown_outcome: "结果未确认", budget_exhausted: "已达到运行上限" };
const numeric = (value: string) => value === "" ? NaN : Number(value);

export default function StardustAgentWorkspace({ onBusyChange }: { onBusyChange?: (busy: boolean) => void }) {
  const agent = useStardustAgent(onBusyChange);
  const [deleteKind, setDeleteKind] = useState<"assistant" | "task" | null>(null);
  const { assistant, draft, selectedTask: task } = agent;
  const locked = agent.busy || agent.assistantLoading;
  const thinking = (label: string, route: StardustAgentModelRoute, change: (route: StardustAgentModelRoute) => void) => <label className="block space-y-1"><span className="text-xs">{label}</span>
    <select aria-label={label} value={route.thinkingMode ?? ""} onChange={(event) => change({ ...route, thinkingMode: event.target.value || null })} className={input}>
      <option value="">服务商默认</option><option value="enabled">开启</option><option value="disabled">关闭</option>
    </select>
  </label>;
  return <section data-stardust-agent className="flex h-full min-h-0 flex-col overflow-hidden text-sm text-zinc-300">
    <div className="flex min-h-0 flex-1 flex-col lg:flex-row">
      <aside className="flex max-h-60 shrink-0 flex-col border-b border-white/10 bg-white/[0.015] lg:max-h-none lg:w-64 lg:border-b-0 lg:border-r">
        <div className="flex items-center justify-between gap-2 p-4"><h2 className="font-medium text-zinc-100">Stardust 助手</h2><button type="button" disabled={agent.busy} onClick={agent.newAssistant} className={button}>新助手</button></div>
        <div className="min-h-0 flex-1 space-y-4 overflow-y-auto px-3 pb-3">
          <div className="space-y-2">
            {agent.assistants.map((item) => <button key={item.id} type="button" data-agent-assistant={item.id} disabled={agent.busy} aria-current={item.id === assistant?.id ? "true" : undefined}
              onClick={() => { setDeleteKind(null); void agent.readAssistant(item.id); }} className={`block w-full rounded-lg border p-3 text-left ${item.id === assistant?.id ? "border-violet-300/25 bg-violet-500/10" : "border-white/5 hover:bg-white/5"} disabled:opacity-40`}>
              <span className="block truncate text-xs text-zinc-200">{item.name}</span><span className="mt-1 block truncate text-[10px] text-zinc-500">{item.route.model} · {item.route.provider} · v{item.revision}</span>
            </button>)}
            {!agent.assistants.length && <p className="px-2 text-xs leading-6 text-zinc-500">先创建助手，保存它的模型、提示词和允许工具。</p>}
            <button type="button" className={button} onClick={() => void agent.refreshAssistants()}>刷新助手列表</button>
          </div>
          <div className="space-y-2 border-t border-white/10 pt-4"><div className="flex items-center justify-between gap-2"><h3 className="text-xs text-zinc-300">运行历史</h3><button type="button" className={button} onClick={() => void agent.refreshTasks()}>刷新任务</button></div>
            {agent.loading && <p className="px-2 text-xs text-zinc-500">正在读取任务…</p>}
            {agent.tasks.map((item) => <button key={item.id} type="button" data-agent-task={item.id} disabled={agent.busy} aria-current={task?.id === item.id ? "true" : undefined} onClick={() => { setDeleteKind(null); agent.selectTask(item.id); }}
              className={`block w-full rounded-lg border p-3 text-left ${task?.id === item.id ? "border-violet-300/25 bg-violet-500/10" : "border-white/5 hover:bg-white/5"} disabled:opacity-40`}>
              <span className="block truncate text-xs text-zinc-200">{item.prompt}</span><span className="mt-1 block truncate text-[10px] text-zinc-500">{item.assistant.name} · {item.route.model}</span><span data-agent-status className="mt-1 block text-[10px] text-violet-300">{statuses[item.status]}</span>
            </button>)}
          </div>
        </div>
      </aside>
      <main className="min-h-0 min-w-0 flex-1 overflow-y-auto p-5"><div className="mx-auto max-w-4xl space-y-5">
        <details data-agent-editor className="rounded-xl border border-white/10 bg-white/[0.025] p-4" open={!assistant}>
          <summary className="cursor-pointer font-medium text-zinc-100">{assistant ? `助手配置 · ${assistant.name} · v${assistant.revision}` : "创建新助手"}</summary>
          <fieldset disabled={locked} className="mt-4 space-y-4">
            <label className="block space-y-1"><span className="text-xs">助手名称</span><input aria-label="助手名称" value={draft.name} onChange={(event) => agent.setDraft({ name: event.target.value })} className={input} /></label>
            <ModelRouteSelect name="stardust-agent-assistant-model" route={draft.route} groups={agent.groups} className={input} onChange={(route) => agent.setDraft({ route: { ...draft.route, ...route } })} />
            {thinking("助手默认思考", draft.route, (route) => agent.setDraft({ route }))}
            <label className="block space-y-1"><span className="text-xs">助手系统提示词</span><textarea aria-label="助手系统提示词" value={draft.systemPrompt} onChange={(event) => agent.setDraft({ systemPrompt: event.target.value })} rows={4} className={input} /></label>
            <div className="grid gap-3 sm:grid-cols-2">
              <label className="space-y-1"><span className="text-xs">最大运行轮数</span><input aria-label="最大运行轮数" type="number" min={1} max={32} value={Number.isFinite(draft.maxIterations) ? draft.maxIterations : ""} onChange={(event) => agent.setDraft({ maxIterations: numeric(event.target.value) })} className={input} /></label>
              <label className="space-y-1"><span className="text-xs">助手上下文消息数</span><input aria-label="助手上下文消息数" type="number" min={2} max={200} value={Number.isFinite(draft.maxContextMessages) ? draft.maxContextMessages : ""} onChange={(event) => agent.setDraft({ maxContextMessages: numeric(event.target.value) })} className={input} /></label>
            </div>
            <div className="space-y-2"><h3 className="text-xs font-medium text-zinc-200">允许工具</h3><p className="text-xs leading-6 text-zinc-500">默认不启用工具。保存后，运行时仍须明确选择要使用的子集。</p>
              {agent.catalog.map((tool) => <label key={tool.id} className="flex items-start gap-3 rounded-lg border border-white/5 p-3"><input type="checkbox" aria-label={`助手允许工具 ${tool.id}`} checked={draft.tools.includes(tool.id)} onChange={(event) => agent.setDraft({ tools: event.target.checked ? [...draft.tools, tool.id] : draft.tools.filter((id) => id !== tool.id) })} className="mt-1" />
                <span><span className="block text-xs text-zinc-200">{stardustAgentToolName(tool.id, tool.name)}</span><span className="mt-1 block text-xs leading-6 text-zinc-500">{tool.description}</span></span>
              </label>)}
            </div>
            <div className="space-y-3 border-t border-white/10 pt-4"><h3 className="text-xs font-medium text-zinc-200">网页搜索连接（可选）</h3>
              <ModelRouteSelect name="stardust-agent-search-model" route={draft.searchRoute ?? { provider: "", model: "" }} groups={agent.groups} optional emptyLabel="不使用网页搜索" emptyHint="网页搜索需显式选择支持搜索的 DeepSeek 官方连接。" className={input}
                onChange={(route) => agent.setDraft({ searchRoute: route.provider && route.model ? { ...draft.searchRoute, ...route } : null })} />
              <p className="text-xs leading-6 text-zinc-500">通用兼容模型不会自动获得网页搜索能力。搜索工具需要有效的独立搜索连接，保存时会验证。</p>
            </div>
            <div className="flex flex-wrap gap-2"><button type="button" onClick={() => void agent.saveAssistant()} className={primary}>保存助手</button>
              {assistant && <><button type="button" onClick={() => void agent.readAssistant()} className={button}>重新读取助手</button><button type="button" onClick={() => setDeleteKind("assistant")} className={`${button} text-rose-300`}>删除助手</button></>}
              <button type="button" onClick={() => void agent.loadOptions()} className={button}>读取 Agent 模型与工具</button>
            </div>
          </fieldset>
        </details>
        <form className="rounded-xl border border-white/10 bg-white/[0.025] p-4" onSubmit={(event) => { event.preventDefault(); void agent.start(); }}>
          <fieldset disabled={locked} className="space-y-4"><h3 className="font-medium text-zinc-100">{assistant ? `运行 · ${assistant.name}` : "新任务"}</h3>
            <p className="text-xs leading-6 text-zinc-500">运行使用已保存的助手提示词和允许工具。未保存的配置不会加入任务；模型和工具子集以下方选择为准。</p>
            <ModelRouteSelect name="stardust-agent-run-model" route={agent.route} groups={agent.groups} className={input} onChange={(route) => agent.setRoute({ ...agent.route, ...route })} />
            <p className="text-xs leading-6 text-zinc-500">OpenAI 兼容聊天或 Azure 连接支持工具调用；其他连接可用于无工具任务。实际模型支持与请求结果由服务商决定。</p>
            {thinking("本次运行思考", agent.route, agent.setRoute)}
            {assistant && <div className="space-y-2"><h4 className="text-xs font-medium text-zinc-200">本次使用工具</h4>
              {agent.catalog.filter((tool) => assistant.tools.includes(tool.id)).map((tool) => <label key={tool.id} className="flex items-center gap-2 text-xs"><input type="checkbox" aria-label={`运行工具 ${tool.id}`} checked={agent.tools.includes(tool.id)}
                onChange={(event) => agent.setTools(event.target.checked ? [...agent.tools, tool.id] : agent.tools.filter((id) => id !== tool.id))} />{stardustAgentToolName(tool.id, tool.name)}</label>)}
              {!assistant.tools.length && <p className="text-xs text-zinc-500">此助手未允许任何工具，本次只生成回答。</p>}
            </div>}
            {agent.parentId && <div className="flex items-center justify-between gap-2 rounded-lg bg-violet-500/10 p-3 text-xs"><span>将继续你选定的已完成任务。</span><button type="button" onClick={() => agent.setParentId(null)} className={button}>清除继续上下文</button></div>}
            <label className="block space-y-1"><span className="text-xs">任务描述</span><textarea aria-label="Agent 任务描述" value={agent.prompt} onChange={(event) => agent.setPrompt(event.target.value)} rows={4} className={input} /></label>
            <div className="flex items-center justify-between gap-3"><span className="text-xs text-zinc-500">{Array.from(agent.prompt).length} / 12000 字符</span><button type="submit" className={primary}>{agent.busy ? "正在提交…" : "运行任务"}</button></div>
          </fieldset>
        </form>
        <p role="status" aria-live="polite" className="min-h-5 text-xs leading-6 text-violet-200">{agent.message}</p>
        {task && <article data-agent-selected={task.id} className="rounded-xl border border-white/10 bg-black/10 p-4">
          <div className="flex flex-wrap items-center justify-between gap-3"><h3 className="font-medium text-zinc-100">{statuses[task.status]}</h3><div className="flex flex-wrap gap-2">
            <button type="button" disabled={agent.busy} onClick={() => void agent.readTask()} className={button}>读取任务状态</button>
            {isStardustAgentActive(task) && <button type="button" disabled={agent.busy} onClick={() => void agent.cancel()} className={button}>停止任务</button>}
            {!isStardustAgentActive(task) && <button type="button" disabled={locked} onClick={agent.reusePrompt} className={button}>使用此描述新建任务</button>}
            {task.status === "completed" && task.assistantId === assistant?.id && <button type="button" disabled={locked} onClick={agent.continueTask} className={button}>从此任务继续</button>}
            {!isStardustAgentActive(task) && <button type="button" disabled={agent.busy} onClick={() => setDeleteKind("task")} className={`${button} text-rose-300`}>删除任务记录</button>}
          </div></div>
          <p className="mt-3 text-xs text-zinc-500">{task.assistant.name} · 助手 v{task.assistantRevision} · {task.route.model} · {task.route.provider}</p>
          <p className="mt-3 whitespace-pre-wrap break-words text-xs leading-6 text-zinc-400">{task.prompt}</p>
          {task.output && <div data-agent-answer className="mt-5 whitespace-pre-wrap break-words border-t border-white/10 pt-4 text-sm leading-7 text-zinc-200">{task.output}</div>}
          {task.error && <p className="mt-4 whitespace-pre-wrap break-words text-xs text-rose-300">{task.error}</p>}
          {task.status === "interrupted" && <p className="mt-3 text-xs leading-6 text-amber-200">上次运行被中断，已有回答和工具记录已保留，不会自动重放。</p>}
          {!!task.toolRecords.length && <div className="mt-5 space-y-3 border-t border-white/10 pt-4"><h4 className="text-xs font-medium text-zinc-200">工具执行记录</h4>{[...task.toolRecords].sort((a, b) => a.sequence - b.sequence).map((record) => <StardustAgentReceipt key={record.callId} record={record} name={agent.catalog.find((tool) => tool.id === record.tool)?.name} />)}</div>}
        </article>}
        {deleteKind && <div role="alert" className="flex flex-wrap items-center gap-3 rounded-lg border border-rose-300/15 p-4 text-xs"><span>{deleteKind === "assistant" ? "删除此助手？已保存的任务历史仍会保留。" : "删除当前任务记录？"}</span>
          <button type="button" disabled={locked} onClick={() => void (deleteKind === "assistant" ? agent.deleteAssistant() : agent.deleteTask()).then((success) => { if (success) setDeleteKind(null); })} className={`${button} text-rose-300`}>{deleteKind === "assistant" ? "确认删除助手" : "确认删除任务"}</button>
          <button type="button" disabled={agent.busy} onClick={() => setDeleteKind(null)} className={button}>保留</button>
        </div>}
      </div></main>
    </div>
  </section>;
}
