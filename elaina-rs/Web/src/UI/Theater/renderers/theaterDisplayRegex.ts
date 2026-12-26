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

const DISPLAY_REGEX_CACHE = new Map<string, RegExp | null>();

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
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const cacheKey =
    substituteMode === 1 || substituteMode === 2
      ? `${trimmed}\0${substituteMode}\0${charName ?? ""}\0${userName ?? ""}`
      : trimmed;
  if (DISPLAY_REGEX_CACHE.has(cacheKey)) {
    const cached = DISPLAY_REGEX_CACHE.get(cacheKey) ?? null;
    if (cached) cached.lastIndex = 0;
    return cached;
  }
  let compiled: RegExp | null = null;
  try {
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
  } catch {
    compiled = null;
  }
  if (DISPLAY_REGEX_CACHE.size >= DISPLAY_REGEX_CACHE_MAX) {
    DISPLAY_REGEX_CACHE.clear();
  }
  DISPLAY_REGEX_CACHE.set(cacheKey, compiled);
  return compiled;
}

const ELAINA_MATCH_MACRO_SENTINEL = "\u0000ELAINA_MATCH\u0000";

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
    return expandSpan(normalizedReplace, false);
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
  return out;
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
): string {
  return fullMatch.replace(singleRe, (...args: unknown[]) =>
    formatDisplayRegexCallbackArgs(args, replaceString, trimStrings, charName, userName),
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

export function isStaticLightHtmlMarkup(html: string): boolean {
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
  // Route cards declaring external WebFont/CSS `@import` or `<link rel="stylesheet">`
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

function convertMarkdownInsideLightHtmlBody(body: string): string {
  if (!body) return body;
  const preserved: string[] = [];
  const stash = (fragment: string) => {
    const idx = preserved.length;
    preserved.push(fragment);
    return `@@ELAINA_LHTML_KEEP_${idx}@@`;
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

  // Convert basic inline Markdown (`**bold**`, `*italic*`) in non-tag text spans inside `<details>`.
  if (working.includes("**") || working.includes("*")) {
    working = working
      .split(/(<[^>]+>|@@ELAINA_LHTML_KEEP_\d+@@)/g)
      .map((part) => {
        if (!part || part.startsWith("<") || part.startsWith("@@ELAINA_LHTML_KEEP_")) {
          return part;
        }
        return part
          .replace(/\*\*([^*\n]+?)\*\*/g, "<strong>$1</strong>")
          .replace(
            /(^|[\s\u4E00-\u9FFF，。！？、；：“”「」『』（）()])\*([^*\s\n](?:[^*\n]*?[^*\s\n])?)\*(?=$|[\s\u4E00-\u9FFF，。！？、；：“”「」『』（）()])/g,
            "$1<em>$2</em>",
          );
      })
      .join("");
  }

  return working.replace(
    /@@ELAINA_LHTML_KEEP_(\d+)@@/g,
    (_m, idx: string) => preserved[Number(idx)] ?? "",
  );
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
 * Normalizes static light-HTML fragments (`<details>` foldouts, light status cards):
 * 1. When a `<details>` element has no `<summary>` child, synthesizes a readable `<summary>`
 *    (`状态详情` for status/KV bodies, otherwise `展开附注`) to prevent Chromium's raw `► 详细信息`.
 * 2. Converts raw fenced Markdown blocks (```` ```...``` ````) and inline emphasis inside `<details>`
 *    into styled `<pre><code>` / `<strong>` / `<em>` so raw triple backticks never print verbatim.
 */
export function normalizeStaticLightHtmlFragment(
  rawHtml: string,
  options?: { isStatusContext?: boolean },
): string {
  if (
    !rawHtml ||
    (!rawHtml.includes("<details") && !rawHtml.includes("<DETAILS") && !rawHtml.includes("```"))
  ) {
    return rawHtml;
  }

  let out = rawHtml;
  if (/<details\b/i.test(out)) {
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
      const normalizedInner = convertMarkdownInsideLightHtmlBody(inner);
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
      rebuilt += out.slice(cursor, openEnd) + finalInner + out.slice(closeTagStart, closeEnd);
      cursor = closeEnd;
      openRe.lastIndex = closeEnd;
    }
    if (cursor > 0) {
      out = rebuilt + out.slice(cursor);
    }
  } else if (out.includes("```") && isStaticLightHtmlMarkup(out)) {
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
 *   strips MVU variable-update debug scripts without mounting debug cards.
 */
export function runTheaterDisplayRegexScripts(
  text: string,
  scripts?: TheaterDisplayRegexScriptLike[] | null,
  options?: RunTheaterDisplayRegexOptions,
): RunTheaterDisplayRegexResult {
  const inlineWidgets: CapturedTheaterHtmlWidget[] = [];
  const consumedInlineSlots = new Set<number>();
  const statusWidgets: CapturedTheaterHtmlWidget[] = [];
  const sharedStyles: string[] = [];

  if (!scripts || scripts.length === 0) {
    return {
      text: text ?? "",
      inlineWidgets,
      consumedInlineSlots,
      statusWidgets,
      sharedStyles,
    };
  }

  const widgetPolicy = options?.widgetPolicy ?? "strip";
  const charName = options?.macroNames?.charName ?? options?.charName;
  const userName = options?.macroNames?.userName ?? options?.userName;
  const floorDepth =
    typeof options?.floorDepth === "number" &&
    Number.isFinite(options.floorDepth) &&
    options.floorDepth >= 0
      ? Math.floor(options.floorDepth)
      : 0;
  const hasStatData = Boolean(options?.statData && Object.keys(options.statData).length > 0);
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
      const re = parseDisplayJsRegex(
        script.findRegex,
        script.substituteRegex,
        charName,
        userName,
      );
      if (!re) continue;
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
          if (preservedSplit) {
            working = working.replace(re, (...args: unknown[]) =>
              formatDisplayRegexCallbackArgs(
                args,
                preservedSplit.proseTemplate,
                script.trimStrings,
                charName,
                userName,
              ),
            );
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
      // Strip raw matched MVU debug tags without mounting a debug box widget.
      const debugRe = parseDisplayJsRegex(
        script.findRegex,
        script.substituteRegex,
        charName,
        userName,
      );
      if (debugRe) {
        debugRe.lastIndex = 0;
        try {
          working = working.replace(debugRe, "");
        } catch {
          // ignore malformed regex
        }
      }
      continue;
    }

    const re = parseDisplayJsRegex(
      script.findRegex,
      script.substituteRegex,
      charName,
      userName,
    );
    if (!re) continue;
    re.lastIndex = 0;

    // Chained-HTML lookahead (Hard Invariant #2 — verbatim preservation):
    // If an earlier regex hoisted HTML into `@@ELAINA_TAVERN_WIDGET_N@@` and THIS regex targets
    // HTML tags/classes that didn't match raw `working`, expand and consume ONLY the specific
    // sentinel slot(s) whose widget HTML matches `probeRe` (never evicting unrelated widgets).
    if (working.includes(TAVERN_WIDGET_SENTINEL_PREFIX)) {
      const probeRe = new RegExp(re.source, re.flags.replace("g", ""));
      if (!probeRe.test(working)) {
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
          if (probeRe.test(expandedChild)) {
            matchingSlots.add(slotIdx);
          }
        }

        if (matchingSlots.size > 0) {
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

          if (expandedView !== working && probeRe.test(expandedView)) {
            const globalFlags = re.flags.includes("g") ? re.flags : `${re.flags}g`;
            const globalProbeRe = new RegExp(re.source, globalFlags);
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

    const isStatus = looksLikeStatusScript(script);
    const isWidget =
      Boolean(script.markdownOnly) &&
      (isFullHtmlWidgetString(script.replaceString) ||
        isInlineImageHtmlString(script.replaceString) ||
        isStyledLightHtmlBlockString(script.replaceString) ||
        (isStatus && isHtmlUiString(script.replaceString)));

    if (isWidget) {
      try {
        const globalFlags = re.flags.includes("g") ? re.flags : `${re.flags}g`;
        const globalRe = new RegExp(re.source, globalFlags);
        const singleRe = new RegExp(re.source, re.flags.replace("g", ""));
        let matchedCount = 0;
        let emittedChars = 0;
        const maxMatchesPerScript = 256;
        const maxTotalScriptOutputChars = 2_000_000;

        const prosePreservingStatus = isStatus
          ? splitProsePreservingStatusTemplate(script.replaceString)
          : null;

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
              )
            : "";
          const replacedFragment = formatDisplayRegexCallbackArgs(
            args,
            prosePreservingStatus ? prosePreservingStatus.htmlTemplate : script.replaceString,
            script.trimStrings,
            charName,
            userName,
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
          };
          if (isStatus) {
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
          );
          const cleanedHtml = unwrapHtmlCodeFence(synthetic);
          if (cleanedHtml) {
            statusWidgets.push({
              id: `${script.id || idx}_status`,
              name: script.name?.trim() || "卡内状态面板",
              html: cleanedHtml,
              isStatusWidget: true,
              isStaticLightHtml: false,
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
        ),
      );
    } catch {
      // ignore malformed runtime replacement gracefully
    }
  }

  return {
    text: working,
    inlineWidgets,
    consumedInlineSlots,
    statusWidgets,
    sharedStyles,
  };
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
  },
): string {
  return runTheaterDisplayRegexScripts(rawText, scripts, {
    widgetPolicy: "strip",
    floorDepth: options?.floorDepth,
    charName: options?.charName,
    userName: options?.userName,
  }).text;
}
