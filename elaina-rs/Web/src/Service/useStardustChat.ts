import { useCallback, useEffect, useRef, useState } from "react";
import { commandBus, type ModelCatalogSnapshot } from "./commandBus";
import { listenObjectEvents } from "./eventBus";
import { normalizeStardustConfig, type ModelRoute, type ProviderConfig } from "./tts";
import { connectionKey, matchingCatalog, modelCatalogSourceId } from "./settings/modelCatalogState";
import type { ModelChoiceGroup } from "./settings/modelRoutePolicy";
import {
  isStardustChatResponseActive, stardustChatModelRoute,
  type StardustChatPurpose, type StardustChatThread, type StardustChatThreadSummary,
} from "./stardustChatTypes";
import { applyStardustChatEvent, parseStardustChatEvent, type StardustChatResponseEvent } from "./stardustChatEvents";
import { useStardustChatSources } from "./useStardustChatSources";
import { stardustWorkspaceOwner, type StardustChatWorkspaceCatalog } from "./stardustWorkspaceTypes";

const summary = (thread: StardustChatThread): StardustChatThreadSummary => ({
  id: thread.id, purpose: thread.purpose, title: thread.title, revision: thread.revision,
  workspaceId: thread.workspaceId,
  createdAt: thread.createdAt, updatedAt: thread.updatedAt, exchangeCount: thread.exchanges.length,
  activeResponses: thread.exchanges.flatMap((exchange) => exchange.responses).filter(isStardustChatResponseActive).length,
});
const order = (threads: StardustChatThreadSummary[]) => [...threads].sort((a, b) => b.updatedAt.localeCompare(a.updatedAt));

