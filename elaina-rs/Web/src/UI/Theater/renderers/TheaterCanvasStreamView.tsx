import React, { useEffect, useMemo, useState } from "react";
import type { TheaterRegexScript, TheaterTurn } from "../../../Service/theaterApi";
import {
  resolveEffectiveTavernTypography,
  type TheaterTypographyConfig,
} from "../theaterTypography";
import type { TheaterWorldbookGlossTerm } from "../theaterRichText";
import {
  prepareTavernCompatPageContent,
  splitTavernProseAndHtmlSegments,
} from "./tavernCompatPipeline";
import { isStaticCssOnlyHtmlMarkup } from "./theaterDisplayRegex";
import { TheaterLightShadowWidget } from "./TheaterLightShadowWidget";
import { matchInlineIllustrationsToParagraphs } from "./TheaterInlineIllustrationCard";
import {
  resolveIllustrationFrameStyle,
  useIllustrationLayoutOverrides,
} from "./illustratedNovelStyle";
import {
  TheaterParagraphInlineMedia,
  TheaterParagraphRichContent,
  TheaterReaderParagraphShell,
} from "./theaterTurnBlocks";
import { useTheaterSessionStore } from "../stores/theaterSessionStore";
import type {
  CardAccentPalette,
  TheaterStageSurfaceTheme,
} from "../../../Sandbox/themeTokens";

export interface TheaterStreamHistoryPage {
  index: number;
  userPrompt: string | null;
  stageTurn: TheaterTurn;
}

interface TheaterCanvasStreamFloorCardProps {
  page: TheaterStreamHistoryPage;
  floorDepth: number;
  mergedDisplayRegexScripts: TheaterRegexScript[];
  typography: TheaterTypographyConfig;
  worldbookTerms: TheaterWorldbookGlossTerm[];
  stageTheme: TheaterStageSurfaceTheme;
  cardAccent?: CardAccentPalette | null;
  charName?: string;
  userName?: string;
  onJumpToPage: (pageIndex: number) => void;
}

/**
 * Per-floor memoized history card: isolates each historical floor's regex & Shadow DOM work
 * so 31 FPS streaming updates on the latest floor cause 0 re-renders and 0 regex evaluations
 * across prior floors.
 */
