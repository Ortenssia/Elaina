import { useState } from "react";
import type { ReactNode } from "react";

export const statusTone = (ok: boolean) =>
  ok
    ? "border-emerald-400/30 bg-emerald-950/30 text-emerald-300"
    : "border-rose-400/30 bg-rose-950/30 text-rose-300";

export const lifecycleTone = (status: string) => {
  if (status === "completed" || status === "healthy" || status === "finished") return "text-emerald-300";
  if (status === "running" || status === "started") return "text-sky-300";
  if (status === "failed" || status === "degraded") return "text-rose-300";
  if (status === "cancelled" || status === "stopped") return "text-zinc-400";
  return "text-amber-300";
};

export const countByStatus = <T extends { status: string }>(items: T[], status: string) =>
  items.filter((item) => item.status === status).length;

export const isActiveCodingStatus = (status: string) =>
  status === "planned" || status === "starting" || status === "running" || status === "waiting_approval";

export const compactPath = (path?: string | null) => {
  if (!path) return "-";
  const normalized = path.replace(/\\/g, "/");
  const parts = normalized.split("/").filter(Boolean);
  return parts.slice(-3).join("/") || normalized;
};

export const formatUnknown = (value: unknown): string => {
  if (value === null || value === undefined) return "none";
  try {
    return JSON.stringify(value);
  } catch {
    return String(value);
  }
};

export interface PlanCardData {
  title?: string;
  adapter_label?: string;
  adapter_icon?: string;
  risk_badge?: string;
  estimated_duration?: string;
  may_do?: string[];
  will_not_do?: string[];
  network_badge?: string;
  approval_context?: Record<string, unknown>;
}

export function PlanCardPreview({ card }: { card: PlanCardData }) {
  const riskTone =
    card.risk_badge === "dangerous"
      ? "border-rose-400/40 bg-rose-950/25 text-rose-200"
      : "border-amber-400/40 bg-amber-950/25 text-amber-200";

  return (
    <div className="rounded-xl border border-[var(--elaina-gold)]/40 bg-[var(--elaina-gold)]/5 p-3">
      {/* Header */}
      <div className="flex items-center gap-2">
        <span className="text-lg">{card.adapter_icon ?? "💻"}</span>
        <span className="font-black text-[var(--elaina-gold)]">{card.title ?? "Coding Session Plan"}</span>
        <span className={`rounded-full px-2 py-0.5 text-[10px] font-black ${riskTone}`}>
          {card.risk_badge ?? "sensitive"}
        </span>
      </div>

      {/* Metadata */}
      <div className="mt-2 grid grid-cols-2 gap-1 text-[10px]">
        <span className="text-[var(--elaina-text-muted)]">
          Adapter: <span className="text-[var(--elaina-text)]">{card.adapter_label ?? "—"}</span>
        </span>
        <span className="text-[var(--elaina-text-muted)]">
          Est. duration: <span className="text-[var(--elaina-text)]">{card.estimated_duration ?? "—"}</span>
        </span>
      </div>

      {/* May do */}
      {card.may_do && card.may_do.length > 0 && (
        <div className="mt-2">
          <span className="text-[10px] font-black text-emerald-300">✅ May do:</span>
          <ul className="mt-1 grid gap-0.5 text-[10px] text-[var(--elaina-text-muted)]">
            {card.may_do.slice(0, 4).map((item, i) => (
              <li key={`may-${i}`}>· {item}</li>
            ))}
          </ul>
        </div>
      )}

      {/* Will NOT do */}
      {card.will_not_do && card.will_not_do.length > 0 && (
        <div className="mt-2">
          <span className="text-[10px] font-black text-rose-300">🚫 Will NOT do:</span>
          <ul className="mt-1 grid gap-0.5 text-[10px] text-[var(--elaina-text-muted)]">
            {card.will_not_do.slice(0, 4).map((item, i) => (
              <li key={`wont-${i}`}>· {item}</li>
            ))}
          </ul>
        </div>
      )}

      {/* Network badge */}
      {card.network_badge && (
        <div className="mt-2 rounded-lg border border-sky-400/25 bg-sky-950/20 px-2 py-1 text-[10px] text-sky-200">
          🌐 {card.network_badge}
        </div>
      )}
    </div>
  );
}

