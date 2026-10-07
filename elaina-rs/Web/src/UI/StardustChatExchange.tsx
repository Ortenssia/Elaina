import { useContext, useMemo, useState } from "react";
import type { StardustChat } from "../Service/useStardustChat";
import { isStardustChatResponseActive, stardustChatSiblings, type StardustChatExchange as Exchange, type StardustChatResponseStatus, type StardustChatToolCall, type StardustChatToolDecision, type StardustChatToolStatus } from "../Service/stardustChatTypes";
import { StardustLanguageLabel } from "../Service/stardustLanguages";
import { stardustToolName } from "../Service/stardustTools";
import type { StardustChatDisplay } from "../Service/stardustWorkspaceTypes";
import StardustMessage from "./StardustMessage";
import { StardustCitationContext } from "./StardustCitationPreview";
import { topicExcerpts } from "../Service/stardustCitations";
import StardustContextCitations from "./StardustContextCitations";
import { Button } from "./ui/button";
import { Textarea } from "./ui/input";
import { Disclosure } from "./ui/disclosure";

/** 950, 1.2k, 18k */
const tokens = (count: number) => count < 1000 ? String(count) : count < 10_000 ? `${(count / 1000).toFixed(1)}k` : `${Math.round(count / 1000)}k`;

const statusLabels: Record<StardustChatResponseStatus, string> = {
  queued: "等待回答", running: "正在回答", completed: "已完成", failed: "回答失败", cancelled: "已停止", interrupted: "运行中断",
};

const toolStatusLabels: Record<StardustChatToolStatus, string> = {
  running: "运行中", pending_approval: "等待批准", completed: "已完成", failed: "失败", denied: "已拒绝", cancelled: "已停止", interrupted: "已中断",
};
/** Arguments are JSON text; show them indented when they parse. */
const readable = (text: string) => { try { return JSON.stringify(JSON.parse(text), null, 2); } catch { return text; } };

/** The calls an answer made, collapsed: name and status, then arguments and result. */
function ToolCalls({ calls, deciding, onDecide, name }: { calls: StardustChatToolCall[]; deciding: string[]; onDecide: (toolId: string, decision: StardustChatToolDecision) => void; name: (id: string) => string }) {
  return <div data-stardust-tool-calls className="mb-3 space-y-1.5">
    {calls.map((call) => <div key={call.id} className="space-y-1.5"><Disclosure data-stardust-tool-call={call.id} data-tool-status={call.status} className="p-2.5 text-xs"
      summary={<><span className="text-violet-200">{name(call.name)}</span> · <span className={call.status === "failed" || call.status === "denied" ? "text-rose-300" : call.status === "completed" ? "text-ink-muted" : "text-gold"}>{toolStatusLabels[call.status]}</span></>}>
      <p className="mt-2 text-[10px] text-ink-subtle">参数</p>
      <pre className="mt-1 max-h-48 overflow-auto whitespace-pre-wrap break-all font-mono text-[11px] text-ink-muted">{readable(call.arguments)}</pre>
      {(call.error || call.result) && <>
        <p className="mt-2 text-[10px] text-ink-subtle">{call.error ? "错误" : "结果"}</p>
        <pre className={`mt-1 max-h-64 overflow-auto whitespace-pre-wrap break-all font-mono text-[11px] ${call.error ? "text-rose-300" : "text-ink-muted"}`}>{call.error ?? call.result}</pre>
      </>}
    </Disclosure>
    {call.status === "pending_approval" && <div role="group" aria-label={`审批 ${name(call.name)}`} data-stardust-tool-approval={call.id} className="flex flex-wrap items-center gap-2 pl-1 text-xs text-gold">
      <span>这个工具需要你的批准</span>
      <Button size="sm" variant="accent" disabled={deciding.includes(call.id)} onClick={() => onDecide(call.id, "once")}>允许一次</Button>
      <Button size="sm" disabled={deciding.includes(call.id)} onClick={() => onDecide(call.id, "always")}>总是允许</Button>
      <Button size="sm" variant="ghost" disabled={deciding.includes(call.id)} onClick={() => onDecide(call.id, "deny")}>拒绝</Button>
    </div>}</div>)}
  </div>;
}

