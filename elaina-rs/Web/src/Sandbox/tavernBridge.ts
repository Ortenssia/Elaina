import {
  wrapApiWithDiagnostics,
  type SandboxDiagnosticsCollector,
} from "./diagnostics";
import { createEjsTemplateRuntime } from "./ejsRuntime";
import type { SandboxRpcClient } from "./rpcClient";
import type { SandboxSeedChatMessage, SandboxSeedContext } from "./types";
import { createZodShim } from "./zodShim";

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

function extractScope(
  option?: unknown,
): { scope: "global" | "chat" | "message" | "character" | "all"; messageId?: number } {
  if (!option || typeof option !== "object") return { scope: "chat" };
  const obj = option as Record<string, unknown>;
  const rawType = String(obj.type ?? obj.scope ?? "chat").trim().toLowerCase();
  const messageId =
    typeof obj.message_id === "number"
      ? obj.message_id
      : typeof obj.messageId === "number"
        ? obj.messageId
        : undefined;
  if (rawType === "all") return { scope: "all", messageId };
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
  patchSeed: (nextSeed: Partial<SandboxSeedContext>, partial?: boolean) => void;
  emitEvent: (name: string, ...args: unknown[]) => void;
  runPromptReadyHook: (payload: {
    chat: Array<Record<string, unknown>>;
    dryRun?: boolean;
  }) => Promise<Array<Record<string, unknown>>>;
}

/**
 * Full Stage 3 `JS-Slash-Runner` / `TavernHelper` / `Mvu` / `SillyTavern` bridge.
 * Digests all ST method aliases and argument overloads locally and dispatches exclusively
 * onto the 4 coarse-grained host batch RPCs (`variables.batch`, `messages.batch`,
 * `lorebook.batch`, `slash.exec`).
 */
function hydrateVarRecord(raw?: Record<string, unknown> | null): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  if (!raw || typeof raw !== "object") return out;
  for (const [k, v] of Object.entries(raw)) {
    if (typeof v === "string") {
      const t = v.trim();
      if ((t.startsWith("{") && t.endsWith("}")) || (t.startsWith("[") && t.endsWith("]"))) {
        try {
          out[k] = JSON.parse(t);
          continue;
        } catch {
          // keep plain string
        }
      }
      out[k] = v;
    } else {
      out[k] = deepClone(v);
    }
  }
  return out;
}

