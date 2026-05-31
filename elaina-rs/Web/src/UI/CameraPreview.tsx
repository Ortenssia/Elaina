import type React from "react";

interface CameraPreviewProps {
  panelRef?: React.RefObject<HTMLDivElement | null>;
  cameraOpen: boolean;
  keyboardOpen: boolean;
  mediaBusy: boolean;
  cameraVideoRef: React.RefObject<HTMLVideoElement | null>;
  onCapture: () => void;
}

export default function CameraPreview(props: CameraPreviewProps) {
  const { panelRef, cameraOpen, keyboardOpen, mediaBusy, cameraVideoRef, onCapture } = props;
  if (!cameraOpen) return null;

  return (
    <div
      ref={panelRef}
      className={`absolute right-[30px] w-[320px] rounded-[22px] overflow-hidden bg-[#1a1a2e]/92 backdrop-blur-lg border border-white/15 shadow-xl z-50 pointer-events-auto transition-all duration-300 ${
        keyboardOpen ? "bottom-[198px]" : "bottom-[82px]"
      }`}
    >
      <video ref={cameraVideoRef} className="w-full max-h-[210px] object-cover bg-black/70" muted playsInline />
      <button
        className="w-full px-3 py-2 text-xs font-bold text-white bg-emerald-600 hover:bg-emerald-500 disabled:bg-zinc-600 transition-all"
        disabled={mediaBusy}
        onClick={onCapture}
      >
        拍照让伊蕾娜看看
      </button>
    </div>
  );
}
