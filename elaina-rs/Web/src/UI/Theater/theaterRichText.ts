import {
  applyTheaterDisplayRegexScripts,
  normalizeBoundedBoldWhitespace,
  normalizePlainProseAtxHeadings,
  stripRegexLookarounds,
  type TheaterDisplayRegexScriptLike,
} from "./renderers/theaterDisplayRegex";

export {
  applyTheaterDisplayRegexScripts,
  stripRegexLookarounds,
  type TheaterDisplayRegexScriptLike,
};

export type TheaterStatusExtractMode = "auto" | "standard_only" | "preserve_raw";
export type TheaterStatusDisplayPlacement = "smart" | "left" | "footer" | "hidden";

export interface TheaterStatusField {
  key: string;
  value: string;
  kind: "meter" | "badge" | "text";
  percent?: number;
  tone?: "crimson" | "indigo" | "gold" | "muted";
}

export interface TheaterStatusBlock {
  title: string;
  fields: TheaterStatusField[];
}

export interface TheaterInlineHtmlBlock {
  id: string;
  title: string;
  html: string;
}

export interface TheaterInlineFoldBlock {
  id: string;
  summary: string;
  body: string;
  isTruncated?: boolean;
  /** Optional rendering hint: `"thought"` renders as a subtle italicized inner-thought block. */
  variant?: "fold" | "thought";
}

export interface TheaterInlineBannerBlock {
  id: string;
  label?: string;
  text: string;
}

export type TheaterPresetMetaKind =
  | "summary"
  | "comment"
  | "brief"
  | "record"
  | "inner"
  | "background"
  | "past_options"
  | "status_note"
  | "other";

export interface TheaterPresetMetaNote {
  id: string;
  label: string;
  kind: TheaterPresetMetaKind;
  content: string;
  /** True when `content` contains safe lightweight HTML markup (e.g. from a preset `<details>` body). */
  isHtml?: boolean;
}

export interface ExtractedTheaterContent {
  prose: string;
  statusBlocks: TheaterStatusBlock[];
  thinkingText?: string;
  nativeSparks?: string[];
  inlineHtmlBlocks?: TheaterInlineHtmlBlock[];
  inlineFoldBlocks?: TheaterInlineFoldBlock[];
  inlineBannerBlocks?: TheaterInlineBannerBlock[];
  presetMetaNotes?: TheaterPresetMetaNote[];
}

export type TheaterRunSemantic =
  | "narration"
  | "dialogue"
  | "action"
  | "term"
  | "location"
  | "bookTitle";

export type TheaterGlossCategory = "worldbook" | "item" | "location" | "character";

export interface TheaterWorldbookGlossTerm {
  term: string;
  entryName: string;
  worldbookName: string;
  content: string;
  category?: TheaterGlossCategory;
  /** Target worldbook key in Codex (`"card:<cardId>"` for card-embedded lorebook, or standalone `wb.id`). */
  worldbookId?: string;
  /** Target entry ID inside the worldbook for direct jump-to-entry in Codex. */
  entryId?: string;
}

export interface TheaterTextRun {
  text: string;
  semantic?: TheaterRunSemantic;
  bold?: boolean;
  italic?: boolean;
  strike?: boolean;
  underline?: boolean;
  code?: boolean;
  codeBlock?: boolean;
  codeLang?: string;
  quote?: boolean;
  /** Click-to-reveal concealed spoiler span (e.g. TRANS-AM `<ta_inner>`). */
  spoiler?: boolean;
  /** Optional Ruby furigana/annotation metadata preserved from `<ruby><rt>` tags. */
  ruby?: {
    base: string;
    annotation: string;
  };
  color?: string;
  /** Original author-specified CSS color before surface contrast adaptation. */
  rawColor?: string;
  isLineBreak?: boolean;
  /** Standalone `<hr>` thematic divider */
  isHorizontalRule?: boolean;
  /** Standalone `【...】` scene/location header line */
  isHeadingLine?: boolean;
  /** Line originated from a Markdown blockquote (`> ...`) */
  isBlockquoteLine?: boolean;
  /** Inline story illustration parsed from Markdown `![alt](url)` or bare `<img src="...">` */
  inlineImage?: {
    url: string;
    alt: string;
  };
  /** Card-script gallery CG tag `[cg:角色_动作#轮播/双图|说明]` resolved natively without eval */
  scriptCgTag?: {
    body: string;
    rawToken: string;
  };
  /** Matched active Worldbook / session entity for inline tinted underline + hover/click gloss */
  worldbookGloss?: {
    entryName: string;
    worldbookName: string;
    content: string;
    category?: TheaterGlossCategory;
    worldbookId?: string;
    entryId?: string;
  };
}

const NAMED_COLORS: Record<string, [number, number, number]> = {
  black: [24, 20, 18],
  white: [255, 255, 255],
  red: [220, 38, 38],
  crimson: [196, 30, 58],
  darkred: [139, 0, 0],
  pink: [244, 114, 182],
  hotpink: [236, 72, 153],
  deeppink: [219, 39, 119],
  rose: [225, 29, 72],
  coral: [240, 108, 92],
  orange: [234, 88, 12],
  amber: [217, 119, 6],
  gold: [212, 160, 23],
  yellow: [234, 179, 8],
  green: [22, 163, 74],
  emerald: [16, 185, 129],
  teal: [13, 148, 136],
  cyan: [6, 182, 212],
  aqua: [6, 182, 212],
  skyblue: [56, 189, 248],
  blue: [37, 99, 235],
  royalblue: [59, 102, 184],
  indigo: [67, 56, 202],
  purple: [147, 51, 234],
  violet: [124, 58, 237],
  magenta: [192, 38, 211],
  lavender: [167, 139, 250],
  brown: [124, 68, 38],
  gray: [107, 114, 128],
  grey: [107, 114, 128],
  silver: [156, 163, 175],
};

