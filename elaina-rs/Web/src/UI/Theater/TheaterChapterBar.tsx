import React, { useCallback, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import type {
  TheaterCharacterCard,
  TheaterSession,
  TheaterStageBeat,
  TheaterStoryNode,
} from "../../Service/theaterApi";
import type { ClassifiedOpeningGreeting } from "./openingGreetings";
import { theaterFoley } from "./theaterFoley";
import type { TheaterChapterIndexEntry } from "./TheaterInteractionOverlays";
import { SparklesIcon } from "./TheaterIcons";
import { ReaderWaveformIcon } from "./TheaterReaderBar";
import type { TheaterReaderStatus } from "./hooks/useTheaterReader";
import { toRomanNumeral } from "./theaterReadingHelpers";
import {
  sanitizePresetMetaLightHtml,
  type TheaterPresetMetaNote,
} from "./theaterRichText";
import { theaterOverlayStore } from "./stores";
import { TheaterCollapsibleSheet } from "./TheaterCollapsibleSheet";
import type { TheaterResumeSnapshot } from "./theaterResumeSnapshot";
import { getTheaterPortalContainer } from "./theaterPortal";

export interface TheaterChapterBarProps {
  isZeroChromeCanvas: boolean;
  isModernTavernSurface: boolean;
  isDarkResolvedSurface: boolean;
  showLeftFolio: boolean;
  sending: boolean;
  activePageIndex: number;
  totalPages: number;
  displayedPageNumber: number;
  displayedTotalPages: number;
  classifiedActiveOpenings: ClassifiedOpeningGreeting[];
  currentOpeningGreetingIndex: number;
  switchingGreeting: boolean;
  activeSession: TheaterSession | null;
  activeCard: TheaterCharacterCard | null;
  activeWorldbookEntryCount?: number;
  linkedWorldbookCount?: number;
  avatarSrc: string | null;
  spriteSrc: string | null;
  currentBeat: TheaterStageBeat | null;
  currentStoryNode: TheaterStoryNode | null;
  currentNodeSiblings: TheaterStoryNode[];
  currentSiblingIdx: number;
  editingNodeId: string | null;
  storyNodesCount: number;
  chapterIndexEntries: TheaterChapterIndexEntry[];
  isViewingHistory: boolean;
  onFlipToPreviousPage: () => void;
  onFlipToNextPage: () => void;
  onOpenChapterJump: () => void;
  onSwitchOpeningGreeting: (idx: number) => void;
  onOpenOpeningPicker: (card: TheaterCharacterCard) => void;
  onOpenWorldbookInspector: () => void;
  onSelectTreeNode: (nodeId: string, keepPage: boolean) => void;
  onStartEditCurrentPage: () => void;
  onContinueCurrentPage: () => void;
  onRegenerateCurrentPage: () => void;
  onRequestDeleteChapter: (entry: TheaterChapterIndexEntry) => void;
  readerStatus?: TheaterReaderStatus;
  onToggleReadPage?: () => void;
  statusDockOpen?: boolean;
  hasCardStatusBar?: boolean;
  onToggleStatusDock?: () => void;
  presetMetaNotes?: TheaterPresetMetaNote[];
  showExpandLeftFolio?: boolean;
  onExpandLeftFolio?: () => void;
  isCompactViewport?: boolean;
  resumeSnapshot?: TheaterResumeSnapshot | null;
  continuePageNumber?: number;
  onReturnToContinuePoint?: () => void;
  onOpenStatusDockFromResume?: () => void;
}

const ResumeBookIcon: React.FC<{ className?: string }> = ({ className = "h-3 w-3" }) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    className={className}
  >
    <path d="M3 3.25h4.25c1 0 1.75.6 1.75 1.5v8c0-.75-.75-1.25-1.75-1.25H3z" />
    <path d="M13 3.25H8.75c-1 0-1.75.6-1.75 1.5v8c0-.75.75-1.25 1.75-1.25H13z" />
  </svg>
);

const StatusDockIcon: React.FC<{ className?: string }> = ({ className = "h-3 w-3" }) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    stroke="currentColor"
    strokeWidth="1.5"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
    className={className}
  >
    <rect x="2.2" y="2.6" width="11.6" height="10.8" rx="1.8" />
    <line x1="9.6" y1="2.6" x2="9.6" y2="13.4" />
    <line x1="4.4" y1="6" x2="7.4" y2="6" />
    <line x1="4.4" y1="9" x2="7.4" y2="9" />
  </svg>
);

/**
 * Secondary chapter rubric header inside the reading folio:
 * page navigation, opening greeting switcher, compact card chip, speaker label,
 * sibling draft switcher, and editorial actions (`润色`, `续写`, `重演`, `删除`, `从此分岔`).
 */