export const MetricCard = ({ label, value, sub, tone }: { label: string; value: string; sub?: string; tone: "ok" | "warn" | "bad" | "live" }) => {
  const toneClass = {
    ok: "text-emerald-300",
    warn: "text-amber-300",
    bad: "text-rose-300",
    live: "text-sky-300",
  }[tone];
  return (
    <div className="rounded-2xl border border-[var(--elaina-border-glass)] bg-black/20 p-3 backdrop-blur-xl">
      <div className="text-[9px] font-black uppercase tracking-[0.18em] text-[var(--elaina-text-muted)]">{label}</div>
      <div className={`mt-1 text-xl font-black ${toneClass}`}>{value}</div>
      {sub && <div className="mt-0.5 text-[10px] text-[var(--elaina-text-muted)]">{sub}</div>}
    </div>
  );
};

export const Panel = ({ title, children, actions }: { title: string; children: ReactNode; actions?: ReactNode }) => (
  <section className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/30 p-4 flex flex-col h-full">
    <div className="mb-3 flex items-center justify-between">
      <div className="text-[11px] font-bold tracking-[0.16em] text-[var(--elaina-gold)]">
        {title}
      </div>
      {actions && <div>{actions}</div>}
    </div>
    <div className="flex-1 flex flex-col min-h-0">
      {children}
    </div>
  </section>
);

export const MiniStat = ({ label, value }: { label: string; value: string | ReactNode }) => (
  <div className="rounded-lg border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/15 px-2.5 py-2">
    <div className="truncate text-[9px] font-bold uppercase tracking-[0.14em] text-[var(--elaina-text-muted)]">{label}</div>
    <div className="mt-0.5 truncate text-sm font-bold text-[var(--elaina-text-main)]">{value}</div>
  </div>
);

export const ServiceButton = ({ label, disabled, onClick }: { label: string; disabled?: boolean; onClick: () => void }) => (
  <button
    onClick={onClick}
    disabled={disabled}
    className="rounded-lg border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/40 px-2.5 py-1 text-[10px] font-bold transition-all hover:bg-white/10 disabled:cursor-not-allowed disabled:opacity-30"
  >
    {label}
  </button>
);

export const EmptyLine = ({ text }: { text: string }) => (
  <div className="rounded-xl border border-dashed border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/20 p-3 text-center text-[var(--elaina-text-muted)]">
    {text}
  </div>
);

export const CollapsibleLog = ({ title, content, type = "default", expanded = false }: { title: string; content: string; type?: "default" | "error" | "success"; expanded?: boolean }) => {
  const [isOpen, setIsOpen] = useState(expanded);
  
  const colors = {
    default: "text-sky-100/85 border-[var(--elaina-border-glass)]",
    error: "text-rose-100/85 border-rose-500/30",
    success: "text-emerald-100/85 border-emerald-500/30"
  };

  return (
    <div className={`mt-3 rounded-xl border bg-black/40 ${colors[type]}`}>
      <button 
        onClick={() => setIsOpen(!isOpen)}
        className="w-full px-3 py-2 text-left flex items-center justify-between text-[10px] font-bold tracking-wider hover:bg-white/5 transition-colors rounded-xl"
      >
        <span>{title}</span>
        <span>{isOpen ? "▲" : "▼"}</span>
      </button>
      {isOpen && (
        <div className="border-t border-white/10 p-3 max-h-44 overflow-auto">
          <pre className="font-mono text-[10px] leading-relaxed whitespace-pre-wrap">
            {content}
          </pre>
        </div>
      )}
    </div>
  );
};