const TheaterCanvasStreamFloorCard: React.FC<TheaterCanvasStreamFloorCardProps> = React.memo(
  ({
    page,
    floorDepth,
    mergedDisplayRegexScripts,
    typography,
    worldbookTerms,
    stageTheme,
    cardAccent = null,
    charName,
    userName,
    onJumpToPage,
  }) => {
    const isModernSurface = stageTheme !== "parchment";
    const isDark =
      stageTheme === "nocturne" ||
      (stageTheme === "adaptive" && Boolean(cardAccent?.isDarkCard));

    const effectiveTypography = useMemo<TheaterTypographyConfig>(
      () =>
        resolveEffectiveTavernTypography({
          typography,
          stageTheme,
          cardAccent,
        }),
      [typography, stageTheme, cardAccent],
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
          isDark,
        ),
      [effectiveTypography.illustrationFrameStyle, activeCard, isDark],
    );

    const prepared = useMemo(() => {
      const rawSource =
        page.stageTurn.rawOutput ??
        page.stageTurn.beats.map((b) => b.displayText).join("\n\n");
      return prepareTavernCompatPageContent({
        rawSource,
        scripts: mergedDisplayRegexScripts,
        statData: page.stageTurn.statData ?? null,
        charName,
        userName,
        floorDepth,
      });
    }, [page.stageTurn, mergedDisplayRegexScripts, charName, userName, floorDepth]);

    const floorIllustrations = page.stageTurn.inlineIllustrations;
    const figureIndexById = useMemo(() => {
      const map = new Map<string, number>();
      (floorIllustrations ?? []).forEach((ill, idx) => map.set(ill.id, idx));
      return map;
    }, [floorIllustrations]);
    const inlineIllustrationMatch = useMemo(() => {
      if (!floorIllustrations || floorIllustrations.length === 0) {
        return {
          byParagraph: new Map<number, NonNullable<typeof floorIllustrations>>(),
          unmatched: [] as NonNullable<typeof floorIllustrations>,
        };
      }
      const allParas: string[] = [];
      for (const blk of prepared.blocks) {
        if (blk.kind !== "prose") continue;
        for (const seg of splitTavernProseAndHtmlSegments(blk.text)) {
          if (seg.kind === "prose") allParas.push(seg.text);
        }
      }
      return matchInlineIllustrationsToParagraphs(allParas, floorIllustrations);
    }, [prepared.blocks, floorIllustrations]);

    let renderedHistParaCounter = 0;

    return (
      <div
        className={`rounded-xl border px-4 py-3 transition-colors ${
          isDark
            ? "border-[var(--card-border,rgba(148,163,184,0.22))] bg-white/[0.03] text-[#E5E7EB]"
            : isModernSurface
              ? "border-[var(--card-border,rgba(148,163,184,0.26))] bg-white/95 text-[#1F2328]"
              : "border-black/10 bg-white/85 text-[#2B2623]"
        }`}
      >
        <div
          className={`mb-2 flex items-center justify-between gap-2 font-sans tracking-normal text-[10.5px] ${
            isDark
              ? "text-[#D1D5DB]"
              : isModernSurface
                ? "text-[#4B5563]"
                : "text-[#6B5742]"
          }`}
        >
          <span>第 {page.index + 1} 幕 · 历史回看</span>
          <button
            type="button"
            onClick={() => onJumpToPage(page.index)}
            className="hover:underline cursor-pointer"
          >
            切至此幕交互 / 编辑 ↗
          </button>
        </div>
        {page.userPrompt && (
          <div
            className={`tavern-prose-column mb-2.5 border-l-2 pl-3 text-[12.5px] select-text ${
              isDark
                ? "border-[var(--card-accent,#9CA3AF)]/60 text-[#D1D5DB]"
                : isModernSurface
                  ? "border-[var(--card-accent,#6B7280)]/55 text-[#374151]"
                  : "border-black/25 text-[#5C4A3A]"
            }`}
          >
            「{page.userPrompt}」
          </div>
        )}
        <div className="space-y-2.5">
          {prepared.blocks.map((blk, bIdx) => {
            if (blk.kind === "prose") {
              const segments = splitTavernProseAndHtmlSegments(blk.text);
              if (segments.length === 0) return null;
              const grouped: Array<
                | { kind: "prose_group"; paragraphs: string[] }
                | { kind: "html"; text: string; isBlockHtml: boolean }
              > = [];
              for (const seg of segments) {
                if (seg.kind === "prose") {
                  const last = grouped[grouped.length - 1];
                  if (last && last.kind === "prose_group") {
                    last.paragraphs.push(seg.text);
                  } else {
                    grouped.push({ kind: "prose_group", paragraphs: [seg.text] });
                  }
                } else {
                  grouped.push({
                    kind: "html",
                    text: seg.text,
                    isBlockHtml: Boolean(seg.isBlockHtml),
                  });
                }
              }
              return (
                <React.Fragment key={`hist-p-${bIdx}`}>
                  {grouped.map((item, gIdx) => {
                    if (item.kind === "html") {
                      const compactHtml = item.isBlockHtml
                        ? item.text
                        : item.text
                            .replace(/\r\n?/g, "\n")
                            .replace(/\n(?:[ \t]*\n){2,}/g, "\n\n");
                      return (
                        <div
                          key={`hist-h-${bIdx}-${gIdx}`}
                          className={item.isBlockHtml ? "tavern-prose-column my-1.5" : "tavern-prose-column"}
                        >
                          <TheaterLightShadowWidget
                            html={compactHtml}
                            preserveWhitespace={!item.isBlockHtml}
                            stageTheme={stageTheme}
                            cardAccent={cardAccent}
                            sharedStyles={prepared.sharedStyles}
                            className={
                              item.isBlockHtml
                                ? "text-[0.96em] select-text"
                                : `theater-manuscript-para text-[0.96em] select-text ${
                                    isModernSurface ? "tavern-modern-prose" : ""
                                  }`
                            }
                          />
                        </div>
                      );
                    }
                    return (
                      <div
                        key={`hist-g-${bIdx}-${gIdx}`}
                        className="tavern-prose-column tavern-prose-flow"
                      >
                        {item.paragraphs.map((para, pIdx) => {
                          const globalParaIdx = renderedHistParaCounter++;
                          const attachedIllustrations =
                            inlineIllustrationMatch.byParagraph.get(globalParaIdx);
                          return (
                            <TheaterReaderParagraphShell
                              key={`hist-p-${bIdx}-${gIdx}-${pIdx}`}
                              paragraphIndex={globalParaIdx}
                              paragraphClassName={`theater-manuscript-para whitespace-pre-wrap text-[0.96em] select-text ${
                                isModernSurface ? "tavern-modern-prose" : ""
                              }`}
                              illustrations={attachedIllustrations}
                              isModernSurface={isModernSurface}
                              isDarkSurface={isDark}
                              layoutMode={illustrationLayoutMode}
                              frameStyle={illustrationFrameStyle}
                              layoutOverrides={layoutOverrides}
                              figureIndexById={figureIndexById}
                            >
                              <TheaterParagraphRichContent
                                text={para}
                                beatKey={`hist-${page.stageTurn.id}-${bIdx}-${gIdx}-${pIdx}`}
                                typography={effectiveTypography}
                                worldbookTerms={worldbookTerms}
                                calmGlossMode={true}
                                isDarkSurface={isDark}
                              />
                            </TheaterReaderParagraphShell>
                          );
                        })}
                      </div>
                    );
                  })}
                </React.Fragment>
              );
            }
            if (
              blk.widget.isStaticLightHtml ||
              blk.widget.isStaticCssOnlyHtml ||
              isStaticCssOnlyHtmlMarkup(blk.widget.html)
            ) {
              return (
                <div key={`hist-s-${blk.widget.id}`} className="font-sans tracking-normal">
                  <TheaterLightShadowWidget
                    html={blk.widget.html}
                    title={blk.widget.name}
                    stageTheme={stageTheme}
                    cardAccent={cardAccent}
                    sharedStyles={prepared.sharedStyles}
                  />
                </div>
              );
            }
            return (
              <button
                key={`hist-w-${blk.widget.id}`}
                type="button"
                onClick={() => onJumpToPage(page.index)}
                className={`flex w-full items-center justify-between rounded-lg border border-dashed px-3 py-1.5 font-sans tracking-normal text-[11px] cursor-pointer ${
                  isModernSurface
                    ? isDark
                      ? "border-[var(--card-border,rgba(148,163,184,0.28))] bg-[var(--card-tint,rgba(255,255,255,0.04))] text-[#CBD5E1] hover:border-[var(--card-accent,#9CA3AF)]"
                      : "border-[var(--card-border,rgba(148,163,184,0.32))] bg-[var(--card-tint,rgba(107,114,128,0.05))] text-[#4B5563] hover:border-[var(--card-accent,#4B5563)]"
                    : "border-[#C5A265]/55 bg-[#F7F0E0]/60 text-[#6E5636] hover:border-[#38487E]"
                }`}
              >
                <span>◈ 历史交互组件：{blk.widget.name}（已冻结快照）</span>
                <span className={isModernSurface ? "text-[var(--card-accent-ink,#374151)]" : "text-[#38487E]"}>
                  切至此幕激活 →
                </span>
              </button>
            );
          })}
          <TheaterParagraphInlineMedia
            illustrations={inlineIllustrationMatch.unmatched}
            isModernSurface={isModernSurface}
            isDarkSurface={isDark}
            layoutMode={illustrationLayoutMode}
            frameStyle={illustrationFrameStyle}
            layoutOverrides={layoutOverrides}
            figureIndexById={figureIndexById}
            wrapperClassName="tavern-prose-column tavern-prose-flow space-y-2"
          />
        </div>
      </div>
    );
  },
);

