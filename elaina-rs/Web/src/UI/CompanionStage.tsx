import React, { useEffect, useLayoutEffect, useMemo, useRef, useState, useCallback } from "react";
import { desktopGeometryChanging, expandToDesktop, rebaseDesktopScene, layoutVisibleAreas } from "../Service/desktopLayout";
import MascotCanvas from "../components/MascotCanvas";
import type { StageCameraCue } from "../components/MascotCanvas/MascotDrawing";
import type { AmbientPosture } from "../components/MascotCanvas/MotionController";
import MicroThoughtBubble from "./MicroThoughtBubble";
import CameraPreview from "./CameraPreview";
import WindowControls from "./WindowControls";
import CapabilityBubbleContainer from "./CapabilityBubbleContainer";
import type { CapabilityBubbleData } from "./CapabilityBubble";
import ChatPanel from "./ChatPanel";
import ControlBar from "./ControlBar";
import HeaderBadges from "./HeaderBadges";
import StarBroochArc, { type BroochAnchorSide, type BroochMenuAlign } from "./StarBroochArc";

const LumosHandbook = React.lazy(() => import("./LumosHandbook"));
import { useDirectGpuDrag } from "./useDirectGpuDrag";
import { listenForMainHandbookRequests, onHandbookRequest } from "../Service/lumosHandbook";
import type { BootstrapStep } from "../Service/useRuntimeBootstrap";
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
  ambientPosture?: AmbientPosture;
  cameraCue?: StageCameraCue;
  microThought?: string | null;
  closeEyes?: boolean;
  theaterOpen?: boolean;
  mascotRenderScale: number;
  mascotOnlyCapture: boolean;
  companionCaptureSuppressed: boolean;
  mediaBusy: boolean;
  micActive: boolean;
  motionGroup: string;
  mouthSignal: MouthSignal;
  showSettings: boolean;
  statusText: string;
  preparationSteps?: BootstrapStep[];
  systemNotice: string;
  userBubbleText: string;
  userBubbleVisible: boolean;
  voiceEnabled: boolean;
  ttsServices: TtsServiceStatus[];
  activeTtsProvider?: string;
  activeCapabilityBubbles: Map<string, CapabilityBubbleData>;
  unreadJourneyCount?: number;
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
  onAskAboutJournal?: (prompt: string) => void;
  onMascotHoverChange: (hovered: boolean) => void;
  onMascotPartClick: (partName: string) => void;
  onHideBubble: () => void;
  onBubbleHoverChange?: (hovered: boolean) => void;
  onPromptChange: (value: string) => void;
  onRecallInput: (direction: -1 | 1) => void;
  onSendPrompt: () => void;
  onStartWindowDrag: (event: React.MouseEvent<HTMLElement>) => void;
  onToggleCamera: () => void;
  onToggleCloseEyes?: () => void;
  onToggleTheater?: () => void;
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

