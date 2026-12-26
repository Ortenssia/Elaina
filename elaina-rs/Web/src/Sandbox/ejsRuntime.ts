/**
 * Lightweight browser-sandbox `ST-Prompt-Template` (`window.EjsTemplate`) runtime.
 * Supports `<% %>`, `<%_ _%>`, `<%= %>`, `<%- %>`, `<%# %>` with synchronous `await`
 * rewrite for `getvar`/`setvar`/`getGlobalVar`/`setGlobalVar`/`getwi`/`getmessage`.
 */

export interface EjsLoreEntry {
  book?: string;
  name: string;
  content: string;
}

export interface EjsRuntimeBindings {
  getVariables: (scope?: "chat" | "global" | "message") => Record<string, unknown>;
  setVariable?: (path: string, value: unknown, scope?: "chat" | "global") => void;
  getStatData: () => Record<string, unknown>;
  getCharName: () => string;
  getUserName: () => string;
  getHistoryMessages?: () => string[];
  getMessageCount?: () => number;
  isFirstTurn?: () => boolean;
  getRunType?: () => string;
  getLastUserMessage?: () => string;
  getLastCharMessage?: () => string;
  getLorebookEntries?: () => EjsLoreEntry[];
  getPresetPrompt?: (nameOrId: string) => string;
  onError?: (err: unknown, phase: string) => void;
}

function splitPath(p: unknown): string[] {
  if (Array.isArray(p)) return p.map(String);
  if (typeof p !== "string") return [];
  const raw = p.trim();
  if (!raw) return [];
  const out: string[] = [];
  let buf = "";
  let i = 0;
  while (i < raw.length) {
    const ch = raw[i];
    if (ch === "." || ch === "/") {
      if (buf) {
        out.push(buf);
        buf = "";
      }
      i++;
    } else if (ch === "[") {
      if (buf) {
        out.push(buf);
        buf = "";
      }
      const end = raw.indexOf("]", i + 1);
      if (end < 0) {
        buf += raw.slice(i);
        break;
      }
      let inner = raw.slice(i + 1, end).trim();
      if (
        (inner.startsWith("'") && inner.endsWith("'")) ||
        (inner.startsWith('"') && inner.endsWith('"'))
      ) {
        inner = inner.slice(1, -1);
      }
      if (inner) out.push(inner);
      i = end + 1;
    } else {
      buf += ch;
      i++;
    }
  }
  if (buf) out.push(buf);
  return out;
}

function getPath(obj: unknown, path: unknown, def?: unknown): unknown {
  if (obj === null || obj === undefined) return def;
  const segs = splitPath(path);
  let cur: unknown = obj;
  for (const key of segs) {
    if (cur === null || cur === undefined) return def;
    if (Array.isArray(cur)) {
      const idx = Number(key);
      if (!Number.isInteger(idx) || idx < 0 || idx >= cur.length) return def;
      cur = cur[idx];
    } else if (typeof cur === "object") {
      if (!(key in (cur as Record<string, unknown>))) return def;
      cur = (cur as Record<string, unknown>)[key];
    } else {
      return def;
    }
  }
  return cur === undefined ? def : cur;
}

function setPath(obj: Record<string, unknown>, path: unknown, value: unknown): void {
  const segs = splitPath(path);
  if (segs.length === 0) return;
  let cur: Record<string, unknown> = obj;
  for (let i = 0; i < segs.length - 1; i++) {
    const key = segs[i];
    const next = cur[key];
    if (!next || typeof next !== "object" || Array.isArray(next)) {
      cur[key] = {};
    }
    cur = cur[key] as Record<string, unknown>;
  }
  cur[segs[segs.length - 1]] = value;
}

function coerceVar(val: unknown): unknown {
  if (typeof val !== "string") return val;
  const t = val.trim();
  if (t === "true") return true;
  if (t === "false") return false;
  if (t !== "" && !Number.isNaN(Number(t)) && /^-?\d+(?:\.\d+)?$/.test(t)) return Number(t);
  return val;
}

