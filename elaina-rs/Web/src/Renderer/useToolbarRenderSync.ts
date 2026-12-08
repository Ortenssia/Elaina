import { useEffect } from "react";
import { syncRenderObject } from "./RenderObjectSync";
import type { Bounds } from "../Service/commandBus";
import { HitRegionRegistry } from "./HitRegionRegistry";

const TOOLBAR_OBJECT_ID = "renderer.toolbar";
const TOOLBAR_Z_INDEX = 30;

const mergeBounds = (left: Bounds | null, right: Bounds): Bounds => {
  if (!left) return right;
  const minX = Math.min(left.x, right.x);
  const minY = Math.min(left.y, right.y);
  const maxX = Math.max(left.x + left.width, right.x + right.width);
  const maxY = Math.max(left.y + left.height, right.y + right.height);
  return {
    x: minX,
    y: minY,
    width: maxX - minX,
    height: maxY - minY,
  };
};

const fullViewportBounds = (): Bounds => ({
  x: 0,
  y: 0,
  width: window.innerWidth,
  height: window.innerHeight,
});

export const useToolbarRenderSync = (isFullScreenOverlay: boolean) => {
  useEffect(() => {
    if (isFullScreenOverlay) {
      const updateOverlay = () => {
        const bounds = fullViewportBounds();
        void syncRenderObject(TOOLBAR_OBJECT_ID, true, TOOLBAR_Z_INDEX, bounds, [
          { id: "full_screen_overlay", bounds, behavior: "interactive" },
        ]);
      };
      updateOverlay();
      window.addEventListener("resize", updateOverlay);
      return () => {
        window.removeEventListener("resize", updateOverlay);
        void syncRenderObject(TOOLBAR_OBJECT_ID, false, TOOLBAR_Z_INDEX, null, []);
      };
    }

    const updateToolbarBounds = () => {
      const hitRegions = HitRegionRegistry.getAll();
      let overallBounds: Bounds | null = null;

      for (const region of hitRegions) {
        overallBounds = mergeBounds(overallBounds, region.bounds);
      }

      const active = hitRegions.length > 0;
      void syncRenderObject(
        TOOLBAR_OBJECT_ID,
        active,
        TOOLBAR_Z_INDEX,
        active ? overallBounds : null,
        hitRegions,
      );
    };

    updateToolbarBounds();
    const unsubscribe = HitRegionRegistry.subscribe(updateToolbarBounds);
    window.addEventListener("resize", updateToolbarBounds);
    // Low-frequency fallback handles CSS transitions / drag repositioning without 4Hz idle churn.
    const intervalId = window.setInterval(updateToolbarBounds, 1000);

    return () => {
      unsubscribe();
      window.removeEventListener("resize", updateToolbarBounds);
      window.clearInterval(intervalId);
      void syncRenderObject(TOOLBAR_OBJECT_ID, false, TOOLBAR_Z_INDEX, null, []);
    };
  }, [isFullScreenOverlay]);
};