/** "‹ 2/3 ›" over the versions of one step; hidden when there is only one. */
function Versions({ label, index, count, disabled, onMove }: { label: string; index: number; count: number; disabled: boolean; onMove: (offset: -1 | 1) => void }) {
  if (count < 2) return null;
  const arrow = "rounded-control px-1.5 py-0.5 text-ink-muted transition hover:bg-white/10 hover:text-ink disabled:cursor-not-allowed disabled:opacity-30";
  return <span role="group" aria-label={label} data-stardust-versions={label} className="inline-flex items-center gap-0.5 text-[11px] tabular-nums text-ink-subtle">
    <button type="button" aria-label={`上一个${label}`} disabled={disabled || index <= 0} onClick={() => onMove(-1)} className={arrow}>‹</button>
    <span data-stardust-version={`${index + 1}/${count}`}>{index + 1}/{count}</span>
    <button type="button" aria-label={`下一个${label}`} disabled={disabled || index >= count - 1} onClick={() => onMove(1)} className={arrow}>›</button>
  </span>;
}

/** An inline "delete this and what follows?" question. */
function ConfirmDelete({ text, disabled, onConfirm, onCancel }: { text: string; disabled: boolean; onConfirm: () => void; onCancel: () => void }) {
  return <div role="alert" className="flex flex-wrap items-center gap-2 rounded-control border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-rose-200">
    <span>{text}</span>
    <Button size="sm" variant="danger" disabled={disabled} onClick={onConfirm}>确认删除</Button>
    <Button size="sm" variant="ghost" onClick={onCancel}>保留</Button>
  </div>;
}

/**
 * One step of the active path: the input with its versions, then its answers.
 * Until one answer is chosen they are compared side by side; afterwards the
 * chosen one is shown with its sibling answers behind a switcher.
 */
