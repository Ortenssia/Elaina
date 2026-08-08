import React, { useEffect, useMemo, useRef, useState, useCallback } from "react";
import MascotCanvas from "../components/MascotCanvas";
import CameraPreview from "./CameraPreview";
import CapabilityBubbleContainer from "./CapabilityBubbleContainer";
import type { CapabilityBubbleData } from "./CapabilityBubble";
import ChatPanel from "./ChatPanel";
import type { RpInputMode } from "../Service/tts";
import ControlBar from "./ControlBar";
import HeaderBadges from "./HeaderBadges";
import NativePresentationLayoutEditor from "./NativePresentationLayoutEditor";
import SpeechBubble from "./SpeechBubble";
import type { CompanionSpeechStopAction } from "./SpeechBubble";
import UserSpeechBubble from "./UserSpeechBubble";
import type { TtsServiceStatus } from "../Service/tts";
import type { MouthSignal } from "../Service/mouthSignal";
import { useRegisterHitRegion } from "../Renderer/HitRegionRegistry";
import type {
  CompanionPresentationLayout,
  PresentationLayoutPatch,
} from "../Service/commandBus";

export interface CompanionStageModel {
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
  nativeRendererActive: boolean;
  presentationLayout: CompanionPresentationLayout | null;
  presentationLayoutSaving: boolean;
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
  onMascotHoverChange: (hovered: boolean) => void;
  onMascotPartClick: (partName: string) => void;
  onHideBubble: () => void;
  onOpenHistory: () => void;
  onPromptChange: (value: string) => void;
  onSendPrompt: (inputMode?: RpInputMode) => void;
  onStartWindowDrag: (event: React.MouseEvent<HTMLElement>) => void;
  onToggleCamera: () => void;
  onToggleKeyboard: () => void;
  onToggleMic: () => void;
  onToggleSettings: () => void;
  onToggleVoice: () => void;
  onControlBarHoverChange: (hovered: boolean) => void;
  onQuit: () => void;
  onSelectTtsProvider: (provider: string) => void;
  onCommitPresentationLayout: (patch: PresentationLayoutPatch) => Promise<void>;
}

