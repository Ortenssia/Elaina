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
  sharedStyles?: string[];
  dockedStatusIframeActive: boolean;
  hasStatusDossierContent: boolean;
  dockReloadCount: number;
  dockWidthPx?: number | null;
  mvuStaleOnCurrentTurn?: boolean;
  onResizeDockWidth?: (nextWidthPx: number | null) => void;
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
  onTriggerContinue: (overrideSession?: TheaterSession) => void;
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
  sharedStyles,
  dockedStatusIframeActive,
  hasStatusDossierContent,
  dockReloadCount,
  dockWidthPx = null,
  mvuStaleOnCurrentTurn = false,
  onResizeDockWidth,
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
  const [activeWidgetIdx, setActiveWidgetIdx] = React.useState(0);
  React.useEffect(() => {
    setActiveWidgetIdx(0);
  }, [displayedStageTurn?.id, activeSession?.id]);
  const safeWidgetIdx =
    statusWidgets.length > 0 ? Math.min(activeWidgetIdx, statusWidgets.length - 1) : 0;
  const activeStatusWidget = statusWidgets[safeWidgetIdx] ?? statusWidgets[0] ?? null;

  const handleResizePointerDown = React.useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      if (!onResizeDockWidth || e.button !== 0) return;
      e.preventDefault();
      e.stopPropagation();
      const aside = e.currentTarget.parentElement;
      const spread = aside?.parentElement;
      const startX = e.clientX;
      const startWidth = aside ? aside.getBoundingClientRect().width : dockWidthPx ?? 360;
      const maxWidth = Math.max(460, Math.min(860, Math.round((spread?.getBoundingClientRect().width ?? 1280) * 0.62)));
      const minWidth = 300;
      const prevUserSelect = document.body.style.userSelect;
      const prevCursor = document.body.style.cursor;
      document.body.style.userSelect = "none";
      document.body.style.cursor = "col-resize";

      const onMove = (ev: PointerEvent) => {
        const delta = startX - ev.clientX;
        const next = Math.round(Math.max(minWidth, Math.min(maxWidth, startWidth + delta)));
        onResizeDockWidth(next);
      };
      const onUp = () => {
        document.body.style.userSelect = prevUserSelect;
        document.body.style.cursor = prevCursor;
        window.removeEventListener("pointermove", onMove);
        window.removeEventListener("pointerup", onUp);
        window.removeEventListener("pointercancel", onUp);
      };
      window.addEventListener("pointermove", onMove);
      window.addEventListener("pointerup", onUp);
      window.addEventListener("pointercancel", onUp);
    },
    [dockWidthPx, onResizeDockWidth],
  );

  return (
    <aside
      aria-label="卡内仪表盘与世界账簿翼栏"
      className="theater-folio-dock theater-subpanel flex flex-col min-h-0 overflow-hidden"
    >
      {onResizeDockWidth && (
        <div
          role="separator"
          aria-orientation="vertical"
          aria-label="拖拽调整状态栏宽度（双击恢复默认）"
          title="拖拽调整状态栏宽度（双击恢复默认）"
          onPointerDown={handleResizePointerDown}
          onDoubleClick={() => onResizeDockWidth(null)}
          className="absolute inset-y-0 left-0 z-20 w-1.5 cursor-col-resize hover:bg-[#C5A265]/40 active:bg-[#9E3B49]/45 transition-colors"
        />
      )}
      <div className="shrink-0 border-b border-[#C5A265]/30 px-3 py-1.5 space-y-1.5">
        {/* Row 1: Full title + source badge + compact icon actions */}
        <div className="flex items-center justify-between gap-2 text-[12px]">
          <div className="flex min-w-0 items-center gap-1.5 font-semibold">
            <span className="shrink-0 text-[#B08A4E]">✦</span>
            <span className="truncate">
              {resolvedDockTab === "ledger"
                ? "剧场账簿"
                : resolvedDockTab === "card_html"
                  ? activeStatusWidget?.name || "卡内状态栏"
                  : "卡内数值档案"}
            </span>
            <span className="shrink-0 rounded px-1.5 py-[0.5px] text-[10px] font-normal opacity-75 border border-current/20">
              {resolvedDockTab === "ledger" ? "剧场通用" : "角色卡自带"}
            </span>
          </div>
          <div className="flex shrink-0 items-center gap-1 text-[11px]">
            {dockWidthPx !== null && onResizeDockWidth && (
              <button
                type="button"
                onClick={() => onResizeDockWidth(null)}
                className="rounded border border-[#C5A265]/40 px-1.5 py-0.5 text-[10px] opacity-80 hover:opacity-100 cursor-pointer"
                title="恢复默认侧栏宽度"
              >
                默认宽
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

        {/* Row 2: Segmented tabs + optional MVU stale indicator */}
        <div className="flex flex-wrap items-center justify-between gap-1.5 text-[11px]">
          <div className="flex items-center gap-1">
            {statusWidgets.length > 0 && (
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  onSelectDockTab("card_html");
                  onSetLeftDossierView("card_html");
                }}
                className={`rounded border px-2 py-0.5 cursor-pointer ${
                  resolvedDockTab === "card_html"
                    ? "border-[#38487E]/65 bg-[#38487E] text-[#FDF8EE] font-medium"
                    : "border-[#C5A265]/40 hover:border-[#A88652]"
                }`}
                title="查看角色卡自带原版 HTML/JS 状态栏"
              >
                卡内原版
              </button>
            )}
            {frontispieceStatusBlocks.length > 0 && (
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  onSelectDockTab("grimoire");
                }}
                className={`rounded border px-2 py-0.5 cursor-pointer ${
                  resolvedDockTab === "grimoire"
                    ? "border-[#9E3B49]/65 bg-[#9E3B49] text-[#FDF8EE] font-medium"
                    : "border-[#C5A265]/40 hover:border-[#A88652]"
                }`}
                title="查看本卡 MVU / 文本数值档案"
              >
                {statusWidgets.length > 0 ? "数值明细" : "卡内状态"}
              </button>
            )}
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                onSelectDockTab("ledger");
              }}
              className={`rounded border px-2 py-0.5 cursor-pointer ${
                resolvedDockTab === "ledger"
                  ? "border-[#9E3B49]/65 bg-[#9E3B49] text-[#FDF8EE] font-medium"
                  : "border-[#C5A265]/40 hover:border-[#A88652]"
              }`}
              title="剧场自带的通用六表世界账簿（无状态栏纯文卡推荐；场景 / 地图 / 衣装状态 / 背包 / 约定 / 事件）"
            >
              剧场账簿
              {hasMemoryLedgerContent && (activeSession?.memoryTables?.length ?? 0) > 0
                ? `·${(activeSession?.memoryTables ?? []).reduce((a, t) => a + t.rows.length, 0)}`
                : ""}
            </button>
          </div>
          {mvuStaleOnCurrentTurn && resolvedDockTab !== "ledger" && (
            <span
              className="rounded border border-amber-500/40 bg-amber-500/10 px-1.5 py-0.5 text-[10px] text-amber-700"
              title="本幕模型未输出 <UpdateVariable> 变量更新块，当前显示的是上一版快照；下一幕会自动提醒模型补全更新"
            >
              本幕未更新·沿用旧值
            </span>
          )}
        </div>
      </div>

      <div className="theater-scroll flex-1 min-h-0 overflow-y-auto p-2.5">
        {resolvedDockTab === "ledger" ? (
          <div className="space-y-2.5">
            {hasStatusDossierContent && !activeSession?.memoryTableEnabled && (
              <div className="grimoire-folio-pane flex items-center justify-between gap-2 px-2.5 py-2 text-[11px]">
                <span className="opacity-85">
                  当前卡已有自带状态栏，通常无需再开剧场通用账簿。
                </span>
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    onSelectDockTab(statusWidgets.length > 0 ? "card_html" : "grimoire");
                  }}
                  className="shrink-0 font-medium text-[#862D3A] hover:underline cursor-pointer"
                >
                  切回卡内状态 →
                </button>
              </div>
            )}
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
          </div>
        ) : dockedStatusIframeActive && activeStatusWidget ? (
          <div className="space-y-2">
            {statusWidgets.length > 1 && (
              <div
                role="tablist"
                aria-label="卡内状态面板切换"
                className="flex flex-wrap items-center gap-1 border-b border-[#C5A265]/28 pb-1.5 text-[11px]"
              >
                {statusWidgets.map((w, idx) => {
                  const selected = idx === safeWidgetIdx;
                  return (
                    <button
                      key={`dock-tab-${w.id}-${idx}`}
                      type="button"
                      role="tab"
                      aria-selected={selected}
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        setActiveWidgetIdx(idx);
                      }}
                      className={`max-w-[160px] truncate rounded border px-2 py-0.5 transition-colors cursor-pointer ${
                        selected
                          ? "border-[#38487E]/65 bg-[#38487E] text-[#FDF8EE] font-medium"
                          : "border-[#C5A265]/40 opacity-80 hover:opacity-100 hover:border-[#A88652]"
                      }`}
                      title={w.name || `状态面板 #${idx + 1}`}
                    >
                      {w.name || `状态面板 #${idx + 1}`}
                    </button>
                  );
                })}
              </div>
            )}
            <TheaterHtmlWidget
              sessionId={activeSession?.id ?? null}
              key={`dock-status-${activeStatusWidget.id}-${displayedStageTurn?.id ?? "none"}`}
              widget={activeStatusWidget}
              seed={widgetSeedContext}
              sharedStyles={sharedStyles}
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
          </div>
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
