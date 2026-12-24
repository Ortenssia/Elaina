import React from "react";
import type {
  TheaterMemoryTable,
  TheaterMemoryTableUpdateMode,
  TheaterSession,
  TheaterTurn,
  TheaterWorldbook,
} from "../../Service/theaterApi";
import { theaterFoley } from "./theaterFoley";
import {
  TheaterHtmlWidget,
  type ExtractedCardHtmlWidget,
  type TheaterHtmlWidgetSeedContext,
} from "./TheaterHtmlWidget";
import type { TheaterStatusBlock } from "./theaterRichText";
import { TheaterStatusCard } from "./renderers/theaterRenderPrimitives";
import { TheaterMemoryDockView } from "./TheaterMemoryLedgerPanel";

export interface TheaterStatusDockWingProps {
  activeSession: TheaterSession | null;
  displayedStageTurn: TheaterTurn | null;
  resolvedDockTab: "ledger" | "grimoire" | "card_html";
  hasMemoryLedgerContent: boolean;
  frontispieceStatusBlocks: TheaterStatusBlock[];
  statusWidgets: ExtractedCardHtmlWidget[];
  dockedStatusIframeActive: boolean;
  hasStatusDossierContent: boolean;
  dockReloadCount: number;
  savingMemoryTables: boolean;
  refreshingMemoryTables: boolean;
  widgetSeedContext: TheaterHtmlWidgetSeedContext;
  onSelectDockTab: (tab: "ledger" | "grimoire" | "card_html") => void;
  onSetLeftDossierView: (view: "grimoire" | "card_html") => void;
  onIncrementDockReload: () => void;
  onOpenWideWidgetModal: () => void;
  onToggleStatusDock: () => void;
  onUpdateMemoryTables: (opts: {
    tables?: TheaterMemoryTable[];
    enabled?: boolean;
    autoExtract?: boolean;
    updateMode?: TheaterMemoryTableUpdateMode;
    initDefault?: boolean;
    upgradeTemplate?: boolean;
  }) => Promise<void>;
  onRefreshMemoryTables: () => Promise<void>;
  onOpenFullLedgerEditor: () => void;
  onUpdateStatData: (nextStat: Record<string, unknown>, merge: boolean) => void;
  onSetMessage: (mid: number, msg: string, sid?: number) => void;
  onCreateMessages: (messages: Array<{ role: "user" | "assistant"; message: string }>) => void;
  onSendText: (text: string) => void;
  onSetInput: (txt: string) => void;
  onNotice: (msg: string) => void;
  onFallbackToGrimoire: () => void;
  onSessionUpdated: (nextSession: TheaterSession) => void;
  onWorldbooksUpdated: (nextWorldbooks: TheaterWorldbook[]) => void;
  onGlobalVarsUpdated: (nextGlobalVars: Record<string, string>) => void;
  onTriggerContinue: () => void;
}

/**
 * Layer 3 Right Dockable World Ledger / Card HUD / Status Wing.
 */