interface TheaterCanvasStreamHistoryProps {
  sessionKey?: string;
  pages: TheaterStreamHistoryPage[];
  activePageIndex: number;
  mergedDisplayRegexScripts: TheaterRegexScript[];
  typography: TheaterTypographyConfig;
  worldbookTerms: TheaterWorldbookGlossTerm[];
  stageTheme: TheaterStageSurfaceTheme;
  cardAccent?: CardAccentPalette | null;
  charName?: string;
  userName?: string;
  onJumpToPage: (pageIndex: number) => void;
}

const INITIAL_STREAM_HISTORY_LIMIT = 6;
const LOAD_MORE_STREAM_HISTORY_STEP = 10;

function computeMaxConfiguredRegexDepth(scripts: readonly TheaterRegexScript[]): number | null {
  let maxDepth: number | null = null;
  for (const s of scripts) {
    if (!s || s.enabled === false) continue;
    if (typeof s.minDepth === "number" && Number.isFinite(s.minDepth) && s.minDepth >= 0) {
      maxDepth = maxDepth === null ? s.minDepth : Math.max(maxDepth, s.minDepth);
    }
    if (typeof s.maxDepth === "number" && Number.isFinite(s.maxDepth) && s.maxDepth >= 0) {
      maxDepth = maxDepth === null ? s.maxDepth : Math.max(maxDepth, s.maxDepth);
    }
  }
  return maxDepth;
}

