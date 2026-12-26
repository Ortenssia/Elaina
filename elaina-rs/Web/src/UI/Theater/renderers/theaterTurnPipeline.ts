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
  expandLegacyAngleMacros,
  extractTheaterNativeSparks,
  extractTheaterStatusBlocks,
  extractTheaterThinkingBlocks,
  stripLeakedProtocolTokens,
  stripRawVariableUpdateBlocks,
  stripScriptCgTags,
  type ExtractedTheaterContent,
  type TheaterInlineBannerBlock,
  type TheaterInlineFoldBlock,
  type TheaterStatusBlock,
  type TheaterStatusExtractMode,
} from "../theaterRichText";
import {
  expandNestedWidgetSentinels,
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
      const [, leading, openTag, , inner, closeTag, trailing] = match;
      const cleanInner = inner.trim();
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
): boolean {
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
  const ext = externalThinkingText?.trim();
  if (ext) return ext;
  const parts = inlineParts.map((p) => p?.trim() ?? "").filter(Boolean);
  return parts.length > 0 ? parts.join("\n\n") : undefined;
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

  const hasMvuStatData = Boolean(input.statData && Object.keys(input.statData).length > 0);
  const mvuBlocks = hasMvuStatData ? convertStatDataToStatusBlocks(input.statData) : [];
  const staleMvu =
    (input.currentMessageId ?? 0) > 0 &&
    hasMvuStatData &&
    !/<UpdateVariable[\s\S]*?<\/UpdateVariable>/i.test(input.rawSource ?? "");

  // ── Pipeline A: TavernCompat ──────────────────────────────────────────────────────────────
  if (input.pipeline === "tavern_compat") {
    // Hard Invariant #3: live streaming bypasses display regexes and emits 0 iframes/widgets.
    if (isStreaming) {
      const split = extractTheaterThinkingBlocks(input.rawSource ?? "");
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

    const regexResult = runTheaterDisplayRegexScripts(expandedSource, input.scripts, {
      widgetPolicy: "capture",
      floorDepth,
      charName,
      userName,
      statData: input.statData,
      normalizeStaticLightHtml: normalizeStaticLightHtmlFragment,
    });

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

    // Fold any un-consumed standalone preset `<summary>...</summary>` (outside `<details>`) and
    // `<comment>...</comment>` blocks (e.g. Meowssiah when `effectiveHidePresetHtmlSkins` suppressed
    // the preset's pink HTML panel) into clean collapsed static `<details>` widgets so raw summary
    // bullets and author notes never leak into story prose or TTS reading.
    const pushStandalonePresetFold = (label: string, rawInner: string, idPrefix: string): string => {
      const cleanBody = rawInner
        .replace(/<br\s*\/?>/gi, "\n")
        .replace(/<\/?(?:p|div|li)\b[^>]*>/gi, "\n")
        .replace(/<[^>]+>/g, "")
        .replace(/\r\n?/g, "\n")
        .replace(/\n{3,}/g, "\n\n")
        .trim();
      if (!cleanBody) return "";
      const escapedBody = cleanBody
        .replace(/&/g, "&amp;")
        .replace(/</g, "&lt;")
        .replace(/>/g, "&gt;");
      const idx = inlineWidgets.length;
      inlineWidgets.push({
        id: `${idPrefix}_${idx}`,
        name: label,
        html:
          `<details class="elaina-preset-fold" style="margin:6px 0;border:1px solid rgba(197,162,101,0.32);border-radius:8px;padding:6px 10px;background:rgba(197,162,101,0.06);font-size:12.5px;line-height:1.65;">` +
          `<summary style="cursor:pointer;font-weight:600;opacity:0.86;list-style:none;user-select:none;">✦ ${label}</summary>` +
          `<div style="margin-top:6px;white-space:pre-line;opacity:0.88;">${escapedBody}</div>` +
          `</details>`,
        isStatusWidget: false,
        isStaticLightHtml: true,
      });
      return `\n\n${TAVERN_WIDGET_SENTINEL_PREFIX}${idx}@@\n\n`;
    };
    working = working
      .replace(
        /(?<!<details\b[^>]*>\s*)<summary\b[^>]*>([\s\S]*?)<\/summary\s*>/gi,
        (_m, inner: string) => pushStandalonePresetFold("本幕小结", inner, "preset_summary_fold"),
      )
      .replace(
        /<comment\b[^>]*>([\s\S]*?)<\/comment\s*>/gi,
        (_m, inner: string) => pushStandalonePresetFold("作者附注", inner, "preset_comment_fold"),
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

    // Final zero-leak sentinel sweep across all widgets before building blocks.
    for (const w of inlineWidgets) {
      if (w.html.includes(TAVERN_WIDGET_SENTINEL_PREFIX)) {
        w.html = expandNestedWidgetSentinels(w.html, inlineWidgets, consumedInlineSlots);
        w.isStaticLightHtml = !w.isStatusWidget && isStaticLightHtmlMarkup(w.html);
        if (w.isStaticLightHtml) {
          w.html = normalizeStaticLightHtmlFragment(w.html);
        }
      }
    }
    for (const w of statusWidgets) {
      if (w.html.includes(TAVERN_WIDGET_SENTINEL_PREFIX)) {
        w.html = expandNestedWidgetSentinels(w.html, inlineWidgets, consumedInlineSlots);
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
    const effectiveStatusWidgets = isPureInteractivePage
      ? statusWidgets.filter((w) => !w.isSyntheticStatus)
      : statusWidgets;

    const tavernCompatPage: TavernCompatPageProjection = {
      prose,
      thinkingText: inlineThinking,
      ...(nativeSparks.length > 0 ? { nativeSparks } : {}),
      blocks: tavernCompatBlocks,
      inlineWidgets: visibleInlineWidgets,
      statusWidgets: effectiveStatusWidgets,
      ...(sharedStyles.length > 0 ? { sharedStyles } : {}),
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
      ),
      nativeSparks,
      inlineWidgets: visibleInlineWidgets,
      statusWidgets: effectiveStatusWidgets,
      sharedStyles,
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
  const inlineThinkingParts: string[] = [];
  const proseParts: string[] = [];

  for (let bIdx = 0; bIdx < inputBeats.length; bIdx++) {
    const beat = inputBeats[bIdx];
    const sourceText = useTurnRawOutput && bIdx === 0 ? input.rawSource : beat.displayText;
    const extracted = extractTheaterStatusBlocks(
      sourceText,
      statusExtractMode,
      false,
      input.scripts,
      macroNames,
      { isStreaming, floorDepth },
    );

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
