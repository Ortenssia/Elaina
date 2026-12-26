import * as SelectPrimitive from "@radix-ui/react-select";
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { cn } from "./cn";

export type SelectTone = "parchment" | "dark" | "auto";
export type SelectSize = "xs" | "sm" | "md";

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
  "data-testid"?: string;
  id?: string;
  /** Exposed as `data-name` on the trigger; the current value is `data-value`. */
  name?: string;
  disabled?: boolean;
  placeholder?: string;
  title?: string;
  className?: string;
  /** Visual surface tone; defaults to `"parchment"` to preserve Settings appearance. */
  tone?: SelectTone;
  /** Control height & density; defaults to `"md"`. */
  size?: SelectSize;
}

// Radix reserves the empty string for "no value"; an explicit empty choice
// travels as this sentinel and is decoded before `onChange`.
const EMPTY = "\u0000empty";
const encode = (value: string) => (value === "" ? EMPTY : value);
const decode = (value: string) => (value === EMPTY ? "" : value);

const SIZE_CLASSES: Record<SelectSize, string> = {
  xs: "h-7 gap-1.5 rounded-lg px-2.5 text-[11px]",
  sm: "h-8 gap-2 rounded-lg px-2.5 text-xs",
  md: "h-9 gap-2 rounded-lg px-3 text-xs",
};

const TRIGGER_TONE_CLASSES: Record<"parchment" | "dark", string> = {
  parchment:
    "border border-[#C5A265]/46 bg-[#FDFBF6] text-[#2F2722] shadow-[0_1px_0_rgba(255,253,248,0.9)_inset] hover:border-[#A88246]/72 hover:bg-[#FAF5E9] focus-visible:border-[#38487E]/65 focus-visible:ring-1 focus-visible:ring-[#38487E]/30 data-[placeholder]:text-[#8A7B6D]",
  dark:
    "border border-white/16 bg-[#1C1F27] text-[#E5E7EB] hover:border-white/28 hover:bg-[#242834] focus-visible:border-[#D8B986]/65 focus-visible:ring-1 focus-visible:ring-[#D8B986]/30 data-[placeholder]:text-[#9CA3AF]",
};

const ICON_TONE_CLASSES: Record<"parchment" | "dark", string> = {
  parchment: "shrink-0 text-[10px] text-[#9A7A48]",
  dark: "shrink-0 text-[10px] text-[#D8B986]/80",
};

const CONTENT_TONE_CLASSES: Record<"parchment" | "dark", string> = {
  parchment:
    "z-[115] max-h-[min(20rem,var(--radix-select-content-available-height))] min-w-[var(--radix-select-trigger-width)] max-w-[min(28rem,calc(100vw-2rem))] overflow-hidden rounded-xl border border-[#C5A265]/52 bg-[#FBF7EE] p-1.5 font-sans shadow-[0_12px_30px_rgba(68,50,30,0.16),0_0_0_1px_rgba(255,252,244,0.85)_inset]",
  dark:
    "z-[115] max-h-[min(20rem,var(--radix-select-content-available-height))] min-w-[var(--radix-select-trigger-width)] max-w-[min(28rem,calc(100vw-2rem))] overflow-hidden rounded-xl border border-white/14 bg-[#181B22]/98 p-1 font-sans shadow-[0_14px_34px_rgba(0,0,0,0.52)] backdrop-blur-md",
};

const ITEM_TONE_CLASSES: Record<"parchment" | "dark", string> = {
  parchment:
    "relative flex w-full cursor-pointer select-none items-center justify-between gap-2.5 rounded-lg px-2.5 py-1.5 text-left font-sans text-xs text-[#3C312A] outline-none transition duration-150 ease-standard data-[highlighted]:bg-[#EFE7D6] data-[highlighted]:text-[#241D18] data-[state=checked]:bg-[#38487E]/12 data-[state=checked]:font-semibold data-[state=checked]:text-[#2B3766] data-[disabled]:cursor-not-allowed data-[disabled]:opacity-40",
  dark:
    "relative flex w-full cursor-pointer select-none items-center justify-between gap-2.5 rounded-lg px-2.5 py-1.5 text-left font-sans text-xs text-[#E5E7EB] outline-none transition duration-150 ease-standard data-[highlighted]:bg-white/10 data-[highlighted]:text-white data-[state=checked]:bg-[#D8B986]/16 data-[state=checked]:font-semibold data-[state=checked]:text-[#F3DFB8] data-[disabled]:cursor-not-allowed data-[disabled]:opacity-40",
};

const INDICATOR_TONE_CLASSES: Record<"parchment" | "dark", string> = {
  parchment: "shrink-0 text-[10px] text-[#38487E]",
  dark: "shrink-0 text-[10px] text-[#D8B986]",
};

const GROUP_LABEL_TONE_CLASSES: Record<"parchment" | "dark", string> = {
  parchment: "px-2.5 pb-0.5 pt-1.5 text-[10px] font-semibold uppercase tracking-[0.12em] text-[#8E7652]",
  dark: "px-2.5 pb-0.5 pt-1.5 text-[10px] font-semibold uppercase tracking-[0.12em] text-[#9CA3AF]",
};