interface CompanionStageProps {
  actions: CompanionStageActions;
  model: CompanionStageModel;
  refs: CompanionStageRefs;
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

const MIN_LAYOUT_SCALE = 0.55;
const MAX_LAYOUT_SCALE = 1.8;

const clampLayoutScale = (scale: number) =>
  Math.min(MAX_LAYOUT_SCALE, Math.max(MIN_LAYOUT_SCALE, scale));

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

const isRectOffscreen = (rect: LayoutRect, viewportWidth: number, viewportHeight: number) => {
  const visibleMargin = 24;
  const left = rect.left;
  const right = rect.left + rect.width;
  const top = rect.top;
  const bottom = rect.top + rect.height;
  return (
    right < visibleMargin ||
    left > viewportWidth - visibleMargin ||
    bottom < visibleMargin ||
    top > viewportHeight - visibleMargin
  );
};

const sanitizeLayoutOffsets = (offsets: LayoutOffsets): LayoutOffsets => {
  const viewportWidth = Math.max(window.innerWidth || 0, 1);
  const viewportHeight = Math.max(window.innerHeight || 0, 1);
  const sanitized: LayoutOffsets = {};

  for (const [id, offset] of Object.entries(offsets)) {
    if (!isOffsetFinite(offset)) continue;

    const getDefaultRect = DEFAULT_LAYOUT_RECTS[id];
    if (!getDefaultRect) {
      sanitized[id] = offset;
      continue;
    }

    const defaultRect = getDefaultRect(viewportWidth, viewportHeight);
    const scale = normalizeLayoutScale(offset.scale);
    const rect = {
      ...defaultRect,
      width: defaultRect.width * scale,
      height: defaultRect.height * scale,
      left: defaultRect.left + offset.x,
      top: defaultRect.top + offset.y,
    };

    if (!isRectOffscreen(rect, viewportWidth, viewportHeight)) {
      sanitized[id] = normalizeLayoutOffset(offset);
    }
  }

  return sanitized;
};

const saveLayoutOffsets = (offsets: LayoutOffsets) => {
  if (Object.keys(offsets).length === 0) {
    localStorage.removeItem("elaina_layout_offsets");
  } else {
    localStorage.setItem("elaina_layout_offsets", JSON.stringify(offsets));
  }
};

interface DraggableWrapperProps {
  id: string;
  baseRect: LayoutRect;
  isEditable: boolean;
  offset: LayoutOffset;
  onOffsetChange: (id: string, offset: LayoutOffset) => void;
  onScaleChange?: (id: string, scale: number) => void;
  isScalable?: boolean;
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
  onScaleChange,
  isScalable = false,
  children,
  className = "",
  label,
  activeInteraction = false,
  interactionQuery,
}: DraggableWrapperProps) {
  const wrapperRef = useRef<HTMLDivElement | null>(null);
  const dragRef = useRef<{
    startX: number;
    startY: number;
    startOffsetX: number;
    startOffsetY: number;
  } | null>(null);

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!isEditable) return;
    if (e.button !== 0) return;
    
    e.stopPropagation();
    e.currentTarget.setPointerCapture(e.pointerId);
    
    dragRef.current = {
      startX: e.clientX,
      startY: e.clientY,
      startOffsetX: offset.x,
      startOffsetY: offset.y,
    };
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (!drag) return;
    
    e.stopPropagation();
    const dx = e.clientX - drag.startX;
    const dy = e.clientY - drag.startY;
    
    onOffsetChange(id, {
      x: drag.startOffsetX + dx,
      y: drag.startOffsetY + dy,
    });
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (!drag) return;
    
    e.stopPropagation();
    e.currentTarget.releasePointerCapture(e.pointerId);
    dragRef.current = null;
  };

  const currentScale = normalizeLayoutScale(offset.scale);
  const updateScale = (nextScale: number) => {
    if (!isEditable || !isScalable || !onScaleChange) return;
    onScaleChange(id, clampLayoutScale(nextScale));
  };

  const handleWheel = (e: React.WheelEvent<HTMLDivElement>) => {
    if (!isEditable || !isScalable) return;
    e.preventDefault();
    e.stopPropagation();
    updateScale(currentScale + (e.deltaY < 0 ? 0.05 : -0.05));
  };

  const handleScalePointerDown = (e: React.PointerEvent<HTMLButtonElement>) => {
    e.preventDefault();
    e.stopPropagation();
  };

  const getHitRegions = useCallback(() => {
    if (!wrapperRef.current) return [];
    
    if (isEditable) {
      const rect = wrapperRef.current.getBoundingClientRect();
      return [{
        id: `draggable_${id}`,
        bounds: { x: rect.left, y: rect.top, width: rect.width, height: rect.height },
        behavior: "interactive" as const
      }];
    }
    
    if (activeInteraction) {
      if (interactionQuery) {
        const els = wrapperRef.current.querySelectorAll(interactionQuery);
        const regions: any[] = [];
        els.forEach((el, index) => {
          const rect = el.getBoundingClientRect();
          if (rect.width > 0 && rect.height > 0) {
            regions.push({
              id: `draggable_${id}_child_${index}`,
              bounds: { x: rect.left, y: rect.top, width: rect.width, height: rect.height },
              behavior: "interactive" as const
            });
          }
        });
        return regions;
      } else {
        const rect = wrapperRef.current.getBoundingClientRect();
        return [{
          id: `draggable_${id}`,
          bounds: { x: rect.left, y: rect.top, width: rect.width, height: rect.height },
          behavior: "interactive" as const
        }];
      }
    }
    
    return [];
  }, [id, isEditable, activeInteraction, interactionQuery]);

  useRegisterHitRegion(`draggable_wrapper_${id}`, isEditable || activeInteraction, getHitRegions);

  return (
    <div
      ref={wrapperRef}
      style={{
        left: `${baseRect.left + offset.x}px`,
        top: `${baseRect.top + offset.y}px`,
        width: `${baseRect.width * currentScale}px`,
        height: `${baseRect.height * currentScale}px`,
      }}
      className={`absolute ${isEditable ? "transition-none" : "transition-all duration-500"} ${className}`}
    >
      {isEditable && (
        <div 
          onWheel={handleWheel}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          className="absolute inset-0 bg-purple-950/30 backdrop-blur-[1px] border-2 border-dashed border-purple-400/80 rounded-3xl flex flex-col items-center justify-center cursor-move z-[999] pointer-events-auto shadow-[0_0_15px_rgba(168,85,247,0.3)] animate-pulse"
        >
          <span className="text-[10px] font-bold text-white bg-purple-700/90 px-2 py-0.5 rounded-lg shadow-md font-serif tracking-wider select-none">
            {label}
          </span>
          <span className="text-[8px] text-purple-200 mt-1 select-none font-sans font-semibold">
            {isScalable ? "拖动移动，滚轮缩放" : "拖动以移动位置"}
          </span>
          {isScalable && (
            <div className="absolute bottom-2 left-2 flex items-center gap-1 rounded-lg bg-slate-950/75 p-1 text-cyan-50 shadow-lg">
              <button
                type="button"
                onPointerDown={handleScalePointerDown}
                onClick={(e) => {
                  e.preventDefault();
                  e.stopPropagation();
                  updateScale(currentScale - 0.05);
                }}
                className="h-6 w-6 rounded-md bg-white/15 text-sm font-bold hover:bg-white/25"
                aria-label="缩小人物"
              >
                -
              </button>
              <span className="min-w-[42px] text-center text-[10px] font-semibold">
                {Math.round(currentScale * 100)}%
              </span>
              <button
                type="button"
                onPointerDown={handleScalePointerDown}
                onClick={(e) => {
                  e.preventDefault();
                  e.stopPropagation();
                  updateScale(currentScale + 0.05);
                }}
                className="h-6 w-6 rounded-md bg-white/15 text-sm font-bold hover:bg-white/25"
                aria-label="放大人物"
              >
                +
              </button>
            </div>
          )}
        </div>
      )}
      {children}
    </div>
  );
}

