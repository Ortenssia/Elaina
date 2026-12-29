/**
 * Single cached SillyTavern display-regex engine shared by both Grimoire (`widgetPolicy: "strip"`)
 * and TavernCompat (`widgetPolicy: "capture"`).
 *
 * Pure leaf module: zero imports from `theaterRichText.ts`, `tavernCompatPipeline.ts`, or
 * `theaterTurnPipeline.ts` so Wave U2 facades never create circular dependencies.
 */

export interface TheaterDisplayRegexScriptLike {
  id?: string;
  name?: string;
  enabled: boolean;
  findRegex: string;
  replaceString: string;
  placement?: string[];
  markdownOnly?: boolean;
  promptOnly?: boolean;
  minDepth?: number | null;
  maxDepth?: number | null;
  trimStrings?: string[];
  substituteRegex?: number;
}

export interface CapturedTheaterHtmlWidget {
  id: string;
  name: string;
  html: string;
  isStatusWidget: boolean;
  placement?: "before_prose" | "after_prose";
  /** True when the widget is pure HTML+CSS with no executable scripts or inline event handlers. */
  isStaticLightHtml?: boolean;
  /** True when pure HTML+CSS has no scripts/handlers/Vue directives, even with external `@import`/`<link rel="stylesheet">` fonts (safe for local-font Shadow DOM fallback). */
  isStaticCssOnlyHtml?: boolean;
  /** True when synthesized from MVU `statData` without an explicit `<StatusPlaceHolderImpl/>` in floor text. */
  isSyntheticStatus?: boolean;
}

export interface TheaterDisplayRegexMacroNames {
  charName?: string;
  userName?: string;
}

export interface RunTheaterDisplayRegexOptions {
  /**
   * - `"strip"`: Grimoire policy — strips full-HTML / status / MVU-debug widgets to `""` while
   *   applying all non-widget text/markdown transforms.
   * - `"capture"`: TavernCompat policy — hoists HTML widgets into `@@ELAINA_TAVERN_WIDGET_N@@`
   *   sentinels with chained-sentinel lookahead, extracts `sharedStyles`, synthesizes
   *   `<StatusPlaceHolderImpl/>` when `statData` is present, and strips MVU debug scripts.
   */
  widgetPolicy: "strip" | "capture";
  /** Floor depth from the newest floor (`0` = latest floor, `>= 1` = historical floors). */
  floorDepth?: number;
  /** Optional nested macro names (`{{char}}` / `{{user}}`). */
  macroNames?: TheaterDisplayRegexMacroNames;
  /** Flat alias for `macroNames.charName`. */
  charName?: string;
  /** Flat alias for `macroNames.userName`. */
  userName?: string;
  /** Active MVU `statData` snapshot (used in `"capture"` mode to synthesize `<StatusPlaceHolderImpl/>`). */
  statData?: Record<string, unknown> | null;
  /** Optional override for normalizing captured static light-HTML widgets. Defaults to `normalizeStaticLightHtmlFragment`. */
  normalizeStaticLightHtml?: (html: string) => string;
}

export interface RunTheaterDisplayRegexResult {
  text: string;
  inlineWidgets: CapturedTheaterHtmlWidget[];
  consumedInlineSlots: Set<number>;
  statusWidgets: CapturedTheaterHtmlWidget[];
  sharedStyles: string[];
}

export interface TavernProseOrHtmlSegment {
  kind: "prose" | "html";
  text: string;
  /**
   * True for extracted top-level block HTML (`<details>`, `<table>`, `<div>`, `<section>`,
   * `<blockquote>`, `<style>`) where raw indentation newlines should NOT render as
   * `white-space: pre-wrap` blank gaps.
   */
  isBlockHtml?: boolean;
}

export const DISPLAY_REGEX_CACHE_MAX = 512;
export const TAVERN_WIDGET_SENTINEL_PREFIX = "@@ELAINA_TAVERN_WIDGET_";
export const TAVERN_WIDGET_SENTINEL_RE = /@@ELAINA_TAVERN_WIDGET_(\d+)@@/g;

interface CachedDisplayRegexPair {
  compiled: RegExp;
  global: RegExp;
  nonGlobal: RegExp;
}

const DISPLAY_REGEX_CACHE = new Map<string, CachedDisplayRegexPair | null>();

function escapeRegexLiteral(val: string): string {
  return val.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

/**
 * Strips balanced regex lookaround groups (`(?!...)`, `(?<!...)`, `(?=...)`, `(?<=...)`)
 * so boundary/exclusion guards mentioning `<UpdateVariable` or `<StatusPlaceHolderImpl`
 * (e.g. TRANS-AM `[R16]` `<ta_record>`) are never misclassified as status-widget regexes.
 */
export function stripRegexLookarounds(pattern: string): string {
  if (!pattern || !pattern.includes("(?")) return pattern;
  let out = "";
  let i = 0;
  let inCharClass = false;
  while (i < pattern.length) {
    const ch = pattern[i];
    if (ch === "\\" && i + 1 < pattern.length) {
      out += pattern.slice(i, i + 2);
      i += 2;
      continue;
    }
    if (!inCharClass && ch === "[") {
      inCharClass = true;
      out += ch;
      i += 1;
      continue;
    }
    if (inCharClass) {
      if (ch === "]") inCharClass = false;
      out += ch;
      i += 1;
      continue;
    }
    if (
      ch === "(" &&
      (pattern.startsWith("(?!", i) ||
        pattern.startsWith("(?=", i) ||
        pattern.startsWith("(?<!", i) ||
        pattern.startsWith("(?<=", i))
    ) {
      const prefixLen = pattern.startsWith("(?<", i) ? 4 : 3;
      let depth = 1;
      let j = i + prefixLen;
      let innerClass = false;
      while (j < pattern.length && depth > 0) {
        const cj = pattern[j];
        if (cj === "\\" && j + 1 < pattern.length) {
          j += 2;
          continue;
        }
        if (!innerClass && cj === "[") {
          innerClass = true;
          j += 1;
          continue;
        }
        if (innerClass) {
          if (cj === "]") innerClass = false;
          j += 1;
          continue;
        }
        if (cj === "(") depth += 1;
        else if (cj === ")") depth -= 1;
        j += 1;
      }
      i = j;
      continue;
    }
    out += ch;
    i += 1;
  }
  return out;
}

/**
 * Substitutes `{{char}}` / `<char>` and `{{user}}` / `<user>` macros inside a SillyTavern
 * `findRegex` pattern according to `substituteRegex` (`1` = raw, `2` = regex-escaped).
 */
export function substituteDisplayFindRegexMacros(
  pattern: string,
  substituteMode?: number,
  charName?: string,
  userName?: string,
): string {
  if (substituteMode !== 1 && substituteMode !== 2) return pattern;
  const formatVal = (v: string) => (substituteMode === 2 ? escapeRegexLiteral(v) : v);
  let out = pattern;
  if (charName) {
    const rep = formatVal(charName);
    out = out.replace(/\{\{char\}\}|<char>/gi, () => rep);
  }
  if (userName) {
    const rep = formatVal(userName);
    out = out.replace(/\{\{user\}\}|<user>/gi, () => rep);
  }
  return out;
}

function parseDisplayJsRegexPair(
  raw: string,
  substituteMode?: number,
  charName?: string,
  userName?: string,
): CachedDisplayRegexPair | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const cacheKey =
    substituteMode === 1 || substituteMode === 2
      ? `${trimmed}\0${substituteMode}\0${charName ?? ""}\0${userName ?? ""}`
      : trimmed;
  if (DISPLAY_REGEX_CACHE.has(cacheKey)) {
    const cached = DISPLAY_REGEX_CACHE.get(cacheKey) ?? null;
    if (cached) {
      cached.compiled.lastIndex = 0;
      cached.global.lastIndex = 0;
      cached.nonGlobal.lastIndex = 0;
    }
    return cached;
  }
  let pair: CachedDisplayRegexPair | null = null;
  try {
    let compiled: RegExp | null = null;
    if (trimmed.startsWith("/")) {
      const lastSlash = trimmed.lastIndexOf("/");
      if (lastSlash > 0) {
        const rawPattern = trimmed.slice(1, lastSlash);
        const pattern = substituteDisplayFindRegexMacros(
          rawPattern,
          substituteMode,
          charName,
          userName,
        );
        const rawFlags = trimmed.slice(lastSlash + 1);
        const validFlags = rawFlags.replace(/[^gimsuyd]/g, "");
        compiled = new RegExp(pattern, validFlags || "g");
      }
    }
    if (!compiled) {
      const pattern = substituteDisplayFindRegexMacros(
        trimmed,
        substituteMode,
        charName,
        userName,
      );
      compiled = new RegExp(pattern, "g");
    }
    const global = compiled.flags.includes("g")
      ? compiled
      : new RegExp(compiled.source, `${compiled.flags}g`);
    const nonGlobal = compiled.flags.includes("g")
      ? new RegExp(compiled.source, compiled.flags.replace("g", ""))
      : compiled;
    pair = { compiled, global, nonGlobal };
  } catch {
    pair = null;
  }
  if (DISPLAY_REGEX_CACHE.size >= DISPLAY_REGEX_CACHE_MAX) {
    const oldestKey = DISPLAY_REGEX_CACHE.keys().next().value;
    if (oldestKey !== undefined) {
      DISPLAY_REGEX_CACHE.delete(oldestKey);
    }
  }
  DISPLAY_REGEX_CACHE.set(cacheKey, pair);
  return pair;
}

/**
 * Compiles a SillyTavern display `findRegex` string (`/pattern/flags` or bare pattern)
 * backed by the shared 512-entry `DISPLAY_REGEX_CACHE`. Always resets `lastIndex = 0`.
 */
export function parseDisplayJsRegex(
  raw: string,
  substituteMode?: number,
  charName?: string,
  userName?: string,
): RegExp | null {
  return parseDisplayJsRegexPair(raw, substituteMode, charName, userName)?.compiled ?? null;
}

