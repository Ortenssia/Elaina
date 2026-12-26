/**
 * Isolated V8 SPreset Runtime executing inside `elaina-sandbox` (`sandbox/host.html?mode=preset`).
 *
 * Security invariants:
 * - Runs strictly in the cross-origin `elaina-sandbox` iframe (`sandbox="allow-scripts"`),
 *   with Tauri globals neutralized before boot.
 * - Never touches real `window.top` (a virtual `sandboxWindowProxy` intercepts `.top`,
 *   `.parent`, `.localStorage`, `.SillyTavern`, `.TavernHelper`, and `CustomEvent` dispatch).
 * - Never loads remote `<script src="https://...">` URLs.
 */

import { createEjsTemplateRuntime } from "./ejsRuntime";

export const PRESET_RUNTIME_CHANNEL = "elaina_preset_runtime_v1";
export const ELAINA_HTML_SUMMARY_CLOSE_SENTINEL = "</__elaina_html_summary__>";

/**
 * Shield HTML `<details><summary>...</summary>...</details>` closing tags inside system
 * worldbook prompts so SPreset filters like Meowssiah's `!s.includes('</summary>')`
 * (intended for standalone memory `<summary>` blocks) never drop card UI/status templates.
 */
export function shieldDetailsSummaryInText(text: string): string {
  if (!text || !text.toLowerCase().includes("<details")) return text;
  return text.replace(/<details\b[\s\S]*?<\/details>/gi, (block) =>
    block.replace(/<\/summary\s*>/gi, ELAINA_HTML_SUMMARY_CLOSE_SENTINEL),
  );
}

export function restoreDetailsSummaryInText(text: string): string {
  if (!text || !text.includes(ELAINA_HTML_SUMMARY_CLOSE_SENTINEL)) return text;
  return text.split(ELAINA_HTML_SUMMARY_CLOSE_SENTINEL).join("</summary>");
}

export function shieldRequestSystemDetailsSummaries(
  request: Record<string, unknown>,
): boolean {
  const msgs = request?.messages;
  if (!Array.isArray(msgs)) return false;
  let shielded = false;
  for (const msg of msgs) {
    if (!msg || typeof msg !== "object") continue;
    const role = (msg as { role?: unknown }).role;
    // Only shield system prompts (worldbook/card instructions), never assistant history turns.
    if (role !== "system") continue;
    const content = (msg as { content?: unknown }).content;
    if (typeof content === "string") {
      const next = shieldDetailsSummaryInText(content);
      if (next !== content) {
        (msg as { content: string }).content = next;
        shielded = true;
      }
    } else if (Array.isArray(content)) {
      for (const part of content) {
        if (
          part &&
          typeof part === "object" &&
          typeof (part as { text?: unknown }).text === "string"
        ) {
          const orig = (part as { text: string }).text;
          const next = shieldDetailsSummaryInText(orig);
          if (next !== orig) {
            (part as { text: string }).text = next;
            shielded = true;
          }
        }
      }
    }
  }
  return shielded;
}

export function restoreDetailsSummaryDeep<T>(value: T): T {
  if (typeof value === "string") {
    return restoreDetailsSummaryInText(value) as unknown as T;
  }
  if (Array.isArray(value)) {
    for (let i = 0; i < value.length; i += 1) {
      value[i] = restoreDetailsSummaryDeep(value[i]);
    }
    return value;
  }
  if (value && typeof value === "object") {
    const obj = value as Record<string, unknown>;
    for (const key of Object.keys(obj)) {
      obj[key] = restoreDetailsSummaryDeep(obj[key]);
    }
  }
  return value;
}

export interface SPresetScriptHookPayload {
  enabled: boolean;
  script: string;
}

export interface SPresetToolBindingPayload {
  enabled: boolean;
  name: string;
  description: string;
  parameters?: unknown;
  code: string;
  stealth: boolean;
}

export interface SPresetOutputPreprocessingPayload {
  enabled: boolean;
  script: string;
  consumeToolCalls: boolean;
  toolCallFormatter: SPresetScriptHookPayload;
}

export interface SPresetChatSquashPayload {
  enabled: boolean;
  role: string;
  userPrefix: string;
  userSuffix: string;
  charPrefix: string;
  charSuffix: string;
  enableStopString: boolean;
  stopString: string;
  enableSquashedSeparator: boolean;
  squashedSeparatorString: string;
  separateChatHistory?: boolean;
  userRoleSystem?: boolean;
  prefixSystem?: string;
  suffixSystem?: string;
  conditionalEnabled?: boolean;
  conditionalTag?: string;
  squashedPostScriptEnable?: boolean;
  squashedPostScriptEnabled?: boolean;
  squashedPostScript?: string;
  squashedPostScriptRole?: string;
}

export interface SPresetConfigPayload {
  chatSquash: SPresetChatSquashPayload;
  toolBindings: Record<string, SPresetToolBindingPayload>;
  finalRequestProcessing: SPresetScriptHookPayload;
  outputPreprocessing: SPresetOutputPreprocessingPayload;
  forcedPostProcessing: { enabled: boolean; mode: string };
}

export interface PresetRuntimeContext {
  chatId: string;
  charName: string;
  userName: string;
  chat?: Array<Record<string, unknown>>;
  chatMetadata?: Record<string, unknown>;
  chatCompletionSettings?: Record<string, unknown>;
  variables?: Record<string, unknown>;
  localVars?: Record<string, unknown>;
  cardVars?: Record<string, unknown>;
  globalVars?: Record<string, unknown>;
  statData?: Record<string, unknown>;
  lorebookEntries?: Array<{ book: string; name: string; content: string }>;
}

