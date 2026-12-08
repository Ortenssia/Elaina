import { useEffect, useState } from "react";
import { commandBus } from "../Service/commandBus";
import type { BootstrapStep } from "../Service/useRuntimeBootstrap";
import "./HeaderBadges.css";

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
  onHoverChange?: (hovered: boolean) => void;
  unreadJourneyCount?: number;
}

/** Delicate 4-point Compass Rose for layout adjustment */
const MoveIcon = () => (
  <svg aria-hidden="true" width="14" height="14" viewBox="0 0 20 20" fill="none">
    <circle cx="10" cy="10" r="6.8" stroke="currentColor" strokeWidth="1.15" strokeOpacity="0.58" />
    <path d="M10 2 L11.5 8.5 L18 10 L11.5 11.5 L10 18 L8.5 11.5 L2 10 L8.5 8.5 Z" stroke="currentColor" strokeWidth="1.2" strokeLinejoin="round" />
    <circle cx="10" cy="10" r="1.35" fill="#7CC2F0" />
  </svg>
);

const ACTIVE_STATES = new Set(["recording", "transcribing", "thinking", "synthesizing", "speaking", "preparing"]);

const getStatusLabel = (statusText: string, micActive: boolean) => {
  switch (statusText) {
    case "recording":
      return "聆听中";
    case "transcribing":
      return "转写语音";
    case "ready":
      return micActive ? "聆听中" : "魔力充沛";
    case "thinking":
      return "思考中";
    case "responding":
      return "编织话语";
    case "synthesizing":
      return "咏唱中";
    case "speaking":
      return "娓娓道来";
    case "error":
      return "魔力乱流";
    default:
      return "准备中";
  }
};

const loadLevel = (percent: number) => (percent >= 85 ? "hot" : percent >= 60 ? "warm" : "calm");

const clampPercent = (value: number) => Math.max(0, Math.min(100, value));

/** Bond ring: intimacy is clamped to 0–100 by the relationship domain. */
const BondRing = ({ value }: { value: number }) => {
  const radius = 9;
  const circumference = 2 * Math.PI * radius;
  const offset = circumference * (1 - clampPercent(value) / 100);
  return (
    <svg className="lumos-bar__ring" viewBox="0 0 22 22" aria-hidden="true">
      <circle className="lumos-bar__ring-track" cx="11" cy="11" r={radius} fill="none" strokeWidth="2" />
      <circle
        className="lumos-bar__ring-fill" cx="11" cy="11" r={radius} fill="none" strokeWidth="2" strokeLinecap="round"
        strokeDasharray={circumference} strokeDashoffset={offset} transform="rotate(-90 11 11)"
      />
      <path className="lumos-bar__ring-star" d="M11 6.6l1.05 3.1 3.25.05-2.6 1.95.95 3.1L11 12.95 8.35 14.8l.95-3.1-2.6-1.95 3.25-.05z" />
    </svg>
  );
};

const MeterRow = ({ label, percent, detail, title }: { label: string; percent: number; detail?: string; title?: string }) => (
  <div className="lumos-telemetry__row" title={title}>
    <span>{label}</span>
    <b>{percent}%{detail && <small>{detail}</small>}</b>
    <div className="lumos-telemetry__meter" data-load={loadLevel(percent)}>
      <span style={{ width: `${clampPercent(percent)}%` }} />
    </div>
  </div>
);

/** Delicate Starlight Magic-Crystal Orbit for system telemetry */
const TelemetryIcon = () => (
  <svg aria-hidden="true" width="14" height="14" viewBox="0 0 20 20" fill="none">
    <ellipse cx="10" cy="10" rx="7.6" ry="3.4" transform="rotate(-26 10 10)" stroke="currentColor" strokeWidth="1.15" strokeOpacity="0.65" />
    <ellipse cx="10" cy="10" rx="7.6" ry="3.4" transform="rotate(26 10 10)" stroke="currentColor" strokeWidth="1.15" strokeOpacity="0.65" />
    <path d="M10 5.4 L11.2 8.8 L14.6 10 L11.2 11.2 L10 14.6 L8.8 11.2 L5.4 10 L8.8 8.8 Z" fill="#7CC2F0" fillOpacity="0.88" />
  </svg>
);

interface GpuStat {
  name: string;
  kind: "integrated" | "dedicated" | "unknown";
  utilization: number;
  temperature?: number;
}

