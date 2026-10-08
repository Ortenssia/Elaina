import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { commandBus, type ModelCatalogSnapshot } from "./commandBus";
import { listenObjectEvents } from "./eventBus";
import { normalizeStardustConfig, type ModelRoute, type ProviderConfig } from "./tts";
import { connectionKey, matchingCatalog, modelCatalogSourceId } from "./settings/modelCatalogState";
import type { ModelChoiceGroup } from "./settings/modelRoutePolicy";
import {
  activeStardustChatPath, isStardustChatResponseActive, movePinnedStardustChatTopic, orderStardustChatTopics as order,
  reopenStardustChatTopic, stardustChatContinuation, stardustChatModelRoute,
  type StardustAssistantPreset, type StardustChatAccepted, type StardustChatModelRoute, type StardustChatPurpose, type StardustChatToolDecision, type StardustChatToolInfo,
  type StardustChatTopic, type StardustChatTopicSummary,
} from "./stardustChatTypes";
import { applyStardustChatEvent, applyStardustChatToolEvent, parseStardustChatEvent, parseStardustChatToolEvent, type StardustChatResponseEvent, type StardustChatToolEvent } from "./stardustChatEvents";
import { useStardustChatSources } from "./useStardustChatSources";
import { stardustWorkspaceOwner, type StardustAssistantCatalog } from "./stardustWorkspaceTypes";

const summary = (topic: StardustChatTopic): StardustChatTopicSummary => ({
  id: topic.id, purpose: topic.purpose, title: topic.title, revision: topic.revision,
  assistantId: topic.assistantId,
  createdAt: topic.createdAt, updatedAt: topic.updatedAt,
  pinnedPosition: topic.pinnedPosition ?? null, openedAt: topic.openedAt ?? null, exchangeCount: topic.exchanges.length,
  activeResponses: topic.exchanges.flatMap((exchange) => exchange.responses).filter(isStardustChatResponseActive).length,
});
// Pinning keeps the topic revision, so a topic read cannot tell an older pin
// state from a newer one. The list owns pin state: only list reads and pin or
// reorder results change it.
const upsert = (topics: StardustChatTopicSummary[], next: StardustChatTopicSummary) => {
  const known = topics.find((item) => item.id === next.id);
  return order([...topics.filter((item) => item.id !== next.id), known ? { ...next, pinnedPosition: known.pinnedPosition, openedAt: known.openedAt } : next]);
};
const merge = (previous: StardustChatTopicSummary[], next: StardustChatTopicSummary[]) => order(next.map((item) => {
  const known = previous.find((candidate) => candidate.id === item.id);
  return known && known.revision > item.revision ? { ...known, pinnedPosition: item.pinnedPosition, openedAt: item.openedAt } : item;
}));
/** Pause after the last keystroke before the composer text is saved as the topic draft. */
const DRAFT_DELAY_MS = 600;
const MAX_PENDING_EVENTS = 128;
const hasResponse = (topic: StardustChatTopic, exchangeId: string, responseId: string) =>
  topic.exchanges.some((exchange) => exchange.id === exchangeId && exchange.responses.some((response) => response.id === responseId));
const modelChoices = (models: readonly ModelRoute[]) => {
  const choices = models.map(stardustChatModelRoute);
  if (choices.length < 1 || choices.length > 4 || choices.some((route) => !route.provider.trim() || !route.model.trim())) throw new Error("请选择 1–4 个模型。");
  if (new Set(choices.map((route) => `${route.provider}\n${route.model}`)).size !== choices.length) throw new Error("同一提供方的同一模型只能选择一次。");
  return choices;
};

