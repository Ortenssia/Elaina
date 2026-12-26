import React, { useRef, useState } from "react";
import type { TheaterChapterIndexEntry } from "./TheaterInteractionOverlays";

export interface TheaterBookmarkRailProps {
  entries: TheaterChapterIndexEntry[];
  activeIndex: number;
  onSelectPage: (index: number) => void;
  onOpenChapterJump: () => void;
}

/**
 * Linear Antique-Brass & Crimson-Silk Bookmark Rail Scrubber.
 * Renders every chapter as an individual semantic node up to 48 chapters (compact density beyond 20),
 * and full-range proportional ticks + anchors for ultra-long sessions (> 48 chapters).
 * Supports smooth dragging, single-click jumping, and double-click to open the full chapter navigator.
 */
export const TheaterBookmarkRail = React.memo(function TheaterBookmarkRail({
  entries,
  activeIndex,
  onSelectPage,
  onOpenChapterJump,
}: TheaterBookmarkRailProps) {
  const railRef = useRef<HTMLDivElement | null>(null);
  const [dragging, setDragging] = useState(false);
  const [hoverIndex, setHoverIndex] = useState<number | null>(null);
  const lastScrubIdxRef = useRef<number>(activeIndex);

  const total = entries.length;
  if (total <= 1) return null;

  const indexFromClientY = (clientY: number): number => {
    const rect = railRef.current?.getBoundingClientRect();
    if (!rect || rect.height <= 0) return activeIndex;
    const ratio = Math.max(0, Math.min(1, (clientY - rect.top) / rect.height));
    return Math.round(ratio * (total - 1));
  };

  const previewIndex = dragging ? lastScrubIdxRef.current : hoverIndex;
  const activePct = (activeIndex / Math.max(1, total - 1)) * 100;
  const previewPct =
    previewIndex !== null ? (previewIndex / Math.max(1, total - 1)) * 100 : activePct;
  const previewEntry = previewIndex !== null ? entries[previewIndex] : null;

  const densityMode: "diamond" | "compact" | "dense" =
    total <= 20 ? "diamond" : total <= 48 ? "compact" : "dense";

  return (
    <div
      ref={railRef}
      role="slider"
      aria-label="书页进度书签拉条"
      aria-valuemin={1}
      aria-valuemax={total}
      aria-valuenow={activeIndex + 1}
      tabIndex={0}
      title={`共 ${total} 幕（拖动或点击节点跳转，双击打开章节速览）`}
      className={`theater-bookmark-rail ${dragging ? "dragging" : ""}`}
      onDoubleClick={(e) => {
        e.stopPropagation();
        onOpenChapterJump();
      }}
      onPointerDown={(e) => {
        e.stopPropagation();
        e.currentTarget.setPointerCapture(e.pointerId);
        setDragging(true);
        const idx = indexFromClientY(e.clientY);
        lastScrubIdxRef.current = idx;
        setHoverIndex(idx);
        if (idx !== activeIndex) {
          onSelectPage(idx);
        }
      }}
      onPointerMove={(e) => {
        const idx = indexFromClientY(e.clientY);
        setHoverIndex(idx);
        if (dragging && idx !== lastScrubIdxRef.current) {
          lastScrubIdxRef.current = idx;
          onSelectPage(idx);
        }
      }}
      onPointerUp={() => {
        setDragging(false);
      }}
      onPointerCancel={() => {
        setDragging(false);
        setHoverIndex(null);
      }}
      onPointerLeave={() => {
        if (!dragging) setHoverIndex(null);
      }}
      onKeyDown={(e) => {
        if (e.ctrlKey || e.metaKey || e.altKey) return;
        if (e.key === "ArrowUp" || e.key === "ArrowLeft") {
          e.preventDefault();
          e.stopPropagation();
          if (activeIndex > 0) onSelectPage(activeIndex - 1);
        } else if (e.key === "ArrowDown" || e.key === "ArrowRight") {
          e.preventDefault();
          e.stopPropagation();
          if (activeIndex < total - 1) onSelectPage(activeIndex + 1);
        } else if (e.key === "Home") {
          e.preventDefault();
          e.stopPropagation();
          if (activeIndex !== 0) onSelectPage(0);
        } else if (e.key === "End") {
          e.preventDefault();
          e.stopPropagation();
          if (activeIndex !== total - 1) onSelectPage(total - 1);
        }
      }}
    >
      <div className="theater-bookmark-track">
        <div className="theater-bookmark-fill" style={{ height: `${activePct}%` }} />

        {entries.map((entry, idx) => {
          const pct = (idx / Math.max(1, total - 1)) * 100;
          const isAnchor =
            idx === 0 ||
            idx === total - 1 ||
            (total <= 48 ? (idx + 1) % 5 === 0 : (idx + 1) % 10 === 0) ||
            entry.siblingCount > 1 ||
            entry.hasCg;
          const isHovered = previewIndex === idx;
          const classes = [
            "theater-bookmark-node-dot",
            densityMode === "compact" ? "compact" : densityMode === "dense" ? "dense" : "",
            densityMode !== "diamond" && isAnchor ? "anchor" : "",
            entry.isArchived ? "archived" : idx <= activeIndex ? "passed" : "",
            entry.siblingCount > 1 ? "branched" : "",
            entry.hasCg ? "has-cg" : "",
            isHovered ? "hovered" : "",
          ]
            .filter(Boolean)
            .join(" ");
          return (
            <span
              key={entry.nodeId}
              aria-hidden="true"
              className={classes}
              style={{ top: `${pct}%` }}
            />
          );
        })}

        <div className="theater-bookmark-thumb" style={{ top: `${activePct}%` }}>
          <span className="theater-bookmark-gem" />
          <span className="theater-bookmark-tassel" />
        </div>
      </div>

      {previewEntry && (
        <div
          className="theater-bookmark-preview"
          style={{ top: `${Math.max(5, Math.min(95, previewPct))}%` }}
        >
          <span className="font-mono font-semibold text-[#862D3A]">
            第 {previewEntry.pageNumber}/{total} 幕
          </span>
          {previewEntry.siblingCount > 1 ? (
            <span className="ml-1 text-[10px] text-[#38487E]">
              [稿{previewEntry.siblingIndex + 1}/{previewEntry.siblingCount}]
            </span>
          ) : null}
          {previewEntry.isArchived ? (
            <span className="ml-1 text-[10px] text-[#8A7557]">[归档]</span>
          ) : null}
          {previewEntry.hasCg ? (
            <span className="ml-1 text-[10px] text-[#9A6E26]">✦CG</span>
          ) : null}
          <span className="ml-1.5 text-[#3B2E26]">
            {(previewEntry.userPrompt || previewEntry.preview).slice(0, 18)}
            {(previewEntry.userPrompt || previewEntry.preview).length > 18 ? "…" : ""}
          </span>
        </div>
      )}
    </div>
  );
});
