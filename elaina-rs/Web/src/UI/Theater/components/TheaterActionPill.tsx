import React from "react";
import { GrimoireButton } from "../../Grimoire/GrimoireControls";
import { theaterFoley } from "../theaterFoley";

export type TheaterActionPillSurface = "modern" | "parchment";
export type TheaterActionPillDot = "none" | "accent" | "pulse-amber" | "green" | "muted";
export type TheaterActionPillSize = "xs" | "sm";
export type TheaterActionPillFoley = "soft" | "brass" | "none";

export interface TheaterActionPillProps
  extends Omit<
    React.ButtonHTMLAttributes<HTMLButtonElement>,
    "type" | "children" | "onClick" | "title"
  > {
  /** Surface variant: `"modern"` renders `.theater-modern-pill`, `"parchment"` renders `GrimoireButton`. */
  surface?: TheaterActionPillSurface;
  /** Convenience boolean alias when `surface` is omitted (`true` => `"modern"`, `false` => `"parchment"`). */
  isModernTavernSurface?: boolean;
  type?: "button" | "submit" | "reset";
  active?: boolean;
  icon?: React.ReactNode;
  label: React.ReactNode;
  badge?: React.ReactNode;
  dot?: TheaterActionPillDot;
  trailing?: React.ReactNode;
  size?: TheaterActionPillSize;
  title?: string;
  ariaLabel?: string;
  dataTestId?: string;
  disabled?: boolean;
  className?: string;
  foley?: TheaterActionPillFoley;
  onClick?: React.MouseEventHandler<HTMLButtonElement>;
}

function assignButtonRef(
  ref: React.ForwardedRef<HTMLButtonElement>,
  target: HTMLButtonElement | null,
): void {
  if (typeof ref === "function") {
    ref(target);
  } else if (ref) {
    ref.current = target;
  }
}

function resolveDotClassName(
  dot: Exclude<TheaterActionPillDot, "none">,
  active: boolean,
  isModern: boolean,
): string {
  const base = "h-1.5 w-1.5 shrink-0 rounded-full";
  switch (dot) {
    case "pulse-amber":
      return `${base} ${isModern ? "bg-amber-400" : "bg-[#E2BA74]"} animate-pulse`;
    case "green":
      return `${base} bg-emerald-500`;
    case "muted":
      return `${base} border border-current opacity-60`;
    case "accent":
      return active
        ? `${base} bg-current opacity-90`
        : `${base} bg-[var(--th-accent,#9E3B49)]`;
  }
}

/**
 * Shared Theater chrome action pill for both `原版 (modern)` and `书卷 (parchment)` surfaces.
 * Keeps icon, label, badge, status dot, trailing adornment, active state, tooltip, and tactile
 * foley inside a single JSX tree so both surfaces stay structurally in sync.
 */
export const TheaterActionPill = React.forwardRef<HTMLButtonElement, TheaterActionPillProps>(
  function TheaterActionPill(
    {
      surface,
      isModernTavernSurface,
      type = "button",
      active = false,
      icon,
      label,
      badge,
      dot = "none",
      trailing,
      size = "xs",
      title,
      ariaLabel,
      dataTestId,
      disabled = false,
      className = "",
      foley = "soft",
      onClick,
      "aria-label": ariaLabelAttr,
      ...rest
    },
    ref,
  ) {
    const resolvedSurface: TheaterActionPillSurface =
      surface ?? (isModernTavernSurface ? "modern" : "parchment");
    const isModern = resolvedSurface === "modern";
    const resolvedAriaLabel = ariaLabel ?? ariaLabelAttr;

    const handleClick: React.MouseEventHandler<HTMLButtonElement> = (event) => {
      if (disabled) return;
      if (foley !== "none") {
        theaterFoley.playClick(foley);
      }
      onClick?.(event);
    };

    const dotElement =
      dot !== "none" ? (
        <span aria-hidden="true" className={resolveDotClassName(dot, active, isModern)} />
      ) : null;

    const badgeElement =
      badge !== undefined && badge !== null && badge !== false ? (
        typeof badge === "string" || typeof badge === "number" ? (
          <span
            className={`th-action-pill-badge inline-flex shrink-0 items-center justify-center rounded-full px-1.5 py-[1px] text-[10.5px] font-medium leading-tight tabular-nums ${
              active
                ? "bg-current/15 text-current"
                : "bg-[var(--th-accent-soft,rgba(158,59,73,0.12))] text-[var(--th-accent,#9E3B49)]"
            }`}
          >
            {badge}
          </span>
        ) : (
          <span className="th-action-pill-badge inline-flex shrink-0 items-center">{badge}</span>
        )
      ) : null;

    const content = (
      <>
        {icon}
        <span
          ref={
            !isModern && ref
              ? (node) => {
                  assignButtonRef(
                    ref,
                    (node?.closest("button") as HTMLButtonElement | null) ?? null,
                  );
                }
              : undefined
          }
          className="th-action-pill-label"
        >
          {label}
        </span>
        {badgeElement}
        {dotElement}
        {trailing}
      </>
    );

    if (isModern) {
      const sizeClasses = size === "sm" ? "min-h-[32px] px-3 py-1.5 text-[13px]" : "";
      const modernClassName = [
        "theater-modern-pill",
        "th-action-pill",
        active ? "is-active" : "",
        sizeClasses,
        "disabled:cursor-not-allowed disabled:opacity-45",
        className,
      ]
        .filter(Boolean)
        .join(" ");

      return (
        <button
          ref={ref}
          type={type}
          disabled={disabled}
          title={title}
          aria-label={resolvedAriaLabel}
          data-testid={dataTestId}
          onClick={handleClick}
          className={modernClassName}
          {...rest}
        >
          {content}
        </button>
      );
    }

    const parchmentClassName = ["th-action-pill", className].filter(Boolean).join(" ");

    return (
      <GrimoireButton
        type={type}
        variant={active ? "seal" : "parchment"}
        size={size}
        disabled={disabled}
        title={title}
        aria-label={resolvedAriaLabel}
        data-testid={dataTestId}
        onClick={handleClick}
        className={parchmentClassName}
        {...rest}
      >
        {content}
      </GrimoireButton>
    );
  },
);
