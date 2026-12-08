import { useCallback, useRef, type HTMLAttributes, type RefObject } from "react";
import { useRegisterHitRegion } from "./HitRegionRegistry";

interface Props extends HTMLAttributes<HTMLDivElement> {
  regionId: string;
  active?: boolean;
  /** Register only these descendants, leaving transparent gaps passthrough. */
  regionSelector?: string;
  elementRef?: RefObject<HTMLDivElement | null>;
  /** Changing this key immediately flushes recalculated bounds to the native hit-region registry. */
  syncKey?: string | number;
}

/** DOM interaction entry for the transparent companion window.
 * Rendering, native hit testing, geometry updates and cleanup share one owner.
 * Ordinary opaque managed windows do not need this container.
 */
export default function InteractiveSurface({
  regionId, active = true, regionSelector, elementRef, syncKey, style, ...props
}: Props) {
  const internalRef = useRef<HTMLDivElement>(null);
  const surfaceRef = elementRef ?? internalRef;
  const regions = useCallback(() => {
    void syncKey;
    const root = surfaceRef.current;
    if (!root) return [];
    const elements = regionSelector ? [...root.querySelectorAll<HTMLElement>(regionSelector)] : [root];
    return elements.flatMap((element, index) => {
      const rect = element.getBoundingClientRect();
      const visibility = getComputedStyle(element).visibility;
      const x = Math.max(0, rect.left);
      const y = Math.max(0, rect.top);
      const width = Math.min(window.innerWidth, rect.right) - x;
      const height = Math.min(window.innerHeight, rect.bottom) - y;
      if (width <= 0 || height <= 0 || visibility === "hidden" || visibility === "collapse") return [];
      return [{
        id: regionSelector ? `${regionId}_${index}` : regionId,
        bounds: { x, y, width, height },
        behavior: "interactive" as const,
      }];
    });
  }, [surfaceRef, regionId, regionSelector, syncKey]);
  useRegisterHitRegion(regionId, active, regions);

  return <div {...props} ref={surfaceRef} data-native-interactive={regionId}
    style={{ pointerEvents: active && !regionSelector ? "auto" : "none", ...style }} />;
}
