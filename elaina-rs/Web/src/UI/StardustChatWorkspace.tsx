import { useCallback, useEffect, useRef, useState } from "react";
import { useStardustChat } from "../Service/useStardustChat";
import { isStardustChatResponseActive, type StardustChatPurpose, type StardustChatResponseStatus } from "../Service/stardustChatTypes";
import { STARDUST_LANGUAGES, StardustLanguageLabel } from "../Service/stardustLanguages";
import StardustModelSetPicker from "./StardustModelSetPicker";
import StardustChatSources from "./StardustChatSources";
import StardustContextCitations from "./StardustContextCitations";
import { useStardustChatWorkspaces } from "../Service/useStardustChatWorkspaces";
import { commandBus } from "../Service/commandBus";
import { DEFAULT_STARDUST_CHAT_DISPLAY, type StardustChatExportFormat } from "../Service/stardustWorkspaceTypes";
import StardustChatWorkspaceSettings from "./StardustChatWorkspaceSettings";
import StardustMessage from "./StardustMessage";

const button = "rounded-lg border border-white/10 px-3 py-2 text-xs text-zinc-300 hover:bg-white/10 disabled:cursor-not-allowed disabled:opacity-40";
const inputClass = "w-full min-w-0 rounded-lg border border-white/10 bg-black/25 px-3 py-2 text-sm text-zinc-200 outline-none focus:border-violet-300/50";
const statusLabels: Record<StardustChatResponseStatus, string> = {
  queued: "等待回答", running: "正在回答", completed: "已完成", failed: "回答失败", cancelled: "已停止", interrupted: "运行中断",
};