/**
 * Quote- & comment-aware search for the closing `%>` of an EJS tag so JS string literals
 * containing `%>` (e.g. `const s = "a %> b";`) never prematurely truncate the tag.
 */
function findEjsTagClose(template: string, start: number): number {
  let i = start;
  const len = template.length;
  let quote: "'" | '"' | "`" | null = null;
  let inLineComment = false;
  let inBlockComment = false;

  while (i < len) {
    const ch = template[i];
    const next = i + 1 < len ? template[i + 1] : "";

    if (inLineComment) {
      if (ch === "\n") inLineComment = false;
      i += 1;
      continue;
    }
    if (inBlockComment) {
      if (ch === "*" && next === "/") {
        inBlockComment = false;
        i += 2;
      } else {
        i += 1;
      }
      continue;
    }
    if (quote !== null) {
      if (ch === "\\") {
        i += 2;
        continue;
      }
      if (ch === quote) {
        quote = null;
      }
      i += 1;
      continue;
    }

    if (ch === "%" && next === ">") {
      return i;
    }
    if (ch === "/" && next === "/") {
      inLineComment = true;
      i += 2;
      continue;
    }
    if (ch === "/" && next === "*") {
      inBlockComment = true;
      i += 2;
      continue;
    }
    if (ch === "'" || ch === '"' || ch === "`") {
      quote = ch;
    }
    i += 1;
  }
  return -1;
}
function createCompactLodash(): Record<string, unknown> {
  const iteratee = (fn: unknown): ((v: unknown, k?: unknown, c?: unknown) => unknown) => {
    if (typeof fn === "function") return fn as (v: unknown, k?: unknown, c?: unknown) => unknown;
    if (typeof fn === "string") return (v) => getPath(v, fn);
    if (fn && typeof fn === "object") {
      const src = fn as Record<string, unknown>;
      return (v) => {
        if (!v || typeof v !== "object") return false;
        const obj = v as Record<string, unknown>;
        return Object.keys(src).every((k) => obj[k] === src[k]);
      };
    }
    return (v) => v;
  };
  const toEntries = (col: unknown): Array<[unknown, unknown]> => {
    if (!col) return [];
    if (Array.isArray(col)) return col.map((v, i) => [i, v]);
    if (typeof col === "object") return Object.entries(col as Record<string, unknown>);
    return [];
  };
  const toValues = (col: unknown): unknown[] => {
    if (!col) return [];
    if (Array.isArray(col)) return col;
    if (typeof col === "object") return Object.values(col as Record<string, unknown>);
    return [];
  };
  return {
    get: getPath,
    has: (obj: unknown, path: unknown) => {
      const sentinel = Symbol("missing");
      return getPath(obj, path, sentinel) !== sentinel;
    },
    isEmpty: (v: unknown) => {
      if (v === null || v === undefined) return true;
      if (typeof v === "string" || Array.isArray(v)) return v.length === 0;
      if (typeof v === "object") return Object.keys(v as Record<string, unknown>).length === 0;
      return false;
    },
    isNil: (v: unknown) => v === null || v === undefined,
    cloneDeep: (v: unknown) => (v === undefined ? undefined : JSON.parse(JSON.stringify(v))),
    clamp: (n: number, lo: number, hi: number) => Math.min(Math.max(Number(n), Number(lo)), Number(hi)),
    keys: (v: unknown) => (v && typeof v === "object" ? Object.keys(v as Record<string, unknown>) : []),
    values: (v: unknown) => (v && typeof v === "object" ? Object.values(v as Record<string, unknown>) : []),
    size: (v: unknown) => {
      if (v === null || v === undefined) return 0;
      if (typeof v === "string" || Array.isArray(v)) return v.length;
      if (typeof v === "object") return Object.keys(v as Record<string, unknown>).length;
      return 0;
    },
    filter: (col: unknown, pred: unknown) => {
      const fn = iteratee(pred);
      return toEntries(col)
        .filter(([k, v]) => Boolean(fn(v, k, col)))
        .map(([, v]) => v);
    },
    map: (col: unknown, iter: unknown) => {
      const fn = iteratee(iter);
      return toEntries(col).map(([k, v]) => fn(v, k, col));
    },
    find: (col: unknown, pred: unknown) => {
      const fn = iteratee(pred);
      for (const [k, v] of toEntries(col)) {
        if (fn(v, k, col)) return v;
      }
      return undefined;
    },
    some: (col: unknown, pred: unknown) => {
      const fn = iteratee(pred);
      return toEntries(col).some(([k, v]) => Boolean(fn(v, k, col)));
    },
    every: (col: unknown, pred: unknown) => {
      const fn = iteratee(pred);
      return toEntries(col).every(([k, v]) => Boolean(fn(v, k, col)));
    },
    pick: (obj: unknown, ...paths: unknown[]) => {
      const out: Record<string, unknown> = {};
      if (!obj || typeof obj !== "object") return out;
      const src = obj as Record<string, unknown>;
      const flat = paths.reduce<unknown[]>((a, p) => a.concat(Array.isArray(p) ? p : [p]), []);
      for (const k of flat) {
        const key = String(k);
        if (Object.prototype.hasOwnProperty.call(src, key)) out[key] = src[key];
      }
      return out;
    },
    omit: (obj: unknown, ...paths: unknown[]) => {
      const out: Record<string, unknown> = {};
      if (!obj || typeof obj !== "object") return out;
      const src = obj as Record<string, unknown>;
      const drop = new Set(
        paths.reduce<unknown[]>((a, p) => a.concat(Array.isArray(p) ? p : [p]), []).map(String),
      );
      for (const k of Object.keys(src)) {
        if (!drop.has(k)) out[k] = src[k];
      }
      return out;
    },
    uniq: (arr: unknown) => (Array.isArray(arr) ? Array.from(new Set(arr)) : []),
    sortBy: (col: unknown, iter: unknown) => {
      const fn = iteratee(iter);
      return toValues(col)
        .slice()
        .sort((a, b) => {
          const va = fn(a) as number | string;
          const vb = fn(b) as number | string;
          return va < vb ? -1 : va > vb ? 1 : 0;
        });
    },
    groupBy: (col: unknown, iter: unknown) => {
      const fn = iteratee(iter);
      const out: Record<string, unknown[]> = {};
      for (const v of toValues(col)) {
        const k = String(fn(v));
        if (!out[k]) out[k] = [];
        out[k].push(v);
      }
      return out;
    },
    includes: (col: unknown, val: unknown) => {
      if (typeof col === "string" || Array.isArray(col)) return col.includes(val as never);
      if (col && typeof col === "object") return Object.values(col as Record<string, unknown>).includes(val);
      return false;
    },
    sum: (arr: unknown) =>
      Array.isArray(arr) ? arr.reduce<number>((a, b) => a + Number(b || 0), 0) : 0,
    sumBy: (col: unknown, iter: unknown) => {
      const fn = iteratee(iter);
      return toValues(col).reduce<number>((a, b) => a + Number(fn(b) || 0), 0);
    },
  };
}

