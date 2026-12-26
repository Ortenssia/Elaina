import React, { useEffect, useMemo, useState } from "react";
import type {
  TheaterCharacterCard,
  TheaterInlineIllustration,
  TheaterPreset,
  TheaterRegexScript,
  TheaterSession,
  TheaterWorldbook,
} from "../../../Service/theaterApi";
import { matchInlineIllustrationsToParagraphs } from "./TheaterInlineIllustrationCard";
import {
  TheaterEmptyOpeningGuard,
  TheaterParagraphInlineMedia,
  TheaterStatusDossierFooter,
} from "./theaterTurnBlocks";
import {
  stripUnclosedStreamingBlocks,
  unwrapCustomXmlWrapperTags,
} from "./theaterTurnPipeline";
import { resolveMaxLiveSandboxIframes } from "../../../Service/theaterBridgeHost";
import { theaterFoley } from "../theaterFoley";
import {
  TheaterHtmlWidget,
  type TheaterHtmlWidgetSeedContext,
} from "../TheaterHtmlWidget";
import {
  expandLegacyAngleMacros,
  extractTheaterThinkingBlocks,
  stripRawVariableUpdateBlocks,
  type TheaterStatusBlock,
  type TheaterWorldbookGlossTerm,
} from "../theaterRichText";
import {
  resolveEffectiveTavernTypography,
  type TheaterTypographyConfig,
} from "../theaterTypography";
import type {
  CardAccentPalette,
  TheaterStageSurfaceTheme,
} from "../../../Sandbox/themeTokens";
import {
  prepareTavernCompatPageContent,
  splitTavernProseAndHtmlSegments,
  splitTavernProseParagraphs,
  type TavernCompatHtmlWidgetItem,
  type TavernCompatPreparedPage,
} from "./tavernCompatPipeline";
export { splitTavernProseParagraphs };
import { TheaterLightShadowWidget } from "./TheaterLightShadowWidget";
import { ReaderWaveformIcon } from "../TheaterReaderBar";
import {
  TheaterInkBleedText,
  TheaterStaticRichText,
} from "./theaterRenderPrimitives";

export interface TavernCompatRendererProps {
  sessionId?: string | null;
  turnId: string;
  rawSource: string;
  streamingPreviewText: string;
  isLiveStreamingTurn: boolean;
  revealNonce: number;
  onBeatRevealDone: (done: boolean) => void;
  onStartEditCurrentPage: () => void;
  mergedDisplayRegexScripts: TheaterRegexScript[];
  activeNodeStatData: Record<string, unknown> | null;
  widgetSeedContext: TheaterHtmlWidgetSeedContext;
  typography: TheaterTypographyConfig;
  activeWorldbookGlossTerms: TheaterWorldbookGlossTerm[];
  frontispieceStatusBlocks: TheaterStatusBlock[];
  totalFrontispieceStatusFields: number;
  showStatusDossierBar: boolean;
  statusExpanded: boolean;
  dossierView: "grimoire" | "card_html";
  wideWidgetModalOpen: boolean;
  stageTheme?: TheaterStageSurfaceTheme;
  cardAccent?: CardAccentPalette | null;
  /** Depth of this floor from the newest turn (`0` = latest turn, `>= 1` = historical turns). */
  floorDepth?: number;
  /** Optional precomputed regex page from parent `useMemo` to avoid running display regexes twice. */
  precomputedPage?: TavernCompatPreparedPage | null;
  /** Optional precomputed 1-to-1 readable paragraphs from `CanonicalTheaterTurn` to avoid re-splitting prose blocks. */
  precomputedReadableParagraphs?: string[];
  dockedStatusIframeActive?: boolean;
  onToggleStatusExpanded: () => void;
  onChangeDossierView: (view: "grimoire" | "card_html") => void;
  onOpenWideStatusModal: () => void;
  onSwitchToGrimoireMode: () => void;
  onUpdateStatData: (nextStat: Record<string, unknown>, merge: boolean) => void;
  onSetMessage: (messageId: number, message: string, swipeId?: number) => void;
  onCreateMessages: (messages: Array<{ role: "user" | "assistant"; message: string }>) => void;
  onSendText: (text: string) => void;
  onSetInput: (text: string) => void;
  onNotice: (msg: string) => void;
  onSessionUpdated?: (session: TheaterSession) => void;
  onWorldbooksUpdated?: (worldbooks: TheaterWorldbook[]) => void;
  onGlobalVarsUpdated?: (globalVars: Record<string, string>) => void;
  onPresetUpdated?: (preset: TheaterPreset) => void;
  onCardUpdated?: (card: TheaterCharacterCard) => void;
  onGlobalRegexUpdated?: (regexes: TheaterRegexScript[]) => void;
  onTriggerContinue?: () => void;
  activeReaderParagraphIndex?: number | null;
  readerPlaying?: boolean;
  onStartReadFromParagraph?: (paragraphIndex: number) => void;
  inlineIllustrations?: TheaterInlineIllustration[];
  inlineCgBusyId?: string | null;
  onOpenCgOverlay?: (path: string) => void;
  onRenderInlineIllustration?: (illustrationId: string, force?: boolean) => void;
  onDeleteInlineIllustration?: (illustrationId: string) => void;
  /** Shown when CAPUT 1 is a host-DOM script placeholder or short AI prompt-seed opening */
  unsupportedPlaceholderBanner?: {
    kind: "prompt_seed" | "unsupported_placeholder";
    rawSnippet: string;
    hasAlternativeOpenings: boolean;
    onOpenOpeningPicker?: () => void;
    onGeneratePromptSeed?: () => void;
  } | null;
}

