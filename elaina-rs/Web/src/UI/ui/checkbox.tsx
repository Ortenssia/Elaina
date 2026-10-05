import * as CheckboxPrimitive from "@radix-ui/react-checkbox";
import type { ComponentProps } from "react";
import { cn } from "./cn";

type CheckboxProps = Omit<ComponentProps<typeof CheckboxPrimitive.Root>, "checked" | "onCheckedChange"> & {
  checked: boolean;
  onCheckedChange: (checked: boolean) => void;
};

/** A checkbox for choosing items from a list; state is `aria-checked`. */
export function Checkbox({ className, checked, onCheckedChange, ...props }: CheckboxProps) {
  return (
    <CheckboxPrimitive.Root
      checked={checked}
      onCheckedChange={(state) => onCheckedChange(state === true)}
      className={cn(
        "peer inline-flex h-4 w-4 shrink-0 items-center justify-center rounded-[5px] border border-line-strong bg-field text-white transition duration-150 ease-standard focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent/50 disabled:cursor-not-allowed disabled:opacity-40 data-[state=checked]:border-accent data-[state=checked]:bg-accent",
        className,
      )}
      {...props}
    >
      <CheckboxPrimitive.Indicator className="text-[10px] leading-none">✓</CheckboxPrimitive.Indicator>
    </CheckboxPrimitive.Root>
  );
}