const ELAINA_MATCH_MACRO_SENTINEL = "\u0000ELAINA_MATCH\u0000";
const MVU_CBS_MACRO_PROBE_RE =
  /\{\{\s*(?:format_message_variable|get_message_variable|getvar)\s*::/i;

function isMvuCbsValueTuple(val: unknown): val is [unknown, string] {
  return (
    Array.isArray(val) &&
    val.length === 2 &&
    typeof val[1] === "string" &&
    (val[0] === null || typeof val[0] !== "object")
  );
}

function splitMvuCbsPathSegments(rawPath: string): string[] {
  const normalized = String(rawPath || "")
    .trim()
    .replace(/^stat_data(?=[./\[]|$)/i, "")
    .replace(/^[./]+/, "");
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

function walkMvuStatSegments(root: unknown, segs: string[]): unknown {
  let cur: unknown = root;
  for (const seg of segs) {
    if (seg === "__proto__" || seg === "constructor" || seg === "prototype") {
      return undefined;
    }
    if (cur === null || cur === undefined) return undefined;
    if (
      Array.isArray(cur) &&
      cur.length === 2 &&
      typeof cur[1] === "string" &&
      cur[0] !== null &&
      typeof cur[0] === "object" &&
      !Array.isArray(cur[0]) &&
      seg !== "0" &&
      seg !== "1"
    ) {
      cur = cur[0];
    }
    if (Array.isArray(cur)) {
      const idx = Number(seg);
      if (!Number.isInteger(idx) || idx < 0 || idx >= cur.length) return undefined;
      cur = cur[idx];
    } else if (typeof cur === "object") {
      if (!Object.prototype.hasOwnProperty.call(cur, seg)) return undefined;
      cur = (cur as Record<string, unknown>)[seg];
    } else {
      return undefined;
    }
  }
  return cur;
}

function resolveMvuStatPath(
  statData: Record<string, unknown> | null | undefined,
  rawPath: string,
): unknown {
  if (!statData || typeof statData !== "object") return undefined;
  const trimmed = rawPath.trim();
  if (!trimmed) return undefined;
  if (/^stat_data$/i.test(trimmed)) return statData;
  const segs = splitMvuCbsPathSegments(trimmed);
  if (segs.length === 0) return undefined;
  const direct = walkMvuStatSegments(statData, segs);
  if (direct !== undefined) return direct;
  const nestedStat = statData.stat_data;
  if (nestedStat && typeof nestedStat === "object" && !Array.isArray(nestedStat)) {
    const nestedHit = walkMvuStatSegments(nestedStat, segs);
    if (nestedHit !== undefined) return nestedHit;
  }
  const flatKey = trimmed.replace(/^stat_data[./]/i, "");
  if (
    flatKey &&
    flatKey !== "__proto__" &&
    flatKey !== "constructor" &&
    flatKey !== "prototype" &&
    Object.prototype.hasOwnProperty.call(statData, flatKey)
  ) {
    return statData[flatKey];
  }
  return undefined;
}

function formatMvuCbsMacroValue(rawVal: unknown): string | undefined {
  const val = isMvuCbsValueTuple(rawVal) ? rawVal[0] : rawVal;
  if (val === undefined || val === null) return undefined;
  if (typeof val === "string") return val;
  if (typeof val === "number") return Number.isFinite(val) ? String(val) : undefined;
  if (typeof val === "boolean") return String(val);
  try {
    return JSON.stringify(val);
  } catch {
    return String(val);
  }
}

const STAT_DATA_MACRO_USER_RE = /(?:\{\{\s*user\s*\}\}|<\s*user\s*>)/gi;
const STAT_DATA_MACRO_CHAR_RE = /(?:\{\{\s*char\s*\}\}|<\s*char\s*>)/gi;

function expandStatMacroString(
  raw: string,
  trimmedChar: string,
  trimmedUser: string,
): string {
  if (!raw || (!raw.includes("{{") && !raw.includes("<"))) return raw;
  let out = raw;
  if (trimmedUser) {
    out = out.replace(STAT_DATA_MACRO_USER_RE, trimmedUser);
  }
  if (trimmedChar) {
    out = out.replace(STAT_DATA_MACRO_CHAR_RE, trimmedChar);
  }
  return out;
}

function expandStatValueRecursive(
  val: unknown,
  trimmedChar: string,
  trimmedUser: string,
  depth: number,
): unknown {
  if (depth > 24 || val === null || val === undefined) return val;
  if (typeof val === "string") {
    return expandStatMacroString(val, trimmedChar, trimmedUser);
  }
  if (Array.isArray(val)) {
    let changed = false;
    let out: unknown[] | null = null;
    for (let i = 0; i < val.length; i++) {
      const orig = val[i];
      const next = expandStatValueRecursive(orig, trimmedChar, trimmedUser, depth + 1);
      if (next !== orig && !changed) {
        out = val.slice(0, i);
        changed = true;
      }
      if (out) out.push(next);
    }
    return out ?? val;
  }
  if (typeof val === "object") {
    const rec = val as Record<string, unknown>;
    const keys = Object.keys(rec);
    let changed = false;
    let out: Record<string, unknown> | null = null;
    for (let i = 0; i < keys.length; i++) {
      const k = keys[i];
      const origV = rec[k];
      const nextK = expandStatMacroString(k, trimmedChar, trimmedUser);
      const nextV = expandStatValueRecursive(origV, trimmedChar, trimmedUser, depth + 1);
      if ((nextK !== k || nextV !== origV) && !changed) {
        out = {};
        for (let j = 0; j < i; j++) {
          const pk = keys[j];
          out[pk] = rec[pk];
        }
        changed = true;
      }
      if (out) {
        out[nextK] = nextV;
      }
    }
    return out ?? rec;
  }
  return val;
}

/**
 * Non-destructively expands case-insensitive `{{user}}` / `<user>` and `{{char}}` / `<char>`
 * macros inside MVU `statData` string values and object keys for read-time self-healing of
 * legacy saves. Returns the original object reference untouched (zero extra allocation) when
 * neither name is non-empty or when no string/key contains a matching macro.
 */
export function expandStatDataMacroStrings(
  statData: Record<string, unknown> | null | undefined,
  charName?: string,
  userName?: string,
): Record<string, unknown> | null | undefined {
  if (!statData || typeof statData !== "object" || Array.isArray(statData)) {
    return statData;
  }
  const trimmedChar = (charName ?? "").trim();
  const trimmedUser = (userName ?? "").trim();
  if (!trimmedChar && !trimmedUser) return statData;
  return expandStatValueRecursive(
    statData,
    trimmedChar,
    trimmedUser,
    0,
  ) as Record<string, unknown>;
}

/**
 * Expands MVU CBS variable macros (`{{format_message_variable::path}}`,
 * `{{get_message_variable::path}}`, and `{{getvar::path}}` when resolving against `statData` /
 * `stat_data.*`) in display regex output outside `<script>...</script>` spans.
 *
 * Unwraps MVU `[value, description]` tuple arrays by taking element `[0]` and gracefully
 * returns an optional `::fallback` or `""` when absent, while leaving `<script>` bodies untouched.
 */
export function expandMvuCbsMacros(
  text: string,
  statData?: Record<string, unknown> | null,
  charName?: string,
  userName?: string,
): string {
  if (!text || !text.includes("{{") || !MVU_CBS_MACRO_PROBE_RE.test(text)) {
    return text;
  }

  const effectiveStatData = expandStatDataMacroStrings(statData, charName, userName);

  const expandSpan = (span: string): string =>
    span.replace(
      /\{\{\s*(format_message_variable|get_message_variable|getvar)\s*::([\s\S]*?)\}\}/gi,
      (whole, rawKind: string, rawArgs: string) => {
        const kind = rawKind.toLowerCase();
        const parts = rawArgs.split("::");
        const path = (parts[0] ?? "").trim();
        const hasFallback = parts.length > 1;
        const fallback = hasFallback ? parts.slice(1).join("::") : "";
        const resolved = resolveMvuStatPath(effectiveStatData, path);
        const formatted = formatMvuCbsMacroValue(resolved);
        if (formatted !== undefined) {
          return formatted;
        }
        if (kind === "getvar") {
          if (/^stat_data(?:$|[./\[])/i.test(path)) {
            return hasFallback ? fallback : "";
          }
          return hasFallback ? fallback : whole;
        }
        return hasFallback ? fallback : "";
      },
    );

  if (!/<script\b/i.test(text)) {
    return expandSpan(text);
  }

  const scriptSpanRe = /<script\b[^>]*>[\s\S]*?<\/script\s*>/gi;
  let out = "";
  let cursor = 0;
  let m: RegExpExecArray | null;
  while ((m = scriptSpanRe.exec(text)) !== null) {
    if (m.index > cursor) {
      out += expandSpan(text.slice(cursor, m.index));
    }
    out += m[0];
    cursor = m.index + m[0].length;
  }
  if (cursor < text.length) {
    out += expandSpan(text.slice(cursor));
  }
  return out;
}

/**
 * Expands `{{match}}`, `{{char}}`/`<char>`, and `{{user}}`/`<user>` inside a display regex
 * `replaceString` while escaping literal `$` in character/persona names.
 *
 * Uses an internal sentinel for `{{match}}` instead of `$$&` so `{{match}}` never collides
 * with literal `$&` inside embedded `<script>` blocks (e.g. regex-escape `\\$&`).
 */
export function expandDisplayReplaceMacros(
  replaceString: string | null | undefined,
  charName?: string,
  userName?: string,
): string {
  let out = (replaceString ?? "").replace(/\{\{match\}\}/gi, ELAINA_MATCH_MACRO_SENTINEL);
  if (charName) {
    const safeChar = charName.replace(/\$/g, "$$$$");
    out = out.replace(/\{\{char\}\}|<char>/gi, safeChar);
  }
  if (userName) {
    const safeUser = userName.replace(/\$/g, "$$$$");
    out = out.replace(/\{\{user\}\}|<user>/gi, safeUser);
  }
  return out;
}

/**
 * Removes all configured SillyTavern `trimStrings` literals from a matched capture string.
 */
export function stripDisplayTrimStrings(
  val: string,
  trimStrings?: string[] | null,
): string {
  if (!val || !trimStrings || trimStrings.length === 0) return val;
  let out = val;
  for (const tok of trimStrings) {
    if (tok) {
      out = out.split(tok).join("");
    }
  }
  return out;
}

/**
 * Formats a regex replacement directly from `String.prototype.replace` callback arguments
 * `(fullMatch, ...captures, offset, wholeString, groups?)` WITHOUT re-executing the regex on
 * the isolated `fullMatch` substring—preserving surrounding ES2018 variable-length lookahead
 * (`(?=...)`) and lookbehind (`(?<!...)`) assertions used by presets like Hemini, TRANS-AM,
 * and Starlight.
 */
export function formatDisplayRegexCallbackArgs(
  args: unknown[],
  replaceString: string | null | undefined,
  trimStrings?: string[] | null,
  charName?: string,
  userName?: string,
  statData?: Record<string, unknown> | null,
): string {
  const normalizedReplace = expandDisplayReplaceMacros(replaceString, charName, userName);
  const activeTrims = (trimStrings ?? []).filter((t) => Boolean(t));
  const matched = String(args[0] ?? "");
  const trimmedMatched = stripDisplayTrimStrings(matched, activeTrims);
  let hasGroupsObj = false;
  let groupsObj: Record<string, unknown> | null = null;
  if (
    args.length >= 4 &&
    typeof args[args.length - 1] === "object" &&
    args[args.length - 1] !== null
  ) {
    hasGroupsObj = true;
    groupsObj = args[args.length - 1] as Record<string, unknown>;
  }
  const offsetIdx = hasGroupsObj ? args.length - 3 : args.length - 2;
  const captures = args.slice(1, Math.max(1, offsetIdx));

  // Never expand `$'` or `` $` `` (SillyTavern does not expand them, and JS code inside `<script>`
  // routinely contains `'$'` which otherwise splices post-match text across string literals!).
  // Inside `<script>...</script>` spans, also keep `$&` literal (e.g. `replace(..., '\\$&')`),
  // while keeping `$&` expansion outside `<script>` spans so `<details>...$&...</details>` works.
  const expandSpan = (span: string, isScriptSpan: boolean): string => {
    const withDollars = span.replace(
      /\$(\$|&|<([^>]+)>|(\d{1,2}))/g,
      (fullTok, tok: string, namedGroup?: string, digits?: string) => {
        if (tok === "$") return "$";
        if (tok === "&") {
          return isScriptSpan ? fullTok : trimmedMatched;
        }
        if (namedGroup !== undefined) {
          if (groupsObj && Object.prototype.hasOwnProperty.call(groupsObj, namedGroup)) {
            const val = groupsObj[namedGroup];
            return val !== undefined && val !== null
              ? stripDisplayTrimStrings(String(val), activeTrims)
              : "";
          }
          return isScriptSpan ? fullTok : "";
        }
        if (digits !== undefined) {
          const twoDigit = Number(digits);
          if (twoDigit >= 1 && twoDigit <= captures.length) {
            const cap = captures[twoDigit - 1];
            return cap !== undefined && cap !== null
              ? stripDisplayTrimStrings(String(cap), activeTrims)
              : "";
          }
          if (digits.length === 2) {
            const firstDigit = Number(digits[0]);
            if (firstDigit >= 1 && firstDigit <= captures.length) {
              const cap = captures[firstDigit - 1];
              const val =
                cap !== undefined && cap !== null
                  ? stripDisplayTrimStrings(String(cap), activeTrims)
                  : "";
              return `${val}${digits[1]}`;
            }
          }
          return fullTok;
        }
        return fullTok;
      },
    );
    if (!withDollars.includes(ELAINA_MATCH_MACRO_SENTINEL)) {
      return withDollars;
    }
    return withDollars.split(ELAINA_MATCH_MACRO_SENTINEL).join(trimmedMatched);
  };

  if (!/<script\b/i.test(normalizedReplace)) {
    return expandMvuCbsMacros(expandSpan(normalizedReplace, false), statData, charName, userName);
  }

  const scriptSpanRe = /<script\b[^>]*>[\s\S]*?<\/script\s*>/gi;
  let out = "";
  let cursor = 0;
  let m: RegExpExecArray | null;
  while ((m = scriptSpanRe.exec(normalizedReplace)) !== null) {
    if (m.index > cursor) {
      out += expandSpan(normalizedReplace.slice(cursor, m.index), false);
    }
    out += expandSpan(m[0], true);
    cursor = m.index + m[0].length;
  }
  if (cursor < normalizedReplace.length) {
    out += expandSpan(normalizedReplace.slice(cursor), false);
  }
  return expandMvuCbsMacros(out, statData, charName, userName);
}

/**
 * Single-match replacement helper (used for synthetic `<StatusPlaceHolderImpl/>` instantiation).
 */
export function applyDisplayRegexReplacement(
  fullMatch: string,
  singleRe: RegExp,
  replaceString: string | null | undefined,
  trimStrings?: string[] | null,
  charName?: string,
  userName?: string,
  statData?: Record<string, unknown> | null,
): string {
  return fullMatch.replace(singleRe, (...args: unknown[]) =>
    formatDisplayRegexCallbackArgs(
      args,
      replaceString,
      trimStrings,
      charName,
      userName,
      statData,
    ),
  );
}

const HTML_ENCODED_JS_OPERATOR_RE = /&(?:amp;(?=&amp;|=)|lt;=|gt;=)/;

function stripJsQuotedAndCommentSpans(source: string): string {
  const out: string[] = [];
  const len = source.length;
  let i = 0;
  while (i < len) {
    const ch = source[i];
    const next = i + 1 < len ? source[i + 1] : "";
    if (ch === "/" && next === "/") {
      i += 2;
      while (i < len && source[i] !== "\n" && source[i] !== "\r") i += 1;
      out.push(" ");
      continue;
    }
    if (ch === "/" && next === "*") {
      i += 2;
      while (i + 1 < len && !(source[i] === "*" && source[i + 1] === "/")) i += 1;
      i = i + 1 < len ? i + 2 : len;
      out.push(" ");
      continue;
    }
    if (ch === "'" || ch === '"' || ch === "`") {
      const quote = ch;
      i += 1;
      while (i < len) {
        if (source[i] === "\\") {
          i += 2;
          continue;
        }
        if (source[i] === quote) {
          i += 1;
          break;
        }
        if (quote !== "`" && (source[i] === "\n" || source[i] === "\r")) break;
        i += 1;
      }
      out.push('""');
      continue;
    }
    out.push(ch);
    i += 1;
  }
  return out.join("");
}

/**
 * Decodes HTML entities inside a `<script>` body ONLY when HTML-encoded JS operators
 * (`&amp;&amp;`, `&amp;=`, `&lt;=`, `&gt;=`) appear in code outside string literals/comments
 * (matching SillyTavern's fenced ` ```html ` `<pre><code>.textContent` decoding, e.g. `掌中仙`).
 */
export function decodeHtmlEncodedJsScript(scriptBody: string): string {
  if (!scriptBody || !HTML_ENCODED_JS_OPERATOR_RE.test(scriptBody)) return scriptBody;
  if (!HTML_ENCODED_JS_OPERATOR_RE.test(stripJsQuotedAndCommentSpans(scriptBody))) {
    return scriptBody;
  }
  return scriptBody
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&#0*39;|&apos;/g, "'")
    .replace(/&amp;/g, "&");
}

/**
 * Unescapes HTML-encoded `<script>` tag bodies inside an extracted HTML widget fragment
 * without altering normal HTML text or valid JS string literals containing HTML entities.
 */
export function decodeHtmlEncodedScriptTagsInHtml(html: string): string {
  if (!html || !/<script\b/i.test(html) || !HTML_ENCODED_JS_OPERATOR_RE.test(html)) return html;
  return html.replace(
    /(<script\b[^>]*>)([\s\S]*?)(<\/script\s*>)/gi,
    (_full, openTag: string, body: string, closeTag: string) =>
      `${openTag}${decodeHtmlEncodedJsScript(body)}${closeTag}`,
  );
}

export function unwrapHtmlCodeFence(raw: string): string {
  const trimmed = raw.trim();
  const wrappedFenceMatch = trimmed.match(
    /^<([a-zA-Z][a-zA-Z0-9_-]*)(?:\s[^>]*)?>\s*```(?:html|htm|xml)?[ \t]*\r?\n([\s\S]*?)\r?\n?```\s*<\/\1\s*>$/i,
  );
  if (wrappedFenceMatch) {
    return decodeHtmlEncodedScriptTagsInHtml(wrappedFenceMatch[2].trim());
  }
  const fenceMatch = trimmed.match(/^```(?:html|htm|xml)?[ \t]*\r?\n([\s\S]*?)\r?\n?```$/i);
  if (fenceMatch) {
    return decodeHtmlEncodedScriptTagsInHtml(fenceMatch[1].trim());
  }
  return decodeHtmlEncodedScriptTagsInHtml(trimmed);
}

/**
 * Splits a prose-preserving status regex template (e.g. `"$1\n\n```\n<!DOCTYPE html>...\n```"`)
 * into its preserved prose prefix/suffix templates and its embedded HTML widget template so
 * status hoisting extracts ONLY the HTML block and returns the preserved prose to `working`.
 */
function splitProsePreservingStatusTemplate(
  replaceString: string | null | undefined,
): { proseTemplate: string; htmlTemplate: string } | null {
  const tpl = replaceString ?? "";
  if (!tpl) return null;
  const backrefRe = /(?:\$(?:&|\d{1,2}|<[^>]+>)|\{\{match\}\})/i;

  const tryExtract = (match: RegExpExecArray | null) => {
    if (!match || typeof match.index !== "number") return null;
    const htmlTemplate = match[0];
    const before = tpl.slice(0, match.index);
    const after = tpl.slice(match.index + htmlTemplate.length);
    const proseTemplate = `${before}${after}`;
    if (!proseTemplate.trim() || !backrefRe.test(proseTemplate)) return null;
    if (!isHtmlUiString(htmlTemplate)) return null;
    return { proseTemplate, htmlTemplate };
  };

  // 1. Optional custom-tag-wrapped or bare fenced HTML block.
  const fencedRe =
    /(?:<([a-zA-Z][a-zA-Z0-9_-]*)(?:\s[^>]*)?>\s*)?```(?:html|htm|xml)?[ \t]*\r?\n[\s\S]*?\r?\n?```(?:\s*<\/\1\s*>)?/i;
  const fencedHit = tryExtract(fencedRe.exec(tpl));
  if (fencedHit) return fencedHit;

  // 2. Full `<!DOCTYPE html>...</html>` or `<html>...</html>` document.
  const docRe = /(?:<!DOCTYPE\s+html\b[^>]*>\s*)?<html\b[^>]*>[\s\S]*?<\/html\s*>/i;
  const docHit = tryExtract(docRe.exec(tpl));
  if (docHit) return docHit;

  // 3. Leading prose backreference followed by a `<style>`/`<div>`/`<section>`/`<table>`/`<details>` HTML block.
  const trailingBlockMatch = tpl.match(
    /^([\s\S]*?(?:\$(?:&|\d{1,2}|<[^>]+>)|\{\{match\}\})[^\n<]*\r?\n+)((?:<style\b[^>]*>[\s\S]*?<\/style>\s*)*<(?:div|section|table|details)\b[\s\S]*)$/i,
  );
  if (trailingBlockMatch) {
    const proseTemplate = trailingBlockMatch[1];
    const htmlTemplate = trailingBlockMatch[2];
    if (proseTemplate.trim() && isHtmlUiString(htmlTemplate)) {
      return { proseTemplate, htmlTemplate };
    }
  }

  return null;
}

// ── Script & HTML Classifiers ───────────────────────────────────────────────────────────────

export function isFullHtmlWidgetString(replaceString: string): boolean {
  const lower = (replaceString ?? "").toLowerCase();
  return (
    lower.includes("<!doctype") ||
    lower.includes("<html") ||
    lower.includes("<script") ||
    lower.includes("<style") ||
    lower.includes("<iframe") ||
    lower.includes("```html") ||
    lower.includes("```htm")
  );
}

export function isInlineImageHtmlString(replaceString: string): boolean {
  const lower = (replaceString ?? "").toLowerCase();
  if (!lower.includes("<")) return false;
  return (
    /<img\b/i.test(lower) ||
    /role\s*=\s*["']img["']/i.test(lower) ||
    /background(?:-image)?\s*:[^;"']*url\(/i.test(lower) ||
    lower.includes("data:image/")
  );
}

export function isHtmlUiString(replaceString: string): boolean {
  const lower = (replaceString ?? "").toLowerCase();
  return (
    isFullHtmlWidgetString(replaceString) ||
    isInlineImageHtmlString(replaceString) ||
    lower.includes("<div") ||
    lower.includes("<table") ||
    lower.includes("<svg")
  );
}

/**
 * Returns true when an HTML fragment consists solely of `<style>...</style>` rules
 * (optionally wrapped in `<div hidden>...</div>` or empty containers) with no visible
 * markup or text—typical of shared-stylesheet presets like Hemini (`Hemini · 界面样式表`).
 */
export function isPureStylesheetFragment(raw: string): boolean {
  const s = (raw ?? "").trim();
  if (!/<style\b[^>]*>[\s\S]*?<\/style>/i.test(s)) return false;
  if (/<script\b|<iframe\b/i.test(s)) return false;
  const withoutStyles = s
    .replace(/<style\b[^>]*>[\s\S]*?<\/style>/gi, "")
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(/<\/?(?:div|span|section|style)\b[^>]*>/gi, "")
    .trim();
  return withoutStyles.length === 0;
}

export function extractRawStyleBodies(raw: string): string[] {
  const out: string[] = [];
  const re = /<style\b[^>]*>([\s\S]*?)<\/style>/gi;
  let m: RegExpExecArray | null;
  while ((m = re.exec(raw)) !== null) {
    const css = (m[1] ?? "").trim();
    if (css) out.push(css);
  }
  return out;
}

/**
 * Detects styled block/collapsible light-HTML regex outputs (e.g. TRANS-AM `<details class="transam-fold" style="...">`,
 * `<div class="transam-time-badge" style="...">`, `<details class="tw-fold">`, styled `<table>`) that do not carry
 * a `<style>` tag yet must NOT be flattened into bare text by `parseTheaterInlineRuns`.
 */
export function isStyledLightHtmlBlockString(raw: string): boolean {
  const s = (raw || "").trim();
  if (!s.includes("<")) return false;
  if (/<details\b/i.test(s) && /<summary\b/i.test(s)) return true;
  if (/<table\b[^>]*>/i.test(s) && /<tr\b/i.test(s)) return true;
  if (
    /<(?:div|section|article|aside|header|footer|blockquote)\b[^>]*(?:style\s*=|class\s*=)/i.test(s) &&
    /<\/(?:div|section|article|aside|header|footer|blockquote)>/i.test(s)
  ) {
    return true;
  }
  return false;
}

export function isStatusWidgetPlaceholderScript(script: TheaterDisplayRegexScriptLike): boolean {
  const cleanedFind = stripRegexLookarounds(script.findRegex ?? "").toLowerCase();
  const combined = `${script.name ?? ""} ${cleanedFind}`.toLowerCase();
  const replLower = (script.replaceString ?? "").toLowerCase();
  const hasHtml =
    isFullHtmlWidgetString(script.replaceString) ||
    replLower.includes("<div") ||
    replLower.includes("<table") ||
    replLower.includes("<svg");
  return (
    hasHtml &&
    (combined.includes("statusplaceholderimpl") ||
      combined.includes("updatevariable") ||
      combined.includes("状态栏") ||
      combined.includes("状态面板") ||
      combined.includes("statusbar") ||
      combined.includes("status_bar"))
  );
}

export function looksLikeStatusScript(script: TheaterDisplayRegexScriptLike): boolean {
  const findLower = stripRegexLookarounds(script.findRegex ?? "").toLowerCase();
  const combined = `${script.name ?? ""} ${findLower}`.toLowerCase();
  const isExplicitStatusTag =
    findLower.includes("statusplaceholderimpl") ||
    findLower.includes("status_bar") ||
    findLower.includes("statusbar") ||
    findLower.includes("状态栏");
  if (!isExplicitStatusTag && /插图|图库|gallery|\bcg\b/i.test(combined)) {
    return false;
  }
  return (
    combined.includes("statusplaceholderimpl") ||
    combined.includes("状态栏") ||
    combined.includes("状态面板") ||
    combined.includes("statusbar") ||
    combined.includes("status_bar")
  );
}

export function isMvuVariableUpdateDebugScript(script: TheaterDisplayRegexScriptLike): boolean {
  const nameLower = (script.name ?? "").toLowerCase();
  const findLower = stripRegexLookarounds(script.findRegex ?? "").toLowerCase();
  if (findLower.includes("statusplaceholderimpl")) return false;
  const targetsUpdateTag =
    /<\s*\(?\s*[a-z0-9_-]*update(?:\(\?:)?variable|<[a-z0-9_-]*jsonpatch\b/i.test(findLower) ||
    findLower.includes("update(?:variable)?") ||
    findLower.includes("updatevariable") ||
    findLower.includes("jsonpatch");
  if (!targetsUpdateTag) return false;
  return (
    nameLower.includes("变量更新") ||
    nameLower.includes("updatevariable") ||
    !looksLikeStatusScript(script)
  );
}

/**
 * Returns true when an HTML fragment is pure HTML+CSS with zero executable scripts, inline
 * event handlers, dangerous SVG/embed elements, or Vue template directives — even if it declares
 * external `@import` / `<link rel="stylesheet">` web fonts (safe to render in Shadow DOM with
 * local font fallback, e.g. in Canvas Stream history or iframe-budget-exhausted status slots).
 */
export function isStaticCssOnlyHtmlMarkup(html: string): boolean {
  const lower = (html ?? "").toLowerCase();
  if (!lower.trim()) return false;
  if (
    /<(?:script|iframe|object|embed|foreignobject|use|set|animate|animatemotion|animatetransform|handler|listener)\b/i.test(
      lower,
    )
  ) {
    return false;
  }
  if (/\son[a-z]{2,20}\s*=/i.test(lower)) return false;
  const controlNormalized = lower
    .replace(/&#x?[0-9a-f]+;?/gi, "")
    .replace(/[\u0000-\u0020\u007f]+/g, "");
  if (/(?:javascript|vbscript):|data:(?:text\/html|image\/svg\+xml)/i.test(controlNormalized)) {
    return false;
  }
  if (/\b(?:v-if|v-for|v-model|@click|:class|:style)=/i.test(lower)) return false;
  return true;
}

export function isStaticLightHtmlMarkup(html: string): boolean {
  if (!isStaticCssOnlyHtmlMarkup(html)) return false;
  const lower = (html ?? "").toLowerCase();
  // Route active-turn cards declaring external WebFont/CSS `@import` or `<link rel="stylesheet">`
  // into the isolated `elaina-sandbox` iframe so `/proxy` handles external assets cleanly.
  if (/@import\s+(?:url\s*\(|["'])/i.test(lower)) return false;
  if (/<link\b[^>]*rel\s*=\s*["']?stylesheet/i.test(lower)) return false;
  return true;
}

export function scriptProducesHtmlSkinWidget(
  script: TheaterDisplayRegexScriptLike,
  includePureStylesheets = false,
): boolean {
  if (!script?.enabled || !script.markdownOnly || !script.findRegex?.trim()) return false;
  if (script.promptOnly && !script.markdownOnly) return false;
  if (
    script.placement &&
    script.placement.length > 0 &&
    !script.placement.includes("ai_output")
  ) {
    return false;
  }
  // In `auto` mode, never treat pure shared-stylesheet injection helpers (e.g. Hemini
  // `<div hidden><style>`) as conflicting full-page skins so companion widgets keep their CSS.
  // When user explicitly selects `hide` ("仅卡内前端"), pass `includePureStylesheets = true`
  // so preset stylesheets are suppressed as well.
  if (!includePureStylesheets && isPureStylesheetFragment(script.replaceString)) return false;
  return isFullHtmlWidgetString(script.replaceString);
}

// ── Static Light-HTML Normalization & Prose/HTML Segmentation ───────────────────────────────

function escapeHtmlText(raw: string): string {
  return raw
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

const LIGHT_HTML_BLOCK_TAG_RE =
  /^<\/?(?:div|p|section|article|aside|header|footer|nav|details|summary|table|thead|tbody|tfoot|tr|td|th|ul|ol|li|blockquote|pre|h[1-6]|hr|br|style|script|dl|dt|dd|figure|figcaption|form|fieldset)\b/i;

const LIGHT_HTML_CONTAINER_TAG_RE =
  /<(\/?)(div|p|section|article|aside|header|footer|nav|details|table|thead|tbody|tfoot|tr|td|th|ul|ol|li|blockquote|dl|dt|dd|figure|figcaption|form|fieldset)\b((?:"[^"]*"|'[^']*'|[^>"'])*)>/gi;

const LIGHT_HTML_HR_RE = /^[ \t]*(?:---+|\*\*\*+|___+)[ \t]*$/;
const LIGHT_HTML_HEADING_RE = /^[ \t]*(#{1,6})[ \t]+(.+?)(?:[ \t]+#+)?[ \t]*$/;
const LIGHT_HTML_UL_RE = /^[ \t]*[-*+][ \t]+(.+)$/;
const LIGHT_HTML_OL_RE = /^[ \t]*\d+\.[ \t]+(.+)$/;
const LIGHT_HTML_BQ_RE = /^[ \t]*>[ \t]?(.*)$/;
const LIGHT_HTML_ANY_BLOCK_MD_RE =
  /^[ \t]*(?:>|(?:---+|\*\*\*+|___+)[ \t]*$|#{1,6}[ \t]+\S|(?:[-*+]|\d+\.)[ \t]+\S)/m;

function hasLightHtmlMarkdownTokens(raw: string): boolean {
  return (
    raw.includes("```") ||
    raw.includes("**") ||
    raw.includes("~~") ||
    raw.includes("`") ||
    raw.includes("*") ||
    LIGHT_HTML_ANY_BLOCK_MD_RE.test(raw)
  );
}

function convertBlockMarkdownLinesInLightHtml(
  source: string,
  wrapBareProse: boolean,
): string {
  const hasBlockMd = LIGHT_HTML_ANY_BLOCK_MD_RE.test(source);
  if (!hasBlockMd && !wrapBareProse) return source;

  const rawLines = source.split(/\r?\n/);
  // If a protected `<summary>` token shares a line with trailing body content
  // (e.g. `<summary>标题</summary>### 小节`), split so the body content is parsed as a block line.
  const lines: string[] = [];
  for (const rawLine of rawLines) {
    const splitSummary = rawLine.match(/^([ \t]*@@ELAINA_LHTML_SUMMARY_\d+@@)[ \t]*(\S.*)$/);
    if (splitSummary) {
      lines.push(splitSummary[1]);
      lines.push(splitSummary[2]);
    } else {
      lines.push(rawLine);
    }
  }

  const outLines: string[] = [];
  let quoteBuf: string[] = [];
  let listKind: "ul" | "ol" | null = null;
  let listBuf: string[] = [];
  let paraBuf: string[] = [];
  let inTag = false;
  let attrQuote: string | null = null;
  let htmlContainerDepth = 0;

  const advanceHtmlState = (text: string) => {
    for (let i = 0; i < text.length; i++) {
      const ch = text[i];
      if (inTag) {
        if (attrQuote) {
          if (ch === attrQuote) attrQuote = null;
        } else if (ch === '"' || ch === "'") {
          attrQuote = ch;
        } else if (ch === ">") {
          inTag = false;
        }
      } else if (ch === "<" && i + 1 < text.length && /[a-zA-Z/!]/.test(text[i + 1])) {
        inTag = true;
      }
    }
    if (!inTag && text.includes("<")) {
      LIGHT_HTML_CONTAINER_TAG_RE.lastIndex = 0;
      let m: RegExpExecArray | null;
      while ((m = LIGHT_HTML_CONTAINER_TAG_RE.exec(text)) !== null) {
        const isClose = m[1] === "/";
        const attrs = m[3] || "";
        const isSelfClosing = !isClose && /\/\s*$/.test(attrs);
        if (isClose) {
          htmlContainerDepth = Math.max(0, htmlContainerDepth - 1);
        } else if (!isSelfClosing) {
          htmlContainerDepth += 1;
        }
      }
    }
  };

  const flushQuotes = () => {
    if (quoteBuf.length === 0) return;
    let start = 0;
    let end = quoteBuf.length;
    while (start < end && !quoteBuf[start].trim()) start += 1;
    while (end > start && !quoteBuf[end - 1].trim()) end -= 1;
    if (start < end) {
      outLines.push(
        `<blockquote class="elaina-md-blockquote">${quoteBuf.slice(start, end).join("<br>")}</blockquote>`,
      );
    }
    quoteBuf = [];
  };

  const flushList = () => {
    if (!listKind || listBuf.length === 0) {
      listKind = null;
      listBuf = [];
      return;
    }
    const itemsHtml = listBuf.map((item) => `<li>${item}</li>`).join("");
    if (listKind === "ul") {
      outLines.push(`<ul class="elaina-md-list">${itemsHtml}</ul>`);
    } else {
      outLines.push(`<ol class="elaina-md-list elaina-md-olist">${itemsHtml}</ol>`);
    }
    listKind = null;
    listBuf = [];
  };

  const flushPara = () => {
    if (paraBuf.length === 0) return;
    outLines.push(`<p class="elaina-md-p">${paraBuf.join("<br>")}</p>`);
    paraBuf = [];
  };

  const flushAllBlocks = () => {
    flushQuotes();
    flushList();
    flushPara();
  };

  const isHtmlOrProtectedLine = (trimmed: string): boolean =>
    LIGHT_HTML_BLOCK_TAG_RE.test(trimmed) ||
    /^@@ELAINA_LHTML_(?:KEEP|SUMMARY)_\d+@@/.test(trimmed) ||
    /^<!--/.test(trimmed);

  for (const line of lines) {
    const trimmed = line.trim();

    if (inTag) {
      flushAllBlocks();
      outLines.push(line);
      advanceHtmlState(line);
      continue;
    }

    if (!trimmed) {
      flushAllBlocks();
      outLines.push(line);
      continue;
    }

    // 1. Horizontal rule (`---`, `***`, `___`)
    if (LIGHT_HTML_HR_RE.test(line)) {
      flushAllBlocks();
      outLines.push('<hr class="elaina-md-hr" />');
      continue;
    }

    // 2. ATX headings (`#`..`######` followed by whitespace)
    const headingMatch = line.match(LIGHT_HTML_HEADING_RE);
    if (headingMatch) {
      flushAllBlocks();
      const level = headingMatch[1].length;
      const content = headingMatch[2].trim();
      outLines.push(
        `<h${level} class="elaina-md-heading elaina-md-h${level}">${content}</h${level}>`,
      );
      advanceHtmlState(content);
      continue;
    }

    // 3. Blockquotes (`> ...`)
    const bqMatch = line.match(LIGHT_HTML_BQ_RE);
    if (bqMatch) {
      flushList();
      flushPara();
      const innerLine = bqMatch[1] ?? "";
      quoteBuf.push(innerLine);
      advanceHtmlState(innerLine);
      continue;
    }

    // 4. Unordered lists (`- `, `* `, `+ `)
    const ulMatch = line.match(LIGHT_HTML_UL_RE);
    if (ulMatch) {
      flushQuotes();
      flushPara();
      if (listKind && listKind !== "ul") flushList();
      listKind = "ul";
      const itemText = ulMatch[1].trim();
      listBuf.push(itemText);
      advanceHtmlState(itemText);
      continue;
    }

    // 5. Ordered lists (`1. `)
    const olMatch = line.match(LIGHT_HTML_OL_RE);
    if (olMatch) {
      flushQuotes();
      flushPara();
      if (listKind && listKind !== "ol") flushList();
      listKind = "ol";
      const itemText = olMatch[1].trim();
      listBuf.push(itemText);
      advanceHtmlState(itemText);
      continue;
    }

    // 6. Bare prose lines inside `<details>` (or block-Markdown bodies) outside HTML containers
    if (wrapBareProse && htmlContainerDepth === 0 && !isHtmlOrProtectedLine(trimmed)) {
      flushQuotes();
      flushList();
      paraBuf.push(trimmed);
      advanceHtmlState(trimmed);
      continue;
    }

    // 7. Existing HTML block lines / protected tokens / content inside HTML containers
    flushAllBlocks();
    outLines.push(line);
    advanceHtmlState(line);
  }
  flushAllBlocks();

  return outLines.join("\n");
}

/**
 * Normalizes bounded single-line LLM bold typos with stray inner horizontal spaces
 * (e.g. `** \`...\`**`, `** 标题**`, `**标题 **`, `** \`标题\` **`, `** 标题 **`) while
 * strictly preserving inline code spans, multi-line boundaries, empty `** **`, and math
 * exponentiation (`2 ** 3 ** 4`, `a ** b ** c`).
 */
function normalizeBoundedBoldLineSpaces(line: string, protectBackticks: boolean): string {
  if (!line || !line.includes("**")) return line;
  let out = "";
  let i = 0;
  const len = line.length;

  while (i < len) {
    if (protectBackticks && line[i] === "`") {
      const closeTick = line.indexOf("`", i + 1);
      if (closeTick !== -1) {
        out += line.slice(i, closeTick + 1);
        i = closeTick + 1;
        continue;
      }
    }

    if (line[i] === "*" && line[i + 1] === "*") {
      const prevIsStar = i > 0 && line[i - 1] === "*";
      const nextIsStar = i + 2 < len && line[i + 2] === "*";
      if (prevIsStar || nextIsStar) {
        let j = i;
        while (j < len && line[j] === "*") j += 1;
        out += line.slice(i, j);
        i = j;
        continue;
      }

      // Find matching standalone `**` on the same line (skipping inline backticks when requested
      // and aborting if an unmatched single `*` appears outside code).
      let closeIdx = -1;
      let scan = i + 2;
      let abortedBySingleStar = false;
      while (scan < len) {
        if (protectBackticks && line[scan] === "`") {
          const tickEnd = line.indexOf("`", scan + 1);
          if (tickEnd !== -1) {
            scan = tickEnd + 1;
            continue;
          }
        }
        if (line[scan] === "*") {
          if (
            scan + 1 < len &&
            line[scan + 1] === "*" &&
            (scan + 2 >= len || line[scan + 2] !== "*")
          ) {
            closeIdx = scan;
            break;
          }
          abortedBySingleStar = true;
          break;
        }
        scan += 1;
      }

      if (closeIdx !== -1 && !abortedBySingleStar) {
        const inner = line.slice(i + 2, closeIdx);
        const trimmed = inner.trim();
        const hasLeading = /^[ \t]+/.test(inner);
        const hasTrailing = /[ \t]+$/.test(inner);

        if (trimmed.length > 0 && !hasLeading && !hasTrailing) {
          // Already valid `**...**`
          out += line.slice(i, closeIdx + 2);
          i = closeIdx + 2;
          continue;
        }

        if (trimmed.length > 0 && (hasLeading || hasTrailing)) {
          const isAsymmetric = hasLeading !== hasTrailing;
          const wrapsInlineCode =
            /^`[^`\n]+`$/.test(trimmed) ||
            /^@@ELAINA_LHTML_(?:ICODE|CODE)_\d+@@$/.test(trimmed);
          const hasCjk = /[\u4E00-\u9FFF]/.test(trimmed);
          const flankedByAlnumBothSides =
            /[A-Za-z0-9][ \t]*$/.test(line.slice(0, i)) &&
            /^[ \t]*[A-Za-z0-9]/.test(line.slice(closeIdx + 2));

          if (isAsymmetric || ((wrapsInlineCode || hasCjk) && !flankedByAlnumBothSides)) {
            out += `**${trimmed}**`;
            i = closeIdx + 2;
            continue;
          }
        }
      }

      out += "**";
      i += 2;
      continue;
    }

    out += line[i];
    i += 1;
  }

  return out;
}

/**
 * Canonical single-line bounded bold-whitespace normalizer shared by plain-prose
 * (`theaterRichText.ts`) and light-HTML (`theaterDisplayRegex.ts`) pipelines.
 *
 * Tolerates bounded LLM bold typos with stray inner horizontal spaces
 * (e.g. `** \`...\`**`, `** 标题**`, `**标题 **`, `** 标题 **`) while strictly
 * preserving inline/fenced code spans, multi-line isolation, empty `** **`, and
 * math exponentiation (`2 ** 3 ** 4`, `a ** b ** c`).
 */
export function normalizeBoundedBoldWhitespace(
  text: string,
  options?: { protectBackticks?: boolean },
): string {
  if (!text || !text.includes("**")) return text;
  const protectBackticks = options?.protectBackticks ?? true;

  const lines = text.split("\n");
  let inFence = false;
  const bounded = lines
    .map((line) => {
      if (protectBackticks && /^[ \t]*```/.test(line)) {
        inFence = !inFence;
        return line;
      }
      if (protectBackticks && inFence) {
        return line;
      }
      return normalizeBoundedBoldLineSpaces(line, protectBackticks);
    })
    .join("\n");

  const protectedOrValidBoldRe = protectBackticks
    ? /```[\s\S]*?(?:```|$)|`[^`\n]+`|\*\*\*(?!\s)[^*\n]+?(?<!\s)\*\*\*|\*\*(?!\s)[^*\n]+?(?<!\s)\*\*/g
    : /\*\*\*(?!\s)[^*\n]+?(?<!\s)\*\*\*|\*\*(?!\s)[^*\n]+?(?<!\s)\*\*/g;

  let out = "";
  let cursor = 0;
  let m: RegExpExecArray | null;
  while ((m = protectedOrValidBoldRe.exec(bounded)) !== null) {
    let gap = bounded.slice(cursor, m.index).replace(/(?<!\*)\*\*[ \t]+\*\*(?!\*)/g, " ");
    if (m[0].startsWith("**") && !m[0].startsWith("***")) {
      gap = gap.replace(/(?<!\*)\*\*[ \t]+$/, "");
    }
    out += gap + m[0];
    cursor = m.index + m[0].length;
  }
  out += bounded.slice(cursor).replace(/(?<!\*)\*\*[ \t]+\*\*(?!\*)/g, " ");
  return out;
}

function stripRedundantHeadingBold(rawHeading: string): string {
  let inner = rawHeading.trim();
  if (!inner) return "";
  const outerBoldMatch = inner.match(/^\*\*(?!\*)([\s\S]+?)(?<!\*)\*\*$/);
  if (outerBoldMatch) {
    const candidate = outerBoldMatch[1].trim();
    if (candidate && !candidate.includes("**")) {
      inner = candidate;
    }
  }
  if (inner.includes("**")) {
    const parts = inner.split(/(`[^`\n]+`)/g);
    inner = parts
      .map((part, idx) =>
        idx % 2 === 1
          ? part
          : part.replace(/(?<!\*)\*\*(?!\*)([^*\n]+?)(?<!\*)\*\*(?!\*)/g, (_, b: string) =>
              b.trim(),
            ),
      )
      .join("")
      .trim();
  }
  return inner;
}

/**
 * Normalizes ATX Markdown headings (`#` through `######`) in plain prose into clean
 * single-wrapped `**Heading**` spans without ever double-wrapping `### **标题**`
 * into `****标题****`, while leaving fenced code blocks untouched.
 */
export function normalizePlainProseAtxHeadings(segment: string): string {
  if (!segment || !segment.includes("#")) return segment;
  const lines = segment.split("\n");
  let inFence = false;
  let changed = false;

  const out = lines.map((line) => {
    if (/^[ \t]*```/.test(line)) {
      inFence = !inFence;
      return line;
    }
    if (inFence) return line;
    const m = line.match(/^(#{1,6})[ \t]+([^\n]+)$/);
    if (!m) return line;
    const cleaned = stripRedundantHeadingBold(m[2]);
    if (!cleaned) return line;
    changed = true;
    return `**${cleaned}**`;
  });

  return changed ? out.join("\n") : segment;
}

function convertInlineMarkdownInLightHtmlSegment(text: string): string {
  const normalized = normalizeBoundedBoldWhitespace(text, { protectBackticks: false });
  return normalized
    .replace(/\*\*\*(?!\s)([^*\n]+?(?<!\s))\*\*\*/g, "<strong><em>$1</em></strong>")
    .replace(/\*\*(?!\s)([^*\n]+?(?<!\s))\*\*/g, "<strong>$1</strong>")
    .replace(/~~([^~\n]+?)~~/g, "<del>$1</del>")
    .replace(
      /(^|[\s\u4E00-\u9FFF，。！？、；：“”「」『』【】（）()])\*([^*\s\n](?:[^*\n]*?[^*\s\n])?)\*(?=$|[\s\u4E00-\u9FFF，。！？、；：“”「」『』【】（）()])/g,
      "$1<em>$2</em>",
    );
}

function convertMarkdownInsideLightHtmlBody(
  body: string,
  options?: { isDetailsInner?: boolean },
): string {
  if (!body) return body;
  const preserved: string[] = [];
  const stash = (fragment: string) => {
    const idx = preserved.length;
    preserved.push(fragment);
    return `@@ELAINA_LHTML_KEEP_${idx}@@`;
  };
  const summaryPreserved: string[] = [];
  const stashSummary = (fragment: string) => {
    const idx = summaryPreserved.length;
    summaryPreserved.push(fragment);
    return `@@ELAINA_LHTML_SUMMARY_${idx}@@`;
  };
  const inlineCodes: string[] = [];
  const stashInlineCode = (fragment: string) => {
    const idx = inlineCodes.length;
    inlineCodes.push(fragment);
    return `@@ELAINA_LHTML_ICODE_${idx}@@`;
  };

  // Protect existing `<style>`, `<script>`, `<pre>`, `<code>` blocks from Markdown transforms.
  let working = body.replace(
    /<(style|script|pre|code)\b[^>]*>[\s\S]*?<\/\1\s*>/gi,
    (m) => stash(m),
  );

  // Convert Markdown fenced code blocks (```` ```...``` ````) into styled `<pre><code>` blocks.
  if (working.includes("```")) {
    working = working.replace(
      /```([a-zA-Z0-9_+-]*)[ \t]*\r?\n([\s\S]*?)(?:\r?\n?```|$)/g,
      (_m, _lang: string, codeBody: string) => {
        const cleaned = (codeBody ?? "").replace(/\r\n?/g, "\n").replace(/\n$/, "");
        return stash(
          `<pre class="elaina-md-codeblock"><code>${escapeHtmlText(cleaned)}</code></pre>`,
        );
      },
    );
  }

  // Protect `<summary>...</summary>` from block-level Markdown transforms (headings/hr/lists/p)
  // while restoring it before the inline pass so inline `**`/`*`/code inside `<summary>` still renders.
  if (/<summary\b/i.test(working)) {
    working = working.replace(
      /<summary\b[^>]*>[\s\S]*?<\/summary\s*>/gi,
      (m) => stashSummary(m),
    );
  }

  // Convert block-level Markdown (`---`/`***`/`___`, `#`..`######`, `-`/`*`/`+`, `1.`, `> `)
  // and wrap bare prose lines inside `<details>` (or block-Markdown bodies with blank-line paragraphs).
  const hasBlockMd = LIGHT_HTML_ANY_BLOCK_MD_RE.test(working);
  const wrapBareProse =
    Boolean(options?.isDetailsInner) ||
    (hasBlockMd && /\r?\n[ \t]*\r?\n/.test(working));
  if (hasBlockMd || wrapBareProse) {
    working = convertBlockMarkdownLinesInLightHtml(working, wrapBareProse);
  }

  if (summaryPreserved.length > 0) {
    working = working.replace(
      /@@ELAINA_LHTML_SUMMARY_(\d+)@@/g,
      (_m, idx: string) => summaryPreserved[Number(idx)] ?? "",
    );
  }

  // Convert inline backtick code first and stash with a non-tag placeholder so `**`/`*`/`~~`
  // inside backticks are untouched while outer `**...`code`...**` spans cleanly across it.
  if (working.includes("`")) {
    working = working
      .split(/(<[^>]+>|@@ELAINA_LHTML_KEEP_\d+@@)/g)
      .map((part) => {
        if (!part || part.startsWith("<") || part.startsWith("@@ELAINA_LHTML_KEEP_")) {
          return part;
        }
        return part.replace(/`([^`\n]+?)`/g, (_m, codeText: string) =>
          stashInlineCode(`<code class="elaina-md-inline-code">${escapeHtmlText(codeText)}</code>`),
        );
      })
      .join("");
  }

  // Convert inline Markdown (`***...***`, `**...**`, `~~...~~`, CJK/space-bounded `*...*`),
  // including `**` pairs spanning across inline HTML tags (e.g. `**<span style="...">“调剂”</span>**`).
  if (working.includes("**") || working.includes("~~") || working.includes("*")) {
    const parts = working.split(/(<[^>]+>|@@ELAINA_LHTML_KEEP_\d+@@)/g);
    let crossBoldOpen = false;

    const hasClosingCrossBoldAhead = (startIdx: number): boolean => {
      for (let j = startIdx; j < parts.length; j++) {
        const p = parts[j];
        if (!p) continue;
        if (p.startsWith("@@ELAINA_LHTML_KEEP_")) return false;
        if (p.startsWith("<")) {
          if (LIGHT_HTML_BLOCK_TAG_RE.test(p)) return false;
          continue;
        }
        const nlIdx = p.indexOf("\n");
        const sameLine = nlIdx === -1 ? p : p.slice(0, nlIdx);
        if (sameLine.includes("**")) return true;
        if (nlIdx !== -1) return false;
      }
      return false;
    };

    for (let i = 0; i < parts.length; i++) {
      const part = parts[i];
      if (!part) continue;
      if (part.startsWith("<") || part.startsWith("@@ELAINA_LHTML_KEEP_")) {
        continue;
      }

      let prefix = "";
      let rest = part;

      if (crossBoldOpen) {
        const closeIdx = rest.indexOf("**");
        if (closeIdx !== -1) {
          const beforeClose = rest.slice(0, closeIdx);
          prefix = `${convertInlineMarkdownInLightHtmlSegment(beforeClose)}</strong>`;
          rest = rest.slice(closeIdx + 2);
          crossBoldOpen = false;
        } else {
          parts[i] = convertInlineMarkdownInLightHtmlSegment(rest);
          continue;
        }
      }

      let converted = convertInlineMarkdownInLightHtmlSegment(rest);
      const lastNl = converted.lastIndexOf("\n");
      const tailLine = lastNl === -1 ? converted : converted.slice(lastNl + 1);
      const strayBoldIdx = tailLine.lastIndexOf("**");
      if (strayBoldIdx !== -1 && hasClosingCrossBoldAhead(i + 1)) {
        const absIdx = lastNl === -1 ? strayBoldIdx : lastNl + 1 + strayBoldIdx;
        converted = `${converted.slice(0, absIdx)}<strong>${converted.slice(absIdx + 2)}`;
        crossBoldOpen = true;
      }

      parts[i] = prefix + converted;
    }

    working = parts.join("");
  }

  if (inlineCodes.length > 0) {
    working = working.replace(
      /@@ELAINA_LHTML_ICODE_(\d+)@@/g,
      (_m, idx: string) => inlineCodes[Number(idx)] ?? "",
    );
  }

  return working.replace(
    /@@ELAINA_LHTML_KEEP_(\d+)@@/g,
    (_m, idx: string) => preserved[Number(idx)] ?? "",
  );
}

/**
 * Safely renders plain Markdown inside parchment (`书卷`) `<details>` foldouts into sanitized
 * HTML (`elaina-md-*` headings, horizontal rules, lists, blockquotes, paragraphs, inline code,
 * bold/italic/strikethrough). Escapes ALL raw HTML tags and attributes so untrusted `<script>`
 * or inline event handlers can never execute.
 */
export function renderFoldoutMarkdownToSafeHtml(markdownText: string): string {
  if (!markdownText) return "";
  const normalized = markdownText.replace(/\r\n?/g, "\n");
  const fencedStashed: string[] = [];
  const inlineStashed: string[] = [];

  // 1. Stash fenced code blocks first so their contents are escaped once cleanly.
  let working = normalized.replace(
    /```([a-zA-Z0-9_+-]*)[ \t]*\n([\s\S]*?)(?:\n?```|$)/g,
    (_m, _lang: string, codeBody: string) => {
      const cleaned = (codeBody ?? "").replace(/\n$/, "");
      const idx = fencedStashed.length;
      fencedStashed.push(
        `<pre class="elaina-md-codeblock"><code>${escapeHtmlText(cleaned)}</code></pre>`,
      );
      return `@@ELAINA_LHTML_KEEP_${idx}@@`;
    },
  );

  // 2. Stash inline backtick code spans so their contents are escaped once cleanly while
  // allowing outer `** \`...\` **` bold wrappers to match across the placeholder.
  if (working.includes("`")) {
    working = working.replace(/`([^`\n]+?)`/g, (_m, codeText: string) => {
      const idx = inlineStashed.length;
      inlineStashed.push(
        `<code class="elaina-md-inline-code">${escapeHtmlText(codeText)}</code>`,
      );
      return `@@ELAINA_LHTML_ICODE_${idx}@@`;
    });
  }

  // 3. Escape all remaining raw HTML (`<script>`, `<img onerror=...>`, etc.) while keeping
  // line-start Markdown blockquote prefixes (`> `) intact for block parsing.
  working = escapeHtmlText(working).replace(/^([ \t]*)&gt;([ \t]?)/gm, "$1>$2");

  // 4. Run block + inline Markdown conversion on the fully escaped text.
  working = convertMarkdownInsideLightHtmlBody(working, { isDetailsInner: true });

  // 5. Restore pre-escaped inline code and fenced code blocks.
  if (inlineStashed.length > 0) {
    working = working.replace(
      /@@ELAINA_LHTML_ICODE_(\d+)@@/g,
      (_m, idx: string) => inlineStashed[Number(idx)] ?? "",
    );
  }
  if (fencedStashed.length > 0) {
    working = working.replace(
      /@@ELAINA_LHTML_KEEP_(\d+)@@/g,
      (_m, idx: string) => fencedStashed[Number(idx)] ?? "",
    );
  }
  return working;
}

const TOP_LEVEL_BLOCK_OPEN_RE =
  /<(details|table|div|section|blockquote|style)\b((?:"[^"]*"|'[^']*'|[^>"'])*)>/gi;

export function findBalancedBlockEnd(
  source: string,
  tagName: string,
  afterOpenIndex: number,
): number {
  const tagRe = new RegExp(
    `<(\\/?)${tagName}\\b((?:"[^"]*"|'[^']*'|[^>"'])*)>`,
    "gi",
  );
  tagRe.lastIndex = afterOpenIndex;
  let depth = 1;
  let m: RegExpExecArray | null;
  while ((m = tagRe.exec(source)) !== null) {
    const isClose = m[1] === "/";
    const attrs = m[2] || "";
    const isSelfClosing = !isClose && /\/\s*$/.test(attrs);
    if (isClose) {
      depth -= 1;
      if (depth === 0) {
        return m.index + m[0].length;
      }
    } else if (!isSelfClosing) {
      depth += 1;
    }
  }
  return -1;
}

/**
 * Normalizes static light-HTML fragments (`<details>` foldouts, inline-styled prose paragraphs,
 * light status cards):
 * 1. When a `<details>` element has no `<summary>` child, synthesizes a readable `<summary>`
 *    (`状态详情` for status/KV bodies, otherwise `展开附注`) to prevent Chromium's raw `► 详细信息`.
 * 2. Converts raw fenced Markdown blocks (```` ```...``` ````), blockquotes (`> ...`), inline code,
 *    and inline emphasis (`***`, `**`, `~~`, `*`) inside any static light-HTML fragment so raw
 *    Markdown syntax never leaks verbatim alongside inline `<span style="...">` regex highlights.
 */
export function normalizeStaticLightHtmlFragment(
  rawHtml: string,
  options?: { isStatusContext?: boolean },
): string {
  if (!rawHtml) {
    return rawHtml;
  }
  const hasDetails = /<details\b/i.test(rawHtml);
  const hasMdTokens = hasLightHtmlMarkdownTokens(rawHtml);
  if (!hasDetails && !hasMdTokens) {
    return rawHtml;
  }

  let out = rawHtml;
  const allowOuterMd = hasMdTokens && isStaticLightHtmlMarkup(out);
  if (hasDetails) {
    const openRe = /<details\b((?:"[^"]*"|'[^']*'|[^>"'])*)>/gi;
    let cursor = 0;
    let rebuilt = "";
    let match: RegExpExecArray | null;
    while ((match = openRe.exec(out)) !== null) {
      const openStart = match.index;
      const openEnd = openStart + match[0].length;
      const closeEnd = findBalancedBlockEnd(out, "details", openEnd);
      if (closeEnd === -1) {
        break;
      }
      const closeTagStart = out.lastIndexOf("</", closeEnd);
      const inner = out.slice(openEnd, closeTagStart);
      const hasSummary = /<summary\b/i.test(inner);
      const normalizedInner = convertMarkdownInsideLightHtmlBody(inner, {
        isDetailsInner: true,
      });
      let finalInner = normalizedInner;
      if (!hasSummary) {
        const kvLineCount = (inner.match(/^[^\n:：]{1,24}[:：]\s*\S+/gm) ?? []).length;
        const looksLikeStatus =
          Boolean(options?.isStatusContext) ||
          kvLineCount >= 2 ||
          /状态|好感|修为|穿搭|内心|位置|时间|地点|属性|HP|MP/i.test(inner);
        const label = looksLikeStatus ? "状态详情" : "展开附注";
        finalInner = `<summary class="elaina-auto-summary">${label}</summary>\n${normalizedInner.trimStart()}`;
      }
      const beforeChunk = out.slice(cursor, openStart);
      const normalizedBefore =
        allowOuterMd && hasLightHtmlMarkdownTokens(beforeChunk)
          ? convertMarkdownInsideLightHtmlBody(beforeChunk)
          : beforeChunk;
      rebuilt +=
        normalizedBefore +
        out.slice(openStart, openEnd) +
        finalInner +
        out.slice(closeTagStart, closeEnd);
      cursor = closeEnd;
      openRe.lastIndex = closeEnd;
    }
    if (cursor > 0) {
      const tailChunk = out.slice(cursor);
      const normalizedTail =
        allowOuterMd && hasLightHtmlMarkdownTokens(tailChunk)
          ? convertMarkdownInsideLightHtmlBody(tailChunk)
          : tailChunk;
      out = rebuilt + normalizedTail;
    } else if (allowOuterMd) {
      out = convertMarkdownInsideLightHtmlBody(out);
    }
  } else if (allowOuterMd) {
    out = convertMarkdownInsideLightHtmlBody(out);
  }

  return out;
}

/**
 * Detects prose segments containing author-styled inline HTML (`<span style/class>`, `<mark>`,
 * `<ruby>`, `<details>`, `<kbd>`, `<font>`, etc.) so `TavernCompatRenderer` renders them through
 * sanitized Shadow DOM preserving exact author CSS colors & box models instead of stripping tags
 * or recoloring via `adaptColorForParchment`.
 */
export function hasRichInlineStyledHtml(text: string): boolean {
  if (!text || !text.includes("<")) return false;
  return (
    /<(?:span|mark|kbd|font|code|a|small|sub|sup|p|div|section|blockquote|details)\b[^>]*(?:style\s*=|class\s*=|data-[a-z0-9_-]+\s*=)/i.test(
      text,
    ) || /<(?:ruby|mark|details|table)\b/i.test(text)
  );
}

/**
 * Splits `tavern_compat` narrative prose on any run of 1+ blank lines (`\n\n+`) so paragraph
 * breaks render as clean `<p>` spacing (`0.7em`) rather than an empty line plus paragraph margin.
 */
export function splitTavernProseParagraphs(text: string): string[] {
  const normalized = (text || "")
    .replace(/\r\n?/g, "\n")
    .replace(/^(?:[ \t]*\n)+/, "")
    .replace(/(?:\n[ \t]*)+$/, "");
  if (!normalized) return [];
  return normalized
    .split(/\n(?:[ \t]*\n)+/)
    .map((p) => p.replace(/^[ \t]*\n+|\n+[ \t]*$/g, ""))
    .filter((p) => p.trim().length > 0);
}

/**
 * Splits a `tavern_compat` prose chunk into ordered plain-prose paragraphs (`kind: "prose"`)
 * and inline/block HTML fragments (`kind: "html"`), so a trailing `<details>` status panel or
 * single styled paragraph never pulls surrounding plain narrative prose into Shadow DOM
 * (preserving `<TheaterStaticRichText>` dialogue coloring & worldbook gloss underlines).
 */
export function splitTavernProseAndHtmlSegments(text: string): TavernProseOrHtmlSegment[] {
  const normalized = (text || "").replace(/\r\n?/g, "\n");
  if (!normalized.trim()) return [];

  const pushPlainText = (plain: string, out: TavernProseOrHtmlSegment[]) => {
    const paras = splitTavernProseParagraphs(plain);
    for (const para of paras) {
      if (hasRichInlineStyledHtml(para)) {
        out.push({ kind: "html", text: para, isBlockHtml: false });
      } else {
        out.push({ kind: "prose", text: para });
      }
    }
  };

  if (!normalized.includes("<")) {
    const out: TavernProseOrHtmlSegment[] = [];
    pushPlainText(normalized, out);
    return out;
  }

  const out: TavernProseOrHtmlSegment[] = [];
  let cursor = 0;
  let scanPos = 0;

  while (scanPos < normalized.length) {
    TOP_LEVEL_BLOCK_OPEN_RE.lastIndex = scanPos;
    const openMatch = TOP_LEVEL_BLOCK_OPEN_RE.exec(normalized);
    if (!openMatch) break;

    const tagName = openMatch[1].toLowerCase();
    const attrs = openMatch[2] || "";
    const openStart = openMatch.index;
    const openEnd = openStart + openMatch[0].length;

    if (/\/\s*$/.test(attrs)) {
      scanPos = openEnd;
      continue;
    }

    let blockEnd = findBalancedBlockEnd(normalized, tagName, openEnd);
    if (blockEnd === -1) {
      scanPos = openEnd;
      continue;
    }

    // If a `<style>...</style>` block is immediately followed (ignoring whitespace) by a
    // top-level HTML block, keep them together in one Shadow DOM segment so the CSS applies.
    if (tagName === "style") {
      const rest = normalized.slice(blockEnd);
      const nextWs = rest.match(/^[ \t\n]*/)?.[0].length ?? 0;
      TOP_LEVEL_BLOCK_OPEN_RE.lastIndex = blockEnd + nextWs;
      const nextOpen = TOP_LEVEL_BLOCK_OPEN_RE.exec(normalized);
      if (nextOpen && nextOpen.index === blockEnd + nextWs) {
        const nextTag = nextOpen[1].toLowerCase();
        const nextAttrs = nextOpen[2] || "";
        if (!/\/\s*$/.test(nextAttrs)) {
          const nextEnd = findBalancedBlockEnd(
            normalized,
            nextTag,
            nextOpen.index + nextOpen[0].length,
          );
          if (nextEnd !== -1) {
            blockEnd = nextEnd;
          }
        }
      }
    }

    if (openStart > cursor) {
      pushPlainText(normalized.slice(cursor, openStart), out);
    }

    const htmlBlock = normalizeStaticLightHtmlFragment(normalized.slice(openStart, blockEnd).trim());
    if (htmlBlock) {
      out.push({ kind: "html", text: htmlBlock, isBlockHtml: true });
    }
    cursor = blockEnd;
    scanPos = blockEnd;
  }

  if (cursor < normalized.length) {
    pushPlainText(normalized.slice(cursor), out);
  }

  return out;
}

// ── Chained Widget Sentinel Expansion ───────────────────────────────────────────────────────

/**
 * Recursively expands any `@@ELAINA_TAVERN_WIDGET_N@@` sentinel markers captured inside an
 * outer widget (common in multi-stage chained SillyTavern regex suites where regexes 01..06
 * emit child HTML cards and regex 07 wraps them into a parent layout container).
 */
export function expandNestedWidgetSentinels(
  html: string,
  inlineWidgets: CapturedTheaterHtmlWidget[],
  consumedSlots: Set<number>,
  depth = 0,
  visiting = new Set<number>(),
): string {
  if (!html || !html.includes(TAVERN_WIDGET_SENTINEL_PREFIX) || depth > 16) return html;
  return html.replace(
    /[ \t]*@@ELAINA_TAVERN_WIDGET_(\d+)@@[ \t]*/g,
    (fullMatch, rawIdx: string) => {
      const slotIdx = Number(rawIdx);
      if (!Number.isInteger(slotIdx) || visiting.has(slotIdx)) return fullMatch;
      const child = inlineWidgets[slotIdx];
      if (!child) return fullMatch;
      consumedSlots.add(slotIdx);
      visiting.add(slotIdx);
      const expanded = expandNestedWidgetSentinels(
        child.html,
        inlineWidgets,
        consumedSlots,
        depth + 1,
        visiting,
      );
      visiting.delete(slotIdx);
      return expanded;
    },
  );
}

// ── Chained MVU Debug Wrapper Stripping ─────────────────────────────────────────────────────

/**
 * Strips raw MVU debug `<details>...</details>` (plus any `<div>` whose sole content was the
 * stripped `<details>`), sibling `<style>` sheets, `<pre>`/`<code>` debug capture containers,
 * and raw capture backreferences from an `isMvuVariableUpdateDebugScript()` replacement while
 * preserving any standalone downstream mount/trigger elements (e.g. `<div data-wentian-hud-slot="1"></div>`).
 */
function stripMvuDebugWrapperFromReplacement(replaceString: string): string {
  if (!replaceString) return "";
  const DETAILS_SENTINEL = "\u0000ELAINA_STRIPPED_DEBUG_DETAILS\u0000";

  let working = replaceString;
  const openRe = /<details\b((?:"[^"]*"|'[^']*'|[^>"'])*)>/gi;
  let rebuilt = "";
  let cursor = 0;
  let match: RegExpExecArray | null;
  while ((match = openRe.exec(working)) !== null) {
    const openStart = match.index;
    const openEnd = openStart + match[0].length;
    const closeEnd = findBalancedBlockEnd(working, "details", openEnd);
    if (closeEnd === -1) break;
    rebuilt += working.slice(cursor, openStart) + DETAILS_SENTINEL;
    cursor = closeEnd;
    openRe.lastIndex = closeEnd;
  }
  if (cursor > 0) {
    working = rebuilt + working.slice(cursor);
  }

  // Remove only `<div>` containers that wrapped stripped `<details>` blocks and have no other content.
  // Sibling empty mount slots like `<div data-wentian-hud-slot="1"></div>` contain no sentinel and survive.
  const emptyDebugDivRe = new RegExp(
    `<div\\b(?:(?:"[^"]*"|'[^']*'|[^>"'])*)>(?:\\s|${DETAILS_SENTINEL})*${DETAILS_SENTINEL}(?:\\s|${DETAILS_SENTINEL})*<\\/div\\s*>`,
    "gi",
  );
  let prev = "";
  while (prev !== working) {
    prev = working;
    working = working.replace(emptyDebugDivRe, DETAILS_SENTINEL);
  }
  working = working.split(DETAILS_SENTINEL).join("");

  // Remove `<style>...</style>` sheets belonging to the stripped debug box.
  working = working.replace(/<style\b[^>]*>[\s\S]*?<\/style\s*>/gi, "");

  // Remove `<pre>`/`<code>` debug wrappers that dump raw capture backreferences.
  working = working.replace(
    /<(pre|code)\b[^>]*>[\s\S]*?(?:\$(?:\d{1,2}|&|<[^>]+>)|\{\{match\}\})[\s\S]*?<\/\1\s*>/gi,
    "",
  );

  // Strip raw capture backreferences so raw `<UpdateVariable>`/`<JSONPatch>` payloads never leak.
  working = working.replace(/\$(?:\d{1,2}|&|<[^>]+>)|\{\{match\}\}/gi, "");

  return working.trim();
}

/**
 * Checks whether any subsequent eligible display regex (`currentIdx + 1 .. scripts.length - 1`)
 * matches the non-debug trigger remainder of an `isMvuVariableUpdateDebugScript()` replacement.
 * Returns the cleaned trigger template to preserve when matched, or `null` to keep stripping to `""`.
 */
function resolveMvuDebugDownstreamTrigger(
  replaceString: string,
  scripts: TheaterDisplayRegexScriptLike[],
  currentIdx: number,
  floorDepth: number,
  charName?: string,
  userName?: string,
): string | null {
  const rawReplace = (replaceString ?? "").trim();
  if (!rawReplace) return null;
  const cleaned = stripMvuDebugWrapperFromReplacement(rawReplace);
  if (!cleaned) return null;

  for (let j = currentIdx + 1; j < scripts.length; j++) {
    const next = scripts[j];
    if (!next?.enabled || !next.findRegex?.trim()) continue;
    if (next.promptOnly && !next.markdownOnly) continue;
    if (
      typeof next.minDepth === "number" &&
      Number.isFinite(next.minDepth) &&
      floorDepth < next.minDepth
    ) {
      continue;
    }
    if (
      typeof next.maxDepth === "number" &&
      Number.isFinite(next.maxDepth) &&
      floorDepth > next.maxDepth
    ) {
      continue;
    }
    if (
      next.placement &&
      next.placement.length > 0 &&
      !next.placement.includes("ai_output")
    ) {
      continue;
    }
    const nextPair = parseDisplayJsRegexPair(
      next.findRegex,
      next.substituteRegex,
      charName,
      userName,
    );
    if (!nextPair) continue;
    const probeRe = nextPair.nonGlobal;
    probeRe.lastIndex = 0;
    // Ignore universal/catch-all matchers that match empty strings or arbitrary plain prose.
    if (probeRe.test("") || probeRe.test("elaina_plain_probe_text")) continue;
    probeRe.lastIndex = 0;
    if (probeRe.test(cleaned)) {
      return cleaned;
    }
  }
  return null;
}

// ── Unified Display Regex Runner ────────────────────────────────────────────────────────────

/**
 * Evaluates SillyTavern display-side (`markdownOnly` / `ai_output`) regex scripts in the
 * browser's native JS RegExp engine (full ES2018 variable-length lookbehind support) with
 * the shared 512-entry `DISPLAY_REGEX_CACHE`, enforcing `minDepth`/`maxDepth`, `trimStrings`,
 * and `substituteRegex` (1/2) macros.
 *
 * Supports two policies:
 * - `widgetPolicy: "strip"` (Grimoire): strips full-HTML / status / MVU-debug widgets to `""`
 *   while applying text/markdown transforms.
 * - `widgetPolicy: "capture"` (TavernCompat): hoists HTML widgets into `@@ELAINA_TAVERN_WIDGET_N@@`
 *   sentinels with verbatim chained-sentinel lookahead, hoists pure `<style>` fragments into
 *   `sharedStyles`, synthesizes `<StatusPlaceHolderImpl/>` when `statData` is present, and
 *   strips MVU variable-update debug scripts without mounting debug cards (preserving
 *   downstream mount/trigger elements matched by subsequent display regexes).
 */
function htmlToPlainTextForGrimoireStrip(html: string): string {
  if (!html) return "";
  return html
    .replace(/<style\b[^>]*>[\s\S]*?<\/style\s*>/gi, "")
    .replace(/<script\b[^>]*>[\s\S]*?<\/script\s*>/gi, "")
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(/<br\s*\/?>/gi, "\n")
    .replace(/<\/(?:p|div|li|tr|h[1-6]|blockquote|section|article|header|footer|dt|dd)\s*>/gi, "\n")
    .replace(/<\/(?:td|th)\s*>/gi, " · ")
    .replace(
      /<\/(?:span|b|strong|em|i|small|label|a)\s*>(?=<(?:span|b|strong|em|i|small|label|a)\b)/gi,
      " ",
    )
    .replace(/<[^>]+>/g, "")
    .replace(/&nbsp;/gi, " ")
    .replace(/&lt;/gi, "<")
    .replace(/&gt;/gi, ">")
    .replace(/&quot;/gi, '"')
    .replace(/&#0*39;|&apos;/gi, "'")
    .replace(/&amp;/gi, "&")
    .replace(/[ \t]+\n/g, "\n")
    .replace(/\n[ \t]+/g, "\n")
    .replace(/[ \t]{2,}/g, " ")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
}

function getStaticStyledCardBodyTemplateForGrimoireStrip(
  script: TheaterDisplayRegexScriptLike,
): string | null {
  if (
    isMvuVariableUpdateDebugScript(script) ||
    isStatusWidgetPlaceholderScript(script) ||
    looksLikeStatusScript(script)
  ) {
    return null;
  }
  const tpl = script.replaceString ?? "";
  if (!tpl || isPureStylesheetFragment(tpl)) return null;
  const lower = tpl.toLowerCase();
  if (
    lower.includes("<!doctype") ||
    lower.includes("<html") ||
    lower.includes("<script") ||
    lower.includes("<iframe") ||
    lower.includes("```html") ||
    lower.includes("```htm")
  ) {
    return null;
  }
  const bodyWithoutStyle = tpl
    .replace(/<style\b[^>]*>[\s\S]*?<\/style\s*>/gi, "")
    .replace(/<!--[\s\S]*?-->/g, "");
  const visibleTemplateText = bodyWithoutStyle.replace(/<[^>]+>/g, "");
  if (!/\$(?:\d{1,2}|&|<[^>]+>)|\{\{match\}\}/i.test(visibleTemplateText)) {
    return null;
  }
  return bodyWithoutStyle;
}

function runInPlaceReplacementOutsideProtectedBlocks(
  html: string,
  maskStyleAndScript: boolean,
  applyReplace: (segment: string) => string,
): string {
  if (!maskStyleAndScript || !/<(?:style|script)\b/i.test(html)) {
    return applyReplace(html);
  }
  const saved: string[] = [];
  const masked = html.replace(
    /<(style|script)\b[^>]*>[\s\S]*?<\/\1\s*>/gi,
    (full) => {
      const idx = saved.length;
      saved.push(full);
      return `\u0000ELAINA_CHAIN_KEEP_${idx}\u0000`;
    },
  );
  const replaced = applyReplace(masked);
  if (saved.length === 0) return replaced;
  return replaced.replace(
    /\u0000ELAINA_CHAIN_KEEP_(\d+)\u0000/g,
    (_m, rawIdx: string) => saved[Number(rawIdx)] ?? "",
  );
}

export function runTheaterDisplayRegexScripts(
  text: string,
  scripts?: TheaterDisplayRegexScriptLike[] | null,
  options?: RunTheaterDisplayRegexOptions,
): RunTheaterDisplayRegexResult {
  const inlineWidgets: CapturedTheaterHtmlWidget[] = [];
  const consumedInlineSlots = new Set<number>();
  const statusWidgets: CapturedTheaterHtmlWidget[] = [];
  const sharedStyles: string[] = [];

  const charName = options?.macroNames?.charName ?? options?.charName;
  const userName = options?.macroNames?.userName ?? options?.userName;
  const effectiveStatData = expandStatDataMacroStrings(options?.statData, charName, userName);

  if (!scripts || scripts.length === 0) {
    return {
      text: expandMvuCbsMacros(text ?? "", effectiveStatData, charName, userName),
      inlineWidgets,
      consumedInlineSlots,
      statusWidgets,
      sharedStyles,
    };
  }

  const widgetPolicy = options?.widgetPolicy ?? "strip";
  const floorDepth =
    typeof options?.floorDepth === "number" &&
    Number.isFinite(options.floorDepth) &&
    options.floorDepth >= 0
      ? Math.floor(options.floorDepth)
      : 0;
  const hasStatData = Boolean(effectiveStatData && Object.keys(effectiveStatData).length > 0);
  const normalizeStatic = options?.normalizeStaticLightHtml ?? normalizeStaticLightHtmlFragment;

  let working = text ?? "";
  // Fast exit in strip mode when source text is empty (capture mode still needs to synthesize
  // `<StatusPlaceHolderImpl/>` if `statData` is present).
  if (!working && (widgetPolicy === "strip" || !hasStatData)) {
    return {
      text: working,
      inlineWidgets,
      consumedInlineSlots,
      statusWidgets,
      sharedStyles,
    };
  }

  for (let idx = 0; idx < scripts.length; idx++) {
    const script = scripts[idx];
    if (!script.enabled || !script.findRegex?.trim()) continue;
    if (script.promptOnly && !script.markdownOnly) continue;
    if (
      typeof script.minDepth === "number" &&
      Number.isFinite(script.minDepth) &&
      floorDepth < script.minDepth
    ) {
      continue;
    }
    if (
      typeof script.maxDepth === "number" &&
      Number.isFinite(script.maxDepth) &&
      floorDepth > script.maxDepth
    ) {
      continue;
    }
    if (
      script.placement &&
      script.placement.length > 0 &&
      !script.placement.includes("ai_output")
    ) {
      continue;
    }

    if (widgetPolicy === "strip") {
      const rePair = parseDisplayJsRegexPair(
        script.findRegex,
        script.substituteRegex,
        charName,
        userName,
      );
      if (!rePair) continue;
      const re = rePair.compiled;
      re.lastIndex = 0;
      try {
        if (
          isMvuVariableUpdateDebugScript(script) ||
          isFullHtmlWidgetString(script.replaceString) ||
          isStatusWidgetPlaceholderScript(script)
        ) {
          const preservedSplit =
            looksLikeStatusScript(script) || isStatusWidgetPlaceholderScript(script)
              ? splitProsePreservingStatusTemplate(script.replaceString)
              : null;
          const staticCardBodyTemplate = preservedSplit
            ? null
            : getStaticStyledCardBodyTemplateForGrimoireStrip(script);
          if (preservedSplit) {
            working = working.replace(re, (...args: unknown[]) =>
              formatDisplayRegexCallbackArgs(
                args,
                preservedSplit.proseTemplate,
                script.trimStrings,
                charName,
                userName,
                effectiveStatData,
              ),
            );
          } else if (staticCardBodyTemplate) {
            working = working.replace(re, (...args: unknown[]) => {
              const rendered = formatDisplayRegexCallbackArgs(
                args,
                staticCardBodyTemplate,
                script.trimStrings,
                charName,
                userName,
                effectiveStatData,
              );
              const plain = htmlToPlainTextForGrimoireStrip(rendered);
              return plain ? `\n\n${plain}\n\n` : "";
            });
          } else {
            working = working.replace(re, "");
          }
        } else {
          working = working.replace(re, (...args: unknown[]) =>
            formatDisplayRegexCallbackArgs(
              args,
              script.replaceString,
              script.trimStrings,
              charName,
              userName,
              effectiveStatData,
            ),
          );
        }
      } catch {
        // Ignore malformed runtime replacement gracefully
      }
      continue;
    }

    // ── Capture Policy (TavernCompat) ───────────────────────────────────────────────────────
    if (isMvuVariableUpdateDebugScript(script)) {
      // Strip raw matched MVU debug tags without mounting a debug box widget, EXCEPT when a
      // subsequent eligible display regex matches a downstream mount/trigger element emitted
      // alongside the debug wrapper (e.g. `<div data-wentian-hud-slot="1"></div>`): in that
      // case strip only the debug wrapper and preserve the trigger so downstream HUDs fire.
      const debugPair = parseDisplayJsRegexPair(
        script.findRegex,
        script.substituteRegex,
        charName,
        userName,
      );
      if (debugPair) {
        const debugRe = debugPair.compiled;
        debugRe.lastIndex = 0;
        const downstreamTrigger = resolveMvuDebugDownstreamTrigger(
          script.replaceString,
          scripts,
          idx,
          floorDepth,
          charName,
          userName,
        );
        try {
          if (downstreamTrigger) {
            working = working.replace(debugRe, (...args: unknown[]) =>
              formatDisplayRegexCallbackArgs(
                args,
                downstreamTrigger,
                script.trimStrings,
                charName,
                userName,
                effectiveStatData,
              ),
            );
          } else {
            working = working.replace(debugRe, "");
          }
        } catch {
          // ignore malformed regex
        }
      }
      continue;
    }

    const rePair = parseDisplayJsRegexPair(
      script.findRegex,
      script.substituteRegex,
      charName,
      userName,
    );
    if (!rePair) continue;
    const re = rePair.compiled;
    re.lastIndex = 0;

    const isStatus = looksLikeStatusScript(script);
    const isWidget =
      Boolean(script.markdownOnly) &&
      (isFullHtmlWidgetString(script.replaceString) ||
        isInlineImageHtmlString(script.replaceString) ||
        isStyledLightHtmlBlockString(script.replaceString) ||
        (isStatus && isHtmlUiString(script.replaceString)));

    // Chained-HTML lookahead (Hard Invariant #2 — verbatim preservation):
    // Always scan unconsumed `inlineWidgets` slots referenced in `working` for `probeRe` matches
    // (even when `probeRe` also matches outside text in `working`) so per-line chat-bubble or
    // inner-card regexes inside an already-hoisted container widget transform inner lines too.
    if (working.includes(TAVERN_WIDGET_SENTINEL_PREFIX)) {
      const probeRe = rePair.nonGlobal;
      probeRe.lastIndex = 0;
      const matchesEmpty = probeRe.test("");
      probeRe.lastIndex = 0;
      const workingMatches = !matchesEmpty && probeRe.test(working);
      probeRe.lastIndex = 0;

      if (!matchesEmpty) {
        const maskStyleAndScript = !/(?:style|script)/i.test(script.findRegex);
        const matchingSlots = new Set<number>();
        const slotScanRe = new RegExp(TAVERN_WIDGET_SENTINEL_RE.source, "g");
        let sm: RegExpExecArray | null;
        while ((sm = slotScanRe.exec(working)) !== null) {
          const slotIdx = Number(sm[1]);
          const child = inlineWidgets[slotIdx];
          if (!child || consumedInlineSlots.has(slotIdx)) continue;
          const expandedChild = expandNestedWidgetSentinels(
            child.html,
            inlineWidgets,
            new Set<number>(),
          );
          const probeTarget =
            maskStyleAndScript && /<(?:style|script)\b/i.test(expandedChild)
              ? expandedChild.replace(/<(style|script)\b[^>]*>[\s\S]*?<\/\1\s*>/gi, "")
              : expandedChild;
          probeRe.lastIndex = 0;
          if (probeRe.test(probeTarget)) {
            matchingSlots.add(slotIdx);
          }
        }

        if (matchingSlots.size > 0) {
          if (isStatus) {
            // Status promotion: expand matched slots back into `working` so the status path hoists them.
            working = working.replace(
              /[ \t]*@@ELAINA_TAVERN_WIDGET_(\d+)@@[ \t]*/g,
              (fullMatch, rawIdx: string) => {
                const slotIdx = Number(rawIdx);
                if (!matchingSlots.has(slotIdx)) return fullMatch;
                const child = inlineWidgets[slotIdx];
                if (!child) return fullMatch;
                consumedInlineSlots.add(slotIdx);
                return expandNestedWidgetSentinels(
                  child.html,
                  inlineWidgets,
                  consumedInlineSlots,
                );
              },
            );
          } else {
            // In-place chained transformation inside each matched container widget:
            // preserves outer `<div class="chat-box">...</div>` wrapper integrity without
            // splicing nested widget sentinels into `working`.
            const slotReplaceRe = isWidget ? rePair.global : re;
            const removedSlots = new Set<number>();
            for (const slotIdx of matchingSlots) {
              const child = inlineWidgets[slotIdx];
              if (!child || consumedInlineSlots.has(slotIdx)) continue;
              const expandedChild = expandNestedWidgetSentinels(
                child.html,
                inlineWidgets,
                consumedInlineSlots,
              );
              let innerMatches = 0;
              let innerEmittedChars = 0;
              const updatedHtml = runInPlaceReplacementOutsideProtectedBlocks(
                expandedChild,
                maskStyleAndScript,
                (seg) => {
                  slotReplaceRe.lastIndex = 0;
                  return seg.replace(slotReplaceRe, (...args: unknown[]) => {
                    const fullMatch = String(args[0] ?? "");
                    if (innerMatches >= 256 || innerEmittedChars >= 2_000_000) {
                      return fullMatch;
                    }
                    const replaced = formatDisplayRegexCallbackArgs(
                      args,
                      script.replaceString,
                      script.trimStrings,
                      charName,
                      userName,
                      effectiveStatData,
                    );
                    const cleaned = isWidget ? unwrapHtmlCodeFence(replaced) : replaced;
                    innerMatches += 1;
                    innerEmittedChars += cleaned.length;
                    if (isWidget && /<style\b/i.test(cleaned)) {
                      for (const css of extractRawStyleBodies(cleaned)) {
                        if (!sharedStyles.includes(css)) sharedStyles.push(css);
                      }
                    }
                    return cleaned;
                  });
                },
              );
              if (updatedHtml === expandedChild) continue;
              if (!updatedHtml.trim()) {
                consumedInlineSlots.add(slotIdx);
                removedSlots.add(slotIdx);
                continue;
              }
              if (isPureStylesheetFragment(updatedHtml)) {
                for (const css of extractRawStyleBodies(updatedHtml)) {
                  if (!sharedStyles.includes(css)) sharedStyles.push(css);
                }
                consumedInlineSlots.add(slotIdx);
                removedSlots.add(slotIdx);
                continue;
              }
              const nextStaticCssOnly = isStaticCssOnlyHtmlMarkup(updatedHtml);
              const nextStatic = isStaticLightHtmlMarkup(updatedHtml);
              const finalHtml = nextStatic ? normalizeStatic(updatedHtml) : updatedHtml;
              if (nextStatic && /<style\b/i.test(finalHtml)) {
                for (const css of extractRawStyleBodies(finalHtml)) {
                  if (!sharedStyles.includes(css)) sharedStyles.push(css);
                }
              }
              child.html = finalHtml;
              child.isStaticLightHtml = nextStatic;
              child.isStaticCssOnlyHtml = nextStaticCssOnly;
            }
            if (removedSlots.size > 0) {
              working = working.replace(
                /[ \t]*@@ELAINA_TAVERN_WIDGET_(\d+)@@[ \t]*/g,
                (fullMatch, rawIdx: string) =>
                  removedSlots.has(Number(rawIdx)) ? "" : fullMatch,
              );
            }
          }
        } else if (!workingMatches) {
          // Cross-sentinel wrapper fallback: expand only slots overlapped by actual match ranges.
          const ranges: Array<{ slotIdx: number; start: number; end: number }> = [];
          let expandedView = "";
          let lastPos = 0;
          const rangeScanRe = /[ \t]*@@ELAINA_TAVERN_WIDGET_(\d+)@@[ \t]*/g;
          let rm: RegExpExecArray | null;
          while ((rm = rangeScanRe.exec(working)) !== null) {
            expandedView += working.slice(lastPos, rm.index);
            const slotIdx = Number(rm[1]);
            const child = inlineWidgets[slotIdx];
            if (child && !consumedInlineSlots.has(slotIdx)) {
              const start = expandedView.length;
              const childExpanded = expandNestedWidgetSentinels(
                child.html,
                inlineWidgets,
                new Set<number>(),
              );
              expandedView += childExpanded;
              ranges.push({ slotIdx, start, end: expandedView.length });
            } else {
              expandedView += rm[0];
            }
            lastPos = rm.index + rm[0].length;
          }
          expandedView += working.slice(lastPos);

          probeRe.lastIndex = 0;
          if (expandedView !== working && probeRe.test(expandedView)) {
            const globalProbeRe = rePair.global;
            globalProbeRe.lastIndex = 0;
            const overlappedSlots = new Set<number>();
            let gm: RegExpExecArray | null;
            while ((gm = globalProbeRe.exec(expandedView)) !== null) {
              const mStart = gm.index;
              const mEnd = mStart + gm[0].length;
              for (const r of ranges) {
                if (r.end > mStart && r.start < mEnd) {
                  overlappedSlots.add(r.slotIdx);
                }
              }
              if (gm[0].length === 0) globalProbeRe.lastIndex += 1;
            }
            if (overlappedSlots.size > 0) {
              working = working.replace(
                /[ \t]*@@ELAINA_TAVERN_WIDGET_(\d+)@@[ \t]*/g,
                (fullMatch, rawIdx: string) => {
                  const slotIdx = Number(rawIdx);
                  if (!overlappedSlots.has(slotIdx)) return fullMatch;
                  const child = inlineWidgets[slotIdx];
                  if (!child) return fullMatch;
                  consumedInlineSlots.add(slotIdx);
                  return expandNestedWidgetSentinels(
                    child.html,
                    inlineWidgets,
                    consumedInlineSlots,
                  );
                },
              );
            }
          }
        }
      }
    }

    if (isWidget) {
      try {
        const globalRe = rePair.global;
        const singleRe = rePair.nonGlobal;
        globalRe.lastIndex = 0;
        singleRe.lastIndex = 0;
        let matchedCount = 0;
        let emittedChars = 0;
        const maxMatchesPerScript = 256;
        const maxTotalScriptOutputChars = 2_000_000;

        const prosePreservingStatus = isStatus
          ? splitProsePreservingStatusTemplate(script.replaceString)
          : null;
        const statusTemplateForBackrefCheck = prosePreservingStatus
          ? prosePreservingStatus.htmlTemplate
          : script.replaceString;
        const statusHasCaptureBackref =
          isStatus && /\$(?:\d+|&|`|'|<[^>]+>)|\{\{match\}\}/i.test(statusTemplateForBackrefCheck);
        let emittedStatusForScript = false;

        working = working.replace(globalRe, (...args: unknown[]) => {
          const fullMatch = String(args[0] ?? "");
          if (matchedCount >= maxMatchesPerScript || emittedChars >= maxTotalScriptOutputChars) {
            return fullMatch;
          }
          const preservedProse = prosePreservingStatus
            ? formatDisplayRegexCallbackArgs(
                args,
                prosePreservingStatus.proseTemplate,
                script.trimStrings,
                charName,
                userName,
                effectiveStatData,
              )
            : "";
          // For status regexes whose replacement has no capture backrefs (`$1`/`$&`/`{{match}}`),
          // emit at most 1 status widget per script while stripping all duplicate placeholder matches.
          if (isStatus && !statusHasCaptureBackref && emittedStatusForScript) {
            matchedCount += 1;
            return prosePreservingStatus ? preservedProse : "";
          }
          const replacedFragment = formatDisplayRegexCallbackArgs(
            args,
            prosePreservingStatus ? prosePreservingStatus.htmlTemplate : script.replaceString,
            script.trimStrings,
            charName,
            userName,
            effectiveStatData,
          );
          const rawCleanedHtml = unwrapHtmlCodeFence(replacedFragment);
          matchedCount += 1;
          if (!rawCleanedHtml) return prosePreservingStatus ? preservedProse : "";

          // Shared page stylesheet injection (e.g. Hemini `<div hidden><style>...</style></div>`):
          // hoist its CSS into `sharedStyles` instead of mounting a blank ghost widget.
          if (!isStatus && isPureStylesheetFragment(rawCleanedHtml)) {
            for (const css of extractRawStyleBodies(rawCleanedHtml)) {
              if (!sharedStyles.includes(css)) sharedStyles.push(css);
            }
            return "";
          }

          const expandedHtml = expandNestedWidgetSentinels(
            rawCleanedHtml,
            inlineWidgets,
            consumedInlineSlots,
          );
          const isStaticCssOnly = isStaticCssOnlyHtmlMarkup(expandedHtml);
          const isStatic = !isStatus && isStaticLightHtmlMarkup(expandedHtml);
          const cleanedHtml = isStatic ? normalizeStatic(expandedHtml) : expandedHtml;
          // For static light-HTML widgets carrying `<style>` alongside markup (e.g. `女神堕落系统`
          // `面板头`), also hoist those styles into `sharedStyles` so sibling ShadowRoot cards
          // (`面板卡片`) receive their styles.
          if (isStatic && /<style\b/i.test(cleanedHtml)) {
            for (const css of extractRawStyleBodies(cleanedHtml)) {
              if (!sharedStyles.includes(css)) sharedStyles.push(css);
            }
          }
          emittedChars += cleanedHtml.length;

          const suffix = matchedCount > 1 ? `_${matchedCount}` : "";
          const widget: CapturedTheaterHtmlWidget = {
            id: `${script.id || idx}_${isStatus ? "status" : "inline"}${suffix}`,
            name: script.name?.trim() || (isStatus ? "卡内状态面板" : "卡内交互组件"),
            html: cleanedHtml,
            isStatusWidget: isStatus,
            isStaticLightHtml: isStatic,
            isStaticCssOnlyHtml: isStaticCssOnly,
          };
          if (isStatus) {
            emittedStatusForScript = true;
            statusWidgets.push(widget);
            return prosePreservingStatus ? preservedProse : "";
          }
          const slotIdx = inlineWidgets.length;
          inlineWidgets.push(widget);
          return `\n\n${TAVERN_WIDGET_SENTINEL_PREFIX}${slotIdx}@@\n\n`;
        });

        // Synthesize `<StatusPlaceHolderImpl/>` widget when MVU `statData` is present on the floor.
        if (
          matchedCount === 0 &&
          isStatus &&
          hasStatData &&
          stripRegexLookarounds(script.findRegex).toLowerCase().includes("statusplaceholderimpl")
        ) {
          const synthetic = applyDisplayRegexReplacement(
            "<StatusPlaceHolderImpl/>",
            singleRe,
            script.replaceString,
            script.trimStrings,
            charName,
            userName,
            effectiveStatData,
          );
          const cleanedHtml = unwrapHtmlCodeFence(synthetic);
          if (cleanedHtml) {
            statusWidgets.push({
              id: `${script.id || idx}_status`,
              name: script.name?.trim() || "卡内状态面板",
              html: cleanedHtml,
              isStatusWidget: true,
              isStaticLightHtml: false,
              isStaticCssOnlyHtml: isStaticCssOnlyHtmlMarkup(cleanedHtml),
              isSyntheticStatus: true,
            });
          }
        }
      } catch {
        // ignore malformed replacement gracefully
      }
      continue;
    }

    // Standard non-widget display regex replacement (preserving card-authored text/markdown transforms).
    try {
      re.lastIndex = 0;
      working = working.replace(re, (...args: unknown[]) =>
        formatDisplayRegexCallbackArgs(
          args,
          script.replaceString,
          script.trimStrings,
          charName,
          userName,
          effectiveStatData,
        ),
      );
    } catch {
      // ignore malformed runtime replacement gracefully
    }
  }

  return {
    text: expandMvuCbsMacros(working, effectiveStatData, charName, userName),
    inlineWidgets,
    consumedInlineSlots,
    statusWidgets: dedupeStatusWidgets(statusWidgets),
    sharedStyles,
  };
}

function hashNormalizedHtml(normalized: string): string {
  // Fast dual 32-bit FNV-1a / DJB2 fingerprint paired with exact length to deduplicate
  // identical status widgets per floor cleanly (even 500KB+ HTML templates).
  let h1 = 0x811c9dc5;
  let h2 = 5381;
  for (let i = 0; i < normalized.length; i++) {
    const code = normalized.charCodeAt(i);
    h1 ^= code;
    h1 = Math.imul(h1, 0x01000193);
    h2 = Math.imul(h2, 33) ^ code;
  }
  return `${normalized.length}:${(h1 >>> 0).toString(16)}:${(h2 >>> 0).toString(16)}`;
}

/**
 * Deduplicates identical `statusWidgets` per floor by normalized HTML hash (and exact
 * normalized-string verification on hash hit), preferring the first non-synthetic entry.
 */
export function dedupeStatusWidgets(
  widgets: CapturedTheaterHtmlWidget[],
): CapturedTheaterHtmlWidget[] {
  if (widgets.length <= 1) return widgets;
  const out: CapturedTheaterHtmlWidget[] = [];
  const buckets = new Map<string, Array<{ index: number; normalized: string }>>();

  for (const widget of widgets) {
    const normalized = widget.html
      .replace(/>\s+</g, "><")
      .replace(/\s+/g, " ")
      .trim();
    const key = hashNormalizedHtml(normalized);
    const bucket = buckets.get(key);
    if (bucket) {
      const match = bucket.find((entry) => entry.normalized === normalized);
      if (match) {
        if (out[match.index].isSyntheticStatus && !widget.isSyntheticStatus) {
          out[match.index] = widget;
        }
        continue;
      }
      bucket.push({ index: out.length, normalized });
    } else {
      buckets.set(key, [{ index: out.length, normalized }]);
    }
    out.push(widget);
  }
  return out;
}

/**
 * Convenience Grimoire facade (`widgetPolicy: "strip"`) over `runTheaterDisplayRegexScripts`.
 */
export function applyTheaterDisplayRegexScripts(
  rawText: string,
  scripts?: TheaterDisplayRegexScriptLike[] | null,
  options?: {
    floorDepth?: number;
    charName?: string;
    userName?: string;
    statData?: Record<string, unknown> | null;
  },
): string {
  return runTheaterDisplayRegexScripts(rawText, scripts, {
    widgetPolicy: "strip",
    floorDepth: options?.floorDepth,
    charName: options?.charName,
    userName: options?.userName,
    statData: options?.statData,
  }).text;
}
