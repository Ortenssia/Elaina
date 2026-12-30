import React, { useEffect, useMemo, useRef, useState } from "react";
import type { TheaterStoryNode } from "../../Service/theaterApi";
import { theaterFoley } from "./theaterFoley";
import { extractTheaterStatusBlocks } from "./theaterRichText";
import {
  buildTheaterBranchTreeLayout,
  type BranchTreeLayoutRow,
} from "./theaterBranchTreeLayout";

export interface TheaterBranchTreeProps {
  nodes: TheaterStoryNode[];
  activeLeafId?: string | null;
  currentPageNodeId?: string | null;
  busy: boolean;
  onSelectNode: (nodeId: string, followLatestDescendant: boolean) => void;
  onDeleteNode: (nodeId: string, mode?: "single" | "prune") => void;
  onForkNode?: (nodeId: string) => void | Promise<void>;
}

const ROW_HEIGHT = 86;
const LANE_WIDTH = 18;
const LEFT_PAD = 14;
const VIRTUAL_OVERSCAN = 6;
const previewCache = new WeakMap<TheaterStoryNode, string>();

function getNodePreviewText(node: TheaterStoryNode): string {
  const cached = previewCache.get(node);
  if (cached !== undefined) return cached;
  const firstBeat = node.stageTurn.beats[0];
  const prose = extractTheaterStatusBlocks(firstBeat?.displayText ?? "", "auto", false)
    .prose.replace(/@@ELAINA_(?:HTML|FOLD|BANNER)_BLOCK_\d+@@/g, " ");
  const preview = prose.replace(/\s+/g, " ").trim() || "（空白篇章）";
  previewCache.set(node, preview);
  return preview;
}

