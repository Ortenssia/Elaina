import React, { useEffect, useMemo, useState } from "react";
import type {
  TheaterCharacterCard,
  TheaterPreset,
  TheaterRegexScript,
  TheaterSession,
  TheaterWorldbook,
} from "../../../Service/theaterApi";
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
import type { TheaterTypographyConfig } from "../theaterTypography";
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
  TheaterStatusCard,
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
      if (e.key === "Escape") setExpandedInlineWidget(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [expandedInlineWidget]);

  const streamingCleanPreview = useMemo(() => {
    if (!isLiveStreamingTurn) return "";
    const split = extractTheaterThinkingBlocks(streamingPreviewText);
    return expandLegacyAngleMacros(
      stripRawVariableUpdateBlocks(split.prose)
        .replace(/<!--[\s\S]*?-->/g, "")
        .replace(/<game\b[^>]*>([\s\S]*?)<\/game>/gi, "$1")
        .replace(/<\/?game\b[^>]*>/gi, "")
        .replace(/<正文\s*>([\s\S]*?)<\/正文\s*>/g, "$1")
        .replace(/<\/?正文\s*>/g, ""),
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

  const effectiveTavernTypography = useMemo<TheaterTypographyConfig>(() => {
    if (!isModernSurface) {
      return {
        ...typography,
        roles: {
          ...typography.roles,
          dialogue: { ...typography.roles.dialogue, fontWeight: 500 },
        },
      };
    }
    const narrationColor = isDarkStage ? "#E5E7EB" : "#1F2328";
    const dialogueColor =
      cardAccent?.accentInkHex || (isDarkStage ? "#F3F4F6" : "#111827");
    const actionColor = isDarkStage ? "#9CA3AF" : "#6B7280";
    const subtleAccentInk =
      cardAccent?.accentInkHex || (isDarkStage ? "#D1D5DB" : "#374151");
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
        bookTitle: { ...typography.roles.bookTitle, color: isDarkStage ? "#D1D5DB" : "#374151" },
      },
    };
  }, [isModernSurface, isDarkStage, cardAccent?.accentInkHex, typography]);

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
                    />
                  ) : (
                    <TheaterStaticRichText
                      text={para}
                      typography={effectiveTavernTypography}
                      worldbookTerms={activeWorldbookGlossTerms}
                      calmGlossMode={true}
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
        {/* Frameless hover-revealed floating mini-capsule (zero permanent box-in-box clutter) */}
        <div
          className={`pointer-events-none absolute right-2 top-1.5 z-20 flex items-center gap-1 rounded-full border px-1.5 py-0.5 text-[10px] opacity-0 backdrop-blur-md transition-opacity duration-150 group-hover/widget:pointer-events-auto group-hover/widget:opacity-100 focus-within:pointer-events-auto focus-within:opacity-100 ${
            isModernSurface
              ? isDarkStage
                ? "border-[var(--card-border,rgba(148,163,184,0.28))] bg-[#1B1D22]/90 text-[#E5E7EB] shadow-[0_4px_12px_rgba(0,0,0,0.45)]"
                : "border-[var(--card-border,rgba(148,163,184,0.32))] bg-white/92 text-[#374151] shadow-[0_3px_10px_rgba(15,23,42,0.10)]"
              : "border-[#C5A265]/45 bg-[#FAF5EA]/90 text-[#5C4426] shadow-[0_3px_10px_rgba(72,54,34,0.14)]"
          }`}
        >
          <span className="max-w-[120px] truncate px-1 opacity-75">{w.name}</span>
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
          >
            ⤢
          </button>
        </div>

        {isStatic ? (
          <TheaterLightShadowWidget
            html={w.html}
            title={w.name}
            stageTheme={stageTheme}
            cardAccent={cardAccent}
          />
        ) : isMountedJs ? (
          <TheaterHtmlWidget
            sessionId={sessionId}
            widget={w}
            seed={widgetSeedContext}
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
        <div
          onClick={(e) => e.stopPropagation()}
          className={`tavern-prose-column my-2 rounded-[11px] border px-4 py-3 text-[12.5px] leading-relaxed shadow-[0_3px_12px_rgba(72,54,34,0.08)] ${
            unsupportedPlaceholderBanner.kind === "prompt_seed"
              ? "border-[#C5A265]/65 bg-[#FAF3E4]/95 text-[#4E351B]"
              : "border-[#C67B5C]/55 bg-[#FBF1EA]/95 text-[#5C2B1C]"
          }`}
        >
          <div
            className={`flex items-center gap-2 font-semibold ${
              unsupportedPlaceholderBanner.kind === "prompt_seed"
                ? "text-[#70441A]"
                : "text-[#7A2A1C]"
            }`}
          >
            <span>✦</span>
            <span>
              {unsupportedPlaceholderBanner.kind === "prompt_seed"
                ? "AI 触发型短指令开场白（点击下方按钮即可现场生成开场剧情）"
                : "当前开场白为酒馆宿主脚本占位符（无正文内容）"}
            </span>
          </div>
          <p className="mt-1 text-[12px] opacity-90">
            {unsupportedPlaceholderBanner.kind === "prompt_seed" ? (
              <>
                本条短指令为「
                <span className="font-medium">{unsupportedPlaceholderBanner.rawSnippet}</span>
                」，用于命中卡内对应世界书并由模型现场生成开场白。
              </>
            ) : (
              <>
                原始开场标记为{" "}
                <code className="rounded bg-[#F3DFD4] px-1 py-0.5 font-mono text-[11px]">
                  {unsupportedPlaceholderBanner.rawSnippet || "(空)"}
                </code>
                ，该类卡片依赖 SillyTavern 宿主扩展（<code>tavern_helper.scripts</code>）直接改写网页 DOM，未提供常规正则前端或纯文本正文。
                {unsupportedPlaceholderBanner.hasAlternativeOpenings
                  ? " 该角色卡另附有可游玩的正文开场白，建议立即切换："
                  : " 你仍可直接在下方输入框发送开场行动开始剧情，或切换到其他角色卡。"}
              </>
            )}
          </p>
          <div className="mt-2.5 flex flex-wrap items-center gap-2">
            {unsupportedPlaceholderBanner.kind === "prompt_seed" &&
              unsupportedPlaceholderBanner.onGeneratePromptSeed && (
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("brass");
                    unsupportedPlaceholderBanner.onGeneratePromptSeed?.();
                  }}
                  className="rounded-md bg-[#9E3B49] px-3 py-1 text-[11.5px] font-medium text-[#FDF8EE] hover:bg-[#842D39] cursor-pointer"
                >
                  ✦ 按此指令生成开场剧情
                </button>
              )}
            {unsupportedPlaceholderBanner.hasAlternativeOpenings &&
              unsupportedPlaceholderBanner.onOpenOpeningPicker && (
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    unsupportedPlaceholderBanner.onOpenOpeningPicker?.();
                  }}
                  className={`rounded-md px-3 py-1 text-[11.5px] font-medium cursor-pointer ${
                    unsupportedPlaceholderBanner.kind === "prompt_seed"
                      ? "border border-[#C2A06A]/75 bg-[#FFFBF2] text-[#634423] hover:border-[#9E3B49] hover:text-[#8A2634]"
                      : "bg-[#9E3B49] text-[#FDF8EE] hover:bg-[#842D39]"
                  }`}
                >
                  {unsupportedPlaceholderBanner.kind === "prompt_seed"
                    ? "切换其他开场白"
                    : "预览并切换至正文开场白"}
                </button>
              )}
          </div>
        </div>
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
                    return (
                      <p
                        key={`tavern-prose-${turnId}-${bIdx}-${gIdx}-p-${pIdx}`}
                        data-reader-para={globalParaIdx}
                        className={`group/para theater-manuscript-para theater-reader-para whitespace-pre-wrap select-text ${
                          isModernSurface ? "tavern-modern-prose" : "text-[#2A1F19]"
                        } ${isActiveReaderPara ? "theater-reader-para-active" : ""}`}
                      >
                        {onStartReadFromParagraph && (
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
                        <TheaterStaticRichText
                          text={para}
                          typography={effectiveTavernTypography}
                          worldbookTerms={activeWorldbookGlossTerms}
                          calmGlossMode={true}
                        />
                      </p>
                    );
                  })}
                </div>
              );
            })}
          </React.Fragment>
        );
      })}

      {/* Centered Wide Inspection Modal for Any Inline Light-Frontend Widget */}
      {expandedInlineWidget && (
        <div
          onClick={() => setExpandedInlineWidget(null)}
          className="fixed inset-0 z-[90] flex items-center justify-center bg-[#231912]/48 p-5 backdrop-blur-[2px]"
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="theater-subpanel flex max-h-[88vh] w-full max-w-[960px] flex-col overflow-hidden rounded-2xl border border-[#C5A265]/75 bg-[#FAF4E8] shadow-[0_22px_54px_rgba(32,20,10,0.34)]"
          >
            <div className="flex items-center justify-between border-b border-[#DFC9A1] bg-[#F4EBD7] px-4 py-2.5 text-[12.5px] text-[#3B2C1D]">
              <div className="flex items-center gap-2 font-semibold">
                <span className="text-[#B08A4E]">✦</span>
                <span>{expandedInlineWidget.name}</span>
              </div>
              <div className="flex items-center gap-2">
                {!expandedInlineWidget.isStaticLightHtml && (
                  <button
                    type="button"
                    onClick={() => handleReloadWidget(expandedInlineWidget.id)}
                    className="rounded border border-[#C5A265]/60 bg-[#FAF5EA] px-2 py-0.5 text-[11px] text-[#5C4426] hover:bg-[#EFE2C6] cursor-pointer"
                  >
                    ↻ 重载
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => setExpandedInlineWidget(null)}
                  className="rounded border border-[#C5A265]/60 bg-[#FAF5EA] px-2.5 py-0.5 text-[11px] text-[#5C4426] hover:bg-[#EFE2C6] cursor-pointer"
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
                />
              ) : (
                <TheaterHtmlWidget
                  sessionId={sessionId}
                  widget={expandedInlineWidget}
                  seed={widgetSeedContext}
                  minHeight={360}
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
                  onTriggerContinue={onTriggerContinue}
                />
              )}
            </div>
          </div>
        </div>
      )}

      {/* Collapsible Status Strip (aligned with reading column when collapsed; full width when expanded for wide card panels) */}
      {hasFooterContent && (
        <div
          onClick={(e) => e.stopPropagation()}
          className={`mt-4 rounded-[10px] border overflow-hidden font-sans tracking-normal ${
            statusExpanded ? "" : "tavern-prose-column"
          } ${
            isModernSurface
              ? isDarkStage
                ? "border-[var(--card-border,rgba(148,163,184,0.24))] bg-[#1F2229]/90"
                : "border-[var(--card-border,rgba(148,163,184,0.28))] bg-white/95 shadow-[0_1px_4px_rgba(15,23,42,0.05)]"
              : "border-[#C5A265]/48 bg-[#FBF6EB]/92 shadow-[0_2px_10px_rgba(72,54,34,0.06)]"
          }`}
        >
          <div
            className={`flex items-center justify-between gap-2 px-3 py-1.5 text-[11px] ${
              isModernSurface
                ? isDarkStage
                  ? "bg-[var(--card-tint,rgba(255,255,255,0.04))] text-[#D1D5DB]"
                  : "bg-[var(--card-tint,rgba(107,114,128,0.05))] text-[#374151]"
                : "bg-[#F4EBD7]/80 text-[#5C4426]"
            }`}
          >
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                onToggleStatusExpanded();
              }}
              className={`flex min-w-0 flex-1 items-center gap-2 text-left cursor-pointer ${
                isModernSurface ? "hover:text-[var(--card-accent-ink,#111827)]" : "hover:text-[#7A2A34]"
              }`}
            >
              <span
                className="shrink-0"
                style={{ color: isModernSurface ? "var(--card-accent, #6B7280)" : "#8E6F42" }}
              >
                ✦
              </span>
              <span className="truncate font-medium">
                本幕状态档案
                {frontispieceStatusBlocks.length > 0
                  ? ` · ${frontispieceStatusBlocks.length} 节 ${totalFrontispieceStatusFields} 项`
                  : ` · ${statusWidgets[0]?.name ?? "卡内面板"}`}
              </span>
              <span className={`shrink-0 text-[10px] ${isModernSurface ? "opacity-65" : "text-[#8A7557]"}`}>
                {statusExpanded ? "收起 ▴" : "展开 ▾"}
              </span>
            </button>
            <div className="flex shrink-0 items-center gap-2 text-[10.5px]">
              {statusExpanded &&
                statusWidgets.length > 0 &&
                frontispieceStatusBlocks.length > 0 && (
                  <>
                    <button
                      type="button"
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        onChangeDossierView("grimoire");
                      }}
                      className={`cursor-pointer ${
                        dossierView === "grimoire"
                          ? isModernSurface
                            ? "font-semibold text-[var(--card-accent-ink,#111827)] underline"
                            : "font-semibold text-[#7A2A34] underline"
                          : isModernSurface
                            ? "opacity-70 hover:opacity-100"
                            : "text-[#867154] hover:text-[#3B2E24]"
                      }`}
                    >
                      羊皮纸档案
                    </button>
                    <span className="opacity-45">·</span>
                    <button
                      type="button"
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        onChangeDossierView("card_html");
                      }}
                      className={`cursor-pointer ${
                        dossierView === "card_html"
                          ? isModernSurface
                            ? "font-semibold text-[var(--card-accent-ink,#111827)] underline"
                            : "font-semibold text-[#38487E] underline"
                          : isModernSurface
                            ? "opacity-70 hover:opacity-100"
                            : "text-[#867154] hover:text-[#3B2E24]"
                      }`}
                    >
                      卡内原版面板
                    </button>
                    <span className="opacity-35">|</span>
                  </>
                )}
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("brass");
                  onOpenWideStatusModal();
                }}
                className={`font-medium hover:underline cursor-pointer ${
                  isModernSurface ? "text-[var(--card-accent-ink,#374151)]" : "text-[#38487E]"
                }`}
                title="在居中宽幅弹窗中查看完整状态档案"
              >
                宽幅视窗 ⤢
              </button>
            </div>
          </div>

          {statusExpanded && (
            <div
              className={`border-t p-3 ${
                isModernSurface
                  ? "border-[var(--card-border,rgba(148,163,184,0.24))]"
                  : "border-[#E4D3B3]/80"
              }`}
            >
              {canMountFooterStatusIframe ? (
                <div className="space-y-2.5">
                  {statusWidgets.slice(0, 1).map((w) => (
                    <TheaterHtmlWidget
                      sessionId={sessionId}
                      key={`tavern-footer-widget-${w.id}-${turnId}`}
                      widget={w}
                      seed={widgetSeedContext}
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
                      onTriggerContinue={onTriggerContinue}
                    />
                  ))}
                </div>
              ) : frontispieceStatusBlocks.length > 0 ? (
                <div className="space-y-2.5">
                  {frontispieceStatusBlocks.map((block, bIdx) => (
                    <TheaterStatusCard
                      key={`tavern-footer-status-${turnId}-${bIdx}`}
                      block={block}
                    />
                  ))}
                </div>
              ) : wideWidgetModalOpen ? (
                <div className="text-[11.5px] text-[#7D6A50]">
                  卡内状态面板已在宽幅视窗中打开。
                </div>
              ) : null}
            </div>
          )}
        </div>
      )}
    </>
  );
};
