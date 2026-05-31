import { useEffect, type RefObject } from "react";
import { syncRenderObject } from "./RenderObjectSync";
import type { Bounds, HitRegion } from "../Service/commandBus";

interface UseToolbarRenderSyncParams {
  cameraOpen: boolean;
  cameraPreviewRef: RefObject<HTMLDivElement | null>;
  chatPanelRef: RefObject<HTMLDivElement | null>;
  controlBarRef: RefObject<HTMLDivElement | null>;
  badgesRef?: RefObject<HTMLDivElement | null>;
  isControlsVisible: boolean;
  keyboardOpen: boolean;
  isFullScreenOverlay: boolean;
}

const TOOLBAR_OBJECT_ID = "renderer.toolbar";
const TOOLBAR_Z_INDEX = 30;

const boundsFromElement = (element: HTMLElement): Bounds => {
  const rect = element.getBoundingClientRect();
  return {
    x: rect.left,
    y: rect.top,
    width: rect.width,
    height: rect.height,
  };
};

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

export const useToolbarRenderSync = ({
  cameraOpen,
  cameraPreviewRef,
  chatPanelRef,
  controlBarRef,
  badgesRef,
  isControlsVisible,
  keyboardOpen,
  isFullScreenOverlay,
}: UseToolbarRenderSyncParams) => {
  useEffect(() => {
    if (isFullScreenOverlay) {
      const bounds = fullViewportBounds();
      void syncRenderObject(TOOLBAR_OBJECT_ID, true, TOOLBAR_Z_INDEX, bounds, [
        { id: "full_screen_overlay", bounds, behavior: "interactive" },
      ]);
      return () => {
        void syncRenderObject(TOOLBAR_OBJECT_ID, false, TOOLBAR_Z_INDEX, null, []);
      };
    }

    const updateToolbarBounds = () => {
      const hitRegions: HitRegion[] = [];
      let overallBounds: Bounds | null = null;

      if (isControlsVisible && controlBarRef.current) {
        const bounds = boundsFromElement(controlBarRef.current);
        hitRegions.push({ id: "toolbar_body", bounds, behavior: "interactive" });
        overallBounds = mergeBounds(overallBounds, bounds);
      }

      if (isControlsVisible && badgesRef && badgesRef.current) {
        const badgesEl = badgesRef.current;
        const rect = badgesEl.getBoundingClientRect();
        const bounds = {
          x: rect.left,
          y: rect.top,
          width: rect.width,
          height: rect.height,
        };

        const interactiveEls = badgesEl.querySelectorAll(".pointer-events-auto");
        interactiveEls.forEach((el, index) => {
          const r = el.getBoundingClientRect();
          if (r.width > 0 && r.height > 0) {
            hitRegions.push({
              id: `badge_interactive_${index}`,
              bounds: {
                x: r.left,
                y: r.top,
                width: r.width,
                height: r.height,
              },
              behavior: "interactive",
            });
          }
        });

        if (interactiveEls.length > 0) {
          overallBounds = mergeBounds(overallBounds, bounds);
        }
      }

      if (keyboardOpen && chatPanelRef.current) {
        const bounds = boundsFromElement(chatPanelRef.current);
        hitRegions.push({ id: "chat_panel", bounds, behavior: "interactive" });
        overallBounds = mergeBounds(overallBounds, bounds);
      }

      if (cameraOpen && cameraPreviewRef.current) {
        const bounds = boundsFromElement(cameraPreviewRef.current);
        hitRegions.push({ id: "camera_preview", bounds, behavior: "interactive" });
        overallBounds = mergeBounds(overallBounds, bounds);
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

    let intervalId: number | undefined;
    if (isControlsVisible || keyboardOpen || cameraOpen) {
      intervalId = window.setInterval(updateToolbarBounds, 250);
    }

    return () => {
      if (intervalId) window.clearInterval(intervalId);
      void syncRenderObject(TOOLBAR_OBJECT_ID, false, TOOLBAR_Z_INDEX, null, []);
    };
  }, [
    cameraOpen,
    cameraPreviewRef,
    chatPanelRef,
    controlBarRef,
    badgesRef,
    isControlsVisible,
    keyboardOpen,
    isFullScreenOverlay,
  ]);
};
