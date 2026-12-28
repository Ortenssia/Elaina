import React from "react";
import type {
  TheaterCharacterCard,
  TheaterPreset,
  TheaterRegexScript,
  TheaterSession,
  TheaterWorldbook,
} from "../../../Service/theaterApi";
import type { TheaterStatusBlock } from "../theaterRichText";
import {
  TheaterHtmlWidget,
  type ExtractedCardHtmlWidget,
  type TheaterHtmlWidgetSeedContext,
} from "../TheaterHtmlWidget";
import { TheaterStatusCard } from "../renderers/theaterRenderPrimitives";
import { theaterFoley } from "../theaterFoley";
import { resolveSmartThemeTokens } from "../../../Sandbox/themeTokens";

export const TheaterSharedStylesContext = React.createContext<string[] | undefined>(undefined);

export interface TheaterWideStatusModalProps {
  sessionId: string | null;
  turnId: string;
  cardName: string;
  effectiveRenderPipeline: "grimoire" | "tavern_compat";
  leftDossierView: "grimoire" | "card_html";
  setLeftDossierView: (v: "grimoire" | "card_html") => void;
  totalFields: number;
  frontispieceStatusBlocks: TheaterStatusBlock[];
  statusWidgets: ExtractedCardHtmlWidget[];
  sharedStyles?: string[];
  widgetSeedContext: TheaterHtmlWidgetSeedContext;
  onClose: () => void;
  onOpenCompactionSettings: () => void;
  onUpdateStatData: (nextStat: Record<string, unknown>, merge: boolean) => void;
  onSetMessage: (mid: number, msg: string, sid?: number) => void;
  onCreateMessages: (msgs: Array<{ role: "user" | "assistant"; message: string }>) => void;
  onSendText: (txt: string) => void;
  onSetInput: (txt: string) => void;
  onNotice: (msg: string) => void;
  onFallbackToGrimoire: () => void;
  onSessionUpdated: (nextSession: TheaterSession) => void;
  onWorldbooksUpdated: (nextWorldbooks: TheaterWorldbook[]) => void;
  onGlobalVarsUpdated?: (nextGlobalVars: Record<string, string>) => void;
  onPresetUpdated?: (nextPreset: TheaterPreset) => void;
  onCardUpdated?: (nextCard: TheaterCharacterCard) => void;
  onGlobalRegexUpdated?: (nextGlobalRegexes: TheaterRegexScript[]) => void;
  onTriggerContinue: (overrideSession?: TheaterSession) => void;
}

