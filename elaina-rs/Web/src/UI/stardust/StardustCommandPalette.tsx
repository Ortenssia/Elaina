import { useEffect, useRef, useState } from "react";
import { commandBus } from "../../Service/commandBus";
import { requestStardustChatOpen } from "../../Service/stardustChatOpen";
import { STARDUST_CHAT_SHORTCUTS } from "../../Service/useStardustChatShortcuts";
import type { StardustChatPurpose, StardustChatSearchHit, StardustChatTopicSummary } from "../../Service/stardustChatTypes";
import { STARDUST_MODULES } from "./moduleRegistry";
import { CommandDialog, CommandEmpty, CommandGroup, CommandInput, CommandItem, CommandList } from "../ui/command";
import { StardustIcon } from "../ui/stardust-icons";

/** Characters a query needs before messages are searched. */
const SEARCH_FROM = 2;
const SEARCH_DELAY_MS = 250;
const purposeLabel: Record<StardustChatPurpose, string> = { chat: "聊天", translation: "翻译" };

/**
 * The Stardust command palette (Ctrl+K): modules, topics of every assistant
 * by title, and messages found by text. A topic or message opens in its view.
 */
export default function StardustCommandPalette({ open, onOpenChange, onNavigate }: { open: boolean; onOpenChange: (open: boolean) => void; onNavigate: (view: string) => void }) {
  const [query, setQuery] = useState("");
  const [topics, setTopics] = useState<StardustChatTopicSummary[]>([]);
  const [hits, setHits] = useState<StardustChatSearchHit[]>([]);
  const [message, setMessage] = useState("");
  const searchRevision = useRef(0);

  useEffect(() => {
    if (!open) return;
    setQuery(""); setHits([]); setMessage("");
    let current = true;
    commandBus.getStardustChatTopics().then((list) => { if (current) setTopics(list); }, (error) => { if (current) setMessage(`话题读取失败：${String(error)}`); });
    return () => { current = false; };
  }, [open]);
  useEffect(() => {
    const revision = ++searchRevision.current;
    const text = query.trim();
    if (!open || text.length < SEARCH_FROM) { setHits([]); return; }
    const timer = setTimeout(() => {
      commandBus.searchStardustChat(text).then(
        (found) => { if (revision === searchRevision.current) { setHits(found); setMessage(""); } },
        (error) => { if (revision === searchRevision.current) setMessage(`搜索失败：${String(error)}`); },
      );
    }, SEARCH_DELAY_MS);
    return () => clearTimeout(timer);
  }, [open, query]);

  const go = (view: string) => { onOpenChange(false); onNavigate(view); };
  const show = (purpose: StardustChatPurpose, assistantId: string, topicId: string, exchangeId?: string, responseId?: string) => {
    requestStardustChatOpen({ purpose, assistantId, topicId, ...(exchangeId ? { exchangeId } : {}), ...(responseId ? { responseId } : {}) });
    go(purpose);
  };

  return <CommandDialog open={open} onOpenChange={onOpenChange} label="命令面板" loop>
    <CommandInput value={query} onValueChange={setQuery} placeholder="前往模块、打开话题或搜索消息…" aria-label="命令面板搜索" />
    <CommandList>
      {/* Message hits are always shown, so they never count as an empty list. */}
      {hits.length === 0 && <CommandEmpty>{query.trim().length < SEARCH_FROM ? "没有匹配的模块或话题。" : "没有找到匹配的内容。"}</CommandEmpty>}
      <CommandGroup heading="前往">
        {STARDUST_MODULES.map((module) => <CommandItem key={module.id} value={`module:${module.id}`} keywords={[module.name, module.description]} onSelect={() => go(module.id)} data-stardust-palette-module={module.id}>
          <span className="flex w-5 items-center justify-center text-violet-300"><StardustIcon glyph={module.icon} className="h-3.5 w-3.5" /></span><span className="font-medium text-ink">{module.name}</span><span className="truncate text-[11px] text-ink-subtle">{module.description}</span>
        </CommandItem>)}
      </CommandGroup>
      <CommandGroup heading="话题">
        {topics.map((topic) => <CommandItem key={topic.id} value={`topic:${topic.id}`} keywords={[topic.title, purposeLabel[topic.purpose]]} onSelect={() => show(topic.purpose, topic.assistantId ?? "default", topic.id)} data-stardust-palette-topic={topic.id}>
          <span className="w-5 text-center text-[10px] text-ink-subtle">{purposeLabel[topic.purpose]}</span><span className="truncate">{topic.title}</span>
        </CommandItem>)}
      </CommandGroup>
      {hits.length > 0 && <CommandGroup heading="消息" forceMount>
        {hits.map((hit) => <CommandItem key={hit.responseId ?? hit.exchangeId} value={`hit:${hit.responseId ?? hit.exchangeId}`} forceMount
          onSelect={() => show(hit.purpose, hit.assistantId, hit.topicId, hit.exchangeId, hit.responseId ?? undefined)} data-stardust-palette-hit={hit.responseId ?? hit.exchangeId}>
          <span className="w-5 shrink-0 text-center text-[10px] text-ink-subtle">{hit.responseId ? "答" : "问"}</span>
          <span className="min-w-0 flex-1"><span className="block truncate text-ink">{hit.snippet}</span><span className="block truncate text-[10px] text-ink-subtle">{purposeLabel[hit.purpose]} · {hit.topicTitle}</span></span>
        </CommandItem>)}
      </CommandGroup>}
    </CommandList>
    {message && <p role="status" className="border-t border-line px-4 py-2 text-xs text-rose-300">{message}</p>}
    <p data-stardust-shortcuts className="flex flex-wrap gap-x-4 gap-y-1 border-t border-line px-4 py-2 text-[10px] text-ink-subtle">
      <span><kbd className="font-sans text-ink-muted">Ctrl+K</kbd> 命令面板</span>
      {STARDUST_CHAT_SHORTCUTS.map(([keys, label]) => <span key={keys}><kbd className="font-sans text-ink-muted">{keys}</kbd> {label}</span>)}
    </p>
  </CommandDialog>;
}
