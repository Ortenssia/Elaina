import { useEffect, useLayoutEffect, useState } from "react";
import type React from "react";
import { availableMonitors, getCurrentWindow } from "@tauri-apps/api/window";
import { placeCameraPreview, type CameraRect } from "./cameraPlacement";

interface CameraPreviewProps {
  panelRef?: React.RefObject<HTMLDivElement | null>;
  anchorRef: React.RefObject<HTMLDivElement | null>;
  layoutKey: string;
  cameraOpen: boolean;
  mediaBusy: boolean;
  cameraVideoRef: React.RefObject<HTMLVideoElement | null>;
  onCapture: () => void;
  onClose: () => void;
}

export default function CameraPreview(props: CameraPreviewProps) {
  const { panelRef, anchorRef, layoutKey, cameraOpen, mediaBusy, cameraVideoRef, onCapture, onClose } = props;
  const [areas, setAreas] = useState<CameraRect[]>([]);
  const [aspect, setAspect] = useState(4 / 3);
  const [placement, setPlacement] = useState<CameraRect | null>(null);
  useEffect(() => {
    if (!cameraOpen) return;
    let disposed = false;
    const refresh = async () => {
      let workAreas: CameraRect[] = [];
      try {
        const [monitors, origin] = await Promise.all([availableMonitors(), getCurrentWindow().innerPosition()]);
        const scale = window.devicePixelRatio || 1;
        workAreas = monitors.map(({ workArea }) => {
          const left = Math.max(0, (workArea.position.x - origin.x) / scale);
          const top = Math.max(0, (workArea.position.y - origin.y) / scale);
          const right = Math.min(innerWidth, (workArea.position.x + workArea.size.width - origin.x) / scale);
          const bottom = Math.min(innerHeight, (workArea.position.y + workArea.size.height - origin.y) / scale);
          return { left, top, width: right - left, height: bottom - top };
        }).filter(area => area.width > 16 && area.height > 16);
      } catch { /* Browser/unsupported monitor API: keep preview within the viewport. */ }
      if (!disposed) setAreas(workAreas);
    };
    void refresh();
    const nativeListeners: Promise<() => void>[] = [];
    try {
      const current = getCurrentWindow();
      nativeListeners.push(current.onMoved(refresh).catch(() => () => {}), current.onScaleChanged(refresh).catch(() => () => {}));
    } catch { /* No native window in a browser preview. */ }
    window.addEventListener("resize", refresh);
    window.addEventListener("elaina-desktop-geometry-settled", refresh);
    return () => {
      disposed = true;
      window.removeEventListener("resize", refresh);
      window.removeEventListener("elaina-desktop-geometry-settled", refresh);
      nativeListeners.forEach(listener => { void listener.then(unlisten => unlisten()).catch(() => {}); });
    };
  }, [cameraOpen]);
  useLayoutEffect(() => {
    if (!cameraOpen) return;
    const measure = () => {
      const anchor = anchorRef.current?.getBoundingClientRect()
        ?? { left: innerWidth - 340, top: innerHeight - 64, width: 340, height: 64 };
      setPlacement(placeCameraPreview(anchor, areas.length ? areas : [{ left: 0, top: 0, width: innerWidth, height: innerHeight }], aspect));
    };
    measure();
    const observer = new ResizeObserver(measure);
    if (anchorRef.current) observer.observe(anchorRef.current);
    return () => observer.disconnect();
  }, [cameraOpen, anchorRef, layoutKey, areas, aspect]);
  if (!cameraOpen) return null;
  return (
    <div ref={panelRef} data-camera-preview role="region" aria-label="摄像头预览"
      className="fixed flex flex-col rounded-[22px] overflow-hidden bg-[#1a1a2e]/95 border border-white/15 shadow-xl z-[80] pointer-events-auto"
      style={{ ...placement, visibility: placement ? "visible" : "hidden" }}>
      <div className="h-8 shrink-0 flex items-center justify-between px-3 text-xs text-white/80">
        <span>摄像头预览</span>
        <button type="button" onClick={onClose} aria-label="关闭摄像头" title="关闭摄像头" className="px-2 h-full text-white hover:text-rose-300">×</button>
      </div>
      <video ref={cameraVideoRef} className="w-full flex-1 min-h-0 object-contain bg-black/70" muted playsInline
        onLoadedMetadata={event => { const v = event.currentTarget; if (v.videoWidth && v.videoHeight) setAspect(v.videoWidth / v.videoHeight); }} />
      <button type="button" className="h-10 shrink-0 w-full px-3 text-xs font-bold text-white bg-emerald-600 hover:bg-emerald-500 disabled:bg-zinc-600"
        disabled={mediaBusy} onClick={onCapture}>拍照让伊蕾娜看看</button>
    </div>
  );
}
