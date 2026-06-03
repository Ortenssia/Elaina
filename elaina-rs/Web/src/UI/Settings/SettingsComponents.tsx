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
  <section className="rounded-3xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-deep)]/35 p-4 shadow-[0_12px_32px_rgba(0,0,0,0.22)] backdrop-blur-xl flex flex-col h-full">
    <div className="mb-3 flex items-center justify-between">
      <div className="text-[11px] font-black uppercase tracking-[0.22em] text-[var(--elaina-gold)] drop-shadow-[0_0_6px_var(--elaina-gold-glow)]">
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
  <div className="rounded-xl border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-surface)]/20 p-3">
    <div className="truncate text-[9px] font-black uppercase tracking-[0.16em] text-[var(--elaina-text-muted)]">{label}</div>
    <div className="mt-1 truncate text-sm font-black text-[var(--elaina-text-main)]">{value}</div>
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
