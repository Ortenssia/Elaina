import {
  wrapApiWithDiagnostics,
  type SandboxDiagnosticsCollector,
} from "./diagnostics";
import type { SandboxRpcClient } from "./rpcClient";
import type { SandboxSeedChatMessage, SandboxSeedContext } from "./types";

type EventCallback = (...args: unknown[]) => unknown;

function deepClone<T>(v: T): T {
  try {
    return JSON.parse(JSON.stringify(v)) as T;
  } catch {
    return v;
  }
}

function deepMerge(
  target: Record<string, unknown>,
  source: Record<string, unknown>,
): Record<string, unknown> {
  if (!source || typeof source !== "object") return target;
  for (const key of Object.keys(source)) {
    const sv = source[key];
    const tv = target[key];
    if (
      sv &&
      typeof sv === "object" &&
      !Array.isArray(sv) &&
      tv &&
      typeof tv === "object" &&
      !Array.isArray(tv)
    ) {
      deepMerge(tv as Record<string, unknown>, sv as Record<string, unknown>);
    } else {
      target[key] = deepClone(sv);
    }
  }
  return target;
}

function extractScope(option?: unknown): { scope: "global" | "chat" | "message" | "character"; messageId?: number } {
  if (!option || typeof option !== "object") return { scope: "chat" };
  const obj = option as Record<string, unknown>;
  const rawType = String(obj.type ?? obj.scope ?? "chat").trim().toLowerCase();
  const messageId =
    typeof obj.message_id === "number"
      ? obj.message_id
      : typeof obj.messageId === "number"
        ? obj.messageId
        : undefined;
  if (rawType === "global") return { scope: "global" };
  if (rawType === "character" || rawType === "char" || rawType === "card") {
    return { scope: "character" };
  }
  if (rawType === "message" || rawType === "floor") {
    return { scope: "message", messageId };
  }
  return { scope: "chat", messageId };
}

export interface InstalledTavernBridge {
  patchSeed: (nextSeed: SandboxSeedContext) => void;
  emitEvent: (name: string, ...args: unknown[]) => void;
}

/**
 * Full Stage 3 `JS-Slash-Runner` / `TavernHelper` / `Mvu` / `SillyTavern` bridge.
 * Digests all ST method aliases and argument overloads locally and dispatches exclusively
 * onto the 4 coarse-grained host batch RPCs (`variables.batch`, `messages.batch`,
 * `lorebook.batch`, `slash.exec`).
 */
