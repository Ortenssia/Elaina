import { useEffect, useState } from "react";
import { getCapabilityLabel, getCategoryBorderClass } from "../Service/capabilityLabels";
import type { CapabilityCategory } from "../Service/capabilityLabels";

export interface CapabilityBubbleData {
  id: string;
  capabilityId: string;
  label: string;
  emoji: string;
  angle: number;     // radians
  distance: number;  // px from center
  spawnedAt: number;
  status?: "started" | "finished" | "failed" | "cancelled";
  finishedAt?: number;
}

interface CapabilityBubbleProps {
  bubble: CapabilityBubbleData;
  centerX: number;   // container center px
  centerY: number;   // container center px
}

export default function CapabilityBubble({ bubble, centerX, centerY }: CapabilityBubbleProps) {
  const [entered, setEntered] = useState(false);

  const labelInfo = getCapabilityLabel(bubble.capabilityId);
  const category: CapabilityCategory = labelInfo?.category ?? "world";
  const borderClass = getCategoryBorderClass(category);

  // Trigger entrance animation on mount
  useEffect(() => {
    const frame = requestAnimationFrame(() => setEntered(true));
    return () => cancelAnimationFrame(frame);
  }, []);

  // Calculate position from polar coordinates
  const x = centerX + Math.cos(bubble.angle) * bubble.distance;
  const y = centerY + Math.sin(bubble.angle) * bubble.distance;

  const status = bubble.status || "started";
  let statusBadge = null;
  let statusStyles = "";

  if (status === "finished") {
    statusBadge = <span className="text-[9px] text-green-400 font-bold ml-1 px-1 bg-green-500/20 rounded">✓ 已完成</span>;
    statusStyles = "bg-[rgba(34,197,94,0.15)] !border-green-500/40 shadow-[0_0_15px_rgba(34,197,94,0.3)] text-green-200";
  } else if (status === "failed") {
    statusBadge = <span className="text-[9px] text-red-400 font-bold ml-1 px-1 bg-red-500/20 rounded">✗ 失败</span>;
    statusStyles = "bg-[rgba(239,68,68,0.15)] !border-red-500/40 shadow-[0_0_15px_rgba(239,68,68,0.3)] text-red-200";
  } else if (status === "cancelled") {
    statusBadge = <span className="text-[9px] text-gray-400 font-bold ml-1 px-1 bg-gray-500/20 rounded">已取消</span>;
    statusStyles = "bg-[rgba(156,163,175,0.15)] !border-gray-500/40 shadow-[0_0_15px_rgba(156,163,175,0.15)] text-gray-400";
  } else {
    statusStyles = `bg-[var(--elaina-bg-glass)] ${borderClass} text-[var(--elaina-text-main)]`;
  }

  return (
    <div
      className={`
        absolute pointer-events-none z-40
        flex items-center gap-1 px-2.5 py-1
        backdrop-blur-lg
        border
        rounded-full shadow-[0_4px_16px_rgba(0,0,0,0.4)]
        text-[11px] font-semibold font-serif tracking-wide
        transition-all duration-500 ease-out
        ${entered ? "opacity-100 scale-100" : "opacity-0 scale-75"}
        animate-magicFloat
        ${statusStyles}
      `}
      style={{
        left: `${x}px`,
        top: `${y}px`,
        transform: entered ? undefined : "scale(0.75)",
        animationDelay: `${(bubble.angle * 500) % 2000}ms`,
      }}
    >
      <span className="text-[13px] leading-none">{bubble.emoji}</span>
      <span className="whitespace-nowrap">{bubble.label}</span>
      {statusBadge}
    </div>
  );
}