/**
 * SillyTavern compatibility page renderer:
 * - Streaming budget: zero `markdownOnly` display regex runs or sandbox iframe renders
 *   while tokens are streaming; renders a lightweight prose preview until `GENERATION_ENDED`.
 * - Finalized render: skips heuristic `extractTheaterStatusBlocks` disassembly and runs
 *   the faithful `markdownOnly` display pipeline + sandboxed widget frames.
 * - Enforces bounded concurrent live iframes (suppresses duplicate footer status iframes
 *   when the wide status modal is open) and exposes a 1-click fallback to Grimoire mode.
 */
export const TavernCompatRenderer: React.FC<TavernCompatRendererProps> = ({
  sessionId,
  turnId,
  rawSource,
  streamingPreviewText,
  isLiveStreamingTurn,
  revealNonce,
  onBeatRevealDone,
  onStartEditCurrentPage: _onStartEditCurrentPage,
  mergedDisplayRegexScripts,
  activeNodeStatData,
  widgetSeedContext,
  typography,
  activeWorldbookGlossTerms,
  frontispieceStatusBlocks,
  totalFrontispieceStatusFields,
  showStatusDossierBar,
  statusExpanded,
  dossierView,
  wideWidgetModalOpen,
  stageTheme = "parchment",
  cardAccent = null,
  floorDepth = 0,
  precomputedPage = null,
  precomputedReadableParagraphs,
  dockedStatusIframeActive = false,
  onToggleStatusExpanded,
  onChangeDossierView,
  onOpenWideStatusModal,
  onSwitchToGrimoireMode,
  onUpdateStatData,
  onSetMessage,
  onCreateMessages,
  onSendText,
  onSetInput,
  onNotice,
  onSessionUpdated,
  onWorldbooksUpdated,
  onGlobalVarsUpdated,
  onPresetUpdated,
  onCardUpdated,
  onGlobalRegexUpdated,
  onTriggerContinue,
  activeReaderParagraphIndex = null,
  readerPlaying = false,
  onStartReadFromParagraph,
  inlineIllustrations,
  inlineCgBusyId = null,
  onOpenCgOverlay,
  onRenderInlineIllustration,
  onDeleteInlineIllustration,
  unsupportedPlaceholderBanner,
}) => {
  const [activeJsWidgetIds, setActiveJsWidgetIds] = useState<string[]>([]);
  const [reloadCounts, setReloadCounts] = useState<Record<string, number>>({});
  const [expandedInlineWidget, setExpandedInlineWidget] = useState<TavernCompatHtmlWidgetItem | null>(null);

  useEffect(() => {
    setActiveJsWidgetIds([]);
    setExpandedInlineWidget(null);
  }, [turnId]);

  useEffect(() => {
    if (!expandedInlineWidget) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopImmediatePropagation();
        setExpandedInlineWidget(null);
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [expandedInlineWidget]);

  const streamingCleanPreview = useMemo(() => {
    if (!isLiveStreamingTurn) return "";
    const split = extractTheaterThinkingBlocks(streamingPreviewText);
    return expandLegacyAngleMacros(
      unwrapCustomXmlWrapperTags(
        stripUnclosedStreamingBlocks(
          stripRawVariableUpdateBlocks(split.prose)
            .replace(/<!--[\s\S]*?-->/g, "")
            .replace(
              /<(option_list|options_list|choice_list|action_list|action_options|options|choices|sparks|suggestions|ta_choices|tw_choices|status_bar|status_panel)\b[^>]*>[\s\S]*?(?:<\/\1\s*>|$)/gi,
              "",
            ),
        ),
        { unwrapStatusWrappers: true, unwrapUnderscoreTags: true },
      ),
      widgetSeedContext.personaName,
      widgetSeedContext.charData?.name,
    )
      .replace(/\r\n?/g, "\n")
      .replace(/^(?:[ \t]*\n)+/, "")
      .replace(/\n{3,}/g, "\n\n");
  }, [
    isLiveStreamingTurn,
    streamingPreviewText,
    widgetSeedContext.personaName,
    widgetSeedContext.charData?.name,
  ]);

  const prepared = useMemo(() => {
    if (isLiveStreamingTurn) return null;
    if (precomputedPage) return precomputedPage;
    return prepareTavernCompatPageContent({
      rawSource,
      scripts: mergedDisplayRegexScripts,
      statData: activeNodeStatData,
      charName: widgetSeedContext.charData?.name,
      userName: widgetSeedContext.personaName,
      floorDepth,
    });
  }, [
    isLiveStreamingTurn,
    precomputedPage,
    rawSource,
    mergedDisplayRegexScripts,
    activeNodeStatData,
    widgetSeedContext.charData?.name,
    widgetSeedContext.personaName,
    floorDepth,
  ]);

  const isModernSurface = stageTheme !== "parchment";
  const isDarkStage =
    stageTheme === "nocturne" ||
    (stageTheme === "adaptive" && Boolean(cardAccent?.isDarkCard));

  const effectiveTavernTypography = useMemo<TheaterTypographyConfig>(
    () =>
      resolveEffectiveTavernTypography({
        typography,
        stageTheme,
        cardAccent,
      }),
    [typography, stageTheme, cardAccent],
  );

  // Must run unconditionally above the streaming early return to satisfy React's Rules of Hooks.
  const inlineIllustrationMatch = useMemo(() => {
    if (!inlineIllustrations || inlineIllustrations.length === 0) {
      return {
        byParagraph: new Map<number, TheaterInlineIllustration[]>(),
        unmatched: [] as TheaterInlineIllustration[],
      };
    }
    if (precomputedReadableParagraphs) {
      return matchInlineIllustrationsToParagraphs(
        precomputedReadableParagraphs,
        inlineIllustrations,
      );
    }
    if (!prepared?.blocks) {
      return {
        byParagraph: new Map<number, TheaterInlineIllustration[]>(),
        unmatched: [] as TheaterInlineIllustration[],
      };
    }
    const allParas: string[] = [];
    for (const block of prepared.blocks) {
      if (block.kind !== "prose") continue;
      for (const seg of splitTavernProseAndHtmlSegments(block.text)) {
        if (seg.kind === "prose") allParas.push(seg.text);
      }
    }
    return matchInlineIllustrationsToParagraphs(allParas, inlineIllustrations);
  }, [precomputedReadableParagraphs, prepared?.blocks, inlineIllustrations]);

  // Streaming path: lightweight throttled prose preview, zero iframe mounts / zero regex passes.
  if (isLiveStreamingTurn || !prepared) {
    const streamParagraphs = streamingCleanPreview
      ? splitTavernProseParagraphs(streamingCleanPreview)
      : [];
    return (
      <div className="tavern-prose-column space-y-2">
        <div
          className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 font-sans text-[10.5px] ${
            isModernSurface
              ? isDarkStage
                ? "border-[var(--card-border,rgba(148,163,184,0.24))] bg-[var(--card-tint,rgba(255,255,255,0.05))] text-[#D1D5DB]"
                : "border-[var(--card-border,rgba(148,163,184,0.28))] bg-[var(--card-tint,rgba(107,114,128,0.05))] text-[#374151]"
              : "border-[#C5A265]/45 bg-[#F7EFE0]/90 text-[#5C4426]"
          }`}
        >
          <span
            className="h-1.5 w-1.5 rounded-full animate-pulse"
            style={{ backgroundColor: isModernSurface ? "var(--card-accent, #6B7280)" : "#B08A4E" }}
          />
          <span>酒馆原版流式预览 · 生成完毕后自动挂载卡内界面</span>
        </div>
        {streamParagraphs.length > 0 ? (
          <div className="tavern-prose-flow">
            {streamParagraphs.map((para, pIdx) => {
              const isLastPara = pIdx === streamParagraphs.length - 1;
              return (
                <p
                  key={`tavern-stream-p-${turnId}-${pIdx}`}
                  className={`theater-manuscript-para whitespace-pre-wrap ${
                    isLastPara ? "newly-arrived" : ""
                  } ${isModernSurface ? "tavern-modern-prose" : "text-[#2A1F19]"}`}
                >
                  {isLastPara ? (
                    <TheaterInkBleedText
                      text={para}
                      beatKey={`${turnId}:tavern-stream:${pIdx}`}
                      isStreaming={true}
                      revealNonce={revealNonce}
                      onDoneChange={onBeatRevealDone}
                      typography={effectiveTavernTypography}
                      worldbookTerms={activeWorldbookGlossTerms}
                      calmGlossMode={true}
                      isDarkSurface={isDarkStage}
                    />
                  ) : (
                    <TheaterStaticRichText
                      text={para}
                      typography={effectiveTavernTypography}
                      worldbookTerms={activeWorldbookGlossTerms}
                      calmGlossMode={true}
                      isDarkSurface={isDarkStage}
                    />
                  )}
                </p>
              );
            })}
          </div>
        ) : null}
      </div>
    );
  }

  const inlineWidgets: TavernCompatHtmlWidgetItem[] = prepared.inlineWidgets;
  const statusWidgets: TavernCompatHtmlWidgetItem[] = prepared.statusWidgets;
  const maxLiveIframes = resolveMaxLiveSandboxIframes();
  const hasFooterContent =
    showStatusDossierBar &&
    (frontispieceStatusBlocks.length > 0 || statusWidgets.length > 0);

  // Separate static zero-iframe Shadow DOM light-frontend blocks from interactive JS sandbox widgets.
  const interactiveInlineWidgets = inlineWidgets.filter((w) => !w.isStaticLightHtml);
  const inlineModalActive = Boolean(expandedInlineWidget && !expandedInlineWidget.isStaticLightHtml);
  const anyModalIframeOpen = wideWidgetModalOpen || inlineModalActive;
  const reservedExternalIframes = (anyModalIframeOpen ? 1 : 0) + (dockedStatusIframeActive && !anyModalIframeOpen ? 1 : 0);
  // Enforce platform-configurable concurrent iframe budget (`<= 2` desktop, `<= 1` mobile):
  // - Static HTML+CSS light-frontend widgets render via Shadow DOM and consume 0 iframe slots.
  // - Interactive JS widgets beyond the concurrent budget render an explicit 1-click mount card
  //   instead of being silently dropped.
  const visibleInlineBudget = Math.max(0, maxLiveIframes - reservedExternalIframes);

  const mountedJsWidgetIdSet = new Set<string>();
  const prioritizedIds = [
    ...activeJsWidgetIds.filter((id) => interactiveInlineWidgets.some((w) => w.id === id)),
    ...interactiveInlineWidgets.map((w) => w.id),
  ];
  for (const id of prioritizedIds) {
    if (mountedJsWidgetIdSet.size >= visibleInlineBudget) break;
    mountedJsWidgetIdSet.add(id);
  }

  const remainingIframeSlots = Math.max(
    0,
    maxLiveIframes - mountedJsWidgetIdSet.size - reservedExternalIframes,
  );
  const canMountFooterStatusIframe =
    statusExpanded &&
    !anyModalIframeOpen &&
    !dockedStatusIframeActive &&
    remainingIframeSlots > 0 &&
    statusWidgets.length > 0 &&
    (dossierView === "card_html" || frontispieceStatusBlocks.length === 0);

  const handleActivateJsWidget = (widgetId: string) => {
    theaterFoley.playClick("soft");
    setActiveJsWidgetIds((prev) => [widgetId, ...prev.filter((id) => id !== widgetId)]);
  };

  const handleReloadWidget = (widgetId: string) => {
    theaterFoley.playClick("soft");
    setReloadCounts((prev) => ({ ...prev, [widgetId]: (prev[widgetId] ?? 0) + 1 }));
  };

  let interactiveMountOrder = 0;
  let renderedProseParaCounter = 0;

  const renderInlineWidget = (w: TavernCompatHtmlWidgetItem) => {
    const isStatic = Boolean(w.isStaticLightHtml);
    const isMountedJs = !isStatic && mountedJsWidgetIdSet.has(w.id);
    const shouldLazyMount = isMountedJs && interactiveMountOrder > 0;
    if (isMountedJs) interactiveMountOrder += 1;

    return (
      <div
        key={`tavern-inline-${w.id}-${turnId}`}
        onClick={(e) => e.stopPropagation()}
        className="group/widget relative my-2 w-full font-sans tracking-normal"
      >
        {/* External non-overlapping micro-bar above the widget so Theater controls never cover card top-right buttons */}
        <div className="mb-1 flex items-center justify-end">
          <div
            data-testid="widget-external-bar"
            className={`inline-flex items-center gap-1 rounded-full border px-1.5 py-0.5 text-[10px] opacity-45 transition-opacity duration-150 group-hover/widget:opacity-100 focus-within:opacity-100 ${
              isModernSurface
                ? isDarkStage
                  ? "border-[var(--card-border,rgba(148,163,184,0.22))] bg-[#1B1D22]/85 text-[#D1D5DB]"
                  : "border-[var(--card-border,rgba(148,163,184,0.28))] bg-white/90 text-[#4B5563]"
                : "border-[#C5A265]/40 bg-[#FAF5EA]/85 text-[#5C4426]"
            }`}
          >
            <span className="max-w-[140px] truncate px-1 opacity-80">{w.name}</span>
            {isMountedJs && (
              <button
                type="button"
                onClick={() => handleReloadWidget(w.id)}
                className={`rounded-full px-1.5 py-0.5 cursor-pointer ${
                  isDarkStage
                    ? "hover:bg-white/10"
                    : isModernSurface
                      ? "hover:bg-black/5"
                      : "hover:bg-[#EFE2C6]"
                }`}
                title="重新挂载此组件"
                aria-label="重新挂载此组件"
              >
                ↻
              </button>
            )}
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("brass");
                setExpandedInlineWidget(w);
              }}
              className={`rounded-full px-1.5 py-0.5 font-medium cursor-pointer ${
                isModernSurface
                  ? "text-[var(--card-accent-ink,#374151)] hover:bg-black/5"
                  : isDarkStage
                    ? "text-[#C9B3E6] hover:bg-white/10"
                    : "text-[#38487E] hover:bg-[#ECE8F4]"
              }`}
              title="在宽幅视窗中展开查看"
              aria-label="在宽幅视窗中展开查看"
            >
              ⤢
            </button>
          </div>
        </div>

        {isStatic ? (
          <TheaterLightShadowWidget
            html={w.html}
            title={w.name}
            stageTheme={stageTheme}
            cardAccent={cardAccent}
            sharedStyles={prepared.sharedStyles}
            onSetInput={onSetInput}
          />
        ) : isMountedJs ? (
          <TheaterHtmlWidget
            sessionId={sessionId}
            widget={w}
            seed={widgetSeedContext}
            sharedStyles={prepared.sharedStyles}
            minHeight={96}
            maxHeight={16000}
            reloadVersion={reloadCounts[w.id] ?? 0}
            lazyMount={shouldLazyMount}
            onUpdateStatData={onUpdateStatData}
            onSetMessage={onSetMessage}
            onCreateMessages={onCreateMessages}
            onSendText={onSendText}
            onSetInput={onSetInput}
            onNotice={onNotice}
            onFallbackToGrimoire={onSwitchToGrimoireMode}
            onRequestReload={() => handleReloadWidget(w.id)}
            onRequestExpand={() => {
              theaterFoley.playClick("brass");
              setExpandedInlineWidget(w);
            }}
            onSessionUpdated={onSessionUpdated}
            onWorldbooksUpdated={onWorldbooksUpdated}
            onGlobalVarsUpdated={onGlobalVarsUpdated}
            onPresetUpdated={onPresetUpdated}
            onCardUpdated={onCardUpdated}
            onGlobalRegexUpdated={onGlobalRegexUpdated}
            onTriggerContinue={onTriggerContinue}
          />
        ) : (
          <div
            className={`flex items-center justify-between gap-2 rounded-lg border border-dashed px-3 py-2 text-[11.5px] ${
              isModernSurface
                ? isDarkStage
                  ? "border-[var(--card-border,rgba(148,163,184,0.28))] bg-[#1F2229]/85 text-[#D1D5DB]"
                  : "border-[var(--card-border,rgba(148,163,184,0.34))] bg-[var(--card-tint,rgba(107,114,128,0.05))] text-[#4B5563]"
                : "border-[#C5A265]/55 bg-[#FBF6EB]/85 text-[#6E5637]"
            }`}
          >
            <span className="truncate">
              ✦ {w.name}（超出同屏 {maxLiveIframes} 沙箱预算，点击可即时切换挂载）
            </span>
            <button
              type="button"
              onClick={() => handleActivateJsWidget(w.id)}
              style={isModernSurface ? { backgroundColor: "var(--card-accent, #374151)" } : undefined}
              className={`shrink-0 rounded-full px-2.5 py-0.5 text-[11px] font-medium text-white cursor-pointer ${
                isModernSurface
                  ? "hover:opacity-90"
                  : "border border-[#B08A4E]/70 bg-[#9E3B49] text-[#FDF8EE] hover:bg-[#862E3B]"
              }`}
            >
              展开挂载
            </button>
          </div>
        )}
      </div>
    );
  };

  return (
    <>
      {inlineWidgets.length === 0 && unsupportedPlaceholderBanner && (
        <TheaterEmptyOpeningGuard
          guard={unsupportedPlaceholderBanner}
          variant="tavern_compat"
          isDarkSurface={isDarkStage}
        />
      )}
      {prepared.blocks.map((block, bIdx) => {
        if (block.kind !== "prose") {
          return renderInlineWidget(block.widget);
        }
        const segments = splitTavernProseAndHtmlSegments(block.text);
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
          <React.Fragment key={`tavern-prose-block-${turnId}-${bIdx}`}>
            {grouped.map((item, gIdx) => {
              if (item.kind === "html") {
                const compactHtml = item.isBlockHtml
                  ? item.text
                  : item.text
                      .replace(/\r\n?/g, "\n")
                      .replace(/\n(?:[ \t]*\n){2,}/g, "\n\n");
                return (
                  <div
                    key={`tavern-prose-html-${turnId}-${bIdx}-${gIdx}`}
                    className={item.isBlockHtml ? "tavern-prose-column my-2" : "tavern-prose-column"}
                  >
                    <TheaterLightShadowWidget
                      html={compactHtml}
                      preserveWhitespace={!item.isBlockHtml}
                      stageTheme={stageTheme}
                      cardAccent={cardAccent}
                      sharedStyles={prepared.sharedStyles}
                      onSetInput={onSetInput}
                      className={
                        item.isBlockHtml
                          ? "select-text"
                          : `theater-manuscript-para select-text ${
                              isModernSurface ? "tavern-modern-prose" : ""
                            }`
                      }
                    />
                  </div>
                );
              }
              return (
                <div
                  key={`tavern-prose-${turnId}-${bIdx}-${gIdx}`}
                  className="tavern-prose-column tavern-prose-flow"
                >
                  {item.paragraphs.map((para, pIdx) => {
                    const globalParaIdx = renderedProseParaCounter++;
                    const isActiveReaderPara = activeReaderParagraphIndex === globalParaIdx;
                    const attachedIllustrations = inlineIllustrationMatch.byParagraph.get(globalParaIdx);
                    const hasReadableText = para.replace(/\[cg:[^\]\r\n]+\]/gi, "").trim().length > 0;
                    return (
                      <React.Fragment key={`tavern-prose-${turnId}-${bIdx}-${gIdx}-p-${pIdx}`}>
                        <div
                          data-reader-para={globalParaIdx}
                          className={`group/para theater-reader-para ${
                            isActiveReaderPara ? "theater-reader-para-active" : ""
                          }`}
                        >
                          {onStartReadFromParagraph && hasReadableText && (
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
                              isModernSurface ? "tavern-modern-prose" : "text-[#2A1F19]"
                            }`}
                          >
                            <TheaterStaticRichText
                              text={para}
                              typography={effectiveTavernTypography}
                              worldbookTerms={activeWorldbookGlossTerms}
                              calmGlossMode={true}
                              isDarkSurface={isDarkStage}
                            />
                          </p>
                        </div>
                        <TheaterParagraphInlineMedia
                          illustrations={attachedIllustrations}
                          isModernSurface={isModernSurface}
                          isDarkSurface={isDarkStage}
                          busyId={inlineCgBusyId}
                          onOpenOverlay={onOpenCgOverlay}
                          onRender={onRenderInlineIllustration}
                          onDelete={onDeleteInlineIllustration}
                        />
                      </React.Fragment>
                    );
                  })}
                </div>
              );
            })}
          </React.Fragment>
        );
      })}

      <TheaterParagraphInlineMedia
        illustrations={inlineIllustrationMatch.unmatched}
        isModernSurface={isModernSurface}
        isDarkSurface={isDarkStage}
        busyId={inlineCgBusyId}
        onOpenOverlay={onOpenCgOverlay}
        onRender={onRenderInlineIllustration}
        onDelete={onDeleteInlineIllustration}
        wrapperClassName="tavern-prose-column space-y-2"
      />

      {/* Centered Wide Inspection Modal for Any Inline Light-Frontend Widget */}
      {expandedInlineWidget && (
        <div
          onClick={() => setExpandedInlineWidget(null)}
          className="fixed inset-0 z-[90] flex items-center justify-center bg-[#231912]/48 p-5 backdrop-blur-[2px]"
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className={`theater-subpanel flex max-h-[88vh] w-full max-w-[960px] flex-col overflow-hidden rounded-2xl border shadow-[0_22px_54px_rgba(32,20,10,0.34)] ${
              isDarkStage
                ? "border-[rgba(148,163,184,0.28)] bg-[#1B1D22] text-[#E5E7EB]"
                : "border-[#C5A265]/75 bg-[#FAF4E8]"
            }`}
          >
            <div
              className={`flex items-center justify-between border-b px-4 py-2.5 text-[12.5px] ${
                isDarkStage
                  ? "border-[rgba(148,163,184,0.22)] bg-[#17191E] text-[#F3F4F6]"
                  : "border-[#DFC9A1] bg-[#F4EBD7] text-[#3B2C1D]"
              }`}
            >
              <div className="flex items-center gap-2 font-semibold">
                <span className={isDarkStage ? "text-[var(--card-accent,#D8B986)]" : "text-[#B08A4E]"}>✦</span>
                <span>{expandedInlineWidget.name}</span>
              </div>
              <div className="flex items-center gap-2">
                {!expandedInlineWidget.isStaticLightHtml && (
                  <button
                    type="button"
                    onClick={() => handleReloadWidget(expandedInlineWidget.id)}
                    className={`rounded border px-2 py-0.5 text-[11px] cursor-pointer ${
                      isDarkStage
                        ? "border-white/20 bg-white/8 text-[#E5E7EB] hover:bg-white/15"
                        : "border-[#C5A265]/60 bg-[#FAF5EA] text-[#5C4426] hover:bg-[#EFE2C6]"
                    }`}
                  >
                    ↻ 重载
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => setExpandedInlineWidget(null)}
                  className={`rounded border px-2.5 py-0.5 text-[11px] cursor-pointer ${
                    isDarkStage
                      ? "border-white/20 bg-white/8 text-[#E5E7EB] hover:bg-white/15"
                      : "border-[#C5A265]/60 bg-[#FAF5EA] text-[#5C4426] hover:bg-[#EFE2C6]"
                  }`}
                >
                  关闭 (Esc)
                </button>
              </div>
            </div>
            <div className="flex-1 overflow-y-auto p-4">
              {expandedInlineWidget.isStaticLightHtml ? (
                <TheaterLightShadowWidget
                  html={expandedInlineWidget.html}
                  title={expandedInlineWidget.name}
                  stageTheme={stageTheme}
                  cardAccent={cardAccent}
                  sharedStyles={prepared.sharedStyles}
                  onSetInput={onSetInput}
                />
              ) : (
                <TheaterHtmlWidget
                  sessionId={sessionId}
                  widget={expandedInlineWidget}
                  seed={widgetSeedContext}
                  sharedStyles={prepared.sharedStyles}
                  minHeight={560}
                  maxHeight={16000}
                  reloadVersion={reloadCounts[expandedInlineWidget.id] ?? 0}
                  onUpdateStatData={onUpdateStatData}
                  onSetMessage={onSetMessage}
                  onCreateMessages={onCreateMessages}
                  onSendText={onSendText}
                  onSetInput={onSetInput}
                  onNotice={onNotice}
                  onFallbackToGrimoire={onSwitchToGrimoireMode}
                  onSessionUpdated={onSessionUpdated}
                  onWorldbooksUpdated={onWorldbooksUpdated}
                  onGlobalVarsUpdated={onGlobalVarsUpdated}
                  onPresetUpdated={onPresetUpdated}
                  onCardUpdated={onCardUpdated}
                  onGlobalRegexUpdated={onGlobalRegexUpdated}
                  onTriggerContinue={onTriggerContinue}
                />
              )}
            </div>
          </div>
        </div>
      )}

      {/* Collapsible Status Strip (aligned with reading column when collapsed; full width when expanded for wide card panels) */}
      {hasFooterContent && (
        <TheaterStatusDossierFooter
          turnId={turnId}
          variant="tavern_compat"
          isDarkSurface={isDarkStage}
          isModernSurface={isModernSurface}
          statusBlocks={frontispieceStatusBlocks}
          totalStatusFields={totalFrontispieceStatusFields}
          statusExpanded={statusExpanded}
          onToggleStatusExpanded={onToggleStatusExpanded}
          onOpenWideStatusModal={onOpenWideStatusModal}
          hasStatusWidgets={statusWidgets.length > 0}
          statusWidgetTitle={statusWidgets[0]?.name}
          staleMvu={
            (widgetSeedContext.currentMessageId ?? 0) > 0 &&
            Boolean(activeNodeStatData && Object.keys(activeNodeStatData).length > 0) &&
            !/<UpdateVariable[\s\S]*?<\/UpdateVariable>/i.test(rawSource)
          }
          dossierView={dossierView}
          onChangeDossierView={onChangeDossierView}
          expandedContent={
            canMountFooterStatusIframe ? (
              <div className="space-y-2.5">
                {statusWidgets.slice(0, 1).map((w) => (
                  <TheaterHtmlWidget
                    sessionId={sessionId}
                    key={`tavern-footer-widget-${w.id}-${turnId}`}
                    widget={w}
                    seed={widgetSeedContext}
                    sharedStyles={prepared.sharedStyles}
                    minHeight={180}
                    maxHeight={16000}
                    onUpdateStatData={onUpdateStatData}
                    onSetMessage={onSetMessage}
                    onCreateMessages={onCreateMessages}
                    onSendText={onSendText}
                    onSetInput={onSetInput}
                    onNotice={onNotice}
                    onFallbackToGrimoire={onSwitchToGrimoireMode}
                    onSessionUpdated={onSessionUpdated}
                    onWorldbooksUpdated={onWorldbooksUpdated}
                    onGlobalVarsUpdated={onGlobalVarsUpdated}
                    onPresetUpdated={onPresetUpdated}
                    onCardUpdated={onCardUpdated}
                    onGlobalRegexUpdated={onGlobalRegexUpdated}
                    onTriggerContinue={onTriggerContinue}
                  />
                ))}
              </div>
            ) : frontispieceStatusBlocks.length > 0 ? undefined : wideWidgetModalOpen ? (
              <div className="text-[11.5px] text-[#7D6A50]">
                卡内状态面板已在宽幅视窗中打开。
              </div>
            ) : null
          }
        />
      )}
    </>
  );
};
