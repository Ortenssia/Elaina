import { getCurrentWindow } from "@tauri-apps/api/window";

const edges = {
  North: "top-0 left-3 right-3 h-2 cursor-n-resize",
  South: "bottom-0 left-3 right-3 h-2 cursor-s-resize",
  East: "right-0 top-3 bottom-3 w-2 cursor-e-resize",
  West: "left-0 top-3 bottom-3 w-2 cursor-w-resize",
  NorthEast: "top-0 right-0 h-3 w-3 cursor-ne-resize",
  NorthWest: "top-0 left-0 h-3 w-3 cursor-nw-resize",
  SouthEast: "bottom-0 right-0 h-3 w-3 cursor-se-resize",
  SouthWest: "bottom-0 left-0 h-3 w-3 cursor-sw-resize",
} as const;

export default function WindowResizeHandles() {
  return Object.entries(edges).map(([direction, classes]) => (
    <div key={direction} data-window-resize={direction} data-no-drag
      className={`absolute z-[10001] pointer-events-auto ${classes}`}
      title="拖动调整窗口大小"
      onMouseDown={(event) => {
        if (event.button !== 0) return;
        event.preventDefault();
        event.stopPropagation();
        void getCurrentWindow().startResizeDragging(direction as keyof typeof edges)
          .catch(error => console.warn("Window resize unavailable:", error));
      }} />
  ));
}