export default function StardustChatExchange({ chat, exchange, display, busy }: { chat: StardustChat; exchange: Exchange; display: StardustChatDisplay; busy: boolean }) {
  const topic = chat.topic!;
  // Excerpts the answers may cite open in the right panel.
  const openCitation = useContext(StardustCitationContext);
  const known = useMemo(() => topicExcerpts(topic.exchanges), [topic.exchanges]);
  const citations = useMemo(() => openCitation && known.size ? { known, open: openCitation } : undefined, [openCitation, known]);
  /** Catalog names, so hub, plugin and MCP calls read like their settings. */
  const toolName = (id: string) => stardustToolName(id, chat.toolCatalog.find((tool) => tool.id === (id.startsWith("capability.") ? id : `capability.${id}`))?.name ?? id.replace(/^capability\./, ""));
  const siblings = stardustChatSiblings(topic, exchange);
  const version = siblings.findIndex((candidate) => candidate.id === exchange.id);
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(exchange.input);
  const [confirming, setConfirming] = useState<string | null>(null);
  const locked = busy || chat.activeResponses.length > 0;
  const chosen = exchange.responses.find((response) => response.id === exchange.selectedResponseId);
  const answers = chosen ? [chosen] : exchange.responses;
  const remove = (id: string) => void chat.deleteMessage(id).then((ok) => { if (ok) setConfirming(null); });

  return <article data-stardust-exchange-id={exchange.id} className="space-y-4">
    <div className="flex flex-col items-end gap-1.5">
      {editing ? <form className="w-full max-w-[90%] space-y-2" onSubmit={(event) => { event.preventDefault(); void chat.edit(exchange.id, draft).then((ok) => { if (ok) setEditing(false); }); }}>
        <Textarea aria-label="修改输入" rows={3} className="resize-y" value={draft} onChange={(event) => setDraft(event.target.value)} />
        <div className="flex justify-end gap-2">
          <Button size="sm" variant="ghost" onClick={() => setEditing(false)}>取消</Button>
          <Button size="sm" type="submit" variant="primary" disabled={locked || !draft.trim()}>发送修改</Button>
        </div>
      </form> : <div className="max-w-[90%] rounded-2xl rounded-tr-sm border border-violet-300/15 bg-gradient-to-br from-violet-950/40 to-[#180f2b]/70 px-4.5 py-3.5 text-sm leading-7 text-zinc-100 shadow-md">
        {exchange.languages && <div className="mb-2 text-[10px] font-semibold text-amber-200/70">{StardustLanguageLabel(exchange.languages.sourceLanguage)} → {StardustLanguageLabel(exchange.languages.targetLanguage)}</div>}
        <StardustMessage text={exchange.input} display={display} />
      </div>}
      {!editing && <div className="flex items-center gap-1">
        <Versions label="输入版本" index={version} count={siblings.length} disabled={busy} onMove={(offset) => void chat.selectBranch(siblings[version + offset].id)} />
        <Button size="sm" variant="ghost" disabled={locked} onClick={() => { setDraft(exchange.input); setEditing(true); }}>编辑</Button>
        <Button size="sm" variant="ghost" disabled={locked} onClick={() => setConfirming(exchange.id)}>删除</Button>
      </div>}
      {confirming === exchange.id && <ConfirmDelete text="删除这条输入和它之后的全部回答？" disabled={locked} onConfirm={() => remove(exchange.id)} onCancel={() => setConfirming(null)} />}
    </div>
    <StardustContextCitations snapshot={exchange.contextSnapshot} />
    <div className={`grid gap-4 ${answers.length > 1 ? "lg:grid-cols-2" : ""}`}>
      {answers.map((response) => {
        const active = isStardustChatResponseActive(response);
        const stopping = chat.cancelling.some((key) => key === `${topic.id}/${exchange.id}/all` || key === `${topic.id}/${exchange.id}/${response.id}`);
        const index = exchange.responses.indexOf(response);
        return <section key={response.id} data-stardust-response-id={response.id} data-response-status={response.status}
          className={`min-w-0 rounded-2xl border p-4.5 shadow-sm transition-all ${chosen ? "border-violet-400/40 bg-gradient-to-br from-violet-950/35 to-violet-900/20 shadow-[0_0_16px_rgba(168,85,247,0.15)]" : "border-violet-300/15 bg-white/[0.02] hover:border-violet-300/25"}`}>
          <div className="mb-3 flex flex-wrap items-center justify-between gap-2 text-[10px]">
            <span className="break-all font-medium text-violet-200">{response.route.model} <span className="text-zinc-500">· {response.route.provider}</span></span>
            <span className="flex items-center gap-2">
              {chosen && <Versions label="回答版本" index={index} count={exchange.responses.length} disabled={busy}
                onMove={(offset) => void chat.selectResponse(exchange.id, exchange.responses[index + offset].id)} />}
              {response.usage && <span data-stardust-usage className="tabular-nums text-ink-subtle"
                title={`输入 ${response.usage.inputTokens.toLocaleString()} tokens · 输出 ${response.usage.outputTokens.toLocaleString()} tokens · 共 ${response.usage.totalTokens.toLocaleString()}`}>
                ↑{tokens(response.usage.inputTokens)} ↓{tokens(response.usage.outputTokens)}
              </span>}
              <span className={active ? "animate-pulse font-semibold text-violet-300" : response.status === "failed" ? "text-rose-300" : "text-zinc-400"}>{statusLabels[response.status]}</span>
            </span>
          </div>
          {response.toolCalls?.length ? <ToolCalls calls={response.toolCalls} deciding={chat.deciding} name={toolName} onDecide={(toolId, decision) => void chat.decideTool(response.id, toolId, decision)} /> : null}
          <StardustMessage text={response.text || (active ? "…" : "暂无文本")} display={display} citations={citations} />
          {response.error && <p role="alert" className="mt-3 whitespace-pre-wrap break-words text-xs leading-6 text-rose-300">{response.error}</p>}
          {response.status === "interrupted" && <p className="mt-3 text-xs leading-6 text-zinc-500">上次运行已中断，已保留生成的文本。可以重新生成这个回答。</p>}
          <div className="mt-4 flex flex-wrap gap-2">
            {active && <Button size="sm" disabled={stopping} onClick={() => void chat.cancel(exchange.id, response.id)}>{stopping ? "正在停止…" : "停止此回答"}</Button>}
            {!chosen && response.status === "completed" && <Button size="sm" variant="accent" disabled={locked} onClick={() => void chat.selectResponse(exchange.id, response.id)}>选择此回答</Button>}
            {!active && <Button size="sm" variant="ghost" disabled={locked} onClick={() => void chat.regenerate(exchange.id, response.route)}>重新生成</Button>}
            {!active && <Button size="sm" variant="ghost" disabled={locked} onClick={() => setConfirming(response.id)}>删除回答</Button>}
          </div>
          {confirming === response.id && <div className="mt-3"><ConfirmDelete text="删除这个回答和它之后的全部内容？" disabled={locked} onConfirm={() => remove(response.id)} onCancel={() => setConfirming(null)} /></div>}
        </section>;
      })}
    </div>
  </article>;
}
