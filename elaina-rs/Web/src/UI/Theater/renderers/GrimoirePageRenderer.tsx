import React, { useEffect, useMemo, useState } from "react";
import type {
  TheaterInlineIllustration,
  TheaterStageBeat,
} from "../../../Service/theaterApi";
import type { TheaterStageSurfaceTheme } from "../../../Sandbox/themeTokens";
import { matchInlineIllustrationsToParagraphs } from "./TheaterInlineIllustrationCard";
import {
  resolveIllustrationFrameStyle,
  useIllustrationLayoutOverrides,
} from "./illustratedNovelStyle";
import { useTheaterSessionStore } from "../stores/theaterSessionStore";
import {
  hasLeadingFloatIllustration,
  TheaterEmptyOpeningGuard,
  TheaterNativeOptionsCard,
  TheaterParagraphInlineMedia,
  TheaterParagraphRichContent,
  TheaterReaderParagraphShell,
  TheaterStatusDossierFooter,
  type TheaterEmptyOpeningGuardConfig,
} from "./theaterTurnBlocks";
import {
  TheaterUniversalStatusBar,
  type TheaterUniversalStatusBarHostProps,
} from "./TheaterUniversalStatusBar";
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
import { canUseDropCap } from "./theaterRenderPrimitives";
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
              const hasLeadingFloat = hasLeadingFloatIllustration(
                attachedIllustrations,
                illustrationLayoutMode,
                layoutOverrides,
                figureIndexById,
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
                <TheaterReaderParagraphShell
                  key={`beat-txt-${beat.sequence}-${sIdx}`}
                  paragraphIndex={globalParaIdx}
                  isActiveReaderParagraph={isActiveReaderPara}
                  readerPlaying={readerPlaying}
                  hasReadableText={hasReadableSegText}
                  onStartReadFromParagraph={onStartReadFromParagraph}
                  paragraphClassName={`theater-manuscript-para whitespace-pre-wrap select-text ${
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
                  illustrations={attachedIllustrations}
                  isModernSurface={false}
                  isDarkSurface={isNocturneDark}
                  layoutMode={illustrationLayoutMode}
                  frameStyle={illustrationFrameStyle}
                  layoutOverrides={layoutOverrides}
                  figureIndexById={figureIndexById}
                  inlineCgBusyId={inlineCgBusyId}
                  onOpenCgOverlay={onOpenCgOverlay}
                  onRenderInlineIllustration={onRenderInlineIllustration}
                  onDeleteInlineIllustration={onDeleteInlineIllustration}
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
                  <TheaterParagraphRichContent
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
                </TheaterReaderParagraphShell>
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
        <TheaterNativeOptionsCard
          turnId={turnId}
          options={pageNativeOptions}
          isViewingHistory={isViewingHistory}
          isModernSurface={false}
          isDarkSurface={isNocturneDark}
          onSelectOption={onSelectOption}
          onSendOption={onSendOption}
          dataTestId="grimoire-native-options"
        />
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
