import { useRef, useEffect, useState } from "react";
import CapabilityBubble, { type CapabilityBubbleData } from "./CapabilityBubble";

export type { CapabilityBubbleData as ActiveBubble };

interface CapabilityBubbleContainerProps {
  activeCapabilities: Map<string, CapabilityBubbleData>;
  visible: boolean; // false when not thinking or mascotOnlyCapture
}

export default function CapabilityBubbleContainer({
  activeCapabilities,
  visible,
}: CapabilityBubbleContainerProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const [dismissing, setDismissing] = useState<Set<string>>(new Set());
  // Track bubble IDs that were previously active but now being dismissed
  const prevBubblesRef = useRef<Map<string, CapabilityBubbleData>>(new Map());

  // When capabilities change, prev entries that are no longer active get marked for dismiss
  useEffect(() => {
    const prevKeys = new Set(prevBubblesRef.current.keys());
    const currKeys = new Set<string>();
    for (const [key] of activeCapabilities) {
      currKeys.add(key);
    }

    // Keys in prev but not in curr → being dismissed by parent
    // We keep them rendered briefly for exit animation
    for (const key of prevKeys) {
      if (!currKeys.has(key)) {
        setDismissing((prev) => new Set(prev).add(key));
        // Remove from prev tracking after animation window
        setTimeout(() => {
          setDismissing((prev) => {
            const next = new Set(prev);
            next.delete(key);
            return next;
          });
          prevBubblesRef.current.delete(key);
        }, 400);
      }
    }

    // Update prev tracking
    prevBubblesRef.current = new Map(activeCapabilities);
  }, [activeCapabilities]);

  const containerWidth = containerRef.current?.clientWidth ?? 330;
  const containerHeight = containerRef.current?.clientHeight ?? 500;
  const centerX = containerWidth / 2;
  const centerY = containerHeight * 0.35; // bias toward upper portion of mascot area

  if (!visible || activeCapabilities.size === 0) {
    // Still render dismissing bubbles for exit animation
    if (dismissing.size === 0) return null;
  }

  // Render active bubbles + dismissing bubbles
  const allBubbles: CapabilityBubbleData[] = [];
  for (const [, bubble] of activeCapabilities) {
    if (!dismissing.has(bubble.capabilityId)) {
      allBubbles.push(bubble);
    }
  }
  // Add previously-active bubbles that are in exit animation
  for (const [, bubble] of prevBubblesRef.current) {
    if (dismissing.has(bubble.capabilityId)) {
      allBubbles.push(bubble);
    }
  }

  if (allBubbles.length === 0) return null;

  return (
    <div
      ref={containerRef}
      className="absolute inset-0 pointer-events-none z-35"
      aria-hidden="true"
    >
      {allBubbles.map((bubble) => (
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