export const TheaterBranchTree = React.memo(function TheaterBranchTree({
  nodes,
  activeLeafId,
  currentPageNodeId,
  busy,
  onSelectNode,
  onDeleteNode,
  onForkNode,
}: TheaterBranchTreeProps) {
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [searchQuery, setSearchQuery] = useState("");
  const [viewMode, setViewMode] = useState<"all" | "forks">("all");
  const [showRerollDrafts, setShowRerollDrafts] = useState(false);
  const [expandedDraftGroupKeys, setExpandedDraftGroupKeys] = useState<Set<string>>(() => new Set());
  const [highlightedNodeId, setHighlightedNodeId] = useState<string | null>(null);
  const [forkCycleIdx, setForkCycleIdx] = useState(-1);
  const scrollContainerRef = useRef<HTMLDivElement | null>(null);
  const highlightTimerRef = useRef<number | null>(null);
  const pendingScrollNodeIdRef = useRef<string | null>(null);
  const [scrollTop, setScrollTop] = useState(0);
  const [viewportHeight, setViewportHeight] = useState(640);

  useEffect(() => {
    const el = scrollContainerRef.current;
    if (!el) return;
    const syncHeight = () => {
      if (el.clientHeight > 0) setViewportHeight(el.clientHeight);
    };
    syncHeight();
    if (typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(syncHeight);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    return () => {
      if (highlightTimerRef.current !== null) {
        window.clearTimeout(highlightTimerRef.current);
      }
    };
  }, []);

  const layout = useMemo(
    () =>
      buildTheaterBranchTreeLayout(nodes, activeLeafId, currentPageNodeId, {
        showRerollDrafts,
        expandedDraftGroupKeys,
      }),
    [nodes, activeLeafId, currentPageNodeId, showRerollDrafts, expandedDraftGroupKeys],
  );

  const { rows, maxLane, forkPointCount, totalRerollDraftCount } = layout;

  const normalizedQuery = searchQuery.trim().toLowerCase();
  const isSearchFiltering = normalizedQuery.length > 0;
  const isForkOnlyMode = viewMode === "forks";
  const isFlatList = isSearchFiltering || isForkOnlyMode;

  const displayRows: BranchTreeLayoutRow[] = useMemo(() => {
    let filtered = rows;
    if (isForkOnlyMode) {
      filtered = filtered.filter((item) => item.isForkPoint || item.isBranchStart);
    }
    if (isSearchFiltering) {
      filtered = filtered.filter((item) => {
        const userText = (item.node.userInput ?? "").toLowerCase();
        if (userText.includes(normalizedQuery)) return true;
        return getNodePreviewText(item.node).toLowerCase().includes(normalizedQuery);
      });
    }
    if (!isFlatList) return filtered;
    return filtered.map((item, idx) => ({
      ...item,
      row: idx,
      lane: item.isBranchStart && isForkOnlyMode && !isSearchFiltering ? 1 : 0,
      parentRow: null,
      parentLane: null,
    }));
  }, [rows, isForkOnlyMode, isSearchFiltering, isFlatList, normalizedQuery]);

  const currentPageRowIdx = useMemo(
    () => displayRows.findIndex((r) => r.isCurrentPage),
    [displayRows],
  );

  const forkPointRows = useMemo(
    () => displayRows.filter((r) => r.isForkPoint),
    [displayRows],
  );

  const flashHighlightNode = (nodeId: string) => {
    setHighlightedNodeId(nodeId);
    if (highlightTimerRef.current !== null) {
      window.clearTimeout(highlightTimerRef.current);
    }
    highlightTimerRef.current = window.setTimeout(() => {
      setHighlightedNodeId((prev) => (prev === nodeId ? null : prev));
      highlightTimerRef.current = null;
    }, 1800);
  };

  const scrollToRowIndex = (rowIdx: number, highlightId?: string) => {
    const el = scrollContainerRef.current;
    if (!el || rowIdx < 0) return;
    const targetTop = Math.max(
      0,
      rowIdx * ROW_HEIGHT - Math.max(0, (el.clientHeight - ROW_HEIGHT) / 2),
    );
    el.scrollTo({ top: targetTop, behavior: "smooth" });
    if (highlightId) flashHighlightNode(highlightId);
  };

  const scrollToNodeId = (nodeId: string) => {
    const idx = displayRows.findIndex((r) => r.node.id === nodeId);
    if (idx >= 0) {
      pendingScrollNodeIdRef.current = null;
      scrollToRowIndex(idx, nodeId);
      return;
    }
    // If hidden by current filter, switch back to full tree and scroll on next render.
    pendingScrollNodeIdRef.current = nodeId;
    setViewMode("all");
    setSearchQuery("");
    flashHighlightNode(nodeId);
  };

  useEffect(() => {
    const targetId = pendingScrollNodeIdRef.current;
    if (!targetId) return;
    const idx = displayRows.findIndex((r) => r.node.id === targetId);
    if (idx < 0) return;
    pendingScrollNodeIdRef.current = null;
    scrollToRowIndex(idx, targetId);
  }, [displayRows]);

  const scrollToCurrentPage = () => {
    if (currentPageRowIdx >= 0) {
      scrollToRowIndex(currentPageRowIdx, displayRows[currentPageRowIdx].node.id);
    } else if (currentPageNodeId) {
      scrollToNodeId(currentPageNodeId);
    }
  };

  const handleJumpNextFork = () => {
    if (forkPointRows.length === 0) return;
    theaterFoley.playClick("soft");
    const nextIdx = (forkCycleIdx + 1) % forkPointRows.length;
    setForkCycleIdx(nextIdx);
    const target = forkPointRows[nextIdx];
    scrollToRowIndex(target.row, target.node.id);
  };

  const toggleDraftGroupInline = (groupKey: string) => {
    theaterFoley.playClick("soft");
    setExpandedDraftGroupKeys((prev) => {
      const next = new Set(prev);
      if (next.has(groupKey)) next.delete(groupKey);
      else next.add(groupKey);
      return next;
    });
  };

  // Reset scroll to top whenever search keyword or viewMode changes
  useEffect(() => {
    const el = scrollContainerRef.current;
    if (!el) return;
    el.scrollTop = 0;
    setScrollTop(0);
    setForkCycleIdx(-1);
  }, [normalizedQuery, viewMode]);

  // Auto-scroll to the active page on mount and smoothly follow currentPageNodeId changes while open
  const didInitialScrollRef = useRef(false);
  const lastScrolledPageNodeIdRef = useRef<string | null>(null);
  useEffect(() => {
    if (isFlatList || !currentPageNodeId || currentPageRowIdx < 0) return;
    if (lastScrolledPageNodeIdRef.current === currentPageNodeId) return;
    const el = scrollContainerRef.current;
    if (!el) return;
    const isInitial = !didInitialScrollRef.current;
    didInitialScrollRef.current = true;
    lastScrolledPageNodeIdRef.current = currentPageNodeId;
    const targetTop = Math.max(
      0,
      currentPageRowIdx * ROW_HEIGHT - Math.max(0, (el.clientHeight - ROW_HEIGHT) / 2),
    );
    if (isInitial) {
      el.scrollTop = targetTop;
      setScrollTop(targetTop);
    } else {
      el.scrollTo({ top: targetTop, behavior: "smooth" });
    }
  }, [currentPageNodeId, currentPageRowIdx, isFlatList]);

  const effectiveMaxLane = isFlatList ? (isForkOnlyMode && !isSearchFiltering ? 1 : 0) : Math.min(maxLane, 6);
  const graphWidth = LEFT_PAD * 2 + effectiveMaxLane * LANE_WIDTH + 10;
  const totalHeight = displayRows.length * ROW_HEIGHT;
  const startRow = Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - VIRTUAL_OVERSCAN);
  const endRow = Math.min(
    displayRows.length,
    Math.ceil((scrollTop + viewportHeight) / ROW_HEIGHT) + VIRTUAL_OVERSCAN,
  );
  const visibleRows = useMemo(
    () => displayRows.slice(startRow, endRow),
    [displayRows, startRow, endRow],
  );
  const visibleEdges = useMemo(
    () =>
      isFlatList
        ? []
        : displayRows.filter(
            (item) =>
              item.parentRow !== null &&
              item.parentLane !== null &&
              item.row >= startRow &&
              item.parentRow <= endRow,
          ),
    [displayRows, isFlatList, startRow, endRow],
  );

  if (rows.length === 0) {
    return (
      <div className="py-10 text-center font-serif text-xs text-[var(--th-ink-muted,#7A6A5B)]">
        尚无旅途分支节点
      </div>
    );
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      {/* Row 1: Search & Locate Current Page */}
      <div className="mb-1.5 flex items-center gap-2">
        <div className="relative flex-1 min-w-0">
          <input
            type="text"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape" && searchQuery) {
                e.preventDefault();
                e.stopPropagation();
                setSearchQuery("");
              }
            }}
            placeholder="检索分支节点（玩家输入或正文摘要…）"
            aria-label="检索分支节点"
            className="grimoire-ledger-input h-7 !w-full !rounded-md !px-2.5 !pr-7 !py-1 !text-[11.5px]"
          />
          {searchQuery && (
            <button
              type="button"
              onClick={() => setSearchQuery("")}
              aria-label="清空分支检索"
              title="清空检索"
              className="absolute right-1.5 top-1/2 -translate-y-1/2 rounded px-1 text-[11px] text-[var(--th-ink-muted,#8E7B68)] hover:text-[var(--th-ink-primary,#2F231D)] cursor-pointer"
            >
              ✕
            </button>
          )}
        </div>
        <button
          type="button"
          onClick={() => {
            theaterFoley.playClick("soft");
            scrollToCurrentPage();
          }}
          className="shrink-0 rounded-full border border-[var(--th-border-strong,#C5A265)]/65 bg-[var(--th-bg-elevated,#FBF6EA)] px-2.5 py-0.5 text-[10.5px] font-medium text-[var(--th-accent,#7A2A34)] hover:bg-[var(--th-bg-hover,#F2E4D3)] cursor-pointer"
        >
          定位当前页
        </button>
      </div>

      {/* Row 2: True Fork Filter, Fork Jump Cycler, and Reroll Draft Visibility Toggle */}
      <div className="mb-1.5 flex flex-wrap items-center gap-1.5 text-[10.5px]">
        <div className="inline-flex rounded-full border border-[var(--th-border,#C5A265)]/60 bg-[var(--th-bg-subtle,#F2E9D8)] p-0.5">
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
              setViewMode("all");
            }}
            className={`rounded-full px-2 py-0.5 transition-colors cursor-pointer ${
              viewMode === "all"
                ? "bg-[var(--th-accent,#9E3B49)] text-[var(--th-accent-ink,#FFFDF8)] font-medium"
                : "text-[var(--th-ink-secondary,#6E5B4C)] hover:text-[var(--th-ink-primary,#2F231D)]"
            }`}
          >
            剧情脉络
          </button>
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
              setViewMode("forks");
            }}
            className={`rounded-full px-2 py-0.5 transition-colors cursor-pointer ${
              viewMode === "forks"
                ? "bg-[var(--th-accent,#9E3B49)] text-[var(--th-accent-ink,#FFFDF8)] font-medium"
                : "text-[var(--th-ink-secondary,#6E5B4C)] hover:text-[var(--th-ink-primary,#2F231D)]"
            }`}
            title="只显示真正产生多条剧情走向的分叉点及其支线起点（不含普通重演废稿）"
          >
            ⑂ 仅看分叉点 ({forkPointCount})
          </button>
        </div>

        {forkPointRows.length > 0 && (
          <button
            type="button"
            onClick={handleJumpNextFork}
            className="rounded-full border border-amber-500/45 bg-amber-500/12 px-2 py-0.5 font-medium text-amber-700 dark:text-amber-300 hover:bg-amber-500/20 cursor-pointer"
            title="逐个定位并高亮剧情分叉点"
          >
            {forkCycleIdx >= 0
              ? `定位分叉 ${forkCycleIdx + 1}/${forkPointRows.length}`
              : "定位分叉点"}
          </button>
        )}

        {totalRerollDraftCount > 0 && (
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
              setShowRerollDrafts((v) => !v);
            }}
            className={`ml-auto rounded-full border px-2 py-0.5 transition-colors cursor-pointer ${
              showRerollDrafts
                ? "border-[var(--th-accent,#9E3B49)]/55 bg-[var(--th-accent-soft,rgba(158,59,73,0.12))] text-[var(--th-accent,#8C2F3E)] font-medium"
                : "border-[var(--th-border,#C5A265)]/55 bg-[var(--th-bg-elevated,#FAF4E8)] text-[var(--th-ink-muted,#7D684A)] hover:text-[var(--th-ink-primary,#2F231D)]"
            }`}
            title="重演（Swipe）生成的未继续草稿默认折叠，避免把单次重演误看成分叉点"
          >
            {showRerollDrafts
              ? `隐藏重演稿 (${totalRerollDraftCount})`
              : `重演稿已折叠 (${totalRerollDraftCount})`}
          </button>
        )}
      </div>

      {/* Row 3: Concise Status Summary */}
      <div className="mb-1.5 flex items-center justify-between gap-2 text-[11px] text-[var(--th-ink-muted,#7D684A)]">
        <span>
          {isSearchFiltering
            ? `匹配 ${displayRows.length} / ${rows.length} 个节点`
            : isForkOnlyMode
              ? forkPointCount > 0
                ? `共 ${forkPointCount} 处剧情分叉点（${displayRows.length} 个关键节点）`
                : "当前篇章尚无真正分叉点"
              : currentPageRowIdx >= 0
                ? `共 ${rows.length} 幕 · ${forkPointCount} 处分叉（当前第 ${displayRows[currentPageRowIdx].depth + 1} 幕）`
                : `共 ${rows.length} 幕 · ${forkPointCount} 处分叉`}
        </span>
      </div>

      <div
        ref={scrollContainerRef}
        onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
        className="relative flex-1 overflow-y-auto overflow-x-hidden pr-1"
      >
        {displayRows.length === 0 ? (
          <div className="py-10 text-center font-serif text-xs text-[var(--th-ink-muted,#7A6A5B)] space-y-1.5">
            {isSearchFiltering ? (
              <div>没有匹配「{searchQuery.trim()}」的分支节点</div>
            ) : (
              <>
                <div>当前篇章尚无真正剧情分叉点</div>
                <div className="text-[11px] opacity-80">
                  {totalRerollDraftCount > 0
                    ? `已自动折叠 ${totalRerollDraftCount} 份重演草稿；在任意幕点「从此续写」并输入新行动即可创建分叉。`
                    : "在任意历史幕点「从此续写」并输入新行动，即可产生可追踪的剧情分叉。"}
                </div>
              </>
            )}
          </div>
        ) : (
          <div className="relative" style={{ height: `${totalHeight}px` }}>
            {/* SVG Botanical Branch Connectors */}
            <svg
              aria-hidden="true"
              width={graphWidth}
              height={totalHeight}
              className="pointer-events-none absolute left-0 top-0"
            >
              {visibleEdges.map((item) => {
                if (item.parentRow === null || item.parentLane === null) return null;
                const x1 = LEFT_PAD + Math.min(item.parentLane, 6) * LANE_WIDTH;
                const y1 = item.parentRow * ROW_HEIGHT + ROW_HEIGHT * 0.5;
                const x2 = LEFT_PAD + Math.min(item.lane, 6) * LANE_WIDTH;
                const y2 = item.row * ROW_HEIGHT + ROW_HEIGHT * 0.5;
                const midY = y1 + (y2 - y1) * 0.55;
                const d = `M ${x1} ${y1} C ${x1} ${midY}, ${x2} ${midY}, ${x2} ${y2}`;
                return (
                  <path
                    key={`edge-${item.node.id}`}
                    d={d}
                    fill="none"
                    stroke={
                      item.onActivePath
                        ? "var(--th-accent, var(--card-accent, #9E3B49))"
                        : item.isRerollDraft
                          ? "rgba(148, 138, 128, 0.36)"
                          : "rgba(217, 155, 67, 0.65)"
                    }
                    strokeWidth={item.onActivePath ? 2 : item.isRerollDraft ? 1.1 : 1.5}
                    strokeDasharray={item.onActivePath ? undefined : item.isRerollDraft ? "2 3" : "4 3"}
                  />
                );
              })}

              {visibleRows.map((item) => {
                const cx = LEFT_PAD + Math.min(item.lane, 6) * LANE_WIDTH;
                const cy = item.row * ROW_HEIGHT + ROW_HEIGHT * 0.5;
                if (item.isCurrentPage) {
                  return (
                    <g key={`dot-${item.node.id}`}>
                      <circle
                        cx={cx}
                        cy={cy}
                        r={6.8}
                        fill="var(--th-bg-surface, var(--card-surface, #FAF5EA))"
                        stroke="var(--th-accent, var(--card-accent, #9E3B49))"
                        strokeWidth={1.8}
                      />
                      <polygon
                        points={`${cx},${cy - 3.6} ${cx + 3.6},${cy} ${cx},${cy + 3.6} ${cx - 3.6},${cy}`}
                        fill="var(--th-accent, var(--card-accent, #9E3B49))"
                      />
                    </g>
                  );
                }
                if (item.isForkPoint) {
                  return (
                    <g key={`dot-${item.node.id}`}>
                      <circle
                        cx={cx}
                        cy={cy}
                        r={6.2}
                        fill="var(--th-bg-surface, var(--card-surface, #FAF5EA))"
                        stroke="#D99B43"
                        strokeWidth={1.8}
                      />
                      <circle cx={cx} cy={cy} r={2.8} fill="#D99B43" />
                    </g>
                  );
                }
                return (
                  <circle
                    key={`dot-${item.node.id}`}
                    cx={cx}
                    cy={cy}
                    r={item.isRerollDraft ? 2.8 : item.onActivePath ? 4 : 3.5}
                    fill={
                      item.onActivePath
                        ? "var(--th-accent, var(--card-accent, #9E3B49))"
                        : "var(--th-bg-surface, var(--card-surface, #FAF5EA))"
                    }
                    stroke={
                      item.onActivePath
                        ? "var(--th-bg-elevated, #F7ECD8)"
                        : item.isRerollDraft
                          ? "rgba(148, 138, 128, 0.7)"
                          : "#D99B43"
                    }
                    strokeWidth={1.4}
                  />
                );
              })}
            </svg>

            {/* Interactive Node Cards (virtualized window) */}
            {visibleRows.map((item) => {
              const previewText = getNodePreviewText(item.node);
              const isConfirmingDelete = confirmDeleteId === item.node.id;
              const isFlashing = highlightedNodeId === item.node.id;
              const isGroupExpanded =
                showRerollDrafts || expandedDraftGroupKeys.has(item.draftGroupKey);

              return (
                <div
                  key={item.node.id}
                  style={{
                    position: "absolute",
                    top: `${item.row * ROW_HEIGHT}px`,
                    left: 0,
                    right: 0,
                    height: `${ROW_HEIGHT}px`,
                    paddingLeft: `${graphWidth + 6}px`,
                  }}
                  className="flex items-center"
                >
                  <div
                    onClick={() => {
                      if (busy) return;
                      theaterFoley.playPageTurn("forward");
                      onSelectNode(item.node.id, true);
                    }}
                    className={`group w-full rounded-xl border px-3 py-2 transition-all cursor-pointer ${
                      isFlashing
                        ? "ring-2 ring-amber-400/80 border-amber-500/80 bg-[var(--th-bg-surface,#FBF7EE)]"
                        : item.isCurrentPage
                          ? "bg-[var(--th-bg-surface,#FBF7EE)] border-[var(--th-accent,#9E3B49)]/70 shadow-[inset_3px_0_0_var(--th-accent,#9E3B49)]"
                          : item.isForkPoint
                            ? "bg-[var(--th-bg-surface,#FAF4E8)] border-amber-500/55 shadow-[inset_3px_0_0_#D99B43] hover:bg-[var(--th-bg-hover,#FBF7EE)]"
                            : item.isRerollDraft
                              ? "bg-[var(--th-bg-subtle,#F2E9D8)]/60 border-[var(--th-border,#C5A265)]/30 opacity-80 hover:opacity-100"
                              : item.onActivePath
                                ? "bg-[var(--th-bg-surface,#FAF4E8)] border-[var(--th-border,#C5A265)]/52 hover:bg-[var(--th-bg-hover,#FBF7EE)]"
                                : "bg-[var(--th-bg-subtle,#F2E9D8)]/75 border-[var(--th-border,#C5A265)]/35 hover:bg-[var(--th-bg-hover,#FAF4E8)]"
                    }`}
                  >
                    <div className="flex items-center justify-between gap-2 text-[10.5px]">
                      <div className="flex items-center gap-1.5 min-w-0 overflow-hidden">
                        <span
                          className={`shrink-0 font-mono font-semibold ${
                            item.isCurrentPage
                              ? "text-[var(--th-accent,#8C2F3E)]"
                              : item.isForkPoint
                                ? "text-amber-700 dark:text-amber-300"
                                : "text-[var(--th-ink-secondary,#8E6F42)]"
                          }`}
                        >
                          第 {item.depth + 1} 幕
                        </span>

                        {item.isForkPoint && (
                          <span
                            className="shrink-0 rounded bg-amber-500/18 border border-amber-500/45 px-1.5 py-0 text-[9.5px] font-semibold text-amber-800 dark:text-amber-200"
                            title={`此处产生了 ${item.forkBranchCount} 条不同剧情支线`}
                          >
                            ⑂ 分叉点 · {item.forkBranchCount}线
                          </span>
                        )}

                        {item.isBranchStart && (
                          <span className="shrink-0 rounded bg-[var(--th-accent-soft,rgba(158,59,73,0.12))] border border-[var(--th-accent,#9E3B49)]/35 px-1.5 py-0 text-[9.5px] font-medium text-[var(--th-accent,#8C2F3E)]">
                            支线 {item.branchIndex}/{item.branchCount}
                          </span>
                        )}

                        {item.isBranchStart &&
                          !item.onActivePath &&
                          item.forkedFromNodeId &&
                          item.forkedFromDepth !== null && (
                            <button
                              type="button"
                              onClick={(e) => {
                                e.stopPropagation();
                                theaterFoley.playClick("soft");
                                scrollToNodeId(item.forkedFromNodeId!);
                              }}
                              className="shrink-0 rounded border border-amber-500/35 bg-amber-500/10 px-1.5 py-0 text-[9.5px] text-amber-700 dark:text-amber-300 hover:bg-amber-500/20 cursor-pointer"
                              title={`点击定位到第 ${item.forkedFromDepth + 1} 幕分叉点`}
                            >
                              自第{item.forkedFromDepth + 1}幕分叉
                            </button>
                          )}

                        {item.isRerollDraft ? (
                          <span className="shrink-0 rounded bg-[var(--th-bg-elevated,#EFE5D2)] border border-[var(--th-border,#C5A265)]/40 px-1.5 py-0 text-[9.5px] text-[var(--th-ink-muted,#7A5628)]">
                            重演稿 {item.draftIndex + 1}/{item.draftCount}
                          </span>
                        ) : item.foldedDraftCount > 0 ? (
                          <button
                            type="button"
                            onClick={(e) => {
                              e.stopPropagation();
                              toggleDraftGroupInline(item.draftGroupKey);
                            }}
                            className="shrink-0 rounded bg-[var(--th-bg-elevated,#EFE5D2)] border border-[var(--th-border,#C5A265)]/45 px-1.5 py-0 text-[9.5px] text-[var(--th-ink-muted,#7A5628)] hover:border-[var(--th-accent,#9E3B49)]/50 hover:text-[var(--th-ink-primary,#2F231D)] cursor-pointer"
                            title={
                              isGroupExpanded
                                ? "点击收起本幕的重演草稿"
                                : `本幕有 ${item.foldedDraftCount} 份重演草稿已折叠，点击展开查看或清理`
                            }
                          >
                            {isGroupExpanded
                              ? `收起 ${item.foldedDraftCount} 稿`
                              : `+${item.foldedDraftCount} 重演稿`}
                          </button>
                        ) : null}

                        {item.node.userInput ? (
                          <span className="truncate text-[var(--th-ink-secondary,#6E5B4C)] italic">
                            「{item.node.userInput}」
                          </span>
                        ) : (
                          <span className="shrink-0 text-[var(--th-ink-muted,#8A7662)]">开场</span>
                        )}
                      </div>

                      {/* Subtle Node Actions */}
                      <div
                        className="flex items-center gap-2 shrink-0 opacity-75 group-hover:opacity-100"
                        onClick={(e) => e.stopPropagation()}
                      >
                        {isConfirmingDelete ? (
                          <>
                            {item.hasChildren && (
                              <button
                                type="button"
                                disabled={busy}
                                onClick={() => {
                                  setConfirmDeleteId(null);
                                  onDeleteNode(item.node.id, "single");
                                }}
                                className="text-[#38487E] dark:text-sky-300 font-semibold hover:underline cursor-pointer"
                                title="只删除此节点本身，保留其后续子节点"
                              >
                                仅删此章
                              </button>
                            )}
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => {
                                setConfirmDeleteId(null);
                                onDeleteNode(item.node.id, "prune");
                              }}
                              className="text-[var(--th-danger,#9E3B49)] font-semibold hover:underline cursor-pointer"
                            >
                              {item.hasChildren ? "剪除分支" : "确认删除"}
                            </button>
                            <button
                              type="button"
                              onClick={() => setConfirmDeleteId(null)}
                              className="text-[var(--th-ink-muted,#7A6A5B)] hover:text-[var(--th-ink-primary,#2F231D)] cursor-pointer"
                            >
                              取消
                            </button>
                          </>
                        ) : (
                          <>
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => {
                                theaterFoley.playClick("brass");
                                onSelectNode(item.node.id, false);
                              }}
                              className="text-[#38487E] dark:text-sky-300 hover:underline cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed"
                              title="定位到此页作为分支起点，下一句输入将由此分岔"
                            >
                              从此续写
                            </button>
                            {onForkNode && (
                              <button
                                type="button"
                                disabled={busy}
                                onClick={() => {
                                  theaterFoley.playClick("brass");
                                  void onForkNode(item.node.id);
                                }}
                                className="text-[var(--th-ink-secondary,#7A5628)] hover:text-[var(--th-ink-primary,#5B3C14)] hover:underline cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed"
                                title="将根节点至此节点另存为独立新篇章"
                              >
                                分叉建档
                              </button>
                            )}
                            {nodes.length > 1 && (
                              <button
                                type="button"
                                disabled={busy}
                                onClick={() => {
                                  theaterFoley.playClick("soft");
                                  setConfirmDeleteId(item.node.id);
                                }}
                                className="text-[var(--th-ink-muted,#8E7A69)] hover:text-[var(--th-danger,#9E3B49)] cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed"
                                title="剪除此节点及其子分支"
                              >
                                剪枝
                              </button>
                            )}
                          </>
                        )}
                      </div>
                    </div>

                    <p className="mt-1 font-serif text-[12px] text-[var(--th-ink-primary,#3B2E26)] truncate">
                      {previewText}
                    </p>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
});
