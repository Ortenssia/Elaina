import { useEffect, useState } from "react";
import { commandBus } from "../Service/commandBus";
import type { BootstrapStep } from "../Service/useRuntimeBootstrap";

interface HeaderBadgesProps {
  panelRef?: React.RefObject<HTMLDivElement | null>;
  isVisible: boolean;
  intimacy: number;
  statusText: string;
  preparationSteps?: BootstrapStep[];
  micActive: boolean;
  buildMark: string;
  isLayoutEditable: boolean;
  onToggleLayoutEditable: () => void;
  onResetLayout: () => void;
  onOpenHandbook?: () => void;
}

const MoveIcon = () => (
  <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round"><polyline points="5 9 2 12 5 15"/><polyline points="9 5 12 2 15 5"/><polyline points="15 19 12 22 9 19"/><polyline points="19 9 22 12 19 15"/><line x1="2" y1="12" x2="22" y2="12"/><line x1="12" y1="2" x2="12" y2="22"/></svg>
);

const getStatusColor = (statusText: string, animationsEnabled: boolean) => {
  const base = "bg-[var(--elaina-bg-glass)] backdrop-blur-md border";
  const pulse = animationsEnabled ? "animate-pulse" : "";
  switch (statusText) {
    case "recording":
      return `${base} border-[#f472b6] text-[#f9a8d4] ${pulse} shadow-[0_0_10px_rgba(244,114,182,0.55)]`;
    case "transcribing":
      return `${base} border-[#67e8f9] text-[#a5f3fc] ${pulse} shadow-[0_0_10px_rgba(103,232,249,0.45)]`;
    case "ready":
      return `${base} border-[var(--elaina-gold)] text-[var(--elaina-gold)] shadow-[0_0_8px_var(--elaina-gold-glow)]`;
    case "thinking":
      return `${base} border-[var(--elaina-primary-light)] text-[var(--elaina-primary-light)] ${pulse} shadow-[0_0_8px_var(--elaina-primary)]`;
    case "responding":
      return `${base} border-[#93c5fd] text-[#93c5fd] shadow-[0_0_8px_rgba(147,197,253,0.4)]`;
    case "synthesizing":
      return `${base} border-[#fbcfe8] text-[#fbcfe8] ${pulse} shadow-[0_0_8px_rgba(251,207,232,0.4)]`;
    case "speaking":
      return `${base} border-[var(--elaina-primary)] text-[var(--elaina-primary-light)] ${animationsEnabled ? "animate-magicFloat" : ""} shadow-[0_0_12px_var(--elaina-primary)]`;
    case "error":
      return `${base} border-red-400 text-red-300 shadow-[0_0_8px_rgba(248,113,113,0.5)]`;
    default:
      return `${base} border-[var(--elaina-border-glass)] text-[var(--elaina-text-muted)]`;
  }
};

const getStatusLabel = (statusText: string, micActive: boolean) => {
  switch (statusText) {
    case "recording":
      return "✦ 聆听中";
    case "transcribing":
      return "✦ 转写语音";
    case "ready":
      return micActive ? "✦ 聆听中" : "✦ 魔力充沛";
    case "thinking":
      return "✦ 思考中";
    case "responding":
      return "✦ 编织话语";
    case "synthesizing":
      return "✦ 咏唱中";
    case "speaking":
      return "✦ 娓娓道来";
    case "error":
      return "✦ 魔力乱流";
    default:
      return "✦ 准备中";
  }
};

const TelemetryIcon = () => (
  <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.8" strokeLinecap="round" strokeLinejoin="round"><polyline points="22 12 18 12 15 21 9 3 6 12 2 12"/></svg>
);

interface GpuStat {
  name: string;
  kind: "integrated" | "dedicated" | "unknown";
  utilization: number;
  temperature?: number;
}

