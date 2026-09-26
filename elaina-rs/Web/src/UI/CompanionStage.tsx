import React, { useEffect, useMemo, useRef, useState, useCallback } from "react";
import MascotCanvas from "../components/MascotCanvas";
import CameraPreview from "./CameraPreview";
import WindowResizeHandles from "./WindowResizeHandles";
import WindowControls from "./WindowControls";
import CapabilityBubbleContainer from "./CapabilityBubbleContainer";
import type { CapabilityBubbleData } from "./CapabilityBubble";
import ChatPanel from "./ChatPanel";
import ControlBar from "./ControlBar";
import HeaderBadges from "./HeaderBadges";
import SpeechBubble from "./SpeechBubble";
import type { CompanionSpeechStopAction } from "./SpeechBubble";
import UserSpeechBubble from "./UserSpeechBubble";
import type { TtsServiceStatus } from "../Service/tts";
import type { MouthSignal } from "../Service/mouthSignal";
import InteractiveSurface from "../Renderer/InteractiveSurface";
import { useRegisterHitRegion } from "../Renderer/HitRegionRegistry";

export interface CompanionStageModel {
  isDesktop: boolean;
  hasActiveAudio: boolean;
  buildMark: string;
  bubbleActionText: string;
  bubbleText: string;
  bubbleSubtitleText: string;
  bubbleVisible: boolean;
  cameraOpen: boolean;
  currentSkinPath: string;
  skinRenderRevision: number;
  submissionLocked: boolean;
  inputText: string;
  intimacy: number;
  isControlsVisible: boolean;
  keyboardOpen: boolean;
  mascotMood: string;
  mascotRenderScale: number;
  mascotOnlyCapture: boolean;
  companionCaptureSuppressed: boolean;
  mediaBusy: boolean;
  micActive: boolean;
  motionGroup: string;
  mouthSignal: MouthSignal;
  showSettings: boolean;
  statusText: string;
  systemNotice: string;
  userBubbleText: string;
  userBubbleVisible: boolean;
  voiceEnabled: boolean;
  ttsServices: TtsServiceStatus[];
  activeTtsProvider?: string;
  activeCapabilityBubbles: Map<string, CapabilityBubbleData>;
}

export interface CompanionStageRefs {
  cameraPreviewRef: React.RefObject<HTMLDivElement | null>;
  cameraVideoRef: React.RefObject<HTMLVideoElement | null>;
  chatPanelRef: React.RefObject<HTMLDivElement | null>;
  controlBarRef: React.RefObject<HTMLDivElement | null>;
  headerBadgesRef?: React.RefObject<HTMLDivElement | null>;
}

export interface CompanionStageActions {
  onStopAudio: (action: CompanionSpeechStopAction) => void;
  onCaptureCameraFrame: () => void;
  onDesktopVision: (withMascot: boolean) => void;
  onMascotDialogue: (text: string) => void;
  onMascotHoverChange: (hovered: boolean) => void;
  onMascotPartClick: (partName: string) => void;
  onHideBubble: () => void;
  onOpenHistory: () => void;
  onPromptChange: (value: string) => void;
  onRecallInput: (direction: -1 | 1) => void;
  onSendPrompt: () => void;
  onStartWindowDrag: (event: React.MouseEvent<HTMLElement>) => void;
  onToggleCamera: () => void;
  onToggleKeyboard: () => void;
  onToggleMic: () => void;
  onToggleSettings: () => void;
  onToggleVoice: () => void;
  onControlBarHoverChange: (hovered: boolean) => void;
  onQuit: () => void;
  onSelectTtsProvider: (provider: string) => void;
}

interface CompanionStageProps {
  actions: CompanionStageActions;
  model: CompanionStageModel;
  refs: CompanionStageRefs;
  renderAside?: (mascotRect: LayoutRect, viewport: { width: number; height: number }) => React.ReactNode;
}

interface LayoutOffset {
  x: number;
  y: number;
  scale?: number;
}
type LayoutOffsets = Record<string, LayoutOffset>;

interface LayoutRect {
  left: number;
  top: number;
  width: number;
  height: number;
}

