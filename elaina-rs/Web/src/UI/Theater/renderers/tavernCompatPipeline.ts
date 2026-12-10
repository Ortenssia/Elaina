import type { TheaterRegexScript } from "../../../Service/theaterApi";
import { extractTheaterThinkingBlocks } from "../theaterRichText";

export interface TavernCompatHtmlWidgetItem {
  id: string;
  name: string;
  html: string;
  isStatusWidget: boolean;
}

export interface TavernCompatPreparedPage {
  prose: string;
  thinkingText?: string;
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

function isHtmlUiString(replaceString: string): boolean {
  const lower = (replaceString ?? "").toLowerCase();
  return (
    isFullHtmlWidgetString(replaceString) ||
    lower.includes("<div") ||
    lower.includes("<table") ||
    lower.includes("<svg")
  );
}

function looksLikeStatusScript(script: TheaterRegexScript): boolean {
  const combined = `${script.name ?? ""} ${script.findRegex ?? ""}`.toLowerCase();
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
    /<\s*\(?\s*(?:global)?update(?:\(\?:)?variable|<jsonpatch\b/i.test(findLower) ||
    findLower.includes("update(?:variable)?") ||
    findLower.includes("updatevariable");
  if (!targetsUpdateTag) return false;
  return (
    nameLower.includes("变量更新") ||
    nameLower.includes("updatevariable") ||
    !looksLikeStatusScript(script)
  );
}

function stripRawMvuProtocolTags(text: string): string {
  return text
    .replace(/<(?:Global)?UpdateVariable\b[^>]*>[\s\S]*?<\/(?:Global)?UpdateVariable>/gi, "")
    .replace(/<JSONPatch\b[^>]*>[\s\S]*?<\/JSONPatch>/gi, "")
    .replace(/<StatusPlaceHolderImpl\s*\/?>/gi, "")
    .trim();
}

function extractRawEmbeddedHtmlBlocks(
  text: string,
  inlineWidgets: TavernCompatHtmlWidgetItem[],
): string {
  let working = text;
  let embeddedIndex = 0;

  // 1. Fenced ```html / ```htm interactive blocks embedded directly in card prose/firstMes.
  working = working.replace(/```(?:html|htm)[ \t]*\r?\n([\s\S]*?)\r?\n?```/gi, (full, body: string) => {
    const trimmed = body.trim();
    if (!trimmed || !isHtmlUiString(trimmed)) return full;
    embeddedIndex += 1;
    inlineWidgets.push({
      id: `raw_fenced_${embeddedIndex}`,
      name: "卡内 HTML 面板",
      html: trimmed,
      isStatusWidget: false,
    });
    return "";
  });

  // 2. Full standalone HTML documents embedded directly without markdown fencing.
  working = working.replace(/(?:<!doctype\s+html[^>]*>\s*)?<html\b[\s\S]*?<\/html>/gi, (match) => {
    const trimmed = match.trim();
    if (!trimmed) return "";
    embeddedIndex += 1;
    inlineWidgets.push({
      id: `raw_doc_${embeddedIndex}`,
      name: "卡内原版页面",
      html: trimmed,
      isStatusWidget: false,
    });
    return "";
  });

  // 3. Unfenced <style>...</style> + block HTML/JS fragments embedded directly in card content.
  if (
    /<style[\s>][\s\S]*?<\/style>/i.test(working) &&
    /(?:<(?:div|section|table|main|article|form|button)\b|<script[\s>])/i.test(working)
  ) {
    const trimmed = working.trim();
    if (trimmed) {
      embeddedIndex += 1;
      inlineWidgets.push({
        id: `raw_styled_${embeddedIndex}`,
        name: "卡内交互排版",
        html: trimmed,
        isStatusWidget: false,
      });
      return "";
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
export function prepareTavernCompatPageContent(params: {
  rawSource: string;
  scripts?: TheaterRegexScript[] | null;
  statData?: Record<string, unknown> | null;
}): TavernCompatPreparedPage {
  const thinkingSplit = extractTheaterThinkingBlocks(params.rawSource ?? "");
  const thinkingText = thinkingSplit.thinkingText?.trim() || undefined;
  let working = thinkingSplit.prose;

  const inlineWidgets: TavernCompatHtmlWidgetItem[] = [];
  const statusWidgets: TavernCompatHtmlWidgetItem[] = [];
  const scripts = params.scripts ?? [];
  const hasStatData = Boolean(params.statData && Object.keys(params.statData).length > 0);

  for (let idx = 0; idx < scripts.length; idx++) {
    const script = scripts[idx];
    if (!script.enabled || !script.findRegex?.trim()) continue;
    if (script.promptOnly && !script.markdownOnly) continue;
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
        (isStatus && isHtmlUiString(script.replaceString)));

    if (isWidget) {
      let matchSource = working;
      let match = re.exec(matchSource);
      if (
        !match &&
        isStatus &&
        hasStatData &&
        script.findRegex.toLowerCase().includes("statusplaceholderimpl")
      ) {
        matchSource = "<StatusPlaceHolderImpl/>";
        re.lastIndex = 0;
        match = re.exec(matchSource);
      }
      if (match) {
        try {
          const singleRe = new RegExp(re.source, re.flags.replace("g", ""));
          const replacedFragment = match[0].replace(singleRe, script.replaceString);
          const cleanedHtml = unwrapHtmlCodeFence(replacedFragment);
          if (cleanedHtml) {
            const widget: TavernCompatHtmlWidgetItem = {
              id: `${script.id || idx}_${isStatus ? "status" : "inline"}`,
              name: script.name?.trim() || (isStatus ? "卡内状态面板" : "卡内交互组件"),
              html: cleanedHtml,
              isStatusWidget: isStatus,
            };
            if (isStatus) {
              statusWidgets.push(widget);
            } else {
              inlineWidgets.push(widget);
            }
          }
          // Remove raw matched tags from prose so card protocol markup does not leak below/above the iframe.
          const stripRe = parseDisplayRegex(script.findRegex);
          if (stripRe) {
            working = working.replace(stripRe, "");
          }
        } catch {
          // ignore malformed replacement gracefully
        }
      }
      continue;
    }

    // Standard non-widget display regex replacement (preserving card-authored text/markdown transforms).
    try {
      const replacement = (script.replaceString ?? "").replace(/\{\{match\}\}/gi, "$$&");
      working = working.replace(re, replacement);
    } catch {
      // ignore malformed runtime replacement gracefully
    }
  }

  working = stripRawMvuProtocolTags(working);
  working = extractRawEmbeddedHtmlBlocks(working, inlineWidgets);

  return {
    prose: working,
    thinkingText,
    inlineWidgets,
    statusWidgets,
  };
}
