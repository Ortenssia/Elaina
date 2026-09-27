import { useCallback, useMemo, useState } from "react";
import { calculateCapabilityBubblePositions } from "../Service/capabilityBubbleLayout";
import CapabilityBubble, { type CapabilityBubbleData } from "./CapabilityBubble";


interface CapabilityBubbleContainerProps {
  activeCapabilities: Map<string, CapabilityBubbleData>;
  mascotRect: { left: number; top: number; width: number; height: number };
  mascotOffset: { x: number; y: number; scale?: number };
  viewportSize: { width: number; height: number };
}

export default function CapabilityBubbleContainer({
  activeCapabilities,
  mascotRect,
  mascotOffset,
  viewportSize,
}: CapabilityBubbleContainerProps) {
  const [bubbleSizes, setBubbleSizes] = useState<Record<string, { width: number; height: number }>>({});

  const handleMeasure = useCallback((id: string, width: number, height: number) => {
    setBubbleSizes((prev) => {
      if (prev[id]?.width === width && prev[id]?.height === height) return prev;
      return { ...prev, [id]: { width, height } };
    });
  }, []);

  const scale = mascotOffset.scale ?? 1;
  const mLeft = mascotRect.left + mascotOffset.x;
  const mTop = mascotRect.top + mascotOffset.y;
  const mWidth = mascotRect.width * scale;
  const mHeight = mascotRect.height * scale;

  const mascotCenterX = mLeft + mWidth / 2;
  const mascotCenterY = mTop + mHeight * 0.35; // bias toward upper body

  const bubblePositions = useMemo(
    () =>
      calculateCapabilityBubblePositions({
        bubbles: [...activeCapabilities.values()],
        bubbleSizes,
        mascotCenterX,
        mascotCenterY,
        scale,
        viewportSize,
      }),
    [activeCapabilities, bubbleSizes, mascotCenterX, mascotCenterY, scale, viewportSize],
  );

  if (activeCapabilities.size === 0) return null;

  return (
    <div
      className="absolute inset-0 pointer-events-none z-35 overflow-hidden"
      aria-hidden="true"
    >
      {[...activeCapabilities.values()].map((bubble) => {
        const pos = bubblePositions[bubble.id] || { x: -1000, y: -1000 };
        return (
          <CapabilityBubble
            key={bubble.id}
            bubble={bubble}
            x={pos.x}
            y={pos.y}
            onMeasure={handleMeasure}
          />
        );
      })}
    </div>
  );
}
