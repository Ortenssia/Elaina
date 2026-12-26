import React, { useEffect, useMemo, useRef, useState } from "react";
import type { TheaterStoryNode } from "../../Service/theaterApi";
import { theaterFoley } from "./theaterFoley";
import { extractTheaterStatusBlocks } from "./theaterRichText";

interface LayoutRow {
  node: TheaterStoryNode;
  row: number;
  depth: number;
  lane: number;
  parentRow: number | null;
  parentLane: number | null;
  siblingIndex: number;
  siblingCount: number;
  hasChildren: boolean;
  onActivePath: boolean;
  isCurrentPage: boolean;
}

function toRoman(n: number): string {
  const map: [number, string][] = [
    [50, "L"], [40, "XL"], [10, "X"], [9, "IX"], [5, "V"], [4, "IV"], [1, "I"],
  ];
  let rem = Math.max(1, Math.min(99, n));
  let out = "";
  for (const [val, sym] of map) {
    while (rem >= val) {
      out += sym;
      rem -= val;
    }
  }
  return out;
}

export interface TheaterBranchTreeProps {
  nodes: TheaterStoryNode[];
  activeLeafId?: string | null;
  currentPageNodeId?: string | null;
  busy: boolean;
  onSelectNode: (nodeId: string, followLatestDescendant: boolean) => void;
  onDeleteNode: (nodeId: string, mode?: "single" | "prune") => void;
  onForkNode?: (nodeId: string) => void | Promise<void>;
}

