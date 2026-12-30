/**
 * Single headless `CanonicalTheaterTurn` IR & unified turn pipeline for both
 * Grimoire (`pipeline: "grimoire"`) and TavernCompat (`pipeline: "tavern_compat"`).
 *
 * Runs ONCE per turn to compute:
 * - `thinkingText` + `hasPresetManagedThinkingUi`
 * - Unified `nativeSparks` (incl. Ny-Gemini `<small>` with `tips:` stripped)
 * - Unified `unwrapCustomXmlWrapperTags` & `stripUnclosedStreamingBlocks`
 * - Single cached display regex execution (`"strip"` for Grimoire, `"capture"` for TavernCompat)
 * - Strictly `heuristicStatusExtraction: false` in `tavern_compat`
 * - Strictly `runDisplayRegexes: false` & 0 iframes during `tavern_compat` live streaming
 * - Precomputed `readableParagraphs: string[]` in exact 1-to-1 order with rendered prose blocks
 *   (single source of truth for TTS reader & inline CG matching)
 * - Unified `cleanTextForSpeech` and lossless `splitGrimoireEditWrapper` (`editSpan`).
 */

import {
  convertStatDataToStatusBlocks,
  dedupePresetMetaNotes,
  expandLegacyAngleMacros,
  extractPresetMetaDetailsFromText,
  extractTheaterNativeSparks,
  extractTheaterStatusBlocks,
  extractTheaterThinkingBlocks,
  isPresetMetaPlaceholderBody,
  stripLeakedProtocolTokens,
  stripRawVariableUpdateBlocks,
  stripScriptCgTags,
  type ExtractedTheaterContent,
  type TheaterInlineBannerBlock,
  type TheaterInlineFoldBlock,
  type TheaterPresetMetaKind,
  type TheaterPresetMetaNote,
  type TheaterStatusBlock,
  type TheaterStatusExtractMode,
} from "../theaterRichText";
export type { TheaterPresetMetaKind, TheaterPresetMetaNote };
import {
  dedupeStatusWidgets,
  expandNestedWidgetSentinels,
  expandStatDataMacroStrings,
  findBalancedBlockEnd,
  isHtmlUiString,
  isPureStylesheetFragment,
  isStaticLightHtmlMarkup,
  normalizeStaticLightHtmlFragment,
  runTheaterDisplayRegexScripts,
  splitTavernProseAndHtmlSegments,
  splitTavernProseParagraphs,
  TAVERN_WIDGET_SENTINEL_PREFIX,
  TAVERN_WIDGET_SENTINEL_RE,
  type CapturedTheaterHtmlWidget,
  type RunTheaterDisplayRegexResult,
  type TheaterDisplayRegexMacroNames,
  type TheaterDisplayRegexScriptLike,
} from "./theaterDisplayRegex";

export type TheaterRenderPipelineMode = "grimoire" | "tavern_compat";

export interface CanonicalTheaterEditSpan {
  prose: string;
  prefix: string;
  suffix: string;
}

export interface CanonicalTheaterBeatInput {
  sequence: number;
  speakerId?: string;
  displayText: string;
}

export type CanonicalTheaterBlock =
  | {
      kind: "prose";
      /** Ordered plain-prose paragraphs aligned 1-to-1 with `readableParagraphs`. */
      paragraphs: string[];
      /** Starting index in `CanonicalTheaterTurn.readableParagraphs` (`data-reader-para`). */
      firstParagraphIndex: number;
      /** Optional Grimoire beat metadata for multi-beat Director turns. */
      beatIndex?: number;
      beatSequence?: number;
      speakerId?: string;
      isLastChunkOfBeat?: boolean;
    }
  | {
      kind: "fold";
      block: TheaterInlineFoldBlock;
      beatSequence?: number;
    }
  | {
      kind: "banner";
      block: TheaterInlineBannerBlock;
      beatSequence?: number;
    }
  | {
      kind: "light_html";
      html: string;
      isBlockHtml: boolean;
    }
  | {
      kind: "widget";
      widget: CapturedTheaterHtmlWidget;
    };

export interface CanonicalTheaterStatusModel {
  mvuBlocks: TheaterStatusBlock[];
  /** Strictly `[]` in `tavern_compat` (Hard Invariant #1: zero heuristic status disassembly). */
  heuristicBlocks: TheaterStatusBlock[];
  /** Effective parchment dossier blocks (`mvuBlocks` if present, else `heuristicBlocks`). */
  effectiveBlocks: TheaterStatusBlock[];
  totalFields: number;
  /** Card HTML status widgets (`tavern_compat` finalized only; always `[]` in `grimoire` or streaming). */
  htmlWidgets: CapturedTheaterHtmlWidget[];
  /** True when turn > 0 has MVU `statData` carried forward without an `<UpdateVariable>` block in `rawSource`. */
  staleMvu: boolean;
}

export interface TavernCompatPageProjection {
  prose: string;
  thinkingText?: string;
  nativeSparks?: string[];
  blocks: Array<
    | { kind: "prose"; text: string }
    | { kind: "widget"; widget: CapturedTheaterHtmlWidget }
  >;
  inlineWidgets: CapturedTheaterHtmlWidget[];
  statusWidgets: CapturedTheaterHtmlWidget[];
  sharedStyles?: string[];
  presetMetaNotes?: TheaterPresetMetaNote[];
}

export interface CanonicalTheaterTurnInput {
  pipeline: TheaterRenderPipelineMode;
  /** Full raw model output for this turn (canonical source of truth). */
  rawSource: string;
  /** Optional revealed beats (used by Grimoire for multi-beat turns and speaker labels). */
  beats?: CanonicalTheaterBeatInput[];
  /** Optional external/saved/streaming thinking trace to merge ahead of inline `<think>` blocks. */
  externalThinkingText?: string | null;
  /** Display regex scripts (already `presetHtmlSkinMode`-filtered for `tavern_compat` when applicable). */
  scripts?: TheaterDisplayRegexScriptLike[] | null;
  /** Active branch MVU `statData` snapshot. */
  statData?: Record<string, unknown> | null;
  /** Grimoire status extraction mode (ignored in `tavern_compat`). */
  statusExtractMode?: TheaterStatusExtractMode;
  /** Floor depth from newest turn (`0` = latest, `>= 1` = historical). */
  floorDepth?: number;
  /** True while tokens are actively streaming for this turn. */
  isStreaming?: boolean;
  /** Active persona (`{{user}}`) and character (`{{char}}`) names. */
  macroNames?: TheaterDisplayRegexMacroNames;
  charName?: string;
  userName?: string;
  /** Message ordinal (`> 0` for non-opening turns) for stale-MVU detection. */
  currentMessageId?: number;
  /** Optional display source fallback used when computing `editSpan`. */
  displaySourceForEdit?: string;
}

export interface CanonicalTheaterTurn {
  pipeline: TheaterRenderPipelineMode;
  isStreaming: boolean;
  /** Combined clean prose string. */
  prose: string;
  /** Ordered block stream for both Grimoire and TavernCompat skins. */
  blocks: CanonicalTheaterBlock[];
  /**
   * Single source of truth for TTS reader (`useTheaterReader`) and inline CG matching
   * (`matchInlineIllustrationsToParagraphs`), precomputed ONCE in exact 1-to-1 order
   * with rendered prose paragraphs (`data-reader-para`).
   */
  readableParagraphs: string[];
  /** Extracted thinking / CoT text (computed once per turn). */
  thinkingText?: string;
  /** True in `tavern_compat` when a preset/card already renders its own thinking UI. */
  hasPresetManagedThinkingUi: boolean;
  /** Unified native continuation sparks/options (incl. Ny-Gemini `<small>` w/ `tips:` stripped). */
  nativeSparks: string[];
  /** Inline card HTML widgets (`tavern_compat` finalized only; always `[]` in `grimoire` or streaming). */
  inlineWidgets: CapturedTheaterHtmlWidget[];
  /** Card HTML status widgets (`tavern_compat` finalized only; always `[]` in `grimoire` or streaming). */
  statusWidgets: CapturedTheaterHtmlWidget[];
  /** Hoisted shared `<style>` CSS sheets (`tavern_compat` finalized only). */
  sharedStyles: string[];
  /** Unified cross-preset auxiliary notes rendered in the quiet Preset Meta Rail. */
  presetMetaNotes: TheaterPresetMetaNote[];
  /** Unified status state across MVU, Grimoire heuristic blocks, and TavernCompat HTML status widgets. */
  status: CanonicalTheaterStatusModel;
  /** Lossless wrapper span for inline prose editing ("润色"), or `null` when raw edit applies. */
  editSpan: CanonicalTheaterEditSpan | null;
  /** Legacy compatibility projection for `prepareTavernCompatPageContent` facade. */
  tavernCompatPage?: TavernCompatPageProjection;
  /** Per-beat extracted payloads when built in Grimoire mode. */
  grimoireBeats?: Array<{
    sequence: number;
    speakerId?: string;
    extracted: ExtractedTheaterContent;
  }>;
}

// ── Unified XML Wrapper Unwrapping & Streaming Hold ─────────────────────────────────────────

const STANDARD_HTML_TAGS = new Set([
  "a", "abbr", "address", "area", "article", "aside", "audio", "b", "base", "bdi", "bdo",
  "blockquote", "body", "br", "button", "canvas", "caption", "cite", "code", "col", "colgroup",
  "data", "datalist", "dd", "del", "details", "dfn", "dialog", "div", "dl", "dt", "em", "embed",
  "fieldset", "figcaption", "figure", "footer", "form", "h1", "h2", "h3", "h4", "h5", "h6",
  "head", "header", "hgroup", "hr", "html", "i", "iframe", "img", "input", "ins", "kbd", "label",
  "legend", "li", "link", "main", "map", "mark", "menu", "meta", "meter", "nav", "noscript",
  "object", "ol", "optgroup", "option", "output", "p", "param", "picture", "pre", "progress",
  "q", "rp", "rt", "ruby", "s", "samp", "script", "search", "section", "select", "slot", "small",
  "source", "span", "strong", "style", "sub", "summary", "sup", "svg", "table", "tbody", "td",
  "template", "textarea", "tfoot", "th", "thead", "time", "title", "tr", "track", "u", "ul",
  "var", "video", "wbr", "font", "center", "strike",
]);

/**
 * Unified custom XML wrapper unwrapper for prose containers (`<game>`, `<game_content>`,
 * `<maintext>`, `<story_body>`, `<gametxt>`, `<正文>`), optional status wrappers
 * (`<Status_block>`, `<status_bar>`, `<status_panel>`), and custom underscore XML tags
 * (`<Option_List>`, `<Scene_Info>`) while preserving standard HTML & hyphenated web components.
 */
export function unwrapCustomXmlWrapperTags(
  text: string,
  options?: {
    unwrapStatusWrappers?: boolean;
    unwrapUnderscoreTags?: boolean;
  },
): string {
  if (!text || !text.includes("<")) return text;
  const unwrapStatusWrappers = options?.unwrapStatusWrappers !== false;
  const unwrapUnderscoreTags = options?.unwrapUnderscoreTags !== false;

  let out = text
    .replace(/<(game|game_content|maintext|story_body|gametxt)\b[^>]*>([\s\S]*?)<\/\1\s*>/gi, "$2")
    .replace(/<\/?(?:game|game_content|maintext|story_body|gametxt)\b[^>]*>/gi, "")
    .replace(/<正文\s*>([\s\S]*?)<\/正文\s*>/g, "$1")
    .replace(/<\/?正文\s*>/g, "");

  if (unwrapStatusWrappers) {
    out = out
      .replace(/<(Status_block|status_block|status_bar|status_panel)\b[^>]*>([\s\S]*?)<\/\1\s*>/gi, "$2")
      .replace(/<\/?(?:Status_block|status_block|status_bar|status_panel)\b[^>]*>/gi, "");
  }

  if (unwrapUnderscoreTags) {
    out = out.replace(
      /<(\/?)([A-Za-z][A-Za-z0-9-]*_[A-Za-z0-9_-]*)\b[^>]*>/g,
      (fullMatch, _slash: string, tagName: string) => {
        if (STANDARD_HTML_TAGS.has(tagName.toLowerCase())) return fullMatch;
        return "";
      },
    );
  }

  return out;
}

const STREAM_HOLD_TAG_RE =
  /<(ta_plan|tw_plan|recorder_thinking|options|option_list|options_list|action_options|action_list|choices|choice_list|suggestions|ta_choices|tw_choices|sparks|summary|comment|small|clock|scene_time|mind_log|mind_veil|mind|ta_hub|tw_hub|ta_record|tw_record|ta_status|tw_status|status_bar|status_panel|status_block|ta_npc_inner|tw_npc_inner|ta_inner|tw_inner|tp|details|disclaimer|appendix)\b[^>]*>/gi;

/**
 * Unified live-streaming unclosed-tag hold for both Grimoire and TavernCompat:
 * quietly holds any trailing unclosed preset protocol, options, summary, comment, clock,
 * status, or inner-thought tag (plus half-typed `<tag` prefixes) so raw XML/JSON fragments
 * never flash into prose mid-stream.
 */
