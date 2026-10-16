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
import { useStardustChatOpen } from "../Service/useStardustChatOpen";
import { useStardustChatShortcuts } from "../Service/useStardustChatShortcuts";
import { StardustModelChips, StardustModelMentionList, useStardustModelMention } from "./StardustModelMention";
import { Select } from "./ui/select";
import { Button } from "./ui/button";
import { Input, Textarea } from "./ui/input";
import { Disclosure } from "./ui/disclosure";
import { ContextMenu, type ContextMenuAction } from "./ui/context-menu";
import { StardustIcon } from "./ui/stardust-icons";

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
  const opening = useStardustChatOpen(purpose, spaces, chat, () => busyReasons.current.size > 0);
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
        className={`group block w-full cursor-pointer rounded-lg px-2.5 py-2 text-left text-xs transition duration-150 ${current ? "border border-line-strong bg-accent-soft text-white font-medium" : "border border-transparent text-ink-muted hover:bg-white/[0.05] hover:text-ink"}`}>
        <span className="flex items-center justify-between gap-1.5">
          <span className="flex min-w-0 items-center gap-1.5">{pinned && <span role="img" aria-label="已置顶" className="shrink-0 text-[10px] text-gold">✦</span>}<span className="truncate">{topic.title}</span></span>
          <span className="shrink-0 font-mono text-[10px] text-ink-subtle">{topic.exchangeCount}</span>
        </span>
        {topic.activeResponses > 0 && <span className="mt-0.5 block text-[10px] text-violet-300">{topic.activeResponses} 个回答进行中</span>}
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
      <span className="text-[11px] text-ink-muted">{source ? "源语言" : "目标语言"}</span>
      <Select aria-label={source ? "源语言" : "目标语言"} value={value} disabled={busy || !spaces.catalog} onChange={(val) => source ? chat.setSourceLanguage(val) : chat.setTargetLanguage(val)} options={opts} className="w-full" />
    </div>;
  };

  return <div ref={root} data-stardust-chat-workspace={purpose} className="flex h-full min-h-0 min-w-0 bg-[#0d0d10] font-sans">
    <aside aria-label={translation ? "翻译记录" : "聊天记录"} className="flex w-52 shrink-0 flex-col border-r border-line bg-[#111115] p-3 xl:w-56">
      <div className="mb-2.5 space-y-1">
        <span className="text-[11px] font-medium text-ink-subtle">助手</span>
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
      <Button variant="primary" disabled={busy || !spaces.catalog} title="Ctrl+Shift+O" onClick={() => void chat.create()}><StardustIcon glyph="plus" className="h-3.5 w-3.5" /><span>{translation ? "新翻译" : "新话题"}</span></Button>
      <div className="mt-3 min-h-0 flex-1 space-y-1 overflow-y-auto pr-0.5">
        {pinnedTopics.length > 0 && <>
          <p aria-hidden="true" className="px-1.5 pb-0.5 pt-1 text-[10px] font-semibold uppercase tracking-wider text-ink-subtle">置顶</p>
          <div role="group" aria-label="置顶话题" data-stardust-topic-group="pinned" className="space-y-1">{pinnedTopics.map(topicItem)}</div>
          {recentTopics.length > 0 && <p aria-hidden="true" className="px-1.5 pb-0.5 pt-2 text-[10px] font-semibold uppercase tracking-wider text-ink-subtle">最近</p>}
        </>}
        <div role="group" aria-label={pinnedTopics.length ? "最近话题" : "话题"} data-stardust-topic-group="recent" className="space-y-1">{recentTopics.map(topicItem)}</div>
        {!chat.loading && chat.topics.length === 0 && <p className="px-2.5 py-6 text-center text-xs leading-5 text-ink-subtle">{translation ? "译文会与原文一起保存。" : "新建话题后，消息和各模型回答会在这里保存。"}</p>}
      </div>
      <Button size="sm" variant="ghost" className="mt-2 w-full justify-center text-ink-subtle hover:text-ink" disabled={busy} onClick={() => { chat.reload(); void spaces.reread(); }}>重新读取</Button>
    </aside>

    <main className="flex min-h-0 min-w-0 flex-1 flex-col bg-[#0d0d10]">
      {opening.error && <div role="alert" className="shrink-0 border-b border-rose-500/20 bg-rose-950/20 px-5 py-2 text-xs text-rose-200">{opening.error} <Button size="sm" disabled={busy} onClick={() => void opening.retry()}>重试打开话题</Button></div>}
      <div className="shrink-0 border-b border-line bg-[#111115]/90 px-4 py-2.5">
        <div className="flex flex-wrap items-center justify-between gap-2.5">
          <div className="min-w-0 flex-1">
            {renaming ? <form className="flex min-w-0 items-center gap-2" onSubmit={(event) => { event.preventDefault(); void chat.rename(titleDraft).then((ok) => { if (ok) setRenaming(false); }); }}>
              <Input aria-label="话题名称" value={titleDraft} maxLength={120} onChange={(event) => setTitleDraft(event.target.value)} />
              <Button size="sm" variant="primary" type="submit" disabled={busy || !titleDraft.trim()}>保存名称</Button>
              <Button size="sm" variant="ghost" disabled={busy || !spaces.catalog} onClick={() => setRenaming(false)}>取消</Button>
            </form> : <h2 className="truncate font-sans text-sm font-semibold text-ink">{chat.topic?.title ?? (translation ? "翻译" : spaces.selected?.name ?? "聊天")}</h2>}
          </div>
          <div className="flex shrink-0 items-center gap-1.5">
            {chat.topic && !renaming && <>
              <Select aria-label="话题导出格式" value={exportFormat} disabled={busy} onChange={(val) => setExportFormat(val as StardustChatExportFormat)} className="h-7 w-24 text-[11px]" options={[{ value: "markdown", label: "Markdown" }, { value: "json", label: "JSON" }, { value: "html", label: "HTML" }]} />
              <Button size="sm" variant="ghost" disabled={busy || chat.activeResponses.length > 0} onClick={() => void exportTopic()}>{exportBusy ? "正在导出…" : "导出话题"}</Button>
              <Button size="sm" variant="ghost" disabled={busy || !spaces.catalog} onClick={() => setRenaming(true)}>重命名</Button>
              <Button size="sm" variant="ghost" className="text-ink-subtle hover:text-rose-300" disabled={busy || chat.activeResponses.length > 0} title={chat.activeResponses.length ? "请先停止当前回答" : undefined} onClick={() => setConfirmDelete(true)}>删除话题</Button>
              <div aria-hidden="true" className="mx-0.5 h-4 w-px bg-line" />
            </>}
            <Button size="sm" variant={panelOpen ? "accent" : "secondary"} aria-expanded={panelOpen} aria-controls={panelId} onClick={togglePanel}><StardustIcon glyph="panel" className="h-3.5 w-3.5" /><span>参数面板</span></Button>
          </div>
        </div>
        {confirmDelete && <div role="alert" className="mt-2.5 flex flex-wrap items-center gap-2.5 rounded-lg border border-danger/30 bg-danger/10 px-3 py-2 text-xs text-rose-200">
          <span>删除这个话题及其所有记录？</span>
          <Button size="sm" variant="danger" disabled={busy || chat.activeResponses.length > 0} onClick={() => void chat.remove().then((ok) => { if (ok) setConfirmDelete(false); })}>确认删除</Button>
          <Button size="sm" variant="ghost" disabled={busy || !spaces.catalog} onClick={() => setConfirmDelete(false)}>保留</Button>
        </div>}
      </div>

      {chat.topic && chat.path.length > 0 && !chat.loading ? <StardustCitationContext.Provider value={openCitation}><StardustChatTimeline chat={chat} display={display} busy={busy} /></StardustCitationContext.Provider>
        : <div className="flex min-h-0 flex-1 flex-col items-center justify-center overflow-y-auto px-5 py-6">
          {chat.loading && <p role="status" className="text-center text-xs text-ink-subtle">正在读取记录…</p>}
          {!chat.loading && !chat.topic && <div className="mx-auto max-w-sm text-center">
            <div className="mx-auto flex h-11 w-11 items-center justify-center rounded-xl border border-line bg-surface-raised text-violet-300">
              <StardustIcon glyph={translation ? "文" : "◌"} className="h-5 w-5" />
            </div>
            <h3 className="mt-4 font-sans text-base font-semibold text-ink">{translation ? "保存原文与每个模型的译文" : "开始一个新话题"}</h3>
            <p className="mt-2 text-xs leading-6 text-ink-muted">{translation ? "选择源语言、目标语言和翻译模型。各模型的结果独立显示。" : "可以同时向多个模型提问，比较回答后选择一个继续。"}</p>
            <Button variant="primary" className="mt-4" disabled={busy || !spaces.catalog} onClick={() => void chat.create()}><StardustIcon glyph="plus" className="h-3.5 w-3.5" /><span>{translation ? "创建翻译记录" : "创建话题"}</span></Button>
          </div>}
          {chat.topic && !chat.loading && <div className="mx-auto max-w-md text-center">
            <p className="text-xs leading-6 text-ink-muted">{translation ? "在下方输入需要翻译的文本。" : "在下方输入你的问题。"}{chat.models.length === 0 && "请先展开模型设置，选择要使用的模型。"}</p>
          </div>}
        </div>}

      <div className="shrink-0 border-t border-line bg-[#0d0d10] px-4 py-3">
        <div className="mx-auto max-w-4xl">
          <p role="status" className="mb-1.5 min-h-4 text-xs text-violet-300">{exportMessage || chat.message || spaces.message || (chat.selectionRequired ? "请选择一个已完成的回答，再继续对话。" : "")}</p>
          {chat.topic && <>
            <div className="relative rounded-2xl border border-line bg-surface-raised/95 p-3 shadow-[0_6px_24px_rgb(0,0,0,0.3)] transition-colors duration-150 focus-within:border-line-strong">
              <StardustModelMentionList state={mention} id={mentionId} />
              <Textarea ref={composer} className="resize-none border-0 bg-transparent px-1 py-0.5 text-sm leading-6 hover:border-transparent focus:border-transparent focus:ring-0" aria-label={translation ? "翻译原文" : "聊天消息"} rows={3} value={chat.input} disabled={busy || chat.loading}
                aria-autocomplete="list" aria-controls={mention.open ? mentionId : undefined} {...mention.composition}
                onChange={(event) => { chat.setInput(event.target.value); mention.track(); }} onSelect={() => mention.track()}
                onKeyDown={(event) => { if (mention.handleKey(event)) return; if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) { event.preventDefault(); void chat.send(); } }}
                placeholder={translation ? "输入需要翻译的文本，@ 选择模型" : "输入消息，@ 选择模型，Shift + Enter 换行"} />
              <div className="mt-2 flex flex-wrap items-center justify-between gap-2 border-t border-white/[0.06] pt-2">
                <div className="flex min-w-0 flex-1 flex-wrap items-center gap-2">
                  <StardustModelChips models={chat.models} disabled={busy || chat.loading || !spaces.catalog} onChange={chat.setModels} onMention={mention.start} />
                  {chat.turnTools.length > 0 && <div role="group" aria-label="本轮工具" data-stardust-turn-tools className="flex flex-wrap items-center gap-1 text-[11px]">
                    <span className="text-ink-subtle">本轮工具</span>
                    {chat.turnTools.map((id) => {
                      const on = !chat.turnOff.includes(id);
                      return <button key={id} type="button" aria-pressed={on} data-stardust-turn-tool={id} disabled={busy || chat.loading} onClick={() => chat.toggleTurnTool(id)}
                        className={`cursor-pointer rounded-md border px-2 py-0.5 transition-colors duration-150 ${on ? "border-line-strong bg-accent-soft text-violet-200" : "border-line text-ink-subtle line-through hover:text-ink-muted"}`}>
                        {stardustToolName(id, chat.toolCatalog.find((tool) => tool.id === id)?.name ?? id)}</button>;
                    })}
                  </div>}
                </div>
                <div className="shrink-0">
                  {chat.activeResponses.length > 0 ? <Button size="sm" variant="danger" disabled={chat.cancelling.length > 0} onClick={() => void chat.cancelAll()}><StardustIcon glyph="stop" className="h-3 w-3" /><span>停止全部</span></Button>
                    : <Button size="sm" variant="primary" disabled={busy || chat.loading || !chat.listenerReady || !chat.input.trim() || chat.selectionRequired} onClick={() => void chat.send()}><StardustIcon glyph="send" className="h-3.5 w-3.5" /><span>{translation ? "翻译" : "发送"}</span></Button>}
                </div>
              </div>
            </div>
            <p className="mt-1.5 px-1 text-[10px] leading-4 text-ink-subtle">{chat.activeResponses.length ? "回答由后台继续生成，切换工作区后可回来查看。" : "每个回答保留独立的模型、状态和文本。"}</p>
          </>}
        </div>
      </div>
    </main>

    {/* Kept mounted while collapsed so unsaved assistant drafts survive. */}
    <aside id={panelId} aria-label="参数面板" data-stardust-chat-panel hidden={!panelOpen} className="w-72 shrink-0 space-y-2.5 overflow-y-auto border-l border-line bg-[#111115] p-3.5 xl:w-80">
        {citation && <StardustCitationPreview excerpt={citation} onClose={() => setCitation(null)} />}
        {chat.topic && <Disclosure data-stardust-request-options summary={<>{translation ? "翻译模型与语言" : "下一次回答使用的模型"} · {chat.models.length} 个模型</>}>
          <div className="mt-3 space-y-3">
            <StardustModelSetPicker name={`stardust-${purpose}-model`} models={chat.models} groups={chat.groups} disabled={busy || !spaces.catalog} onChange={chat.setModels} />
            {translation && <div className="grid gap-3 sm:grid-cols-2">{language(true)}{language(false)}</div>}
            {!translation && chat.topic.settings.systemPrompt && <p className="text-[10px] leading-5 text-ink-subtle">此话题使用创建时保存的系统提示词。新话题的默认值在助手设置中调整。</p>}
          </div>
        </Disclosure>}
        {chat.topic && <StardustChatSources sources={chat.sources} disabled={busy || !spaces.catalog} query={chat.input} />}
        {spaces.selected && <StardustAssistantSettings assistant={spaces.selected} groups={chat.groups} tools={chat.toolCatalog} presets={chat.assistantPresets} busy={busy} onSave={spaces.update} onCreate={spaces.create} onRemove={spaces.remove} onBusyChange={pickerBusy} />}
    </aside>
  </div>;
}