export default function HeaderBadges(props: HeaderBadgesProps) {
  const { panelRef, isVisible, intimacy, statusText, micActive, isLayoutEditable, onToggleLayoutEditable, onResetLayout, onHoverChange } = props;

  const steps = props.preparationSteps ?? [];
  const failed = steps.find(step => step.status === "error");
  const preparing = steps.find(step => step.status === "loading" || step.status === "pending");
  const preparation = failed ?? preparing;
  const statusLabel = preparation
    ? failed ? "准备失败" : `准备中 ${steps.filter(step => step.status === "done").length}/${steps.length}`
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
    if (!isVisible) setHoverTelemetry(false);
  }, [isVisible]);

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



  const displayState = failed ? "error" : preparing ? "preparing" : statusText;
  const doneSteps = steps.filter(step => step.status === "done").length;
  const isActive = isVisible && ACTIVE_STATES.has(displayState);

  return (
    <div
      ref={panelRef}
      className="w-full flex justify-center items-center pointer-events-none"
    >
      <div
        className={`lumos-bar transition-all duration-200 ease-out ${
          isVisible
            ? "pointer-events-auto opacity-100 translate-y-0 scale-100"
            : "pointer-events-none opacity-0 -translate-y-1.5 scale-95"
        }`}
        aria-hidden={!isVisible}
        data-state={displayState}
        onMouseEnter={() => onHoverChange?.(true)}
        onMouseLeave={() => onHoverChange?.(false)}
      >
        <div className="lumos-bar__seg lumos-bar__bond" title={`旅程羁绊 ${intimacy.toFixed(1)} / 100`}>
          <BondRing value={intimacy} />
          <span className="lumos-bar__label">旅程羁绊</span>
          <span className="lumos-bar__value">{intimacy.toFixed(1)}</span>
        </div>

        <div
          className={`lumos-bar__seg lumos-bar__status${isActive ? " is-active" : ""}`}
          role="status"
          title={preparation ? `${preparation.label}：${preparation.sublabel ?? ""}` : undefined}
          data-engine-preparation={preparation ? preparation.status : undefined}
        >
          <span className="lumos-bar__dot" aria-hidden="true" />
          <span className="lumos-bar__status-text">{statusLabel}</span>
          {preparing && !failed && steps.length > 0 && (
            <span className="lumos-bar__progress" aria-hidden="true">
              <span style={{ width: `${(doneSteps / steps.length) * 100}%` }} />
            </span>
          )}
        </div>

        <div className="lumos-bar__seg lumos-bar__controls">
          {props.onOpenHandbook && (
            <button
              type="button"
              onClick={props.onOpenHandbook}
              aria-label="打开灰之魔女手记"
              title={props.unreadJourneyCount ? `灰之魔女手记（${props.unreadJourneyCount} 篇未读见闻）` : "灰之魔女手记"}
              className="lumos-bar__btn lumos-bar__btn--lumos"
            >
              ✦ 手记
              {Boolean(props.unreadJourneyCount && props.unreadJourneyCount > 0) && (
                <span className="lumos-bar__unread-dot" aria-hidden="true" />
              )}
            </button>
          )}

          <button
            type="button"
            onClick={onToggleLayoutEditable}
            onContextMenu={(e) => {
              e.preventDefault();
              onResetLayout();
            }}
            className={`lumos-bar__btn lumos-bar__btn--icon${isLayoutEditable ? " is-editing" : ""}`}
            aria-pressed={isLayoutEditable}
            title={isLayoutEditable ? "锁定UI布局 (右键重置位置)" : "微调UI布局 (右键重置位置)"}
          >
            <MoveIcon />
          </button>

          <div
            className="relative"
            onMouseEnter={() => setHoverTelemetry(true)}
            onMouseLeave={() => setHoverTelemetry(false)}
          >
            <button
              type="button"
              onClick={() => setPinTelemetry(prev => !prev)}
              className="lumos-bar__btn lumos-bar__btn--icon"
              aria-pressed={pinTelemetry}
              title="性能监控 (悬停显示，点击常驻)"
            >
              <TelemetryIcon />
            </button>

            {isTelemetryActive && (
              <div className="lumos-telemetry animate-scaleUp">
                <div className="lumos-telemetry__head">
                  <span className="lumos-telemetry__title">性能监控</span>
                  {pinTelemetry && <span className="lumos-telemetry__pin">已常驻</span>}
                </div>
                <div className="lumos-telemetry__fps">
                  <strong>{fps}</strong>
                  <span>FPS</span>
                </div>
                <div className="lumos-telemetry__rows">
                  <MeterRow label="CPU" percent={cpu} detail={cpuTemp > 0 ? `${cpuTemp}°C` : undefined} />
                  <MeterRow label="RAM" percent={ram} />
                  {gpuStats.length > 0 ? (
                    gpuStats.map((item) => (
                      <MeterRow
                        key={item.name}
                        label={item.kind === "integrated" ? "核显" : item.kind === "dedicated" ? "独显" : "GPU"}
                        percent={item.utilization}
                        detail={item.temperature ? `${item.temperature}°C` : undefined}
                        title={item.name}
                      />
                    ))
                  ) : gpu > 0 && (
                    <MeterRow label="GPU" percent={gpu} detail={gpuTemp > 0 ? `${gpuTemp}°C` : undefined} />
                  )}
                </div>
                <div className="lumos-telemetry__foot">
                  <span>程序内存</span>
                  <b>{appMem} MB</b>
                </div>
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