export function stripUnclosedStreamingBlocks(text: string): string {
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

// ── Unified Speech Cleaner ──────────────────────────────────────────────────────────────────

function decodeBasicHtmlEntities(text: string): string {
  return text
    .replace(/&nbsp;/gi, " ")
    .replace(/&lt;/gi, "<")
    .replace(/&gt;/gi, ">")
    .replace(/&quot;/gi, '"')
    .replace(/&#0*39;|&apos;/gi, "'")
    .replace(/&amp;/gi, "&");
}

/**
 * Single unified speech / plain-text cleaner shared by TTS chunking (`theaterReadingSegments.ts`),
 * voice casting (`theaterVoiceCasting.ts`), and protocol sanitization (`theaterProtocolSanitizer.ts`).
 *
 * Strips thinking blocks, MVU/protocol tokens, `[cg:...]` gallery tags, HTML comments/tags/details,
 * Markdown images/fences/emphasis, and decorative dividers while decoding HTML entities.
 */
export function cleanTextForSpeech(
  raw: string,
  options?: { preserveParagraphBreaks?: boolean },
): string {
  if (!raw) return "";
  const { prose } = extractTheaterThinkingBlocks(raw);
  let text = stripScriptCgTags(stripRawVariableUpdateBlocks(prose));

  text = text
    .replace(/<!--[\s\S]*?-->/g, " ")
    .replace(/<(style|script|details)\b[^>]*>[\s\S]*?<\/\1>/gi, " ")
    .replace(/<br\s*\/?>/gi, "\n")
    .replace(/<\/?(?:p|div|li|blockquote|h[1-6]|tr)\b[^>]*>/gi, "\n")
    .replace(/<[^>]+>/g, "");

  text = text
    .replace(/!\[[^\]]*\]\([^)]+\)/g, " ")
    .replace(/\[([^\]]+)\]\([^)]+\)/g, "$1")
    .replace(/```[\s\S]*?```/g, " ")
    .replace(/^\s{0,3}(?:#{1,6}|>+)\s+/gm, "")
    .replace(/(\*\*\*|\*\*|__|~~|`)/g, "")
    .replace(
      /(^|[\s\u4E00-\u9FFF，。！？、；：“”「」『』（）()])\*([^*\n]+)\*(?=$|[\s\u4E00-\u9FFF，。！？、；：“”「」『』（）()])/g,
      "$1$2",
    );

  text = decodeBasicHtmlEntities(text);

  text = text
    .replace(/^[ \t]*(?:[-_*=—━─·•✦❖◈◆◇★☆]{3,})[ \t]*$/gm, " ")
    .replace(/[✦❖◈◆◇★☆•▪▫◦]/g, " ");

  text = text.replace(/\r\n?/g, "\n").replace(/[ \t]+/g, " ");
  if (options?.preserveParagraphBreaks) {
    return text.replace(/\n{3,}/g, "\n\n").trim();
  }
  return text.replace(/\n+/g, " ").trim();
}

// ── Unified Inline Prose Edit Wrapper (`splitGrimoireEditWrapper`) ──────────────────────────

const TRAILING_PROTOCOL_BLOCK_RE =
  /^(?:\s*<(options?|summary|comment|ta_choices|action_options|ta_hub|UpdateVariable|StatusPlaceHolderImpl)\b[^>]*>[\s\S]*?<\/\1\s*>|\s*<\/(?:recorder_output|content|response)\s*>|\s*<!--[\s\S]*?-->)*\s*$/i;

function isTagOnlyLeadingPrefix(text: string): boolean {
  if (!text.trim()) return true;
  const stripped = text
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(
      /<(think|thinking|thought|think_nya|recorder_thinking|reasoning)\b[^>]*>[\s\S]*?<\/\1\s*>/gi,
      "",
    )
    .replace(/<\/?[A-Za-z][A-Za-z0-9_-]*(?:\s+[^>]*)?\/?>/g, "");
  return stripped.trim().length === 0;
}

function isProtocolOnlyTrailingSuffix(text: string): boolean {
  if (!text.trim()) return true;
  if (TRAILING_PROTOCOL_BLOCK_RE.test(text)) return true;
  const stripped = text
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(/<([A-Za-z][A-Za-z0-9_-]*)\b[^>]*>[\s\S]*?<\/\1\s*>/g, "")
    .replace(/<\/[A-Za-z][A-Za-z0-9_-]*\s*>/g, "");
  return stripped.trim().length === 0;
}

/**
 * Extracts clean inner prose for inline editing ("润色") when a turn uses `<game>` /
 * `<game_content>` / `<gametxt>` wrappers and/or trailing `<options>` / `<summary>` /
 * `<comment>` protocol blocks, returning surrounding prefix/suffix so saving re-wraps
 * cleanly without exposing raw tags or destroying `raw_output` metadata.
 */
export function splitGrimoireEditWrapper(
  displaySource: string,
  rawSource?: string | null,
): CanonicalTheaterEditSpan | null {
  const candidates = [displaySource];
  if (rawSource && rawSource.trim().length > 0 && rawSource !== displaySource) {
    candidates.push(rawSource);
  }

  for (const text of candidates) {
    const match = text.match(
      /^([\s\S]*?)(<(game|game_content|gametxt)\b[^>]*>[ \t]*\r?\n?)([\s\S]*?)(\r?\n?[ \t]*<\/\3\s*>)([\s\S]*)$/i,
    );
    if (match) {
      const [, leading, openTag, tagName, inner, closeTag, trailing] = match;
      const nestedLeadingRe = new RegExp(`^(?:<${tagName}\\b[^>]*>[ \\t]*\\r?\\n?)+`, "i");
      const cleanInner = inner.trim().replace(nestedLeadingRe, "").trim();
      if (
        cleanInner.length > 0 &&
        isTagOnlyLeadingPrefix(leading) &&
        isProtocolOnlyTrailingSuffix(trailing)
      ) {
        return {
          prose: cleanInner,
          prefix: `${leading}${openTag}`,
          suffix: `${closeTag}${trailing}`,
        };
      }
    }
  }

  const trailingMatch = displaySource.match(
    /^([\s\S]*?)(\r?\n\s*<(?:options?|summary|comment)\b[^>]*>[\s\S]*)$/i,
  );
  if (trailingMatch) {
    const [, before, trailing] = trailingMatch;
    if (before.trim().length > 0 && TRAILING_PROTOCOL_BLOCK_RE.test(trailing)) {
      return {
        prose: before.trim(),
        prefix: "",
        suffix: trailing,
      };
    }
  }

  return null;
}

// ── TavernCompat Helpers ────────────────────────────────────────────────────────────────────

const UNMATCHED_OPTION_LIST_STRIP_RE =
  /<(option_list|options_list|choice_list|action_list|action_options)\b[^>]*>[\s\S]*?<\/\1\s*>/gi;

const HARVESTED_OPTIONS_STRIP_RE =
  /<(options|choices|sparks|suggestions|ta_choices|tw_choices)\b[^>]*>[\s\S]*?<\/\1\s*>/gi;

const NY_GEMINI_SMALL_OPTIONS_STRIP_RE =
  /<small\b[^>]*>[\s\S]*?1\uFE0F?\u20E3[\s\S]*?2\uFE0F?\u20E3[\s\S]*?<\/small>/gi;

const STREAMING_STRIP_CLOSED_OR_UNCLOSED_BLOCKS_RE =
  /<(option_list|options_list|choice_list|action_list|action_options|options|choices|sparks|suggestions|ta_choices|tw_choices|status_bar|status_panel)\b[^>]*>[\s\S]*?(?:<\/\1\s*>|$)/gi;

function stripRawMvuProtocolTagsForTavern(text: string): string {
  return unwrapCustomXmlWrapperTags(
    stripLeakedProtocolTokens(stripRawVariableUpdateBlocks(text)).replace(
      /<!--[\s\S]*?-->/g,
      "",
    ),
    { unwrapStatusWrappers: true, unwrapUnderscoreTags: true },
  )
    .replace(/\r\n?/g, "\n")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
}

function extractRawEmbeddedHtmlBlocks(
  text: string,
  inlineWidgets: CapturedTheaterHtmlWidget[],
  consumedSlots: Set<number>,
): string {
  let working = text;
  let embeddedIndex = 0;

  const pushEmbedded = (idPrefix: string, name: string, trimmed: string): string => {
    embeddedIndex += 1;
    const expanded = expandNestedWidgetSentinels(trimmed, inlineWidgets, consumedSlots);
    const isStatic = isStaticLightHtmlMarkup(expanded);
    const finalHtml = isStatic ? normalizeStaticLightHtmlFragment(expanded) : expanded;
    const slotIdx = inlineWidgets.length;
    inlineWidgets.push({
      id: `${idPrefix}_${embeddedIndex}`,
      name,
      html: finalHtml,
      isStatusWidget: false,
      isStaticLightHtml: isStatic,
    });
    return `\n\n${TAVERN_WIDGET_SENTINEL_PREFIX}${slotIdx}@@\n\n`;
  };

  // 1. Fenced ```html / ```htm / ```xml (or bare ```) interactive HTML blocks embedded
  //    directly in card prose/firstMes. For bare/xml fences (no explicit `html`/`htm` tag),
  //    require the trimmed inner body to start with an HTML document/UI root tag so ordinary
  //    markdown code blocks remain untouched.
  working = working.replace(
    /```(html|htm|xml)?[ \t]*\r?\n([\s\S]*?)\r?\n?```/gi,
    (full, lang: string | undefined, body: string) => {
      const trimmed = body.trim();
      if (!trimmed || !isHtmlUiString(trimmed)) return full;
      const hasExplicitHtmlTag = Boolean(lang && /^(?:html|htm)$/i.test(lang));
      if (
        !hasExplicitHtmlTag &&
        !/^<(?:!doctype|html|style|script|div|section|table)\b/i.test(trimmed)
      ) {
        return full;
      }
      return pushEmbedded("raw_fenced", "卡内 HTML 面板", trimmed);
    },
  );

  // 2. Full standalone HTML documents embedded directly without markdown fencing.
  working = working.replace(/(?:<!doctype\s+html[^>]*>\s*)?<html\b[\s\S]*?<\/html>/gi, (match) => {
    const trimmed = match.trim();
    if (!trimmed) return "";
    return pushEmbedded("raw_doc", "卡内原版页面", trimmed);
  });

  // 3. Unfenced `<style>...</style>` + block HTML/JS fragments OR bare `<script>...</script>`
  // embedded directly in card content. Run per non-sentinel slice so earlier regex widgets
  // NEVER disable raw `<style>`/`<script>` extraction on remaining prose.
  const extractUnfencedStyledOrScriptSlice = (slice: string): string => {
    const hasStyleWithBlock =
      /<style[\s>][\s\S]*?<\/style\s*>/i.test(slice) &&
      /(?:<(?:div|section|table|main|article|form|button|details)\b|<script[\s>])/i.test(slice);
    const hasBareScript = /<script[\s>][\s\S]*?<\/script\s*>/i.test(slice);
    if (!hasStyleWithBlock && !hasBareScript) {
      return slice;
    }

    const segments = splitTavernProseAndHtmlSegments(slice);
    const hasPlainProse = segments.some(
      (seg) =>
        seg.kind === "prose" &&
        seg.text.replace(/<script[\s>][\s\S]*?<\/script\s*>/gi, "").trim().length > 0,
    );
    if (!hasPlainProse) {
      const trimmed = slice.trim();
      return trimmed ? pushEmbedded("raw_styled", "卡内交互排版", trimmed) : slice;
    }

    const rebuiltParts: string[] = [];
    let pendingStyle = "";
    for (let i = 0; i < segments.length; i++) {
      const seg = segments[i];
      if (seg.kind === "html") {
        const segText = seg.text.trim();
        if (isPureStylesheetFragment(segText)) {
          pendingStyle = pendingStyle ? `${pendingStyle}\n${segText}` : segText;
          continue;
        }
        let combined = pendingStyle ? `${pendingStyle}\n${segText}` : segText;
        pendingStyle = "";
        const nextSeg = segments[i + 1];
        if (
          nextSeg &&
          nextSeg.kind === "prose" &&
          /^\s*<script[\s>][\s\S]*<\/script\s*>\s*$/i.test(nextSeg.text)
        ) {
          combined = `${combined}\n${nextSeg.text.trim()}`;
          i += 1;
        }
        if (/<style[\s>]|<script[\s>]/i.test(combined)) {
          rebuiltParts.push(pushEmbedded("raw_styled", "卡内交互排版", combined));
        } else {
          rebuiltParts.push(combined);
        }
      } else if (/<script[\s>][\s\S]*?<\/script\s*>/i.test(seg.text)) {
        const replaced = seg.text.replace(
          /<script[\s>][\s\S]*?<\/script\s*>/gi,
          (scriptBlock) => {
            const combined = pendingStyle ? `${pendingStyle}\n${scriptBlock}` : scriptBlock;
            pendingStyle = "";
            return pushEmbedded("raw_script", "卡内交互脚本", combined);
          },
        );
        if (replaced.trim()) rebuiltParts.push(replaced);
      } else {
        rebuiltParts.push(seg.text);
      }
    }
    if (pendingStyle) {
      rebuiltParts.push(pendingStyle);
    }
    return rebuiltParts.join("\n\n");
  };

  if (
    /<style[\s>][\s\S]*?<\/style\s*>/i.test(working) ||
    /<script[\s>][\s\S]*?<\/script\s*>/i.test(working)
  ) {
    if (!working.includes(TAVERN_WIDGET_SENTINEL_PREFIX)) {
      working = extractUnfencedStyledOrScriptSlice(working);
    } else {
      const parts = working.split(/(@@ELAINA_TAVERN_WIDGET_\d+@@)/g);
      working = parts
        .map((part) =>
          part.startsWith(TAVERN_WIDGET_SENTINEL_PREFIX)
            ? part
            : extractUnfencedStyledOrScriptSlice(part),
        )
        .join("");
    }
  }

  return working.replace(/\n{3,}/g, "\n\n").trim();
}

/**
 * Detects whether a finalized `tavern_compat` page already renders its own preset-managed
 * thinking / CoT foldout UI so the Theater stage suppresses its redundant `思绪折页`.
 */
export function detectPresetManagedThinkingUi(
  inlineWidgets: CapturedTheaterHtmlWidget[],
  blocks: Array<
    | { kind: "prose"; text: string }
    | { kind: "widget"; widget: CapturedTheaterHtmlWidget }
  >,
  presetMetaNotes?: TheaterPresetMetaNote[],
): boolean {
  if (presetMetaNotes?.some((note) => note.kind === "brief")) {
    return true;
  }
  const renderedHtml = [
    ...inlineWidgets.map((w) => `${w.name}\n${w.html}`),
    ...blocks.map((b) =>
      b.kind === "prose" ? b.text : `${b.widget.name}\n${b.widget.html}`,
    ),
  ].join("\n");
  return (
    /<details\b[^>]*class\s*=\s*["'][^"']*(?:think|cot|transam-fold|reasoning)/i.test(
      renderedHtml,
    ) ||
    inlineWidgets.some((w) =>
      /思绪|思考|思维链|think|cot|transam-fold|reasoning/i.test(
        `${w.name}\n${w.html.slice(0, 400)}`,
      ),
    )
  );
}

function countStatusFields(blocks: TheaterStatusBlock[]): number {
  let total = 0;
  for (const b of blocks) {
    total += b.fields.length;
  }
  return total;
}

function mergeThinkingText(
  externalThinkingText?: string | null,
  ...inlineParts: Array<string | undefined | null>
): string | undefined {
  const ext = externalThinkingText?.trim() ?? "";
  const dedupedInline: string[] = [];
  for (const rawPart of inlineParts) {
    const part = rawPart?.trim() ?? "";
    if (!part) continue;
    const partNorm = part.replace(/\r\n?/g, "\n");
    const existingIdx = dedupedInline.findIndex((existing) => {
      const exNorm = existing.replace(/\r\n?/g, "\n");
      return exNorm === partNorm || exNorm.includes(partNorm) || partNorm.includes(exNorm);
    });
    if (existingIdx >= 0) {
      const exNorm = dedupedInline[existingIdx].replace(/\r\n?/g, "\n");
      if (partNorm.includes(exNorm) && partNorm !== exNorm) {
        dedupedInline[existingIdx] = part;
      }
    } else {
      dedupedInline.push(part);
    }
  }
  const inline = dedupedInline.join("\n\n");
  if (!ext) return inline || undefined;
  if (!inline) return ext;
  const extNorm = ext.replace(/\r\n?/g, "\n");
  const inlineNorm = inline.replace(/\r\n?/g, "\n");
  if (extNorm === inlineNorm || extNorm.includes(inlineNorm)) return ext;
  if (inlineNorm.includes(extNorm)) return inline;
  return `${ext}\n\n${inline}`;
}

function dedupeStrings(items: string[]): string[] {
  const out: string[] = [];
  const seen = new Set<string>();
  for (const raw of items) {
    const cleaned = raw.trim();
    if (!cleaned || seen.has(cleaned)) continue;
    seen.add(cleaned);
    out.push(cleaned);
  }
  return out;
}

// ── Generalized Display-Tag Tolerance Repair ────────────────────────────────────────────────

export interface DeclaredDisplayBracketTagSpec {
  /** Declared canonical tag casing as written in `findRegex` (e.g. `"QUEST"`, `"SYS"`). */
  tagName: string;
  /** Lowercase lookup key. */
  lowerName: string;
  /**
   * Required number of ASCII `|` separators for single-line pipe-delimited rules (`>= 1`),
   * or `null` for multi-line / non-pipe / optional-pipe rules (still eligible for fullwidth
   * bracket/pipe normalization, NOT eligible for single-line off-by-1 pipe padding).
   */
  expectedPipes: number | null;
}

export interface RepairedSingleLineBracketTagResult {
  text: string;
  repairedCount: number;
  replacements: Array<{ original: string; repaired: string }>;
}

function escapeRegExpLiteral(value: string): string {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function hasOddPrecedingBackslashes(str: string, index: number): boolean {
  let count = 0;
  for (let i = index - 1; i >= 0 && str.charCodeAt(i) === 92; i--) {
    count += 1;
  }
  return (count & 1) === 1;
}

function unwrapFindRegexPatternAndFlags(raw: string): { pattern: string; flags: string } {
  const trimmed = raw.trim();
  if (trimmed.startsWith("/")) {
    const lastSlash = trimmed.lastIndexOf("/");
    if (lastSlash > 0) {
      return {
        pattern: trimmed.slice(1, lastSlash),
        flags: trimmed.slice(lastSlash + 1),
      };
    }
  }
  return { pattern: trimmed, flags: "" };
}

/**
 * Inspects the regex body between `\[TAG\]` and `\[\/TAG\]` in one pass:
 * - Rejects cross-branch pairings that contain a top-level unescaped `|` or unbalanced groups.
 * - Detects multi-line rules (`[\s\S]`, positive `[\r\n]` classes, outside-class `\n`/`\r`,
 *   `dotAll` `.`, or `[^]`) while keeping negated single-line classes like `[^|\r\n]` single-line.
 * - Counts required unescaped literal `\|` separators outside `[...]` character classes,
 *   lookarounds, and optional `(...)?` / `(...)*` / `(...){0,...}` groups.
 */
function analyzeBracketTagPatternBody(
  body: string,
  hasDotAllFlag: boolean,
): { valid: boolean; expectedPipes: number | null } {
  type GroupFrame = {
    alternatives: number[];
    isLookaround: boolean;
  };
  const stack: GroupFrame[] = [{ alternatives: [0], isLookaround: false }];
  let inCharClass = false;
  let charClassNegated = false;
  let charClassStart = -1;
  let charClassHasLowerS = false;
  let charClassHasUpperS = false;
  let charClassHasBodyChar = false;
  let isMultiLine = false;
  let hasVariablePipes = false;

  for (let i = 0; i < body.length; i++) {
    const ch = body[i];

    if (inCharClass) {
      if (ch === "\\" && i + 1 < body.length) {
        const next = body[i + 1];
        charClassHasBodyChar = true;
        if (!charClassNegated) {
          if (next === "n" || next === "r") {
            isMultiLine = true;
          } else if (next === "s") {
            charClassHasLowerS = true;
          } else if (next === "S") {
            charClassHasUpperS = true;
          }
          if (charClassHasLowerS && charClassHasUpperS) {
            isMultiLine = true;
          }
        }
        i += 1;
        continue;
      }
      const isLeadingRightBracket =
        ch === "]" &&
        (i === charClassStart + 1 || (charClassNegated && i === charClassStart + 2));
      if (ch === "]" && !isLeadingRightBracket) {
        if (charClassNegated && !charClassHasBodyChar) {
          // Empty negated class `[^]` matches any character including newlines.
          isMultiLine = true;
        }
        inCharClass = false;
        charClassNegated = false;
        continue;
      }
      charClassHasBodyChar = true;
      if (!charClassNegated && (ch === "\n" || ch === "\r")) {
        isMultiLine = true;
      }
      continue;
    }

    if (ch === "\\" && i + 1 < body.length) {
      const next = body[i + 1];
      if (next === "|") {
        const top = stack[stack.length - 1];
        top.alternatives[top.alternatives.length - 1] += 1;
      } else if (next === "n" || next === "r") {
        isMultiLine = true;
      }
      i += 1;
      continue;
    }

    if (ch === "[") {
      inCharClass = true;
      charClassStart = i;
      charClassNegated = body[i + 1] === "^";
      charClassHasLowerS = false;
      charClassHasUpperS = false;
      charClassHasBodyChar = false;
      if (charClassNegated) {
        i += 1;
      }
      continue;
    }

    if (ch === "\n" || ch === "\r") {
      isMultiLine = true;
      continue;
    }

    if (hasDotAllFlag && ch === ".") {
      isMultiLine = true;
      continue;
    }

    if (ch === "|") {
      if (stack.length === 1) {
        // Unescaped top-level alternation means open and close belonged to different branches.
        return { valid: false, expectedPipes: null };
      }
      stack[stack.length - 1].alternatives.push(0);
      continue;
    }

    if (ch === "(") {
      const isLookaround =
        body.startsWith("(?=", i) ||
        body.startsWith("(?!", i) ||
        body.startsWith("(?<=", i) ||
        body.startsWith("(?<!", i);
      stack.push({ alternatives: [0], isLookaround });
      continue;
    }

    if (ch === ")") {
      if (stack.length <= 1) {
        return { valid: false, expectedPipes: null };
      }
      const frame = stack.pop()!;
      const parent = stack[stack.length - 1];
      const next = body[i + 1];
      const hasAnyPipe = frame.alternatives.some((c) => c > 0);
      const uniformPipes = frame.alternatives.every((c) => c === frame.alternatives[0])
        ? frame.alternatives[0]
        : -1;

      if (frame.isLookaround) {
        continue;
      }

      if (next === "?" || next === "*") {
        // Optional or zero-or-more group: its pipes are NOT required.
        continue;
      }

      if (next === "+") {
        if (hasAnyPipe) hasVariablePipes = true;
        continue;
      }

      if (next === "{") {
        const quantMatch = body.slice(i + 1).match(/^\{(\d+)(?:,(\d*))?\}/);
        if (quantMatch) {
          const minRep = Number(quantMatch[1]);
          const hasComma = quantMatch[0].includes(",");
          const maxRep = quantMatch[2] ? Number(quantMatch[2]) : null;
          if (minRep === 0) {
            // Optional `{0,...}` group.
            continue;
          }
          if (!hasComma || maxRep === minRep) {
            if (uniformPipes >= 0) {
              parent.alternatives[parent.alternatives.length - 1] += uniformPipes * minRep;
            } else {
              hasVariablePipes = true;
            }
            continue;
          }
          if (hasAnyPipe) hasVariablePipes = true;
          continue;
        }
      }

      if (uniformPipes >= 0) {
        parent.alternatives[parent.alternatives.length - 1] += uniformPipes;
      } else {
        hasVariablePipes = true;
      }
    }
  }

  if (inCharClass || stack.length !== 1) {
    return { valid: false, expectedPipes: null };
  }
  if (isMultiLine || hasVariablePipes) {
    return { valid: true, expectedPipes: null };
  }
  const requiredPipes = stack[0].alternatives[0];
  return {
    valid: true,
    expectedPipes: requiredPipes >= 1 ? requiredPipes : null,
  };
}

const DECLARED_BRACKET_TAG_SPECS_DEPTH_CACHE_MAX = 64;
const declaredBracketTagSpecsCache = new WeakMap<
  TheaterDisplayRegexScriptLike[],
  Map<string, DeclaredDisplayBracketTagSpec[]>
>();

/**
 * Dynamically inspects enabled display regex scripts (zero card-specific hardcoding) to
 * discover paired ASCII bracket tags (`\[TAG\]...\[\/TAG\]`, including optional `\s*` padding
 * and simple `(?:A|B)` / `(A|B)` alternations) and, for single-line pipe-delimited rules,
 * the required literal `\|` count outside character classes.
 * Cached in a WeakMap keyed by `scripts` array identity + `floorDepth`.
 */
export function extractDeclaredDisplayBracketTagSpecs(
  scripts?: TheaterDisplayRegexScriptLike[] | null,
  floorDepth?: number,
): DeclaredDisplayBracketTagSpec[] {
  if (!scripts || scripts.length === 0) return [];

  const depthKey =
    typeof floorDepth === "number" && Number.isFinite(floorDepth)
      ? String(floorDepth)
      : "none";
  let byDepth = declaredBracketTagSpecsCache.get(scripts);
  const cached = byDepth?.get(depthKey);
  if (cached) {
    return cached;
  }

  const specsByLower = new Map<
    string,
    DeclaredDisplayBracketTagSpec & { conflicted?: boolean }
  >();

  const wsOpt = "(?:\\\\s[*+?]?|[ \\t])*";

  for (const script of scripts) {
    if (!script || script.enabled === false || !script.findRegex?.trim()) continue;
    if (script.promptOnly && !script.markdownOnly) continue;
    if (typeof floorDepth === "number" && Number.isFinite(floorDepth)) {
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
    }
    if (
      script.placement &&
      script.placement.length > 0 &&
      !script.placement.includes("ai_output")
    ) {
      continue;
    }

    const { pattern, flags } = unwrapFindRegexPatternAndFlags(script.findRegex);
    if (!pattern || !pattern.includes("\\[")) continue;
    const hasDotAll = flags.includes("s");

    const openTagRe =
      /\\\[(?:\\s[*+?]?|[ \t])*(?:(\(\?:|\()([A-Za-z][A-Za-z0-9_-]{1,24}(?:\|[A-Za-z][A-Za-z0-9_-]{1,24})+)\)|([A-Za-z][A-Za-z0-9_-]{1,24}))(?:\\s[*+?]?|[ \t])*\\\]/g;
    let openMatch: RegExpExecArray | null;
    while ((openMatch = openTagRe.exec(pattern)) !== null) {
      if (hasOddPrecedingBackslashes(pattern, openMatch.index)) continue;
      const altGroupPrefix = openMatch[1];
      const altGroupRaw = openMatch[2];
      const singleTagName = openMatch[3];
      const tagNames = altGroupRaw
        ? altGroupRaw.split("|")
        : singleTagName
          ? [singleTagName]
          : [];
      if (tagNames.length === 0) continue;

      const isAltGroup = Boolean(altGroupRaw);
      const isCapturingAlt = altGroupPrefix === "(";
      const openEnd = openMatch.index + openMatch[0].length;
      const tagAltUnion = tagNames.map(escapeRegExpLiteral).join("|");
      const closeTagBody = isAltGroup
        ? `(?:(?:\\(\\?:|\\()(?:${tagAltUnion})(?:\\|(?:${tagAltUnion}))+\\)|${isCapturingAlt ? "\\\\\\d+|" : ""}${tagAltUnion})`
        : escapeRegExpLiteral(tagNames[0]);
      const closeTagRe = new RegExp(
        `\\\\\\[${wsOpt}\\\\?/${wsOpt}${closeTagBody}${wsOpt}\\\\\\]`,
        "gi",
      );
      closeTagRe.lastIndex = openEnd;

      let closeMatch: RegExpExecArray | null = null;
      while ((closeMatch = closeTagRe.exec(pattern)) !== null) {
        if (!hasOddPrecedingBackslashes(pattern, closeMatch.index)) {
          break;
        }
      }
      if (!closeMatch) continue;

      const body = pattern.slice(openEnd, closeMatch.index);
      const analyzed = analyzeBracketTagPatternBody(body, hasDotAll);
      if (!analyzed.valid) continue;

      for (const tagName of tagNames) {
        const lowerName = tagName.toLowerCase();
        const existing = specsByLower.get(lowerName);
        if (!existing) {
          specsByLower.set(lowerName, {
            tagName,
            lowerName,
            expectedPipes: analyzed.expectedPipes,
          });
        } else if (!existing.conflicted && analyzed.expectedPipes !== null) {
          if (existing.expectedPipes === null) {
            existing.expectedPipes = analyzed.expectedPipes;
          } else if (existing.expectedPipes !== analyzed.expectedPipes) {
            existing.expectedPipes = null;
            existing.conflicted = true;
          }
        }
      }
    }
  }

  const result = Array.from(specsByLower.values()).map(
    ({ tagName, lowerName, expectedPipes }) => ({
      tagName,
      lowerName,
      expectedPipes,
    }),
  );
  if (!byDepth) {
    byDepth = new Map<string, DeclaredDisplayBracketTagSpec[]>();
    declaredBracketTagSpecsCache.set(scripts, byDepth);
  } else if (byDepth.size >= DECLARED_BRACKET_TAG_SPECS_DEPTH_CACHE_MAX) {
    const oldestKey = byDepth.keys().next().value;
    if (oldestKey !== undefined) byDepth.delete(oldestKey);
  }
  byDepth.set(depthKey, result);
  return result;
}

function maskProtectedCodeAndHtmlSpans(
  source: string,
  options: { protectHtmlBlocks: boolean },
): { masked: string; restore: (text: string) => string } {
  const saved: string[] = [];
  const tokenOf = (idx: number) => `\u0000ELAINA_TAG_PROTECT_${idx}\u0000`;
  const push = (chunk: string): string => {
    const idx = saved.length;
    saved.push(chunk);
    return tokenOf(idx);
  };

  // 1. Protect fenced code blocks and inline code spans first.
  let masked = source.replace(/```[\s\S]*?(?:```|$)|`[^`\r\n]+`/g, (full) => push(full));

  // 2. Optionally protect already-rendered HTML widget/style/script/div blocks.
  if (options.protectHtmlBlocks && masked.includes("<")) {
    masked = masked.replace(
      /<(style|script|html)\b[^>]*>[\s\S]*?<\/\1\s*>/gi,
      (full) => push(full),
    );

    if (/<div\b/i.test(masked)) {
      const divOpenRe = /<div\b((?:"[^"]*"|'[^']*'|[^>"'])*)>/gi;
      let cursor = 0;
      let rebuilt = "";
      let m: RegExpExecArray | null;
      while ((m = divOpenRe.exec(masked)) !== null) {
        const openStart = m.index;
        const openEnd = openStart + m[0].length;
        if (/\/\s*$/.test(m[1] || "")) continue;
        const closeEnd = findBalancedBlockEnd(masked, "div", openEnd);
        if (closeEnd === -1) continue;
        rebuilt += masked.slice(cursor, openStart) + push(masked.slice(openStart, closeEnd));
        cursor = closeEnd;
        divOpenRe.lastIndex = closeEnd;
      }
      if (cursor > 0) {
        masked = rebuilt + masked.slice(cursor);
      }
    }
  }

  const restore = (text: string): string => {
    if (saved.length === 0 || !text.includes("\u0000ELAINA_TAG_PROTECT_")) return text;
    let out = text;
    // Restore in reverse order in case an HTML block wrapped an earlier code placeholder.
    for (let i = saved.length - 1; i >= 0; i--) {
      const tok = tokenOf(i);
      if (out.includes(tok)) {
        out = out.split(tok).join(saved[i]);
      }
    }
    return out;
  };

  return { masked, restore };
}

/**
 * Pre-regex normalizer for declared display bracket tags:
 * - Strictly touches ONLY tags declared in `specs`.
 * - Leaves fenced code blocks (` ```...``` `) and inline code spans (`` `...` ``) 100% untouched.
 * - Normalizes fullwidth/mixed brackets (`【TAG】...【/TAG】`, `【TAG】...[/TAG]`,
 *   `[TAG]...【/TAG】`, `【／TAG】`) and mixed square/angle delimiter typos
 *   (`[TAG]...[/TAG>`, `[TAG]...</TAG>`, `<TAG]...[/TAG]`) to canonical `[TAG]...[/TAG]`
 *   while NEVER touching pure `<TAG>...</TAG>` XML/HTML tags (requires at least one of the
 *   4 delimiters to be `[`, `]`, `【`, or `】`), and replaces fullwidth `｜` (`\uFF5C`) inside
 *   the matched body with ASCII `|`.
 */
export function normalizeDeclaredFullwidthBracketTags(
  source: string,
  specs: DeclaredDisplayBracketTagSpec[],
): string {
  if (!source || specs.length === 0) return source;
  if (!/[【】｜／<>]/.test(source) && !source.includes("[")) return source;

  const specByLower = new Map<string, DeclaredDisplayBracketTagSpec>();
  const singleLineNames: string[] = [];
  const multiLineNames: string[] = [];
  const allNames: string[] = [];
  for (const spec of specs) {
    specByLower.set(spec.lowerName, spec);
    allNames.push(spec.tagName);
    if (spec.expectedPipes !== null) {
      singleLineNames.push(spec.tagName);
    } else {
      multiLineNames.push(spec.tagName);
    }
  }

  const { masked, restore } = maskProtectedCodeAndHtmlSpans(source, {
    protectHtmlBlocks: false,
  });
  let working = masked;

  const STANDARD_HTML_OR_PROTOCOL_TAGS = new Set([
    "a", "abbr", "article", "aside", "audio", "b", "blockquote", "body", "br",
    "button", "canvas", "caption", "code", "col", "colgroup", "data", "dd",
    "del", "details", "dfn", "dialog", "div", "dl", "dt", "em", "figcaption",
    "figure", "footer", "form", "game", "h1", "h2", "h3", "h4", "h5", "h6",
    "head", "header", "hr", "html", "i", "iframe", "img", "input", "ins",
    "kbd", "label", "legend", "li", "link", "main", "mark", "menu", "meta",
    "nav", "ol", "option", "options", "p", "pre", "q", "rp", "rt", "ruby",
    "s", "samp", "script", "section", "select", "small", "source", "span",
    "stage", "status", "strong", "style", "sub", "summary", "sup", "svg",
    "table", "tbody", "td", "template", "textarea", "tfoot", "th", "thead",
    "think", "time", "title", "tr", "u", "ul", "var", "video",
  ]);

  const isSquareOrFullwidthDelim = (
    openBr: string,
    openEndBr: string,
    closeBr: string,
    closeEndBr: string,
  ) =>
    openBr === "[" ||
    openBr === "【" ||
    openEndBr === "]" ||
    openEndBr === "】" ||
    closeBr === "[" ||
    closeBr === "【" ||
    closeEndBr === "]" ||
    closeEndBr === "】";

  // Also allow pure angle-bracket typo `<CG>杨梦瑶|SFW|bdohmr</CG>` / `<SYS>播报|标题|正文</SYS>`
  // ONLY when the tag is NOT a standard HTML/protocol tag AND the body contains pipe-delimited
  // fields (`|` / `｜`) with no HTML tags inside — preserving plain `<CG>xml</CG>` untouched.
  const isPipeDelimitedDeclaredAngleTypo = (
    spec: DeclaredDisplayBracketTagSpec,
    openBr: string,
    openEndBr: string,
    closeBr: string,
    closeEndBr: string,
    body: string,
  ) =>
    openBr === "<" &&
    openEndBr === ">" &&
    closeBr === "<" &&
    closeEndBr === ">" &&
    !STANDARD_HTML_OR_PROTOCOL_TAGS.has(spec.lowerName) &&
    (body.includes("|") || body.includes("\uFF5C")) &&
    !body.includes("<") &&
    !body.includes(">") &&
    !body.includes("\u0000");

  const normalizeGroup = (tagNames: string[], allowMultiLine: boolean) => {
    if (tagNames.length === 0) return;
    const alt = [...tagNames]
      .sort((a, b) => b.length - a.length)
      .map(escapeRegExpLiteral)
      .join("|");
    const bodyPattern = allowMultiLine ? "[\\s\\S]*?" : "[^\\r\\n]*?";
    const pairRe = new RegExp(
      `(\\[|【|<)(${alt})(\\]|】|>)(${bodyPattern})(\\[|【|<)([/／])\\2(\\]|】|>)`,
      "gi",
    );
    working = working.replace(
      pairRe,
      (
        full,
        openBr: string,
        rawTag: string,
        openEndBr: string,
        body: string,
        closeBr: string,
        slash: string,
        closeEndBr: string,
      ) => {
        const spec = specByLower.get(rawTag.toLowerCase());
        if (!spec) return full;
        if (
          !isSquareOrFullwidthDelim(openBr, openEndBr, closeBr, closeEndBr) &&
          !isPipeDelimitedDeclaredAngleTypo(
            spec,
            openBr,
            openEndBr,
            closeBr,
            closeEndBr,
            body,
          )
        ) {
          return full;
        }
        const hasNonCanonicalBracketOrSlash =
          openBr !== "[" ||
          openEndBr !== "]" ||
          closeBr !== "[" ||
          closeEndBr !== "]" ||
          slash !== "/";
        const hasFullwidthPipe = body.includes("\uFF5C");
        if (!hasNonCanonicalBracketOrSlash && !hasFullwidthPipe) {
          return full;
        }
        const normalizedBody = hasFullwidthPipe ? body.replace(/\uFF5C/g, "|") : body;
        return `[${spec.tagName}]${normalizedBody}[/${spec.tagName}]`;
      },
    );
  };

  normalizeGroup(singleLineNames, false);

  // Bounded multi-line pass (`<= 2000` chars) for single-line tags so combined
  // fullwidth/mixed-bracket + accidental-newline tags (e.g. `【QUEST】a\n|b【/QUEST】`)
  // normalize to canonical `[QUEST]...[/QUEST]` for downstream newline repair.
  if (singleLineNames.length > 0 && /[【】｜／<>]/.test(working) && /[\r\n]/.test(working)) {
    const singleAlt = [...singleLineNames]
      .sort((a, b) => b.length - a.length)
      .map(escapeRegExpLiteral)
      .join("|");
    const boundedMultiRe = new RegExp(
      `(\\[|【|<)(${singleAlt})(\\]|】|>)([\\s\\S]+?)(\\[|【|<)([/／])\\2(\\]|】|>)`,
      "gi",
    );
    let cursor = 0;
    let rebuilt = "";
    let changed = false;
    let m: RegExpExecArray | null;
    while ((m = boundedMultiRe.exec(working)) !== null) {
      const matchStart = m.index;
      const openBr = m[1];
      const rawTag = m[2];
      const openEndBr = m[3];
      const body = m[4];
      const closeBr = m[5];
      const slash = m[6];
      const closeEndBr = m[7];
      const openTokenLen = openBr.length + rawTag.length + openEndBr.length;
      const spec = specByLower.get(rawTag.toLowerCase());
      if (
        !spec ||
        body.length > 2000 ||
        !isSquareOrFullwidthDelim(openBr, openEndBr, closeBr, closeEndBr)
      ) {
        boundedMultiRe.lastIndex = matchStart + openTokenLen;
        continue;
      }
      const hasNonCanonicalBracketOrSlash =
        openBr !== "[" ||
        openEndBr !== "]" ||
        closeBr !== "[" ||
        closeEndBr !== "]" ||
        slash !== "/";
      const hasFullwidthPipe = body.includes("\uFF5C");
      if (!hasNonCanonicalBracketOrSlash && !hasFullwidthPipe) {
        boundedMultiRe.lastIndex = matchStart + openTokenLen;
        continue;
      }
      const tagEsc = escapeRegExpLiteral(spec.tagName);
      const nestedRe = new RegExp(
        `(?:\\[|【)[/／]?${tagEsc}(?:\\]|】|>)|<[/／]?${tagEsc}(?:\\]|】)`,
        "i",
      );
      if (
        nestedRe.test(body) ||
        /```/.test(body) ||
        /<(?:div|style|script|html)\b/i.test(body)
      ) {
        boundedMultiRe.lastIndex = matchStart + openTokenLen;
        continue;
      }
      const normalizedBody = hasFullwidthPipe ? body.replace(/\uFF5C/g, "|") : body;
      rebuilt +=
        working.slice(cursor, matchStart) +
        `[${spec.tagName}]${normalizedBody}[/${spec.tagName}]`;
      cursor = matchStart + m[0].length;
      changed = true;
    }
    if (changed) {
      working = rebuilt + working.slice(cursor);
    }
  }

  normalizeGroup(multiLineNames, true);

  const hasPrecedingUnclosedOpener = (prefix: string, tagEsc: string): boolean => {
    const openCloseScanRe = new RegExp(
      `(\\[|【|<)([/／]?)${tagEsc}(\\]|】|>)`,
      "gi",
    );
    let lastKind: "open" | "close" | null = null;
    let pm: RegExpExecArray | null;
    while ((pm = openCloseScanRe.exec(prefix)) !== null) {
      if (pm[1] === "<" && pm[3] === ">") continue;
      lastKind = pm[2] ? "close" : "open";
    }
    return lastKind === "open";
  };

  // Duplicate-slash opening tag typo (`[/TAG]body[/TAG]`, `[/CG]body[/CG>` -> `[TAG]body[/TAG]`):
  // strictly for declared bracket tags (with at least one square/fullwidth bracket), non-empty
  // body containing no nested `[TAG]`/`[/TAG]`, and NOT immediately preceded by an unclosed opener.
  if (allNames.length > 0 && /(?:[\[【<][/／])/.test(working)) {
    const allAlt = [...allNames]
      .sort((a, b) => b.length - a.length)
      .map(escapeRegExpLiteral)
      .join("|");
    const dupSlashRe = new RegExp(
      `(\\[|【|<)[/／](${allAlt})(\\]|】|>)([\\s\\S]+?)(\\[|【|<)[/／]\\2(\\]|】|>)`,
      "gi",
    );
    let cursor = 0;
    let rebuilt = "";
    let changed = false;
    let m: RegExpExecArray | null;
    while ((m = dupSlashRe.exec(working)) !== null) {
      const matchStart = m.index;
      const openBr = m[1];
      const rawTag = m[2];
      const openEndBr = m[3];
      const body = m[4];
      const closeBr = m[5];
      const closeEndBr = m[6];
      const openTokenLen = openBr.length + 1 + rawTag.length + openEndBr.length;
      const spec = specByLower.get(rawTag.toLowerCase());
      if (
        !spec ||
        !body.trim() ||
        !isSquareOrFullwidthDelim(openBr, openEndBr, closeBr, closeEndBr)
      ) {
        dupSlashRe.lastIndex = matchStart + openTokenLen;
        continue;
      }

      const tagEsc = escapeRegExpLiteral(spec.tagName);
      const nestedRe = new RegExp(
        `(?:\\[|【)[/／]?${tagEsc}(?:\\]|】|>)|<[/／]?${tagEsc}(?:\\]|】)`,
        "i",
      );
      if (nestedRe.test(body)) {
        dupSlashRe.lastIndex = matchStart + openTokenLen;
        continue;
      }

      // Guard: if an unclosed opening `[TAG]`/`【TAG】` precedes this `[/TAG]`,
      // the first `[/TAG]` is closing that earlier block, NOT a duplicate-slash opener.
      if (hasPrecedingUnclosedOpener(working.slice(0, matchStart), tagEsc)) {
        dupSlashRe.lastIndex = matchStart + openTokenLen;
        continue;
      }

      const normalizedBody = body.includes("\uFF5C")
        ? body.replace(/\uFF5C/g, "|")
        : body;
      rebuilt +=
        working.slice(cursor, matchStart) +
        `[${spec.tagName}]${normalizedBody}[/${spec.tagName}]`;
      cursor = matchStart + m[0].length;
      changed = true;
    }
    if (changed) {
      working = rebuilt + working.slice(cursor);
    }
  }

  // Missing-slash closing tag typo (`【TAG】body【TAG】`, `[TAG]body[TAG]` -> `[TAG]body[/TAG]`):
  // strictly for declared bracket tags, no nested same-tag inside body, no preceding unclosed
  // opener, and lookahead confirms the second token is NOT the opener of a subsequent `[TAG]...[/TAG]`.
  if (allNames.length > 0 && (working.includes("[") || working.includes("【"))) {
    const allAlt = [...allNames]
      .sort((a, b) => b.length - a.length)
      .map(escapeRegExpLiteral)
      .join("|");
    const missingSlashRe = new RegExp(
      `(\\[|【|<)(${allAlt})(\\]|】|>)([\\s\\S]+?)(\\[|【|<)\\2(\\]|】|>)`,
      "gi",
    );
    let cursor = 0;
    let rebuilt = "";
    let changed = false;
    let m: RegExpExecArray | null;
    while ((m = missingSlashRe.exec(working)) !== null) {
      const matchStart = m.index;
      const openBr = m[1];
      const rawTag = m[2];
      const openEndBr = m[3];
      const body = m[4];
      const closeBr = m[5];
      const closeEndBr = m[6];
      const openTokenLen = openBr.length + rawTag.length + openEndBr.length;
      const spec = specByLower.get(rawTag.toLowerCase());
      if (
        !spec ||
        !body.trim() ||
        !isSquareOrFullwidthDelim(openBr, openEndBr, closeBr, closeEndBr)
      ) {
        missingSlashRe.lastIndex = matchStart + openTokenLen;
        continue;
      }
      if (spec.expectedPipes !== null && body.length > 2000) {
        missingSlashRe.lastIndex = matchStart + openTokenLen;
        continue;
      }
      const tagEsc = escapeRegExpLiteral(spec.tagName);
      const nestedRe = new RegExp(
        `(?:\\[|【)[/／]?${tagEsc}(?:\\]|】|>)|<[/／]?${tagEsc}(?:\\]|】)`,
        "i",
      );
      if (
        nestedRe.test(body) ||
        /```/.test(body) ||
        (spec.expectedPipes !== null && /<(?:div|style|script|html)\b/i.test(body))
      ) {
        missingSlashRe.lastIndex = matchStart + openTokenLen;
        continue;
      }

      if (hasPrecedingUnclosedOpener(working.slice(0, matchStart), tagEsc)) {
        missingSlashRe.lastIndex = matchStart + openTokenLen;
        continue;
      }

      // Lookahead guard: if the very next non-XML same-tag token after `matchEnd` is a closing
      // tag (`[/TAG]`), then our second `[TAG]` is actually opening that subsequent valid block.
      const suffix = working.slice(matchStart + m[0].length);
      const nextTokenRe = new RegExp(
        `(\\[|【|<)([/／]?)${tagEsc}(\\]|】|>)`,
        "gi",
      );
      let nextIsClose = false;
      let nm: RegExpExecArray | null;
      while ((nm = nextTokenRe.exec(suffix)) !== null) {
        if (nm[1] === "<" && nm[3] === ">") continue;
        nextIsClose = Boolean(nm[2]);
        break;
      }
      if (nextIsClose) {
        missingSlashRe.lastIndex = matchStart + openTokenLen;
        continue;
      }

      const normalizedBody = body.includes("\uFF5C")
        ? body.replace(/\uFF5C/g, "|")
        : body;
      rebuilt +=
        working.slice(cursor, matchStart) +
        `[${spec.tagName}]${normalizedBody}[/${spec.tagName}]`;
      cursor = matchStart + m[0].length;
      changed = true;
    }
    if (changed) {
      working = rebuilt + working.slice(cursor);
    }
  }

  return restore(working);
}

const BARE_CHAT_HEADER_FORBIDDEN_LEAD_RE =
  /^(?:(?:左|右|left|right)[|｜]|["'“”‘’「」『』《》〈〉#>])/i;
const BARE_CHAT_HEADER_FORBIDDEN_PUNCT_RE = /[。！？!?]/;
const BARE_CHAT_HEADER_RE = /^([^|｜\r\n]{1,42})[|｜]([^|｜\r\n]{1,64})$/;
const BARE_CHAT_BUBBLE_RE =
  /^(左|右|left|right)[|｜]([^|｜\r\n]{1,32})[|｜]([^\r\n]+)$/i;
const BARE_SYS_LINE_RE =
  /^(播报|警告|系统|提示|通知|结算|公告|警报|监测|任务提示)[|｜]([^|｜\r\n]{1,42})[|｜]([^\r\n]+)$/;
const BARE_QUEST_STAR_RE = /^\d+[★☆星]?$/;
const BARE_QUEST_REWARD_RE = /^\d+$/;
const BARE_CG_LINE_RE =
  /^([^|｜\r\n\[\]<>]{1,24})[|｜](SFW|NSFW)[|｜]([A-Za-z0-9_.\-/]{3,40})$/i;
const BARE_MARKDOWN_TABLE_SEP_RE =
  /^[ \t]*\|?[ \t]*:?-{3,}:?[ \t]*(?:\|[ \t]*:?-{3,}:?[ \t]*)+\|?[ \t]*$/;
const BARE_SKIP_PROTOCOL_XML_RE =
  /<(UpdateVariable|GlobalUpdateVariable(?:_[A-Za-z0-9_-]+)?|MemoryTableUpdate|Analysis|JSONPatch|options|option_list|summary|comment)\b[^>]*>[\s\S]*?<\/\1\s*>/gi;

/**
 * Pre-regex bare-body recovery for declared display bracket tags (`[CHAT]`, `[SYS]`, `[QUEST]`):
 * - Strictly gated on tags actually declared in `specs` with matching structural arity
 *   (`chat` w/ `expectedPipes === null`, `sys` w/ `expectedPipes === 2`, `quest` w/ `expectedPipes === 6`).
 * - Masks fenced/inline code, HTML blocks, XML protocol blocks, and already-tagged `[TAG]...[/TAG]`
 *   spans first so valid tags are NEVER double-wrapped and code/HTML/tables stay 100% untouched.
 * - Normalizes fullwidth `｜` to `|` only inside recovered lines while leaving prose untouched.
 */
export function recoverBareDeclaredBracketTags(
  text: string,
  specs: DeclaredDisplayBracketTagSpec[],
): string {
  if (!text || specs.length === 0) return text;
  if (!text.includes("|") && !text.includes("\uFF5C")) return text;

  const chatSpec = specs.find(
    (s) => s.lowerName === "chat" && s.expectedPipes === null,
  );
  const sysSpec = specs.find(
    (s) => s.lowerName === "sys" && s.expectedPipes === 2,
  );
  const questSpec = specs.find(
    (s) => s.lowerName === "quest" && s.expectedPipes === 6,
  );
  const cgSpec = specs.find((s) => s.lowerName === "cg");
  if (!chatSpec && !sysSpec && !questSpec && !cgSpec) return text;

  const { masked: codeHtmlMasked, restore: restoreCodeHtml } =
    maskProtectedCodeAndHtmlSpans(text, { protectHtmlBlocks: true });

  const skipSaved: string[] = [];
  const skipTokenOf = (idx: number) => `\u0000ELAINA_BARE_SKIP_${idx}\u0000`;
  const pushSkip = (chunk: string): string => {
    const idx = skipSaved.length;
    skipSaved.push(chunk);
    return skipTokenOf(idx);
  };

  let working = codeHtmlMasked;

  if (working.includes("<")) {
    working = working.replace(BARE_SKIP_PROTOCOL_XML_RE, (full) =>
      pushSkip(full),
    );
  }

  if (working.includes("[")) {
    const allTagAlt = specs
      .map((s) => s.tagName)
      .sort((a, b) => b.length - a.length)
      .map(escapeRegExpLiteral)
      .join("|");
    const existingTagRe = new RegExp(
      `\\[(${allTagAlt})\\]([\\s\\S]*?)\\[/\\1\\]`,
      "gi",
    );
    let cursor = 0;
    let rebuilt = "";
    let changedMask = false;
    let m: RegExpExecArray | null;
    while ((m = existingTagRe.exec(working)) !== null) {
      const matchStart = m.index;
      const rawTag = m[1];
      const body = m[2];
      const nestedOpenRe = new RegExp(`\\[${escapeRegExpLiteral(rawTag)}\\]`, "i");
      if (nestedOpenRe.test(body)) {
        existingTagRe.lastIndex = matchStart + rawTag.length + 2;
        continue;
      }
      rebuilt += working.slice(cursor, matchStart) + pushSkip(m[0]);
      cursor = matchStart + m[0].length;
      changedMask = true;
    }
    if (changedMask) {
      working = rebuilt + working.slice(cursor);
    }
  }

  const lines: Array<{ text: string; eol: string }> = [];
  const lineScanRe = /([^\r\n]*)(\r\n|\n|\r|$)/g;
  let lm: RegExpExecArray | null;
  while ((lm = lineScanRe.exec(working)) !== null) {
    if (lm[0].length === 0) break;
    lines.push({ text: lm[1], eol: lm[2] });
    if (lm.index + lm[0].length >= working.length) break;
  }

  const mdTableLines = new Set<number>();
  for (let idx = 0; idx < lines.length; idx++) {
    if (!BARE_MARKDOWN_TABLE_SEP_RE.test(lines[idx].text)) continue;
    mdTableLines.add(idx);
    if (idx > 0 && lines[idx - 1].text.includes("|")) {
      mdTableLines.add(idx - 1);
    }
    for (let j = idx + 1; j < lines.length; j++) {
      if (!lines[j].text.trim() || !lines[j].text.includes("|")) break;
      mdTableLines.add(j);
    }
  }

  const isUnclosedOpenTagLine = (idx: number, lowerTag: string): boolean => {
    if (idx < 0 || idx >= lines.length) return false;
    return lines[idx].text.trim().toLowerCase() === `[${lowerTag}]`;
  };

  const parseBareChatHeader = (rawLine: string): string | null => {
    const trimmed = rawLine.trim();
    if (!trimmed || trimmed.includes("\u0000")) return null;
    if (BARE_CHAT_HEADER_FORBIDDEN_LEAD_RE.test(trimmed)) return null;
    const m = trimmed.match(BARE_CHAT_HEADER_RE);
    if (!m) return null;
    const part1 = m[1].trim();
    const part2 = m[2].trim();
    if (!part1 || !part2) return null;
    if (
      BARE_CHAT_HEADER_FORBIDDEN_PUNCT_RE.test(part1) ||
      BARE_CHAT_HEADER_FORBIDDEN_PUNCT_RE.test(part2)
    ) {
      return null;
    }
    if (
      /\[\/?chat\]/i.test(trimmed) ||
      /<(?:div|style|script|html)\b/i.test(trimmed)
    ) {
      return null;
    }
    return `${part1}|${part2}`;
  };

  const parseBareChatBubble = (
    rawLine: string,
  ): {
    speaker: string;
    normalized: string;
    isRight: boolean;
  } | null => {
    const trimmed = rawLine.trim();
    if (!trimmed || trimmed.length > 2000) return null;
    if (trimmed.includes("\u0000ELAINA_BARE_SKIP_")) return null;
    if (/\[\/?chat\]/i.test(trimmed)) return null;
    const m = trimmed.match(BARE_CHAT_BUBBLE_RE);
    if (!m) return null;
    const dir = m[1];
    const speaker = m[2].trim();
    const message = m[3].trim();
    if (!speaker || !message || speaker.includes("\u0000")) return null;
    const lowerDir = dir.toLowerCase();
    const isRight = dir === "右" || lowerDir === "right";
    return {
      speaker,
      normalized: `${dir}|${speaker}|${message}`,
      isRight,
    };
  };

  const parseBareSysLine = (rawLine: string): string | null => {
    const trimmed = rawLine.trim();
    if (!trimmed || trimmed.length > 1500) return null;
    if (trimmed.includes("\u0000ELAINA_BARE_SKIP_")) return null;
    if (/\[\/?sys\]/i.test(trimmed)) return null;
    const m = trimmed.match(BARE_SYS_LINE_RE);
    if (!m) return null;
    const title = m[2].trim();
    const body = m[3].trim();
    if (!title || !body || title.includes("\u0000")) return null;
    return `${m[1]}|${title}|${body}`;
  };

  const parseBareQuestLine = (rawLine: string): string | null => {
    const trimmed = rawLine.trim();
    if (!trimmed || trimmed.length > 1500) return null;
    if (trimmed.includes("\u0000ELAINA_BARE_SKIP_")) return null;
    if (/\[\/?quest\]/i.test(trimmed)) return null;
    const pipeNormalized = trimmed.includes("\uFF5C")
      ? trimmed.replace(/\uFF5C/g, "|")
      : trimmed;
    const parts = pipeNormalized.split("|");
    if (parts.length !== 7) return null;
    if (parts.some((p) => p.trim().length === 0)) return null;
    if (
      parts[0].includes("\u0000") ||
      parts[1].includes("\u0000") ||
      parts[4].includes("\u0000")
    ) {
      return null;
    }
    if (!BARE_QUEST_STAR_RE.test(parts[1].trim())) return null;
    if (!BARE_QUEST_REWARD_RE.test(parts[4].trim())) return null;
    return parts.join("|");
  };

  let changed = false;
  const outParts: string[] = [];
  let i = 0;
  while (i < lines.length) {
    if (mdTableLines.has(i)) {
      outParts.push(lines[i].text, lines[i].eol);
      i += 1;
      continue;
    }

    // Rule A — Bare [CHAT] block recovery
    if (chatSpec && !isUnclosedOpenTagLine(i - 1, chatSpec.lowerName)) {
      // Case A1: valid header line immediately followed by >= 1 consecutive bubble lines
      const headerNormalized = parseBareChatHeader(lines[i].text);
      if (headerNormalized && i + 1 < lines.length && !mdTableLines.has(i + 1)) {
        const firstBubble = parseBareChatBubble(lines[i + 1].text);
        if (firstBubble) {
          const bubbleLines: string[] = [firstBubble.normalized];
          let lastIdx = i + 1;
          while (lastIdx + 1 < lines.length && !mdTableLines.has(lastIdx + 1)) {
            const nextBubble = parseBareChatBubble(lines[lastIdx + 1].text);
            if (!nextBubble) break;
            bubbleLines.push(nextBubble.normalized);
            lastIdx += 1;
          }
          outParts.push(
            `[${chatSpec.tagName}]\n${headerNormalized}\n${bubbleLines.join("\n")}\n[/${chatSpec.tagName}]`,
            lines[lastIdx].eol,
          );
          changed = true;
          i = lastIdx + 1;
          continue;
        }
      }

      // Case A2: headerless consecutive bubble run (>= 1 lines)
      const firstBubble = parseBareChatBubble(lines[i].text);
      if (firstBubble) {
        const bubbles = [firstBubble];
        let lastIdx = i;
        while (lastIdx + 1 < lines.length && !mdTableLines.has(lastIdx + 1)) {
          const nextBubble = parseBareChatBubble(lines[lastIdx + 1].text);
          if (!nextBubble) break;
          bubbles.push(nextBubble);
          lastIdx += 1;
        }
        const headerSpeaker =
          bubbles.find((b) => !b.isRight)?.speaker ?? bubbles[0].speaker;
        outParts.push(
          `[${chatSpec.tagName}]\n${headerSpeaker}|消息\n${bubbles.map((b) => b.normalized).join("\n")}\n[/${chatSpec.tagName}]`,
          lines[lastIdx].eol,
        );
        changed = true;
        i = lastIdx + 1;
        continue;
      }
    }

    // Rule B — Bare [SYS] line recovery
    if (sysSpec) {
      const sysNormalized = parseBareSysLine(lines[i].text);
      if (sysNormalized) {
        outParts.push(
          `[${sysSpec.tagName}]${sysNormalized}[/${sysSpec.tagName}]`,
          lines[i].eol,
        );
        changed = true;
        i += 1;
        continue;
      }
    }

    // Rule C — Bare [QUEST] line recovery
    if (questSpec) {
      const questNormalized = parseBareQuestLine(lines[i].text);
      if (questNormalized) {
        outParts.push(
          `[${questSpec.tagName}]${questNormalized}[/${questSpec.tagName}]`,
          lines[i].eol,
        );
        changed = true;
        i += 1;
        continue;
      }
    }

    // Rule D — Bare [CG] line recovery (`角色|SFW|id` / `角色|NSFW|id`)
    if (cgSpec) {
      const trimmedCg = lines[i].text.trim();
      if (
        trimmedCg &&
        trimmedCg.length <= 120 &&
        !trimmedCg.includes("\u0000") &&
        !/\[\/?cg\]/i.test(trimmedCg)
      ) {
        const cm = trimmedCg.match(BARE_CG_LINE_RE);
        if (cm) {
          outParts.push(
            `[${cgSpec.tagName}]${cm[1].trim()}|${cm[2].toUpperCase()}|${cm[3].trim()}[/${cgSpec.tagName}]`,
            lines[i].eol,
          );
          changed = true;
          i += 1;
          continue;
        }
      }
    }

    outParts.push(lines[i].text, lines[i].eol);
    i += 1;
  }

  if (!changed) return text;

  let rebuilt = outParts.join("");
  if (skipSaved.length > 0 && rebuilt.includes("\u0000ELAINA_BARE_SKIP_")) {
    for (let k = skipSaved.length - 1; k >= 0; k--) {
      const tok = skipTokenOf(k);
      if (rebuilt.includes(tok)) {
        rebuilt = rebuilt.split(tok).join(skipSaved[k]);
      }
    }
  }
  return restoreCodeHtml(rebuilt);
}

/**
 * Post-regex fallback for declared single-line pipe-delimited `[TAG]body[/TAG]` rules:
 * scans unconsumed occurrences (skipping fenced code blocks, inline code spans, and
 * already-rendered `<style>`/`<script>`/`<html>`/`<div>` blocks):
 * - Single-line: pads a neutral trailing `|—` ONLY when `actualPipes === expectedPipes - 1`.
 * - Multi-line accidental newlines (`body.length <= 2000`, no nested `[TAG]`/`[/TAG]`, and
 *   `actualPipes === expectedPipes || actualPipes === expectedPipes - 1`): collapses trimmed
 *   internal `\r?\n` into `<br>` (and pads `|—` if off by 1) so single-line card regexes
 *   match cleanly while preserving list line breaks.
 */
export function repairUnconsumedSingleLineBracketTags(
  text: string,
  specs: DeclaredDisplayBracketTagSpec[],
): RepairedSingleLineBracketTagResult {
  if (!text || !text.includes("[") || specs.length === 0) {
    return { text, repairedCount: 0, replacements: [] };
  }

  const singleLineSpecs = specs.filter(
    (s) => s.expectedPipes !== null && s.expectedPipes >= 1,
  );
  if (singleLineSpecs.length === 0) {
    return { text, repairedCount: 0, replacements: [] };
  }

  const specByLower = new Map<string, DeclaredDisplayBracketTagSpec>();
  for (const spec of singleLineSpecs) {
    specByLower.set(spec.lowerName, spec);
  }
  const alt = singleLineSpecs
    .map((s) => s.tagName)
    .sort((a, b) => b.length - a.length)
    .map(escapeRegExpLiteral)
    .join("|");

  const { masked, restore } = maskProtectedCodeAndHtmlSpans(text, {
    protectHtmlBlocks: true,
  });

  const tagRe = new RegExp(`\\[(${alt})\\]([\\s\\S]+?)\\[/\\1\\]`, "gi");
  let repairedCount = 0;
  const replacements: Array<{ original: string; repaired: string }> = [];
  let cursor = 0;
  let rebuilt = "";
  let m: RegExpExecArray | null;

  while ((m = tagRe.exec(masked)) !== null) {
    const matchStart = m.index;
    const full = m[0];
    const rawTag = m[1];
    const body = m[2];
    const openTokenLen = rawTag.length + 2;
    const spec = specByLower.get(rawTag.toLowerCase());
    if (!spec || spec.expectedPipes === null || spec.expectedPipes < 1) {
      continue;
    }

    const tagEsc = escapeRegExpLiteral(spec.tagName);
    const nestedRe = new RegExp(`\\[/\?${tagEsc}\\]`, "i");
    if (nestedRe.test(body)) {
      tagRe.lastIndex = matchStart + openTokenLen;
      continue;
    }

    const restoredBody = restore(body);
    if (!restoredBody.trim() || nestedRe.test(restoredBody)) {
      continue;
    }

    let actualPipes = 0;
    for (let i = 0; i < restoredBody.length; i++) {
      if (restoredBody.charCodeAt(i) === 124) actualPipes += 1;
    }

    const hasNewline = /[\r\n]/.test(restoredBody);
    if (hasNewline) {
      if (
        restoredBody.length > 2000 ||
        /```/.test(restoredBody) ||
        /<(?:div|style|script|html)\b/i.test(restoredBody)
      ) {
        continue;
      }
      if (
        actualPipes !== spec.expectedPipes &&
        actualPipes !== spec.expectedPipes - 1
      ) {
        continue;
      }
      const collapsed = restoredBody
        .split(/\r?\n/)
        .map((line) => line.trim())
        .filter((line) => line.length > 0)
        .join("<br>");
      if (!collapsed) continue;
      const needsPad = actualPipes === spec.expectedPipes - 1;
      const originalRestored = restore(full);
      const repairedStr = `[${spec.tagName}]${collapsed}${needsPad ? "|—" : ""}[/${spec.tagName}]`;
      rebuilt += masked.slice(cursor, matchStart) + repairedStr;
      cursor = matchStart + full.length;
      repairedCount += 1;
      replacements.push({ original: originalRestored, repaired: repairedStr });
      continue;
    }

    if (actualPipes !== spec.expectedPipes - 1) {
      continue;
    }
    const originalRestored = restore(full);
    const repairedStr = `[${spec.tagName}]${restoredBody.trimEnd()}|—[/${spec.tagName}]`;
    rebuilt += masked.slice(cursor, matchStart) + repairedStr;
    cursor = matchStart + full.length;
    repairedCount += 1;
    replacements.push({ original: originalRestored, repaired: repairedStr });
  }

  return {
    text: repairedCount > 0 ? restore(rebuilt + masked.slice(cursor)) : text,
    repairedCount,
    replacements,
  };
}

function applySingleLineBracketTagRepairsOutsideProtected(
  source: string,
  replacements: Array<{ original: string; repaired: string }>,
): string {
  if (!source || replacements.length === 0) return source;
  const { masked, restore } = maskProtectedCodeAndHtmlSpans(source, {
    protectHtmlBlocks: true,
  });
  let working = masked;
  for (const { original, repaired } of replacements) {
    if (!original || original === repaired) continue;
    if (working.includes(original)) {
      working = working.split(original).join(repaired);
    }
  }
  return restore(working);
}

function retryDisplayRegexOnRepairedTextOnce(
  repairedText: string,
  pass1: RunTheaterDisplayRegexResult,
  scripts: TheaterDisplayRegexScriptLike[] | null | undefined,
  options: {
    floorDepth: number;
    charName?: string;
    userName?: string;
    statData?: Record<string, unknown> | null;
  },
): RunTheaterDisplayRegexResult {
  const pass1SentinelRe = /@@ELAINA_TAVERN_WIDGET_(\d+)@@/g;
  const maskedPass1Text = repairedText.replace(
    pass1SentinelRe,
    "\u0000ELAINA_P1_WIDGET_$1\u0000",
  );
  const pass2 = runTheaterDisplayRegexScripts(maskedPass1Text, scripts, {
    widgetPolicy: "capture",
    floorDepth: options.floorDepth,
    charName: options.charName,
    userName: options.userName,
    statData: options.statData,
    normalizeStaticLightHtml: normalizeStaticLightHtmlFragment,
  });

  const baseOffset = pass1.inlineWidgets.length;
  const shiftSentinels = (value: string): string =>
    value.includes(TAVERN_WIDGET_SENTINEL_PREFIX)
      ? value.replace(
          pass1SentinelRe,
          (_m, rawIdx: string) =>
            `${TAVERN_WIDGET_SENTINEL_PREFIX}${baseOffset + Number(rawIdx)}@@`,
        )
      : value;

  const mergedInlineWidgets: CapturedTheaterHtmlWidget[] = [
    ...pass1.inlineWidgets,
    ...pass2.inlineWidgets.map((w, idx) => ({
      ...w,
      id: `${w.id}_retry_${idx}`,
      html: shiftSentinels(w.html),
    })),
  ];
  const mergedConsumedSlots = new Set<number>(pass1.consumedInlineSlots);
  for (const slot of pass2.consumedInlineSlots) {
    mergedConsumedSlots.add(baseOffset + slot);
  }
  const mergedStatusWidgets = dedupeStatusWidgets([
    ...pass1.statusWidgets,
    ...pass2.statusWidgets
      .filter((w) => !w.isSyntheticStatus)
      .map((w, idx) => ({
        ...w,
        id: `${w.id}_retry_${idx}`,
        html: shiftSentinels(w.html),
      })),
  ]);
  const mergedSharedStyles = [...pass1.sharedStyles];
  for (const css of pass2.sharedStyles) {
    if (!mergedSharedStyles.includes(css)) {
      mergedSharedStyles.push(css);
    }
  }

  const mergedText = shiftSentinels(pass2.text).replace(
    /\u0000ELAINA_P1_WIDGET_(\d+)\u0000/g,
    (_m, rawIdx: string) => `${TAVERN_WIDGET_SENTINEL_PREFIX}${rawIdx}@@`,
  );

  return {
    text: mergedText,
    inlineWidgets: mergedInlineWidgets,
    consumedInlineSlots: mergedConsumedSlots,
    statusWidgets: mergedStatusWidgets,
    sharedStyles: mergedSharedStyles,
  };
}

// ── Post-</game> Stray OOC Extraction ───────────────────────────────────────────────────────

const POST_GAME_BOUNDARY_SENTINEL = "@@ELAINA_POST_GAME_BOUNDARY@@";
const POST_GAME_BOUNDARY_SENTINEL_RE = /@@ELAINA_POST_GAME_BOUNDARY@@/g;
const POST_GAME_MIN_INNER_CHARS = 60;
const POST_GAME_PROTOCOL_BLOCK_RE =
  /<(?:options|option_list|options_list|action_options|action_list|choices|choice_list|suggestions|ta_choices|tw_choices|sparks|summary|comment|UpdateVariable|GlobalUpdateVariable(?:_[A-Za-z0-9_-]+)?|MemoryTableUpdate|StatusPlaceHolderImpl|Status_block|status_block|status_bar|status_panel|ta_status|tw_status|ta_hub|tw_hub|ta_record|tw_record|mind_log|mind_veil|details)\b[^>]*\/?>/i;
const POST_GAME_NY_GEMINI_SMALL_RE =
  /<small\b[^>]*>[\s\S]*?1\uFE0F?\u20E3[\s\S]*?2\uFE0F?\u20E3[\s\S]*?<\/small>/i;
const POST_GAME_EXPLICIT_OOC_LINE_RE =
  /^[ \t]*(?:[（(\[【*_>]+[ \t]*)?(?:ooc(?=[ \t]*[:：)\]】*_]|$|\s)|(?:作者(?:附注|注|碎碎念|的话|留言|说明)|附注|编者注|备注|碎碎念|author(?:'s)?\s*note|note|p\.?s\.?)[ \t]*[:：]|(?:喵呜|本喵))/im;

/**
 * Detects an explicit closed `<game>...</game>` story wrapper with substantial inner prose
 * (`>= 60` non-whitespace chars) followed by either a post-game protocol block
 * (`<options>`, `<summary>`, `<comment>`, `<UpdateVariable>`, `<StatusPlaceHolderImpl/>`, etc.)
 * or an explicit OOC/meow/author-note line (even when `<options>`/`<summary>` are omitted).
 * Skips fenced code blocks, inline backticks, HTML comments, thinking blocks, and closed
 * protocol tags so quoted `</game>` examples can never trigger or shift the boundary.
 */
function detectClosedGameBoundary(source: string): { closeEnd: number } | null {
  if (!source || !/<\/game\s*>/i.test(source)) return null;

  const tokenRe =
    /```[\s\S]*?```|`[^`\r\n]+`|<!--[\s\S]*?-->|<(think_nya~?|report_nya~?|recorder_thinking|antml:thinking|seed:think|thinking|thought|think|reasoning|scratchpad|cot|[A-Za-z0-9_-]+_cot|comment|summary|UpdateVariable|GlobalUpdateVariable(?:_[A-Za-z0-9_-]+)?|MemoryTableUpdate)\b[^>]*>[\s\S]*?<\/\1\s*>|(<game(?:\s[^>]*)?>)|(<\/game\s*>)/gi;

  let firstOpenEnd = -1;
  let lastCloseStart = -1;
  let lastCloseEnd = -1;
  let m: RegExpExecArray | null;
  while ((m = tokenRe.exec(source)) !== null) {
    if (m[2]) {
      if (firstOpenEnd === -1) {
        firstOpenEnd = m.index + m[0].length;
      }
    } else if (m[3] && firstOpenEnd !== -1) {
      lastCloseStart = m.index;
      lastCloseEnd = m.index + m[0].length;
    }
  }

  if (firstOpenEnd === -1 || lastCloseEnd === -1 || lastCloseStart <= firstOpenEnd) {
    return null;
  }

  const innerBody = source.slice(firstOpenEnd, lastCloseStart);
  const innerNonWsLen = innerBody
    .replace(/<\/?game\b[^>]*>/gi, "")
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(/\s+/g, "").length;
  if (innerNonWsLen < POST_GAME_MIN_INNER_CHARS) {
    return null;
  }

  const afterGame = source.slice(lastCloseEnd);
  if (!afterGame.trim()) {
    return null;
  }
  const afterGameNoComments = afterGame.replace(/<!--[\s\S]*?-->/g, "");
  const hasPostGameProtocol =
    POST_GAME_PROTOCOL_BLOCK_RE.test(afterGame) ||
    POST_GAME_NY_GEMINI_SMALL_RE.test(afterGame) ||
    POST_GAME_EXPLICIT_OOC_LINE_RE.test(afterGameNoComments);
  if (!hasPostGameProtocol) {
    return null;
  }

  return { closeEnd: lastCloseEnd };
}

function insertPostGameBoundarySentinel(source: string): string {
  const boundary = detectClosedGameBoundary(source);
  if (!boundary) return source;
  return `${source.slice(0, boundary.closeEnd)}\n${POST_GAME_BOUNDARY_SENTINEL}\n${source.slice(boundary.closeEnd)}`;
}

function cleanStrayPostGamePlainText(raw: string): string {
  return decodeBasicHtmlEntities(
    raw
      .replace(/@@ELAINA_(?:TAVERN_WIDGET|PRESET_META|FOLD_BLOCK|BANNER_BLOCK|HTML_BLOCK)_\d+@@/g, "")
      .replace(POST_GAME_BOUNDARY_SENTINEL_RE, "")
      .replace(/<!--[\s\S]*?-->/g, "")
      .replace(/<br\s*\/?>/gi, "\n")
      .replace(/<\/?(?:p|div|li)\b[^>]*>/gi, "\n")
      .replace(/`[^`\r\n]+`|<[^>]+>/g, (m: string) => (m.startsWith("`") ? m : ""))
      .replace(/\r\n?/g, "\n")
      .replace(/\n{3,}/g, "\n\n")
      .trim(),
  ).trim();
}

function extractPostGameStrayOocFromTavernWorking(working: string): {
  working: string;
  strayOoc: string;
} {
  const boundaryIdx = working.indexOf(POST_GAME_BOUNDARY_SENTINEL);
  if (boundaryIdx === -1) {
    return { working, strayOoc: "" };
  }
  const beforeBoundary = working
    .slice(0, boundaryIdx)
    .replace(POST_GAME_BOUNDARY_SENTINEL_RE, "");
  const afterBoundary = working
    .slice(boundaryIdx + POST_GAME_BOUNDARY_SENTINEL.length)
    .replace(POST_GAME_BOUNDARY_SENTINEL_RE, "");

  const keptAfterParts: string[] = [];
  const strayPlainParts: string[] = [];
  const parts = afterBoundary.split(/(@@ELAINA_TAVERN_WIDGET_\d+@@)/g);

  for (const part of parts) {
    if (!part) continue;
    if (part.startsWith(TAVERN_WIDGET_SENTINEL_PREFIX)) {
      keptAfterParts.push(part);
      continue;
    }
    const cleanPart = part.replace(/<!--[\s\S]*?-->/g, "").trim();
    if (!cleanPart) continue;
    const segments = splitTavernProseAndHtmlSegments(cleanPart);
    for (const seg of segments) {
      if (seg.kind === "html") {
        keptAfterParts.push(seg.text);
      } else {
        const cleaned = cleanStrayPostGamePlainText(seg.text);
        if (cleaned && !isPresetMetaPlaceholderBody(cleaned)) {
          strayPlainParts.push(cleaned);
        }
      }
    }
  }

  const rebuiltWorking =
    keptAfterParts.length > 0
      ? `${beforeBoundary}\n\n${keptAfterParts.join("\n\n")}`
      : beforeBoundary;

  return {
    working: rebuiltWorking,
    strayOoc: strayPlainParts.join("\n\n").trim(),
  };
}

function extractPostGameStrayOocFromGrimoireProse(prose: string): {
  prose: string;
  strayOoc: string;
} {
  const boundaryIdx = prose.indexOf(POST_GAME_BOUNDARY_SENTINEL);
  if (boundaryIdx === -1) {
    return { prose, strayOoc: "" };
  }
  const beforeBoundary = prose
    .slice(0, boundaryIdx)
    .replace(POST_GAME_BOUNDARY_SENTINEL_RE, "")
    .trim();
  const afterBoundary = prose
    .slice(boundaryIdx + POST_GAME_BOUNDARY_SENTINEL.length)
    .replace(POST_GAME_BOUNDARY_SENTINEL_RE, "");

  const keptAfterParts: string[] = [];
  const strayPlainParts: string[] = [];
  const parts = afterBoundary.split(/(@@ELAINA_(?:FOLD|BANNER|HTML)_BLOCK_\d+@@)/g);

  for (const part of parts) {
    if (!part) continue;
    if (/^@@ELAINA_(?:FOLD|BANNER|HTML)_BLOCK_\d+@@$/.test(part)) {
      keptAfterParts.push(part);
      continue;
    }
    const cleaned = cleanStrayPostGamePlainText(part);
    if (cleaned && !isPresetMetaPlaceholderBody(cleaned)) {
      strayPlainParts.push(cleaned);
    }
  }

  const rebuiltProse =
    keptAfterParts.length > 0
      ? [beforeBoundary, ...keptAfterParts].filter(Boolean).join("\n\n").trim()
      : beforeBoundary;

  return {
    prose: rebuiltProse,
    strayOoc: strayPlainParts.join("\n\n").trim(),
  };
}

function foldStrayPostGameOocIntoMetaNotes(
  notes: TheaterPresetMetaNote[],
  rawStrayText: string,
): TheaterPresetMetaNote[] {
  const strayText = rawStrayText.trim();
  if (!strayText || isPresetMetaPlaceholderBody(strayText)) {
    return notes;
  }
  const exactIdx = notes.findIndex(
    (n) => n.kind === "comment" && n.label === "作者附注",
  );
  const targetIdx =
    exactIdx !== -1 ? exactIdx : notes.findIndex((n) => n.kind === "comment");
  if (targetIdx !== -1) {
    const existing = notes[targetIdx];
    const existingContent = existing.content.trim();
    if (existingContent.includes(strayText)) {
      return notes;
    }
    const updated = [...notes];
    updated[targetIdx] = {
      ...existing,
      content: existingContent ? `${existingContent}\n\n${strayText}` : strayText,
    };
    return updated;
  }
  return [
    ...notes,
    {
      id: `post_game_ooc_meta_${notes.length}`,
      label: "作者附注",
      kind: "comment",
      content: strayText,
    },
  ];
}

// ── Main Canonical Turn Builder ─────────────────────────────────────────────────────────────

/**
 * Builds the single headless `CanonicalTheaterTurn` IR for either `"grimoire"` or `"tavern_compat"`.
 *
 * Hard Invariants enforced here:
 * 1. `tavern_compat` NEVER runs heuristic status extraction (`heuristicStatusExtraction: false`).
 * 2. `tavern_compat` uses verbatim chained-sentinel lookahead & lookbehind-safe regex callbacks
 *    via `runTheaterDisplayRegexScripts(..., { widgetPolicy: "capture" })`.
 * 3. `tavern_compat` live streaming (`isStreaming: true`) runs ZERO display regexes and emits
 *    ZERO widgets/iframes, only stripping unclosed streaming blocks & XML wrappers.
 * 4. `readableParagraphs` is precomputed ONCE in exact 1-to-1 order with rendered prose blocks.
 */
export function buildCanonicalTheaterTurn(
  input: CanonicalTheaterTurnInput,
): CanonicalTheaterTurn {
  const isStreaming = Boolean(input.isStreaming);
  const charName = input.macroNames?.charName ?? input.charName;
  const userName = input.macroNames?.userName ?? input.userName;
  const floorDepth =
    typeof input.floorDepth === "number" &&
    Number.isFinite(input.floorDepth) &&
    input.floorDepth >= 0
      ? Math.floor(input.floorDepth)
      : 0;

  // Skip deep MVU `statData` macro expansion & dossier conversion while streaming tokens at 30-60 FPS
  // (status dossier bars are hidden during live streaming and recomputed once on turn completion).
  const effectiveStatData = isStreaming
    ? input.statData
    : (expandStatDataMacroStrings(input.statData, charName, userName) ?? input.statData);
  const hasMvuStatData = Boolean(
    !isStreaming && effectiveStatData && Object.keys(effectiveStatData).length > 0,
  );
  const mvuBlocks = hasMvuStatData ? convertStatDataToStatusBlocks(effectiveStatData) : [];
  const staleMvu =
    !isStreaming &&
    (input.currentMessageId ?? 0) > 0 &&
    hasMvuStatData &&
    !/<UpdateVariable[\s\S]*?<\/UpdateVariable>/i.test(input.rawSource ?? "");

  // ── Pipeline A: TavernCompat ──────────────────────────────────────────────────────────────
  if (input.pipeline === "tavern_compat") {
    // Hard Invariant #3: live streaming bypasses display regexes and emits 0 iframes/widgets.
    if (isStreaming) {
      const split = extractTheaterThinkingBlocks(input.rawSource ?? "", { isStreaming: true });
      const cleaned = expandLegacyAngleMacros(
        unwrapCustomXmlWrapperTags(
          stripUnclosedStreamingBlocks(
            stripRawVariableUpdateBlocks(split.prose)
              .replace(/<!--[\s\S]*?-->/g, "")
              .replace(STREAMING_STRIP_CLOSED_OR_UNCLOSED_BLOCKS_RE, ""),
          ),
          { unwrapStatusWrappers: true, unwrapUnderscoreTags: true },
        ),
        userName,
        charName,
      )
        .replace(/\r\n?/g, "\n")
        .replace(/^(?:[ \t]*\n)+/, "")
        .replace(/\n{3,}/g, "\n\n");

      const streamParagraphs = cleaned ? splitTavernProseParagraphs(cleaned) : [];
      const blocks: CanonicalTheaterBlock[] =
        streamParagraphs.length > 0
          ? [{ kind: "prose", paragraphs: streamParagraphs, firstParagraphIndex: 0 }]
          : [];

      return {
        pipeline: "tavern_compat",
        isStreaming: true,
        prose: cleaned.trim(),
        blocks,
        readableParagraphs: streamParagraphs,
        thinkingText: mergeThinkingText(input.externalThinkingText, split.thinkingText),
        hasPresetManagedThinkingUi: false,
        nativeSparks: [],
        inlineWidgets: [],
        statusWidgets: [],
        sharedStyles: [],
        presetMetaNotes: [],
        status: {
          mvuBlocks,
          heuristicBlocks: [],
          effectiveBlocks: mvuBlocks,
          totalFields: countStatusFields(mvuBlocks),
          htmlWidgets: [],
          staleMvu,
        },
        editSpan: null,
      };
    }

    // Finalized TavernCompat pipeline (Hard Invariant #1: zero heuristic status disassembly)
    const thinkingSplit = extractTheaterThinkingBlocks(input.rawSource ?? "");
    const inlineThinking = thinkingSplit.thinkingText?.trim() || undefined;
    const expandedSource = expandLegacyAngleMacros(thinkingSplit.prose, userName, charName);

    // Stage standalone preset `<comment>` and `<summary>` blocks into the unified Preset Meta
    // Rail (`presetMetaNotes`) while:
    // - skipping fenced code blocks & inline backtick spans (so `` `<summary>` `` inside `<comment>` is never hijacked)
    // - preserving HTML `<details>...<summary>...</summary>...</details>`
    // - ignoring placeholder-only bodies matching `^[.…·\-_\s]+$`
    const stagedPresetMetaNotes: TheaterPresetMetaNote[] = [];
    const stagePresetMetaNote = (note: TheaterPresetMetaNote): string => {
      const slot = stagedPresetMetaNotes.length;
      stagedPresetMetaNotes.push(note);
      return `\n\n@@ELAINA_PRESET_META_${slot}@@\n\n`;
    };
    const pushStandalonePresetMeta = (
      label: string,
      kind: TheaterPresetMetaKind,
      rawInner: string,
      idPrefix: string,
    ): string => {
      const cleanBody = rawInner
        .replace(/@@ELAINA_(?:TAVERN_WIDGET|PRESET_META)_\d+@@/g, "")
        .replace(POST_GAME_BOUNDARY_SENTINEL_RE, "")
        .replace(/<br\s*\/?>/gi, "\n")
        .replace(/<\/?(?:p|div|li)\b[^>]*>/gi, "\n")
        .replace(/`[^`\r\n]+`|<[^>]+>/g, (m: string) => (m.startsWith("`") ? m : ""))
        .replace(/\r\n?/g, "\n")
        .replace(/\n{3,}/g, "\n\n")
        .trim();
      if (!cleanBody || isPresetMetaPlaceholderBody(cleanBody)) return "";
      return stagePresetMetaNote({
        id: `${idPrefix}_${stagedPresetMetaNotes.length}`,
        label,
        kind,
        content: cleanBody,
      });
    };
    const extractStandaloneCommentBlocks = (src: string): string =>
      src.replace(
        /```[\s\S]*?```|`[^`\r\n]+`|<comment\b[^>]*>([\s\S]*?)<\/comment\s*>/gi,
        (full, inner: string | undefined) =>
          inner === undefined
            ? full
            : pushStandalonePresetMeta("作者附注", "comment", inner, "preset_comment_meta"),
      );
    const extractUnclosedTrailingComment = (src: string): string =>
      src.replace(
        /```[\s\S]*?```|`[^`\r\n]+`|<comment\b[^>]*>([\s\S]*)$/gi,
        (full, inner: string | undefined) =>
          inner === undefined
            ? full
            : pushStandalonePresetMeta("作者附注", "comment", inner, "preset_comment_meta"),
      );
    const extractStandaloneSummaryBlocks = (src: string): string =>
      src.replace(
        /```[\s\S]*?```|`[^`\r\n]+`|<details\b[^>]*>[\s\S]*?<\/details\s*>|<summary\b[^>]*>([\s\S]*?)<\/summary\s*>/gi,
        (full, inner: string | undefined, offset: number, srcText: string) => {
          if (inner === undefined) return full;
          if (/<details\b[^>]*>\s*$/i.test(srcText.slice(Math.max(0, offset - 200), offset))) {
            return full;
          }
          return pushStandalonePresetMeta("本幕小结", "summary", inner, "preset_summary_meta");
        },
      );

    // Pre-regex extraction guard: when no active display regex targets `<comment>` or `<summary>`,
    // extract standalone blocks BEFORE `runTheaterDisplayRegexScripts` runs so card MVU unclosed-tag
    // cleanup regexes (e.g. `/<UpdateVariable...>(?!.*<\/UpdateVariable...>)\s*(.*)\s*$/gsi`)
    // cannot match backtick-quoted tags inside `<comment>`/`<summary>` and swallow `</comment>`.
    const activeDisplayScripts = (input.scripts ?? []).filter((s) => {
      if (!s || s.enabled === false || !s.findRegex?.trim()) return false;
      if (!s.markdownOnly || s.promptOnly) return false;
      if (
        typeof s.minDepth === "number" &&
        Number.isFinite(s.minDepth) &&
        floorDepth < s.minDepth
      ) {
        return false;
      }
      if (
        typeof s.maxDepth === "number" &&
        Number.isFinite(s.maxDepth) &&
        floorDepth > s.maxDepth
      ) {
        return false;
      }
      if (
        s.placement &&
        s.placement.length > 0 &&
        !s.placement.includes("ai_output")
      ) {
        return false;
      }
      return true;
    });
    const hasDisplayRegexForComment = activeDisplayScripts.some((s) =>
      /comment/i.test(s.findRegex),
    );
    const hasDisplayRegexForSummary = activeDisplayScripts.some(
      (s) =>
        /summary/i.test(s.findRegex) ||
        (/options/i.test(s.findRegex) && /comment/i.test(s.findRegex)),
    );

    const declaredTagSpecs = extractDeclaredDisplayBracketTagSpecs(
      input.scripts,
      floorDepth,
    );
    let preRegexSource = insertPostGameBoundarySentinel(expandedSource);
    if (!hasDisplayRegexForComment) {
      preRegexSource = extractStandaloneCommentBlocks(preRegexSource);
    }
    if (!hasDisplayRegexForSummary) {
      preRegexSource = extractStandaloneSummaryBlocks(preRegexSource);
    }
    if (declaredTagSpecs.length > 0) {
      preRegexSource = normalizeDeclaredFullwidthBracketTags(
        preRegexSource,
        declaredTagSpecs,
      );
      preRegexSource = recoverBareDeclaredBracketTags(
        preRegexSource,
        declaredTagSpecs,
      );
    }

    let regexResult = runTheaterDisplayRegexScripts(preRegexSource, input.scripts, {
      widgetPolicy: "capture",
      floorDepth,
      charName,
      userName,
      statData: effectiveStatData,
      normalizeStaticLightHtml: normalizeStaticLightHtmlFragment,
    });

    if (
      declaredTagSpecs.some((s) => s.expectedPipes !== null && s.expectedPipes >= 1)
    ) {
      const repaired = repairUnconsumedSingleLineBracketTags(
        regexResult.text,
        declaredTagSpecs,
      );
      if (repaired.repairedCount > 0) {
        const patchedPreRegex = applySingleLineBracketTagRepairsOutsideProtected(
          preRegexSource,
          repaired.replacements,
        );
        if (patchedPreRegex !== preRegexSource) {
          regexResult = runTheaterDisplayRegexScripts(patchedPreRegex, input.scripts, {
            widgetPolicy: "capture",
            floorDepth,
            charName,
            userName,
            statData: effectiveStatData,
            normalizeStaticLightHtml: normalizeStaticLightHtmlFragment,
          });
        } else {
          regexResult = retryDisplayRegexOnRepairedTextOnce(
            repaired.text,
            regexResult,
            input.scripts,
            {
              floorDepth,
              charName,
              userName,
              statData: effectiveStatData,
            },
          );
        }
      }
    }

    let working = regexResult.text;
    const { inlineWidgets, consumedInlineSlots, statusWidgets, sharedStyles } = regexResult;

    // Pass 2: Harvest unmatched native sparks (including Ny-Gemini `<small>` w/ `tips:` stripped)
    // before stripping unmatched option blocks, unwrapping XML wrappers, and hoisting raw HTML.
    const nativeSparks = extractTheaterNativeSparks(working);
    if (UNMATCHED_OPTION_LIST_STRIP_RE.test(working)) {
      UNMATCHED_OPTION_LIST_STRIP_RE.lastIndex = 0;
      working = working.replace(UNMATCHED_OPTION_LIST_STRIP_RE, "");
    }
    if (nativeSparks.length > 0) {
      if (HARVESTED_OPTIONS_STRIP_RE.test(working)) {
        HARVESTED_OPTIONS_STRIP_RE.lastIndex = 0;
        working = working.replace(HARVESTED_OPTIONS_STRIP_RE, "");
      }
      if (NY_GEMINI_SMALL_OPTIONS_STRIP_RE.test(working)) {
        NY_GEMINI_SMALL_OPTIONS_STRIP_RE.lastIndex = 0;
        working = working.replace(NY_GEMINI_SMALL_OPTIONS_STRIP_RE, "");
      }
    }

    // Post-regex sweep: catch any `<comment>`/`<summary>` emitted or left unconsumed by display
    // regexes, plus defense-in-depth capture for truncated unclosed trailing `<comment>...$`.
    working = extractStandaloneSummaryBlocks(
      extractUnclosedTrailingComment(extractStandaloneCommentBlocks(working)),
    );

    const hadStatusBlockWrapper = /<Status_block\b/i.test(working);
    working = expandLegacyAngleMacros(
      stripRawMvuProtocolTagsForTavern(working),
      userName,
      charName,
    );
    if (hadStatusBlockWrapper && /<details\b/i.test(working)) {
      working = normalizeStaticLightHtmlFragment(working, { isStatusContext: true });
    }
    working = extractRawEmbeddedHtmlBlocks(working, inlineWidgets, consumedInlineSlots);

    // Final zero-leak sentinel sweep across all widgets before inspecting or building blocks.
    for (const w of inlineWidgets) {
      if (w.html.includes(TAVERN_WIDGET_SENTINEL_PREFIX)) {
        w.html = expandNestedWidgetSentinels(w.html, inlineWidgets, consumedInlineSlots);
        w.isStaticLightHtml = !w.isStatusWidget && isStaticLightHtmlMarkup(w.html);
        if (w.isStaticLightHtml) {
          w.html = normalizeStaticLightHtmlFragment(w.html);
        }
      }
      if (w.html.includes("@@ELAINA_PRESET_META_")) {
        w.html = w.html.replace(/@@ELAINA_PRESET_META_\d+@@/g, "");
      }
      if (w.html.includes(POST_GAME_BOUNDARY_SENTINEL)) {
        w.html = w.html.replace(POST_GAME_BOUNDARY_SENTINEL_RE, "");
      }
    }
    for (const w of statusWidgets) {
      if (w.html.includes(TAVERN_WIDGET_SENTINEL_PREFIX)) {
        w.html = expandNestedWidgetSentinels(w.html, inlineWidgets, consumedInlineSlots);
      }
      if (w.html.includes("@@ELAINA_PRESET_META_")) {
        w.html = w.html.replace(/@@ELAINA_PRESET_META_\d+@@/g, "");
      }
      if (w.html.includes(POST_GAME_BOUNDARY_SENTINEL)) {
        w.html = w.html.replace(POST_GAME_BOUNDARY_SENTINEL_RE, "");
      }
    }

    // Route captured preset-level auxiliary `<details>` widgets (`transam-fold` excl.
    // `data-ta-view="thinking-stream"`, `hm-past`, `elaina-preset-fold`, and bare/unstyled
    // standard preset headings like `摘要`, `Previous events`, `背景剧情`, `内心`) into
    // `presetMetaNotes` while leaving card-authored `<details>` components completely intact.
    const widgetMetaNotesBySlot = new Map<number, TheaterPresetMetaNote[]>();
    for (let idx = 0; idx < inlineWidgets.length; idx++) {
      if (consumedInlineSlots.has(idx)) continue;
      const w = inlineWidgets[idx];
      if (!w || w.isStatusWidget) continue;
      const trimmedHtml = w.html.trim();
      if (!trimmedHtml || !/^<details\b/i.test(trimmedHtml)) continue;
      const extracted = extractPresetMetaDetailsFromText(trimmedHtml, {
        idPrefix: `widget_meta_${idx}`,
        startIndex: 0,
      });
      if (extracted.matchedCount > 0 && extracted.text.trim() === "") {
        consumedInlineSlots.add(idx);
        if (extracted.notes.length > 0) {
          widgetMetaNotesBySlot.set(idx, extracted.notes);
        }
      }
    }

    // Also inspect top-level `<details>...</details>` blocks remaining in `working`.
    const workingDetailsMeta = extractPresetMetaDetailsFromText(working, {
      idPrefix: "working_meta",
      startIndex: stagedPresetMetaNotes.length,
      emitMarker: (note) => stagePresetMetaNote(note),
    });
    working = workingDetailsMeta.text;

    // Collect all preset meta notes in exact document order and strip temporary markers.
    const orderedPresetMetaNotesRaw: TheaterPresetMetaNote[] = [];
    const seenStagedSlots = new Set<number>();
    const seenWidgetMetaSlots = new Set<number>();
    if (stagedPresetMetaNotes.length > 0 || widgetMetaNotesBySlot.size > 0) {
      const orderScanRe = /@@ELAINA_(?:PRESET_META|TAVERN_WIDGET)_(\d+)@@/g;
      let om: RegExpExecArray | null;
      while ((om = orderScanRe.exec(working)) !== null) {
        const slotIdx = Number(om[1]);
        if (om[0].startsWith("@@ELAINA_PRESET_META_")) {
          const note = stagedPresetMetaNotes[slotIdx];
          if (note && !seenStagedSlots.has(slotIdx)) {
            seenStagedSlots.add(slotIdx);
            orderedPresetMetaNotesRaw.push(note);
          }
        } else {
          const widgetNotes = widgetMetaNotesBySlot.get(slotIdx);
          if (widgetNotes && !seenWidgetMetaSlots.has(slotIdx)) {
            seenWidgetMetaSlots.add(slotIdx);
            orderedPresetMetaNotesRaw.push(...widgetNotes);
          }
        }
      }
      for (let i = 0; i < stagedPresetMetaNotes.length; i++) {
        if (!seenStagedSlots.has(i)) {
          orderedPresetMetaNotesRaw.push(stagedPresetMetaNotes[i]);
        }
      }
      for (const [slotIdx, widgetNotes] of widgetMetaNotesBySlot.entries()) {
        if (!seenWidgetMetaSlots.has(slotIdx)) {
          orderedPresetMetaNotesRaw.push(...widgetNotes);
        }
      }
      working = working.replace(/@@ELAINA_PRESET_META_\d+@@/g, "");
    }
    let presetMetaNotes = dedupePresetMetaNotes(orderedPresetMetaNotesRaw);

    if (working.includes(POST_GAME_BOUNDARY_SENTINEL)) {
      const postGameSplit = extractPostGameStrayOocFromTavernWorking(working);
      working = postGameSplit.working;
      if (postGameSplit.strayOoc) {
        presetMetaNotes = foldStrayPostGameOocIntoMetaNotes(
          presetMetaNotes,
          postGameSplit.strayOoc,
        );
      }
    }

    // Build both coarse `tavernCompatBlocks` (prose chunk | widget) and canonical
    // `blocks` (prose group | light_html | widget) + exact 1-to-1 `readableParagraphs`.
    const tavernCompatBlocks: Array<
      | { kind: "prose"; text: string }
      | { kind: "widget"; widget: CapturedTheaterHtmlWidget }
    > = [];
    const canonicalBlocks: CanonicalTheaterBlock[] = [];
    const readableParagraphs: string[] = [];
    const proseParts: string[] = [];
    let seenProse = false;
    let cursor = 0;

    const appendProseChunk = (chunk: string) => {
      tavernCompatBlocks.push({ kind: "prose", text: chunk });
      proseParts.push(chunk);
      seenProse = true;

      const segments = splitTavernProseAndHtmlSegments(chunk);
      for (const seg of segments) {
        if (seg.kind === "prose") {
          const paraIdx = readableParagraphs.length;
          readableParagraphs.push(seg.text);
          const last = canonicalBlocks[canonicalBlocks.length - 1];
          if (last && last.kind === "prose") {
            last.paragraphs.push(seg.text);
          } else {
            canonicalBlocks.push({
              kind: "prose",
              paragraphs: [seg.text],
              firstParagraphIndex: paraIdx,
            });
          }
        } else {
          canonicalBlocks.push({
            kind: "light_html",
            html: seg.text,
            isBlockHtml: Boolean(seg.isBlockHtml),
          });
        }
      }
    };

    const sentinelScanRe = new RegExp(TAVERN_WIDGET_SENTINEL_RE.source, "g");
    let sm: RegExpExecArray | null;
    while ((sm = sentinelScanRe.exec(working)) !== null) {
      const chunk = working
        .slice(cursor, sm.index)
        .replace(/<!--[\s\S]*?-->/g, "")
        .replace(/\r\n?/g, "\n")
        .replace(/\n{3,}/g, "\n\n")
        .trim();
      if (chunk) {
        appendProseChunk(chunk);
      }
      const wIdx = Number(sm[1]);
      const widget = inlineWidgets[wIdx];
      if (widget && !consumedInlineSlots.has(wIdx)) {
        widget.placement = seenProse ? "after_prose" : "before_prose";
        tavernCompatBlocks.push({ kind: "widget", widget });
        canonicalBlocks.push({ kind: "widget", widget });
      }
      cursor = sm.index + sm[0].length;
    }

    const tailChunk = working
      .slice(cursor)
      .replace(/<!--[\s\S]*?-->/g, "")
      .replace(/@@ELAINA_TAVERN_WIDGET_\d+@@/g, "")
      .replace(/\r\n?/g, "\n")
      .replace(/\n{3,}/g, "\n\n")
      .trim();
    if (tailChunk) {
      appendProseChunk(tailChunk);
    }

    const visibleInlineWidgets = inlineWidgets.filter((_, idx) => !consumedInlineSlots.has(idx));
    const prose = proseParts.join("\n\n").trim();
    const isPureInteractivePage = prose.length === 0 && visibleInlineWidgets.length > 0;
    const effectiveStatusWidgets = dedupeStatusWidgets(
      isPureInteractivePage
        ? statusWidgets.filter((w) => !w.isSyntheticStatus)
        : statusWidgets,
    );

    const tavernCompatPage: TavernCompatPageProjection = {
      prose,
      thinkingText: inlineThinking,
      ...(nativeSparks.length > 0 ? { nativeSparks } : {}),
      blocks: tavernCompatBlocks,
      inlineWidgets: visibleInlineWidgets,
      statusWidgets: effectiveStatusWidgets,
      ...(sharedStyles.length > 0 ? { sharedStyles } : {}),
      ...(presetMetaNotes.length > 0 ? { presetMetaNotes } : {}),
    };

    return {
      pipeline: "tavern_compat",
      isStreaming: false,
      prose,
      blocks: canonicalBlocks,
      readableParagraphs,
      thinkingText: mergeThinkingText(input.externalThinkingText, inlineThinking),
      hasPresetManagedThinkingUi: detectPresetManagedThinkingUi(
        visibleInlineWidgets,
        tavernCompatBlocks,
        presetMetaNotes,
      ),
      nativeSparks,
      inlineWidgets: visibleInlineWidgets,
      statusWidgets: effectiveStatusWidgets,
      sharedStyles,
      presetMetaNotes,
      status: {
        mvuBlocks,
        heuristicBlocks: [],
        effectiveBlocks: mvuBlocks,
        totalFields: countStatusFields(mvuBlocks),
        htmlWidgets: effectiveStatusWidgets,
        staleMvu,
      },
      editSpan: splitGrimoireEditWrapper(
        input.displaySourceForEdit ?? prose,
        input.rawSource,
      ),
      tavernCompatPage,
    };
  }

  // ── Pipeline B: Grimoire ──────────────────────────────────────────────────────────────────
  const statusExtractMode = input.statusExtractMode ?? "auto";
  const macroNames = { userName, charName };
  const inputBeats: CanonicalTheaterBeatInput[] =
    input.beats && input.beats.length > 0
      ? input.beats
      : [{ sequence: 0, displayText: input.rawSource ?? "" }];

  const useTurnRawOutput =
    inputBeats.length === 1 &&
    Boolean(input.rawSource && input.rawSource.trim());

  const grimoireBeats: Array<{
    sequence: number;
    speakerId?: string;
    extracted: ExtractedTheaterContent;
  }> = [];
  const canonicalBlocks: CanonicalTheaterBlock[] = [];
  const readableParagraphs: string[] = [];
  const heuristicBlocks: TheaterStatusBlock[] = [];
  const allSparks: string[] = [];
  const allPresetMetaNotes: TheaterPresetMetaNote[] = [];
  const inlineThinkingParts: string[] = [];
  const proseParts: string[] = [];

  const declaredTagSpecs = extractDeclaredDisplayBracketTagSpecs(
    input.scripts,
    floorDepth,
  );
  const canRetryGrimoireSingleLinePipeRepair =
    !isStreaming &&
    declaredTagSpecs.some((s) => s.expectedPipes !== null && s.expectedPipes >= 1);

  for (let bIdx = 0; bIdx < inputBeats.length; bIdx++) {
    const beat = inputBeats[bIdx];
    const rawBeatSource = useTurnRawOutput && bIdx === 0 ? input.rawSource : beat.displayText;
    const rawWithGameBoundary =
      !isStreaming && statusExtractMode !== "preserve_raw"
        ? insertPostGameBoundarySentinel(rawBeatSource)
        : rawBeatSource;
    let sourceText =
      declaredTagSpecs.length > 0
        ? normalizeDeclaredFullwidthBracketTags(rawWithGameBoundary, declaredTagSpecs)
        : rawWithGameBoundary;
    if (!isStreaming && declaredTagSpecs.length > 0) {
      sourceText = recoverBareDeclaredBracketTags(sourceText, declaredTagSpecs);
    }
    let extracted = extractTheaterStatusBlocks(
      sourceText,
      statusExtractMode,
      false,
      input.scripts,
      macroNames,
      { isStreaming, floorDepth },
    );
    if (canRetryGrimoireSingleLinePipeRepair && extracted.prose.includes("[")) {
      const repaired = repairUnconsumedSingleLineBracketTags(
        extracted.prose,
        declaredTagSpecs,
      );
      if (repaired.repairedCount > 0) {
        const patchedSource = applySingleLineBracketTagRepairsOutsideProtected(
          sourceText,
          repaired.replacements,
        );
        if (patchedSource !== sourceText) {
          extracted = extractTheaterStatusBlocks(
            patchedSource,
            statusExtractMode,
            false,
            input.scripts,
            macroNames,
            { isStreaming, floorDepth },
          );
        }
      }
    }

    if (extracted.prose.includes(POST_GAME_BOUNDARY_SENTINEL)) {
      const postGameSplit = extractPostGameStrayOocFromGrimoireProse(extracted.prose);
      const nextMetaNotes = postGameSplit.strayOoc
        ? foldStrayPostGameOocIntoMetaNotes(
            extracted.presetMetaNotes ?? [],
            postGameSplit.strayOoc,
          )
        : extracted.presetMetaNotes;
      extracted = {
        ...extracted,
        prose: postGameSplit.prose,
        ...(nextMetaNotes && nextMetaNotes.length > 0
          ? { presetMetaNotes: nextMetaNotes }
          : {}),
      };
    }
    if (extracted.inlineFoldBlocks?.some((b) => b.body.includes(POST_GAME_BOUNDARY_SENTINEL))) {
      extracted = {
        ...extracted,
        inlineFoldBlocks: extracted.inlineFoldBlocks.map((b) => ({
          ...b,
          body: b.body.replace(POST_GAME_BOUNDARY_SENTINEL_RE, "").trim(),
        })),
      };
    }
    if (extracted.inlineBannerBlocks?.some((b) => b.text.includes(POST_GAME_BOUNDARY_SENTINEL))) {
      extracted = {
        ...extracted,
        inlineBannerBlocks: extracted.inlineBannerBlocks.map((b) => ({
          ...b,
          text: b.text.replace(POST_GAME_BOUNDARY_SENTINEL_RE, "").trim(),
        })),
      };
    }
    if (extracted.presetMetaNotes?.some((n) => n.content.includes(POST_GAME_BOUNDARY_SENTINEL))) {
      extracted = {
        ...extracted,
        presetMetaNotes: extracted.presetMetaNotes.map((n) => ({
          ...n,
          content: n.content.replace(POST_GAME_BOUNDARY_SENTINEL_RE, "").trim(),
        })),
      };
    }

    grimoireBeats.push({
      sequence: beat.sequence,
      speakerId: beat.speakerId,
      extracted,
    });

    if (extracted.thinkingText?.trim()) {
      inlineThinkingParts.push(extracted.thinkingText.trim());
    }
    if (extracted.nativeSparks?.length) {
      allSparks.push(...extracted.nativeSparks);
    }
    if (extracted.presetMetaNotes?.length) {
      allPresetMetaNotes.push(...extracted.presetMetaNotes);
    }
    if (!hasMvuStatData && extracted.statusBlocks.length > 0) {
      heuristicBlocks.push(...extracted.statusBlocks);
    }

    const proseText = extracted.prose;
    const foldBlocks = extracted.inlineFoldBlocks ?? [];
    const bannerBlocks = extracted.inlineBannerBlocks ?? [];
    if (
      !proseText &&
      foldBlocks.length === 0 &&
      bannerBlocks.length === 0 &&
      extracted.statusBlocks.length > 0
    ) {
      continue;
    }

    const segments: Array<
      | { kind: "text"; text: string }
      | { kind: "fold"; blockIndex: number }
      | { kind: "banner"; blockIndex: number }
    > = [];
    if (
      proseText &&
      (foldBlocks.length > 0 || bannerBlocks.length > 0) &&
      proseText.includes("@@ELAINA_")
    ) {
      const markerRe = /@@ELAINA_(FOLD|BANNER)_BLOCK_(\d+)@@/g;
      let lastIdx = 0;
      let m: RegExpExecArray | null;
      while ((m = markerRe.exec(proseText)) !== null) {
        const chunk = proseText.slice(lastIdx, m.index).trim();
        if (chunk) segments.push({ kind: "text", text: chunk });
        segments.push({
          kind: m[1] === "FOLD" ? "fold" : "banner",
          blockIndex: Number(m[2]),
        });
        lastIdx = m.index + m[0].length;
      }
      const tail = proseText.slice(lastIdx).trim();
      if (tail) segments.push({ kind: "text", text: tail });
    } else if (proseText) {
      segments.push({ kind: "text", text: proseText });
    }

    for (let sIdx = 0; sIdx < segments.length; sIdx++) {
      const seg = segments[sIdx];
      if (seg.kind === "fold") {
        const block = foldBlocks[seg.blockIndex];
        if (block) {
          canonicalBlocks.push({ kind: "fold", block, beatSequence: beat.sequence });
        }
      } else if (seg.kind === "banner") {
        const block = bannerBlocks[seg.blockIndex];
        if (block) {
          canonicalBlocks.push({ kind: "banner", block, beatSequence: beat.sequence });
        }
      } else {
        const paraIdx = readableParagraphs.length;
        readableParagraphs.push(seg.text);
        proseParts.push(seg.text);
        canonicalBlocks.push({
          kind: "prose",
          paragraphs: [seg.text],
          firstParagraphIndex: paraIdx,
          beatIndex: bIdx,
          beatSequence: beat.sequence,
          speakerId: beat.speakerId,
          isLastChunkOfBeat: sIdx === segments.length - 1,
        });
      }
    }
  }

  const effectiveBlocks = mvuBlocks.length > 0 ? mvuBlocks : heuristicBlocks;
  const prose = proseParts.join("\n\n").trim();

  return {
    pipeline: "grimoire",
    isStreaming,
    prose,
    blocks: canonicalBlocks,
    readableParagraphs,
    thinkingText: mergeThinkingText(input.externalThinkingText, ...inlineThinkingParts),
    hasPresetManagedThinkingUi: false,
    nativeSparks: dedupeStrings(allSparks),
    inlineWidgets: [],
    statusWidgets: [],
    sharedStyles: [],
    presetMetaNotes: dedupePresetMetaNotes(allPresetMetaNotes),
    status: {
      mvuBlocks,
      heuristicBlocks,
      effectiveBlocks,
      totalFields: countStatusFields(effectiveBlocks),
      htmlWidgets: [],
      staleMvu,
    },
    editSpan: isStreaming
      ? null
      : splitGrimoireEditWrapper(
          input.displaySourceForEdit ?? prose,
          input.rawSource,
        ),
    grimoireBeats,
  };
}
