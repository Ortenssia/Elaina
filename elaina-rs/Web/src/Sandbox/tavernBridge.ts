import {
  wrapApiWithDiagnostics,
  type SandboxDiagnosticsCollector,
} from "./diagnostics";
import { createEjsTemplateRuntime } from "./ejsRuntime";
import type { SandboxRpcClient, SandboxToHostPayload } from "./rpcClient";
import {
  SANDBOX_CHANNEL,
  type SandboxSeedChatMessage,
  type SandboxSeedContext,
} from "./types";
import { createZodShim } from "./zodShim";

export interface ParsedRubySlashCommand {
  mode: "read" | "run";
  key?: string;
  task?: string;
  json: boolean;
}

/**
 * Parses SillyTavern RUBY slash commands emitted by card widgets, e.g.:
 * - `/ruby key="海棠_改造状态" json=true read`
 * - `/ruby task="海棠的【身体改造状态分析】" json=true run`
 * - `/ruby task='性奴从属' json=true run`
 * - `/ruby key=foo read`
 */
export function parseRubySlashCommand(command: string): ParsedRubySlashCommand | null {
  const trimmed = String(command ?? "").trim();
  const headMatch = /^\/ruby(?:\s+([\s\S]*))?$/i.exec(trimmed);
  if (!headMatch) return null;
  const rest = (headMatch[1] ?? "").trim();
  if (!rest) return null;

  let i = 0;
  let explicitMode: "read" | "run" | null = null;
  let key: string | undefined;
  let task: string | undefined;
  let json = false;
  const positionals: string[] = [];

  const readQuoted = (quote: string): string => {
    i += 1;
    let out = "";
    while (i < rest.length) {
      const ch = rest[i];
      if (ch === "\\" && i + 1 < rest.length) {
        const next = rest[i + 1];
        if (next === "n") out += "\n";
        else if (next === "r") out += "\r";
        else if (next === "t") out += "\t";
        else out += next;
        i += 2;
        continue;
      }
      if (ch === quote) {
        i += 1;
        break;
      }
      out += ch;
      i += 1;
    }
    return out;
  };

  const readBare = (): string => {
    const start = i;
    while (i < rest.length && !/\s/.test(rest[i])) {
      i += 1;
    }
    return rest.slice(start, i);
  };

  while (i < rest.length) {
    while (i < rest.length && /\s/.test(rest[i])) i += 1;
    if (i >= rest.length) break;

    if (rest[i] === '"' || rest[i] === "'") {
      positionals.push(readQuoted(rest[i]));
      continue;
    }

    const eqMatch = /^([A-Za-z_][\w-]*)=/.exec(rest.slice(i));
    if (eqMatch) {
      const argName = eqMatch[1].toLowerCase();
      i += eqMatch[0].length;
      let argVal = "";
      if (i < rest.length && (rest[i] === '"' || rest[i] === "'")) {
        argVal = readQuoted(rest[i]);
      } else {
        argVal = readBare();
      }
      if (argName === "key") {
        key = argVal;
      } else if (argName === "task") {
        task = argVal;
      } else if (argName === "json") {
        const lowerVal = argVal.trim().toLowerCase();
        json = lowerVal === "true" || lowerVal === "1" || lowerVal === "yes";
      } else if (argName === "mode" || argName === "action") {
        const lowerVal = argVal.trim().toLowerCase();
        if (lowerVal === "read" || lowerVal === "run") {
          explicitMode = lowerVal;
        }
      }
      continue;
    }

    const token = readBare();
    const lowerTok = token.toLowerCase();
    if (lowerTok === "read" || lowerTok === "run") {
      explicitMode = lowerTok;
    } else if (token) {
      positionals.push(token);
    }
  }

  const mode: "read" | "run" =
    explicitMode ?? (task !== undefined && key === undefined ? "run" : "read");
  if (mode === "read" && key === undefined && positionals.length > 0) {
    key = positionals.join(" ");
  } else if (mode === "run" && task === undefined && positionals.length > 0) {
    task = positionals.join(" ");
  }

  return {
    mode,
    ...(key !== undefined ? { key } : {}),
    ...(task !== undefined ? { task } : {}),
    json,
  };
}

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

/**
 * Projects validated/coerced values from `state` back onto ONLY the keys present in `delta`
 * so targeted `merge` RPCs never overwrite unrelated sibling fields with a full `statData` snapshot.
 */
function projectPatchFromState(
  delta: Record<string, unknown>,
  state: Record<string, unknown>,
): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const [k, dv] of Object.entries(delta)) {
    if (!(k in state)) {
      out[k] = deepClone(dv);
      continue;
    }
    const sv = state[k];
    if (
      dv &&
      typeof dv === "object" &&
      !Array.isArray(dv) &&
      sv &&
      typeof sv === "object" &&
      !Array.isArray(sv)
    ) {
      out[k] = projectPatchFromState(
        dv as Record<string, unknown>,
        sv as Record<string, unknown>,
      );
    } else {
      out[k] = deepClone(sv);
    }
  }
  return out;
}

export function computeDeltaData(
  prevStat: Record<string, unknown> | null | undefined,
  nextStat: Record<string, unknown> | null | undefined,
): Record<string, unknown> {
  const prev = prevStat && typeof prevStat === "object" ? prevStat : {};
  const next = nextStat && typeof nextStat === "object" ? nextStat : {};
  const isMvuTuple = (val: unknown): val is [unknown, string] =>
    Array.isArray(val) &&
    val.length === 2 &&
    typeof val[1] === "string" &&
    (val[0] === null || typeof val[0] !== "object");
  const unwrap = (val: unknown): unknown => (isMvuTuple(val) ? val[0] : val);
  const formatScalar = (val: unknown): string => {
    if (val === null || val === undefined) return "";
    if (typeof val === "string" || typeof val === "number" || typeof val === "boolean") {
      return String(val);
    }
    try {
      return JSON.stringify(val);
    } catch {
      return String(val);
    }
  };

  const diffObj = (
    a: Record<string, unknown>,
    b: Record<string, unknown>,
  ): Record<string, unknown> => {
    const out: Record<string, unknown> = {};
    const keys = new Set([...Object.keys(a), ...Object.keys(b)]);
    for (const k of keys) {
      if (k === "$meta") continue;
      const hasA = Object.prototype.hasOwnProperty.call(a, k);
      const hasB = Object.prototype.hasOwnProperty.call(b, k);
      const va = a[k];
      const vb = b[k];
      if (!hasA && hasB) {
        out[k] = deepClone(unwrap(vb));
        continue;
      }
      if (hasA && !hasB) {
        out[k] = `${formatScalar(unwrap(va))}->(removed)`;
        continue;
      }
      if (isMvuTuple(va) || isMvuTuple(vb)) {
        const ua = unwrap(va);
        const ub = unwrap(vb);
        if (JSON.stringify(ua) !== JSON.stringify(ub)) {
          out[k] = `${formatScalar(ua)}->${formatScalar(ub)}`;
        }
        continue;
      }
      if (
        va &&
        typeof va === "object" &&
        !Array.isArray(va) &&
        vb &&
        typeof vb === "object" &&
        !Array.isArray(vb)
      ) {
        const sub = diffObj(va as Record<string, unknown>, vb as Record<string, unknown>);
        if (Object.keys(sub).length > 0) {
          out[k] = sub;
        }
        continue;
      }
      if (JSON.stringify(va) !== JSON.stringify(vb)) {
        if (
          (va === null || typeof va !== "object") &&
          (vb === null || typeof vb !== "object")
        ) {
          out[k] = `${formatScalar(va)}->${formatScalar(vb)}`;
        } else {
          out[k] = deepClone(vb);
        }
      }
    }
    return out;
  };

  return diffObj(prev, next);
}

function splitMvuPathSegments(rawPath: string): string[] {
  const trimmed = String(rawPath || "").trim();
  if (!trimmed || trimmed === "stat_data") return [];
  // Strict RFC 6901 JSON Pointer when starting with `/` or `stat_data/`:
  // ONLY `/` is a delimiter (dots `.` inside keys like `/NPC/Dr. Smith/HP` or `/物品/v1.2` stay intact).
  if (trimmed.startsWith("/") || trimmed.startsWith("stat_data/")) {
    const ptr = trimmed.startsWith("stat_data/")
      ? trimmed.slice("stat_data/".length)
      : trimmed.slice(1);
    return ptr
      .split("/")
      .filter(Boolean)
      .map((s) => s.replace(/~1/g, "/").replace(/~0/g, "~"));
  }
  const normalized = trimmed.replace(/^stat_data\./, "");
  if (!normalized) return [];
  const segments: string[] = [];
  let cur = "";
  let i = 0;
  while (i < normalized.length) {
    const ch = normalized[i];
    if (ch === "/" || ch === ".") {
      if (cur) {
        segments.push(cur.replace(/~1/g, "/").replace(/~0/g, "~"));
        cur = "";
      }
      i += 1;
    } else if (ch === "[") {
      if (cur) {
        segments.push(cur.replace(/~1/g, "/").replace(/~0/g, "~"));
        cur = "";
      }
      const close = normalized.indexOf("]", i + 1);
      if (close < 0) {
        cur += normalized.slice(i);
        break;
      }
      let inner = normalized.slice(i + 1, close).trim();
      if (
        (inner.startsWith("'") && inner.endsWith("'")) ||
        (inner.startsWith('"') && inner.endsWith('"'))
      ) {
        inner = inner.slice(1, -1);
      }
      if (inner) segments.push(inner);
      i = close + 1;
    } else {
      cur += ch;
      i += 1;
    }
  }
  if (cur) {
    segments.push(cur.replace(/~1/g, "/").replace(/~0/g, "~"));
  }
  return segments;
}

function isMvuValueTuple(val: unknown): val is [unknown, string] {
  return (
    Array.isArray(val) &&
    val.length === 2 &&
    typeof val[1] === "string" &&
    (val[0] === null || typeof val[0] !== "object")
  );
}

function mvuValToNumber(val: unknown): number | null {
  if (typeof val === "number" && Number.isFinite(val)) return val;
  if (isMvuValueTuple(val)) return mvuValToNumber(val[0]);
  if (typeof val === "string") {
    const trimmed = val.trim().replace(/^\+/, "");
    if (!trimmed) return null;
    const n = Number(trimmed);
    return Number.isFinite(n) ? n : null;
  }
  return null;
}

function getMvuPathValue(root: unknown, rawPath: string): unknown {
  const segs = splitMvuPathSegments(rawPath);
  let cur: unknown = root;
  for (const seg of segs) {
    if (cur === null || cur === undefined) return undefined;
    if (Array.isArray(cur)) {
      const idx = Number(seg);
      if (!Number.isInteger(idx) || idx < 0 || idx >= cur.length) return undefined;
      cur = cur[idx];
    } else if (typeof cur === "object") {
      if (!(seg in (cur as Record<string, unknown>))) return undefined;
      cur = (cur as Record<string, unknown>)[seg];
    } else {
      return undefined;
    }
  }
  return cur;
}

function setMvuPathSegments(
  root: Record<string, unknown>,
  segs: string[],
  nextVal: unknown,
  insertMode = false,
): boolean {
  if (segs.length === 0) return false;
  let cur: unknown = root;
  for (let i = 0; i < segs.length - 1; i += 1) {
    const seg = segs[i];
    const nextSeg = segs[i + 1];
    const nextLooksArray = nextSeg === "-" || /^\d+$/.test(nextSeg);
    if (Array.isArray(cur)) {
      const idx = Number(seg);
      if (!Number.isInteger(idx) || idx < 0) return false;
      if (cur[idx] === undefined || cur[idx] === null || typeof cur[idx] !== "object") {
        cur[idx] = nextLooksArray ? [] : {};
      }
      cur = cur[idx];
    } else if (cur && typeof cur === "object") {
      const obj = cur as Record<string, unknown>;
      if (obj[seg] === undefined || obj[seg] === null || typeof obj[seg] !== "object") {
        obj[seg] = nextLooksArray ? [] : {};
      }
      cur = obj[seg];
    } else {
      return false;
    }
  }
  const last = segs[segs.length - 1];
  if (Array.isArray(cur)) {
    if (last === "-") {
      cur.push(deepClone(nextVal));
      return true;
    }
    const idx = Number(last);
    if (!Number.isInteger(idx) || idx < 0) return false;
    if (insertMode) {
      if (idx > cur.length) return false;
      cur.splice(idx, 0, deepClone(nextVal));
      return true;
    }
    const existing = cur[idx];
    if (isMvuValueTuple(existing) && (nextVal === null || typeof nextVal !== "object")) {
      cur[idx] = [nextVal, existing[1]];
    } else {
      cur[idx] = deepClone(nextVal);
    }
    return true;
  }
  if (cur && typeof cur === "object") {
    const obj = cur as Record<string, unknown>;
    const existing = obj[last];
    if (isMvuValueTuple(existing) && (nextVal === null || typeof nextVal !== "object")) {
      obj[last] = [nextVal, existing[1]];
    } else {
      obj[last] = deepClone(nextVal);
    }
    return true;
  }
  return false;
}

function setMvuPathValue(
  root: Record<string, unknown>,
  rawPath: string,
  nextVal: unknown,
  insertMode = false,
): boolean {
  return setMvuPathSegments(root, splitMvuPathSegments(rawPath), nextVal, insertMode);
}

function removeMvuPathSegments(root: Record<string, unknown>, segs: string[]): boolean {
  if (segs.length === 0) return false;
  let cur: unknown = root;
  for (let i = 0; i < segs.length - 1; i += 1) {
    const seg = segs[i];
    if (Array.isArray(cur)) {
      const idx = Number(seg);
      if (!Number.isInteger(idx) || idx < 0 || idx >= cur.length) return false;
      cur = cur[idx];
    } else if (cur && typeof cur === "object") {
      cur = (cur as Record<string, unknown>)[seg];
    } else {
      return false;
    }
  }
  const last = segs[segs.length - 1];
  if (Array.isArray(cur)) {
    const idx = Number(last);
    if (!Number.isInteger(idx) || idx < 0 || idx >= cur.length) return false;
    cur.splice(idx, 1);
    return true;
  }
  if (cur && typeof cur === "object" && last in (cur as Record<string, unknown>)) {
    delete (cur as Record<string, unknown>)[last];
    return true;
  }
  return false;
}

function removeMvuPathValue(root: Record<string, unknown>, rawPath: string): boolean {
  return removeMvuPathSegments(root, splitMvuPathSegments(rawPath));
}

function splitTopLevelMvuArgs(raw: string): string[] {
  const args: string[] = [];
  let cur = "";
  let depth = 0;
  let quote: "'" | '"' | "`" | null = null;
  let escaped = false;
  for (let i = 0; i < raw.length; i += 1) {
    const ch = raw[i];
    if (escaped) {
      cur += ch;
      escaped = false;
      continue;
    }
    if (quote) {
      cur += ch;
      if (ch === "\\") escaped = true;
      else if (ch === quote) quote = null;
      continue;
    }
    if (ch === "'" || ch === '"' || ch === "`") {
      quote = ch;
      cur += ch;
    } else if (ch === "(" || ch === "[" || ch === "{") {
      depth += 1;
      cur += ch;
    } else if (ch === ")" || ch === "]" || ch === "}") {
      depth -= 1;
      cur += ch;
    } else if (ch === "," && depth === 0) {
      args.push(cur.trim());
      cur = "";
    } else {
      cur += ch;
    }
  }
  if (cur.trim()) args.push(cur.trim());
  return args;
}