export const TheaterWideStatusModal: React.FC<TheaterWideStatusModalProps> = ({
  sessionId,
  turnId,
  cardName,
  effectiveRenderPipeline,
  leftDossierView,
  setLeftDossierView,
  totalFields,
  frontispieceStatusBlocks,
  statusWidgets,
  sharedStyles,
  widgetSeedContext,
  onClose,
  onOpenCompactionSettings,
  onUpdateStatData,
  onSetMessage,
  onCreateMessages,
  onSendText,
  onSetInput,
  onNotice,
  onFallbackToGrimoire,
  onSessionUpdated,
  onWorldbooksUpdated,
  onGlobalVarsUpdated,
  onPresetUpdated,
  onCardUpdated,
  onGlobalRegexUpdated,
  onTriggerContinue,
}) => {
  const inheritedSharedStyles = React.useContext(TheaterSharedStylesContext);
  const resolvedSharedStyles = sharedStyles ?? inheritedSharedStyles;
  const [activeWidgetIdx, setActiveWidgetIdx] = React.useState(0);
  React.useEffect(() => {
    setActiveWidgetIdx(0);
  }, [turnId, sessionId]);
  const safeWidgetIdx =
    statusWidgets.length > 0 ? Math.min(activeWidgetIdx, statusWidgets.length - 1) : 0;
  const activeStatusWidget = statusWidgets[safeWidgetIdx] ?? statusWidgets[0] ?? null;

  const showingCardHtmlHud =
    effectiveRenderPipeline === "tavern_compat" &&
    (leftDossierView === "card_html" || frontispieceStatusBlocks.length === 0) &&
    statusWidgets.length > 0;
  const isDarkModalSurface =
    showingCardHtmlHud &&
    resolveSmartThemeTokens(widgetSeedContext.stageTheme, widgetSeedContext.cardAccent)
      .dataTheme === "dark";

  return (
    <div
      onClick={() => {
        theaterFoley.playClick("soft");
        onClose();
      }}
      className={`absolute inset-0 z-[65] flex items-center justify-center p-3 ${
        isDarkModalSurface ? "bg-[#141318]/72" : "bg-[#1D1714]/42 backdrop-blur-[1.5px]"
      }`}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className={`w-[min(1440px,96vw)] max-h-[92vh] flex flex-col rounded-[14px] border shadow-[0_18px_48px_rgba(16,14,22,0.34)] overflow-hidden ${
          isDarkModalSurface
            ? "border-[#3A384A] bg-[#16151C] text-[#E6E2DC]"
            : showingCardHtmlHud
              ? "border-[#D6CFC2] bg-[#FAF8F4] text-[#2F231D]"
              : "theater-subpanel border-[#C5A265]/75 bg-[#FAF4E7] text-[#2F231D]"
        }`}
      >
        <div
          className={`flex shrink-0 items-center justify-between gap-3 border-b px-4 py-2 ${
            isDarkModalSurface
              ? "border-[#2D2B3A] bg-[#1D1B26]"
              : showingCardHtmlHud
                ? "border-[#E4DED2] bg-[#F3F0EA]"
                : "border-[#DFCEB0] bg-[#F3E8D3]"
          }`}
        >
          <div className="flex items-center gap-3 min-w-0">
            <span
              className={`text-[12.5px] font-semibold truncate ${
                isDarkModalSurface ? "text-[#EAE4D9]" : "text-[#5E4122]"
              }`}
            >
              ✦ {cardName} · 状态档案
              {totalFields > 0 ? `（${totalFields} 项）` : ""}
            </span>
            {effectiveRenderPipeline === "tavern_compat" &&
              statusWidgets.length > 0 &&
              frontispieceStatusBlocks.length > 0 && (
                <div className="inline-flex items-center gap-2 text-[11px]">
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      setLeftDossierView("grimoire");
                    }}
                    className={`cursor-pointer transition-colors ${
                      leftDossierView === "grimoire"
                        ? isDarkModalSurface
                          ? "font-semibold text-[#F0D4A0] underline underline-offset-[3px]"
                          : "font-semibold text-[#7A2A34] underline decoration-[#C5A265]/80 underline-offset-[3px]"
                        : isDarkModalSurface
                          ? "text-[#9C96AA] hover:text-[#EAE4D9]"
                          : "text-[#867154] hover:text-[#3B2E24]"
                    }`}
                  >
                    羊皮纸档案
                  </button>
                  <span className={isDarkModalSurface ? "text-[#4D4A5E]" : "text-[#C5A265]/60"}>
                    ·
                  </span>
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      setLeftDossierView("card_html");
                    }}
                    className={`cursor-pointer transition-colors ${
                      leftDossierView === "card_html"
                        ? isDarkModalSurface
                          ? "font-semibold text-[#A7B9F8] underline underline-offset-[3px]"
                          : "font-semibold text-[#38487E] underline decoration-[#38487E]/70 underline-offset-[3px]"
                        : isDarkModalSurface
                          ? "text-[#9C96AA] hover:text-[#EAE4D9]"
                          : "text-[#867154] hover:text-[#3B2E24]"
                    }`}
                  >
                    卡内原版面板
                  </button>
                </div>
              )}
          </div>
          <div className="flex shrink-0 items-center gap-2">
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                onClose();
                onOpenCompactionSettings();
              }}
              className={`text-[10.5px] hover:underline cursor-pointer ${
                isDarkModalSurface
                  ? "text-[#9C96AA] hover:text-[#E6E2DC]"
                  : "text-[#7D684A] hover:text-[#38487E]"
              }`}
            >
              旧状态减脂设置
            </button>
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                onClose();
              }}
              className={`shrink-0 rounded-md border px-2.5 py-1 text-[11px] font-medium cursor-pointer ${
                isDarkModalSurface
                  ? "border-[#413E52] bg-[#252331] text-[#EAE4D9] hover:bg-[#312E40]"
                  : "border-[#C5A265]/60 bg-[#FBF6EB] text-[#7A2A34] hover:bg-[#F5EBD6]"
              }`}
            >
              关闭 ✕
            </button>
          </div>
        </div>
        {showingCardHtmlHud && statusWidgets.length > 1 && (
          <div
            role="tablist"
            aria-label="卡内状态面板切换"
            className={`flex shrink-0 flex-wrap items-center gap-1.5 border-b px-4 py-1.5 text-[11px] ${
              isDarkModalSurface
                ? "border-[#2D2B3A] bg-[#1A1822]"
                : "border-[#E4DED2] bg-[#F7F4EE]"
            }`}
          >
            {statusWidgets.map((w, idx) => {
              const selected = idx === safeWidgetIdx;
              return (
                <button
                  key={`wide-tab-${w.id}-${idx}`}
                  type="button"
                  role="tab"
                  aria-selected={selected}
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    setActiveWidgetIdx(idx);
                  }}
                  className={`max-w-[220px] truncate rounded-md border px-2.5 py-0.5 transition-colors cursor-pointer ${
                    selected
                      ? isDarkModalSurface
                        ? "border-[#6F86D6]/75 bg-[#2E385C] text-[#F4F6FF] font-medium"
                        : "border-[#38487E]/55 bg-[#EEF1FA] text-[#283564] font-medium"
                      : isDarkModalSurface
                        ? "border-[#363347] bg-[#211F2C] text-[#A8A2B8] hover:text-[#EAE4D9] hover:border-[#524E6A]"
                        : "border-[#DDD5C7] bg-white/80 text-[#6F614E] hover:text-[#2F231D] hover:border-[#C5A265]"
                  }`}
                  title={w.name || `状态面板 #${idx + 1}`}
                >
                  {w.name || `状态面板 #${idx + 1}`}
                </button>
              );
            })}
          </div>
        )}
        <div
          className={`flex-1 min-h-0 overflow-y-auto overflow-x-auto select-text ${
            showingCardHtmlHud ? "p-2" : "p-4 space-y-3"
          }`}
        >
          {showingCardHtmlHud && activeStatusWidget ? (
            <TheaterHtmlWidget
              sessionId={sessionId}
              key={`wide-widget-${activeStatusWidget.id}-${turnId}`}
              widget={activeStatusWidget}
              seed={widgetSeedContext}
              sharedStyles={resolvedSharedStyles}
              minHeight={80}
              maxHeight={16000}
              onUpdateStatData={onUpdateStatData}
              onSetMessage={(mid, msg, sid) => {
                onClose();
                onSetMessage(mid, msg, sid);
              }}
              onCreateMessages={(msgs) => {
                onClose();
                onCreateMessages(msgs);
              }}
              onSendText={(txt) => {
                onClose();
                onSendText(txt);
              }}
              onSetInput={(txt) => {
                onClose();
                onSetInput(txt);
              }}
              onNotice={onNotice}
              onFallbackToGrimoire={() => {
                onClose();
                onFallbackToGrimoire();
              }}
              onSessionUpdated={onSessionUpdated}
              onWorldbooksUpdated={onWorldbooksUpdated}
              onGlobalVarsUpdated={onGlobalVarsUpdated}
              onPresetUpdated={onPresetUpdated}
              onCardUpdated={onCardUpdated}
              onGlobalRegexUpdated={onGlobalRegexUpdated}
              onTriggerContinue={(overrideSession) => {
                onClose();
                onTriggerContinue(overrideSession);
              }}
            />
          ) : (
            <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
              {frontispieceStatusBlocks.map((block, bIdx) => (
                <TheaterStatusCard
                  key={`wide-modal-status-${turnId}-${bIdx}`}
                  block={block}
                />
              ))}
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