function parseCssColorToRgb(raw: string): [number, number, number] | null {
  const cleaned = raw.trim().toLowerCase().replace(/^['"]|['"]$/g, "");
  if (!cleaned) return null;
  if (NAMED_COLORS[cleaned]) return NAMED_COLORS[cleaned];

  const hexMatch = cleaned.match(/^#([0-9a-f]{3}|[0-9a-f]{6})$/i);
  if (hexMatch) {
    const hex = hexMatch[1];
    if (hex.length === 3) {
      return [
        parseInt(hex[0] + hex[0], 16),
        parseInt(hex[1] + hex[1], 16),
        parseInt(hex[2] + hex[2], 16),
      ];
    }
    return [
      parseInt(hex.slice(0, 2), 16),
      parseInt(hex.slice(2, 4), 16),
      parseInt(hex.slice(4, 6), 16),
    ];
  }

  const rgbMatch = cleaned.match(/^rgba?\(\s*(\d{1,3})\s*,\s*(\d{1,3})\s*,\s*(\d{1,3})/);
  if (rgbMatch) {
    return [
      Math.min(255, Number(rgbMatch[1])),
      Math.min(255, Number(rgbMatch[2])),
      Math.min(255, Number(rgbMatch[3])),
    ];
  }
  return null;
}

/**
 * Ensures author-specified colors (often authored for dark SillyTavern themes)
 * maintain crisp contrast on sunlit #FAF5EA cotton-rag parchment.
 */
export function adaptColorForParchment(rawColor?: string | null): string | undefined {
  if (!rawColor) return undefined;
  const rgb = parseCssColorToRgb(rawColor);
  if (!rgb) return undefined;
  let [r, g, b] = rgb;
  const lum = (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;

  // Nearly white or neutral pale gray -> warm walnut ink
  const maxC = Math.max(r, g, b);
  const minC = Math.min(r, g, b);
  const sat = maxC === 0 ? 0 : (maxC - minC) / maxC;
  if (lum > 0.78 && sat < 0.18) {
    return "#5E4F43";
  }

  // Darken overly bright hues while keeping chromatic identity intact
  const targetMaxLum = 0.44;
  if (lum > targetMaxLum) {
    const factor = targetMaxLum / lum;
    r = Math.round(r * factor);
    g = Math.round(g * factor);
    b = Math.round(b * factor);
  }
  return `rgb(${r}, ${g}, ${b})`;
}

/**
 * Surface-aware author color adaptation so `<font color>` and `<span style="color:...">`
 * stay legible (>= 4.5:1) on BOTH light parchment/vellum surfaces AND dark nocturne/adaptive surfaces.
 */
export function adaptAuthorColorForSurface(
  rawColor?: string | null,
  isDarkSurface = false,
): string | undefined {
  if (!rawColor) return undefined;
  if (!isDarkSurface) {
    return adaptColorForParchment(rawColor);
  }
  const rgb = parseCssColorToRgb(rawColor);
  if (!rgb) return undefined;
  let [r, g, b] = rgb;
  const lum = (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
  const maxC = Math.max(r, g, b);
  const minC = Math.min(r, g, b);
  const sat = maxC === 0 ? 0 : (maxC - minC) / maxC;

  // Nearly black or dark neutral gray -> crisp light neutral ink on dark stages
  if (lum < 0.22 && sat < 0.18) {
    return "#E5E7EB";
  }

  // Lift dark/muddy hues toward luminous readable tones while preserving hue identity
  const targetMinLum = 0.62;
  if (lum < targetMinLum) {
    const blend = Math.min(0.82, (targetMinLum - lum) / Math.max(0.18, 1 - lum));
    r = Math.round(r + (248 - r) * blend);
    g = Math.round(g + (248 - g) * blend);
    b = Math.round(b + (248 - b) * blend);
  }
  return `rgb(${r}, ${g}, ${b})`;
}

function classifyStatusTone(key: string, value: string): TheaterStatusField["tone"] {
  const combined = `${key} ${value}`.toLowerCase();
  if (/(未|无|正常|关闭|安全|冷静|清醒|none|off|normal|safe)/.test(value.toLowerCase())) {
    return "muted";
  }
  if (/(魔力|灵力|mp|mana|星|法力|理智|san|精神)/.test(combined)) {
    return "indigo";
  }
  if (/(好感|亲密|心情|情绪|精力|体力|hp|经验|金币|等级|lv)/.test(combined)) {
    return "gold";
  }
  if (/(已|破坏|堕落|催眠|发情|高潮|警告|危险|异常|中毒|受伤|debuff|corrupt)/.test(combined)) {
    return "crimson";
  }
  return "gold";
}

const BOX_DRAWING_RE = /[\u2500-\u257F\u00A6]/;
const BOX_DRAWING_GLOBAL_RE = /[\u2500-\u257F\u00A6]/g;
const BOX_EDGE_STRIP_RE = /^[\u2500-\u257F\u00A6\uFF5C|\s]+|[\u2500-\u257F\u00A6\uFF5C|\s]+$/g;

function normalizeSpacedSectionTitle(raw: string): string {
  let cleaned = raw
    .replace(BOX_EDGE_STRIP_RE, "")
    .replace(/^[✦◆◇★☆•·═━─\s]+|[✦◆◇★☆•·═━─\s]+$/g, "")
    .replace(/[*_`~]/g, "")
    .trim();
  if (!cleaned) return "";
  // Collapse decorative wide-spaced CJK titles like `旅 伴   艾 莉` -> `旅伴 · 艾莉`
  const groups = cleaned.split(/\s{2,}/).map((g) => {
    const tokens = g.trim().split(/\s+/);
    const singleCjkRatio =
      tokens.length >= 2
        ? tokens.filter((t) => /^[\u4e00-\u9fff\u3040-\u30ff]$/.test(t)).length / tokens.length
        : 0;
    return singleCjkRatio >= 0.7 ? tokens.join("") : g.trim();
  });
  cleaned = groups.filter(Boolean).join(" · ");
  return cleaned;
}

function stripBoxLineEdges(rawLine: string): string {
  return rawLine.replace(BOX_EDGE_STRIP_RE, "").trim();
}

function looksLikeStatusPanelBody(body: string): boolean {
  let boxLines = 0;
  let kvLines = 0;
  let codeLines = 0;
  let nonBorderLines = 0;

  for (const rawLine of body.split(/\r?\n/)) {
    const trimmed = rawLine.trim();
    if (!trimmed) continue;
    const boxMatches = trimmed.match(BOX_DRAWING_GLOBAL_RE);
    const startsOrEndsPipe = /^[\u2500-\u257F\u00A6|]|[\u2500-\u257F\u00A6|]$/.test(trimmed);
    if ((boxMatches && boxMatches.length >= 2) || startsOrEndsPipe) {
      boxLines += 1;
    }
    const inner = stripBoxLineEdges(trimmed);
    if (!inner || /^[-=_*#~·.]+$/.test(inner)) continue;
    nonBorderLines += 1;

    const lower = inner.toLowerCase();
    if (
      /^(?:fn |pub fn |def |class |const |let |var |import |export |return |function |#include)/.test(
        lower,
      ) ||
      inner.includes("=>") ||
      /[;{]$/.test(inner)
    ) {
      codeLines += 1;
      continue;
    }

    const kvMatch = inner.match(/^([^:：]{1,34}?)\s*[:：]\s*(.*)$/);
    if (kvMatch) {
      const key = kvMatch[1].trim();
      if (
        key.length >= 1 &&
        key.length <= 32 &&
        !/[{};]|::|\/\/|https?:/i.test(key)
      ) {
        kvLines += 1;
      }
    }
  }

  if (codeLines >= 2 && boxLines < 3) return false;
  if (boxLines >= 3 && nonBorderLines >= 2 && (kvLines >= 1 || /[✦◆状态]|status/i.test(body))) {
    return true;
  }
  return kvLines >= 3 && codeLines === 0;
}

function parseStatusField(rawKey: string, rawVal: string): TheaterStatusField | null {
  const key = rawKey
    .replace(BOX_EDGE_STRIP_RE, "")
    .replace(/^[-•*✦◆▪『「\s]+/, "")
    .replace(/[』」\s]+$/, "")
    .replace(/[*_`~]/g, "")
    .trim();
  const value = rawVal
    .replace(BOX_EDGE_STRIP_RE, "")
    .replace(/[*_`~]/g, "")
    .replace(/<[^>]+>/g, "")
    .trim()
    .replace(/^[『「]+([^』」]+)$/, "$1")
    .replace(/^([^『「]+)[』」]+$/, "$1")
    .trim();
  if (!key) return null;

  const tone = classifyStatusTone(key, value);
  if (!value) {
    return { key, value: "", kind: "text", tone };
  }

  // Fraction meter: e.g. "40/100" or "40 / 100"
  const fracMatch = value.match(/^(-?\d+(?:\.\d+)?)\s*\/\s*(\d+(?:\.\d+)?)(.*)$/);
  if (fracMatch) {
    const cur = Number(fracMatch[1]);
    const max = Number(fracMatch[2]);
    if (Number.isFinite(cur) && Number.isFinite(max) && max > 0) {
      const pct = Math.max(0, Math.min(100, (cur / max) * 100));
      return { key, value, kind: "meter", percent: pct, tone };
    }
  }

  // Percentage meter: e.g. "65%"
  const pctMatch = value.match(/^(-?\d+(?:\.\d+)?)\s*%$/);
  if (pctMatch) {
    const pct = Math.max(0, Math.min(100, Number(pctMatch[1])));
    return { key, value, kind: "meter", percent: pct, tone };
  }

  // Bare 0..100 integer/float meter (e.g. "魔力饱和: 40", "堕落值: 10", "高潮: 0")
  const bareNumMatch = value.match(/^(\d+(?:\.\d+)?)$/);
  if (bareNumMatch) {
    const num = Number(bareNumMatch[1]);
    const looksLikeMeter =
      num <= 100 &&
      /(值|度|指数|饱和|率|条|力|点|好感|亲密|堕落|发情|高潮|hp|mp|sp|san|exp|progress|level|lv)/i.test(
        key,
      );
    if (looksLikeMeter) {
      return { key, value, kind: "meter", percent: Math.max(0, Math.min(100, num)), tone };
    }
  }

  if (value.length <= 14 && !/[，。；！？,\n]/.test(value)) {
    return { key, value, kind: "badge", tone };
  }
  return { key, value, kind: "text", tone };
}

function finalizeSectionFields(fields: TheaterStatusField[]): TheaterStatusField[] {
  return fields
    .map((f) => {
      const v = f.value.trim();
      if (!v) return null;
      const reParsed = parseStatusField(f.key, v);
      return reParsed ?? { ...f, value: v, kind: "text" as const };
    })
    .filter((f): f is TheaterStatusField => f !== null);
}

function parseStatusSections(body: string, defaultTitle = "状态栏"): TheaterStatusBlock[] {
  const sections: Array<{ title: string; fields: TheaterStatusField[] }> = [];
  let current: { title: string; fields: TheaterStatusField[] } = {
    title: defaultTitle,
    fields: [],
  };

  const pushCurrentAndStart = (nextTitle: string) => {
    const finalized = finalizeSectionFields(current.fields);
    if (finalized.length > 0) {
      sections.push({ title: current.title, fields: finalized });
    }
    current = { title: nextTitle || defaultTitle, fields: [] };
  };

  const lines = body.split(/\r?\n/);

  for (const rawLine of lines) {
    const trimmed = rawLine.trim();
    if (!trimmed) continue;

    // Pure border or divider line
    const inner = stripBoxLineEdges(trimmed)
      .replace(/^『\s*([\s\S]*?)\s*』$/, "$1")
      .replace(/^「\s*([\s\S]*?)\s*」$/, "$1")
      .trim();
    if (!inner || /^[-=_*#~·|\u2500-\u257F\u00A6\uFF5C]+$/.test(inner)) continue;

    // Markdown table row: | Key | Value |
    if (/^\|.*\|$/.test(trimmed)) {
      const cells = trimmed
        .slice(1, -1)
        .split("|")
        .map((c) => c.trim());
      if (cells.length >= 2 && !cells.every((c) => /^:?-+:?$/.test(c))) {
        const headerLike =
          current.fields.length === 0 &&
          /^(项目|属性|字段|名称|项|状态项|key|field|stat)$/i.test(cells[0]);
        if (!headerLike) {
          const parsed = parseStatusField(cells[0], cells.slice(1).join(" · "));
          if (parsed && parsed.value) current.fields.push(parsed);
        }
      }
      continue;
    }

    // Sub-section header (e.g. `✦ 旅 伴   艾 莉 ✦`, `【基础状态】`, or centered spaced title without colon)
    const hasColon = /[:：]/.test(inner);
    const looksLikeDecoratedHeader =
      !hasColon &&
      (inner.includes("✦") ||
        inner.includes("◆") ||
        /^【[^】]{1,24}】$/.test(inner) ||
        /^\[[^\]]{1,24}\]$/.test(inner) ||
        /^#{1,4}\s+\S/.test(inner) ||
        // Wide spaced CJK header like `🎭 当 前 态 度 与 目 标`
        (/(?:[\u4e00-\u9fff]\s+){3,}[\u4e00-\u9fff]/.test(inner) && inner.length <= 64));

    if (looksLikeDecoratedHeader) {
      const title = normalizeSpacedSectionTitle(inner.replace(/^#{1,4}\s+/, "").replace(/^[【\[]|[】\]]$/g, ""));
      if (title) {
        if (current.fields.length === 0) {
          current.title = title;
        } else {
          pushCurrentAndStart(title);
        }
        continue;
      }
    }

    // Pipe-separated fields on a single row: "HP: 80/100 | MP: 40/100"
    const segments = inner.includes("|") && !inner.startsWith("|") ? inner.split("|") : [inner];
    let matchedKvOnLine = false;
    for (const seg of segments) {
      const part = seg.trim();
      if (!part) continue;
      const kv = part.match(/^([^:：]{1,34}?)\s*[:：]\s*(.*)$/);
      if (kv) {
        const keyCandidate = kv[1].trim();
        if (keyCandidate && !/https?$/i.test(keyCandidate)) {
          const parsed = parseStatusField(keyCandidate, kv[2]);
          if (parsed) {
            current.fields.push(parsed);
            matchedKvOnLine = true;
          }
        }
      }
    }

    // Multi-line continuation for long descriptive status fields
    if (!matchedKvOnLine && current.fields.length > 0) {
      const prev = current.fields[current.fields.length - 1];
      const cleanedCont = inner
        .replace(BOX_EDGE_STRIP_RE, "")
        .replace(/[*_`~]/g, "")
        .replace(/<[^>]+>/g, "")
        .trim();
      if (cleanedCont && !/^[-=_*#~·|\u2500-\u257F\u00A6\uFF5C]+$/.test(cleanedCont)) {
        prev.value = prev.value ? `${prev.value}\n${cleanedCont}` : cleanedCont;
        prev.kind = "text";
        prev.percent = undefined;
      }
    }
  }

  const finalFields = finalizeSectionFields(current.fields);
  if (finalFields.length > 0) {
    sections.push({ title: current.title, fields: finalFields });
  }
  return sections;
}

function decodeBasicHtmlEntities(text: string, decodeNbsp = true): string {
  const base = decodeNbsp ? text.replace(/&nbsp;/gi, " ") : text;
  return base
    .replace(/&lt;/gi, "<")
    .replace(/&gt;/gi, ">")
    .replace(/&quot;/gi, '"')
    .replace(/&#0*39;|&apos;/gi, "'")
    .replace(/&amp;/gi, "&");
}

function isInsideInlineBackticks(text: string, start: number, end: number): boolean {
  if (start > 0 && text[start - 1] === "`") return true;
  const lineStart = text.lastIndexOf("\n", Math.max(0, start - 1)) + 1;
  const rawLineEnd = text.indexOf("\n", end);
  const lineEnd = rawLineEnd === -1 ? text.length : rawLineEnd;
  let ticksBefore = 0;
  for (let i = lineStart; i < start; i++) {
    if (text[i] === "`") ticksBefore += 1;
  }
  return ticksBefore % 2 === 1 && text.slice(end, lineEnd).includes("`");
}

const LEADING_ESCAPED_OR_RAW_THINK_COMMENT_RE =
  /^(?:\s*(?:&lt;|<)!--\s*(?:&lt;|<)\/(?:think|cot)(?:&gt;|>)\s*--(?:&gt;|>))+/i;

const PLACEHOLDER_ONLY_BODY_RE = /^[.…·\-_\s]+$/;
const DRAFT_PREFIX_RE = /(?:草稿|初稿|试写|\bdraft)\s*[:：]?/i;

function stripLeadingThinkComment(input: string): string {
  return input.replace(LEADING_ESCAPED_OR_RAW_THINK_COMMENT_RE, "");
}

function mergeDedupedThinking(a?: string | null, b?: string | null): string | undefined {
  const at = a?.trim() ?? "";
  const bt = b?.trim() ?? "";
  if (!at) return bt || undefined;
  if (!bt) return at;
  const an = at.replace(/\r\n?/g, "\n");
  const bn = bt.replace(/\r\n?/g, "\n");
  if (an === bn || an.includes(bn)) return at;
  if (bn.includes(an)) return bt;
  return `${at}\n\n${bt}`;
}

/**
 * Mirrors backend `recover_escaped_body_from_thinking_wrapper`: when a model stuffs the entire
 * chapter (HTML-escaped `&lt;...&gt;` from SPreset `toolCallFormatter` OR unescaped raw markup)
 * inside a thinking wrapper with no visible prose outside, recover the real turn body even
 * during live streaming without leaking drafts or placeholder templates.
 */
function recoverEscapedBodyFromThinkingWrapper(
  rawText: string,
  isStreaming = false,
): string {
  if (!rawText || !rawText.includes("<")) {
    return rawText;
  }
  const closedRe =
    /<(think_nya~?|report_nya~?|recorder_thinking|antml:thinking|seed:think|thinking|thought|think|reasoning|scratchpad|cot)(?:\s[^>]*)?>([\s\S]*?)<\/\1\s*>(?:\s*<!--\s*<\/(?:think|cot)>\s*-->)?/gi;
  const openRe =
    /<(think_nya~?|report_nya~?|recorder_thinking|antml:thinking|seed:think|thinking|thought|think|reasoning|scratchpad|cot)(?:\s[^>]*)?>([\s\S]*)$/i;

  const blocks: string[] = [];
  let remainder = rawText.replace(closedRe, (_m, _tag: string, inner: string) => {
    blocks.push(inner);
    return "";
  });
  remainder = remainder.replace(openRe, (_m, _tag: string, inner: string) => {
    blocks.push(inner);
    return "";
  });
  if (blocks.length === 0) return rawText;

  const outerVisible = remainder.replace(/<!--[\s\S]*?-->/g, "").trim();
  if (outerVisible.length > 0) return rawText;

  const innerEndDelimRe =
    /(?:&lt;(?:\/(?:think_nya~?|report_nya~?|recorder_thinking|antml:thinking|seed:think|thinking|thought|think|reasoning|scratchpad|cot)|[｜|]end[▁_]of[▁_](?:thinking|thought)[｜|])&gt;|<(?:\/(?:think_nya~?|report_nya~?|recorder_thinking|antml:thinking|seed:think|thinking|thought|think|reasoning|scratchpad|cot)|[｜|]end[▁_]of[▁_](?:thinking|thought)[｜|])>)/gi;
  const bodyOpenRe =
    /(?:^|\n)[ \t]*(?:&lt;(game_content|game|story_body)\b[^&\n]*&gt;|<(game_content|game|story_body)\b[^>\n]*>)/gim;
  const escapedTagHintRe =
    /&lt;\/?(?:game_content|game|story_body|options|option|summary|comment|UpdateVariable|StatusPlaceHolderImpl)\b/i;

  const preservedThinking: string[] = [];
  let recoveredBody: { raw: string; wasEscaped: boolean } | null = null;

  for (const inner of blocks) {
    if (recoveredBody !== null) {
      if (inner.trim()) preservedThinking.push(inner.trim());
      continue;
    }

    // Priority 1: LAST non-backticked explicit reasoning end delimiter with non-empty tail
    // (after stripping any immediately following `<!--</think>-->` escaped or raw).
    let split: { thinking: string; body: string; wasEscaped: boolean } | null = null;
    innerEndDelimRe.lastIndex = 0;
    let m: RegExpExecArray | null;
    while ((m = innerEndDelimRe.exec(inner)) !== null) {
      const mStart = m.index;
      const mEnd = mStart + m[0].length;
      if (isInsideInlineBackticks(inner, mStart, mEnd)) continue;
      const tailRaw = stripLeadingThinkComment(inner.slice(mEnd));
      if (tailRaw.trim()) {
        split = {
          thinking: inner.slice(0, mStart),
          body: tailRaw,
          wasEscaped: m[0].toLowerCase().startsWith("&lt;"),
        };
      }
    }

    // Priority 2 (only if Priority 1 has no match): scan ALL line-start
    // `<game>` / `<game_content>` / `<story_body>` openings, skip placeholder templates
    // and draft blocks when a later valid block exists, and pick the LAST valid candidate.
    if (!split) {
      interface BodyCandidate {
        cut: number;
        wasEscaped: boolean;
        isDraft: boolean;
        precededByDraft: boolean;
      }
      const candidates: BodyCandidate[] = [];
      bodyOpenRe.lastIndex = 0;
      while ((m = bodyOpenRe.exec(inner)) !== null) {
        const wasEscaped = Boolean(m[1]);
        const tagName = (m[1] ?? m[2] ?? "").toLowerCase();
        if (!tagName) continue;
        const marker = wasEscaped ? "&lt;" : "<";
        const tagOffset = m[0].toLowerCase().indexOf(marker);
        if (tagOffset < 0) continue;
        const cut = m.index + tagOffset;
        const openEnd = m.index + m[0].length;
        if (isInsideInlineBackticks(inner, cut, openEnd)) continue;

        const afterOpen = inner.slice(openEnd);
        const closeNeedle = wasEscaped ? `&lt;/${tagName}&gt;` : `</${tagName}>`;
        const closeRel = afterOpen.toLowerCase().indexOf(closeNeedle);
        const hasClose = closeRel !== -1;
        if (!hasClose && afterOpen.trim().length < 40) continue;

        const innerBody = hasClose ? afterOpen.slice(0, closeRel) : afterOpen;
        const trimmedBody = innerBody.trim();
        const nonWsCount = trimmedBody.replace(/\s+/g, "").length;
        if (nonWsCount <= 8 || PLACEHOLDER_ONLY_BODY_RE.test(trimmedBody)) continue;

        const prefix40 = inner.slice(Math.max(0, cut - 40), cut);
        const precededByDraft = DRAFT_PREFIX_RE.test(prefix40);
        const hasDraftNotes =
          innerBody.includes("（场景：") ||
          innerBody.includes("(场景:") ||
          innerBody.includes("（描写") ||
          innerBody.includes("（结尾停在这里）") ||
          innerBody.includes("(结尾停在这里)");

        candidates.push({
          cut,
          wasEscaped,
          isDraft: precededByDraft || hasDraftNotes,
          precededByDraft,
        });
      }

      let chosen: BodyCandidate | undefined;
      for (let i = candidates.length - 1; i >= 0; i--) {
        if (!candidates[i].isDraft) {
          chosen = candidates[i];
          break;
        }
      }
      if (!chosen && candidates.length > 0) {
        const last = candidates[candidates.length - 1];
        if (!(isStreaming && last.precededByDraft)) {
          chosen = last;
        }
      }
      if (chosen) {
        split = {
          thinking: inner.slice(0, chosen.cut),
          body: inner.slice(chosen.cut),
          wasEscaped: chosen.wasEscaped,
        };
      }
    }

    if (split) {
      if (split.thinking.trim()) preservedThinking.push(split.thinking.trim());
      recoveredBody = { raw: split.body, wasEscaped: split.wasEscaped };
    } else if (inner.trim()) {
      preservedThinking.push(inner.trim());
    }
  }

  if (recoveredBody === null) return rawText;
  const shouldUnescape =
    recoveredBody.wasEscaped ||
    (!recoveredBody.raw.includes("<game") && escapedTagHintRe.test(recoveredBody.raw));
  let body = shouldUnescape ? decodeBasicHtmlEntities(recoveredBody.raw, false) : recoveredBody.raw;
  body = body.replace(/<!--\s*<\/(?:think|cot)>\s*-->/gi, "");
  if (shouldUnescape) {
    body = body.replace(/<!--[\s\S]*?-->/g, "");
  }
  body = body
    .replace(/<(?:game_content|story_body)\b[^>]*>/gi, "<game>")
    .replace(/<\/(?:game_content|story_body)>/gi, "</game>")
    .trim();
  if (!body) return rawText;

  if (preservedThinking.length === 0) return body;
  return `<think_nya>\n${preservedThinking.join("\n\n")}\n</think_nya>\n${body}`;
}

/**
 * Expands SillyTavern user/character macros (`<user>`, `<char>`, `{{user}}`, `{{char}}`,
 * case-insensitive) without touching HTML tags like `<user-card>` or `<character>`.
 */
export function expandLegacyAngleMacros(
  text: string,
  userName?: string,
  charName?: string,
): string {
  if (!text || (!text.includes("<") && !text.includes("{{"))) return text;
  let out = text;
  const safeUser = (userName ?? "").trim();
  const safeChar = (charName ?? "").trim();
  if (safeUser) {
    out = out.replace(/<user>|\{\{user\}\}/gi, () => safeUser);
  }
  if (safeChar) {
    out = out.replace(/<char>|\{\{char\}\}/gi, () => safeChar);
  }
  return out;
}

const DSML_NARRATIVE_PARAM_NAME_RE =
  /\bname\s*=\s*["']?(?:game_content|game|story_body|story|content|prose|text|response|message|reply|narrative|正文)["']?/i;
const DSML_METADATA_PARAM_NAME_RE =
  /\bname\s*=\s*["']?(?:think(?:ing|_nya~?)?|thought|reasoning|analysis|plan|cot|summary(?:_nya~?)?|recap|report(?:_nya~?)?|after(?:_nya~?)?|chat_nya~?|comment(?:_nya~?)?|ooc|author_note|meta(?:data)?|status|stat(?:_?data)?|variables?|update_?variable|json_?patch|memory|options?|sparks?|choices?|mood|emotion|camera|scene|lighting|bgm)["']?/i;

/**
 * Strips leaked LLM protocol/tool-call/control tokens:
 * - DeepSeek DSML markup (`<｜DSML｜...>`): strips pure metadata/JSON `<｜DSML｜parameter>`
 *   blocks while preserving actual narrative prose wrapped in `<｜DSML｜invoke name="game_content">`.
 * - Qwen / Hermes / OpenAI XML tool calls (`<tool_call>`, `<function_calls>`, etc.).
 * - Anthropic / Claude XML internal tags (`<antml:...>`).
 * - ChatML / Llama / DeepSeek / Gemma special stop/control tokens (`<|im_end|>`, `<|eot_id|>`, etc.).
 * - Unclosed trailing streaming protocol prefixes so raw tags never flash mid-stream.
 */
export function stripLeakedProtocolTokens(text: string): string {
  if (!text) return text;
  let out = text;

  // 1. DeepSeek DSML parameter blocks: drop pure metadata/JSON parameters, keep narrative prose.
  if (/DSML/i.test(out)) {
    out = out.replace(
      /<[｜|]\s*DSML\s*[｜|]\s*parameter\b([^>\r\n]*)>([\s\S]*?)<\/[｜|]\s*DSML\s*[｜|]\s*parameter\s*>/gi,
      (_full, attrs: string, body: string) => {
        const trimmed = (body ?? "").trim();
        if (!trimmed) return "";
        if (DSML_NARRATIVE_PARAM_NAME_RE.test(attrs)) return body;
        if (DSML_METADATA_PARAM_NAME_RE.test(attrs)) return "";
        const looksLikeJsonOrScalar =
          /^[\[{][\s\S]*[\]}]$/.test(trimmed) ||
          /^(?:true|false|null|-?\d+(?:\.\d+)?)$/i.test(trimmed);
        if (looksLikeJsonOrScalar) return "";
        return body;
      },
    );
    // Strip all remaining DSML wrapper open/close tags (`<｜DSML｜calls>`, `<｜DSML｜invoke ...>`, etc.)
    out = out
      .replace(/<\/?[｜|]\s*DSML\s*[｜|][^>\r\n]*>/gi, "")
      .replace(/<[｜|]\s*DSML\b[^>\r\n]*$/i, "");
  }

  if (out.includes("<")) {
    out = out
      .replace(
        /<(summary_nya~?|after_nya~?|chat_nya~?|comment_nya~?|recap)\b[^>]*>[\s\S]*?<\/\1\s*>/gi,
        "",
      );
  }

  // 2. Qwen / Hermes / OpenAI XML tool call blocks (closed & unclosed trailing).
  if (out.includes("<")) {
    out = out
      .replace(
        /<(tool_call|tool_response|function_call|function_calls|function_results)\b[^>]*>[\s\S]*?<\/\1\s*>/gi,
        "",
      )
      .replace(
        /<(?:tool_call|tool_response|function_call|function_calls|function_results)\b[^>]*>[\s\S]*$/i,
        "",
      )
      // 3. Anthropic / Claude `<antml:...>` blocks & stray tags.
      .replace(
        /<(antml:[A-Za-z0-9_-]+)\b[^>]*>[\s\S]*?<\/\1\s*>/gi,
        "",
      )
      .replace(/<\/?antml:[A-Za-z0-9_-]+\b[^>]*>/gi, "")
      .replace(/<antml:[A-Za-z0-9_-]*[^>\r\n]*$/i, "");
  }

  // 4. Special LLM stop / chat template control tokens & stray reasoning delimiters.
  if (
    out.includes("<|") ||
    out.includes("<｜") ||
    out.includes("</s>") ||
    out.includes("_of_turn>") ||
    out.includes("[INST]") ||
    out.includes("[/INST]")
  ) {
    out = out
      .replace(/<\|start_header_id\|>[\s\S]*?<\|end_header_id\|>/gi, "")
      .replace(
        /<\|(?:im_start|im_end|endoftext|eot_id|end_of_text|begin_of_text|begin_of_box|end_of_box|begin_of_thought|end_of_thought|begin_of_thinking|end_of_thinking|reserved_special_token_\d+|channel|message|end)\|>/gi,
        "",
      )
      .replace(
        /<｜(?:begin|end)▁of▁(?:sentence|thinking)｜>|<｜(?:User|Assistant)｜>/gi,
        "",
      )
      .replace(/<(?:start|end)_of_turn>|<\/s>|\[\/?INST\]/gi, "");
  }

  // 5. Partial unclosed protocol prefix at the very tail of a streaming buffer.
  out = out.replace(
    /<(?:[｜|]\s*DSML|[｜|](?:begin|end)|tool_ca|tool_re|function_ca|function_re|antml:|\|im_|\|eot_|\|end_of_|\|begin_of_|UpdateVar|GlobalUpdate|JSONPatch|MemoryTableUpdate)[^>\r\n]*$/i,
    "",
  );

  return out;
}

/**
 * Strips inline `[cg:...]` script gallery markers so TTS speech & plain-text previews
 * never read raw gallery commands aloud.
 */
export function stripScriptCgTags(text: string): string {
  if (!text || !text.includes("[")) return text;
  return text.replace(/\[cg:[^\]\r\n]+\]/gi, "");
}

/**
 * Strips raw MVU/GVU variable-update protocol blocks (`<UpdateVariable>`,
 * `<GlobalUpdateVariable_nsfw_body>`, `<*UpdateVariable*>`, `<*update_variable*>`,
 * `<*JSONPatch*>`, `<MemoryTableUpdate>`, self-closing StatusPlaceHolderImpl markers,
 * and unclosed trailing variants during streaming) plus `<cot>` / `<*_cot>` and leaked
 * LLM protocol tokens so raw variable JSON / tool-call noise never leaks into prose.
 */
export function stripRawVariableUpdateBlocks(text: string): string {
  if (!text) return text;
  let out = stripLeakedProtocolTokens(text);
  if (!out.includes("<")) return out;
  out = out
    .replace(
      /<([A-Za-z0-9_-]*Update_?Variable[A-Za-z0-9_-]*)\b[^>]*>[\s\S]*?<\/\1\s*>/gi,
      "",
    )
    .replace(/<[A-Za-z0-9_-]*Update_?Variable[A-Za-z0-9_-]*\b[^>]*>[\s\S]*$/i, "")
    .replace(
      /<([A-Za-z0-9_-]*JSONPatch[A-Za-z0-9_-]*)\b[^>]*>[\s\S]*?<\/\1\s*>/gi,
      "",
    )
    .replace(/<[A-Za-z0-9_-]*JSONPatch[A-Za-z0-9_-]*\b[^>]*>[\s\S]*$/i, "")
    .replace(
      /<(MemoryTableUpdate)\b[^>]*>[\s\S]*?<\/\1\s*>/gi,
      "",
    )
    .replace(/<MemoryTableUpdate\b[^>]*>[\s\S]*$/i, "")
    .replace(
      /<(tableEdit)\b[^>]*>[\s\S]*?<\/\1\s*>/gi,
      "",
    )
    .replace(/<tableEdit\b[^>]*>[\s\S]*$/i, "")
    .replace(/<[A-Za-z0-9_-]*StatusPlaceHolderImpl[A-Za-z0-9_-]*\s*\/?>/gi, "")
    .replace(/<CreateCardPlaceHolder\s*\/?>/gi, "")
    .replace(/<(cot|[A-Za-z0-9_-]+_cot)\b[^>]*>[\s\S]*?<\/\1\s*>/gi, "")
    .replace(/<(?:cot|[A-Za-z0-9_-]+_cot)\b[^>]*>[\s\S]*$/i, "");
  return out;
}

const THINK_TAG_PATTERN =
  "think_nya~?|report_nya~?|recorder_thinking|antml:thinking|seed:think|thinking|thought|think|reasoning|scratchpad|cot|[a-zA-Z0-9_-]+_cot";

/**
 * Extracts `<think>`, `<thinking>`, `<thought>`, `<reasoning>`, `<scratchpad>`,
 * `<antml:thinking>`, `<seed:think>`, `<think_nya~?>`, `<report_nya~?>`, `<cot>`,
 * and `<*_cot>` blocks (including unclosed trailing blocks mid-stream AND orphan
 * leading `...reasoning...</think>` when the opening tag was stripped by prefill).
 */
export function extractTheaterThinkingBlocks(
  rawText: string,
  options?: { isStreaming?: boolean },
): {
  prose: string;
  thinkingText?: string;
} {
  if (!rawText) return { prose: "" };
  const chunks: string[] = [];
  let prose = recoverEscapedBodyFromThinkingWrapper(rawText, Boolean(options?.isStreaming));

  const pairedNativeRes = [
    /<｜begin▁of▁thinking｜>([\s\S]*?)<｜end▁of▁thinking｜>(?:\s*<!--\s*<\/(?:think|cot)>\s*-->)?/gi,
    /<\|begin_of_thought\|>([\s\S]*?)<\|end_of_thought\|>(?:\s*<!--\s*<\/(?:think|cot)>\s*-->)?/gi,
    /<\|begin_of_thinking\|>([\s\S]*?)<\|end_of_thinking\|>(?:\s*<!--\s*<\/(?:think|cot)>\s*-->)?/gi,
  ];
  const closedRe = new RegExp(
    `<(${THINK_TAG_PATTERN})(?:\\s[^>]*)?>([\\s\\S]*?)<\\/\\1\\s*>(?:\\s*<!--\\s*<\\/(?:think|cot)>\\s*-->)?`,
    "gi",
  );
  const openNativeRe =
    /<(?:｜begin▁of▁thinking｜|\|begin_of_thought\||\|begin_of_thinking\|)>([\s\S]*)$/i;
  const openRe = new RegExp(
    `<(${THINK_TAG_PATTERN})(?:\\s[^>]*)?>([\\s\\S]*)$`,
    "i",
  );

  // 1a. Paired native reasoning delimiters (`<｜begin▁of▁thinking｜>...<｜end▁of▁thinking｜>`, etc.)
  for (const re of pairedNativeRes) {
    prose = prose.replace(re, (_m, inner: string) => {
      const body = inner.trim();
      if (body) chunks.push(body);
      return "";
    });
  }

  // 1b. Closed thinking blocks (standard + preset CoT variants)
  prose = prose.replace(closedRe, (_m, _tag: string, inner: string) => {
    const body = inner.trim();
    if (body) chunks.push(body);
    return "";
  });

  // 2. Guarded orphan-leading split on the LAST valid reasoning end delimiter
  //    (when opening tag was consumed by assistant prefill or stripped upstream).
  const orphanDelimRe =
    /(?:<\/(think_nya~?|report_nya~?|recorder_thinking|antml:thinking|seed:think|thinking|thought|think|reasoning|scratchpad|cot)\s*>|<[｜|]end[▁_]of[▁_](?:thinking|thought)[｜|]>)(?:\s*<!--\s*<\/(?:think|cot)>\s*-->)?/gi;
  let lastValidOrphan: { start: number; end: number } | null = null;
  let om: RegExpExecArray | null;
  while ((om = orphanDelimRe.exec(prose)) !== null) {
    const mStart = om.index;
    const mEnd = mStart + om[0].length;
    if (isInsideInlineBackticks(prose, mStart, mEnd)) continue;
    const beforeClose = prose.slice(0, mStart);
    const afterClose = prose.slice(mEnd);
    const visibleAfterClose = stripLeakedProtocolTokens(afterClose)
      .replace(/<!--[\s\S]*?-->/g, "")
      .trim();
    if (!visibleAfterClose) continue;
    const looksLikeHtmlUi = /<(?:!doctype|html|style|script|div|table)\b/i.test(beforeClose);
    if (looksLikeHtmlUi) continue;
    const tagName = om[1];
    let hasOpeningInBefore = false;
    if (tagName) {
      const baseTag = tagName.replace(/~$/, "").replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
      hasOpeningInBefore = new RegExp(`<${baseTag}~?(?:\\s|>)`, "i").test(beforeClose);
    } else {
      hasOpeningInBefore =
        /<(?:｜begin▁of▁thinking｜|\|begin_of_thought\||\|begin_of_thinking\|)>/i.test(
          beforeClose,
        );
    }
    if (!hasOpeningInBefore) {
      lastValidOrphan = { start: mStart, end: mEnd };
    }
  }
  if (lastValidOrphan) {
    const leadThinking = prose.slice(0, lastValidOrphan.start).trim();
    if (leadThinking) chunks.push(leadThinking);
    prose = prose.slice(lastValidOrphan.end);
  }

  // 3. Unclosed trailing native reasoning or XML thinking block (streaming or truncated)
  prose = prose.replace(openNativeRe, (_m, inner: string) => {
    const body = inner.trim();
    if (body) chunks.push(body);
    return "";
  });
  prose = prose.replace(openRe, (_m, _tag: string, inner: string) => {
    const body = inner.trim();
    if (body) chunks.push(body);
    return "";
  });

  prose = stripLeakedProtocolTokens(prose).replace(/^(?:[ \t]*\r?\n)+/, "");

  return {
    prose,
    thinkingText: chunks.length > 0 ? chunks.join("\n\n") : undefined,
  };
}

/**
 * Clean plain-text / speech projection for TS helpers: strips thinking, MVU/protocol tokens,
 * `[cg:...]` gallery tags, Markdown images/emphasis, HTML blocks, and decodes entities.
 */
export function cleanTheaterTextForSpeech(raw: string): string {
  if (!raw) return "";
  const { prose } = extractTheaterThinkingBlocks(raw);
  let text = stripScriptCgTags(stripRawVariableUpdateBlocks(prose));
  text = text
    .replace(/<!--[\s\S]*?-->/g, " ")
    .replace(/<(style|script|details)\b[^>]*>[\s\S]*?<\/\1>/gi, " ")
    .replace(/<br\s*\/?>/gi, "\n")
    .replace(/<\/?(?:p|div|li|blockquote|h[1-6]|tr)\b[^>]*>/gi, "\n")
    .replace(/<[^>]+>/g, "")
    .replace(/!\[[^\]]*\]\([^)]+\)/g, " ")
    .replace(/\[([^\]]+)\]\([^)]+\)/g, "$1")
    .replace(/```[\s\S]*?```/g, " ")
    .replace(/^\s{0,3}(?:#{1,6}|>+)\s+/gm, "")
    .replace(/(\*\*\*|\*\*|__|~~|`)/g, "");
  text = decodeBasicHtmlEntities(text);
  return text
    .replace(/\r\n?/g, "\n")
    .replace(/[ \t]+/g, " ")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
}

export const NATIVE_SPARKS_BLOCK_RE =
  /<(sparks|options|option_list|options_list|action_options|action_list|choices|choice_list|suggestions|ta_choices|tw_choices)\b[^>]*>([\s\S]*?)<\/\1\s*>/i;
const NATIVE_SPARKS_STRIP_RE =
  /<(sparks|options|option_list|options_list|action_options|action_list|choices|choice_list|suggestions|ta_choices|tw_choices)\b[^>]*>[\s\S]*?<\/\1\s*>/gi;

/**
 * Extracts structured continuation sparks/options emitted natively by presets & cards
 * (`<sparks>`, `<Option_List>`, `<options><option>...</option></options>`, `<choices>`,
 * `<action_options>`, `<suggestions>`, `<ta_choices>`, `<tw_choices>`, `<small> 1️⃣...`).
 * Uses header-aware numbered/bulleted list parsing so intro headings like
 * `{{user}}的晨间行动参考` are never mistaken for Choice #1.
 */
export function extractTheaterNativeSparks(rawText: string): string[] {
  if (!rawText || !rawText.includes("<")) return [];
  // Strip paired & unclosed thinking/CoT blocks (`<think>`, `<think_nya>`, `<thought>`,
  // `<reasoning>`, `<cot>`, etc.) BEFORE matching sparks blocks so CoT examples are never harvested.
  const { prose: strippedText } = extractTheaterThinkingBlocks(rawText);
  if (!strippedText || !strippedText.includes("<")) return [];
  const blockMatch = strippedText.match(NATIVE_SPARKS_BLOCK_RE);
  if (blockMatch) {
    const inner = (blockMatch[2] ?? "").trim();
    if (inner) {
      if (inner.startsWith("[")) {
        try {
          const arr = JSON.parse(inner);
          if (Array.isArray(arr)) {
            return arr
              .map((item) => String(item ?? "").trim())
              .filter(Boolean)
              .slice(0, 4);
          }
        } catch {
          // fall through to tag/line parsing
        }
      }

      const tagged: string[] = [];
      const itemRe =
        /<(option|choice|item|ta_plot|ta_bond|ta_fun|ta_explore|tw_plot|tw_bond|tw_fun|tw_explore)\b[^>]*>([\s\S]*?)<\/\1>/gi;
      let m: RegExpExecArray | null;
      while ((m = itemRe.exec(inner)) !== null) {
        const cleaned = htmlFragmentToCleanText(m[2] ?? "", false);
        if (cleaned) tagged.push(cleaned);
        if (tagged.length >= 4) break;
      }
      if (tagged.length > 0) return tagged;

      const rawLines = inner
        .split(/\r?\n/)
        .map((line) => htmlFragmentToCleanText(line, false).trim())
        .filter(Boolean);

      // Header-aware list detection: if >=2 lines carry explicit list prefixes (`1.`, `2、`, `- `, `•`),
      // extract ONLY the list items so leading title headers (`xxx的行动参考`) are never Choice #1.
      const listPrefixRe = /^(?:\d{1,2}\s*[.、)）:：]|[-*•▪▸►])\s*/;
      const listItems = rawLines
        .filter((line) => listPrefixRe.test(line))
        .map((line) => line.replace(listPrefixRe, "").trim())
        .filter(Boolean);
      if (listItems.length >= 2) {
        return listItems.slice(0, 4);
      }

      return inner
        .split(/\r?\n|\||｜/)
        .map((line) =>
          htmlFragmentToCleanText(line, false)
            .replace(/^[-*•\d]+[.、)）\s]+/, "")
            .trim(),
        )
        .filter(Boolean)
        .slice(0, 4);
    }
  }

  // Fallback for Ny-Gemini `<small> 1️⃣ ... 2️⃣ ... 3️⃣ ... 4️⃣ ... tips: ...</small>` choice blocks.
  const smallMatch = strippedText.match(
    /<small\b[^>]*>([\s\S]*?1\uFE0F?\u20E3[\s\S]*?2\uFE0F?\u20E3[\s\S]*?)<\/small>/i,
  );
  if (smallMatch) {
    const bodyWithoutTips = (smallMatch[1] ?? "").replace(
      /(?:^|[\r\n]|<br\s*\/?>|\s+)tips\s*[:：][\s\S]*$/i,
      "",
    );
    const parts = bodyWithoutTips
      .split(/[1-4]\uFE0F?\u20E3/)
      .slice(1)
      .map((s) => htmlFragmentToCleanText(s, false).trim())
      .filter(Boolean)
      .slice(0, 4);
    if (parts.length > 0) return parts;
  }

  return [];
}

function extractUnfencedBoxStatusBlocks(
  text: string,
  outBlocks: TheaterStatusBlock[],
): string {
  if (!BOX_DRAWING_RE.test(text)) return text;
  const lines = text.split(/\r?\n/);
  const keep = new Array<boolean>(lines.length).fill(true);
  let i = 0;
  while (i < lines.length) {
    const t = lines[i].trim();
    const boxMatches = t.match(BOX_DRAWING_GLOBAL_RE);
    const isTopBorder = /^[┌╭╔]/.test(t) && (boxMatches?.length ?? 0) >= 4;
    if (!isTopBorder) {
      i += 1;
      continue;
    }
    let end = i;
    let j = i + 1;
    while (j < lines.length) {
      const lt = lines[j].trim();
      const hasBox = BOX_DRAWING_RE.test(lt);
      const nextHasBox = j + 1 < lines.length && BOX_DRAWING_RE.test(lines[j + 1].trim());
      if (hasBox || (!lt && nextHasBox) || ((/[:：✦◆]/.test(lt)) && nextHasBox)) {
        end = j;
        j += 1;
      } else {
        break;
      }
    }
    if (end > i + 1) {
      const slice = lines.slice(i, end + 1).join("\n");
      if (looksLikeStatusPanelBody(slice)) {
        const parsed = parseStatusSections(slice, "状态档案");
        if (parsed.length > 0) {
          outBlocks.push(...parsed);
          for (let k = i; k <= end; k++) keep[k] = false;
          i = end + 1;
          continue;
        }
      }
    }
    i += 1;
  }
  return lines.filter((_, idx) => keep[idx]).join("\n");
}

const STANDARD_INLINE_HTML_TAGS = new Set([
  "a",
  "b",
  "br",
  "code",
  "del",
  "div",
  "em",
  "font",
  "hr",
  "i",
  "img",
  "li",
  "mark",
  "ol",
  "p",
  "pre",
  "q",
  "rp",
  "rt",
  "ruby",
  "s",
  "small",
  "span",
  "strike",
  "strong",
  "sub",
  "sup",
  "u",
  "ul",
]);

const STANDARD_BLOCK_HTML_TAGS = new Set([
  "article",
  "aside",
  "audio",
  "blockquote",
  "button",
  "canvas",
  "details",
  "dialog",
  "fieldset",
  "figcaption",
  "figure",
  "footer",
  "form",
  "h1",
  "h2",
  "h3",
  "h4",
  "h5",
  "h6",
  "header",
  "iframe",
  "input",
  "label",
  "legend",
  "main",
  "nav",
  "option",
  "script",
  "section",
  "select",
  "style",
  "summary",
  "svg",
  "table",
  "tbody",
  "td",
  "template",
  "textarea",
  "tfoot",
  "th",
  "thead",
  "tr",
  "video",
]);

function stripEmptyCustomWrapperShells(input: string): string {
  let cur = input;
  const emptyCustomShellRe = /<([a-zA-Z][a-zA-Z0-9_-]{1,31})(?:\s[^>]*)?>[ \t\r\n]*<\/\1\s*>/gi;
  for (let pass = 0; pass < 8; pass += 1) {
    let changed = false;
    const next = cur.replace(emptyCustomShellRe, (fullMatch, tagName: string) => {
      const lower = tagName.toLowerCase();
      if (STANDARD_INLINE_HTML_TAGS.has(lower) || STANDARD_BLOCK_HTML_TAGS.has(lower)) {
        return fullMatch;
      }
      changed = true;
      return "";
    });
    cur = next;
    if (!changed) break;
  }
  return cur;
}

function htmlFragmentToCleanText(html: string, preserveNewlines: boolean): string {
  let out = html
    .replace(/<script\b[^>]*>[\s\S]*?<\/script>/gi, "")
    .replace(/<style\b[^>]*>[\s\S]*?<\/style>/gi, "")
    .replace(/<!--[\s\S]*?-->/g, "");
  if (preserveNewlines) {
    out = out
      .replace(/<br\s*\/?>/gi, "\n")
      .replace(/<\/(?:p|div|li|tr|h[1-6]|pre|blockquote)>/gi, "\n");
  } else {
    out = out
      .replace(/<\/span>\s*<span\b[^>]*>/gi, " · ")
      .replace(/<br\s*\/?>/gi, " · ")
      .replace(/<\/(?:p|div|li)>/gi, " · ");
  }
  out = decodeBasicHtmlEntities(
    stripScriptCgTags(
      out.replace(/`[^`\r\n]+`|<[^>]+>/g, (m) => (m.startsWith("`") ? m : "")),
    ),
  );
  if (preserveNewlines) {
    return out
      .replace(/\r\n?/g, "\n")
      .replace(/[ \t]+\n/g, "\n")
      .replace(/\n{3,}/g, "\n\n")
      .trim();
  }
  return out
    .replace(/\s+/g, " ")
    .trim()
    .replace(/(?:\s*·\s*){2,}/g, " · ")
    .replace(/^(?:·\s*)+|(?:\s*·)+$/g, "")
    .trim();
}

const SAFE_PRESET_META_HTML_TAGS = new Set([
  "p",
  "br",
  "b",
  "strong",
  "i",
  "em",
  "u",
  "s",
  "del",
  "ul",
  "ol",
  "li",
  "blockquote",
  "code",
  "pre",
  "hr",
  "span",
  "div",
  "small",
  "sub",
  "sup",
]);

const PRESET_META_DISALLOWED_INNER_TAG_RE = /<(?:script|iframe|table|style|img)\b/i;
const PRESET_META_CLASS_ATTR_RE =
  /(?:^|\s)class\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+))/i;
const PRESET_META_STYLE_ATTR_RE = /(?:^|\s)style\s*=/i;
const PRESET_META_THINKING_STREAM_RE =
  /\bdata-ta-view\s*=\s*(?:"thinking-stream"|'thinking-stream'|thinking-stream(?=[\s/>]|$))/i;

/**
 * Strictly sanitizes lightweight HTML for Preset Meta Rail display: strips active/media/style
 * tags and strips ALL attributes from allowed formatting tags so dark/parchment themes remain
 * uniform and XSS-safe.
 */
export function sanitizePresetMetaLightHtml(rawHtml: string): string {
  if (!rawHtml) return "";
  let out = rawHtml
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(
      /<(script|style|iframe|object|embed|svg|form|textarea|select|button|input)\b[^>]*>[\s\S]*?<\/\1\s*>/gi,
      "",
    )
    .replace(
      /<\/?(?:script|style|iframe|object|embed|svg|form|textarea|select|button|input)\b[^>]*>/gi,
      "",
    )
    .replace(/<option\b[^>]*>([\s\S]*?)<\/option\s*>/gi, "<p>• $1</p>");

  out = out.replace(/<(\/?)([a-zA-Z][a-zA-Z0-9-]*)\b[^>]*(\/?)>/g, (_m, slash: string, rawTag: string, selfClose: string) => {
    const tag = rawTag.toLowerCase();
    if (!SAFE_PRESET_META_HTML_TAGS.has(tag)) return "";
    if (tag === "br" || tag === "hr") {
      return slash ? "" : `<${tag} />`;
    }
    if (slash) return `</${tag}>`;
    return selfClose ? `<${tag} />` : `<${tag}>`;
  });

  return out
    .replace(/\r\n?/g, "\n")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
}

export function isPresetMetaPlaceholderBody(body: string): boolean {
  const trimmed = body.trim();
  return !trimmed || PLACEHOLDER_ONLY_BODY_RE.test(trimmed);
}

export function dedupePresetMetaNotes(
  notes: TheaterPresetMetaNote[],
): TheaterPresetMetaNote[] {
  const out: TheaterPresetMetaNote[] = [];
  const seen = new Set<string>();
  for (const note of notes) {
    const contentNorm = note.content.trim();
    if (!contentNorm || isPresetMetaPlaceholderBody(contentNorm)) continue;
    const key = `${note.kind}::${note.label.trim()}::${contentNorm}`;
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(note);
  }
  return out;
}

function extractClassTokensFromAttrs(attrs: string): string[] {
  const m = PRESET_META_CLASS_ATTR_RE.exec(attrs);
  const raw = (m?.[1] ?? m?.[2] ?? m?.[3] ?? "").trim();
  if (!raw) return [];
  return raw
    .split(/\s+/)
    .map((t) => t.trim().toLowerCase())
    .filter(Boolean);
}

function stripDecorationsFromMetaHeading(raw: string): string {
  return htmlFragmentToCleanText(raw, false)
    .replace(/^[\s✦◆◇★☆•·▪▫◦📋📝💭📖✨🎯—\-|｜:：]+|[\s✦◆◇★☆•·▪▫◦—\-|｜:：]+$/gu, "")
    .replace(/\s+/g, " ")
    .trim();
}

function classifyBarePresetMetaHeading(
  rawSummary: string,
): { label: string; kind: TheaterPresetMetaKind } | null {
  const cleaned = stripDecorationsFromMetaHeading(rawSummary);
  if (!cleaned || cleaned.length > 48) return null;
  if (/^(?:摘要|剧情摘要|本幕摘要|本幕小结|小结)$/i.test(cleaned)) {
    return { label: cleaned, kind: "summary" };
  }
  if (/^(?:previous\s*events|summary|recap|前情提要)$/i.test(cleaned)) {
    return { label: cleaned, kind: "summary" };
  }
  if (/^(?:作者附注|附注|作者的话|author'?s?\s*note|comment)$/i.test(cleaned)) {
    return { label: cleaned, kind: "comment" };
  }
  if (/^(?:背景剧情|背景设定|背景|background)$/i.test(cleaned)) {
    return { label: cleaned, kind: "background" };
  }
  if (/^(?:内心|人物内心|内心独白|心声|inner(?:\s+thoughts?|\s+voice)?)$/i.test(cleaned)) {
    return { label: cleaned, kind: "inner" };
  }
  if (/^(?:当时的选项|历史选项|past\s*options?)$/i.test(cleaned)) {
    return { label: cleaned, kind: "past_options" };
  }
  return null;
}

function classifyExplicitPresetFoldDetails(
  detailsAttrs: string,
  classTokens: string[],
  rawSummary: string,
): { label: string; kind: TheaterPresetMetaKind } | null {
  if (PRESET_META_THINKING_STREAM_RE.test(detailsAttrs)) {
    return null;
  }
  const cleanSummary = stripDecorationsFromMetaHeading(rawSummary);
  if (
    classTokens.includes("hm-past") ||
    /当时的选项|历史选项|past\s*options?/i.test(cleanSummary)
  ) {
    return { label: "当时的选项", kind: "past_options" };
  }
  if (
    /\bdata-ta-view\s*=\s*["']?brief["']?/i.test(detailsAttrs) ||
    /创作简报|tactical\s*brief/i.test(cleanSummary)
  ) {
    return { label: "创作简报", kind: "brief" };
  }
  if (
    /\bdata-ta-view\s*=\s*["']?record["']?/i.test(detailsAttrs) ||
    /简短存档|本轮存档|turn\s*record/i.test(cleanSummary)
  ) {
    return { label: "简短存档", kind: "record" };
  }
  if (
    /\bdata-ta-panel\s*=\s*["']?npc-inner["']?/i.test(detailsAttrs) ||
    /人物内心|inner\s*voice/i.test(cleanSummary)
  ) {
    return { label: "人物内心", kind: "inner" };
  }
  if (
    /\bdata-ta-panel\s*=\s*["']?status["']?/i.test(detailsAttrs) ||
    /系统状态|system\s*status/i.test(cleanSummary)
  ) {
    return { label: "系统状态", kind: "status_note" };
  }
  if (classTokens.includes("ta-scene-note") || /场景判断/i.test(cleanSummary)) {
    return { label: "场景判断", kind: "other" };
  }
  if (
    /\bdata-ta-hub-fallback\b/i.test(detailsAttrs) ||
    /人物关系|relationship/i.test(cleanSummary)
  ) {
    return { label: "人物关系", kind: "other" };
  }
  const bareMatch = classifyBarePresetMetaHeading(cleanSummary);
  if (bareMatch) return bareMatch;

  const trimmedBadge = cleanSummary
    .replace(/^\d+\s*\/\s*TRANS-AM\s*[·•|-]\s*[A-Z0-9\s-]+\s*/i, "")
    .replace(/\s*[·•]\s*点击展开.*$/i, "")
    .trim();
  return {
    label: (trimmedBadge || cleanSummary || "预设附注").slice(0, 24),
    kind: "other",
  };
}

function formatPresetMetaDetailsBody(
  rawBody: string,
  isExplicitStyledPresetFold: boolean,
): { content: string; isHtml?: boolean } | null {
  const hasOptionTags = /<option\b/i.test(rawBody);
  const bodyWithOptions = hasOptionTags
    ? rawBody.replace(/<option\b[^>]*>([\s\S]*?)<\/option\s*>/gi, "\n• $1\n")
    : rawBody;
  const plainText = htmlFragmentToCleanText(bodyWithOptions, true);
  if (!plainText || isPresetMetaPlaceholderBody(plainText)) {
    return null;
  }
  if (
    !isExplicitStyledPresetFold &&
    !hasOptionTags &&
    /<(?:strong|b|em|i|ul|ol|li|blockquote|code)\b/i.test(rawBody)
  ) {
    const sanitized = sanitizePresetMetaLightHtml(rawBody);
    if (sanitized && !isPresetMetaPlaceholderBody(htmlFragmentToCleanText(sanitized, true))) {
      return { content: sanitized, isHtml: true };
    }
  }
  return { content: plainText };
}

/**
 * Classifies a single `<details>...</details>` block for the unified Preset Meta Rail.
 *
 * Critical Guard: Never hijacks card-authored `<details>` components (custom card classes/styles
 * other than `transam-fold`/`hm-past`/`elaina-preset-fold`, or blocks containing `<script>`,
 * `<iframe>`, `<table>`, `<style>`, or `<img>`).
 */
function classifyPresetMetaDetailsBlock(
  detailsHtml: string,
  idPrefix = "preset_meta",
  index = 0,
): { matched: boolean; note: TheaterPresetMetaNote | null } {
  const trimmed = detailsHtml.trim();
  const outerMatch = trimmed.match(
    /^<details((?:\s(?:[^>"']|"[^"]*"|'[^']*')*)?)>([\s\S]*?)<\/details\s*>$/i,
  );
  if (!outerMatch) {
    return { matched: false, note: null };
  }
  const detailsAttrs = outerMatch[1] ?? "";
  const innerHtml = outerMatch[2] ?? "";

  if (PRESET_META_DISALLOWED_INNER_TAG_RE.test(innerHtml)) {
    return { matched: false, note: null };
  }

  const summaryMatch = innerHtml.match(
    /^\s*<summary((?:\s(?:[^>"']|"[^"]*"|'[^']*')*)?)>([\s\S]*?)<\/summary\s*>/i,
  );
  if (!summaryMatch) {
    return { matched: false, note: null };
  }
  const summaryAttrs = summaryMatch[1] ?? "";
  const rawSummary = summaryMatch[2] ?? "";
  const rawBody = innerHtml.slice(summaryMatch[0].length);

  const classTokens = extractClassTokensFromAttrs(detailsAttrs);
  const isExplicitPresetClass = classTokens.some(
    (t) => t === "transam-fold" || t === "hm-past" || t === "elaina-preset-fold",
  );

  if (isExplicitPresetClass) {
    const meta = classifyExplicitPresetFoldDetails(detailsAttrs, classTokens, rawSummary);
    if (!meta) {
      return { matched: false, note: null };
    }
    const formatted = formatPresetMetaDetailsBody(rawBody, true);
    if (!formatted) {
      return { matched: true, note: null };
    }
    return {
      matched: true,
      note: {
        id: `${idPrefix}_${index}`,
        label: meta.label,
        kind: meta.kind,
        content: formatted.content,
        ...(formatted.isHtml ? { isHtml: true } : {}),
      },
    };
  }

  // Case B: Bare / unstyled preset auxiliary `<details>` (no custom style/class on `<details>` or `<summary>`, no nested `<details>`).
  if (
    PRESET_META_STYLE_ATTR_RE.test(detailsAttrs) ||
    classTokens.length > 0 ||
    PRESET_META_STYLE_ATTR_RE.test(summaryAttrs) ||
    extractClassTokensFromAttrs(summaryAttrs).length > 0 ||
    /<details\b/i.test(rawBody)
  ) {
    return { matched: false, note: null };
  }

  const bareMeta = classifyBarePresetMetaHeading(rawSummary);
  if (!bareMeta) {
    return { matched: false, note: null };
  }
  const formatted = formatPresetMetaDetailsBody(rawBody, false);
  if (!formatted) {
    return { matched: true, note: null };
  }
  return {
    matched: true,
    note: {
      id: `${idPrefix}_${index}`,
      label: bareMeta.label,
      kind: bareMeta.kind,
      content: formatted.content,
      ...(formatted.isHtml ? { isHtml: true } : {}),
    },
  };
}

/**
 * Linear O(N) balanced top-level `<details>...</details>` scanner that skips fenced code blocks
 * and inline backticks so code examples or nested `<details>` are never mis-parsed.
 */
function findTopLevelDetailsSpans(
  text: string,
): Array<{ start: number; end: number; full: string }> {
  const spans: Array<{ start: number; end: number; full: string }> = [];
  const len = text.length;
  let i = 0;

  while (i < len) {
    const atLineStart = i === 0 || text[i - 1] === "\n";
    if (atLineStart) {
      let j = i;
      while (j < len && (text[j] === " " || text[j] === "\t")) j += 1;
      if (text.startsWith("```", j)) {
        const fenceLineEnd = text.indexOf("\n", j + 3);
        if (fenceLineEnd === -1) break;
        const closeIdx = text.indexOf("```", fenceLineEnd + 1);
        if (closeIdx === -1) break;
        const closeLineEnd = text.indexOf("\n", closeIdx + 3);
        i = closeLineEnd === -1 ? len : closeLineEnd + 1;
        continue;
      }
    }

    if (text[i] === "`") {
      const nlIdx = text.indexOf("\n", i + 1);
      const closeTick = text.indexOf("`", i + 1);
      if (closeTick !== -1 && (nlIdx === -1 || closeTick < nlIdx)) {
        i = closeTick + 1;
        continue;
      }
    }

    if (text[i] === "<" && /^<details(?=[\s>])/i.test(text.slice(i, i + 12))) {
      const openMatch = text
        .slice(i)
        .match(/^<details(?:\s(?:[^>"']|"[^"]*"|'[^']*')*)?>/i);
      if (openMatch) {
        const start = i;
        let scan = i + openMatch[0].length;
        let depth = 1;
        const tagRe = /<(\/?)details(?:\s(?:[^>"']|"[^"]*"|'[^']*')*)?>/gi;
        tagRe.lastIndex = scan;
        let tm: RegExpExecArray | null;
        let end = -1;
        while ((tm = tagRe.exec(text)) !== null) {
          if (tm[1]) {
            depth -= 1;
            if (depth === 0) {
              end = tm.index + tm[0].length;
              break;
            }
          } else {
            depth += 1;
          }
        }
        if (end !== -1) {
          spans.push({ start, end, full: text.slice(start, end) });
          i = end;
          continue;
        }
      }
    }

    i += 1;
  }

  return spans;
}

/**
 * Extracts matching preset auxiliary `<details>` foldouts from text (skipping fenced code blocks
 * and inline backticks) while leaving card-authored `<details>` untouched.
 */
export function extractPresetMetaDetailsFromText(
  text: string,
  options?: {
    idPrefix?: string;
    startIndex?: number;
    emitMarker?: (note: TheaterPresetMetaNote) => string;
  },
): { text: string; notes: TheaterPresetMetaNote[]; matchedCount: number } {
  if (!text || !/<details\b/i.test(text)) {
    return { text, notes: [], matchedCount: 0 };
  }
  const spans = findTopLevelDetailsSpans(text);
  if (spans.length === 0) {
    return { text, notes: [], matchedCount: 0 };
  }

  const idPrefix = options?.idPrefix ?? "preset_meta_details";
  let nextIdx = options?.startIndex ?? 0;
  const notes: TheaterPresetMetaNote[] = [];
  let matchedCount = 0;
  let rebuilt = "";
  let cursor = 0;

  for (const span of spans) {
    const classified = classifyPresetMetaDetailsBlock(span.full, idPrefix, nextIdx);
    if (!classified.matched) {
      continue;
    }
    matchedCount += 1;
    rebuilt += text.slice(cursor, span.start);
    if (classified.note) {
      nextIdx += 1;
      notes.push(classified.note);
      if (options?.emitMarker) {
        rebuilt += options.emitMarker(classified.note);
      }
    }
    cursor = span.end;
  }

  if (matchedCount === 0) {
    return { text, notes: [], matchedCount: 0 };
  }
  rebuilt += text.slice(cursor);
  return { text: rebuilt, notes, matchedCount };
}

const JSON_SKIP_KEYS = new Set(["version", "schema", "schema_version", "$schema"]);

function formatStructuredJsonValue(val: unknown, depth: number): string {
  if (val === null || val === undefined) return "";
  if (typeof val === "string") return val.trim();
  if (typeof val === "number" || typeof val === "boolean") return String(val);
  if (Array.isArray(val)) {
    const items = val
      .map((item) => formatStructuredJsonValue(item, depth + 1))
      .filter(Boolean);
    return items.join("、");
  }
  if (typeof val === "object" && depth < 3) {
    const obj = val as Record<string, unknown>;
    const pairs = Object.entries(obj)
      .filter(([k, v]) => v !== null && v !== undefined && v !== "" && !JSON_SKIP_KEYS.has(k.toLowerCase()))
      .map(([k, v]) => {
        const formatted = formatStructuredJsonValue(v, depth + 1);
        return formatted ? `${k}：${formatted}` : "";
      })
      .filter(Boolean);
    return pairs.join(" · ");
  }
  return "";
}

function formatStructuredJsonProtocolBlock(
  tagName: string,
  parsed: Record<string, unknown>,
): { summary: string; body: string } | null {
  const lines: string[] = [];
  const metaParts: string[] = [];
  let entityCount = 0;

  for (const [key, val] of Object.entries(parsed)) {
    if (val === null || val === undefined || JSON_SKIP_KEYS.has(key.toLowerCase())) continue;

    if (typeof val === "string" || typeof val === "number" || typeof val === "boolean") {
      const text = String(val).trim();
      if (!text) continue;
      if (/^(?:time|date|datetime|timestamp|时间|日期)$/i.test(key)) {
        metaParts.push(text);
        lines.push(`时间：${text}`);
      } else if (/^(?:location|place|scene|地点|场景)$/i.test(key)) {
        metaParts.push(text);
        lines.push(`地点：${text}`);
      } else {
        lines.push(`${key}：${text}`);
      }
      continue;
    }

    if (Array.isArray(val) && val.length > 0) {
      const objItems = val.filter(
        (item): item is Record<string, unknown> =>
          Boolean(item) && typeof item === "object" && !Array.isArray(item),
      );
      if (objItems.length > 0) {
        entityCount += objItems.length;
        if (lines.length > 0) lines.push("");
        for (const item of objItems) {
          const title = String(
            item.name ?? item.title ?? item.label ?? item.character ?? item.id ?? "条目",
          ).trim();
          lines.push(`◆ ${title}`);
          for (const [ck, cv] of Object.entries(item)) {
            if (
              cv === null ||
              cv === undefined ||
              cv === "" ||
              ck === "name" ||
              ck === "title" ||
              (ck === "id" && title !== String(cv).trim())
            ) {
              continue;
            }
            const formatted = formatStructuredJsonValue(cv, 1);
            if (formatted) {
              lines.push(`  · ${ck}：${formatted}`);
            }
          }
        }
        continue;
      }

      const flat = formatStructuredJsonValue(val, 1);
      if (flat) lines.push(`${key}：${flat}`);
      continue;
    }

    if (typeof val === "object") {
      const nested = formatStructuredJsonValue(val, 1);
      if (nested) lines.push(`${key}：${nested}`);
    }
  }

  const body = lines.join("\n").trim();
  if (!body) return null;

  const isRelTag = /(?:hub|rel|relation|char|npc|bond|favor)/i.test(tagName) || entityCount > 0;
  const baseLabel = isRelTag
    ? entityCount > 0
      ? `人物关系与动态（${entityCount} 项）`
      : "人物关系与动态"
    : `结构化档案（${tagName}）`;
  const summary = metaParts.length > 0 ? `${baseLabel} · ${metaParts.join(" · ")}` : baseLabel;
  return { summary, body };
}

/**
 * Extracts closed custom protocol tags whose body is valid structured JSON (e.g. `<ta_hub>{...}</ta_hub>`)
 * into readable parchment foldouts BEFORE preset fallback regexes overwrite them with "unmounted helper" notices.
 */
function extractClosedJsonProtocolBlocks(
  text: string,
  outFoldBlocks: TheaterInlineFoldBlock[],
): string {
  if (!text.includes("<") || !text.includes("{")) return text;
  return text.replace(
    /(?:^|\n)[ \t]*<([a-zA-Z][a-zA-Z0-9_-]{1,31})>[ \t]*\r?\n?(\{[\s\S]*?\})\s*<\/\1\s*>[ \t]*(?=\r?\n|$)/g,
    (fullMatch, tagName: string, rawJson: string) => {
      const lowerTag = tagName.toLowerCase();
      if (
        STANDARD_INLINE_HTML_TAGS.has(lowerTag) ||
        lowerTag === "updatevariable" ||
        lowerTag === "jsonpatch" ||
        lowerTag === "memorytableupdate"
      ) {
        return fullMatch;
      }
      if (!tagName.includes("_") && !/[a-z][A-Z]/.test(tagName)) {
        return fullMatch;
      }
      try {
        const parsed = JSON.parse(rawJson.trim());
        if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
          return fullMatch;
        }
        const formatted = formatStructuredJsonProtocolBlock(
          tagName,
          parsed as Record<string, unknown>,
        );
        if (!formatted) return fullMatch;
        const idx = outFoldBlocks.length;
        outFoldBlocks.push({
          id: `fold_json_${idx}`,
          summary: formatted.summary,
          body: formatted.body,
        });
        return `\n\n@@ELAINA_FOLD_BLOCK_${idx}@@\n\n`;
      } catch {
        return fullMatch;
      }
    },
  );
}

const STREAM_HOLD_TAG_RE =
  /<(ta_plan|tw_plan|recorder_thinking|options|option_list|options_list|action_options|action_list|choices|choice_list|suggestions|ta_choices|tw_choices|sparks|summary|comment|small|clock|scene_time|mind_log|mind_veil|mind|ta_hub|tw_hub|ta_record|tw_record|ta_status|tw_status|ta_npc_inner|tw_npc_inner|ta_inner|tw_inner|tp|details|disclaimer|appendix)\b[^>]*>/gi;

/**
 * During live Grimoire streaming, quietly holds any trailing unclosed preset protocol,
 * options, summary, comment, clock, or inner-thought tag (plus half-typed `<tag` prefixes)
 * so raw XML/JSON fragments never flash into prose or trigger false truncation alarms.
 */
function stripUnclosedStreamingBlocks(text: string): string {
  if (!text || !text.includes("<")) return text;
  let out = text;

  STREAM_HOLD_TAG_RE.lastIndex = 0;
  let m: RegExpExecArray | null;
  let earliestUnclosedIdx = -1;
  while ((m = STREAM_HOLD_TAG_RE.exec(out)) !== null) {
    const tag = m[1].toLowerCase();
    const afterOpen = m.index + m[0].length;
    const closeRe = new RegExp(`</${tag}\\s*>`, "i");
    if (!closeRe.test(out.slice(afterOpen))) {
      earliestUnclosedIdx = m.index;
      break;
    }
  }
  if (earliestUnclosedIdx !== -1) {
    // Also strip an immediately preceding fenced code opener (` ```lang\n`) if it only wrapped this held tag
    let cutIdx = earliestUnclosedIdx;
    const before = out.slice(0, cutIdx);
    const fenceTail = before.match(/(?:^|\n)[ \t]*```[a-zA-Z]*[ \t]*\r?\n?[ \t]*$/);
    if (fenceTail && fenceTail.index !== undefined) {
      cutIdx = fenceTail.index;
    }
    out = out.slice(0, cutIdx);
  }

  // Quietly hold a partial tag prefix at the very end of the streaming buffer (`<ta_pl`, `<optio`, etc.)
  out = out.replace(/<\/?[a-zA-Z][a-zA-Z0-9_-]{0,31}(?:\s[^>\r\n]*)?$/, "");
  return out;
}

/**
 * Extracts Hemini `<clock>`, `<mind_log>`, `<mind_veil>`, and `<mind>` blocks (both raw tags
 * and pre-transformed `hm-clock` / `hm-log` / `hm-vo` HTML emitted when display regexes ran
 * server-side) into clean Grimoire parchment banners, foldouts, and italicized inner-thought
 * blocks BEFORE CSS-dependent display regexes mangle them.
 */
function extractHeminiPresetBlocks(
  text: string,
  outBannerBlocks: TheaterInlineBannerBlock[],
  outFoldBlocks: TheaterInlineFoldBlock[],
): string {
  if (!text || !text.includes("<")) return text;
  let out = text;

  // 1. Raw `<clock>HH:MM tail | date | place | weather</clock>` -> clean parchment TIME banner
  out = out.replace(
    /(?:```[a-zA-Z]*[ \t]*\r?\n?)?<clock\b[^>]*>([\s\S]*?)<\/clock\s*>(?:\r?\n?[ \t]*```)?/gi,
    (_m, inner: string) => {
      const rawParts = inner
        .split(/[|｜]/)
        .map((p) => htmlFragmentToCleanText(p, false).replace(/(\d{1,2})：(\d{2})/g, "$1:$2").trim())
        .filter(Boolean);
      if (rawParts.length === 0) return "";
      const idx = outBannerBlocks.length;
      outBannerBlocks.push({
        id: `banner_clock_${idx}`,
        label: "TIME",
        text: rawParts.join(" · "),
      });
      return `\n\n@@ELAINA_BANNER_BLOCK_${idx}@@\n\n`;
    },
  );

  // 1b. Pre-transformed `<div class="hm-clock ...">...</div>` (if server-side display regex ran)
  out = out.replace(
    /<div\b[^>]*class=["'][^"']*\bhm-clock\b[^"']*["'][^>]*>[\s\S]*?<span\b[^>]*class=["'][^"']*\bhm-ck-wt\b[^"']*["'][^>]*>([\s\S]*?)<\/span>\s*<\/span>\s*<\/div>\s*<\/div>/gi,
    (fullMatch) => {
      const pick = (cls: string) => {
        const m = fullMatch.match(
          new RegExp(`<span\\b[^>]*class=["'][^"']*\\b${cls}\\b[^"']*["'][^>]*>([\\s\\S]*?)<\\/span>`, "i"),
        );
        return m ? htmlFragmentToCleanText(m[1], false) : "";
      };
      const hh = pick("hm-ck-hh");
      const mm = pick("hm-ck-mm");
      const tx = pick("hm-ck-tx");
      const tail = pick("hm-ck-tail");
      const date = pick("hm-ck-date");
      const place = pick("hm-ck-place");
      const weather = pick("hm-ck-wt");
      const timeCore = hh && mm ? `${hh}:${mm}` : tx || `${hh}${mm}`;
      const timeWithTail = [timeCore, tail].filter(Boolean).join(" ");
      const parts = [timeWithTail, date, place, weather].filter(Boolean);
      if (parts.length === 0) return "";
      const idx = outBannerBlocks.length;
      outBannerBlocks.push({
        id: `banner_clock_${idx}`,
        label: "TIME",
        text: parts.join(" · "),
      });
      return `\n\n@@ELAINA_BANNER_BLOCK_${idx}@@\n\n`;
    },
  );

  // 2. Raw `<mind_log>...</mind_log>` -> clean Grimoire foldout with speaker/mood formatting
  out = out.replace(
    /(?:```[a-zA-Z]*[ \t]*\r?\n?)?<mind_log\b[^>]*>([\s\S]*?)<\/mind_log\s*>(?:\r?\n?[ \t]*```)?/gi,
    (_m, inner: string) => {
      const formattedLines: string[] = [];
      const speakers: string[] = [];
      for (const rawLine of inner.split(/\r?\n/)) {
        const cleaned = htmlFragmentToCleanText(rawLine, false);
        if (!cleaned) continue;
        const rowMatch = cleaned.match(
          /^([^：:（(]{1,16}?)\s*(?:[（(]([^）)：:]{1,14})[）)])?\s*[：:]\s*(.+)$/,
        );
        if (rowMatch) {
          const who = rowMatch[1].trim();
          const note = (rowMatch[2] ?? "").trim();
          const say = rowMatch[3].trim();
          if (who && !speakers.includes(who)) speakers.push(who);
          formattedLines.push(note ? `${who}（${note}）：${say}` : `${who}：${say}`);
        } else {
          formattedLines.push(cleaned);
        }
      }
      if (formattedLines.length === 0) return "";
      const idx = outFoldBlocks.length;
      outFoldBlocks.push({
        id: `fold_mind_log_${idx}`,
        summary: speakers.length > 0 ? `独白 · ${speakers.slice(0, 3).join(" / ")}` : "心声独白",
        body: formattedLines.join("\n"),
        variant: "fold",
      });
      return `\n\n@@ELAINA_FOLD_BLOCK_${idx}@@\n\n`;
    },
  );

  // 2b. Pre-transformed `<div class="hm-log">...</div>`
  out = out.replace(
    /<div\b[^>]*class=["'][^"']*\bhm-log\b[^"']*["'][^>]*>[\s\S]*?<div\b[^>]*class=["'][^"']*\bhm-lg-body\b[^"']*["'][^>]*>([\s\S]*?)<\/div>\s*<\/div>/gi,
    (_m, bodyHtml: string) => {
      const formattedLines: string[] = [];
      const speakers: string[] = [];
      const rowRe =
        /<span\b[^>]*class=["'][^"']*\bhm-lg-row\b[^"']*["'][^>]*>[\s\S]*?<b\b[^>]*class=["'][^"']*\bhm-lg-who\b[^"']*["'][^>]*>([\s\S]*?)<\/b>[\s\S]*?<span\b[^>]*class=["'][^"']*\bhm-lg-say\b[^"']*["'][^>]*>([\s\S]*?)<\/span>\s*<\/span>/gi;
      let rm: RegExpExecArray | null;
      while ((rm = rowRe.exec(bodyHtml)) !== null) {
        const whoRaw = rm[1] ?? "";
        const noteMatch = whoRaw.match(/<small\b[^>]*>([\s\S]*?)<\/small>/i);
        const note = noteMatch ? htmlFragmentToCleanText(noteMatch[1], false) : "";
        const who = htmlFragmentToCleanText(
          whoRaw.replace(/<small\b[^>]*>[\s\S]*?<\/small>/gi, ""),
          false,
        );
        const say = htmlFragmentToCleanText(rm[2] ?? "", false);
        if (who && !speakers.includes(who)) speakers.push(who);
        if (who && say) {
          formattedLines.push(note ? `${who}（${note}）：${say}` : `${who}：${say}`);
        } else if (say) {
          formattedLines.push(say);
        }
      }
      if (formattedLines.length === 0) {
        const fallback = htmlFragmentToCleanText(bodyHtml, true);
        if (!fallback) return "";
        formattedLines.push(fallback);
      }
      const idx = outFoldBlocks.length;
      outFoldBlocks.push({
        id: `fold_mind_log_${idx}`,
        summary: speakers.length > 0 ? `独白 · ${speakers.slice(0, 3).join(" / ")}` : "心声独白",
        body: formattedLines.join("\n"),
        variant: "fold",
      });
      return `\n\n@@ELAINA_FOLD_BLOCK_${idx}@@\n\n`;
    },
  );

  // 3. Raw `<mind_veil>speaker | thought</mind_veil>` -> collapsed Grimoire foldout
  out = out.replace(
    /(?:```[a-zA-Z]*[ \t]*\r?\n?)?<mind_veil\b[^>]*>([\s\S]*?)<\/mind_veil\s*>(?:\r?\n?[ \t]*```)?/gi,
    (_m, inner: string) => {
      const splitMatch = inner.match(/^\s*([^|｜:：<>\r\n]{1,24}?)\s*[|｜:：]\s*([\s\S]+?)\s*$/);
      const who = splitMatch ? htmlFragmentToCleanText(splitMatch[1], false) : "";
      const body = htmlFragmentToCleanText(splitMatch ? splitMatch[2] : inner, true);
      if (!body) return "";
      const idx = outFoldBlocks.length;
      outFoldBlocks.push({
        id: `fold_mind_veil_${idx}`,
        summary: who ? `${who} · 心声遮盖` : "心声遮盖",
        body,
        variant: "fold",
      });
      return `\n\n@@ELAINA_FOLD_BLOCK_${idx}@@\n\n`;
    },
  );

  // 4. Raw `<mind>speaker | thought</mind>` -> subtle italicized inner-thought block (never crimson TIME banner)
  out = out.replace(
    /(?:```[a-zA-Z]*[ \t]*\r?\n?)?<mind\b[^>]*>([\s\S]*?)<\/mind\s*>(?:\r?\n?[ \t]*```)?/gi,
    (_m, inner: string) => {
      const splitMatch = inner.match(/^\s*([^|｜:：<>\r\n]{1,24}?)\s*[|｜:：]\s*([\s\S]+?)\s*$/);
      const who = splitMatch ? htmlFragmentToCleanText(splitMatch[1], false) : "";
      const body = htmlFragmentToCleanText(splitMatch ? splitMatch[2] : inner, true);
      if (!body) return "";
      const idx = outFoldBlocks.length;
      outFoldBlocks.push({
        id: `fold_mind_${idx}`,
        summary: who || "人物心声",
        body,
        variant: "thought",
      });
      return `\n\n@@ELAINA_FOLD_BLOCK_${idx}@@\n\n`;
    },
  );

  // 4b. Pre-transformed `<div class="hm-vo"><span class="hm-vo-who">...</span><span class="hm-vo-say">...</span></div>`
  out = out.replace(
    /<div\b[^>]*class=["'][^"']*\bhm-vo\b[^"']*["'][^>]*>\s*<span\b[^>]*class=["'][^"']*\bhm-vo-who\b[^"']*["'][^>]*>([\s\S]*?)<\/span>\s*<span\b[^>]*class=["'][^"']*\bhm-vo-say\b[^"']*["'][^>]*>([\s\S]*?)<\/span>\s*<\/div>/gi,
    (_m, rawWho: string, rawSay: string) => {
      const who = htmlFragmentToCleanText(rawWho, false);
      const body = htmlFragmentToCleanText(rawSay, true);
      if (!body) return "";
      const idx = outFoldBlocks.length;
      outFoldBlocks.push({
        id: `fold_mind_${idx}`,
        summary: who || "人物心声",
        body,
        variant: "thought",
      });
      return `\n\n@@ELAINA_FOLD_BLOCK_${idx}@@\n\n`;
    },
  );

  return out;
}

/**
 * Normalizes TRANS-AM `<ta_inner>` / `<tw_inner>` and `color:transparent` + `background`
 * concealed-thought spans into canonical `<span data-elaina-spoiler="1">...</span>` markers
 * so Grimoire renders them as click-to-reveal spoilers instead of unmasking hidden thoughts.
 */
function normalizeInlineSpoilerSpans(text: string): string {
  if (!text || !text.includes("<")) return text;
  let out = text;

  // 1. Raw `<ta_inner>...</ta_inner>` / `<tw_inner>...</tw_inner>` (when preset regex did not run)
  out = out.replace(
    /<(?:ta|tw)_inner\b[^>]*>([\s\S]*?)<\/(?:ta|tw)_inner\s*>/gi,
    (_m, inner: string) => {
      const cleaned = htmlFragmentToCleanText(inner, false);
      return cleaned ? `<span data-elaina-spoiler="1">${cleaned}</span>` : "";
    },
  );

  // 2. Concealed `<span>` emitted by TRANS-AM `[R14]` (`data-ta-inline-inner` without direct mode,
  //    or `style` combining `color: transparent` with `background`)
  out = out.replace(
    /<span\b([^>]*)>([\s\S]*?)<\/span>/gi,
    (fullMatch, attrs: string, inner: string) => {
      if (/\bdata-elaina-spoiler\b/i.test(attrs)) return fullMatch;
      if (/\bdata-ta-inline-direct\b/i.test(attrs)) return fullMatch;
      const isTaInner = /\bdata-ta-inline-inner\b/i.test(attrs);
      const hasTransparentText =
        /\bstyle\s*=\s*["'][^"']*(?:^|;|\s)color\s*:\s*transparent\b[^"']*["']/i.test(attrs) &&
        /\bstyle\s*=\s*["'][^"']*background(?:-color)?\s*:/i.test(attrs);
      if (!isTaInner && !hasTransparentText) return fullMatch;
      const cleaned = htmlFragmentToCleanText(inner, false);
      return cleaned ? `<span data-elaina-spoiler="1">${cleaned}</span>` : "";
    },
  );

  return out;
}

/**
 * Extracts SillyTavern status blocks ([STATUS], <status>, <details> status panels,
 * ```status```, bare fenced Unicode box-drawing / KV blocks, unfenced box frames,
 * Markdown status tables, and 【状态栏】 sections), preset `<details>` foldables /
 * lightweight `<div>` banners, closed structured JSON protocol blocks, unclosed
 * truncated protocol blocks, and stray `<think>` blocks.
 */
export function extractTheaterStatusBlocks(
  rawText: string,
  mode: TheaterStatusExtractMode = "auto",
  extractHtmlWidgets = true,
  displayRegexScripts?: TheaterDisplayRegexScriptLike[] | null,
  macroNames?: { userName?: string; charName?: string },
  options?: {
    isStreaming?: boolean;
    floorDepth?: number;
  },
): ExtractedTheaterContent {
  if (!rawText) return { prose: "", statusBlocks: [] };
  const isStreaming = Boolean(options?.isStreaming);
  const statusBlocks: TheaterStatusBlock[] = [];
  const inlineHtmlBlocks: TheaterInlineHtmlBlock[] = [];
  const inlineFoldBlocks: TheaterInlineFoldBlock[] = [];
  const inlineBannerBlocks: TheaterInlineBannerBlock[] = [];
  const stagedPresetMetaNotes: TheaterPresetMetaNote[] = [];
  const pushStagedPresetMetaNote = (note: TheaterPresetMetaNote): string => {
    const slot = stagedPresetMetaNotes.length;
    stagedPresetMetaNotes.push(note);
    return `\n\n@@ELAINA_PRESET_META_${slot}@@\n\n`;
  };

  // Extract thinking blocks BEFORE display regexes strip full-HTML widgets
  // (e.g. Meowssiah `<think_nya>` & 命定 `<recorder_thinking>`) so Grimoire keeps
  // the user's thinking trace intact.
  const preThink = extractTheaterThinkingBlocks(rawText, { isStreaming });
  let workingInput = macroNames
    ? expandLegacyAngleMacros(preThink.prose, macroNames.userName, macroNames.charName)
    : preThink.prose;
  let nativeSparks: string[] = [];

  if (mode !== "preserve_raw") {
    // Strip raw MVU/GVU variable update blocks & `<cot>`/`<*_cot>` noise cleanly
    workingInput = stripRawVariableUpdateBlocks(workingInput);

    // Unwrap `<game>`, `<game_content>`, `<maintext>`, `<story_body>`, `<gametxt>`, and `<正文>` prose wrappers cleanly.
    workingInput = workingInput
      .replace(/<(game|game_content|maintext|story_body|gametxt)\b[^>]*>([\s\S]*?)<\/\1\s*>/gi, "$2")
      .replace(/<\/?(?:game|game_content|maintext|story_body|gametxt)\b[^>]*>/gi, "")
      .replace(/<正文\s*>([\s\S]*?)<\/正文\s*>/g, "$1")
      .replace(/<\/?正文\s*>/g, "");

    // While live streaming, quietly hold trailing unclosed protocol/options/summary/clock/mind tags
    // BEFORE harvesting or applying display regexes so raw markup never flashes or triggers false alarms.
    if (isStreaming) {
      workingInput = stripUnclosedStreamingBlocks(workingInput);
    }

    nativeSparks = extractTheaterNativeSparks(workingInput);

    // Strip `<options>/<Option_List>/<choices>/<suggestions>/<small>1️⃣...` from Grimoire prose once harvested into `nativeSparks`.
    if (nativeSparks.length > 0) {
      workingInput = workingInput
        .replace(NATIVE_SPARKS_STRIP_RE, "")
        .replace(
          /<small\b[^>]*>[\s\S]*?1\uFE0F?\u20E3[\s\S]*?2\uFE0F?\u20E3[\s\S]*?<\/small>/gi,
          "",
        );
    }

    // Extract Hemini `<clock>`, `<mind_log>`, `<mind_veil>`, `<mind>` cleanly into Grimoire
    // banners / foldouts / inner-thought blocks BEFORE CSS-dependent display regexes run.
    workingInput = extractHeminiPresetBlocks(workingInput, inlineBannerBlocks, inlineFoldBlocks);

    // Route standalone preset `<comment>...</comment>` BEFORE `<summary>...</summary>`
    // into the unified Preset Meta Rail (`presetMetaNotes`) while:
    // - skipping fenced code blocks and inline backtick code spans (so `` `<summary>` `` inside `<comment>` is never hijacked)
    // - preserving HTML `<details>...<summary>...</summary>...</details>`
    // - ignoring placeholder-only bodies matching `^[.…·\-_\s]+$`
    workingInput = workingInput.replace(
      /```[\s\S]*?```|`[^`\r\n]+`|<comment\b[^>]*>([\s\S]*?)<\/comment\s*>/gi,
      (full, inner: string | undefined) => {
        if (inner === undefined) return full;
        const body = htmlFragmentToCleanText(inner, true);
        if (!body || PLACEHOLDER_ONLY_BODY_RE.test(body)) return "";
        return pushStagedPresetMetaNote({
          id: `meta_comment_${stagedPresetMetaNotes.length}`,
          label: "作者附注",
          kind: "comment",
          content: body,
        });
      },
    );
    workingInput = workingInput.replace(
      /```[\s\S]*?```|`[^`\r\n]+`|<details\b[^>]*>[\s\S]*?<\/details\s*>|<summary\b[^>]*>([\s\S]*?)<\/summary\s*>/gi,
      (full, inner: string | undefined, offset: number, src: string) => {
        if (inner === undefined) return full;
        if (/<details\b[^>]*>\s*$/i.test(src.slice(Math.max(0, offset - 200), offset))) {
          return full;
        }
        const body = htmlFragmentToCleanText(inner, true);
        if (!body || PLACEHOLDER_ONLY_BODY_RE.test(body)) return "";
        return pushStagedPresetMetaNote({
          id: `meta_summary_${stagedPresetMetaNotes.length}`,
          label: "本幕小结",
          kind: "summary",
          content: body,
        });
      },
    );
  }

  // Preserve closed structured JSON protocol blocks as readable parchment foldouts
  // before preset fallback regexes replace them with "unmounted helper" stubs.
  const withJsonPreserved =
    mode === "preserve_raw"
      ? workingInput
      : extractClosedJsonProtocolBlocks(workingInput, inlineFoldBlocks);

  // When `mode === "preserve_raw"`, skip preset display regexes so raw HTML widgets
  // (`<div class="transam-time-badge">`, `<details>`) are never dumped into raw text.
  const preprocessed =
    mode !== "preserve_raw" && displayRegexScripts && displayRegexScripts.length > 0
      ? applyTheaterDisplayRegexScripts(withJsonPreserved, displayRegexScripts, {
          floorDepth: options?.floorDepth,
          charName: macroNames?.charName,
          userName: macroNames?.userName,
        })
      : withJsonPreserved;
  const postThink = extractTheaterThinkingBlocks(preprocessed, { isStreaming });
  const combinedThinking = mergeDedupedThinking(preThink.thinkingText, postThink.thinkingText);
  const thinkExtracted = { prose: postThink.prose, thinkingText: combinedThinking };
  let prose = thinkExtracted.prose;

  const pushInlineHtml = (rawHtml: string): string => {
    const trimmedHtml = rawHtml.trim();
    const idx = inlineHtmlBlocks.length;
    const titleMatch =
      trimmedHtml.match(/<title[^>]*>([^<]{1,42})<\/title>/i) ||
      trimmedHtml.match(/class=["'][^"']*title[^"']*["'][^>]*>([^<]{1,42})</i);
    inlineHtmlBlocks.push({
      id: `inline_html_${idx}`,
      title: titleMatch?.[1]?.trim() || "剧情图文卡片",
      html: trimmedHtml,
    });
    return `\n\n@@ELAINA_HTML_BLOCK_${idx}@@\n\n`;
  };

  // Single-pass strict open/close paired fence scanner so a preceding ```html (or any
  // language-tagged fence) can NEVER throw subsequent bare ``` status fences out of phase.
  if (prose.includes("```")) {
    prose = prose.replace(
      /```([^\r\n`]*)\r?\n([\s\S]*?)(?:```|$)/g,
      (fullMatch, rawLang: string, inner: string) => {
        const lang = (rawLang ?? "").trim().toLowerCase();
        const trimmedInner = inner.trim();

        // 1. Inline HTML / visual prop blocks (```html ... ``` or bare fenced <!DOCTYPE html>)
        const isHtmlFence =
          lang === "html" ||
          lang === "htm" ||
          (!lang && /^(?:<!doctype\s+html|<html[\s>]|<style[\s>])/i.test(trimmedInner));
        if (isHtmlFence && extractHtmlWidgets && trimmedInner) {
          return pushInlineHtml(trimmedInner);
        }

        if (mode === "preserve_raw") {
          return fullMatch;
        }

        // 2. Explicit status fences: ```status / ```stats / ```状态栏
        if (/^(?:status|stats|state|statusbar|状态栏)$/.test(lang)) {
          const blocks = parseStatusSections(inner, "状态栏");
          if (blocks.length > 0) {
            statusBlocks.push(...blocks);
            return "";
          }
          return fullMatch;
        }

        // 3. Bare or generic text fences containing box-drawing frames or dense KV status sheets
        if (
          mode === "auto" &&
          (!lang || /^(?:text|txt|plain|markdown|md|yaml|ascii)$/.test(lang)) &&
          looksLikeStatusPanelBody(inner)
        ) {
          const blocks = parseStatusSections(inner, "状态档案");
          if (blocks.length > 0) {
            statusBlocks.push(...blocks);
            return "";
          }
        }

        return fullMatch;
      },
    );
  }

  // Unfenced standalone complete HTML documents (<!DOCTYPE html>...</html>)
  if (extractHtmlWidgets && /<!doctype\s+html/i.test(prose)) {
    prose = prose.replace(
      /<!doctype\s+html[\s\S]*?<\/html>/gi,
      (match) => pushInlineHtml(match),
    );
  }

  if (mode === "preserve_raw") {
    return {
      prose: prose.replace(/<!--[\s\S]*?-->/g, "").replace(/\n{3,}/g, "\n\n").trim(),
      statusBlocks: [],
      ...(thinkExtracted.thinkingText ? { thinkingText: thinkExtracted.thinkingText } : {}),
      ...(inlineHtmlBlocks.length > 0 ? { inlineHtmlBlocks } : {}),
    };
  }

  // Preserve TRANS-AM `<ta_inner>` / `color:transparent` concealed spans as Grimoire inline spoilers.
  prose = normalizeInlineSpoilerSpans(prose);

  // 1. Bracketed blocks: [STATUS]...[/STATUS], [状态栏]...[/状态栏], [STATS]...[/STATS]
  prose = prose.replace(
    /\[(status|stats|state|statusbar|状态栏|状态)\]([\s\S]*?)\[\/\1\]/gi,
    (_m, tag: string, inner: string) => {
      const label = /^(status|stats|state|statusbar)$/i.test(tag) ? "状态栏" : tag;
      const blocks = parseStatusSections(inner, label);
      if (blocks.length > 0) {
        statusBlocks.push(...blocks);
        return "";
      }
      return _m;
    },
  );

  // 2. XML-like blocks: <status>...</status>, <status1>...</status1>, <StatusBlock>...</StatusBlock>, <Status_block>...</Status_block>, <ta_status>...</ta_status>, <stats>...</stats>, <statusbar>...</statusbar>
  prose = prose.replace(
    /<(status\d*|status_?block|status_?panel|status_?bar|stats|state|ta_status|tw_status|状态栏)(?:\s[^>]*)?>([\s\S]*?)<\/\1\s*>/gi,
    (_m, tag: string, inner: string) => {
      // If an outer wrapper (e.g. `<StatusBlock>`) contains nested `<status1>...</status1>` child blocks,
      // extract each child block separately first before falling back to whole-body parsing.
      const nestedChildRe =
        /<(status\d+|status_?panel|status_?bar|stats|state)(?:\s[^>]*)?>([\s\S]*?)<\/\1\s*>/gi;
      const nestedBlocks: TheaterStatusBlock[] = [];
      let remainder = inner;
      if (nestedChildRe.test(inner)) {
        nestedChildRe.lastIndex = 0;
        remainder = inner.replace(nestedChildRe, (childMatch, _childTag: string, childInner: string) => {
          const unwrapped = childInner.replace(/```[^\r\n`]*\r?\n?([\s\S]*?)```/g, "$1");
          const parsedChild = parseStatusSections(htmlFragmentToCleanText(unwrapped, true), "状态栏");
          if (parsedChild.length > 0) {
            nestedBlocks.push(...parsedChild);
            return "";
          }
          return childMatch;
        });
      }
      if (nestedBlocks.length > 0) {
        statusBlocks.push(...nestedBlocks);
        const remClean = stripEmptyCustomWrapperShells(remainder).trim();
        if (!remClean) return "";
        const remBlocks = parseStatusSections(
          htmlFragmentToCleanText(remClean.replace(/```[^\r\n`]*\r?\n?([\s\S]*?)```/g, "$1"), true),
          "状态栏",
        );
        if (remBlocks.length > 0) {
          statusBlocks.push(...remBlocks);
          return "";
        }
        return remClean;
      }
      const label = /^(?:status\d*|status_?block|status_?panel|status_?bar|stats|state|ta_status|tw_status)$/i.test(tag)
        ? "状态栏"
        : tag;
      const unwrappedInner = inner.replace(/```[^\r\n`]*\r?\n?([\s\S]*?)```/g, "$1");
      const blocks = parseStatusSections(htmlFragmentToCleanText(unwrappedInner, true), label);
      if (blocks.length > 0) {
        statusBlocks.push(...blocks);
        return "";
      }
      return inner;
    },
  );

  if (mode === "auto") {
    // 3b. HTML <details><summary>...状态...</summary>...</details> status cards
    // Supports nested HTML elements inside `<summary>` (e.g. TRANS-AM `[R11]` `<span>` headers).
    prose = prose.replace(
      /<details(?:\s[^>]*)?>\s*<summary(?:\s[^>]*)?>([\s\S]*?)<\/summary>([\s\S]*?)<\/details>/gi,
      (_m, rawSummary: string, inner: string) => {
        const cleanTitle = htmlFragmentToCleanText(rawSummary, false);
        if (!/(?:状态|属性|面板|档案|status|stats)/i.test(cleanTitle)) {
          return _m;
        }
        const cleanedInner = htmlFragmentToCleanText(inner, true);
        const blocks = parseStatusSections(cleanedInner, cleanTitle || "状态档案");
        if (blocks.length > 0) {
          statusBlocks.push(...blocks);
          return "";
        }
        return _m;
      },
    );

    // 3d. Unfenced Unicode box-drawing status frames (┌─...─┐ ... └─...─┘)
    prose = extractUnfencedBoxStatusBlocks(prose, statusBlocks);

    // 3e. Trailing Markdown status table (| 属性 | 数值 | + separator + >=2 rows)
    // Linear O(N) tail line scanner to avoid catastrophic backtracking on long tables.
    {
      const lines = prose.split("\n");
      let end = lines.length - 1;
      while (end >= 0 && /^[ \t\r]*$/.test(lines[end])) {
        end -= 1;
      }
      if (end >= 3) {
        const isPipeRow = (line: string): boolean => {
          const trimmed = line.replace(/\r$/, "").replace(/[ \t]+$/, "");
          return trimmed.length >= 3 && trimmed.startsWith("|") && trimmed.endsWith("|");
        };
        const isSeparatorRow = (line: string): boolean => {
          const trimmed = line.replace(/\r$/, "").replace(/[ \t]+$/, "");
          if (!trimmed.startsWith("|") || !trimmed.endsWith("|")) return false;
          const cells = trimmed.slice(1, -1).split("|");
          if (cells.length < 2) return false;
          return cells.every((cell) => /^[ \t]*:?-{2,}:?[ \t]*$/.test(cell));
        };
        let bodyStart = end;
        let bodyCount = 0;
        while (bodyStart >= 0 && isPipeRow(lines[bodyStart]) && !isSeparatorRow(lines[bodyStart])) {
          bodyCount += 1;
          bodyStart -= 1;
        }
        if (bodyCount >= 2 && bodyStart >= 1 && isSeparatorRow(lines[bodyStart]) && isPipeRow(lines[bodyStart - 1])) {
          const headerIdx = bodyStart - 1;
          const table = lines.slice(headerIdx, end + 1).join("\n");
          const blocks = parseStatusSections(table, "状态档案");
          if (blocks.length > 0 && blocks.reduce((acc, b) => acc + b.fields.length, 0) >= 2) {
            statusBlocks.push(...blocks);
            prose = headerIdx === 0 ? "" : lines.slice(0, headerIdx).join("\n");
          }
        }
      }
    }
  }

  // 4. Trailing Chinese header section: 【状态栏】 / 【当前状态】 followed by >=2 Key:Value lines
  prose = prose.replace(
    /(?:^|\n)\s*【(状态栏|当前状态|角色状态|属性状态)】\s*\n((?:[^\n]*[:：][^\n]+\n?){2,})/g,
    (_m, title: string, inner: string) => {
      const blocks = parseStatusSections(inner, title);
      if (blocks.length > 0) {
        statusBlocks.push(...blocks);
        return "";
      }
      return _m;
    },
  );

  // 5. Unclosed trailing [STATUS] / <status> / ```status block (truncated by max_tokens, omitted closing tag, or mid-stream)
  prose = prose.replace(
    /(?:^|\n)\s*(?:\[(status|stats|state|statusbar|状态栏|状态)\]|<(status|stats|state|statusbar|状态栏)(?:\s[^>]*)?>|```(?:status|stats|state|statusbar|状态栏))\s*(?:\r?\n([\s\S]*))?$/i,
    (
      _m,
      bracketTag: string | undefined,
      xmlTag: string | undefined,
      inner: string | undefined,
    ) => {
      const rawTag = bracketTag ?? xmlTag ?? "状态栏";
      const label = /^(status|stats|state|statusbar)$/i.test(rawTag) ? "状态栏" : rawTag;
      if (inner) {
        const blocks = parseStatusSections(inner, label);
        if (blocks.length > 0) {
          statusBlocks.push(...blocks);
        }
      }
      return "";
    },
  );

  // 6a. Route preset auxiliary `<details>` foldouts (`transam-fold`, `hm-past`, and bare/unstyled
  // standard preset headings like `摘要`, `Previous events`, `背景剧情`, `内心`) into `presetMetaNotes`.
  const extractedDetailsMeta = extractPresetMetaDetailsFromText(prose, {
    idPrefix: "meta_details",
    startIndex: stagedPresetMetaNotes.length,
    emitMarker: (note) => pushStagedPresetMetaNote(note),
  });
  prose = extractedDetailsMeta.text;

  // 6b. Remaining non-preset `<details><summary>...</summary>...</details>` blocks (e.g. card-authored
  // foldouts or custom demo foldouts). Discard empty `<details>` shells whose inner status/HTML
  // payload was already extracted earlier.
  prose = prose.replace(
    /<details(?:\s[^>]*)?>\s*<summary(?:\s[^>]*)?>([\s\S]*?)<\/summary>([\s\S]*?)<\/details>/gi,
    (_m, rawSummary: string, rawBody: string) => {
      const summary = htmlFragmentToCleanText(rawSummary, false) || "折页附注";
      const body = htmlFragmentToCleanText(rawBody, true);
      if (!body) {
        return "";
      }
      const idx = inlineFoldBlocks.length;
      inlineFoldBlocks.push({
        id: `fold_${idx}`,
        summary,
        body,
      });
      return `\n\n@@ELAINA_FOLD_BLOCK_${idx}@@\n\n`;
    },
  );

  // 7. Standalone lightweight single-line HTML banner `<div>...</div>` (e.g. story time badges)
  prose = prose.replace(
    /(?:^|\n)[ \t]*<div\b[^>]*>([\s\S]*?)<\/div>[ \t]*(?=\r?\n|$)/gi,
    (fullMatch, innerHtml: string) => {
      if (/<(?:div|table|script|style|iframe|details|ul|ol)\b/i.test(innerHtml)) {
        return fullMatch;
      }
      const spanParts: string[] = [];
      const spanRe = /<span\b[^>]*>([\s\S]*?)<\/span>/gi;
      let sm: RegExpExecArray | null;
      while ((sm = spanRe.exec(innerHtml)) !== null) {
        const piece = htmlFragmentToCleanText(sm[1], false);
        if (piece) spanParts.push(piece);
      }
      const fullText = htmlFragmentToCleanText(innerHtml, false);
      if (!fullText || fullText.length > 180) return fullMatch;

      let label: string | undefined;
      let text = fullText;
      if (spanParts.length >= 2 && spanParts[0].length <= 16) {
        label = spanParts[0];
        text = spanParts.slice(1).join(" · ");
      }
      const idx = inlineBannerBlocks.length;
      inlineBannerBlocks.push({
        id: `banner_${idx}`,
        ...(label ? { label } : {}),
        text,
      });
      return `\n\n@@ELAINA_BANNER_BLOCK_${idx}@@\n\n`;
    },
  );

  // 7b. Iteratively collapse empty closed custom non-HTML wrapper shells left behind after
  // status/HTML extraction (e.g. `<StatusBlock>\n<status1>\n</status1>\n</StatusBlock>`),
  // strictly preserving standard HTML tags (`<div>`, `<span>`, `<details>`, etc.).
  prose = stripEmptyCustomWrapperShells(prose);

  // 8. Guard against unclosed trailing custom protocol tags truncated mid-stream by upstream
  // content filters or max_tokens (e.g. `<ta_hub>\n{"version":1,...` without `</ta_hub>`).
  // During active live streaming, quietly hold the unclosed block instead of firing a false alarm.
  prose = prose.replace(
    /(?:^|\n)[ \t]*<([a-zA-Z][a-zA-Z0-9_-]{1,31})(?:\s[^>]*)?>[ \t]*\r?\n?([\s\S]*)$/,
    (fullMatch, tagName: string, body: string) => {
      const lowerTag = tagName.toLowerCase();
      if (STANDARD_INLINE_HTML_TAGS.has(lowerTag) || STANDARD_BLOCK_HTML_TAGS.has(lowerTag)) {
        return fullMatch;
      }
      const escapedTag = tagName.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
      const closeTagRe = new RegExp(`</${escapedTag}\\s*>`, "i");
      const closeMatch = closeTagRe.exec(body);
      if (closeMatch) {
        const inner = stripEmptyCustomWrapperShells(body.slice(0, closeMatch.index)).trim();
        if (!inner) {
          return body.slice(closeMatch.index + closeMatch[0].length);
        }
        return fullMatch;
      }
      const trimmedBody = body.trim();
      const looksLikeProtocolTag =
        tagName.includes("_") ||
        /[a-z][A-Z]/.test(tagName) ||
        /^[\[{]/.test(trimmedBody);
      if (!looksLikeProtocolTag) return fullMatch;
      if (isStreaming) {
        return "";
      }
      const idx = inlineFoldBlocks.length;
      inlineFoldBlocks.push({
        id: `fold_trunc_${idx}`,
        summary: `未闭合协议块 <${tagName}>（可能因长度上限或接口审核截断）`,
        body: trimmedBody || `<${tagName}>`,
        isTruncated: true,
      });
      return `\n\n@@ELAINA_FOLD_BLOCK_${idx}@@\n\n`;
    },
  );

  // Collect staged Preset Meta notes in exact document order and strip all temporary markers.
  const orderedPresetMetaNotesRaw: TheaterPresetMetaNote[] = [];
  const collectedMetaSlots = new Set<number>();
  if (stagedPresetMetaNotes.length > 0) {
    prose = prose.replace(/@@ELAINA_PRESET_META_(\d+)@@/g, (_m, rawIdx: string) => {
      const idx = Number(rawIdx);
      const note = stagedPresetMetaNotes[idx];
      if (note && !collectedMetaSlots.has(idx)) {
        collectedMetaSlots.add(idx);
        orderedPresetMetaNotesRaw.push(note);
      }
      return "";
    });
    for (let i = 0; i < stagedPresetMetaNotes.length; i++) {
      if (!collectedMetaSlots.has(i)) {
        orderedPresetMetaNotesRaw.push(stagedPresetMetaNotes[i]);
      }
    }
  }
  const presetMetaNotes = dedupePresetMetaNotes(orderedPresetMetaNotesRaw);

  prose = stripRawVariableUpdateBlocks(prose)
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(/\r\n?/g, "\n")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
  return {
    prose,
    statusBlocks,
    ...(thinkExtracted.thinkingText ? { thinkingText: thinkExtracted.thinkingText } : {}),
    ...(nativeSparks.length > 0 ? { nativeSparks } : {}),
    ...(inlineHtmlBlocks.length > 0 ? { inlineHtmlBlocks } : {}),
    ...(inlineFoldBlocks.length > 0 ? { inlineFoldBlocks } : {}),
    ...(inlineBannerBlocks.length > 0 ? { inlineBannerBlocks } : {}),
    ...(presetMetaNotes.length > 0 ? { presetMetaNotes } : {}),
  };
}

interface StyleFrame {
  tag: string;
  semantic?: TheaterRunSemantic;
  quote?: boolean;
  spoiler?: boolean;
  bold?: boolean;
  italic?: boolean;
  strike?: boolean;
  underline?: boolean;
  color?: string;
  rawColor?: string;
}

function mergeStyleFrames(stack: StyleFrame[]): Omit<TheaterTextRun, "text"> {
  const out: Omit<TheaterTextRun, "text"> = {};
  for (const frame of stack) {
    if (frame.semantic) out.semantic = frame.semantic;
    if (frame.quote) out.quote = true;
    if (frame.spoiler) out.spoiler = true;
    if (frame.bold) out.bold = true;
    if (frame.italic) out.italic = true;
    if (frame.strike) out.strike = true;
    if (frame.underline) out.underline = true;
    if (frame.color) out.color = frame.color;
    if (frame.rawColor) out.rawColor = frame.rawColor;
  }
  return out;
}

function extractColorAttr(tagBody: string): { color?: string; rawColor?: string } {
  const styleMatch = tagBody.match(/style\s*=\s*["']([^"']+)["']/i);
  if (styleMatch) {
    const colorProp = styleMatch[1].match(/(?:^|;)\s*color\s*:\s*([^;]+)/i);
    if (colorProp) {
      const raw = colorProp[1].trim();
      const adapted = adaptColorForParchment(raw);
      if (adapted) return { color: adapted, rawColor: raw };
    }
  }
  const colorAttr = tagBody.match(/\bcolor\s*=\s*["']?([^"'\s>]+)["']?/i);
  if (colorAttr) {
    const raw = colorAttr[1].trim();
    const adapted = adaptColorForParchment(raw);
    if (adapted) return { color: adapted, rawColor: raw };
  }
  return {};
}

function tokenizeInsideDialogue(
  inner: string,
  baseStyle: Omit<TheaterTextRun, "text">,
  out: TheaterTextRun[],
  depth = 0,
) {
  const source =
    depth === 0 ? normalizeBoundedBoldWhitespace(inner, { protectBackticks: true }) : inner;
  const innerPattern =
    /(!\[[^\]]*\]\((?:(?:https?:\/\/|data:image\/|\/|assets\/)[^)\s]+|<?[^()\r\n<>]+?\.(?:png|jpe?g|webp|gif|avif|bmp|svg)(?:\?[^)\s]*)?>?)(?:\s+"[^"]*")?\)|\[cg:[^\]\r\n]+\]|\*\*\*(?!\s)[^*\n]+?(?<!\s)\*\*\*|\*\*(?!\s)[^*\n]+?(?<!\s)\*\*|__[^_\n]+?__|~~[^~\n]+?~~|`[^`\n]+?`|\*(?!\s)[^*\n]+?(?<!\s)\*|『[^』\n]+?』|【[^】\n]+?】|《[^》\n]+?》|〈[^〉\n]+?〉)/gi;
  let lastIndex = 0;
  let match: RegExpExecArray | null;
  while ((match = innerPattern.exec(source)) !== null) {
    if (match.index > lastIndex) {
      out.push({
        ...baseStyle,
        quote: true,
        semantic: "dialogue",
        text: source.slice(lastIndex, match.index),
      });
    }
    const token = match[0];
    if (token.startsWith("![")) {
      const imgMatch = token.match(
        /^!\[([^\]]*)\]\((?:<([^>\r\n]+)>|([^)\r\n]+?))(?:\s+"[^"]*")?\)$/,
      );
      const rawImgUrl = (imgMatch?.[2] ?? imgMatch?.[3] ?? "").trim();
      if (rawImgUrl && !/^(?:javascript|vbscript):/i.test(rawImgUrl)) {
        out.push({
          text: "",
          inlineImage: { url: rawImgUrl, alt: (imgMatch?.[1] ?? "").trim() },
        });
      }
    } else if (/^\[cg:/i.test(token) && token.endsWith("]")) {
      const cgBody = token.slice(4, -1).trim();
      if (cgBody) {
        out.push({ text: "", scriptCgTag: { body: cgBody, rawToken: token } });
      }
    } else if (token.startsWith("***") && token.endsWith("***") && token.length > 6) {
      const body = token.slice(3, -3);
      if (depth < 2 && body.length > 0) {
        tokenizeInsideDialogue(body, { ...baseStyle, bold: true, italic: true }, out, depth + 1);
      } else {
        out.push({ ...baseStyle, quote: true, semantic: "dialogue", bold: true, italic: true, text: body });
      }
    } else if (
      (token.startsWith("**") && token.endsWith("**")) ||
      (token.startsWith("__") && token.endsWith("__"))
    ) {
      const body = token.slice(2, -2);
      if (depth < 2 && body.length > 0) {
        tokenizeInsideDialogue(body, { ...baseStyle, bold: true }, out, depth + 1);
      } else {
        out.push({ ...baseStyle, quote: true, semantic: "dialogue", bold: true, text: body });
      }
    } else if (token.startsWith("~~") && token.endsWith("~~")) {
      const body = token.slice(2, -2);
      if (depth < 2 && body.length > 0) {
        tokenizeInsideDialogue(body, { ...baseStyle, strike: true }, out, depth + 1);
      } else {
        out.push({ ...baseStyle, quote: true, semantic: "dialogue", strike: true, text: body });
      }
    } else if (token.startsWith("*") && token.endsWith("*") && token.length > 2) {
      const body = token.slice(1, -1);
      if (depth < 2 && body.length > 0) {
        tokenizeInsideDialogue(body, { ...baseStyle, italic: true }, out, depth + 1);
      } else {
        out.push({ ...baseStyle, quote: true, semantic: "dialogue", italic: true, text: body });
      }
    } else if (token.startsWith("`") && token.endsWith("`")) {
      out.push({ ...baseStyle, quote: true, code: true, text: token.slice(1, -1) });
    } else if (token.startsWith("『") && token.endsWith("』")) {
      out.push({ ...baseStyle, quote: true, semantic: "term", text: token });
    } else if (token.startsWith("【") && token.endsWith("】")) {
      out.push({ ...baseStyle, quote: true, semantic: "location", text: token });
    } else if (
      (token.startsWith("《") && token.endsWith("》")) ||
      (token.startsWith("〈") && token.endsWith("〉"))
    ) {
      out.push({ ...baseStyle, quote: true, semantic: "bookTitle", text: token });
    } else {
      out.push({ ...baseStyle, quote: true, semantic: "dialogue", text: token });
    }
    lastIndex = match.index + token.length;
  }
  if (lastIndex < source.length) {
    out.push({
      ...baseStyle,
      quote: true,
      semantic: "dialogue",
      text: source.slice(lastIndex),
    });
  }
}

function tokenizeMarkdownInline(
  segment: string,
  baseStyle: Omit<TheaterTextRun, "text">,
  out: TheaterTextRun[],
  depth = 0,
) {
  if (baseStyle.quote || baseStyle.semantic === "dialogue") {
    tokenizeInsideDialogue(segment, baseStyle, out, depth);
    return;
  }

  // Strip markdown heading hashes (`#`..`######`) cleanly without double-wrapping `### **标题**`,
  // and normalize bounded stray bold inner whitespace outside inline/fenced code spans.
  const headingNormalized = depth === 0 ? normalizePlainProseAtxHeadings(segment) : segment;
  const normalized =
    depth === 0
      ? normalizeBoundedBoldWhitespace(headingNormalized, { protectBackticks: true })
      : headingNormalized;

  const pattern =
    /(!\[[^\]]*\]\((?:(?:https?:\/\/|data:image\/|\/|assets\/)[^)\s]+|<?[^()\r\n<>]+?\.(?:png|jpe?g|webp|gif|avif|bmp|svg)(?:\?[^)\s]*)?>?)(?:\s+"[^"]*")?\)|\[cg:[^\]\r\n]+\]|\*\*\*(?!\s)[^*\n]+?(?<!\s)\*\*\*|\*\*(?!\s)[^*\n]+?(?<!\s)\*\*|__[^_\n]+?__|~~[^~\n]+?~~|`[^`\n]+?`|\*(?!\s)[^*\n]+?(?<!\s)\*|「[^」\n]+?」|“[^”\n]+?”|「(?:[^」“”"\n]|“[^”\n]*”)+?[”"]|“(?:[^”「」"\n]|「[^」\n]*」)+?[」"]|"(?!\s)[^"\n]{2,}?(?<!\s)"|『[^』\n]+?』|【[^】\n]+?】|《[^》\n]+?》|〈[^〉\n]+?〉|（(?:[^（）()\n]|（[^（）\n]*）|\([^()\n]*\)){2,}?）|\((?:[^()\n（）]|（[^（）\n]*）|\([^()\n]*\)){2,}?\))/gi;
  let lastIndex = 0;
  let match: RegExpExecArray | null;

  while ((match = pattern.exec(normalized)) !== null) {
    if (match.index > lastIndex) {
      out.push({
        ...baseStyle,
        semantic: baseStyle.semantic ?? "narration",
        text: normalized.slice(lastIndex, match.index),
      });
    }
    const token = match[0];
    if (token.startsWith("![")) {
      const imgMatch = token.match(
        /^!\[([^\]]*)\]\((?:<([^>\r\n]+)>|([^)\r\n]+?))(?:\s+"[^"]*")?\)$/,
      );
      const rawImgUrl = (imgMatch?.[2] ?? imgMatch?.[3] ?? "").trim();
      if (rawImgUrl && !/^(?:javascript|vbscript):/i.test(rawImgUrl)) {
        out.push({
          ...(baseStyle.isBlockquoteLine ? { isBlockquoteLine: true } : {}),
          text: "",
          inlineImage: {
            url: rawImgUrl,
            alt: (imgMatch?.[1] ?? "").trim(),
          },
        });
      }
    } else if (/^\[cg:/i.test(token) && token.endsWith("]")) {
      const cgBody = token.slice(4, -1).trim();
      if (cgBody) {
        out.push({
          ...(baseStyle.isBlockquoteLine ? { isBlockquoteLine: true } : {}),
          text: "",
          scriptCgTag: {
            body: cgBody,
            rawToken: token,
          },
        });
      }
    } else if (token.startsWith("***") && token.endsWith("***") && token.length > 6) {
      const inner = token.slice(3, -3);
      if (depth < 2 && inner.length > 0) {
        tokenizeMarkdownInline(inner, { ...baseStyle, bold: true, italic: true }, out, depth + 1);
      } else {
        out.push({
          ...baseStyle,
          semantic: baseStyle.semantic ?? "narration",
          bold: true,
          italic: true,
          text: inner,
        });
      }
    } else if (
      (token.startsWith("**") && token.endsWith("**")) ||
      (token.startsWith("__") && token.endsWith("__"))
    ) {
      const inner = token.slice(2, -2);
      if (depth < 2 && inner.length > 0) {
        tokenizeMarkdownInline(inner, { ...baseStyle, bold: true }, out, depth + 1);
      } else {
        out.push({
          ...baseStyle,
          semantic: baseStyle.semantic ?? "narration",
          bold: true,
          text: inner,
        });
      }
    } else if (token.startsWith("~~") && token.endsWith("~~")) {
      const inner = token.slice(2, -2);
      if (depth < 2 && inner.length > 0) {
        tokenizeMarkdownInline(inner, { ...baseStyle, strike: true }, out, depth + 1);
      } else {
        out.push({ ...baseStyle, semantic: baseStyle.semantic ?? "narration", strike: true, text: inner });
      }
    } else if (token.startsWith("`") && token.endsWith("`")) {
      out.push({ ...baseStyle, code: true, text: token.slice(1, -1) });
    } else if (token.startsWith("*") && token.endsWith("*")) {
      const inner = token.slice(1, -1);
      const hasNestedInline =
        depth < 2 &&
        (/[“”「」『』【】《》〈〉"]/.test(inner) ||
          inner.includes("**") ||
          inner.includes("~~") ||
          inner.includes("`") ||
          /\[cg:/i.test(inner));
      if (hasNestedInline) {
        tokenizeMarkdownInline(
          inner,
          { ...baseStyle, semantic: baseStyle.semantic ?? "action", italic: true },
          out,
          depth + 1,
        );
      } else {
        out.push({ ...baseStyle, semantic: "action", italic: true, text: inner });
      }
    } else if (
      (token.startsWith("（") && token.endsWith("）")) ||
      (token.startsWith("(") && token.endsWith(")"))
    ) {
      const inner = token.slice(1, -1);
      const hasNestedQuote = depth < 2 && /[“”「」]/.test(inner);
      if (hasNestedQuote) {
        out.push({ ...baseStyle, semantic: "action", text: token[0] });
        tokenizeMarkdownInline(inner, { ...baseStyle, semantic: "action" }, out, depth + 1);
        out.push({ ...baseStyle, semantic: "action", text: token[token.length - 1] });
      } else {
        out.push({ ...baseStyle, semantic: "action", text: token });
      }
    } else if (token.startsWith("『") && token.endsWith("』")) {
      out.push({ ...baseStyle, semantic: "term", text: token });
    } else if (token.startsWith("【") && token.endsWith("】")) {
      // Detect standalone line `【...】` as a scene/location heading banner (suppressed inside blockquotes)
      const before = normalized.slice(0, match.index);
      const after = normalized.slice(match.index + token.length);
      const lineStartOk = before.length === 0 || /(?:^|\n)[ \t]*$/.test(before);
      const lineEndOk = after.length === 0 || /^[ \t]*(?:\r?\n|$)/.test(after);
      out.push({
        ...baseStyle,
        semantic: "location",
        isHeadingLine: !baseStyle.isBlockquoteLine && lineStartOk && lineEndOk && token.length <= 36,
        text: token,
      });
    } else if (
      (token.startsWith("《") && token.endsWith("》")) ||
      (token.startsWith("〈") && token.endsWith("〉"))
    ) {
      out.push({ ...baseStyle, semantic: "bookTitle", text: token });
    } else {
      // Spoken dialogue (`“...”`, `「...」`, `"..."`) — preserve nested terms/locations/bold/italic
      tokenizeInsideDialogue(token, baseStyle, out, depth);
    }
    lastIndex = match.index + token.length;
  }

  if (lastIndex < normalized.length) {
    out.push({
      ...baseStyle,
      semantic: baseStyle.semantic ?? "narration",
      text: normalized.slice(lastIndex),
    });
  }
}

function tokenizeMarkdownSegment(
  segment: string,
  baseStyle: Omit<TheaterTextRun, "text">,
  out: TheaterTextRun[],
  depth = 0,
) {
  if (baseStyle.quote || baseStyle.semantic === "dialogue") {
    tokenizeInsideDialogue(segment, baseStyle, out, depth);
    return;
  }

  if (depth === 0 && (/^[ \t]*>/m.test(segment) || baseStyle.isBlockquoteLine)) {
    const lines = segment.split("\n");
    const baseWithoutBq: Omit<TheaterTextRun, "text"> = { ...baseStyle };
    delete baseWithoutBq.isBlockquoteLine;

    const parsedLines = lines.map((line, idx) => {
      const bqMatch = line.match(/^[ \t]*>[ \t]?(.*)$/);
      if (bqMatch) {
        return { isQuote: true, content: bqMatch[1] ?? "" };
      }
      if (idx === 0 && baseStyle.isBlockquoteLine) {
        return { isQuote: true, content: line };
      }
      return { isQuote: false, content: line };
    });

    for (let i = 0; i < parsedLines.length; i++) {
      const cur = parsedLines[i];
      const lineStyle = cur.isQuote
        ? { ...baseWithoutBq, isBlockquoteLine: true }
        : baseWithoutBq;
      if (cur.content.length > 0) {
        tokenizeMarkdownInline(cur.content, lineStyle, out, 0);
      }
      if (i < parsedLines.length - 1) {
        const next = parsedLines[i + 1];
        if (cur.isQuote && next.isQuote) {
          out.push({ text: "\n", isLineBreak: true, isBlockquoteLine: true });
        } else if (!cur.isQuote && !next.isQuote) {
          out.push({ text: "\n", isLineBreak: true });
        }
      }
    }
    return;
  }

  tokenizeMarkdownInline(segment, baseStyle, out, depth);
}

function escapeRegExp(str: string): string {
  return str.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

interface CompiledWorldbookGlossMatcher {
  re: RegExp;
  lookup: Map<string, TheaterWorldbookGlossTerm>;
}

const WORLDBOOK_MATCHER_LRU_MAX = 64;

const worldbookMatcherCache = new WeakMap<
  TheaterWorldbookGlossTerm[],
  CompiledWorldbookGlossMatcher | null
>();

const worldbookMatcherContentLru = new Map<string, CompiledWorldbookGlossMatcher>();
const worldbookRegexPatternLru = new Map<string, RegExp>();

function getLruEntry<T>(cache: Map<string, T>, key: string): T | undefined {
  const hit = cache.get(key);
  if (hit === undefined) return undefined;
  cache.delete(key);
  cache.set(key, hit);
  return hit;
}

function setLruEntry<T>(cache: Map<string, T>, key: string, value: T, maxSize: number): void {
  if (cache.has(key)) {
    cache.delete(key);
  } else if (cache.size >= maxSize) {
    const oldestKey = cache.keys().next().value;
    if (oldestKey !== undefined) {
      cache.delete(oldestKey);
    }
  }
  cache.set(key, value);
}

const GENERIC_GLOSS_STOPWORDS = new Set([
  "无",
  "没有",
  "暂无",
  "未知",
  "正常",
  "默认",
  "普通",
  "一般",
  "当前",
  "目前",
  "现在",
  "自己",
  "对方",
  "我们",
  "你们",
  "他们",
  "她们",
  "主角",
  "玩家",
  "其他",
  "其它",
  "物品",
  "道具",
  "装备",
  "背包",
  "地点",
  "位置",
  "状态",
  "技能",
  "无变化",
  "none",
  "null",
  "unknown",
  "normal",
  "default",
]);

function normalizeEntityGlossCandidate(raw: string): string {
  return raw
    .replace(/^[•·▪\-*✦◆『「【《(“"'\s]+/, "")
    .replace(/[』」】》)”"'\s]+$/, "")
    .replace(/\s*[x×*]\s*\d+$/i, "")
    .replace(/\s*[（(][^（）()]{1,12}[)）]\s*$/, "")
    .trim();
}

function classifyEntityCategoryByLabel(label: string): TheaterGlossCategory | null {
  if (
    /(物品|道具|背包|装备|宝物|武器|饰品|衣装|服饰|穿着|携带|持有|道具栏|技能|法术|魔法|能力|item|inventory|bag|equip|weapon|skill|outfit)/i.test(
      label,
    )
  ) {
    return "item";
  }
  if (/(地点|场景|区域|地图|位置|所在|房间|地标|location|place|scene|area)/i.test(label)) {
    return "location";
  }
  if (/(人物|角色|同伴|关系|npc|character|companion|bond)/i.test(label)) {
    return "character";
  }
  return null;
}

/**
 * Extracts zero-token inline gloss terms from structured session Memory Tables
 * (`memoryTables`) and MVU `statData` so newly acquired items, spells, locations,
 * and tracked characters automatically receive subtle semantic tinting & hover cards
 * in prose without extra LLM calls.
 */
export function extractSessionEntityGlossTerms(params: {
  memoryTables?: Array<{ name: string; columns: string[]; rows: string[][] }> | null;
  statData?: Record<string, unknown> | null;
}): TheaterWorldbookGlossTerm[] {
  const out: TheaterWorldbookGlossTerm[] = [];

  const pushTerm = (
    rawTerm: string,
    entryName: string,
    sourceName: string,
    content: string,
    category: TheaterGlossCategory,
  ) => {
    const clean = normalizeEntityGlossCandidate(rawTerm);
    if (clean.length < 2 || clean.length > 24) return;
    if (/[。！？!?\n]/.test(clean)) return;
    if (/^\d+(?:\.\d+)?%?$/.test(clean)) return;
    if (GENERIC_GLOSS_STOPWORDS.has(clean.toLowerCase())) return;
    out.push({
      term: clean,
      entryName: entryName.trim() || clean,
      worldbookName: sourceName,
      content: content.trim() || clean,
      category,
    });
  };

  // 1. Memory Tables (`memoryTables`)
  for (const table of params.memoryTables ?? []) {
    const tableCategory = classifyEntityCategoryByLabel(table.name);
    const cols = table.columns ?? [];
    const primaryColIdx = Math.max(
      0,
      cols.findIndex((c) =>
        /(名称|物品|道具|地点|场景|角色|人物|姓名|技能|法术|条目|name|item|title|location)/i.test(
          c,
        ),
      ),
    );
    const colCategory =
      tableCategory ?? classifyEntityCategoryByLabel(cols[primaryColIdx] ?? "");
    if (!colCategory) continue;

    for (const row of table.rows ?? []) {
      const primaryCell = (row[primaryColIdx] ?? "").trim();
      if (!primaryCell) continue;
      const details = cols
        .map((c, idx) => {
          const v = (row[idx] ?? "").trim();
          return v && idx !== primaryColIdx ? `${c}：${v}` : "";
        })
        .filter(Boolean)
        .join("\n");
      const candidates = primaryCell
        .split(/[、,，/｜|]/)
        .map((s) => s.trim())
        .filter(Boolean);
      for (const cand of candidates) {
        pushTerm(
          cand,
          cand,
          `记忆表册 · ${table.name}`,
          details || `${table.name}记录：${primaryCell}`,
          colCategory,
        );
      }
    }
  }

  // 2. MVU `statData` recursive scan for items/equipment/skills/locations
  const walkStatData = (obj: Record<string, unknown>, ownerPrefix: string, depth: number) => {
    if (depth > 4) return;
    for (const [rawKey, rawVal] of Object.entries(obj)) {
      if (!rawKey || rawKey.startsWith("$")) continue;
      const unwrapped = unwrapMvuTupleValue(rawVal);
      const tupleDesc =
        Array.isArray(rawVal) && rawVal.length === 2 && typeof rawVal[1] === "string"
          ? rawVal[1].trim()
          : "";
      const keyCat = classifyEntityCategoryByLabel(rawKey);
      const sourceLabel = ownerPrefix ? `状态档案 · ${ownerPrefix}` : "状态档案";

      if (keyCat === "item" || keyCat === "location") {
        if (typeof unwrapped === "string") {
          const pieces =
            keyCat === "item"
              ? unwrapped.split(/[、,，;；/｜|\n]/)
              : [unwrapped];
          for (const piece of pieces) {
            pushTerm(
              piece,
              piece,
              sourceLabel,
              tupleDesc ? `${rawKey}：${piece}\n${tupleDesc}` : `${rawKey}：${piece}`,
              keyCat,
            );
          }
          continue;
        }
        if (Array.isArray(unwrapped)) {
          for (const elem of unwrapped) {
            const inner = unwrapMvuTupleValue(elem);
            if (typeof inner === "string") {
              pushTerm(inner, inner, sourceLabel, `${rawKey}：${inner}`, keyCat);
            } else if (inner && typeof inner === "object" && !Array.isArray(inner)) {
              const rec = inner as Record<string, unknown>;
              const nameVal = rec.name ?? rec.title ?? rec.物品 ?? rec.名称;
              if (typeof nameVal === "string") {
                const desc = Object.entries(rec)
                  .filter(([k, v]) => !k.startsWith("$") && v !== nameVal && v !== null && v !== undefined && v !== "")
                  .map(([k, v]) => `${k}：${String(unwrapMvuTupleValue(v))}`)
                  .join(" · ");
                pushTerm(nameVal, nameVal, sourceLabel, desc || `${rawKey}：${nameVal}`, keyCat);
              }
            }
          }
          continue;
        }
        if (unwrapped && typeof unwrapped === "object" && !Array.isArray(unwrapped)) {
          for (const [itemName, itemVal] of Object.entries(unwrapped as Record<string, unknown>)) {
            if (!itemName || itemName.startsWith("$")) continue;
            const iv = unwrapMvuTupleValue(itemVal);
            const descText =
              typeof iv === "string" || typeof iv === "number" || typeof iv === "boolean"
                ? `${rawKey} · ${itemName}：${String(iv)}`
                : `${rawKey} · ${itemName}`;
            pushTerm(itemName, itemName, sourceLabel, descText, keyCat);
          }
          continue;
        }
      }

      if (unwrapped && typeof unwrapped === "object" && !Array.isArray(unwrapped)) {
        walkStatData(
          unwrapped as Record<string, unknown>,
          ownerPrefix ? `${ownerPrefix} · ${rawKey}` : rawKey,
          depth + 1,
        );
      }
    }
  };

  if (params.statData && typeof params.statData === "object" && !Array.isArray(params.statData)) {
    walkStatData(params.statData, "", 0);
  }

  return out;
}

function getCompiledWorldbookMatcher(
  terms: TheaterWorldbookGlossTerm[],
): CompiledWorldbookGlossMatcher | null {
  if (worldbookMatcherCache.has(terms)) {
    return worldbookMatcherCache.get(terms) ?? null;
  }

  // Deduplicate, ignore regex literals, single-char noise & generic stop-words; prefer longest terms first
  const seen = new Map<string, TheaterWorldbookGlossTerm>();
  for (const item of terms) {
    const t = item.term.trim();
    if (t.length < 2 || t.length > 32) continue;
    if (t.startsWith("/") && t.lastIndexOf("/") > 0) continue;
    const key = t.toLowerCase();
    if (GENERIC_GLOSS_STOPWORDS.has(key)) continue;
    if (!seen.has(key)) {
      seen.set(key, { ...item, term: t });
    }
  }
  const sorted = Array.from(seen.values())
    .sort((a, b) => b.term.length - a.term.length)
    .slice(0, 200);
  if (sorted.length === 0) {
    worldbookMatcherCache.set(terms, null);
    return null;
  }

  const contentKey = sorted
    .map(
      (s) =>
        `${s.term}\0${s.entryName}\0${s.worldbookName}\0${s.content}\0${s.category ?? ""}\0${s.worldbookId ?? ""}\0${s.entryId ?? ""}`,
    )
    .join("\x01");
  const fullCached = getLruEntry(worldbookMatcherContentLru, contentKey);
  if (fullCached) {
    worldbookMatcherCache.set(terms, fullCached);
    return fullCached;
  }

  const patternKey = sorted.map((s) => s.term).join("\0");
  let re = getLruEntry(worldbookRegexPatternLru, patternKey);
  if (!re) {
    re = new RegExp(`(${sorted.map((s) => escapeRegExp(s.term)).join("|")})`, "gi");
    setLruEntry(worldbookRegexPatternLru, patternKey, re, WORLDBOOK_MATCHER_LRU_MAX);
  }

  const lookup = new Map<string, TheaterWorldbookGlossTerm>();
  for (const item of sorted) {
    lookup.set(item.term.toLowerCase(), item);
  }
  const compiled: CompiledWorldbookGlossMatcher = { re, lookup };
  setLruEntry(worldbookMatcherContentLru, contentKey, compiled, WORLDBOOK_MATCHER_LRU_MAX);
  worldbookMatcherCache.set(terms, compiled);
  return compiled;
}

function annotateWorldbookTerms(
  runs: TheaterTextRun[],
  terms: TheaterWorldbookGlossTerm[],
): TheaterTextRun[] {
  if (!terms || terms.length === 0 || runs.length === 0) return runs;
  const compiled = getCompiledWorldbookMatcher(terms);
  if (!compiled) return runs;
  const { re, lookup } = compiled;

  const out: TheaterTextRun[] = [];
  for (const run of runs) {
    if (
      run.isLineBreak ||
      run.code ||
      run.codeBlock ||
      run.isHeadingLine ||
      run.inlineImage ||
      run.scriptCgTag ||
      !run.text ||
      BOX_DRAWING_RE.test(run.text)
    ) {
      out.push(run);
      continue;
    }
    re.lastIndex = 0;
    let lastIndex = 0;
    let match: RegExpExecArray | null;
    let matchedAny = false;
    while ((match = re.exec(run.text)) !== null) {
      const hit = lookup.get(match[0].toLowerCase());
      if (!hit) continue;
      matchedAny = true;
      if (match.index > lastIndex) {
        out.push({ ...run, text: run.text.slice(lastIndex, match.index) });
      }
      out.push({
        ...run,
        text: match[0],
        worldbookGloss: {
          entryName: hit.entryName,
          worldbookName: hit.worldbookName,
          content: hit.content,
          ...(hit.category ? { category: hit.category } : {}),
          ...(hit.worldbookId ? { worldbookId: hit.worldbookId } : {}),
          ...(hit.entryId ? { entryId: hit.entryId } : {}),
        },
      });
      lastIndex = match.index + match[0].length;
    }
    if (!matchedAny) {
      out.push(run);
    } else if (lastIndex < run.text.length) {
      out.push({ ...run, text: run.text.slice(lastIndex) });
    }
  }
  return out;
}

/**
 * In script-style RP paragraphs (`（动作描写）裸台词（动作描写）裸台词`) that contain
 * action parentheticals/italics and NO explicit quoted dialogue, promote the spoken
 * non-action text segments to `dialogue` so character speech stands out cleanly.
 */
function inferDialogueOutsideActions(runs: TheaterTextRun[]): TheaterTextRun[] {
  // Split any run containing `\n` into line-level sub-runs so inference stays paragraph-local
  const lineSplit: TheaterTextRun[] = [];
  for (const run of runs) {
    if (
      run.isLineBreak ||
      run.codeBlock ||
      run.inlineImage ||
      run.scriptCgTag ||
      !run.text.includes("\n")
    ) {
      lineSplit.push(run);
      continue;
    }
    const parts = run.text.split("\n");
    parts.forEach((part, idx) => {
      if (part.length > 0) {
        lineSplit.push({ ...run, text: part });
      }
      if (idx < parts.length - 1) {
        lineSplit.push({
          text: "\n",
          isLineBreak: true,
          ...(run.isBlockquoteLine ? { isBlockquoteLine: true } : {}),
        });
      }
    });
  }

  const out: TheaterTextRun[] = [];
  let para: TheaterTextRun[] = [];

  const flushParagraph = () => {
    if (para.length === 0) return;
    const hasBoxOrCodeBlock = para.some((r) => r.codeBlock || BOX_DRAWING_RE.test(r.text));
    const hasAction = !hasBoxOrCodeBlock && para.some((r) => r.semantic === "action");
    const hasExplicitDialogue = para.some((r) => r.semantic === "dialogue" || r.quote);
    const hasNarrationText = para.some(
      (r) =>
        (!r.semantic || r.semantic === "narration") &&
        !r.code &&
        !r.codeBlock &&
        r.text.trim().length > 0,
    );
    if (hasAction && !hasExplicitDialogue && hasNarrationText) {
      for (const r of para) {
        if ((!r.semantic || r.semantic === "narration") && !r.code && !r.codeBlock && !r.isHeadingLine) {
          out.push({ ...r, semantic: "dialogue", quote: true });
        } else {
          out.push(r);
        }
      }
    } else {
      out.push(...para);
    }
    para = [];
  };

  for (const run of lineSplit) {
    if (run.isLineBreak || run.codeBlock || run.inlineImage || run.scriptCgTag) {
      flushParagraph();
      out.push(run);
    } else {
      para.push(run);
    }
  }
  flushParagraph();
  return out;
}

/**
 * Safely parses SillyTavern prose into flat styled runs:
 * - Strips <script>/<style> blocks entirely
 * - Supports safe inline HTML tags (<font color>, <span style="color:...">, <b>, <i>, <u>, <s>, <br>)
 * - Classifies dialogue (`“”`/`「」`/`""`), actions (`*...*`/`（）`), terms (`『』`),
 *   locations/headers (`【】`), book titles (`《》`), optional script-style action-adjacent
 *   dialogue inference, and active Worldbook terms
 * - Automatically adapts bright colors for readable contrast on sunlit parchment
 */
export function parseTheaterInlineRuns(
  rawText: string,
  options?: {
    worldbookTerms?: TheaterWorldbookGlossTerm[];
    inferActionDialogue?: boolean;
  },
): TheaterTextRun[] {
  if (!rawText) return [];

  // Strip dangerous or non-prose blocks cleanly first, and eliminate leading/trailing blank lines
  // left behind by stripped HTML comments (e.g. `<!-- 推演 ... -->`) or `<script>`/`<style>` tags.
  const sanitized = stripLeakedProtocolTokens(
    rawText
      .replace(/<script\b[^>]*>[\s\S]*?<\/script>/gi, "")
      .replace(/<style\b[^>]*>[\s\S]*?<\/style>/gi, "")
      .replace(/<!--[\s\S]*?-->/g, ""),
  )
    .replace(/\r\n?/g, "\n")
    .replace(/^(?:[ \t]*\n)+/, "")
    .replace(/(?:\n[ \t]*)+$/, "")
    .replace(/\n{3,}/g, "\n\n");

  let runs: TheaterTextRun[] = [];

  const parseProseChunk = (chunk: string) => {
    if (!chunk) return;
    const stack: StyleFrame[] = [];
    // Accept valid XML/custom-element tag names including underscores `_` and hyphens `-`
    // so `<Status_block>`, `<Option_List>`, etc. never leak verbatim as raw ASCII text.
    const tagRegex = /<(\/?)([a-zA-Z][a-zA-Z0-9_-]*)\b([^>]*)>/g;

    let openQuoteCloseChar: string | null = null;
    let crossBoldOpen = false;
    let crossStrikeOpen = false;
    let lineBlockquoteActive = false;

    const currentMergedStyle = (): Omit<TheaterTextRun, "text"> => {
      const merged = mergeStyleFrames(stack);
      return lineBlockquoteActive ? { ...merged, isBlockquoteLine: true } : merged;
    };

    const computeEndsInBlockquoteLine = (seg: string, startedInBq: boolean): boolean => {
      if (seg.endsWith("\n")) return false;
      const lastNl = seg.lastIndexOf("\n");
      const lastLine = lastNl === -1 ? seg : seg.slice(lastNl + 1);
      if (/^[ \t]*>/.test(lastLine)) return true;
      return lastNl === -1 && startedInBq;
    };

    const emitTextSegment = (seg: string, restOfChunk: string) => {
      if (!seg) return;
      let text = seg;
      const hasMoreAfter = restOfChunk.length > 0;

      // Handle cross-HTML-tag `**...**` and `~~...~~` wrappers (e.g. `**加粗<u>下划线</u>文本**`)
      if (crossBoldOpen) {
        const closeIdx = text.indexOf("**");
        if (closeIdx !== -1) {
          const before = text.slice(0, closeIdx);
          if (before) emitTextSegment(before, "");
          crossBoldOpen = false;
          for (let i = stack.length - 1; i >= 0; i--) {
            if (stack[i].tag === "__md_bold") {
              stack.splice(i, 1);
              break;
            }
          }
          emitTextSegment(text.slice(closeIdx + 2), restOfChunk);
          return;
        }
      }
      if (crossStrikeOpen) {
        const closeIdx = text.indexOf("~~");
        if (closeIdx !== -1) {
          const before = text.slice(0, closeIdx);
          if (before) emitTextSegment(before, "");
          crossStrikeOpen = false;
          for (let i = stack.length - 1; i >= 0; i--) {
            if (stack[i].tag === "__md_strike") {
              stack.splice(i, 1);
              break;
            }
          }
          emitTextSegment(text.slice(closeIdx + 2), restOfChunk);
          return;
        }
      }

      // If currently inside a quote that started before an inline HTML tag (`“你好，<font>旅人</font>！”`),
      // keep dialogue semantics active until the matching closing quote arrives.
      if (openQuoteCloseChar !== null) {
        const closeIdx = text.indexOf(openQuoteCloseChar);
        if (closeIdx === -1) {
          tokenizeInsideDialogue(text, currentMergedStyle(), runs);
          lineBlockquoteActive = computeEndsInBlockquoteLine(text, lineBlockquoteActive);
          return;
        }
        const spokenPart = text.slice(0, closeIdx + 1);
        tokenizeInsideDialogue(spokenPart, currentMergedStyle(), runs);
        lineBlockquoteActive = computeEndsInBlockquoteLine(spokenPart, lineBlockquoteActive);
        openQuoteCloseChar = null;
        emitTextSegment(text.slice(closeIdx + 1), restOfChunk);
        return;
      }

      if (hasMoreAfter) {
        // Check for an unclosed `**` or `~~` at/near the end of this segment whose pair sits after a tag
        const boldMatches = text.match(/\*\*/g);
        if (!crossBoldOpen && boldMatches && boldMatches.length % 2 === 1) {
          const lastBold = text.lastIndexOf("**");
          const nextNewline = restOfChunk.indexOf("\n");
          const sameLineRest = nextNewline === -1 ? restOfChunk : restOfChunk.slice(0, nextNewline);
          if (sameLineRest.includes("**")) {
            const before = text.slice(0, lastBold);
            if (before) {
              tokenizeMarkdownSegment(before, currentMergedStyle(), runs);
              lineBlockquoteActive = computeEndsInBlockquoteLine(before, lineBlockquoteActive);
            }
            crossBoldOpen = true;
            stack.push({ tag: "__md_bold", bold: true });
            emitTextSegment(text.slice(lastBold + 2), restOfChunk);
            return;
          }
        }
        const strikeMatches = text.match(/~~/g);
        if (!crossStrikeOpen && strikeMatches && strikeMatches.length % 2 === 1) {
          const lastStrike = text.lastIndexOf("~~");
          const nextNewline = restOfChunk.indexOf("\n");
          const sameLineRest = nextNewline === -1 ? restOfChunk : restOfChunk.slice(0, nextNewline);
          if (sameLineRest.includes("~~")) {
            const before = text.slice(0, lastStrike);
            if (before) {
              tokenizeMarkdownSegment(before, currentMergedStyle(), runs);
              lineBlockquoteActive = computeEndsInBlockquoteLine(before, lineBlockquoteActive);
            }
            crossStrikeOpen = true;
            stack.push({ tag: "__md_strike", strike: true });
            emitTextSegment(text.slice(lastStrike + 2), restOfChunk);
            return;
          }
        }

        // Check for an unclosed dialogue quote (`“` or `「`) crossing into an inline HTML tag
        const nextNewline = restOfChunk.indexOf("\n");
        const sameLineRest = nextNewline === -1 ? restOfChunk : restOfChunk.slice(0, nextNewline);
        const quotePairs: Array<[string, string]> = [
          ["“", "”"],
          ["「", "」"],
        ];
        for (const [openCh, closeCh] of quotePairs) {
          const lastOpen = text.lastIndexOf(openCh);
          const lastClose = text.lastIndexOf(closeCh);
          if (lastOpen > lastClose && sameLineRest.includes(closeCh)) {
            const before = text.slice(0, lastOpen);
            if (before) {
              tokenizeMarkdownSegment(before, currentMergedStyle(), runs);
              lineBlockquoteActive = computeEndsInBlockquoteLine(before, lineBlockquoteActive);
            }
            openQuoteCloseChar = closeCh;
            const afterOpen = text.slice(lastOpen);
            tokenizeInsideDialogue(afterOpen, currentMergedStyle(), runs);
            lineBlockquoteActive = computeEndsInBlockquoteLine(afterOpen, lineBlockquoteActive);
            return;
          }
        }
      }

      tokenizeMarkdownSegment(text, currentMergedStyle(), runs);
      lineBlockquoteActive = computeEndsInBlockquoteLine(text, lineBlockquoteActive);
    };

    let lastIndex = 0;
    let match: RegExpExecArray | null;
    let inRpDepth = 0;
    let inRtDepth = 0;

    while ((match = tagRegex.exec(chunk)) !== null) {
      if (match.index > lastIndex) {
        const between = chunk.slice(lastIndex, match.index);
        if (inRpDepth === 0 && inRtDepth === 0) {
          emitTextSegment(between, chunk.slice(match.index + match[0].length));
        }
      }

      const isClosing = match[1] === "/";
      const tagName = match[2].toLowerCase();
      const attrs = match[3] ?? "";

      if (tagName === "rp") {
        if (!isClosing) inRpDepth += 1;
        else if (inRpDepth > 0) inRpDepth -= 1;
      } else if (tagName === "rt") {
        if (!isClosing) inRtDepth += 1;
        else if (inRtDepth > 0) inRtDepth -= 1;
      } else if (!isClosing && tagName === "br") {
        runs.push({ text: "\n", isLineBreak: true });
        lineBlockquoteActive = false;
      } else if (!isClosing && tagName === "hr") {
        runs.push({ text: "", isHorizontalRule: true });
        lineBlockquoteActive = false;
      } else if (!isClosing && tagName === "img") {
        const srcMatch = attrs.match(/\bsrc\s*=\s*(?:"([^"]+)"|'([^']+)')/i);
        const rawSrc = (srcMatch?.[1] || srcMatch?.[2] || "").trim();
        if (
          rawSrc &&
          !/^(?:javascript|vbscript|data\s*:\s*text\/html)/i.test(rawSrc) &&
          !rawSrc.includes("data:image/removed")
        ) {
          const altMatch = attrs.match(/\balt\s*=\s*(?:"([^"]*)"|'([^']*)')/i);
          runs.push({
            text: "",
            inlineImage: {
              url: rawSrc,
              alt: (altMatch?.[1] || altMatch?.[2] || "").trim(),
            },
          });
        }
      } else if (!isClosing) {
        const frame: StyleFrame = { tag: tagName };
        if (tagName === "b" || tagName === "strong") frame.bold = true;
        else if (tagName === "i" || tagName === "em") frame.italic = true;
        else if (tagName === "s" || tagName === "del" || tagName === "strike") frame.strike = true;
        else if (tagName === "u") frame.underline = true;
        else if (tagName === "q") {
          frame.semantic = "dialogue";
          frame.quote = true;
        }

        const extractedColor = extractColorAttr(attrs);
        if (extractedColor.color) frame.color = extractedColor.color;
        if (extractedColor.rawColor) frame.rawColor = extractedColor.rawColor;

        if (attrs.includes("font-weight") && /bold|[6-9]00/i.test(attrs)) {
          frame.bold = true;
        }
        if (attrs.includes("font-style") && /italic/i.test(attrs)) {
          frame.italic = true;
        }
        if (
          /\bdata-elaina-spoiler\b/i.test(attrs) ||
          (/\bdata-ta-inline-inner\b/i.test(attrs) && !/\bdata-ta-inline-direct\b/i.test(attrs)) ||
          (/\bstyle\s*=\s*["'][^"']*(?:^|;|\s)color\s*:\s*transparent\b[^"']*["']/i.test(attrs) &&
            /\bstyle\s*=\s*["'][^"']*background(?:-color)?\s*:/i.test(attrs))
        ) {
          frame.spoiler = true;
        } else if (/\bdata-ta-inline-direct\b/i.test(attrs)) {
          frame.italic = true;
        }

        if (
          frame.bold ||
          frame.italic ||
          frame.strike ||
          frame.underline ||
          frame.color ||
          frame.quote ||
          frame.spoiler ||
          tagName === "span" ||
          tagName === "font"
        ) {
          stack.push(frame);
        }
      } else {
        // Pop nearest matching tag on closing
        for (let i = stack.length - 1; i >= 0; i--) {
          if (stack[i].tag === tagName) {
            stack.splice(i, 1);
            break;
          }
        }
        if (tagName === "p" || tagName === "div") {
          runs.push({ text: "\n", isLineBreak: true });
          lineBlockquoteActive = false;
        }
      }

      lastIndex = match.index + match[0].length;
    }

    if (lastIndex < chunk.length) {
      emitTextSegment(chunk.slice(lastIndex), "");
    }
  };

  // Isolate triple-backtick fenced blocks (```...```) so monospace/ASCII/box-drawing content
  // never shows raw backticks and never gets mis-styled as dialogue, actions, or worldbook gloss.
  const fenceRe = /```([a-zA-Z0-9_+-]*)[ \t]*\r?\n([\s\S]*?)(?:```|$)/g;
  let cursor = 0;
  let fenceMatch: RegExpExecArray | null;
  while ((fenceMatch = fenceRe.exec(sanitized)) !== null) {
    if (fenceMatch.index > cursor) {
      parseProseChunk(sanitized.slice(cursor, fenceMatch.index));
    }
    const lang = (fenceMatch[1] ?? "").trim();
    const body = (fenceMatch[2] ?? "").replace(/\r?\n$/, "");
    if (body) {
      runs.push({
        text: body,
        codeBlock: true,
        ...(lang ? { codeLang: lang } : {}),
      });
    }
    cursor = fenceMatch.index + fenceMatch[0].length;
  }
  if (cursor < sanitized.length) {
    parseProseChunk(sanitized.slice(cursor));
  }

  // Drop leading/trailing empty line-break runs (e.g. from leading `<br>` or stripped wrappers)
  while (runs.length > 0 && runs[0].isLineBreak) {
    runs.shift();
  }
  while (runs.length > 0 && runs[runs.length - 1].isLineBreak) {
    runs.pop();
  }

  if (options?.inferActionDialogue) {
    runs = inferDialogueOutsideActions(runs);
  }

  if (options?.worldbookTerms && options.worldbookTerms.length > 0) {
    return annotateWorldbookTerms(runs, options.worldbookTerms);
  }
  return runs;
}

function unwrapMvuTupleValue(raw: unknown): unknown {
  if (
    Array.isArray(raw) &&
    raw.length === 2 &&
    typeof raw[1] === "string" &&
    (typeof raw[0] === "number" ||
      typeof raw[0] === "string" ||
      typeof raw[0] === "boolean" ||
      (raw[0] !== null && typeof raw[0] === "object"))
  ) {
    return raw[0];
  }
  return raw;
}
function estimateVisualWidth(text: string): number {
  let width = 0;
  for (const ch of text) {
    width += ch.charCodeAt(0) > 0x7f ? 2 : 1;
  }
  return width;
}

function isCompactMvuBadge(key: string, val: string): boolean {
  if (!val || val.includes("\n")) return false;
  const valWidth = estimateVisualWidth(val);
  const keyWidth = estimateVisualWidth(key);
  return valWidth <= 12 && keyWidth + valWidth <= 22;
}

function formatEpochTimestamp(rawNum: number, key: string): string | null {
  if (!Number.isInteger(rawNum) || rawNum <= 0) return null;
  const isMsEpoch = rawNum >= 1_000_000_000_000 && rawNum <= 4_102_444_800_000;
  const isSecEpoch =
    rawNum >= 946_684_800 &&
    rawNum <= 4_102_444_800 &&
    /时间|time|timestamp|ts\b|date|日期/i.test(key);
  if (!isMsEpoch && !isSecEpoch) return null;
  const ms = isMsEpoch ? rawNum : rawNum * 1000;
  const dt = new Date(ms);
  if (Number.isNaN(dt.getTime())) return null;
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${dt.getFullYear()}-${pad(dt.getMonth() + 1)}-${pad(dt.getDate())} ${pad(dt.getHours())}:${pad(dt.getMinutes())}`;
}

function cleanMvuKeyLabel(rawKey: string): string {
  const stripped = rawKey.replace(/^\d{10,13}[-_]/, "").trim();
  return stripped || rawKey;
}

function trySummarizeMvuEventRecord(
  label: string,
  obj: Record<string, unknown>,
): TheaterStatusField | null {
  const keys = Object.keys(obj).filter((k) => !k.startsWith("$"));
  if (keys.length < 2 || keys.length > 8) return null;
  const descKey = keys.find((k) => /描述|说明|内容|详情|desc|summary|detail/i.test(k));
  const tsKey = keys.find((k) => /时间戳|timestamp|time\b/i.test(k));
  if (!descKey || !tsKey) return null;
  const descVal = unwrapMvuTupleValue(obj[descKey]);
  if (typeof descVal !== "string" || !descVal.trim()) return null;

  const parts: string[] = [];
  const typeKey = keys.find((k) => /类型|分类|type|kind/i.test(k));
  if (typeKey) {
    const tv = unwrapMvuTupleValue(obj[typeKey]);
    if (typeof tv === "string" && tv.trim()) parts.push(`[${tv.trim()}]`);
  }
  parts.push(descVal.trim());
  const deltas: string[] = [];
  for (const k of keys) {
    if (k === descKey || k === tsKey || k === typeKey) continue;
    const v = unwrapMvuTupleValue(obj[k]);
    if (typeof v === "number" && Number.isFinite(v) && v !== 0) {
      deltas.push(`${k}${v > 0 ? `+${v}` : v}`);
    } else if (typeof v === "string" && v.trim()) {
      deltas.push(`${k}:${v.trim()}`);
    }
  }
  if (deltas.length > 0) parts.push(`（${deltas.join("，")}）`);
  const tsRaw = unwrapMvuTupleValue(obj[tsKey]);
  if (typeof tsRaw === "number") {
    const formattedTs = formatEpochTimestamp(tsRaw, tsKey);
    if (formattedTs) parts.push(`· ${formattedTs}`);
  }
  return {
    key: label,
    value: parts.join(" "),
    kind: "text",
    tone: classifyStatusTone(label, parts.join(" ")),
  };
}

function formatMvuScalarField(key: string, val: unknown): TheaterStatusField {
  const unwrapped = unwrapMvuTupleValue(val);
  if (typeof unwrapped === "number" && Number.isFinite(unwrapped)) {
    const epochStr = formatEpochTimestamp(unwrapped, key);
    if (epochStr) {
      return {
        key,
        value: epochStr,
        kind: "badge",
        tone: "gold",
      };
    }
    const strVal = Number.isInteger(unwrapped) ? String(unwrapped) : unwrapped.toFixed(1);
    const isPercentScale = unwrapped >= 0 && unwrapped <= 100;
    return {
      key,
      value: strVal,
      kind: isPercentScale ? "meter" : "badge",
      ...(isPercentScale ? { percent: unwrapped } : {}),
      tone: classifyStatusTone(key, strVal),
    };
  }
  if (typeof unwrapped === "boolean") {
    const strVal = unwrapped ? "是" : "否";
    return {
      key,
      value: strVal,
      kind: "badge",
      tone: unwrapped ? "crimson" : "muted",
    };
  }
  if (typeof unwrapped === "string") {
    const trimmed = unwrapped.trim();
    const fracMatch = trimmed.match(/^(-?\d+(?:\.\d+)?)\s*\/\s*(\d+(?:\.\d+)?)(?:\s*(.*))?$/);
    if (fracMatch) {
      const num = Number(fracMatch[1]);
      const den = Number(fracMatch[2]);
      if (Number.isFinite(num) && Number.isFinite(den) && den > 0) {
        return {
          key,
          value: trimmed,
          kind: "meter",
          percent: Math.max(0, Math.min(100, (num / den) * 100)),
          tone: classifyStatusTone(key, trimmed),
        };
      }
    }
    const pctMatch = trimmed.match(/^(-?\d+(?:\.\d+)?)\s*%$/);
    if (pctMatch) {
      const pct = Number(pctMatch[1]);
      if (Number.isFinite(pct)) {
        return {
          key,
          value: trimmed,
          kind: "meter",
          percent: Math.max(0, Math.min(100, pct)),
          tone: classifyStatusTone(key, trimmed),
        };
      }
    }
    return {
      key,
      value: trimmed || "—",
      kind: isCompactMvuBadge(key, trimmed) ? "badge" : "text",
      tone: classifyStatusTone(key, trimmed),
    };
  }
  if (Array.isArray(unwrapped)) {
    const parts = unwrapped
      .filter((item) => item !== null && item !== undefined && item !== "")
      .map((item) => {
        const inner = unwrapMvuTupleValue(item);
        if (typeof inner === "string" || typeof inner === "number" || typeof inner === "boolean") {
          return String(inner);
        }
        return JSON.stringify(inner);
      });
    const joined = parts.join("、") || "无";
    return {
      key,
      value: joined,
      kind: isCompactMvuBadge(key, joined) ? "badge" : "text",
      tone: classifyStatusTone(key, joined),
    };
  }
  const fallback = unwrapped === null || unwrapped === undefined ? "—" : JSON.stringify(unwrapped);
  return {
    key,
    value: fallback,
    kind: isCompactMvuBadge(key, fallback) ? "badge" : "text",
    tone: classifyStatusTone(key, fallback),
  };
}

function collectMvuFieldsRecursive(
  obj: Record<string, unknown>,
  prefix: string,
  out: TheaterStatusField[],
  depth: number,
): void {
  for (const [rawKey, rawVal] of Object.entries(obj)) {
    if (!rawKey || rawKey.startsWith("$")) continue;
    const cleanKey = cleanMvuKeyLabel(rawKey);
    const label = prefix ? `${prefix} · ${cleanKey}` : cleanKey;
    const unwrapped = unwrapMvuTupleValue(rawVal);
    if (
      unwrapped !== null &&
      typeof unwrapped === "object" &&
      !Array.isArray(unwrapped) &&
      depth < 3
    ) {
      const nested = unwrapped as Record<string, unknown>;
      const validKeys = Object.keys(nested).filter((k) => !k.startsWith("$"));
      if (validKeys.length === 0) continue;
      const summarizedEvent = trySummarizeMvuEventRecord(label, nested);
      if (summarizedEvent) {
        out.push(summarizedEvent);
        continue;
      }
      collectMvuFieldsRecursive(nested, label, out, depth + 1);
    } else {
      out.push(formatMvuScalarField(label, unwrapped));
    }
  }
}

/**
 * Convert an MVU `stat_data` structured JSON tree into native Grimoire `TheaterStatusBlock[]`
 * so every MVU card renders cleanly in the Left-Folio Sunlit Parchment Dossier even without
 * executing custom HTML/JS widgets.
 */
export function convertStatDataToStatusBlocks(
  statData: Record<string, unknown> | null | undefined,
): TheaterStatusBlock[] {
  if (!statData || typeof statData !== "object" || Array.isArray(statData)) {
    return [];
  }
  const blocks: TheaterStatusBlock[] = [];
  const rootFields: TheaterStatusField[] = [];

  for (const [rawKey, rawVal] of Object.entries(statData)) {
    if (!rawKey || rawKey.startsWith("$")) continue;
    const unwrapped = unwrapMvuTupleValue(rawVal);
    if (unwrapped !== null && typeof unwrapped === "object" && !Array.isArray(unwrapped)) {
      const sectionFields: TheaterStatusField[] = [];
      collectMvuFieldsRecursive(unwrapped as Record<string, unknown>, "", sectionFields, 1);
      if (sectionFields.length > 0) {
        blocks.push({
          title: rawKey,
          fields: sectionFields,
        });
      }
    } else {
      rootFields.push(formatMvuScalarField(rawKey, unwrapped));
    }
  }

  if (rootFields.length > 0) {
    blocks.unshift({
      title: "状态总览",
      fields: rootFields,
    });
  }
  return blocks;
}