function parseMvuJsLiteral(raw: string): { ok: true; value: unknown } | { ok: false } {
  const trimmed = raw.trim().replace(/\/\/.*$/gm, "").trim();
  if (!trimmed) return { ok: false };
  if (trimmed === "true") return { ok: true, value: true };
  if (trimmed === "false") return { ok: true, value: false };
  if (trimmed === "null") return { ok: true, value: null };
  if (trimmed === "undefined") return { ok: true, value: undefined };
  if (/^[+-]?\d+(?:\.\d+)?$/.test(trimmed)) {
    const n = Number(trimmed);
    if (Number.isFinite(n)) return { ok: true, value: n };
  }
  if (
    trimmed.length >= 2 &&
    ((trimmed.startsWith("'") && trimmed.endsWith("'")) ||
      (trimmed.startsWith('"') && trimmed.endsWith('"')))
  ) {
    try {
      if (trimmed.startsWith('"')) return { ok: true, value: JSON.parse(trimmed) };
      const inner = trimmed
        .slice(1, -1)
        .replace(/\\'/g, "'")
        .replace(/\\n/g, "\n")
        .replace(/\\r/g, "\r")
        .replace(/\\t/g, "\t")
        .replace(/\\\\/g, "\\");
      return { ok: true, value: inner };
    } catch {
      return { ok: true, value: trimmed.slice(1, -1) };
    }
  }
  try {
    return { ok: true, value: JSON.parse(trimmed) };
  } catch {
    // Allow simple single-quoted JSON-like arrays/objects
    if (
      (trimmed.startsWith("{") && trimmed.endsWith("}")) ||
      (trimmed.startsWith("[") && trimmed.endsWith("]"))
    ) {
      try {
        const normalized = trimmed
          .replace(/'([^'\\]*(?:\\.[^'\\]*)*)'/g, (_m, s: string) =>
            JSON.stringify(s.replace(/\\'/g, "'")),
          )
          .replace(/,\s*([}\]])/g, "$1");
        return { ok: true, value: JSON.parse(normalized) };
      } catch {
        return { ok: false };
      }
    }
    return { ok: false };
  }
}

function findBalancedJsonArraysInText(body: string): unknown[][] {
  const found: unknown[][] = [];
  let pos = 0;
  while (pos < body.length) {
    const start = body.indexOf("[", pos);
    if (start < 0) break;
    let look = start + 1;
    while (look < body.length && /\s/.test(body[look])) look += 1;
    if (body[look] === "{") {
      let depth = 0;
      let inStr = false;
      let esc = false;
      let end = -1;
      for (let i = start; i < body.length; i += 1) {
        const ch = body[i];
        if (inStr) {
          if (esc) esc = false;
          else if (ch === "\\") esc = true;
          else if (ch === '"') inStr = false;
        } else {
          if (ch === '"') inStr = true;
          else if (ch === "[") depth += 1;
          else if (ch === "]") {
            depth -= 1;
            if (depth === 0) {
              end = i;
              break;
            }
          }
        }
      }
      if (end > start) {
        try {
          const parsed = JSON.parse(body.slice(start, end + 1));
          if (Array.isArray(parsed)) {
            found.push(parsed);
            pos = end + 1;
            continue;
          }
        } catch {
          // ignore malformed array and continue scanning
        }
      }
    }
    pos = start + 1;
  }
  return found;
}

function applySingleMvuJsonPatchOp(
  stat: Record<string, unknown>,
  rawOp: unknown,
): boolean {
  if (!rawOp || typeof rawOp !== "object") return false;
  const obj = rawOp as Record<string, unknown>;
  const op = String(obj.op ?? "").trim().toLowerCase();
  const path = String(obj.path ?? "").trim();
  if (!op || !path) return false;
  if (op === "replace") {
    if (!("value" in obj)) return false;
    return setMvuPathValue(stat, path, obj.value, false);
  }
  if (op === "add" || op === "insert") {
    if (!("value" in obj)) return false;
    return setMvuPathValue(stat, path, obj.value, true);
  }
  if (op === "delta") {
    const delta = mvuValToNumber(obj.value);
    if (delta === null) return false;
    const current = mvuValToNumber(getMvuPathValue(stat, path)) ?? 0;
    const next = current + delta;
    const rounded = Math.abs(next - Math.round(next)) < 1e-9 ? Math.round(next) : next;
    return setMvuPathValue(stat, path, rounded);
  }
  if (op === "remove") {
    return removeMvuPathValue(stat, path);
  }
  if (op === "copy" || op === "move") {
    const from = String(obj.from ?? "").trim();
    if (!from) return false;
    const copied = getMvuPathValue(stat, from);
    if (copied === undefined) return false;
    if (op === "move") removeMvuPathValue(stat, from);
    return setMvuPathValue(stat, path, deepClone(copied));
  }
  return false;
}

export function parseMvuMessageContent(
  message: string,
  baseStatData?: Record<string, unknown> | null,
): {
  stat_data: Record<string, unknown>;
  appliedOps: number;
} {
  const working: Record<string, unknown> =
    baseStatData && typeof baseStatData === "object" ? deepClone(baseStatData) : {};
  let appliedOps = 0;
  const text = String(message ?? "");
  if (!text) return { stat_data: working, appliedOps: 0 };

  const applyBlockBody = (body: string) => {
    const patchArrays: unknown[][] = [];
    const jpRe = /<([A-Za-z0-9_-]*JSONPatch[A-Za-z0-9_-]*)(?:\s[^>]*)?>([\s\S]*?)<\/\1\s*>/gi;
    let jm: RegExpExecArray | null;
    while ((jm = jpRe.exec(body)) !== null) {
      patchArrays.push(...findBalancedJsonArraysInText(jm[2] ?? ""));
    }
    if (patchArrays.length === 0) {
      const fenceRe = /```(?:json|jsonpatch)?[ \t]*\r?\n([\s\S]*?)```/gi;
      let fm: RegExpExecArray | null;
      while ((fm = fenceRe.exec(body)) !== null) {
        patchArrays.push(...findBalancedJsonArraysInText(fm[1] ?? ""));
      }
    }
    if (patchArrays.length === 0) {
      patchArrays.push(...findBalancedJsonArraysInText(body));
    }
    for (const ops of patchArrays) {
      for (const op of ops) {
        if (applySingleMvuJsonPatchOp(working, op)) {
          appliedOps += 1;
        }
      }
    }

    // Also evaluate `_.set(...)`, `_.add(...)`, `_.assign(...)`, `_.insert(...)`, `_.remove(...)`, `_.unset(...)`
    // using balanced-paren scanning so multi-line object literals & strings with `;` parse cleanly.
    const headRe = /_\.(set|add|assign|insert|remove|unset)\s*\(/g;
    let hm: RegExpExecArray | null;
    while ((hm = headRe.exec(body)) !== null) {
      const method = hm[1];
      const argsStart = hm.index + hm[0].length;
      let i = argsStart;
      let depth = 1;
      let quote: "'" | '"' | "`" | null = null;
      let escaped = false;
      let closeIdx = -1;
      while (i < body.length) {
        const ch = body[i];
        if (quote) {
          if (escaped) escaped = false;
          else if (ch === "\\") escaped = true;
          else if (ch === quote) quote = null;
          i += 1;
          continue;
        }
        if (ch === "/" && body[i + 1] === "/") {
          i += 2;
          while (i < body.length && body[i] !== "\n") i += 1;
          continue;
        }
        if (ch === "/" && body[i + 1] === "*") {
          i += 2;
          while (i + 1 < body.length && !(body[i] === "*" && body[i + 1] === "/")) i += 1;
          i = Math.min(i + 2, body.length);
          continue;
        }
        if (ch === "'" || ch === '"' || ch === "`") {
          quote = ch;
        } else if (ch === "(") {
          depth += 1;
        } else if (ch === ")") {
          depth -= 1;
          if (depth === 0) {
            closeIdx = i;
            break;
          }
        }
        i += 1;
      }
      if (closeIdx < 0) continue;
      headRe.lastIndex = closeIdx + 1;
      const args = splitTopLevelMvuArgs(body.slice(argsStart, closeIdx));
      if (args.length === 0) continue;
      const pathRes = parseMvuJsLiteral(args[0]);
      if (!pathRes.ok || typeof pathRes.value !== "string" || !pathRes.value.trim()) continue;
      const path = pathRes.value.trim();

      if (method === "set") {
        // Supports `_.set('path', newVal)` and `_.set('path', oldVal, newVal)`
        const valArg = args.length >= 3 ? args[2] : args[1];
        if (!valArg) continue;
        const valRes = parseMvuJsLiteral(valArg);
        if (valRes.ok && setMvuPathValue(working, path, valRes.value)) {
          appliedOps += 1;
        }
      } else if (method === "add") {
        const deltaArg = args[1];
        if (!deltaArg) continue;
        const deltaRes = parseMvuJsLiteral(deltaArg);
        const delta = deltaRes.ok ? mvuValToNumber(deltaRes.value) : null;
        if (delta === null) continue;
        const cur = mvuValToNumber(getMvuPathValue(working, path)) ?? 0;
        const next = cur + delta;
        const rounded = Math.abs(next - Math.round(next)) < 1e-9 ? Math.round(next) : next;
        if (setMvuPathValue(working, path, rounded)) {
          appliedOps += 1;
        }
      } else if (method === "assign") {
        const patchArg = args[1];
        if (!patchArg) continue;
        const patchRes = parseMvuJsLiteral(patchArg);
        if (
          patchRes.ok &&
          patchRes.value &&
          typeof patchRes.value === "object" &&
          !Array.isArray(patchRes.value)
        ) {
          const baseSegs = splitMvuPathSegments(path);
          let touched = false;
          for (const [k, v] of Object.entries(patchRes.value as Record<string, unknown>)) {
            if (setMvuPathSegments(working, [...baseSegs, k], v, false)) touched = true;
          }
          if (touched) appliedOps += 1;
        }
      } else if (method === "insert") {
        const itemArg = args[1];
        if (!itemArg) continue;
        const itemRes = parseMvuJsLiteral(itemArg);
        if (!itemRes.ok) continue;
        const segs = [...splitMvuPathSegments(path), "-"];
        if (setMvuPathSegments(working, segs, itemRes.value, true)) {
          appliedOps += 1;
        }
      } else if (method === "remove" || method === "unset") {
        if (args[1]) {
          const targetRes = parseMvuJsLiteral(args[1]);
          if (targetRes.ok && typeof targetRes.value === "string" && targetRes.value.trim()) {
            const segs = [...splitMvuPathSegments(path), targetRes.value.trim()];
            if (removeMvuPathSegments(working, segs)) {
              appliedOps += 1;
              continue;
            }
          }
        }
        if (removeMvuPathValue(working, path)) {
          appliedOps += 1;
        }
      }
    }
  };

  const updateSpans: Array<[number, number]> = [];
  const updateRe =
    /<([A-Za-z0-9_-]*(?:UpdateVariable|update_variable)[A-Za-z0-9_-]*)(?:\s[^>]*)?>([\s\S]*?)<\/\1\s*>/gi;
  let um: RegExpExecArray | null;
  while ((um = updateRe.exec(text)) !== null) {
    updateSpans.push([um.index, um.index + um[0].length]);
    applyBlockBody(um[2] ?? "");
  }

  const standaloneJpRe =
    /<([A-Za-z0-9_-]*JSONPatch[A-Za-z0-9_-]*)(?:\s[^>]*)?>([\s\S]*?)<\/\1\s*>/gi;
  let sm: RegExpExecArray | null;
  while ((sm = standaloneJpRe.exec(text)) !== null) {
    const start = sm.index;
    const end = sm.index + sm[0].length;
    if (updateSpans.some(([us, ue]) => start >= us && end <= ue)) continue;
    applyBlockBody(sm[2] ?? "");
  }

  return { stat_data: working, appliedOps };
}

export interface WorldInfoEntriesLoadedHookPayload {
  globalLore?: Array<Record<string, unknown>>;
  characterLore?: Array<Record<string, unknown>>;
  chatLore?: Array<Record<string, unknown>>;
  personaLore?: Array<Record<string, unknown>>;
}

export interface WorldInfoContentReplacement {
  from: string;
  to: string;
}

const WORLDINFO_WRAPPER_ONLY_HEADERS = new Set([
  "# 世界观设定",
  "# 世界观设定（角色前）",
  "# 世界观设定（命中典籍）",
  "# 本轮命中世界书",
]);

function replaceExactAll(source: string, needle: string, replacement: string): string {
  if (!needle) return source;
  let idx = source.indexOf(needle);
  if (idx === -1) return source;
  let out = "";
  let cursor = 0;
  while (idx !== -1) {
    out += source.slice(cursor, idx) + replacement;
    cursor = idx + needle.length;
    idx = source.indexOf(needle, cursor);
  }
  out += source.slice(cursor);
  return out;
}

function normalizeSplicedTextAfterDeletion(text: string): string {
  return text.replace(/\n{3,}/g, "\n\n").replace(/^\n+|\n+$/g, "");
}

/**
 * Splices per-turn `WORLDINFO_ENTRIES_LOADED` listener content mutations back into
 * assembled prompt `messages[]` via exact substring replacement (longest-first, regex-free).
 */
export function applyWorldInfoMutationsToMessages(
  messages: Array<Record<string, unknown>>,
  replacements: WorldInfoContentReplacement[],
): Array<Record<string, unknown>> {
  const valid = replacements
    .filter((r) => typeof r.from === "string" && r.from.length > 0 && r.from !== r.to)
    .sort((a, b) => b.from.length - a.from.length);
  if (valid.length === 0) return messages;

  const out: Array<Record<string, unknown>> = [];
  for (const rawMsg of messages) {
    if (!rawMsg || typeof rawMsg !== "object") {
      out.push(rawMsg);
      continue;
    }
    const content = rawMsg.content;
    if (typeof content === "string") {
      let next = content;
      let hadDeletion = false;
      for (const rep of valid) {
        if (next.includes(rep.from)) {
          next = replaceExactAll(next, rep.from, rep.to);
          if (rep.to.length === 0) hadDeletion = true;
        }
      }
      if (next !== content) {
        if (hadDeletion) {
          next = normalizeSplicedTextAfterDeletion(next);
          if (!next.trim() || WORLDINFO_WRAPPER_ONLY_HEADERS.has(next.trim())) {
            continue;
          }
        }
        out.push({ ...rawMsg, content: next });
      } else {
        out.push(rawMsg);
      }
    } else if (Array.isArray(content)) {
      let changed = false;
      const nextParts: unknown[] = [];
      for (const part of content) {
        if (
          part &&
          typeof part === "object" &&
          typeof (part as Record<string, unknown>).text === "string"
        ) {
          const origText = (part as Record<string, unknown>).text as string;
          let nextText = origText;
          let hadDeletion = false;
          for (const rep of valid) {
            if (nextText.includes(rep.from)) {
              nextText = replaceExactAll(nextText, rep.from, rep.to);
              if (rep.to.length === 0) hadDeletion = true;
            }
          }
          if (nextText !== origText) {
            changed = true;
            if (hadDeletion) {
              nextText = normalizeSplicedTextAfterDeletion(nextText);
              if (!nextText.trim() || WORLDINFO_WRAPPER_ONLY_HEADERS.has(nextText.trim())) {
                continue;
              }
            }
            nextParts.push({ ...(part as Record<string, unknown>), text: nextText });
          } else {
            nextParts.push(part);
          }
        } else {
          nextParts.push(part);
        }
      }
      if (changed) {
        if (nextParts.length === 0) continue;
        out.push({ ...rawMsg, content: nextParts });
      } else {
        out.push(rawMsg);
      }
    } else {
      out.push(rawMsg);
    }
  }
  return out;
}

export interface InstalledTavernBridge {
  patchSeed: (nextSeed: Partial<SandboxSeedContext>, partial?: boolean) => void;
  emitEvent: (name: string, payload?: unknown, args?: unknown[]) => void;
  runPromptReadyHook: (payload: {
    chat: Array<Record<string, unknown>>;
    dryRun?: boolean;
    phase?: "all" | "worldinfo_only" | "prompt_ready";
    worldInfoEntries?: WorldInfoEntriesLoadedHookPayload;
    timeoutMs?: number;
  }) => Promise<Array<Record<string, unknown>>>;
  hasRenderEventListeners: () => boolean;
  dispose?: () => void;
}

export interface InstallTavernBridgeOptions {
  onRenderListenerRegistered?: () => void;
  onRenderListenerChanged?: (hasRenderListener: boolean) => void;
}

const RENDER_EVENT_NAMES = new Set([
  "character_message_rendered",
  "user_message_rendered",
  "message_updated",
  "message_received",
  "message_rendered",
]);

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
  options?: InstallTavernBridgeOptions,
): InstalledTavernBridge {
  let seed: SandboxSeedContext = deepClone(initialSeed);
  let statData: Record<string, unknown> =
    seed.statData && typeof seed.statData === "object" ? deepClone(seed.statData) : {};
  let previousStatData: Record<string, unknown> =
    seed.previousStatData && typeof seed.previousStatData === "object"
      ? deepClone(seed.previousStatData)
      : {};
  let localVars: Record<string, unknown> = hydrateVarRecord(seed.variables);
  let globalVarsCache: Record<string, unknown> = hydrateVarRecord(seed.globalVars);
  let charVarsCache: Record<string, unknown> = hydrateVarRecord(seed.charVars);
  // `seed` was already deep-cloned from `initialSeed`; reuse `seed.chatMessages` directly
  // instead of running a redundant multi-MB `deepClone` pass over full chat history.
  let chatMessages: SandboxSeedChatMessage[] = Array.isArray(seed.chatMessages)
    ? seed.chatMessages
    : [];
  let currentMessageId =
    typeof seed.currentMessageId === "number"
      ? seed.currentMessageId
      : Math.max(0, chatMessages.length - 1);
  let lastMessageId =
    typeof seed.lastMessageId === "number"
      ? seed.lastMessageId
      : Math.max(0, chatMessages.length - 1);

  const resolveRawMessageId = (raw: unknown): number | undefined => {
    if (typeof raw === "number" && Number.isFinite(raw)) return raw;
    if (typeof raw === "string") {
      const trimmed = raw.trim().toLowerCase();
      if (trimmed === "latest" || trimmed === "last") return lastMessageId;
      if (trimmed === "current") return currentMessageId;
      if (/^-?\d+$/.test(trimmed)) return Number(trimmed);
    }
    return undefined;
  };

  const extractScope = (
    option?: unknown,
  ): { scope: "global" | "chat" | "message" | "character" | "all"; messageId?: number } => {
    if (!option || typeof option !== "object") return { scope: "chat" };
    const obj = option as Record<string, unknown>;
    const rawType = String(obj.type ?? obj.scope ?? "chat").trim().toLowerCase();
    const messageId =
      resolveRawMessageId(obj.message_id) ?? resolveRawMessageId(obj.messageId);
    if (rawType === "all") return { scope: "all", messageId };
    if (rawType === "global") return { scope: "global" };
    if (rawType === "character" || rawType === "char" || rawType === "card") {
      return { scope: "character" };
    }
    if (rawType === "message" || rawType === "floor") {
      return { scope: "message", messageId };
    }
    return { scope: "chat", messageId };
  };

  const listeners = new Map<string, EventCallback[]>();

  const hasRenderEventListeners = (): boolean => {
    for (const [evName, list] of listeners.entries()) {
      if (list.length > 0 && RENDER_EVENT_NAMES.has(evName.toLowerCase())) {
        return true;
      }
    }
    return false;
  };

  let lastKnownHasRenderListener = false;
  const syncRenderListenerState = (addedRenderListener = false) => {
    const next = hasRenderEventListeners();
    if (addedRenderListener) {
      options?.onRenderListenerRegistered?.();
    }
    if (next !== lastKnownHasRenderListener) {
      lastKnownHasRenderListener = next;
      options?.onRenderListenerChanged?.(next);
    }
  };

  const eventRemoveListener = (name: string, fn: EventCallback) => {
    const list = listeners.get(name);
    if (!list) return;
    listeners.set(
      name,
      list.filter((cb) => cb !== fn),
    );
    if (RENDER_EVENT_NAMES.has(String(name || "").toLowerCase())) {
      syncRenderListenerState(false);
    }
  };

  const eventOn = (name: string, fn: EventCallback) => {
    if (!name || typeof fn !== "function") return;
    const list = listeners.get(name) ?? [];
    list.push(fn);
    listeners.set(name, list);
    if (RENDER_EVENT_NAMES.has(String(name).toLowerCase())) {
      syncRenderListenerState(true);
    }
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
  let inFlightCharWrites = 0;
  let hasDeferredLocalSeedSync = false;
  let hasDeferredGlobalSeedSync = false;
  let hasDeferredCharSeedSync = false;

  const reconcileLocalVarsFromSeed = () => {
    let varsChanged = false;
    let statChanged = false;
    const prevStat = deepClone(statData);
    if (seed.statData && typeof seed.statData === "object") {
      let nextStat = deepClone(seed.statData);
      const applied = applyRegisteredMvuSchemas(nextStat);
      if (applied.changed) nextStat = applied.next;
      if (JSON.stringify(nextStat) !== JSON.stringify(statData)) {
        statData = nextStat;
        statChanged = true;
      }
    }
    if (seed.variables && typeof seed.variables === "object") {
      const nextLocal = hydrateVarRecord(seed.variables);
      if (JSON.stringify(nextLocal) !== JSON.stringify(localVars)) {
        localVars = nextLocal;
        varsChanged = true;
      }
    }
    if (varsChanged || statChanged) {
      emitFromHost("variables_updated", buildVarEnvelope("chat"));
    }
    if (statChanged) {
      emitMvuUpdateEnded(statData, prevStat, false);
    }
  };

  const reconcileGlobalVarsFromSeed = () => {
    if (seed.globalVars && typeof seed.globalVars === "object") {
      const nextGlobal = hydrateVarRecord(seed.globalVars);
      if (JSON.stringify(nextGlobal) !== JSON.stringify(globalVarsCache)) {
        globalVarsCache = nextGlobal;
        emitFromHost("variables_updated", buildVarEnvelope("global"));
      }
    }
  };

  const reconcileCharVarsFromSeed = () => {
    if (seed.charVars && typeof seed.charVars === "object") {
      const nextChar = hydrateVarRecord(seed.charVars);
      if (JSON.stringify(nextChar) !== JSON.stringify(charVarsCache)) {
        charVarsCache = nextChar;
        emitFromHost("variables_updated", buildVarEnvelope("character"));
      }
    }
  };

  const absorbVariablesBatchResult = (res: unknown) => {
    if (!res || typeof res !== "object") return;
    const obj = res as {
      activeStatData?: Record<string, unknown>;
      session?: { variables?: Record<string, string> };
      globalVars?: Record<string, string>;
      charVars?: Record<string, unknown>;
      characterVars?: Record<string, unknown>;
    };
    if (obj.activeStatData && typeof obj.activeStatData === "object") {
      seed.statData = deepClone(obj.activeStatData);
      hasDeferredLocalSeedSync = true;
    }
    if (obj.session?.variables && typeof obj.session.variables === "object") {
      seed.variables = deepClone(obj.session.variables);
      hasDeferredLocalSeedSync = true;
    }
    if (obj.globalVars && typeof obj.globalVars === "object") {
      seed.globalVars = deepClone(obj.globalVars);
      hasDeferredGlobalSeedSync = true;
    }
    const returnedCharVars =
      obj.charVars && typeof obj.charVars === "object"
        ? obj.charVars
        : obj.characterVars && typeof obj.characterVars === "object"
          ? obj.characterVars
          : null;
    if (returnedCharVars) {
      seed.charVars = deepClone(returnedCharVars);
      hasDeferredCharSeedSync = true;
    }
  };

  const finishLocalWrite = () => {
    inFlightLocalWrites = Math.max(0, inFlightLocalWrites - 1);
    if (inFlightLocalWrites === 0 && hasDeferredLocalSeedSync) {
      hasDeferredLocalSeedSync = false;
      reconcileLocalVarsFromSeed();
    }
  };

  const finishGlobalWrite = () => {
    inFlightGlobalWrites = Math.max(0, inFlightGlobalWrites - 1);
    if (inFlightGlobalWrites === 0 && hasDeferredGlobalSeedSync) {
      hasDeferredGlobalSeedSync = false;
      reconcileGlobalVarsFromSeed();
    }
  };

  const finishCharWrite = () => {
    inFlightCharWrites = Math.max(0, inFlightCharWrites - 1);
    if (inFlightCharWrites === 0 && hasDeferredCharSeedSync) {
      hasDeferredCharSeedSync = false;
      reconcileCharVarsFromSeed();
    }
  };

  const resolveMessageIndex = (messageId?: number): number | undefined => {
    if (typeof messageId !== "number" || !Number.isFinite(messageId)) return undefined;
    return messageId < 0 ? chatMessages.length + messageId : messageId;
  };

  type RegisteredMvuSchema = {
    parse?: (input: unknown) => unknown;
    safeParse?: (
      input: unknown,
    ) => { success: true; data: unknown } | { success: false; error?: unknown };
    shape?: Record<string, unknown>;
    _shape?: Record<string, unknown>;
    _minNum?: number;
    _maxNum?: number;
    _hasCatch?: boolean;
  };
  const registeredMvuSchemas: RegisteredMvuSchema[] = [];

  const applySchemaResilient = (
    schema: RegisteredMvuSchema,
    input: Record<string, unknown>,
  ): Record<string, unknown> => {
    if (typeof schema.safeParse === "function") {
      const direct = schema.safeParse(input);
      if (direct?.success && direct.data && typeof direct.data === "object" && !Array.isArray(direct.data)) {
        return deepClone(direct.data as Record<string, unknown>);
      }
    }
    const shape = schema.shape ?? schema._shape;
    if (!shape || typeof shape !== "object") {
      return input;
    }
    const out: Record<string, unknown> = { ...input };
    for (const [key, rawField] of Object.entries(shape)) {
      const field = rawField as RegisteredMvuSchema | undefined;
      if (!field || typeof field.safeParse !== "function") continue;
      const curVal = out[key];
      const res = field.safeParse(curVal);
      if (res?.success) {
        if (res.data !== undefined || key in out) {
          out[key] = deepClone(res.data);
        }
        continue;
      }
      // Graceful MVU recovery: clamp out-of-range numbers when `.min/.max` failed without `.catch()`
      if (
        typeof curVal === "number" &&
        Number.isFinite(curVal) &&
        !field._hasCatch &&
        (field._minNum !== undefined || field._maxNum !== undefined)
      ) {
        let clamped = curVal;
        if (field._minNum !== undefined) clamped = Math.max(field._minNum, clamped);
        if (field._maxNum !== undefined) clamped = Math.min(field._maxNum, clamped);
        const recheck = field.safeParse(clamped);
        out[key] = recheck?.success ? recheck.data : clamped;
        continue;
      }
      const nestedShape = field.shape ?? field._shape;
      if (nestedShape && curVal && typeof curVal === "object" && !Array.isArray(curVal)) {
        out[key] = applySchemaResilient(field, curVal as Record<string, unknown>);
        continue;
      }
      if (curVal === undefined) {
        const defRes = field.safeParse(undefined);
        if (defRes?.success && defRes.data !== undefined) {
          out[key] = deepClone(defRes.data);
        }
      }
    }
    return out;
  };

  const applyRegisteredMvuSchemas = (
    current: Record<string, unknown>,
  ): { next: Record<string, unknown>; changed: boolean } => {
    if (registeredMvuSchemas.length === 0) {
      return { next: current, changed: false };
    }
    const beforeJson = JSON.stringify(current);
    let working = deepClone(current);
    for (const schema of registeredMvuSchemas) {
      try {
        working = applySchemaResilient(schema, working);
      } catch (err) {
        diagnostics.reportError("registerMvuSchema", err);
      }
    }
    const afterJson = JSON.stringify(working);
    return { next: working, changed: afterJson !== beforeJson };
  };

  const emitMvuUpdateEnded = (
    afterStat: Record<string, unknown>,
    beforeStat: Record<string, unknown>,
    relay = false,
  ) => {
    previousStatData = deepClone(beforeStat);
    const delta = computeDeltaData(beforeStat, afterStat);
    const afterEnvelope = {
      stat_data: deepClone(afterStat),
      display_data: deepClone(afterStat),
      delta_data: delta,
    };
    const beforeEnvelope = {
      stat_data: deepClone(beforeStat),
    };
    if (relay) {
      eventEmit("mvu_variable_update_ended", afterEnvelope, beforeEnvelope);
      eventEmit("mag_variable_update_ended", afterEnvelope, beforeEnvelope);
    } else {
      emitFromHost("mvu_variable_update_ended", afterEnvelope, [afterEnvelope, beforeEnvelope]);
      emitFromHost("mag_variable_update_ended", afterEnvelope, [afterEnvelope, beforeEnvelope]);
    }
  };

  const eventEmit = (name: string, ...args: unknown[]) => {
    const list = listeners.get(name)?.slice() ?? [];
    for (const cb of list) {
      try {
        cb(...args);
      } catch (err) {
        diagnostics.reportError(`Event:${name}`, err);
      }
    }
    // Relay card-defined custom events (e.g. `rong_yan_portrait_versions_changed`) across sibling iframes.
    if (
      name &&
      name !== "variables_updated" &&
      name !== "mvu_variable_update_ended" &&
      name !== "mag_variable_update_ended" &&
      name !== "lorebook_updated"
    ) {
      rpc.post({
        type: "elaina_sandbox_custom_event",
        eventName: name,
        payload: args.length <= 1 ? args[0] : args,
        args,
      });
    }
  };

  const emitFromHost = (name: string, payload?: unknown, args?: unknown[]) => {
    const list = listeners.get(name)?.slice() ?? [];
    for (const cb of list) {
      try {
        if (Array.isArray(args)) {
          cb(...args);
        } else if (payload !== undefined) {
          cb(payload);
        } else {
          cb();
        }
      } catch (err) {
        diagnostics.reportError(`Event:${name}`, err);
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
      const prevStat = deepClone(statData);
      const resolvedMsgIdx = resolveMessageIndex(messageId);
      const targetsActiveMessage =
        resolvedMsgIdx === undefined || resolvedMsgIdx === currentMessageId;
      let touchesActiveStatData = false;
      let messageTargetStat: Record<string, unknown> | null = null;

      if (scope === "global") {
        globalVarsCache = deepClone(vars);
        inFlightGlobalWrites += 1;
      } else if (scope === "character") {
        charVarsCache = deepClone(vars);
        inFlightCharWrites += 1;
      } else if (scope === "message") {
        const nextMsgStat =
          vars.stat_data && typeof vars.stat_data === "object"
            ? deepClone(vars.stat_data as Record<string, unknown>)
            : deepClone(vars);
        const applied = applyRegisteredMvuSchemas(nextMsgStat);
        const finalMsgStat = applied.changed ? applied.next : nextMsgStat;
        messageTargetStat = finalMsgStat;
        if (targetsActiveMessage) {
          statData = finalMsgStat;
          touchesActiveStatData = true;
        }
        const targetIdx = resolvedMsgIdx ?? currentMessageId;
        if (chatMessages[targetIdx]) {
          chatMessages[targetIdx].data = {
            ...(chatMessages[targetIdx].data ?? {}),
            stat_data: deepClone(finalMsgStat),
          };
        }
        inFlightLocalWrites += 1;
      } else {
        // Chat scope: non-`stat_data` keys live in `localVars`; only explicit `stat_data` updates MVU statData.
        localVars = {};
        for (const [k, v] of Object.entries(vars)) {
          if (k === "stat_data" && v && typeof v === "object") {
            statData = deepClone(v as Record<string, unknown>);
            touchesActiveStatData = true;
          } else if (k !== "stat_data") {
            localVars[k] = deepClone(v);
          }
        }
        if (touchesActiveStatData) {
          const applied = applyRegisteredMvuSchemas(statData);
          if (applied.changed) {
            statData = applied.next;
          }
          if (resolvedMsgIdx !== undefined && chatMessages[resolvedMsgIdx]) {
            chatMessages[resolvedMsgIdx].data = {
              ...(chatMessages[resolvedMsgIdx].data ?? {}),
              stat_data: deepClone(statData),
            };
          }
        }
        inFlightLocalWrites += 1;
      }

      const rpcVars =
        touchesActiveStatData && scope === "chat"
          ? { ...deepClone(vars), stat_data: deepClone(statData) }
          : scope === "message" && messageTargetStat
            ? { stat_data: deepClone(messageTargetStat) }
            : deepClone(vars);
      void rpc
        .request("variables.batch", {
          ops: [{ op: "replace", scope, messageId, vars: rpcVars }],
        })
        .then((res) => {
          absorbVariablesBatchResult(res);
        })
        .catch(() => {
          if (touchesActiveStatData) {
            rpc.post({
              type: "elaina_th_update_vars",
              statData: deepClone(statData),
              merge: false,
            });
          }
        })
        .finally(() => {
          if (scope === "global") finishGlobalWrite();
          else if (scope === "character") finishCharWrite();
          else if (scope === "chat" || scope === "message") {
            finishLocalWrite();
          }
        });
      eventEmit("variables_updated", buildVarEnvelope(scope, messageId));
      if (touchesActiveStatData) {
        emitMvuUpdateEnded(statData, prevStat, false);
      }
    }
    return buildVarEnvelope(scope, messageId);
  };

  const insertOrAssignVariables = (patch: Record<string, unknown>, option?: unknown) => {
    const { scope, messageId } = extractScope(option);
    if (patch && typeof patch === "object") {
      const prevStat = deepClone(statData);
      const resolvedMsgIdx = resolveMessageIndex(messageId);
      const targetsActiveMessage =
        resolvedMsgIdx === undefined || resolvedMsgIdx === currentMessageId;
      let touchesActiveStatData = false;
      let deltaStatPatch: Record<string, unknown> | null = null;

      if (scope === "global") {
        deepMerge(globalVarsCache, deepClone(patch));
        inFlightGlobalWrites += 1;
      } else if (scope === "character") {
        deepMerge(charVarsCache, deepClone(patch));
        inFlightCharWrites += 1;
      } else if (scope === "message") {
        const rawDelta =
          patch.stat_data && typeof patch.stat_data === "object"
            ? deepClone(patch.stat_data as Record<string, unknown>)
            : deepClone(patch);
        if (targetsActiveMessage) {
          deepMerge(statData, rawDelta);
          const applied = applyRegisteredMvuSchemas(statData);
          if (applied.changed) statData = applied.next;
          touchesActiveStatData = true;
          deltaStatPatch = projectPatchFromState(rawDelta, statData);
          const targetIdx = resolvedMsgIdx ?? currentMessageId;
          if (chatMessages[targetIdx]) {
            chatMessages[targetIdx].data = {
              ...(chatMessages[targetIdx].data ?? {}),
              stat_data: deepClone(statData),
            };
          }
        } else {
          const baseMsgStat = resolveMessageStatData(messageId);
          deepMerge(baseMsgStat, rawDelta);
          const applied = applyRegisteredMvuSchemas(baseMsgStat);
          const finalMsgStat = applied.changed ? applied.next : baseMsgStat;
          deltaStatPatch = projectPatchFromState(rawDelta, finalMsgStat);
          if (resolvedMsgIdx !== undefined && chatMessages[resolvedMsgIdx]) {
            chatMessages[resolvedMsgIdx].data = {
              ...(chatMessages[resolvedMsgIdx].data ?? {}),
              stat_data: deepClone(finalMsgStat),
            };
          }
        }
        inFlightLocalWrites += 1;
      } else {
        for (const [k, v] of Object.entries(patch)) {
          if (k === "stat_data" && v && typeof v === "object") {
            const rawDelta = deepClone(v as Record<string, unknown>);
            deepMerge(statData, rawDelta);
            touchesActiveStatData = true;
            deltaStatPatch = rawDelta;
          } else if (k !== "stat_data") {
            localVars[k] = deepClone(v);
          }
        }
        if (touchesActiveStatData && deltaStatPatch) {
          const applied = applyRegisteredMvuSchemas(statData);
          if (applied.changed) {
            statData = applied.next;
          }
          deltaStatPatch = projectPatchFromState(deltaStatPatch, statData);
          if (resolvedMsgIdx !== undefined && chatMessages[resolvedMsgIdx]) {
            chatMessages[resolvedMsgIdx].data = {
              ...(chatMessages[resolvedMsgIdx].data ?? {}),
              stat_data: deepClone(statData),
            };
          }
        }
        inFlightLocalWrites += 1;
      }

      const rpcVars =
        scope === "chat" && deltaStatPatch
          ? { ...deepClone(patch), stat_data: deltaStatPatch }
          : scope === "message" && deltaStatPatch
            ? { stat_data: deltaStatPatch }
            : deepClone(patch);
      void rpc
        .request("variables.batch", {
          ops: [{ op: "merge", scope, messageId, vars: rpcVars }],
        })
        .then((res) => {
          absorbVariablesBatchResult(res);
        })
        .catch(() => {
          if (touchesActiveStatData && deltaStatPatch) {
            rpc.post({
              type: "elaina_th_update_vars",
              statData: deltaStatPatch,
              merge: true,
            });
          }
        })
        .finally(() => {
          if (scope === "global") finishGlobalWrite();
          else if (scope === "character") finishCharWrite();
          else if (scope === "chat" || scope === "message") {
            finishLocalWrite();
          }
        });
      eventEmit("variables_updated", buildVarEnvelope(scope, messageId));
      if (touchesActiveStatData) {
        emitMvuUpdateEnded(statData, prevStat, false);
      }
    }
    return buildVarEnvelope(scope, messageId);
  };

  const deleteVariable = (path: string, option?: unknown): boolean => {
    const { scope, messageId } = extractScope(option);
    if (typeof path !== "string" || !path) return false;
    let deletedLocally = false;
    const resolvedMsgIdx = resolveMessageIndex(messageId);
    const targetsActiveMessage =
      resolvedMsgIdx === undefined || resolvedMsgIdx === currentMessageId;
    if (scope === "global") {
      deletedLocally = path in globalVarsCache;
      delete globalVarsCache[path];
      inFlightGlobalWrites += 1;
    } else if (scope === "character") {
      deletedLocally = path in charVarsCache;
      delete charVarsCache[path];
      inFlightCharWrites += 1;
    } else if (
      scope === "message" ||
      path.startsWith("stat_data.") ||
      path.startsWith("stat_data/")
    ) {
      const segs = splitMvuPathSegments(path);
      const targetRoot: Record<string, unknown> | undefined =
        scope === "message" && !targetsActiveMessage && resolvedMsgIdx !== undefined
          ? (chatMessages[resolvedMsgIdx]?.data?.stat_data as Record<string, unknown> | undefined)
          : statData;
      if (targetRoot && removeMvuPathSegments(targetRoot, segs)) {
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
      .then((res) => {
        absorbVariablesBatchResult(res);
      })
      .catch(() => {})
      .finally(() => {
        if (scope === "global") finishGlobalWrite();
        else if (scope === "character") finishCharWrite();
        else if (scope === "chat" || scope === "message") {
          finishLocalWrite();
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

  const formatMessageOut = (m: SandboxSeedChatMessage): SandboxSeedChatMessage => {
    const cloned = deepClone(m);
    const isHidden = Boolean(cloned.is_hidden ?? cloned.hidden ?? false);
    return {
      ...cloned,
      mes: cloned.message,
      is_hidden: isHidden,
      hidden: isHidden,
    };
  };

  const getChatMessages = (range?: number | string, options?: unknown): SandboxSeedChatMessage[] => {
    const opt = options && typeof options === "object" ? (options as Record<string, unknown>) : null;
    const roleFilter = typeof opt?.role === "string" ? opt.role.toLowerCase() : null;
    const hideFilter = typeof opt?.hide_state === "string" ? opt.hide_state.toLowerCase() : null;

    const filterSlice = (list: SandboxSeedChatMessage[]) =>
      list
        .map(formatMessageOut)
        .filter((m) => {
          if (roleFilter && roleFilter !== "all" && m.role !== roleFilter) return false;
          if (hideFilter === "hidden" && !m.is_hidden) return false;
          if (hideFilter === "unhidden" && m.is_hidden) return false;
          return true;
        });

    if (typeof range === "number") {
      const idx = range < 0 ? chatMessages.length + range : range;
      const msg = chatMessages[idx];
      return msg ? filterSlice([msg]) : [];
    }
    if (typeof range === "string") {
      const trimmed = range
        .trim()
        .replace(/\{\{lastMessageId\}\}/gi, String(lastMessageId))
        .replace(/\{\{currentMessageId\}\}/gi, String(currentMessageId));
      // Handle single positive or negative numeric index (e.g. "-1", "0", "3") before range split!
      if (/^-?\d+$/.test(trimmed)) {
        return getChatMessages(Number(trimmed), options);
      }
      const rangeMatch = trimmed.match(/^(-?\d+)\s*-\s*(-?\d+)$/);
      if (rangeMatch) {
        const rawLo = Number(rangeMatch[1]);
        const rawHi = Number(rangeMatch[2]);
        const lo = Math.max(0, rawLo < 0 ? chatMessages.length + rawLo : rawLo);
        const hi = Math.min(chatMessages.length - 1, rawHi < 0 ? chatMessages.length + rawHi : rawHi);
        if (lo > hi) return [];
        return filterSlice(chatMessages.slice(lo, hi + 1));
      }
    }
    return filterSlice(chatMessages);
  };

  const setChatMessage = async (
    messageOrFields: string | Record<string, unknown>,
    messageId?: number | string,
    options?: Record<string, unknown>,
  ): Promise<void> => {
    let targetId = resolveRawMessageId(messageId) ?? currentMessageId;
    let nextText: string | undefined;
    let swipeId =
      options && typeof options === "object" && typeof options.swipe_id === "number"
        ? options.swipe_id
        : undefined;
    let hiddenFlag: boolean | undefined;
    let nextStatData: Record<string, unknown> | undefined;
    let nextSwipes: string[] | undefined;
    if (typeof messageOrFields === "string") {
      nextText = messageOrFields;
    } else if (messageOrFields && typeof messageOrFields === "object") {
      if (typeof messageOrFields.message === "string") nextText = messageOrFields.message;
      else if (typeof messageOrFields.mes === "string") nextText = messageOrFields.mes;
      if (typeof messageOrFields.swipe_id === "number") swipeId = messageOrFields.swipe_id;
      if (typeof messageOrFields.is_hidden === "boolean") hiddenFlag = messageOrFields.is_hidden;
      else if (typeof messageOrFields.hidden === "boolean") hiddenFlag = messageOrFields.hidden;
      if (Array.isArray(messageOrFields.swipes)) {
        nextSwipes = messageOrFields.swipes.map(String);
      }
      const rawData = messageOrFields.data as { stat_data?: unknown } | undefined;
      if (rawData?.stat_data && typeof rawData.stat_data === "object") {
        nextStatData = deepClone(rawData.stat_data as Record<string, unknown>);
      } else if (messageOrFields.stat_data && typeof messageOrFields.stat_data === "object") {
        nextStatData = deepClone(messageOrFields.stat_data as Record<string, unknown>);
      }
    }
    if (targetId < 0) targetId = Math.max(0, chatMessages.length + targetId);
    if (chatMessages[targetId]) {
      if (nextText !== undefined) {
        chatMessages[targetId].message = nextText;
        chatMessages[targetId].mes = nextText;
      }
      if (typeof swipeId === "number") chatMessages[targetId].swipe_id = swipeId;
      if (nextSwipes) chatMessages[targetId].swipes = nextSwipes;
      if (hiddenFlag !== undefined) {
        chatMessages[targetId].is_hidden = hiddenFlag;
        chatMessages[targetId].hidden = hiddenFlag;
      }
      if (nextStatData) {
        chatMessages[targetId].data = {
          ...(chatMessages[targetId].data ?? {}),
          stat_data: nextStatData,
        };
      }
    }
    try {
      await rpc.request("messages.batch", {
        ops: [
          {
            op: "set",
            messageId: targetId,
            ...(nextText !== undefined ? { message: nextText } : {}),
            ...(typeof swipeId === "number" ? { swipeId } : {}),
            ...(hiddenFlag !== undefined ? { hidden: hiddenFlag } : {}),
            ...(nextStatData ? { statData: nextStatData } : {}),
          },
        ],
      });
    } catch {
      rpc.post({
        type: "elaina_th_set_message",
        messageId: targetId,
        message: nextText ?? "",
        swipeId,
      });
    }
    eventEmit("message_edited", targetId);
    eventEmit("message_updated", targetId);
    if (typeof swipeId === "number") eventEmit("message_swiped", targetId);
  };

  const setChatMessages = async (
    updates: Array<Record<string, unknown>>,
    options?: Record<string, unknown>,
  ): Promise<void> => {
    if (!Array.isArray(updates) || updates.length === 0) return;
    const ops: Array<Record<string, unknown>> = [];
    const editedIds: number[] = [];
    const swipedIds: number[] = [];
    for (const item of updates) {
      if (!item || typeof item !== "object") continue;
      let mid = typeof item.message_id === "number" ? item.message_id : currentMessageId;
      if (mid < 0) mid = Math.max(0, chatMessages.length + mid);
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
      const hidden =
        typeof item.is_hidden === "boolean"
          ? item.is_hidden
          : typeof item.hidden === "boolean"
            ? item.hidden
            : undefined;
      const swipes = Array.isArray(item.swipes) ? item.swipes.map(String) : undefined;
      const rawData = item.data as { stat_data?: unknown } | undefined;
      const statPatch =
        rawData?.stat_data && typeof rawData.stat_data === "object"
          ? deepClone(rawData.stat_data as Record<string, unknown>)
          : item.stat_data && typeof item.stat_data === "object"
            ? deepClone(item.stat_data as Record<string, unknown>)
            : undefined;
      if (chatMessages[mid]) {
        if (msg !== undefined) {
          chatMessages[mid].message = msg;
          chatMessages[mid].mes = msg;
        }
        if (typeof swipeId === "number") chatMessages[mid].swipe_id = swipeId;
        if (swipes) chatMessages[mid].swipes = swipes;
        if (hidden !== undefined) {
          chatMessages[mid].is_hidden = hidden;
          chatMessages[mid].hidden = hidden;
        }
        if (statPatch) {
          chatMessages[mid].data = {
            ...(chatMessages[mid].data ?? {}),
            stat_data: statPatch,
          };
          if (mid === lastMessageId || mid === currentMessageId) {
            statData = deepClone(statPatch);
          }
        }
        if (typeof item.name === "string" && item.name.trim()) {
          chatMessages[mid].name = item.name.trim();
        }
      }
      editedIds.push(mid);
      if (typeof swipeId === "number") swipedIds.push(mid);
      ops.push({
        op: "set",
        messageId: mid,
        ...(msg !== undefined ? { message: msg } : {}),
        ...(typeof swipeId === "number" ? { swipeId } : {}),
        ...(hidden !== undefined ? { hidden } : {}),
        ...(statPatch ? { statData: statPatch } : {}),
      });
    }
    if (ops.length > 0) {
      try {
        await rpc.request("messages.batch", { ops });
      } catch {
        for (const item of updates) {
          const mid = typeof item.message_id === "number" ? item.message_id : currentMessageId;
          await setChatMessage(item, mid, options);
        }
        return;
      }
      for (const mid of editedIds) {
        eventEmit("message_edited", mid);
        eventEmit("message_updated", mid);
      }
      for (const mid of swipedIds) {
        eventEmit("message_swiped", mid);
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
      .map((item) => {
        const customName =
          typeof item.name === "string" && item.name.trim() ? item.name.trim() : undefined;
        return {
          role: (item.role === "assistant" ? "assistant" : "user") as "user" | "assistant",
          message: String(item.message),
          ...(customName ? { name: customName } : {}),
        };
      });
    if (normalized.length === 0) return;
    const explicitUserName = normalized.find(
      (m) =>
        m.role === "user" &&
        m.name &&
        m.name !== "user" &&
        m.name !== "User" &&
        m.name !== "主角",
    )?.name;
    if (explicitUserName) {
      seed.personaName = explicitUserName;
    }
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

  const rotateChatMessage = async (
    messageId?: number | string,
    directionOrSwipeId?:
      | "next"
      | "prev"
      | number
      | { direction?: "next" | "prev" | number; swipe_id?: number; swipeId?: number },
  ): Promise<{ ok: boolean; swipe_id?: number; message?: string; swipes?: string[] }> => {
    let targetId = resolveRawMessageId(messageId) ?? currentMessageId;
    if (targetId < 0) targetId = Math.max(0, chatMessages.length + targetId);

    const op: Record<string, unknown> = { op: "rotate", messageId: targetId };
    if (typeof directionOrSwipeId === "number" && Number.isFinite(directionOrSwipeId)) {
      op.swipeId = Math.max(0, Math.floor(directionOrSwipeId));
    } else if (typeof directionOrSwipeId === "string" && directionOrSwipeId.trim()) {
      const dir = directionOrSwipeId.trim().toLowerCase();
      if (/^-?\d+$/.test(dir)) {
        op.swipeId = Math.max(0, Number(dir));
      } else {
        op.direction = dir === "prev" || dir === "left" || dir === "previous" ? "prev" : "next";
      }
    } else if (directionOrSwipeId && typeof directionOrSwipeId === "object") {
      const spec = directionOrSwipeId;
      if (typeof spec.swipeId === "number" && Number.isFinite(spec.swipeId)) {
        op.swipeId = Math.max(0, Math.floor(spec.swipeId));
      } else if (typeof spec.swipe_id === "number" && Number.isFinite(spec.swipe_id)) {
        op.swipeId = Math.max(0, Math.floor(spec.swipe_id));
      }
      if (spec.direction !== undefined) {
        op.direction = spec.direction;
      }
    } else {
      op.direction = "next";
    }

    try {
      const res = (await rpc.request("messages.batch", { ops: [op] })) as {
        results?: Array<{
          ok?: boolean;
          swipe_id?: number;
          swipeId?: number;
          message?: string;
          swipes?: string[];
        }>;
        ok?: boolean;
        swipe_id?: number;
        swipeId?: number;
        message?: string;
        swipes?: string[];
      } | null;
      const entry = Array.isArray(res?.results) ? res?.results?.[0] : res;
      const nextSwipeId =
        typeof entry?.swipe_id === "number"
          ? entry.swipe_id
          : typeof entry?.swipeId === "number"
            ? entry.swipeId
            : undefined;
      const nextMessage = typeof entry?.message === "string" ? entry.message : undefined;
      const nextSwipes = Array.isArray(entry?.swipes) ? entry.swipes.map(String) : undefined;
      if (chatMessages[targetId]) {
        if (nextSwipeId !== undefined) chatMessages[targetId].swipe_id = nextSwipeId;
        if (nextMessage !== undefined) {
          chatMessages[targetId].message = nextMessage;
          chatMessages[targetId].mes = nextMessage;
        }
        if (nextSwipes) chatMessages[targetId].swipes = nextSwipes;
      }
      if (entry?.ok !== false) {
        eventEmit("message_swiped", targetId);
        eventEmit("message_updated", targetId);
      }
      return {
        ok: Boolean(entry?.ok ?? true),
        ...(nextSwipeId !== undefined ? { swipe_id: nextSwipeId } : {}),
        ...(nextMessage !== undefined ? { message: nextMessage } : {}),
        ...(nextSwipes ? { swipes: nextSwipes } : {}),
      };
    } catch (err) {
      diagnostics.reportError("rotateChatMessage", err);
      return { ok: false };
    }
  };

  // ── 3. Dynamic Worldbook CRUD (lorebook.batch) ──

  const normalizeWbName = (name?: string | null): string =>
    String(name ?? "").trim().toLowerCase();

  const localLorebookEntriesCache = new Map<string, Array<Record<string, unknown>>>();

  const ensureWorldbookNameInSeed = (name: string) => {
    const clean = name.trim();
    if (!clean) return;
    const norm = normalizeWbName(clean);
    if (!Array.isArray(seed.worldbookNames)) {
      seed.worldbookNames = [];
    }
    if (!seed.worldbookNames.some((n) => normalizeWbName(n) === norm)) {
      seed.worldbookNames.push(clean);
    }
  };

  const removeWorldbookNameFromSeed = (name: string) => {
    const norm = normalizeWbName(name);
    if (!norm) return;
    if (Array.isArray(seed.worldbookNames)) {
      seed.worldbookNames = seed.worldbookNames.filter((n) => normalizeWbName(n) !== norm);
    }
    if (seed.charWorldbookNames) {
      const nextAdditional = (seed.charWorldbookNames.additional ?? []).filter(
        (n) => normalizeWbName(n) !== norm,
      );
      const nextPrimary =
        normalizeWbName(seed.charWorldbookNames.primary) === norm
          ? (nextAdditional.shift() ?? null)
          : seed.charWorldbookNames.primary;
      seed.charWorldbookNames = {
        primary: nextPrimary,
        additional: nextAdditional,
      };
    }
    if (Array.isArray(seed.lorebookEntries)) {
      seed.lorebookEntries = seed.lorebookEntries.filter((e) => normalizeWbName(e.book) !== norm);
    }
    localLorebookEntriesCache.delete(norm);
  };

  const syncSeedLorebookEntries = (
    worldbookName: string,
    entries: Array<Record<string, unknown>>,
  ) => {
    const clean = worldbookName.trim();
    if (!clean) return;
    const norm = normalizeWbName(clean);
    const cloned = deepClone(entries);
    localLorebookEntriesCache.set(norm, cloned);
    const existing = Array.isArray(seed.lorebookEntries) ? seed.lorebookEntries : [];
    const retained = existing.filter((e) => normalizeWbName(e.book) !== norm);
    const mapped = cloned.map((e) => ({
      book: clean,
      name: String(e?.name ?? e?.comment ?? ""),
      content: String(e?.content ?? ""),
    }));
    seed.lorebookEntries = [...retained, ...mapped];
  };

  const getCachedLorebookEntries = (
    worldbookName?: string,
  ): Array<Record<string, unknown>> => {
    const targetNorm = normalizeWbName(worldbookName);
    if (targetNorm && localLorebookEntriesCache.has(targetNorm)) {
      return deepClone(localLorebookEntriesCache.get(targetNorm)!);
    }
    const seedList = Array.isArray(seed.lorebookEntries) ? seed.lorebookEntries : [];
    if (seedList.length === 0) return [];

    const cardAliases = new Set<string>();
    const addAlias = (n?: string | null) => {
      const norm = normalizeWbName(n);
      if (norm) cardAliases.add(norm);
    };
    addAlias(seed.charData?.name);
    addAlias(seed.charWorldbookNames?.primary);
    for (const extra of seed.charWorldbookNames?.additional ?? []) {
      addAlias(extra);
    }

    const targetIsCardAlias = Boolean(targetNorm && cardAliases.has(targetNorm));
    const matched = !targetNorm
      ? seedList
      : seedList.filter((e) => {
          const entryBook = normalizeWbName(e.book);
          if (entryBook === targetNorm) return true;
          if (targetIsCardAlias && entryBook && cardAliases.has(entryBook)) return true;
          return false;
        });

    return matched.map((e, idx) => ({
      uid: idx,
      id: `seed_${idx}`,
      name: e.name,
      comment: e.name,
      content: e.content,
      enabled: true,
      keys: [],
      book: e.book,
    }));
  };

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

  const getChatWorldbookName = (_scope?: unknown): string | null => {
    const primary = seed.charWorldbookNames?.primary;
    if (typeof primary === "string" && primary.trim()) return primary;
    const first = seed.worldbookNames?.[0];
    if (typeof first === "string" && first.trim()) return first;
    return null;
  };

  const getGlobalWorldbookNames = (): string[] =>
    Array.isArray(seed.globalWorldbookNames)
      ? [...seed.globalWorldbookNames]
      : Array.isArray(seed.worldbookNames)
        ? [...seed.worldbookNames]
        : [];

  const getLorebookEntries = async (
    worldbookName?: string,
  ): Promise<Array<Record<string, unknown>>> => {
    try {
      const res = await rpc.request<{ results?: Array<Array<Record<string, unknown>>> }>(
        "lorebook.batch",
        { ops: [{ op: "get_entries", worldbookName }] },
      );
      const fromRpc = Array.isArray(res?.results?.[0]) ? res.results[0] : [];
      if (fromRpc.length > 0) {
        return fromRpc;
      }
    } catch {
      // Fall back to local seed/cache below
    }
    return getCachedLorebookEntries(worldbookName);
  };

  const setLorebookEntries = async (
    worldbookName: string,
    entries: Array<Record<string, unknown>>,
  ): Promise<void> => {
    const cleanEntries = Array.isArray(entries) ? deepClone(entries) : [];
    if (worldbookName && worldbookName.trim()) {
      ensureWorldbookNameInSeed(worldbookName);
      syncSeedLorebookEntries(worldbookName, cleanEntries);
    }
    await rpc.request("lorebook.batch", {
      ops: [{ op: "set_entries", worldbookName, entries: cleanEntries }],
    });
    eventEmit("lorebook_updated", { worldbookName });
  };

  const createWorldbook = async (
    name: string,
    entries?: Array<Record<string, unknown>>,
  ): Promise<boolean> => {
    const cleanName = String(name ?? "").trim();
    if (!cleanName) return false;
    ensureWorldbookNameInSeed(cleanName);
    const hasEntries = Array.isArray(entries) && entries.length > 0;
    const cleanEntries = hasEntries ? deepClone(entries!) : [];
    if (hasEntries) {
      syncSeedLorebookEntries(cleanName, cleanEntries);
    } else if (!localLorebookEntriesCache.has(normalizeWbName(cleanName))) {
      localLorebookEntriesCache.set(normalizeWbName(cleanName), []);
    }
    const ops: Array<Record<string, unknown>> = [
      { op: "create_worldbook", worldbookName: cleanName },
    ];
    if (hasEntries) {
      ops.push({ op: "set_entries", worldbookName: cleanName, entries: cleanEntries });
    }
    try {
      await rpc.request("lorebook.batch", { ops });
    } catch {
      // Local cache already updated for degraded/offline environments
    }
    eventEmit("lorebook_updated", { worldbookName: cleanName });
    return true;
  };

  const deleteWorldbook = async (name: string): Promise<boolean> => {
    const cleanName = String(name ?? "").trim();
    if (!cleanName) return false;
    removeWorldbookNameFromSeed(cleanName);
    try {
      await rpc.request("lorebook.batch", {
        ops: [{ op: "delete_worldbook", worldbookName: cleanName }],
      });
    } catch {
      // Local cache already cleaned
    }
    eventEmit("lorebook_updated", { worldbookName: cleanName, deleted: true });
    return true;
  };

  const createOrReplaceWorldbook = async (
    name: string,
    entries?: Array<Record<string, unknown>>,
  ): Promise<boolean> => {
    const cleanName = String(name ?? "").trim();
    if (!cleanName) return false;
    const cleanEntries = Array.isArray(entries) ? deepClone(entries) : [];
    ensureWorldbookNameInSeed(cleanName);
    syncSeedLorebookEntries(cleanName, cleanEntries);
    const ops: Array<Record<string, unknown>> = [
      { op: "create_worldbook", worldbookName: cleanName },
      { op: "set_entries", worldbookName: cleanName, entries: cleanEntries },
    ];
    try {
      await rpc.request("lorebook.batch", { ops });
    } catch {
      // Local cache already updated
    }
    eventEmit("lorebook_updated", { worldbookName: cleanName });
    return true;
  };

  const rebindChatWorldbook = async (
    scopeOrName: unknown,
    maybeName?: string | null,
  ): Promise<boolean> => {
    const rawTarget =
      maybeName !== undefined
        ? maybeName
        : typeof scopeOrName === "string" &&
            scopeOrName.trim().toLowerCase() !== "current" &&
            scopeOrName.trim().toLowerCase() !== "chat"
          ? scopeOrName
          : null;
    const targetName =
      typeof rawTarget === "string" && rawTarget.trim() ? rawTarget.trim() : null;

    const prevPrimary = seed.charWorldbookNames?.primary ?? null;
    const prevAdditional = Array.isArray(seed.charWorldbookNames?.additional)
      ? [...seed.charWorldbookNames.additional]
      : [];

    if (targetName) {
      const targetNorm = normalizeWbName(targetName);
      const nextAdditional: string[] = [];
      const pushExtra = (n?: string | null) => {
        const trimmed = (n ?? "").trim();
        if (!trimmed) return;
        const norm = normalizeWbName(trimmed);
        if (norm === targetNorm) return;
        if (!nextAdditional.some((x) => normalizeWbName(x) === norm)) {
          nextAdditional.push(trimmed);
        }
      };
      pushExtra(prevPrimary);
      for (const extra of prevAdditional) pushExtra(extra);
      seed.charWorldbookNames = {
        primary: targetName,
        additional: nextAdditional,
      };
      ensureWorldbookNameInSeed(targetName);
    } else {
      seed.charWorldbookNames = {
        primary: null,
        additional: prevAdditional,
      };
    }

    try {
      await rpc.request("lorebook.batch", {
        ops: [{ op: "rebind_chat_worldbook", worldbookName: targetName ?? "" }],
      });
    } catch {
      // Local cache already updated
    }
    eventEmit("lorebook_updated", { worldbookName: targetName });
    return true;
  };

  const rebindCharWorldbooks = async (
    scopeOrNames: unknown,
    maybeNames?:
      | string[]
      | { primary?: string | null; additional?: string[] }
      | null,
  ): Promise<{ primary: string | null; additional: string[] }> => {
    const spec = maybeNames !== undefined ? maybeNames : scopeOrNames;
    let primary: string | null = null;
    const additional: string[] = [];
    const pushExtra = (n?: string | null) => {
      const trimmed = (n ?? "").trim();
      if (!trimmed) return;
      const norm = normalizeWbName(trimmed);
      if (primary && normalizeWbName(primary) === norm) return;
      if (!additional.some((x) => normalizeWbName(x) === norm)) {
        additional.push(trimmed);
      }
    };

    if (Array.isArray(spec)) {
      const cleaned = spec.map((s) => String(s ?? "").trim()).filter(Boolean);
      primary = cleaned[0] ?? null;
      for (let i = 1; i < cleaned.length; i++) pushExtra(cleaned[i]);
    } else if (spec && typeof spec === "object") {
      const obj = spec as { primary?: unknown; additional?: unknown };
      if (typeof obj.primary === "string" && obj.primary.trim()) {
        primary = obj.primary.trim();
      }
      if (Array.isArray(obj.additional)) {
        for (const item of obj.additional) pushExtra(String(item ?? ""));
      }
    } else if (typeof spec === "string" && spec.trim()) {
      primary = spec.trim();
    }

    seed.charWorldbookNames = { primary, additional };
    if (primary) ensureWorldbookNameInSeed(primary);
    for (const extra of additional) ensureWorldbookNameInSeed(extra);

    const allNames: string[] = [];
    if (primary) allNames.push(primary);
    for (const extra of additional) allNames.push(extra);
    try {
      await rpc.request("lorebook.batch", {
        ops: [{ op: "rebind_char_worldbooks", worldbookNames: allNames }],
      });
    } catch {
      // Local cache already updated
    }
    eventEmit("lorebook_updated", { primary, additional });
    return { primary, additional: [...additional] };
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
    const cleanEntries = Array.isArray(entries) ? deepClone(entries) : [];
    const res = await rpc.request<{ results?: Array<{ createdIds?: string[] }> }>(
      "lorebook.batch",
      { ops: [{ op: "create_entries", worldbookName, entries: cleanEntries }] },
    );
    const createdIds = Array.isArray(res?.results?.[0]?.createdIds)
      ? res.results[0].createdIds
      : [];
    if (worldbookName && worldbookName.trim() && cleanEntries.length > 0) {
      ensureWorldbookNameInSeed(worldbookName);
      const existing = getCachedLorebookEntries(worldbookName);
      const appended = cleanEntries.map((entry, idx) => ({
        ...entry,
        ...(createdIds[idx] ? { id: createdIds[idx] } : {}),
      }));
      syncSeedLorebookEntries(worldbookName, [...existing, ...appended]);
    }
    eventEmit("lorebook_updated", { worldbookName });
    return createdIds;
  };

  const deleteLorebookEntries = async (
    worldbookName: string,
    entryIdsOrPredicate:
      | Array<string | number>
      | string
      | number
      | ((
          entry: Record<string, unknown>,
          index: number,
          entries: Array<Record<string, unknown>>,
        ) => unknown)
      | null
      | undefined,
  ): Promise<{
    worldbook: Array<Record<string, unknown>>;
    deleted_entries: Array<Record<string, unknown>>;
  }> => {
    if (typeof entryIdsOrPredicate === "function") {
      const current = await getLorebookEntries(worldbookName);
      const deleted: Array<Record<string, unknown>> = [];
      const remaining: Array<Record<string, unknown>> = [];
      for (let i = 0; i < current.length; i += 1) {
        const entry = current[i];
        const matched = await entryIdsOrPredicate(entry, i, current);
        if (matched) deleted.push(entry);
        else remaining.push(entry);
      }
      if (deleted.length === 0) {
        return { worldbook: current, deleted_entries: [] };
      }
      const ids = deleted
        .map((e) => String(e.id ?? e.uid ?? ""))
        .filter((id) => id.length > 0);
      if (ids.length === deleted.length && ids.length > 0) {
        await rpc.request("lorebook.batch", {
          ops: [{ op: "delete_entries", worldbookName, entryIds: ids }],
        });
        if (worldbookName && worldbookName.trim()) {
          syncSeedLorebookEntries(worldbookName, remaining);
        }
        eventEmit("lorebook_updated", { worldbookName });
      } else {
        await setLorebookEntries(worldbookName, remaining);
      }
      return { worldbook: remaining, deleted_entries: deleted };
    }

    const ids = Array.isArray(entryIdsOrPredicate)
      ? entryIdsOrPredicate.map(String).filter((id) => id.length > 0)
      : typeof entryIdsOrPredicate === "string" || typeof entryIdsOrPredicate === "number"
        ? [String(entryIdsOrPredicate)].filter((id) => id.length > 0)
        : [];
    if (ids.length === 0) {
      return { worldbook: getCachedLorebookEntries(worldbookName), deleted_entries: [] };
    }
    await rpc.request("lorebook.batch", {
      ops: [{ op: "delete_entries", worldbookName, entryIds: ids }],
    });
    const idSet = new Set(ids);
    const cachedBefore = getCachedLorebookEntries(worldbookName);
    const deleted = cachedBefore.filter((e) => idSet.has(String(e.id ?? e.uid ?? "")));
    const remaining = cachedBefore.filter((e) => !idSet.has(String(e.id ?? e.uid ?? "")));
    if (worldbookName && worldbookName.trim()) {
      syncSeedLorebookEntries(worldbookName, remaining);
    }
    eventEmit("lorebook_updated", { worldbookName });
    return { worldbook: remaining, deleted_entries: deleted };
  };

  // ── 4. Structured ST Slash Command Engine (slash.exec + /ruby host bridge) ──

  interface RubyHostResultPayload {
    ok: boolean;
    key?: string;
    content?: string;
    error?: string;
  }

  let rubyReqSeq = 0;
  const pendingRubyRequests = new Map<
    string,
    {
      resolve: (res: RubyHostResultPayload) => void;
      timer: number;
    }
  >();

  const onRubyResultMessage = (event: MessageEvent) => {
    if (event.source !== window.parent) return;
    const data = event.data as
      | (Partial<RubyHostResultPayload> & {
          channel?: string;
          instanceId?: string;
          type?: string;
          reqId?: string;
        })
      | null;
    if (!data || typeof data !== "object") return;
    if (data.type !== "elaina_th_ruby_result" || typeof data.reqId !== "string") return;
    if (data.channel && data.channel !== SANDBOX_CHANNEL) return;
    if (data.instanceId && data.instanceId !== rpc.instanceId) return;
    const entry = pendingRubyRequests.get(data.reqId);
    if (!entry) return;
    pendingRubyRequests.delete(data.reqId);
    window.clearTimeout(entry.timer);
    entry.resolve({
      ok: Boolean(data.ok),
      ...(typeof data.key === "string" ? { key: data.key } : {}),
      ...(typeof data.content === "string" ? { content: data.content } : {}),
      ...(typeof data.error === "string" ? { error: data.error } : {}),
    });
  };
  window.addEventListener("message", onRubyResultMessage);

  const executeRubySlashCommand = async (parsed: ParsedRubySlashCommand): Promise<string> => {
    const reqId = `${rpc.instanceId}_ruby_${++rubyReqSeq}_${Date.now()}`;
    const timeoutMs = parsed.mode === "run" ? 90_000 : 15_000;
    const fallbackKey = parsed.key ?? parsed.task ?? "";
    const result = await new Promise<RubyHostResultPayload>((resolve) => {
      const timer = window.setTimeout(() => {
        pendingRubyRequests.delete(reqId);
        resolve({
          ok: false,
          key: fallbackKey,
          content: "",
          error: `RUBY ${parsed.mode} timed out after ${timeoutMs}ms`,
        });
      }, timeoutMs);
      pendingRubyRequests.set(reqId, { resolve, timer });
      rpc.post({
        type: "elaina_th_ruby_command",
        reqId,
        mode: parsed.mode,
        ...(parsed.key !== undefined ? { key: parsed.key } : {}),
        ...(parsed.task !== undefined ? { task: parsed.task } : {}),
        json: parsed.json,
      } as unknown as SandboxToHostPayload);
    });

    const resolvedKey =
      typeof result.key === "string" && result.key.trim() ? result.key : fallbackKey;
    const resolvedContent = typeof result.content === "string" ? result.content : "";
    if (parsed.json) {
      if (result.ok) {
        return JSON.stringify({
          key: resolvedKey,
          content: resolvedContent,
        });
      }
      return JSON.stringify({
        key: resolvedKey,
        content: resolvedContent,
        ...(result.error ? { error: result.error } : {}),
      });
    }
    return resolvedContent;
  };

  const triggerSlash = async (command: string): Promise<string> => {
    if (typeof command !== "string" || !command.trim()) return "";
    const trimmed = command.trim();
    const rubyParsed = parseRubySlashCommand(trimmed);
    if (rubyParsed) {
      return executeRubySlashCommand(rubyParsed);
    }
    try {
      const res = await rpc.request<{ pipeOutput?: string }>("slash.exec", {
        command: trimmed,
      });
      return typeof res?.pipeOutput === "string" ? res.pipeOutput : "";
    } catch {
      rpc.post({ type: "elaina_th_trigger_slash", command: trimmed });
      return "";
    }
  };

  const getCurrentPersonaName = () => String(seed.personaName || "旅人");
  const getPersonaAvatarPath = (name?: unknown): string => {
    const requested = typeof name === "string" ? name.trim() : "";
    const currentName = getCurrentPersonaName();
    if (!requested || requested === "current" || requested === currentName) {
      return typeof seed.personaAvatarPath === "string" ? seed.personaAvatarPath : "";
    }
    return "";
  };
  const getCharAvatarPath = (name?: unknown): string => {
    const requested = typeof name === "string" ? name.trim() : "";
    const charName = String(seed.charData?.name || "");
    if (!requested || requested === "current" || requested === charName) {
      return typeof seed.charAvatarPath === "string" ? seed.charAvatarPath : "";
    }
    return "";
  };
  const getCharData = () => deepClone(seed.charData || { name: "" });

  const resolveNestedVarPath = (root: unknown, rawPath: string): unknown => {
    const clean = rawPath.trim().replace(/^stat_data[./]/, "");
    if (!clean) return undefined;
    const segs = clean.split(/[./]/).filter(Boolean);
    let cur: unknown = root;
    for (const seg of segs) {
      if (cur === null || cur === undefined) return undefined;
      if (Array.isArray(cur)) {
        const idx = Number(seg);
        if (!Number.isInteger(idx) || idx < 0 || idx >= cur.length) return undefined;
        cur = cur[idx];
      } else if (typeof cur === "object") {
        if (!(seg in (cur as Record<string, unknown>))) return undefined;
        cur = (cur as Record<string, unknown>)[seg];
      } else {
        return undefined;
      }
    }
    return cur;
  };

  const formatMacroVarValue = (val: unknown): string => {
    if (val === undefined || val === null) return "";
    if (typeof val === "string" || typeof val === "number" || typeof val === "boolean") {
      return String(val);
    }
    try {
      return JSON.stringify(val);
    } catch {
      return String(val);
    }
  };

  const rollDiceSpec = (spec: string): string => {
    const trimmed = spec.trim();
    const m = trimmed.match(/^(\d*)[dD](\d+)\s*([+-]\s*\d+)?$/);
    if (!m) {
      if (/^\d+$/.test(trimmed)) {
        const sides = Math.min(100000, Math.max(1, Number(trimmed)));
        return String(Math.floor(Math.random() * sides) + 1);
      }
      return "0";
    }
    const count = Math.min(100, Math.max(1, m[1] ? Number(m[1]) : 1));
    const sides = Math.min(100000, Math.max(1, Number(m[2])));
    const bonus = m[3] ? Number(m[3].replace(/\s+/g, "")) : 0;
    let total = bonus;
    for (let i = 0; i < count; i++) {
      total += Math.floor(Math.random() * sides) + 1;
    }
    return String(total);
  };
  let lastGenerationType = "normal";
  let isCurrentlyGenerating = false;

  const customMacros = new Map<string, string | (() => unknown)>();
  const registerMacro = (key: string, value: string | (() => unknown)) => {
    const k = String(key || "").trim().toLowerCase();
    if (!k) return;
    customMacros.set(k, value);
  };
  const unregisterMacro = (key: string) => {
    const k = String(key || "").trim().toLowerCase();
    if (k) customMacros.delete(k);
  };

  type CustomMacroLikeEntry = {
    key: string;
    raw: RegExp | string;
    regex: RegExp;
    replace: string | ((...args: unknown[]) => unknown);
  };
  const customMacroLikes: CustomMacroLikeEntry[] = [];
  const macroLikeKey = (regex: RegExp | string): string =>
    regex instanceof RegExp ? `rx:${regex.source}\0${regex.flags}` : `str:${String(regex)}`;

  const registerMacroLike = (
    regex: RegExp | string,
    replace: string | ((...args: unknown[]) => unknown),
  ) => {
    if (!(regex instanceof RegExp) && (typeof regex !== "string" || !regex)) return;
    if (typeof replace !== "string" && typeof replace !== "function") return;
    let compiled: RegExp;
    if (regex instanceof RegExp) {
      compiled = new RegExp(regex.source, regex.flags);
    } else {
      try {
        compiled = new RegExp(regex, "g");
      } catch {
        compiled = new RegExp(regex.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), "g");
      }
    }
    const key = macroLikeKey(regex);
    const existingIdx = customMacroLikes.findIndex((item) => item.key === key);
    const nextEntry: CustomMacroLikeEntry = { key, raw: regex, regex: compiled, replace };
    if (existingIdx >= 0) {
      customMacroLikes[existingIdx] = nextEntry;
    } else {
      customMacroLikes.push(nextEntry);
    }
  };

  const unregisterMacroLike = (regex: RegExp | string) => {
    if (!(regex instanceof RegExp) && typeof regex !== "string") return;
    const key = macroLikeKey(regex);
    for (let i = customMacroLikes.length - 1; i >= 0; i--) {
      if (customMacroLikes[i].raw === regex || customMacroLikes[i].key === key) {
        customMacroLikes.splice(i, 1);
      }
    }
  };

  const substitudeMacros = (text: string) => {
    let out = String(text ?? "");
    const userName = getCurrentPersonaName();
    const charName = String(seed.charData?.name || "");
    if (out.includes("{{")) {
      out = out.replace(/\{\{([\s\S]*?)\}\}/g, (whole, inner: string) => {
        const tok = String(inner || "").trim();
        const low = tok.toLowerCase();
        if (tok.startsWith("//")) return "";
        if (customMacros.has(low)) {
          const entry = customMacros.get(low);
          try {
            const val = typeof entry === "function" ? entry() : entry;
            return formatMacroVarValue(val);
          } catch {
            return "";
          }
        }
        if (low === "user") return userName;
        if (low === "char") return charName;
        if (low === "newline") return "\n";
        if (low === "trim") return "__ELAINA_MACRO_TRIM__";
        if (low === "lastgenerationtype") return String(lastGenerationType || "normal");
        if (low === "lastmessageid") return String(lastMessageId);
        if (low === "lastmessage") {
          return String(chatMessages[chatMessages.length - 1]?.message ?? "");
        }
        if (low === "lastusermessage") {
          for (let i = chatMessages.length - 1; i >= 0; i--) {
            if (chatMessages[i]?.is_user || chatMessages[i]?.role === "user") {
              return String(chatMessages[i].message ?? "");
            }
          }
          return "";
        }
        if (low === "lastcharmessage") {
          for (let i = chatMessages.length - 1; i >= 0; i--) {
            if (chatMessages[i] && !chatMessages[i].is_user && chatMessages[i].role !== "user") {
              return String(chatMessages[i].message ?? "");
            }
          }
          return "";
        }
        if (low.startsWith("getvar::")) {
          const rest = tok.slice("getvar::".length);
          const parts = rest.split("::");
          const key = parts[0].trim();
          const fallback = parts.length > 1 ? parts.slice(1).join("::") : "";
          const found =
            key in localVars
              ? localVars[key]
              : resolveNestedVarPath(statData, key);
          return found !== undefined && found !== null ? formatMacroVarValue(found) : fallback;
        }
        if (low.startsWith("getglobalvar::")) {
          const rest = tok.slice("getglobalvar::".length);
          const parts = rest.split("::");
          const key = parts[0].trim();
          const fallback = parts.length > 1 ? parts.slice(1).join("::") : "";
          const found = key in globalVarsCache ? globalVarsCache[key] : undefined;
          return found !== undefined && found !== null ? formatMacroVarValue(found) : fallback;
        }
        if (
          low.startsWith("get_message_variable::") ||
          low.startsWith("format_message_variable::")
        ) {
          const rest = tok.slice(tok.indexOf("::") + 2).trim();
          const curMsgStat = resolveMessageStatData(currentMessageId);
          const found =
            rest === "stat_data"
              ? curMsgStat
              : resolveNestedVarPath(curMsgStat, rest) ??
                (rest in localVars ? localVars[rest] : undefined);
          return formatMacroVarValue(found);
        }
        if (low.startsWith("random::")) {
          const opts = tok.slice("random::".length).split("::");
          return opts.length > 0 ? opts[Math.floor(Math.random() * opts.length)] : "";
        }
        if (low.startsWith("random:")) {
          const opts = tok
            .slice("random:".length)
            .split(",")
            .map((s) => s.trim());
          return opts.length > 0 ? opts[Math.floor(Math.random() * opts.length)] : "";
        }
        if (low.startsWith("roll::") || low.startsWith("roll:")) {
          const spec = tok.slice(tok.indexOf(":") + (low.startsWith("roll::") ? 2 : 1));
          return rollDiceSpec(spec);
        }
        if (/^roll\s+/i.test(tok)) {
          const spec = tok.replace(/^roll\s+/i, "");
          return rollDiceSpec(spec);
        }
        return whole;
      });
      if (out.includes("__ELAINA_MACRO_TRIM__")) {
        out = out.replace(/[ \t\r\n]*__ELAINA_MACRO_TRIM__[ \t\r\n]*/g, "");
      }
    }
    if (out.includes("<")) {
      out = out.replace(/<user>/gi, userName).replace(/<char>/gi, charName);
    }
    if (customMacroLikes.length > 0) {
      for (const entry of customMacroLikes) {
        try {
          const rx = new RegExp(entry.regex.source, entry.regex.flags);
          if (typeof entry.replace === "function") {
            const replacer = entry.replace;
            out = out.replace(rx, (...args: unknown[]) => {
              try {
                return formatMacroVarValue(replacer(...args));
              } catch {
                return String(args[0] ?? "");
              }
            });
          } else {
            out = out.replace(rx, entry.replace);
          }
        } catch {
          // ignore malformed custom macro regex
        }
      }
    }
    return out;
  };

  const eventClearEvent = (name: string) => {
    listeners.delete(name);
    if (RENDER_EVENT_NAMES.has(String(name || "").toLowerCase())) {
      syncRenderListenerState(false);
    }
  };

  const eventClearAll = () => {
    listeners.clear();
    syncRenderListenerState(false);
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
  let audioSfxList: Array<Record<string, unknown>> = [];
  const scriptButtonsById = new Map<string, Array<Record<string, unknown>>>();
  const scriptInfoById = new Map<string, string>();
  const scriptNamesById = new Map<string, string>();
  const audioPlayers: Record<"bgm" | "ambient", HTMLAudioElement | null> = {
    bgm: null,
    ambient: null,
  };
  const activeSfxPlayers = new Set<HTMLAudioElement>();
  const MAX_CONCURRENT_SFX = 16;
  const audioSettings: Record<
    "bgm" | "ambient" | "sfx",
    { volume: number; muted: boolean; loop: boolean; mode?: string }
  > = {
    bgm: { volume: 0.6, muted: false, loop: true },
    ambient: { volume: 0.6, muted: false, loop: true },
    sfx: { volume: 0.8, muted: false, loop: false },
  };

  const normalizeAudioChannel = (type?: string): "bgm" | "ambient" | "sfx" => {
    const lower = String(type || "bgm").trim().toLowerCase();
    if (lower === "ambient" || lower === "ambience") return "ambient";
    if (lower === "sfx" || lower === "se" || lower === "effect" || lower === "sound") return "sfx";
    return "bgm";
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
    for (const el of Array.from(activeSfxPlayers)) {
      try {
        el.pause();
        el.src = "";
      } catch {
        // ignore
      }
      activeSfxPlayers.delete(el);
    }
  };
  try {
    window.addEventListener("pagehide", cleanupAudioPlayers);
    window.addEventListener("beforeunload", cleanupAudioPlayers);
  } catch {
    // ignore
  }

  const initializeGlobal = (name: string, val: unknown) => {
    const key = String(name || "").trim();
    if (!key) return val;
    (window as unknown as Record<string, unknown>)[key] = val;
    eventEmit(`global_initialized_${key}`, val);
    return val;
  };

  const setVar = (name: string, val: unknown, option?: unknown) => {
    const key = String(name || "").trim();
    if (!key) return val;
    if (key === "stat_data" && val && typeof val === "object") {
      insertOrAssignVariables({ stat_data: deepClone(val) }, option ?? { type: "chat" });
      return val;
    }
    if (key.startsWith("stat_data.") || key.startsWith("stat_data/")) {
      const segs = key
        .replace(/^stat_data[./]/, "")
        .split(/[./]/)
        .filter(Boolean);
      if (segs.length > 0) {
        const delta: Record<string, unknown> = {};
        let cur = delta;
        for (let i = 0; i < segs.length - 1; i++) {
          cur[segs[i]] = {};
          cur = cur[segs[i]] as Record<string, unknown>;
        }
        cur[segs[segs.length - 1]] = deepClone(val);
        insertOrAssignVariables({ stat_data: delta }, option ?? { type: "chat" });
        return val;
      }
    }
    insertOrAssignVariables({ [key]: deepClone(val) }, option ?? { type: "chat" });
    return val;
  };

  const getGlobalVariable = (key: string) => globalVarsCache[String(key ?? "")];
  const setGlobalVariable = (key: string, value: unknown) => {
    const k = String(key ?? "");
    if (!k) return;
    globalVarsCache[k] = deepClone(value);
    inFlightGlobalWrites += 1;
    void rpc
      .request("variables.batch", {
        ops: [{ op: "merge", scope: "global", vars: { [k]: deepClone(value) } }],
      })
      .then((res) => {
        absorbVariablesBatchResult(res);
      })
      .catch(() => {})
      .finally(() => {
        finishGlobalWrite();
      });
  };

  const getAudioSettings = (type?: string) => {
    const channel = normalizeAudioChannel(type);
    return { ...audioSettings[channel] };
  };
  const setAudioSettings = (
    type?: string,
    settings?: Record<string, unknown>,
  ) => {
    const channel = normalizeAudioChannel(type);
    const cfg = audioSettings[channel];
    if (settings && typeof settings === "object") {
      if (typeof settings.volume === "number" && Number.isFinite(settings.volume)) {
        cfg.volume = Math.max(0, Math.min(1, settings.volume));
      }
      if (typeof settings.muted === "boolean") {
        cfg.muted = settings.muted;
      }
      if (typeof settings.loop === "boolean") {
        cfg.loop = settings.loop;
      }
      if (typeof settings.mode === "string") {
        cfg.mode = settings.mode;
        if (settings.mode === "repeat") cfg.loop = true;
      }
    }
    if (channel === "sfx") {
      for (const el of activeSfxPlayers) {
        try {
          el.volume = cfg.volume;
          el.muted = cfg.muted;
        } catch {
          // ignore
        }
      }
    } else {
      const player = audioPlayers[channel];
      if (player) {
        try {
          player.volume = cfg.volume;
          player.muted = cfg.muted;
          player.loop = cfg.loop;
        } catch {
          // ignore audio property assignment errors
        }
      }
    }
    return { ...cfg };
  };

  const getAudioList = (type?: string) => {
    const channel = normalizeAudioChannel(type);
    if (channel === "ambient") return deepClone(audioAmbientList);
    if (channel === "sfx") return deepClone(audioSfxList);
    return deepClone(audioBgmList);
  };
  const playAudio = async (type?: string, audio?: unknown): Promise<boolean> => {
    const channel = normalizeAudioChannel(type);
    const cfg = audioSettings[channel];
    let rawUrl = "";
    let loop = cfg.loop;
    let volume = cfg.volume;
    if (typeof audio === "string") {
      rawUrl = audio.trim();
    } else if (audio && typeof audio === "object") {
      const obj = audio as Record<string, unknown>;
      rawUrl = String(obj.url ?? obj.src ?? "").trim();
      if (typeof obj.loop === "boolean") {
        loop = obj.loop;
        if (channel !== "sfx") cfg.loop = loop;
      }
      if (typeof obj.volume === "number" && Number.isFinite(obj.volume)) {
        volume = Math.max(0, Math.min(1, obj.volume));
        if (channel !== "sfx") cfg.volume = volume;
      }
    } else {
      const list =
        channel === "ambient"
          ? audioAmbientList
          : channel === "sfx"
            ? audioSfxList
            : audioBgmList;
      const first = list[0];
      if (first && typeof first === "object") {
        rawUrl = String((first as Record<string, unknown>).url ?? "").trim();
      }
    }
    if (!rawUrl) {
      if (channel !== "sfx") {
        const existing = audioPlayers[channel];
        if (existing) {
          try {
            await existing.play();
            return true;
          } catch {
            return false;
          }
        }
      }
      return false;
    }
    const resolveUrl = (
      window as unknown as { __elainaResolveSandboxUrl?: (u: string) => string }
    ).__elainaResolveSandboxUrl;
    const resolvedUrl =
      typeof resolveUrl === "function" && !/^(?:data|blob):/i.test(rawUrl)
        ? resolveUrl(rawUrl)
        : rawUrl;
    if (channel === "sfx") {
      try {
        // Overlapping one-shot SFX player that never interrupts bgm/ambient.
        if (activeSfxPlayers.size >= MAX_CONCURRENT_SFX) {
          const oldest = activeSfxPlayers.values().next().value;
          if (oldest) {
            try {
              oldest.pause();
              oldest.src = "";
            } catch {
              // ignore
            }
            activeSfxPlayers.delete(oldest);
          }
        }
        const sfxEl = new Audio(resolvedUrl);
        sfxEl.loop = loop;
        sfxEl.volume = volume;
        sfxEl.muted = cfg.muted;
        const release = () => {
          activeSfxPlayers.delete(sfxEl);
        };
        sfxEl.addEventListener("ended", release, { once: true });
        sfxEl.addEventListener("error", release, { once: true });
        activeSfxPlayers.add(sfxEl);
        try {
          await sfxEl.play();
          return true;
        } catch (playErr) {
          activeSfxPlayers.delete(sfxEl);
          try {
            sfxEl.pause();
            sfxEl.src = "";
          } catch {
            // ignore
          }
          throw playErr;
        }
      } catch (err) {
        diagnostics.reportError("playAudio(sfx)", err);
        return false;
      }
    }
    let normalizedTargetHref = resolvedUrl;
    try {
      normalizedTargetHref = new URL(resolvedUrl, window.location.href).href;
    } catch {
      // keep resolvedUrl fallback
    }
    try {
      let player = audioPlayers[channel];
      if (!player) {
        player = new Audio();
        audioPlayers[channel] = player;
      }
      if (player.src !== normalizedTargetHref) {
        player.src = resolvedUrl;
      }
      player.loop = loop;
      player.volume = volume;
      player.muted = cfg.muted;
      await player.play();
      return true;
    } catch (err) {
      diagnostics.reportError(`playAudio(${channel})`, err);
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
      for (const el of activeSfxPlayers) {
        try {
          el.pause();
          paused = true;
        } catch {
          // ignore
        }
      }
      return paused;
    }
    const channel = normalizeAudioChannel(type);
    if (channel === "sfx") {
      let paused = false;
      for (const el of activeSfxPlayers) {
        try {
          el.pause();
          paused = true;
        } catch {
          // ignore
        }
      }
      return paused;
    }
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
    const channels: Array<"bgm" | "ambient" | "sfx"> = !type
      ? ["bgm", "ambient", "sfx"]
      : [normalizeAudioChannel(type)];
    let stopped = false;
    for (const ch of channels) {
      if (ch === "sfx") {
        for (const el of Array.from(activeSfxPlayers)) {
          try {
            el.pause();
            el.currentTime = 0;
            el.src = "";
            stopped = true;
          } catch {
            // ignore
          }
          activeSfxPlayers.delete(el);
        }
        continue;
      }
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
    const channel = normalizeAudioChannel(type);
    if (channel === "ambient") audioAmbientList = [...audioAmbientList, ...deepClone(list)];
    else if (channel === "sfx") audioSfxList = [...audioSfxList, ...deepClone(list)];
    else audioBgmList = [...audioBgmList, ...deepClone(list)];
  };
  const replaceAudioList = (type: string, list: Array<Record<string, unknown>>) => {
    const next = Array.isArray(list) ? deepClone(list) : [];
    const channel = normalizeAudioChannel(type);
    if (channel === "ambient") audioAmbientList = next;
    else if (channel === "sfx") audioSfxList = next;
    else audioBgmList = next;
  };
  const audioManagerApi = {
    play: playAudio,
    playAudio,
    playSfx: (audio: unknown) => playAudio("sfx", audio),
    pause: pauseAudio,
    pauseAudio,
    stop: stopAudio,
    stopAudio,
    getAudioList,
    insertAudioList,
    replaceAudioList,
    getAudioSettings,
    setAudioSettings,
  };

  const getPresetNames = () =>
    Array.isArray(seed.presetNames) ? deepClone(seed.presetNames) : [];
  const getLoadedPresetName = () => String(seed.activePreset?.name ?? "");
  const getTavernVersion = () => "1.13.0";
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
  const setPreset = replacePreset;
  const loadPreset = async (name: string): Promise<boolean> => {
    const cleanName = String(name ?? "").trim();
    if (!cleanName) return false;
    try {
      const res = (await rpc.request("preset.load", { name: cleanName })) as {
        ok?: boolean;
        loadedName?: string;
      } | null;
      if (res?.ok) {
        const loaded = typeof res.loadedName === "string" && res.loadedName.trim()
          ? res.loadedName.trim()
          : cleanName;
        if (seed.activePreset) {
          seed.activePreset = { ...seed.activePreset, name: loaded };
        }
        eventEmit("oai_preset_changed_after", { name: loaded });
        return true;
      }
      return false;
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      diagnostics.recordScriptError(`loadPreset: ${msg}`);
      return false;
    }
  };

  const getScriptId = () => getIframeName();
  const getScriptName = () => String(seed.charData?.name || getIframeName());
  const getScriptInfoFor = (sid: string): string => scriptInfoById.get(sid) ?? "";
  const seedScriptInfoFor = (sid: string, info: unknown) => {
    if (!sid || scriptInfoById.has(sid) || typeof info !== "string") return;
    scriptInfoById.set(sid, info);
  };
  const replaceScriptInfoFor = (sid: string, info: unknown): void => {
    if (!sid) return;
    scriptInfoById.set(sid, typeof info === "string" ? info : String(info ?? ""));
  };
  const getScriptInfo = (scriptId?: string): string => {
    const targetSid =
      typeof scriptId === "string" && scriptId.trim() ? scriptId.trim() : getScriptId();
    return getScriptInfoFor(targetSid);
  };
  const replaceScriptInfo = (...args: unknown[]): void => {
    if (args.length >= 2 && typeof args[0] === "string" && args[0].trim()) {
      replaceScriptInfoFor(args[0].trim(), args[1]);
      return;
    }
    replaceScriptInfoFor(getScriptId(), args[0]);
  };
  const resolveScriptTarget = (
    defaultSid: string,
    defaultName: string,
    args: unknown[],
  ): { targetSid: string; targetName: string; payload: unknown } => {
    if (args.length >= 2 && typeof args[0] === "string" && args[0].trim()) {
      const explicitSid = args[0].trim();
      const resolvedName =
        explicitSid === defaultSid
          ? defaultName
          : (scriptNamesById.get(explicitSid) ?? explicitSid);
      return { targetSid: explicitSid, targetName: resolvedName, payload: args[1] };
    }
    return { targetSid: defaultSid, targetName: defaultName, payload: args[0] };
  };
  const getScriptButtonsFor = (sid: string) => deepClone(scriptButtonsById.get(sid) ?? []);
  const seedScriptButtonsFor = (
    sid: string,
    buttons: Array<Record<string, unknown>>,
  ) => {
    if (!sid || scriptButtonsById.has(sid) || !Array.isArray(buttons)) return;
    scriptButtonsById.set(sid, deepClone(buttons));
  };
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
  const appendInexistentScriptButtonsFor = (
    sid: string,
    sname: string,
    additions: Array<Record<string, unknown>>,
  ) => {
    if (!Array.isArray(additions) || additions.length === 0) return;
    const existing = getScriptButtonsFor(sid);
    const seen = new Set(
      existing
        .map((b) => String(b?.name ?? "").trim())
        .filter((n) => n.length > 0),
    );
    let changed = false;
    for (const item of additions) {
      const name = String(item?.name ?? "").trim();
      if (!name || seen.has(name)) continue;
      seen.add(name);
      existing.push(deepClone(item));
      changed = true;
    }
    if (changed || existing.length > 0) {
      replaceScriptButtonsFor(sid, sname, existing);
    }
  };
  const getScriptButtons = (scriptId?: string) => {
    const targetSid =
      typeof scriptId === "string" && scriptId.trim() ? scriptId.trim() : getScriptId();
    return getScriptButtonsFor(targetSid);
  };
  const replaceScriptButtons = (...args: unknown[]) => {
    const { targetSid, targetName, payload } = resolveScriptTarget(
      getScriptId(),
      getScriptName(),
      args,
    );
    replaceScriptButtonsFor(
      targetSid,
      targetName,
      Array.isArray(payload) ? (payload as Array<Record<string, unknown>>) : [],
    );
  };
  const appendInexistentScriptButtons = (...args: unknown[]) => {
    const { targetSid, targetName, payload } = resolveScriptTarget(
      getScriptId(),
      getScriptName(),
      args,
    );
    appendInexistentScriptButtonsFor(
      targetSid,
      targetName,
      Array.isArray(payload) ? (payload as Array<Record<string, unknown>>) : [],
    );
  };
  const updateScriptButtonsWithFor = (
    sid: string,
    sname: string,
    updater: (
      buttons: Array<Record<string, unknown>>,
    ) =>
      | Array<Record<string, unknown>>
      | void
      | Promise<Array<Record<string, unknown>> | void>,
  ) => {
    const current = getScriptButtonsFor(sid);
    if (typeof updater !== "function") return current;
    const result = updater(current);
    if (result && typeof (result as Promise<unknown>).then === "function") {
      return (result as Promise<Array<Record<string, unknown>> | void>).then((resolved) => {
        const next = Array.isArray(resolved) ? resolved : current;
        replaceScriptButtonsFor(sid, sname, next);
        return next;
      });
    }
    const next = Array.isArray(result) ? result : current;
    replaceScriptButtonsFor(sid, sname, next);
    return next;
  };
  const updateScriptButtonsWith = (...args: unknown[]) => {
    const { targetSid, targetName, payload } = resolveScriptTarget(
      getScriptId(),
      getScriptName(),
      args,
    );
    return updateScriptButtonsWithFor(
      targetSid,
      targetName,
      payload as (
        buttons: Array<Record<string, unknown>>,
      ) =>
        | Array<Record<string, unknown>>
        | void
        | Promise<Array<Record<string, unknown>> | void>,
    );
  };
  const getButtonEvent = (name: string) => `button_clicked_${String(name || "")}`;
  const eventOnButton = (name: string, fn: EventCallback) => eventOn(getButtonEvent(name), fn);
  const getTavernHelperVersion = () => "3.6.0";
  const getOrCreateChatWorldbook = async (name?: string) => {
    const existing = getChatWorldbookName();
    if (!name && existing) return existing;
    const target =
      (typeof name === "string" && name.trim()) ||
      existing ||
      String(seed.charData?.name || "default");
    if (!getWorldbookNames().some((n) => normalizeWbName(n) === normalizeWbName(target))) {
      await createWorldbook(target);
    }
    if (!existing || (name && normalizeWbName(existing) !== normalizeWbName(target))) {
      await rebindChatWorldbook("current", target);
    }
    return target;
  };

  // Guard opaque-origin sandboxes where `window.localStorage` throws SecurityError
  // before hydrating card-scoped extension settings / metadata.
  const fallbackMemStorage = new Map<string, string>();
  const ensureSafeLocalStorage = (): Storage | null => {
    try {
      void window.localStorage.length;
      return window.localStorage;
    } catch {
      const fallbackStorage: Storage = {
        get length() {
          return fallbackMemStorage.size;
        },
        clear: () => fallbackMemStorage.clear(),
        getItem: (k: string) =>
          fallbackMemStorage.has(String(k)) ? fallbackMemStorage.get(String(k))! : null,
        key: (i: number) => Array.from(fallbackMemStorage.keys())[i] ?? null,
        removeItem: (k: string) => {
          fallbackMemStorage.delete(String(k));
        },
        setItem: (k: string, v: string) => {
          fallbackMemStorage.set(String(k), String(v));
        },
      };
      try {
        Object.defineProperty(window, "localStorage", {
          value: fallbackStorage,
          configurable: true,
        });
      } catch {
        // ignore if non-configurable
      }
      return fallbackStorage;
    }
  };
  const safeLocalStorage = ensureSafeLocalStorage();

  const getCardStorageScope = (): string => {
    const cardName = String(seed.charData?.name || "").trim();
    if (cardName) return cardName;
    const sid = String(seed.sessionId || "").trim();
    return sid || "default";
  };
  const getExtSettingsStorageKey = () => `elaina_st_ext_settings::${getCardStorageScope()}`;
  const getChatMetadataStorageKey = () => `elaina_st_chat_meta::${getCardStorageScope()}`;

  const readJsonFromStorage = (key: string): Record<string, unknown> => {
    if (!safeLocalStorage) return {};
    try {
      const raw = safeLocalStorage.getItem(key);
      if (!raw) return {};
      const parsed = JSON.parse(raw);
      return parsed && typeof parsed === "object" && !Array.isArray(parsed)
        ? (parsed as Record<string, unknown>)
        : {};
    } catch {
      return {};
    }
  };

  const writeJsonToStorage = (key: string, value: Record<string, unknown>): boolean => {
    if (!safeLocalStorage) return false;
    try {
      safeLocalStorage.setItem(key, JSON.stringify(value));
      return true;
    } catch {
      return false;
    }
  };

  const extensionSettingsCache: Record<string, unknown> = readJsonFromStorage(
    getExtSettingsStorageKey(),
  );
  const chatMetadataStore: Record<string, unknown> = readJsonFromStorage(
    getChatMetadataStorageKey(),
  );

  const ensureDefaultExtensionSettings = () => {
    if (!Array.isArray(extensionSettingsCache.character_allowed_regex)) {
      extensionSettingsCache.character_allowed_regex = [];
    }
    const activeModel = String(seed.activePreset?.name || "default");
    const defaultProfile = {
      id: "elaina_active",
      name: "Elaina Active Model",
      api: "custom",
      model: activeModel,
    };
    const cm = extensionSettingsCache.connectionManager;
    if (!cm || typeof cm !== "object" || Array.isArray(cm)) {
      extensionSettingsCache.connectionManager = { profiles: [defaultProfile] };
      return;
    }
    const cmObj = cm as { profiles?: Array<Record<string, unknown>> };
    if (!Array.isArray(cmObj.profiles) || cmObj.profiles.length === 0) {
      cmObj.profiles = [defaultProfile];
    } else {
      const activeIdx = cmObj.profiles.findIndex((p) => p && p.id === "elaina_active");
      if (activeIdx >= 0) {
        cmObj.profiles[activeIdx] = {
          ...cmObj.profiles[activeIdx],
          model: activeModel,
        };
      }
    }
  };
  ensureDefaultExtensionSettings();

  const powerUserSettings: Record<string, unknown> = {
    reasoning: {
      auto_parse: true,
      auto_expand: false,
      show_hidden: false,
      add_to_prompts: false,
      prefix: "<think>",
      suffix: "</think>",
      separator: "\n",
      name: "default",
    },
    persona_description: "",
    user_prompt_bias: "",
    auto_swipe: false,
    auto_continue: { enabled: false },
    prefer_markdown: true,
    markdown_escape_strings: "",
    waifuMode: false,
    movingUI: false,
    ...(extensionSettingsCache.__elaina_power_user &&
    typeof extensionSettingsCache.__elaina_power_user === "object" &&
    !Array.isArray(extensionSettingsCache.__elaina_power_user)
      ? deepClone(extensionSettingsCache.__elaina_power_user as Record<string, unknown>)
      : {}),
  };

  const persistExtensionSettings = (): boolean => {
    ensureDefaultExtensionSettings();
    try {
      const payload: Record<string, unknown> = {
        ...extensionSettingsCache,
        __elaina_power_user: powerUserSettings,
      };
      return writeJsonToStorage(getExtSettingsStorageKey(), payload);
    } catch {
      return false;
    }
  };

  const persistChatMetadata = (): boolean => {
    try {
      const snapshot: Record<string, unknown> = {};
      for (const [k, v] of Object.entries(chatMetadataStore)) {
        if (k === "variables") continue;
        snapshot[k] = v;
      }
      const okMeta = writeJsonToStorage(getChatMetadataStorageKey(), snapshot);
      const okExt = persistExtensionSettings();
      return okMeta || okExt;
    } catch {
      return false;
    }
  };

  const saveSettingsDebounced = () => {
    persistExtensionSettings();
  };
  const saveSettings = async () => persistExtensionSettings();
  const saveMetadata = async () => persistChatMetadata();
  const saveMetadataDebounced = () => {
    persistChatMetadata();
  };
  const getModelList = async (): Promise<string[]> => {
    const active = String(seed.activePreset?.name ?? "").trim();
    return active ? [active] : ["default"];
  };
  const lorebookSettingsState: Record<string, unknown> = {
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
  };
  const getLorebookSettings = () => deepClone(lorebookSettingsState);
  const setLorebookSettings = async (patch?: Record<string, unknown>) => {
    if (patch && typeof patch === "object") {
      deepMerge(lorebookSettingsState, deepClone(patch));
    }
    return deepClone(lorebookSettingsState);
  };

  // Session-scoped ephemeral prompt injection store (`injectPrompts` / `uninjectPrompts`)
  type InjectedPromptRecord = {
    id: string;
    content: string;
    position: string;
    depth: number;
    role: string;
    should_scan?: boolean;
    once?: boolean;
    ephemeral?: boolean;
    order?: number;
    [key: string]: unknown;
  };
  const injectedPromptsMap = new Map<string, InjectedPromptRecord>();
  let injectSeq = 0;

  const getInjectedPrompts = (): InjectedPromptRecord[] =>
    Array.from(injectedPromptsMap.values()).map((entry) => deepClone(entry));

  const syncInjectedPromptsState = (
    action: "inject" | "uninject",
    extra?: Record<string, unknown>,
  ) => {
    const snapshot = getInjectedPrompts();
    const injections = snapshot.map((entry) => ({
      id: entry.id,
      content: entry.content,
      position: entry.position,
      depth: entry.depth,
      role: entry.role,
      ...(typeof entry.should_scan === "boolean" ? { should_scan: entry.should_scan } : {}),
      ...(entry.once || entry.ephemeral ? { ephemeral: true } : {}),
    }));
    try {
      (window as unknown as Record<string, unknown>).__elainaInjectedPrompts = snapshot;
    } catch {
      // ignore
    }
    try {
      rpc.post({
        type: "elaina_prompt_injections_updated",
        sessionId: seed.sessionId ?? null,
        widgetId: rpc.instanceId,
        injections,
      });
      rpc.post({
        type: "elaina_sandbox_custom_event",
        eventName: "elaina_prompt_injections_updated",
        payload: {
          action,
          sessionId: seed.sessionId ?? null,
          widgetId: rpc.instanceId,
          injections,
          prompts: snapshot,
          ...(extra ?? {}),
        },
      });
    } catch {
      // ignore transport errors
    }
    emitFromHost("prompt_injections_updated", { action, prompts: snapshot, injections, ...(extra ?? {}) });
  };

  const injectPrompts = (
    prompts: unknown,
    options?: Record<string, unknown> | null,
  ): InjectedPromptRecord[] => {
    try {
      const items = Array.isArray(prompts) ? prompts : prompts ? [prompts] : [];
      const opt = options && typeof options === "object" ? options : null;
      const added: InjectedPromptRecord[] = [];
      for (const rawItem of items) {
        if (rawItem === null || rawItem === undefined) continue;
        if (typeof rawItem === "string") {
          const id = rawItem.trim();
          if (!id) continue;
          const existing = injectedPromptsMap.get(id);
          if (existing) {
            added.push(deepClone(existing));
          }
          continue;
        }
        if (typeof rawItem !== "object") continue;
        const item = rawItem as Record<string, unknown>;
        const id =
          typeof item.id === "string" && item.id.trim()
            ? item.id.trim()
            : `elaina_inj_${++injectSeq}`;
        const depthNum = Number(item.depth ?? opt?.depth ?? 0);
        const isEphemeral = Boolean(
          item.once ?? item.ephemeral ?? opt?.once ?? opt?.ephemeral ?? false,
        );
        const record: InjectedPromptRecord = {
          ...deepClone(item),
          id,
          content: String(item.content ?? ""),
          position: String(item.position ?? opt?.position ?? "in_chat"),
          depth: Number.isFinite(depthNum) ? Math.max(0, Math.floor(depthNum)) : 0,
          role: String(item.role ?? opt?.role ?? "system"),
          ...(typeof item.should_scan === "boolean"
            ? { should_scan: item.should_scan }
            : typeof opt?.should_scan === "boolean"
              ? { should_scan: opt.should_scan }
              : {}),
          once: isEphemeral,
          ephemeral: isEphemeral,
        };
        injectedPromptsMap.set(id, record);
        added.push(deepClone(record));
      }
      syncInjectedPromptsState("inject", {
        options: opt ? deepClone(opt) : null,
      });
      return added;
    } catch (err) {
      diagnostics.reportError("injectPrompts", err);
      return [];
    }
  };

  const uninjectPrompts = (ids?: unknown): string[] => {
    try {
      const removed: string[] = [];
      if (ids === undefined || ids === null) {
        for (const key of injectedPromptsMap.keys()) removed.push(key);
        injectedPromptsMap.clear();
      } else {
        const list = Array.isArray(ids) ? ids : [ids];
        for (const item of list) {
          const id =
            typeof item === "string"
              ? item.trim()
              : item && typeof item === "object" && typeof (item as { id?: unknown }).id === "string"
                ? String((item as { id: string }).id).trim()
                : "";
          if (!id) continue;
          if (injectedPromptsMap.delete(id)) {
            removed.push(id);
          }
        }
      }
      syncInjectedPromptsState("uninject", { ids: removed });
      return removed;
    } catch (err) {
      diagnostics.reportError("uninjectPrompts", err);
      return [];
    }
  };

  // SlashCommandParser & registerSlashCommand compatibility shims
  const registeredSlashCommands: Record<string, Record<string, unknown>> = {};
  const SlashCommandParser = {
    commands: registeredSlashCommands,
    addCommandObject(cmd: Record<string, unknown> | null | undefined) {
      if (!cmd || typeof cmd !== "object") return cmd;
      const name = String(cmd.name ?? "").trim();
      if (name) {
        registeredSlashCommands[name] = cmd;
      }
      if (Array.isArray(cmd.aliases)) {
        for (const alias of cmd.aliases) {
          const a = String(alias ?? "").trim();
          if (a) registeredSlashCommands[a] = cmd;
        }
      }
      return cmd;
    },
  };
  const registerSlashCommand = (
    name: string,
    callback: unknown,
    aliases?: string[],
    helpString?: string,
    ...rest: unknown[]
  ) => {
    const cleanName = String(name ?? "").trim();
    if (!cleanName) return null;
    const cmdObj: Record<string, unknown> = {
      name: cleanName,
      callback: typeof callback === "function" ? callback : () => "",
      aliases: Array.isArray(aliases) ? [...aliases] : [],
      helpString: String(helpString ?? ""),
      ...(rest.length > 0 ? { returns: rest[0] } : {}),
    };
    return SlashCommandParser.addCommandObject(cmdObj);
  };

  // QuickReply compatibility shim (hydrated from `seed.quickReplySets` + local registrations)
  const quickReplyEntries = new Map<
    string,
    { label: string; message: string; title?: string; preventAutoExecute?: boolean }
  >();
  const quickReplyHelper = {
    isAvailable: true,
    list: (setName?: string) => {
      const out: Array<{
        label: string;
        message: string;
        title?: string;
        preventAutoExecute?: boolean;
        set?: string;
      }> = [];
      const seen = new Set<string>();
      const targetSet = typeof setName === "string" ? setName.trim().toLowerCase() : "";
      if (Array.isArray(seed.quickReplySets)) {
        for (const qrSet of seed.quickReplySets) {
          if (targetSet && String(qrSet?.name ?? "").trim().toLowerCase() !== targetSet) continue;
          for (const entry of qrSet?.entries ?? []) {
            const lbl = String(entry?.label ?? "").trim();
            if (!lbl) continue;
            const key = `${qrSet.name}::${lbl}`;
            if (seen.has(key)) continue;
            seen.add(key);
            out.push({
              label: lbl,
              message: String(entry?.message ?? lbl),
              ...(entry?.title ? { title: String(entry.title) } : {}),
              ...(entry?.preventAutoExecute ? { preventAutoExecute: true } : {}),
              set: qrSet.name,
            });
          }
        }
      }
      if (!targetSet || targetSet === "default") {
        for (const item of quickReplyEntries.values()) {
          if (!seen.has(`default::${item.label}`)) {
            seen.add(`default::${item.label}`);
            out.push({ ...item, set: "default" });
          }
        }
        for (const btns of scriptButtonsById.values()) {
          for (const b of btns) {
            const lbl = String(b?.name ?? "").trim();
            if (lbl && !quickReplyEntries.has(lbl) && !seen.has(`default::${lbl}`)) {
              seen.add(`default::${lbl}`);
              out.push({ label: lbl, message: lbl, set: "default" });
            }
          }
        }
      }
      return out;
    },
    getQuickReplySets: () => {
      if (Array.isArray(seed.quickReplySets) && seed.quickReplySets.length > 0) {
        return seed.quickReplySets
          .map((s) => String(s?.name ?? "").trim())
          .filter((n) => n.length > 0);
      }
      return ["default"];
    },
    createQuickReply: (label: string, message?: string) => {
      const cleanLabel = String(label ?? "").trim();
      if (!cleanLabel) return false;
      quickReplyEntries.set(cleanLabel, {
        label: cleanLabel,
        message: String(message ?? cleanLabel),
      });
      return true;
    },
    deleteQuickReply: (label: string) => quickReplyEntries.delete(String(label ?? "").trim()),
    execute: async (labelOrText: string, setName?: string) => {
      const raw = String(labelOrText ?? "").trim();
      if (!raw) return "";
      const targetSet = typeof setName === "string" ? setName.trim().toLowerCase() : "";
      let matchedEntry:
        | { label: string; message: string; preventAutoExecute?: boolean }
        | undefined;
      if (Array.isArray(seed.quickReplySets)) {
        for (const qrSet of seed.quickReplySets) {
          if (targetSet && String(qrSet?.name ?? "").trim().toLowerCase() !== targetSet) continue;
          const hit = (qrSet?.entries ?? []).find(
            (e) => String(e?.label ?? "").trim() === raw,
          );
          if (hit) {
            matchedEntry = hit;
            break;
          }
        }
      }
      if (!matchedEntry) {
        matchedEntry = quickReplyEntries.get(raw);
      }
      const targetText = matchedEntry ? matchedEntry.message : raw;
      if (matchedEntry?.preventAutoExecute) {
        return triggerSlash(`/setinput ${targetText}`);
      }
      // If a matching script button listener exists, dispatch the button event first.
      const btnEvent = getButtonEvent(raw);
      if ((listeners.get(btnEvent)?.length ?? 0) > 0 || (listeners.get(raw)?.length ?? 0) > 0) {
        eventEmit(btnEvent, { button: raw });
        eventEmit(raw, { button: raw });
        return targetText;
      }
      if (targetText.startsWith("/")) {
        return triggerSlash(targetText);
      }
      return triggerSlash(`/send ${targetText}`);
    },
    executeQuickReply: async (setOrText: string, label?: string) =>
      label !== undefined
        ? quickReplyHelper.execute(label, setOrText)
        : quickReplyHelper.execute(setOrText),
    run: async (labelOrText: string, setName?: string) =>
      quickReplyHelper.execute(labelOrText, setName),
  };

  // Lightweight `window.stMemoryEnhancement` read/export shim backed by `seed.memoryTables`
  type MemoryTableSheet = {
    id: string;
    name: string;
    columns: string[];
    rows: string[][];
    note?: string;
  };
  const getNormalizedMemorySheets = (): MemoryTableSheet[] => {
    const raw = seed.memoryTables;
    const list = Array.isArray(raw)
      ? raw
      : raw && typeof raw === "object" && Array.isArray((raw as { tables?: unknown }).tables)
        ? ((raw as { tables: unknown[] }).tables)
        : raw && typeof raw === "object" && Array.isArray((raw as { sheets?: unknown }).sheets)
          ? ((raw as { sheets: unknown[] }).sheets)
          : [];
    return list
      .filter((item): item is Record<string, unknown> => Boolean(item && typeof item === "object"))
      .map((item, idx) => ({
        id: String(item.id ?? item.uid ?? `sheet_${idx}`),
        name: String(item.name ?? item.title ?? `Table ${idx + 1}`),
        columns: Array.isArray(item.columns) ? item.columns.map(String) : [],
        rows: Array.isArray(item.rows)
          ? item.rows.map((r) => (Array.isArray(r) ? r.map((c) => String(c ?? "")) : []))
          : [],
        ...(typeof item.note === "string" && item.note ? { note: item.note } : {}),
      }));
  };
  const formatMemorySheetsAsMarkdown = (sheets: MemoryTableSheet[]): string => {
    const blocks: string[] = [];
    for (const sheet of sheets) {
      if (sheet.columns.length === 0) continue;
      const header = `| ${sheet.columns.join(" | ")} |`;
      const sep = `| ${sheet.columns.map(() => "---").join(" | ")} |`;
      const body = sheet.rows.map((row) => {
        const padded = sheet.columns.map((_, i) => String(row[i] ?? "").replace(/\|/g, "\\|"));
        return `| ${padded.join(" | ")} |`;
      });
      blocks.push(`### ${sheet.name}\n${header}\n${sep}${body.length > 0 ? `\n${body.join("\n")}` : ""}`);
    }
    return blocks.join("\n\n");
  };
  const stMemoryEnhancementShim = {
    isAvailable: () => true,
    getTables: () => deepClone(getNormalizedMemorySheets()),
    getSheets: () => deepClone(getNormalizedMemorySheets()),
    getTable: (nameOrIndex: string | number) => {
      const sheets = getNormalizedMemorySheets();
      if (typeof nameOrIndex === "number") {
        const hit = sheets[nameOrIndex];
        return hit ? deepClone(hit) : null;
      }
      const key = String(nameOrIndex ?? "").trim().toLowerCase();
      const hit = sheets.find(
        (s) => s.id.toLowerCase() === key || s.name.trim().toLowerCase() === key,
      );
      return hit ? deepClone(hit) : null;
    },
    exportToText: () => formatMemorySheetsAsMarkdown(getNormalizedMemorySheets()),
    getMarkdown: () => formatMemorySheetsAsMarkdown(getNormalizedMemorySheets()),
    formatTables: () => formatMemorySheetsAsMarkdown(getNormalizedMemorySheets()),
    exportToJson: () => JSON.stringify({ sheets: getNormalizedMemorySheets() }, null, 2),
    exportJson: () => JSON.stringify({ sheets: getNormalizedMemorySheets() }, null, 2),
  };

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

  const normalizeRegexPlacement = (raw: unknown): string => {
    if (typeof raw === "number") {
      if (raw === 1) return "user_input";
      if (raw === 2) return "ai_output";
      if (raw === 3) return "slash_command";
      if (raw === 5) return "world_info";
      if (raw === 6) return "reasoning";
      return String(raw);
    }
    const s = String(raw ?? "").trim().toLowerCase();
    if (s === "1" || s === "user" || s === "user_input") return "user_input";
    if (s === "2" || s === "ai" || s === "ai_output" || s === "assistant") return "ai_output";
    if (s === "3" || s === "slash" || s === "slash_command") return "slash_command";
    if (s === "5" || s === "world_info" || s === "worldinfo") return "world_info";
    if (s === "6" || s === "reasoning" || s === "thinking") return "reasoning";
    return s;
  };

  const escapeRegexPatternChars = (val: string) =>
    val.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

  const formatAsTavernRegexedString = (
    text: string,
    placement?: number | string,
    options?: {
      depth?: number;
      is_prompt?: boolean;
      is_markdown?: boolean;
      is_edit?: boolean;
    },
  ): string => {
    let working = String(text ?? "");
    const list = Array.isArray(seed.tavernRegexes) ? seed.tavernRegexes : [];
    const targetPlacement = placement !== undefined ? normalizeRegexPlacement(placement) : "";
    const depth =
      typeof options?.depth === "number" && Number.isFinite(options.depth)
        ? Math.max(0, Math.floor(options.depth))
        : undefined;
    const userName = getCurrentPersonaName();
    const charName = String(seed.charData?.name || "");

    for (const script of list) {
      if (!script || script.enabled === false || script.disabled === true) continue;
      const rawFind = String(script.find_regex ?? "").trim();
      if (!rawFind) continue;

      if (options?.is_prompt === true && script.markdown_only && !script.prompt_only) continue;
      if (options?.is_markdown === true && script.prompt_only && !script.markdown_only) continue;

      if (targetPlacement && Array.isArray(script.placement) && script.placement.length > 0) {
        const normalizedPlacements = script.placement.map(normalizeRegexPlacement);
        if (!normalizedPlacements.includes(targetPlacement)) continue;
      }
      if (depth !== undefined) {
        if (typeof script.min_depth === "number" && depth < script.min_depth) continue;
        if (typeof script.max_depth === "number" && depth > script.max_depth) continue;
      }

      const subMode = Number(script.substitute_regex ?? 0);
      const applyFindSub = (pat: string) => {
        if (subMode !== 1 && subMode !== 2) return pat;
        const fmt = (v: string) => (subMode === 2 ? escapeRegexPatternChars(v) : v);
        return pat
          .replace(/\{\{char\}\}|<char>/gi, () => fmt(charName))
          .replace(/\{\{user\}\}|<user>/gi, () => fmt(userName));
      };

      let compiled: RegExp | null = null;
      try {
        if (rawFind.startsWith("/")) {
          const lastSlash = rawFind.lastIndexOf("/");
          if (lastSlash > 0) {
            const pat = applyFindSub(rawFind.slice(1, lastSlash));
            const flags = rawFind.slice(lastSlash + 1).replace(/[^gimsuyd]/g, "");
            compiled = new RegExp(pat, flags || "g");
          }
        }
        if (!compiled) {
          compiled = new RegExp(applyFindSub(rawFind), "g");
        }
      } catch {
        continue;
      }

      const trims = Array.isArray(script.trim_strings)
        ? script.trim_strings.filter((t): t is string => typeof t === "string" && t.length > 0)
        : [];
      const trimVal = (s: string) => {
        let out = s;
        for (const tok of trims) out = out.split(tok).join("");
        return out;
      };
      const rawReplace = String(script.replace_string ?? "");
      try {
        working = working.replace(compiled, (...args: unknown[]) => {
          const fullMatch = trimVal(String(args[0] ?? ""));
          const lastArg = args[args.length - 1];
          const hasGroups = Boolean(lastArg && typeof lastArg === "object");
          const groupsObj = hasGroups ? (lastArg as Record<string, unknown>) : null;
          const offsetIdx = hasGroups ? args.length - 3 : args.length - 2;
          const captures = args.slice(1, Math.max(1, offsetIdx));

          const MATCH_SENTINEL = "\u0000ELAINA_RX_MATCH\u0000";
          const withMacros = rawReplace
            .replace(/\{\{match\}\}/gi, MATCH_SENTINEL)
            .replace(/\{\{char\}\}|<char>/gi, () => charName.replace(/\$/g, "$$$$"))
            .replace(/\{\{user\}\}|<user>/gi, () => userName.replace(/\$/g, "$$$$"));

          const expanded = withMacros.replace(
            /\$(\$|&|<([^>]+)>|(\d{1,2}))/g,
            (tok, code: string, named?: string, digits?: string) => {
              if (code === "$") return "$";
              if (code === "&") return fullMatch;
              if (named !== undefined) {
                if (groupsObj && Object.prototype.hasOwnProperty.call(groupsObj, named)) {
                  const val = groupsObj[named];
                  return val !== undefined && val !== null ? trimVal(String(val)) : "";
                }
                return "";
              }
              if (digits !== undefined) {
                const n = Number(digits);
                if (n >= 1 && n <= captures.length) {
                  const cap = captures[n - 1];
                  return cap !== undefined && cap !== null ? trimVal(String(cap)) : "";
                }
                if (digits.length === 2) {
                  const first = Number(digits[0]);
                  if (first >= 1 && first <= captures.length) {
                    const cap = captures[first - 1];
                    return `${cap !== undefined && cap !== null ? trimVal(String(cap)) : ""}${digits[1]}`;
                  }
                }
                return tok;
              }
              return tok;
            },
          );
          return expanded.includes(MATCH_SENTINEL)
            ? expanded.split(MATCH_SENTINEL).join(fullMatch)
            : expanded;
        });
      } catch {
        // ignore malformed replacement
      }
    }

    return substitudeMacros(working);
  };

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

  const tavernEvents = {
    APP_READY: "app_ready",
    MESSAGE_RECEIVED: "message_received",
    MESSAGE_SENT: "message_sent",
    MESSAGE_UPDATED: "message_updated",
    MESSAGE_DELETED: "message_deleted",
    MESSAGE_RENDERED: "message_rendered",
    CHARACTER_MESSAGE_RENDERED: "character_message_rendered",
    USER_MESSAGE_RENDERED: "user_message_rendered",
    CHARACTER_EDITED: "character_edited",
    CHARACTER_SELECTED: "character_selected",
    GROUP_CHAT_CREATED: "group_chat_created",
    CHAT_CHANGED: "chat_changed",
    CHAT_CREATED: "chat_created",
    MESSAGE_EDITED: "message_edited",
    MESSAGE_SWIPED: "message_swiped",
    MORE_MESSAGES_LOADED: "more_messages_loaded",
    IMPERSONATE_READY: "impersonate_ready",
    SETTINGS_UPDATED: "settings_updated",
    MAIN_API_CHANGED: "main_api_changed",
    GENERATION_STARTED: "generation_started",
    GENERATION_STOPPED: "generation_stopped",
    GENERATION_ENDED: "generation_ended",
    GENERATION_AFTER_COMMANDS: "generation_after_commands",
    GENERATE_AFTER_DATA: "generate_after_data",
    STREAM_TOKEN_RECEIVED: "stream_token_received",
    CHAT_COMPLETION_PROMPT_READY: "chat_completion_prompt_ready",
    CHAT_COMPLETION_SETTINGS_READY: "chat_completion_settings_ready",
    OAI_PRESET_CHANGED_AFTER: "oai_preset_changed_after",
    VARIABLES_UPDATED: "variables_updated",
    LOREBOOK_UPDATED: "lorebook_updated",
    WORLDINFO_UPDATED: "worldinfo_updated",
    WORLD_INFO_ACTIVATED: "world_info_activated",
    WORLDINFO_ENTRIES_LOADED: "worldinfo_entries_loaded",
    WORLDINFO_FORCE_ACTIVATE: "worldinfo_force_activate",
  };

  const iframeEvents = {
    MESSAGE_IFRAME_RENDER_STARTED: "message_iframe_render_started",
    MESSAGE_IFRAME_RENDER_ENDED: "message_iframe_render_ended",
    GENERATION_STARTED: "generation_started",
    STREAM_TOKEN_RECEIVED_FULLY: "stream_token_received_fully",
    STREAM_TOKEN_RECEIVED_INCREMENTALLY: "stream_token_received_incrementally",
    GENERATION_ENDED: "generation_ended",
  };

  const registerMvuSchema = (schema: unknown): boolean => {
    if (!schema || typeof schema !== "object") return false;
    const typed = schema as RegisteredMvuSchema;
    if (!registeredMvuSchemas.includes(typed)) {
      registeredMvuSchemas.push(typed);
    }
    const prevStat = deepClone(statData);
    const applied = applyRegisteredMvuSchemas(statData);
    if (applied.changed) {
      statData = applied.next;
      inFlightLocalWrites += 1;
      void rpc
        .request("variables.batch", {
          ops: [{ op: "merge", scope: "chat", vars: { stat_data: deepClone(statData) } }],
        })
        .then((res) => {
          absorbVariablesBatchResult(res);
        })
        .catch(() => {
          rpc.post({
            type: "elaina_th_update_vars",
            statData: deepClone(statData),
            merge: true,
          });
        })
        .finally(() => {
          finishLocalWrite();
        });
      emitFromHost("variables_updated", buildVarEnvelope("chat"));
      emitMvuUpdateEnded(statData, prevStat, false);
    }
    const initPayload = { stat_data: deepClone(statData) };
    emitFromHost("mvu_variable_initialized", initPayload);
    emitFromHost("mag_variable_initialized", initPayload);
    return true;
  };

  const unwrapStatDataSchema = (schema: unknown): unknown => {
    if (!schema || typeof schema !== "object") return schema;
    const obj = schema as {
      shape?: Record<string, unknown>;
      _shape?: Record<string, unknown>;
      def?: { shape?: Record<string, unknown> };
      _def?: { shape?: Record<string, unknown> | (() => Record<string, unknown>) };
      stat_data?: unknown;
    };
    const rawDefShape =
      typeof obj._def?.shape === "function" ? obj._def.shape() : obj._def?.shape;
    const shape = obj.shape ?? obj._shape ?? obj.def?.shape ?? rawDefShape;
    if (
      shape &&
      typeof shape === "object" &&
      shape.stat_data &&
      typeof shape.stat_data === "object"
    ) {
      return shape.stat_data;
    }
    if (obj.stat_data && typeof obj.stat_data === "object") {
      return obj.stat_data;
    }
    return schema;
  };

  const registerVariableSchema = (schema: unknown, _option?: unknown): boolean =>
    registerMvuSchema(unwrapStatDataSchema(schema));

  const setExtensionPrompt = (
    key: string,
    value: string,
    position?: number | string,
    depth?: number,
    scan?: boolean,
    role?: number | string,
  ) => {
    const cleanKey = String(key ?? "").trim();
    if (!cleanKey) return;
    const text = String(value ?? "");
    if (!text) {
      uninjectPrompts([cleanKey]);
    } else {
      const resolvePosition = (rawPos: number | string | undefined): string => {
        if (typeof rawPos === "number") {
          if (rawPos === -1) return "none";
          if (rawPos === 0) return "after_prompt";
          if (rawPos === 2) return "before_prompt";
          return "in_chat";
        }
        const low = String(rawPos ?? "").trim().toLowerCase();
        if (low === "none" || low === "-1") return "none";
        if (low === "before_prompt" || low === "before" || low === "top" || low === "2") {
          return "before_prompt";
        }
        if (
          low === "after_prompt" ||
          low === "after" ||
          low === "bottom" ||
          low === "in_prompt" ||
          low === "0"
        ) {
          return "after_prompt";
        }
        return "in_chat";
      };
      const resolveRole = (rawRole: number | string | undefined): string => {
        if (typeof rawRole === "number") {
          if (rawRole === 1) return "user";
          if (rawRole === 2) return "assistant";
          return "system";
        }
        const low = String(rawRole ?? "").trim().toLowerCase();
        if (low === "user" || low === "1") return "user";
        if (low === "assistant" || low === "char" || low === "model" || low === "2") {
          return "assistant";
        }
        return "system";
      };
      injectPrompts([
        {
          id: cleanKey,
          content: text,
          position: resolvePosition(position),
          depth: typeof depth === "number" && Number.isFinite(depth) ? depth : 0,
          role: resolveRole(role),
          ...(typeof scan === "boolean" ? { should_scan: scan } : {}),
        },
      ]);
    }
  };

  const rawTavernHelper: Record<string, unknown> = {
    getAllVariables,
    getVariables,
    replaceVariables,
    insertOrAssignVariables,
    insertVariables: insertOrAssignVariables,
    updateVariablesWith,
    deleteVariable,
    setVar,
    initializeGlobal,
    registerMvuSchema,
    registerVariableSchema,
    getChatMessages,
    setChatMessage,
    setChatMessages,
    createChatMessages,
    deleteChatMessages,
    rotateChatMessage,
    getCurrentMessageId,
    getLastMessageId,
    getCharWorldbookNames,
    getCharLorebooks: getCharWorldbookNames,
    getWorldbookNames,
    getLorebooks: getWorldbookNames,
    getChatWorldbookName,
    getGlobalWorldbookNames,
    getOrCreateChatWorldbook,
    createWorldbook,
    deleteWorldbook,
    createOrReplaceWorldbook,
    rebindChatWorldbook,
    rebindCharWorldbooks,
    getLorebookEntries,
    setLorebookEntries,
    createLorebookEntries,
    deleteLorebookEntries,
    getLorebookSettings,
    setLorebookSettings,
    injectPrompts,
    uninjectPrompts,
    getInjectedPrompts,
    setExtensionPrompt,
    getWorldbook: getLorebookEntries,
    replaceWorldbook: setLorebookEntries,
    createWorldbookEntries: createLorebookEntries,
    deleteWorldbookEntries: deleteLorebookEntries,
    updateWorldbookWith,
    updateLorebookEntriesWith: updateWorldbookWith,
    getChatMessage: getChatMessages,
    getGlobalVariable,
    setGlobalVariable,
    getAudioList,
    playAudio,
    pauseAudio,
    stopAudio,
    insertAudioList,
    replaceAudioList,
    setAudioSettings,
    getAudioSettings,
    AudioManager: audioManagerApi,
    getPresetNames,
    getLoadedPresetName,
    getTavernVersion,
    getTavernHelperVersion,
    getPreset,
    replacePreset,
    setPreset,
    loadPreset,
    updatePresetWith,
    getScriptId,
    getScriptName,
    getScriptInfo,
    replaceScriptInfo,
    getScriptButtons,
    replaceScriptButtons,
    appendInexistentScriptButtons,
    updateScriptButtonsWith,
    getButtonEvent,
    eventOnButton,
    QuickReply: quickReplyHelper,
    stMemoryEnhancement: stMemoryEnhancementShim,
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
    getPersonaAvatarPath,
    getCharAvatarPath,
    getCharData,
    getCharacter: getCharData,
    registerMacro,
    unregisterMacro,
    registerMacroLike,
    unregisterMacroLike,
    substitudeMacros,
    substituteMacros: substitudeMacros,
    substituteParams: substitudeMacros,
    getContext: () => buildSillyTavernContext(),
    saveMetadata,
    getModelList,
  };

  const tavernHelperProxy = wrapApiWithDiagnostics(rawTavernHelper, "TavernHelper", diagnostics);
  rawTavernHelper.api = tavernHelperProxy;

  const getMvuData = (option?: unknown) => {
    const { messageId } = extractScope(option);
    const resolved = resolveMessageStatData(messageId);
    const prevForDiff =
      messageId !== undefined && messageId > 0
        ? resolveMessageStatData(messageId - 1)
        : previousStatData;
    return {
      stat_data: resolved,
      display_data: deepClone(resolved),
      delta_data: computeDeltaData(prevForDiff, resolved),
      initialized_lorebooks: {},
    };
  };

  const replaceMvuData = (nextData: Record<string, unknown>, option?: unknown) => {
    if (nextData && typeof nextData === "object") {
      previousStatData = deepClone(statData);
      replaceVariables(nextData.stat_data ? nextData : { stat_data: nextData }, option);
    }
    return Promise.resolve(true);
  };

  const rawMvu: Record<string, unknown> = {
    events: {
      VARIABLE_INITIALIZED: "mvu_variable_initialized",
      BEFORE_MESSAGE_UPDATE: "mvu_before_message_update",
      VARIABLE_UPDATE_STARTED: "mvu_variable_update_started",
      VARIABLE_UPDATE_ENDED: "mvu_variable_update_ended",
      SINGLE_VARIABLE_UPDATED: "mvu_single_variable_updated",
      COMMAND_PARSED: "mvu_command_parsed",
    },
    registerMvuSchema,
    registerVariableSchema,
    isDuringExtraAnalysis: () => false,
    getMvuData,
    getVariables: getMvuData,
    replaceMvuData,
    setMvuData: replaceMvuData,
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
      _reason?: unknown,
      _isRecursive?: unknown,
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
      const oldVal = cur[segs[segs.length - 1]];
      cur[segs[segs.length - 1]] = deepClone(value);
      replaceVariables({ stat_data: root });
      const singlePayload = { stat_data: deepClone(statData), path, old_value: oldVal, new_value: deepClone(value) };
      emitFromHost("mvu_single_variable_updated", singlePayload);
      emitFromHost("mag_variable_updated", singlePayload);
      return true;
    },
    parseMessage: async (message?: unknown, oldData?: Record<string, unknown>) => {
      const hasOldData = Boolean(oldData && typeof oldData === "object");
      const rawOldStat = hasOldData
        ? oldData!.stat_data && typeof oldData!.stat_data === "object"
          ? (oldData!.stat_data as Record<string, unknown>)
          : (oldData as Record<string, unknown>)
        : statData;
      const baseStat = deepClone(rawOldStat);
      const parsed = parseMvuMessageContent(String(message ?? ""), baseStat);
      let nextStat = parsed.stat_data;
      const schemaApplied = applyRegisteredMvuSchemas(nextStat);
      if (schemaApplied.changed) {
        nextStat = schemaApplied.next;
      }
      const deltaData = computeDeltaData(baseStat, nextStat);
      if (!hasOldData && parsed.appliedOps > 0) {
        previousStatData = deepClone(baseStat);
      }
      const prevLorebooks =
        hasOldData &&
        oldData!.initialized_lorebooks &&
        typeof oldData!.initialized_lorebooks === "object"
          ? deepClone(oldData!.initialized_lorebooks as Record<string, unknown>)
          : {};
      return {
        stat_data: nextStat,
        display_data: deepClone(nextStat),
        delta_data: deltaData,
        initialized_lorebooks: prevLorebooks,
      };
    },
    isMvuAvailable: () => true,
  };

  const mvuProxy = wrapApiWithDiagnostics(rawMvu, "Mvu", diagnostics);
  rawTavernHelper.Mvu = mvuProxy;

  const getCurrentChatId = () => String(seed.sessionId || "elaina_theater");
  const getRequestHeaders = () => ({ "Content-Type": "application/json" });
  const getCurrentLocale = () =>
    typeof navigator !== "undefined" && navigator.language ? navigator.language : "zh-CN";
  const getChatCompletionModel = () => String(seed.activePreset?.name ?? "");
  const getCharacterCardFields = () => ({
    system: "",
    personality: String(seed.charData?.personality || ""),
    description: String(seed.charData?.description || ""),
    scenario: String(seed.charData?.scenario || ""),
    persona: "",
    mesExamples: "",
    version: "2",
  });
  const loadWorldInfo = async (worldbookName?: string) => {
    const entries = await getLorebookEntries(worldbookName);
    const entriesMap: Record<string, unknown> = {};
    entries.forEach((entry, idx) => {
      const key = String(entry.id ?? entry.uid ?? idx);
      entriesMap[key] = entry;
    });
    return { entries: entriesMap };
  };
  const deleteLastMessage = async () => {
    if (chatMessages.length > 0) {
      await deleteChatMessages(chatMessages.length - 1);
    }
  };
  const stopGeneration = async () => stopAllGeneration();
  const POPUP_TYPE = { TEXT: 1, CONFIRM: 2, INPUT: 3, DISPLAY: 4 } as const;
  const POPUP_RESULT = { AFFIRMATIVE: 1, NEGATIVE: 0, CANCELLED: null } as const;
  const callGenericPopup = async () => null;
  const registeredTools = new Map<string, unknown>();
  const unregisterFunctionTool = (name: string) => {
    const key = String(name || "").trim();
    if (key) registeredTools.delete(key);
  };
  const ToolManager = {
    registerFunctionTool: (spec: { name?: string } | null | undefined) => {
      const key = String(spec?.name || "").trim();
      if (key) registeredTools.set(key, spec);
    },
    unregisterFunctionTool,
    isToolCallingSupported: () => false,
    hasTool: (name: string) => registeredTools.has(String(name || "").trim()),
  };
  const libsShim = {
    get lodash() {
      return (window as unknown as Record<string, unknown>)._;
    },
    get jQuery() {
      return (window as unknown as Record<string, unknown>).jQuery;
    },
  };
  const eventSourceObj = {
    on: eventOn,
    once: eventOnce,
    emit: eventEmit,
    removeListener: eventRemoveListener,
    off: eventRemoveListener,
  };
  const getFormattedContextChat = () =>
    chatMessages.map((m) => {
      const cloned = deepClone(m);
      const isHidden = Boolean(cloned.is_hidden ?? cloned.hidden ?? false);
      return {
        ...cloned,
        mes: cloned.message,
        is_hidden: isHidden,
        is_system: isHidden,
      };
    });

  const buildSillyTavernContext = () => {
    const ctx: Record<string, unknown> = {
      characterId: 0,
      this_chid: 0,
      groupId: null,
      onlineStatus: "online",
      generating: false,
      getCurrentChatId,
      getRequestHeaders,
      getCurrentLocale,
      getChatCompletionModel,
      getCharacterCardFields,
      loadWorldInfo,
      registerMacro,
      unregisterMacro,
      registerMacroLike,
      unregisterMacroLike,
      deleteLastMessage,
      ToolManager,
      unregisterFunctionTool,
      substituteParams: substitudeMacros,
      setExtensionPrompt,
      TavernHelper: tavernHelperProxy,
      extensionSettings: extensionSettingsCache,
      extension_settings: extensionSettingsCache,
      powerUserSettings,
      power_user: powerUserSettings,
      SlashCommandParser,
      registerSlashCommand,
      QuickReply: quickReplyHelper,
      saveSettingsDebounced,
      saveSettings,
      saveMetadataDebounced,
      saveChat: async () => true,
      stopGeneration,
      POPUP_TYPE,
      POPUP_RESULT,
      callGenericPopup,
      eventSource: eventSourceObj,
      event_types: tavernEvents,
      libs: libsShim,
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
      triggerSlash,
      sendMessage: async (text: string, _options?: unknown) => {
        const clean = String(text ?? "").trim();
        if (!clean) return "";
        return triggerSlash(`/send ${clean}`);
      },
      executeSlashCommands: (cmd: string) => triggerSlash(cmd),
      executeSlashCommandsWithOptions: (cmd: string) => triggerSlash(cmd),
      saveMetadata,
      reloadCurrentChat: async () => true,
    };
    Object.defineProperties(ctx, {
      name1: {
        enumerable: true,
        get: () => getCurrentPersonaName(),
        set: (v: unknown) => {
          const next = String(v ?? "").trim();
          if (next) seed.personaName = next;
        },
      },
      name2: {
        enumerable: true,
        get: () => String(seed.charData?.name || ""),
      },
      chatId: {
        enumerable: true,
        get: () => getCurrentChatId(),
      },
      characters: {
        enumerable: true,
        get: () => [deepClone(seed.charData || { name: "" })],
      },
      chat: {
        enumerable: true,
        get: () => getFormattedContextChat(),
      },
      chatMetadata: {
        enumerable: true,
        get: () => {
          chatMetadataStore.variables = buildVarEnvelope("chat");
          return chatMetadataStore;
        },
      },
      chat_metadata: {
        enumerable: true,
        get: () => {
          chatMetadataStore.variables = buildVarEnvelope("chat");
          return chatMetadataStore;
        },
      },
      chatCompletionSettings: {
        enumerable: true,
        get: () => ({
          ...getPreset(),
          temp: 1,
          max_tokens: 2048,
        }),
      },
    });
    return ctx;
  };

  const rawSillyTavern: Record<string, unknown> = {
    saveSettingsDebounced,
    saveSettings,
    saveMetadataDebounced,
    saveChat: async () => true,
    stopGeneration,
    deleteLastMessage,
    getCurrentChatId,
    getRequestHeaders,
    getCurrentLocale,
    getChatCompletionModel,
    getCharacterCardFields,
    loadWorldInfo,
    registerMacro,
    unregisterMacro,
    registerMacroLike,
    unregisterMacroLike,
    triggerSlash,
    sendMessage: async (text: string, _options?: unknown) => {
      const clean = String(text ?? "").trim();
      if (!clean) return "";
      return triggerSlash(`/send ${clean}`);
    },
    saveMetadata,
    ToolManager,
    unregisterFunctionTool,
    POPUP_TYPE,
    POPUP_RESULT,
    callGenericPopup,
    extensionSettings: extensionSettingsCache,
    extension_settings: extensionSettingsCache,
    powerUserSettings,
    power_user: powerUserSettings,
    SlashCommandParser,
    registerSlashCommand,
    QuickReply: quickReplyHelper,
    eventSource: eventSourceObj,
    event_types: tavernEvents,
    substituteParams: substitudeMacros,
    setExtensionPrompt,
    TavernHelper: tavernHelperProxy,
    libs: libsShim,
    getContext: buildSillyTavernContext,
  };
  Object.defineProperties(rawSillyTavern, {
    generating: {
      enumerable: true,
      get: () => isCurrentlyGenerating,
      set: (v: unknown) => {
        isCurrentlyGenerating = Boolean(v);
      },
    },
    name1: {
      enumerable: true,
      get: () => getCurrentPersonaName(),
      set: (v: unknown) => {
        const next = String(v ?? "").trim();
        if (next) seed.personaName = next;
      },
    },
    name2: {
      enumerable: true,
      get: () => String(seed.charData?.name || ""),
    },
    chatId: {
      enumerable: true,
      get: () => getCurrentChatId(),
    },
    characterId: {
      enumerable: true,
      get: () => 0,
    },
    characters: {
      enumerable: true,
      get: () => [deepClone(seed.charData || { name: "" })],
    },
    chat: {
      enumerable: true,
      get: () => getFormattedContextChat(),
    },
    chatMetadata: {
      enumerable: true,
      get: () => {
        chatMetadataStore.variables = buildVarEnvelope("chat");
        return chatMetadataStore;
      },
    },
    chatCompletionSettings: {
      enumerable: true,
      get: () => ({
        ...getPreset(),
        temp: 1,
        max_tokens: 2048,
      }),
    },
  });
  const sillyTavernProxy = wrapApiWithDiagnostics(rawSillyTavern, "SillyTavern", diagnostics);
  rawTavernHelper.SillyTavern = sillyTavernProxy;

  const ejsTemplate = createEjsTemplateRuntime({
    getVariables: (scope) =>
      scope === "global"
        ? deepClone(globalVarsCache)
        : scope === "message"
          ? { stat_data: deepClone(statData) }
          : { ...deepClone(localVars), stat_data: deepClone(statData) },
    setVariable: (path, value, scope) => {
      const key = String(path || "").trim();
      if (!key) return;
      if (scope === "global") {
        setGlobalVariable(key, value);
      } else if (key === "stat_data" && value && typeof value === "object") {
        statData = deepClone(value as Record<string, unknown>);
        insertOrAssignVariables({ stat_data: statData }, { type: "chat" });
      } else if (key.startsWith("stat_data.") || key.startsWith("stat_data/")) {
        const segs = key
          .slice("stat_data.".length)
          .split(/[./]/)
          .filter(Boolean);
        if (segs.length > 0) {
          let cur: Record<string, unknown> = statData;
          for (let i = 0; i < segs.length - 1; i++) {
            const seg = segs[i];
            if (!cur[seg] || typeof cur[seg] !== "object" || Array.isArray(cur[seg])) {
              cur[seg] = {};
            }
            cur = cur[seg] as Record<string, unknown>;
          }
          cur[segs[segs.length - 1]] = deepClone(value);
          insertOrAssignVariables({ stat_data: deepClone(statData) }, { type: "chat" });
        }
      } else {
        insertOrAssignVariables({ [key]: value }, { type: "chat" });
      }
    },
    getStatData: () => deepClone(statData),
    getCharName: () => String(seed.charData?.name || ""),
    getUserName: () => getCurrentPersonaName(),
    getHistoryMessages: () => chatMessages.map((m) => String(m.message || "")),
    getMessageCount: () => chatMessages.length,
    isFirstTurn: () => chatMessages.length <= 1,
    getRunType: () => lastGenerationType || "normal",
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
    onError: (err, phase) => {
      diagnostics.reportError(`EjsTemplate:${phase}`, err);
    },
  });

  const createScopedScriptBridge = (
    scriptId: string,
    scriptName: string,
    scriptInfo?: string,
  ) => {
    const sid = String(scriptId || "").trim() || getIframeName();
    const sname = String(scriptName || "").trim() || sid;
    scriptNamesById.set(sid, sname);
    if (typeof scriptInfo === "string") {
      seedScriptInfoFor(sid, scriptInfo);
    }
    const scopedGetScriptId = () => sid;
    const scopedGetScriptName = () => sname;
    const scopedGetScriptInfo = (explicitSid?: string): string => {
      const targetSid =
        typeof explicitSid === "string" && explicitSid.trim() ? explicitSid.trim() : sid;
      return getScriptInfoFor(targetSid);
    };
    const scopedReplaceScriptInfo = (...args: unknown[]): void => {
      if (args.length >= 2 && typeof args[0] === "string" && args[0].trim()) {
        replaceScriptInfoFor(args[0].trim(), args[1]);
        return;
      }
      replaceScriptInfoFor(sid, args[0]);
    };
    const scopedGetScriptButtons = (explicitSid?: string) => {
      const targetSid =
        typeof explicitSid === "string" && explicitSid.trim() ? explicitSid.trim() : sid;
      return getScriptButtonsFor(targetSid);
    };
    const scopedReplaceScriptButtons = (...args: unknown[]) => {
      const { targetSid, targetName, payload } = resolveScriptTarget(sid, sname, args);
      replaceScriptButtonsFor(
        targetSid,
        targetName,
        Array.isArray(payload) ? (payload as Array<Record<string, unknown>>) : [],
      );
    };
    const scopedAppendInexistentScriptButtons = (...args: unknown[]) => {
      const { targetSid, targetName, payload } = resolveScriptTarget(sid, sname, args);
      appendInexistentScriptButtonsFor(
        targetSid,
        targetName,
        Array.isArray(payload) ? (payload as Array<Record<string, unknown>>) : [],
      );
    };
    const scopedUpdateScriptButtonsWith = (...args: unknown[]) => {
      const { targetSid, targetName, payload } = resolveScriptTarget(sid, sname, args);
      return updateScriptButtonsWithFor(
        targetSid,
        targetName,
        payload as (
          buttons: Array<Record<string, unknown>>,
        ) =>
          | Array<Record<string, unknown>>
          | void
          | Promise<Array<Record<string, unknown>> | void>,
      );
    };
    const scopedRaw: Record<string, unknown> = {
      ...rawTavernHelper,
      getScriptId: scopedGetScriptId,
      getScriptName: scopedGetScriptName,
      getScriptInfo: scopedGetScriptInfo,
      replaceScriptInfo: scopedReplaceScriptInfo,
      getScriptButtons: scopedGetScriptButtons,
      replaceScriptButtons: scopedReplaceScriptButtons,
      appendInexistentScriptButtons: scopedAppendInexistentScriptButtons,
      updateScriptButtonsWith: scopedUpdateScriptButtonsWith,
    };
    const scopedHelper = wrapApiWithDiagnostics(scopedRaw, "TavernHelper", diagnostics);
    scopedRaw.api = scopedHelper;
    return {
      TavernHelper: scopedHelper,
      getScriptId: scopedGetScriptId,
      getScriptName: scopedGetScriptName,
      getScriptInfo: scopedGetScriptInfo,
      replaceScriptInfo: scopedReplaceScriptInfo,
      getScriptButtons: scopedGetScriptButtons,
      replaceScriptButtons: scopedReplaceScriptButtons,
      appendInexistentScriptButtons: scopedAppendInexistentScriptButtons,
      updateScriptButtonsWith: scopedUpdateScriptButtonsWith,
      getButtonEvent,
    };
  };

  const rawBuiltin: Record<string, unknown> = {
    duringGenerating: () => isCurrentlyGenerating,
    isGenerating: () => isCurrentlyGenerating,
    getContext: buildSillyTavernContext,
    addOneMessage: async (mes: unknown, _options?: unknown) => {
      if (typeof mes === "string") {
        const clean = mes.trim();
        if (!clean) return undefined;
        return createChatMessages([{ role: "assistant", message: clean }]);
      }
      if (mes && typeof mes === "object") {
        const rec = mes as Record<string, unknown>;
        const text = String(rec.mes ?? rec.message ?? "").trim();
        if (!text) return undefined;
        const role: "user" | "assistant" =
          rec.is_user === true || rec.role === "user" ? "user" : "assistant";
        return createChatMessages([{ role, message: text }]);
      }
      return undefined;
    },
    saveChat: async () => true,
    saveSettingsDebounced,
    saveSettings,
    saveMetadataDebounced,
    saveMetadata,
    reloadCurrentChat: async () => true,
    stopGeneration,
    deleteLastMessage,
    getCurrentChatId,
    substituteParams: substitudeMacros,
    triggerSlash,
    executeSlashCommands: (cmd: string) => triggerSlash(cmd),
    executeSlashCommandsWithOptions: (cmd: string) => triggerSlash(cmd),
  };
  const builtinProxy = wrapApiWithDiagnostics(rawBuiltin, "builtin", diagnostics);
  rawTavernHelper.builtin = builtinProxy;

  const win = window as unknown as Record<string, unknown>;
  win.__elainaCreateScopedScriptBridge = createScopedScriptBridge;
  win.__elainaSeedScriptButtons = seedScriptButtonsFor;
  win.__elainaSeedScriptInfo = seedScriptInfoFor;
  win.__elainaRegisterMvuSchema = registerMvuSchema;
  win.registerMvuSchema = registerMvuSchema;
  win.registerVariableSchema = registerVariableSchema;
  win.initializeGlobal = initializeGlobal;
  win.setVar = setVar;
  win.TavernHelper = tavernHelperProxy;
  win.tavernHelper = tavernHelperProxy;
  win.builtin = builtinProxy;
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
  win.rotateChatMessage = rotateChatMessage;
  win.getCurrentMessageId = getCurrentMessageId;
  win.getLastMessageId = getLastMessageId;
  // Expose live `window.message_id` (matching SillyTavern/JS-Slash-Runner message-iframe contract)
  // so MVU status bars reading `window.message_id` resolve the viewed historical floor instead of
  // falling back to `getLastMessageId()`.
  try {
    Object.defineProperty(win, "message_id", {
      configurable: true,
      enumerable: true,
      get: () => currentMessageId,
      set: (val: unknown) => {
        if (typeof val === "number" && Number.isFinite(val) && val >= 0) {
          currentMessageId = Math.floor(val);
        }
      },
    });
  } catch {
    win.message_id = currentMessageId;
  }
  win.getCharWorldbookNames = getCharWorldbookNames;
  win.getCharLorebooks = getCharWorldbookNames;
  win.getWorldbookNames = getWorldbookNames;
  win.getLorebooks = getWorldbookNames;
  win.getChatWorldbookName = getChatWorldbookName;
  win.getGlobalWorldbookNames = getGlobalWorldbookNames;
  win.getOrCreateChatWorldbook = getOrCreateChatWorldbook;
  win.createWorldbook = createWorldbook;
  win.deleteWorldbook = deleteWorldbook;
  win.createOrReplaceWorldbook = createOrReplaceWorldbook;
  win.rebindChatWorldbook = rebindChatWorldbook;
  win.rebindCharWorldbooks = rebindCharWorldbooks;
  win.getLorebookEntries = getLorebookEntries;
  win.setLorebookEntries = setLorebookEntries;
  win.createLorebookEntries = createLorebookEntries;
  win.deleteLorebookEntries = deleteLorebookEntries;
  win.getLorebookSettings = getLorebookSettings;
  win.setLorebookSettings = setLorebookSettings;
  win.injectPrompts = injectPrompts;
  win.uninjectPrompts = uninjectPrompts;
  win.getInjectedPrompts = getInjectedPrompts;
  win.setExtensionPrompt = setExtensionPrompt;
  win.powerUserSettings = powerUserSettings;
  win.SlashCommandParser = SlashCommandParser;
  win.registerSlashCommand = registerSlashCommand;
  win.QuickReply = quickReplyHelper;
  win.stMemoryEnhancement = stMemoryEnhancementShim;
  win.AudioManager = audioManagerApi;
  win.getWorldbook = getLorebookEntries;
  win.replaceWorldbook = setLorebookEntries;
  win.createWorldbookEntries = createLorebookEntries;
  win.deleteWorldbookEntries = deleteLorebookEntries;
  win.updateWorldbookWith = updateWorldbookWith;
  win.updateLorebookEntriesWith = updateWorldbookWith;
  win.getChatMessage = getChatMessages;
  win.getGlobalVariable = getGlobalVariable;
  win.setGlobalVariable = setGlobalVariable;
  win.getAudioList = getAudioList;
  win.playAudio = playAudio;
  win.pauseAudio = pauseAudio;
  win.stopAudio = stopAudio;
  win.insertAudioList = insertAudioList;
  win.replaceAudioList = replaceAudioList;
  win.setAudioSettings = setAudioSettings;
  win.getAudioSettings = getAudioSettings;
  win.saveMetadata = saveMetadata;
  win.getModelList = getModelList;
  win.getPresetNames = getPresetNames;
  win.getLoadedPresetName = getLoadedPresetName;
  win.getTavernVersion = getTavernVersion;
  win.getTavernHelperVersion = getTavernHelperVersion;
  win.getPreset = getPreset;
  win.replacePreset = replacePreset;
  win.setPreset = setPreset;
  win.loadPreset = loadPreset;
  win.updatePresetWith = updatePresetWith;
  win.getScriptId = getScriptId;
  win.getScriptName = getScriptName;
  win.getScriptInfo = getScriptInfo;
  win.replaceScriptInfo = replaceScriptInfo;
  win.getScriptButtons = getScriptButtons;
  win.replaceScriptButtons = replaceScriptButtons;
  win.appendInexistentScriptButtons = appendInexistentScriptButtons;
  win.updateScriptButtonsWith = updateScriptButtonsWith;
  win.getButtonEvent = getButtonEvent;
  win.eventOnButton = eventOnButton;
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
  win.executeSlashCommands = triggerSlash;
  win.executeSlashCommandsWithOptions = triggerSlash;
  win.STscript = triggerSlash;
  win.stscript = triggerSlash;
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
  win.getPersonaAvatarPath = getPersonaAvatarPath;
  win.getCharAvatarPath = getCharAvatarPath;
  win.getCharData = getCharData;
  win.getCharacter = getCharData;
  win.registerMacro = registerMacro;
  win.unregisterMacro = unregisterMacro;
  win.registerMacroLike = registerMacroLike;
  win.unregisterMacroLike = unregisterMacroLike;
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
      ensureDefaultExtensionSettings();
      let varsChanged = false;
      let statChanged = false;
      const prevStat = deepClone(statData);
      if (inFlightLocalWrites === 0) {
        if ("statData" in nextSeed) {
          let nextStat =
            seed.statData && typeof seed.statData === "object" ? deepClone(seed.statData) : {};
          const applied = applyRegisteredMvuSchemas(nextStat);
          if (applied.changed) nextStat = applied.next;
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
      } else if ("statData" in nextSeed || "variables" in nextSeed) {
        hasDeferredLocalSeedSync = true;
      }
      if ("previousStatData" in nextSeed) {
        previousStatData =
          seed.previousStatData && typeof seed.previousStatData === "object"
            ? deepClone(seed.previousStatData)
            : {};
      }
      if ("charVars" in nextSeed && seed.charVars && typeof seed.charVars === "object") {
        if (inFlightCharWrites === 0) {
          const nextChar = hydrateVarRecord(seed.charVars);
          if (JSON.stringify(nextChar) !== JSON.stringify(charVarsCache)) {
            charVarsCache = nextChar;
            varsChanged = true;
          }
        } else {
          hasDeferredCharSeedSync = true;
        }
      }
      if ("globalVars" in nextSeed && seed.globalVars && typeof seed.globalVars === "object") {
        if (inFlightGlobalWrites === 0) {
          const nextGlobal = hydrateVarRecord(seed.globalVars);
          if (JSON.stringify(nextGlobal) !== JSON.stringify(globalVarsCache)) {
            globalVarsCache = nextGlobal;
            varsChanged = true;
          }
        } else {
          hasDeferredGlobalSeedSync = true;
        }
      }
      let messageIdChanged = false;
      let activeMessageChanged = false;
      const prevActiveMsg = chatMessages[currentMessageId];
      const prevActiveMsgSig = prevActiveMsg
        ? `${prevActiveMsg.message ?? ""}\u0000${JSON.stringify(prevActiveMsg.data?.stat_data ?? null)}`
        : "";
      if ("chatMessages" in nextSeed) {
        // `seed.chatMessages` was already deep-cloned above via `deepClone(nextSeed)`;
        // reuse the cloned array directly to avoid a redundant second full-history clone.
        chatMessages = Array.isArray(seed.chatMessages) ? seed.chatMessages : [];
      }
      if ("currentMessageId" in nextSeed) {
        const nextMid =
          typeof seed.currentMessageId === "number"
            ? seed.currentMessageId
            : Math.max(0, chatMessages.length - 1);
        if (nextMid !== currentMessageId) {
          currentMessageId = nextMid;
          messageIdChanged = true;
        }
      }
      if ("lastMessageId" in nextSeed) {
        lastMessageId =
          typeof seed.lastMessageId === "number"
            ? seed.lastMessageId
            : Math.max(0, chatMessages.length - 1);
      }
      const nextActiveMsg = chatMessages[currentMessageId];
      const nextActiveMsgSig = nextActiveMsg
        ? `${nextActiveMsg.message ?? ""}\u0000${JSON.stringify(nextActiveMsg.data?.stat_data ?? null)}`
        : "";
      if (nextActiveMsgSig !== prevActiveMsgSig) {
        activeMessageChanged = true;
      }
      if (varsChanged || statChanged) {
        emitFromHost("variables_updated", buildVarEnvelope("chat"));
      }
      if (statChanged || messageIdChanged) {
        emitMvuUpdateEnded(statData, prevStat, false);
      }
      if (messageIdChanged || activeMessageChanged || statChanged) {
        emitFromHost("message_updated", currentMessageId);
      }
    },
    emitEvent: (name: string, payload?: unknown, args?: unknown[]) => {
      if (name === "generation_started") {
        isCurrentlyGenerating = true;
        if (typeof payload === "string" && payload.trim()) {
          lastGenerationType = payload.trim();
        } else if (
          payload &&
          typeof payload === "object" &&
          typeof (payload as { type?: unknown }).type === "string"
        ) {
          lastGenerationType = String((payload as { type: string }).type).trim() || "normal";
        }
      } else if (name === "generation_ended" || name === "generation_stopped") {
        isCurrentlyGenerating = false;
      }
      emitFromHost(name, payload, args);
    },
    async runPromptReadyHook(payload: {
      chat: Array<Record<string, unknown>>;
      dryRun?: boolean;
      phase?: "all" | "worldinfo_only" | "prompt_ready";
      worldInfoEntries?: WorldInfoEntriesLoadedHookPayload;
      timeoutMs?: number;
    }): Promise<Array<Record<string, unknown>>> {
      let currentMessages: Array<Record<string, unknown>> = Array.isArray(payload?.chat)
        ? deepClone(payload.chat)
        : [];
      const dryRun = Boolean(payload?.dryRun);
      const phase = payload?.phase ?? "all";
      const listenerTimeoutMs =
        typeof payload?.timeoutMs === "number" && Number.isFinite(payload.timeoutMs)
          ? Math.max(50, Math.floor(payload.timeoutMs))
          : 2000;

      const awaitWithBoundedTimeout = async (maybePromise: unknown): Promise<void> => {
        if (!maybePromise || typeof (maybePromise as Promise<unknown>).then !== "function") {
          return;
        }
        let timerId: ReturnType<typeof setTimeout> | null = null;
        try {
          await Promise.race([
            maybePromise as Promise<unknown>,
            new Promise<void>((resolve) => {
              timerId = setTimeout(() => {
                timerId = null;
                resolve();
              }, listenerTimeoutMs);
            }),
          ]);
        } finally {
          if (timerId !== null) {
            clearTimeout(timerId);
            timerId = null;
          }
        }
      };

      // Phase 0: WORLDINFO_ENTRIES_LOADED (`{ globalLore, characterLore, chatLore, personaLore }`)
      // Emits deep-cloned per-turn copies of activated worldinfo entries so card scripts (e.g.
      // `<plot_meta>` strippers) can mutate per-turn entry content without touching persisted lorebooks.
      if (phase !== "prompt_ready") {
        const wiEventNames = ["worldinfo_entries_loaded", "WORLDINFO_ENTRIES_LOADED"];
        const hasWiListeners = wiEventNames.some((evName) => (listeners.get(evName)?.length ?? 0) > 0);
        if (hasWiListeners) {
          const buckets = ["globalLore", "characterLore", "chatLore", "personaLore"] as const;
          type BucketKey = (typeof buckets)[number];
          const src = payload?.worldInfoEntries;
          const eventPayload: Record<BucketKey, Array<Record<string, unknown>>> = {
            globalLore: Array.isArray(src?.globalLore) ? deepClone(src.globalLore) : [],
            characterLore: Array.isArray(src?.characterLore) ? deepClone(src.characterLore) : [],
            chatLore: Array.isArray(src?.chatLore) ? deepClone(src.chatLore) : [],
            personaLore: Array.isArray(src?.personaLore) ? deepClone(src.personaLore) : [],
          };
          const tracked: Array<{
            bucket: BucketKey;
            ref: Record<string, unknown>;
            id: unknown;
            uid: unknown;
            world: unknown;
            originalContent: string;
          }> = [];
          for (const bucket of buckets) {
            for (const entry of eventPayload[bucket]) {
              if (!entry || typeof entry !== "object") continue;
              const originalContent = typeof entry.content === "string" ? entry.content : "";
              tracked.push({
                bucket,
                ref: entry,
                id: entry.id,
                uid: entry.uid,
                world: entry.world ?? entry.book,
                originalContent,
              });
            }
          }

          for (const evName of wiEventNames) {
            const list = listeners.get(evName);
            if (!list || list.length === 0) continue;
            for (const fn of [...list]) {
              try {
                await awaitWithBoundedTimeout(fn(eventPayload));
              } catch (err) {
                const msg = err instanceof Error ? err.message : String(err);
                diagnostics.recordScriptError(`worldinfo_entries_loaded(${evName}): ${msg}`);
              }
            }
          }

          const replacements: WorldInfoContentReplacement[] = [];
          for (const item of tracked) {
            if (!item.originalContent) continue;
            const currentBucket = Array.isArray(eventPayload[item.bucket])
              ? eventPayload[item.bucket]
              : [];
            let matched: Record<string, unknown> | undefined = currentBucket.includes(item.ref)
              ? item.ref
              : undefined;
            if (!matched) {
              matched = currentBucket.find((candidate) => {
                if (!candidate || typeof candidate !== "object") return false;
                const candWorld = candidate.world ?? candidate.book;
                if (item.id !== undefined && candidate.id === item.id && candWorld === item.world) {
                  return true;
                }
                if (
                  item.uid !== undefined &&
                  candidate.uid === item.uid &&
                  candWorld === item.world
                ) {
                  return true;
                }
                return false;
              });
            }
            let nextContent: string;
            if (!matched || matched.disable === true || matched.enabled === false) {
              nextContent = "";
            } else {
              nextContent =
                typeof matched.content === "string" ? matched.content : item.originalContent;
            }
            if (nextContent !== item.originalContent) {
              replacements.push({ from: item.originalContent, to: nextContent });
            }
          }
          if (replacements.length > 0) {
            currentMessages = applyWorldInfoMutationsToMessages(currentMessages, replacements);
          }
        }
        if (phase === "worldinfo_only") {
          return Array.isArray(currentMessages) ? currentMessages : [];
        }
      }

      // Apply session-scoped ephemeral `injectPrompts` records before prompt-ready listeners.
      if (injectedPromptsMap.size > 0) {
        const onceIds: string[] = [];
        for (const inj of injectedPromptsMap.values()) {
          if (!inj.content || inj.position === "none") continue;
          const role =
            inj.role === "user" || inj.role === "assistant" || inj.role === "system"
              ? inj.role
              : "system";
          const alreadyMerged = currentMessages.some(
            (m) => m && m.role === role && m.content === inj.content,
          );
          if (!alreadyMerged) {
            const entry = { role, content: inj.content };
            if (inj.position === "before_prompt" || inj.position === "top") {
              currentMessages.unshift(entry);
            } else if (inj.position === "after_prompt" || inj.position === "bottom") {
              currentMessages.push(entry);
            } else {
              const insertIdx = Math.max(0, currentMessages.length - Math.max(0, inj.depth));
              currentMessages.splice(insertIdx, 0, entry);
            }
          }
          if ((inj.once || inj.ephemeral) && !dryRun) {
            onceIds.push(inj.id);
          }
        }
        if (onceIds.length > 0) {
          uninjectPrompts(onceIds);
        }
      }

      // Phase 1: CHAT_COMPLETION_PROMPT_READY (`{ chat, dryRun }`)
      const promptReadyData: { chat: Array<Record<string, unknown>>; dryRun: boolean } = {
        chat: currentMessages,
        dryRun,
      };
      for (const evName of ["chat_completion_prompt_ready", "CHAT_COMPLETION_PROMPT_READY"]) {
        const list = listeners.get(evName);
        if (!list || list.length === 0) continue;
        for (const fn of [...list]) {
          try {
            const ret = fn(promptReadyData);
            if (ret && typeof (ret as Promise<unknown>).then === "function") {
              await ret;
            }
          } catch (err) {
            const msg = err instanceof Error ? err.message : String(err);
            diagnostics.recordScriptError(`prompt_ready(${evName}): ${msg}`);
          }
        }
      }
      if (Array.isArray(promptReadyData.chat)) {
        currentMessages = promptReadyData.chat;
      }

      // Phase 2: GENERATE_AFTER_DATA (`(generate_data, dryRun)` with mutable `prompt`)
      const afterDataNames = ["generate_after_data", "GENERATE_AFTER_DATA"];
      if (afterDataNames.some((evName) => (listeners.get(evName)?.length ?? 0) > 0)) {
        const generateData: {
          prompt: Array<Record<string, unknown>>;
          type: string;
          dryRun: boolean;
        } = {
          prompt: currentMessages,
          type: "normal",
          dryRun,
        };
        for (const evName of afterDataNames) {
          const list = listeners.get(evName);
          if (!list || list.length === 0) continue;
          for (const fn of [...list]) {
            try {
              const ret = fn(generateData, dryRun);
              if (ret && typeof (ret as Promise<unknown>).then === "function") {
                await ret;
              }
            } catch (err) {
              const msg = err instanceof Error ? err.message : String(err);
              diagnostics.recordScriptError(`generate_after_data(${evName}): ${msg}`);
            }
          }
        }
        if (Array.isArray(generateData.prompt)) {
          currentMessages = generateData.prompt;
        }
      }

      // Phase 3: CHAT_COMPLETION_SETTINGS_READY (`{ messages, type, dryRun }`,
      // required by `命定之诗 Prime-1.18` / `命定·织梦 v1.0.0` message post-processor)
      const settingsReadyNames = [
        "chat_completion_settings_ready",
        "CHAT_COMPLETION_SETTINGS_READY",
      ];
      if (settingsReadyNames.some((evName) => (listeners.get(evName)?.length ?? 0) > 0)) {
        const settingsData: {
          messages: Array<Record<string, unknown>>;
          type: string;
          dryRun: boolean;
        } = {
          messages: currentMessages,
          type: "normal",
          dryRun,
        };
        for (const evName of settingsReadyNames) {
          const list = listeners.get(evName);
          if (!list || list.length === 0) continue;
          for (const fn of [...list]) {
            try {
              const ret = fn(settingsData);
              if (ret && typeof (ret as Promise<unknown>).then === "function") {
                await ret;
              }
            } catch (err) {
              const msg = err instanceof Error ? err.message : String(err);
              diagnostics.recordScriptError(`settings_ready(${evName}): ${msg}`);
            }
          }
        }
        if (Array.isArray(settingsData.messages)) {
          currentMessages = settingsData.messages;
        }
      }

      return Array.isArray(currentMessages) ? currentMessages : [];
    },
    hasRenderEventListeners,
    dispose() {
      for (const ch of ["bgm", "ambient"] as const) {
        const player = audioPlayers[ch];
        if (player) {
          try {
            player.pause();
            player.src = "";
            player.load();
          } catch {
            // ignore
          }
          audioPlayers[ch] = null;
        }
      }
      for (const el of activeSfxPlayers) {
        try {
          el.pause();
          el.src = "";
          el.load();
        } catch {
          // ignore
        }
      }
      activeSfxPlayers.clear();
      listeners.clear();
      window.removeEventListener("message", onRubyResultMessage);
      for (const [reqId, entry] of pendingRubyRequests.entries()) {
        window.clearTimeout(entry.timer);
        entry.resolve({ ok: false, content: "", error: "Sandbox disposed" });
        pendingRubyRequests.delete(reqId);
      }
    },
  };
}