export function installTavernBridge(
  initialSeed: SandboxSeedContext,
  rpc: SandboxRpcClient,
  diagnostics: SandboxDiagnosticsCollector,
): InstalledTavernBridge {
  let seed: SandboxSeedContext = deepClone(initialSeed);
  let statData: Record<string, unknown> =
    seed.statData && typeof seed.statData === "object" ? deepClone(seed.statData) : {};
  let localVars: Record<string, unknown> = hydrateVarRecord(seed.variables);
  let globalVarsCache: Record<string, unknown> = hydrateVarRecord(seed.globalVars);
  let charVarsCache: Record<string, unknown> = {};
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

  let inFlightGlobalWrites = 0;
  let inFlightLocalWrites = 0;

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
    // Relay card-defined custom events (e.g. `rong_yan_portrait_versions_changed`) across sibling iframes.
    if (
      name &&
      name !== "variables_updated" &&
      name !== "mvu_variable_update_ended" &&
      name !== "lorebook_updated"
    ) {
      rpc.post({
        type: "elaina_sandbox_custom_event",
        eventName: name,
        payload: args.length <= 1 ? args[0] : args,
      });
    }
  };

  const emitFromHost = (name: string, payload?: unknown) => {
    const list = listeners.get(name)?.slice() ?? [];
    for (const cb of list) {
      try {
        cb(payload);
      } catch (err) {
        diagnostics.recordScriptError(
          `Event '${name}' listener error: ${err instanceof Error ? err.message : String(err)}`,
        );
      }
    }
  };

  const resolveMessageStatData = (messageId?: number): Record<string, unknown> => {
    if (typeof messageId === "number" && Number.isFinite(messageId)) {
      const idx = messageId < 0 ? chatMessages.length + messageId : messageId;
      const msg = chatMessages[idx];
      const msgStat = msg?.data?.stat_data;
      if (msgStat && typeof msgStat === "object") {
        return deepClone(msgStat as Record<string, unknown>);
      }
    }
    return deepClone(statData);
  };

  const buildVarEnvelope = (
    scope: "global" | "chat" | "message" | "character" | "all" = "chat",
    messageId?: number,
  ) => {
    if (scope === "global") return deepClone(globalVarsCache);
    if (scope === "character") return deepClone(charVarsCache);
    if (scope === "message") return { stat_data: resolveMessageStatData(messageId) };
    if (scope === "all") {
      return {
        ...deepClone(globalVarsCache),
        ...deepClone(charVarsCache),
        ...deepClone(localVars),
        stat_data: resolveMessageStatData(messageId),
      };
    }
    return {
      ...deepClone(localVars),
      stat_data: deepClone(statData),
    };
  };

  // ── 1. Four-Scope Variables (synchronized with MVU stat_data + variables.batch) ──

  const getVariables = (option?: unknown) => {
    const { scope, messageId } = extractScope(option);
    return buildVarEnvelope(scope, messageId);
  };

  const getAllVariables = (option?: unknown): Record<string, unknown> => {
    const { messageId } = extractScope(option);
    return buildVarEnvelope("all", messageId);
  };

  const replaceVariables = (vars: Record<string, unknown>, option?: unknown) => {
    const { scope, messageId } = extractScope(option);
    if (vars && typeof vars === "object") {
      let touchesStatData = false;
      if (scope === "global") {
        globalVarsCache = deepClone(vars);
        inFlightGlobalWrites += 1;
      } else if (scope === "character") {
        charVarsCache = deepClone(vars);
      } else if (scope === "message") {
        statData =
          vars.stat_data && typeof vars.stat_data === "object"
            ? deepClone(vars.stat_data as Record<string, unknown>)
            : deepClone(vars);
        touchesStatData = true;
        inFlightLocalWrites += 1;
      } else {
        // Chat scope: non-`stat_data` keys live in `localVars`; only explicit `stat_data` updates MVU statData.
        localVars = {};
        for (const [k, v] of Object.entries(vars)) {
          if (k === "stat_data" && v && typeof v === "object") {
            statData = deepClone(v as Record<string, unknown>);
            touchesStatData = true;
          } else if (k !== "stat_data") {
            localVars[k] = deepClone(v);
          }
        }
        inFlightLocalWrites += 1;
      }
      void rpc
        .request("variables.batch", {
          ops: [{ op: "replace", scope, messageId, vars: deepClone(vars) }],
        })
        .catch(() => {
          if (touchesStatData) {
            rpc.post({
              type: "elaina_th_update_vars",
              statData: deepClone(statData),
              merge: false,
            });
          }
        })
        .finally(() => {
          if (scope === "global") inFlightGlobalWrites = Math.max(0, inFlightGlobalWrites - 1);
          else if (scope === "chat" || scope === "message") {
            inFlightLocalWrites = Math.max(0, inFlightLocalWrites - 1);
          }
        });
      eventEmit("variables_updated", buildVarEnvelope(scope));
      if (touchesStatData) {
        eventEmit("mvu_variable_update_ended", { stat_data: deepClone(statData) });
      }
    }
    return buildVarEnvelope(scope);
  };

  const insertOrAssignVariables = (patch: Record<string, unknown>, option?: unknown) => {
    const { scope, messageId } = extractScope(option);
    if (patch && typeof patch === "object") {
      let touchesStatData = false;
      if (scope === "global") {
        deepMerge(globalVarsCache, deepClone(patch));
        inFlightGlobalWrites += 1;
      } else if (scope === "character") {
        deepMerge(charVarsCache, deepClone(patch));
      } else if (scope === "message") {
        const nextPatch =
          patch.stat_data && typeof patch.stat_data === "object"
            ? (patch.stat_data as Record<string, unknown>)
            : patch;
        deepMerge(statData, nextPatch);
        touchesStatData = true;
        inFlightLocalWrites += 1;
      } else {
        for (const [k, v] of Object.entries(patch)) {
          if (k === "stat_data" && v && typeof v === "object") {
            deepMerge(statData, deepClone(v as Record<string, unknown>));
            touchesStatData = true;
          } else if (k !== "stat_data") {
            localVars[k] = deepClone(v);
          }
        }
        inFlightLocalWrites += 1;
      }
      void rpc
        .request("variables.batch", {
          ops: [{ op: "merge", scope, messageId, vars: deepClone(patch) }],
        })
        .catch(() => {
          if (touchesStatData) {
            rpc.post({
              type: "elaina_th_update_vars",
              statData: deepClone(statData),
              merge: true,
            });
          }
        })
        .finally(() => {
          if (scope === "global") inFlightGlobalWrites = Math.max(0, inFlightGlobalWrites - 1);
          else if (scope === "chat" || scope === "message") {
            inFlightLocalWrites = Math.max(0, inFlightLocalWrites - 1);
          }
        });
      eventEmit("variables_updated", buildVarEnvelope(scope));
      if (touchesStatData) {
        eventEmit("mvu_variable_update_ended", { stat_data: deepClone(statData) });
      }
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
      inFlightGlobalWrites += 1;
    } else if (scope === "character") {
      deletedLocally = path in charVarsCache;
      delete charVarsCache[path];
    } else if (
      scope === "message" ||
      path.startsWith("stat_data.") ||
      path.startsWith("stat_data/")
    ) {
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
      inFlightLocalWrites += 1;
    } else {
      deletedLocally = path in localVars;
      delete localVars[path];
      inFlightLocalWrites += 1;
    }
    void rpc
      .request("variables.batch", {
        ops: [{ op: "delete", scope, messageId, key: path }],
      })
      .catch(() => {})
      .finally(() => {
        if (scope === "global") inFlightGlobalWrites = Math.max(0, inFlightGlobalWrites - 1);
        else if (scope === "chat" || scope === "message") {
          inFlightLocalWrites = Math.max(0, inFlightLocalWrites - 1);
        }
      });
    return deletedLocally;
  };

  const updateVariablesWith = (
    updater: (
      vars: Record<string, unknown>,
    ) => Record<string, unknown> | void | Promise<Record<string, unknown> | void>,
    option?: unknown,
  ) => {
    const current = getVariables(option);
    if (typeof updater !== "function") return current;
    const result = updater(current);
    if (result && typeof (result as Promise<unknown>).then === "function") {
      return (result as Promise<Record<string, unknown> | void>).then((resolved) => {
        const next = resolved && typeof resolved === "object" ? resolved : current;
        return replaceVariables(next, option);
      });
    }
    const next =
      result && typeof result === "object"
        ? (result as Record<string, unknown>)
        : current;
    return replaceVariables(next, option);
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
      const trimmed = range
        .trim()
        .replace(/\{\{lastMessageId\}\}/gi, String(lastMessageId))
        .replace(/\{\{currentMessageId\}\}/gi, String(currentMessageId));
      // Handle single positive or negative numeric index (e.g. "-1", "0", "3") before range split!
      if (/^-?\d+$/.test(trimmed)) {
        return getChatMessages(Number(trimmed), _options);
      }
      const rangeMatch = trimmed.match(/^(-?\d+)\s*-\s*(-?\d+)$/);
      if (rangeMatch) {
        const rawLo = Number(rangeMatch[1]);
        const rawHi = Number(rangeMatch[2]);
        const lo = Math.max(0, rawLo < 0 ? chatMessages.length + rawLo : rawLo);
        const hi = Math.min(chatMessages.length - 1, rawHi < 0 ? chatMessages.length + rawHi : rawHi);
        if (lo > hi) return [];
        return deepClone(chatMessages.slice(lo, hi + 1));
      }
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

  const getCharWorldbookNames = (
    _charName?: string,
  ): { primary: string | null; additional: string[] } => {
    const cached = seed.charWorldbookNames;
    if (cached && typeof cached === "object") {
      return {
        primary: cached.primary ?? null,
        additional: Array.isArray(cached.additional) ? [...cached.additional] : [],
      };
    }
    const fallbackName = seed.charData?.name?.trim() || null;
    const syncFallback: {
      primary: string | null;
      additional: string[];
      then?: Promise<{ primary: string | null; additional: string[] }>["then"];
    } = {
      primary: fallbackName,
      additional: [],
    };
    // When host didn't pre-seed `charWorldbookNames`, remain usable synchronously via
    // `.primary` AND resolve live RPC worldbooks when awaited by async callers.
    Object.defineProperty(syncFallback, "then", {
      enumerable: false,
      value(
        onFulfilled?: (v: { primary: string | null; additional: string[] }) => unknown,
        onRejected?: (e: unknown) => unknown,
      ) {
        return rpc
          .request<{ results?: Array<{ primary?: string | null; additional?: string[] }> }>(
            "lorebook.batch",
            { ops: [{ op: "get_char_worldbook_names" }] },
          )
          .then((res) => {
            const first = res?.results?.[0];
            return {
              primary: first?.primary ?? fallbackName,
              additional: Array.isArray(first?.additional) ? first.additional : [],
            };
          })
          .then(onFulfilled, onRejected);
      },
    });
    return syncFallback;
  };

  const getWorldbookNames = (): string[] => {
    if (Array.isArray(seed.worldbookNames) && seed.worldbookNames.length > 0) {
      return [...seed.worldbookNames];
    }
    const primary = getCharWorldbookNames().primary;
    return primary ? [primary] : [];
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

  const updateWorldbookWith = async (
    worldbookName: string,
    updater: (
      entries: Array<Record<string, unknown>>,
    ) => Array<Record<string, unknown>> | Promise<Array<Record<string, unknown>>> | void,
    _options?: unknown,
  ): Promise<Array<Record<string, unknown>>> => {
    const current = await getLorebookEntries(worldbookName);
    const working = deepClone(current);
    const maybeNext =
      typeof updater === "function" ? await updater(working) : working;
    const finalEntries = Array.isArray(maybeNext) ? maybeNext : working;
    await setLorebookEntries(worldbookName, finalEntries);
    return finalEntries;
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

  const eventClearEvent = (name: string) => {
    listeners.delete(name);
  };

  const eventClearAll = () => {
    listeners.clear();
  };

  const waitGlobalInitialized = (name: string, timeoutMs = 8000): Promise<unknown> => {
    const key = String(name || "").trim();
    const g = window as unknown as Record<string, unknown>;
    if (!key) return Promise.resolve(undefined);
    if (typeof g[key] !== "undefined") {
      return Promise.resolve(g[key]);
    }
    return new Promise((resolve) => {
      const deadline = Date.now() + Math.max(200, Math.min(timeoutMs, 15000));
      const tick = () => {
        if (typeof g[key] !== "undefined") {
          resolve(g[key]);
          return;
        }
        if (Date.now() >= deadline) {
          resolve(undefined);
          return;
        }
        window.setTimeout(tick, 40);
      };
      window.setTimeout(tick, 20);
    });
  };

  const errorCatched = <T extends (...args: unknown[]) => unknown>(fn: T): T => {
    if (typeof fn !== "function") return fn;
    const wrapped = function (this: unknown, ...args: unknown[]) {
      try {
        const res = fn.apply(this, args);
        if (res && typeof (res as Promise<unknown>).then === "function") {
          return (res as Promise<unknown>).catch((err) => {
            const msg = err instanceof Error ? err.message : String(err);
            diagnostics.recordScriptError(`errorCatched: ${msg}`);
            console.error("[elaina-sandbox errorCatched]", err);
            return undefined;
          });
        }
        return res;
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        diagnostics.recordScriptError(`errorCatched: ${msg}`);
        console.error("[elaina-sandbox errorCatched]", err);
        return undefined;
      }
    };
    return wrapped as unknown as T;
  };

  const getIframeName = () => {
    try {
      return new URLSearchParams(window.location.search).get("id") || "elaina-sandbox";
    } catch {
      return "elaina-sandbox";
    }
  };

  const reloadIframe = () => {
    try {
      window.location.reload();
    } catch {
      // ignore
    }
  };

  // ── 5. JS-Slash-Runner Extended Safe Contract Helpers (Live Parity) ──
  let audioBgmList: Array<Record<string, unknown>> = [];
  let audioAmbientList: Array<Record<string, unknown>> = [];
  const scriptButtonsById = new Map<string, Array<Record<string, unknown>>>();
  const audioPlayers: Record<"bgm" | "ambient", HTMLAudioElement | null> = {
    bgm: null,
    ambient: null,
  };

  const cleanupAudioPlayers = () => {
    for (const ch of ["bgm", "ambient"] as const) {
      const el = audioPlayers[ch];
      if (el) {
        try {
          el.pause();
          el.src = "";
        } catch {
          // ignore
        }
        audioPlayers[ch] = null;
      }
    }
  };
  try {
    window.addEventListener("pagehide", cleanupAudioPlayers);
    window.addEventListener("beforeunload", cleanupAudioPlayers);
  } catch {
    // ignore
  }

  const getGlobalVariable = (key: string) => globalVarsCache[String(key ?? "")];
  const setGlobalVariable = (key: string, value: unknown) => {
    const k = String(key ?? "");
    if (!k) return;
    globalVarsCache[k] = deepClone(value);
    void rpc
      .request("variables.batch", {
        ops: [{ op: "merge", scope: "global", vars: { [k]: deepClone(value) } }],
      })
      .catch(() => {});
  };

  const getAudioList = (type?: string) =>
    deepClone(type === "ambient" ? audioAmbientList : audioBgmList);
  const playAudio = async (type?: string, audio?: unknown): Promise<boolean> => {
    const channel: "bgm" | "ambient" =
      String(type || "bgm").toLowerCase() === "ambient" ? "ambient" : "bgm";
    let rawUrl = "";
    let loop = true;
    let volume = 0.6;
    if (typeof audio === "string") {
      rawUrl = audio.trim();
    } else if (audio && typeof audio === "object") {
      const obj = audio as Record<string, unknown>;
      rawUrl = String(obj.url ?? obj.src ?? "").trim();
      if (typeof obj.loop === "boolean") loop = obj.loop;
      if (typeof obj.volume === "number" && Number.isFinite(obj.volume)) {
        volume = Math.max(0, Math.min(1, obj.volume));
      }
    } else {
      const list = channel === "ambient" ? audioAmbientList : audioBgmList;
      const first = list[0];
      if (first && typeof first === "object") {
        rawUrl = String((first as Record<string, unknown>).url ?? "").trim();
      }
    }
    if (!rawUrl) {
      const existing = audioPlayers[channel];
      if (existing) {
        try {
          await existing.play();
          return true;
        } catch {
          return false;
        }
      }
      return false;
    }
    const resolveUrl = (
      window as unknown as { __elainaResolveSandboxUrl?: (u: string) => string }
    ).__elainaResolveSandboxUrl;
    const resolvedUrl =
      typeof resolveUrl === "function" && /^https?:\/\//i.test(rawUrl)
        ? resolveUrl(rawUrl)
        : rawUrl;
    try {
      let player = audioPlayers[channel];
      if (!player) {
        player = new Audio();
        audioPlayers[channel] = player;
      }
      if (player.src !== resolvedUrl) {
        player.src = resolvedUrl;
      }
      player.loop = loop;
      player.volume = volume;
      await player.play();
      return true;
    } catch {
      return false;
    }
  };
  const pauseAudio = async (type?: string): Promise<boolean> => {
    if (!type) {
      let paused = false;
      for (const ch of ["bgm", "ambient"] as const) {
        if (audioPlayers[ch]) {
          try {
            audioPlayers[ch]!.pause();
            paused = true;
          } catch {
            // ignore
          }
        }
      }
      return paused;
    }
    const channel: "bgm" | "ambient" =
      String(type).toLowerCase() === "ambient" ? "ambient" : "bgm";
    const player = audioPlayers[channel];
    if (!player) return false;
    try {
      player.pause();
      return true;
    } catch {
      return false;
    }
  };
  const stopAudio = async (type?: string): Promise<boolean> => {
    const channels: Array<"bgm" | "ambient"> = !type
      ? ["bgm", "ambient"]
      : [String(type).toLowerCase() === "ambient" ? "ambient" : "bgm"];
    let stopped = false;
    for (const ch of channels) {
      const player = audioPlayers[ch];
      if (!player) continue;
      try {
        player.pause();
        player.currentTime = 0;
        stopped = true;
      } catch {
        // ignore
      }
    }
    return stopped;
  };
  const insertAudioList = (type: string, list: Array<Record<string, unknown>>) => {
    if (!Array.isArray(list)) return;
    if (type === "ambient") audioAmbientList = [...audioAmbientList, ...deepClone(list)];
    else audioBgmList = [...audioBgmList, ...deepClone(list)];
  };
  const replaceAudioList = (type: string, list: Array<Record<string, unknown>>) => {
    const next = Array.isArray(list) ? deepClone(list) : [];
    if (type === "ambient") audioAmbientList = next;
    else audioBgmList = next;
  };

  const getPresetNames = () =>
    Array.isArray(seed.presetNames) ? deepClone(seed.presetNames) : [];
  const getPreset = (_name?: string) => {
    if (seed.activePreset) {
      const prompts = deepClone(seed.activePreset.prompts ?? []);
      return {
        id: seed.activePreset.id,
        name: seed.activePreset.name,
        prompts,
        prompt_order: [
          {
            character_id: 100001,
            order: prompts.map((p) => ({
              identifier: p.identifier || p.id,
              enabled: Boolean(p.enabled),
            })),
          },
        ],
      };
    }
    return { prompts: [], prompt_order: [] };
  };
  const replacePreset = async (name?: string, nextPreset?: unknown): Promise<boolean> => {
    if (!nextPreset || typeof nextPreset !== "object") return false;
    const payload = deepClone(nextPreset) as Record<string, unknown>;
    try {
      const res = (await rpc.request("preset.update", {
        preset_name: typeof name === "string" ? name : undefined,
        preset: payload,
      })) as { ok?: boolean; preset?: Record<string, unknown> } | null;
      if (res?.ok && seed.activePreset && Array.isArray(payload.prompts)) {
        seed.activePreset = {
          ...seed.activePreset,
          prompts: deepClone(payload.prompts) as typeof seed.activePreset.prompts,
        };
      }
      return Boolean(res?.ok);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      diagnostics.recordScriptError(`replacePreset: ${msg}`);
      return false;
    }
  };
  const updatePresetWith = async (
    name: string,
    updater?: (preset: Record<string, unknown>) => unknown,
  ) => {
    const base = getPreset(name);
    const updated = typeof updater === "function" ? (await updater(base)) ?? base : base;
    if (updated && typeof updated === "object") {
      await replacePreset(name, updated);
    }
    return updated;
  };

  const getScriptId = () => getIframeName();
  const getScriptName = () => String(seed.charData?.name || getIframeName());
  const getScriptInfo = () => ({ id: getScriptId(), name: getScriptName(), info: "" });
  const getScriptButtonsFor = (sid: string) => deepClone(scriptButtonsById.get(sid) ?? []);
  const replaceScriptButtonsFor = (
    sid: string,
    sname: string,
    next: Array<Record<string, unknown>>,
  ) => {
    const cloned = Array.isArray(next) ? deepClone(next) : [];
    scriptButtonsById.set(sid, cloned);
    const normalized = cloned
      .map((b) => ({
        name: String(b?.name ?? "").trim(),
        visible: b?.visible !== false,
      }))
      .filter((b) => b.name.length > 0);
    rpc.post({
      type: "elaina_th_script_buttons",
      scriptId: sid,
      scriptName: sname,
      buttons: normalized,
    });
  };
  const getScriptButtons = () => getScriptButtonsFor(getScriptId());
  const replaceScriptButtons = (next: Array<Record<string, unknown>>) => {
    replaceScriptButtonsFor(getScriptId(), getScriptName(), next);
  };
  const getButtonEvent = (name: string) => `button_clicked_${String(name || "")}`;
  const getTavernRegexes = () =>
    Array.isArray(seed.tavernRegexes) ? deepClone(seed.tavernRegexes) : [];
  const replaceTavernRegexes = async (
    nextList?: Array<Record<string, unknown>>,
  ): Promise<boolean> => {
    if (!Array.isArray(nextList)) return false;
    const payload = deepClone(nextList);
    try {
      const res = (await rpc.request("regex.update", {
        regexes: payload,
      })) as { ok?: boolean } | null;
      if (res?.ok) {
        seed.tavernRegexes = payload as typeof seed.tavernRegexes;
      }
      return Boolean(res?.ok);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      diagnostics.recordScriptError(`replaceTavernRegexes: ${msg}`);
      return false;
    }
  };
  const updateTavernRegexesWith = async (
    updater?: (list: Array<Record<string, unknown>>) => unknown,
  ) => {
    const cur = getTavernRegexes();
    const updated = typeof updater === "function" ? (await updater(cur)) ?? cur : cur;
    if (Array.isArray(updated)) {
      await replaceTavernRegexes(updated as Array<Record<string, unknown>>);
    }
    return updated;
  };
  const formatAsTavernRegexedString = (text: string) => substitudeMacros(String(text ?? ""));

  const generate = async (opts?: { user_input?: string }) => {
    const userInput = typeof opts?.user_input === "string" ? opts.user_input.trim() : "";
    if (userInput) {
      return triggerSlash(`/send ${userInput}`);
    }
    return triggerSlash("/trigger");
  };
  const generateRaw = async (opts?: Record<string, unknown> | string): Promise<string> => {
    const params: Record<string, unknown> =
      typeof opts === "string"
        ? { user_input: opts }
        : opts && typeof opts === "object"
          ? deepClone(opts)
          : {};
    try {
      const res = (await rpc.request("generate.raw", params)) as { text?: string } | null;
      return typeof res?.text === "string" ? res.text : "";
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      diagnostics.recordScriptError(`generateRaw: ${msg}`);
      return "";
    }
  };
  const stopGenerationById = () => Promise.resolve(false);
  const stopAllGeneration = () => Promise.resolve(false);

  const getLorebookSettings = () => ({
    selected_global_lorebooks: [],
    scan_depth: 4,
    context_percentage: 25,
    budget_cap: 0,
    min_activations: 0,
    max_depth: 0,
    max_recursion_steps: 2,
    insertion_strategy: "character_first",
    include_names: true,
    recursive: true,
    case_sensitive: false,
    match_whole_words: false,
    use_group_scoring: false,
    overflow_alert: false,
  });

  const tavernEvents = {
    MESSAGE_RECEIVED: "message_received",
    MESSAGE_SENT: "message_sent",
    CHAT_CHANGED: "chat_changed",
    MESSAGE_EDITED: "message_edited",
    MESSAGE_SWIPED: "message_swiped",
    GENERATION_STARTED: "generation_started",
    GENERATION_ENDED: "generation_ended",
    CHAT_COMPLETION_PROMPT_READY: "chat_completion_prompt_ready",
    VARIABLES_UPDATED: "variables_updated",
    LOREBOOK_UPDATED: "lorebook_updated",
  };

  const iframeEvents = {
    MESSAGE_IFRAME_RENDER_STARTED: "message_iframe_render_started",
    MESSAGE_IFRAME_RENDER_ENDED: "message_iframe_render_ended",
    GENERATION_STARTED: "generation_started",
    STREAM_TOKEN_RECEIVED_FULLY: "stream_token_received_fully",
    STREAM_TOKEN_RECEIVED_INCREMENTALLY: "stream_token_received_incrementally",
    GENERATION_ENDED: "generation_ended",
  };

  const rawTavernHelper: Record<string, unknown> = {
    getAllVariables,
    getVariables,
    replaceVariables,
    insertOrAssignVariables,
    insertVariables: insertOrAssignVariables,
    updateVariablesWith,
    deleteVariable,
    getChatMessages,
    setChatMessage,
    setChatMessages,
    createChatMessages,
    deleteChatMessages,
    getCurrentMessageId,
    getLastMessageId,
    getCharWorldbookNames,
    getWorldbookNames,
    getLorebookEntries,
    setLorebookEntries,
    createLorebookEntries,
    deleteLorebookEntries,
    getLorebookSettings,
    getWorldbook: getLorebookEntries,
    replaceWorldbook: setLorebookEntries,
    createWorldbookEntries: createLorebookEntries,
    deleteWorldbookEntries: deleteLorebookEntries,
    updateWorldbookWith,
    getChatMessage: getChatMessages,
    getGlobalVariable,
    setGlobalVariable,
    getAudioList,
    playAudio,
    pauseAudio,
    stopAudio,
    insertAudioList,
    replaceAudioList,
    getPresetNames,
    getPreset,
    replacePreset,
    updatePresetWith,
    getScriptId,
    getScriptName,
    getScriptInfo,
    getScriptButtons,
    replaceScriptButtons,
    getButtonEvent,
    getTavernRegexes,
    replaceTavernRegexes,
    updateTavernRegexesWith,
    formatAsTavernRegexedString,
    generate,
    generateRaw,
    stopGenerationById,
    stopAllGeneration,
    triggerSlash,
    triggerSlashWithResult: triggerSlash,
    eventOn,
    eventOnWithoutBeingBlocked: eventOn,
    eventOnce,
    eventEmit,
    eventRemoveListener,
    eventMakeLast: eventOn,
    eventMakeFirst: eventOn,
    eventClearEvent,
    eventClearAll,
    eventClearListener: eventRemoveListener,
    tavern_events: tavernEvents,
    iframe_events: iframeEvents,
    waitGlobalInitialized,
    errorCatched,
    getMessageId: getCurrentMessageId,
    getIframeName,
    reloadIframe,
    getCurrentPersonaName,
    getCharData,
    substitudeMacros,
    substituteMacros: substitudeMacros,
    substituteParams: substitudeMacros,
  };

  const tavernHelperProxy = wrapApiWithDiagnostics(rawTavernHelper, "TavernHelper", diagnostics);

  const rawMvu: Record<string, unknown> = {
    events: {
      VARIABLE_INITIALIZED: "mvu_variable_initialized",
      VARIABLE_UPDATE_STARTED: "mvu_variable_update_started",
      VARIABLE_UPDATE_ENDED: "mvu_variable_update_ended",
      SINGLE_VARIABLE_UPDATED: "mvu_single_variable_updated",
    },
    getMvuData: (option?: unknown) => {
      const { messageId } = extractScope(option);
      const resolved = resolveMessageStatData(messageId);
      return {
        stat_data: resolved,
        display_data: deepClone(resolved),
        delta_data: {},
      };
    },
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
    setMvuVariable: (
      mvuData: { stat_data?: Record<string, unknown> } | null | undefined,
      path: string,
      value: unknown,
    ) => {
      const root = mvuData?.stat_data ? mvuData.stat_data : statData;
      const segs = String(path || "")
        .replace(/^stat_data[./]/, "")
        .split(/[./]/)
        .filter(Boolean);
      if (segs.length === 0) return false;
      let cur = root;
      for (let i = 0; i < segs.length - 1; i++) {
        const seg = segs[i];
        if (!cur[seg] || typeof cur[seg] !== "object") cur[seg] = {};
        cur = cur[seg] as Record<string, unknown>;
      }
      cur[segs[segs.length - 1]] = deepClone(value);
      replaceVariables({ stat_data: root });
      return true;
    },
    parseMessage: async () => ({
      stat_data: deepClone(statData),
      display_data: deepClone(statData),
      delta_data: {},
    }),
    isMvuAvailable: () => true,
  };

  const mvuProxy = wrapApiWithDiagnostics(rawMvu, "Mvu", diagnostics);

  const extensionSettingsCache: Record<string, unknown> = {};
  const saveSettingsDebounced = () => {};
  const saveSettings = async () => true;
  const saveMetadataDebounced = () => {};

  const rawSillyTavern: Record<string, unknown> = {
    saveSettingsDebounced,
    saveSettings,
    saveMetadataDebounced,
    getContext: () => ({
      name1: getCurrentPersonaName(),
      name2: String(seed.charData?.name || ""),
      characterId: 0,
      this_chid: 0,
      chatId: "elaina_theater",
      groupId: null,
      onlineStatus: "online",
      getCurrentChatId: () => "elaina_theater",
      substituteParams: substitudeMacros,
      setExtensionPrompt: () => {},
      characters: [deepClone(seed.charData || { name: "" })],
      chat: deepClone(chatMessages),
      chatMetadata: { variables: buildVarEnvelope("chat") },
      extensionSettings: extensionSettingsCache,
      saveSettingsDebounced,
      saveSettings,
      saveMetadataDebounced,
      eventSource: {
        on: eventOn,
        once: eventOnce,
        emit: eventEmit,
        removeListener: eventRemoveListener,
        off: eventRemoveListener,
      },
      event_types: tavernEvents,
      generate: async () => {
        const virtualWin = window as unknown as {
          __elainaConsumeVirtualComposer?: () => string;
        };
        const pending = virtualWin.__elainaConsumeVirtualComposer?.() ?? "";
        if (pending.trim()) {
          await triggerSlash(`/send ${pending.trim()}`);
        } else {
          await triggerSlash("/trigger");
        }
      },
      executeSlashCommands: (cmd: string) => triggerSlash(cmd),
      executeSlashCommandsWithOptions: (cmd: string) => triggerSlash(cmd),
      saveMetadata: async () => true,
      reloadCurrentChat: async () => true,
    }),
  };
  const sillyTavernProxy = wrapApiWithDiagnostics(rawSillyTavern, "SillyTavern", diagnostics);

  const ejsTemplate = createEjsTemplateRuntime({
    getVariables: (scope) =>
      scope === "global"
        ? deepClone(globalVarsCache)
        : scope === "message"
          ? { stat_data: deepClone(statData) }
          : { ...deepClone(localVars), stat_data: deepClone(statData) },
    setVariable: (path, value, scope) => {
      if (scope === "global") {
        setGlobalVariable(path, value);
      } else {
        insertOrAssignVariables({ [path]: value }, { type: "chat" });
      }
    },
    getStatData: () => deepClone(statData),
    getCharName: () => String(seed.charData?.name || ""),
    getUserName: () => getCurrentPersonaName(),
    getHistoryMessages: () => chatMessages.map((m) => String(m.message || "")),
    getLastUserMessage: () => {
      for (let i = chatMessages.length - 1; i >= 0; i -= 1) {
        if (chatMessages[i]?.is_user || chatMessages[i]?.role === "user") {
          return String(chatMessages[i].message || "");
        }
      }
      return "";
    },
    getLastCharMessage: () => {
      for (let i = chatMessages.length - 1; i >= 0; i -= 1) {
        if (chatMessages[i] && !chatMessages[i].is_user && chatMessages[i].role !== "user") {
          return String(chatMessages[i].message || "");
        }
      }
      return "";
    },
    getLorebookEntries: () =>
      Array.isArray(seed.lorebookEntries) ? deepClone(seed.lorebookEntries) : [],
    getPresetPrompt: (nameOrId) => {
      const target = String(nameOrId || "").trim().toLowerCase();
      const found = (seed.activePreset?.prompts ?? []).find(
        (p) =>
          p.name.trim().toLowerCase() === target ||
          p.identifier.trim().toLowerCase() === target ||
          p.id.trim().toLowerCase() === target,
      );
      return found ? found.content : "";
    },
  });

  const createScopedScriptBridge = (scriptId: string, scriptName: string) => {
    const sid = String(scriptId || "").trim() || getIframeName();
    const sname = String(scriptName || "").trim() || sid;
    const scopedGetScriptId = () => sid;
    const scopedGetScriptName = () => sname;
    const scopedGetScriptInfo = () => ({ id: sid, name: sname, info: "" });
    const scopedGetScriptButtons = () => getScriptButtonsFor(sid);
    const scopedReplaceScriptButtons = (next: Array<Record<string, unknown>>) => {
      replaceScriptButtonsFor(sid, sname, next);
    };
    const scopedRaw: Record<string, unknown> = {
      ...rawTavernHelper,
      getScriptId: scopedGetScriptId,
      getScriptName: scopedGetScriptName,
      getScriptInfo: scopedGetScriptInfo,
      getScriptButtons: scopedGetScriptButtons,
      replaceScriptButtons: scopedReplaceScriptButtons,
    };
    const scopedHelper = wrapApiWithDiagnostics(scopedRaw, "TavernHelper", diagnostics);
    return {
      TavernHelper: scopedHelper,
      getScriptId: scopedGetScriptId,
      getScriptName: scopedGetScriptName,
      getScriptInfo: scopedGetScriptInfo,
      getScriptButtons: scopedGetScriptButtons,
      replaceScriptButtons: scopedReplaceScriptButtons,
      getButtonEvent,
    };
  };

  const win = window as unknown as Record<string, unknown>;
  win.__elainaCreateScopedScriptBridge = createScopedScriptBridge;
  win.TavernHelper = tavernHelperProxy;
  win.tavernHelper = tavernHelperProxy;
  win.EjsTemplate = ejsTemplate;
  win.tavern_events = tavernEvents;
  win.iframe_events = iframeEvents;
  win.Mvu = mvuProxy;
  win.SillyTavern = sillyTavernProxy;
  win.getAllVariables = getAllVariables;
  win.getVariables = getVariables;
  win.replaceVariables = replaceVariables;
  win.insertOrAssignVariables = insertOrAssignVariables;
  win.insertVariables = insertOrAssignVariables;
  win.updateVariablesWith = updateVariablesWith;
  win.deleteVariable = deleteVariable;
  win.getChatMessages = getChatMessages;
  win.setChatMessage = setChatMessage;
  win.setChatMessages = setChatMessages;
  win.createChatMessages = createChatMessages;
  win.deleteChatMessages = deleteChatMessages;
  win.getCurrentMessageId = getCurrentMessageId;
  win.getLastMessageId = getLastMessageId;
  win.getCharWorldbookNames = getCharWorldbookNames;
  win.getWorldbookNames = getWorldbookNames;
  win.getLorebookEntries = getLorebookEntries;
  win.setLorebookEntries = setLorebookEntries;
  win.createLorebookEntries = createLorebookEntries;
  win.deleteLorebookEntries = deleteLorebookEntries;
  win.getLorebookSettings = getLorebookSettings;
  win.getWorldbook = getLorebookEntries;
  win.replaceWorldbook = setLorebookEntries;
  win.createWorldbookEntries = createLorebookEntries;
  win.deleteWorldbookEntries = deleteLorebookEntries;
  win.updateWorldbookWith = updateWorldbookWith;
  win.getChatMessage = getChatMessages;
  win.getGlobalVariable = getGlobalVariable;
  win.setGlobalVariable = setGlobalVariable;
  win.getAudioList = getAudioList;
  win.playAudio = playAudio;
  win.pauseAudio = pauseAudio;
  win.stopAudio = stopAudio;
  win.insertAudioList = insertAudioList;
  win.replaceAudioList = replaceAudioList;
  win.getPresetNames = getPresetNames;
  win.getPreset = getPreset;
  win.replacePreset = replacePreset;
  win.updatePresetWith = updatePresetWith;
  win.getScriptId = getScriptId;
  win.getScriptName = getScriptName;
  win.getScriptInfo = getScriptInfo;
  win.getScriptButtons = getScriptButtons;
  win.replaceScriptButtons = replaceScriptButtons;
  win.getButtonEvent = getButtonEvent;
  win.getTavernRegexes = getTavernRegexes;
  win.replaceTavernRegexes = replaceTavernRegexes;
  win.updateTavernRegexesWith = updateTavernRegexesWith;
  win.formatAsTavernRegexedString = formatAsTavernRegexedString;
  win.generate = generate;
  win.generateRaw = generateRaw;
  win.stopGenerationById = stopGenerationById;
  win.stopAllGeneration = stopAllGeneration;
  win.triggerSlash = triggerSlash;
  win.triggerSlashWithResult = triggerSlash;
  win.eventOn = eventOn;
  win.eventOnWithoutBeingBlocked = eventOn;
  win.eventOnce = eventOnce;
  win.eventEmit = eventEmit;
  win.eventRemoveListener = eventRemoveListener;
  win.eventMakeLast = eventOn;
  win.eventMakeFirst = eventOn;
  win.eventClearEvent = eventClearEvent;
  win.eventClearAll = eventClearAll;
  win.eventClearListener = eventRemoveListener;
  win.waitGlobalInitialized = waitGlobalInitialized;
  win.errorCatched = errorCatched;
  win.getMessageId = getCurrentMessageId;
  win.getIframeName = getIframeName;
  win.reloadIframe = reloadIframe;
  win.getCurrentPersonaName = getCurrentPersonaName;
  win.getCharData = getCharData;
  win.substitudeMacros = substitudeMacros;
  win.substituteMacros = substitudeMacros;
  win.substituteParams = substitudeMacros;
  if (typeof win.z === "undefined") {
    const zShim = createZodShim();
    win.z = zShim;
    win.zod = zShim;
  }
  if (typeof win.lucide === "undefined") {
    win.lucide = {
      createIcons: () => {},
      icons: {},
    };
  }

  // Guard opaque-origin sandboxes where `window.localStorage` throws SecurityError.
  try {
    void window.localStorage.length;
  } catch {
    const memStore = new Map<string, string>();
    const fallbackStorage = {
      get length() {
        return memStore.size;
      },
      clear: () => memStore.clear(),
      getItem: (k: string) => (memStore.has(String(k)) ? memStore.get(String(k))! : null),
      key: (i: number) => Array.from(memStore.keys())[i] ?? null,
      removeItem: (k: string) => {
        memStore.delete(String(k));
      },
      setItem: (k: string, v: string) => {
        memStore.set(String(k), String(v));
      },
    };
    try {
      Object.defineProperty(window, "localStorage", { value: fallbackStorage, configurable: true });
    } catch {
      // ignore if non-configurable
    }
  }

  if (typeof win.toastr === "undefined") {
    const toast = (msg?: unknown) => {
      if (msg) rpc.post({ type: "elaina_th_notice", message: String(msg) });
    };
    win.toastr = { info: toast, success: toast, warning: toast, error: toast };
  }

  return {
    patchSeed(nextSeed: Partial<SandboxSeedContext>, partial = false) {
      if (partial) {
        seed = { ...seed, ...deepClone(nextSeed) };
      } else {
        seed = deepClone(nextSeed as SandboxSeedContext);
      }
      let varsChanged = false;
      let statChanged = false;
      if (inFlightLocalWrites === 0) {
        if ("statData" in nextSeed) {
          const nextStat =
            seed.statData && typeof seed.statData === "object" ? deepClone(seed.statData) : {};
          if (JSON.stringify(nextStat) !== JSON.stringify(statData)) {
            statData = nextStat;
            statChanged = true;
          }
        }
        if ("variables" in nextSeed) {
          const nextLocal = hydrateVarRecord(seed.variables);
          if (JSON.stringify(nextLocal) !== JSON.stringify(localVars)) {
            localVars = nextLocal;
            varsChanged = true;
          }
        }
      }
      if (
        inFlightGlobalWrites === 0 &&
        "globalVars" in nextSeed &&
        seed.globalVars &&
        typeof seed.globalVars === "object"
      ) {
        const nextGlobal = hydrateVarRecord(seed.globalVars);
        if (JSON.stringify(nextGlobal) !== JSON.stringify(globalVarsCache)) {
          globalVarsCache = nextGlobal;
          varsChanged = true;
        }
      }
      if ("chatMessages" in nextSeed) {
        chatMessages = Array.isArray(seed.chatMessages) ? deepClone(seed.chatMessages) : [];
      }
      if ("currentMessageId" in nextSeed) {
        currentMessageId =
          typeof seed.currentMessageId === "number"
            ? seed.currentMessageId
            : Math.max(0, chatMessages.length - 1);
      }
      if ("lastMessageId" in nextSeed) {
        lastMessageId =
          typeof seed.lastMessageId === "number"
            ? seed.lastMessageId
            : Math.max(0, chatMessages.length - 1);
      }
      if (varsChanged || statChanged) {
        emitFromHost("variables_updated", buildVarEnvelope("chat"));
      }
      if (statChanged) {
        emitFromHost("mvu_variable_update_ended", { stat_data: deepClone(statData) });
      }
    },
    emitEvent: emitFromHost,
    async runPromptReadyHook(payload: {
      chat: Array<Record<string, unknown>>;
      dryRun?: boolean;
    }): Promise<Array<Record<string, unknown>>> {
      const eventData: { chat: Array<Record<string, unknown>>; dryRun: boolean } = {
        chat: Array.isArray(payload?.chat) ? deepClone(payload.chat) : [],
        dryRun: Boolean(payload?.dryRun),
      };
      const names = ["chat_completion_prompt_ready", "CHAT_COMPLETION_PROMPT_READY"];
      for (const evName of names) {
        const list = listeners.get(evName);
        if (!list || list.length === 0) continue;
        for (const fn of [...list]) {
          try {
            const ret = fn(eventData);
            if (ret && typeof (ret as Promise<unknown>).then === "function") {
              await ret;
            }
          } catch (err) {
            const msg = err instanceof Error ? err.message : String(err);
            diagnostics.recordScriptError(`prompt_ready(${evName}): ${msg}`);
          }
        }
      }
      return Array.isArray(eventData.chat) ? eventData.chat : [];
    },
  };
}
