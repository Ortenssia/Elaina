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

  // Minimum display time: 800ms before dismiss is possible
  useEffect(() => {
    const elapsed = Date.now() - bubble.spawnedAt;
    const MIN_DISPLAY = 800;
    if (elapsed < MIN_DISPLAY) {
      // Don't dismiss early — the parent handles timing
    }
  }, [bubble.spawnedAt]);

  // Dismissal is handled by the parent removing the bubble from the map;
  // the CapabilityBubbleContainer tracks previous entries for exit animation.

  useEffect(() => {
    const elapsed = Date.now() - bubble.spawnedAt;
    const MIN_DISPLAY = 800;
    const remaining = Math.max(0, MIN_DISPLAY - elapsed);

    // After minimum display + grace period, auto-schedule dismiss check
    // The parent calls dismiss() explicitly, but this provides a safety net
    const safetyTimer = setTimeout(() => {
      // Bubble should already be dismissed by parent event; if not, self-dismiss
      // (but we don't auto-dismiss — leave it to parent)
    }, remaining + 5000); // safety: 5s max lifetime

    return () => clearTimeout(safetyTimer);
  }, [bubble.spawnedAt]);

  // Calculate position from polar coordinates
  const x = centerX + Math.cos(bubble.angle) * bubble.distance;
  const y = centerY + Math.sin(bubble.angle) * bubble.distance;

  return (
    <div
      className={`
        absolute pointer-events-none z-40
        flex items-center gap-1 px-2.5 py-1
        bg-[var(--elaina-bg-glass)] backdrop-blur-lg
        border ${borderClass}
        rounded-full shadow-[0_4px_16px_rgba(0,0,0,0.4)]
        text-[11px] font-semibold font-serif tracking-wide
        transition-all duration-300 ease-out
        ${entered ? "opacity-100 scale-100" : "opacity-0 scale-75"}
        animate-magicFloat
      `}
      style={{
        left: `${x}px`,
        top: `${y}px`,
        transform: entered ? undefined : "scale(0.75)",
        animationDelay: `${(bubble.angle * 500) % 2000}ms`,
      }}
    >
      <span className="text-[13px] leading-none">{bubble.emoji}</span>
      <span className="text-[var(--elaina-text-main)] whitespace-nowrap">{bubble.label}</span>
    </div>
  );
}