const DEFAULT_LAYOUT_RECTS: Record<string, (viewportWidth: number, viewportHeight: number, badgesAnchorHeight: number) => LayoutRect> = {
  // Disjoint bands: controlBar sits along the bottom right; chatPanel, userBubble, and
  // speechBubble stack cleanly above controlBar and to the left of mascot with zero overlap.
  badges: (vw, vh, anchorHeight) => ({ left: vw - 20 - 400, top: vh - anchorHeight + 15, width: 400, height: 48 }),
  bubble: (vw, vh) => ({ left: Math.max(16, vw - 374 - 432), top: Math.max(56, vh - 588), width: 432, height: 304 }),
  userBubble: (vw, vh) => ({ left: Math.max(16, vw - 374 - 432), top: Math.max(368, vh - 274), width: 432, height: 80 }),
  mascot: (vw, vh) => ({ left: vw - 20 - 330, top: vh - 68 - 500, width: 330, height: 500 }),
  chatPanel: (vw, vh) => ({ left: Math.max(16, vw - 374 - 432), top: vh - 72 - 110, width: 432, height: 110 }),
  controlBar: (vw, vh) => ({ left: vw - 20 - 396, top: vh - 12 - 48, width: 396, height: 48 }),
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
  const currentHeight = Math.max(window.innerHeight || 0, 1);
  let badgesAnchorHeight = currentHeight;
  try {
    const savedViewport = JSON.parse(localStorage.getItem("elaina_layout_viewport") ?? "null");
    const anchorHeight = [savedViewport?.badgesAnchorHeight, savedViewport?.height]
      .find(height => Number.isFinite(height) && height > 0);
    badgesAnchorHeight = anchorHeight ?? currentHeight;
  } catch { /* Invalid viewport metadata must not discard independently saved offsets. */ }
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
    return { offsets, zoom: hasSceneZoom ? clampLayoutScale(savedZoom) : legacyScale, position, badgesAnchorHeight };
  } catch {
    return { offsets: {} as LayoutOffsets, zoom: 1, position: { x: 0, y: 0 }, badgesAnchorHeight };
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
  const {
    handlePointerDown,
    handlePointerMove,
    handlePointerUp,
    handlePointerCancel,
    handleLostPointerCapture,
  } = useDirectGpuDrag({
    elementRef: wrapperRef,
    enabled: isEditable,
    offsetX: offset.x,
    offsetY: offset.y,
    coordinateScale,
    onCommit: (nextX, nextY) => {
      onOffsetChange(id, { ...offset, x: nextX, y: nextY });
    },
  });

  const currentScale = normalizeLayoutScale(offset.scale);
  const [targetRect, setTargetRect] = useState<LayoutRect | null>(null);

  useLayoutEffect(() => {
    if (!isEditable || !interactionQuery) {
      setTargetRect(null);
      return;
    }
    const wrapper = wrapperRef.current;
    const target = wrapper?.querySelector<HTMLElement>(interactionQuery);
    if (!wrapper || !target) {
      setTargetRect(null);
      return;
    }
    const updateTargetRect = () => {
      const wRect = wrapper.getBoundingClientRect();
      const tRect = target.getBoundingClientRect();
      const scaleX = wrapper.offsetWidth > 0 && wRect.width > 0 ? wRect.width / wrapper.offsetWidth : coordinateScale || 1;
      const scaleY = wrapper.offsetHeight > 0 && wRect.height > 0 ? wRect.height / wrapper.offsetHeight : coordinateScale || 1;
      setTargetRect({
        left: (tRect.left - wRect.left) / scaleX,
        top: (tRect.top - wRect.top) / scaleY,
        width: tRect.width / scaleX,
        height: tRect.height / scaleY,
      });
    };
    updateTargetRect();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(updateTargetRect);
    observer.observe(wrapper);
    observer.observe(target);
    return () => observer.disconnect();
  }, [isEditable, interactionQuery, coordinateScale]);

  const overlayShape =
    id === "badges" || id === "controlBar"
      ? "rounded-full"
      : id === "userBubble"
        ? "rounded-[16px]"
        : "rounded-[18px]";
  const isCenteredLabel = id === "controlBar";

  return (
    <InteractiveSurface
      regionId={`draggable_wrapper_${id}`}
      elementRef={wrapperRef}
      active={isEditable || activeInteraction}
      regionSelector={isEditable ? (interactionQuery ? ":scope > .border-dashed" : undefined) : interactionQuery}
      style={{
        left: `${Math.round(baseRect.left + offset.x)}px`,
        top: `${Math.round(baseRect.top + offset.y)}px`,
        width: `${Math.round(baseRect.width * currentScale)}px`,
        ...(id === "mascot" ? { height: `${Math.round(baseRect.height * currentScale)}px` } : {}),
      }}
      className={`absolute ${className}`}
    >
      {isEditable && (
        <div
          data-no-drag
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerCancel={handlePointerCancel}
          onLostPointerCapture={handleLostPointerCapture}
          style={targetRect ? {
            left: `${targetRect.left}px`,
            top: `${targetRect.top}px`,
            width: `${targetRect.width}px`,
            height: `${targetRect.height}px`,
          } : undefined}
          className={`absolute ${targetRect ? "" : "inset-0 "}border-[1.5px] border-dashed border-[#DFC086]/82 bg-[#DFC086]/[0.05] ${overlayShape} cursor-move z-[999] pointer-events-auto shadow-[0_0_16px_rgba(196,162,101,0.22)] transition-colors hover:bg-[#DFC086]/[0.10]`}
        >
          <span
            style={{ fontFamily: "var(--font-display)" }}
            className={`pointer-events-none absolute -top-3 ${isCenteredLabel ? "left-1/2 -translate-x-1/2" : "left-3"} whitespace-nowrap rounded-full border border-[#DFC086]/65 bg-[#1D1826]/96 px-2.5 py-0.5 text-[10px] font-medium tracking-[0.08em] text-[#F2D9A2] shadow-[0_4px_12px_rgba(8,6,14,0.52)] select-none`}
          >
            ✦ {label} · 拖动
          </span>
        </div>
      )}
      {children}
    </InteractiveSurface>
  );
}

