import type {
  TheaterCharacterCard,
  TheaterRegexScript,
} from "../../Service/theaterApi";
import { scriptProducesHtmlSkinWidget } from "./renderers/tavernCompatPipeline";

export type OpeningGreetingKind =
  | "narrative"
  | "interactive_launcher"
  | "prompt_seed"
  | "unsupported_placeholder";

export interface ClassifiedOpeningGreeting {
  /** 0 = firstMes, >=1 = alternateGreetings[index - 1] */
  index: number;
  /** 1-based display number (e.g. 1, 2, 3...) */
  ordinal: number;
  kind: OpeningGreetingKind;
  /** Short badge label shown on pills and picker rows */
  badgeLabel: string;
  /** Concise title inferred from heading, matched widget name, or fallback */
  title: string;
  /** Compact 1-2 line preview snippet for list cards */
  previewSnippet: string;
  /** Full cleaned readable prose for the right-hand preview pane */
  fullReadableText: string;
  /** Raw source snippet (trimmed) for placeholder diagnostics */
  rawSnippet: string;
  /** Matched HTML widget regex script name when kind === "interactive_launcher" */
  matchedWidgetName?: string;
  /** Approximate character count of readable prose */
  proseCharCount: number;
}

function compileRegex(raw: string): RegExp | null {
  const trimmed = (raw || "").trim();
  if (!trimmed) return null;
  try {
    if (trimmed.startsWith("/")) {
      const lastSlash = trimmed.lastIndexOf("/");
      if (lastSlash > 0) {
        const pattern = trimmed.slice(1, lastSlash);
        const rawFlags = trimmed.slice(lastSlash + 1);
        const validFlags = rawFlags.replace(/[^gimsuyd]/g, "").replace(/g/g, "");
        return new RegExp(pattern, validFlags);
      }
    }
    return new RegExp(trimmed);
  } catch {
    return null;
  }
}

/**
 * Strips protocol tags, hidden variable initializers, inline styles/scripts, and HTML markup
 * to recover clean readable story prose while preserving natural paragraph breaks.
 */
export function extractReadableOpeningProse(raw: string): string {
  if (!raw) return "";
  let s = raw
    .replace(/\r\n/g, "\n")
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(/\{\{\/\/[\s\S]*?\}\}/g, "")
    .replace(/<style\b[^>]*>[\s\S]*?<\/style>/gi, "")
    .replace(/<script\b[^>]*>[\s\S]*?<\/script>/gi, "")
    .replace(/<(?:Global)?UpdateVariable\b[^>]*>[\s\S]*?<\/(?:Global)?UpdateVariable>/gi, "")
    .replace(/<initvar\b[^>]*>[\s\S]*?<\/initvar>/gi, "")
    .replace(/<JSONPatch\b[^>]*>[\s\S]*?<\/JSONPatch>/gi, "")
    .replace(/<status\b[^>]*>[\s\S]*?<\/status>/gi, "")
    .replace(/<think(?:ing|_nya)?\b[^>]*>[\s\S]*?<\/think(?:ing|_nya)?>/gi, "")
    .replace(/```(?:html|htm|xml|yaml|yml|json|css|js|javascript)?[\s\S]*?```/gi, "")
    .replace(/<(?:StatusPlaceHolderImpl|OpeningPlaceHolder|OpeningPagePlaceHolder|MesuOpeningPagePlaceHolder|LineSelectPlaceHolder|IdentityMenu|IdentityPick)\b[^>]*\/?>/gi, "")
    .replace(/<\/?(?:正文|剧情|内容|开场白|开场|故事|序章)\s*>/g, "\n")
    .replace(/<\/?(?:game|content|main|body|html|div|section|article|header|footer|p|br|span|font|center|b|strong|i|em|u|s|del|blockquote|hr|ul|ol|li|h[1-6]|table|tr|td|th|thead|tbody|details|summary|a|img)\b[^>]*>/gi, "\n")
    .replace(/<[A-Za-z][A-Za-z0-9_-]*(?:\s[^>]*)?\/?>/g, "")
    .replace(/<\/[A-Za-z][A-Za-z0-9_-]*>/g, "")
    .replace(/&nbsp;/gi, " ")
    .replace(/&lt;/gi, "<")
    .replace(/&gt;/gi, ">")
    .replace(/&amp;/gi, "&")
    .replace(/&quot;/gi, '"');

  const lines = s
    .split("\n")
    .map((line) => line.replace(/[ \t]+/g, " ").trim());

  const collapsed: string[] = [];
  let blankRun = 0;
  for (const line of lines) {
    if (!line) {
      blankRun += 1;
      if (blankRun <= 1 && collapsed.length > 0) collapsed.push("");
    } else {
      blankRun = 0;
      collapsed.push(line);
    }
  }
  while (collapsed.length > 0 && collapsed[collapsed.length - 1] === "") {
    collapsed.pop();
  }
  return collapsed.join("\n").trim();
}

