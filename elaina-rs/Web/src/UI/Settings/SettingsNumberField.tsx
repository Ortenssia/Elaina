import { useId } from "react";
import { MAX_BUDGET_INTEGER } from "../../Service/settings/budgetSettings";

interface Props {
  label: string;
  value: number;
  onChange: (value: number) => void;
  hint?: string;
  unit?: string;
  min?: number;
  max?: number;
  step?: number;
}

/** Keep native numeric keyboard semantics; replace OS spinner chrome. */
export function SettingsNumberField({ label, value, onChange, hint, unit, min = 0, max = MAX_BUDGET_INTEGER, step = 1 }: Props) {
  const id = useId();
  const valid = Number.isFinite(value) && value >= min && value <= max && (step !== 1 || Number.isInteger(value));
  const changeBy = (direction: number) => onChange(Math.min(max, Math.max(min,
    Number(((Number.isFinite(value) ? value : min) + direction * step).toFixed(8)))));
  return (
    <div className="min-w-0">
      <label htmlFor={id} className="mb-1.5 block text-xs font-semibold text-[var(--elaina-text-main)]">
        {label}{unit && <span className="ml-2 text-[10px] font-normal text-[var(--elaina-text-muted)]">{unit}</span>}
      </label>
      <div className={`settings-number flex overflow-hidden rounded-lg border bg-[var(--elaina-bg-deep)]/60 focus-within:ring-1 focus-within:ring-[var(--elaina-gold)]/50 ${valid ? "border-[var(--elaina-border-glass)]" : "border-rose-400/70"}`}>
        <input id={id} type="number" value={Number.isFinite(value) ? value : ""} min={min} max={max} step={step}
          aria-invalid={!valid} aria-describedby={hint ? `${id}-hint` : undefined}
          onChange={(event) => onChange(event.currentTarget.valueAsNumber)}
          className="min-w-0 w-full bg-transparent px-3 py-2.5 text-xs tabular-nums text-[var(--elaina-text-main)] outline-none" />
        <div className="flex shrink-0 border-l border-[var(--elaina-border-glass)]">
          {([-1, 1] as const).map((direction) => (
            <button key={direction} type="button" aria-label={`${direction < 0 ? "减少" : "增加"}${label}`}
              disabled={Number.isFinite(value) && (direction < 0 ? value <= min : value >= max)}
              onClick={() => changeBy(direction)}
              className="w-8 text-base text-[var(--elaina-gold)] transition-colors hover:bg-[var(--elaina-gold)]/10 focus-visible:outline focus-visible:outline-[var(--elaina-gold)] disabled:cursor-not-allowed disabled:opacity-25">
              {direction < 0 ? "−" : "+"}
            </button>
          ))}
        </div>
      </div>
      {hint && <p id={`${id}-hint`} className="mt-1.5 text-[10px] leading-relaxed text-[var(--elaina-text-muted)]">{hint}</p>}
    </div>
  );
}
