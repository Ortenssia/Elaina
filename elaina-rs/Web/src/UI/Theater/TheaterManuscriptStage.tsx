import React from "react";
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
import type { CardAccentPalette, TheaterStageSurfaceTheme } from "../../Sandbox/themeTokens";
import { GrimoireButton } from "../Grimoire/GrimoireControls";
import { theaterFoley } from "./theaterFoley";
import type { TheaterTypographyConfig } from "./theaterTypography";
import type { TheaterStatusBlock, TheaterWorldbookGlossTerm } from "./theaterRichText";
import type { TheaterHtmlWidgetSeedContext } from "./TheaterHtmlWidget";
import { TheaterSessionScriptHost } from "./TheaterSessionScriptHost";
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
  widgetSeedContext: TheaterHtmlWidgetSeedContext;
  tavernStreamMode: boolean;
  isViewingHistory: boolean;
  activePageIndex: number;
  displayedPageNumber: number;
  streamHistoryPages: TheaterStreamHistoryPage[];
  tavernDisplayRegexScripts: TheaterRegexScript[];
  activeWorldbookGlossTerms: TheaterWorldbookGlossTerm[];
  displayedUserPrompt: string | null;
  effectiveThinkingText: string;
  isWaitingFirstStreamBeat: boolean;
  hasPresetManagedThinkingUi: boolean;
  thinkingExpanded: boolean | null;
  setThinkingExpanded: React.Dispatch<React.SetStateAction<boolean | null>>;
  stopping: boolean;
  spresetPhase: "idle" | "preparing" | "streaming_tool" | "finalizing";
  onStopGeneration: () => void;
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
  onTriggerContinue: () => void;
  onStreamJumpToPage: (idx: number) => void;
  cgGenerating: boolean;
  drawingDraft: TheaterDrawingConfig;
  onOpenCgOverlay: (path: string) => void;
  onOpenCgStudio: () => void;
  onGenerateCg: (opts?: TheaterGenerateCgOptions) => void;
  activeReaderParagraphIndex?: number | null;
  readerPlaying?: boolean;
  onStartReadFromParagraph?: (paragraphIndex: number) => void;
}

/**
 * Main manuscript reading surface inside the right folio page:
 * switches cleanly between in-place edit mode, `TavernCompatRenderer` (with session scripts
 * & Canvas Stream), and `GrimoirePageRenderer`, plus CoT foldout and inline Event CG plates.
 */