export const ProgressBar = ({ label, percentage, color = "bg-sky-400" }: { label?: string; percentage: number; color?: string }) => {
  const boundedPct = Math.max(0, Math.min(100, Math.round(percentage * 100)));
  return (
    <div className="flex flex-col gap-1 w-full">
      {label && (
        <div className="flex justify-between items-center text-[9px] font-black uppercase tracking-wider text-[var(--elaina-text-muted)]">
          <span>{label}</span>
          <span>{boundedPct}%</span>
        </div>
      )}
      <div className="h-1.5 w-full bg-black/40 rounded-full overflow-hidden border border-white/5">
        <div className={`h-full ${color} transition-all duration-500`} style={{ width: `${boundedPct}%` }} />
      </div>
    </div>
  );
};

// ── Shared style tokens ────────────────────────────────────────────

/** Standard card class for form-based tabs (lighter than Panel). */
export const settingsCard = "rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/25 p-3.5";

/** Standard input class for text/select fields. */
export const settingsInput = "w-full px-3 py-2 rounded-lg bg-[var(--elaina-bg-deep)]/60 border border-[var(--elaina-border-glass)] text-[var(--elaina-text-main)] text-xs focus:outline-none focus:ring-1 focus:ring-[var(--elaina-gold)]/50";

/** Standard section header for form groups. */
export const SettingsGroupHeader = ({ title, subtitle }: { title: string; subtitle?: string }) => (
  <div className="border-b border-[var(--elaina-border-glass)] pb-2">
    <div className="text-xs font-bold text-[var(--elaina-text-main)]">{title}</div>
    {subtitle && <div className="mt-0.5 text-[10px] text-[var(--elaina-text-muted)]">{subtitle}</div>}
  </div>
);

// ── Product-grade form components ─────────────────────────────────

/** Section wrapper with title and optional description. */
export const SettingsSection = ({
  title,
  description,
  children,
}: {
  title: string;
  description?: string;
  children: ReactNode;
}) => (
  <section className="flex flex-col gap-3">
    <div>
      <h4 className="text-xs font-black uppercase tracking-[0.18em] text-[var(--elaina-gold)]">
        {title}
      </h4>
      {description && (
        <p className="mt-0.5 text-[10px] text-[var(--elaina-text-muted)]">{description}</p>
      )}
    </div>
    <div className="flex flex-col gap-2">{children}</div>
  </section>
);

/** Label + control field row. */
export const SettingsField = ({
  label,
  hint,
  children,
}: {
  label: string;
  hint?: string;
  children: ReactNode;
}) => (
  <div className="flex flex-col gap-1">
    <label className="text-[10px] font-bold text-[var(--elaina-text-muted)]">{label}</label>
    {children}
    {hint && <span className="text-[9px] text-[var(--elaina-text-muted)]/70">{hint}</span>}
  </div>
);

/** Visually isolated danger zone for destructive actions. */
export const SettingsDangerZone = ({
  title,
  description,
  children,
}: {
  title: string;
  description?: string;
  children: ReactNode;
}) => (
  <div className="rounded-xl border border-red-500/30 bg-red-950/15 p-3">
    <div className="text-[10px] font-black uppercase tracking-[0.18em] text-red-400">{title}</div>
    {description && (
      <p className="mt-0.5 text-[10px] text-red-300/70">{description}</p>
    )}
    <div className="mt-2">{children}</div>
  </div>
);

/** Inline status badge for local feedback (dirty/saving/saved/error). */
export const SettingsInlineStatus = ({
  status,
  message,
}: {
  status: "idle" | "dirty" | "saving" | "saved" | "error";
  message?: string;
}) => {
  if (status === "idle") return null;
  const styles = {
    dirty: "border-amber-400/30 bg-amber-950/20 text-amber-300",
    saving: "border-sky-400/30 bg-sky-950/20 text-sky-300",
    saved: "border-emerald-400/30 bg-emerald-950/20 text-emerald-300",
    error: "border-rose-400/30 bg-rose-950/20 text-rose-300",
  }[status];
  return (
    <span className={`inline-flex items-center rounded-full px-2 py-0.5 text-[9px] font-bold ${styles}`}>
      {message ?? status}
    </span>
  );
};