function compileEjsBody(template: string): string {
  const parts: string[] = [];
  let cursor = 0;
  let slurpLeadingNewline = false;

  while (cursor < template.length) {
    const open = template.indexOf("<%", cursor);
    if (open < 0) {
      let tail = template.slice(cursor);
      if (slurpLeadingNewline) {
        tail = tail.replace(/^\r?\n/, "");
      }
      if (tail) parts.push(`__print(${JSON.stringify(tail)});`);
      break;
    }

    let lit = template.slice(cursor, open);
    if (slurpLeadingNewline) {
      lit = lit.replace(/^\r?\n/, "");
      slurpLeadingNewline = false;
    }

    let tagStart = open + 2;
    let mode: "code" | "raw" | "escaped" | "comment" = "code";
    let trimLeft = false;
    const nextCh = template[tagStart];
    if (nextCh === "_") {
      trimLeft = true;
      tagStart++;
    } else if (nextCh === "-") {
      mode = "raw";
      tagStart++;
    } else if (nextCh === "=") {
      mode = "escaped";
      tagStart++;
    } else if (nextCh === "#") {
      mode = "comment";
      tagStart++;
    }

    if (trimLeft) {
      lit = lit.replace(/[ \t]+$/, "");
    }
    if (lit) parts.push(`__print(${JSON.stringify(lit)});`);

    const close = findEjsTagClose(template, tagStart);
    if (close < 0) {
      parts.push(`__print(${JSON.stringify(template.slice(open))});`);
      break;
    }

    let codeEnd = close;
    const prevCh = close > tagStart ? template[close - 1] : "";
    if (prevCh === "_" || prevCh === "-") {
      codeEnd--;
      slurpLeadingNewline = true;
    }

    const rawCode = template.slice(tagStart, codeEnd).trim();
    const code = rawCode.replace(
      /\bawait\s+(getvar|setvar|getGlobalVar|setGlobalVar|incvar|decvar|get_message_variable|define|getChatLength|getwi|getpreset|getPresetPrompt|getmessage|getChatMessage|getChatMessages|getLastMessageId|substituteParams|matchKeys)\b/g,
      "$1",
    );

    if (mode === "comment") {
      // ignore comment blocks
    } else if (mode === "raw" || mode === "escaped") {
      if (code) parts.push(`__print(${code});`);
    } else if (code) {
      parts.push(`${code}\n`);
    }

    cursor = close + 2;
  }

  return parts.join("\n");
}

