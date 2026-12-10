import React, { useMemo } from "react";
import type {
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
  extractTheaterThinkingBlocks,
  type TheaterStatusBlock,
  type TheaterWorldbookGlossTerm,
} from "../theaterRichText";
import type { TheaterTypographyConfig } from "../theaterTypography";
import {
  prepareTavernCompatPageContent,
  type TavernCompatHtmlWidgetItem,
} from "./tavernCompatPipeline";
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
  onTriggerContinue?: () => void;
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
  onStartEditCurrentPage,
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
  onTriggerContinue,
}) => {
  const streamingCleanPreview = useMemo(() => {
    if (!isLiveStreamingTurn) return "";
    return extractTheaterThinkingBlocks(streamingPreviewText).prose;
  }, [isLiveStreamingTurn, streamingPreviewText]);

  const prepared = useMemo(() => {
    if (isLiveStreamingTurn) return null;
    return prepareTavernCompatPageContent({
      rawSource,
      scripts: mergedDisplayRegexScripts,
      statData: activeNodeStatData,
    });
  }, [isLiveStreamingTurn, rawSource, mergedDisplayRegexScripts, activeNodeStatData]);

  // Streaming path: lightweight throttled prose preview, zero iframe mounts / zero regex passes.
  if (isLiveStreamingTurn || !prepared) {
    return (
      <div className="space-y-2">
        <div className="inline-flex items-center gap-1.5 rounded-full border border-[#C5A265]/45 bg-[#F7EFE0]/90 px-2.5 py-0.5 text-[10.5px] text-[#7A5E36]">
          <span className="h-1.5 w-1.5 rounded-full bg-[#B08A4E] animate-pulse" />
          <span>酒馆原版流式预览 · 生成完毕后自动挂载卡内界面</span>
        </div>
        {streamingCleanPreview ? (
          <p className="theater-manuscript-para whitespace-pre-wrap newly-arrived text-[#2A1F19]">
            <TheaterInkBleedText
              text={streamingCleanPreview}
              beatKey={`${turnId}:tavern-stream`}
              isStreaming={true}
              revealNonce={revealNonce}
              onDoneChange={onBeatRevealDone}
              typography={typography}
              worldbookTerms={activeWorldbookGlossTerms}
            />
          </p>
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
  // Enforce platform-configurable concurrent iframe budget (`<= 2` desktop, `<= 1` mobile):
  // - Never double-mount footer status iframe while the wide status modal is open.
  // - On mobile (`<= 1`), primary inline view and status modal/footer iframe are mutually exclusive.
  const visibleInlineBudget = wideWidgetModalOpen
    ? Math.max(0, maxLiveIframes - 1)
    : Math.min(maxLiveIframes, 2);
  const mountedInlineWidgets = inlineWidgets.slice(0, visibleInlineBudget);
  const remainingIframeSlots = Math.max(
    0,
    maxLiveIframes - mountedInlineWidgets.length - (wideWidgetModalOpen ? 1 : 0),
  );
  const canMountFooterStatusIframe =
    statusExpanded &&
    !wideWidgetModalOpen &&
    remainingIframeSlots > 0 &&
    statusWidgets.length > 0 &&
    (dossierView === "card_html" || frontispieceStatusBlocks.length === 0);
  return (
    <>
      {prepared.prose ? (
        <p
          onDoubleClick={(e) => {
            e.stopPropagation();
            onStartEditCurrentPage();
          }}
          className="theater-manuscript-para whitespace-pre-wrap text-[#2A1F19]"
        >
          <TheaterStaticRichText
            text={prepared.prose}
            typography={typography}
            worldbookTerms={activeWorldbookGlossTerms}
          />
        </p>
      ) : null}

      {/* Sandboxed Inline Card HTML/CSS/JS Frontend Widgets */}
      {mountedInlineWidgets.length > 0 && (
        <div onClick={(e) => e.stopPropagation()} className="my-1 space-y-2">
          {mountedInlineWidgets.map((w) => (
            <div
              key={`tavern-inline-${w.id}-${turnId}`}
              className="w-full overflow-hidden"
            >
              <TheaterHtmlWidget
                sessionId={sessionId}
                widget={w}
                seed={widgetSeedContext}
                minHeight={96}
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
                onTriggerContinue={onTriggerContinue}
              />
            </div>
          ))}
        </div>
      )}

      {/* Full-Width Collapsible Status Strip (supports both Card Native HTML Panel & Grimoire MVU Dossier) */}
      {hasFooterContent && (
        <div
          onClick={(e) => e.stopPropagation()}
          className="mt-4 rounded-[10px] border border-[#C5A265]/48 bg-[#FBF6EB]/92 shadow-[0_2px_10px_rgba(72,54,34,0.06)] overflow-hidden"
        >
          <div className="flex items-center justify-between gap-2 bg-[#F4EBD7]/80 px-3 py-1.5 text-[11px] text-[#5C4426]">
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                onToggleStatusExpanded();
              }}
              className="flex min-w-0 flex-1 items-center gap-2 text-left hover:text-[#7A2A34] cursor-pointer"
            >
              <span className="shrink-0 text-[#8E6F42]">✦</span>
              <span className="truncate font-medium">
                本幕状态档案
                {frontispieceStatusBlocks.length > 0
                  ? ` · ${frontispieceStatusBlocks.length} 节 ${totalFrontispieceStatusFields} 项`
                  : ` · ${statusWidgets[0]?.name ?? "卡内面板"}`}
              </span>
              <span className="shrink-0 text-[10px] text-[#8A7557]">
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
                          ? "font-semibold text-[#7A2A34] underline"
                          : "text-[#867154] hover:text-[#3B2E24]"
                      }`}
                    >
                      羊皮纸档案
                    </button>
                    <span className="text-[#C5A265]/60">·</span>
                    <button
                      type="button"
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        onChangeDossierView("card_html");
                      }}
                      className={`cursor-pointer ${
                        dossierView === "card_html"
                          ? "font-semibold text-[#38487E] underline"
                          : "text-[#867154] hover:text-[#3B2E24]"
                      }`}
                    >
                      卡内原版面板
                    </button>
                    <span className="text-[#C5A265]/50">|</span>
                  </>
                )}
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("brass");
                  onOpenWideStatusModal();
                }}
                className="font-medium text-[#38487E] hover:underline cursor-pointer"
                title="在居中宽幅弹窗中查看完整状态档案"
              >
                宽幅视窗 ⤢
              </button>
            </div>
          </div>

          {statusExpanded && (
            <div className="border-t border-[#E4D3B3]/80 p-3">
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
