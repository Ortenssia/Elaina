import { useCallback, useMemo, useState } from "react";
import CapabilityBubble, { type CapabilityBubbleData } from "./CapabilityBubble";

export type { CapabilityBubbleData as ActiveBubble };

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

  const bubblePositions = useMemo(() => {
    const positions: Record<string, { x: number; y: number }> = {};
    const MARGIN = 10;
    const PADDING = 16;
    
    // Sort by spawnedAt to ensure deterministic slot assignment
    const bubbles = [...activeCapabilities.values()].sort((a, b) => a.spawnedAt - b.spawnedAt);
    
    // 8 candidate angles
    const candidateAngles = [
      -Math.PI / 2, // top
      -Math.PI / 4, // top right
      0,            // right
      Math.PI / 4,  // bottom right
      Math.PI / 2,  // bottom
      3 * Math.PI / 4, // bottom left
      Math.PI,      // left
      -3 * Math.PI / 4, // top left
    ];
    
    // Base distance
    const baseRadius = 140 * scale; 
    
    // Occupied rects for simple collision avoidance
    const occupied: { left: number; top: number; right: number; bottom: number }[] = [];

    const rectIntersect = (r1: { left: number; top: number; right: number; bottom: number }, r2: { left: number; top: number; right: number; bottom: number }) => {
      return !(r2.left > r1.right || 
               r2.right < r1.left || 
               r2.top > r1.bottom ||
               r2.bottom < r1.top);
    };
    
    for (let i = 0; i < bubbles.length; i++) {
      const bubble = bubbles[i];
      const size = bubbleSizes[bubble.id] || { width: 160, height: 42 }; // fallback size before first render
      
      let bestX = mascotCenterX;
      let bestY = mascotCenterY;
      let found = false;
      
      // Try candidate slots with increasing distance
      for (let distMultiplier = 1; distMultiplier <= 3 && !found; distMultiplier++) {
        const radius = baseRadius * distMultiplier;
        
        for (let j = 0; j < candidateAngles.length; j++) {
          const angleIndex = (i + j) % candidateAngles.length;
          const angle = candidateAngles[angleIndex];
          
          const cx = mascotCenterX + Math.cos(angle) * radius;
          const cy = mascotCenterY + Math.sin(angle) * radius;
          
          let left = cx - size.width / 2;
          let top = cy - size.height / 2;
          
          // Clamp to viewport safe bounds
          left = Math.max(PADDING, Math.min(left, viewportSize.width - size.width - PADDING));
          top = Math.max(PADDING, Math.min(top, viewportSize.height - size.height - PADDING));
          
          const rect = {
            left: left - MARGIN,
            top: top - MARGIN,
            right: left + size.width + MARGIN,
            bottom: top + size.height + MARGIN
          };
          
          // Check collision
          let collided = false;
          for (const occ of occupied) {
            if (rectIntersect(rect, occ)) {
              collided = true;
              break;
            }
          }
          
          if (!collided) {
            bestX = left;
            bestY = top;
            occupied.push(rect);
            found = true;
            break;
          }
        }
      }
      
      // If we couldn't find a free spot, place it clamped near the mascot anyway
      if (!found) {
        let left = mascotCenterX - size.width / 2;
        let top = mascotCenterY - size.height / 2;
        left = Math.max(PADDING, Math.min(left, viewportSize.width - size.width - PADDING));
        top = Math.max(PADDING, Math.min(top, viewportSize.height - size.height - PADDING));
        bestX = left;
        bestY = top;
      }
      
      positions[bubble.id] = { x: bestX, y: bestY };
    }
    
    return positions;
  }, [activeCapabilities, bubbleSizes, mascotCenterX, mascotCenterY, scale, viewportSize]);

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