export function installTavernBridge(
  initialSeed: SandboxSeedContext,
  rpc: SandboxRpcClient,
  diagnostics: SandboxDiagnosticsCollector,
): InstalledTavernBridge {
  let seed: SandboxSeedContext = deepClone(initialSeed);
  let statData: Record<string, unknown> =
    seed.statData && typeof seed.statData === "object" ? deepClone(seed.statData) : {};
  let localVars: Record<string, string> =
    seed.variables && typeof seed.variables === "object" ? deepClone(seed.variables) : {};
  let globalVarsCache: Record<string, string> = {};
  let charVarsCache: Record<string, string> = {};
  let chatMessages: SandboxSeedChatMessage[] = Array.isArray(seed.chatMessages)
    ? deepClone(seed.chatMessages)
    : [];
  let currentMessageId =
    typeof seed.currentMessageId === "number"
      ? seed.currentMessageId
      : Math.max(0, chatMessages.length - 1);
  let lastMessageId =
    typeof seed.lastMessageId === "number"
      ? seed.lastMessageId
      : Math.max(0, chatMessages.length - 1);

  const listeners = new Map<string, EventCallback[]>();

  const eventRemoveListener = (name: string, fn: EventCallback) => {
    const list = listeners.get(name);
    if (!list) return;
    listeners.set(
      name,
      list.filter((cb) => cb !== fn),
    );
  };

  const eventOn = (name: string, fn: EventCallback) => {
    if (!name || typeof fn !== "function") return;
    const list = listeners.get(name) ?? [];
    list.push(fn);
    listeners.set(name, list);
    return { stop: () => eventRemoveListener(name, fn) };
  };

  const eventOnce = (name: string, fn: EventCallback) => {
    const wrapped: EventCallback = (...args) => {
      eventRemoveListener(name, wrapped);
      return fn(...args);
    };
    return eventOn(name, wrapped);
  };

  const eventEmit = (name: string, ...args: unknown[]) => {
    const list = listeners.get(name)?.slice() ?? [];
    for (const cb of list) {
      try {
        cb(...args);
      } catch (err) {
        diagnostics.recordScriptError(
          `Event '${name}' listener error: ${err instanceof Error ? err.message : String(err)}`,
        );
      }
    }
  };

  const buildVarEnvelope = (scope: "global" | "chat" | "message" | "character" = "chat") => {
    if (scope === "global") return deepClone(globalVarsCache);
    if (scope === "character") return deepClone(charVarsCache);
    if (scope === "message") return { stat_data: deepClone(statData) };
    return {
      ...localVars,
      stat_data: deepClone(statData),
    };
  };

  // ── 1. Four-Scope Variables (synchronized with MVU stat_data + variables.batch) ──

  const getVariables = (option?: unknown) => {
    const { scope } = extractScope(option);
    return buildVarEnvelope(scope);
  };

  const replaceVariables = (vars: Record<string, unknown>, option?: unknown) => {
    const { scope, messageId } = extractScope(option);
    if (vars && typeof vars === "object") {
      if (scope === "global") {
        globalVarsCache = {};
        for (const [k, v] of Object.entries(vars)) globalVarsCache[k] = String(v ?? "");
      } else if (scope === "character") {
        charVarsCache = {};
        for (const [k, v] of Object.entries(vars)) charVarsCache[k] = String(v ?? "");
      } else {
        if (vars.stat_data && typeof vars.stat_data === "object") {
          statData = deepClone(vars.stat_data as Record<string, unknown>);
        } else if (scope === "message") {
          statData = deepClone(vars);
        } else {
          localVars = {};
          for (const [k, v] of Object.entries(vars)) {
            if (k !== "stat_data") localVars[k] = String(v ?? "");
          }
          if (!("stat_data" in vars)) {
            statData = deepClone(vars);
          }
        }
      }
      void rpc
        .request("variables.batch", {
          ops: [{ op: "replace", scope, messageId, vars: deepClone(vars) }],
        })
        .catch(() => {
          rpc.post({
            type: "elaina_th_update_vars",
            statData: deepClone(statData),
            merge: false,
          });
        });
      eventEmit("variables_updated", buildVarEnvelope(scope));
      eventEmit("mvu_variable_update_ended", { stat_data: deepClone(statData) });
    }
    return buildVarEnvelope(scope);
  };

  const insertOrAssignVariables = (patch: Record<string, unknown>, option?: unknown) => {
    const { scope, messageId } = extractScope(option);
    if (patch && typeof patch === "object") {
      if (scope === "global") {
        for (const [k, v] of Object.entries(patch)) globalVarsCache[k] = String(v ?? "");
      } else if (scope === "character") {
        for (const [k, v] of Object.entries(patch)) charVarsCache[k] = String(v ?? "");
      } else {
        const nextPatch =
          patch.stat_data && typeof patch.stat_data === "object"
            ? (patch.stat_data as Record<string, unknown>)
            : patch;
        deepMerge(statData, nextPatch);
      }
      void rpc
        .request("variables.batch", {
          ops: [{ op: "merge", scope, messageId, vars: deepClone(patch) }],
        })
        .catch(() => {
          rpc.post({
            type: "elaina_th_update_vars",
            statData: deepClone(patch),
            merge: true,
          });
        });
      eventEmit("variables_updated", buildVarEnvelope(scope));
      eventEmit("mvu_variable_update_ended", { stat_data: deepClone(statData) });
    }
    return buildVarEnvelope(scope);
  };

  const deleteVariable = (path: string, option?: unknown): boolean => {
    const { scope, messageId } = extractScope(option);
    if (typeof path !== "string" || !path) return false;
    let deletedLocally = false;
    if (scope === "global") {
      deletedLocally = path in globalVarsCache;
      delete globalVarsCache[path];
    } else if (scope === "character") {
      deletedLocally = path in charVarsCache;
      delete charVarsCache[path];
    } else {
      const clean = path.replace(/^stat_data[./]/, "");
      const segs = clean.split(/[./]/).filter(Boolean);
      let cur: Record<string, unknown> | undefined = statData;
      for (let i = 0; i < segs.length - 1; i++) {
        if (!cur || typeof cur !== "object") break;
        cur = cur[segs[i]] as Record<string, unknown> | undefined;
      }
      if (cur && typeof cur === "object" && segs.length > 0 && segs[segs.length - 1] in cur) {
        delete cur[segs[segs.length - 1]];
        deletedLocally = true;
      }
    }
    void rpc
      .request("variables.batch", {
        ops: [{ op: "delete", scope, messageId, key: path }],
      })
      .catch(() => {});
    return deletedLocally;
  };

  // ── 2. Active-Branch Floor Message CRUD (messages.batch) ──

  const getCurrentMessageId = () => currentMessageId;
  const getLastMessageId = () => lastMessageId;

  const getChatMessages = (range?: number | string, _options?: unknown): SandboxSeedChatMessage[] => {
    if (typeof range === "number") {
      const idx = range < 0 ? chatMessages.length + range : range;
      const msg = chatMessages[idx];
      return msg ? [deepClone(msg)] : [];
    }
    if (typeof range === "string") {
      const trimmed = range.trim();
      if (trimmed.includes("-")) {
        const parts = trimmed.split("-").map((s) => Number(s.trim()));
        const lo = Number.isFinite(parts[0]) ? Math.max(0, parts[0]) : 0;
        const hi = Number.isFinite(parts[1])
          ? Math.min(chatMessages.length - 1, parts[1])
          : chatMessages.length - 1;
        return deepClone(chatMessages.slice(lo, hi + 1));
      }
      const n = Number(trimmed);
      if (Number.isFinite(n)) return getChatMessages(n, _options);
    }
    return deepClone(chatMessages);
  };

  const setChatMessage = async (
    messageOrFields: string | Record<string, unknown>,
    messageId?: number | string,
    options?: Record<string, unknown>,
  ): Promise<void> => {
    let targetId =
      typeof messageId === "number"
        ? messageId
        : typeof messageId === "string" && Number.isFinite(Number(messageId))
          ? Number(messageId)
          : currentMessageId;
    let nextText = "";
    let swipeId =
      options && typeof options === "object" && typeof options.swipe_id === "number"
        ? options.swipe_id
        : undefined;
    if (typeof messageOrFields === "string") {
      nextText = messageOrFields;
    } else if (messageOrFields && typeof messageOrFields === "object") {
      if (typeof messageOrFields.message === "string") nextText = messageOrFields.message;
      else if (typeof messageOrFields.mes === "string") nextText = messageOrFields.mes;
      if (typeof messageOrFields.swipe_id === "number") swipeId = messageOrFields.swipe_id;
    }
    if (targetId < 0) targetId = Math.max(0, chatMessages.length + targetId);
    if (chatMessages[targetId]) {
      if (nextText) chatMessages[targetId].message = nextText;
      if (typeof swipeId === "number") chatMessages[targetId].swipe_id = swipeId;
    }
    try {
      await rpc.request("messages.batch", {
        ops: [{ op: "set", messageId: targetId, message: nextText, swipeId }],
      });
    } catch {
      rpc.post({
        type: "elaina_th_set_message",
        messageId: targetId,
        message: nextText,
        swipeId,
      });
    }
    eventEmit("message_edited", targetId);
    if (typeof swipeId === "number") eventEmit("message_swiped", targetId);
  };

  const setChatMessages = async (
    updates: Array<Record<string, unknown>>,
    options?: Record<string, unknown>,
  ): Promise<void> => {
    if (!Array.isArray(updates) || updates.length === 0) return;
    const ops = updates
      .filter((item) => item && typeof item === "object")
      .map((item) => {
        const mid = typeof item.message_id === "number" ? item.message_id : currentMessageId;
        const msg =
          typeof item.message === "string"
            ? item.message
            : typeof item.mes === "string"
              ? item.mes
              : undefined;
        const swipeId =
          typeof item.swipe_id === "number"
            ? item.swipe_id
            : typeof options?.swipe_id === "number"
              ? (options.swipe_id as number)
              : undefined;
        return { op: "set", messageId: mid, message: msg, swipeId };
      });
    if (ops.length > 0) {
      try {
        await rpc.request("messages.batch", { ops });
      } catch {
        for (const item of updates) {
          const mid = typeof item.message_id === "number" ? item.message_id : currentMessageId;
          await setChatMessage(item, mid, options);
        }
      }
    }
  };

  const createChatMessages = async (
    messages: Record<string, unknown> | Array<Record<string, unknown>>,
    _options?: unknown,
  ): Promise<void> => {
    const list = Array.isArray(messages) ? messages : messages ? [messages] : [];
    const normalized = list
      .filter((item) => item && typeof item === "object" && typeof item.message === "string")
      .map((item) => ({
        role: (item.role === "assistant" ? "assistant" : "user") as "user" | "assistant",
        message: String(item.message),
      }));
    if (normalized.length === 0) return;
    try {
      await rpc.request("messages.batch", {
        ops: [{ op: "create", messages: normalized }],
      });
    } catch {
      rpc.post({ type: "elaina_th_create_messages", messages: normalized });
    }
  };

  const deleteChatMessages = async (
    messageIds: number | number[],
    _options?: unknown,
  ): Promise<void> => {
    const ids = Array.isArray(messageIds) ? messageIds : [messageIds];
    const clean = ids.filter((n) => typeof n === "number" && Number.isFinite(n));
    if (clean.length === 0) return;
    await rpc.request("messages.batch", {
      ops: [{ op: "delete", messageIds: clean }],
    });
  };

  // ── 3. Dynamic Worldbook CRUD (lorebook.batch) ──

  const getCharWorldbookNames = async (
    _charName?: string,
  ): Promise<{ primary: string | null; additional: string[] }> => {
    const res = await rpc.request<{ results?: Array<{ primary?: string | null; additional?: string[] }> }>(
      "lorebook.batch",
      { ops: [{ op: "get_char_worldbook_names" }] },
    );
    const first = res?.results?.[0];
    return {
      primary: first?.primary ?? null,
      additional: Array.isArray(first?.additional) ? first.additional : [],
    };
  };

  const getLorebookEntries = async (
    worldbookName?: string,
  ): Promise<Array<Record<string, unknown>>> => {
    const res = await rpc.request<{ results?: Array<Array<Record<string, unknown>>> }>(
      "lorebook.batch",
      { ops: [{ op: "get_entries", worldbookName }] },
    );
    return Array.isArray(res?.results?.[0]) ? res.results[0] : [];
  };

  const setLorebookEntries = async (
    worldbookName: string,
    entries: Array<Record<string, unknown>>,
  ): Promise<void> => {
    await rpc.request("lorebook.batch", {
      ops: [{ op: "set_entries", worldbookName, entries }],
    });
    eventEmit("lorebook_updated", { worldbookName });
  };

  const createLorebookEntries = async (
    worldbookName: string,
    entries: Array<Record<string, unknown>>,
  ): Promise<string[]> => {
    const res = await rpc.request<{ results?: Array<{ createdIds?: string[] }> }>(
      "lorebook.batch",
      { ops: [{ op: "create_entries", worldbookName, entries }] },
    );
    eventEmit("lorebook_updated", { worldbookName });
    return Array.isArray(res?.results?.[0]?.createdIds) ? res.results[0].createdIds : [];
  };

  const deleteLorebookEntries = async (
    worldbookName: string,
    entryIds: Array<string | number>,
  ): Promise<void> => {
    await rpc.request("lorebook.batch", {
      ops: [{ op: "delete_entries", worldbookName, entryIds: entryIds.map(String) }],
    });
    eventEmit("lorebook_updated", { worldbookName });
  };

  // ── 4. Structured ST Slash Command Engine (slash.exec) ──

  const triggerSlash = async (command: string): Promise<string> => {
    if (typeof command !== "string" || !command.trim()) return "";
    try {
      const res = await rpc.request<{ pipeOutput?: string }>("slash.exec", {
        command: command.trim(),
      });
      return typeof res?.pipeOutput === "string" ? res.pipeOutput : "";
    } catch {
      rpc.post({ type: "elaina_th_trigger_slash", command: command.trim() });
      return "";
    }
  };

  const getCurrentPersonaName = () => String(seed.personaName || "旅人");
  const getCharData = () => deepClone(seed.charData || { name: "" });
  const substitudeMacros = (text: string) =>
    String(text || "")
      .replace(/\{\{user\}\}/gi, getCurrentPersonaName())
      .replace(/\{\{char\}\}/gi, String(seed.charData?.name || ""));

  const rawTavernHelper: Record<string, unknown> = {
    getVariables,
    replaceVariables,
    insertOrAssignVariables,
    deleteVariable,
    getChatMessages,
    setChatMessage,
    setChatMessages,
    createChatMessages,
    deleteChatMessages,
    getCurrentMessageId,
    getLastMessageId,
    getCharWorldbookNames,
    getLorebookEntries,
    setLorebookEntries,
    createLorebookEntries,
    deleteLorebookEntries,
    getWorldbook: getLorebookEntries,
    replaceWorldbook: setLorebookEntries,
    triggerSlash,
    eventOn,
    eventOnce,
    eventEmit,
    eventRemoveListener,
    getCurrentPersonaName,
    getCharData,
    substitudeMacros,
    substituteMacros: substitudeMacros,
  };

  const tavernHelperProxy = wrapApiWithDiagnostics(rawTavernHelper, "TavernHelper", diagnostics);

  const rawMvu: Record<string, unknown> = {
    events: {
      VARIABLE_INITIALIZED: "mvu_variable_initialized",
      VARIABLE_UPDATE_STARTED: "mvu_variable_update_started",
      VARIABLE_UPDATE_ENDED: "mvu_variable_update_ended",
      SINGLE_VARIABLE_UPDATED: "mvu_single_variable_updated",
    },
    getMvuData: () => ({
      stat_data: deepClone(statData),
      display_data: deepClone(statData),
      delta_data: {},
    }),
    replaceMvuData: (nextData: Record<string, unknown>) => {
      if (nextData && typeof nextData === "object") {
        replaceVariables(nextData.stat_data ? nextData : { stat_data: nextData });
      }
      return Promise.resolve(true);
    },
    getRecordFromMvuData: (
      mvuData: { stat_data?: Record<string, unknown> } | null | undefined,
      path: string,
      defaultVal?: unknown,
    ) => {
      const root = mvuData?.stat_data ? mvuData.stat_data : statData;
      const segs = String(path || "")
        .replace(/^stat_data[./]/, "")
        .split(/[./]/)
        .filter(Boolean);
      let cur: unknown = root;
      for (const seg of segs) {
        if (!cur || typeof cur !== "object") return defaultVal;
        cur = (cur as Record<string, unknown>)[seg];
      }
      return cur === undefined ? defaultVal : cur;
    },
  };

  const mvuProxy = wrapApiWithDiagnostics(rawMvu, "Mvu", diagnostics);

  const rawSillyTavern: Record<string, unknown> = {
    getContext: () => ({
      name1: getCurrentPersonaName(),
      name2: String(seed.charData?.name || ""),
      chat: deepClone(chatMessages),
      chatMetadata: { variables: buildVarEnvelope("chat") },
    }),
  };
  const sillyTavernProxy = wrapApiWithDiagnostics(rawSillyTavern, "SillyTavern", diagnostics);

  const tavernEvents = {
    MESSAGE_RECEIVED: "message_received",
    MESSAGE_SENT: "message_sent",
    CHAT_CHANGED: "chat_changed",
    MESSAGE_EDITED: "message_edited",
    MESSAGE_SWIPED: "message_swiped",
    GENERATION_STARTED: "generation_started",
    GENERATION_ENDED: "generation_ended",
    VARIABLES_UPDATED: "variables_updated",
    LOREBOOK_UPDATED: "lorebook_updated",
  };

  const win = window as unknown as Record<string, unknown>;
  win.TavernHelper = tavernHelperProxy;
  win.tavernHelper = tavernHelperProxy;
  win.tavern_events = tavernEvents;
  win.Mvu = mvuProxy;
  win.SillyTavern = sillyTavernProxy;
  win.getVariables = getVariables;
  win.replaceVariables = replaceVariables;
  win.insertOrAssignVariables = insertOrAssignVariables;
  win.deleteVariable = deleteVariable;
  win.getChatMessages = getChatMessages;
  win.setChatMessage = setChatMessage;
  win.setChatMessages = setChatMessages;
  win.createChatMessages = createChatMessages;
  win.deleteChatMessages = deleteChatMessages;
  win.getCurrentMessageId = getCurrentMessageId;
  win.getLastMessageId = getLastMessageId;
  win.getCharWorldbookNames = getCharWorldbookNames;
  win.getLorebookEntries = getLorebookEntries;
  win.setLorebookEntries = setLorebookEntries;
  win.createLorebookEntries = createLorebookEntries;
  win.deleteLorebookEntries = deleteLorebookEntries;
  win.triggerSlash = triggerSlash;
  win.eventOn = eventOn;
  win.eventOnce = eventOnce;
  win.eventEmit = eventEmit;
  win.eventRemoveListener = eventRemoveListener;
  win.getCurrentPersonaName = getCurrentPersonaName;
  win.getCharData = getCharData;
  win.substitudeMacros = substitudeMacros;

  if (typeof win.toastr === "undefined") {
    const toast = (msg?: unknown) => {
      if (msg) rpc.post({ type: "elaina_th_notice", message: String(msg) });
    };
    win.toastr = { info: toast, success: toast, warning: toast, error: toast };
  }

  return {
    patchSeed(nextSeed: SandboxSeedContext) {
      seed = deepClone(nextSeed);
      statData =
        seed.statData && typeof seed.statData === "object" ? deepClone(seed.statData) : {};
      localVars =
        seed.variables && typeof seed.variables === "object" ? deepClone(seed.variables) : {};
      chatMessages = Array.isArray(seed.chatMessages) ? deepClone(seed.chatMessages) : [];
      currentMessageId =
        typeof seed.currentMessageId === "number"
          ? seed.currentMessageId
          : Math.max(0, chatMessages.length - 1);
      lastMessageId =
        typeof seed.lastMessageId === "number"
          ? seed.lastMessageId
          : Math.max(0, chatMessages.length - 1);
      eventEmit("variables_updated", buildVarEnvelope("chat"));
      eventEmit("mvu_variable_update_ended", { stat_data: deepClone(statData) });
    },
    emitEvent: eventEmit,
  };
}