/** Empty state placeholder for data-driven tabs with no content. */
export const SettingsEmptyState = ({ message }: { message: string }) => (
  <div className="flex flex-col items-center justify-center gap-2 py-12 text-center">
    <span className="text-2xl opacity-30">◇</span>
    <p className="text-xs text-[var(--elaina-text-muted)]">{message}</p>
  </div>
);

/** Loading state placeholder for lazy-loaded tabs. */
export const SettingsLoadingState = ({ message = "加载中…" }: { message?: string }) => (
  <div className="flex flex-col items-center justify-center gap-2 py-12 text-center">
    <span className="text-sm text-[var(--elaina-gold)] animate-pulse">⟳</span>
    <p className="text-xs text-[var(--elaina-text-muted)]">{message}</p>
  </div>
);

/** Danger-styled button for destructive actions. */
export const SettingsDangerButton = ({
  label,
  disabled,
  onClick,
}: {
  label: string;
  disabled?: boolean;
  onClick: () => void;
}) => (
  <button
    onClick={onClick}
    disabled={disabled}
    className="rounded-lg border border-red-500/40 bg-red-950/30 px-3 py-1.5 text-[10px] font-bold text-red-300 transition-colors hover:bg-red-900/40 disabled:cursor-not-allowed disabled:opacity-40"
  >
    {label}
  </button>
);

// ── Product-grade form controls ────────────────────────────────────

/** Toggle switch for boolean settings, matching the dev-mode toggle style. */
export const SettingsToggle = ({
  label,
  checked,
  onChange,
  disabled,
}: {
  label: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
}) => (
  <label className={`flex items-center gap-2 cursor-pointer ${disabled ? "opacity-40" : ""}`}>
    <div className="relative">
      <input
        type="checkbox"
        className="sr-only"
        checked={checked}
        disabled={disabled}
        onChange={(e) => onChange(e.target.checked)}
      />
      <div className={`block w-8 h-4.5 rounded-full transition-colors ${checked ? "bg-[var(--elaina-gold)]" : "bg-black/40 border border-[var(--elaina-border-glass)]"}`} />
      <div className={`absolute left-0.5 top-0.5 bg-white w-3.5 h-3.5 rounded-full transition-transform ${checked ? "translate-x-3.5" : ""}`} />
    </div>
    <span className="text-[10px] font-bold text-[var(--elaina-text-muted)]">{label}</span>
  </label>
);

/** Styled select dropdown matching the settings input class. */
export const SettingsSelect = ({
  value,
  onChange,
  options,
  disabled,
}: {
  value: string;
  onChange: (value: string) => void;
  options: { value: string; label: string }[];
  disabled?: boolean;
}) => (
  <select
    value={value}
    onChange={(e) => onChange(e.target.value)}
    disabled={disabled}
    className={settingsInput}
  >
    {options.map((opt) => (
      <option key={opt.value} value={opt.value}>{opt.label}</option>
    ))}
  </select>
);

/** Styled text input with optional placeholder. */
export const SettingsTextInput = ({
  value,
  onChange,
  placeholder,
  disabled,
}: {
  value: string;
  onChange: (value: string) => void;
  placeholder?: string;
  disabled?: boolean;
}) => (
  <input
    type="text"
    value={value}
    onChange={(e) => onChange(e.target.value)}
    placeholder={placeholder}
    disabled={disabled}
    className={settingsInput}
  />
);

/** Styled number input with min/max and step. */
export const SettingsNumberInput = ({
  value,
  onChange,
  min,
  max,
  step,
  disabled,
}: {
  value: number;
  onChange: (value: number) => void;
  min?: number;
  max?: number;
  step?: number;
  disabled?: boolean;
}) => (
  <input
    type="number"
    value={value}
    onChange={(e) => onChange(Number(e.target.value))}
    min={min}
    max={max}
    step={step}
    disabled={disabled}
    className={settingsInput}
  />
);