interface VirtualStorage {
  storage: Storage;
  load(entries: Record<string, string>): void;
  drainMutations(): Record<string, string | null>;
  snapshot(): Record<string, string>;
}

function createVirtualStorage(): VirtualStorage {
  const data = new Map<string, string>();
  const dirty = new Map<string, string | null>();

  const api = {
    get length() {
      return data.size;
    },
    key(index: number): string | null {
      const keys = Array.from(data.keys());
      return index >= 0 && index < keys.length ? keys[index] : null;
    },
    getItem(key: string): string | null {
      const k = String(key);
      return data.has(k) ? data.get(k)! : null;
    },
    setItem(key: string, value: string): void {
      const k = String(key);
      const v = String(value);
      data.set(k, v);
      dirty.set(k, v);
    },
    removeItem(key: string): void {
      const k = String(key);
      if (data.delete(k)) {
        dirty.set(k, null);
      }
    },
    clear(): void {
      for (const k of data.keys()) {
        dirty.set(k, null);
      }
      data.clear();
    },
  };

  const storage = new Proxy(api as unknown as Storage, {
    get(target, prop, receiver) {
      if (typeof prop === "string" && !(prop in target)) {
        return data.has(prop) ? data.get(prop) : undefined;
      }
      const val = Reflect.get(target, prop, receiver);
      return typeof val === "function" ? val.bind(target) : val;
    },
    set(target, prop, value) {
      if (typeof prop === "string" && !(prop in target)) {
        api.setItem(prop, String(value));
        return true;
      }
      return false;
    },
    deleteProperty(_target, prop) {
      if (typeof prop === "string") {
        api.removeItem(prop);
        return true;
      }
      return false;
    },
  });

  return {
    storage,
    load(entries: Record<string, string>) {
      data.clear();
      dirty.clear();
      for (const [k, v] of Object.entries(entries ?? {})) {
        data.set(k, String(v));
      }
    },
    drainMutations() {
      const out: Record<string, string | null> = {};
      for (const [k, v] of dirty.entries()) {
        out[k] = v;
      }
      dirty.clear();
      return out;
    },
    snapshot() {
      const out: Record<string, string> = {};
      for (const [k, v] of data.entries()) {
        out[k] = v;
      }
      return out;
    },
  };
}

