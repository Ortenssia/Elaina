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
  getLastUserMessage?: () => string;
  getLastCharMessage?: () => string;
  getLorebookEntries?: () => EjsLoreEntry[];
  getPresetPrompt?: (nameOrId: string) => string;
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

    const close = template.indexOf("%>", tagStart);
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
      /\bawait\s+(getvar|setvar|getGlobalVar|setGlobalVar|getwi|getpreset|getPresetPrompt|getmessage|getChatMessage|getLastMessageId|matchKeys)\b/g,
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
    const history = bindings.getHistoryMessages ? bindings.getHistoryMessages() : [];
    const char = bindings.getCharName();
    const user = bindings.getUserName();
    const winLodash = (globalThis as unknown as { _?: Record<string, unknown> })._;
    const _ = winLodash && typeof winLodash === "object" ? winLodash : fallbackLodash;

    const getvar = (path: string, opts?: { defaults?: unknown; default?: unknown }) => {
      const def = opts && typeof opts === "object" ? (opts.defaults ?? opts.default) : undefined;
      const key = String(path || "").trim();
      if (!key) return def;
      if (key === "stat_data") return statData;
      if (key.startsWith("stat_data.") || key.startsWith("stat_data/")) {
        const v = getPath(statData, key.slice("stat_data.".length), undefined);
        return v !== undefined ? v : def;
      }
      if (key in chatVars) return chatVars[key];
      if (key in globalVars) return globalVars[key];
      const fromStat = getPath(statData, key, undefined);
      return fromStat !== undefined ? fromStat : def;
    };

    const setvar = (path: string, val: unknown) => {
      bindings.setVariable?.(String(path || ""), val, "chat");
      return "";
    };
    const getGlobalVar = (path: string, opts?: { defaults?: unknown; default?: unknown }) => {
      const def = opts && typeof opts === "object" ? (opts.defaults ?? opts.default) : undefined;
      const key = String(path || "").trim();
      return key in globalVars ? globalVars[key] : def;
    };
    const setGlobalVar = (path: string, val: unknown) => {
      bindings.setVariable?.(String(path || ""), val, "global");
      return "";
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
        return s ? lower.includes(s.toLowerCase()) : false;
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

    return {
      getvar,
      setvar,
      setLocalVar: setvar,
      getGlobalVar,
      setGlobalVar,
      getwi,
      getpreset,
      getPresetPrompt: getpreset,
      getmessage,
      getChatMessage: getmessage,
      getLastMessageId,
      matchKeys,
      variables: { ...chatVars, stat_data: statData },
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
    } catch {
      return raw;
    }
  };

  const evalTemplate = async (
    template: string,
    env?: Record<string, unknown>,
  ): Promise<string> => evalTemplateSync(template, env);

  return {
    evalTemplate,
    evalTemplateSync,
    render: evalTemplateSync,
    prepareContext: async (extra?: Record<string, unknown>) => buildEnv(extra),
    getContext: (extra?: Record<string, unknown>) => buildEnv(extra),
  };
}