export default function StardustChatWorkspace({ purpose, onBusyChange }: { purpose: StardustChatPurpose; onBusyChange?: (busy: boolean) => void }) {
  const busyReasons = useRef(new Set<string>()), callback = useRef(onBusyChange);
  const mounted = useRef(true), generation = useRef(0);
  const [guardBusy, setGuardBusy] = useState(false);
  callback.current = onBusyChange;
  const markBusy = useCallback((reason: string, value: boolean) => { if (!mounted.current) return; if (value) busyReasons.current.add(reason); else busyReasons.current.delete(reason); const active = busyReasons.current.size > 0; setGuardBusy(active); callback.current?.(active); }, []);
  useEffect(() => { mounted.current = true; ++generation.current; return () => { mounted.current = false; ++generation.current; callback.current?.(false); }; }, []);
  const preferencesBusy = useCallback((value: boolean) => markBusy("preferences", value), [markBusy]);
  const requestBusy = useCallback((value: boolean) => markBusy("request", value), [markBusy]);
  const pickerBusy = useCallback((value: boolean) => markBusy("picker", value), [markBusy]);
  const spaces = useStardustChatWorkspaces(preferencesBusy);
  const chat = useStardustChat(purpose, spaces.catalog, requestBusy);
  const display = spaces.selected?.display ?? DEFAULT_STARDUST_CHAT_DISPLAY;
  const [exportFormat, setExportFormat] = useState<StardustChatExportFormat>("markdown");
  const [exportBusy, setExportBusy] = useState(false), [exportMessage, setExportMessage] = useState("");
  const exportLock = useRef(false);
  const busy = chat.mutationBusy || spaces.busy || exportBusy || guardBusy;
  const exportThread = async () => {
    if (busyReasons.current.size || exportLock.current || !chat.thread) return;
    exportLock.current = true; setExportBusy(true); markBusy("export", true); setExportMessage("");
    const life = generation.current;
    try {
      const result = await commandBus.exportStardustChatThread(chat.thread.id, exportFormat, chat.thread.revision);
      if (!mounted.current || life !== generation.current) return;
      setExportMessage(result.status === "cancelled" ? "已取消导出。" : result.status === "downloaded" ? `已发起浏览器下载：${result.filename}` : `已保存：${result.path}`);
    } catch (error) { if (mounted.current && life === generation.current) setExportMessage(`导出失败：${String(error)}`); }
    finally { if (mounted.current && life === generation.current) { exportLock.current = false; setExportBusy(false); markBusy("export", false); } }
  };
  const translation = purpose === "translation";
  const [renaming, setRenaming] = useState(false);
  const [titleDraft, setTitleDraft] = useState("");
  const [confirmDelete, setConfirmDelete] = useState(false);
  const timeline = useRef<HTMLDivElement | null>(null);
  useEffect(() => { setRenaming(false); setConfirmDelete(false); }, [chat.thread?.id]);
  useEffect(() => { setExportMessage(""); }, [chat.thread?.id]);
  useEffect(() => { if (!renaming) setTitleDraft(chat.thread?.title ?? ""); }, [chat.thread?.title, renaming]);
  useEffect(() => {
    const pane = timeline.current;
    if (pane && pane.scrollHeight - pane.scrollTop - pane.clientHeight < 160) pane.scrollTop = pane.scrollHeight;
  }, [chat.thread?.revision]);

  const language = (source: boolean) => {
    const value = source ? chat.sourceLanguage : chat.targetLanguage;
    return <label className="min-w-0 space-y-1"><span className="text-[10px] text-zinc-500">{source ? "源语言" : "目标语言"}</span>
      <select aria-label={source ? "源语言" : "目标语言"} value={value} disabled={busy || !spaces.catalog} onChange={(event) => source ? chat.setSourceLanguage(event.target.value) : chat.setTargetLanguage(event.target.value)} className={inputClass}>
        {source && <option value="auto">自动识别</option>}
        {value && value !== "auto" && !STARDUST_LANGUAGES.some(([code]) => code === value) && <option value={value}>{value}</option>}
        {STARDUST_LANGUAGES.map(([code, name]) => <option key={code} value={code}>{name}</option>)}
      </select>
    </label>;
  };

  return <div data-stardust-chat-workspace={purpose} className="flex h-full min-h-0 min-w-0 font-sans">
    <aside aria-label={translation ? "翻译记录" : "聊天记录"} className="flex w-48 shrink-0 flex-col border-r border-white/10 bg-black/15 p-3 xl:w-56">
      <label className="mb-3 space-y-1 text-xs text-zinc-400">聊天区<select aria-label="聊天区" value={spaces.catalog?.selectedId ?? ""} disabled={busy || !spaces.catalog} onChange={(event) => { if (!busyReasons.current.size) void spaces.select(event.target.value); }} className={inputClass}>{!spaces.catalog && <option value="">正在读取…</option>}{spaces.catalog?.workspaces.map((space) => <option key={space.id} value={space.id}>{space.name}</option>)}</select></label>
      <button type="button" disabled={busy || !spaces.catalog} onClick={() => void chat.create()} className={`${button} bg-violet-500/10 text-violet-100`}>{translation ? "新翻译" : "新对话"}</button>
      <div className="mt-3 min-h-0 flex-1 space-y-1 overflow-y-auto">
        {chat.threads.map((thread) => <button type="button" key={thread.id} data-stardust-thread-id={thread.id}
          disabled={busy || !spaces.catalog} aria-current={chat.thread?.id === thread.id ? "page" : undefined} onClick={() => chat.selectThread(thread.id)}
          className={`block w-full rounded-lg px-3 py-3 text-left text-xs transition-colors ${chat.thread?.id === thread.id ? "bg-white/10 text-zinc-100" : "text-zinc-500 hover:bg-white/5 hover:text-zinc-300"}`}>
          <span className="block truncate">{thread.title}</span>
          <span className="mt-1 block text-[10px] text-zinc-600">{thread.exchangeCount} 条记录{thread.activeResponses > 0 ? ` · ${thread.activeResponses} 个回答进行中` : ""}</span>
        </button>)}
        {!chat.loading && chat.threads.length === 0 && <p className="px-3 py-5 text-xs leading-6 text-zinc-600">{translation ? "译文会与原文一起保存。" : "新建对话后，消息和各模型回答会在这里保存。"}</p>}
      </div>
      <button type="button" disabled={busy} onClick={() => { chat.reload(); void spaces.reread(); }} className={`${button} mt-3`}>重新读取</button>
    </aside>

    <main className="flex min-h-0 min-w-0 flex-1 flex-col">
      <div className="max-h-[45%] shrink-0 overflow-y-auto border-b border-white/10 px-5 py-3">
        {spaces.selected && <StardustChatWorkspaceSettings workspace={spaces.selected} groups={chat.groups} busy={busy} onSave={spaces.update} onCreate={spaces.create} onRemove={spaces.remove} onBusyChange={pickerBusy} />}
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="min-w-0 flex-1">
            {renaming ? <form className="flex min-w-0 gap-2" onSubmit={(event) => { event.preventDefault(); void chat.rename(titleDraft).then((ok) => { if (ok) setRenaming(false); }); }}>
              <input aria-label="会话名称" value={titleDraft} maxLength={120} onChange={(event) => setTitleDraft(event.target.value)} className={inputClass} />
              <button type="submit" disabled={busy || !titleDraft.trim()} className={`${button} shrink-0`}>保存名称</button>
              <button type="button" disabled={busy || !spaces.catalog} onClick={() => setRenaming(false)} className={button}>取消</button>
            </form> : <h2 className="truncate text-sm font-semibold text-zinc-100">{chat.thread?.title ?? (translation ? "翻译" : spaces.selected?.name ?? "聊天")}</h2>}
          </div>
          {chat.thread && !renaming && <div className="flex shrink-0 gap-2">
            <select aria-label="对话导出格式" value={exportFormat} disabled={busy} onChange={(event) => setExportFormat(event.target.value as StardustChatExportFormat)} className="rounded-lg border border-white/10 bg-[#130e1c] px-2 text-xs"><option value="markdown">Markdown</option><option value="json">JSON</option><option value="html">HTML</option></select>
            <button type="button" disabled={busy || chat.activeResponses.length > 0} onClick={() => void exportThread()} className={button}>{exportBusy ? "正在导出…" : "导出对话"}</button>
            <button type="button" disabled={busy || !spaces.catalog} onClick={() => setRenaming(true)} className={button}>重命名</button>
            <button type="button" disabled={busy || chat.activeResponses.length > 0} title={chat.activeResponses.length ? "请先停止当前回答" : undefined} onClick={() => setConfirmDelete(true)} className={button}>删除会话</button>
          </div>}
        </div>
        {confirmDelete && <div role="alert" className="mt-3 flex flex-wrap items-center gap-3 rounded-lg border border-rose-400/25 bg-rose-950/20 px-3 py-2 text-xs text-rose-200">
          <span>删除这个会话及其所有记录？</span>
          <button type="button" disabled={busy || chat.activeResponses.length > 0} onClick={() => void chat.remove().then((ok) => { if (ok) setConfirmDelete(false); })} className={button}>确认删除</button>
          <button type="button" disabled={busy || !spaces.catalog} onClick={() => setConfirmDelete(false)} className={button}>保留</button>
        </div>}
        {chat.thread && <details className="mt-3" data-stardust-request-options>
          <summary className="cursor-pointer text-xs text-zinc-500">{translation ? "翻译模型与语言" : "下一次回答使用的模型"} · {chat.models.length} 个模型</summary>
          <div className="mt-3 space-y-3">
            <StardustModelSetPicker name={`stardust-${purpose}-model`} models={chat.models} groups={chat.groups} disabled={busy || !spaces.catalog} onChange={chat.setModels} />
            {translation && <div className="grid gap-3 sm:grid-cols-2">{language(true)}{language(false)}</div>}
            {!translation && chat.thread.settings.systemPrompt && <p className="text-[10px] leading-5 text-zinc-500">此会话使用创建时保存的聊天系统提示词。新会话的默认值在聊天区设置中调整。</p>}
          </div>
        </details>}
        {chat.thread && <StardustChatSources sources={chat.sources} disabled={busy || !spaces.catalog} query={chat.input} />}
      </div>

      <div ref={timeline} className="min-h-0 flex-1 overflow-y-auto px-5 py-5" aria-live="polite">
        {chat.loading && <p role="status" className="py-12 text-center text-xs text-zinc-500">正在读取记录…</p>}
        {!chat.loading && !chat.thread && <div className="mx-auto mt-16 max-w-md text-center">
          <div className="text-3xl text-violet-300/70">{translation ? "文" : "✦"}</div>
          <h3 className="mt-5 text-lg font-medium text-zinc-200">{translation ? "保存原文与每个模型的译文" : "开始一段新的对话"}</h3>
          <p className="mt-3 text-xs leading-6 text-zinc-500">{translation ? "选择源语言、目标语言和翻译模型。各模型的结果独立显示。" : "可以同时向多个模型提问，比较回答后选择一个继续。"}</p>
          <button type="button" disabled={busy || !spaces.catalog} onClick={() => void chat.create()} className={`${button} mt-5`}>{translation ? "创建翻译记录" : "创建对话"}</button>
        </div>}
        {chat.thread && chat.thread.exchanges.length === 0 && !chat.loading && <p className="mx-auto mt-12 max-w-md text-center text-xs leading-7 text-zinc-500">{translation ? "在下方输入需要翻译的文本。" : "在下方输入你的问题。"}{chat.models.length === 0 && "请先展开模型设置，选择要使用的模型。"}</p>}
        <div className={`mx-auto space-y-8 ${display.contentWidth === "comfortable" ? "max-w-[760px]" : display.contentWidth === "wide" ? "max-w-6xl" : "w-full"}`} data-stardust-chat-width={display.contentWidth}>
          {chat.thread?.exchanges.map((exchange) => <article key={exchange.id} data-stardust-exchange-id={exchange.id} className="space-y-4">
            <div className="flex justify-end"><div className="max-w-[90%] rounded-2xl bg-white/[0.07] px-4 py-3 text-sm leading-7 text-zinc-100">
              {exchange.languages && <div className="mb-2 text-[10px] text-zinc-500">{StardustLanguageLabel(exchange.languages.sourceLanguage)} → {StardustLanguageLabel(exchange.languages.targetLanguage)}</div>}
              <StardustMessage text={exchange.input} display={display} />
            </div></div>
            <StardustContextCitations snapshot={exchange.contextSnapshot} />
            <div className={`grid gap-4 ${exchange.responses.length > 1 ? "lg:grid-cols-2" : ""}`}>
              {exchange.responses.map((response) => {
                const selected = exchange.selectedResponseId === response.id;
                const active = isStardustChatResponseActive(response);
                const stopping = chat.cancelling.some((key) => key === `${chat.thread!.id}/${exchange.id}/all` || key === `${chat.thread!.id}/${exchange.id}/${response.id}`);
                return <section key={response.id} data-stardust-response-id={response.id} data-response-status={response.status}
                  className={`min-w-0 rounded-xl border px-4 py-4 ${selected ? "border-violet-300/35 bg-violet-500/[0.055]" : "border-white/10 bg-white/[0.018]"}`}>
                  <div className="mb-3 flex flex-wrap items-center justify-between gap-2 text-[10px]">
                    <span className="break-all text-violet-200">{response.route.model} <span className="text-zinc-600">· {response.route.provider}</span></span>
                    <span className={active ? "text-violet-300/70" : response.status === "failed" ? "text-rose-300" : "text-zinc-500"}>{statusLabels[response.status]}</span>
                  </div>
                  <StardustMessage text={response.text || (active ? "…" : "暂无文本")} display={display} />
                  {response.error && <p role="alert" className="mt-3 whitespace-pre-wrap break-words text-xs leading-6 text-rose-300">{response.error}</p>}
                  {response.status === "interrupted" && <p className="mt-3 text-xs leading-6 text-zinc-500">上次运行已中断，已保留生成的文本。重新提交可再次请求模型。</p>}
                  <div className="mt-4 flex flex-wrap gap-2">
                    {active && <button type="button" disabled={stopping} onClick={() => void chat.cancel(exchange.id, response.id)} className={button}>{stopping ? "正在停止…" : "停止此回答"}</button>}
                    {response.status === "completed" && <button type="button" aria-pressed={selected} disabled={busy || chat.activeResponses.length > 0}
                      onClick={() => void chat.selectResponse(exchange.id, response.id)} className={`${button} ${selected ? "border-violet-400/25 text-violet-100" : ""}`}>{selected ? "已选择此回答" : "选择此回答"}</button>}
                  </div>
                </section>;
              })}
            </div>
          </article>)}
        </div>
      </div>

      <div className="shrink-0 border-t border-white/10 bg-[#0c0813] px-5 py-4">
        <p role="status" className="mb-2 min-h-4 text-xs leading-6 text-violet-200">{exportMessage || chat.message || spaces.message || (chat.selectionRequired ? "请选择一个已完成的回答，再继续对话。" : "")}</p>
        {chat.thread && <>
          <div className="flex items-end gap-3">
            <textarea aria-label={translation ? "翻译原文" : "聊天消息"} rows={3} value={chat.input} disabled={busy || chat.loading} onChange={(event) => chat.setInput(event.target.value)}
              onKeyDown={(event) => { if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) { event.preventDefault(); void chat.send(); } }}
              placeholder={translation ? "输入需要翻译的文本" : "输入消息，Shift + Enter 换行"} className={`${inputClass} resize-none`} />
            {chat.activeResponses.length > 0 ? <button type="button" disabled={chat.cancelling.length > 0} onClick={() => void chat.cancelAll()} className={`${button} shrink-0`}>停止全部</button>
              : <button type="button" disabled={busy || chat.loading || !chat.listenerReady || !chat.input.trim() || chat.selectionRequired} onClick={() => void chat.send()} className={`${button} shrink-0 bg-violet-500/15 text-violet-100`}>{translation ? "翻译" : "发送"}</button>}
          </div>
          <p className="mt-2 text-[10px] leading-5 text-zinc-600">{chat.activeResponses.length ? "回答由后台继续生成，切换工作区后可回来查看。" : "每个回答保留独立的模型、状态和文本。"}</p>
        </>}
      </div>
    </main>
  </div>;
}
