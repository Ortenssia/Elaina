import type { ComponentProps, ReactNode } from "react";
import { cn } from "./cn";

type DisclosureProps = Omit<ComponentProps<"details">, "children"> & { summary: ReactNode; children?: ReactNode };

/** A collapsible section: native details and summary with the panel look. */
export function Disclosure({ summary, className, children, ...props }: DisclosureProps) {
  return (
    <details className={cn("rounded-panel border border-line bg-black/20 p-3", className)} {...props}>
      <summary className="cursor-pointer text-xs font-medium text-violet-200/85 transition-colors duration-150 ease-standard hover:text-violet-100">{summary}</summary>
      {children}
    </details>
  );
}