export const TheaterStatusDockWing = React.memo(function TheaterStatusDockWing({
  activeSession,
  displayedStageTurn,
  resolvedDockTab,
  hasMemoryLedgerContent,
  frontispieceStatusBlocks,
  statusWidgets,
  dockedStatusIframeActive,
  hasStatusDossierContent,
  dockReloadCount,
  savingMemoryTables,
  refreshingMemoryTables,
  widgetSeedContext,
  onSelectDockTab,
  onSetLeftDossierView,
  onIncrementDockReload,
  onOpenWideWidgetModal,
  onToggleStatusDock,
  onUpdateMemoryTables,
  onRefreshMemoryTables,
  onOpenFullLedgerEditor,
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
  onTriggerContinue,
}: TheaterStatusDockWingProps) {
  return (
    <aside
      aria-label="卡内仪表盘与世界账簿翼栏"
      className="theater-folio-dock theater-subpanel flex flex-col min-h-0 overflow-hidden"
    >
      <div className="flex shrink-0 items-center justify-between gap-2 border-b border-[#C5A265]/30 px-3 py-2 text-[11px]">
        <div className="flex min-w-0 items-center gap-1.5 font-semibold">
          <span className="text-[#B08A4E]">✦</span>
          <span className="truncate">
            {resolvedDockTab === "ledger"
              ? "世界账簿"
              : resolvedDockTab === "card_html"
                ? statusWidgets[0]?.name || "卡内面板"
                : "状态档案"}
          </span>
        </div>
        <div className="flex shrink-0 items-center gap-1 text-[10px]">
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
              onSelectDockTab("ledger");
            }}
            className={`rounded border px-1.5 py-0.5 cursor-pointer ${
              resolvedDockTab === "ledger"
                ? "border-[#9E3B49]/65 bg-[#9E3B49] text-[#FDF8EE] font-medium"
                : "border-[#C5A265]/40 hover:border-[#A88652]"
            }`}
            title="查看与编辑六表世界账簿（场景 / 地图 / 人物衣装与状态 / 背包物品 / 约定 / 事件）"
          >
            账簿
            {hasMemoryLedgerContent && (activeSession?.memoryTables?.length ?? 0) > 0
              ? `·${(activeSession?.memoryTables ?? []).reduce((a, t) => a + t.rows.length, 0)}`
              : ""}
          </button>
          {frontispieceStatusBlocks.length > 0 && (
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                onSelectDockTab("grimoire");
              }}
              className={`rounded border px-1.5 py-0.5 cursor-pointer ${
                resolvedDockTab === "grimoire"
                  ? "border-[#9E3B49]/65 bg-[#9E3B49] text-[#FDF8EE] font-medium"
                  : "border-[#C5A265]/40 hover:border-[#A88652]"
              }`}
              title="查看 MVU / 文本状态档案"
            >
              状态
            </button>
          )}
          {statusWidgets.length > 0 && (
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                onSelectDockTab("card_html");
                onSetLeftDossierView("card_html");
              }}
              className={`rounded border px-1.5 py-0.5 cursor-pointer ${
                resolvedDockTab === "card_html"
                  ? "border-[#38487E]/65 bg-[#38487E] text-[#FDF8EE] font-medium"
                  : "border-[#C5A265]/40 hover:border-[#A88652]"
              }`}
              title="查看角色卡原版 HTML/JS 仪表盘"
            >
              原版
            </button>
          )}
          {dockedStatusIframeActive && (
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                onIncrementDockReload();
              }}
              className="rounded border border-[#C5A265]/40 px-1.5 py-0.5 hover:border-[#A88652] cursor-pointer"
              title="重载侧翼面板"
            >
              ↻
            </button>
          )}
          {hasStatusDossierContent && resolvedDockTab !== "ledger" && (
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("brass");
                onOpenWideWidgetModal();
              }}
              className="rounded border border-[#C5A265]/40 px-1.5 py-0.5 hover:border-[#A88652] cursor-pointer"
              title="宽幅弹窗查看"
            >
              ⤢
            </button>
          )}
          <button
            type="button"
            onClick={onToggleStatusDock}
            className="rounded px-1 py-0.5 opacity-80 hover:opacity-100 cursor-pointer"
            title="收起状态翼栏"
          >
            ✕
          </button>
        </div>
      </div>

      <div className="theater-scroll flex-1 min-h-0 overflow-y-auto p-2.5">
        {resolvedDockTab === "ledger" ? (
          <TheaterMemoryDockView
            tables={activeSession?.memoryTables ?? []}
            enabled={Boolean(activeSession?.memoryTableEnabled)}
            updateMode={activeSession?.memoryTableUpdateMode}
            busy={savingMemoryTables}
            refreshing={refreshingMemoryTables}
            onUpdate={onUpdateMemoryTables}
            onRefreshWithAi={onRefreshMemoryTables}
            onOpenFullEditor={onOpenFullLedgerEditor}
          />
        ) : dockedStatusIframeActive ? (
          <TheaterHtmlWidget
            sessionId={activeSession?.id ?? null}
            key={`dock-status-${statusWidgets[0].id}-${displayedStageTurn?.id ?? "none"}`}
            widget={statusWidgets[0]}
            seed={widgetSeedContext}
            minHeight={260}
            maxHeight={16000}
            reloadVersion={dockReloadCount}
            onUpdateStatData={onUpdateStatData}
            onSetMessage={onSetMessage}
            onCreateMessages={onCreateMessages}
            onSendText={onSendText}
            onSetInput={onSetInput}
            onNotice={onNotice}
            onFallbackToGrimoire={onFallbackToGrimoire}
            onSessionUpdated={onSessionUpdated}
            onWorldbooksUpdated={onWorldbooksUpdated}
            onGlobalVarsUpdated={onGlobalVarsUpdated}
            onTriggerContinue={onTriggerContinue}
          />
        ) : frontispieceStatusBlocks.length > 0 ? (
          <div className="space-y-2.5">
            {frontispieceStatusBlocks.map((block, bIdx) => (
              <TheaterStatusCard
                key={`dock-status-block-${displayedStageTurn?.id ?? "none"}-${bIdx}`}
                block={block}
              />
            ))}
          </div>
        ) : (
          <div className="p-3 text-center text-[11.5px] opacity-75">
            宽幅视窗已打开，关闭后自动恢复侧翼面板。
          </div>
        )}
      </div>
    </aside>
  );
});