export const TheaterManuscriptStage = React.memo(function TheaterManuscriptStage(
  p: TheaterManuscriptStageProps,
) {
  return (
    <>
      <div
        className={`min-w-0 break-words font-serif tracking-[0.02em] ${
          p.editingNodeId && p.currentStoryNode?.id === p.editingNodeId
            ? "flex-1 min-h-0 flex flex-col"
            : ""
        }`}
        style={{
          fontSize: `${p.typography.baseFontSize}px`,
          lineHeight: p.typography.lineHeight,
          color: p.isModernTavernSurface
            ? p.isDarkResolvedSurface
              ? "#E5E7EB"
              : "#1F2328"
            : p.typography.roles.narration.color,
        }}
      >
        {p.editingNodeId && p.currentStoryNode?.id === p.editingNodeId ? (
          <div
            onClick={(e) => e.stopPropagation()}
            className="flex-1 min-h-0 flex flex-col gap-2.5 pb-1 select-text"
          >
            {p.currentStoryNode.userInput !== undefined && (
              <input
                type="text"
                value={p.editUserDraft}
                onChange={(e) => p.setEditUserDraft(e.target.value)}
                placeholder="本页触发台词（可留空）"
                className="grimoire-ledger-input shrink-0 font-serif !text-[13.5px] !text-[#5C4B3E]"
              />
            )}
            <textarea
              value={p.editProseDraft}
              onChange={(e) => p.setEditProseDraft(e.target.value)}
              className="grimoire-ledger-area flex-1 min-h-[380px] w-full p-3.5 font-serif !text-[15px] !leading-[1.85] text-[#2F231D] resize-y"
            />
            <div className="flex shrink-0 items-center justify-end gap-2.5 pt-0.5 text-[12px]">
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
        ) : (
          <>
            {/* Isolated Session-Level Script Host (`extensions.tavern_helper` + dynamic `replaceScriptButtons`) */}
            {p.effectiveRenderPipeline === "tavern_compat" && (
              <TheaterSessionScriptHost
                sessionId={p.activeSession?.id ?? null}
                scripts={p.sessionHelperScripts}
                seed={p.widgetSeedContext}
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

            {p.displayedUserPrompt && (
              <div
                className={`${
                  p.effectiveRenderPipeline === "tavern_compat" ? "tavern-prose-column " : ""
                }${
                  p.isModernTavernSurface
                    ? `mb-3 pl-3 border-l-2 text-[13px] leading-relaxed select-text ${
                        p.isDarkResolvedSurface ? "text-[#D1D5DB]" : "text-[#374151]"
                      }`
                    : "mb-3 pl-3 border-l-2 border-[#C5A265]/65 text-[13px] text-[#6E5B4C] leading-relaxed select-text"
                }`}
                style={
                  p.isModernTavernSurface
                    ? { borderColor: "var(--card-accent, #9CA3AF)" }
                    : undefined
                }
              >
                「{p.displayedUserPrompt}」
              </div>
            )}

            {/* Collapsible CoT Foldout (`✦ 思绪折页`) with memoized post-regex auto chrome de-duplication */}
            {p.typography.showThinkingPanel &&
              p.effectiveThinkingText &&
              (p.isWaitingFirstStreamBeat ||
                p.effectiveRenderPipeline !== "tavern_compat" ||
                !p.hasPresetManagedThinkingUi) &&
              (() => {
                const isThinkingOpen = p.thinkingExpanded ?? p.isWaitingFirstStreamBeat;
                return (
                  <div
                    onClick={(e) => e.stopPropagation()}
                    className={`${
                      p.effectiveRenderPipeline === "tavern_compat" ? "tavern-prose-column " : ""
                    }${
                      p.isModernTavernSurface
                        ? `mb-3 rounded-[10px] border text-[12px] ${
                            p.isDarkResolvedSurface ? "text-[#D1D5DB]" : "text-[#374151]"
                          }`
                        : "mb-3 rounded-[9px] border border-[#D4C09B]/80 bg-[#F6EFE0]/88 text-[12px] text-[#5D4C3B] shadow-[inset_0_1px_0_rgba(255,253,246,0.7)]"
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
                      className={`flex w-full items-center justify-between gap-2 px-3 py-1.5 text-left rounded-[9px] transition-colors cursor-pointer ${
                        p.isModernTavernSurface ? "hover:bg-black/5" : "hover:bg-[#EFE4CE]/65"
                      }`}
                    >
                      <span
                        className={`inline-flex items-center gap-1.5 font-medium ${
                          p.isModernTavernSurface ? "" : "text-[#7A5E36]"
                        }`}
                        style={
                          p.isModernTavernSurface
                            ? { color: "var(--card-accent-ink, #374151)" }
                            : undefined
                        }
                      >
                        <span
                          className={`text-[11px] ${
                            p.isWaitingFirstStreamBeat ? "animate-pulse" : ""
                          } ${!p.isModernTavernSurface && p.isWaitingFirstStreamBeat ? "text-[#9E3B49]" : ""}`}
                        >
                          ✦
                        </span>
                        <span>
                          {p.isWaitingFirstStreamBeat
                            ? `正在构思剧情……（已推演 ${p.effectiveThinkingText.length} 字）`
                            : `思绪折页 · 已收录 ${p.effectiveThinkingText.length} 字推演`}
                        </span>
                      </span>
                      <span className="shrink-0 text-[10.5px] opacity-85">
                        {isThinkingOpen ? "收起 ▴" : "展开 ▾"}
                      </span>
                    </button>
                    {isThinkingOpen && (
                      <div
                        className={`max-h-[200px] overflow-y-auto border-t px-3 py-2 font-serif text-[12px] leading-[1.7] whitespace-pre-wrap select-text ${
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
                        {p.effectiveThinkingText}
                      </div>
                    )}
                  </div>
                );
              })()}

            {p.isWaitingFirstStreamBeat ? (
              p.effectiveThinkingText ? null : (
                <div
                  className={`flex flex-wrap items-center gap-3 ${
                    p.effectiveRenderPipeline === "tavern_compat" ? "tavern-prose-column" : ""
                  }`}
                >
                  <p className="theater-manuscript-para newly-arrived text-[#7B6452]">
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
                    className="rounded-full border border-[#9E3B49]/40 bg-[#9E3B49]/8 px-2.5 py-0.5 text-[11.5px] font-medium text-[#8B2B39] transition hover:bg-[#9E3B49]/16 disabled:opacity-50"
                    title="立即中止本次生成 (Esc)"
                  >
                    {p.stopping ? "收笔中…" : "■ 停笔中止"}
                  </button>
                </div>
              )
            ) : p.parsedRevealedBeats.length > 0 ? (
              <>
                {p.effectiveRenderPipeline === "tavern_compat" ? (
                  <TavernCompatRenderer
                    sessionId={p.activeSession?.id ?? null}
                    turnId={p.displayedStageTurn?.id ?? "none"}
                    rawSource={p.activeTurnRawSource}
                    streamingPreviewText={p.activeTurnDisplayText}
                    isLiveStreamingTurn={p.isLiveStreamingTurn}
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
                ) : (
                  <GrimoirePageRenderer
                    turnId={p.displayedStageTurn?.id ?? "none"}
                    parsedRevealedBeats={p.parsedRevealedBeats}
                    isViewingHistory={p.isViewingHistory}
                    clampedBeatIndex={p.clampedBeatIndex}
                    isLiveStreamingTurn={p.isLiveStreamingTurn}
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
                )}

                {/* Inline Light-Novel Event CG Illustration Plate embedded permanently on this page */}
                {p.displayedStageTurn?.cgPath && (
                  <figure
                    onClick={(e) => e.stopPropagation()}
                    className="my-3.5 rounded-[11px] border border-[#C5A265]/58 bg-[#FBF6EB] p-2 shadow-[inset_0_0_0_1px_rgba(255,253,246,0.85),0_6px_18px_rgba(72,54,34,0.10)]"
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
                      className="group relative block w-full overflow-hidden rounded-[7px] border border-[#C5A265]/38 bg-[#EFE5D1] cursor-zoom-in"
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
                    <figcaption className="mt-1.5 flex items-center justify-between px-1 text-[10.5px] text-[#826C4F]">
                      <span className="italic">
                        ✦ CAPUT {toRomanNumeral(p.displayedPageNumber)} · 本幕剧情插画
                      </span>
                      <div className="flex items-center gap-2.5 not-italic">
                        <button
                          type="button"
                          disabled={p.cgGenerating}
                          onClick={p.onOpenCgStudio}
                          className="hover:text-[#7A2A34] disabled:opacity-45 cursor-pointer"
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
                          className="hover:text-[#7A2A34] disabled:opacity-45 cursor-pointer"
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
                          className="text-[#38487E] hover:underline cursor-pointer"
                        >
                          全屏
                        </button>
                      </div>
                    </figcaption>
                  </figure>
                )}
              </>
            ) : (
              <p className="theater-manuscript-para drop-cap text-[#4A3B31]">
                写下一句话或一个举动，翻开《妮可冒险谭》的新一页。
              </p>
            )}
          </>
        )}
      </div>

      {!p.isViewingHistory && p.currentBeat && p.clampedBeatIndex < p.currentBeatsLength - 1 && (
        <div className="pt-2 text-right text-[11.5px] font-medium text-[#8B6A3A]">
          点击书页继续 ▾
        </div>
      )}
    </>
  );
});
