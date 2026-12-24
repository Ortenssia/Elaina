import type { TheaterRegexScript } from "../../../Service/theaterApi";
import {
  expandLegacyAngleMacros,
  extractTheaterThinkingBlocks,
  stripRawVariableUpdateBlocks,
} from "../theaterRichText";

export interface TavernCompatHtmlWidgetItem {
  id: string;
  name: string;
  html: string;
  isStatusWidget: boolean;
  placement?: "before_prose" | "after_prose";
  /** True when the widget is pure HTML+CSS with no executable scripts or inline event handlers. */
  isStaticLightHtml?: boolean;
}

export type TavernCompatPageBlock =
  | { kind: "prose"; text: string }
  | { kind: "widget"; widget: TavernCompatHtmlWidgetItem };

export interface TavernCompatPreparedPage {
  prose: string;
  thinkingText?: string;
  /** Ordered interleaved stream of prose segments and inline light-frontend widgets. */
  blocks: TavernCompatPageBlock[];
  inlineWidgets: TavernCompatHtmlWidgetItem[];
  statusWidgets: TavernCompatHtmlWidgetItem[];
}

function parseDisplayRegex(raw: string): RegExp | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  try {
    if (trimmed.startsWith("/")) {
      const lastSlash = trimmed.lastIndexOf("/");
      if (lastSlash > 0) {
        const pattern = trimmed.slice(1, lastSlash);
        const rawFlags = trimmed.slice(lastSlash + 1);
        const validFlags = rawFlags.replace(/[^gimsuyd]/g, "");
        return new RegExp(pattern, validFlags || "g");
      }
    }
    return new RegExp(trimmed, "g");
  } catch {
    return null;
  }
}

function unwrapHtmlCodeFence(raw: string): string {
  const trimmed = raw.trim();
  const fenceMatch = trimmed.match(/^```(?:html|htm|xml)?[ \t]*\r?\n([\s\S]*?)\r?\n?```$/i);
  if (fenceMatch) {
    return fenceMatch[1].trim();
  }
  return trimmed;
}

/**
 * Detects styled block/collapsible light-HTML regex outputs (e.g. TRANS-AM `<details class="transam-fold" style="...">`,
 * `<div class="transam-time-badge" style="...">`, `<details class="tw-fold">`, styled `<table>`) that do not carry
 * a `<style>` tag yet must NOT be flattened into bare text by `parseTheaterInlineRuns`.
 */
