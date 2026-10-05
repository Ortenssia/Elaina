import type { ComponentProps } from "react";
import { cn } from "./cn";

const variants = {
  /** The main action of a form or panel. */
  primary: "border-accent/40 bg-gradient-to-r from-accent to-accent-deep text-white shadow-glow hover:brightness-110",
  secondary: "border-line bg-white/[0.04] text-ink-muted hover:border-line-strong hover:bg-white/[0.08] hover:text-ink",
  /** A highlighted secondary action, or the chosen item of a set. */
  accent: "border-accent/35 bg-accent-soft text-ink hover:bg-accent/40",
  ghost: "border-transparent bg-transparent text-ink-muted hover:bg-white/[0.06] hover:text-ink",
  danger: "border-danger/35 bg-danger/10 text-danger hover:border-danger/55 hover:bg-danger/20",
  /** An action that needs care, such as answering a permission request. */
  warning: "border-warning/35 bg-warning/15 text-warning hover:bg-warning/25",
} as const;

const sizes = {
  sm: "h-7 px-2.5 text-[11px]",
  md: "h-9 px-3.5 text-xs",
} as const;

export interface ButtonProps extends ComponentProps<"button"> {
  variant?: keyof typeof variants;
  size?: keyof typeof sizes;
}

export function Button({ variant = "secondary", size = "md", type = "button", className, ...props }: ButtonProps) {
  return (
    <button
      type={type}
      className={cn(
        "inline-flex shrink-0 items-center justify-center gap-1.5 whitespace-nowrap rounded-control border font-medium transition duration-150 ease-standard focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/50 active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-40 disabled:active:scale-100",
        variants[variant],
        sizes[size],
        className,
      )}
      {...props}
    />
  );
}
