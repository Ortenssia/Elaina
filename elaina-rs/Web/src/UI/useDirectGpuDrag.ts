import { useCallback, useRef, type PointerEvent as ReactPointerEvent, type RefObject } from "react";

interface DragState {
  pointerId: number;
  startX: number;
  startY: number;
  startOffsetX: number;
  startOffsetY: number;
  pendingDeltaX: number;
  pendingDeltaY: number;
}

interface UseDirectGpuDragOptions {
  elementRef: RefObject<HTMLElement | null>;
  enabled: boolean;
  offsetX: number;
  offsetY: number;
  coordinateScale: number;
  onCommit: (nextX: number, nextY: number) => void;
}

/**
 * High-frequency imperative GPU drag hook.
 * Applies `translate3d(...)` directly to the DOM node during `pointermove` to avoid
 * 60/120Hz React re-renders and localStorage thrashing, committing state once on `pointerup`.
 */
export function useDirectGpuDrag({
  elementRef,
  enabled,
  offsetX,
  offsetY,
  coordinateScale,
  onCommit,
}: UseDirectGpuDragOptions) {
  const dragRef = useRef<DragState | null>(null);

  const clearGpuTransform = useCallback(() => {
    const el = elementRef.current;
    if (!el) return;
    el.style.transform = "";
    el.style.willChange = "";
  }, [elementRef]);

  const handlePointerDown = useCallback(
    (e: ReactPointerEvent<HTMLElement>) => {
      if (!enabled || e.button !== 0) return;
      e.preventDefault();
      e.stopPropagation();
      e.currentTarget.setPointerCapture(e.pointerId);
      dragRef.current = {
        pointerId: e.pointerId,
        startX: e.clientX,
        startY: e.clientY,
        startOffsetX: offsetX,
        startOffsetY: offsetY,
        pendingDeltaX: 0,
        pendingDeltaY: 0,
      };
    },
    [enabled, offsetX, offsetY],
  );

  const handlePointerMove = useCallback(
    (e: ReactPointerEvent<HTMLElement>) => {
      const drag = dragRef.current;
      if (!drag || drag.pointerId !== e.pointerId) return;
      e.stopPropagation();
      const scale = coordinateScale > 0 ? coordinateScale : 1;
      const dx = (e.clientX - drag.startX) / scale;
      const dy = (e.clientY - drag.startY) / scale;
      drag.pendingDeltaX = dx;
      drag.pendingDeltaY = dy;
      const el = elementRef.current;
      if (el) {
        el.style.willChange = "transform";
        el.style.transform = `translate3d(${dx}px, ${dy}px, 0)`;
      }
    },
    [coordinateScale, elementRef],
  );

  const handlePointerUp = useCallback(
    (e: ReactPointerEvent<HTMLElement>) => {
      const drag = dragRef.current;
      if (!drag || drag.pointerId !== e.pointerId) return;
      e.stopPropagation();
      if (e.currentTarget.hasPointerCapture(e.pointerId)) {
        e.currentTarget.releasePointerCapture(e.pointerId);
      }
      dragRef.current = null;
      clearGpuTransform();
      if (drag.pendingDeltaX !== 0 || drag.pendingDeltaY !== 0) {
        onCommit(drag.startOffsetX + drag.pendingDeltaX, drag.startOffsetY + drag.pendingDeltaY);
      }
    },
    [clearGpuTransform, onCommit],
  );

  const handlePointerCancel = useCallback(
    (e: ReactPointerEvent<HTMLElement>) => {
      const drag = dragRef.current;
      if (!drag || drag.pointerId !== e.pointerId) return;
      e.stopPropagation();
      if (e.currentTarget.hasPointerCapture(e.pointerId)) {
        e.currentTarget.releasePointerCapture(e.pointerId);
      }
      dragRef.current = null;
      clearGpuTransform();
    },
    [clearGpuTransform],
  );

  const handleLostPointerCapture = useCallback(() => {
    if (!dragRef.current) return;
    dragRef.current = null;
    clearGpuTransform();
  }, [clearGpuTransform]);

  return {
    handlePointerDown,
    handlePointerMove,
    handlePointerUp,
    handlePointerCancel,
    handleLostPointerCapture,
  };
}
