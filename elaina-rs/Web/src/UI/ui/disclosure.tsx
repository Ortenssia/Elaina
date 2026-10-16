import type { ComponentProps, ReactNode } from "react";
import { cn } from "./cn";

type DisclosureProps = Omit<ComponentProps<"details">, "children"> & { summary: ReactNode; children?: ReactNode };

/** A collapsible section: native details and summary with the panel look. */
export function Disclosure({ summary, className, children, ...props }: DisclosureProps) {
  return (
    <details className={cn("group rounded-panel border border-line bg-surface-raised/60 p-3 text-xs transition-colors duration-150 open:border-white/12 open:bg-surface-raised/90", className)} {...props}>
      <summary className="cursor-pointer select-none font-sans text-xs font-medium text-ink-muted transition-colors duration-150 ease-standard hover:text-ink group-open:text-ink">{summary}</summary>
      {children}
    </details>
  );
}
