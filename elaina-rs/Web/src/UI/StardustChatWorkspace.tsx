import { useCallback, useEffect, useRef, useState } from "react";
import { stardustToolName } from "../Service/stardustTools";
import { useStardustChat } from "../Service/useStardustChat";
import { movePinnedStardustChatTopic, type StardustChatPurpose, type StardustChatTopicSummary } from "../Service/stardustChatTypes";
import { STARDUST_LANGUAGES } from "../Service/stardustLanguages";
import StardustModelSetPicker from "./StardustModelSetPicker";
import StardustChatSources from "./StardustChatSources";
import { useStardustAssistants } from "../Service/useStardustAssistants";
import { commandBus } from "../Service/commandBus";
import { DEFAULT_STARDUST_CHAT_DISPLAY, type StardustChatExportFormat } from "../Service/stardustWorkspaceTypes";
import StardustAssistantSettings from "./StardustAssistantSettings";
import StardustChatTimeline from "./StardustChatTimeline";
import StardustCitationPreview, { StardustCitationContext } from "./StardustCitationPreview";
import type { StardustResourceExcerpt } from "../Service/stardustResourceTypes";
import { subscribeStardustChatOpen, takeStardustChatOpen, type StardustChatOpenRequest } from "../Service/stardustChatOpen";
import { stardustWorkspaceOwner } from "../Service/stardustWorkspaceTypes";
import { useStardustChatShortcuts } from "../Service/useStardustChatShortcuts";
import { StardustModelChips, StardustModelMentionList, useStardustModelMention } from "./StardustModelMention";
import { Select } from "./ui/select";
import { Button } from "./ui/button";
import { Input, Textarea } from "./ui/input";
import { Disclosure } from "./ui/disclosure";
import { ContextMenu, type ContextMenuAction } from "./ui/context-menu";

