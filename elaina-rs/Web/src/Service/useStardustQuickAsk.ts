import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { commandBus } from "./commandBus";
import { safeListen } from "./eventBus";
import { normalizeStardustConfig, type StardustQuickAskConfig } from "./tts";
import type { StardustAssistantCatalog } from "./stardustWorkspaceTypes";
import { useStardustChat } from "./useStardustChat";

interface Setup { config: StardustQuickAskConfig; catalog: StardustAssistantCatalog }

/** Quick Ask's input and assistant selection belong to this window, not to a topic draft or the shared catalog selection. */
export function useStardustQuickAsk() {
  const [setup, setSetup] = useState<Setup | null>(null), [pendingSetup, setPendingSetup] = useState<Setup | null>(null);
  const [refreshing, setRefreshing] = useState(true), [setupError, setSetupError] = useState("");
  const [input, setInputState] = useState("");
  const [sending, setSending] = useState(false), [handoffBusy, setHandoffBusy] = useState(false), [handoffMessage, setHandoffMessage] = useState("");
  const alive = useRef(false), reads = useRef(0), sendLock = useRef(false), handoffLock = useRef(false), inputRef = useRef("");
  const projected = useMemo(() => setup?.catalog.assistants.some((assistant) => assistant.id === setup.config.assistantId)
    ? { ...setup.catalog, selectedId: setup.config.assistantId } : null, [setup]);
  const chat = useStardustChat("chat", projected, undefined, { autoReopen: false, persistDrafts: false });
  const selected = projected?.assistants.find((assistant) => assistant.id === projected.selectedId) ?? null;

  const refresh = useCallback(async () => {
    const read = ++reads.current;
    setRefreshing(true);
    try {
      const [runtime, catalog] = await Promise.all([commandBus.getRuntimeConfig(), commandBus.getStardustAssistants()]);
      if (!catalog || !Number.isSafeInteger(catalog.revision) || !Array.isArray(catalog.assistants)
        || !catalog.assistants.some((assistant) => assistant.id === "default")) throw new Error("助手配置无效。");
      if (!alive.current || read !== reads.current) return;
      setPendingSetup({ config: normalizeStardustConfig(runtime.stardust).workbench.quickAsk, catalog });
      setSetupError("");
    } catch (error) {
      if (alive.current && read === reads.current) setSetupError(`快速提问设置读取失败：${String(error)}`);
    } finally { if (alive.current && read === reads.current) setRefreshing(false); }
  }, []);

  useEffect(() => {
    alive.current = true;
    let disposed = false, unlisten: (() => void) | undefined;
    void refresh();
    void safeListen("quick-ask-config-changed", () => { if (!disposed) void refresh(); }).then((stop) => {
      if (disposed) { stop(); return; }
      unlisten = stop; void refresh();
    }).catch((error) => { if (!disposed) setSetupError(`设置自动更新不可用：${String(error)}。可重新读取设置。`); });
    const focus = () => void refresh();
    window.addEventListener("focus", focus);
    return () => { disposed = true; alive.current = false; ++reads.current; unlisten?.(); window.removeEventListener("focus", focus); };
  }, [refresh]);
  useEffect(() => {
    if (!pendingSetup || sendLock.current || handoffLock.current || chat.mutationBusy || chat.activeResponses.length) return;
    setSetup(pendingSetup); setPendingSetup(null);
  }, [pendingSetup, sending, handoffBusy, chat.mutationBusy, chat.activeResponses.length]);
  useEffect(() => {
    if (setup) chat.reload();
    // A fresh setup needs current model/tool metadata; the chat object itself changes on every event.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [setup]);

  const selectionError = !setup ? "" : !setup.config.assistantId ? "请先在 Stardust 全局设置中选择快速提问的助手。"
    : !selected ? "快速提问的助手已不存在，请在全局设置中重新选择。"
      : selected.settings.models.length < 1 || selected.settings.models.length > 4
        || selected.settings.models.some((model) => !model.provider.trim() || !model.model.trim()) ? "此助手尚未设置可用的聊天模型，请在助手设置中选择 1–4 个模型。" : "";
  const ready = !!selected && !selectionError && !setupError && !refreshing && !pendingSetup
    && chat.listenerReady && chat.optionsReady && !chat.loading;
  const setInput = (text: string) => { inputRef.current = text; setInputState(text); };
  const submit = async () => {
    if (!ready || sendLock.current || handoffLock.current || !inputRef.current.trim()) return;
    const text = inputRef.current;
    sendLock.current = true; setSending(true); setHandoffMessage("");
    try {
      const accepted = await chat.createAndSend(text);
      if (alive.current && accepted && inputRef.current === text) setInput("");
    } finally { sendLock.current = false; if (alive.current) setSending(false); }
  };
  const handoff = async () => {
    const topic = chat.topic;
    if (!topic || !topic.exchanges.length || handoffLock.current || sendLock.current) return;
    handoffLock.current = true; setHandoffBusy(true); setHandoffMessage("");
    try {
      await commandBus.handoffStardustQuickAsk(topic.id, topic.assistantId ?? "default");
      if (alive.current) setHandoffMessage("已请求在工作台打开此话题。");
    } catch (error) { if (alive.current) setHandoffMessage(`话题打开失败：${String(error)}`); }
    finally { handoffLock.current = false; if (alive.current) setHandoffBusy(false); }
  };
  return { chat, selected, input, setInput, submit, sending, handoff, handoffBusy, handoffMessage,
    ready, refreshing, setupError, selectionError, refresh, pendingSettings: !!pendingSetup };
}
