import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { getCapabilityLabel, getCategoryBorderClass } from "../Service/capabilityLabels";
import type { CapabilityCategory } from "../Service/capabilityLabels";

export interface CapabilityBubbleData {
  id: string;
  capabilityId: string;
  label: string;
  emoji: string;
  spawnedAt: number;
  status?: "started" | "finished" | "failed" | "cancelled";
  finishedAt?: number;
}

interface CapabilityBubbleProps {
  bubble: CapabilityBubbleData;
  x: number;
  y: number;
  onMeasure: (id: string, width: number, height: number) => void;
}

export default function CapabilityBubble({ bubble, x, y, onMeasure }: CapabilityBubbleProps) {
  const [entered, setEntered] = useState(false);
  const containerRef = useRef<HTMLDivElement>(null);

  const labelInfo = getCapabilityLabel(bubble.capabilityId);
  const category: CapabilityCategory = labelInfo?.category ?? "world";
  const borderClass = getCategoryBorderClass(category);

  // Trigger entrance animation on mount
  useEffect(() => {
    const frame = requestAnimationFrame(() => setEntered(true));
    return () => cancelAnimationFrame(frame);
  }, []);

  useLayoutEffect(() => {
    if (containerRef.current) {
      const rect = containerRef.current.getBoundingClientRect();
      onMeasure(bubble.id, rect.width, rect.height);
    }
  }, [bubble.id, bubble.label, bubble.status, onMeasure]);

  const status = bubble.status || "started";
  let statusBadge = null;
  let statusStyles = "";

  if (status === "finished") {
    statusBadge = <span className="text-[9.5px] text-[#DFC086] font-semibold ml-1 px-1.5 py-0.5 bg-[#DFC086]/14 border border-[#DFC086]/32 rounded-full whitespace-nowrap shrink-0">✦ 完成</span>;
    statusStyles = "bg-[linear-gradient(112deg,rgba(24,20,33,0.94)_0%,rgba(37,31,49,0.92)_100%)] border-[#C4A265]/55 shadow-[inset_0_1px_0_rgba(223,192,134,0.22),0_8px_22px_rgba(8,6,14,0.42)] text-[#F6F1E7]";
  } else if (status === "failed") {
    statusBadge = <span className="text-[9.5px] text-[#F3B6BE] font-semibold ml-1 px-1.5 py-0.5 bg-[#A13E4C]/28 border border-[#D47A86]/40 rounded-full whitespace-nowrap shrink-0">✕ 失败</span>;
    statusStyles = "bg-[linear-gradient(112deg,rgba(36,19,27,0.95)_0%,rgba(49,24,35,0.92)_100%)] border-[#C76673]/55 shadow-[inset_0_1px_0_rgba(243,182,190,0.16),0_8px_22px_rgba(14,6,10,0.45)] text-[#FCE8EB]";
  } else if (status === "cancelled") {
    statusBadge = <span className="text-[9.5px] text-[#B8AFBF] font-medium ml-1 px-1.5 py-0.5 bg-white/8 rounded-full whitespace-nowrap shrink-0">已取消</span>;
    statusStyles = "bg-[rgba(24,20,33,0.84)] border-[#C4A265]/25 shadow-[0_6px_18px_rgba(8,6,14,0.32)] text-[#C8C0CE]";
  } else {
    statusStyles = `bg-[linear-gradient(112deg,rgba(24,20,33,0.93)_0%,rgba(38,32,54,0.91)_100%)] ${borderClass} shadow-[inset_0_1px_0_rgba(124,194,240,0.20),0_8px_22px_rgba(8,6,14,0.42)] text-[#F6F1E7]`;
  }

  return (
    <div
      ref={containerRef}
      className={`
        absolute pointer-events-none z-40
        flex items-center gap-1.5 px-3 py-1.5
        backdrop-blur-lg
        border max-w-[220px]
        rounded-[16px] shadow-[0_4px_16px_rgba(0,0,0,0.4)]
        text-[11px] font-semibold font-serif tracking-wide
        transition-all duration-300 ease-out
        ${entered ? "opacity-100 scale-100" : "opacity-0 scale-75"}
        animate-magicFloat
        ${statusStyles}
      `}
      style={{
        left: `${x}px`,
        top: `${y}px`,
        transform: entered ? undefined : "scale(0.75)",
      }}
    >
      <span className="text-[14px] leading-none shrink-0 pt-0.5">{bubble.emoji}</span>
      <span className="whitespace-normal leading-tight break-words">{bubble.label}</span>
      {statusBadge}
    </div>
  );
}