/** Per-viewer convenience: whether the parameter panel is open. */
const PANEL_KEY = "elaina.stardust.chatPanel";
const initialPanelOpen = () => {
  try { const saved = localStorage.getItem(PANEL_KEY); if (saved) return saved === "open"; } catch { /* storage unavailable */ }
  return window.innerWidth >= 1100;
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
  const spaces = useStardustAssistants(preferencesBusy);
  const chat = useStardustChat(purpose, spaces.catalog, requestBusy);
  const composer = useRef<HTMLTextAreaElement | null>(null);
  const root = useRef<HTMLDivElement | null>(null);
  useStardustChatShortcuts(root, composer, {
    newTopic: () => { if (!busyReasons.current.size && spaces.catalog) void chat.create(); },
    regenerate: () => {
      // The answer shown at the end of the path, once nothing is streaming.
      const end = chat.path[chat.path.length - 1];
      const shown = end?.responses.find((response) => response.id === end.selectedResponseId) ?? (end?.responses.length === 1 ? end.responses[0] : undefined);
      if (end && shown && !chat.activeResponses.length) void chat.regenerate(end.id, shown.route);
    },
    stopAll: () => void chat.cancelAll(),
    streaming: () => chat.activeResponses.length > 0,
  });
  // A topic or message the command palette asked this view to show: select
  // its assistant first, then hand it to the chat.
  const [opening, setOpening] = useState<StardustChatOpenRequest | null>(null);
  const switching = useRef<string | null>(null);
  useEffect(() => {
    const take = () => { const request = takeStardustChatOpen(purpose); if (request) setOpening(request); };
    take();
    return subscribeStardustChatOpen(take);
  }, [purpose]);
  useEffect(() => {
    const catalog = spaces.catalog;
    if (!opening || !catalog || busyReasons.current.size) return;
    const owner = stardustWorkspaceOwner(opening.assistantId, catalog.assistants.map((item) => item.id));
    if (catalog.selectedId !== owner) {
      // A finished switch that left another assistant selected failed; its message is shown.
      if (switching.current === owner) { switching.current = null; setOpening(null); return; }
      switching.current = owner;
      void spaces.select(owner);
      return;
    }
    switching.current = null;
    setOpening(null);
    chat.open(opening.topicId, opening.exchangeId, opening.responseId);
  });
  const display = spaces.selected?.display ?? DEFAULT_STARDUST_CHAT_DISPLAY;
  const [exportFormat, setExportFormat] = useState<StardustChatExportFormat>("markdown");
  const [exportBusy, setExportBusy] = useState(false), [exportMessage, setExportMessage] = useState("");
  const exportLock = useRef(false);
  const [panelOpen, setPanelOpen] = useState(initialPanelOpen);
  const togglePanel = () => {
    const next = !panelOpen;
    setPanelOpen(next);
    try { localStorage.setItem(PANEL_KEY, next ? "open" : "closed"); } catch { /* storage unavailable */ }
  };
  const panelId = `stardust-${purpose}-panel`;
  // The cited excerpt shown at the top of the panel.
  const [citation, setCitation] = useState<StardustResourceExcerpt | null>(null);
  const openCitation = useCallback((excerpt: StardustResourceExcerpt) => { setCitation(excerpt); setPanelOpen(true); }, []);
  useEffect(() => { setCitation(null); }, [chat.topic?.id]);
  const busy = chat.mutationBusy || spaces.busy || exportBusy || guardBusy;
  const mentionId = `stardust-${purpose}-turn-models`;
  const mention = useStardustModelMention({
    textarea: composer, input: chat.input, setInput: chat.setInput, models: chat.models, groups: chat.groups,
    disabled: busy || chat.loading || !spaces.catalog, onChange: chat.setModels,
  });
  const exportTopic = async () => {
    if (busyReasons.current.size || exportLock.current || !chat.topic) return;
    exportLock.current = true; setExportBusy(true); markBusy("export", true); setExportMessage("");
    const life = generation.current;
    try {
      const result = await commandBus.exportStardustChatTopic(chat.topic.id, exportFormat, chat.topic.revision);
      if (!mounted.current || life !== generation.current) return;
      setExportMessage(result.status === "cancelled" ? "已取消导出。" : result.status === "downloaded" ? `已发起浏览器下载：${result.filename}` : `已保存：${result.path}`);
    } catch (error) { if (mounted.current && life === generation.current) setExportMessage(`导出失败：${String(error)}`); }
    finally { if (mounted.current && life === generation.current) { exportLock.current = false; setExportBusy(false); markBusy("export", false); } }
  };
  const translation = purpose === "translation";
  const [renaming, setRenaming] = useState(false);
  const [titleDraft, setTitleDraft] = useState("");
  const [confirmDelete, setConfirmDelete] = useState(false);
  useEffect(() => { setRenaming(false); setConfirmDelete(false); }, [chat.topic?.id]);
  useEffect(() => { setExportMessage(""); }, [chat.topic?.id]);
  useEffect(() => { if (!renaming) setTitleDraft(chat.topic?.title ?? ""); }, [chat.topic?.title, renaming]);

  const assistantId = spaces.catalog?.selectedId ?? "";
  const isPinned = (topic: StardustChatTopicSummary) => typeof topic.pinnedPosition === "number";
  const topicItem = (topic: StardustChatTopicSummary) => {
    const pinned = isPinned(topic), current = chat.topic?.id === topic.id;
    // Rename, export and delete act on the open topic; right click opens it first.
    const ready = current && !busy && chat.activeResponses.length === 0;
    const movable = (offset: -1 | 1) => movePinnedStardustChatTopic(chat.topics, assistantId, topic.id, offset) !== null;
    const actions: ContextMenuAction[] = [
      { id: pinned ? "unpin" : "pin", label: pinned ? "取消置顶" : "置顶话题", onSelect: () => void chat.pin(topic.id, !pinned) },
      ...(pinned ? [
        { id: "move-up", label: "上移", disabled: !movable(-1), onSelect: () => void chat.movePinned(topic.id, -1) },
        { id: "move-down", label: "下移", disabled: !movable(1), onSelect: () => void chat.movePinned(topic.id, 1) },
      ] : []),
      { id: "rename", label: "重命名话题", separated: true, disabled: !current || busy, onSelect: () => setRenaming(true) },
      { id: "export", label: "导出话题", disabled: !ready, onSelect: () => void exportTopic() },
      { id: "delete", label: "删除话题", danger: true, separated: true, disabled: !ready, onSelect: () => setConfirmDelete(true) },
    ];
    return <ContextMenu key={topic.id} label={`话题“${topic.title}”`} actions={actions} disabled={busy || !spaces.catalog}>
      <button type="button" data-stardust-topic-id={topic.id} data-stardust-topic-pinned={pinned ? "true" : undefined}
        disabled={busy || !spaces.catalog} aria-current={current ? "page" : undefined} onClick={() => chat.selectTopic(topic.id)}
        onContextMenu={() => { if (!current) chat.selectTopic(topic.id); }}
        className={`block w-full rounded-xl px-3.5 py-3 text-left text-xs transition-all ${current ? "bg-violet-600/25 border border-violet-400/30 text-white font-medium shadow-[0_0_10px_rgba(168,85,247,0.2)]" : "border border-transparent text-zinc-400 hover:bg-white/5 hover:text-zinc-200"}`}>
        <span className="flex items-center gap-1.5">{pinned && <span role="img" aria-label="已置顶" className="shrink-0 text-[10px] text-gold">✦</span>}<span className="truncate">{topic.title}</span></span>
        <span className="mt-1 block text-[10px] text-zinc-500">{topic.exchangeCount} 条记录{topic.activeResponses > 0 ? ` · ${topic.activeResponses} 个回答进行中` : ""}</span>
      </button>
    </ContextMenu>;
  };
  const pinnedTopics = chat.topics.filter(isPinned), recentTopics = chat.topics.filter((topic) => !isPinned(topic));

  const language = (source: boolean) => {
    const value = source ? chat.sourceLanguage : chat.targetLanguage;
    const opts = [
      ...(source ? [{ value: "auto", label: "自动识别" }] : []),
      ...(value && value !== "auto" && !STARDUST_LANGUAGES.some(([code]) => code === value) ? [{ value, label: value }] : []),
      ...STARDUST_LANGUAGES.map(([code, name]) => ({ value: code, label: name })),
    ];
    return <div className="min-w-0 space-y-1">
      <span className="text-[10px] text-zinc-400">{source ? "源语言" : "目标语言"}</span>
      <Select aria-label={source ? "源语言" : "目标语言"} value={value} disabled={busy || !spaces.catalog} onChange={(val) => source ? chat.setSourceLanguage(val) : chat.setTargetLanguage(val)} options={opts} className="w-full" />
    </div>;
  };

  return <div ref={root} data-stardust-chat-workspace={purpose} className="flex h-full min-h-0 min-w-0 font-sans">
    <aside aria-label={translation ? "翻译记录" : "聊天记录"} className="flex w-52 shrink-0 flex-col border-r border-violet-300/15 bg-gradient-to-b from-[#140b24]/90 to-[#0e071c]/95 p-3.5 xl:w-60 backdrop-blur-md">
      <div className="mb-3 space-y-1">
        <span className="text-xs text-zinc-400">助手</span>
        <Select
          aria-label="助手"
          value={spaces.catalog?.selectedId ?? ""}
          disabled={busy || !spaces.catalog}
          onChange={(val) => { if (!busyReasons.current.size) void spaces.select(val); }}
          placeholder="正在读取…"
          className="w-full"
          options={spaces.catalog ? spaces.catalog.assistants.map((space) => ({ value: space.id, label: space.name })) : []}
        />
      </div>
      <Button variant="primary" disabled={busy || !spaces.catalog} title="Ctrl+Shift+O" onClick={() => void chat.create()}>{translation ? "新翻译" : "新话题"}</Button>
      <div className="mt-3 min-h-0 flex-1 space-y-1.5 overflow-y-auto">
        {pinnedTopics.length > 0 && <>
          <p aria-hidden="true" className="px-1 text-[10px] tracking-wide text-ink-subtle">置顶</p>
          <div role="group" aria-label="置顶话题" data-stardust-topic-group="pinned" className="space-y-1.5">{pinnedTopics.map(topicItem)}</div>
          {recentTopics.length > 0 && <p aria-hidden="true" className="px-1 pt-1.5 text-[10px] tracking-wide text-ink-subtle">最近</p>}
        </>}
        <div role="group" aria-label={pinnedTopics.length ? "最近话题" : "话题"} data-stardust-topic-group="recent" className="space-y-1.5">{recentTopics.map(topicItem)}</div>
        {!chat.loading && chat.topics.length === 0 && <p className="px-3 py-5 text-xs leading-6 text-zinc-500">{translation ? "译文会与原文一起保存。" : "新建话题后，消息和各模型回答会在这里保存。"}</p>}
      </div>
      <Button className="mt-3" disabled={busy} onClick={() => { chat.reload(); void spaces.reread(); }}>重新读取</Button>
    </aside>

    <main className="flex min-h-0 min-w-0 flex-1 flex-col">
      <div className="shrink-0 border-b border-violet-300/15 bg-black/20 px-5 py-3.5 backdrop-blur-sm">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="min-w-0 flex-1">
            {renaming ? <form className="flex min-w-0 gap-2" onSubmit={(event) => { event.preventDefault(); void chat.rename(titleDraft).then((ok) => { if (ok) setRenaming(false); }); }}>
              <Input aria-label="话题名称" value={titleDraft} maxLength={120} onChange={(event) => setTitleDraft(event.target.value)} />
              <Button type="submit" disabled={busy || !titleDraft.trim()}>保存名称</Button>
              <Button disabled={busy || !spaces.catalog} onClick={() => setRenaming(false)}>取消</Button>
            </form> : <h2 className="truncate font-serif text-base font-bold tracking-wide text-transparent bg-clip-text bg-gradient-to-r from-violet-100 via-[#fff8dc] to-violet-200">{chat.topic?.title ?? (translation ? "翻译" : spaces.selected?.name ?? "聊天")}</h2>}
          </div>
          {chat.topic && !renaming && <div className="flex shrink-0 items-center gap-2">
            <Select aria-label="话题导出格式" value={exportFormat} disabled={busy} onChange={(val) => setExportFormat(val as StardustChatExportFormat)} className="w-28" options={[{ value: "markdown", label: "Markdown" }, { value: "json", label: "JSON" }, { value: "html", label: "HTML" }]} />
            <Button disabled={busy || chat.activeResponses.length > 0} onClick={() => void exportTopic()}>{exportBusy ? "正在导出…" : "导出话题"}</Button>
            <Button disabled={busy || !spaces.catalog} onClick={() => setRenaming(true)}>重命名</Button>
            <Button variant="danger" disabled={busy || chat.activeResponses.length > 0} title={chat.activeResponses.length ? "请先停止当前回答" : undefined} onClick={() => setConfirmDelete(true)}>删除话题</Button>
          </div>}
          <Button variant={panelOpen ? "accent" : "secondary"} aria-expanded={panelOpen} aria-controls={panelId} onClick={togglePanel}>参数面板</Button>
        </div>
        {confirmDelete && <div role="alert" className="mt-3 flex flex-wrap items-center gap-3 rounded-xl border border-rose-400/25 bg-rose-950/30 px-3.5 py-2.5 text-xs text-rose-200">
          <span>删除这个话题及其所有记录？</span>
          <Button disabled={busy || chat.activeResponses.length > 0} onClick={() => void chat.remove().then((ok) => { if (ok) setConfirmDelete(false); })}>确认删除</Button>
          <Button disabled={busy || !spaces.catalog} onClick={() => setConfirmDelete(false)}>保留</Button>
        </div>}
      </div>

      {chat.topic && chat.path.length > 0 && !chat.loading ? <StardustCitationContext.Provider value={openCitation}><StardustChatTimeline chat={chat} display={display} busy={busy} /></StardustCitationContext.Provider>
        : <div className="min-h-0 flex-1 overflow-y-auto px-5 py-5">
          {chat.loading && <p role="status" className="py-12 text-center text-xs text-zinc-500">正在读取记录…</p>}
          {!chat.loading && !chat.topic && <div className="mx-auto mt-16 max-w-md text-center">
            <div className="text-3xl text-violet-300/70">{translation ? "文" : "✦"}</div>
            <h3 className="mt-5 font-serif text-lg font-semibold text-zinc-200">{translation ? "保存原文与每个模型的译文" : "开始一个新话题"}</h3>
            <p className="mt-3 text-xs leading-6 text-zinc-500">{translation ? "选择源语言、目标语言和翻译模型。各模型的结果独立显示。" : "可以同时向多个模型提问，比较回答后选择一个继续。"}</p>
            <Button variant="primary" className="mt-5" disabled={busy || !spaces.catalog} onClick={() => void chat.create()}>{translation ? "创建翻译记录" : "创建话题"}</Button>
          </div>}
          {chat.topic && !chat.loading && <p className="mx-auto mt-12 max-w-md text-center text-xs leading-7 text-zinc-500">{translation ? "在下方输入需要翻译的文本。" : "在下方输入你的问题。"}{chat.models.length === 0 && "请先展开模型设置，选择要使用的模型。"}</p>}
        </div>}

      <div className="shrink-0 border-t border-violet-300/15 bg-[#0c0813]/95 px-5 py-4 backdrop-blur-xl">
        <p role="status" className="mb-2 min-h-4 text-xs leading-6 text-violet-200">{exportMessage || chat.message || spaces.message || (chat.selectionRequired ? "请选择一个已完成的回答，再继续对话。" : "")}</p>
        {chat.topic && <>
          <StardustModelChips models={chat.models} disabled={busy || chat.loading || !spaces.catalog} onChange={chat.setModels} onMention={mention.start} />
          {chat.turnTools.length > 0 && <div role="group" aria-label="本轮工具" data-stardust-turn-tools className="mb-2 flex flex-wrap items-center gap-1.5 text-[11px]">
            <span className="text-zinc-500">本轮工具</span>
            {chat.turnTools.map((id) => {
              const on = !chat.turnOff.includes(id);
              return <button key={id} type="button" aria-pressed={on} data-stardust-turn-tool={id} disabled={busy || chat.loading} onClick={() => chat.toggleTurnTool(id)}
                className={`rounded-full border px-2.5 py-0.5 transition-colors duration-150 ${on ? "border-violet-300/40 bg-violet-500/15 text-violet-100" : "border-white/10 text-zinc-500 line-through"}`}>
                {stardustToolName(id, chat.toolCatalog.find((tool) => tool.id === id)?.name ?? id)}</button>;
            })}
          </div>}
          <div className="relative flex items-end gap-3">
            <StardustModelMentionList state={mention} id={mentionId} />
            <Textarea ref={composer} className="resize-none" aria-label={translation ? "翻译原文" : "聊天消息"} rows={3} value={chat.input} disabled={busy || chat.loading}
              aria-autocomplete="list" aria-controls={mention.open ? mentionId : undefined} {...mention.composition}
              onChange={(event) => { chat.setInput(event.target.value); mention.track(); }} onSelect={() => mention.track()}
              onKeyDown={(event) => { if (mention.handleKey(event)) return; if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) { event.preventDefault(); void chat.send(); } }}
              placeholder={translation ? "输入需要翻译的文本，@ 选择模型" : "输入消息，@ 选择模型，Shift + Enter 换行"} />
            {chat.activeResponses.length > 0 ? <Button disabled={chat.cancelling.length > 0} onClick={() => void chat.cancelAll()}>停止全部</Button>
              : <Button variant="primary" disabled={busy || chat.loading || !chat.listenerReady || !chat.input.trim() || chat.selectionRequired} onClick={() => void chat.send()}>{translation ? "翻译" : "发送"}</Button>}
          </div>
          <p className="mt-2 text-[10px] leading-5 text-zinc-500">{chat.activeResponses.length ? "回答由后台继续生成，切换工作区后可回来查看。" : "每个回答保留独立的模型、状态和文本。"}</p>
        </>}
      </div>
    </main>

    {/* Kept mounted while collapsed so unsaved assistant drafts survive. */}
    <aside id={panelId} aria-label="参数面板" data-stardust-chat-panel hidden={!panelOpen} className="w-80 shrink-0 space-y-3 overflow-y-auto border-l border-line bg-gradient-to-b from-surface-raised/90 to-surface/95 p-4 xl:w-96">
        {citation && <StardustCitationPreview excerpt={citation} onClose={() => setCitation(null)} />}
        {chat.topic && <Disclosure data-stardust-request-options summary={<>{translation ? "翻译模型与语言" : "下一次回答使用的模型"} · {chat.models.length} 个模型</>}>
          <div className="mt-3 space-y-3">
            <StardustModelSetPicker name={`stardust-${purpose}-model`} models={chat.models} groups={chat.groups} disabled={busy || !spaces.catalog} onChange={chat.setModels} />
            {translation && <div className="grid gap-3 sm:grid-cols-2">{language(true)}{language(false)}</div>}
            {!translation && chat.topic.settings.systemPrompt && <p className="text-[10px] leading-5 text-zinc-500">此话题使用创建时保存的系统提示词。新话题的默认值在助手设置中调整。</p>}
          </div>
        </Disclosure>}
        {chat.topic && <StardustChatSources sources={chat.sources} disabled={busy || !spaces.catalog} query={chat.input} />}
        {spaces.selected && <StardustAssistantSettings assistant={spaces.selected} groups={chat.groups} tools={chat.toolCatalog} presets={chat.assistantPresets} busy={busy} onSave={spaces.update} onCreate={spaces.create} onRemove={spaces.remove} onBusyChange={pickerBusy} />}
    </aside>
  </div>;
}