const DEFAULT_LAYOUT_RECTS: Record<string, (viewportWidth: number, viewportHeight: number) => LayoutRect> = {
  badges: (vw) => ({ left: vw - 40 - 330, top: 15, width: 330, height: 48 }),
  bubble: (vw, vh) => ({ left: vw - 370 - 330, top: vh - 285 - 150, width: 330, height: 150 }),
  userBubble: (vw, vh) => ({ left: vw - 370 - 330, top: vh - 125 - 120, width: 330, height: 120 }),
  mascot: (vw, vh) => ({ left: vw - 20 - 330, top: vh - 65 - 500, width: 330, height: 500 }),
  chatPanel: (vw, vh) => ({ left: vw - 370 - 340, top: vh - 5 - 120, width: 340, height: 120 }),
  controlBar: (vw, vh) => ({ left: vw - 15 - 340, top: vh - 5 - 64, width: 340, height: 64 }),
};

const MIN_LAYOUT_SCALE = 0.25;
const MAX_LAYOUT_SCALE = 3;

const clampLayoutScale = (scale: number) =>
  Number.isFinite(scale) ? Math.min(MAX_LAYOUT_SCALE, Math.max(MIN_LAYOUT_SCALE, scale)) : 1;

const normalizeLayoutScale = (scale: number | undefined) =>
  scale === undefined ? 1 : clampLayoutScale(scale);

const normalizeLayoutOffset = (offset: LayoutOffset): LayoutOffset => {
  const scale = normalizeLayoutScale(offset.scale);
  return scale === 1
    ? { x: offset.x, y: offset.y }
    : { x: offset.x, y: offset.y, scale };
};

const isOffsetFinite = (offset: unknown): offset is LayoutOffset => {
  if (!offset || typeof offset !== "object") return false;
  const value = offset as LayoutOffset;
  return (
    Number.isFinite(value.x) &&
    Number.isFinite(value.y) &&
    (value.scale === undefined || Number.isFinite(value.scale))
  );
};

const sanitizeLayoutOffsets = (offsets: LayoutOffsets): LayoutOffsets => {
  if (!offsets || typeof offsets !== "object" || Array.isArray(offsets)) return {};
  return Object.fromEntries(Object.entries(offsets)
    .filter((entry): entry is [string, LayoutOffset] => isOffsetFinite(entry[1]))
    .map(([id, offset]) => [id, normalizeLayoutOffset(offset)]));
};

const saveLayoutOffsets = (offsets: LayoutOffsets) => {
  try {
    if (Object.keys(offsets).length === 0) {
      localStorage.removeItem("elaina_layout_offsets");
    } else {
      localStorage.setItem("elaina_layout_offsets", JSON.stringify(offsets));
    }
  } catch (error) {
    console.warn("Unable to remember companion layout:", error);
  }
};

// Zoom is scene state. Legacy mascot zoom also translated its wrapper; undo that
// translation once when moving to a shared scene transform.
const loadSceneLayout = () => {
  try {
    const offsets = sanitizeLayoutOffsets(JSON.parse(localStorage.getItem("elaina_layout_offsets") ?? "{}"));
    const savedZoom = JSON.parse(localStorage.getItem("elaina_companion_zoom") ?? "null");
    const hasSceneZoom = typeof savedZoom === "number" && Number.isFinite(savedZoom);
    const legacyScale = normalizeLayoutScale(offsets.mascot?.scale);
    if (offsets.mascot) {
      const { x, y } = offsets.mascot;
      offsets.mascot = {
        x: x + (hasSceneZoom ? 0 : 330 * (legacyScale - 1) / 2),
        y: y + (hasSceneZoom ? 0 : 500 * (legacyScale - 1)),
      };
    }
    const savedPosition = JSON.parse(localStorage.getItem("elaina_companion_position") ?? "null");
    const position = isOffsetFinite(savedPosition) ? { x: savedPosition.x, y: savedPosition.y } : { x: 0, y: 0 };
    return { offsets, zoom: hasSceneZoom ? clampLayoutScale(savedZoom) : legacyScale, position };
  } catch {
    return { offsets: {} as LayoutOffsets, zoom: 1, position: { x: 0, y: 0 } };
  }
};

const ZOOM_CONTROL_IDLE_MS = 2000;

interface DraggableWrapperProps {
  id: string;
  baseRect: LayoutRect;
  isEditable: boolean;
  offset: LayoutOffset;
  onOffsetChange: (id: string, offset: LayoutOffset) => void;
  coordinateScale: number;
  children: React.ReactNode;
  className?: string;
  label: string;
  activeInteraction?: boolean;
  interactionQuery?: string;
}

