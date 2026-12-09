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

export interface ExtractedTheaterContent {
  prose: string;
  statusBlocks: TheaterStatusBlock[];
  thinkingText?: string;
}

export type TheaterRunSemantic =
  | "narration"
  | "dialogue"
  | "action"
  | "term"
  | "location"
  | "bookTitle";

export interface TheaterWorldbookGlossTerm {
  term: string;
  entryName: string;
  worldbookName: string;
  content: string;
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
  /** Matched active Worldbook entry for inline dotted underline + hover gloss */
  worldbookGloss?: {
    entryName: string;
    worldbookName: string;
    content: string;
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

const BOX_DRAWING_RE = /[┌┐└┘├┤┬┴┼─│╔╗╚╝╠╣╦╩╬═║╭╮╰╯━┃]/;
const BOX_DRAWING_GLOBAL_RE = /[┌┐└┘├┤┬┴┼─│╔╗╚╝╠╣╦╩╬═║╭╮╰╯━┃]/g;
const BOX_EDGE_STRIP_RE = /^[┌┐└┘├┤┬┴┼─│╔╗╚╝╠╣╦╩╬═║╭╮╰╯━┃\s]+|[┌┐└┘├┤┬┴┼─│╔╗╚╝╠╣╦╩╬═║╭╮╰╯━┃\s]+$/g;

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
    const startsOrEndsPipe = /^[│┃║]|[│┃║]$/.test(trimmed);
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
    .replace(/^[-•*✦◆▪\s]+/, "")
    .replace(/[*_`~]/g, "")
    .trim();
  const value = rawVal
    .replace(/[*_`~]/g, "")
    .replace(/<[^>]+>/g, "")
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
    const inner = stripBoxLineEdges(trimmed);
    if (!inner || /^[-=─━═_*#~·|]+$/.test(inner)) continue;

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
      const cleanedCont = inner.replace(/[*_`~]/g, "").replace(/<[^>]+>/g, "").trim();
      if (cleanedCont) {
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

/**
 * Extracts `<think>...</think>`, `<thinking>...</thinking>`, and `<thought>...</thought>`
 * blocks (including unclosed trailing blocks mid-stream) from raw narrative text.
 */
export function extractTheaterThinkingBlocks(rawText: string): {
  prose: string;
  thinkingText?: string;
} {
  if (!rawText) return { prose: "" };
  const chunks: string[] = [];
  let prose = rawText;

  // Closed thinking blocks
  prose = prose.replace(
    /<(think|thinking|thought)(?:\s[^>]*)?>([\s\S]*?)<\/\1>/gi,
    (_m, _tag: string, inner: string) => {
      const body = inner.trim();
      if (body) chunks.push(body);
      return "";
    },
  );

  // Unclosed trailing thinking block (streaming or truncated)
  prose = prose.replace(
    /<(think|thinking|thought)(?:\s[^>]*)?>([\s\S]*)$/i,
    (_m, _tag: string, inner: string) => {
      const body = inner.trim();
      if (body) chunks.push(body);
      return "";
    },
  );

  return {
    prose,
    thinkingText: chunks.length > 0 ? chunks.join("\n\n") : undefined,
  };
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

/**
 * Extracts SillyTavern status blocks ([STATUS], <status>, <details> status panels,
 * ```status```, bare fenced Unicode box-drawing / KV blocks, unfenced box frames,
 * Markdown status tables, and 【状态栏】 sections) plus any stray `<think>` CoT blocks.
 */
export function extractTheaterStatusBlocks(
  rawText: string,
  mode: TheaterStatusExtractMode = "auto",
): ExtractedTheaterContent {
  if (!rawText) return { prose: "", statusBlocks: [] };
  const statusBlocks: TheaterStatusBlock[] = [];
  const thinkExtracted = extractTheaterThinkingBlocks(rawText);
  let prose = thinkExtracted.prose;

  if (mode === "preserve_raw") {
    return {
      prose: prose.replace(/\n{3,}/g, "\n\n").trim(),
      statusBlocks: [],
      ...(thinkExtracted.thinkingText ? { thinkingText: thinkExtracted.thinkingText } : {}),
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

  // 3. Fenced markdown code blocks explicitly tagged as status: ```status ... ```
  prose = prose.replace(
    /```(?:status|stats|state|statusbar|状态栏)\s*\r?\n([\s\S]*?)```/gi,
    (_m, inner: string) => {
      const blocks = parseStatusSections(inner, "状态栏");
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

    // 3c. Bare or generic fenced code blocks containing box-drawing frames or dense KV status sheets
    prose = prose.replace(
      /```(?:text|txt|plain|markdown|md|yaml|ascii)?[ \t]*\r?\n([\s\S]*?)(?:```|$)/gi,
      (_m, inner: string) => {
        if (!looksLikeStatusPanelBody(inner)) return _m;
        const blocks = parseStatusSections(inner, "状态档案");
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

  prose = prose.replace(/\n{3,}/g, "\n\n").trim();
  return {
    prose,
    statusBlocks,
    ...(thinkExtracted.thinkingText ? { thinkingText: thinkExtracted.thinkingText } : {}),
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
    /(\*\*[^*\n]+?\*\*|__[^_\n]+?__|~~[^~\n]+?~~|`[^`\n]+?`|\*(?!\s)[^*\n]+?(?<!\s)\*|「[^」\n]+?」|“[^”\n]+?”|"(?!\s)[^"\n]{2,}?(?<!\s)"|『[^』\n]+?』|【[^】\n]+?】|《[^》\n]+?》|〈[^〉\n]+?〉|（(?:[^（）()\n]|（[^（）\n]*）|\([^()\n]*\)){2,}?）|\((?:[^()\n（）]|（[^（）\n]*）|\([^()\n]*\)){2,}?\))/g;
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
    if (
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

function getCompiledWorldbookMatcher(
  terms: TheaterWorldbookGlossTerm[],
): CompiledWorldbookGlossMatcher | null {
  if (worldbookMatcherCache.has(terms)) {
    return worldbookMatcherCache.get(terms) ?? null;
  }

  // Deduplicate, ignore regex literals & single-char noise, prefer longest terms first
  const seen = new Map<string, TheaterWorldbookGlossTerm>();
  for (const item of terms) {
    const t = item.term.trim();
    if (t.length < 2 || t.length > 32) continue;
    if (t.startsWith("/") && t.lastIndexOf("/") > 0) continue;
    const key = t.toLowerCase();
    if (!seen.has(key)) {
      seen.set(key, { ...item, term: t });
    }
  }
  const sorted = Array.from(seen.values())
    .sort((a, b) => b.term.length - a.term.length)
    .slice(0, 80);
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
    if (run.isLineBreak || run.codeBlock || !run.text.includes("\n")) {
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
    if (run.isLineBreak || run.codeBlock) {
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

  // Strip dangerous or non-prose blocks cleanly first
  const sanitized = rawText
    .replace(/<script\b[^>]*>[\s\S]*?<\/script>/gi, "")
    .replace(/<style\b[^>]*>[\s\S]*?<\/style>/gi, "")
    .replace(/<!--[\s\S]*?-->/g, "");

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

  if (options?.inferActionDialogue) {
    runs = inferDialogueOutsideActions(runs);
  }

  if (options?.worldbookTerms && options.worldbookTerms.length > 0) {
    return annotateWorldbookTerms(runs, options.worldbookTerms);
  }
  return runs;
}
