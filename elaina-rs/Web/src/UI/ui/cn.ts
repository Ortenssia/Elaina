import { clsx, type ClassValue } from "clsx";
import { extendTailwindMerge } from "tailwind-merge";

// The custom radius, shadow and easing names from the `@theme` block in
// index.css; colors need no entry because any color name merges.
const twMerge = extendTailwindMerge({
  extend: { theme: { radius: ["control", "panel"], shadow: ["glow", "popover"], ease: ["standard"] } },
});

/** Joins class names; a later Tailwind utility overrides a conflicting earlier one. */
export const cn = (...inputs: ClassValue[]) => twMerge(clsx(inputs));