function quickHash(text: string): string {
  let h = 2166136261;
  for (let i = 0; i < text.length; i++) {
    h ^= text.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return `${text.length}:${h >>> 0}`;
}

function createSandboxEnvironment(
  vLocal: VirtualStorage,
  vSession: VirtualStorage,
  contextRef: { current: PresetRuntimeContext },
  liveStateRef: {
    chatMetadata: Record<string, unknown>;
    variables: Record<string, unknown>;
    cardVars: Record<string, unknown>;
    globalVars: Record<string, unknown>;
    statData: Record<string, unknown>;
  },
) {
  const events = new EventTarget();
  const bag: Record<PropertyKey, unknown> = Object.create(null);

  const hydrateMap = (src?: Record<string, unknown>): Record<string, unknown> => {
    const out: Record<string, unknown> = {};
    if (!src || typeof src !== "object") return out;
    for (const [k, v] of Object.entries(src)) {
      if (v === undefined) continue;
      if (typeof v === "string") {
        const trimmed = v.trim();
        if (
          (trimmed.startsWith("{") && trimmed.endsWith("}")) ||
          (trimmed.startsWith("[") && trimmed.endsWith("]"))
        ) {
          try {
            out[k] = JSON.parse(trimmed);
            continue;
          } catch {
            // keep string
          }
        }
      }
      out[k] = v;
    }
    return out;
  };

  const stShim = {
    getContext: () => ({
      chatId: contextRef.current.chatId,
      getCurrentChatId: () => contextRef.current.chatId,
      name1: contextRef.current.userName,
      name2: contextRef.current.charName,
      chat: Array.isArray(contextRef.current.chat) ? contextRef.current.chat : [],
      chatMetadata: liveStateRef.chatMetadata,
      chatCompletionSettings:
        contextRef.current.chatCompletionSettings &&
        typeof contextRef.current.chatCompletionSettings === "object"
          ? contextRef.current.chatCompletionSettings
          : { prompts: [], prompt_order: [] },
      extensionSettings: {},
      saveMetadata: () => Promise.resolve(),
      saveMetadataDebounced: () => {},
    }),
    extensionSettings: {},
    saveSettingsDebounced: () => {},
    saveMetadata: () => Promise.resolve(),
    saveMetadataDebounced: () => {},
  };

  const thShim = {
    getVariables: (opt?: { type?: string }) => {
      const kind = String(opt?.type ?? "chat").toLowerCase();
      if (kind === "global") return { ...hydrateMap(liveStateRef.globalVars) };
      if (kind === "character" || kind === "card") return { ...hydrateMap(liveStateRef.cardVars) };
      if (kind === "message") return { stat_data: { ...liveStateRef.statData } };
      return {
        ...hydrateMap(liveStateRef.cardVars),
        ...hydrateMap(liveStateRef.variables),
        stat_data: { ...liveStateRef.statData },
      };
    },
    getChatMessages: (range?: number | string) => {
      const list = Array.isArray(contextRef.current.chat) ? contextRef.current.chat : [];
      if (typeof range === "number") {
        const idx = range < 0 ? list.length + range : range;
        return idx >= 0 && idx < list.length ? [list[idx]] : [];
      }
      if (typeof range === "string" && /^-?\d+$/.test(range.trim())) {
        const n = Number(range.trim());
        const idx = n < 0 ? list.length + n : n;
        return idx >= 0 && idx < list.length ? [list[idx]] : [];
      }
      return list;
    },
    getLastMessageId: () =>
      Math.max(0, (Array.isArray(contextRef.current.chat) ? contextRef.current.chat.length : 1) - 1),
  };

  const ejsShim = createEjsTemplateRuntime({
    getVariables: (scope) => {
      if (scope === "global") return { ...hydrateMap(liveStateRef.globalVars) };
      if (scope === "message") return { stat_data: { ...liveStateRef.statData } };
      // Precedence in `ejsRuntime.getvar`: localVars -> cardVars -> globalVars -> stat_data.
      return {
        ...hydrateMap(liveStateRef.cardVars),
        ...hydrateMap(liveStateRef.variables),
        stat_data: { ...liveStateRef.statData },
      };
    },
    setVariable: (path, value, scope) => {
      if (scope === "global") liveStateRef.globalVars[path] = value;
      else liveStateRef.variables[path] = value;
    },
    getStatData: () => liveStateRef.statData,
    getCharName: () => contextRef.current.charName,
    getUserName: () => contextRef.current.userName,
    getHistoryMessages: () =>
      (Array.isArray(contextRef.current.chat) ? contextRef.current.chat : []).map((m) =>
        String((m as { mes?: unknown; message?: unknown }).mes ?? (m as { message?: unknown }).message ?? ""),
      ),
    getMessageCount: () =>
      Array.isArray(contextRef.current.chat) ? contextRef.current.chat.length : 0,
    isFirstTurn: () =>
      (Array.isArray(contextRef.current.chat) ? contextRef.current.chat.length : 0) <= 1,
    getRunType: () => "normal",
    getLastUserMessage: () => {
      const list = Array.isArray(contextRef.current.chat) ? contextRef.current.chat : [];
      for (let i = list.length - 1; i >= 0; i -= 1) {
        const m = list[i] as { is_user?: boolean; role?: string; mes?: unknown; message?: unknown };
        if (m?.is_user === true || m?.role === "user") {
          return String(m.mes ?? m.message ?? "");
        }
      }
      return "";
    },
    getLastCharMessage: () => {
      const list = Array.isArray(contextRef.current.chat) ? contextRef.current.chat : [];
      for (let i = list.length - 1; i >= 0; i -= 1) {
        const m = list[i] as { is_user?: boolean; role?: string; mes?: unknown; message?: unknown };
        if (m && m.is_user !== true && m.role !== "user") {
          return String(m.mes ?? m.message ?? "");
        }
      }
      return "";
    },
    getLorebookEntries: () =>
      Array.isArray(contextRef.current.lorebookEntries) ? contextRef.current.lorebookEntries : [],
    getPresetPrompt: (nameOrId) => {
      const target = String(nameOrId || "").trim().toLowerCase();
      const prompts = Array.isArray(
        (contextRef.current.chatCompletionSettings as { prompts?: unknown } | undefined)?.prompts,
      )
        ? ((contextRef.current.chatCompletionSettings as { prompts: Array<Record<string, unknown>> })
            .prompts)
        : [];
      const found = prompts.find(
        (p) =>
          String(p.name ?? "").trim().toLowerCase() === target ||
          String(p.identifier ?? "").trim().toLowerCase() === target,
      );
      return found ? String(found.content ?? "") : "";
    },
  });

  const winProxy: Record<PropertyKey, unknown> = new Proxy(bag, {
    get(target, prop) {
      if (prop === "window" || prop === "self" || prop === "globalThis" || prop === "top" || prop === "parent") {
        return winProxy;
      }
      if (prop === "localStorage") return vLocal.storage;
      if (prop === "sessionStorage") return vSession.storage;
      if (prop === "SillyTavern") return stShim;
      if (prop === "TavernHelper") return thShim;
      if (prop === "EjsTemplate") return ejsShim;
      if (prop === "CustomEvent") return CustomEvent;
      if (prop === "Event") return Event;
      if (prop === "dispatchEvent") return events.dispatchEvent.bind(events);
      if (prop === "addEventListener") return events.addEventListener.bind(events);
      if (prop === "removeEventListener") return events.removeEventListener.bind(events);
      if (prop in target) return target[prop];
      const hostVal = Reflect.get(globalThis, prop);
      if (typeof hostVal === "function") {
        // Keep constructors (Object, Array, RegExp, Map, Set, Date, JSON, Promise, etc.) intact
        const name = (hostVal as { name?: string }).name ?? "";
        if (name && /^[A-Z]/.test(name)) return hostVal;
        return hostVal.bind(globalThis);
      }
      return hostVal;
    },
    set(target, prop, value) {
      target[prop] = value;
      return true;
    },
    has(target, prop) {
      return prop in target || prop in globalThis;
    },
    deleteProperty(target, prop) {
      delete target[prop];
      return true;
    },
  });

  return { winProxy, bag, stShim, thShim, ejsShim };
}

function hydrateKnownOracleState(
  vLocal: VirtualStorage,
  bag: Record<PropertyKey, unknown>,
): void {
  const raw = vLocal.storage.getItem("CatGod_Oracle_State");
  if (!raw) {
    delete bag.CatGodOracle;
    return;
  }
  try {
    const parsed = JSON.parse(raw);
    if (parsed && typeof parsed === "object") {
      bag.CatGodOracle = {
        active: true,
        state: parsed,
      };
    }
  } catch {
    // Ignore malformed JSON in user storage
  }
}

/**
 * Applies optional SPreset `forcedPostProcessing` (`merge`, `semi`, `strict`, etc.).
 * Treats `enabled !== true` or empty/whitespace/`"none"` `mode` (e.g. `Meowssiah-2.1.9-3`
 * `{ enabled: true, mode: "" }`) as a strict no-op without mutating `request.messages`.
 */
export function applyForcedPostProcessing(
  request: Record<string, unknown>,
  fp?: { enabled?: boolean; mode?: string } | null,
): void {
  if (!fp?.enabled) return;
  const mode = String(fp.mode ?? "").trim().toLowerCase();
  if (!mode || mode === "none") return;
  if (!Array.isArray(request.messages) || request.messages.length <= 1) return;

  const isMergeMode =
    mode === "merge" ||
    mode === "merge_tools" ||
    mode === "semi" ||
    mode === "semi_tools" ||
    mode === "strict" ||
    mode === "strict_tools";
  if (!isMergeMode) return;

  const isStrict = mode === "strict" || mode === "strict_tools";
  const rawMsgs = request.messages as Array<Record<string, unknown>>;
  const normalized: Array<Record<string, unknown>> = [];

  for (let i = 0; i < rawMsgs.length; i += 1) {
    const item = rawMsgs[i];
    if (!item || typeof item !== "object") continue;
    const role = String(item.role ?? "user");
    const effectiveRole = isStrict && i > 0 && role === "system" ? "user" : role;
    const prev = normalized[normalized.length - 1];
    if (
      prev &&
      String(prev.role ?? "") === effectiveRole &&
      typeof prev.content === "string" &&
      typeof item.content === "string" &&
      !("tool_calls" in prev) &&
      !("tool_calls" in item) &&
      effectiveRole !== "tool"
    ) {
      prev.content = prev.content ? `${prev.content}\n\n${item.content}` : item.content;
    } else {
      normalized.push(effectiveRole === role ? { ...item } : { ...item, role: effectiveRole });
    }
  }

  request.messages = normalized;
}

function extractMessageTextAndMedia(content: unknown): {
  text: string;
  mediaParts: Array<Record<string, unknown>>;
} {
  if (typeof content === "string") {
    return { text: content, mediaParts: [] };
  }
  if (Array.isArray(content)) {
    const textChunks: string[] = [];
    const mediaParts: Array<Record<string, unknown>> = [];
    for (const part of content) {
      if (typeof part === "string") {
        textChunks.push(part);
      } else if (part && typeof part === "object") {
        const obj = part as Record<string, unknown>;
        if (obj.type === "text" && typeof obj.text === "string") {
          textChunks.push(obj.text);
        } else {
          mediaParts.push(obj);
        }
      }
    }
    return { text: textChunks.join("\n"), mediaParts };
  }
  return { text: "", mediaParts: [] };
}

function buildMessageContentWithMedia(
  text: string,
  mediaParts: Array<Record<string, unknown>>,
): string | Array<Record<string, unknown>> {
  if (mediaParts.length === 0) return text;
  const parts: Array<Record<string, unknown>> = [];
  if (text.length > 0) {
    parts.push({ type: "text", text });
  }
  for (const media of mediaParts) {
    parts.push(media);
  }
  return parts;
}

function stripTagFromContent(content: unknown, tag: string): unknown {
  if (!tag) return content;
  if (typeof content === "string") {
    return content.split(tag).join("");
  }
  if (Array.isArray(content)) {
    return content.map((part) => {
      if (
        part &&
        typeof part === "object" &&
        (part as Record<string, unknown>).type === "text" &&
        typeof (part as Record<string, unknown>).text === "string"
      ) {
        return {
          ...(part as Record<string, unknown>),
          text: ((part as { text: string }).text).split(tag).join(""),
        };
      }
      return part;
    });
  }
  return content;
}

export function applyChatSquash(
  request: Record<string, unknown>,
  cs: SPresetChatSquashPayload,
): void {
  if (!cs?.enabled || !Array.isArray(request.messages)) return;
  let msgs = request.messages as Array<Record<string, unknown>>;
  if (msgs.length === 0) return;

  // 1. Conditional gating (`conditionalEnabled` + `conditionalTag`)
  if (cs.conditionalEnabled) {
    const tag = String(cs.conditionalTag ?? "").trim();
    if (tag) {
      const hasTag = msgs.some((m) => extractMessageTextAndMedia(m?.content).text.includes(tag));
      if (!hasTag) {
        return;
      }
      msgs = msgs.map((m) => ({
        ...m,
        content: stripTagFromContent(m?.content, tag),
      }));
    }
  }

  const sep =
    cs.enableSquashedSeparator && cs.squashedSeparatorString
      ? `\n${cs.squashedSeparatorString}\n`
      : "\n\n";
  const prefixSystem = cs.prefixSystem ?? "";
  const suffixSystem = cs.suffixSystem ?? "";
  const userRoleSystem = Boolean(cs.userRoleSystem);

  const normalizeRole = (rawRole: unknown, fallback: "system" | "user" | "assistant"): "system" | "user" | "assistant" => {
    const r = String(rawRole ?? "").trim().toLowerCase();
    const resolved = r === "user" || r === "assistant" || r === "system" ? r : fallback;
    if (userRoleSystem && resolved === "system") return "user";
    return resolved;
  };

  const formatForSquash = (
    m: Record<string, unknown>,
  ): { text: string; mediaParts: Array<Record<string, unknown>> } => {
    const { text, mediaParts } = extractMessageTextAndMedia(m?.content);
    if (!text.trim() && mediaParts.length === 0) {
      return { text: "", mediaParts: [] };
    }
    const role = String(m?.role ?? "").toLowerCase();
    let formatted = text;
    if (text.trim()) {
      if (role === "user") {
        formatted = `${cs.userPrefix || ""}${text}${cs.userSuffix || ""}`;
      } else if (role === "assistant") {
        formatted = `${cs.charPrefix || ""}${text}${cs.charSuffix || ""}`;
      } else if (role === "system") {
        formatted = `${prefixSystem}${text}${suffixSystem}`;
      }
    }
    return { text: formatted, mediaParts };
  };

  const squashSlice = (
    slice: Array<Record<string, unknown>>,
    targetRole: "system" | "user" | "assistant",
  ): Record<string, unknown> | null => {
    const parts: string[] = [];
    const mediaParts: Array<Record<string, unknown>> = [];
    for (const m of slice) {
      const { text, mediaParts: mp } = formatForSquash(m);
      if (text.trim()) parts.push(text);
      if (mp.length > 0) mediaParts.push(...mp);
    }
    if (parts.length === 0 && mediaParts.length === 0) return null;
    return {
      role: targetRole,
      content: buildMessageContentWithMedia(parts.join(sep), mediaParts),
    };
  };

  const formatStandaloneSystem = (m: Record<string, unknown>): Record<string, unknown> => {
    const { text, mediaParts } = extractMessageTextAndMedia(m?.content);
    const wrapped =
      text.trim() && (prefixSystem || suffixSystem)
        ? `${prefixSystem}${text}${suffixSystem}`
        : text;
    return {
      ...m,
      role: userRoleSystem ? "user" : "system",
      content: buildMessageContentWithMedia(wrapped, mediaParts),
    };
  };

  const squashedRole = normalizeRole(cs.role, "system");
  const outMessages: Array<Record<string, unknown>> = [];

  if (cs.separateChatHistory) {
    // Preserve leading and trailing system prompts outside the chat history span while squashing
    // the conversation history (from first non-system message through last non-system message).
    const firstChatIdx = msgs.findIndex((m) => String(m?.role ?? "").toLowerCase() !== "system");
    let lastChatIdx = -1;
    for (let i = msgs.length - 1; i >= 0; i -= 1) {
      if (String(msgs[i]?.role ?? "").toLowerCase() !== "system") {
        lastChatIdx = i;
        break;
      }
    }
    if (firstChatIdx === -1 || lastChatIdx === -1) {
      const squashed = squashSlice(msgs, squashedRole);
      if (squashed) outMessages.push(squashed);
    } else {
      for (let i = 0; i < firstChatIdx; i += 1) {
        outMessages.push(formatStandaloneSystem(msgs[i]));
      }
      const squashedChat = squashSlice(msgs.slice(firstChatIdx, lastChatIdx + 1), squashedRole);
      if (squashedChat) outMessages.push(squashedChat);
      for (let i = lastChatIdx + 1; i < msgs.length; i += 1) {
        outMessages.push(formatStandaloneSystem(msgs[i]));
      }
    }
  } else {
    const squashed = squashSlice(msgs, squashedRole);
    if (squashed) outMessages.push(squashed);
  }

  // Optional squashed post-script message
  const postScriptEnabled = Boolean(cs.squashedPostScriptEnable ?? cs.squashedPostScriptEnabled);
  const postScriptBody = String(cs.squashedPostScript ?? "");
  if (postScriptEnabled && postScriptBody.trim()) {
    const postRole = normalizeRole(cs.squashedPostScriptRole, "user");
    outMessages.push({
      role: postRole,
      content: postScriptBody,
    });
  }

  if (outMessages.length > 0) {
    request.messages = outMessages;
  }

  if (cs.enableStopString && cs.stopString.trim()) {
    let extraStops: string[] = [];
    try {
      const parsed = JSON.parse(cs.stopString);
      if (Array.isArray(parsed)) {
        extraStops = parsed.map(String).filter((s) => s.length > 0);
      } else if (typeof parsed === "string" && parsed.length > 0) {
        extraStops = [parsed];
      }
    } catch {
      extraStops = cs.stopString
        .split(/\r?\n/)
        .map((line) => line.trim())
        .filter((line) => line.length > 0);
    }
    if (extraStops.length > 0) {
      const existing = Array.isArray(request.stop) ? (request.stop as string[]) : [];
      request.stop = [...new Set([...existing, ...extraStops])];
    }
  }
}

function resolveToolBindingDefinition(
  binding: SPresetToolBindingPayload,
  compileAndRun: <T>(source: string, isBody: boolean) => T,
  warnings: string[],
): Record<string, unknown> | null {
  if (!binding.enabled) return null;
  if (
    binding.name &&
    binding.parameters &&
    typeof binding.parameters === "object" &&
    !Array.isArray(binding.parameters)
  ) {
    return {
      type: "function",
      function: {
        name: binding.name,
        description: binding.description || "",
        parameters: binding.parameters,
      },
    };
  }
  if (binding.code.trim()) {
    try {
      const spec = compileAndRun<Record<string, unknown>>(binding.code, true);
      if (spec && typeof spec === "object" && typeof spec.name === "string") {
        return {
          type: "function",
          function: {
            name: spec.name,
            description: typeof spec.description === "string" ? spec.description : "",
            parameters: spec.parameters ?? { type: "object", properties: {} },
          },
        };
      }
    } catch (err) {
      warnings.push(`ToolBinding(${binding.name || "unnamed"}) 编译失败: ${String(err)}`);
    }
  }
  return null;
}

function neutralizeTauriGlobalsInPresetRuntime(): void {
  const win = window as unknown as Record<string, unknown>;
  for (const key of ["__TAURI__", "__TAURI_IPC__", "__TAURI_METADATA__", "__TAURI_INTERNALS__"]) {
    try {
      delete win[key];
    } catch {
      try {
        Object.defineProperty(win, key, {
          value: undefined,
          writable: false,
          configurable: false,
        });
      } catch {
        // Protected by cross-origin sandbox
      }
    }
  }
}

export function bootPresetRuntime(): void {
  neutralizeTauriGlobalsInPresetRuntime();

  const vLocal = createVirtualStorage();
  const vSession = createVirtualStorage();
  const contextRef: { current: PresetRuntimeContext } = {
    current: { chatId: "", charName: "", userName: "" },
  };
  const liveStateRef = {
    chatMetadata: {} as Record<string, unknown>,
    variables: {} as Record<string, unknown>,
    cardVars: {} as Record<string, unknown>,
    globalVars: {} as Record<string, unknown>,
    statData: {} as Record<string, unknown>,
  };
  const { winProxy, bag, stShim, thShim, ejsShim } = createSandboxEnvironment(
    vLocal,
    vSession,
    contextRef,
    liveStateRef,
  );

  const fnCache = new Map<string, unknown>();
  let streamingOutputState: Record<string, unknown> = {};

  function compileExpression<T>(source: string, isFunctionBody = false): T {
    const key = `${isFunctionBody ? "B" : "E"}:${quickHash(source)}`;
    if (fnCache.has(key)) {
      return fnCache.get(key) as T;
    }
    const normalizedSource = isFunctionBody
      ? source
      : source.trim().replace(/;+\s*$/, "");
    const wrapperBody = isFunctionBody
      ? normalizedSource
      : `return (\n${normalizedSource}\n);`;
    const factory = new Function(
      "window",
      "self",
      "globalThis",
      "localStorage",
      "sessionStorage",
      "SillyTavern",
      "TavernHelper",
      "EjsTemplate",
      wrapperBody,
    );
    const evaluated = factory(
      winProxy,
      winProxy,
      winProxy,
      vLocal.storage,
      vSession.storage,
      stShim,
      thShim,
      ejsShim,
    ) as T;
    if (fnCache.size > 32) {
      const oldest = fnCache.keys().next().value;
      if (oldest) fnCache.delete(oldest);
    }
    fnCache.set(key, evaluated);
    return evaluated;
  }

  async function handlePrepareRequest(payload: {
    spreset: SPresetConfigPayload;
    request: Record<string, unknown>;
    storage: Record<string, string>;
    context: PresetRuntimeContext;
  }) {
    const warnings: string[] = [];
    const clonedChat: Array<Record<string, unknown>> = Array.isArray(payload.context?.chat)
      ? payload.context.chat.map((item) => {
          if (!item || typeof item !== "object") return {};
          const rawExtra = (item as { extra?: unknown }).extra;
          const extraClone =
            rawExtra && typeof rawExtra === "object" && !Array.isArray(rawExtra)
              ? JSON.parse(JSON.stringify(rawExtra))
              : {};
          return { ...item, extra: extraClone };
        })
      : [];
    const initialChatExtras = clonedChat.map((item, idx) => {
      const turnId =
        typeof item.turn_id === "string" && item.turn_id.trim()
          ? item.turn_id.trim()
          : typeof item.turnId === "string" && item.turnId.trim()
            ? item.turnId.trim()
            : `floor_${idx}`;
      return {
        key: turnId,
        json: JSON.stringify(item.extra ?? {}),
      };
    });
    contextRef.current = {
      ...(payload.context ?? { chatId: "", charName: "", userName: "" }),
      chat: clonedChat,
    };
    const initialMetaJson = JSON.stringify(payload.context?.chatMetadata ?? {});
    liveStateRef.chatMetadata =
      payload.context?.chatMetadata && typeof payload.context.chatMetadata === "object"
        ? JSON.parse(initialMetaJson)
        : {};
    const incomingLocalVars =
      payload.context?.variables && typeof payload.context.variables === "object"
        ? payload.context.variables
        : payload.context?.localVars && typeof payload.context.localVars === "object"
          ? payload.context.localVars
          : {};
    liveStateRef.variables = { ...incomingLocalVars };
    liveStateRef.cardVars =
      payload.context?.cardVars && typeof payload.context.cardVars === "object"
        ? { ...payload.context.cardVars }
        : {};
    liveStateRef.globalVars =
      payload.context?.globalVars && typeof payload.context.globalVars === "object"
        ? { ...payload.context.globalVars }
        : {};
    liveStateRef.statData =
      payload.context?.statData && typeof payload.context.statData === "object"
        ? JSON.parse(JSON.stringify(payload.context.statData))
        : {};
    vLocal.load(payload.storage ?? {});
    hydrateKnownOracleState(vLocal, bag);
    delete bag.__catgodFinalSentPayload;

    let req: Record<string, unknown> = JSON.parse(JSON.stringify(payload.request ?? {}));
    const sp = payload.spreset;

    // 1. Register enabled ToolBindings into `request.tools`
    const boundTools: Record<string, unknown>[] = [];
    for (const binding of Object.values(sp.toolBindings ?? {})) {
      const def = resolveToolBindingDefinition(binding, compileExpression, warnings);
      if (def) boundTools.push(def);
    }
    if (boundTools.length > 0) {
      const existing = Array.isArray(req.tools) ? (req.tools as Record<string, unknown>[]) : [];
      req.tools = [...existing, ...boundTools];
    }

    // 2. Optional ChatSquash
    if (sp.chatSquash?.enabled) {
      applyChatSquash(req, sp.chatSquash);
    }

    // 3. FinalRequestProcessing
    if (sp.finalRequestProcessing?.enabled && sp.finalRequestProcessing.script?.trim()) {
      const didShieldDetailsSummary = shieldRequestSystemDetailsSummaries(req);
      try {
        const fn = compileExpression<
          (arg: { request: Record<string, unknown> }) => Promise<Record<string, unknown>> | Record<string, unknown>
        >(sp.finalRequestProcessing.script, false);
        if (typeof fn === "function") {
          const result = await fn({ request: req });
          if (result && typeof result === "object") {
            req = result;
          }
        } else {
          warnings.push("FinalRequestProcessing 未返回可执行函数，已回退原始请求");
        }
      } finally {
        if (didShieldDetailsSummary) {
          if (Array.isArray(req.messages)) {
            restoreDetailsSummaryDeep(req.messages);
          }
          restoreDetailsSummaryDeep(liveStateRef.chatMetadata);
          if (Array.isArray(contextRef.current.chat)) {
            for (const item of contextRef.current.chat) {
              if (item && typeof item === "object" && item.extra) {
                restoreDetailsSummaryDeep(item.extra);
              }
            }
          }
          if (bag.__catgodFinalSentPayload) {
            restoreDetailsSummaryDeep(bag.__catgodFinalSentPayload);
          }
        }
      }
    }

    // 4. Optional ForcedPostProcessing (empty `mode: ""` is guarded as a clean no-op)
    if (sp?.forcedPostProcessing?.enabled) {
      applyForcedPostProcessing(req, sp.forcedPostProcessing);
    }

    const storageMutations = vLocal.drainMutations();
    let chatMetadata: Record<string, unknown> | undefined;
    let chatMetadataChanged = false;
    try {
      const nextMetaJson = JSON.stringify(liveStateRef.chatMetadata);
      if (nextMetaJson !== initialMetaJson) {
        chatMetadata = JSON.parse(nextMetaJson);
        chatMetadataChanged = true;
      }
    } catch {
      // ignore non-serializable metadata mutations
    }

    // Collect any `chat[idx].extra` mutations performed by `FinalRequestProcessing` so the
    // backend persists them onto the corresponding `TheaterStoryNode` / `TheaterTurn`.
    const chatExtraUpdates: Record<string, Record<string, unknown>> = {};
    let hasChatExtraUpdates = false;
    const liveChat = Array.isArray(contextRef.current.chat) ? contextRef.current.chat : [];
    for (let i = 0; i < liveChat.length; i += 1) {
      const item = liveChat[i];
      if (!item || typeof item !== "object") continue;
      const extraVal = (item as { extra?: unknown }).extra;
      if (!extraVal || typeof extraVal !== "object" || Array.isArray(extraVal)) continue;
      const key =
        i < initialChatExtras.length
          ? initialChatExtras[i].key
          : typeof item.turn_id === "string" && item.turn_id.trim()
            ? item.turn_id.trim()
            : typeof item.turnId === "string" && item.turnId.trim()
              ? item.turnId.trim()
              : `floor_${i}`;
      const prevJson = i < initialChatExtras.length ? initialChatExtras[i].json : "{}";
      try {
        const nextJson = JSON.stringify(extraVal);
        if (nextJson !== prevJson) {
          chatExtraUpdates[key] = JSON.parse(nextJson) as Record<string, unknown>;
          hasChatExtraUpdates = true;
        }
      } catch {
        // ignore non-serializable extra mutations
      }
    }

    // Also attach a transient transport envelope onto `chatMetadata` when `chat[idx].extra`
    // mutated, so callers that only forward `chatMetadata` (without explicit `chatExtraUpdates`)
    // deliver the diffs to Rust, where `parse_prepared_request_override` strips the internal keys.
    if (hasChatExtraUpdates) {
      const baseMeta = chatMetadata ?? {};
      chatMetadata = {
        ...baseMeta,
        __elaina_chat_extra_updates__: chatExtraUpdates,
        ...(!chatMetadataChanged ? { __elaina_meta_unchanged__: true } : {}),
      };
    }

    const telemetry =
      (bag.__catgodFinalSentPayload as { telemetry?: unknown } | undefined)?.telemetry ?? null;

    return {
      request: req,
      storageMutations,
      ...(chatMetadata ? { chatMetadata } : {}),
      ...(hasChatExtraUpdates ? { chatExtraUpdates } : {}),
      telemetry,
      warnings,
    };
  }

  function handleFormatOutput(payload: {
    spreset: SPresetConfigPayload;
    calls: Array<Record<string, unknown>>;
    buffer: string;
    final: boolean;
    resetState?: boolean;
  }) {
    const warnings: string[] = [];
    if (payload.resetState) {
      streamingOutputState = {};
    }
    const op = payload.spreset?.outputPreprocessing;
    let text = String(payload.buffer ?? "");
    let consumedToolCalls = false;

    if (
      op?.enabled &&
      op.consumeToolCalls &&
      op.toolCallFormatter?.enabled &&
      op.toolCallFormatter.script?.trim() &&
      Array.isArray(payload.calls) &&
      payload.calls.length > 0
    ) {
      try {
        const fmt = compileExpression<
          (arg: { calls: Array<Record<string, unknown>>; defaultText: string }) => string
        >(op.toolCallFormatter.script, false);
        if (typeof fmt === "function") {
          const normalizedCalls = payload.calls.map((c) => {
            const fnObj =
              c && typeof c === "object" && c.function && typeof c.function === "object"
                ? (c.function as Record<string, unknown>)
                : undefined;
            const resolvedName =
              typeof c?.name === "string" && c.name
                ? c.name
                : typeof fnObj?.name === "string"
                  ? fnObj.name
                  : "";
            const resolvedArgs =
              c?.arguments !== undefined
                ? c.arguments
                : fnObj?.arguments !== undefined
                  ? fnObj.arguments
                  : "";
            return {
              ...c,
              name: resolvedName,
              arguments: resolvedArgs,
              function: {
                ...(fnObj ?? {}),
                name: resolvedName,
                arguments: resolvedArgs,
              },
            };
          });
          const formatted = fmt({
            calls: normalizedCalls,
            defaultText: text,
          });
          if (typeof formatted === "string") {
            text = formatted;
            consumedToolCalls = true;
          }
        }
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err);
        if (!/passthrough/i.test(msg)) {
          warnings.push(`toolCallFormatter 执行失败: ${msg}`);
        }
      }
    }

    if (op?.enabled && op.script?.trim()) {
      try {
        const post = compileExpression<
          (arg: {
            buffer: string;
            final: boolean;
            state: Record<string, unknown>;
          }) => { output?: string; hold?: string; state?: Record<string, unknown> } | string
        >(op.script, false);
        if (typeof post === "function") {
          const res = post({
            buffer: text,
            final: Boolean(payload.final),
            state: streamingOutputState,
          });
          if (typeof res === "string") {
            text = res;
          } else if (res && typeof res === "object") {
            if (typeof res.output === "string") {
              text = res.output;
            }
            if (res.state && typeof res.state === "object") {
              streamingOutputState = res.state;
            }
          }
        }
      } catch (err) {
        warnings.push(`OutputPreprocessing 执行失败: ${String(err)}`);
      }
    }

    if (payload.final) {
      streamingOutputState = {};
    }

    const storageMutations = payload.final ? vLocal.drainMutations() : {};

    return {
      output: text,
      consumedToolCalls,
      storageMutations,
      warnings,
    };
  }

  let verifiedHostOrigin = "";
  try {
    const rawParentOrigin = new URLSearchParams(window.location.search).get("parentOrigin") || "";
    if (rawParentOrigin && rawParentOrigin !== "null") {
      verifiedHostOrigin = new URL(rawParentOrigin).origin;
    }
  } catch {
    verifiedHostOrigin = "";
  }

  window.addEventListener("message", (event: MessageEvent) => {
    if (event.source !== window.parent) {
      return;
    }
    const incomingOrigin = typeof event.origin === "string" ? event.origin : "";
    if (verifiedHostOrigin) {
      if (incomingOrigin !== verifiedHostOrigin) {
        return;
      }
    } else if (incomingOrigin && incomingOrigin !== "null") {
      verifiedHostOrigin = incomingOrigin;
    } else if (incomingOrigin === "null") {
      // Allow opaque-origin fallback only when no parentOrigin was pinned
    } else {
      return;
    }
    const data = event.data;
    if (!data || typeof data !== "object" || data.channel !== PRESET_RUNTIME_CHANNEL) {
      return;
    }
    const { id, action, payload } = data as {
      id: string;
      action: string;
      payload: unknown;
    };
    const replyOrigin =
      verifiedHostOrigin && verifiedHostOrigin !== "null"
        ? verifiedHostOrigin
        : incomingOrigin && incomingOrigin !== "null"
          ? incomingOrigin
          : "*";
    const reply = (ok: boolean, result?: unknown, error?: string) => {
      window.parent.postMessage(
        {
          channel: PRESET_RUNTIME_CHANNEL,
          type: "response",
          id,
          ok,
          result,
          error,
        },
        replyOrigin,
      );
    };

    if (action === "spreset_reset_state") {
      streamingOutputState = {};
      reply(true, { reset: true });
      return;
    }

    if (action === "spreset_prepare_request") {
      void handlePrepareRequest(payload as Parameters<typeof handlePrepareRequest>[0])
        .then((res) => reply(true, res))
        .catch((err) => reply(false, undefined, err instanceof Error ? err.message : String(err)));
      return;
    }

    if (action === "spreset_format_output") {
      try {
        const res = handleFormatOutput(payload as Parameters<typeof handleFormatOutput>[0]);
        reply(true, res);
      } catch (err) {
        reply(false, undefined, err instanceof Error ? err.message : String(err));
      }
      return;
    }

    reply(false, undefined, `Unknown preset runtime action: ${String(action)}`);
  });

  window.parent.postMessage(
    {
      channel: PRESET_RUNTIME_CHANNEL,
      type: "ready",
    },
    verifiedHostOrigin || "*",
  );
}