function looksLikePlaceholderTokenOnly(text: string): boolean {
  const compact = text.replace(/\s+/g, " ").trim();
  if (!compact) return true;
  if (/^\[\[[A-Za-z0-9_:-]{2,64}\]\]$/.test(compact)) return true;
  if (/^【[^】]{1,24}】$/.test(compact)) return true;
  if (/^(?:CHOOSE\s+ONE|START|MENU|OPENING|HOME|MAIN\s*MENU|SELECT)$/i.test(compact)) return true;
  if (/^\{\{[^}]{1,64}\}\}$/.test(compact)) return true;
  if (/^<[A-Za-z][A-Za-z0-9_-]*(?:\s[^>]*)?\/?>$/.test(compact)) return true;
  return false;
}

function rawContainsInlineHtmlUi(raw: string): boolean {
  const lower = raw.toLowerCase();
  return (
    lower.includes("<!doctype") ||
    lower.includes("<html") ||
    lower.includes("<style") ||
    lower.includes("<script") ||
    lower.includes("<button") ||
    lower.includes("<form")
  );
}

function looksLikeStatusWidgetRegex(rx: TheaterRegexScript): boolean {
  const combined = `${rx.name ?? ""} ${rx.findRegex ?? ""}`.toLowerCase();
  return (
    combined.includes("statusplaceholderimpl") ||
    combined.includes("状态栏") ||
    combined.includes("状态面板") ||
    combined.includes("statusbar") ||
    combined.includes("status_bar")
  );
}

function findMatchedHtmlWidget(
  raw: string,
  regexScripts: TheaterRegexScript[],
): { script: TheaterRegexScript; isStatusOnly: boolean } | null {
  let fallbackStatus: TheaterRegexScript | null = null;
  for (const rx of regexScripts) {
    if (!scriptProducesHtmlSkinWidget(rx)) continue;
    const re = compileRegex(rx.findRegex);
    if (!re) continue;
    if (re.test(raw)) {
      if (!looksLikeStatusWidgetRegex(rx)) {
        return { script: rx, isStatusOnly: false };
      }
      if (!fallbackStatus) fallbackStatus = rx;
    }
  }
  return fallbackStatus ? { script: fallbackStatus, isStatusOnly: true } : null;
}

