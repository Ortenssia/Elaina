import React, { useEffect, useMemo, useState } from "react";
import type {
  TheaterInlineIllustration,
  TheaterStageBeat,
} from "../../../Service/theaterApi";
import type { TheaterStageSurfaceTheme } from "../../../Sandbox/themeTokens";
import { matchInlineIllustrationsToParagraphs } from "./TheaterInlineIllustrationCard";
import {
  resolveIllustrationFrameStyle,
  resolveIllustrationLayout,
  useIllustrationLayoutOverrides,
} from "./illustratedNovelStyle";
import { useTheaterSessionStore } from "../stores/theaterSessionStore";
import {
  TheaterEmptyOpeningGuard,
  TheaterParagraphInlineMedia,
  TheaterStatusDossierFooter,
  type TheaterEmptyOpeningGuardConfig,
} from "./theaterTurnBlocks";
import {
  TheaterUniversalStatusBar,
  type TheaterUniversalStatusBarHostProps,
} from "./TheaterUniversalStatusBar";
import { theaterFoley } from "../theaterFoley";
import { ReaderWaveformIcon } from "../TheaterReaderBar";
import type {
  ExtractedTheaterContent,
  TheaterPresetMetaNote,
  TheaterStatusBlock,
  TheaterWorldbookGlossTerm,
} from "../theaterRichText";
import {
  resolveEffectiveTavernTypography,
  type TheaterTypographyConfig,
} from "../theaterTypography";
import {
  canUseDropCap,
  TheaterInkBleedText,
  TheaterStaticRichText,
} from "./theaterRenderPrimitives";
import { renderFoldoutMarkdownToSafeHtml } from "./theaterDisplayRegex";

function shouldRenderFoldoutAsMarkdown(body: string, isTruncated?: boolean): boolean {
  if (isTruncated) return false;
  const trimmed = body.trim();
  if (!trimmed) return false;
  if (
    (trimmed.startsWith("{") && trimmed.endsWith("}")) ||
    (trimmed.startsWith("[") && trimmed.endsWith("]"))
  ) {
    return false;
  }
  return true;
}

export interface GrimoireParsedBeat {
  beat: TheaterStageBeat;
  extracted: ExtractedTheaterContent;
}

export interface GrimoirePageRendererProps {
  turnId: string;
  parsedRevealedBeats: GrimoireParsedBeat[];
  isViewingHistory: boolean;
  clampedBeatIndex: number;
  isLiveStreamingTurn: boolean;
  revealNonce: number;
  onBeatRevealDone: (done: boolean) => void;
  onStartEditCurrentPage: () => void;
  typography: TheaterTypographyConfig;
  activeWorldbookGlossTerms: TheaterWorldbookGlossTerm[];
  frontispieceStatusBlocks: TheaterStatusBlock[];
  totalFrontispieceStatusFields: number;
  showStatusDossierBar: boolean;
  statusExpanded: boolean;
  onToggleStatusExpanded: () => void;
  onOpenWideStatusModal: () => void;
  activeReaderParagraphIndex?: number | null;
  readerPlaying?: boolean;
  onStartReadFromParagraph?: (paragraphIndex: number) => void;
  inlineIllustrations?: TheaterInlineIllustration[];
  inlineCgBusyId?: string | null;
  onOpenCgOverlay?: (path: string) => void;
  onRenderInlineIllustration?: (illustrationId: string, force?: boolean) => void;
  onDeleteInlineIllustration?: (illustrationId: string) => void;
  /** Populate composer input with a selected preset option (matches 续写灵感 click-to-fill). */
  onSelectOption?: (text: string) => void;
  /** Optional direct-send callback for live-page preset options. */
  onSendOption?: (text: string) => void;
  /** Fallback native options extracted from raw turn output (e.g. Ny-Gemini `<small>` stripped from displayText). */
  fallbackNativeOptions?: string[];
  /** Optional stage surface theme (`parchment` / `nocturne` / `vellum` / `adaptive`). */
  stageTheme?: TheaterStageSurfaceTheme;
  /** Optional precomputed 1-to-1 readable paragraphs from `CanonicalTheaterTurn` to avoid re-splitting beats. */
  precomputedReadableParagraphs?: string[];
  /** Optional preset auxiliary meta notes (moved to TheaterChapterBar popover; kept for prop compatibility). */
  presetMetaNotes?: TheaterPresetMetaNote[];
  /** Optional empty-prose or prompt-seed guard on CAPUT 1 in Grimoire mode */
  emptyPlaceholderGuard?: TheaterEmptyOpeningGuardConfig | null;
  universalStatusBar?: TheaterUniversalStatusBarHostProps | null;
  showUniversalStatusBar?: boolean;
}

