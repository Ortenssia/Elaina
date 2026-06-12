import { useRef } from "react";
import CapabilityBubble, { type CapabilityBubbleData } from "./CapabilityBubble";

export type { CapabilityBubbleData as ActiveBubble };

interface CapabilityBubbleContainerProps {
  activeCapabilities: Map<string, CapabilityBubbleData>;
}

export default function CapabilityBubbleContainer({
  activeCapabilities,
}: CapabilityBubbleContainerProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);

  const containerWidth = containerRef.current?.clientWidth ?? 330;
  const containerHeight = containerRef.current?.clientHeight ?? 500;
  const centerX = containerWidth / 2;
  const centerY = containerHeight * 0.35; // bias toward upper portion of mascot area

  if (activeCapabilities.size === 0) return null;

  return (
    <div
      ref={containerRef}
      className="absolute inset-0 pointer-events-none z-35"
      aria-hidden="true"
    >
      {[...activeCapabilities.values()].map((bubble) => (
        <CapabilityBubble
          key={bubble.id}
          bubble={bubble}
          centerX={centerX}
          centerY={centerY}
        />
      ))}
    </div>
  );
}
