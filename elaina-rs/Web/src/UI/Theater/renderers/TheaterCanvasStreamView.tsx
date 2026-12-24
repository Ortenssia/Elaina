import React, { useMemo } from "react";
import type { TheaterRegexScript, TheaterTurn } from "../../../Service/theaterApi";
import type { TheaterTypographyConfig } from "../theaterTypography";
import type { TheaterWorldbookGlossTerm } from "../theaterRichText";
import { extractTheaterThinkingBlocks } from "../theaterRichText";
import {
  hasRichInlineStyledHtml,
  prepareTavernCompatPageContent,
} from "./tavernCompatPipeline";
import { TheaterLightShadowWidget } from "./TheaterLightShadowWidget";
import { splitTavernProseParagraphs } from "./TavernCompatRenderer";
import { TheaterStaticRichText } from "./theaterRenderPrimitives";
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

    const effectiveTypography = useMemo<TheaterTypographyConfig>(() => {
      if (!isModernSurface) {
        return {
          ...typography,
          roles: {
            ...typography.roles,
            dialogue: { ...typography.roles.dialogue, fontWeight: 500 },
          },
        };
      }
      const narrationColor = isDark ? "#E5E7EB" : "#1F2328";
      const dialogueColor =
        cardAccent?.accentInkHex || (isDark ? "#F3F4F6" : "#111827");
      const actionColor = isDark ? "#9CA3AF" : "#6B7280";
      const subtleAccentInk =
        cardAccent?.accentInkHex || (isDark ? "#D1D5DB" : "#374151");
      return {
        ...typography,
        worldbookGlossColor: subtleAccentInk,
        roles: {
          ...typography.roles,
          narration: { ...typography.roles.narration, color: narrationColor },
          dialogue: { ...typography.roles.dialogue, color: dialogueColor, bold: true, fontWeight: 500 },
          action: { ...typography.roles.action, color: actionColor },
          term: { ...typography.roles.term, color: subtleAccentInk, subtleBg: false },
          location: { ...typography.roles.location, color: subtleAccentInk, subtleBg: false },
          bookTitle: { ...typography.roles.bookTitle, color: isDark ? "#D1D5DB" : "#374151" },
        },
      };
    }, [isModernSurface, isDark, cardAccent?.accentInkHex, typography]);

    const prepared = useMemo(() => {
      const rawSource =
        page.stageTurn.rawOutput ??
        page.stageTurn.beats.map((b) => b.displayText).join("\n\n");
      const split = extractTheaterThinkingBlocks(rawSource);
      return prepareTavernCompatPageContent({
        rawSource: split.prose || rawSource,
        scripts: mergedDisplayRegexScripts,
        statData: page.stageTurn.statData ?? null,
        charName,
        userName,
        floorDepth,
      });
    }, [page.stageTurn, mergedDisplayRegexScripts, charName, userName, floorDepth]);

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
              if (hasRichInlineStyledHtml(blk.text)) {
                const compactHtml = blk.text
                  .replace(/\r\n?/g, "\n")
                  .replace(/\n(?:[ \t]*\n){2,}/g, "\n\n");
                return (
                  <div key={`hist-p-${bIdx}`} className="tavern-prose-column">
                    <TheaterLightShadowWidget
                      html={compactHtml}
                      preserveWhitespace
                      stageTheme={stageTheme}
                      cardAccent={cardAccent}
                      className={`theater-manuscript-para text-[0.96em] select-text ${
                        isModernSurface ? "tavern-modern-prose" : ""
                      }`}
                    />
                  </div>
                );
              }
              const paragraphs = splitTavernProseParagraphs(blk.text);
              if (paragraphs.length === 0) return null;
              return (
                <div
                  key={`hist-p-${bIdx}`}
                  className="tavern-prose-column tavern-prose-flow"
                >
                  {paragraphs.map((para, pIdx) => (
                    <p
                      key={`hist-p-${bIdx}-${pIdx}`}
                      className={`theater-manuscript-para whitespace-pre-wrap text-[0.96em] select-text ${
                        isModernSurface ? "tavern-modern-prose" : ""
                      }`}
                    >
                      <TheaterStaticRichText
                        text={para}
                        typography={effectiveTypography}
                        worldbookTerms={worldbookTerms}
                        calmGlossMode={true}
                      />
                    </p>
                  ))}
                </div>
              );
            }
            if (blk.widget.isStaticLightHtml) {
              return (
                <div key={`hist-s-${blk.widget.id}`} className="font-sans tracking-normal">
                  <TheaterLightShadowWidget
                    html={blk.widget.html}
                    title={blk.widget.name}
                    stageTheme={stageTheme}
                    cardAccent={cardAccent}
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
        </div>
      </div>
    );
  },
);

interface TheaterCanvasStreamHistoryProps {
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

/**
 * Virtualized/frozen continuous floor stream for prior chapters in Tavern Canvas Stream mode:
 * - Renders historical turns directly above the active live floor so dialogue flows continuously
 *   without clicking page-turn buttons.
 * - Uses per-floor React.memo isolation + zero-iframe Shadow DOM for static light HTML blocks
 *   and compact click-to-inspect chips for heavy JS widgets so streaming remains rock-solid at 60fps.
 */
export const TheaterCanvasStreamHistory: React.FC<TheaterCanvasStreamHistoryProps> = React.memo(
  ({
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
    const recentPages = useMemo(() => {
      const limit = 12;
      return pages.length > limit ? pages.slice(pages.length - limit) : pages;
    }, [pages]);

    if (recentPages.length === 0) return null;

    return (
      <div className="mb-5 space-y-4">
        {pages.length > recentPages.length && (
          <div
            className={`text-center font-sans text-[11px] ${
              isModernSurface
                ? isDark
                  ? "text-[#9CA3AF]"
                  : "text-[#6B7280]"
                : "text-[#8E7757]"
            }`}
          >
            · 此前 {pages.length - recentPages.length} 幕已折收，可点击顶部页码跳转回看 ·
          </div>
        )}
        {recentPages.map((pg) => (
          <TheaterCanvasStreamFloorCard
            key={pg.stageTurn.id}
            page={pg}
            floorDepth={Math.max(1, activePageIndex - pg.index)}
            mergedDisplayRegexScripts={mergedDisplayRegexScripts}
            typography={typography}
            worldbookTerms={worldbookTerms}
            stageTheme={stageTheme}
            cardAccent={cardAccent}
            charName={charName}
            userName={userName}
            onJumpToPage={onJumpToPage}
          />
        ))}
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
