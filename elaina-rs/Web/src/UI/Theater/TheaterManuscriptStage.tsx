import React, { useLayoutEffect, useMemo } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import type {
  TheaterCharacterCard,
  TheaterDrawingConfig,
  TheaterGenerateCgOptions,
  TheaterPreset,
  TheaterRegexScript,
  TheaterRenderMode,
  TheaterSession,
  TheaterStageBeat,
  TheaterStoryNode,
  TheaterTavernHelperScript,
  TheaterTurn,
  TheaterWorldbook,
} from "../../Service/theaterApi";
import type { SandboxSessionHydrationCapability } from "../../Sandbox/types";
import type { CardAccentPalette, TheaterStageSurfaceTheme } from "../../Sandbox/themeTokens";
import { GrimoireButton } from "../Grimoire/GrimoireControls";
import { theaterFoley } from "./theaterFoley";
import {
  saveTheaterTypographyConfig,
  type TheaterTypographyConfig,
} from "./theaterTypography";
import { theaterReaderStore } from "./stores/theaterReaderStore";
import {
  extractTheaterNativeSparks,
  extractTheaterThinkingBlocks,
  type TheaterStatusBlock,
  type TheaterStatusExtractMode,
  type TheaterWorldbookGlossTerm,
} from "./theaterRichText";
import { buildCanonicalTheaterTurn } from "./renderers/theaterTurnPipeline";
import { useTheaterStreamSnapshot } from "./hooks/theaterStreamStore";
import type { TheaterHtmlWidgetSeedContext } from "./TheaterHtmlWidget";
import {
  TheaterSessionScriptHost,
  type TheaterFragmentHydrator,
  type TheaterScriptShortcutItem,
} from "./TheaterSessionScriptHost";
import {
  TheaterCanvasStreamHistory,
  type TheaterStreamHistoryPage,
} from "./renderers/TheaterCanvasStreamView";
import {
  GrimoirePageRenderer,
  type GrimoireParsedBeat,
} from "./renderers/GrimoirePageRenderer";
import { TavernCompatRenderer } from "./renderers/TavernCompatRenderer";
import type { TavernCompatPreparedPage } from "./renderers/tavernCompatPipeline";
import type { TheaterUniversalStatusBarHostProps } from "./renderers/TheaterUniversalStatusBar";
import type { ClassifiedOpeningGreeting } from "./openingGreetings";
import { toRomanNumeral } from "./theaterReadingHelpers";

export interface TheaterManuscriptStageProps {
  effectiveRenderPipeline: "grimoire" | "tavern_compat";
  isModernTavernSurface: boolean;
  isDarkResolvedSurface: boolean;
  activeStageTheme: TheaterStageSurfaceTheme;
  cardAccentPalette: CardAccentPalette;
  typography: TheaterTypographyConfig;
  activeSession: TheaterSession | null;
  activeCard: TheaterCharacterCard | null;
  activePersonaName: string;
  displayedStageTurn: TheaterTurn | null;
  currentStoryNode: TheaterStoryNode | null;
  editingNodeId: string | null;
  editUserDraft: string;
  setEditUserDraft: React.Dispatch<React.SetStateAction<string>>;
  editProseDraft: string;
  setEditProseDraft: React.Dispatch<React.SetStateAction<string>>;
  savingEdit: boolean;
  onCancelEdit: () => void;
  onSaveEditCurrentPage: () => void;
  sessionHelperScripts: TheaterTavernHelperScript[];
  scriptViewportExpanded?: boolean;
  onSetScriptViewportExpanded?: (expanded: boolean) => void;
  onScriptShortcutsChange?: (info: {
    buttons: TheaterScriptShortcutItem[];
    hasHostWidget: boolean;
  }) => void;
  sessionInjectedStyles?: string[];
  sessionHydrationCapability?: SandboxSessionHydrationCapability;
  sessionHydrationRevision?: number;
  onSessionInjectedStylesChange?: (styles: string[]) => void;
  onSessionHydrationCapabilityChange?: (cap: SandboxSessionHydrationCapability) => void;
  onSessionFragmentHydratorReady?: (hydrator: TheaterFragmentHydrator | null) => void;
  onHydrateLightHtmlFragments?: TheaterFragmentHydrator | null;
  widgetSeedContext: TheaterHtmlWidgetSeedContext;
  tavernStreamMode: boolean;
  isViewingHistory: boolean;
  activePageIndex: number;
  displayedPageNumber: number;
  streamHistoryPages: TheaterStreamHistoryPage[];
  tavernDisplayRegexScripts: TheaterRegexScript[];
  mergedDisplayRegexScripts: TheaterRegexScript[];
  statusExtractMode: TheaterStatusExtractMode;
  activeWorldbookGlossTerms: TheaterWorldbookGlossTerm[];
  searchQuery?: string;
  displayedUserPrompt: string | null;
  effectiveThinkingText: string;
  sending: boolean;
  isWaitingFirstStreamBeat: boolean;
  hasPresetManagedThinkingUi: boolean;
  thinkingExpanded: boolean | null;
  setThinkingExpanded: React.Dispatch<React.SetStateAction<boolean | null>>;
  stopping: boolean;
  spresetPhase: "idle" | "preparing" | "streaming_tool" | "finalizing";
  onStopGeneration: () => void;
  onStreamAutoScroll?: () => void;
  parsedRevealedBeats: GrimoireParsedBeat[];
  clampedBeatIndex: number;
  currentBeat: TheaterStageBeat | null;
  currentBeatsLength: number;
  activeTurnRawSource: string;
  activeTurnDisplayText: string;
  isLiveStreamingTurn: boolean;
  revealNonce: number;
  onBeatRevealDone: (done: boolean) => void;
  onStartEditCurrentPage: () => void;
  activeNodeStatData: Record<string, unknown> | null;
  frontispieceStatusBlocks: TheaterStatusBlock[];
  totalFrontispieceStatusFields: number;
  showWideFooterStatusBar: boolean;
  leftStatusExpanded: boolean;
  onToggleStatusExpanded: () => void;
  leftDossierView: "grimoire" | "card_html";
  onChangeDossierView: (view: "grimoire" | "card_html") => void;
  wideWidgetModalOpen: boolean;
  onOpenWideStatusModal: () => void;
  activeFloorDepth: number;
  preparedActiveTavernPage: TavernCompatPreparedPage | null;
  canonicalNativeSparks?: string[];
  dockedStatusIframeActive: boolean;
  currentClassifiedOpening: ClassifiedOpeningGreeting | null;
  classifiedActiveOpeningsCount: number;
  onOpenOpeningPicker: (card: TheaterCharacterCard) => void;
  onSetCardRenderMode: (mode: TheaterRenderMode) => void;
  onUpdateStatData: (nextStat: Record<string, unknown>, merge: boolean) => void;
  onSetMessage: (mid: number, msg: string, sid?: number) => void;
  onCreateMessages: (messages: Array<{ role: "user" | "assistant"; message: string }>) => void;
  onSendText: (text: string) => void;
  onSetInput: (txt: string) => void;
  onNotice: (msg: string) => void;
  onSessionUpdated: (nextSession: TheaterSession) => void;
  onWorldbooksUpdated: (nextWorldbooks: TheaterWorldbook[]) => void;
  onGlobalVarsUpdated: (nextGlobalVars: Record<string, string>) => void;
  onPresetUpdated: (nextPreset: TheaterPreset) => void;
  onCardUpdated: (nextCard: TheaterCharacterCard) => void;
  onGlobalRegexUpdated: (nextGlobalRegexes: TheaterRegexScript[]) => void;
  onTriggerContinue: (overrideSession?: TheaterSession) => void;
  onStreamJumpToPage: (idx: number) => void;
  cgGenerating: boolean;
  inlineCgBusyId?: string | null;
  drawingDraft: TheaterDrawingConfig;
  onOpenCgOverlay: (path: string) => void;
  onOpenCgStudio: () => void;
  onGenerateCg: (opts?: TheaterGenerateCgOptions) => void;
  onRenderInlineIllustration?: (illustrationId: string, force?: boolean) => void;
  onDeleteInlineIllustration?: (illustrationId: string) => void;
  activeReaderParagraphIndex?: number | null;
  readerPlaying?: boolean;
  onStartReadFromParagraph?: (paragraphIndex: number) => void;
  universalStatusBar?: TheaterUniversalStatusBarHostProps | null;
  showUniversalStatusBar?: boolean;
}