export default function HeaderBadges(props: HeaderBadgesProps) {
  const { panelRef, isVisible, intimacy, statusText, micActive, isLayoutEditable, onToggleLayoutEditable, onResetLayout } = props;

  const steps = props.preparationSteps ?? [];
  const failed = steps.find(step => step.status === "error");
  const preparing = steps.find(step => step.status === "loading" || step.status === "pending");
  const preparation = failed ?? preparing;
  const statusLabel = preparation
    ? failed ? "✦ 准备失败" : `✦ 准备中 ${steps.filter(step => step.status === "done").length}/${steps.length}`
    : getStatusLabel(statusText, micActive);

  const [fps, setFps] = useState<number>(60);
  const [cpu, setCpu] = useState<number>(0);
  const [ram, setRam] = useState<number>(0);
  const [gpu, setGpu] = useState<number>(0);
  const [gpuStats, setGpuStats] = useState<GpuStat[]>([]);
  const [appMem, setAppMem] = useState<number>(0);
  const [cpuTemp, setCpuTemp] = useState<number>(0);
  const [gpuTemp, setGpuTemp] = useState<number>(0);

  const [pinTelemetry, setPinTelemetry] = useState<boolean>(false);
  const [hoverTelemetry, setHoverTelemetry] = useState<boolean>(false);
  const isTelemetryVisible = pinTelemetry || hoverTelemetry;
  const isTelemetryActive = isVisible && isTelemetryVisible;

  useEffect(() => {
    if (!isTelemetryActive) return;

    let lastTime = performance.now();
    let frameCount = 0;
    let animationId: number;

    const tick = () => {
      frameCount++;
      const now = performance.now();
      if (now >= lastTime + 1000) {
        setFps(Math.round((frameCount * 1000) / (now - lastTime)));
        frameCount = 0;
        lastTime = now;
      }
      animationId = requestAnimationFrame(tick);
    };

    animationId = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(animationId);
  }, [isTelemetryActive]);

  useEffect(() => {
    if (!isTelemetryActive) return;

    let disposed = false;
    let timeoutId: number | undefined;

    const updateStats = async () => {
      try {
        const statsStr = await commandBus.getSystemStats();
        if (disposed) return;
        const parts = statsStr.split("|");
        if (parts.length >= 3) {
          setCpu(Math.round(parseFloat(parts[0]) || 0));
          setRam(Math.round(parseFloat(parts[1]) || 0));
          setAppMem(Math.round(parseFloat(parts[2]) || 0));
          if (parts.length >= 6) {
            setCpuTemp(Math.round(parseFloat(parts[3]) || 0));
            setGpu(Math.round(parseFloat(parts[4]) || 0));
            setGpuTemp(Math.round(parseFloat(parts[5]) || 0));
          }
          if (parts.length >= 7 && parts[6]) {
            try {
              const parsed = JSON.parse(parts.slice(6).join("|"));
              if (Array.isArray(parsed)) {
                setGpuStats(parsed.map((item) => ({
                  name: String(item.name ?? "GPU"),
                  kind: item.kind === "integrated" || item.kind === "dedicated" ? item.kind : "unknown",
                  utilization: Math.round(Number(item.utilization ?? 0)),
                  temperature: Number(item.temperature ?? 0) || undefined,
                })));
              }
            } catch {
              setGpuStats([]);
            }
          }
        }
      } catch (e) {
        // Fallback
      } finally {
        if (!disposed) {
          timeoutId = window.setTimeout(updateStats, 5000);
        }
      }
    };

    void updateStats();
    return () => {
      disposed = true;
      if (timeoutId !== undefined) window.clearTimeout(timeoutId);
    };
  }, [isTelemetryActive]);



  return (
    <div
      ref={panelRef}
      className={`w-full flex justify-center items-center gap-2 pointer-events-none transition-all duration-500 ${
        isVisible ? "opacity-100 translate-y-0" : "opacity-0 -translate-y-4"
      }`}
    >
      <div className="flex items-center gap-1.5 px-3 py-1 bg-[var(--elaina-bg-glass)] backdrop-blur-md border border-[var(--elaina-border-glass)] rounded-full shadow-[0_4px_12px_rgba(0,0,0,0.3)] text-xs font-semibold text-[var(--elaina-text-main)] pointer-events-auto">
        <span className={`${isVisible ? "animate-starShimmer" : ""} text-[14px]`}>✨</span>
        <span className="font-serif tracking-widest text-[11px] text-[var(--elaina-text-muted)]">旅程羁绊:</span>
        <span className="text-[var(--elaina-gold)] font-bold font-serif">{intimacy.toFixed(1)}</span>
      </div>
      
      <div
        className={`flex items-center gap-1 px-3 py-1 rounded-full text-[11px] font-bold font-serif tracking-wide shadow-sm transition-all duration-300 pointer-events-auto ${getStatusColor(failed ? "error" : preparing ? "preparing" : statusText, isVisible)}`}
        role="status"
        title={preparation ? `${preparation.label}：${preparation.sublabel ?? ""}` : undefined}
        data-engine-preparation={preparation ? preparation.status : undefined}
      >
        {statusLabel}
      </div>

      {props.onOpenHandbook && <button
        type="button" onClick={props.onOpenHandbook} aria-label="打开 Lumos 手记"
        className="pointer-events-auto rounded-full border border-[var(--elaina-border-glass)] bg-[var(--elaina-bg-glass)] px-3 py-1 text-[11px] text-[var(--elaina-gold)] backdrop-blur-md"
      >✦ Lumos</button>}

      <button
        onClick={onToggleLayoutEditable}
        onContextMenu={(e) => {
          e.preventDefault();
          onResetLayout();
        }}
        className={`flex items-center justify-center w-7 h-7 bg-[var(--elaina-bg-glass)] hover:bg-[var(--elaina-primary)]/20 border border-[var(--elaina-border-glass)] rounded-full shadow-[0_4px_12px_rgba(0,0,0,0.3)] transition-all cursor-pointer pointer-events-auto ${
          isLayoutEditable
            ? "border-purple-400 text-purple-300 shadow-[0_0_8px_rgba(168,85,247,0.6)] animate-pulse"
            : "text-[var(--elaina-text-muted)] hover:text-white"
        }`}
        title={isLayoutEditable ? "锁定UI布局 (右键重置位置)" : "微调UI布局 (右键重置位置)"}
      >
        <MoveIcon />
      </button>

      <div 
        className="relative pointer-events-auto"
        onMouseEnter={() => setHoverTelemetry(true)}
        onMouseLeave={() => setHoverTelemetry(false)}
      >
        <button
          onClick={() => setPinTelemetry(prev => !prev)}
          className={`flex items-center justify-center w-7 h-7 bg-[var(--elaina-bg-glass)] hover:bg-[var(--elaina-primary)]/20 border border-[var(--elaina-border-glass)] rounded-full shadow-[0_4px_12px_rgba(0,0,0,0.3)] transition-all cursor-pointer ${
            pinTelemetry
              ? "border-[var(--elaina-gold)] text-[var(--elaina-gold)] shadow-[0_0_8px_var(--elaina-gold-glow)]"
              : "text-[var(--elaina-text-muted)] hover:text-white"
          }`}
          title="性能监控 (悬停显示，点击常驻)"
        >
          <TelemetryIcon />
        </button>
        
        {isTelemetryVisible && (
          <div className="absolute top-[34px] left-1/2 -translate-x-1/2 w-[125px] bg-[var(--elaina-bg-glass)] backdrop-blur-xl border border-[var(--elaina-border-glass)] rounded-2xl p-2.5 shadow-2xl flex flex-col gap-1.5 z-50 animate-scaleUp text-left font-mono text-[10px] text-[var(--elaina-text-muted)] pointer-events-auto">
            <div className="text-[var(--elaina-gold)] font-bold border-b border-[var(--elaina-border-glass)] pb-1 w-full text-[10px] tracking-wider mb-1 flex justify-between items-center">
              <span>⚙️ 性能监控</span>
              {pinTelemetry && <span className="text-[8px] font-sans px-1.5 py-0.5 bg-[var(--elaina-gold)]/20 text-[var(--elaina-gold)] rounded-md font-bold">已常驻</span>}
            </div>
            <div className="flex justify-between w-full gap-2">
              <span>FPS</span>
              <span className="text-white font-bold">{fps}</span>
            </div>
            <div className="flex justify-between w-full gap-2">
              <span>CPU</span>
              <span className="text-white font-bold">
                {cpu}%{cpuTemp > 0 && ` (${cpuTemp}°C)`}
              </span>
            </div>
            <div className="flex justify-between w-full gap-2">
              <span>RAM</span>
              <span className="text-white font-bold">{ram}%</span>
            </div>
            {gpuStats.length > 0 ? (
              gpuStats.map((item) => (
                <div key={item.name} className="flex justify-between w-full gap-2">
                  <span>{item.kind === "integrated" ? "核显" : item.kind === "dedicated" ? "独显" : "GPU"}</span>
                  <span className="text-white font-bold" title={item.name}>
                    {item.utilization}%{item.temperature ? ` (${item.temperature}°C)` : ""}
                  </span>
                </div>
              ))
            ) : gpu > 0 && (
              <div className="flex justify-between w-full gap-2">
                <span>GPU</span>
                <span className="text-white font-bold">
                  {gpu}%{gpuTemp > 0 && ` (${gpuTemp}°C)`}
                </span>
              </div>
            )}
            <div className="flex justify-between w-full gap-2 border-t border-white/5 pt-1 mt-1 text-[9px] text-white/60">
              <span>程序内存</span>
              <span className="text-white/90 font-bold">{appMem} MB</span>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