function inferOpeningTitle(
  readable: string,
  ordinal: number,
  kind: OpeningGreetingKind,
  matchedWidgetName?: string,
): string {
  if (kind === "interactive_launcher") {
    if (matchedWidgetName?.trim()) return matchedWidgetName.trim();
    return ordinal === 1 ? "主开局 · 交互入口" : `开场白 ${ordinal} · 交互入口`;
  }
  if (kind === "prompt_seed") {
    const line = readable.replace(/\s+/g, " ").trim();
    if (line && line.length <= 24) return line;
    return ordinal === 1 ? "主开局 · AI 触发" : `开场白 ${ordinal} · AI 触发`;
  }
  if (kind === "unsupported_placeholder") {
    return ordinal === 1 ? "主开局（占位符）" : `开场白 ${ordinal}（占位符）`;
  }

  const firstLine = readable.split("\n").find((l) => l.trim().length > 0)?.trim() ?? "";
  const headingMatch = firstLine.match(/^#{1,4}\s+(.+)$/);
  if (headingMatch && headingMatch[1].trim().length <= 36) {
    return headingMatch[1].trim();
  }
  const bracketMatch = firstLine.match(/^【([^】]{2,28})】/);
  if (bracketMatch) {
    return bracketMatch[1].trim();
  }
  if (firstLine.length >= 2 && firstLine.length <= 26 && !/[。！？!?]$/.test(firstLine)) {
    return firstLine;
  }
  return ordinal === 1 ? "开场白 1（主开局）" : `开场白 ${ordinal}`;
}

export function classifyCardOpenings(
  card: TheaterCharacterCard | null | undefined,
  extraRegexScripts?: TheaterRegexScript[],
): ClassifiedOpeningGreeting[] {
  if (!card) return [];

  const allRegexScripts = [
    ...(card.regexScripts ?? []),
    ...(extraRegexScripts ?? []),
  ];

  const entries: Array<{ index: number; raw: string }> = [];
  if (typeof card.firstMes === "string" && card.firstMes.trim().length > 0) {
    entries.push({ index: 0, raw: card.firstMes });
  }
  const alts = card.alternateGreetings ?? [];
  for (let i = 0; i < alts.length; i++) {
    const raw = alts[i];
    if (typeof raw === "string" && raw.trim().length > 0) {
      entries.push({ index: i + 1, raw });
    }
  }

  return entries.map(({ index, raw }) => {
    const ordinal = index + 1;
    const readable = extractReadableOpeningProse(raw);
    const compactReadable = readable.replace(/\s+/g, " ").trim();
    const rawTrimmed = raw.trim();
    const rawSnippet = rawTrimmed.replace(/\s+/g, " ").slice(0, 120);
    const matchedWidget = findMatchedHtmlWidget(raw, allRegexScripts);
    const hasInlineHtml = rawContainsInlineHtmlUi(raw);
    const isShortPlaceholder =
      compactReadable.length < 28 || looksLikePlaceholderTokenOnly(compactReadable);
    const isExplicitInteractiveLauncher =
      Boolean(matchedWidget && !matchedWidget.isStatusOnly) &&
      (isShortPlaceholder ||
        /^【(?:跳转页|主页|开局|选角|菜单|选择|首页)】/.test(rawTrimmed));

    const isTechnicalPlaceholder = looksLikePlaceholderTokenOnly(compactReadable);

    let kind: OpeningGreetingKind;
    if (isExplicitInteractiveLauncher) {
      kind = "interactive_launcher";
    } else if (!isShortPlaceholder) {
      kind = "narrative";
    } else if (matchedWidget || hasInlineHtml) {
      kind = "interactive_launcher";
    } else if (!isTechnicalPlaceholder && compactReadable.length >= 2) {
      kind = "prompt_seed";
    } else {
      kind = "unsupported_placeholder";
    }

    const badgeLabel =
      kind === "narrative"
        ? "正文开局"
        : kind === "interactive_launcher"
          ? "交互入口"
          : kind === "prompt_seed"
            ? "AI 触发开局"
            : "仅占位符·无正文";

    const title = inferOpeningTitle(readable, ordinal, kind, matchedWidget?.script.name);

    let previewSnippet: string;
    if (kind === "narrative") {
      previewSnippet = compactReadable.slice(0, 140);
    } else if (kind === "interactive_launcher") {
      const widgetHint = matchedWidget?.script.name
        ? `卡内交互界面「${matchedWidget.script.name}」`
        : "卡内自带 HTML 交互界面";
      previewSnippet = compactReadable
        ? `${widgetHint} · ${compactReadable.slice(0, 90)}`
        : `${widgetHint}（在「酒馆原版」视图中渲染，供选择路线/设定开局）`;
    } else if (kind === "prompt_seed") {
      previewSnippet = `短指令：「${compactReadable}」— 切到此条后点击「续写 / 生成开场」，由 AI 结合世界书现场生成剧情`;
    } else {
      previewSnippet = `原始标记：${rawSnippet || "(空)"} — 该条依赖 SillyTavern 宿主脚本注入，无独立正文`;
    }

    return {
      index,
      ordinal,
      kind,
      badgeLabel,
      title,
      previewSnippet,
      fullReadableText: readable,
      rawSnippet,
      matchedWidgetName: matchedWidget?.script.name,
      proseCharCount: compactReadable.length,
    };
  });
}

/**
 * Picks the best default opening greeting index for starting a new session:
 * - If index 0 is playable (`narrative` or `interactive_launcher`), keep 0.
 * - If index 0 is an `unsupported_placeholder` (e.g. host-DOM script tag like `<IdentityMenu/>`)
 *   and the card has playable alternate greetings, automatically skip to the first playable one!
 */
export function pickRecommendedDefaultGreetingIndex(
  openings: ClassifiedOpeningGreeting[],
): number {
  if (openings.length === 0) return 0;
  const first = openings[0];
  if (first.kind !== "unsupported_placeholder") {
    return first.index;
  }
  const firstNarrative = openings.find((o) => o.kind === "narrative");
  if (firstNarrative) return firstNarrative.index;
  const firstInteractive = openings.find((o) => o.kind === "interactive_launcher");
  if (firstInteractive) return firstInteractive.index;
  return first.index;
}