const ELAINA_INLINE_SPECIAL_RE =
  /<span data-elaina-spoiler="1">([\s\S]*?)<\/span>|<ruby\b[^>]*>([\s\S]*?)<\/ruby\s*>/gi;

interface ParsedRubySegment {
  base: string;
  rt: string;
}

function parseRubyInnerSegments(rawInner: string): ParsedRubySegment[] {
  const withoutRp = rawInner.replace(/<rp\b[^>]*>[\s\S]*?<\/rp\s*>/gi, "");
  const stripInlineTags = (s: string) => s.replace(/<\/?[a-zA-Z][^>]*>/g, "");
  const rtRe = /<rt\b[^>]*>([\s\S]*?)<\/rt\s*>/gi;
  const pairs: ParsedRubySegment[] = [];
  let cursor = 0;
  let m: RegExpExecArray | null;
  while ((m = rtRe.exec(withoutRp)) !== null) {
    const base = stripInlineTags(withoutRp.slice(cursor, m.index));
    const rt = stripInlineTags(m[1] ?? "").trim();
    if (base || rt) {
      pairs.push({ base, rt });
    }
    cursor = m.index + m[0].length;
  }
  const tail = stripInlineTags(withoutRp.slice(cursor));
  if (tail) {
    pairs.push({ base: tail, rt: "" });
  }
  return pairs;
}

const GrimoireInlineRuby: React.FC<{
  rawInner: string;
  isDarkSurface: boolean;
}> = ({ rawInner, isDarkSurface }) => {
  const segments = useMemo(() => parseRubyInnerSegments(rawInner), [rawInner]);
  if (segments.length === 0) return null;
  return (
    <ruby className="mx-[0.5px]">
      {segments.map((seg, idx) => (
        <React.Fragment key={idx}>
          {seg.base}
          {seg.rt ? (
            <>
              <rp>(</rp>
              <rt
                className={`text-[0.64em] leading-none font-normal select-none ${
                  isDarkSurface ? "text-[#C7BEB0]" : "text-[#7A664F]"
                }`}
              >
                {seg.rt}
              </rt>
              <rp>)</rp>
            </>
          ) : null}
        </React.Fragment>
      ))}
    </ruby>
  );
};

const GrimoireInlineSpoiler: React.FC<{
  text: string;
  isDarkSurface: boolean;
}> = ({ text, isDarkSurface }) => {
  const [revealed, setRevealed] = useState(false);
  const toggle = (e: React.SyntheticEvent) => {
    e.stopPropagation();
    theaterFoley.playClick("soft");
    setRevealed((v) => !v);
  };
  return (
    <span
      role="button"
      tabIndex={0}
      aria-expanded={revealed}
      title={revealed ? "点击重新遮盖人物心声" : "点击查看隐藏的人物心声"}
      onClick={toggle}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          toggle(e);
        }
      }}
      className={`mx-0.5 inline rounded-[4px] px-1.5 py-[1px] transition-colors cursor-pointer ${
        revealed
          ? isDarkSurface
            ? "bg-white/10 text-[#E5DFD3] italic select-text"
            : "bg-[#EFE4CF]/85 text-[#5E4835] italic select-text"
          : isDarkSurface
            ? "border border-white/15 bg-[#3A4150]/85 text-transparent select-none hover:bg-[#495264]"
            : "border border-[#BFA374]/55 bg-[#6E5B47]/28 text-transparent select-none hover:bg-[#6E5B47]/38"
      }`}
    >
      {text}
    </span>
  );
};

const GrimoireRevealDoneNotifier: React.FC<{
  onDoneChange: (done: boolean) => void;
}> = ({ onDoneChange }) => {
  useEffect(() => {
    onDoneChange(true);
  }, [onDoneChange]);
  return null;
};