function renderSearchHighlightedText(
  text: string,
  query?: string,
  isDarkSurface?: boolean,
): React.ReactNode {
  const q = query?.trim();
  if (!q) return text;
  const lowerText = text.toLowerCase();
  const lowerQuery = q.toLowerCase();
  if (!lowerText.includes(lowerQuery)) return text;

  const nodes: React.ReactNode[] = [];
  let cursor = 0;
  let matchIdx = 0;
  while (cursor < text.length) {
    const pos = lowerText.indexOf(lowerQuery, cursor);
    if (pos < 0) {
      nodes.push(text.slice(cursor));
      break;
    }
    if (pos > cursor) {
      nodes.push(text.slice(cursor, pos));
    }
    nodes.push(
      <mark
        key={`sq-${matchIdx}`}
        className={`rounded-[3px] px-[1px] text-inherit ${
          isDarkSurface ? "bg-amber-400/35" : "bg-[#E8C56B]/60"
        }`}
      >
        {text.slice(pos, pos + q.length)}
      </mark>,
    );
    cursor = pos + q.length;
    matchIdx += 1;
  }
  return nodes;
}

interface TheaterRendererErrorBoundaryProps {
  resetKey: string;
  isDarkSurface: boolean;
  onFallbackToGrimoire?: () => void;
  children: React.ReactNode;
}

interface TheaterRendererErrorBoundaryState {
  errorMessage: string | null;
}

class TheaterRendererErrorBoundary extends React.Component<
  TheaterRendererErrorBoundaryProps,
  TheaterRendererErrorBoundaryState
> {
  state: TheaterRendererErrorBoundaryState = { errorMessage: null };

  static getDerivedStateFromError(error: unknown): TheaterRendererErrorBoundaryState {
    return {
      errorMessage: error instanceof Error ? error.message : String(error || "渲染发生异常"),
    };
  }

  componentDidUpdate(prevProps: TheaterRendererErrorBoundaryProps): void {
    if (this.state.errorMessage && prevProps.resetKey !== this.props.resetKey) {
      this.setState({ errorMessage: null });
    }
  }

  render(): React.ReactNode {
    if (!this.state.errorMessage) {
      return this.props.children;
    }
    const dark = this.props.isDarkSurface;
    return (
      <div
        onClick={(e) => e.stopPropagation()}
        className={`my-2 rounded-[10px] border px-4 py-3 text-[12.5px] leading-relaxed ${
          dark
            ? "border-rose-400/35 bg-[#241B1E]/95 text-[#F3D8DC]"
            : "border-[#C67B5C]/55 bg-[#FBF1EA]/95 text-[#5C2B1C]"
        }`}
      >
        <div className="flex items-center gap-2 font-semibold">
          <span>▲</span>
          <span>当前书页渲染出现异常，已自动隔离故障</span>
        </div>
        <p className="mt-1 font-mono text-[11px] opacity-80 break-all">
          {this.state.errorMessage}
        </p>
        <div className="mt-2.5 flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => this.setState({ errorMessage: null })}
            className={`rounded-md border px-2.5 py-1 text-[11.5px] font-medium cursor-pointer ${
              dark
                ? "border-white/20 bg-white/10 text-[#F3F4F6] hover:bg-white/15"
                : "border-[#C5A265]/65 bg-[#FFFBF2] text-[#5C4426] hover:bg-[#F5EBD6]"
            }`}
          >
            ↻ 重试渲染
          </button>
          {this.props.onFallbackToGrimoire && (
            <button
              type="button"
              onClick={() => {
                this.setState({ errorMessage: null });
                this.props.onFallbackToGrimoire?.();
              }}
              className="rounded-md bg-[#38487E] px-2.5 py-1 text-[11.5px] font-medium text-[#FDF8EE] hover:bg-[#2C3A68] cursor-pointer"
            >
              切回「书卷视图」
            </button>
          )}
        </div>
      </div>
    );
  }
}

/**
 * Leaf subscriber for live 31 FPS streaming CoT + prose updates so `TheaterWindow`
 * never re-renders on individual `prose_delta` frames.
 */
