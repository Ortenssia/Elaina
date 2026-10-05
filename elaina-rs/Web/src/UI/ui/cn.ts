import { clsx, type ClassValue } from "clsx";
import { twMerge } from "tailwind-merge";

/** Joins class names; a later Tailwind utility overrides a conflicting earlier one. */
export const cn = (...inputs: ClassValue[]) => twMerge(clsx(inputs));