const GrimoireParagraphContent: React.FC<{
  text: string;
  beatKey: string;
  useInkBleed: boolean;
  isStreaming: boolean;
  revealNonce: number;
  onDoneChange: (done: boolean) => void;
  typography: TheaterTypographyConfig;
  worldbookTerms: TheaterWorldbookGlossTerm[];
  isDarkSurface: boolean;
}> = ({
  text,
  beatKey,
  useInkBleed,
  isStreaming,
  revealNonce,
  onDoneChange,
  typography,
  worldbookTerms,
  isDarkSurface,
}) => {
  const hasSpecialInline =
    text.includes('data-elaina-spoiler="1"') || /<ruby\b/i.test(text);
  if (!hasSpecialInline) {
    return useInkBleed ? (
      <TheaterInkBleedText
        text={text}
        beatKey={beatKey}
        isStreaming={isStreaming}
        revealNonce={revealNonce}
        onDoneChange={onDoneChange}
        typography={typography}
        worldbookTerms={worldbookTerms}
        isDarkSurface={isDarkSurface}
      />
    ) : (
      <TheaterStaticRichText
        text={text}
        typography={typography}
        worldbookTerms={worldbookTerms}
        isDarkSurface={isDarkSurface}
      />
    );
  }

  const parts: Array<{ kind: "text" | "spoiler" | "ruby"; value: string }> = [];
  ELAINA_INLINE_SPECIAL_RE.lastIndex = 0;
  let lastIdx = 0;
  let m: RegExpExecArray | null;
  while ((m = ELAINA_INLINE_SPECIAL_RE.exec(text)) !== null) {
    if (m.index > lastIdx) {
      parts.push({ kind: "text", value: text.slice(lastIdx, m.index) });
    }
    if (m[1] !== undefined) {
      const inner = m[1].trim();
      if (inner) {
        parts.push({ kind: "spoiler", value: inner });
      }
    } else if (m[2] !== undefined) {
      if (m[2].trim()) {
        parts.push({ kind: "ruby", value: m[2] });
      }
    }
    lastIdx = m.index + m[0].length;
  }
  if (lastIdx < text.length) {
    parts.push({ kind: "text", value: text.slice(lastIdx) });
  }

  let lastTextPartIdx = -1;
  if (useInkBleed) {
    for (let i = parts.length - 1; i >= 0; i--) {
      if (parts[i].kind === "text" && parts[i].value.length > 0) {
        lastTextPartIdx = i;
        break;
      }
    }
  }

  return (
    <>
      {useInkBleed && lastTextPartIdx === -1 && (
        <GrimoireRevealDoneNotifier onDoneChange={onDoneChange} />
      )}
      {parts.map((part, pIdx) => {
        if (part.kind === "spoiler") {
          return (
            <GrimoireInlineSpoiler
              key={`${beatKey}-sp-${pIdx}`}
              text={part.value}
              isDarkSurface={isDarkSurface}
            />
          );
        }
        if (part.kind === "ruby") {
          return (
            <GrimoireInlineRuby
              key={`${beatKey}-rb-${pIdx}`}
              rawInner={part.value}
              isDarkSurface={isDarkSurface}
            />
          );
        }
        if (useInkBleed && pIdx === lastTextPartIdx) {
          return (
            <TheaterInkBleedText
              key={`${beatKey}-tx-${pIdx}`}
              text={part.value}
              beatKey={`${beatKey}:p${pIdx}`}
              isStreaming={isStreaming}
              revealNonce={revealNonce}
              onDoneChange={onDoneChange}
              typography={typography}
              worldbookTerms={worldbookTerms}
              isDarkSurface={isDarkSurface}
            />
          );
        }
        return (
          <TheaterStaticRichText
            key={`${beatKey}-tx-${pIdx}`}
            text={part.value}
            typography={typography}
            worldbookTerms={worldbookTerms}
            isDarkSurface={isDarkSurface}
          />
        );
      })}
    </>
  );
};

/**
 * Pure parchment Grimoire page renderer:
 * - Zero iframe / sandbox mount overhead (strictly excludes card HTML widgets).
 * - Renders semantic prose, drop-caps, worldbook glosses, inline foldables/banners,
 *   and structured MVU / extracted parchment status dossiers.
 */