const TheaterLiveStreamSection: React.FC<{
  stageProps: TheaterManuscriptStageProps;
}> = ({ stageProps: p }) => {
  const stream = useTheaterStreamSnapshot();
  const liveThinking = !p.isViewingHistory && stream.active ? stream.thinkingText.trim() : "";
  const effectiveThinking = liveThinking || p.effectiveThinkingText;
  const liveText =
    stream.active && stream.displayText
      ? stream.displayText
      : p.activeTurnDisplayText;
  const liveHasBeats =
    p.isLiveStreamingTurn || (stream.active && !p.isViewingHistory && stream.displayText.length > 0);
  const waitingFirstBeat = p.isWaitingFirstStreamBeat && !liveHasBeats;

  useLayoutEffect(() => {
    if (stream.active && !p.isViewingHistory) {
      p.onStreamAutoScroll?.();
    }
  }, [stream.revision, stream.active, p.isViewingHistory, p.onStreamAutoScroll]);

  // In `tavern_compat` streaming, avoid calling `buildCanonicalTheaterTurn` on every frame (its
  // prose/widget output was discarded because `<TavernCompatRenderer>` renders the streaming preview
  // itself); split inline `<think>` once here and pass the stripped prose directly.
  const liveTavernStreamSplit = useMemo(() => {
    if (!liveHasBeats || p.effectiveRenderPipeline !== "tavern_compat") return null;
    return extractTheaterThinkingBlocks(liveText, { isStreaming: true });
  }, [liveHasBeats, p.effectiveRenderPipeline, liveText]);

  const liveCanonicalStream = useMemo(() => {
    if (!liveHasBeats || p.effectiveRenderPipeline === "tavern_compat") return null;
    const beats: TheaterStageBeat[] =
      stream.active && stream.beats.length > 0
        ? stream.beats
        : [
            {
              schemaId: "elaina.stage_beat.v1",
              sequence: 1,
              surface: "theater",
              speakerId: stream.speakerId || "旁白",
              displayText: liveText,
              speechText: "",
              speechLanguage: "zh",
              emotion: "gentle",
              motion: "none",
              pauseAfterMs: 0,
              camera: "focus_speaker",
              finalBeat: false,
            },
          ];
    const canonical = buildCanonicalTheaterTurn({
      pipeline: p.effectiveRenderPipeline,
      rawSource: beats.length === 1 ? beats[0].displayText : liveText,
      beats,
      externalThinkingText: effectiveThinking || null,
      scripts: p.mergedDisplayRegexScripts,
      statData: p.activeNodeStatData,
      statusExtractMode: p.statusExtractMode,
      floorDepth: p.activeFloorDepth,
      isStreaming: true,
      macroNames: { userName: p.activePersonaName, charName: p.activeCard?.name },
    });
    return { beats, canonical };
  }, [
    liveHasBeats,
    p.effectiveRenderPipeline,
    stream.active,
    stream.beats,
    stream.speakerId,
    liveText,
    effectiveThinking,
    p.mergedDisplayRegexScripts,
    p.activeNodeStatData,
    p.statusExtractMode,
    p.activeFloorDepth,
    p.activePersonaName,
    p.activeCard?.name,
  ]);

  const liveGrimoireBeats = useMemo<GrimoireParsedBeat[]>(() => {
    if (p.effectiveRenderPipeline === "tavern_compat" || !liveCanonicalStream) return [];
    const grimoireBeats = liveCanonicalStream.canonical.grimoireBeats ?? [];
    return liveCanonicalStream.beats.map((beat, idx) => ({
      beat,
      extracted: grimoireBeats[idx]?.extracted ?? {
        prose: beat.displayText,
        statusBlocks: [],
      },
    }));
  }, [p.effectiveRenderPipeline, liveCanonicalStream]);

  const resolvedLiveThinking = useMemo(() => {
    if (p.effectiveRenderPipeline !== "tavern_compat") {
      return liveCanonicalStream?.canonical.thinkingText || effectiveThinking;
    }
    const ext = effectiveThinking.trim();
    const inline = liveTavernStreamSplit?.thinkingText?.trim() ?? "";
    if (!ext) return inline;
    if (!inline) return ext;
    if (ext === inline || ext.includes(inline)) return ext;
    if (inline.includes(ext)) return inline;
    return `${ext}\n\n${inline}`;
  }, [
    p.effectiveRenderPipeline,
    liveCanonicalStream?.canonical.thinkingText,
    liveTavernStreamSplit?.thinkingText,
    effectiveThinking,
  ]);

  const turnId = stream.turnId ?? p.displayedStageTurn?.id ?? "streaming_turn";

  return (
    <>
      {p.typography.showThinkingPanel &&
        resolvedLiveThinking &&
        (waitingFirstBeat ||
          p.effectiveRenderPipeline !== "tavern_compat" ||
          !p.hasPresetManagedThinkingUi) &&
        (() => {
          const isThinkingOpen = p.thinkingExpanded ?? waitingFirstBeat;
          return (
            <div
              onClick={(e) => e.stopPropagation()}
              className={`${
                p.effectiveRenderPipeline === "tavern_compat" ? "tavern-prose-column " : ""
              }mb-2.5 overflow-hidden transition-colors duration-200 ${
                p.isModernTavernSurface
                  ? `rounded-[10px] border text-[12px] ${
                      p.isDarkResolvedSurface ? "text-[#D1D5DB]" : "text-[#374151]"
                    }`
                  : "rounded-[9px] border border-[#D4C09B]/80 bg-[#F6EFE0]/88 text-[12px] text-[#5D4C3B] shadow-[inset_0_1px_0_rgba(255,253,246,0.7)]"
              }`}
              style={
                p.isModernTavernSurface
                  ? {
                      borderColor: "var(--card-border, rgba(148, 163, 184, 0.28))",
                      backgroundColor: "var(--card-tint, rgba(107, 114, 128, 0.05))",
                    }
                  : undefined
              }
            >
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  p.setThinkingExpanded(!isThinkingOpen);
                }}
                className={`flex min-h-[30px] w-full items-center justify-between gap-2 px-3 py-1 text-left transition-colors cursor-pointer ${
                  p.isModernTavernSurface
                    ? p.isDarkResolvedSurface
                      ? "hover:bg-white/10"
                      : "hover:bg-black/5"
                    : "hover:bg-[#EFE4CE]/65"
                }`}
              >
                <span
                  className={`inline-flex min-w-0 items-center gap-1.5 text-[11.5px] font-medium ${
                    p.isModernTavernSurface ? "" : "text-[#7A5E36]"
                  }`}
                  style={
                    p.isModernTavernSurface
                      ? { color: "var(--card-accent-ink, #374151)" }
                      : undefined
                  }
                >
                  <span
                    className={`shrink-0 text-[10.5px] ${waitingFirstBeat ? "animate-pulse" : ""} ${
                      !p.isModernTavernSurface && waitingFirstBeat ? "text-[#9E3B49]" : ""
                    }`}
                  >
                    ✦
                  </span>
                  <span className="truncate">
                    {waitingFirstBeat
                      ? `正在构思剧情……（已推演 ${resolvedLiveThinking.length} 字）`
                      : `思绪折页 · ${resolvedLiveThinking.length} 字`}
                  </span>
                </span>
                <span className="shrink-0 text-[10.5px] opacity-85">
                  {isThinkingOpen ? "收起 ▴" : "展开 ▾"}
                </span>
              </button>
              <div
                aria-hidden={!isThinkingOpen}
                className={`grid transition-[grid-template-rows,opacity,visibility] duration-200 ease-out ${
                  isThinkingOpen
                    ? "grid-rows-[1fr] opacity-100 visible"
                    : "grid-rows-[0fr] opacity-0 invisible pointer-events-none"
                }`}
              >
                <div className="overflow-hidden">
                  <div
                    className={`max-h-[200px] overflow-y-auto border-t px-3 py-2 font-serif text-[12px] leading-[1.7] whitespace-pre-wrap ${
                      isThinkingOpen ? "select-text" : "select-none"
                    } ${
                      p.isModernTavernSurface
                        ? p.isDarkResolvedSurface
                          ? "text-[#D1D5DB]"
                          : "text-[#374151]"
                        : "border-[#DFCFAF]/75 text-[#6B5947]"
                    }`}
                    style={
                      p.isModernTavernSurface
                        ? { borderColor: "var(--card-border, rgba(148, 163, 184, 0.22))" }
                        : undefined
                    }
                  >
                    {resolvedLiveThinking}
                  </div>
                </div>
              </div>
            </div>
          );
        })()}

      {waitingFirstBeat ? (
        resolvedLiveThinking ? null : (
          <div
            className={`flex flex-wrap items-center gap-3 ${
              p.effectiveRenderPipeline === "tavern_compat" ? "tavern-prose-column" : ""
            }`}
          >
            <p
              className={`theater-manuscript-para newly-arrived ${
                p.isDarkResolvedSurface ? "text-[#C5CCD6]" : "text-[#7B6452]"
              }`}
            >
              {p.stopping
                ? "正在收笔中止……"
                : p.spresetPhase === "preparing"
                  ? "正在经由 SPreset 隔离沙盒改写请求……"
                  : p.spresetPhase === "finalizing"
                    ? "正在经由 SPreset 整理虚拟工具与正文……"
                    : p.spresetPhase === "streaming_tool"
                      ? "正在接收虚拟工具正文流……"
                      : (p.activeSession?.streamOutput ?? true)
                        ? "正在翻开这一页旅途……"
                        : "正在一次性生成整页手稿，请稍候……"}
            </p>
            <button
              type="button"
              disabled={p.stopping}
              onClick={p.onStopGeneration}
              className={`rounded-full border px-2.5 py-0.5 text-[11.5px] font-medium transition disabled:opacity-50 ${
                p.isDarkResolvedSurface
                  ? "border-rose-400/45 bg-rose-500/15 text-rose-200 hover:bg-rose-500/25"
                  : "border-[#9E3B49]/40 bg-[#9E3B49]/8 text-[#8B2B39] hover:bg-[#9E3B49]/16"
              }`}
              title="立即中止本次生成 (Esc)"
            >
              {p.stopping ? "收笔中…" : "■ 停笔中止"}
            </button>
          </div>
        )
      ) : p.effectiveRenderPipeline === "tavern_compat" ? (
        <TheaterRendererErrorBoundary
          resetKey={`live:tavern:${turnId}`}
          isDarkSurface={p.isDarkResolvedSurface}
          onFallbackToGrimoire={() => p.onSetCardRenderMode("grimoire")}
        >
          <TavernCompatRenderer
            sessionId={p.activeSession?.id ?? null}
            turnId={turnId}
            rawSource={liveText}
            streamingPreviewText={liveText}
            precomputedStreamingProse={liveTavernStreamSplit?.prose ?? null}
            isLiveStreamingTurn={true}
            revealNonce={p.revealNonce}
            onBeatRevealDone={p.onBeatRevealDone}
            onStartEditCurrentPage={p.onStartEditCurrentPage}
            mergedDisplayRegexScripts={p.tavernDisplayRegexScripts}
            activeNodeStatData={p.activeNodeStatData}
            widgetSeedContext={p.widgetSeedContext}
            typography={p.typography}
            activeWorldbookGlossTerms={p.activeWorldbookGlossTerms}
            frontispieceStatusBlocks={p.frontispieceStatusBlocks}
            totalFrontispieceStatusFields={p.totalFrontispieceStatusFields}
            showStatusDossierBar={false}
            statusExpanded={p.leftStatusExpanded}
            dossierView={p.leftDossierView}
            wideWidgetModalOpen={p.wideWidgetModalOpen}
            stageTheme={p.activeStageTheme}
            cardAccent={p.isModernTavernSurface ? p.cardAccentPalette : null}
            floorDepth={p.activeFloorDepth}
            precomputedPage={null}
            dockedStatusIframeActive={p.dockedStatusIframeActive}
            sessionInjectedStyles={p.sessionInjectedStyles}
            sessionHydrationCapability={p.sessionHydrationCapability}
            sessionHydrationRevision={p.sessionHydrationRevision}
            sessionHelperScripts={p.sessionHelperScripts}
            onHydrateLightHtmlFragments={p.onHydrateLightHtmlFragments}
            onToggleStatusExpanded={p.onToggleStatusExpanded}
            onChangeDossierView={p.onChangeDossierView}
            onOpenWideStatusModal={p.onOpenWideStatusModal}
            onSwitchToGrimoireMode={() => p.onSetCardRenderMode("grimoire")}
            onUpdateStatData={p.onUpdateStatData}
            onSetMessage={p.onSetMessage}
            onCreateMessages={p.onCreateMessages}
            onSendText={p.onSendText}
            onSetInput={p.onSetInput}
            onNotice={p.onNotice}
            onSessionUpdated={p.onSessionUpdated}
            onWorldbooksUpdated={p.onWorldbooksUpdated}
            onGlobalVarsUpdated={p.onGlobalVarsUpdated}
            onPresetUpdated={p.onPresetUpdated}
            onCardUpdated={p.onCardUpdated}
            onGlobalRegexUpdated={p.onGlobalRegexUpdated}
            onTriggerContinue={p.onTriggerContinue}
            universalStatusBar={p.universalStatusBar}
            showUniversalStatusBar={false}
          />
        </TheaterRendererErrorBoundary>
      ) : (
        <TheaterRendererErrorBoundary
          resetKey={`live:grimoire:${turnId}`}
          isDarkSurface={p.isDarkResolvedSurface}
        >
          <GrimoirePageRenderer
            turnId={turnId}
            parsedRevealedBeats={liveGrimoireBeats}
            isViewingHistory={false}
            clampedBeatIndex={Math.max(0, liveGrimoireBeats.length - 1)}
            isLiveStreamingTurn={true}
            revealNonce={p.revealNonce}
            onBeatRevealDone={p.onBeatRevealDone}
            onStartEditCurrentPage={p.onStartEditCurrentPage}
            typography={p.typography}
            activeWorldbookGlossTerms={p.activeWorldbookGlossTerms}
            frontispieceStatusBlocks={p.frontispieceStatusBlocks}
            totalFrontispieceStatusFields={p.totalFrontispieceStatusFields}
            showStatusDossierBar={false}
            statusExpanded={p.leftStatusExpanded}
            onToggleStatusExpanded={p.onToggleStatusExpanded}
            onOpenWideStatusModal={p.onOpenWideStatusModal}
            stageTheme={p.activeStageTheme}
            universalStatusBar={p.universalStatusBar}
            showUniversalStatusBar={false}
          />
        </TheaterRendererErrorBoundary>
      )}
    </>
  );
};