function DraggableWrapper({
  id,
  baseRect,
  isEditable,
  offset,
  onOffsetChange,
  coordinateScale,
  children,
  className = "",
  label,
  activeInteraction = false,
  interactionQuery,
}: DraggableWrapperProps) {
  const wrapperRef = useRef<HTMLDivElement | null>(null);
  const dragRef = useRef<{
    pointerId: number;
    startX: number;
    startY: number;
    startOffsetX: number;
    startOffsetY: number;
  } | null>(null);

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!isEditable) return;
    if (e.button !== 0) return;
    
    e.preventDefault();
    e.stopPropagation();
    e.currentTarget.setPointerCapture(e.pointerId);
    
    dragRef.current = {
      pointerId: e.pointerId,
      startX: e.clientX,
      startY: e.clientY,
      startOffsetX: offset.x,
      startOffsetY: offset.y,
    };
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (!drag || drag.pointerId !== e.pointerId) return;
    
    e.stopPropagation();
    const dx = (e.clientX - drag.startX) / coordinateScale;
    const dy = (e.clientY - drag.startY) / coordinateScale;
    
    onOffsetChange(id, {
      x: drag.startOffsetX + dx,
      y: drag.startOffsetY + dy,
    });
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (!drag || drag.pointerId !== e.pointerId) return;
    
    e.stopPropagation();
    if (e.currentTarget.hasPointerCapture(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId);
    dragRef.current = null;
  };

  const currentScale = normalizeLayoutScale(offset.scale);

  return (
    <InteractiveSurface
      regionId={`draggable_wrapper_${id}`}
      elementRef={wrapperRef}
      active={isEditable || activeInteraction}
      regionSelector={isEditable ? undefined : interactionQuery}
      style={{
        left: `${baseRect.left + offset.x}px`,
        top: `${baseRect.top + offset.y}px`,
        width: `${baseRect.width * currentScale}px`,
        height: `${baseRect.height * currentScale}px`,
      }}
      className={`absolute ${className}`}
    >
      {isEditable && (
        <div 
          data-no-drag
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerCancel={handlePointerUp}
          onLostPointerCapture={() => { dragRef.current = null; }}
          className="absolute inset-0 bg-purple-950/30 backdrop-blur-[1px] border-2 border-dashed border-purple-400/80 rounded-3xl flex flex-col items-center justify-center cursor-move z-[999] pointer-events-auto shadow-[0_0_15px_rgba(168,85,247,0.3)] animate-pulse"
        >
          <span className="text-[10px] font-bold text-white bg-purple-700/90 px-2 py-0.5 rounded-lg shadow-md font-serif tracking-wider select-none">
            {label}
          </span>
          <span className="text-[8px] text-purple-200 mt-1 select-none font-sans font-semibold">
            拖动以移动位置
          </span>
        </div>
      )}
      {children}
    </InteractiveSurface>
  );
}