export const GrimoirePageRenderer: React.FC<GrimoirePageRendererProps> = ({
  turnId,
  parsedRevealedBeats,
  isViewingHistory,
  clampedBeatIndex,
  isLiveStreamingTurn,
  revealNonce,
  onBeatRevealDone,
  onStartEditCurrentPage: _onStartEditCurrentPage,
  typography,
  activeWorldbookGlossTerms,
  frontispieceStatusBlocks,
  totalFrontispieceStatusFields,
  showStatusDossierBar,
  statusExpanded,
  onToggleStatusExpanded,
  onOpenWideStatusModal,
  activeReaderParagraphIndex = null,
  readerPlaying = false,
  onStartReadFromParagraph,
  inlineIllustrations,
  inlineCgBusyId = null,
  onOpenCgOverlay,
  onRenderInlineIllustration,
  onDeleteInlineIllustration,
  onSelectOption,
  onSendOption,
  fallbackNativeOptions,
  stageTheme,
  precomputedReadableParagraphs,
  presetMetaNotes: _presetMetaNotes,
  emptyPlaceholderGuard,
  universalStatusBar = null,
  showUniversalStatusBar = false,
}) => {
  const [bodyDarkTheme, setBodyDarkTheme] = useState<boolean>(() => {
    if (typeof document === "undefined") return false;
    return (
      document.body.dataset.theaterStageTheme === "nocturne" ||
      document.body.dataset.theaterStageDark === "1"
    );
  });

  useEffect(() => {
    if (
      (stageTheme && stageTheme !== "adaptive") ||
      typeof document === "undefined" ||
      typeof MutationObserver === "undefined"
    ) {
      return;
    }
    const sync = () => {
      setBodyDarkTheme(
        document.body.dataset.theaterStageTheme === "nocturne" ||
          document.body.dataset.theaterStageDark === "1",
      );
    };
    sync();
    const obs = new MutationObserver(sync);
    obs.observe(document.body, {
      attributes: true,
      attributeFilter: ["data-theater-stage-theme", "data-theater-stage-dark"],
    });
    return () => obs.disconnect();
  }, [stageTheme]);

  const isNocturneDark =
    stageTheme === "nocturne"
      ? true
      : stageTheme === "parchment" || stageTheme === "vellum"
        ? false
        : bodyDarkTheme;
  const effectiveTypography = useMemo<TheaterTypographyConfig>(() => {
    if (!isNocturneDark) return typography;
    return resolveEffectiveTavernTypography({
      typography,
      stageTheme: "nocturne",
      cardAccent: null,
    });
  }, [typography, isNocturneDark]);

  let renderedGrimoireParaCounter = 0;

  const inlineIllustrationMatch = useMemo(() => {
    if (!inlineIllustrations || inlineIllustrations.length === 0) {
      return { byParagraph: new Map<number, TheaterInlineIllustration[]>(), unmatched: [] as TheaterInlineIllustration[] };
    }
    if (precomputedReadableParagraphs) {
      return matchInlineIllustrationsToParagraphs(precomputedReadableParagraphs, inlineIllustrations);
    }
    const allParas: string[] = [];
    for (const item of parsedRevealedBeats) {
      const proseText = item.extracted.prose;
      const foldBlocks = item.extracted.inlineFoldBlocks ?? [];
      const bannerBlocks = item.extracted.inlineBannerBlocks ?? [];
      if (
        !proseText &&
        foldBlocks.length === 0 &&
        bannerBlocks.length === 0 &&
        item.extracted.statusBlocks.length > 0
      ) {
        continue;
      }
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
          if (chunk) allParas.push(chunk);
          lastIdx = m.index + m[0].length;
        }
        const tail = proseText.slice(lastIdx).trim();
        if (tail) allParas.push(tail);
      } else if (proseText) {
        allParas.push(proseText);
      }
    }
    return matchInlineIllustrationsToParagraphs(allParas, inlineIllustrations);
  }, [precomputedReadableParagraphs, parsedRevealedBeats, inlineIllustrations]);
  const pageNativeOptions = useMemo(() => {
    const out: string[] = [];
    const seen = new Set<string>();
    const pushAll = (items?: string[] | null) => {
      for (const item of items ?? []) {
        const cleaned = item.trim();
        if (!cleaned || seen.has(cleaned)) continue;
        seen.add(cleaned);
        out.push(cleaned);
      }
    };
    for (const { extracted } of parsedRevealedBeats) {
      pushAll(extracted.nativeSparks);
    }
    if (out.length === 0) {
      pushAll(fallbackNativeOptions);
    }
    return out;
  }, [parsedRevealedBeats, fallbackNativeOptions]);

  const hasVisibleProseContent = parsedRevealedBeats.some(
    ({ extracted }) =>
      Boolean(extracted.prose?.trim()) ||
      (extracted.inlineFoldBlocks?.length ?? 0) > 0 ||
      (extracted.inlineBannerBlocks?.length ?? 0) > 0,
  );
  const activeCard = useTheaterSessionStore((s) => s.activeCard);
  const layoutOverrides = useIllustrationLayoutOverrides();
  const illustrationLayoutMode =
    effectiveTypography.illustrationLayoutMode ?? "illustrated_novel";
  const illustrationFrameStyle = useMemo(
    () =>
      resolveIllustrationFrameStyle(
        effectiveTypography.illustrationFrameStyle,
        activeCard,
        isNocturneDark,
      ),
    [effectiveTypography.illustrationFrameStyle, activeCard, isNocturneDark],
  );
  const figureIndexById = useMemo(() => {
    const map = new Map<string, number>();
    (inlineIllustrations ?? []).forEach((ill, idx) => {
      map.set(ill.id, idx);
    });
    return map;
  }, [inlineIllustrations]);
  return (
    <>
      {((!hasVisibleProseContent && !isLiveStreamingTurn) ||
        emptyPlaceholderGuard?.kind === "prompt_seed") &&
        emptyPlaceholderGuard && (
          <TheaterEmptyOpeningGuard
            guard={emptyPlaceholderGuard}
            variant="grimoire"
            isDarkSurface={isNocturneDark}
          />
        )}
      <div className="theater-novel-prose-flow">
      {parsedRevealedBeats.map(({ beat, extracted }, idx) => {
        const isActive = !isViewingHistory && idx === clampedBeatIndex;
        const proseText = extracted.prose;
        const foldBlocks = extracted.inlineFoldBlocks ?? [];
        const bannerBlocks = extracted.inlineBannerBlocks ?? [];
        if (
          !proseText &&
          foldBlocks.length === 0 &&
          bannerBlocks.length === 0 &&
          extracted.statusBlocks.length > 0
        ) {
          return null;
        }
        const beatSpeakerDiffers =
          idx > 0 &&
          beat.speakerId &&
          beat.speakerId !== parsedRevealedBeats[idx - 1]?.beat.speakerId;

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

        let renderedFirstText = false;
        return (
          <React.Fragment key={`${turnId}:${beat.sequence}`}>
            {segments.map((seg, sIdx) => {
              if (seg.kind === "fold") {
                const foldBlock = foldBlocks[seg.blockIndex];
                if (!foldBlock) return null;
                if (foldBlock.variant === "thought") {
                  return (
                    <aside
                      key={`beat-thought-${beat.sequence}-${seg.blockIndex}`}
                      onClick={(e) => e.stopPropagation()}
                      className={`my-2.5 rounded-r-[8px] border-l-2 px-3 py-2 text-[0.94em] leading-[1.72] select-text ${
                        isNocturneDark
                          ? "border-[#D8B986]/55 bg-white/[0.04] text-[#D1D5DB]"
                          : "border-[#B8965E]/75 bg-[#F6EFE0]/72 text-[#5F4D3C]"
                      }`}
                    >
                      {foldBlock.summary && (
                        <div
                          className={`mb-0.5 flex items-center gap-1.5 text-[11px] font-medium not-italic ${
                            isNocturneDark ? "text-[#D8B986]" : "text-[#8A683B]"
                          }`}
                        >
                          <span aria-hidden="true" className="text-[10px]">
                            ✦
                          </span>
                          <span>{foldBlock.summary}</span>
                        </div>
                      )}
                      <div className="font-serif italic whitespace-pre-wrap break-words">
                        {foldBlock.body}
                      </div>
                    </aside>
                  );
                }
                return (
                  <details
                    key={`beat-fold-${beat.sequence}-${seg.blockIndex}`}
                    onClick={(e) => e.stopPropagation()}
                    className={`my-2.5 rounded-[9px] border text-[12px] ${
                      isNocturneDark
                        ? foldBlock.isTruncated
                          ? "border-amber-400/40 bg-[#261E1A]/90 text-amber-200 shadow-[0_2px_8px_rgba(0,0,0,0.28)]"
                          : "border-white/15 bg-[#1D2027]/90 text-[#D8CFC2] shadow-[0_2px_8px_rgba(0,0,0,0.28)]"
                        : foldBlock.isTruncated
                          ? "border-[#C48358]/70 bg-[#F9EFE4]/92 text-[#7A3F24] shadow-[inset_0_1px_0_rgba(255,253,246,0.7)]"
                          : "border-[#D4C09B]/80 bg-[#F6EFE0]/88 text-[#5D4C3B] shadow-[inset_0_1px_0_rgba(255,253,246,0.7)]"
                    }`}
                  >
                    <summary
                      className={`flex cursor-pointer list-none items-center justify-between gap-2 px-3 py-1.5 text-left rounded-[9px] transition-colors select-none ${
                        isNocturneDark ? "hover:bg-white/8" : "hover:bg-[#EFE4CE]/65"
                      }`}
                    >
                      <span className="inline-flex min-w-0 items-center gap-1.5 font-medium">
                        <span
                          className={`shrink-0 text-[11px] ${
                            isNocturneDark
                              ? foldBlock.isTruncated
                                ? "text-amber-300"
                                : "text-[#D8B986]"
                              : foldBlock.isTruncated
                                ? "text-[#A84A28]"
                                : "text-[#8A683B]"
                          }`}
                        >
                          {foldBlock.isTruncated ? "▲" : "✦"}
                        </span>
                        <span className="truncate">{foldBlock.summary}</span>
                      </span>
                      <span
                        className={`shrink-0 text-[10.5px] ${
                          isNocturneDark ? "text-[#A8B0BC]" : "text-[#8A7557]"
                        }`}
                      >
                        展开 ▾
                      </span>
                    </summary>
                    {foldBlock.body &&
                      (shouldRenderFoldoutAsMarkdown(foldBlock.body, foldBlock.isTruncated) ? (
                        <div
                          data-testid="grimoire-foldout-md"
                          className={`theater-grimoire-foldout-md max-h-[70vh] overflow-y-auto border-t px-3 py-2 font-serif text-[12px] leading-[1.72] break-words select-text ${
                            isNocturneDark
                              ? "is-dark border-white/12 text-[#D1D5DB]"
                              : "border-[#DFCFAF]/75 text-[#665442]"
                          }`}
                          dangerouslySetInnerHTML={{
                            __html: renderFoldoutMarkdownToSafeHtml(foldBlock.body),
                          }}
                        />
                      ) : (
                        <div
                          className={`max-h-[70vh] overflow-y-auto border-t px-3 py-2 font-serif text-[12px] leading-[1.72] whitespace-pre-wrap break-words select-text ${
                            isNocturneDark
                              ? "border-white/12 text-[#D1D5DB]"
                              : "border-[#DFCFAF]/75 text-[#665442]"
                          }`}
                        >
                          {foldBlock.body}
                        </div>
                      ))}
                  </details>
                );
              }

              if (seg.kind === "banner") {
                const bannerBlock = bannerBlocks[seg.blockIndex];
                if (!bannerBlock) return null;
                return (
                  <div
                    key={`beat-banner-${beat.sequence}-${seg.blockIndex}`}
                    onClick={(e) => e.stopPropagation()}
                    className={`my-2.5 inline-flex max-w-full items-center gap-2 rounded-[4px] border border-l-2 px-2.5 py-1 text-[11.5px] ${
                      isNocturneDark
                        ? "border-white/15 border-l-[#D96B78] bg-[#1D2027]/92 text-[#D8CFC2] shadow-[0_1px_4px_rgba(0,0,0,0.3)]"
                        : "border-[#C9B38C]/75 border-l-[#8F2F3B] bg-[#F5ECD9]/90 text-[#5B4736] shadow-[0_1px_4px_rgba(72,54,34,0.06)]"
                    }`}
                  >
                    {bannerBlock.label && (
                      <span
                        className={`font-mono text-[10px] tracking-[0.12em] uppercase opacity-85 ${
                          isNocturneDark ? "text-[#D8B986]" : "text-[#8A6B44]"
                        }`}
                      >
                        {bannerBlock.label}
                      </span>
                    )}
                    <span
                      className={`font-serif font-semibold tracking-[0.03em] break-words ${
                        isNocturneDark ? "text-[#F2A8B0]" : "text-[#6E2630]"
                      }`}
                    >
                      {bannerBlock.text}
                    </span>
                  </div>
                );
              }

              const isFirstChunk = !renderedFirstText;
              renderedFirstText = true;
              const globalParaIdx = renderedGrimoireParaCounter++;
              const isActiveReaderPara = activeReaderParagraphIndex === globalParaIdx;
              const attachedIllustrations = inlineIllustrationMatch.byParagraph.get(globalParaIdx);
              const hasLeadingFloat =
                illustrationLayoutMode === "illustrated_novel" &&
                Boolean(
                  attachedIllustrations?.some((ill, iIdx) => {
                    const figIdx = figureIndexById.get(ill.id) ?? iIdx;
                    const resolved = resolveIllustrationLayout(
                      ill,
                      figIdx,
                      illustrationLayoutMode,
                      layoutOverrides[ill.id],
                    );
                    return resolved === "float-left" || resolved === "float-right";
                  }),
                );
              const plainLead = seg.text.replace(
                /^(?:\*\*|__|\*|~~|<(?:b|strong|i|em|u|s|del|strike|span|font|ruby)(?:\s[^>]*)?>)+/i,
                "",
              );
              const useDropCap =
                idx === 0 && isFirstChunk && !hasLeadingFloat && canUseDropCap(plainLead);
              const isLastChunk = sIdx === segments.length - 1;
              const hasReadableSegText = seg.text.replace(/\[cg:[^\]\r\n]+\]/gi, "").trim().length > 0;
              return (
                <React.Fragment key={`beat-txt-${beat.sequence}-${sIdx}`}>
                  <TheaterParagraphInlineMedia
                    illustrations={attachedIllustrations}
                    isModernSurface={false}
                    isDarkSurface={isNocturneDark}
                    layoutMode={illustrationLayoutMode}
                    frameStyle={illustrationFrameStyle}
                    layoutOverrides={layoutOverrides}
                    figureIndexById={figureIndexById}
                    filterMode="floats"
                    busyId={inlineCgBusyId}
                    onOpenOverlay={onOpenCgOverlay}
                    onRender={onRenderInlineIllustration}
                    onDelete={onDeleteInlineIllustration}
                  />
                  <div
                    data-reader-para={globalParaIdx}
                    className={`group/para theater-reader-para ${
                      isActiveReaderPara ? "theater-reader-para-active" : ""
                    }`}
                  >
                    {onStartReadFromParagraph && hasReadableSegText && (
                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          theaterFoley.playClick("soft");
                          onStartReadFromParagraph(globalParaIdx);
                        }}
                        title="从本段开始朗读"
                        aria-label="从本段开始朗读"
                        className={`theater-para-read-btn ${
                          isActiveReaderPara
                            ? "opacity-90"
                            : "opacity-0 group-hover/para:opacity-70 hover:!opacity-100 focus-visible:opacity-100"
                        }`}
                      >
                        <ReaderWaveformIcon
                          active={isActiveReaderPara && readerPlaying}
                          className="h-3 w-3"
                        />
                      </button>
                    )}
                    <p
                      className={`theater-manuscript-para whitespace-pre-wrap select-text ${
                        useDropCap ? "drop-cap" : ""
                      } ${
                        isNocturneDark
                          ? isActive
                            ? "newly-arrived text-[#ECE5D9]"
                            : "text-[#D8CFC2]"
                          : isActive
                            ? "newly-arrived text-[#2A1F19]"
                            : "text-[#46382E]"
                      }`}
                    >
                    {beatSpeakerDiffers && isFirstChunk ? (
                      <span
                        style={{ fontFamily: "var(--font-display)" }}
                        className={`mr-1.5 text-[13.5px] font-semibold ${
                          isNocturneDark ? "text-[#F2A8B0]" : "text-[#7C2432]"
                        }`}
                      >
                        {beat.speakerId}：
                      </span>
                    ) : null}
                    <GrimoireParagraphContent
                      text={seg.text}
                      beatKey={`${turnId}:${beat.sequence}:${sIdx}`}
                      useInkBleed={isActive && isLastChunk}
                      isStreaming={isLiveStreamingTurn}
                      revealNonce={revealNonce}
                      onDoneChange={onBeatRevealDone}
                      typography={effectiveTypography}
                      worldbookTerms={activeWorldbookGlossTerms}
                      isDarkSurface={isNocturneDark}
                    />
                    </p>
                  </div>
                  <TheaterParagraphInlineMedia
                    illustrations={attachedIllustrations}
                    isModernSurface={false}
                    isDarkSurface={isNocturneDark}
                    layoutMode={illustrationLayoutMode}
                    frameStyle={illustrationFrameStyle}
                    layoutOverrides={layoutOverrides}
                    figureIndexById={figureIndexById}
                    filterMode="blocks"
                    busyId={inlineCgBusyId}
                    onOpenOverlay={onOpenCgOverlay}
                    onRender={onRenderInlineIllustration}
                    onDelete={onDeleteInlineIllustration}
                  />
                </React.Fragment>
              );
            })}
          </React.Fragment>
        );
      })}
      </div>

      <TheaterParagraphInlineMedia
        illustrations={inlineIllustrationMatch.unmatched}
        isModernSurface={false}
        isDarkSurface={isNocturneDark}
        layoutMode={illustrationLayoutMode}
        frameStyle={illustrationFrameStyle}
        layoutOverrides={layoutOverrides}
        figureIndexById={figureIndexById}
        busyId={inlineCgBusyId}
        onOpenOverlay={onOpenCgOverlay}
        onRender={onRenderInlineIllustration}
        onDelete={onDeleteInlineIllustration}
        wrapperClassName="theater-novel-prose-flow space-y-2"
      />

      {/* Tasteful Parchment Choice List for Native Preset Options (`<options>` / `<ta_choices>` / `<action_options>` / `<small>`) */}
      {!isLiveStreamingTurn && pageNativeOptions.length > 0 && (
        <div
          onClick={(e) => e.stopPropagation()}
          data-testid="grimoire-native-options"
          className={`mt-4 rounded-[10px] border px-3 py-2.5 ${
            isNocturneDark
              ? "border-white/14 bg-[#1B1E25]/90 text-[#D8CFC2] shadow-[0_2px_10px_rgba(0,0,0,0.28)]"
              : "border-[#C9B186]/65 bg-[#FAF4E7]/90 text-[#4B3A2A] shadow-[inset_0_1px_0_rgba(255,253,246,0.75),0_2px_8px_rgba(72,54,34,0.05)]"
          }`}
        >
          <div className="mb-2 flex items-center justify-between gap-2 text-[11px]">
            <span
              style={{ fontFamily: "var(--font-display)" }}
              className={`inline-flex items-center gap-1.5 font-semibold tracking-[0.06em] ${
                isNocturneDark ? "text-[#E5D0A8]" : "text-[#6B4E2B]"
              }`}
            >
              <span aria-hidden="true" className="text-[10px]">
                ✦
              </span>
              <span>本幕选项</span>
            </span>
            <span
              className={`text-[10px] ${
                isNocturneDark ? "text-[#9CA3AF]" : "text-[#8A7456]"
              }`}
            >
              {isViewingHistory
                ? onSelectOption
                  ? "历史选项 · 点选填入输入框"
                  : "历史选项"
                : onSelectOption
                  ? "点选填入微调 · 右侧可直发"
                  : "参考分支"}
            </span>
          </div>
          <div className="flex flex-col gap-1.5">
            {pageNativeOptions.map((opt, optIdx) => (
              <div
                key={`grimoire-opt-${turnId}-${optIdx}`}
                className="flex items-stretch gap-1.5"
              >
                {onSelectOption ? (
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      onSelectOption(opt);
                    }}
                    title="点击填入输入框微调后再发送"
                    className={`flex min-w-0 flex-1 items-start gap-2 rounded-[7px] border px-2.5 py-1.5 text-left font-serif text-[12.5px] leading-snug transition-colors cursor-pointer ${
                      isNocturneDark
                        ? "border-white/12 bg-white/[0.04] text-[#E5E7EB] hover:border-[#D8B986]/55 hover:bg-white/[0.09]"
                        : "border-[#D8C39C]/75 bg-[#FFFDF8]/82 text-[#3B2C1F] hover:border-[#9E3B49]/55 hover:bg-[#F7ECD7]"
                    }`}
                  >
                    <span
                      aria-hidden="true"
                      className={`mt-[3px] shrink-0 text-[9px] ${
                        isNocturneDark ? "text-[#D8B986]" : "text-[#A78246]"
                      }`}
                    >
                      ◆
                    </span>
                    <span className="min-w-0 break-words">{opt}</span>
                  </button>
                ) : (
                  <div
                    className={`flex min-w-0 flex-1 items-start gap-2 rounded-[7px] border px-2.5 py-1.5 text-left font-serif text-[12.5px] leading-snug select-text ${
                      isNocturneDark
                        ? "border-white/10 bg-white/[0.03] text-[#D1D5DB]"
                        : "border-[#D8C39C]/60 bg-[#FFFDF8]/65 text-[#4E3E2F]"
                    }`}
                  >
                    <span
                      aria-hidden="true"
                      className={`mt-[3px] shrink-0 text-[9px] ${
                        isNocturneDark ? "text-[#D8B986]" : "text-[#A78246]"
                      }`}
                    >
                      ◆
                    </span>
                    <span className="min-w-0 break-words">{opt}</span>
                  </div>
                )}
                {!isViewingHistory && onSendOption && (
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("brass");
                      onSendOption(opt);
                    }}
                    title="不经修改直接作为本轮行动发送"
                    className={`shrink-0 rounded-[7px] border px-2 py-1 text-[11px] font-medium transition-colors cursor-pointer ${
                      isNocturneDark
                        ? "border-rose-400/35 bg-rose-500/12 text-rose-200 hover:bg-rose-500/25"
                        : "border-[#9E3B49]/40 bg-[#F8E9E4]/90 text-[#862D3A] hover:bg-[#9E3B49] hover:text-[#FDF8EE]"
                    }`}
                  >
                    直发
                  </button>
                )}
              </div>
            ))}
          </div>
        </div>
      )}

      {/* Universal Fallback Status Bar directly below prose */}
      {!isLiveStreamingTurn && showUniversalStatusBar && universalStatusBar && (
        <TheaterUniversalStatusBar
          {...universalStatusBar}
          isDarkSurface={isNocturneDark}
          isModernSurface={false}
          className="mt-3 mb-2"
        />
      )}

      {/* Full-Width Collapsible Parchment Status Dossier Strip (Zero-iframe MVU/Extracted Cards) */}
      {showStatusDossierBar && (
        <TheaterStatusDossierFooter
          turnId={turnId}
          variant="grimoire"
          isDarkSurface={isNocturneDark}
          statusBlocks={frontispieceStatusBlocks}
          totalStatusFields={totalFrontispieceStatusFields}
          statusExpanded={statusExpanded}
          onToggleStatusExpanded={onToggleStatusExpanded}
          onOpenWideStatusModal={onOpenWideStatusModal}
        />
      )}
    </>
  );
};