const ROW_HEIGHT = 82;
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
  const scrollContainerRef = useRef<HTMLDivElement | null>(null);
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

  const { rows, maxLane } = useMemo(() => {
    if (nodes.length === 0) return { rows: [] as LayoutRow[], maxLane: 0 };

    const byId = new Map<string, TheaterStoryNode>();
    const childrenMap = new Map<string | null, TheaterStoryNode[]>();
    for (const n of nodes) {
      byId.set(n.id, n);
      const pid = n.parentId ?? null;
      const list = childrenMap.get(pid) ?? [];
      list.push(n);
      childrenMap.set(pid, list);
    }

    // Trace active path from activeLeafId up to root
    const activePathSet = new Set<string>();
    let cursor: string | null = activeLeafId ?? nodes[nodes.length - 1]?.id ?? null;
    while (cursor && !activePathSet.has(cursor)) {
      activePathSet.add(cursor);
      cursor = byId.get(cursor)?.parentId ?? null;
    }

    // DFS pre-order prioritizing the active branch on lane 0 so the main trunk stays straight
    const ordered: LayoutRow[] = [];
    const visited = new Set<string>();
    let maxUsedLane = 0;

    const visit = (
      node: TheaterStoryNode,
      depth: number,
      lane: number,
      parentRow: number | null,
      parentLane: number | null,
      siblingIndex: number,
      siblingCount: number,
    ) => {
      if (visited.has(node.id)) return;
      visited.add(node.id);
      maxUsedLane = Math.max(maxUsedLane, lane);

      const rawChildren = childrenMap.get(node.id) ?? [];
      const myRow = ordered.length;
      ordered.push({
        node,
        row: myRow,
        depth,
        lane,
        parentRow,
        parentLane,
        siblingIndex,
        siblingCount,
        hasChildren: rawChildren.length > 0,
        onActivePath: activePathSet.has(node.id),
        isCurrentPage: node.id === currentPageNodeId,
      });

      // Put active-path child first so it continues straight along the same lane
      const sortedChildren = [...rawChildren].sort((a, b) => {
        const aAct = activePathSet.has(a.id) ? 0 : 1;
        const bAct = activePathSet.has(b.id) ? 0 : 1;
        return aAct - bAct;
      });

      sortedChildren.forEach((child, idx) => {
        const origIdx = rawChildren.findIndex((c) => c.id === child.id);
        const childLane = idx === 0 ? lane : maxUsedLane + 1;
        visit(child, depth + 1, childLane, myRow, lane, origIdx, rawChildren.length);
      });
    };

    const roots = childrenMap.get(null) ?? [];
    const sortedRoots = [...roots].sort((a, b) => {
      const aAct = activePathSet.has(a.id) ? 0 : 1;
      const bAct = activePathSet.has(b.id) ? 0 : 1;
      return aAct - bAct;
    });
    sortedRoots.forEach((root, idx) => {
      const origIdx = roots.findIndex((r) => r.id === root.id);
      const rootLane = idx === 0 ? 0 : maxUsedLane + 1;
      visit(root, 0, rootLane, null, null, origIdx, roots.length);
    });

    // Include any orphaned nodes safely
    for (const n of nodes) {
      if (!visited.has(n.id)) {
        visit(n, 0, maxUsedLane + 1, null, null, 0, 1);
      }
    }

    return { rows: ordered, maxLane: maxUsedLane };
  }, [nodes, activeLeafId, currentPageNodeId]);

  const normalizedQuery = searchQuery.trim().toLowerCase();
  const isFiltering = normalizedQuery.length > 0;

  const displayRows = useMemo(() => {
    if (!isFiltering) return rows;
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
  }, [rows, isFiltering, normalizedQuery]);

  const currentPageRowIdx = useMemo(
    () => displayRows.findIndex((r) => r.isCurrentPage),
    [displayRows],
  );

  const scrollToCurrentPage = () => {
    const el = scrollContainerRef.current;
    if (!el || currentPageRowIdx < 0) return;
    const targetTop = Math.max(
      0,
      currentPageRowIdx * ROW_HEIGHT - Math.max(0, (el.clientHeight - ROW_HEIGHT) / 2),
    );
    el.scrollTo({ top: targetTop, behavior: "smooth" });
  };

  // Reset scroll to top whenever search keyword changes
  useEffect(() => {
    const el = scrollContainerRef.current;
    if (!el) return;
    el.scrollTop = 0;
    setScrollTop(0);
  }, [normalizedQuery]);

  // Auto-scroll to the active page on mount and smoothly follow currentPageNodeId changes while open
  const didInitialScrollRef = useRef(false);
  const lastScrolledPageNodeIdRef = useRef<string | null>(null);
  useEffect(() => {
    if (isFiltering || !currentPageNodeId || currentPageRowIdx < 0) return;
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
  }, [currentPageNodeId, currentPageRowIdx, isFiltering]);

  const graphWidth = isFiltering
    ? LEFT_PAD * 2 + 10
    : LEFT_PAD * 2 + Math.min(maxLane, 6) * LANE_WIDTH + 10;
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
      isFiltering
        ? []
        : displayRows.filter(
            (item) =>
              item.parentRow !== null &&
              item.parentLane !== null &&
              item.row >= startRow &&
              item.parentRow <= endRow,
          ),
    [displayRows, isFiltering, startRow, endRow],
  );

  if (rows.length === 0) {
    return (
      <div className="py-10 text-center font-serif text-xs text-[#7A6A5B]">
        尚无旅途分支节点
      </div>
    );
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col">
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
              className="absolute right-1.5 top-1/2 -translate-y-1/2 rounded px-1 text-[11px] text-[#8E7B68] hover:text-[#2F231D] cursor-pointer"
            >
              ✕
            </button>
          )}
        </div>
        {currentPageRowIdx >= 0 && (
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
              scrollToCurrentPage();
            }}
            className="shrink-0 rounded-full border border-[#C5A265]/55 bg-[#FBF6EA] px-2.5 py-0.5 text-[10.5px] font-medium text-[#7A2A34] hover:bg-[#F2E4D3] cursor-pointer"
          >
            定位当前页
          </button>
        )}
      </div>
      <div className="mb-1.5 flex items-center justify-between gap-2 text-[11px] text-[#7D684A]">
        <span>
          {isFiltering
            ? `匹配 ${displayRows.length} / ${rows.length} 个分支节点`
            : currentPageRowIdx >= 0
              ? `共 ${rows.length} 个分支节点（当前第 ${displayRows[currentPageRowIdx].depth + 1} 幕）`
              : `共 ${rows.length} 个分支节点`}
        </span>
      </div>
      <div
        ref={scrollContainerRef}
        onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
        className="relative flex-1 overflow-y-auto overflow-x-hidden pr-1"
      >
      {displayRows.length === 0 ? (
        <div className="py-10 text-center font-serif text-xs text-[#7A6A5B]">
          没有匹配「{searchQuery.trim()}」的分支节点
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
                stroke={item.onActivePath ? "var(--card-accent, #9E3B49)" : "rgba(176, 138, 78, 0.52)"}
                strokeWidth={item.onActivePath ? 2 : 1.35}
                strokeDasharray={item.onActivePath ? undefined : "3 3"}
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
                    r={6.5}
                    fill="var(--card-surface, #FAF5EA)"
                    stroke="var(--card-accent, #9E3B49)"
                    strokeWidth={1.6}
                  />
                  <polygon
                    points={`${cx},${cy - 3.6} ${cx + 3.6},${cy} ${cx},${cy + 3.6} ${cx - 3.6},${cy}`}
                    fill="var(--card-accent, #9E3B49)"
                  />
                </g>
              );
            }
            return (
              <circle
                key={`dot-${item.node.id}`}
                cx={cx}
                cy={cy}
                r={item.onActivePath ? 4 : 3.4}
                fill={item.onActivePath ? "var(--card-accent, #9E3B49)" : "var(--card-surface, #FAF5EA)"}
                stroke={item.onActivePath ? "var(--card-surface, #F7ECD8)" : "#B08A4E"}
                strokeWidth={1.4}
              />
            );
          })}
        </svg>

        {/* Interactive Parchment Node Cards (virtualized window) */}
        {visibleRows.map((item) => {
          const previewText = getNodePreviewText(item.node);
          const isConfirmingDelete = confirmDeleteId === item.node.id;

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
                className={`group w-full rounded-xl border px-3 py-2 transition-colors cursor-pointer ${
                  item.isCurrentPage
                    ? "bg-[#FBF7EE] border-[#9E3B49]/60 shadow-[inset_3px_0_0_#9E3B49]"
                    : item.onActivePath
                      ? "bg-[#FAF4E8] border-[#C5A265]/52 hover:bg-[#FBF7EE]"
                      : "bg-[#F2E9D8]/75 border-[#C5A265]/32 hover:bg-[#FAF4E8]"
                }`}
              >
                <div className="flex items-center justify-between gap-2 text-[10.5px]">
                  <div className="flex items-center gap-1.5 min-w-0">
                    <span
                      style={{ fontFamily: "var(--font-grimoire)" }}
                      className={`font-semibold tracking-[0.1em] ${
                        item.isCurrentPage ? "text-[#8C2F3E]" : "text-[#8E6F42]"
                      }`}
                    >
                      CAPUT {toRoman(item.depth + 1)}
                    </span>
                    {item.siblingCount > 1 && (
                      <span className="px-1.5 py-0 rounded bg-[#EFE5D2] border border-[#C5A265]/45 text-[9.5px] text-[#7A5628]">
                        稿 {item.siblingIndex + 1}/{item.siblingCount}
                      </span>
                    )}
                    {item.node.userInput ? (
                      <span className="truncate text-[#6E5B4C] italic">
                        「{item.node.userInput}」
                      </span>
                    ) : (
                      <span className="text-[#8A7662]">开场</span>
                    )}
                  </div>

                  {/* Subtle Node Actions */}
                  <div
                    className="flex items-center gap-2 shrink-0 opacity-70 group-hover:opacity-100"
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
                            className="text-[#38487E] font-semibold hover:underline cursor-pointer"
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
                          className="text-[#9E3B49] font-semibold hover:underline cursor-pointer"
                        >
                          {item.hasChildren ? "剪除分支" : "确认删除"}
                        </button>
                        <button
                          type="button"
                          onClick={() => setConfirmDeleteId(null)}
                          className="text-[#7A6A5B] hover:text-[#2F231D] cursor-pointer"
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
                          className="text-[#38487E] hover:underline cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed"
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
                            className="text-[#7A5628] hover:text-[#5B3C14] hover:underline cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed"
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
                            className="text-[#8E7A69] hover:text-[#9E3B49] cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed"
                            title="剪除此节点及其子分支"
                          >
                            剪枝
                          </button>
                        )}
                      </>
                    )}
                  </div>
                </div>

                <p className="mt-1 font-serif text-[12px] text-[#3B2E26] truncate">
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
