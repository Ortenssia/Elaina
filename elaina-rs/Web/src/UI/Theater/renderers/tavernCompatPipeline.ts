/**
 * Thin compatibility facade for SillyTavern `TavernCompat` rendering pipeline.
 *
 * Delegates all cached display-regex primitives, HTML/CSS classifiers, light-HTML
 * normalization, prose/HTML segmentation, and turn preparation to the single unified
 * engines in `theaterDisplayRegex.ts` and `theaterTurnPipeline.ts` while preserving
 * 100% of existing exported types and function signatures.
 *
 * Hard invariants preserved by the underlying unified pipeline:
 * - `heuristicStatusExtraction: false` (never disassembles prose into Grimoire status cards).
 * - Verbatim chained-sentinel lookahead & ES2018 lookbehind-safe callback formatting.
 * - `runDisplayRegexes: false` & 0 iframes during live streaming.
 */

import type { TheaterRegexScript } from "../../../Service/theaterApi";
import {
  hasRichInlineStyledHtml,
  isPureStylesheetFragment,
  isStaticLightHtmlMarkup,
  normalizeStaticLightHtmlFragment,
  scriptProducesHtmlSkinWidget,
  splitTavernProseAndHtmlSegments,
  splitTavernProseParagraphs,
  type CapturedTheaterHtmlWidget,
  type TavernProseOrHtmlSegment,
} from "./theaterDisplayRegex";
import {
  buildCanonicalTheaterTurn,
  type TheaterPresetMetaKind,
  type TheaterPresetMetaNote,
} from "./theaterTurnPipeline";

export type { TheaterPresetMetaKind, TheaterPresetMetaNote };

export type TavernCompatHtmlWidgetItem = CapturedTheaterHtmlWidget;

export type TavernCompatPageBlock =
  | { kind: "prose"; text: string }
  | { kind: "widget"; widget: TavernCompatHtmlWidgetItem };

export interface TavernCompatPreparedPage {
  prose: string;
  thinkingText?: string;
  /** Native continuation sparks harvested from unmatched `<Option_List>` / `<options>` / `<choices>` blocks. */
  nativeSparks?: string[];
  /** Ordered interleaved stream of prose segments and inline light-frontend widgets. */
  blocks: TavernCompatPageBlock[];
  inlineWidgets: TavernCompatHtmlWidgetItem[];
  statusWidgets: TavernCompatHtmlWidgetItem[];
  /**
   * Shared `<style>` CSS blocks emitted by pure stylesheet-injection regexes (e.g. Hemini
   * `<div hidden><style>.hm-clock, .hm-vo, .hm-options { ... }</style></div>`) so isolated
   * Shadow DOM widgets on the same turn still receive the preset's visual styling.
   */
  sharedStyles?: string[];
  /** Unified cross-preset auxiliary notes rendered in the quiet Preset Meta Rail. */
  presetMetaNotes?: TheaterPresetMetaNote[];
}

export {
  hasRichInlineStyledHtml,
  isPureStylesheetFragment,
  isStaticLightHtmlMarkup,
  normalizeStaticLightHtmlFragment,
  scriptProducesHtmlSkinWidget,
  splitTavernProseAndHtmlSegments,
  splitTavernProseParagraphs,
  type TavernProseOrHtmlSegment,
};

/**
 * Faithful SillyTavern display pipeline for `TavernCompat` mode:
 * - Explicitly skips Grimoire heuristic status-panel disassembly (`heuristicStatusExtraction: false`).
 * - Strips `<thinking>` and raw MVU `<UpdateVariable>`/`<JSONPatch>` protocol tags.
 * - Evaluates display-side (`markdownOnly` / `ai_output`) regex scripts via the unified cached
 *   engine (`widgetPolicy: "capture"`), routing HTML/CSS/JS widgets into sandbox frames while
 *   keeping surrounding prose intact.
 */
export function prepareTavernCompatPageContent(params: {
  rawSource: string;
  scripts?: TheaterRegexScript[] | null;
  statData?: Record<string, unknown> | null;
  charName?: string;
  userName?: string;
  /** Floor depth from the newest floor (`0` = active/latest floor, `>= 1` = historical floors). */
  floorDepth?: number;
}): TavernCompatPreparedPage {
  const canonical = buildCanonicalTheaterTurn({
    pipeline: "tavern_compat",
    rawSource: params.rawSource ?? "",
    scripts: params.scripts,
    statData: params.statData,
    charName: params.charName,
    userName: params.userName,
    floorDepth: params.floorDepth,
    isStreaming: false,
  });

  if (canonical.tavernCompatPage) {
    return canonical.tavernCompatPage;
  }

  return {
    prose: canonical.prose,
    thinkingText: canonical.thinkingText,
    ...(canonical.nativeSparks.length > 0 ? { nativeSparks: canonical.nativeSparks } : {}),
    blocks: canonical.prose ? [{ kind: "prose", text: canonical.prose }] : [],
    inlineWidgets: canonical.inlineWidgets,
    statusWidgets: canonical.statusWidgets,
    ...(canonical.sharedStyles.length > 0 ? { sharedStyles: canonical.sharedStyles } : {}),
    ...(canonical.presetMetaNotes.length > 0
      ? { presetMetaNotes: canonical.presetMetaNotes }
      : {}),
  };
}
