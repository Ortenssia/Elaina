import React from "react";

export type GrimoireButtonVariant = "parchment" | "seal" | "danger" | "subtle";
export type GrimoireButtonSize = "xs" | "sm" | "md";

export interface GrimoireButtonProps
  extends Omit<React.ButtonHTMLAttributes<HTMLButtonElement>, "type"> {
  type?: "button" | "submit" | "reset";
  variant?: GrimoireButtonVariant;
  size?: GrimoireButtonSize;
  /** Render fine lace corner filigree & hairline double-frame (default true only for md non-subtle). */
  ornate?: boolean;
}

const FiligreeCorner: React.FC<{ pos: "tl" | "tr" | "bl" | "br" }> = ({ pos }) => {
  const transform =
    pos === "tr"
      ? "scale(-1, 1)"
      : pos === "bl"
        ? "scale(1, -1)"
        : pos === "br"
          ? "scale(-1, -1)"
          : undefined;
  return (
    <svg
      viewBox="0 0 10 10"
      fill="none"
      aria-hidden="true"
      className={`grimoire-lace-corner grimoire-lace-corner-${pos}`}
      style={transform ? { transform } : undefined}
    >
      <path
        d="M0.9 7.8 V2.1 C0.9 1.4 1.4 0.9 2.1 0.9 H7.8"
        stroke="currentColor"
        strokeWidth="0.95"
        strokeLinecap="round"
      />
      <path
        d="M2.6 5.2 C2.6 3.5 3.5 2.6 5.2 2.6"
        stroke="currentColor"
        strokeWidth="0.75"
        strokeLinecap="round"
        strokeOpacity="0.82"
      />
      <circle cx="2.0" cy="2.0" r="0.6" fill="currentColor" fillOpacity="0.85" />
    </svg>
  );
};

export const GrimoireButton: React.FC<GrimoireButtonProps> = ({
  type = "button",
  variant = "parchment",
  size = "md",
  ornate,
  className = "",
  children,
  ...rest
}) => {
  const showOrnate = ornate ?? (size === "md" && variant !== "subtle");
  return (
    <button
      type={type}
      className={`grimoire-lace-btn grimoire-lace-btn--${variant} grimoire-lace-btn--${size} ${className}`}
      {...rest}
    >
      {showOrnate && (
        <>
          <span className="grimoire-lace-frame" aria-hidden="true" />
          <FiligreeCorner pos="tl" />
          <FiligreeCorner pos="tr" />
          <FiligreeCorner pos="bl" />
          <FiligreeCorner pos="br" />
        </>
      )}
      <span className="grimoire-lace-label">{children}</span>
    </button>
  );
};

export interface GrimoireCheckboxProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
  title?: string;
  ariaLabel?: string;
  className?: string;
}

export const GrimoireCheckbox: React.FC<GrimoireCheckboxProps> = ({
  checked,
  onChange,
  disabled = false,
  title,
  ariaLabel,
  className = "",
}) => {
  return (
    <button
      type="button"
      role="checkbox"
      aria-checked={checked}
      aria-label={ariaLabel}
      title={title}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={`grimoire-ink-check ${checked ? "is-checked" : ""} ${className}`}
    >
      <svg viewBox="0 0 14 14" fill="none" aria-hidden="true" className="h-3 w-3">
        {checked ? (
          <path
            d="M2.8 7.4 L5.7 10.2 L11.3 3.9"
            stroke="currentColor"
            strokeWidth="1.65"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        ) : (
          <path
            d="M7 5.2 L8.8 7 L7 8.8 L5.2 7 Z"
            stroke="currentColor"
            strokeWidth="0.85"
            strokeOpacity="0.28"
          />
        )}
      </svg>
    </button>
  );
};

export function formatCleanDecimal(value: number | null | undefined, digits = 2): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return "默认";
  return Number(value.toFixed(digits)).toString();
}