export const TheaterChapterBar = React.memo(function TheaterChapterBar({
  isZeroChromeCanvas,
  isModernTavernSurface,
  isDarkResolvedSurface,
  showLeftFolio,
  sending,
  activePageIndex,
  totalPages,
  displayedPageNumber,
  displayedTotalPages,
  classifiedActiveOpenings,
  currentOpeningGreetingIndex,
  switchingGreeting,
  activeSession,
  activeCard,
  activeWorldbookEntryCount,
  linkedWorldbookCount,
  avatarSrc,
  spriteSrc,
  currentBeat,
  currentStoryNode,
  currentNodeSiblings,
  currentSiblingIdx,
  editingNodeId,
  storyNodesCount,
  chapterIndexEntries,
  isViewingHistory,
  onFlipToPreviousPage,
  onFlipToNextPage,
  onOpenChapterJump,
  onSwitchOpeningGreeting,
  onOpenOpeningPicker,
  onOpenWorldbookInspector,
  onSelectTreeNode,
  onStartEditCurrentPage,
  onContinueCurrentPage,
  onRegenerateCurrentPage,
  onRequestDeleteChapter,
  readerStatus = "idle",
  onToggleReadPage,
  statusDockOpen = false,
  hasCardStatusBar = false,
  onToggleStatusDock,
  presetMetaNotes,
  showExpandLeftFolio = false,
  onExpandLeftFolio,
  isCompactViewport = false,
  resumeSnapshot = null,
  continuePageNumber,
  onReturnToContinuePoint,
  onOpenStatusDockFromResume,
}: TheaterChapterBarProps) {
  const [metaPopoverOpen, setMetaPopoverOpen] = useState(false);
  const [resumeOpen, setResumeOpen] = useState(false);
  const [moreActionsOpen, setMoreActionsOpen] = useState(false);
  const [selectedMetaNoteId, setSelectedMetaNoteId] = useState<string | null>(null);
  const [metaPopoverPos, setMetaPopoverPos] = useState<{
    top: number;
    left: number;
    width: number;
    maxBodyHeight: number;
  } | null>(null);
  const metaTriggerRef = useRef<HTMLButtonElement | null>(null);
  const metaPopoverRef = useRef<HTMLDivElement | null>(null);
  const resumeTriggerRef = useRef<HTMLButtonElement | null>(null);
  const moreActionsTriggerRef = useRef<HTMLButtonElement | null>(null);

  const hasPresetMetaNotes = Boolean(presetMetaNotes && presetMetaNotes.length > 0);
  const activeMetaNote =
    hasPresetMetaNotes && presetMetaNotes
      ? (presetMetaNotes.find((n) => n.id === selectedMetaNoteId) ?? presetMetaNotes[0] ?? null)
      : null;

  const computeMetaPopoverPos = useCallback(() => {
    const triggerEl = metaTriggerRef.current;
    if (!triggerEl || typeof window === "undefined") return null;
    const rect = triggerEl.getBoundingClientRect();
    const margin = 12;
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const width = Math.min(420, Math.max(240, vw - margin * 2));
    const preferredLeft = rect.right - width;
    const left = Math.max(margin, Math.min(preferredLeft, vw - margin - width));
    const top = Math.max(margin, Math.min(rect.bottom + 6, Math.max(margin, vh - 180)));
    const maxBodyHeight = Math.max(140, Math.min(340, vh - top - 64));
    return { top, left, width, maxBodyHeight };
  }, []);

  useEffect(() => {
    setMetaPopoverOpen(false);
    setResumeOpen(false);
    setMoreActionsOpen(false);
    setSelectedMetaNoteId(null);
    setMetaPopoverPos(null);
  }, [activePageIndex, currentStoryNode?.id]);

  useEffect(() => {
    if (!hasPresetMetaNotes && metaPopoverOpen) {
      setMetaPopoverOpen(false);
      setMetaPopoverPos(null);
    }
  }, [hasPresetMetaNotes, metaPopoverOpen]);

  useEffect(() => {
    if (!metaPopoverOpen) return;
    theaterOverlayStore.adjustLocalPopoverCount(1);
    return () => theaterOverlayStore.adjustLocalPopoverCount(-1);
  }, [metaPopoverOpen]);

  useEffect(() => {
    if (!metaPopoverOpen) {
      setMetaPopoverPos(null);
      return;
    }
    const syncPos = () => {
      const next = computeMetaPopoverPos();
      if (next) setMetaPopoverPos(next);
    };
    syncPos();
    const handlePointerDown = (e: MouseEvent) => {
      const target = e.target as Node | null;
      if (
        (metaTriggerRef.current && target && metaTriggerRef.current.contains(target)) ||
        (metaPopoverRef.current && target && metaPopoverRef.current.contains(target))
      ) {
        return;
      }
      setMetaPopoverOpen(false);
    };
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        setMetaPopoverOpen(false);
      }
    };
    const handleScroll = (e: Event) => {
      if (
        metaPopoverRef.current &&
        e.target instanceof Node &&
        metaPopoverRef.current.contains(e.target)
      ) {
        return;
      }
      syncPos();
    };
    document.addEventListener("mousedown", handlePointerDown);
    window.addEventListener("keydown", handleKeyDown, true);
    window.addEventListener("resize", syncPos);
    window.addEventListener("scroll", handleScroll, true);
    return () => {
      document.removeEventListener("mousedown", handlePointerDown);
      window.removeEventListener("keydown", handleKeyDown, true);
      window.removeEventListener("resize", syncPos);
      window.removeEventListener("scroll", handleScroll, true);
    };
  }, [metaPopoverOpen, computeMetaPopoverPos]);

  return (
    <div
      className={`flex flex-wrap lg:flex-nowrap items-center justify-between gap-x-2 gap-y-1 border-b pb-1.5 ${
        isModernTavernSurface ? "" : "border-[#C5A265]/42"
      }`}
      style={
        isModernTavernSurface
          ? { borderColor: "var(--card-border, rgba(148, 163, 184, 0.24))" }
          : undefined
      }
    >
      <div className="flex items-center gap-2 min-w-0 flex-1">
        {showExpandLeftFolio && onExpandLeftFolio && (
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
              onExpandLeftFolio();
            }}
            title="展开左侧扉页"
            className={`shrink-0 inline-flex items-center gap-0.5 rounded-full border px-2 py-0.5 text-[10.5px] transition-colors cursor-pointer ${
              isDarkResolvedSurface
                ? "border-white/20 bg-white/8 text-[#E5E7EB] hover:bg-white/16"
                : "border-[#C5A265]/65 bg-[#F6EFE0]/90 text-[#6B5030] hover:bg-[#EFE2C8]"
            }`}
          >
            <span>» 扉页</span>
          </button>
        )}
        <div className="flex shrink-0 items-center gap-1">
          {displayedTotalPages > 1 && (
            <button
              type="button"
              disabled={sending || activePageIndex <= 0}
              onClick={onFlipToPreviousPage}
              className="theater-marginalia-btn px-1 text-[13px] leading-none disabled:opacity-30"
              title="上一页（快捷键 ← 或 Alt + 滚轮）"
              aria-label="上一页"
            >
              ‹
            </button>
          )}
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
              onOpenChapterJump();
            }}
            style={
              isZeroChromeCanvas || isModernTavernSurface
                ? undefined
                : { fontFamily: "var(--font-grimoire)" }
            }
            className={
              isZeroChromeCanvas || isModernTavernSurface
                ? `shrink-0 inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] font-medium tabular-nums transition-colors cursor-pointer ${
                    isDarkResolvedSurface
                      ? "text-[#D1D5DB] hover:bg-white/10 hover:text-[#F9FAFB]"
                      : "text-[#374151] hover:bg-black/5 hover:text-[#111827]"
                  }`
                : "shrink-0 inline-flex items-center gap-1 rounded px-1 py-0.5 text-[10px] tracking-[0.18em] text-[#6E532E] uppercase transition-colors hover:bg-[#EFE4CE]/75 hover:text-[#7A2A34] cursor-pointer"
            }
            title={`第 ${displayedPageNumber} / ${displayedTotalPages} 幕（点击打开章节速览、页码直达与快捷删除）`}
          >
            {isZeroChromeCanvas || isModernTavernSurface ? (
              <span>
                第 {displayedPageNumber} / {displayedTotalPages} 幕 ▾
              </span>
            ) : (
              <>
                <span>
                  CAPUT {toRomanNumeral(displayedPageNumber)}
                  {displayedTotalPages > 1 ? ` · ${toRomanNumeral(displayedTotalPages)}` : ""}
                </span>
                <span className="font-mono text-[9.5px] tracking-normal opacity-80">
                  ({displayedPageNumber}/{displayedTotalPages}) ▾
                </span>
              </>
            )}
          </button>
          {displayedTotalPages > 1 && (
            <button
              type="button"
              disabled={sending || activePageIndex >= totalPages - 1}
              onClick={onFlipToNextPage}
              className="theater-marginalia-btn px-1 text-[13px] leading-none disabled:opacity-30"
              title="下一页（快捷键 → 或 Alt + 滚轮）"
              aria-label="下一页"
            >
              ›
            </button>
          )}
        </div>
        {displayedPageNumber === 1 &&
          classifiedActiveOpenings.length > 1 &&
          !sending &&
          activeSession &&
          activeCard &&
          (() => {
            const pos = Math.max(
              0,
              classifiedActiveOpenings.findIndex((g) => g.index === currentOpeningGreetingIndex),
            );
            const currentItem = classifiedActiveOpenings[pos];
            const prevItem = pos > 0 ? classifiedActiveOpenings[pos - 1] : null;
            const nextItem =
              pos < classifiedActiveOpenings.length - 1 ? classifiedActiveOpenings[pos + 1] : null;
            return (
              <div className="relative flex shrink-0 items-center gap-0.5 rounded-full border border-[var(--th-border,#D4BC93)] bg-[var(--th-bg-subtle,#F8F0DF)] px-1.5 py-0.5 text-[10.5px] text-[var(--th-ink-secondary,#6E5332)]">
                <button
                  type="button"
                  disabled={!prevItem || switchingGreeting}
                  onClick={() => prevItem && onSwitchOpeningGreeting(prevItem.index)}
                  className="px-1 leading-none text-[var(--th-ink-muted,#7E5E36)] hover:text-[var(--th-accent,#8E3535)] disabled:opacity-30 cursor-pointer"
                  title="上一个开场白"
                  aria-label="上一个开场白"
                >
                  ‹
                </button>
                <button
                  type="button"
                  disabled={switchingGreeting}
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    onOpenOpeningPicker(activeCard);
                  }}
                  className="inline-flex items-center gap-1.5 px-1 font-medium text-[var(--th-ink-primary,#5A3F22)] hover:text-[var(--th-accent,#8E3535)] cursor-pointer"
                  title="打开双栏开场白预览器：完整阅读正文并区分正文开局、交互入口与占位符"
                >
                  <span>
                    {switchingGreeting
                      ? "切换中…"
                      : `开场白 ${pos + 1}/${classifiedActiveOpenings.length}`}
                  </span>
                  {currentItem && currentItem.kind !== "narrative" && (
                    <span
                      className={`rounded px-1 py-[0.5px] text-[9px] font-medium ${
                        currentItem.kind === "interactive_launcher"
                          ? "bg-[var(--th-accent-soft,rgba(56,72,126,0.14))] text-[var(--th-accent,#2B3E73)]"
                          : currentItem.kind === "prompt_seed"
                            ? "bg-[var(--th-bg-hover,rgba(197,162,101,0.18))] text-[var(--th-ink-secondary,#7A4B1C)]"
                            : "bg-[var(--th-danger-soft,rgba(158,59,73,0.14))] text-[var(--th-danger,#8E3220)]"
                      }`}
                    >
                      {currentItem.kind === "interactive_launcher"
                        ? "交互"
                        : currentItem.kind === "prompt_seed"
                          ? "AI触发"
                          : "占位符"}
                    </span>
                  )}
                  <span className="text-[9px] opacity-75">▾</span>
                </button>
                <button
                  type="button"
                  disabled={!nextItem || switchingGreeting}
                  onClick={() => nextItem && onSwitchOpeningGreeting(nextItem.index)}
                  className="px-1 leading-none text-[var(--th-ink-muted,#7E5E36)] hover:text-[var(--th-accent,#8E3535)] disabled:opacity-30 cursor-pointer"
                  title="下一个开场白"
                  aria-label="下一个开场白"
                >
                  ›
                </button>
              </div>
            );
          })()}
        {!showLeftFolio && activeCard && (
          <>
            <span
              className={`h-3 w-px shrink-0 ${
                isModernTavernSurface ? "bg-current opacity-15" : "bg-[#C5A265]/40"
              }`}
              aria-hidden="true"
            />
            <div className="flex min-w-0 items-center gap-1.5">
              {(avatarSrc || spriteSrc) && (
                <img
                  src={avatarSrc ?? spriteSrc ?? ""}
                  alt={activeCard.name}
                  className={`h-5 w-5 shrink-0 rounded-full border object-cover ${
                    isModernTavernSurface ? "" : "border-[#C5A265]/55"
                  }`}
                  style={
                    isModernTavernSurface
                      ? { borderColor: "var(--card-border, rgba(148, 163, 184, 0.35))" }
                      : undefined
                  }
                />
              )}
              <span
                style={{ fontFamily: "var(--font-display)" }}
                title={activeCard.name}
                className={`max-w-[200px] truncate text-[14px] leading-tight font-semibold ${
                  isModernTavernSurface
                    ? isDarkResolvedSurface
                      ? "text-[#F3F4F6]"
                      : "text-[#1F2328]"
                    : "text-[#2B231E]"
                }`}
              >
                {activeCard.name}
              </span>
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  onOpenWorldbookInspector();
                }}
                className={
                  isModernTavernSurface
                    ? "theater-modern-pill !py-[1px] !px-2 !text-[12px]"
                    : "shrink-0 rounded-full border border-[#C5A265]/45 bg-[#FBF6EA]/85 px-2 py-[1px] font-serif text-[12px] leading-tight text-[#38487E] hover:border-[#38487E]/50 cursor-pointer"
                }
                title={
                  (linkedWorldbookCount ?? activeCard.linkedWorldbooks?.length ?? 0) > 0
                    ? `查看本卡世界书与拼装透视（含 ${linkedWorldbookCount ?? activeCard.linkedWorldbooks?.length ?? 0} 本卡绑外挂世界书）`
                    : "查看本卡世界书与拼装透视"
                }
              >
                世界书 {activeWorldbookEntryCount ?? activeCard.lorebook?.length ?? 0}
                {(linkedWorldbookCount ?? activeCard.linkedWorldbooks?.length ?? 0) > 0 && (
                  <span className="ml-1 text-[10.5px] opacity-80">
                    🔗{linkedWorldbookCount ?? activeCard.linkedWorldbooks?.length ?? 0}
                  </span>
                )}
              </button>
            </div>
          </>
        )}
        {(() => {
          const speakerLabel = currentBeat?.speakerId ?? activeCard?.name ?? "旁白";
          // Avoid duplicate card title right beside the Left Folio frontispiece or compact card chip when identical.
          if (activeCard?.name && speakerLabel.trim() === activeCard.name.trim()) {
            return null;
          }
          return (
            <>
              <span className="h-3 w-px shrink-0 bg-[var(--th-border,rgba(197,162,101,0.4))]" aria-hidden="true" />
              <span
                style={isModernTavernSurface ? undefined : { fontFamily: "var(--font-display)" }}
                title={speakerLabel}
                className={`text-[14px] font-semibold tracking-[0.04em] truncate ${
                  isModernTavernSurface
                    ? isDarkResolvedSurface
                      ? "text-[#F3F4F6]"
                      : "text-[#1F2328]"
                    : "text-[#2B231E]"
                }`}
              >
                {speakerLabel}
              </span>
            </>
          );
        })()}
      </div>

      {/* Quiet Marginalia Actions: Draft Switcher + 朗读 · 润色 · 续写 · 重演 · 删除 · 从此分岔 */}
      {activeSession && !sending && (
        <div className="flex items-center gap-2 shrink-0 font-serif text-[13px]">
          {currentStoryNode && currentNodeSiblings.length > 1 && (
            <div
              className={`flex items-center gap-1 ${
                isModernTavernSurface
                  ? isDarkResolvedSurface
                    ? "text-[#D1D5DB] font-sans tabular-nums"
                    : "text-[#374151] font-sans tabular-nums"
                  : "text-[#8E6F42] font-serif"
              }`}
            >
              <button
                type="button"
                disabled={currentSiblingIdx <= 0}
                onClick={() => {
                  const prevSib = currentNodeSiblings[currentSiblingIdx - 1];
                  if (prevSib) onSelectTreeNode(prevSib.id, true);
                }}
                className="theater-marginalia-btn px-1 text-[12px]"
                title="切换上一版草稿"
              >
                ‹
              </button>
              <span className="text-[11px]">
                稿 {currentSiblingIdx + 1}/{currentNodeSiblings.length}
              </span>
              <button
                type="button"
                disabled={currentSiblingIdx >= currentNodeSiblings.length - 1}
                onClick={() => {
                  const nextSib = currentNodeSiblings[currentSiblingIdx + 1];
                  if (nextSib) onSelectTreeNode(nextSib.id, true);
                }}
                className="theater-marginalia-btn px-1 text-[12px]"
                title="切换下一版草稿"
              >
                ›
              </button>
            </div>
          )}

          {(onToggleStatusDock ||
            (hasPresetMetaNotes && presetMetaNotes) ||
            Boolean(resumeSnapshot?.hasContent) ||
            (isViewingHistory && Boolean(onReturnToContinuePoint))) && (
            <div className="flex items-center gap-1.5 opacity-100">
              {isViewingHistory && onReturnToContinuePoint && (
                <button
                  type="button"
                  data-testid="chapter-return-continue-btn"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    onReturnToContinuePoint();
                  }}
                  className={
                    isModernTavernSurface
                      ? "theater-modern-pill is-active !py-[1px] !px-2.5 !text-[12px] inline-flex items-center gap-1 font-medium"
                      : "inline-flex items-center gap-1 rounded-full border border-[#9E3B49]/50 bg-[#9E3B49]/12 px-2.5 py-[1.5px] font-sans text-[12px] font-medium text-[#7A2A34] transition-colors hover:bg-[#9E3B49]/20 cursor-pointer"
                  }
                  title={`返回续写锚点（第 ${continuePageNumber ?? totalPages} 幕并恢复原滚动位置）`}
                >
                  <span>↩ 返回第 {continuePageNumber ?? totalPages} 幕</span>
                </button>
              )}
              {resumeSnapshot?.hasContent && (
                <button
                  ref={resumeTriggerRef}
                  type="button"
                  data-testid="chapter-resume-btn"
                  aria-expanded={resumeOpen}
                  aria-haspopup="dialog"
                  onClick={(e) => {
                    e.stopPropagation();
                    theaterFoley.playClick("soft");
                    setMetaPopoverOpen(false);
                    setMoreActionsOpen(false);
                    setResumeOpen((prev) => !prev);
                  }}
                  className={
                    isModernTavernSurface
                      ? `theater-modern-pill !py-[1px] !px-2.5 !text-[12.5px] inline-flex items-center gap-1 ${
                          resumeOpen ? "is-active" : ""
                        }`
                      : `theater-marginalia-btn inline-flex items-center gap-1 text-[13px] ${
                          resumeOpen ? "active" : ""
                        }`
                  }
                  title="零消耗本地「前情」速览（严格限定在当前幕之前，绝不剧透后续剧情）"
                >
                  <ResumeBookIcon className="h-3 w-3" />
                  <span>前情</span>
                </button>
              )}
              {onToggleStatusDock && (
                <button
                  type="button"
                  data-testid="chapter-status-dock-btn"
                  onClick={() => {
                    theaterFoley.playDrawerRustle();
                    onToggleStatusDock();
                  }}
                  aria-pressed={statusDockOpen}
                  className={
                    isModernTavernSurface
                      ? `theater-modern-pill !py-[1px] !px-2.5 !text-[12.5px] inline-flex items-center gap-1 ${
                          statusDockOpen ? "is-active" : ""
                        }`
                      : `theater-marginalia-btn inline-flex items-center gap-1 text-[13px] ${
                          statusDockOpen ? "active" : ""
                        }`
                  }
                  title={
                    statusDockOpen
                      ? "收起右侧统一状态栏（不遮挡正文）"
                      : hasCardStatusBar
                        ? "在右侧常驻展开状态栏（优先显示卡内状态，可一键切换剧场账簿）"
                        : "在右侧常驻展开剧场状态与世界账簿"
                  }
                >
                  <StatusDockIcon className="h-3 w-3" />
                  <span>状态栏</span>
                  {hasCardStatusBar && (
                    <span
                      className="h-1.5 w-1.5 rounded-full"
                      style={{
                        backgroundColor: isModernTavernSurface
                          ? "var(--card-accent, #6B7280)"
                          : "#9E3B49",
                      }}
                      aria-hidden="true"
                    />
                  )}
                </button>
              )}
              {hasPresetMetaNotes && presetMetaNotes && (
                <div className="relative">
                  <button
                    ref={metaTriggerRef}
                    type="button"
                    data-testid="chapter-preset-meta-btn"
                    aria-expanded={metaPopoverOpen}
                    aria-haspopup="dialog"
                    onClick={(e) => {
                      e.stopPropagation();
                      theaterFoley.playClick("soft");
                      setMetaPopoverOpen((prev) => {
                        const next = !prev;
                        if (next) {
                          if (!selectedMetaNoteId && presetMetaNotes[0]) {
                            setSelectedMetaNoteId(presetMetaNotes[0].id);
                          }
                          const pos = computeMetaPopoverPos();
                          if (pos) setMetaPopoverPos(pos);
                        }
                        return next;
                      });
                    }}
                    className={
                      isModernTavernSurface
                        ? `theater-modern-pill !py-[1px] !px-2.5 !text-[12.5px] inline-flex items-center gap-1 ${
                            metaPopoverOpen ? "is-active" : ""
                          }`
                        : `theater-marginalia-btn inline-flex items-center gap-1 text-[13px] ${
                            metaPopoverOpen ? "active" : ""
                          }`
                    }
                    title={`查看本幕预设附注与小结（共 ${presetMetaNotes.length} 项）`}
                  >
                    <SparklesIcon className="h-3 w-3" />
                    <span>
                      附注{presetMetaNotes.length > 1 ? ` (${presetMetaNotes.length})` : ""}
                    </span>
                  </button>

                  {metaPopoverOpen &&
                    activeMetaNote &&
                    metaPopoverPos &&
                    typeof document !== "undefined" &&
                    createPortal(
                      <div
                        ref={metaPopoverRef}
                        data-testid="chapter-preset-meta-popover"
                        role="dialog"
                        aria-label="本幕附注"
                        onClick={(e) => e.stopPropagation()}
                        style={{
                          top: `${metaPopoverPos.top}px`,
                          left: `${metaPopoverPos.left}px`,
                          width: `${metaPopoverPos.width}px`,
                        }}
                        className="th-popover-surface fixed z-[var(--th-z-popover,60)] max-w-[calc(100vw-24px)] overflow-hidden rounded-[var(--th-radius-card,12px)] border border-[var(--th-border,#C5A265)] bg-[var(--th-bg-surface,#FBF6EA)] text-[var(--th-ink-primary,#3B2C1E)] shadow-[var(--th-shadow-popover,0_12px_32px_rgba(72,54,34,0.18))] font-sans tracking-normal backdrop-blur-md"
                      >
                        <div className="flex items-center justify-between gap-2 border-b border-[var(--th-border,#E3D2B2)] bg-[var(--th-bg-subtle,#F4EAD5)] px-2.5 py-2">
                          <div className="flex min-w-0 flex-1 flex-wrap items-center gap-1">
                            {presetMetaNotes.map((note) => {
                              const isSelected = activeMetaNote.id === note.id;
                              return (
                                <button
                                  key={note.id}
                                  type="button"
                                  data-testid="preset-meta-pill"
                                  data-meta-kind={note.kind}
                                  aria-pressed={isSelected}
                                  onClick={() => {
                                    theaterFoley.playClick("soft");
                                    setSelectedMetaNoteId(note.id);
                                  }}
                                  className={`inline-flex h-6 max-w-[160px] items-center gap-1 rounded-full border px-2.5 text-[12px] leading-none transition-colors cursor-pointer select-none ${
                                    isSelected
                                      ? "border-[var(--th-accent,#9E3B49)] bg-[var(--th-accent-soft,rgba(158,59,73,0.12))] text-[var(--th-ink-primary,#3B2C1E)] font-medium"
                                      : "border-[var(--th-border,rgba(197,162,101,0.45))] bg-[var(--th-bg-elevated,#FFFDF8)] text-[var(--th-ink-muted,#7A664E)] hover:border-[var(--th-border-strong,#C5A265)] hover:bg-[var(--th-bg-hover,rgba(235,224,202,0.72))] hover:text-[var(--th-ink-primary,#3B2C1E)]"
                                  }`}
                                >
                                  <span className="truncate">{note.label}</span>
                                </button>
                              );
                            })}
                          </div>
                          <button
                            type="button"
                            onClick={() => {
                              theaterFoley.playClick("soft");
                              setMetaPopoverOpen(false);
                            }}
                            title="关闭 (Esc)"
                            aria-label="关闭附注"
                            className="inline-flex h-6 w-6 shrink-0 items-center justify-center rounded-md text-[14px] leading-none text-[var(--th-ink-muted,#7A664E)] transition-colors hover:bg-[var(--th-bg-hover,rgba(231,213,179,0.7))] hover:text-[var(--th-ink-primary,#2A1F19)] cursor-pointer"
                          >
                            ×
                          </button>
                        </div>
                        <div
                          data-testid="preset-meta-body"
                          style={{ maxHeight: `${metaPopoverPos.maxBodyHeight}px` }}
                          className="overflow-y-auto px-3.5 py-2.5 text-[12.5px] leading-[1.7] select-text break-words"
                        >
                          {activeMetaNote.isHtml ? (
                            <div
                              className="[&_p]:my-1 [&_ul]:my-1 [&_ul]:list-disc [&_ul]:pl-4 [&_ol]:my-1 [&_ol]:list-decimal [&_ol]:pl-4 [&_li]:my-0.5 [&_blockquote]:my-1 [&_blockquote]:border-l-2 [&_blockquote]:border-current/25 [&_blockquote]:pl-2.5 [&_blockquote]:opacity-85 [&_code]:rounded [&_code]:bg-current/10 [&_code]:px-1 [&_code]:text-[0.92em]"
                              dangerouslySetInnerHTML={{
                                __html: sanitizePresetMetaLightHtml(activeMetaNote.content),
                              }}
                            />
                          ) : (
                            <div className="whitespace-pre-line">{activeMetaNote.content}</div>
                          )}
                        </div>
                      </div>,
                      getTheaterPortalContainer(),
                    )}
                </div>
              )}
            </div>
          )}

          {isCompactViewport ? (
            <div className="flex items-center gap-1">
              {onToggleReadPage && (
                <button
                  type="button"
                  data-testid="chapter-read-btn"
                  onClick={(e) => {
                    e.stopPropagation();
                    theaterFoley.playClick("soft");
                    onToggleReadPage();
                  }}
                  className={
                    isModernTavernSurface
                      ? `theater-modern-pill inline-flex shrink-0 items-center gap-1 whitespace-nowrap !py-[2px] !px-2 !text-[11px] ${
                          readerStatus !== "idle" ? "is-active" : ""
                        }`
                      : `theater-marginalia-btn inline-flex shrink-0 items-center gap-1 whitespace-nowrap text-[11px] ${
                          readerStatus !== "idle" ? "active" : ""
                        }`
                  }
                  title={
                    readerStatus !== "idle"
                      ? "停止本页语音朗读"
                      : "语音朗读本页正文（支持旁白/对白双轨声线）"
                  }
                  aria-pressed={readerStatus !== "idle"}
                >
                  <ReaderWaveformIcon
                    active={readerStatus === "playing" || readerStatus === "loading"}
                    className="h-3 w-3 shrink-0"
                  />
                  <span>{readerStatus !== "idle" ? "停读" : "朗读"}</span>
                </button>
              )}
              {currentStoryNode && (
                <button
                  ref={moreActionsTriggerRef}
                  type="button"
                  data-testid="chapter-more-actions-btn"
                  aria-expanded={moreActionsOpen}
                  aria-haspopup="dialog"
                  onClick={(e) => {
                    e.stopPropagation();
                    theaterFoley.playClick("soft");
                    setResumeOpen(false);
                    setMetaPopoverOpen(false);
                    setMoreActionsOpen((prev) => !prev);
                  }}
                  className={
                    isModernTavernSurface
                      ? `theater-modern-pill !py-[1px] !px-2 !text-[13px] leading-none ${
                          moreActionsOpen ? "is-active" : ""
                        }`
                      : `theater-marginalia-btn px-1.5 text-[14px] leading-none ${
                          moreActionsOpen ? "active" : ""
                        }`
                  }
                  title="更多章节操作（润色 / 续写 / 重演 / 删除）"
                  aria-label="更多章节操作"
                >
                  ⋯
                </button>
              )}
            </div>
          ) : (
            <div
              className={`flex items-center gap-1.5 transition-opacity ${
                isModernTavernSurface
                  ? "opacity-85 group-hover/page:opacity-100 focus-within:opacity-100"
                  : "opacity-55 group-hover/page:opacity-100 focus-within:opacity-100"
              }`}
            >
              {onToggleReadPage && (
                <button
                  type="button"
                  data-testid="chapter-read-btn"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    onToggleReadPage();
                  }}
                  className={`theater-marginalia-btn inline-flex items-center gap-1 text-[11px] ${
                    readerStatus !== "idle" ? "active" : ""
                  }`}
                  title={
                    readerStatus !== "idle"
                      ? "停止本页语音朗读"
                      : "使用本地中文语音朗读本页正文（支持旁白/对白双轨声线）"
                  }
                  aria-pressed={readerStatus !== "idle"}
                >
                  <ReaderWaveformIcon
                    active={readerStatus === "playing" || readerStatus === "loading"}
                    className="h-3 w-3"
                  />
                  <span>{readerStatus !== "idle" ? "停读" : "朗读"}</span>
                </button>
              )}
              {currentStoryNode && (
                <>
                  <button
                    type="button"
                    onClick={onStartEditCurrentPage}
                    className={`theater-marginalia-btn text-[11px] ${editingNodeId ? "active" : ""}`}
                    title="原位修改本页正文与台词"
                  >
                    润色
                  </button>
                  <button
                    type="button"
                    onClick={onContinueCurrentPage}
                    className="theater-marginalia-btn text-[11px]"
                    title="紧接本页末尾原地续写（适合回复被截断或意犹未尽时补全）"
                  >
                    续写
                  </button>
                  <button
                    type="button"
                    onClick={onRegenerateCurrentPage}
                    className="theater-marginalia-btn text-[11px]"
                    title="保留当前版本，重新生成一版新草稿 (R)"
                  >
                    重演
                  </button>
                  {storyNodesCount > 1 && (
                    <button
                      type="button"
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        const entry = chapterIndexEntries[activePageIndex];
                        if (entry) onRequestDeleteChapter(entry);
                      }}
                      className="theater-marginalia-btn text-[11px] hover:!text-[#9E3B49]"
                      title="删除本页章节（连按两次 D 快捷仅删本页，或 Shift+Delete 打开删除选项）"
                    >
                      删除
                    </button>
                  )}
                  {isViewingHistory && (
                    <button
                      type="button"
                      onClick={() => onSelectTreeNode(currentStoryNode.id, false)}
                      className="theater-marginalia-btn active text-[11px]"
                      title="从此页分岔继续（原后续分支仍保留在分支树中）"
                    >
                      从此分岔
                    </button>
                  )}
                </>
              )}
            </div>
          )}

          {/* Zero-LLM Spoiler-Safe 「前情」 Resume Sheet (portaled to document.body, zero iframe intrusion) */}
          {resumeSnapshot && (
            <TheaterCollapsibleSheet
              open={resumeOpen}
              onClose={() => setResumeOpen(false)}
              anchorRef={resumeTriggerRef}
              title={`前情速览 · 第 ${resumeSnapshot.displayedPageNumber} 幕`}
              subtitle={resumeSnapshot.timeAgo || undefined}
              headerExtra={
                resumeSnapshot.isHistoricalView ? (
                  <span
                    className={`rounded-full border px-2 py-0.5 text-[10.5px] font-medium ${
                      isDarkResolvedSurface
                        ? "border-emerald-400/35 bg-emerald-500/12 text-emerald-200"
                        : "border-emerald-700/30 bg-emerald-600/10 text-emerald-800"
                    }`}
                  >
                    无剧透视角
                  </span>
                ) : null
              }
              isModernTavernSurface={isModernTavernSurface}
              isDarkResolvedSurface={isDarkResolvedSurface}
              maxDesktopWidth={396}
              sheetId="theater-resume"
              testId="chapter-resume-sheet"
            >
              <div className="space-y-2.5">
                {resumeSnapshot.sceneLine && (
                  <div
                    className={`rounded-lg border px-2.5 py-1.5 text-[12px] ${
                      isDarkResolvedSurface
                        ? "border-white/10 bg-white/[0.04]"
                        : isModernTavernSurface
                          ? "border-black/8 bg-black/[0.025]"
                          : "border-[#D8C39E]/65 bg-[#F5ECD9]/75"
                    }`}
                  >
                    <div className="text-[10.5px] font-medium opacity-65">当前场景</div>
                    <div className="mt-0.5 font-medium">{resumeSnapshot.sceneLine}</div>
                  </div>
                )}

                {resumeSnapshot.chronicleExcerpt && (
                  <div className="space-y-0.5">
                    <div className="flex items-center justify-between text-[11px] font-medium opacity-70">
                      <span>{resumeSnapshot.chronicleExcerpt.title}</span>
                    </div>
                    <p className="text-[12px] leading-[1.65] opacity-90">
                      {resumeSnapshot.chronicleExcerpt.text}
                    </p>
                  </div>
                )}

                {resumeSnapshot.recentTurns.length > 0 && (
                  <div className="space-y-1.5">
                    <div className="text-[11px] font-medium opacity-70">前序剧情</div>
                    <div className="space-y-1.5">
                      {resumeSnapshot.recentTurns.map((turn) => (
                        <div
                          key={turn.nodeId}
                          className={`rounded-lg border px-2.5 py-1.5 text-[12px] ${
                            isDarkResolvedSurface
                              ? "border-white/8 bg-white/[0.025]"
                              : isModernTavernSurface
                                ? "border-black/8 bg-black/[0.02]"
                                : "border-[#DFCFAF]/65 bg-[#FAF3E4]/75"
                          }`}
                        >
                          <div className="flex items-center justify-between gap-2 text-[11px] opacity-65">
                            <span>第 {turn.pageNumber} 幕</span>
                            {turn.speaker && <span className="truncate">{turn.speaker}</span>}
                          </div>
                          {turn.userPrompt && (
                            <div className="mt-0.5 truncate text-[11.5px] opacity-75">
                              「{turn.userPrompt}」
                            </div>
                          )}
                          <div className="mt-0.5 leading-[1.55] opacity-92">{turn.excerpt}</div>
                        </div>
                      ))}
                    </div>
                  </div>
                )}

                {(resumeSnapshot.presentCharacters.length > 0 ||
                  resumeSnapshot.activeThreads.length > 0) && (
                  <div className="space-y-1.5">
                    {resumeSnapshot.presentCharacters.length > 0 && (
                      <div className="flex flex-wrap items-center gap-1">
                        <span className="mr-0.5 text-[11px] opacity-65">在场</span>
                        {resumeSnapshot.presentCharacters.map((name) => (
                          <span
                            key={name}
                            className={`rounded-full border px-2 py-0.5 text-[11px] ${
                              isDarkResolvedSurface
                                ? "border-white/12 bg-white/[0.05] text-[#E5E7EB]"
                                : isModernTavernSurface
                                  ? "border-black/10 bg-black/[0.03] text-[#374151]"
                                  : "border-[#C5A265]/45 bg-[#F4EBD7]/85 text-[#5A4228]"
                            }`}
                          >
                            {name}
                          </span>
                        ))}
                      </div>
                    )}
                    {resumeSnapshot.activeThreads.length > 0 && (
                      <ul className="space-y-1 text-[12px] leading-[1.55] opacity-90">
                        {resumeSnapshot.activeThreads.map((item, idx) => (
                          <li key={idx} className="flex items-start gap-1.5">
                            <span className="mt-[2px] text-[10px] opacity-60">•</span>
                            <span className="min-w-0 flex-1">{item}</span>
                          </li>
                        ))}
                      </ul>
                    )}
                  </div>
                )}

                <div className="flex items-center justify-between gap-2 border-t border-current/10 pt-2 text-[11px] opacity-75">
                  <span>本地零消耗速览</span>
                  <div className="flex items-center gap-2">
                    {resumeSnapshot.hasNativeCardStatusBar && onOpenStatusDockFromResume && (
                      <button
                        type="button"
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          setResumeOpen(false);
                          onOpenStatusDockFromResume();
                        }}
                        className="font-medium underline-offset-2 hover:underline cursor-pointer"
                      >
                        打开状态栏 →
                      </button>
                    )}
                    {isViewingHistory && onReturnToContinuePoint && (
                      <button
                        type="button"
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          setResumeOpen(false);
                          onReturnToContinuePoint();
                        }}
                        className="font-medium underline-offset-2 hover:underline cursor-pointer"
                      >
                        ↩ 返回第 {continuePageNumber ?? totalPages} 幕
                      </button>
                    )}
                  </div>
                </div>
              </div>
            </TheaterCollapsibleSheet>
          )}

          {/* Compact Viewport Folded Editorial Actions Sheet (`⋯`) */}
          {isCompactViewport && currentStoryNode && (
            <TheaterCollapsibleSheet
              open={moreActionsOpen}
              onClose={() => setMoreActionsOpen(false)}
              anchorRef={moreActionsTriggerRef}
              title={`第 ${displayedPageNumber} 幕操作`}
              isModernTavernSurface={isModernTavernSurface}
              isDarkResolvedSurface={isDarkResolvedSurface}
              maxDesktopWidth={320}
              sheetId="theater-chapter-actions"
              testId="chapter-more-actions-sheet"
            >
              <div className="grid grid-cols-2 gap-2">
                <button
                  type="button"
                  onClick={() => {
                    setMoreActionsOpen(false);
                    onStartEditCurrentPage();
                  }}
                  className="flex min-h-[40px] items-center justify-center rounded-lg border border-current/15 px-3 py-2 text-[13px] font-medium hover:bg-current/8 cursor-pointer"
                >
                  润色本页
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setMoreActionsOpen(false);
                    onContinueCurrentPage();
                  }}
                  className="flex min-h-[40px] items-center justify-center rounded-lg border border-current/15 px-3 py-2 text-[13px] font-medium hover:bg-current/8 cursor-pointer"
                >
                  原地续写
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setMoreActionsOpen(false);
                    onRegenerateCurrentPage();
                  }}
                  className="flex min-h-[40px] items-center justify-center rounded-lg border border-current/15 px-3 py-2 text-[13px] font-medium hover:bg-current/8 cursor-pointer"
                >
                  重演一版
                </button>
                {storyNodesCount > 1 && (
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      setMoreActionsOpen(false);
                      const entry = chapterIndexEntries[activePageIndex];
                      if (entry) onRequestDeleteChapter(entry);
                    }}
                    className="flex min-h-[40px] items-center justify-center rounded-lg border border-[#9E3B49]/40 bg-[#9E3B49]/8 px-3 py-2 text-[13px] font-medium text-[#9E3B49] hover:bg-[#9E3B49]/15 cursor-pointer"
                  >
                    删除本幕
                  </button>
                )}
                {isViewingHistory && (
                  <button
                    type="button"
                    onClick={() => {
                      setMoreActionsOpen(false);
                      onSelectTreeNode(currentStoryNode.id, false);
                    }}
                    className="col-span-2 flex min-h-[40px] items-center justify-center rounded-lg border border-current/20 bg-current/6 px-3 py-2 text-[13px] font-medium hover:bg-current/12 cursor-pointer"
                  >
                    从此幕分岔续写
                  </button>
                )}
              </div>
            </TheaterCollapsibleSheet>
          )}
        </div>
      )}
    </div>
  );
});