export default function CompanionStage(props: CompanionStageProps) {
  const {
    actions,
    model,
    refs,
  } = props;
  const {
    isDesktop,
    buildMark,
    bubbleActionText,
    bubbleText,
    bubbleSubtitleText,
    bubbleVisible,
    cameraOpen,
    submissionLocked,
    inputText,
    intimacy,
    isControlsVisible,
    keyboardOpen,
    currentSkinPath,
    skinRenderRevision,
    mascotMood,
    mascotRenderScale,
    mascotOnlyCapture,
    companionCaptureSuppressed,
    mediaBusy,
    micActive,
    motionGroup,
    mouthSignal,
    showSettings,
    statusText,
    systemNotice,
    userBubbleText,
    userBubbleVisible,
    voiceEnabled,
    ttsServices,
    activeTtsProvider,
    activeCapabilityBubbles,
  } = model;
  const {
    cameraPreviewRef,
    cameraVideoRef,
    chatPanelRef,
    controlBarRef,
    headerBadgesRef,
  } = refs;
  const {
    onCaptureCameraFrame,
    onDesktopVision,
    onMascotDialogue,
    onMascotHoverChange,
    onMascotPartClick,
    onOpenHistory,
    onPromptChange,
    onRecallInput,
    onSendPrompt,
    onStartWindowDrag,
    onToggleCamera,
    onToggleKeyboard,
    onToggleMic,
    onToggleSettings,
    onToggleVoice,
    onControlBarHoverChange,
    onQuit,
    onSelectTtsProvider,
  } = actions;

  const [sceneLayout, setSceneLayout] = useState(loadSceneLayout);
  const { offsets: layoutOffsets, zoom: sceneScale, position: scenePosition } = sceneLayout;
  const stageRef = useRef<HTMLDivElement | null>(null);
  const [zoomControlsVisible, setZoomControlsVisible] = useState(false);
  const zoomTimer = useRef<number | undefined>(undefined);
  const zoomPointerHeld = useRef(false);

  useEffect(() => {
    saveLayoutOffsets(layoutOffsets);
    try {
      localStorage.setItem("elaina_companion_zoom", JSON.stringify(sceneScale));
      localStorage.setItem("elaina_companion_position", JSON.stringify(scenePosition));
    } catch (error) {
      console.warn("Unable to remember companion zoom:", error);
    }
  }, [layoutOffsets, sceneScale, scenePosition]);

  const clearZoomTimer = useCallback(() => {
    window.clearTimeout(zoomTimer.current);
    zoomTimer.current = undefined;
  }, []);
  const showZoomControls = useCallback(() => {
    setZoomControlsVisible(true);
    clearZoomTimer();
    if (!zoomPointerHeld.current) {
      zoomTimer.current = window.setTimeout(() => setZoomControlsVisible(false), ZOOM_CONTROL_IDLE_MS);
    }
  }, [clearZoomTimer]);

  useEffect(() => {
    const release = () => {
      if (!zoomPointerHeld.current) return;
      zoomPointerHeld.current = false;
      showZoomControls();
    };
    window.addEventListener("pointerup", release, true);
    window.addEventListener("pointercancel", release, true);
    window.addEventListener("blur", release);
    return () => {
      window.removeEventListener("pointerup", release, true);
      window.removeEventListener("pointercancel", release, true);
      window.removeEventListener("blur", release);
      clearZoomTimer();
    };
  }, [clearZoomTimer, showZoomControls]);

  useEffect(() => {
    if (mascotOnlyCapture || companionCaptureSuppressed) {
      zoomPointerHeld.current = false;
      clearZoomTimer();
      setZoomControlsVisible(false);
    }
  }, [mascotOnlyCapture, companionCaptureSuppressed, clearZoomTimer]);

  // A shared transform preserves the entire arrangement. Never write offsets
  // while zooming or clamp individual widgets using their zoomed dimensions.
  useEffect(() => {
    const element = stageRef.current;
    if (!element || mascotOnlyCapture || companionCaptureSuppressed) return;
    const wheel = (event: WheelEvent) => {
      const target = event.target as HTMLElement;
      if (!event.deltaY || target.closest('input, textarea, select, button, [contenteditable], [data-native-interactive="draggable_wrapper_bubble"], [data-native-interactive="draggable_wrapper_userBubble"], [data-native-interactive="draggable_wrapper_chatPanel"]')) return;
      event.preventDefault();
      event.stopPropagation();
      const pixels = event.deltaY * (event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? window.innerHeight : 1);
      const delta = Math.max(-120, Math.min(120, pixels));
      setSceneLayout(prev => ({ ...prev, zoom: clampLayoutScale(prev.zoom * Math.exp(-delta * 0.002)) }));
      showZoomControls();
    };
    element.addEventListener("wheel", wheel, { passive: false });
    return () => element.removeEventListener("wheel", wheel);
  }, [mascotOnlyCapture, companionCaptureSuppressed, showZoomControls]);

  const [isLayoutEditable, setIsLayoutEditable] = useState(false);
  const [viewportSize, setViewportSize] = useState(() => ({
    width: Math.max(window.innerWidth || 0, 1),
    height: Math.max(window.innerHeight || 0, 1),
  }));

  useEffect(() => {
    const handleResize = () => {
      setViewportSize({
        width: Math.max(window.innerWidth || 0, 1),
        height: Math.max(window.innerHeight || 0, 1),
      });
    };

    window.addEventListener("resize", handleResize);
    return () => window.removeEventListener("resize", handleResize);
  }, []);

  const baseRects = useMemo(() => {
    const rects: Record<string, LayoutRect> = {};
    Object.entries(DEFAULT_LAYOUT_RECTS).forEach(([id, getRect]) => {
      rects[id] = getRect(viewportSize.width, viewportSize.height);
    });
    return rects;
  }, [viewportSize.height, viewportSize.width]);

  const visibleOffsets = layoutOffsets;
  const clampPosition = (position: number, available: number, extent: number) => {
    const end = available - extent - 8;
    return Math.min(Math.max(position, Math.min(8, end)), Math.max(8, end));
  };
  const clampOffset = (id: string, offset: LayoutOffset, layout: typeof sceneLayout): LayoutOffset => {
    const rect = baseRects[id];
    const zoom = layout.zoom;
    const originX = viewportSize.width * (1 - zoom) + layout.position.x;
    const originY = viewportSize.height * (1 - zoom) + layout.position.y;
    const ownScale = normalizeLayoutScale(offset.scale);
    return normalizeLayoutOffset({
      ...offset,
      x: (clampPosition(originX + (rect.left + offset.x) * zoom, viewportSize.width, rect.width * ownScale * zoom) - originX) / zoom - rect.left,
      y: (clampPosition(originY + (rect.top + offset.y) * zoom, viewportSize.height, rect.height * ownScale * zoom) - originY) / zoom - rect.top,
    });
  };

  const lastLayoutViewport = useRef<{ width: number; height: number } | null>((() => {
    try { return JSON.parse(localStorage.getItem("elaina_layout_viewport") ?? "null"); }
    catch { return null; }
  })());
  // Recover when the desktop dimensions change, not when reopening the same
  // zoomed layout. Zoom can intentionally put part of the scene off screen.
  useEffect(() => {
    const previous = lastLayoutViewport.current;
    const changed = previous?.width !== viewportSize.width || previous?.height !== viewportSize.height;
    lastLayoutViewport.current = viewportSize;
    try { localStorage.setItem("elaina_layout_viewport", JSON.stringify(viewportSize)); } catch { /* Optional local preference. */ }
    setSceneLayout(prev => {
      const far = Math.max(viewportSize.width, viewportSize.height) * 4;
      if (!changed && !Object.values(prev.offsets).some(offset => Math.abs(offset.x) > far || Math.abs(offset.y) > far)) return prev;
      const offsets = { ...prev.offsets };
      for (const id of Object.keys(baseRects)) {
        const before = offsets[id] ?? { x: 0, y: 0 };
        const after = clampOffset(id, before, prev);
        if (Math.abs(before.x - after.x) > .01 || Math.abs(before.y - after.y) > .01) offsets[id] = after;
      }
      return JSON.stringify(offsets) === JSON.stringify(prev.offsets) ? prev : { ...prev, offsets };
    });
  }, [viewportSize.width, viewportSize.height]);

  const handleOffsetChange = (id: string, offset: LayoutOffset) => {
    setSceneLayout(prev => ({
      ...prev,
      offsets: { ...prev.offsets, [id]: clampOffset(id, { ...prev.offsets[id], ...offset }, prev) },
    }));
  };

  const moveScene = (dx: number, dy: number) => {
    setSceneLayout(prev => {
      const mascot = baseRects.mascot;
      const offset = prev.offsets.mascot ?? { x: 0, y: 0 };
      const x = viewportSize.width * (1 - prev.zoom) + prev.position.x + (mascot.left + offset.x) * prev.zoom;
      const y = viewportSize.height * (1 - prev.zoom) + prev.position.y + (mascot.top + offset.y) * prev.zoom;
      const nextX = Math.min(viewportSize.width - 48, Math.max(48 - mascot.width * prev.zoom, x + dx));
      const nextY = Math.min(viewportSize.height - 48, Math.max(48 - mascot.height * prev.zoom, y + dy));
      return { ...prev, position: { x: prev.position.x + nextX - x, y: prev.position.y + nextY - y } };
    });
  };
  const sceneDrag = useRef<{ id: number; x: number; y: number } | null>(null);
  const beginSceneDrag = (event: React.PointerEvent<HTMLDivElement>) => {
    if (!isDesktop || mascotOnlyCapture || event.button !== 0) return;
    if ((event.target as Element).closest("button, input, textarea, select, a, label, [contenteditable], [data-no-drag]")) return;
    event.preventDefault();
    event.stopPropagation();
    event.currentTarget.setPointerCapture(event.pointerId);
    sceneDrag.current = { id: event.pointerId, x: event.clientX, y: event.clientY };
  };
  const endSceneDrag = (event: React.PointerEvent<HTMLDivElement>) => {
    if (sceneDrag.current?.id !== event.pointerId) return;
    sceneDrag.current = null;
    if (event.currentTarget.hasPointerCapture(event.pointerId)) event.currentTarget.releasePointerCapture(event.pointerId);
  };
  useEffect(() => {
    if (!isLayoutEditable) return;
    const exitLayout = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopImmediatePropagation();
      setIsLayoutEditable(false);
    };
    window.addEventListener("keydown", exitLayout, true);
    return () => window.removeEventListener("keydown", exitLayout, true);
  }, [isLayoutEditable]);

  const handleScaleChange = (scale: number) => {
    setSceneLayout(prev => ({ ...prev, zoom: clampLayoutScale(scale) }));
    showZoomControls();
  };

  const handleResetLayout = () => {
    setSceneLayout({ offsets: {}, zoom: 1, position: { x: 0, y: 0 } });
  };

  const getCameraRegions = useCallback(() => {
    if (!cameraPreviewRef.current) return [];
    const rect = cameraPreviewRef.current.getBoundingClientRect();
    return [{
      id: "camera_preview",
      bounds: { x: rect.left, y: rect.top, width: rect.width, height: rect.height },
      behavior: "interactive" as const
    }];
  }, []);
  useRegisterHitRegion("camera_preview", cameraOpen, getCameraRegions);

  return companionCaptureSuppressed ? null : (
    <InteractiveSurface
      regionId="companion_window"
      elementRef={stageRef}
      active={!mascotOnlyCapture && (!isDesktop || isLayoutEditable)}
      onMouseDown={mascotOnlyCapture || isDesktop ? undefined : onStartWindowDrag}
      onPointerDown={beginSceneDrag}
      onPointerMove={event => {
        const drag = sceneDrag.current;
        if (!drag || drag.id !== event.pointerId) return;
        moveScene(event.clientX - drag.x, event.clientY - drag.y);
        sceneDrag.current = { id: drag.id, x: event.clientX, y: event.clientY };
      }}
      onPointerUp={endSceneDrag}
      onPointerCancel={endSceneDrag}
      onLostPointerCapture={() => { sceneDrag.current = null; }}
      onMouseMove={() => { if (!mascotOnlyCapture) onControlBarHoverChange(true); }}
      onMouseLeave={() => onControlBarHoverChange(false)}
      className="absolute inset-0 rounded-lg border border-transparent hover:border-white/15"
    >
      {!mascotOnlyCapture && !isDesktop && <WindowResizeHandles />}
      {!mascotOnlyCapture && zoomControlsVisible && (
        <InteractiveSurface regionId="companion_zoom_controls" data-no-drag data-companion-zoom-hud
          onPointerDownCapture={() => { zoomPointerHeld.current = true; clearZoomTimer(); }}
          onKeyDownCapture={showZoomControls}
          className={`absolute ${viewportSize.width < 760 ? "top-20" : keyboardOpen || isLayoutEditable ? "bottom-36" : "bottom-4"} left-4 z-[10000] flex items-center gap-2 rounded-xl border border-white/15 bg-slate-950/85 px-3 py-2 text-xs text-violet-100 pointer-events-auto`}>
          <label htmlFor="mascot-size">整体大小</label>
          <input id="mascot-size" type="range" min="25" max="300" step="1"
            className="w-28 accent-violet-400" aria-label="整体大小"
            value={Math.round(sceneScale * 100)}
            onChange={event => handleScaleChange(Number(event.target.value) / 100)} />
          <output htmlFor="mascot-size" className="w-10 text-right tabular-nums">
            {Math.round(sceneScale * 100)}%
          </output>
          <button type="button" className="rounded px-1.5 py-1 hover:bg-white/15"
            onClick={() => handleScaleChange(1)} title="恢复整体默认大小">重置</button>
        </InteractiveSurface>
      )}
      {isLayoutEditable && !mascotOnlyCapture && (
        <InteractiveSurface regionId="companion_layout_controls" data-no-drag className="fixed top-4 right-4 z-[10000] flex flex-wrap items-center gap-2 pointer-events-auto rounded-full bg-slate-950/90 p-1">
          <button
            onClick={handleResetLayout}
            className="px-4 py-2 bg-zinc-800/90 hover:bg-zinc-700/90 backdrop-blur-md border border-white/10 text-white text-xs font-bold rounded-full shadow-xl transition-all cursor-pointer hover:scale-105 active:scale-95"
          >
            重置默认布局
          </button>
          <button
            onClick={() => setIsLayoutEditable(false)}
            className="px-4 py-2 bg-gradient-to-r from-purple-600 to-indigo-600 hover:from-purple-500 hover:to-indigo-500 text-white text-xs font-bold rounded-full shadow-xl transition-all flex items-center gap-1.5 cursor-pointer hover:scale-105 active:scale-95"
          >
            🔒 保存并锁定布局
          </button>
          <WindowControls onQuit={onQuit} />
        </InteractiveSurface>
      )}

      <div data-companion-scene data-companion-zoom={sceneScale}
        className="absolute left-0 top-0 pointer-events-none"
        style={{ width: viewportSize.width, height: viewportSize.height,
          transform: `translate(${scenePosition.x}px, ${scenePosition.y}px) scale(${sceneScale})`, transformOrigin: "right bottom" }}>
      {!mascotOnlyCapture && (
      <DraggableWrapper
        id="badges"
        baseRect={baseRects.badges}
        isEditable={isLayoutEditable}
        offset={visibleOffsets.badges || { x: 0, y: 0 }}
        onOffsetChange={handleOffsetChange}
        coordinateScale={sceneScale}
        className="z-50"
        label="顶部徽章"
        activeInteraction={isControlsVisible}
        interactionQuery=".pointer-events-auto"
      >
        <HeaderBadges
          panelRef={headerBadgesRef}
          isVisible={isControlsVisible || isLayoutEditable}
          intimacy={intimacy}
          statusText={statusText}
          micActive={micActive}
          buildMark={buildMark}
          isLayoutEditable={isLayoutEditable}
          onToggleLayoutEditable={() => setIsLayoutEditable(!isLayoutEditable)}
          onResetLayout={handleResetLayout}
        />
      </DraggableWrapper>
      )}

      {!mascotOnlyCapture && (
        <DraggableWrapper
          id="bubble"
          baseRect={baseRects.bubble}
          isEditable={isLayoutEditable}
          offset={visibleOffsets.bubble || { x: 0, y: 0 }}
          onOffsetChange={handleOffsetChange}
        coordinateScale={sceneScale}
          className="z-50"
          activeInteraction={bubbleVisible}
          label="魔女气泡"
        >
          <SpeechBubble
            bubbleVisible={bubbleVisible || isLayoutEditable}
            bubbleText={bubbleText || (isLayoutEditable ? "这是一条魔女气泡示例，用于调整布局位置。" : "")}
            subtitleText={bubbleSubtitleText}
            actionText={bubbleActionText}
            onHide={actions.onHideBubble}
            onStopAudio={actions.onStopAudio}
            hasActiveAudio={model.hasActiveAudio}
          />
        </DraggableWrapper>
      )}

      {!mascotOnlyCapture && (
      <DraggableWrapper
        id="userBubble"
        baseRect={baseRects.userBubble}
        isEditable={isLayoutEditable}
        offset={visibleOffsets.userBubble || { x: 0, y: 0 }}
        onOffsetChange={handleOffsetChange}
        coordinateScale={sceneScale}
        className="z-50"
        activeInteraction={userBubbleVisible}
        label="用户气泡"
      >
        <UserSpeechBubble 
          bubbleVisible={userBubbleVisible || isLayoutEditable}
          bubbleText={userBubbleText || (isLayoutEditable ? "这是一条用户气泡示例，用于调整布局位置。" : "")}
        />
      </DraggableWrapper>
      )}

      {!mascotOnlyCapture && systemNotice ? (
        <div className="absolute right-[20px] top-[74px] max-w-[420px] px-3 py-2 text-xs font-semibold text-zinc-100 bg-black/70 border border-white/15 rounded-xl shadow-lg z-50 pointer-events-none">
          {systemNotice}
        </div>
      ) : null}

      <DraggableWrapper
          id="mascot"
          baseRect={baseRects.mascot}
          isEditable={isLayoutEditable && !mascotOnlyCapture}
          offset={visibleOffsets.mascot || { x: 0, y: 0 }}
          onOffsetChange={handleOffsetChange}
        coordinateScale={sceneScale}
          className="z-10"
          activeInteraction={isDesktop && !mascotOnlyCapture}
          label="看板娘"
        >
          <div className="relative w-full h-full" data-no-drag title="拖动移动窗口，滚轮整体缩放">
            <MascotCanvas
              key={`${currentSkinPath}:${skinRenderRevision}`}
              mouthSignal={mouthSignal}
              mood={mascotMood}
              motionGroup={motionGroup}
              renderScale={mascotRenderScale}
              displayScale={sceneScale}
              onDragBy={isDesktop && !mascotOnlyCapture ? moveScene : undefined}
              onDialogueTrigger={onMascotDialogue}
              onHoverChange={onMascotHoverChange}
              onPartClick={onMascotPartClick}
            />
          </div>
      </DraggableWrapper>

      {!mascotOnlyCapture && props.renderAside?.({
        left: baseRects.mascot.left + (visibleOffsets.mascot?.x ?? 0),
        top: baseRects.mascot.top + (visibleOffsets.mascot?.y ?? 0),
        width: baseRects.mascot.width * (visibleOffsets.mascot?.scale ?? 1),
        height: baseRects.mascot.height * (visibleOffsets.mascot?.scale ?? 1),
      }, viewportSize)}

      {!mascotOnlyCapture && (
        <CapabilityBubbleContainer
          activeCapabilities={activeCapabilityBubbles}
          mascotRect={baseRects.mascot}
          mascotOffset={visibleOffsets.mascot || { x: 0, y: 0 }}
          viewportSize={viewportSize}
        />
      )}

      {!mascotOnlyCapture && (
      <DraggableWrapper
        id="chatPanel"
        baseRect={baseRects.chatPanel}
        isEditable={isLayoutEditable}
        offset={visibleOffsets.chatPanel || { x: 0, y: 0 }}
        onOffsetChange={handleOffsetChange}
        coordinateScale={sceneScale}
        className="z-50"
        label="输入框"
        activeInteraction={keyboardOpen}
      >
        <ChatPanel
          panelRef={chatPanelRef}
          keyboardOpen={keyboardOpen || isLayoutEditable}
          inputText={inputText}
          submissionLocked={submissionLocked}
          mediaBusy={mediaBusy}
          onInputChange={onPromptChange}
          onRecallInput={onRecallInput}
          onSend={onSendPrompt}
          onDesktopVision={onDesktopVision}
          onOpenHistory={onOpenHistory}
        />
      </DraggableWrapper>
      )}

      {!mascotOnlyCapture && (
      <CameraPreview
        panelRef={cameraPreviewRef}
        cameraOpen={cameraOpen}
        keyboardOpen={keyboardOpen}
        mediaBusy={mediaBusy}
        cameraVideoRef={cameraVideoRef}
        onCapture={onCaptureCameraFrame}
      />
      )}

      {!mascotOnlyCapture && (
      <DraggableWrapper
        id="controlBar"
        baseRect={baseRects.controlBar}
        isEditable={isLayoutEditable}
        offset={visibleOffsets.controlBar || { x: 0, y: 0 }}
        onOffsetChange={handleOffsetChange}
        coordinateScale={sceneScale}
        className="z-50"
        label="控制栏"
        activeInteraction={isControlsVisible}
      >
        <ControlBar
          panelRef={controlBarRef}
          isControlsVisible={isControlsVisible || isLayoutEditable}
          keyboardOpen={keyboardOpen}
          voiceEnabled={voiceEnabled}
          micActive={micActive}
          cameraOpen={cameraOpen}
          showSettings={showSettings}
          ttsServices={ttsServices}
          activeTtsProvider={activeTtsProvider}
          onSelectTtsProvider={onSelectTtsProvider}
          onToggleKeyboard={onToggleKeyboard}
          onToggleVoice={onToggleVoice}
          onToggleMic={onToggleMic}
          onToggleCamera={onToggleCamera}
          onToggleSettings={onToggleSettings}
          onQuit={onQuit}
          onMouseDown={event => { if (!isDesktop) onStartWindowDrag(event); }}
          onHoverChange={onControlBarHoverChange}
        />
      </DraggableWrapper>
      )}
      </div>
    </InteractiveSurface>
  );
}
