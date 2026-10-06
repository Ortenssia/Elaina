import { Command as CommandPrimitive } from "cmdk";
import type { ComponentProps } from "react";
import { cn } from "./cn";

const surface = "overflow-hidden rounded-panel border border-line-strong/60 bg-surface/95 shadow-popover backdrop-blur-2xl";

/** A list of actions or choices with a highlighted item (`cmdk`). */
export function Command({ className, ...props }: ComponentProps<typeof CommandPrimitive>) {
  return <CommandPrimitive className={cn(surface, className)} {...props} />;
}

/** A command list in a modal dialog, such as the command palette. */
export function CommandDialog({ overlayClassName, contentClassName, ...props }: ComponentProps<typeof CommandPrimitive.Dialog>) {
  return <CommandPrimitive.Dialog
    overlayClassName={cn("fixed inset-0 z-40 bg-black/50 backdrop-blur-[2px]", overlayClassName)}
    // Portaled to the document body, outside the window frame's font.
    contentClassName={cn("fixed left-1/2 top-[12%] z-50 w-[min(640px,calc(100vw-32px))] -translate-x-1/2 font-sans", surface, contentClassName)}
    {...props} />;
}

export function CommandInput({ className, ...props }: ComponentProps<typeof CommandPrimitive.Input>) {
  return <CommandPrimitive.Input className={cn("h-12 w-full border-b border-line bg-transparent px-4 text-sm text-ink outline-none placeholder:text-ink-subtle", className)} {...props} />;
}

export function CommandList({ className, ...props }: ComponentProps<typeof CommandPrimitive.List>) {
  return <CommandPrimitive.List className={cn("max-h-[min(420px,60vh)] overflow-y-auto p-1.5", className)} {...props} />;
}

export function CommandEmpty({ className, ...props }: ComponentProps<typeof CommandPrimitive.Empty>) {
  return <CommandPrimitive.Empty className={cn("px-4 py-6 text-center text-xs text-ink-subtle", className)} {...props} />;
}

export function CommandGroup({ className, ...props }: ComponentProps<typeof CommandPrimitive.Group>) {
  return <CommandPrimitive.Group className={cn("px-1.5 pb-1 pt-2 text-[10px] tracking-wide text-ink-subtle [&_[cmdk-group-heading]]:px-2 [&_[cmdk-group-heading]]:pb-1", className)} {...props} />;
}

export function CommandItem({ className, ...props }: ComponentProps<typeof CommandPrimitive.Item>) {
  return <CommandPrimitive.Item
    className={cn("flex cursor-pointer select-none items-center gap-3 rounded-control px-3 py-2 text-xs text-ink-muted outline-none transition-colors duration-150 ease-standard data-[selected=true]:bg-white/10 data-[selected=true]:text-ink data-[disabled=true]:cursor-not-allowed data-[disabled=true]:opacity-40", className)}
    {...props} />;
}