export default function CompanionStage(props: CompanionStageProps) {
  const [handbookOpen, setHandbookOpen] = useState(false);
  const [handbookRequest, setHandbookRequest] = useState<{ page?: string; journeyId?: string; seq: number } | undefined>();
  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    const navigate = (request: { page?: string; journeyId?: string }) => {
      if (disposed) return;
      setHandbookRequest(previous => ({ ...request, seq: (previous?.seq ?? 0) + 1 }));
      setHandbookOpen(true);
    };
    const unsubscribe = onHandbookRequest(navigate);
    void listenForMainHandbookRequests(navigate).then(cleanup => {
      if (disposed) cleanup(); else unlisten = cleanup;
    }).catch(error => console.warn("Handbook navigation listener unavailable:", error));
    return () => { disposed = true; unsubscribe(); unlisten?.(); };
  }, []);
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
    preparationSteps,
    systemNotice,
    userBubbleText,
    userBubbleVisible,
    voiceEnabled,
    ttsServices,
    activeTtsProvider,
    activeCapabilityBubbles,
    ambientPosture = "idle_calm",
    microThought = null,
    closeEyes = false,
    theaterOpen = false,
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
    onPromptChange,
    onRecallInput,
    onSendPrompt,
    onToggleCamera,
    onToggleCloseEyes,
    onToggleTheater,
    onToggleKeyboard,
    onToggleMic,
    onToggleSettings,
    onToggleVoice,
    onControlBarHoverChange,
    onQuit,
    onSelectTtsProvider,
  } = actions;

  const [isLayoutEditable, setIsLayoutEditable] = useState(false);
  const [broochOpen, setBroochOpen] = useState(false);
  const [pinnedBrooch, setPinnedBrooch] = useState<{
    leftPx: number;
    topPx: number;
    side: BroochAnchorSide;
    menuAlign: BroochMenuAlign;
  } | null>(null);
  const broochRef = useRef<HTMLDivElement | null>(null);
  const initialMascotSkinRef = useRef<string | null>(null);
  if (currentSkinPath && initialMascotSkinRef.current === null) {
    initialMascotSkinRef.current = currentSkinPath;
  }
  const effectiveMascotSkin = currentSkinPath || initialMascotSkinRef.current || "__initial__";
  const mascotMountKey =
    effectiveMascotSkin === (initialMascotSkinRef.current ?? "__initial__")
      ? `initial:${skinRenderRevision}`
      : `${effectiveMascotSkin}:${skinRenderRevision}`;

  useEffect(() => {
    if (!isControlsVisible || isLayoutEditable) {
      setBroochOpen(false);
      setPinnedBrooch(null);
    }
  }, [isControlsVisible, isLayoutEditable]);

  useEffect(() => {
    if (!broochOpen) {
      setPinnedBrooch(null);
    }
  }, [broochOpen]);

  useEffect(() => {
    if (!broochOpen) return;
    const handleOutside = (event: MouseEvent) => {
      const target = event.target as Node | null;
      if (!target) return;
      if (broochRef.current?.contains(target)) return;
      if (headerBadgesRef?.current?.contains(target)) return;
      if (controlBarRef?.current?.contains(target)) return;
      setBroochOpen(false);
    };
    const handleKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        setBroochOpen(false);
      }
    };
    document.addEventListener("mousedown", handleOutside);
    window.addEventListener("keydown", handleKey);
    return () => {
      document.removeEventListener("mousedown", handleOutside);
      window.removeEventListener("keydown", handleKey);
    };
  }, [broochOpen, headerBadgesRef, controlBarRef]);
  const [layoutPreparing, setLayoutPreparing] = useState(false);
  const layoutTransition = useRef(false);
  const [layoutNotice, setLayoutNotice] = useState("");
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
    if (!isLayoutEditable || mascotOnlyCapture || companionCaptureSuppressed) {
      zoomPointerHeld.current = false;
      clearZoomTimer();
      setZoomControlsVisible(false);
    }
  }, [isLayoutEditable, mascotOnlyCapture, companionCaptureSuppressed, clearZoomTimer]);

  const [viewportSize, setViewportSize] = useState(() => ({
    width: Math.max(window.innerWidth || 0, 1),
    height: Math.max(window.innerHeight || 0, 1),
  }));

  const resolvePinnedBrooch = useCallback(
    (clientX: number, clientY: number) => {
      const originX = viewportSize.width * (1 - sceneScale) + scenePosition.x;
      const originY = viewportSize.height * (1 - sceneScale) + scenePosition.y;

      const folioW = 242 * sceneScale;
      const folioH = 408 * sceneScale;
      const leftSpace = clientX;
      const rightSpace = viewportSize.width - clientX;
      const side: BroochAnchorSide =
        leftSpace >= folioW + 28
          ? "left"
          : rightSpace >= folioW + 28
            ? "right"
            : rightSpace > leftSpace
              ? "right"
              : "left";

      const spaceBelow = viewportSize.height - clientY;
      const spaceAbove = clientY;
      let menuAlign: BroochMenuAlign = "top";
      if (spaceBelow < folioH - 16) {
        menuAlign = spaceAbove >= folioH - 24 ? "bottom" : "center";
      }

      const minScreenX = side === "left" ? folioW + 14 : 16;
      const maxScreenX = side === "right" ? viewportSize.width - folioW - 58 : viewportSize.width - 58;
      const clampedScreenX = Math.min(Math.max(clientX - 22, minScreenX), Math.max(minScreenX, maxScreenX));
      const clampedScreenY = Math.min(Math.max(clientY - 22, 56), Math.max(56, viewportSize.height - 64));

      return {
        leftPx: (clampedScreenX - originX) / sceneScale,
        topPx: (clampedScreenY - originY) / sceneScale,
        side,
        menuAlign,
      };
    },
    [scenePosition.x, scenePosition.y, sceneScale, viewportSize.height, viewportSize.width],
  );

  useEffect(() => {
    const handleResize = () => {
      if (desktopGeometryChanging()) return;
      setViewportSize({
        width: Math.max(window.innerWidth || 0, 1),
        height: Math.max(window.innerHeight || 0, 1),
      });
    };

    window.addEventListener("resize", handleResize);
    window.addEventListener("elaina-desktop-geometry-settled", handleResize);
    return () => {
      window.removeEventListener("resize", handleResize);
      window.removeEventListener("elaina-desktop-geometry-settled", handleResize);
    };
  }, []);

  const baseRects = useMemo(() => {
    const rects: Record<string, LayoutRect> = {};
    Object.entries(DEFAULT_LAYOUT_RECTS).forEach(([id, getRect]) => {
      rects[id] = getRect(viewportSize.width, viewportSize.height, sceneLayout.badgesAnchorHeight);
    });
    return rects;
  }, [viewportSize.height, viewportSize.width, sceneLayout.badgesAnchorHeight]);

  useEffect(() => {
    try {
      localStorage.setItem("elaina_layout_viewport", JSON.stringify({
        ...viewportSize, badgesAnchorHeight: sceneLayout.badgesAnchorHeight,
      }));
    } catch { /* Optional preference. */ }
  }, [viewportSize, sceneLayout.badgesAnchorHeight]);

  const visibleOffsets = layoutOffsets;
  const clampPosition = (position: number, available: number, extent: number) => {
    const end = Math.max(8, available - extent - 8);
    return Math.min(Math.max(position, 8), end);
  };
  const clampOffset = (id: string, offset: LayoutOffset, layout: typeof sceneLayout): LayoutOffset => {
    const rect = baseRects[id];
    const zoom = layout.zoom;
    const originX = viewportSize.width * (1 - zoom) + layout.position.x;
    const originY = viewportSize.height * (1 - zoom) + layout.position.y;
    const ownScale = normalizeLayoutScale(offset.scale);
    const x = originX + (rect.left + offset.x) * zoom;
    const y = originY + (rect.top + offset.y) * zoom;
    const width = rect.width * ownScale * zoom, height = rect.height * ownScale * zoom;
    const areas = layoutVisibleAreas(viewportSize.width, viewportSize.height);
    // Subtract the monitor rectangles from the widget: no uncovered piece means
    // a valid placement, including a widget spanning adjacent displays.
    let uncovered = [{ x, y, width, height }];
    for (const area of areas) uncovered = uncovered.flatMap(piece => {
      const left = Math.max(piece.x, area.x), top = Math.max(piece.y, area.y);
      const right = Math.min(piece.x + piece.width, area.x + area.width), bottom = Math.min(piece.y + piece.height, area.y + area.height);
      if (right <= left || bottom <= top) return [piece];
      return [
        { x: piece.x, y: piece.y, width: piece.width, height: top - piece.y },
        { x: piece.x, y: bottom, width: piece.width, height: piece.y + piece.height - bottom },
        { x: piece.x, y: top, width: left - piece.x, height: bottom - top },
        { x: right, y: top, width: piece.x + piece.width - right, height: bottom - top },
      ].filter(p => p.width > .5 && p.height > .5);
    });
    if (!uncovered.length) return offset;
    const candidates = areas.map(area => ({
      x: area.x + clampPosition(x - area.x, area.width, width),
      y: area.y + clampPosition(y - area.y, area.height, height),
      fits: width <= area.width && height <= area.height,
    }));
    const fitting = candidates.filter(candidate => candidate.fits);
    const target = (fitting.length ? fitting : candidates).sort((a, b) =>
      Math.hypot(a.x - x, a.y - y) - Math.hypot(b.x - x, b.y - y))[0];
    return normalizeLayoutOffset({ ...offset,
      x: (target.x - originX) / zoom - rect.left,
      y: (target.y - originY) / zoom - rect.top,
    });
  };

  // Recover persisted layouts only on a settled surface, never during free
  // layout dragging or the intermediate native unmaximize/resize steps.
  useEffect(() => {
    if (isLayoutEditable || layoutPreparing || desktopGeometryChanging()) return;
    const timer = window.setTimeout(() => {
      if (desktopGeometryChanging()) return;
      setSceneLayout(prev => {
        const areas = layoutVisibleAreas(viewportSize.width, viewportSize.height);
        const anyVisible = Object.entries(baseRects).some(([id, rect]) => {
          const offset = prev.offsets[id] ?? { x: 0, y: 0 };
          const x = viewportSize.width * (1 - prev.zoom) + prev.position.x + (rect.left + offset.x) * prev.zoom;
          const y = viewportSize.height * (1 - prev.zoom) + prev.position.y + (rect.top + offset.y) * prev.zoom;
          return areas.some(area => x < area.x + area.width && x + rect.width * prev.zoom > area.x
            && y < area.y + area.height && y + rect.height * prev.zoom > area.y);
        });
        // Recover a wholly lost scene as a group, preserving separation instead
        // of stacking every widget at the nearest screen corner.
        const layout = !anyVisible && (prev.position.x || prev.position.y)
          ? { ...prev, position: { x: 0, y: 0 } } : prev;
        const offsets = { ...layout.offsets };
        for (const id of Object.keys(baseRects)) {
          const before = offsets[id] ?? { x: 0, y: 0 };
          const after = clampOffset(id, before, layout);
          if (Math.abs(before.x - after.x) > .01 || Math.abs(before.y - after.y) > .01) offsets[id] = after;
        }
        return layout === prev && JSON.stringify(offsets) === JSON.stringify(prev.offsets) ? prev : { ...layout, offsets };
      });
    }, 220);
    return () => window.clearTimeout(timer);
  }, [viewportSize.width, viewportSize.height, sceneLayout.badgesAnchorHeight, isLayoutEditable, layoutPreparing]);

  const handleOffsetChange = (id: string, offset: LayoutOffset) => {
    setSceneLayout(prev => ({
      ...prev,
      offsets: { ...prev.offsets, [id]: normalizeLayoutOffset({ ...prev.offsets[id], ...offset }) },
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
  const enterLayout = async () => {
    if (layoutTransition.current || desktopGeometryChanging()) return;
    layoutTransition.current = true;
    setLayoutPreparing(true);
    let delayed = false;
    const deadline = window.setTimeout(() => {
      delayed = true;
      setLayoutPreparing(false);
      setLayoutNotice("桌面范围调整仍在等待系统响应，当前操作尚未完成。");
    }, 8000);
    setLayoutNotice("");
    try {
      const { before, after } = await expandToDesktop();
      setSceneLayout(prev => ({ ...prev, ...rebaseDesktopScene(before, after, prev.position, prev.zoom) }));
      setViewportSize({ width: after.width, height: after.height });
      if (!delayed) { setIsLayoutEditable(true); showZoomControls(); }
      else setLayoutNotice("桌面范围已调整完成，可以再次进入布局模式。");
    } catch (error) {
      setLayoutNotice(`无法扩展到整个桌面：${String(error)}`);
    } finally { window.clearTimeout(deadline); layoutTransition.current = false; setLayoutPreparing(false); }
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

  const withSceneScale = (layout: typeof sceneLayout, scale: number) => {
    const zoom = clampLayoutScale(scale);
    const rect = baseRects.mascot;
    const offset = layout.offsets.mascot ?? { x: 0, y: 0 };
    // Keep the character's feet fixed even after expanding to multiple monitors.
    const anchorX = rect.left + offset.x + rect.width / 2;
    const anchorY = rect.top + offset.y + rect.height;
    return { ...layout, zoom, position: {
      x: layout.position.x + (viewportSize.width - anchorX) * (zoom - layout.zoom),
      y: layout.position.y + (viewportSize.height - anchorY) * (zoom - layout.zoom),
    } };
  };
  const handleScaleChange = (scale: number) => {
    if (!isLayoutEditable) return;
    setSceneLayout(prev => withSceneScale(prev, scale));
    showZoomControls();
  };

  const handleResetLayout = () => {
    if (!isLayoutEditable) return;
    setSceneLayout({ offsets: {}, zoom: 1, position: { x: 0, y: 0 }, badgesAnchorHeight: viewportSize.height });
  };

  const controlArea = layoutVisibleAreas(viewportSize.width, viewportSize.height)
    .reduce((right, area) => area.x + area.width > right.x + right.width ? area : right);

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

  const draggableProps = (id: string, label: string) => ({
    id,
    label,
    baseRect: baseRects[id],
    offset: visibleOffsets[id] || { x: 0, y: 0 },
    isEditable: isLayoutEditable,
    onOffsetChange: handleOffsetChange,
    coordinateScale: sceneScale,
    className: "z-50",
  });

  const chromeExpanded = broochOpen || isLayoutEditable;

  const mascotSceneLeft = baseRects.mascot.left + (visibleOffsets.mascot?.x ?? 0);
  const mascotSceneTop = baseRects.mascot.top + (visibleOffsets.mascot?.y ?? 0);
  const mascotSceneWidth = baseRects.mascot.width * (visibleOffsets.mascot?.scale ?? 1);
  const mascotSceneHeight = baseRects.mascot.height * (visibleOffsets.mascot?.scale ?? 1);
  const broochOffset = visibleOffsets.brooch ?? { x: 0, y: 0 };

  const defaultBroochAnchor = useMemo(() => {
    const originX = viewportSize.width * (1 - sceneScale) + scenePosition.x;
    const originY = viewportSize.height * (1 - sceneScale) + scenePosition.y;
    const mascotScreenLeft = originX + mascotSceneLeft * sceneScale;
    const mascotScreenRight = originX + (mascotSceneLeft + mascotSceneWidth) * sceneScale;
    const folioNeeded = 250 * sceneScale;
    const hasCustomOffset = Math.abs(broochOffset.x) > 0.5 || Math.abs(broochOffset.y) > 0.5;

    const autoSide: BroochAnchorSide =
      mascotScreenLeft < folioNeeded && viewportSize.width - mascotScreenRight >= folioNeeded
        ? "right"
        : "left";
    // Hug Elaina's actual shoulder/sleeve silhouette (~75px inside the 330px mascot box)
    // when at default offset; apply user's saved custom brooch offset when adjusted.
    const baseLeftPx = autoSide === "left" ? mascotSceneLeft + 26 : mascotSceneLeft + mascotSceneWidth - 70;
    const baseTopPx = mascotSceneTop + mascotSceneHeight * 0.24;
    const leftPx = baseLeftPx + broochOffset.x;
    const topPx = baseTopPx + broochOffset.y;

    const anchorScreenX = originX + leftPx * sceneScale;
    const anchorScreenY = originY + topPx * sceneScale;
    const mascotCenterX = mascotSceneLeft + mascotSceneWidth * 0.5;
    let side: BroochAnchorSide = autoSide;
    if (hasCustomOffset) {
      const preferRight = leftPx + 22 > mascotCenterX;
      if (preferRight) {
        side = viewportSize.width - (anchorScreenX + 44 * sceneScale) >= folioNeeded ? "right" : "left";
      } else {
        side = anchorScreenX >= folioNeeded ? "left" : "right";
      }
    }

    const menuAlign: BroochMenuAlign =
      viewportSize.height - anchorScreenY < 400 * sceneScale ? "bottom" : "top";
    return { leftPx, topPx, side, menuAlign };
  }, [
    broochOffset.x,
    broochOffset.y,
    mascotSceneHeight,
    mascotSceneLeft,
    mascotSceneTop,
    mascotSceneWidth,
    scenePosition.x,
    scenePosition.y,
    sceneScale,
    viewportSize.height,
    viewportSize.width,
  ]);

  const activeBroochAnchor = pinnedBrooch ?? defaultBroochAnchor;

  return (companionCaptureSuppressed || theaterOpen) ? null : (
    <InteractiveSurface
      regionId="companion_window"
      elementRef={stageRef}
      active={false}
      onMouseLeave={() => onControlBarHoverChange(false)}
      className="absolute inset-0"
    >
      {layoutNotice && <div role="status" className="absolute top-16 left-4 right-4 z-[10000] rounded-xl bg-slate-950/95 p-3 text-sm text-amber-200 pointer-events-none">{layoutNotice}</div>}
      {!mascotOnlyCapture && isLayoutEditable && zoomControlsVisible && (
        <InteractiveSurface regionId="companion_zoom_controls" data-no-drag data-companion-zoom-hud
          onPointerDownCapture={() => { zoomPointerHeld.current = true; clearZoomTimer(); }}
          onKeyDownCapture={showZoomControls}
          className={`absolute ${viewportSize.width < 760 ? "top-20" : keyboardOpen || isLayoutEditable ? "bottom-36" : "bottom-4"} left-4 z-[10000] flex items-center gap-2.5 rounded-full border border-[#C4A265]/48 bg-[linear-gradient(155deg,rgba(27,22,36,0.96),rgba(20,16,28,0.95))] px-3.5 py-2 text-xs text-[#F2D9A2] shadow-[inset_0_1px_0_rgba(223,192,134,0.2),0_10px_28px_rgba(8,6,14,0.52)] pointer-events-auto`}>
          <label htmlFor="mascot-size" style={{ fontFamily: "var(--font-display)" }} className="tracking-[0.08em]">整体大小</label>
          <input id="mascot-size" type="range" min="25" max="300" step="1"
            className="w-28 accent-[#DFC086]" aria-label="整体大小"
            value={Math.round(sceneScale * 100)}
            onChange={event => handleScaleChange(Number(event.target.value) / 100)} />
          <output htmlFor="mascot-size" className="w-10 text-right tabular-nums text-[#F6F1E7]">
            {Math.round(sceneScale * 100)}%
          </output>
          <button type="button" className="rounded-full border border-[#C4A265]/32 px-2 py-0.5 text-[11px] text-[#DDD6DF] hover:border-[#DFC086]/60 hover:bg-[#C4A265]/18 hover:text-[#F6F1E7] cursor-pointer"
            onClick={() => handleScaleChange(1)} title="恢复整体默认大小">重置</button>
        </InteractiveSurface>
      )}
      {isLayoutEditable && !mascotOnlyCapture && (
        <InteractiveSurface regionId="companion_layout_controls" data-no-drag style={{ top: controlArea.y + 16, right: Math.max(16, viewportSize.width - controlArea.x - controlArea.width + 16) }} className="fixed top-4 right-4 z-[10000] flex flex-wrap items-center gap-2 pointer-events-auto rounded-full border border-[#C4A265]/48 bg-[linear-gradient(155deg,rgba(27,22,36,0.96),rgba(20,16,28,0.95))] px-2 py-1.5 shadow-[inset_0_1px_0_rgba(223,192,134,0.2),0_12px_30px_rgba(8,6,14,0.52)]">
          <button
            onClick={handleResetLayout}
            style={{ fontFamily: "var(--font-display)" }}
            className="px-3.5 py-1.5 bg-[#261F31]/90 hover:bg-[#C4A265]/18 border border-[#C4A265]/34 hover:border-[#DFC086]/60 text-[#E6DFEE] hover:text-[#F6F1E7] text-xs tracking-[0.06em] rounded-full transition-all cursor-pointer active:scale-95"
          >
            重置默认布局
          </button>
          <button
            onClick={() => setIsLayoutEditable(false)}
            style={{ fontFamily: "var(--font-display)" }}
            className="px-3.5 py-1.5 bg-[linear-gradient(145deg,#4D5193_0%,#353166_100%)] hover:brightness-115 border border-[#DFC086]/58 text-[#FAF5EB] text-xs tracking-[0.08em] rounded-full shadow-[inset_0_1px_0_rgba(223,192,134,0.28),0_4px_14px_rgba(53,49,102,0.45)] transition-all flex items-center gap-1.5 cursor-pointer active:scale-95"
          >
            <span className="text-[#DFC086]" aria-hidden="true">✦</span>
            保存并锁定布局
          </button>
          <WindowControls onQuit={onQuit} />
        </InteractiveSurface>
      )}

      <div data-companion-scene data-companion-zoom={sceneScale}
        className="absolute pointer-events-none"
        style={Math.abs(sceneScale - 1) < 0.001
          ? {
              left: `${Math.round(scenePosition.x)}px`,
              top: `${Math.round(scenePosition.y)}px`,
              width: viewportSize.width,
              height: viewportSize.height,
            }
          : {
              left: 0,
              top: 0,
              width: viewportSize.width,
              height: viewportSize.height,
              transform: `translate(${Math.round(scenePosition.x)}px, ${Math.round(scenePosition.y)}px) scale(${sceneScale})`,
              transformOrigin: "right bottom",
            }}>
      {!mascotOnlyCapture && (
      <DraggableWrapper
        {...draggableProps("badges", "顶部徽章")}
        activeInteraction={broochOpen}
        interactionQuery=".pointer-events-auto"
      >
        <HeaderBadges
          panelRef={headerBadgesRef}
          isVisible={chromeExpanded}
          intimacy={intimacy}
          statusText={statusText}
          preparationSteps={preparationSteps}
          micActive={micActive}
          buildMark={buildMark}
          isLayoutEditable={isLayoutEditable}
          onToggleLayoutEditable={() => { if (isLayoutEditable) setIsLayoutEditable(false); else void enterLayout(); }}
          onResetLayout={handleResetLayout}
          onOpenHandbook={() => setHandbookOpen(true)}
          onHoverChange={onControlBarHoverChange}
          unreadJourneyCount={model.unreadJourneyCount}
        />
      </DraggableWrapper>
      )}

      {!mascotOnlyCapture && (
        <DraggableWrapper
          {...draggableProps("bubble", "魔女气泡")}
          activeInteraction={bubbleVisible && !broochOpen}
        >
          <SpeechBubble
            bubbleVisible={bubbleVisible || isLayoutEditable}
            yielded={broochOpen && !isLayoutEditable}
            bubbleText={bubbleText || (isLayoutEditable ? "这是一条魔女气泡示例，用于调整布局位置。" : "")}
            subtitleText={bubbleSubtitleText}
            actionText={bubbleActionText}
            onHide={actions.onHideBubble}
            onHoverChange={actions.onBubbleHoverChange}
            onStopAudio={actions.onStopAudio}
            hasActiveAudio={model.hasActiveAudio}
          />
        </DraggableWrapper>
      )}

      {!mascotOnlyCapture && (
      <DraggableWrapper
        {...draggableProps("userBubble", "用户气泡")}
        activeInteraction={userBubbleVisible}
      >
        <UserSpeechBubble 
          bubbleVisible={userBubbleVisible || isLayoutEditable}
          bubbleText={userBubbleText || (isLayoutEditable ? "这是一条用户气泡示例，用于调整布局位置。" : "")}
        />
      </DraggableWrapper>
      )}

      {!mascotOnlyCapture && systemNotice ? (
        <div className="absolute right-[20px] top-[74px] max-w-[400px] px-3.5 py-2 text-xs font-medium text-[#F5F0E8] bg-[rgba(29,25,34,0.94)] border border-[#C4A265]/46 rounded-xl shadow-[0_10px_24px_rgba(8,6,12,0.42)] z-50 pointer-events-none font-sans">
          {systemNotice}
        </div>
      ) : null}

      <DraggableWrapper
          {...draggableProps("mascot", "看板娘")}
          isEditable={false}
          className="z-10"
          activeInteraction={false}
        >
          <div
            className="relative w-full h-full"
            data-no-drag
            onContextMenu={(e) => {
              if (!isLayoutEditable && !mascotOnlyCapture) {
                e.preventDefault();
                onControlBarHoverChange(true);
                setPinnedBrooch(resolvePinnedBrooch(e.clientX, e.clientY));
                setBroochOpen(true);
              }
            }}
            title={isLayoutEditable ? "拖动人物调整位置，滚轮整体缩放" : "拖动人物移动，右键任意位置立即展开星辰胸针手帖"}
          >
            {!mascotOnlyCapture && (
              <MicroThoughtBubble
                text={microThought}
                closeEyes={closeEyes}
                suppressed={bubbleVisible}
              />
            )}
            <MascotCanvas
              key={mascotMountKey}
              mouthSignal={mouthSignal}
              speechText={bubbleVisible && !model.hasActiveAudio && !model.voiceEnabled ? bubbleText : ""}
              mood={mascotMood}
              motionGroup={motionGroup}
              ambientPosture={ambientPosture}
              cameraCue={model.cameraCue}
              renderScale={mascotRenderScale}
              displayScale={sceneScale}
              interactionEnabled={!mascotOnlyCapture}
              onDragBy={mascotOnlyCapture ? undefined : isLayoutEditable
                ? (dx, dy) => setSceneLayout(prev => ({ ...prev, offsets: { ...prev.offsets, mascot: {
                    x: (prev.offsets.mascot?.x ?? 0) + dx / prev.zoom,
                    y: (prev.offsets.mascot?.y ?? 0) + dy / prev.zoom,
                  } } }))
                : isDesktop ? moveScene : undefined}
              onZoomBy={isLayoutEditable && !mascotOnlyCapture ? pixels => {
                const delta = Math.max(-120, Math.min(120, pixels));
                setSceneLayout(prev => withSceneScale(prev, prev.zoom * Math.exp(-delta * 0.002)));
                showZoomControls();
              } : undefined}
              onDialogueTrigger={isLayoutEditable ? undefined : onMascotDialogue}
              onHoverChange={onMascotHoverChange}
              onPartClick={isLayoutEditable ? undefined : onMascotPartClick}
            />
          </div>
      </DraggableWrapper>

      {!mascotOnlyCapture && (
        <StarBroochArc
          visible={isControlsVisible || isLayoutEditable}
          open={broochOpen && !isLayoutEditable}
          onOpenChange={setBroochOpen}
          containerRef={broochRef}
          anchorSide={activeBroochAnchor.side}
          anchorLeftPx={activeBroochAnchor.leftPx}
          anchorTopPx={activeBroochAnchor.topPx}
          menuVerticalAlign={activeBroochAnchor.menuAlign}
          isEditable={isLayoutEditable}
          broochOffsetX={broochOffset.x}
          broochOffsetY={broochOffset.y}
          coordinateScale={sceneScale}
          onBroochOffsetCommit={(nextX, nextY) => handleOffsetChange("brooch", { x: nextX, y: nextY })}
          micActive={micActive}
          keyboardOpen={keyboardOpen}
          voiceEnabled={voiceEnabled}
          closeEyes={closeEyes}
          theaterOpen={theaterOpen}
          mediaBusy={mediaBusy}
          onHoverChange={onControlBarHoverChange}
          onToggleMic={onToggleMic}
          onToggleKeyboard={onToggleKeyboard}
          onToggleVoice={onToggleVoice}
          onToggleCloseEyes={onToggleCloseEyes}
          onOpenHandbook={() => setHandbookOpen(true)}
          onToggleTheater={onToggleTheater}
          onDesktopVision={onDesktopVision}
          onToggleSettings={onToggleSettings}
          onQuit={onQuit}
        />
      )}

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
        {...draggableProps("chatPanel", "输入框")}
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
        />
      </DraggableWrapper>
      )}

      {!mascotOnlyCapture && (
      <DraggableWrapper
        {...draggableProps("controlBar", "控制栏")}
        activeInteraction={isControlsVisible}
        isEditable={false}
        interactionQuery="[data-control-bar-hit]"
      >
        <ControlBar
          panelRef={controlBarRef}
          isControlsVisible={false}
          minimalWindowShell
          keyboardOpen={keyboardOpen}
          voiceEnabled={voiceEnabled}
          micActive={micActive}
          cameraOpen={cameraOpen}
          closeEyes={closeEyes}
          theaterOpen={theaterOpen}
          showSettings={showSettings}
          ttsServices={ttsServices}
          activeTtsProvider={activeTtsProvider}
          onSelectTtsProvider={onSelectTtsProvider}
          onToggleKeyboard={onToggleKeyboard}
          onToggleVoice={onToggleVoice}
          onToggleMic={onToggleMic}
          onToggleCamera={onToggleCamera}
          onToggleCloseEyes={onToggleCloseEyes}
          onToggleTheater={onToggleTheater}
          onToggleSettings={onToggleSettings}
          onQuit={onQuit}
          onMouseDown={() => {}}
          onHoverChange={onControlBarHoverChange}
        />
      </DraggableWrapper>
      )}
      </div>
      {!mascotOnlyCapture && (
      <CameraPreview
        panelRef={cameraPreviewRef}
        cameraOpen={cameraOpen}
        anchorRef={controlBarRef}
        layoutKey={`${sceneScale}:${scenePosition.x}:${scenePosition.y}:${visibleOffsets.controlBar?.x}:${visibleOffsets.controlBar?.y}:${visibleOffsets.controlBar?.scale}:${viewportSize.width}:${viewportSize.height}`}
        onClose={onToggleCamera}
        mediaBusy={mediaBusy}
        cameraVideoRef={cameraVideoRef}
        onCapture={onCaptureCameraFrame}
      />
      )}

      {handbookOpen && !mascotOnlyCapture && !companionCaptureSuppressed && !showSettings && (
        <React.Suspense fallback={null}>
          <LumosHandbook
            open
            request={handbookRequest}
            intimacy={intimacy}
            closeEyes={closeEyes}
            onToggleCloseEyes={onToggleCloseEyes}
            onOpenSettings={onToggleSettings}
            onAskAbout={actions.onAskAboutJournal}
            onClose={() => setHandbookOpen(false)}
            anchor={{
              left: viewportSize.width * (1 - sceneScale) + scenePosition.x + (baseRects.mascot.left + (visibleOffsets.mascot?.x ?? 0)) * sceneScale,
              right: viewportSize.width * (1 - sceneScale) + scenePosition.x + (baseRects.mascot.left + (visibleOffsets.mascot?.x ?? 0) + baseRects.mascot.width * (visibleOffsets.mascot?.scale ?? 1)) * sceneScale,
              top: viewportSize.height * (1 - sceneScale) + scenePosition.y + (baseRects.mascot.top + (visibleOffsets.mascot?.y ?? 0)) * sceneScale,
            }}
          />
        </React.Suspense>
      )}
    </InteractiveSurface>
  );
}