const EMPTY_LABEL_TONE_CLASSES: Record<"parchment" | "dark", string> = {
  parchment: "px-2.5 py-1 text-xs italic text-[#8A7B6D]",
  dark: "px-2.5 py-1 text-xs italic text-[#9CA3AF]",
};

function detectAutoDark(triggerEl: HTMLElement | null): boolean {
  if (typeof document === "undefined") return false;
  const stageRoot = triggerEl?.closest(".theater-stage-root") as HTMLElement | null;
  if (stageRoot) {
    if (stageRoot.dataset.stageTheme === "nocturne") return true;
    return stageRoot.dataset.adaptiveDark === "1";
  }
  return (
    document.body.dataset.theaterStageTheme === "nocturne" ||
    document.body.dataset.theaterStageDark === "1"
  );
}

function Item({ option, tone }: { option: SelectOption; tone: "parchment" | "dark" }) {
  return (
    <SelectPrimitive.Item
      value={encode(option.value)}
      disabled={option.disabled}
      data-value={option.value}
      className={ITEM_TONE_CLASSES[tone]}
    >
      <SelectPrimitive.ItemText>{option.label}</SelectPrimitive.ItemText>
      <SelectPrimitive.ItemIndicator className={INDICATOR_TONE_CLASSES[tone]}>✦</SelectPrimitive.ItemIndicator>
    </SelectPrimitive.Item>
  );
}

export function Select({
  value,
  onChange,
  options,
  groups,
  "aria-label": ariaLabel,
  "data-testid": dataTestId,
  id,
  name,
  disabled,
  placeholder = "请选择…",
  title,
  className,
  tone = "parchment",
  size = "md",
}: SelectProps) {
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const [autoDark, setAutoDark] = useState<boolean>(() =>
    tone === "auto" ? detectAutoDark(null) : false,
  );

  const syncAutoTone = useCallback(() => {
    if (tone !== "auto") return;
    setAutoDark(detectAutoDark(triggerRef.current));
  }, [tone]);

  useEffect(() => {
    if (tone !== "auto" || typeof document === "undefined") return;
    syncAutoTone();
    if (typeof MutationObserver === "undefined") return;
    const obs = new MutationObserver(syncAutoTone);
    const stageRoot = triggerRef.current?.closest(".theater-stage-root");
    if (stageRoot) {
      obs.observe(stageRoot, {
        attributes: true,
        attributeFilter: ["data-stage-theme", "data-adaptive-dark", "data-modern-chrome"],
      });
    }
    obs.observe(document.body, {
      attributes: true,
      attributeFilter: ["data-theater-stage-theme", "data-theater-stage-dark"],
    });
    return () => obs.disconnect();
  }, [tone, syncAutoTone]);

  const resolvedTone: "parchment" | "dark" =
    tone === "auto" ? (autoDark ? "dark" : "parchment") : tone;

  const all = [...(options ?? []), ...(groups ?? []).flatMap((group) => group.options)];
  const selected = all.find((option) => option.value === value);
  const shown = selected ? selected.selectedLabel ?? selected.label : placeholder;

  return (
    <SelectPrimitive.Root
      value={encode(value)}
      onValueChange={(next) => onChange(decode(next))}
      onOpenChange={(open) => {
        if (open) syncAutoTone();
      }}
      disabled={disabled}
    >
      <SelectPrimitive.Trigger
        ref={triggerRef}
        id={id}
        aria-label={ariaLabel}
        data-testid={dataTestId}
        data-name={name}
        data-value={value}
        data-tone={resolvedTone}
        title={title}
        className={cn(
          "flex w-full min-w-0 cursor-pointer items-center justify-between font-sans font-medium transition duration-150 ease-standard focus:outline-none disabled:cursor-not-allowed disabled:opacity-45",
          SIZE_CLASSES[size],
          TRIGGER_TONE_CLASSES[resolvedTone],
          className,
        )}
      >
        <span className="truncate">{shown}</span>
        <SelectPrimitive.Icon className={ICON_TONE_CLASSES[resolvedTone]}>▾</SelectPrimitive.Icon>
      </SelectPrimitive.Trigger>
      <SelectPrimitive.Portal>
        <SelectPrimitive.Content
          position="popper"
          sideOffset={6}
          data-elaina-select-content="1"
          data-tone={resolvedTone}
          className={CONTENT_TONE_CLASSES[resolvedTone]}
        >
          <SelectPrimitive.Viewport className="max-h-[min(19rem,var(--radix-select-content-available-height))] space-y-0.5 overflow-y-auto">
            {options?.map((option) => <Item key={option.value} option={option} tone={resolvedTone} />)}
            {groups?.map((group) => (
              <SelectPrimitive.Group key={group.label} className="space-y-0.5">
                <SelectPrimitive.Label className={GROUP_LABEL_TONE_CLASSES[resolvedTone]}>
                  {group.label}
                </SelectPrimitive.Label>
                {group.options.length
                  ? group.options.map((option) => (
                      <Item key={option.value} option={option} tone={resolvedTone} />
                    ))
                  : <div className={EMPTY_LABEL_TONE_CLASSES[resolvedTone]}>{group.emptyLabel ?? "暂无选项"}</div>}
              </SelectPrimitive.Group>
            ))}
          </SelectPrimitive.Viewport>
        </SelectPrimitive.Content>
      </SelectPrimitive.Portal>
    </SelectPrimitive.Root>
  );
}
