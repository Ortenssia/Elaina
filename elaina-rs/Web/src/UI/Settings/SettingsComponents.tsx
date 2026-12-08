import { useState } from "react";
import type { ReactNode } from "react";

export const statusTone = (ok: boolean) =>
  ok
    ? "border-[#4A8064]/38 bg-[#4A8064]/10 text-[#2E5E46]"
    : "border-[#A13E4C]/38 bg-[#A13E4C]/10 text-[#8E2F3D]";

export const lifecycleTone = (status: string) => {
  if (status === "completed" || status === "healthy" || status === "finished") return "text-[#2E6248]";
  if (status === "running" || status === "started") return "text-[#38487E]";
  if (status === "failed" || status === "degraded") return "text-[#9A3342]";
  if (status === "cancelled" || status === "stopped") return "text-[#7A6D60]";
  return "text-[#8E6A36]";
};

export const compactPath = (path?: string | null) => {
  if (!path) return "-";
  const normalized = path.replace(/\\/g, "/");
  const parts = normalized.split("/").filter(Boolean);
  return parts.slice(-3).join("/") || normalized;
};

export const Panel = ({ title, children, actions }: { title: string; children: ReactNode; actions?: ReactNode }) => (
  <section className="parchment-card rounded-xl p-4 flex flex-col h-full">
    <div className="mb-3 flex items-center justify-between gap-2 border-b border-[#C5A265]/26 pb-2">
      <div
        style={{ fontFamily: "var(--font-display)" }}
        className="text-[13.5px] font-semibold tracking-[0.08em] text-[#7A5E38]"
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
  <div className="rounded-lg border border-[#C5A265]/30 bg-[#F4ECE0]/85 px-2.5 py-2">
    <div className="truncate text-[10px] font-medium tracking-[0.06em] text-[#7D6E5F]">{label}</div>
    <div className="mt-0.5 truncate text-[13px] font-semibold text-[#2F2722]">{value}</div>
  </div>
);

export const ServiceButton = ({ label, disabled, onClick }: { label: string; disabled?: boolean; onClick: () => void }) => (
  <button
    onClick={onClick}
    disabled={disabled}
    className="rounded-lg border border-[#C5A265]/46 bg-[#FDFBF6] px-2.5 py-1 text-[10.5px] font-medium text-[#463B32] transition-colors hover:border-[#A88246]/70 hover:bg-[#EFE7D6] hover:text-[#26201B] disabled:cursor-not-allowed disabled:opacity-35 cursor-pointer"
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
    default: "text-[#38487E] border-[#C5A265]/38",
    error: "text-[#9A3342] border-[#A13E4C]/38",
    success: "text-[#2E6248] border-[#4A8064]/38"
  };

  return (
    <div className={`mt-3 rounded-xl border bg-[#EFE7D6]/85 ${colors[type]}`}>
      <button 
        onClick={() => setIsOpen(!isOpen)}
        className="w-full px-3 py-2 text-left flex items-center justify-between text-[10px] font-bold tracking-wider hover:bg-[#E7DEC9]/65 transition-colors rounded-xl cursor-pointer"
      >
        <span>{title}</span>
        <span>{isOpen ? "▲" : "▼"}</span>
      </button>
      {isOpen && (
        <div className="border-t border-[#C5A265]/28 p-3 max-h-44 overflow-auto">
          <pre className="font-mono text-[10px] leading-relaxed whitespace-pre-wrap text-[#3C312A]">
            {content}
          </pre>
        </div>
      )}
    </div>
  );
};

export const ProgressBar = ({ label, percentage, color = "bg-[#38487E]" }: { label?: string; percentage: number; color?: string }) => {
  const boundedPct = Math.max(0, Math.min(100, Math.round(percentage * 100)));
  return (
    <div className="flex flex-col gap-1 w-full">
      {label && (
        <div className="flex justify-between items-center text-[10px] font-medium tracking-[0.04em] text-[#6F6256]">
          <span>{label}</span>
          <span className="tabular-nums text-[#38487E] font-semibold">{boundedPct}%</span>
        </div>
      )}
      <div className="h-1.5 w-full bg-[#E8DFCE] rounded-full overflow-hidden border border-[#C5A265]/32">
        <div className={`h-full ${color} transition-all duration-500`} style={{ width: `${boundedPct}%` }} />
      </div>
    </div>
  );
};

// ── Shared style tokens ────────────────────────────────────────────

/** Standard input class for text/select fields. */
export const settingsInput = "w-full px-3 py-2 rounded-lg bg-[#FDFBF6] border border-[#C5A265]/46 text-[#2F2722] placeholder:text-[#9A8B7C] text-xs focus:outline-none focus:border-[#38487E]/62 focus:ring-1 focus:ring-[#38487E]/28";

/** Empty state placeholder for data-driven tabs with no content. */
export const SettingsEmptyState = ({ message }: { message: string }) => (
  <div className="flex flex-col items-center justify-center gap-2 py-12 text-center">
    <span className="text-2xl opacity-30">◇</span>
    <p className="text-xs text-[var(--elaina-text-muted)]">{message}</p>
  </div>
);