/**
 * Virtualized/frozen continuous floor stream for prior chapters in Tavern Canvas Stream mode:
 * - Renders the most recent 6 historical turns initially (with an explicit "加载更早 N 幕"
 *   button expanding by +10 per click) so 30+ turn sessions open instantaneously.
 * - Uses per-floor React.memo isolation + zero-iframe Shadow DOM for static light HTML blocks
 *   and compact click-to-inspect chips for heavy JS widgets so streaming remains rock-solid at 60fps.
 */
export const TheaterCanvasStreamHistory: React.FC<TheaterCanvasStreamHistoryProps> = React.memo(
  ({
    sessionKey,
    pages,
    activePageIndex,
    mergedDisplayRegexScripts,
    typography,
    worldbookTerms,
    stageTheme,
    cardAccent = null,
    charName,
    userName,
    onJumpToPage,
  }) => {
    const isModernSurface = stageTheme !== "parchment";
    const isDark =
      stageTheme === "nocturne" ||
      (stageTheme === "adaptive" && Boolean(cardAccent?.isDarkCard));
    const [visibleLimit, setVisibleLimit] = useState(INITIAL_STREAM_HISTORY_LIMIT);

    useEffect(() => {
      setVisibleLimit(INITIAL_STREAM_HISTORY_LIMIT);
    }, [sessionKey]);

    const maxRegexDepth = useMemo(
      () => computeMaxConfiguredRegexDepth(mergedDisplayRegexScripts),
      [mergedDisplayRegexScripts],
    );

    const recentPages = useMemo(() => {
      return pages.length > visibleLimit ? pages.slice(pages.length - visibleLimit) : pages;
    }, [pages, visibleLimit]);

    if (recentPages.length === 0) return null;
    const hiddenCount = Math.max(0, pages.length - recentPages.length);

    return (
      <div className="mb-5 space-y-4">
        {hiddenCount > 0 && (
          <div className="flex justify-center">
            <button
              type="button"
              onClick={() => setVisibleLimit((prev) => prev + LOAD_MORE_STREAM_HISTORY_STEP)}
              className={`rounded-full border px-3 py-1 font-sans text-[11px] transition-colors cursor-pointer ${
                isModernSurface
                  ? isDark
                    ? "border-[var(--card-border,rgba(148,163,184,0.28))] bg-white/[0.04] text-[#D1D5DB] hover:border-[var(--card-accent,#9CA3AF)] hover:text-white"
                    : "border-[var(--card-border,rgba(148,163,184,0.34))] bg-white text-[#4B5563] hover:border-[var(--card-accent,#4B5563)] hover:text-[#111827]"
                  : "border-[#C5A265]/55 bg-[#FBF6EB] text-[#7A5E36] hover:border-[#8E3535] hover:text-[#7A2A34]"
              }`}
            >
              ↑ 加载更早 {hiddenCount} 幕
            </button>
          </div>
        )}
        {recentPages.map((pg) => {
          const rawDepth = Math.max(1, activePageIndex - pg.index);
          const effectiveFloorDepth =
            maxRegexDepth === null ? 1 : Math.min(rawDepth, maxRegexDepth + 1);
          return (
            <TheaterCanvasStreamFloorCard
              key={pg.stageTurn.id}
              page={pg}
              floorDepth={effectiveFloorDepth}
              mergedDisplayRegexScripts={mergedDisplayRegexScripts}
              typography={typography}
              worldbookTerms={worldbookTerms}
              stageTheme={stageTheme}
              cardAccent={cardAccent}
              charName={charName}
              userName={userName}
              onJumpToPage={onJumpToPage}
            />
          );
        })}
        <div
          className={`flex items-center gap-3 font-sans text-[10.5px] ${
            isModernSurface
              ? isDark
                ? "text-[#9CA3AF]"
                : "text-[#6B7280]"
              : "text-[#9A8466]"
          }`}
        >
          <span
            className={`h-px flex-1 ${
              isModernSurface
                ? "bg-[var(--card-border,rgba(148,163,184,0.28))]"
                : "bg-[#DFCFAF]/75"
            }`}
          />
          <span>当前最新一幕</span>
          <span
            className={`h-px flex-1 ${
              isModernSurface
                ? "bg-[var(--card-border,rgba(148,163,184,0.28))]"
                : "bg-[#DFCFAF]/75"
            }`}
          />
        </div>
      </div>
    );
  },
);
