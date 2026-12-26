import React, { useCallback, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { theaterOverlayStore } from "./stores";
import { isTheaterMobileRuntime, useIsCompactViewport } from "./utils/mobileRuntime";

export interface TheaterCollapsibleSheetProps {
  open: boolean;
  onClose: () => void;
  anchorRef?: React.RefObject<HTMLElement | null>;
  title: string;
  subtitle?: string;
  headerExtra?: React.ReactNode;
  isModernTavernSurface: boolean;
  isDarkResolvedSurface: boolean;
  maxDesktopWidth?: number;
  sheetId: string;
  testId?: string;
  children: React.ReactNode;
}

interface DesktopPopoverRect {
  top: number;
  left: number;
  width: number;
  maxBodyHeight: number;
}

interface VisualViewportMetrics {
  keyboardInset: number;
  viewportHeight: number;
}

function readVisualViewportMetrics(): VisualViewportMetrics {
  if (typeof window === "undefined") {
    return { keyboardInset: 0, viewportHeight: 720 };
  }
  const vv = window.visualViewport;
  if (!vv) {
    return { keyboardInset: 0, viewportHeight: window.innerHeight };
  }
  const keyboardInset = Math.max(0, Math.round(window.innerHeight - vv.height - vv.offsetTop));
  return {
    keyboardInset,
    viewportHeight: Math.round(vv.height),
  };
}

/**
 * Reusable zero-iframe portaled collapsible sheet:
 * - Desktop (>768px): anchored compact popover (`<= 400px`, `z-[120]`)
 * - Mobile/compact (`<= 768px` or Android runtime): bottom-anchored sheet with
 *   `window.visualViewport` IME clearance, `env(safe-area-inset-bottom)`,
 *   and guarded `popstate` hardware back-button dismissal.
 */
export const TheaterCollapsibleSheet: React.FC<TheaterCollapsibleSheetProps> = ({
  open,
  onClose,
  anchorRef,
  title,
  subtitle,
  headerExtra,
  isModernTavernSurface,
  isDarkResolvedSurface,
  maxDesktopWidth = 400,
  sheetId,
  testId,
  children,
}) => {
  const isCompactViewport = useIsCompactViewport();
  const isMobileRuntime = isTheaterMobileRuntime();
  const isSheetMode = isCompactViewport || isMobileRuntime;

  const panelRef = useRef<HTMLDivElement | null>(null);
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  const [desktopPos, setDesktopPos] = useState<DesktopPopoverRect | null>(null);
  const [vvMetrics, setVvMetrics] = useState<VisualViewportMetrics>(readVisualViewportMetrics);

  const computeDesktopPos = useCallback((): DesktopPopoverRect | null => {
    if (typeof window === "undefined") return null;
    const margin = 12;
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const clampedMaxW = Math.min(400, Math.max(240, maxDesktopWidth));
    const width = Math.min(clampedMaxW, Math.max(240, vw - margin * 2));
    const triggerEl = anchorRef?.current ?? null;
    if (!triggerEl) {
      return {
        top: Math.max(margin, 56),
        left: Math.max(margin, Math.round((vw - width) / 2)),
        width,
        maxBodyHeight: Math.max(160, Math.min(380, vh - 140)),
      };
    }
    const rect = triggerEl.getBoundingClientRect();
    const preferredLeft = rect.right - width;
    const left = Math.max(margin, Math.min(preferredLeft, vw - margin - width));
    const spaceBelow = vh - rect.bottom - margin;
    const spaceAbove = rect.top - margin;
    let top: number;
    let maxBodyHeight: number;
    if (spaceBelow >= 200 || spaceBelow >= spaceAbove) {
      top = Math.max(margin, Math.min(rect.bottom + 6, Math.max(margin, vh - 180)));
      maxBodyHeight = Math.max(140, Math.min(360, vh - top - 64));
    } else {
      const targetHeight = Math.min(380, Math.max(180, spaceAbove - 10));
      top = Math.max(margin, rect.top - targetHeight - 6);
      maxBodyHeight = Math.max(140, targetHeight - 52);
    }
    return { top, left, width, maxBodyHeight };
  }, [anchorRef, maxDesktopWidth]);

  // Register in Theater's local popover counter so Esc & global shortcuts stay coordinated
  useEffect(() => {
    if (!open) return;
    theaterOverlayStore.adjustLocalPopoverCount(1);
    return () => theaterOverlayStore.adjustLocalPopoverCount(-1);
  }, [open]);

  // Track visualViewport IME clearance in bottom-sheet mode
  useEffect(() => {
    if (!open || !isSheetMode || typeof window === "undefined") return;
    const syncVv = () => setVvMetrics(readVisualViewportMetrics());
    syncVv();
    const vv = window.visualViewport;
    if (vv) {
      vv.addEventListener("resize", syncVv);
      vv.addEventListener("scroll", syncVv);
    }
    window.addEventListener("resize", syncVv);
    return () => {
      if (vv) {
        vv.removeEventListener("resize", syncVv);
        vv.removeEventListener("scroll", syncVv);
      }
      window.removeEventListener("resize", syncVv);
    };
  }, [open, isSheetMode]);

  // Guarded popstate back-button handling on mobile/compact sheet mode
  useEffect(() => {
    if (!open || !isSheetMode || typeof window === "undefined") return;
    let pushed = false;
    let closedByPopState = false;
    try {
      window.history.pushState({ elainaSheet: sheetId }, "");
      pushed = true;
    } catch {
      pushed = false;
    }
    const onPopState = () => {
      closedByPopState = true;
      onCloseRef.current();
    };
    window.addEventListener("popstate", onPopState);
    return () => {
      window.removeEventListener("popstate", onPopState);
      if (pushed && !closedByPopState) {
        try {
          const st = window.history.state as { elainaSheet?: string } | null;
          if (st?.elainaSheet === sheetId) {
            window.history.back();
          }
        } catch {
          // ignore history rollback errors in restricted webviews
        }
      }
    };
  }, [open, isSheetMode, sheetId]);

  // Desktop anchoring + outside-click + Escape dismissal
  useEffect(() => {
    if (!open) {
      setDesktopPos(null);
      return;
    }
    const syncPos = () => {
      if (!isSheetMode) {
        const next = computeDesktopPos();
        if (next) setDesktopPos(next);
      }
    };
    syncPos();

    const handlePointerDown = (e: MouseEvent) => {
      const target = e.target as Node | null;
      if (
        (anchorRef?.current && target && anchorRef.current.contains(target)) ||
        (panelRef.current && target && panelRef.current.contains(target))
      ) {
        return;
      }
      onCloseRef.current();
    };
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        e.stopImmediatePropagation();
        onCloseRef.current();
      }
    };
    const handleScroll = (e: Event) => {
      if (isSheetMode) return;
      if (panelRef.current && e.target instanceof Node && panelRef.current.contains(e.target)) {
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
  }, [open, isSheetMode, anchorRef, computeDesktopPos]);

  if (!open || typeof document === "undefined") return null;

  const surfaceClass = isDarkResolvedSurface
    ? "border-white/15 bg-[#1B1E26]/98 text-[#E5E7EB] shadow-[0_14px_38px_rgba(0,0,0,0.55)] backdrop-blur-md"
    : isModernTavernSurface
      ? "border-black/12 bg-white/98 text-[#1F2937] shadow-[0_12px_34px_rgba(15,23,42,0.16)] backdrop-blur-md"
      : "border-[#C5A265]/65 bg-[#FBF6EA]/98 text-[#3B2C1E] shadow-[0_12px_34px_rgba(72,54,34,0.20)] backdrop-blur-md";

  const headerClass = isDarkResolvedSurface
    ? "border-white/10 bg-white/[0.03]"
    : isModernTavernSurface
      ? "border-black/8 bg-black/[0.02]"
      : "border-[#E3D2B2]/80 bg-[#F4EAD5]/85";

  const closeBtnClass = isDarkResolvedSurface
    ? "text-[#9CA3AF] hover:bg-white/10 hover:text-[#F9FAFB]"
    : isModernTavernSurface
      ? "text-[#6B7280] hover:bg-black/6 hover:text-[#111827]"
      : "text-[#7A664E] hover:bg-[#E7D5B3]/70 hover:text-[#2A1F19]";

  if (isSheetMode) {
    const sheetMaxHeightPx = Math.max(220, Math.round(vvMetrics.viewportHeight - 64));
    return createPortal(
      <>
        <div
          aria-hidden="true"
          onClick={(e) => {
            e.stopPropagation();
            onClose();
          }}
          className="fixed inset-0 z-[119] bg-black/35 backdrop-blur-[1px]"
        />
        <div
          ref={panelRef}
          data-testid={testId}
          role="dialog"
          aria-modal="true"
          aria-label={title}
          onClick={(e) => e.stopPropagation()}
          style={{
            bottom: `${vvMetrics.keyboardInset}px`,
            maxHeight: `min(62dvh, ${sheetMaxHeightPx}px)`,
            paddingBottom: "max(12px, env(safe-area-inset-bottom, 0px))",
          }}
          className={`fixed inset-x-0 z-[120] flex flex-col overflow-hidden rounded-t-2xl border-t font-sans tracking-normal ${surfaceClass}`}
        >
          <div className="flex justify-center pt-2 pb-1">
            <span
              aria-hidden="true"
              className="h-1 w-9 rounded-full bg-current opacity-20"
            />
          </div>
          <div className={`flex items-center justify-between gap-2 border-b px-3.5 py-2 ${headerClass}`}>
            <div className="min-w-0 flex-1">
              <div className="flex items-center gap-2">
                <span className="truncate text-[13px] font-semibold">{title}</span>
                {subtitle && (
                  <span className="truncate text-[11.5px] opacity-70">{subtitle}</span>
                )}
              </div>
            </div>
            <div className="flex shrink-0 items-center gap-1.5">
              {headerExtra}
              <button
                type="button"
                onClick={onClose}
                title="关闭"
                aria-label={`关闭${title}`}
                className={`inline-flex h-7 w-7 items-center justify-center rounded-md text-[15px] leading-none transition-colors cursor-pointer ${closeBtnClass}`}
              >
                ×
              </button>
            </div>
          </div>
          <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-3.5 py-2.5 text-[12.5px] leading-[1.65] select-text">
            {children}
          </div>
        </div>
      </>,
      document.body,
    );
  }

  const pos = desktopPos ?? computeDesktopPos();
  if (!pos) return null;

  return createPortal(
    <div
      ref={panelRef}
      data-testid={testId}
      role="dialog"
      aria-label={title}
      onClick={(e) => e.stopPropagation()}
      style={{
        top: `${pos.top}px`,
        left: `${pos.left}px`,
        width: `${pos.width}px`,
      }}
      className={`fixed z-[120] max-w-[calc(100vw-24px)] overflow-hidden rounded-[11px] border font-sans tracking-normal ${surfaceClass}`}
    >
      <div className={`flex items-center justify-between gap-2 border-b px-3 py-2 ${headerClass}`}>
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2">
            <span className="truncate text-[12.5px] font-semibold">{title}</span>
            {subtitle && (
              <span className="truncate text-[11px] opacity-70">{subtitle}</span>
            )}
          </div>
        </div>
        <div className="flex shrink-0 items-center gap-1">
          {headerExtra}
          <button
            type="button"
            onClick={onClose}
            title="关闭 (Esc)"
            aria-label={`关闭${title}`}
            className={`inline-flex h-6 w-6 items-center justify-center rounded-md text-[14px] leading-none transition-colors cursor-pointer ${closeBtnClass}`}
          >
            ×
          </button>
        </div>
      </div>
      <div
        style={{ maxHeight: `${pos.maxBodyHeight}px` }}
        className="overflow-y-auto overscroll-contain px-3.5 py-2.5 text-[12.5px] leading-[1.65] select-text"
      >
        {children}
      </div>
    </div>,
    document.body,
  );
};
