import type { ComponentProps } from "react";
import { cn } from "./cn";

const field = "w-full min-w-0 rounded-control border border-line bg-field px-3 text-sm text-ink placeholder:text-ink-subtle shadow-inner outline-none transition duration-150 ease-standard focus:border-line-strong focus:ring-2 focus:ring-accent/30 disabled:cursor-not-allowed disabled:opacity-50";

export function Input({ className, ...props }: ComponentProps<"input">) {
  return <input className={cn(field, "h-9", className)} {...props} />;
}

export function Textarea({ className, ...props }: ComponentProps<"textarea">) {
  return <textarea className={cn(field, "py-2 leading-6", className)} {...props} />;
}
