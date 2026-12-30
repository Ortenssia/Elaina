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

const NORMAL_ROW_HEIGHT = 76;
const FORK_ROW_HEIGHT = 114;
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

/**
 * Clean Git-graph style elbow connector:
 * - Same lane: crisp vertical line.
 * - Branching to another lane: smooth short elbow out of parent within 18px onto child's lane,
 *   then straight vertical track down child's lane so lane 0's spine is NEVER overlapped by dashes.
 */
function buildBranchEdgePath(x1: number, y1: number, x2: number, y2: number): string {
  if (Math.abs(x1 - x2) < 0.5) {
    return `M ${x1} ${y1} L ${x2} ${y2}`;
  }
  const elbowDy = Math.min(20, Math.max(10, (y2 - y1) * 0.45));
  const yElbow = y1 + elbowDy;
  const dir = x2 > x1 ? 1 : -1;
  const r = Math.min(8, Math.abs(x2 - x1) * 0.5, elbowDy * 0.5);
  return [
    `M ${x1} ${y1}`,
    `L ${x1} ${yElbow - r}`,
    `Q ${x1} ${yElbow}, ${x1 + dir * r} ${yElbow}`,
    `L ${x2 - dir * r} ${yElbow}`,
    `Q ${x2} ${yElbow}, ${x2} ${yElbow + r}`,
    `L ${x2} ${y2}`,
  ].join(" ");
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
  const [expandedDraftGroupKeys, setExpandedDraftGroupKeys] = useState<Set<string>>(
    () => new Set(),
  );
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
  const isForkOnlyMode = viewMode === "forks" && !isSearchFiltering;

  const displayRows: BranchTreeLayoutRow[] = useMemo(() => {
    if (!isSearchFiltering) return rows;
    return rows
      .filter((item) => {
        const userText = (item.node.userInput ?? "").toLowerCase();
        if (userText.includes(normalizedQuery)) return true;
        return getNodePreviewText(item.node).toLowerCase().includes(normalizedQuery);
      })
      .map((item, idx) => ({
        ...item,
        row: idx,
        lane: 0,
        parentRow: null,
        parentLane: null,
      }));
  }, [rows, isSearchFiltering, normalizedQuery]);

  const forkPointRows = useMemo(
    () => displayRows.filter((r) => r.isForkPoint),
    [displayRows],
  );

  // Prefix-sum vertical geometry so normal rows (76px) and fork-point cards (114px) virtualize smoothly.
  const { rowTops, rowHeights, totalHeight } = useMemo(() => {
    const tops: number[] = new Array(displayRows.length);
    const heights: number[] = new Array(displayRows.length);
    let y = 0;
    for (let i = 0; i < displayRows.length; i += 1) {
      tops[i] = y;
      const h = displayRows[i].isForkPoint ? FORK_ROW_HEIGHT : NORMAL_ROW_HEIGHT;
      heights[i] = h;
      y += h;
    }
    return { rowTops: tops, rowHeights: heights, totalHeight: y };
  }, [displayRows]);

  const currentPageRowIdx = useMemo(
    () => displayRows.findIndex((r) => r.isCurrentPage),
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
    if (!el || rowIdx < 0 || rowIdx >= rowTops.length) return;
    const targetTop = Math.max(
      0,
      rowTops[rowIdx] - Math.max(0, (el.clientHeight - rowHeights[rowIdx]) / 2),
    );
    el.scrollTo({ top: targetTop, behavior: "smooth" });
    if (highlightId) flashHighlightNode(highlightId);
  };

  const scrollToNodeId = (nodeId: string) => {
    if (!isForkOnlyMode) {
      const idx = displayRows.findIndex((r) => r.node.id === nodeId);
      if (idx >= 0) {
        pendingScrollNodeIdRef.current = null;
        scrollToRowIndex(idx, nodeId);
        return;
      }
    }
    pendingScrollNodeIdRef.current = nodeId;
    setViewMode("all");
    setSearchQuery("");
    flashHighlightNode(nodeId);
  };

  useEffect(() => {
    if (isForkOnlyMode) return;
    const targetId = pendingScrollNodeIdRef.current;
    if (!targetId) return;
    const idx = displayRows.findIndex((r) => r.node.id === targetId);
    if (idx < 0) return;
    pendingScrollNodeIdRef.current = null;
    scrollToRowIndex(idx, targetId);
  }, [displayRows, isForkOnlyMode]);

  const scrollToCurrentPage = () => {
    if (!isForkOnlyMode && currentPageRowIdx >= 0) {
      scrollToRowIndex(currentPageRowIdx, displayRows[currentPageRowIdx].node.id);
    } else if (currentPageNodeId) {
      scrollToNodeId(currentPageNodeId);
    }
  };

  const handleJumpNextFork = () => {
    if (forkPointRows.length === 0) return;
    theaterFoley.playClick("soft");
    if (isForkOnlyMode) {
      setViewMode("all");
      const target = forkPointRows[0];
      pendingScrollNodeIdRef.current = target.node.id;
      setForkCycleIdx(0);
      return;
    }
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

  useEffect(() => {
    const el = scrollContainerRef.current;
    if (!el) return;
    el.scrollTop = 0;
    setScrollTop(0);
    setForkCycleIdx(-1);
  }, [normalizedQuery, viewMode]);

  // Auto-scroll to active page on initial mount and when currentPageNodeId changes in timeline view.
  const didInitialScrollRef = useRef(false);
  const lastScrolledPageNodeIdRef = useRef<string | null>(null);
  useEffect(() => {
    if (isSearchFiltering || isForkOnlyMode || !currentPageNodeId || currentPageRowIdx < 0) return;
    if (lastScrolledPageNodeIdRef.current === currentPageNodeId) return;
    const el = scrollContainerRef.current;
    if (!el) return;
    const isInitial = !didInitialScrollRef.current;
    didInitialScrollRef.current = true;
    lastScrolledPageNodeIdRef.current = currentPageNodeId;
    const targetTop = Math.max(
      0,
      rowTops[currentPageRowIdx] - Math.max(0, (el.clientHeight - rowHeights[currentPageRowIdx]) / 2),
    );
    if (isInitial) {
      el.scrollTop = targetTop;
      setScrollTop(targetTop);
    } else {
      el.scrollTo({ top: targetTop, behavior: "smooth" });
    }
  }, [currentPageNodeId, currentPageRowIdx, isSearchFiltering, isForkOnlyMode, rowTops, rowHeights]);

  // Compute virtualized visible window using binary search on rowTops.
  const { startRow, endRow } = useMemo(() => {
    if (displayRows.length === 0) return { startRow: 0, endRow: 0 };
    const topBound = Math.max(0, scrollTop);
    const bottomBound = scrollTop + viewportHeight;
    let lo = 0;
    let hi = displayRows.length - 1;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (rowTops[mid] + rowHeights[mid] < topBound) lo = mid + 1;
      else hi = mid;
    }
    const start = Math.max(0, lo - VIRTUAL_OVERSCAN);
    let end = lo;
    while (end < displayRows.length && rowTops[end] <= bottomBound) {
      end += 1;
    }
    return { startRow: start, endRow: Math.min(displayRows.length, end + VIRTUAL_OVERSCAN) };
  }, [displayRows.length, rowTops, rowHeights, scrollTop, viewportHeight]);

  const visibleRows = useMemo(
    () => displayRows.slice(startRow, endRow),
    [displayRows, startRow, endRow],
  );
  const visibleEdges = useMemo(
    () =>
      isSearchFiltering
        ? []
        : displayRows.filter(
            (item) =>
              item.parentRow !== null &&
              item.parentLane !== null &&
              item.row >= startRow &&
              item.parentRow <= endRow,
          ),
    [displayRows, isSearchFiltering, startRow, endRow],
  );

  const effectiveMaxLane = isSearchFiltering ? 0 : Math.min(maxLane, 6);
  const graphWidth = LEFT_PAD * 2 + effectiveMaxLane * LANE_WIDTH + 8;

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
      <div className="mb-2 flex items-center gap-2">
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
            placeholder="检索剧情（玩家输入或正文摘要…）"
            aria-label="检索分支节点"
            className="grimoire-ledger-input h-7 !w-full !rounded-md !px-2.5 !pr-7 !py-1 !text-[11.5px]"
          />
          {searchQuery && (
            <button
              type="button"
              onClick={() => setSearchQuery("")}
              aria-label="清空分支检索"
              title="清空检索"
              className="absolute right-1.5 top-1/2 -translate-y-1/2 rounded px-1 text-[11px] text-[var(--th-ink-muted)] hover:text-[var(--th-ink-primary)] cursor-pointer"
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
          className="shrink-0 rounded-full border border-[var(--th-border-strong)] bg-[var(--th-bg-elevated)] px-2.5 py-0.5 text-[11px] font-medium text-[var(--th-accent)] hover:bg-[var(--th-bg-hover)] cursor-pointer"
        >
          定位当前页
        </button>
      </div>

      {/* Row 2: View Switcher (Timeline vs Dedicated Fork Overview) + Fork Jump + Draft Toggle */}
      <div className="mb-2 flex flex-wrap items-center gap-1.5 text-[11px]">
        <div className="inline-flex rounded-full border border-[var(--th-border)] bg-[var(--th-bg-subtle)] p-0.5">
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
              setViewMode("all");
            }}
            className={`rounded-full px-2.5 py-0.5 transition-colors cursor-pointer ${
              viewMode === "all"
                ? "bg-[var(--th-accent)] text-[var(--th-accent-ink)] font-medium"
                : "text-[var(--th-ink-secondary)] hover:text-[var(--th-ink-primary)]"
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
            className={`rounded-full px-2.5 py-0.5 transition-colors cursor-pointer ${
              viewMode === "forks"
                ? "bg-[var(--th-accent)] text-[var(--th-accent-ink)] font-medium"
                : "text-[var(--th-ink-secondary)] hover:text-[var(--th-ink-primary)]"
            }`}
            title="集中查看所有显式分叉点及其各条支线（不含重演与润色再演草稿）"
          >
            ⑂ 仅看分叉点 ({forkPointCount})
          </button>
        </div>

        {forkPointRows.length > 0 && !isForkOnlyMode && (
          <button
            type="button"
            onClick={handleJumpNextFork}
            style={{
              color: "var(--th-fork-accent)",
              backgroundColor: "var(--th-fork-soft)",
              borderColor: "var(--th-fork-accent)",
            }}
            className="rounded-full border px-2.5 py-0.5 font-medium transition-opacity hover:opacity-90 cursor-pointer"
            title="逐个定位并高亮剧情分叉点"
          >
            {forkCycleIdx >= 0
              ? `定位分叉 ${forkCycleIdx + 1}/${forkPointRows.length}`
              : "定位分叉点"}
          </button>
        )}

        {totalRerollDraftCount > 0 && !isForkOnlyMode && (
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
              setShowRerollDrafts((v) => !v);
            }}
            className={`ml-auto rounded-full border px-2 py-0.5 text-[10.5px] transition-colors cursor-pointer ${
              showRerollDrafts
                ? "border-[var(--th-accent)] bg-[var(--th-accent-soft)] text-[var(--th-accent)] font-medium"
                : "border-[var(--th-border)] bg-[var(--th-bg-elevated)] text-[var(--th-ink-muted)] hover:text-[var(--th-ink-primary)]"
            }`}
            title="重演及润色再演产生的草稿默认折叠，不计入分叉点"
          >
            {showRerollDrafts
              ? `隐藏草稿 (${totalRerollDraftCount})`
              : `草稿已折叠 (${totalRerollDraftCount})`}
          </button>
        )}
      </div>

      {/* Row 3: Compact Summary */}
      <div className="mb-1.5 flex items-center justify-between gap-2 text-[11px] text-[var(--th-ink-muted)]">
        <span>
          {isSearchFiltering
            ? `匹配 ${displayRows.length} / ${rows.length} 幕`
            : isForkOnlyMode
              ? forkPointCount > 0
                ? `共 ${forkPointCount} 处剧情分叉点 · 点击下方支线即可直接切换`
                : "当前篇章暂无分叉点"
              : currentPageRowIdx >= 0
                ? `共 ${rows.length} 幕 · ${forkPointCount} 处分叉（当前第 ${displayRows[currentPageRowIdx].depth + 1} 幕）`
                : `共 ${rows.length} 幕 · ${forkPointCount} 处分叉`}
        </span>
      </div>

      {/* Body: Dedicated Fork-Point Overview OR Virtualized Timeline */}
      {isForkOnlyMode ? (
        <div
          ref={scrollContainerRef}
          className="flex-1 overflow-y-auto overflow-x-hidden pr-1 space-y-3"
        >
          {forkPointRows.length === 0 ? (
            <div className="rounded-xl border border-[var(--th-border)] bg-[var(--th-bg-subtle)]/50 px-4 py-8 text-center space-y-2">
              <div className="text-[13px] font-medium text-[var(--th-ink-primary)]">
                当前篇章暂无显式分叉点
              </div>
              <p className="text-[11.5px] leading-relaxed text-[var(--th-ink-muted)]">
                {totalRerollDraftCount > 0
                  ? `已自动忽略 ${totalRerollDraftCount} 份重演 / 润色再演草稿。只有在历史幕明确点「从此分岔」并发送新行动时，才会记录为分叉点。`
                  : "在任意历史幕点「从此分岔」并输入新行动，即可在此集中管理与切换所有剧情支线。"}
              </p>
            </div>
          ) : (
            forkPointRows.map((fp) => (
              <div
                key={`fork-overview-${fp.node.id}`}
                style={{
                  borderColor: "var(--th-fork-accent)",
                }}
                className="rounded-xl border bg-[var(--th-bg-surface)] overflow-hidden"
              >
                {/* Fork Point Header */}
                <div
                  style={{ backgroundColor: "var(--th-fork-soft)" }}
                  className="flex items-center justify-between gap-2 border-b border-[var(--th-border)] px-3 py-2"
                >
                  <div className="flex items-center gap-2 min-w-0">
                    <span
                      style={{ color: "var(--th-fork-accent)" }}
                      className="shrink-0 font-mono text-[12px] font-semibold"
                    >
                      ⑂ 第 {fp.depth + 1} 幕
                    </span>
                    <span className="text-[11px] text-[var(--th-ink-secondary)]">
                      分叉为 {fp.forkBranchCount} 条支线
                    </span>
                  </div>
                  <div className="flex items-center gap-2 shrink-0 text-[11px]">
                    <button
                      type="button"
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        scrollToNodeId(fp.node.id);
                      }}
                      className="text-[var(--th-ink-secondary)] hover:text-[var(--th-ink-primary)] hover:underline cursor-pointer"
                    >
                      在脉络中查看
                    </button>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => {
                        theaterFoley.playClick("brass");
                        onSelectNode(fp.node.id, false);
                      }}
                      className="font-medium text-[var(--th-accent)] hover:underline cursor-pointer disabled:opacity-45"
                      title="在此分叉点再开一条新支线"
                    >
                      再开新线
                    </button>
                  </div>
                </div>

                {/* Fork Point Context */}
                <div className="border-b border-[var(--th-border)]/70 px-3 py-2 text-[11.5px] text-[var(--th-ink-secondary)] font-serif truncate">
                  {getNodePreviewText(fp.node)}
                </div>

                {/* Branch List */}
                <div className="divide-y divide-[var(--th-border)]/50">
                  {fp.forkBranches.map((br) => (
                    <div
                      key={`fork-branch-${br.firstNode.id}`}
                      onClick={() => {
                        if (busy) return;
                        theaterFoley.playPageTurn("forward");
                        onSelectNode(br.firstNode.id, true);
                      }}
                      className={`px-3 py-2.5 transition-colors cursor-pointer ${
                        br.onActivePath
                          ? "bg-[var(--th-accent-soft)]"
                          : "hover:bg-[var(--th-bg-hover)]"
                      }`}
                    >
                      <div className="flex items-center justify-between gap-2 text-[11px]">
                        <div className="flex items-center gap-1.5 min-w-0">
                          <span
                            style={{
                              backgroundColor: br.onActivePath
                                ? "var(--th-accent)"
                                : "var(--th-fork-accent)",
                            }}
                            className="h-2 w-2 shrink-0 rounded-full"
                          />
                          <span className="font-semibold text-[var(--th-ink-primary)]">
                            支线 {br.branchIndex}
                          </span>
                          {br.onActivePath && (
                            <span className="rounded-full bg-[var(--th-accent)] px-1.5 py-0 text-[9.5px] font-medium text-[var(--th-accent-ink)]">
                              当前线
                            </span>
                          )}
                          <span className="text-[10.5px] text-[var(--th-ink-muted)]">
                            共 {br.chapterCount} 幕
                          </span>
                        </div>
                        <div
                          className="flex items-center gap-2 shrink-0 text-[10.5px]"
                          onClick={(e) => e.stopPropagation()}
                        >
                          <button
                            type="button"
                            disabled={busy}
                            onClick={() => {
                              theaterFoley.playPageTurn("forward");
                              onSelectNode(br.firstNode.id, true);
                            }}
                            className="font-medium text-[var(--th-accent)] hover:underline cursor-pointer disabled:opacity-45"
                          >
                            {br.onActivePath ? "查看起点" : "切到此线"}
                          </button>
                          {onForkNode && (
                            <button
                              type="button"
                              disabled={busy}
                              onClick={() => {
                                theaterFoley.playClick("brass");
                                void onForkNode(br.leafNodeId);
                              }}
                              className="text-[var(--th-ink-muted)] hover:text-[var(--th-ink-primary)] hover:underline cursor-pointer disabled:opacity-45"
                              title="将此支线另存为独立存档"
                            >
                              建档
                            </button>
                          )}
                        </div>
                      </div>
                      {br.firstNode.userInput && (
                        <div className="mt-1 truncate text-[11px] italic text-[var(--th-ink-secondary)]">
                          「{br.firstNode.userInput}」
                        </div>
                      )}
                      <div className="mt-0.5 truncate font-serif text-[11.5px] text-[var(--th-ink-muted)]">
                        {getNodePreviewText(br.firstNode)}
                      </div>
                    </div>
                  ))}
                </div>
              </div>
            ))
          )}
        </div>
      ) : (
        <div
          ref={scrollContainerRef}
          onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
          className="relative flex-1 overflow-y-auto overflow-x-hidden pr-1"
        >
          {displayRows.length === 0 ? (
            <div className="py-10 text-center font-serif text-xs text-[var(--th-ink-muted)]">
              没有匹配「{searchQuery.trim()}」的分支节点
            </div>
          ) : (
            <div className="relative" style={{ height: `${totalHeight}px` }}>
              {/* SVG Clean Git-Graph Connectors */}
              <svg
                aria-hidden="true"
                width={graphWidth}
                height={totalHeight}
                className="pointer-events-none absolute left-0 top-0"
              >
                {visibleEdges.map((item) => {
                  if (item.parentRow === null || item.parentLane === null) return null;
                  const x1 = LEFT_PAD + Math.min(item.parentLane, 6) * LANE_WIDTH;
                  const y1 = rowTops[item.parentRow] + rowHeights[item.parentRow] * 0.5;
                  const x2 = LEFT_PAD + Math.min(item.lane, 6) * LANE_WIDTH;
                  const y2 = rowTops[item.row] + rowHeights[item.row] * 0.5;
                  const d = buildBranchEdgePath(x1, y1, x2, y2);
                  return (
                    <path
                      key={`edge-${item.node.id}`}
                      d={d}
                      fill="none"
                      stroke={
                        item.onActivePath
                          ? "var(--th-accent, var(--card-accent, #9E3B49))"
                          : item.isRerollDraft
                            ? "var(--th-border-strong, rgba(148, 138, 128, 0.45))"
                            : "var(--th-fork-accent, #D99B43)"
                      }
                      strokeOpacity={item.onActivePath ? 0.92 : item.isRerollDraft ? 0.45 : 0.72}
                      strokeWidth={item.onActivePath ? 2 : item.isRerollDraft ? 1.15 : 1.5}
                      strokeDasharray={
                        item.onActivePath ? undefined : item.isRerollDraft ? "2 3" : "4 3"
                      }
                    />
                  );
                })}

                {visibleRows.map((item) => {
                  const cx = LEFT_PAD + Math.min(item.lane, 6) * LANE_WIDTH;
                  const cy = rowTops[item.row] + rowHeights[item.row] * 0.5;
                  if (item.isCurrentPage) {
                    return (
                      <g key={`dot-${item.node.id}`}>
                        <circle
                          cx={cx}
                          cy={cy}
                          r={6.8}
                          fill="var(--th-bg-surface, #FAF5EA)"
                          stroke="var(--th-accent, #9E3B49)"
                          strokeWidth={1.9}
                        />
                        <polygon
                          points={`${cx},${cy - 3.6} ${cx + 3.6},${cy} ${cx},${cy + 3.6} ${cx - 3.6},${cy}`}
                          fill="var(--th-accent, #9E3B49)"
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
                          r={6.4}
                          fill="var(--th-bg-surface, #FAF5EA)"
                          stroke="var(--th-fork-accent, #D99B43)"
                          strokeWidth={2}
                        />
                        <circle
                          cx={cx}
                          cy={cy}
                          r={2.8}
                          fill="var(--th-fork-accent, #D99B43)"
                        />
                      </g>
                    );
                  }
                  return (
                    <circle
                      key={`dot-${item.node.id}`}
                      cx={cx}
                      cy={cy}
                      r={item.isRerollDraft ? 2.7 : item.onActivePath ? 3.8 : 3.4}
                      fill={
                        item.onActivePath
                          ? "var(--th-accent, #9E3B49)"
                          : "var(--th-bg-surface, #FAF5EA)"
                      }
                      stroke={
                        item.onActivePath
                          ? "var(--th-bg-elevated, #F7ECD8)"
                          : item.isRerollDraft
                            ? "var(--th-ink-muted, #8E7B68)"
                            : "var(--th-fork-accent, #D99B43)"
                      }
                      strokeWidth={1.4}
                    />
                  );
                })}
              </svg>

              {/* Interactive Timeline Cards (virtualized variable-height window) */}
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
                      top: `${rowTops[item.row]}px`,
                      left: 0,
                      right: 0,
                      height: `${rowHeights[item.row]}px`,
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
                      style={
                        isFlashing
                          ? {
                              borderColor: "var(--th-fork-accent)",
                              boxShadow: "0 0 0 2px var(--th-fork-soft)",
                            }
                          : item.isForkPoint && !item.isCurrentPage
                            ? {
                                borderColor: "var(--th-fork-accent)",
                                boxShadow: "inset 3px 0 0 var(--th-fork-accent)",
                              }
                            : undefined
                      }
                      className={`group relative w-full rounded-xl border px-3 py-2 transition-all cursor-pointer ${
                        item.isCurrentPage
                          ? "bg-[var(--th-bg-surface)] border-[var(--th-accent)] shadow-[inset_3px_0_0_var(--th-accent)]"
                          : item.isForkPoint
                            ? "bg-[var(--th-bg-surface)] hover:bg-[var(--th-bg-hover)]"
                            : item.isRerollDraft
                              ? "bg-[var(--th-bg-subtle)]/55 border-[var(--th-border)]/50 opacity-75 hover:opacity-100"
                              : item.onActivePath
                                ? "bg-[var(--th-bg-surface)] border-[var(--th-border)] hover:bg-[var(--th-bg-hover)]"
                                : "bg-[var(--th-bg-subtle)]/75 border-[var(--th-border)]/70 hover:bg-[var(--th-bg-hover)]"
                      }`}
                    >
                      {/* Line 1: Clean Chapter Header + Full-Width Prompt + Hover Actions */}
                      <div className="flex items-center justify-between gap-2 text-[11px]">
                        <div className="flex items-center gap-1.5 min-w-0 flex-1 overflow-hidden">
                          <span
                            style={
                              item.isForkPoint && !item.isCurrentPage
                                ? { color: "var(--th-fork-accent)" }
                                : undefined
                            }
                            className={`shrink-0 font-mono font-semibold ${
                              item.isCurrentPage
                                ? "text-[var(--th-accent)]"
                                : "text-[var(--th-ink-secondary)]"
                            }`}
                          >
                            第 {item.depth + 1} 幕
                          </span>

                          {item.isForkPoint && (
                            <span
                              style={{
                                color: "var(--th-fork-accent)",
                                backgroundColor: "var(--th-fork-soft)",
                                borderColor: "var(--th-fork-accent)",
                              }}
                              className="shrink-0 rounded-full border px-1.5 py-0 text-[9.5px] font-semibold"
                            >
                              ⑂ 分叉点 · {item.forkBranchCount}线
                            </span>
                          )}

                          {!item.isForkPoint && item.isBranchStart && !item.onActivePath && (
                            <button
                              type="button"
                              onClick={(e) => {
                                e.stopPropagation();
                                if (!item.forkedFromNodeId) return;
                                theaterFoley.playClick("soft");
                                scrollToNodeId(item.forkedFromNodeId);
                              }}
                              style={{
                                color: "var(--th-fork-accent)",
                                backgroundColor: "var(--th-fork-soft)",
                              }}
                              className="shrink-0 rounded-full px-1.5 py-0 text-[9.5px] font-medium hover:opacity-90 cursor-pointer"
                              title={
                                item.forkedFromDepth !== null
                                  ? `点击跳回第 ${item.forkedFromDepth + 1} 幕分叉点`
                                  : undefined
                              }
                            >
                              支线{item.branchIndex}
                              {item.forkedFromDepth !== null
                                ? ` · ↩第${item.forkedFromDepth + 1}幕`
                                : ""}
                            </button>
                          )}

                          {item.isRerollDraft ? (
                            <span className="shrink-0 rounded border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-1.5 py-0 text-[9.5px] text-[var(--th-ink-muted)]">
                              重演草稿
                            </span>
                          ) : item.foldedDraftCount > 0 ? (
                            <button
                              type="button"
                              onClick={(e) => {
                                e.stopPropagation();
                                toggleDraftGroupInline(item.draftGroupKey);
                              }}
                              className="shrink-0 rounded border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-1.5 py-0 text-[9.5px] text-[var(--th-ink-muted)] hover:text-[var(--th-ink-primary)] cursor-pointer"
                              title={
                                isGroupExpanded
                                  ? "收起本幕重演/润色草稿"
                                  : `展开查看本幕折叠的 ${item.foldedDraftCount} 份重演草稿`
                              }
                            >
                              {isGroupExpanded
                                ? `收起草稿`
                                : `+${item.foldedDraftCount} 草稿`}
                            </button>
                          ) : null}

                          {item.node.userInput ? (
                            <span className="truncate text-[var(--th-ink-secondary)] italic">
                              「{item.node.userInput}」
                            </span>
                          ) : (
                            <span className="shrink-0 text-[var(--th-ink-muted)]">开场</span>
                          )}
                        </div>

                        {/* Actions: quiet on hover so prompt text stays spacious & readable */}
                        <div
                          className={`flex items-center gap-1.5 shrink-0 text-[10.5px] transition-opacity ${
                            isConfirmingDelete
                              ? "opacity-100"
                              : "opacity-0 group-hover:opacity-100 focus-within:opacity-100"
                          }`}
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
                                  className="font-semibold text-[var(--th-accent)] hover:underline cursor-pointer"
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
                                className="font-semibold text-[var(--th-danger)] hover:underline cursor-pointer"
                              >
                                {item.hasChildren ? "剪除分支" : "确认删除"}
                              </button>
                              <button
                                type="button"
                                onClick={() => setConfirmDeleteId(null)}
                                className="text-[var(--th-ink-muted)] hover:text-[var(--th-ink-primary)] cursor-pointer"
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
                                className="rounded px-1 py-0.5 font-medium text-[var(--th-accent)] hover:bg-[var(--th-accent-soft)] cursor-pointer disabled:opacity-45"
                                title="从此幕显式分岔：下一句输入将由此开辟新支线"
                              >
                                从此分岔
                              </button>
                              {onForkNode && (
                                <button
                                  type="button"
                                  disabled={busy}
                                  onClick={() => {
                                    theaterFoley.playClick("brass");
                                    void onForkNode(item.node.id);
                                  }}
                                  className="rounded px-1 py-0.5 text-[var(--th-ink-secondary)] hover:bg-[var(--th-bg-hover)] hover:text-[var(--th-ink-primary)] cursor-pointer disabled:opacity-45"
                                  title="将开篇至此幕另存为独立新存档"
                                >
                                  建档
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
                                  className="rounded px-1 py-0.5 text-[var(--th-ink-muted)] hover:bg-[var(--th-danger-soft)] hover:text-[var(--th-danger)] cursor-pointer disabled:opacity-45"
                                  title="删除此幕或剪除分支"
                                >
                                  删
                                </button>
                              )}
                            </>
                          )}
                        </div>
                      </div>

                      {/* Line 2: Story Prose Preview */}
                      <p className="mt-1 font-serif text-[12px] text-[var(--th-ink-primary)] truncate">
                        {previewText}
                      </p>

                      {/* Line 3 (Fork Point Only): Direct 1-Click Branch Switcher Strip */}
                      {item.isForkPoint && item.forkBranches.length >= 2 && (
                        <div
                          className="mt-1.5 flex items-center gap-1.5 overflow-x-auto no-scrollbar"
                          onClick={(e) => e.stopPropagation()}
                        >
                          {item.forkBranches.map((br) => (
                            <button
                              key={`inline-br-${br.firstNode.id}`}
                              type="button"
                              disabled={busy}
                              onClick={() => {
                                theaterFoley.playPageTurn("forward");
                                onSelectNode(br.firstNode.id, true);
                              }}
                              style={
                                br.onActivePath
                                  ? undefined
                                  : {
                                      borderColor: "var(--th-fork-accent)",
                                      color: "var(--th-ink-primary)",
                                    }
                              }
                              className={`shrink-0 inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[10px] transition-colors cursor-pointer disabled:opacity-45 ${
                                br.onActivePath
                                  ? "border-[var(--th-accent)] bg-[var(--th-accent-soft)] text-[var(--th-accent)] font-medium"
                                  : "bg-[var(--th-bg-elevated)] hover:bg-[var(--th-bg-hover)]"
                              }`}
                              title={
                                br.firstNode.userInput
                                  ? `支线 ${br.branchIndex}（共 ${br.chapterCount} 幕）：「${br.firstNode.userInput}」`
                                  : `切换到支线 ${br.branchIndex}（共 ${br.chapterCount} 幕）`
                              }
                            >
                              <span
                                style={{
                                  backgroundColor: br.onActivePath
                                    ? "var(--th-accent)"
                                    : "var(--th-fork-accent)",
                                }}
                                className="h-1.5 w-1.5 rounded-full"
                              />
                              <span>
                                支线{br.branchIndex}
                                {br.onActivePath ? " · 当前" : ""} ({br.chapterCount}幕)
                              </span>
                            </button>
                          ))}
                        </div>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}
    </div>
  );
});
