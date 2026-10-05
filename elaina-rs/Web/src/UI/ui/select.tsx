import * as SelectPrimitive from "@radix-ui/react-select";
import type { ReactNode } from "react";
import { cn } from "./cn";

export interface SelectOption {
  value: string;
  label: ReactNode;
  /** Text shown in the closed trigger when it differs from `label`. */
  selectedLabel?: string;
  disabled?: boolean;
}

export interface SelectGroup {
  label: string;
  options: SelectOption[];
  /** Shown when the group has no options. */
  emptyLabel?: string;
}

export interface SelectProps {
  value: string;
  onChange: (value: string) => void;
  /** Ungrouped options, listed before any `groups`. */
  options?: SelectOption[];
  groups?: SelectGroup[];
  "aria-label"?: string;
  id?: string;
  /** Exposed as `data-name` on the trigger; the current value is `data-value`. */
  name?: string;
  disabled?: boolean;
  placeholder?: string;
  title?: string;
  className?: string;
}

// Radix reserves the empty string for "no value"; an explicit empty choice
// travels as this sentinel and is decoded before `onChange`.
const EMPTY = "\u0000empty";
const encode = (value: string) => (value === "" ? EMPTY : value);
const decode = (value: string) => (value === EMPTY ? "" : value);

const itemClass = "relative flex w-full cursor-pointer select-none items-center justify-between gap-2.5 rounded-control px-3 py-1.5 text-left text-xs text-ink-muted outline-none transition duration-150 ease-standard data-[highlighted]:bg-white/10 data-[highlighted]:text-ink data-[state=checked]:border data-[state=checked]:border-accent/30 data-[state=checked]:bg-accent-soft data-[state=checked]:font-semibold data-[state=checked]:text-white data-[disabled]:cursor-not-allowed data-[disabled]:opacity-40";

function Item({ option }: { option: SelectOption }) {
  return (
    <SelectPrimitive.Item value={encode(option.value)} disabled={option.disabled} data-value={option.value} className={itemClass}>
      <SelectPrimitive.ItemText>{option.label}</SelectPrimitive.ItemText>
      <SelectPrimitive.ItemIndicator className="text-[10px] text-gold">✦</SelectPrimitive.ItemIndicator>
    </SelectPrimitive.Item>
  );
}

export function Select({ value, onChange, options, groups, "aria-label": ariaLabel, id, name, disabled, placeholder = "请选择…", title, className }: SelectProps) {
  const all = [...(options ?? []), ...(groups ?? []).flatMap((group) => group.options)];
  const selected = all.find((option) => option.value === value);
  const shown = selected ? selected.selectedLabel ?? selected.label : placeholder;
  return (
    <SelectPrimitive.Root value={encode(value)} onValueChange={(next) => onChange(decode(next))} disabled={disabled}>
      <SelectPrimitive.Trigger
        id={id}
        aria-label={ariaLabel}
        data-name={name}
        data-value={value}
        title={title}
        className={cn(
          "flex w-full min-w-0 items-center justify-between gap-2 rounded-control border border-line bg-surface-raised/90 px-3 py-1.5 text-xs font-medium text-violet-200 shadow-inner transition duration-150 ease-standard hover:border-line-strong focus:outline-none focus-visible:ring-2 focus-visible:ring-accent/40 disabled:cursor-not-allowed disabled:opacity-35 data-[placeholder]:text-ink-subtle",
          className,
        )}
      >
        <span className="truncate">{shown}</span>
        <SelectPrimitive.Icon className="shrink-0 text-[10px] text-violet-300/70">▾</SelectPrimitive.Icon>
      </SelectPrimitive.Trigger>
      <SelectPrimitive.Portal>
        <SelectPrimitive.Content
          position="popper"
          sideOffset={6}
          className="z-50 max-h-[min(20rem,var(--radix-select-content-available-height))] min-w-[var(--radix-select-trigger-width)] overflow-hidden rounded-panel border border-line-strong/60 bg-surface/95 p-1.5 shadow-popover backdrop-blur-2xl"
        >
          <SelectPrimitive.Viewport className="space-y-1">
            {options?.map((option) => <Item key={option.value} option={option} />)}
            {groups?.map((group) => (
              <SelectPrimitive.Group key={group.label} className="space-y-1">
                <SelectPrimitive.Label className="px-2.5 pb-0.5 pt-1.5 text-[10px] font-bold uppercase tracking-wider text-gold/70">{group.label}</SelectPrimitive.Label>
                {group.options.length
                  ? group.options.map((option) => <Item key={option.value} option={option} />)
                  : <div className="px-3 py-1 text-xs italic text-ink-subtle">{group.emptyLabel ?? "暂无选项"}</div>}
              </SelectPrimitive.Group>
            ))}
          </SelectPrimitive.Viewport>
        </SelectPrimitive.Content>
      </SelectPrimitive.Portal>
    </SelectPrimitive.Root>
  );
}
