import type { ComponentProps } from "react";
import { cn } from "./cn";

const field = "w-full min-w-0 rounded-control border border-line bg-field px-3 font-sans text-xs text-ink placeholder:text-ink-subtle outline-none transition duration-150 ease-standard hover:border-white/15 focus:border-line-strong focus:ring-2 focus:ring-accent/25 disabled:cursor-not-allowed disabled:opacity-45";

export function Input({ className, ...props }: ComponentProps<"input">) {
  return <input className={cn(field, "h-8", className)} {...props} />;
}

export function Textarea({ className, ...props }: ComponentProps<"textarea">) {
  return <textarea className={cn(field, "py-2 leading-6", className)} {...props} />;
}
