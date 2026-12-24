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
}

export interface TheaterInlineBannerBlock {
  id: string;
  label?: string;
  text: string;
}

export interface TheaterDisplayRegexScriptLike {
  id?: string;
  name?: string;
  enabled: boolean;
  findRegex: string;
  replaceString: string;
  placement?: string[];
  markdownOnly?: boolean;
  promptOnly?: boolean;
}

export interface ExtractedTheaterContent {
  prose: string;
  statusBlocks: TheaterStatusBlock[];
  thinkingText?: string;
  nativeSparks?: string[];
  inlineHtmlBlocks?: TheaterInlineHtmlBlock[];
  inlineFoldBlocks?: TheaterInlineFoldBlock[];
  inlineBannerBlocks?: TheaterInlineBannerBlock[];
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
  color?: string;
  isLineBreak?: boolean;
  /** Standalone `【...】` scene/location header line */
  isHeadingLine?: boolean;
  /** Inline story illustration parsed from Markdown `![alt](url)` or bare `<img src="...">` */
  inlineImage?: {
    url: string;
    alt: string;
  };
  /** Matched active Worldbook / session entity for inline tinted underline + hover gloss */
  worldbookGloss?: {
    entryName: string;
    worldbookName: string;
    content: string;
    category?: TheaterGlossCategory;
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

export function isRichLongStatusBlocks(blocks: TheaterStatusBlock[]): boolean {
  if (blocks.length === 0) return false;
  if (blocks.length > 1) return true;
  let totalFields = 0;
  for (const block of blocks) {
    totalFields += block.fields.length;
    for (const field of block.fields) {
      if (field.kind === "text" || field.value.length > 22 || field.value.includes("\n")) {
        return true;
      }
    }
  }
  return totalFields > 10;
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

function unescapeBasicHtmlEntities(input: string): string {
  return input
    .replace(/&lt;/gi, "<")
    .replace(/&gt;/gi, ">")
    .replace(/&quot;/gi, '"')
    .replace(/&#39;|&apos;/gi, "'")
    .replace(/&amp;/gi, "&");
}

/**
 * Mirrors backend `recover_escaped_body_from_thinking_wrapper`: when a model stuffs the entire
 * chapter (`</think_nya>` + `<game_content>` + `<options>`) into the single `think_nya` tool
 * parameter and SPreset `toolCallFormatter` HTML-escapes it, recover the prose even during live
 * streaming so it never dumps into `思绪折页` before finalization.
 */
function recoverEscapedBodyFromThinkingWrapper(rawText: string): string {
  if (!rawText || !rawText.includes("&lt;") || !rawText.includes("<")) {
    return rawText;
  }
  const closedRe =
    /<(think_nya~?|report_nya~?|thinking|thought|think)(?:\s[^>]*)?>([\s\S]*?)<\/\1>(?:\s*<!--\s*<\/think>\s*-->)?/gi;
  const openRe = /<(think_nya~?|report_nya~?|thinking|thought|think)(?:\s[^>]*)?>([\s\S]*)$/i;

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

  const escapedCloseRe = /&lt;\/(?:think_nya~?|report_nya~?|think|thinking|thought)&gt;/gi;
  const escapedBodyOpenRe = /(?:^|\n)[ \t]*&lt;(?:game_content|game|story_body)\b[^&\n]*&gt;/gim;
  const escapedBodyCloseRe = /&lt;\/(?:game_content|game|story_body)&gt;/i;

  const preservedThinking: string[] = [];
  let recoveredEscapedBody: string | null = null;

  for (const inner of blocks) {
    if (recoveredEscapedBody !== null) {
      if (inner.trim()) preservedThinking.push(inner.trim());
      continue;
    }

    let split: [string, string] | null = null;
    escapedCloseRe.lastIndex = 0;
    let m: RegExpExecArray | null;
    while ((m = escapedCloseRe.exec(inner)) !== null) {
      if (m.index > 0 && inner[m.index - 1] === "`") continue;
      const tail = inner.slice(m.index + m[0].length);
      if (tail.trim()) {
        split = [inner.slice(0, m.index), tail];
        break;
      }
    }

    if (!split) {
      escapedBodyOpenRe.lastIndex = 0;
      while ((m = escapedBodyOpenRe.exec(inner)) !== null) {
        const tagOffset = m[0].indexOf("&lt;");
        if (tagOffset < 0) continue;
        const cut = m.index + tagOffset;
        const tail = inner.slice(cut);
        const afterOpen = inner.slice(m.index + m[0].length).trim();
        if (escapedBodyCloseRe.test(tail) || afterOpen.length >= 40) {
          split = [inner.slice(0, cut), tail];
          break;
        }
      }
    }

    if (split) {
      if (split[0].trim()) preservedThinking.push(split[0].trim());
      recoveredEscapedBody = split[1];
    } else if (inner.trim()) {
      preservedThinking.push(inner.trim());
    }
  }

  if (recoveredEscapedBody === null) return rawText;
  const body = unescapeBasicHtmlEntities(recoveredEscapedBody)
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(/<(?:game_content|story_body)\b[^>]*>/gi, "<game>")
    .replace(/<\/(?:game_content|story_body)>/gi, "</game>")
    .trim();
  if (!body) return rawText;

  if (preservedThinking.length === 0) return body;
  return `<think_nya>\n${preservedThinking.join("\n\n")}\n</think_nya>\n${body}`;
}

/**
 * Expands legacy SillyTavern exact angle-bracket macros `<user>` and `<char>` (case-insensitive)
 * without touching HTML tags like `<user-card>` or `<character>`.
 */
export function expandLegacyAngleMacros(
  text: string,
  userName?: string,
  charName?: string,
): string {
  if (!text || !text.includes("<")) return text;
  let out = text;
  const safeUser = (userName ?? "").trim();
  const safeChar = (charName ?? "").trim();
  if (safeUser) {
    out = out.replace(/<user>/gi, () => safeUser);
  }
  if (safeChar) {
    out = out.replace(/<char>/gi, () => safeChar);
  }
  return out;
}

/**
 * Strips raw MVU/GVU variable-update protocol blocks (`<UpdateVariable>`,
 * `<GlobalUpdateVariable_nsfw_body>`, `<*UpdateVariable*>`, `<*update_variable*>`,
 * `<*JSONPatch*>`, self-closing StatusPlaceHolderImpl markers, and unclosed trailing
 * variants during streaming) plus `<cot>` / `<*_cot>` fallback tags so raw variable
 * JSON never leaks into prose.
 */
export function stripRawVariableUpdateBlocks(text: string): string {
  if (!text || !text.includes("<")) return text;
  return text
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
    .replace(/<[A-Za-z0-9_-]*StatusPlaceHolderImpl[A-Za-z0-9_-]*\s*\/?>/gi, "")
    .replace(/<(cot|[A-Za-z0-9_-]+_cot)\b[^>]*>[\s\S]*?<\/\1\s*>/gi, "")
    .replace(/<(?:cot|[A-Za-z0-9_-]+_cot)\b[^>]*>[\s\S]*$/i, "");
}

/**
 * Extracts `<think>`, `<thinking>`, `<thought>`, `<think_nya~?>`, `<report_nya~?>`,
 * `<cot>`, and `<*_cot>` blocks (including unclosed trailing blocks mid-stream)
 * from raw narrative text.
 */
export function extractTheaterThinkingBlocks(rawText: string): {
  prose: string;
  thinkingText?: string;
} {
  if (!rawText) return { prose: "" };
  const chunks: string[] = [];
  let prose = recoverEscapedBodyFromThinkingWrapper(rawText);

  // Closed thinking blocks (standard + preset CoT variants like Meowssiah `<think_nya>` & `<cot>`/`<*_cot>`)
  prose = prose.replace(
    /<(think_nya~?|report_nya~?|thinking|thought|think|cot|[a-zA-Z0-9_-]+_cot)(?:\s[^>]*)?>([\s\S]*?)<\/\1>(?:\s*<!--\s*<\/(?:think|cot)>\s*-->)?/gi,
    (_m, _tag: string, inner: string) => {
      const body = inner.trim();
      if (body) chunks.push(body);
      return "";
    },
  );

  // Unclosed trailing thinking block (streaming or truncated)
  prose = prose.replace(
    /<(think_nya~?|report_nya~?|thinking|thought|think|cot|[a-zA-Z0-9_-]+_cot)(?:\s[^>]*)?>([\s\S]*)$/i,
    (_m, _tag: string, inner: string) => {
      const body = inner.trim();
      if (body) chunks.push(body);
      return "";
    },
  );

  prose = prose.replace(/^(?:[ \t]*\r?\n)+/, "");

  return {
    prose,
    thinkingText: chunks.length > 0 ? chunks.join("\n\n") : undefined,
  };
}

/**
 * Extracts structured continuation sparks/options emitted natively by presets
 * (`<sparks>`, `<options><option>...</option></options>`, `<choices>`, `<suggestions>`).
 */
export function extractTheaterNativeSparks(rawText: string): string[] {
  if (!rawText || !rawText.includes("<")) return [];
  const blockMatch = rawText.match(
    /<(sparks|options|choices|suggestions)\b[^>]*>([\s\S]*?)<\/\1>/i,
  );
  if (!blockMatch) return [];
  const inner = (blockMatch[2] ?? "").trim();
  if (!inner) return [];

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
  const itemRe = /<(option|choice|item)\b[^>]*>([\s\S]*?)<\/\1>/gi;
  let m: RegExpExecArray | null;
  while ((m = itemRe.exec(inner)) !== null) {
    const cleaned = htmlFragmentToCleanText(m[2] ?? "", false);
    if (cleaned) tagged.push(cleaned);
    if (tagged.length >= 4) break;
  }
  if (tagged.length > 0) return tagged;

  return inner
    .split(/\r?\n|\||｜/)
    .map((line) =>
      htmlFragmentToCleanText(line, false)
        .replace(/^[-*•\d]+[.、)\s]+/, "")
        .trim(),
    )
    .filter(Boolean)
    .slice(0, 4);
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

function decodeBasicHtmlEntities(text: string): string {
  return text
    .replace(/&nbsp;/gi, " ")
    .replace(/&lt;/gi, "<")
    .replace(/&gt;/gi, ">")
    .replace(/&quot;/gi, '"')
    .replace(/&#0*39;|&apos;/gi, "'")
    .replace(/&amp;/gi, "&");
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
  out = decodeBasicHtmlEntities(out.replace(/<[^>]+>/g, ""));
  if (preserveNewlines) {
    return out
      .replace(/\r\n?/g, "\n")
      .replace(/[ \t]+\n/g, "\n")
      .replace(/\n{3,}/g, "\n\n")
      .trim();
  }
  return out
    .replace(/\s+/g, " ")
    .replace(/(?:\s*·\s*){2,}/g, " · ")
    .replace(/^·\s*|\s*·$/g, "")
    .trim();
}

const DISPLAY_REGEX_CACHE = new Map<string, RegExp | null>();
const DISPLAY_REGEX_CACHE_MAX = 512;

function parseDisplayJsRegex(raw: string): RegExp | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  if (DISPLAY_REGEX_CACHE.has(trimmed)) {
    const cached = DISPLAY_REGEX_CACHE.get(trimmed) ?? null;
    if (cached) cached.lastIndex = 0;
    return cached;
  }
  let compiled: RegExp | null = null;
  try {
    if (trimmed.startsWith("/")) {
      const lastSlash = trimmed.lastIndexOf("/");
      if (lastSlash > 0) {
        const pattern = trimmed.slice(1, lastSlash);
        const rawFlags = trimmed.slice(lastSlash + 1);
        const validFlags = rawFlags.replace(/[^gimsuyd]/g, "");
        compiled = new RegExp(pattern, validFlags || "g");
      }
    }
    if (!compiled) {
      compiled = new RegExp(trimmed, "g");
    }
  } catch {
    compiled = null;
  }
  if (DISPLAY_REGEX_CACHE.size >= DISPLAY_REGEX_CACHE_MAX) {
    DISPLAY_REGEX_CACHE.clear();
  }
  DISPLAY_REGEX_CACHE.set(trimmed, compiled);
  return compiled;
}

function isFullHtmlDisplayWidget(replaceString: string): boolean {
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

function isStatusWidgetPlaceholderScript(script: TheaterDisplayRegexScriptLike): boolean {
  const combined = `${script.name ?? ""} ${script.findRegex}`.toLowerCase();
  const replLower = (script.replaceString ?? "").toLowerCase();
  const hasHtml =
    isFullHtmlDisplayWidget(script.replaceString) ||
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

/**
 * Evaluates SillyTavern display-side (`markdownOnly` / `ai_output`) regex scripts in the
 * browser's native JS RegExp engine (full ES2018 variable-length lookbehind support).
 * Full HTML/JS widgets (handled separately by sandboxed `<TheaterHtmlWidget>`) have their
 * raw source tags stripped from prose so they never leak as naked protocol markup.
 */
export function applyTheaterDisplayRegexScripts(
  rawText: string,
  scripts?: TheaterDisplayRegexScriptLike[] | null,
): string {
  if (!rawText || !scripts || scripts.length === 0) return rawText;
  let current = rawText;

  for (const script of scripts) {
    if (!script.enabled || !script.findRegex?.trim()) continue;
    if (
      script.placement &&
      script.placement.length > 0 &&
      !script.placement.includes("ai_output")
    ) {
      continue;
    }
    if (script.promptOnly && !script.markdownOnly) continue;

    const re = parseDisplayJsRegex(script.findRegex);
    if (!re) continue;

    try {
      if (isFullHtmlDisplayWidget(script.replaceString) || isStatusWidgetPlaceholderScript(script)) {
        // Strip raw placeholder/control markup from prose; the widget itself renders in `<TheaterHtmlWidget>`
        current = current.replace(re, "");
      } else {
        const replacement = (script.replaceString ?? "").replace(/\{\{match\}\}/gi, "$$&");
        current = current.replace(re, replacement);
      }
    } catch {
      // Ignore malformed runtime replacement gracefully
    }
  }

  return current;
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
): ExtractedTheaterContent {
  if (!rawText) return { prose: "", statusBlocks: [] };
  const statusBlocks: TheaterStatusBlock[] = [];
  const inlineHtmlBlocks: TheaterInlineHtmlBlock[] = [];
  const inlineFoldBlocks: TheaterInlineFoldBlock[] = [];
  const inlineBannerBlocks: TheaterInlineBannerBlock[] = [];

  // Extract thinking blocks & native preset options BEFORE display regexes strip full-HTML widgets
  // (e.g. Meowssiah's `<think_nya>` & `<options>/<summary>/<comment>` regexes) so Grimoire keeps
  // the user's thinking trace, continuation choices, and parchment foldouts intact.
  const preThink = extractTheaterThinkingBlocks(rawText);
  const nativeSparks = extractTheaterNativeSparks(preThink.prose);
  let workingInput = macroNames
    ? expandLegacyAngleMacros(preThink.prose, macroNames.userName, macroNames.charName)
    : preThink.prose;

  if (mode !== "preserve_raw") {
    // Strip raw MVU/GVU variable update blocks & `<cot>`/`<*_cot>` noise cleanly
    workingInput = stripRawVariableUpdateBlocks(workingInput);

    // Unwrap `<game>...</game>` and standalone `<正文>...</正文>` prose wrappers cleanly (preserving inner text).
    workingInput = workingInput
      .replace(/<game\b[^>]*>([\s\S]*?)<\/game>/gi, "$1")
      .replace(/<\/?game\b[^>]*>/gi, "")
      .replace(/<正文\s*>([\s\S]*?)<\/正文\s*>/g, "$1")
      .replace(/<\/?正文\s*>/g, "");

    // Strip `<options>/<choices>/<suggestions>` from Grimoire prose once harvested into `nativeSparks`.
    if (nativeSparks.length > 0) {
      workingInput = workingInput.replace(
        /<(options|choices|suggestions)\b[^>]*>[\s\S]*?<\/\1>/gi,
        "",
      );
    }

    // Fold standalone preset `<summary>...</summary>` (outside `<details>`) and `<comment>...</comment>`
    // into clean Grimoire parchment foldouts before preset HTML-widget regexes delete them.
    workingInput = workingInput.replace(
      /(?<!<details\b[^>]*>\s*)<summary\b[^>]*>([\s\S]*?)<\/summary>/gi,
      (_m, inner: string) => {
        const body = htmlFragmentToCleanText(inner, true);
        if (!body) return "";
        const idx = inlineFoldBlocks.length;
        inlineFoldBlocks.push({
          id: `fold_summary_${idx}`,
          summary: "本幕小结",
          body,
        });
        return `\n\n@@ELAINA_FOLD_BLOCK_${idx}@@\n\n`;
      },
    );
    workingInput = workingInput.replace(
      /<comment\b[^>]*>([\s\S]*?)<\/comment>/gi,
      (_m, inner: string) => {
        const body = htmlFragmentToCleanText(inner, true);
        if (!body) return "";
        const idx = inlineFoldBlocks.length;
        inlineFoldBlocks.push({
          id: `fold_comment_${idx}`,
          summary: "作者附注",
          body,
        });
        return `\n\n@@ELAINA_FOLD_BLOCK_${idx}@@\n\n`;
      },
    );
  }

  // Preserve closed structured JSON protocol blocks as readable parchment foldouts
  // before preset fallback regexes replace them with "unmounted helper" stubs.
  const withJsonPreserved =
    mode === "preserve_raw"
      ? workingInput
      : extractClosedJsonProtocolBlocks(workingInput, inlineFoldBlocks);

  const preprocessed =
    displayRegexScripts && displayRegexScripts.length > 0
      ? applyTheaterDisplayRegexScripts(withJsonPreserved, displayRegexScripts)
      : withJsonPreserved;
  const postThink = extractTheaterThinkingBlocks(preprocessed);
  const combinedThinking = [preThink.thinkingText, postThink.thinkingText]
    .filter((s): s is string => Boolean(s?.trim()))
    .join("\n\n") || undefined;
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
      prose: prose.replace(/\n{3,}/g, "\n\n").trim(),
      statusBlocks: [],
      ...(thinkExtracted.thinkingText ? { thinkingText: thinkExtracted.thinkingText } : {}),
      ...(inlineHtmlBlocks.length > 0 ? { inlineHtmlBlocks } : {}),
    };
  }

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

  // 2. XML-like blocks: <status>...</status>, <stats>...</stats>, <statusbar>...</statusbar>
  prose = prose.replace(
    /<(status|stats|state|statusbar|状态栏)(?:\s[^>]*)?>([\s\S]*?)<\/\1>/gi,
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

  if (mode === "auto") {
    // 3b. HTML <details><summary>...状态...</summary>...</details> status cards
    prose = prose.replace(
      /<details(?:\s[^>]*)?>\s*<summary(?:\s[^>]*)?>([^<]*(?:状态|属性|面板|档案|status|stats)[^<]*)<\/summary>([\s\S]*?)<\/details>/gi,
      (_m, summary: string, inner: string) => {
        const cleanTitle = summary.replace(/<[^>]+>/g, "").trim() || "状态档案";
        const blocks = parseStatusSections(inner, cleanTitle);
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
    prose = prose.replace(
      /(?:^|\n)((?:\|[^\n]+\|\s*\n)(?:\|\s*:?-{2,}:?\s*(?:\|\s*:?-{2,}:?\s*)+\|\s*\n)(?:\|[^\n]+\|\s*\n?){2,})\s*$/g,
      (_m, table: string) => {
        const blocks = parseStatusSections(table, "状态档案");
        if (blocks.length > 0 && blocks.reduce((acc, b) => acc + b.fields.length, 0) >= 2) {
          statusBlocks.push(...blocks);
          return "";
        }
        return _m;
      },
    );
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

  // 6. Generic `<details><summary>...</summary>...</details>` blocks (e.g. preset CoT briefs, records, notes)
  // Discard empty `<details>` shells whose inner status/HTML payload was already extracted earlier.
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

  // 8. Guard against unclosed trailing custom protocol tags truncated mid-stream by upstream
  // content filters or max_tokens (e.g. `<ta_hub>\n{"version":1,...` without `</ta_hub>`).
  prose = prose.replace(
    /(?:^|\n)[ \t]*<([a-zA-Z][a-zA-Z0-9_-]{1,31})(?:\s[^>]*)?>[ \t]*\r?\n?([\s\S]*)$/,
    (fullMatch, tagName: string, body: string) => {
      const lowerTag = tagName.toLowerCase();
      if (STANDARD_INLINE_HTML_TAGS.has(lowerTag)) return fullMatch;
      const trimmedBody = body.trim();
      const looksLikeProtocolTag =
        tagName.includes("_") ||
        /[a-z][A-Z]/.test(tagName) ||
        /^[\[{]/.test(trimmedBody);
      if (!looksLikeProtocolTag) return fullMatch;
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
  };
}

interface StyleFrame {
  tag: string;
  bold?: boolean;
  italic?: boolean;
  strike?: boolean;
  underline?: boolean;
  color?: string;
}

function mergeStyleFrames(stack: StyleFrame[]): Omit<TheaterTextRun, "text"> {
  const out: Omit<TheaterTextRun, "text"> = {};
  for (const frame of stack) {
    if (frame.bold) out.bold = true;
    if (frame.italic) out.italic = true;
    if (frame.strike) out.strike = true;
    if (frame.underline) out.underline = true;
    if (frame.color) out.color = frame.color;
  }
  return out;
}

function extractColorAttr(tagBody: string): string | undefined {
  const styleMatch = tagBody.match(/style\s*=\s*["']([^"']+)["']/i);
  if (styleMatch) {
    const colorProp = styleMatch[1].match(/(?:^|;)\s*color\s*:\s*([^;]+)/i);
    if (colorProp) {
      const adapted = adaptColorForParchment(colorProp[1]);
      if (adapted) return adapted;
    }
  }
  const colorAttr = tagBody.match(/\bcolor\s*=\s*["']?([^"'\s>]+)["']?/i);
  if (colorAttr) {
    return adaptColorForParchment(colorAttr[1]);
  }
  return undefined;
}

function tokenizeInsideDialogue(
  inner: string,
  baseStyle: Omit<TheaterTextRun, "text">,
  out: TheaterTextRun[],
) {
  const innerPattern =
    /(\*\*[^*\n]+?\*\*|__[^_\n]+?__|~~[^~\n]+?~~|`[^`\n]+?`|『[^』\n]+?』|【[^】\n]+?】|《[^》\n]+?》|〈[^〉\n]+?〉)/g;
  let lastIndex = 0;
  let match: RegExpExecArray | null;
  while ((match = innerPattern.exec(inner)) !== null) {
    if (match.index > lastIndex) {
      out.push({
        ...baseStyle,
        quote: true,
        semantic: "dialogue",
        text: inner.slice(lastIndex, match.index),
      });
    }
    const token = match[0];
    if (
      (token.startsWith("**") && token.endsWith("**")) ||
      (token.startsWith("__") && token.endsWith("__"))
    ) {
      out.push({ ...baseStyle, quote: true, semantic: "dialogue", bold: true, text: token.slice(2, -2) });
    } else if (token.startsWith("~~") && token.endsWith("~~")) {
      out.push({ ...baseStyle, quote: true, semantic: "dialogue", strike: true, text: token.slice(2, -2) });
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
  if (lastIndex < inner.length) {
    out.push({
      ...baseStyle,
      quote: true,
      semantic: "dialogue",
      text: inner.slice(lastIndex),
    });
  }
}

function tokenizeMarkdownSegment(
  segment: string,
  baseStyle: Omit<TheaterTextRun, "text">,
  out: TheaterTextRun[],
) {
  // Strip markdown heading hashes at line start cleanly while bolding headings
  const normalized = segment.replace(/(^|\n)#{1,4}\s+([^\n]+)/g, "$1**$2**");

  const pattern =
    /(!\[[^\]]*\]\((?:(?:https?:\/\/|data:image\/|\/|assets\/)[^)\s]+|<?[^()\r\n<>]+?\.(?:png|jpe?g|webp|gif|avif|bmp|svg)(?:\?[^)\s]*)?>?)(?:\s+"[^"]*")?\)|\*\*[^*\n]+?\*\*|__[^_\n]+?__|~~[^~\n]+?~~|`[^`\n]+?`|\*(?!\s)[^*\n]+?(?<!\s)\*|「[^」\n]+?」|“[^”\n]+?”|「(?:[^」“”"\n]|“[^”\n]*”)+?[”"]|“(?:[^”「」"\n]|「[^」\n]*」)+?[」"]|"(?!\s)[^"\n]{2,}?(?<!\s)"|『[^』\n]+?』|【[^】\n]+?】|《[^》\n]+?》|〈[^〉\n]+?〉|（(?:[^（）()\n]|（[^（）\n]*）|\([^()\n]*\)){2,}?）|\((?:[^()\n（）]|（[^（）\n]*）|\([^()\n]*\)){2,}?\))/gi;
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
          text: "",
          inlineImage: {
            url: rawImgUrl,
            alt: (imgMatch?.[1] ?? "").trim(),
          },
        });
      }
    } else if (
      (token.startsWith("**") && token.endsWith("**")) ||
      (token.startsWith("__") && token.endsWith("__"))
    ) {
      out.push({ ...baseStyle, semantic: baseStyle.semantic ?? "narration", bold: true, text: token.slice(2, -2) });
    } else if (token.startsWith("~~") && token.endsWith("~~")) {
      out.push({ ...baseStyle, semantic: baseStyle.semantic ?? "narration", strike: true, text: token.slice(2, -2) });
    } else if (token.startsWith("`") && token.endsWith("`")) {
      out.push({ ...baseStyle, code: true, text: token.slice(1, -1) });
    } else if (token.startsWith("*") && token.endsWith("*")) {
      out.push({ ...baseStyle, semantic: "action", italic: true, text: token.slice(1, -1) });
    } else if (
      (token.startsWith("（") && token.endsWith("）")) ||
      (token.startsWith("(") && token.endsWith(")"))
    ) {
      out.push({ ...baseStyle, semantic: "action", text: token });
    } else if (token.startsWith("『") && token.endsWith("』")) {
      out.push({ ...baseStyle, semantic: "term", text: token });
    } else if (token.startsWith("【") && token.endsWith("】")) {
      // Detect standalone line `【...】` as a scene/location heading banner
      const before = normalized.slice(0, match.index);
      const after = normalized.slice(match.index + token.length);
      const lineStartOk = before.length === 0 || /(?:^|\n)[ \t]*$/.test(before);
      const lineEndOk = after.length === 0 || /^[ \t]*(?:\r?\n|$)/.test(after);
      out.push({
        ...baseStyle,
        semantic: "location",
        isHeadingLine: lineStartOk && lineEndOk && token.length <= 36,
        text: token,
      });
    } else if (
      (token.startsWith("《") && token.endsWith("》")) ||
      (token.startsWith("〈") && token.endsWith("〉"))
    ) {
      out.push({ ...baseStyle, semantic: "bookTitle", text: token });
    } else {
      // Spoken dialogue (`“...”`, `「...」`, `"..."`) — preserve nested terms/locations/bold
      tokenizeInsideDialogue(token, baseStyle, out);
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

function escapeRegExp(str: string): string {
  return str.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

interface CompiledWorldbookGlossMatcher {
  re: RegExp;
  lookup: Map<string, TheaterWorldbookGlossTerm>;
}

const worldbookMatcherCache = new WeakMap<
  TheaterWorldbookGlossTerm[],
  CompiledWorldbookGlossMatcher | null
>();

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

  const lookup = new Map<string, TheaterWorldbookGlossTerm>();
  for (const item of sorted) {
    lookup.set(item.term.toLowerCase(), item);
  }
  const re = new RegExp(`(${sorted.map((s) => escapeRegExp(s.term)).join("|")})`, "gi");
  const compiled = { re, lookup };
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
    if (run.isLineBreak || run.codeBlock || run.inlineImage || !run.text.includes("\n")) {
      lineSplit.push(run);
      continue;
    }
    const parts = run.text.split("\n");
    parts.forEach((part, idx) => {
      if (part.length > 0) {
        lineSplit.push({ ...run, text: part });
      }
      if (idx < parts.length - 1) {
        lineSplit.push({ text: "\n", isLineBreak: true });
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
    if (run.isLineBreak || run.codeBlock || run.inlineImage) {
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
  const sanitized = rawText
    .replace(/<script\b[^>]*>[\s\S]*?<\/script>/gi, "")
    .replace(/<style\b[^>]*>[\s\S]*?<\/style>/gi, "")
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(/\r\n?/g, "\n")
    .replace(/^(?:[ \t]*\n)+/, "")
    .replace(/(?:\n[ \t]*)+$/, "")
    .replace(/\n{3,}/g, "\n\n");

  let runs: TheaterTextRun[] = [];

  const parseProseChunk = (chunk: string) => {
    if (!chunk) return;
    const stack: StyleFrame[] = [];
    const tagRegex = /<(\/?)([a-zA-Z][a-zA-Z0-9]*)\b([^>]*)>/g;

    let lastIndex = 0;
    let match: RegExpExecArray | null;

    while ((match = tagRegex.exec(chunk)) !== null) {
      if (match.index > lastIndex) {
        tokenizeMarkdownSegment(
          chunk.slice(lastIndex, match.index),
          mergeStyleFrames(stack),
          runs,
        );
      }

      const isClosing = match[1] === "/";
      const tagName = match[2].toLowerCase();
      const attrs = match[3] ?? "";

      if (!isClosing && tagName === "br") {
        runs.push({ text: "\n", isLineBreak: true });
      } else if (!isClosing && tagName === "hr") {
        runs.push({ text: "\n", isLineBreak: true });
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

        const color = extractColorAttr(attrs);
        if (color) frame.color = color;

        if (attrs.includes("font-weight") && /bold|[6-9]00/i.test(attrs)) {
          frame.bold = true;
        }
        if (attrs.includes("font-style") && /italic/i.test(attrs)) {
          frame.italic = true;
        }

        if (
          frame.bold ||
          frame.italic ||
          frame.strike ||
          frame.underline ||
          frame.color ||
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
        }
      }

      lastIndex = match.index + match[0].length;
    }

    if (lastIndex < chunk.length) {
      tokenizeMarkdownSegment(chunk.slice(lastIndex), mergeStyleFrames(stack), runs);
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

function formatMvuScalarField(key: string, val: unknown): TheaterStatusField {
  const unwrapped = unwrapMvuTupleValue(val);
  if (typeof unwrapped === "number" && Number.isFinite(unwrapped)) {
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
    const label = prefix ? `${prefix} · ${rawKey}` : rawKey;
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