function isStyledLightHtmlBlockString(raw: string): boolean {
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

export function isStaticLightHtmlMarkup(html: string): boolean {
  const lower = (html ?? "").toLowerCase();
  if (!lower.trim()) return false;
  if (/<script\b|<iframe\b|<object\b|<embed\b/i.test(lower)) return false;
  if (/\son[a-z]{2,20}\s*=/i.test(lower)) return false;
  if (/javascript\s*:/i.test(lower)) return false;
  if (/\b(?:v-if|v-for|v-model|@click|:class|:style)=/i.test(lower)) return false;
  // Route cards declaring external WebFont/CSS `@import` into the isolated `elaina-sandbox` iframe
  // so `/proxy` can load external fonts without main-origin network fetches.
  if (/@import\s+(?:url\s*\(|["'])/i.test(lower)) return false;
  return true;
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

const TOP_LEVEL_BLOCK_OPEN_RE =
  /<(details|table|div|section|blockquote|style)\b((?:"[^"]*"|'[^']*'|[^>"'])*)>/gi;

function findBalancedBlockEnd(source: string, tagName: string, afterOpenIndex: number): number {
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
      // Unclosed tag: advance past this tag and let paragraph-level fallback handle it safely.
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

    const htmlBlock = normalized.slice(openStart, blockEnd).trim();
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

export function scriptProducesHtmlSkinWidget(script: TheaterRegexScript): boolean {
  if (!script?.enabled || !script.markdownOnly || !script.findRegex?.trim()) return false;
  if (script.promptOnly && !script.markdownOnly) return false;
  if (
    script.placement &&
    script.placement.length > 0 &&
    !script.placement.includes("ai_output")
  ) {
    return false;
  }
  return isFullHtmlWidgetString(script.replaceString);
}

function isFullHtmlWidgetString(replaceString: string): boolean {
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

function isInlineImageHtmlString(replaceString: string): boolean {
  const lower = (replaceString ?? "").toLowerCase();
  if (!lower.includes("<")) return false;
  return (
    /<img\b/i.test(lower) ||
    /role\s*=\s*["']img["']/i.test(lower) ||
    /background(?:-image)?\s*:[^;"']*url\(/i.test(lower) ||
    lower.includes("data:image/")
  );
}

function isHtmlUiString(replaceString: string): boolean {
  const lower = (replaceString ?? "").toLowerCase();
  return (
    isFullHtmlWidgetString(replaceString) ||
    isInlineImageHtmlString(replaceString) ||
    lower.includes("<div") ||
    lower.includes("<table") ||
    lower.includes("<svg")
  );
}

function looksLikeStatusScript(script: TheaterRegexScript): boolean {
  const findLower = (script.findRegex ?? "").toLowerCase();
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

function isMvuVariableUpdateDebugScript(script: TheaterRegexScript): boolean {
  const nameLower = (script.name ?? "").toLowerCase();
  const findLower = (script.findRegex ?? "").toLowerCase();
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

function stripRawMvuProtocolTags(text: string): string {
  return stripRawVariableUpdateBlocks(text)
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(/<game\b[^>]*>([\s\S]*?)<\/game>/gi, "$1")
    .replace(/<\/?game\b[^>]*>/gi, "")
    .replace(/<正文\s*>([\s\S]*?)<\/正文\s*>/g, "$1")
    .replace(/<\/?正文\s*>/g, "")
    .replace(/\r\n?/g, "\n")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
}

const WIDGET_SENTINEL_PREFIX = "@@ELAINA_TAVERN_WIDGET_";
const WIDGET_SENTINEL_RE = /@@ELAINA_TAVERN_WIDGET_(\d+)@@/g;

function extractRawEmbeddedHtmlBlocks(
  text: string,
  inlineWidgets: TavernCompatHtmlWidgetItem[],
): string {
  let working = text;
  let embeddedIndex = 0;

  const pushEmbedded = (idPrefix: string, name: string, trimmed: string): string => {
    embeddedIndex += 1;
    const slotIdx = inlineWidgets.length;
    inlineWidgets.push({
      id: `${idPrefix}_${embeddedIndex}`,
      name,
      html: trimmed,
      isStatusWidget: false,
      isStaticLightHtml: isStaticLightHtmlMarkup(trimmed),
    });
    return `\n\n${WIDGET_SENTINEL_PREFIX}${slotIdx}@@\n\n`;
  };

  // 1. Fenced ```html / ```htm interactive blocks embedded directly in card prose/firstMes.
  working = working.replace(/```(?:html|htm)[ \t]*\r?\n([\s\S]*?)\r?\n?```/gi, (full, body: string) => {
    const trimmed = body.trim();
    if (!trimmed || !isHtmlUiString(trimmed)) return full;
    return pushEmbedded("raw_fenced", "卡内 HTML 面板", trimmed);
  });

  // 2. Full standalone HTML documents embedded directly without markdown fencing.
  working = working.replace(/(?:<!doctype\s+html[^>]*>\s*)?<html\b[\s\S]*?<\/html>/gi, (match) => {
    const trimmed = match.trim();
    if (!trimmed) return "";
    return pushEmbedded("raw_doc", "卡内原版页面", trimmed);
  });

  // 3. Unfenced <style>...</style> + block HTML/JS fragments embedded directly in card content.
  if (
    !working.includes(WIDGET_SENTINEL_PREFIX) &&
    /<style[\s>][\s\S]*?<\/style>/i.test(working) &&
    /(?:<(?:div|section|table|main|article|form|button)\b|<script[\s>])/i.test(working)
  ) {
    const trimmed = working.trim();
    if (trimmed) {
      return pushEmbedded("raw_styled", "卡内交互排版", trimmed);
    }
  }

  return working.replace(/\n{3,}/g, "\n\n").trim();
}

/**
 * Faithful SillyTavern display pipeline for `TavernCompat` mode:
 * - Explicitly skips Grimoire heuristic status-panel disassembly (`extractTheaterStatusBlocks`).
 * - Strips `<thinking>` and raw MVU `<UpdateVariable>`/`<JSONPatch>` protocol tags.
 * - Evaluates display-side (`markdownOnly` / `ai_output`) regex scripts directly, routing
 *   HTML/CSS/JS widgets into sandbox frames while keeping surrounding prose intact.
 */
function expandDisplayReplaceMacros(
  replaceString: string | null | undefined,
  charName?: string,
  userName?: string,
): string {
  let out = (replaceString ?? "").replace(/\{\{match\}\}/gi, "$$&");
  if (charName) {
    const safeChar = charName.replace(/\$/g, "$$$$");
    out = out.replace(/\{\{char\}\}/gi, safeChar);
  }
  if (userName) {
    const safeUser = userName.replace(/\$/g, "$$$$");
    out = out.replace(/\{\{user\}\}/gi, safeUser);
  }
  return out;
}

function stripTrimStrings(val: string, trimStrings?: string[] | null): string {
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
 * Applies a single matched regex replacement using SillyTavern semantics:
 * - Expands `{{match}}`, `{{char}}`, `{{user}}`.
 * - When `trimStrings` is non-empty, strips tokens ONLY from the matched string and capture
 *   groups (`$&`, `$1..$n`) before substituting into `replaceString` (never globally mutating
 *   unrelated prose outside the match).
 */
function applyDisplayRegexReplacement(
  fullMatch: string,
  singleRe: RegExp,
  replaceString: string | null | undefined,
  trimStrings: string[] | undefined,
  charName?: string,
  userName?: string,
): string {
  const normalizedReplace = expandDisplayReplaceMacros(replaceString, charName, userName);
  const activeTrims = (trimStrings ?? []).filter((t) => Boolean(t));
  if (activeTrims.length === 0) {
    return fullMatch.replace(singleRe, normalizedReplace);
  }
  return fullMatch.replace(singleRe, (...args: unknown[]) => {
    const matched = String(args[0] ?? "");
    // `String.prototype.replace` passes `(match, ...captures, offset, string, groups?)`
    let capEnd = args.length - 2;
    if (capEnd > 1 && typeof args[args.length - 1] === "object" && args[args.length - 1] !== null) {
      capEnd = args.length - 3;
    }
    const captures = args.slice(1, Math.max(1, capEnd));
    return normalizedReplace.replace(/\$(\$|&|\d{1,2})/g, (_, tok: string) => {
      if (tok === "$") return "$";
      if (tok === "&") return stripTrimStrings(matched, activeTrims);
      const n = Number(tok);
      if (n === 0) return stripTrimStrings(matched, activeTrims);
      const cap = captures[n - 1];
      return cap !== undefined && cap !== null ? stripTrimStrings(String(cap), activeTrims) : "";
    });
  });
}

export function prepareTavernCompatPageContent(params: {
  rawSource: string;
  scripts?: TheaterRegexScript[] | null;
  statData?: Record<string, unknown> | null;
  charName?: string;
  userName?: string;
  /** Floor depth from the newest floor (`0` = active/latest floor, `>= 1` = historical floors). */
  floorDepth?: number;
}): TavernCompatPreparedPage {
  const thinkingSplit = extractTheaterThinkingBlocks(params.rawSource ?? "");
  const thinkingText = thinkingSplit.thinkingText?.trim() || undefined;
  let working = expandLegacyAngleMacros(
    thinkingSplit.prose,
    params.userName,
    params.charName,
  );

  const inlineWidgets: TavernCompatHtmlWidgetItem[] = [];
  const statusWidgets: TavernCompatHtmlWidgetItem[] = [];
  const scripts = params.scripts ?? [];
  const hasStatData = Boolean(params.statData && Object.keys(params.statData).length > 0);
  const floorDepth =
    typeof params.floorDepth === "number" && Number.isFinite(params.floorDepth) && params.floorDepth >= 0
      ? Math.floor(params.floorDepth)
      : 0;

  for (let idx = 0; idx < scripts.length; idx++) {
    const script = scripts[idx];
    if (!script.enabled || !script.findRegex?.trim()) continue;
    if (script.promptOnly && !script.markdownOnly) continue;
    if (typeof script.minDepth === "number" && floorDepth < script.minDepth) continue;
    if (typeof script.maxDepth === "number" && floorDepth > script.maxDepth) continue;
    if (
      script.placement &&
      script.placement.length > 0 &&
      !script.placement.includes("ai_output")
    ) {
      continue;
    }
    if (isMvuVariableUpdateDebugScript(script)) {
      // Strip raw matched MVU debug tags without mounting a debug box widget.
      const debugRe = parseDisplayRegex(script.findRegex);
      if (debugRe) {
        try {
          working = working.replace(debugRe, "");
        } catch {
          // ignore malformed regex
        }
      }
      continue;
    }

    const re = parseDisplayRegex(script.findRegex);
    if (!re) continue;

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
        const maxMatchesPerScript = 24;

        working = working.replace(globalRe, (fullMatch) => {
          if (matchedCount >= maxMatchesPerScript) return fullMatch;
          const replacedFragment = applyDisplayRegexReplacement(
            fullMatch,
            singleRe,
            script.replaceString,
            script.trimStrings,
            params.charName,
            params.userName,
          );
          const cleanedHtml = unwrapHtmlCodeFence(replacedFragment);
          matchedCount += 1;
          if (!cleanedHtml) return "";

          const suffix = matchedCount > 1 ? `_${matchedCount}` : "";
          const widget: TavernCompatHtmlWidgetItem = {
            id: `${script.id || idx}_${isStatus ? "status" : "inline"}${suffix}`,
            name: script.name?.trim() || (isStatus ? "卡内状态面板" : "卡内交互组件"),
            html: cleanedHtml,
            isStatusWidget: isStatus,
            isStaticLightHtml: !isStatus && isStaticLightHtmlMarkup(cleanedHtml),
          };
          if (isStatus) {
            statusWidgets.push(widget);
            return "";
          }
          const slotIdx = inlineWidgets.length;
          inlineWidgets.push(widget);
          return `\n\n${WIDGET_SENTINEL_PREFIX}${slotIdx}@@\n\n`;
        });

        // Synthesize `<StatusPlaceHolderImpl/>` widget when MVU `statData` is present on the floor.
        if (
          matchedCount === 0 &&
          isStatus &&
          hasStatData &&
          script.findRegex.toLowerCase().includes("statusplaceholderimpl")
        ) {
          const synthetic = applyDisplayRegexReplacement(
            "<StatusPlaceHolderImpl/>",
            singleRe,
            script.replaceString,
            script.trimStrings,
            params.charName,
            params.userName,
          );
          const cleanedHtml = unwrapHtmlCodeFence(synthetic);
          if (cleanedHtml) {
            statusWidgets.push({
              id: `${script.id || idx}_status`,
              name: script.name?.trim() || "卡内状态面板",
              html: cleanedHtml,
              isStatusWidget: true,
              isStaticLightHtml: false,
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
      const singleRe = new RegExp(re.source, re.flags.replace("g", ""));
      working = working.replace(re, (fullMatch) =>
        applyDisplayRegexReplacement(
          fullMatch,
          singleRe,
          script.replaceString,
          script.trimStrings,
          params.charName,
          params.userName,
        ),
      );
    } catch {
      // ignore malformed runtime replacement gracefully
    }
  }

  working = expandLegacyAngleMacros(
    stripRawMvuProtocolTags(working),
    params.userName,
    params.charName,
  );
  working = extractRawEmbeddedHtmlBlocks(working, inlineWidgets);

  // Split sentinel-annotated `working` into an ordered interleaved stream of prose + widgets,
  // and annotate each widget's coarse placement (`before_prose` / `after_prose`) for callers.
  const blocks: TavernCompatPageBlock[] = [];
  const proseParts: string[] = [];
  let seenProse = false;
  let cursor = 0;
  WIDGET_SENTINEL_RE.lastIndex = 0;
  let sm: RegExpExecArray | null;
  while ((sm = WIDGET_SENTINEL_RE.exec(working)) !== null) {
    const chunk = working
      .slice(cursor, sm.index)
      .replace(/<!--[\s\S]*?-->/g, "")
      .replace(/\r\n?/g, "\n")
      .replace(/\n{3,}/g, "\n\n")
      .trim();
    if (chunk) {
      blocks.push({ kind: "prose", text: chunk });
      proseParts.push(chunk);
      seenProse = true;
    }
    const wIdx = Number(sm[1]);
    const widget = inlineWidgets[wIdx];
    if (widget) {
      widget.placement = seenProse ? "after_prose" : "before_prose";
      blocks.push({ kind: "widget", widget });
    }
    cursor = sm.index + sm[0].length;
  }
  const tailChunk = working
    .slice(cursor)
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(/\r\n?/g, "\n")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
  if (tailChunk) {
    blocks.push({ kind: "prose", text: tailChunk });
    proseParts.push(tailChunk);
  }

  return {
    prose: proseParts.join("\n\n").trim(),
    thinkingText,
    blocks,
    inlineWidgets,
    statusWidgets,
  };
}
