import { useState } from "react";
import type { ReactNode } from "react";

export const statusTone = (ok: boolean) =>
  ok
    ? "border-[#8FBFA6]/34 bg-[#8FBFA6]/10 text-[#B8DEC9]"
    : "border-[#C87A86]/34 bg-[#9E3B49]/14 text-[#EAB6BE]";

export const lifecycleTone = (status: string) => {
  if (status === "completed" || status === "healthy" || status === "finished") return "text-[#B8DEC9]";
  if (status === "running" || status === "started") return "text-[#9BC8EB]";
  if (status === "failed" || status === "degraded") return "text-[#EAB6BE]";
  if (status === "cancelled" || status === "stopped") return "text-[#9E95A8]";
  return "text-[#E6C98F]";
};

export const compactPath = (path?: string | null) => {
  if (!path) return "-";
  const normalized = path.replace(/\\/g, "/");
  const parts = normalized.split("/").filter(Boolean);
  return parts.slice(-3).join("/") || normalized;
};

export const Panel = ({ title, children, actions }: { title: string; children: ReactNode; actions?: ReactNode }) => (
  <section className="rounded-xl border border-[#C4A265]/20 bg-[#26202F]/85 p-4 flex flex-col h-full">
    <div className="mb-3 flex items-center justify-between gap-2 border-b border-[#C4A265]/14 pb-2">
      <div
        style={{ fontFamily: "var(--font-display)" }}
        className="text-[13px] font-semibold tracking-[0.08em] text-[#E6C98F]"
      >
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
  <div className="rounded-lg border border-[#C4A265]/16 bg-[#1C1824]/90 px-2.5 py-2">
    <div className="truncate text-[10px] font-medium tracking-[0.06em] text-[#9E94AA]">{label}</div>
    <div className="mt-0.5 truncate text-[13px] font-semibold text-[#F4EFE6]">{value}</div>
  </div>
);

export const ServiceButton = ({ label, disabled, onClick }: { label: string; disabled?: boolean; onClick: () => void }) => (
  <button
    onClick={onClick}
    disabled={disabled}
    className="rounded-lg border border-[#C4A265]/26 bg-[#1F1A27] px-2.5 py-1 text-[10.5px] font-medium text-[#DDD5E4] transition-colors hover:border-[#DFC086]/46 hover:bg-[#C4A265]/14 hover:text-[#F6F1E7] disabled:cursor-not-allowed disabled:opacity-35 cursor-pointer"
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

export const ProgressBar = ({ label, percentage, color = "bg-[#C4A265]" }: { label?: string; percentage: number; color?: string }) => {
  const boundedPct = Math.max(0, Math.min(100, Math.round(percentage * 100)));
  return (
    <div className="flex flex-col gap-1 w-full">
      {label && (
        <div className="flex justify-between items-center text-[10px] font-medium tracking-[0.04em] text-[#B6ADC2]">
          <span>{label}</span>
          <span className="tabular-nums text-[#DFC086]">{boundedPct}%</span>
        </div>
      )}
      <div className="h-1.5 w-full bg-[#17131E] rounded-full overflow-hidden border border-[#C4A265]/18">
        <div className={`h-full ${color} transition-all duration-500`} style={{ width: `${boundedPct}%` }} />
      </div>
    </div>
  );
};

// ── Shared style tokens ────────────────────────────────────────────

/** Standard input class for text/select fields. */
export const settingsInput = "w-full px-3 py-2 rounded-lg bg-[#18141F] border border-[#C4A265]/24 text-[#F5F0E8] text-xs focus:outline-none focus:border-[#DFC086]/58 focus:ring-1 focus:ring-[#DFC086]/32";

/** Empty state placeholder for data-driven tabs with no content. */
export const SettingsEmptyState = ({ message }: { message: string }) => (
  <div className="flex flex-col items-center justify-center gap-2 py-12 text-center">
    <span className="text-2xl opacity-30">◇</span>
    <p className="text-xs text-[var(--elaina-text-muted)]">{message}</p>
  </div>
);