export function createEjsTemplateRuntime(bindings: EjsRuntimeBindings) {
  const fallbackLodash = createCompactLodash();

  const buildEnv = (extra?: Record<string, unknown>) => {
    const statData = bindings.getStatData() ?? {};
    const chatVars = bindings.getVariables("chat") ?? {};
    const globalVars = bindings.getVariables("global") ?? {};
    const messageVars = bindings.getVariables("message") ?? {};
    const definedVars: Record<string, unknown> = Object.create(null);
    const history = bindings.getHistoryMessages ? bindings.getHistoryMessages() : [];
    const chatLength =
      typeof bindings.getMessageCount === "function" ? bindings.getMessageCount() : history.length;
    const is_first_turn =
      typeof bindings.isFirstTurn === "function" ? Boolean(bindings.isFirstTurn()) : chatLength <= 1;
    const runType =
      typeof bindings.getRunType === "function" ? String(bindings.getRunType() || "normal") : "normal";
    const char = bindings.getCharName();
    const user = bindings.getUserName();
    const winLodash = (globalThis as unknown as { _?: Record<string, unknown> })._;
    const _ =
      winLodash && (typeof winLodash === "function" || typeof winLodash === "object")
        ? winLodash
        : fallbackLodash;

    const variablesView: Record<string, unknown> = { ...chatVars, stat_data: statData };

    const getvar = (path: string, opts?: { defaults?: unknown; default?: unknown }) => {
      const def =
        opts && typeof opts === "object"
          ? "defaults" in opts
            ? opts.defaults
            : "default" in opts
              ? opts.default
              : undefined
          : undefined;
      const key = String(path || "").trim();
      if (!key) return def;
      if (key in definedVars) return definedVars[key];
      if (key === "stat_data") return statData;
      if (key.startsWith("stat_data.") || key.startsWith("stat_data/")) {
        const v = getPath(statData, key.slice("stat_data.".length), undefined);
        return v !== undefined ? v : def;
      }
      if (key in chatVars) return coerceVar(chatVars[key]);
      if (key in globalVars) return coerceVar(globalVars[key]);
      const fromStat = getPath(statData, key, undefined);
      return fromStat !== undefined ? fromStat : def;
    };

    const get_message_variable = (path: string, defaults?: unknown) => {
      const def =
        defaults &&
        typeof defaults === "object" &&
        !Array.isArray(defaults) &&
        ("defaults" in (defaults as Record<string, unknown>) ||
          "default" in (defaults as Record<string, unknown>))
          ? "defaults" in (defaults as Record<string, unknown>)
            ? (defaults as { defaults?: unknown }).defaults
            : (defaults as { default?: unknown }).default
          : defaults;
      const key = String(path || "").trim();
      const msgStat =
        messageVars &&
        typeof messageVars === "object" &&
        messageVars.stat_data &&
        typeof messageVars.stat_data === "object"
          ? (messageVars.stat_data as Record<string, unknown>)
          : statData;
      if (!key) return def;
      if (key === "stat_data") return msgStat;
      if (key.startsWith("stat_data.") || key.startsWith("stat_data/")) {
        const v = getPath(msgStat, key.slice("stat_data.".length), undefined);
        return v !== undefined ? v : def;
      }
      const fromMsgStat = getPath(msgStat, key, undefined);
      if (fromMsgStat !== undefined) return fromMsgStat;
      if (key in messageVars) return coerceVar(messageVars[key]);
      const fromStat = getPath(statData, key, undefined);
      if (fromStat !== undefined) return fromStat;
      if (key in chatVars) return coerceVar(chatVars[key]);
      return def;
    };

    const define = (key: string, val: unknown) => {
      const k = String(key || "").trim();
      if (!k) return val;
      definedVars[k] = val;
      variablesView[k] = val;
      return val;
    };

    const getChatLength = () => chatLength;

    const setvar = (path: string, val: unknown) => {
      const key = String(path || "").trim();
      if (!key) return "";
      if (key.startsWith("stat_data.") || key.startsWith("stat_data/")) {
        const sub = key.slice("stat_data.".length);
        setPath(statData, sub, val);
      } else {
        chatVars[key] = typeof val === "string" ? val : JSON.stringify(val);
        variablesView[key] = val;
        if (key in definedVars) definedVars[key] = val;
      }
      bindings.setVariable?.(key, val, "chat");
      return "";
    };
    const getGlobalVar = (path: string, opts?: { defaults?: unknown; default?: unknown }) => {
      const def =
        opts && typeof opts === "object"
          ? "defaults" in opts
            ? opts.defaults
            : "default" in opts
              ? opts.default
              : undefined
          : undefined;
      const key = String(path || "").trim();
      return key in globalVars ? coerceVar(globalVars[key]) : def;
    };
    const setGlobalVar = (path: string, val: unknown) => {
      const key = String(path || "").trim();
      if (!key) return "";
      globalVars[key] = typeof val === "string" ? val : JSON.stringify(val);
      bindings.setVariable?.(key, val, "global");
      return "";
    };

    const localScopeProxy = new Proxy<Record<string, unknown>>(variablesView, {
      get(target, prop) {
        if (typeof prop !== "string") return Reflect.get(target, prop);
        if (prop in definedVars) return definedVars[prop];
        if (prop === "stat_data") return statData;
        if (prop in chatVars) return coerceVar(chatVars[prop]);
        if (prop in target) return target[prop];
        return undefined;
      },
      set(_target, prop, value) {
        if (typeof prop === "string") {
          setvar(prop, value);
          return true;
        }
        return false;
      },
      has(target, prop) {
        return (
          (typeof prop === "string" && (prop in definedVars || prop in chatVars || prop === "stat_data")) ||
          prop in target
        );
      },
      ownKeys() {
        return Array.from(
          new Set(["stat_data", ...Object.keys(chatVars), ...Object.keys(definedVars)]),
        );
      },
      getOwnPropertyDescriptor(_target, prop) {
        if (
          typeof prop === "string" &&
          (prop === "stat_data" || prop in chatVars || prop in definedVars)
        ) {
          return {
            configurable: true,
            enumerable: true,
            writable: true,
            value:
              prop in definedVars
                ? definedVars[prop]
                : prop === "stat_data"
                  ? statData
                  : coerceVar(chatVars[prop]),
          };
        }
        return undefined;
      },
    });

    const globalScopeProxy = new Proxy<Record<string, unknown>>(globalVars, {
      get(target, prop) {
        if (typeof prop !== "string") return Reflect.get(target, prop);
        return prop in target ? coerceVar(target[prop]) : undefined;
      },
      set(_target, prop, value) {
        if (typeof prop === "string") {
          setGlobalVar(prop, value);
          return true;
        }
        return false;
      },
      has(target, prop) {
        return prop in target;
      },
      ownKeys(target) {
        return Object.keys(target);
      },
      getOwnPropertyDescriptor(target, prop) {
        if (typeof prop === "string" && prop in target) {
          return {
            configurable: true,
            enumerable: true,
            writable: true,
            value: coerceVar(target[prop]),
          };
        }
        return undefined;
      },
    });
    const incvar = (path: string, delta?: unknown) => {
      const step = delta === undefined ? 1 : Number(delta);
      const cur = Number(getvar(path, { defaults: 0 })) || 0;
      const next = cur + (Number.isNaN(step) ? 1 : step);
      setvar(path, next);
      return next;
    };
    const decvar = (path: string, delta?: unknown) => {
      const step = delta === undefined ? 1 : Number(delta);
      return incvar(path, -(Number.isNaN(step) ? 1 : step));
    };
    const getmessage = (index?: number) => {
      if (history.length === 0) return "";
      const n = typeof index === "number" ? index : -1;
      const idx = n < 0 ? history.length + n : n;
      return idx >= 0 && idx < history.length ? history[idx] : "";
    };
    const matchKeys = (textOrKeys: unknown, maybeKeys?: unknown) => {
      const haystack = maybeKeys === undefined ? history.join("\n") : String(textOrKeys || "");
      const rawKeys = maybeKeys === undefined ? textOrKeys : maybeKeys;
      const list = Array.isArray(rawKeys)
        ? rawKeys
        : String(rawKeys || "")
            .split(/[,，\n]/)
            .map((s) => s.trim())
            .filter(Boolean);
      const lower = haystack.toLowerCase();
      return list.some((k) => {
        const s = String(k || "").trim();
        if (!s) return false;
        if (s.startsWith("/") && s.lastIndexOf("/") > 0) {
          const lastSlash = s.lastIndexOf("/");
          try {
            const re = new RegExp(s.slice(1, lastSlash), s.slice(lastSlash + 1));
            return re.test(haystack);
          } catch {
            // fall through to substring match
          }
        }
        return lower.includes(s.toLowerCase());
      });
    };
    const getpreset = (nameOrId: string) =>
      bindings.getPresetPrompt ? bindings.getPresetPrompt(String(nameOrId || "")) : "";

    let nestedDepth = 0;
    const findLoreEntry = (pool: EjsLoreEntry[], target: string): EjsLoreEntry | null => {
      let found = pool.find((e) => e.name === target);
      if (!found) {
        const lower = target.toLowerCase();
        found = pool.find((e) => String(e.name || "").trim().toLowerCase() === lower);
      }
      if (!found) {
        const lower = target.toLowerCase();
        found = pool.find((e) => String(e.name || "").toLowerCase().includes(lower));
      }
      return found ?? null;
    };

    const getwi = (bookName: unknown, entryName?: unknown): string => {
      const hasTwoArgs = entryName !== undefined;
      const target = String(hasTwoArgs ? entryName : (bookName ?? "")).trim();
      if (!target) return "";
      const pool = bindings.getLorebookEntries ? bindings.getLorebookEntries() : [];
      if (!Array.isArray(pool) || pool.length === 0) return "";
      const rawBook =
        !hasTwoArgs || bookName === null || bookName === undefined
          ? ""
          : String(bookName).trim();
      let found: EjsLoreEntry | null = null;
      if (rawBook && rawBook !== "null" && rawBook !== "undefined") {
        const lowerBook = rawBook.toLowerCase();
        let scoped = pool.filter((e) => String(e.book || "").trim() === rawBook);
        if (scoped.length === 0) {
          scoped = pool.filter((e) => String(e.book || "").trim().toLowerCase() === lowerBook);
        }
        if (scoped.length === 0) {
          scoped = pool.filter((e) => String(e.book || "").toLowerCase().includes(lowerBook));
        }
        if (scoped.length > 0) {
          found = findLoreEntry(scoped, target);
        }
      }
      if (!found) {
        found = findLoreEntry(pool, target);
      }
      if (!found) return "";
      const content = String(found.content ?? "");
      if (!content.includes("<%") || nestedDepth >= 4) {
        return content;
      }
      nestedDepth += 1;
      try {
        return evalTemplateSync(content, extra);
      } finally {
        nestedDepth -= 1;
      }
    };

    const lastUserMessage = bindings.getLastUserMessage
      ? bindings.getLastUserMessage()
      : "";
    const lastCharMessage = bindings.getLastCharMessage
      ? bindings.getLastCharMessage()
      : "";
    const lastMessageId = Math.max(0, history.length - 1);
    const getLastMessageId = () => lastMessageId;
    const lastMessage =
      history.length > 0
        ? history[history.length - 1]
        : (lastUserMessage || lastCharMessage);

    const substituteParams = (raw: unknown): string => {
      let s = String(raw === null || raw === undefined ? "" : raw);
      if (s.includes("{{")) {
        s = s.replace(/\{\{([\s\S]*?)\}\}/g, (whole, inner: string) => {
          const tok = String(inner || "").trim();
          const low = tok.toLowerCase();
          if (tok.startsWith("//")) return "";
          if (low === "char") return String(char || "");
          if (low === "user") return String(user || "");
          if (low === "lastusermessage") return String(lastUserMessage || "");
          if (low === "lastcharmessage") return String(lastCharMessage || "");
          if (low === "lastmessage") return String(lastMessage || "");
          if (low === "lastmessageid") return String(lastMessageId);
          if (low === "newline") return "\n";
          if (low.startsWith("getvar::")) {
            const rest = tok.slice("getvar::".length);
            const parts = rest.split("::");
            const v = getvar(parts[0].trim(), {
              defaults: parts.length > 1 ? parts.slice(1).join("::") : "",
            });
            return v === undefined || v === null ? "" : String(v);
          }
          if (low.startsWith("getglobalvar::")) {
            const rest = tok.slice("getglobalvar::".length);
            const parts = rest.split("::");
            const v = getGlobalVar(parts[0].trim(), {
              defaults: parts.length > 1 ? parts.slice(1).join("::") : "",
            });
            return v === undefined || v === null ? "" : String(v);
          }
          return whole;
        });
      }
      if (s.includes("<")) {
        s = s.replace(/<user>/gi, String(user || "")).replace(/<char>/gi, String(char || ""));
      }
      return s;
    };

    const getChatMessages = (range?: unknown) => {
      const len = history.length;
      if (len === 0) return [];
      const makeMsg = (idx: number) => ({
        message_id: idx,
        message: String(history[idx] || ""),
        mes: String(history[idx] || ""),
      });
      if (range === undefined || range === null || range === "") {
        return history.map((_, idx) => makeMsg(idx));
      }
      if (typeof range === "number") {
        const idx = range < 0 ? len + range : range;
        return idx >= 0 && idx < len ? [makeMsg(idx)] : [];
      }
      const spec = substituteParams(String(range)).trim();
      const rangeMatch = spec.match(/^(-?\d+)\s*-\s*(-?\d+)$/);
      if (rangeMatch) {
        let a = Number(rangeMatch[1]);
        let b = Number(rangeMatch[2]);
        if (a < 0) a = len + a;
        if (b < 0) b = len + b;
        const start = Math.max(0, Math.min(a, b));
        const end = Math.min(len - 1, Math.max(a, b));
        const out = [];
        for (let i = start; i <= end; i++) out.push(makeMsg(i));
        return out;
      }
      if (/^-?\d+$/.test(spec)) {
        const n = Number(spec);
        const idx = n < 0 ? len + n : n;
        return idx >= 0 && idx < len ? [makeMsg(idx)] : [];
      }
      return history.map((_, idx) => makeMsg(idx));
    };

    return {
      getvar,
      setvar,
      setLocalVar: setvar,
      getGlobalVar,
      setGlobalVar,
      incvar,
      decvar,
      get_message_variable,
      define,
      getChatLength,
      is_first_turn,
      runType,
      local: localScopeProxy,
      global: globalScopeProxy,
      getwi,
      getpreset,
      getPresetPrompt: getpreset,
      getmessage,
      getChatMessage: getmessage,
      getChatMessages,
      getLastMessageId,
      substituteParams,
      matchKeys,
      variables: variablesView,
      stat_data: statData,
      char,
      user,
      charName: char,
      userName: user,
      lastUserMessage,
      lastCharMessage,
      lastMessage,
      lastMessageId,
      _,
      ...(extra && typeof extra === "object" ? extra : {}),
    };
  };

  const evalTemplateSync = (template: string, env?: Record<string, unknown>): string => {
    const raw = String(template ?? "");
    if (!raw.includes("<%")) return raw;
    try {
      const merged = buildEnv(env);
      const body = compileEjsBody(raw);
      let out = "";
      const print = (...args: unknown[]) => {
        for (const a of args) {
          if (a !== null && a !== undefined) out += String(a);
        }
      };
      const keys = Object.keys(merged);
      const vals = keys.map((k) => (merged as Record<string, unknown>)[k]);
      const fn = new Function("__print", "print", "echo", ...keys, body);
      fn(print, print, print, ...vals);
      return out;
    } catch (err) {
      bindings.onError?.(err, "evalTemplateSync");
      return raw;
    }
  };

  const evalTemplate = async (
    template: string,
    env?: Record<string, unknown>,
  ): Promise<string> => {
    const raw = String(template ?? "");
    if (!raw.includes("<%")) return raw;
    const body = compileEjsBody(raw);
    if (!/\bawait\b/.test(body)) {
      return evalTemplateSync(raw, env);
    }
    try {
      const merged = buildEnv(env);
      let out = "";
      const print = (...args: unknown[]) => {
        for (const a of args) {
          if (a !== null && a !== undefined) out += String(a);
        }
      };
      const keys = Object.keys(merged);
      const vals = keys.map((k) => (merged as Record<string, unknown>)[k]);
      const AsyncFunction = Object.getPrototypeOf(async function () {}).constructor as new (
        ...args: string[]
      ) => (...fnArgs: unknown[]) => Promise<unknown>;
      const fn = new AsyncFunction("__print", "print", "echo", ...keys, body);
      await fn(print, print, print, ...vals);
      return out;
    } catch (err) {
      bindings.onError?.(err, "evalTemplate");
      return raw;
    }
  };

  return {
    evalTemplate,
    evalTemplateSync,
    render: evalTemplateSync,
    prepareContext: async (extra?: Record<string, unknown>) => buildEnv(extra),
    getContext: (extra?: Record<string, unknown>) => buildEnv(extra),
  };
}