export function useStardustChat(purpose: StardustChatPurpose, catalog: StardustAssistantCatalog | null, onBusyChange?: (busy: boolean) => void, options: { autoReopen?: boolean; persistDrafts?: boolean } = {}) {
  const autoReopen = options.autoReopen ?? true;
  const persistDrafts = options.persistDrafts ?? true;
  const [topics, setTopics] = useState<StardustChatTopicSummary[]>([]);
  const [topic, setTopic] = useState<StardustChatTopic | null>(null);
  const sources = useStardustChatSources(topic?.id);
  const [input, setInput] = useState("");
  const [models, setModels] = useState<ModelRoute[]>([]);
  const [sourceLanguage, setSourceLanguage] = useState("auto");
  const [targetLanguage, setTargetLanguage] = useState("zh");
  const [groups, setGroups] = useState<ModelChoiceGroup[]>([]);
  const [toolCatalog, setToolCatalog] = useState<StardustChatToolInfo[]>([]);
  const [assistantPresets, setAssistantPresets] = useState<StardustAssistantPreset[]>([]);
  // Tools turned off for the following sends, by topic; a reload turns them on.
  const [toolsOff, setToolsOff] = useState<Record<string, string[]>>({});
  const [deciding, setDeciding] = useState<string[]>([]);
  const decisionLocks = useRef(new Set<string>());
  const [loading, setLoading] = useState(true);
  const [mutationBusy, setMutationBusy] = useState(false);
  const [cancelling, setCancelling] = useState<string[]>([]);
  const [listenerReady, setListenerReady] = useState(false);
  const [optionsReady, setOptionsReady] = useState(false);
  const [message, setMessage] = useState("");
  const alive = useRef(true);
  const generation = useRef(0);
  const activeId = useRef("");
  const topicRef = useRef(topic);
  const inputRef = useRef(input);
  const draftInputs = useRef(new Map<string, string>());
  // The draft the server holds per loaded topic; null when unknown after a failed send.
  const savedDrafts = useRef(new Map<string, string | null>());
  const sendingDrafts = useRef(new Set<string>());
  const draftTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const draftChain = useRef<Promise<void>>(Promise.resolve());
  // A topic or message requested from outside the view (the command palette).
  const opening = useRef<{ topicId: string; exchangeId?: string; responseId?: string } | null>(null);
  const [focus, setFocus] = useState<{ exchangeId: string; at: number } | null>(null);
  const [, setOpenings] = useState(0);
  const pendingEvents = useRef(new Map<string, StardustChatResponseEvent>());
  const pendingToolEvents = useRef(new Map<string, StardustChatToolEvent>());
  const readRevision = useRef(0);
  const listRevision = useRef(0);
  const optionsRevision = useRef(0);
  const mutationLock = useRef(false);
  const cancelLocks = useRef(new Set<string>());
  const listTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const catalogRef = useRef(catalog), busyCallback = useRef(onBusyChange);
  catalogRef.current = catalog; busyCallback.current = onBusyChange;
  inputRef.current = input;
  const owns = useCallback((item: StardustChatTopicSummary | StardustChatTopic) => {
    const value = catalogRef.current;
    return !!value && stardustWorkspaceOwner(item.assistantId, value.assistants.map((space) => space.id)) === value.selectedId;
  }, []);

  // Draft writes run one at a time, so a later edit never lands before an earlier one.
  const persistDraft = useCallback((id: string, text: string) => {
    if (!persistDrafts) return;
    if (sendingDrafts.current.has(id) || !savedDrafts.current.has(id) || savedDrafts.current.get(id) === text) return;
    const previous = savedDrafts.current.get(id)!;
    savedDrafts.current.set(id, text);
    draftChain.current = draftChain.current.then(() => commandBus.saveStardustChatDraft(id, text).then(() => undefined, (error) => {
      if (savedDrafts.current.get(id) === text) savedDrafts.current.set(id, previous);
      if (alive.current && activeId.current === id) setMessage(`草稿保存失败：${String(error)}`);
    }));
  }, [persistDrafts]);
  const cancelDraft = useCallback(() => {
    if (draftTimer.current) clearTimeout(draftTimer.current);
    draftTimer.current = null;
  }, []);
  const scheduleDraft = useCallback((id: string) => {
    cancelDraft();
    draftTimer.current = setTimeout(() => {
      draftTimer.current = null;
      if (activeId.current === id) persistDraft(id, inputRef.current);
    }, DRAFT_DELAY_MS);
  }, [cancelDraft, persistDraft]);
  /** Saves the active topic's composer text now, before it stops being active. */
  const flushDraft = useCallback(() => {
    cancelDraft();
    if (activeId.current) persistDraft(activeId.current, inputRef.current);
  }, [cancelDraft, persistDraft]);
  const markOpened = useCallback((id: string) => {
    commandBus.openStardustChatTopic(id).catch((error) => {
      if (alive.current && activeId.current === id) setMessage(`话题打开记录保存失败：${String(error)}`);
    });
  }, []);

  const adopt = useCallback((next: StardustChatTopic, resetChoices = false) => {
    if (!alive.current || next.id !== activeId.current || next.purpose !== purpose || !owns(next)) return;
    const current = topicRef.current;
    if (current?.id === next.id && current.revision > next.revision) return;
    let merged = next;
    for (const [key, event] of pendingEvents.current) {
      if (event.topicId !== next.id || !hasResponse(merged, event.exchangeId, event.responseId)) continue;
      merged = applyStardustChatEvent(merged, event);
      pendingEvents.current.delete(key);
    }
    for (const [key, event] of pendingToolEvents.current) {
      if (event.topicId !== next.id || !hasResponse(merged, event.exchangeId, event.responseId)) continue;
      merged = applyStardustChatToolEvent(merged, event);
      pendingToolEvents.current.delete(key);
    }
    topicRef.current = merged;
    setTopic(merged);
    setTopics((previous) => upsert(previous, summary(merged)));
    if (resetChoices) {
      if (!savedDrafts.current.has(merged.id)) savedDrafts.current.set(merged.id, merged.draft ?? "");
      if (!draftInputs.current.has(merged.id)) setInput(merged.draft ?? "");
      const shown = activeStardustChatPath(merged), last = shown[shown.length - 1];
      setModels((last?.responses.length ? last.responses.map((answer) => answer.route) : merged.settings.models).map((route) => ({ ...route })));
      setSourceLanguage(last?.languages?.sourceLanguage ?? merged.settings.sourceLanguage);
      setTargetLanguage(last?.languages?.targetLanguage ?? merged.settings.targetLanguage);
    }
  }, [purpose, owns]);

  const refreshTopic = useCallback(async (id: string = activeId.current, resetChoices = false) => {
    if (!id) return;
    const revision = ++readRevision.current;
    const requestedGeneration = generation.current;
    try {
      const next = await commandBus.getStardustChatTopic(id);
      if (alive.current && requestedGeneration === generation.current && revision === readRevision.current && activeId.current === id) adopt(next, resetChoices);
    } catch (error) {
      if (alive.current && requestedGeneration === generation.current && revision === readRevision.current && activeId.current === id) setMessage(`话题读取失败：${String(error)}`);
    } finally {
      if (alive.current && requestedGeneration === generation.current && revision === readRevision.current) setLoading(false);
    }
  }, [adopt]);

  const selectTopic = useCallback((id: string) => {
    if (mutationLock.current) return;
    flushDraft();
    if (activeId.current) draftInputs.current.set(activeId.current, inputRef.current);
    activeId.current = id;
    topicRef.current = null;
    setTopic(null);
    setInput(draftInputs.current.get(id) ?? "");
    setMessage("");
    setLoading(true);
    markOpened(id);
    void refreshTopic(id, true);
  }, [flushDraft, markOpened, refreshTopic]);

  const refreshList = useCallback(async () => {
    if (!catalogRef.current) return;
    const revision = ++listRevision.current;
    const requestedGeneration = generation.current;
    try {
      const next = await commandBus.getStardustChatTopics(purpose);
      if (!alive.current || requestedGeneration !== generation.current || revision !== listRevision.current) return;
      const visible = next.filter((item) => item.purpose === purpose && owns(item));
      setTopics((previous) => merge(previous, visible));
      if (activeId.current && !visible.some((item) => item.id === activeId.current)) {
        cancelDraft();
        draftInputs.current.set(activeId.current, inputRef.current);
        ++readRevision.current; activeId.current = ""; topicRef.current = null;
        setTopic(null); setInput("");
      }
      const wanted = visible.find((item) => item.id === opening.current?.topicId);
      const reopen = wanted ?? (autoReopen ? reopenStardustChatTopic(visible) : undefined);
      if (reopen && (!activeId.current || (wanted && activeId.current !== wanted.id))) selectTopic(reopen.id);
      else if (!activeId.current) setLoading(false);
    } catch (error) {
      if (alive.current && requestedGeneration === generation.current && revision === listRevision.current) {
        setMessage(`话题列表读取失败：${String(error)}`);
        setLoading(false);
      }
    }
  }, [purpose, selectTopic, owns, cancelDraft, autoReopen]);

  const loadOptions = useCallback(async () => {
    const revision = ++optionsRevision.current;
    const requestedGeneration = generation.current;
    setOptionsReady(false);
    try {
      const [config, catalog, tools, presets] = await Promise.all([commandBus.getRuntimeConfig(), commandBus.getModelCatalog(), commandBus.getStardustChatToolCatalog(), commandBus.getStardustAssistantPresets()]);
      const identities = await Promise.all(Object.entries(config.providers).map(async ([id, connection]) =>
        [id, { key: connectionKey(connection), id: await modelCatalogSourceId(connection) }] as const,
      ));
      if (!alive.current || requestedGeneration !== generation.current || revision !== optionsRevision.current) return;
      setOptionsReady(true);
      const identity = Object.fromEntries(identities);
      setToolCatalog(tools);
      setAssistantPresets(presets);
      setGroups(Object.entries(config.providers).map(([id, connection]: [string, ProviderConfig]) => ({
        provider: id, models: (matchingCatalog((catalog as ModelCatalogSnapshot).providers[id], connection, identity[id])?.models ?? []).map((model) => ({
          id: model.id, warning: model.capabilities.includes("capability.text_generation") ? undefined : "可能不支持文本生成",
        })),
      })));
      if (!activeId.current) {
        const defaults = normalizeStardustConfig(config.stardust).workbench;
        const assistant = catalogRef.current?.assistants.find((item) => item.id === catalogRef.current?.selectedId);
        setModels((purpose === "chat" ? assistant?.settings.models ?? defaults.chat.defaultModels : defaults.translation.defaultModels).map((route) => ({ ...route })));
        setSourceLanguage(defaults.translation.sourceLanguage);
        setTargetLanguage(defaults.translation.targetLanguage);
      }
    } catch (error) {
      if (alive.current && requestedGeneration === generation.current && revision === optionsRevision.current) setMessage(`模型设置读取失败：${String(error)}`);
    }
  }, [purpose]);

  useEffect(() => {
    alive.current = true;
    ++generation.current;
    mutationLock.current = false; setMutationBusy(false);
    const currentGeneration = generation.current;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    setListenerReady(false);
    void listenObjectEvents((envelope) => {
      const toolEvent = parseStardustChatToolEvent(envelope);
      if (toolEvent) {
        if (toolEvent.workspace !== purpose || disposed || currentGeneration !== generation.current || activeId.current !== toolEvent.topicId) return;
        const current = topicRef.current;
        if (current?.id === toolEvent.topicId && hasResponse(current, toolEvent.exchangeId, toolEvent.responseId)) {
          const next = applyStardustChatToolEvent(current, toolEvent);
          if (next !== current) { topicRef.current = next; setTopic(next); }
        } else {
          const key = `${toolEvent.topicId}\n${toolEvent.exchangeId}\n${toolEvent.responseId}\n${toolEvent.call.id}`;
          const previous = pendingToolEvents.current.get(key);
          if (!previous || previous.call.seq < toolEvent.call.seq) pendingToolEvents.current.set(key, toolEvent);
          if (pendingToolEvents.current.size > MAX_PENDING_EVENTS) {
            pendingToolEvents.current.delete(pendingToolEvents.current.keys().next().value!);
            void refreshTopic();
          }
        }
        return;
      }
      const event = parseStardustChatEvent(envelope);
      if (!event || event.workspace !== purpose || disposed || currentGeneration !== generation.current) return;
      if (event.topicId === activeId.current) {
        const current = topicRef.current;
        if (current?.id === event.topicId && current.exchanges.some((exchange) => exchange.id === event.exchangeId && exchange.responses.some((answer) => answer.id === event.responseId))) {
          const next = applyStardustChatEvent(current, event);
          if (next !== current) {
            topicRef.current = next;
            setTopic(next);
            setTopics((previous) => upsert(previous, summary(next)));
          }
        } else {
          const key = `${event.topicId}\n${event.exchangeId}\n${event.responseId}\n${event.provider}\n${event.model}`;
          const previous = pendingEvents.current.get(key);
          if (!previous || previous.seq < event.seq) pendingEvents.current.set(key, event);
          if (pendingEvents.current.size > MAX_PENDING_EVENTS) { pendingEvents.current.delete(pendingEvents.current.keys().next().value!); void refreshTopic(); }
        }
        if (event.status !== "running" && event.status !== "queued") void refreshTopic();
      }
      if (event.status !== "running" && event.status !== "queued") {
        if (listTimer.current) clearTimeout(listTimer.current);
        listTimer.current = setTimeout(() => { listTimer.current = null; void refreshList(); }, 100);
      }
    }).then((cleanup) => {
      if (disposed) cleanup();
      else { unlisten = cleanup; setListenerReady(true); }
    }).catch((error) => { if (!disposed) setMessage(`流式事件连接失败：${String(error)}`); });
    void refreshList();
    void loadOptions();
    return () => {
      flushDraft();
      disposed = true;
      alive.current = false;
      ++generation.current;
      ++readRevision.current;
      ++listRevision.current;
      ++optionsRevision.current;
      if (listTimer.current) clearTimeout(listTimer.current);
      unlisten?.();
      busyCallback.current?.(false);
    };
  }, [loadOptions, purpose, refreshList, refreshTopic, flushDraft]);

  const assistantId = catalog?.selectedId ?? "";
  const assistantMembership = catalog?.assistants.map((item) => item.id).sort().join("\n") ?? "";
  useEffect(() => { if (assistantMembership) void refreshList(); }, [assistantMembership, refreshList]);
  useEffect(() => {
    const id = activeId.current;
    if (id && savedDrafts.current.get(id) !== input) scheduleDraft(id);
  }, [input, scheduleDraft]);
  useEffect(() => {
    flushDraft();
    if (activeId.current) draftInputs.current.set(activeId.current, inputRef.current);
    ++readRevision.current; ++listRevision.current;
    pendingEvents.current.clear(); pendingToolEvents.current.clear();
    activeId.current = ""; topicRef.current = null;
    setTopic(null); setTopics([]); setInput(""); setLoading(true);
    if (assistantId) { void refreshList(); void loadOptions(); }
  }, [assistantId, loadOptions, refreshList, flushDraft]);

  const perform = async (action: (requestedGeneration: number) => Promise<void>) => {
    if (mutationLock.current) return false;
    mutationLock.current = true;
    busyCallback.current?.(true);
    setMutationBusy(true);
    setMessage("");
    const requestedGeneration = generation.current;
    let completed = false;
    try { await action(requestedGeneration); completed = true; }
    catch (error) { if (alive.current && requestedGeneration === generation.current) setMessage(String(error)); }
    finally { if (requestedGeneration === generation.current) { mutationLock.current = false; busyCallback.current?.(cancelLocks.current.size > 0); if (alive.current) setMutationBusy(false); } }
    return completed;
  };

  const create = () => perform(async (requestedGeneration) => {
    const value = catalogRef.current, assistant = value?.assistants.find((item) => item.id === value.selectedId);
    if (!assistant) throw new Error("请先读取助手设置。");
    const next = await commandBus.createStardustChatTopic(purpose, purpose === "chat" ? "新话题" : "新翻译", undefined, assistant.id, assistant.revision);
    if (!alive.current || requestedGeneration !== generation.current) return;
    if (!next.id || next.purpose !== purpose || next.assistantId !== assistant.id || !owns(next)) throw new Error("话题标识不匹配，请重新读取记录。");
    flushDraft();
    if (activeId.current) draftInputs.current.set(activeId.current, inputRef.current);
    ++listRevision.current;
    ++readRevision.current;
    activeId.current = next.id;
    topicRef.current = null;
    setInput("");
    setLoading(false);
    adopt(next, true);
    markOpened(next.id);
  });
  const rename = (title: string) => perform(async (requestedGeneration) => {
    const id = activeId.current;
    if (!id || !title.trim()) return;
    const next = await commandBus.renameStardustChatTopic(id, title.trim());
    if (!alive.current || requestedGeneration !== generation.current || activeId.current !== id) return;
    adopt(next);
    void refreshList();
  });
  const remove = () => perform(async (requestedGeneration) => {
    const id = activeId.current;
    if (!id) return;
    const result = await commandBus.deleteStardustChatTopic(id);
    if (!alive.current || requestedGeneration !== generation.current || activeId.current !== id) return;
    if (!result.success || !result.deleted) throw new Error("话题未删除，请重新读取记录后重试。");
    cancelDraft();
    ++readRevision.current;
    ++listRevision.current;
    activeId.current = "";
    topicRef.current = null;
    draftInputs.current.delete(id);
    savedDrafts.current.delete(id);
    setTopic(null);
    setInput("");
    setTopics((previous) => previous.filter((item) => item.id !== id));
    void refreshList();
  });
  const selectResponse = (exchangeId: string, responseId: string) => perform(async (requestedGeneration) => {
    const id = activeId.current;
    if (!id) return;
    const next = await commandBus.selectStardustChatResponse(id, exchangeId, responseId);
    if (!alive.current || requestedGeneration !== generation.current || activeId.current !== id) return;
    adopt(next);
  });
  const adoptList = (next: StardustChatTopicSummary[]) => {
    ++listRevision.current;
    setTopics((previous) => merge(previous, next.filter((item) => item.purpose === purpose && owns(item))));
  };
  const pin = (id: string, pinned: boolean) => perform(async (requestedGeneration) => {
    const next = await commandBus.pinStardustChatTopic(id, pinned);
    if (alive.current && requestedGeneration === generation.current) adoptList(next);
  });
  /** Moves a pinned topic one place up (-1) or down (1) among its assistant's pinned topics. */
  const movePinned = (id: string, offset: -1 | 1) => perform(async (requestedGeneration) => {
    const assistant = catalogRef.current?.selectedId;
    const ids = assistant ? movePinnedStardustChatTopic(topics, assistant, id, offset) : null;
    if (!assistant || !ids) return;
    try {
      const next = await commandBus.reorderStardustChatTopics(assistant, purpose, ids);
      if (alive.current && requestedGeneration === generation.current) adoptList(next);
    } catch (error) {
      if (alive.current && requestedGeneration === generation.current) void refreshList();
      throw error;
    }
  });

  const activeResponses = topic?.exchanges.flatMap((exchange) => exchange.responses).filter(isStardustChatResponseActive) ?? [];
  const path = useMemo(() => (topic ? activeStardustChatPath(topic) : []), [topic]);
  const continuation = stardustChatContinuation(path);
  const selectionRequired = continuation.choiceRequired;
  const busyTopic = (current: StardustChatTopic) => !listenerReady || current.exchanges.some((exchange) => exchange.responses.some(isStardustChatResponseActive));

  /** The next-answer models and sources a send or an edit carries. */
  /** The topic's tools its assistant still allows: what a turn may choose from. */
  const turnTools = useMemo(() => {
    if (purpose !== "chat" || !topic) return [];
    const allowed = catalog?.assistants.find((item) => item.id === (topic.assistantId ?? "default"))?.settings.tools ?? [];
    return (topic.settings.tools ?? []).filter((id) => allowed.includes(id));
  }, [purpose, topic, catalog]);
  const turnOff = topic ? toolsOff[topic.id] ?? [] : [];
  const toggleTurnTool = (id: string) => {
    const topicId = activeId.current;
    if (!topicId) return;
    setToolsOff((previous) => {
      const off = previous[topicId] ?? [];
      return { ...previous, [topicId]: off.includes(id) ? off.filter((tool) => tool !== id) : [...off, id] };
    });
  };
  const outgoing = () => {
    const choices = modelChoices(models);
    const attachmentRefs = sources.attachmentRefs.map((source) => ({ ...source })), noteRefs = sources.noteRefs.map((source) => ({ ...source })), knowledgeBaseRefs = sources.knowledgeBaseRefs.map((source) => ({ ...source }));
    if (attachmentRefs.length > 8 || noteRefs.length > 8 || knowledgeBaseRefs.length > 4) throw new Error("引用数量超过上限，请减少来源后重试。");
    // Every tool on sends no choice, so the topic's full set applies.
    const tools = turnOff.some((id) => turnTools.includes(id)) ? turnTools.filter((id) => !turnOff.includes(id)) : undefined;
    return { choices, attachmentRefs, noteRefs, knowledgeBaseRefs, tools };
  };
  type Outgoing = ReturnType<typeof outgoing>;
  const dispatch = (current: StardustChatTopic, text: string, request: Outgoing, target: { parentResponseId?: string; editExchangeId?: string }) => commandBus.sendStardustChat({
    topicId: current.id, input: text, models: request.choices, ...target,
    ...(purpose === "translation" ? { languages: { sourceLanguage, targetLanguage } } : {}),
    ...(request.attachmentRefs.length ? { attachmentRefs: request.attachmentRefs } : {}), ...(request.noteRefs.length ? { noteRefs: request.noteRefs } : {}),
    ...(request.knowledgeBaseRefs.length ? { knowledgeBaseRefs: request.knowledgeBaseRefs } : {}),
    ...(request.tools ? { tools: request.tools } : {}),
  });
  /** Rejects an acknowledgement that does not describe exactly the exchange just sent. */
  const checkAccepted = (accepted: StardustChatAccepted, current: StardustChatTopic, text: string, { choices, attachmentRefs, noteRefs, knowledgeBaseRefs, tools }: Outgoing) => {
    const exchange = accepted.topic.exchanges.find((candidate) => candidate.id === accepted.exchangeId);
    if (accepted.topicId !== current.id || accepted.topic.id !== current.id || accepted.topic.purpose !== purpose
      || (accepted.topic.assistantId ?? "default") !== (current.assistantId ?? "default")
      || accepted.revision !== accepted.topic.revision || !exchange || exchange.input !== text
      || accepted.responseIds.length !== choices.length || new Set(accepted.responseIds).size !== choices.length
      || exchange.responses.length !== choices.length || new Set(exchange.responses.map((answer) => answer.id)).size !== choices.length || exchange.responses.some((answer, index) =>
        !accepted.responseIds.includes(answer.id) || answer.route.provider !== choices[index].provider || answer.route.model !== choices[index].model)
      || [...attachmentRefs, ...noteRefs].some((source) => !exchange.contextSnapshot.resources.some((actual) => actual.id === source.id && actual.revision === source.revision))
      || knowledgeBaseRefs.some((source) => !exchange.contextSnapshot.collections.some((actual) => actual.id === source.id && actual.expectedRevision === source.expectedRevision))
      || JSON.stringify(exchange.tools ?? null) !== JSON.stringify(tools ?? null))
      throw new Error("响应标识不匹配，请重新读取话题。");
  };

  const send = () => perform(async (requestedGeneration) => {
    const current = topicRef.current;
    const text = inputRef.current;
    if (!current || !text.trim() || busyTopic(current)) return;
    if (selectionRequired) throw new Error("请先选择一个已完成的回答，再继续对话。");
    const request = outgoing();
    // The append clears the stored draft: earlier draft writes land first, and
    // none is written while the text is in flight.
    cancelDraft();
    sendingDrafts.current.add(current.id);
    let appended = false;
    try {
      await draftChain.current;
      const parent = continuation.parentResponseId;
      const accepted = await dispatch(current, text, request, parent === undefined ? {} : { parentResponseId: parent });
      appended = true;
      if (!alive.current || requestedGeneration !== generation.current || activeId.current !== current.id) return;
      checkAccepted(accepted, current, text, request);
      ++readRevision.current;
      setInput("");
      draftInputs.current.delete(current.id);
      sources.clear();
      adopt(accepted.topic);
      void refreshList();
    } finally {
      sendingDrafts.current.delete(current.id);
      if (savedDrafts.current.has(current.id)) savedDrafts.current.set(current.id, appended ? "" : null);
      if (alive.current && activeId.current === current.id) scheduleDraft(current.id);
    }
  });

  /** Creates one persisted topic and sends explicit text under one mutation lock.
   * Quick Ask keeps its next question outside this hook's per-topic draft. */
  const createAndSend = async (text: string): Promise<StardustChatAccepted | null> => {
    if (!text.trim() || mutationLock.current) return null;
    if (!listenerReady || !optionsReady || loading) { setMessage("正在读取聊天设置，请稍候再提问。"); return null; }
    if (topicRef.current && busyTopic(topicRef.current)) { setMessage("请等待当前回答结束，或先停止回答。"); return null; }
    let result: StardustChatAccepted | null = null;
    await perform(async (requestedGeneration) => {
      const value = catalogRef.current, assistant = value?.assistants.find((item) => item.id === value.selectedId);
      if (!assistant) throw new Error("请先在全局设置中选择快速提问的助手。");
      modelChoices(assistant.settings.models);
      const next = await commandBus.createStardustChatTopic(purpose, "快速提问", undefined, assistant.id, assistant.revision);
      if (!alive.current || requestedGeneration !== generation.current) return;
      if (!next.id || next.purpose !== purpose || next.assistantId !== assistant.id || !owns(next)) throw new Error("话题标识不匹配，请重新读取设置。");
      const request: Outgoing = { choices: modelChoices(next.settings.models), attachmentRefs: [], noteRefs: [], knowledgeBaseRefs: [], tools: undefined };
      flushDraft();
      if (activeId.current) draftInputs.current.set(activeId.current, inputRef.current);
      ++readRevision.current; ++listRevision.current;
      pendingEvents.current.clear(); pendingToolEvents.current.clear();
      activeId.current = next.id; topicRef.current = null;
      setInput(""); setLoading(false);
      adopt(next, true);
      markOpened(next.id);
      sendingDrafts.current.add(next.id);
      let appended = false;
      try {
        await draftChain.current;
        const accepted = await dispatch(next, text, request, {});
        appended = true;
        if (!alive.current || requestedGeneration !== generation.current || activeId.current !== next.id) return;
        checkAccepted(accepted, next, text, request);
        ++readRevision.current;
        savedDrafts.current.set(next.id, ""); draftInputs.current.delete(next.id);
        sources.clear();
        adopt(accepted.topic);
        result = accepted;
        void refreshList();
      } finally {
        sendingDrafts.current.delete(next.id);
        if (savedDrafts.current.has(next.id)) savedDrafts.current.set(next.id, appended ? "" : null);
      }
    });
    return result;
  };
  /** Resends an edited input as a new sibling of `exchangeId`, with the panel's models and sources. */
  const edit = (exchangeId: string, text: string) => perform(async (requestedGeneration) => {
    const current = topicRef.current;
    if (!current || !text.trim() || busyTopic(current)) return;
    const request = outgoing();
    const accepted = await dispatch(current, text, request, { editExchangeId: exchangeId });
    if (!alive.current || requestedGeneration !== generation.current || activeId.current !== current.id) return;
    checkAccepted(accepted, current, text, request);
    ++readRevision.current;
    sources.clear();
    adopt(accepted.topic);
    void refreshList();
  });
  /** Asks `route` for a new answer to an exchange; it becomes the shown answer. */
  const regenerate = (exchangeId: string, route: StardustChatModelRoute) => perform(async (requestedGeneration) => {
    const current = topicRef.current;
    if (!current || busyTopic(current)) return;
    const requested = stardustChatModelRoute(route);
    const accepted = await commandBus.regenerateStardustChat(current.id, exchangeId, requested);
    if (!alive.current || requestedGeneration !== generation.current || activeId.current !== current.id) return;
    const exchange = accepted.topic.exchanges.find((candidate) => candidate.id === exchangeId);
    const answer = exchange?.responses.find((candidate) => candidate.id === accepted.responseIds[0]);
    if (accepted.topicId !== current.id || accepted.topic.id !== current.id || accepted.exchangeId !== exchangeId
      || accepted.responseIds.length !== 1 || accepted.revision !== accepted.topic.revision || !answer
      || answer.route.provider !== requested.provider || answer.route.model !== requested.model || exchange?.selectedResponseId !== answer.id)
      throw new Error("响应标识不匹配，请重新读取话题。");
    ++readRevision.current;
    adopt(accepted.topic);
    void refreshList();
  });
  /** Shows another version of an input: that exchange and its remembered continuation. */
  const selectBranch = (exchangeId: string) => perform(async (requestedGeneration) => {
    const id = activeId.current;
    if (!id) return;
    const next = await commandBus.selectStardustChatBranch(id, exchangeId);
    if (!alive.current || requestedGeneration !== generation.current || activeId.current !== id) return;
    adopt(next);
  });
  /** Deletes an input or an answer with everything that continues it. */
  const deleteMessage = (messageId: string) => perform(async (requestedGeneration) => {
    const id = activeId.current;
    if (!id) return;
    const next = await commandBus.deleteStardustChatMessage(id, messageId);
    if (!alive.current || requestedGeneration !== generation.current || activeId.current !== id) return;
    adopt(next);
    void refreshList();
  });

  /** Shows a topic and, for a message, its branch; the view then scrolls to it. */
  const open = (topicId: string, exchangeId?: string, responseId?: string) => {
    opening.current = { topicId, exchangeId, responseId };
    // Render once more so the request is settled even when nothing else changes.
    setOpenings((count) => count + 1);
    if (activeId.current === topicId) {
      if (!topicRef.current) { setLoading(true); void refreshTopic(topicId, true); }
      return;
    }
    // An external native handoff may be newer than our cached list. Read its
    // concrete topic directly; adopt still verifies purpose and ownership.
    ++listRevision.current;
    selectTopic(topicId);
  };
  useEffect(() => {
    const request = opening.current;
    if (!request || !topic || topic.id !== request.topicId || loading || mutationBusy) return;
    opening.current = null;
    const exchange = topic.exchanges.find((item) => item.id === request.exchangeId);
    if (!exchange) return;
    const shown = path.some((item) => item.id === exchange.id) && (!request.responseId || exchange.selectedResponseId === request.responseId);
    const switching = shown ? Promise.resolve(true) : request.responseId ? selectResponse(exchange.id, request.responseId) : selectBranch(exchange.id);
    void switching.then((ok) => { if (ok && alive.current) setFocus({ exchangeId: exchange.id, at: Date.now() }); });
  });

  const cancel = async (exchangeId: string, responseId?: string) => {
    const id = activeId.current;
    if (!id) return;
    const key = `${id}/${exchangeId}/${responseId ?? "all"}`;
    if (cancelLocks.current.has(key)) return;
    cancelLocks.current.add(key);
    busyCallback.current?.(true);
    setCancelling(Array.from(cancelLocks.current));
    const requestedGeneration = generation.current;
    try {
      const next = await commandBus.cancelStardustChat(id, exchangeId, responseId);
      if (alive.current && requestedGeneration === generation.current && activeId.current === id) adopt(next);
    } catch (error) {
      if (alive.current && requestedGeneration === generation.current && activeId.current === id) setMessage(`停止失败：${String(error)}`);
    } finally {
      cancelLocks.current.delete(key);
      if (alive.current && requestedGeneration === generation.current) { setCancelling(Array.from(cancelLocks.current)); busyCallback.current?.(mutationLock.current || cancelLocks.current.size > 0); }
    }
  };
  const cancelAll = async () => {
    const current = topicRef.current;
    if (!current) return;
    await Promise.all(current.exchanges.filter((exchange) => exchange.responses.some(isStardustChatResponseActive)).map((exchange) => cancel(exchange.id)));
  };
  /** Answers a tool call that waits for approval; the call's events update the view. */
  const decideTool = async (responseId: string, toolId: string, decision: StardustChatToolDecision) => {
    const id = activeId.current;
    if (!id || decisionLocks.current.has(toolId)) return;
    decisionLocks.current.add(toolId);
    setDeciding(Array.from(decisionLocks.current));
    const requestedGeneration = generation.current;
    try {
      await commandBus.decideStardustChatTool(id, responseId, toolId, decision);
    } catch (error) {
      if (alive.current && requestedGeneration === generation.current) setMessage(`工具审批失败：${String(error)}`);
    } finally {
      decisionLocks.current.delete(toolId);
      if (alive.current && requestedGeneration === generation.current) setDeciding(Array.from(decisionLocks.current));
    }
  };
  const reload = () => { void refreshList(); void loadOptions(); void refreshTopic(); };

  return {
    topics, topic, input, setInput, models, setModels, sourceLanguage, setSourceLanguage,
    targetLanguage, setTargetLanguage, groups, loading, mutationBusy, listenerReady, optionsReady, message,
    activeResponses, selectionRequired, cancelling, create, selectTopic, rename, remove,
    selectResponse, send, createAndSend, cancel, cancelAll, reload, sources, pin, movePinned,
    path, edit, regenerate, selectBranch, deleteMessage, open, focus, toolCatalog, assistantPresets, decideTool, deciding,
    turnTools, turnOff, toggleTurnTool,
  };
}

/** The chat state and actions one chat or translation view works with. */
export type StardustChat = ReturnType<typeof useStardustChat>;