export function useStardustChat(purpose: StardustChatPurpose, catalog: StardustChatWorkspaceCatalog | null, onBusyChange?: (busy: boolean) => void) {
  const [threads, setThreads] = useState<StardustChatThreadSummary[]>([]);
  const [thread, setThread] = useState<StardustChatThread | null>(null);
  const sources = useStardustChatSources(thread?.id);
  const [input, setInput] = useState("");
  const [models, setModels] = useState<ModelRoute[]>([]);
  const [sourceLanguage, setSourceLanguage] = useState("auto");
  const [targetLanguage, setTargetLanguage] = useState("zh");
  const [parentChoice, setParentChoice] = useState<string | undefined>();
  const [groups, setGroups] = useState<ModelChoiceGroup[]>([]);
  const [loading, setLoading] = useState(true);
  const [mutationBusy, setMutationBusy] = useState(false);
  const [cancelling, setCancelling] = useState<string[]>([]);
  const [listenerReady, setListenerReady] = useState(false);
  const [message, setMessage] = useState("");
  const alive = useRef(true);
  const generation = useRef(0);
  const activeId = useRef("");
  const threadRef = useRef(thread);
  const inputRef = useRef(input);
  const draftInputs = useRef(new Map<string, string>());
  const pendingEvents = useRef(new Map<string, StardustChatResponseEvent>());
  const readRevision = useRef(0);
  const listRevision = useRef(0);
  const optionsRevision = useRef(0);
  const mutationLock = useRef(false);
  const cancelLocks = useRef(new Set<string>());
  const listTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const catalogRef = useRef(catalog), busyCallback = useRef(onBusyChange);
  catalogRef.current = catalog; busyCallback.current = onBusyChange;
  inputRef.current = input;
  const owns = useCallback((item: StardustChatThreadSummary | StardustChatThread) => {
    const value = catalogRef.current;
    return !!value && stardustWorkspaceOwner(item.workspaceId, value.workspaces.map((space) => space.id)) === value.selectedId;
  }, []);

  const adopt = useCallback((next: StardustChatThread, resetChoices = false) => {
    if (!alive.current || next.id !== activeId.current || next.purpose !== purpose || !owns(next)) return;
    const current = threadRef.current;
    if (current?.id === next.id && current.revision > next.revision) return;
    let merged = next;
    for (const [key, event] of pendingEvents.current) {
      if (event.threadId !== next.id) continue;
      merged = applyStardustChatEvent(merged, event);
      pendingEvents.current.delete(key);
    }
    threadRef.current = merged;
    setThread(merged);
    setThreads((previous) => order([...previous.filter((item) => item.id !== merged.id), summary(merged)]));
    if (resetChoices) {
      const last = merged.exchanges[merged.exchanges.length - 1];
      setModels((last?.responses.length ? last.responses.map((answer) => answer.route) : merged.settings.models).map((route) => ({ ...route })));
      setSourceLanguage(last?.languages?.sourceLanguage ?? merged.settings.sourceLanguage);
      setTargetLanguage(last?.languages?.targetLanguage ?? merged.settings.targetLanguage);
      setParentChoice(undefined);
    }
  }, [purpose, owns]);

  const refreshThread = useCallback(async (id: string = activeId.current, resetChoices = false) => {
    if (!id) return;
    const revision = ++readRevision.current;
    const requestedGeneration = generation.current;
    try {
      const next = await commandBus.getStardustChatThread(id);
      if (alive.current && requestedGeneration === generation.current && revision === readRevision.current && activeId.current === id) adopt(next, resetChoices);
    } catch (error) {
      if (alive.current && requestedGeneration === generation.current && revision === readRevision.current && activeId.current === id) setMessage(`会话读取失败：${String(error)}`);
    } finally {
      if (alive.current && requestedGeneration === generation.current && revision === readRevision.current) setLoading(false);
    }
  }, [adopt]);

  const selectThread = useCallback((id: string) => {
    if (mutationLock.current) return;
    if (activeId.current) draftInputs.current.set(activeId.current, inputRef.current);
    activeId.current = id;
    threadRef.current = null;
    setThread(null);
    setInput(draftInputs.current.get(id) ?? "");
    setMessage("");
    setLoading(true);
    setParentChoice(undefined);
    void refreshThread(id, true);
  }, [refreshThread]);

  const refreshList = useCallback(async () => {
    if (!catalogRef.current) return;
    const revision = ++listRevision.current;
    const requestedGeneration = generation.current;
    try {
      const next = await commandBus.getStardustChatThreads(purpose);
      if (!alive.current || requestedGeneration !== generation.current || revision !== listRevision.current) return;
      const visible = next.filter((item) => item.purpose === purpose && owns(item));
      setThreads((previous) => order(visible.map((item) => {
        const known = previous.find((candidate) => candidate.id === item.id);
        return known && known.revision > item.revision ? known : item;
      })));
      if (activeId.current && !visible.some((item) => item.id === activeId.current)) {
        draftInputs.current.set(activeId.current, inputRef.current);
        ++readRevision.current; activeId.current = ""; threadRef.current = null;
        setThread(null); setInput(""); setParentChoice(undefined);
      }
      if (!activeId.current && visible.length) selectThread(visible[0].id);
      else if (!activeId.current) setLoading(false);
    } catch (error) {
      if (alive.current && requestedGeneration === generation.current && revision === listRevision.current) {
        setMessage(`会话列表读取失败：${String(error)}`);
        setLoading(false);
      }
    }
  }, [purpose, selectThread, owns]);

  const loadOptions = useCallback(async () => {
    const revision = ++optionsRevision.current;
    const requestedGeneration = generation.current;
    try {
      const [config, catalog] = await Promise.all([commandBus.getRuntimeConfig(), commandBus.getModelCatalog()]);
      const identities = await Promise.all(Object.entries(config.providers).map(async ([id, connection]) =>
        [id, { key: connectionKey(connection), id: await modelCatalogSourceId(connection) }] as const,
      ));
      if (!alive.current || requestedGeneration !== generation.current || revision !== optionsRevision.current) return;
      const identity = Object.fromEntries(identities);
      setGroups(Object.entries(config.providers).map(([id, connection]: [string, ProviderConfig]) => ({
        provider: id, models: (matchingCatalog((catalog as ModelCatalogSnapshot).providers[id], connection, identity[id])?.models ?? []).map((model) => ({
          id: model.id, warning: model.capabilities.includes("capability.text_generation") ? undefined : "可能不支持文本生成",
        })),
      })));
      if (!activeId.current) {
        const defaults = normalizeStardustConfig(config.stardust).workbench;
        const workspace = catalogRef.current?.workspaces.find((item) => item.id === catalogRef.current?.selectedId);
        setModels((purpose === "chat" ? workspace?.settings.models ?? defaults.chat.defaultModels : defaults.translation.defaultModels).map((route) => ({ ...route })));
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
      const event = parseStardustChatEvent(envelope);
      if (!event || event.workspace !== purpose || disposed || currentGeneration !== generation.current) return;
      if (event.threadId === activeId.current) {
        const current = threadRef.current;
        if (current?.id === event.threadId && current.exchanges.some((exchange) => exchange.id === event.exchangeId && exchange.responses.some((answer) => answer.id === event.responseId))) {
          const next = applyStardustChatEvent(current, event);
          if (next !== current) {
            threadRef.current = next;
            setThread(next);
            setThreads((previous) => order([...previous.filter((item) => item.id !== next.id), summary(next)]));
          }
        } else {
          const key = `${event.threadId}\n${event.exchangeId}\n${event.responseId}\n${event.provider}\n${event.model}`;
          const previous = pendingEvents.current.get(key);
          if (!previous || previous.seq < event.seq) pendingEvents.current.set(key, event);
          if (pendingEvents.current.size > 32) pendingEvents.current.delete(pendingEvents.current.keys().next().value!);
        }
        if (event.status !== "running" && event.status !== "queued") void refreshThread();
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
  }, [loadOptions, purpose, refreshList, refreshThread]);

  const workspaceId = catalog?.selectedId ?? "";
  const workspaceMembership = catalog?.workspaces.map((item) => item.id).sort().join("\n") ?? "";
  useEffect(() => { if (workspaceMembership) void refreshList(); }, [workspaceMembership, refreshList]);
  useEffect(() => {
    if (activeId.current) draftInputs.current.set(activeId.current, inputRef.current);
    ++readRevision.current; ++listRevision.current;
    activeId.current = ""; threadRef.current = null;
    setThread(null); setThreads([]); setInput(""); setParentChoice(undefined); setLoading(true);
    if (workspaceId) { void refreshList(); void loadOptions(); }
  }, [workspaceId, loadOptions, refreshList]);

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
    const value = catalogRef.current, workspace = value?.workspaces.find((item) => item.id === value.selectedId);
    if (!workspace) throw new Error("请先读取聊天区设置。");
    const next = await commandBus.createStardustChatThread(purpose, purpose === "chat" ? "新对话" : "新翻译", undefined, workspace.id, workspace.revision);
    if (!alive.current || requestedGeneration !== generation.current) return;
    if (!next.id || next.purpose !== purpose || next.workspaceId !== workspace.id || !owns(next)) throw new Error("会话标识不匹配，请重新读取记录。");
    if (activeId.current) draftInputs.current.set(activeId.current, inputRef.current);
    ++listRevision.current;
    ++readRevision.current;
    activeId.current = next.id;
    threadRef.current = null;
    setInput("");
    setLoading(false);
    adopt(next, true);
  });
  const rename = (title: string) => perform(async (requestedGeneration) => {
    const id = activeId.current;
    if (!id || !title.trim()) return;
    const next = await commandBus.renameStardustChatThread(id, title.trim());
    if (!alive.current || requestedGeneration !== generation.current || activeId.current !== id) return;
    adopt(next);
    void refreshList();
  });
  const remove = () => perform(async (requestedGeneration) => {
    const id = activeId.current;
    if (!id) return;
    const result = await commandBus.deleteStardustChatThread(id);
    if (!alive.current || requestedGeneration !== generation.current || activeId.current !== id) return;
    if (!result.success || !result.deleted) throw new Error("会话未删除，请重新读取记录后重试。");
    ++readRevision.current;
    ++listRevision.current;
    activeId.current = "";
    threadRef.current = null;
    draftInputs.current.delete(id);
    setThread(null);
    setInput("");
    setThreads((previous) => previous.filter((item) => item.id !== id));
    void refreshList();
  });
  const selectResponse = (exchangeId: string, responseId: string) => perform(async (requestedGeneration) => {
    const id = activeId.current;
    if (!id) return;
    const next = await commandBus.selectStardustChatResponse(id, exchangeId, responseId);
    if (!alive.current || requestedGeneration !== generation.current || activeId.current !== id) return;
    adopt(next);
    setParentChoice(responseId);
  });

  const activeResponses = thread?.exchanges.flatMap((exchange) => exchange.responses).filter(isStardustChatResponseActive) ?? [];
  const last = thread?.exchanges[thread.exchanges.length - 1];
  const parentResponseId = parentChoice ?? last?.selectedResponseId ?? (last?.responses.length === 1 && last.responses[0].status === "completed" ? last.responses[0].id : undefined) ?? last?.parentResponseId ?? undefined;
  const selectionRequired = !parentChoice && !!last && !last.selectedResponseId && last.responses.length > 1 && last.responses.some((response) => response.status === "completed");

  const send = () => perform(async (requestedGeneration) => {
    const current = threadRef.current;
    const text = inputRef.current;
    if (!current || !text.trim() || !listenerReady || current.exchanges.some((exchange) => exchange.responses.some(isStardustChatResponseActive))) return;
    if (selectionRequired) throw new Error("请先选择一个已完成的回答，再继续对话。");
    const choices = models.map(stardustChatModelRoute);
    if (choices.length < 1 || choices.length > 4 || choices.some((route) => !route.provider.trim() || !route.model.trim())) throw new Error("请选择 1–4 个模型。");
    if (new Set(choices.map((route) => `${route.provider}\n${route.model}`)).size !== choices.length) throw new Error("同一提供方的同一模型只能选择一次。");
    const attachmentRefs = sources.attachmentRefs.map((source) => ({ ...source })), noteRefs = sources.noteRefs.map((source) => ({ ...source })), knowledgeBaseRefs = sources.knowledgeBaseRefs.map((source) => ({ ...source }));
    if (attachmentRefs.length > 8 || noteRefs.length > 8 || knowledgeBaseRefs.length > 4) throw new Error("引用数量超过上限，请减少来源后重试。");
    const accepted = await commandBus.sendStardustChat({
      threadId: current.id, input: text, models: choices,
      ...(parentResponseId === undefined ? {} : { parentResponseId }),
      ...(purpose === "translation" ? { languages: { sourceLanguage, targetLanguage } } : {}),
      ...(attachmentRefs.length ? { attachmentRefs } : {}), ...(noteRefs.length ? { noteRefs } : {}), ...(knowledgeBaseRefs.length ? { knowledgeBaseRefs } : {}),
    });
    if (!alive.current || requestedGeneration !== generation.current || activeId.current !== current.id) return;
    const exchange = accepted.thread.exchanges.find((candidate) => candidate.id === accepted.exchangeId);
    if (accepted.threadId !== current.id || accepted.thread.id !== current.id || accepted.thread.purpose !== purpose
      || (accepted.thread.workspaceId ?? "default") !== (current.workspaceId ?? "default")
      || accepted.revision !== accepted.thread.revision || !exchange || exchange.input !== text
      || accepted.responseIds.length !== choices.length || new Set(accepted.responseIds).size !== choices.length
      || exchange.responses.length !== choices.length || new Set(exchange.responses.map((answer) => answer.id)).size !== choices.length || exchange.responses.some((answer, index) =>
        !accepted.responseIds.includes(answer.id) || answer.route.provider !== choices[index].provider || answer.route.model !== choices[index].model)
      || [...attachmentRefs, ...noteRefs].some((source) => !exchange.contextSnapshot.resources.some((actual) => actual.id === source.id && actual.revision === source.revision))
      || knowledgeBaseRefs.some((source) => !exchange.contextSnapshot.collections.some((actual) => actual.id === source.id && actual.expectedRevision === source.expectedRevision)))
      throw new Error("响应标识不匹配，请重新读取会话。");
    ++readRevision.current;
    setInput("");
    draftInputs.current.delete(current.id);
    setParentChoice(undefined);
    sources.clear();
    adopt(accepted.thread);
    void refreshList();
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
    const current = threadRef.current;
    if (!current) return;
    await Promise.all(current.exchanges.filter((exchange) => exchange.responses.some(isStardustChatResponseActive)).map((exchange) => cancel(exchange.id)));
  };
  const reload = () => { void refreshList(); void loadOptions(); void refreshThread(); };

  return {
    threads, thread, input, setInput, models, setModels, sourceLanguage, setSourceLanguage,
    targetLanguage, setTargetLanguage, groups, loading, mutationBusy, listenerReady, message,
    activeResponses, selectionRequired, cancelling, create, selectThread, rename, remove,
    selectResponse, send, cancel, cancelAll, reload, sources,
  };
}
