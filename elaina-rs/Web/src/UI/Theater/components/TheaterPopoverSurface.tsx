import React from "react";
import { XIcon } from "../TheaterIcons";

export type TheaterPopoverAlign = "left" | "right" | "center";
export type TheaterPopoverPlacement = "top" | "bottom";

export interface TheaterPopoverSurfaceProps
  extends Omit<React.HTMLAttributes<HTMLDivElement>, "title" | "children"> {
  title?: React.ReactNode;
  headerExtra?: React.ReactNode;
  onClose?: () => void;
  closeAriaLabel?: string;
  widthClassName?: string;
  align?: TheaterPopoverAlign;
  /** `"top"` opens above the trigger (`bottom-full mb-2`); `"bottom"` opens below (`top-full mt-2`). */
  placement?: TheaterPopoverPlacement;
  maxHeightClassName?: string;
  bodyClassName?: string;
  className?: string;
  dataTestId?: string;
  children: React.ReactNode;
}

const ALIGN_CLASS_MAP: Record<TheaterPopoverAlign, string> = {
  left: "left-0",
  right: "right-0",
  center: "left-1/2 -translate-x-1/2",
};

const PLACEMENT_CLASS_MAP: Record<TheaterPopoverPlacement, string> = {
  top: "bottom-full mb-2",
  bottom: "top-full mt-2",
};

/**
 * Shared token-driven popover shell for Theater toolbars and menus.
 * Uses `--th-*` CSS custom properties with safe fallbacks so popovers inherit parchment,
 * nocturne, vellum, and adaptive light/dark contrast automatically without vertical clipping.
 */
export const TheaterPopoverSurface = React.forwardRef<HTMLDivElement, TheaterPopoverSurfaceProps>(
  function TheaterPopoverSurface(
    {
      title,
      headerExtra,
      onClose,
      closeAriaLabel = "关闭面板",
      widthClassName = "w-[360px]",
      align = "left",
      placement = "bottom",
      maxHeightClassName = "max-h-[min(78vh,620px)]",
      bodyClassName = "p-3.5",
      className = "",
      dataTestId,
      children,
      ...rest
    },
    ref,
  ) {
    const hasHeader =
      title !== undefined || headerExtra !== undefined || onClose !== undefined;

    const rootClassName = [
      "th-popover-surface",
      "absolute",
      PLACEMENT_CLASS_MAP[placement],
      ALIGN_CLASS_MAP[align],
      "z-[var(--th-z-popover,60)]",
      "flex flex-col overflow-hidden text-left text-[12.5px]",
      "max-w-[calc(100vw-24px)]",
      widthClassName,
      maxHeightClassName,
      "rounded-[var(--th-radius-card,12px)]",
      "border border-[var(--th-border,#D8C29B)]",
      "bg-[var(--th-bg-surface,#FAF4E7)]",
      "text-[var(--th-ink-primary,#2F2318)]",
      "shadow-[var(--th-shadow-popover,0_14px_34px_rgba(40,28,14,0.22))]",
      "[font-family:var(--th-font-sans,var(--font-sans))]",
      className,
    ]
      .filter(Boolean)
      .join(" ");

    return (
      <div ref={ref} data-testid={dataTestId} className={rootClassName} {...rest}>
        {hasHeader && (
          <div className="sticky top-0 z-10 flex shrink-0 items-center justify-between gap-2 border-b border-[var(--th-border,#D8C29B)] bg-[var(--th-bg-surface,#FAF4E7)] px-3.5 py-2.5">
            <div className="flex min-w-0 items-center gap-1.5 text-[13.5px] font-semibold tracking-[0.04em] text-[var(--th-ink-primary,#2F2318)]">
              {title}
            </div>
            {(headerExtra !== undefined || onClose !== undefined) && (
              <div className="flex shrink-0 items-center gap-1.5">
                {headerExtra}
                {onClose && (
                  <button
                    type="button"
                    onClick={onClose}
                    aria-label={closeAriaLabel}
                    className="inline-flex h-6 w-6 items-center justify-center rounded-md text-[var(--th-ink-muted,#8A7354)] transition-colors hover:bg-[var(--th-bg-hover,rgba(0,0,0,0.06))] hover:text-[var(--th-ink-primary,#2F2318)] cursor-pointer"
                  >
                    <XIcon className="h-3.5 w-3.5" />
                  </button>
                )}
              </div>
            )}
          </div>
        )}
        <div
          className={["min-h-0 flex-1 overflow-y-auto overscroll-contain", bodyClassName]
            .filter(Boolean)
            .join(" ")}
        >
          {children}
        </div>
      </div>
    );
  },
);