/**
 * Main manuscript reading surface inside the right folio page:
 * switches cleanly between in-place edit mode, `TavernCompatRenderer` (with session scripts
 * & Canvas Stream), and `GrimoirePageRenderer`, plus CoT foldout and inline Event CG plates.
 */
export const TheaterManuscriptStage = React.memo(function TheaterManuscriptStage(
  p: TheaterManuscriptStageProps,
) {
  const grimoireFallbackNativeOptions = useMemo(() => {
    if (p.effectiveRenderPipeline !== "grimoire") return [];
    if (p.canonicalNativeSparks) return p.canonicalNativeSparks;
    if (!p.activeTurnRawSource) return [];
    return extractTheaterNativeSparks(p.activeTurnRawSource);
  }, [p.effectiveRenderPipeline, p.canonicalNativeSparks, p.activeTurnRawSource]);

  const isPureInteractiveWidgetPage =
    p.effectiveRenderPipeline === "tavern_compat" &&
    !p.tavernStreamMode &&
    Boolean(p.preparedActiveTavernPage) &&
    p.preparedActiveTavernPage!.prose.trim().length === 0 &&
    p.preparedActiveTavernPage!.inlineWidgets.length > 0;

  return (
    <>
      <div
        className={`min-w-0 break-words font-serif tracking-[0.02em] ${
          p.editingNodeId && p.currentStoryNode?.id === p.editingNodeId
            ? "flex-1 min-h-0 flex flex-col"
            : isPureInteractiveWidgetPage
              ? "grow shrink-0 flex flex-col"
              : ""
        }`}
        style={{
          fontSize: `${p.typography.baseFontSize}px`,
          lineHeight: p.typography.lineHeight,
          "--theater-line-height": String(p.typography.lineHeight),
          color: p.isModernTavernSurface
            ? p.isDarkResolvedSurface
              ? "#E5E7EB"
              : "#1F2328"
            : p.typography.roles.narration.color,
        } as React.CSSProperties}
      >
        {p.editingNodeId && p.currentStoryNode?.id === p.editingNodeId ? (
          <div
            onClick={(e) => e.stopPropagation()}
            className="flex-1 min-h-0 flex flex-col gap-2.5 pb-1 select-text"
          >
            {p.currentStoryNode.userInput !== undefined && (
              <textarea
                rows={Math.min(
                  5,
                  Math.max(
                    2,
                    p.editUserDraft.split("\n").length,
                    Math.ceil((p.editUserDraft.length || 1) / 46),
                  ),
                )}
                value={p.editUserDraft}
                onChange={(e) => p.setEditUserDraft(e.target.value)}
                onKeyDown={(e) => {
                  if (e.nativeEvent.isComposing) return;
                  if (e.key === "Enter" && (!e.shiftKey || e.ctrlKey || e.metaKey)) {
                    e.preventDefault();
                    if (!p.savingEdit) p.onSaveEditCurrentPage();
                  } else if (e.key === "Escape") {
                    e.preventDefault();
                    e.stopPropagation();
                    p.onCancelEdit();
                  }
                }}
                placeholder="本页触发台词（可留空，Shift+Enter 换行）"
                className="grimoire-ledger-area shrink-0 w-full min-h-[54px] max-h-[168px] overflow-y-auto px-3 py-2 font-serif !text-[13.5px] !leading-[1.65] !text-[#5C4B3E] resize-y"
              />
            )}
            <textarea
              value={p.editProseDraft}
              onChange={(e) => p.setEditProseDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.nativeEvent.isComposing) return;
                if (e.key === "Enter" && (!e.shiftKey || e.ctrlKey || e.metaKey)) {
                  e.preventDefault();
                  if (!p.savingEdit) p.onSaveEditCurrentPage();
                } else if (e.key === "Escape") {
                  e.preventDefault();
                  e.stopPropagation();
                  p.onCancelEdit();
                }
              }}
              className="grimoire-ledger-area flex-1 min-h-[380px] w-full p-3.5 font-serif !text-[15px] !leading-[1.85] text-[#2F231D] resize-y"
            />
            <div className="flex shrink-0 items-center justify-between gap-2.5 pt-0.5 text-[12px]">
              <span className="text-[11px] opacity-65">
                Enter 保存 · Shift+Enter 换行 · Esc 放弃
              </span>
              <div className="flex items-center gap-2.5">
                <GrimoireButton
                  variant="parchment"
                  size="sm"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    p.onCancelEdit();
                  }}
                >
                  放弃
                </GrimoireButton>
                <GrimoireButton
                  variant="seal"
                  size="sm"
                  disabled={p.savingEdit}
                  onClick={p.onSaveEditCurrentPage}
                >
                  {p.savingEdit ? "落笔中…" : "落笔保存"}
                </GrimoireButton>
              </div>
            </div>
          </div>
        ) : (
          <>
            {/* Isolated Session-Level Script Host (`extensions.tavern_helper` + dynamic `replaceScriptButtons`):
                mounted in BOTH Grimoire & TavernCompat so preset-level `CHAT_COMPLETION_PROMPT_READY`
                scripts (e.g. `Prime-1.18`/`v1.0.0` `消息后处理`) execute regardless of view mode. */}
            {p.sessionHelperScripts.length > 0 && (
              <TheaterSessionScriptHost
                sessionId={p.activeSession?.id ?? null}
                scripts={p.sessionHelperScripts}
                seed={p.widgetSeedContext}
                hideInlineBar={Boolean(p.onScriptShortcutsChange)}
                panelExpanded={p.scriptViewportExpanded}
                onSetPanelExpanded={p.onSetScriptViewportExpanded}
                onScriptShortcutsChange={p.onScriptShortcutsChange}
                onInjectedStylesChange={p.onSessionInjectedStylesChange}
                onHydrationCapabilityChange={p.onSessionHydrationCapabilityChange}
                onFragmentHydratorReady={p.onSessionFragmentHydratorReady}
                onUpdateStatData={p.onUpdateStatData}
                onSetMessage={p.onSetMessage}
                onCreateMessages={p.onCreateMessages}
                onSendText={p.onSendText}
                onSetInput={p.onSetInput}
                onNotice={p.onNotice}
                onSessionUpdated={p.onSessionUpdated}
                onWorldbooksUpdated={p.onWorldbooksUpdated}
                onGlobalVarsUpdated={p.onGlobalVarsUpdated}
                onPresetUpdated={p.onPresetUpdated}
                onCardUpdated={p.onCardUpdated}
                onGlobalRegexUpdated={p.onGlobalRegexUpdated}
                onTriggerContinue={p.onTriggerContinue}
              />
            )}

            {/* Continuous Floor Stream (`Canvas Stream` mode in `tavern_compat`) */}
            {p.effectiveRenderPipeline === "tavern_compat" &&
              p.tavernStreamMode &&
              !p.isViewingHistory &&
              p.activePageIndex > 0 && (
                <TheaterCanvasStreamHistory
                  sessionKey={p.activeSession?.id ?? ""}
                  pages={p.streamHistoryPages}
                  activePageIndex={p.activePageIndex}
                  mergedDisplayRegexScripts={p.tavernDisplayRegexScripts}
                  typography={p.typography}
                  worldbookTerms={p.activeWorldbookGlossTerms}
                  stageTheme={p.activeStageTheme}
                  cardAccent={p.isModernTavernSurface ? p.cardAccentPalette : null}
                  charName={p.activeCard?.name}
                  userName={p.activePersonaName}
                  onJumpToPage={p.onStreamJumpToPage}
                />
              )}

            {(() => {
              const showCompactThinkingHeader =
                !(
                  !p.isViewingHistory &&
                  (p.isWaitingFirstStreamBeat || p.isLiveStreamingTurn)
                ) &&
                p.typography.showThinkingPanel &&
                Boolean(p.effectiveThinkingText) &&
                (p.effectiveRenderPipeline !== "tavern_compat" ||
                  !p.hasPresetManagedThinkingUi);
              const isThinkingOpen = p.thinkingExpanded ?? false;
              const hasInlineIllustrations =
                (p.displayedStageTurn?.inlineIllustrations?.length ?? 0) > 0;
              const isIllustrationTextOnly =
                p.typography.illustrationLayoutMode === "text_only";

              if (
                !p.displayedUserPrompt &&
                !showCompactThinkingHeader &&
                !hasInlineIllustrations
              ) {
                return null;
              }

              return (
                <div
                  className={`${
                    p.effectiveRenderPipeline === "tavern_compat" ? "tavern-prose-column " : ""
                  }mb-2.5`}
                >
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    {p.displayedUserPrompt ? (
                      <div
                        className={`min-w-0 flex-1 pl-3 border-l-2 text-[13px] leading-relaxed whitespace-pre-wrap select-text ${
                          p.isModernTavernSurface
                            ? p.isDarkResolvedSurface
                              ? "text-[#D1D5DB]"
                              : "text-[#374151]"
                            : "border-[#C5A265]/65 text-[#6E5B4C]"
                        }`}
                        style={
                          p.isModernTavernSurface
                            ? { borderColor: "var(--card-accent, #9CA3AF)" }
                            : undefined
                        }
                      >
                        「{renderSearchHighlightedText(p.displayedUserPrompt, p.searchQuery, p.isDarkResolvedSurface)}」
                      </div>
                    ) : (
                      <span />
                    )}
                    <div className="flex shrink-0 flex-wrap items-center gap-1.5">
                    {hasInlineIllustrations && (
                      <button
                        type="button"
                        data-testid="toggle-illustrated-text-only-btn"
                        aria-pressed={isIllustrationTextOnly}
                        onClick={(e) => {
                          e.stopPropagation();
                          theaterFoley.playClick("soft");
                          const next: TheaterTypographyConfig = {
                            ...p.typography,
                            illustrationLayoutMode: isIllustrationTextOnly
                              ? "illustrated_novel"
                              : "text_only",
                          };
                          saveTheaterTypographyConfig(next);
                          theaterReaderStore.setTypography(next);
                        }}
                        className={`inline-flex shrink-0 items-center gap-1 rounded-full border px-2.5 py-0.5 text-[11px] transition-colors cursor-pointer ${
                          p.isModernTavernSurface
                            ? p.isDarkResolvedSurface
                              ? "text-[#D1D5DB] hover:bg-white/10"
                              : "text-[#374151] hover:bg-black/5"
                            : "border-[#D4C09B]/80 bg-[#F6EFE0]/88 text-[#7A5E36] hover:bg-[#EFE4CE]/75"
                        }`}
                        style={
                          p.isModernTavernSurface
                            ? {
                                borderColor: "var(--card-border, rgba(148, 163, 184, 0.30))",
                                backgroundColor: "var(--card-tint, rgba(107, 114, 128, 0.06))",
                                color: "var(--card-accent-ink, #374151)",
                              }
                            : undefined
                        }
                        title={
                          isIllustrationTextOnly
                            ? "恢复插画小说图文环绕"
                            : "一键隐藏本页行内插画，切换为纯文字阅读"
                        }
                      >
                        <span>{isIllustrationTextOnly ? "图文" : "纯文字"}</span>
                      </button>
                    )}
                    {showCompactThinkingHeader && (
                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          theaterFoley.playClick("soft");
                          p.setThinkingExpanded(!isThinkingOpen);
                        }}
                        className={`inline-flex shrink-0 items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[11px] transition-colors cursor-pointer ${
                          p.isModernTavernSurface
                            ? p.isDarkResolvedSurface
                              ? "text-[#D1D5DB] hover:bg-white/10"
                              : "text-[#374151] hover:bg-black/5"
                            : "border-[#D4C09B]/80 bg-[#F6EFE0]/88 text-[#7A5E36] hover:bg-[#EFE4CE]/75"
                        }`}
                        style={
                          p.isModernTavernSurface
                            ? {
                                borderColor: "var(--card-border, rgba(148, 163, 184, 0.30))",
                                backgroundColor: "var(--card-tint, rgba(107, 114, 128, 0.06))",
                                color: "var(--card-accent-ink, #374151)",
                              }
                            : undefined
                        }
                        title="展开/收起模型思绪推演"
                      >
                        <span className="text-[10px]">✦</span>
                        <span>{`思绪折页 · ${p.effectiveThinkingText!.length} 字`}</span>
                        <span className="text-[10px] opacity-80">
                          {isThinkingOpen ? "收起 ▴" : "展开 ▾"}
                        </span>
                      </button>
                    )}
                    </div>
                  </div>
                  {showCompactThinkingHeader && (
                    <div
                      aria-hidden={!isThinkingOpen}
                      className={`grid transition-[grid-template-rows,margin-top,opacity,visibility] duration-200 ease-out ${
                        isThinkingOpen
                          ? "mt-2 grid-rows-[1fr] opacity-100 visible"
                          : "mt-0 grid-rows-[0fr] opacity-0 invisible pointer-events-none"
                      }`}
                    >
                      <div className="overflow-hidden">
                        <div
                          onClick={(e) => e.stopPropagation()}
                          className={`max-h-[200px] overflow-y-auto rounded-[9px] border px-3 py-2 font-serif text-[12px] leading-[1.7] whitespace-pre-wrap ${
                            isThinkingOpen ? "select-text" : "select-none"
                          } ${
                            p.isModernTavernSurface
                              ? p.isDarkResolvedSurface
                                ? "text-[#D1D5DB]"
                                : "text-[#374151]"
                              : "border-[#DFCFAF]/80 bg-[#F6EFE0]/88 text-[#6B5947]"
                          }`}
                          style={
                            p.isModernTavernSurface
                              ? {
                                  borderColor: "var(--card-border, rgba(148, 163, 184, 0.25))",
                                  backgroundColor: "var(--card-tint, rgba(107, 114, 128, 0.05))",
                                }
                              : undefined
                          }
                        >
                          {p.effectiveThinkingText}
                        </div>
                      </div>
                    </div>
                  )}
                </div>
              );
            })()}

            {/* Live streaming path routed through isolated leaf subscriber (`useTheaterStreamSnapshot`)
                so 31 FPS `prose_delta` ticks never re-render `TheaterWindow` or sibling drawers/bars. */}
            {!p.isViewingHistory && (p.isWaitingFirstStreamBeat || p.isLiveStreamingTurn) ? (
              <TheaterLiveStreamSection stageProps={p} />
            ) : (
              <>

            {p.parsedRevealedBeats.length > 0 ? (
              <>
                {p.effectiveRenderPipeline === "tavern_compat" ? (
                  <TheaterRendererErrorBoundary
                    resetKey={`static:tavern:${p.displayedStageTurn?.id ?? "none"}`}
                    isDarkSurface={p.isDarkResolvedSurface}
                    onFallbackToGrimoire={() => p.onSetCardRenderMode("grimoire")}
                  >
                    <TavernCompatRenderer
                      sessionId={p.activeSession?.id ?? null}
                      turnId={p.displayedStageTurn?.id ?? "none"}
                      rawSource={p.activeTurnRawSource}
                      streamingPreviewText={p.activeTurnDisplayText}
                      isLiveStreamingTurn={false}
                      revealNonce={p.revealNonce}
                      onBeatRevealDone={p.onBeatRevealDone}
                      onStartEditCurrentPage={p.onStartEditCurrentPage}
                      mergedDisplayRegexScripts={p.tavernDisplayRegexScripts}
                      activeNodeStatData={p.activeNodeStatData}
                      widgetSeedContext={p.widgetSeedContext}
                      typography={p.typography}
                      activeWorldbookGlossTerms={p.activeWorldbookGlossTerms}
                      frontispieceStatusBlocks={p.frontispieceStatusBlocks}
                      totalFrontispieceStatusFields={p.totalFrontispieceStatusFields}
                      showStatusDossierBar={p.showWideFooterStatusBar}
                      statusExpanded={p.leftStatusExpanded}
                      dossierView={p.leftDossierView}
                      wideWidgetModalOpen={p.wideWidgetModalOpen}
                      stageTheme={p.activeStageTheme}
                      cardAccent={p.isModernTavernSurface ? p.cardAccentPalette : null}
                      floorDepth={p.activeFloorDepth}
                      precomputedPage={p.preparedActiveTavernPage}
                      dockedStatusIframeActive={p.dockedStatusIframeActive}
                      sessionInjectedStyles={p.sessionInjectedStyles}
                      sessionHydrationCapability={p.sessionHydrationCapability}
                      sessionHydrationRevision={p.sessionHydrationRevision}
                      sessionHelperScripts={p.sessionHelperScripts}
                      onHydrateLightHtmlFragments={p.onHydrateLightHtmlFragments}
                      onToggleStatusExpanded={p.onToggleStatusExpanded}
                      onChangeDossierView={p.onChangeDossierView}
                      onOpenWideStatusModal={p.onOpenWideStatusModal}
                      onSwitchToGrimoireMode={() => p.onSetCardRenderMode("grimoire")}
                      onUpdateStatData={p.onUpdateStatData}
                      onSetMessage={p.onSetMessage}
                      onCreateMessages={p.onCreateMessages}
                      onSendText={p.onSendText}
                      onSetInput={p.onSetInput}
                      onNotice={p.onNotice}
                      onSessionUpdated={p.onSessionUpdated}
                      onWorldbooksUpdated={p.onWorldbooksUpdated}
                      onGlobalVarsUpdated={p.onGlobalVarsUpdated}
                      onPresetUpdated={p.onPresetUpdated}
                      onCardUpdated={p.onCardUpdated}
                      onGlobalRegexUpdated={p.onGlobalRegexUpdated}
                      onTriggerContinue={p.onTriggerContinue}
                      activeReaderParagraphIndex={p.activeReaderParagraphIndex}
                      readerPlaying={p.readerPlaying}
                      onStartReadFromParagraph={p.onStartReadFromParagraph}
                      inlineIllustrations={p.displayedStageTurn?.inlineIllustrations}
                      inlineCgBusyId={p.inlineCgBusyId}
                      onOpenCgOverlay={p.onOpenCgOverlay}
                      onRenderInlineIllustration={p.onRenderInlineIllustration}
                      onDeleteInlineIllustration={p.onDeleteInlineIllustration}
                      universalStatusBar={p.universalStatusBar}
                      showUniversalStatusBar={p.showUniversalStatusBar}
                      unsupportedPlaceholderBanner={
                        p.displayedPageNumber === 1 &&
                        (p.currentClassifiedOpening?.kind === "unsupported_placeholder" ||
                          p.currentClassifiedOpening?.kind === "prompt_seed") &&
                        p.activeCard
                          ? {
                              kind: p.currentClassifiedOpening.kind,
                              rawSnippet: p.currentClassifiedOpening.rawSnippet,
                              hasAlternativeOpenings: p.classifiedActiveOpeningsCount > 1,
                              onOpenOpeningPicker: () => p.onOpenOpeningPicker(p.activeCard!),
                              onGeneratePromptSeed: p.onTriggerContinue,
                            }
                          : null
                      }
                    />
                  </TheaterRendererErrorBoundary>
                ) : (
                  <TheaterRendererErrorBoundary
                    resetKey={`static:grimoire:${p.displayedStageTurn?.id ?? "none"}`}
                    isDarkSurface={p.isDarkResolvedSurface}
                  >
                    <GrimoirePageRenderer
                      turnId={p.displayedStageTurn?.id ?? "none"}
                      parsedRevealedBeats={p.parsedRevealedBeats}
                      isViewingHistory={p.isViewingHistory}
                      clampedBeatIndex={p.clampedBeatIndex}
                      isLiveStreamingTurn={false}
                      revealNonce={p.revealNonce}
                      onBeatRevealDone={p.onBeatRevealDone}
                      onStartEditCurrentPage={p.onStartEditCurrentPage}
                      typography={p.typography}
                      activeWorldbookGlossTerms={p.activeWorldbookGlossTerms}
                      frontispieceStatusBlocks={p.frontispieceStatusBlocks}
                      totalFrontispieceStatusFields={p.totalFrontispieceStatusFields}
                      showStatusDossierBar={p.showWideFooterStatusBar}
                      statusExpanded={p.leftStatusExpanded}
                      onToggleStatusExpanded={p.onToggleStatusExpanded}
                      onOpenWideStatusModal={p.onOpenWideStatusModal}
                      activeReaderParagraphIndex={p.activeReaderParagraphIndex}
                      readerPlaying={p.readerPlaying}
                      onStartReadFromParagraph={p.onStartReadFromParagraph}
                      inlineIllustrations={p.displayedStageTurn?.inlineIllustrations}
                      inlineCgBusyId={p.inlineCgBusyId}
                      onOpenCgOverlay={p.onOpenCgOverlay}
                      onRenderInlineIllustration={p.onRenderInlineIllustration}
                      onDeleteInlineIllustration={p.onDeleteInlineIllustration}
                      onSelectOption={p.onSetInput}
                      onSendOption={!p.isViewingHistory ? p.onSendText : undefined}
                      fallbackNativeOptions={grimoireFallbackNativeOptions}
                      stageTheme={p.activeStageTheme}
                      universalStatusBar={p.universalStatusBar}
                      showUniversalStatusBar={p.showUniversalStatusBar}
                      emptyPlaceholderGuard={
                        p.displayedPageNumber === 1 &&
                        p.currentClassifiedOpening &&
                        p.currentClassifiedOpening.kind !== "narrative" &&
                        p.activeCard
                          ? {
                              kind: p.currentClassifiedOpening.kind,
                              widgetName: p.currentClassifiedOpening.matchedWidgetName,
                              rawSnippet: p.currentClassifiedOpening.rawSnippet,
                              hasAlternativeOpenings: p.classifiedActiveOpeningsCount > 1,
                              onSwitchToTavernCompat: () => p.onSetCardRenderMode("tavern_compat"),
                              onOpenOpeningPicker: () => p.onOpenOpeningPicker(p.activeCard!),
                              onGeneratePromptSeed: p.onTriggerContinue,
                            }
                          : null
                      }
                    />
                  </TheaterRendererErrorBoundary>
                )}

                {/* Inline Light-Novel Event CG Illustration Plate embedded permanently on this page */}
                {p.displayedStageTurn?.cgPath && (
                  <figure
                    onClick={(e) => e.stopPropagation()}
                    className={`my-3.5 rounded-[11px] border p-2 ${
                      p.isDarkResolvedSurface
                        ? "border-white/15 bg-[#1C1F26]/95 shadow-[0_6px_18px_rgba(0,0,0,0.35)]"
                        : "border-[#C5A265]/58 bg-[#FBF6EB] shadow-[inset_0_0_0_1px_rgba(255,253,246,0.85),0_6px_18px_rgba(72,54,34,0.10)]"
                    }`}
                  >
                    <button
                      type="button"
                      onClick={() => {
                        theaterFoley.playClick("brass");
                        if (p.displayedStageTurn?.cgPath) {
                          p.onOpenCgOverlay(p.displayedStageTurn.cgPath);
                        }
                      }}
                      title="点击全屏鉴赏本幕插画"
                      className={`group relative block w-full overflow-hidden rounded-[7px] border cursor-zoom-in ${
                        p.isDarkResolvedSurface
                          ? "border-white/12 bg-[#14171D]"
                          : "border-[#C5A265]/38 bg-[#EFE5D1]"
                      }`}
                    >
                      <img
                        src={convertFileSrc(p.displayedStageTurn.cgPath)}
                        alt={`CAPUT ${toRomanNumeral(p.displayedPageNumber)} 剧情插画`}
                        className="w-full max-h-[260px] object-cover transition-transform duration-300 group-hover:scale-[1.015]"
                      />
                      <span className="pointer-events-none absolute right-2 bottom-2 rounded-full border border-[#E5C98E]/70 bg-[#231B16]/72 px-2 py-0.5 text-[10px] text-[#F9F2E4] opacity-0 transition-opacity group-hover:opacity-100">
                        点击全屏赏阅
                      </span>
                    </button>
                    <figcaption
                      className={`mt-1.5 flex items-center justify-between px-1 text-[10.5px] ${
                        p.isDarkResolvedSurface ? "text-[#A8B0BC]" : "text-[#826C4F]"
                      }`}
                    >
                      <span className="italic">
                        ✦ CAPUT {toRomanNumeral(p.displayedPageNumber)} · 本幕剧情插画
                      </span>
                      <div className="flex items-center gap-2.5 not-italic">
                        <button
                          type="button"
                          disabled={p.cgGenerating}
                          onClick={p.onOpenCgStudio}
                          className={`disabled:opacity-45 cursor-pointer ${
                            p.isDarkResolvedSurface
                              ? "hover:text-[#F2A8B0]"
                              : "hover:text-[#7A2A34]"
                          }`}
                          title="在插画工坊调整提示词、画幅或模型后重绘"
                        >
                          调整重绘
                        </button>
                        <button
                          type="button"
                          disabled={p.cgGenerating}
                          onClick={() =>
                            p.onGenerateCg({
                              force: true,
                              size: p.drawingDraft.size ?? undefined,
                              quality: p.drawingDraft.quality ?? undefined,
                              provider: p.drawingDraft.provider,
                              model: p.drawingDraft.model,
                              useCardReference: p.drawingDraft.useCardReference,
                            })
                          }
                          className={`disabled:opacity-45 cursor-pointer ${
                            p.isDarkResolvedSurface
                              ? "hover:text-[#F2A8B0]"
                              : "hover:text-[#7A2A34]"
                          }`}
                          title="直接按当前配置强制重新绘制一版插画"
                        >
                          {p.cgGenerating ? "重绘中…" : "直接重绘"}
                        </button>
                        <button
                          type="button"
                          onClick={() => {
                            theaterFoley.playClick("brass");
                            if (p.displayedStageTurn?.cgPath) {
                              p.onOpenCgOverlay(p.displayedStageTurn.cgPath);
                            }
                          }}
                          className={`hover:underline cursor-pointer ${
                            p.isDarkResolvedSurface ? "text-[#93B4F5]" : "text-[#38487E]"
                          }`}
                        >
                          全屏
                        </button>
                      </div>
                    </figcaption>
                  </figure>
                )}
              </>
            ) : (
              <p
                className={`theater-manuscript-para drop-cap ${
                  p.isDarkResolvedSurface ? "text-[#C5CCD6]" : "text-[#4A3B31]"
                }`}
              >
                写下一句话或一个举动，翻开《妮可冒险谭》的新一页。
              </p>
            )}
              </>
            )}
          </>
        )}
      </div>

      {!p.isViewingHistory && p.currentBeat && p.clampedBeatIndex < p.currentBeatsLength - 1 && (
        <div
          className={`pt-2 text-right text-[11.5px] font-medium ${
            p.isDarkResolvedSurface ? "text-[#D8B986]" : "text-[#8B6A3A]"
          }`}
        >
          点击书页继续 ▾
        </div>
      )}
    </>
  );
});
