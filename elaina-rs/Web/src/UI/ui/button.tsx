import type { ComponentProps } from "react";
import { cn } from "./cn";

const variants = {
  /** The main action of a form or panel. */
  primary: "border-violet-400/30 bg-accent text-white shadow-glow hover:bg-violet-500",
  secondary: "border-line bg-surface-raised/85 text-ink hover:border-white/16 hover:bg-white/[0.07]",
  /** A highlighted secondary action, or the chosen item of a set. */
  accent: "border-line-strong bg-accent-soft text-ink hover:bg-accent/25",
  ghost: "border-transparent bg-transparent text-ink-muted hover:bg-white/[0.06] hover:text-ink",
  danger: "border-danger/30 bg-danger/12 text-rose-200 hover:border-danger/50 hover:bg-danger/22",
  /** An action that needs care, such as answering a permission request. */
  warning: "border-warning/35 bg-warning/15 text-warning hover:bg-warning/25",
} as const;

const sizes = {
  sm: "h-7 px-2.5 text-xs",
  md: "h-8 px-3 text-xs",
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
        "inline-flex shrink-0 cursor-pointer select-none items-center justify-center gap-1.5 whitespace-nowrap rounded-control border font-sans font-medium transition duration-150 ease-standard focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/45 active:scale-[0.99] disabled:cursor-not-allowed disabled:opacity-40 disabled:active:scale-100",
        variants[variant],
        sizes[size],
        className,
      )}
      {...props}
    />
  );
}