export default function CompanionStage(props: CompanionStageProps) {
  const {
    actions,
    model,
    refs,
  } = props;
  const {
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
    nativeRendererActive,
    presentationLayout,
    presentationLayoutSaving,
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
    onMascotHoverChange,
    onMascotPartClick,
    onOpenHistory,
    onPromptChange,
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
    onCommitPresentationLayout,
  } = actions;

  const [layoutOffsets, setLayoutOffsets] = useState<LayoutOffsets>(() => {
    try {
      const saved = localStorage.getItem("elaina_layout_offsets");
      const parsed = saved ? JSON.parse(saved) : {};
      const sanitized = sanitizeLayoutOffsets(parsed);
      if (saved && JSON.stringify(parsed) !== JSON.stringify(sanitized)) {
        saveLayoutOffsets(sanitized);
      }
      return sanitized;
    } catch (e) {
      localStorage.removeItem("elaina_layout_offsets");
      return {};
    }
  });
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

  const handleOffsetChange = (id: string, offset: LayoutOffset) => {
    setLayoutOffsets((prev) => {
      const previousOffset = prev[id] ?? { x: 0, y: 0 };
      const updated = { ...prev, [id]: normalizeLayoutOffset({ ...previousOffset, ...offset }) };
      saveLayoutOffsets(updated);
      return updated;
    });
  };

  const handleScaleChange = (id: string, scale: number) => {
    setLayoutOffsets((prev) => {
      const previousOffset = prev[id] ?? { x: 0, y: 0 };
      const updated = { ...prev, [id]: normalizeLayoutOffset({ ...previousOffset, scale }) };
      saveLayoutOffsets(updated);
      return updated;
    });
  };

  const handleResetLayout = () => {
    setLayoutOffsets({});
    saveLayoutOffsets({});
    if (nativeRendererActive && presentationLayout) {
      void onCommitPresentationLayout({
        character: { offset_x: 0, offset_y: 0, scale_permille: 1000 },
        bubble: { offset_x: 0, offset_y: 0, max_width: 360 },
      });
    }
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
    <>
      {isLayoutEditable && !mascotOnlyCapture && (
        <div className="fixed top-4 right-4 z-[10000] flex gap-2 pointer-events-auto">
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
        </div>
      )}

      {isLayoutEditable
        && nativeRendererActive
        && presentationLayout
        && !mascotOnlyCapture ? (
          <NativePresentationLayoutEditor
            layout={presentationLayout}
            saving={presentationLayoutSaving}
            onCommitPatch={onCommitPresentationLayout}
          />
        ) : null}

      {!mascotOnlyCapture && (
      <DraggableWrapper
        id="badges"
        baseRect={baseRects.badges}
        isEditable={isLayoutEditable}
        offset={layoutOffsets.badges || { x: 0, y: 0 }}
        onOffsetChange={handleOffsetChange}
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

      {!mascotOnlyCapture && !nativeRendererActive && (
        <DraggableWrapper
          id="bubble"
          baseRect={baseRects.bubble}
          isEditable={isLayoutEditable}
          offset={layoutOffsets.bubble || { x: 0, y: 0 }}
          onOffsetChange={handleOffsetChange}
          className="z-50"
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
        offset={layoutOffsets.userBubble || { x: 0, y: 0 }}
        onOffsetChange={handleOffsetChange}
        className="z-50"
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

      {!nativeRendererActive && (
        <DraggableWrapper
          id="mascot"
          baseRect={baseRects.mascot}
          isEditable={isLayoutEditable && !mascotOnlyCapture}
          offset={layoutOffsets.mascot || { x: 0, y: 0 }}
          onOffsetChange={handleOffsetChange}
          onScaleChange={handleScaleChange}
          isScalable
          className="z-10"
          label="看板娘"
        >
          <div className="relative w-full h-full">
            <MascotCanvas
              key={`${currentSkinPath}:${skinRenderRevision}`}
              mouthSignal={mouthSignal}
              mood={mascotMood}
              motionGroup={motionGroup}
              renderScale={mascotRenderScale}
              onHoverChange={onMascotHoverChange}
              onPartClick={onMascotPartClick}
            />
          </div>
        </DraggableWrapper>
      )}

      {!mascotOnlyCapture && (
        <CapabilityBubbleContainer
          activeCapabilities={activeCapabilityBubbles}
          mascotRect={baseRects.mascot}
          mascotOffset={layoutOffsets.mascot || { x: 0, y: 0 }}
          viewportSize={viewportSize}
        />
      )}

      {!mascotOnlyCapture && (
      <DraggableWrapper
        id="chatPanel"
        baseRect={baseRects.chatPanel}
        isEditable={isLayoutEditable}
        offset={layoutOffsets.chatPanel || { x: 0, y: 0 }}
        onOffsetChange={handleOffsetChange}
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
        offset={layoutOffsets.controlBar || { x: 0, y: 0 }}
        onOffsetChange={handleOffsetChange}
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
          onMouseDown={onStartWindowDrag}
          onHoverChange={onControlBarHoverChange}
        />
      </DraggableWrapper>
      )}
    </>
  );
}
