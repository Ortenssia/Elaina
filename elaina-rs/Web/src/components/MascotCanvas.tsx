import { useEffect, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { commandBus, type HitZoneDescriptor } from "../Service/commandBus";
import {
  MascotLayout,
  type StageCameraCue,
  drawAnimeMouth,
  drawCheekBlush,
  drawManpuEffect,
  drawProceduralEyeAccent,
  resolveMouthVariantKey,
} from "./MascotCanvas/MascotDrawing";
import { useMascotMotion, type AmbientPosture } from "./MascotCanvas/MotionController";
import { RenderedLayer, triggerPartAtClientPoint } from "./MascotCanvas/HitTestController";
import {
  clearCachedAlphaMask,
  isCharacterPixel,
  projectSilhouetteToHitRegions,
  rasterizeLayerSilhouette,
  type CachedSilhouetteRuns,
} from "./MascotCanvas/AlphaHitTest";
import { syncRenderObject } from "../Renderer/RenderObjectSync";
import { canvasBackingSize } from "./MascotCanvas/CanvasBudget";
import { MipmapCache } from "./MascotCanvas/MipmapCache";
import type { MouthSignal } from "../Service/mouthSignal";
import InteractiveSurface from "../Renderer/InteractiveSurface";
import { MANAGED_WINDOWS } from "../Service/managedWindows";
import { elainaPropHat } from "../assets/grimoireAssets";

const CLOSED_MOUTH_SIGNAL: MouthSignal = Object.freeze({ read: () => 0 });

interface MascotCanvasProps {
  mouthSignal?: MouthSignal;
  speechText?: string;
  mood?: string; // e.g. "Normal", "Happy", "Teasing", "Sulking", "Angry", "Proud", "Smug", "Deadpan", "Sigh", "Embarrassed", "Curious", "Excited"
  motionGroup?: string; // "Idle", "Tap", "Flick", or "action_*"
  ambientPosture?: AmbientPosture;
  cameraCue?: StageCameraCue;
  renderScale?: number;
  displayScale?: number;
  interactionEnabled?: boolean;
  syncRender?: boolean;
  onZoomBy?: (pixels: number) => void;
  onDragBy?: (dx: number, dy: number) => void;
  onDialogueTrigger?: (text: string) => void;
  onPartClick?: (partName: string) => void;
  onHoverChange?: (hovered: boolean) => void;
}

const HEAD_KEYWORDS = [
  "face", "eyebrow", "eyelash", "irides", "eyewhite", "eyewear", "headwear", "hat",
  "ears", "nose", "mouth", "cheek", "blush", "眼", "眉", "嘴", "鼻", "脸", "耳", "帽"
];

const BODY_KEYWORDS = [
  "neck", "topwear", "bottomwear", "legwear", "footwear",
  "handwear", "objects", "body", "torso", "arm", "hand", "leg",
  "脖", "颈", "衣", "裙", "腿", "脚", "鞋", "手", "身体"
];

const NATIVE_PART_CODE_MAP: Record<number, string> = {
  1: "head",
  2: "cheek",
  3: "chest",
  4: "skirt",
  5: "thigh",
  6: "hand",
  7: "foot",
};

interface NativeMaskData {
  revision: number;
  aspect: number;
  hitRects: [number, number, number, number][];
  partRects?: [number, number, number, number, number][];
}

function letterboxFrame(rect: DOMRect | { left: number; top: number; width: number; height: number }, maskAspect: number) {
  const safeAspect = maskAspect > 0.1 && Number.isFinite(maskAspect) ? maskAspect : 0.66;
  const winAspect = rect.width / Math.max(rect.height, 1);
  if (winAspect > safeAspect) {
    const fw = rect.height * safeAspect;
    return { x: rect.left + (rect.width - fw) * 0.5, y: rect.top, w: fw, h: rect.height };
  }
  const fh = rect.width / safeAspect;
  return { x: rect.left, y: rect.top + (rect.height - fh) * 0.5, w: rect.width, h: fh };
}

function hitTestNativeMask(
  rect: DOMRect,
  clientX: number,
  clientY: number,
  mask: NativeMaskData | null,
): { opaque: boolean; part: string | null } {
  if (!mask || mask.hitRects.length === 0 || rect.width <= 0 || rect.height <= 0) {
    return { opaque: false, part: null };
  }
  const frame = letterboxFrame(rect, mask.aspect);
  if (clientX < frame.x || clientX > frame.x + frame.w || clientY < frame.y || clientY > frame.y + frame.h) {
    return { opaque: false, part: null };
  }
  const u = (clientX - frame.x) / Math.max(frame.w, 1);
  const v = (clientY - frame.y) / Math.max(frame.h, 1);
  const opaque = mask.hitRects.some(
    ([u0, v0, u1, v1]) => u >= u0 && u <= u1 && v >= v0 && v <= v1,
  );
  if (!opaque) return { opaque: false, part: null };
  if (mask.partRects && mask.partRects.length > 0) {
    const matched = mask.partRects.find(
      ([u0, v0, u1, v1]) => u >= u0 && u <= u1 && v >= v0 && v <= v1,
    );
    if (matched) {
      const mapped = NATIVE_PART_CODE_MAP[Math.round(matched[4])];
      if (mapped) {
        return { opaque: true, part: mapped };
      }
    }
  }
  // Calibrated full-body 7.5-head fallback if partRects are unavailable.
  const part =
    v < 0.11
      ? "head"
      : v < 0.19
        ? "cheek"
        : v >= 0.20 && v < 0.56 && (u < 0.23 || u > 0.77)
          ? "hand"
          : v < 0.33
            ? "chest"
            : v < 0.56
              ? "skirt"
              : v < 0.85
                ? "thigh"
                : "foot";
  return { opaque: true, part };
}

function projectNativeHitRegions(
  rect: { left: number; top: number; width: number; height: number },
  mask: NativeMaskData,
) {
  const frame = letterboxFrame(rect, mask.aspect);
  return mask.hitRects.map(([u0, v0, u1, v1], idx) => ({
    id: `mascot_native_${idx}`,
    bounds: {
      x: frame.x + u0 * frame.w,
      y: frame.y + v0 * frame.h,
      width: Math.max(1, (u1 - u0) * frame.w),
      height: Math.max(1, (v1 - v0) * frame.h),
    },
    behavior: "interactive" as const,
  }));
}

function resolveModelLayoutPath(cacheDir: string): string {
  const cleaned = cacheDir.replace(/^(\/\/\?\/|\\\\\?\\)/, "").replace(/[\\/]+$/, "");
  return `${cleaned}/model_layout.json`;
}

interface PrewarmedMascotState {
  layout: MascotLayout;
  hitZones: HitZoneDescriptor[];
  nativeMode: "active" | "fallback";
  nativeMask: NativeMaskData | null;
}

let prewarmedMascotCache: PrewarmedMascotState | null = null;
let prewarmInFlight: Promise<PrewarmedMascotState | null> | null = null;
let prewarmEpoch = 0;

export function invalidateMascotPrewarmCache() {
  prewarmEpoch += 1;
  prewarmedMascotCache = null;
  prewarmInFlight = null;
}

/**
 * Preloads the mascot layout and warms the embedded native D3D11 stage (while hidden)
 * during LoadingScreen so MascotCanvas renders immediately with zero post-entry flash.
 */
export function prewarmMascotStage(): Promise<PrewarmedMascotState | null> {
  if (prewarmedMascotCache) return Promise.resolve(prewarmedMascotCache);
  if (prewarmInFlight) return prewarmInFlight;
  const epoch = prewarmEpoch;
  prewarmInFlight = (async () => {
    try {
      const [layout, hitZones] = await Promise.all([
        commandBus.loadMascotLayout<MascotLayout>(),
        commandBus.getHitZones().catch(() => [] as HitZoneDescriptor[]),
      ]);
      if (epoch !== prewarmEpoch || !layout) return null;

      let nativeMode: "active" | "fallback" = "fallback";
      let nativeMask: NativeMaskData | null = null;
      try {
        const reply = await commandBus.syncNativeMascotStage({
          visible: false,
          css_left: 0,
          css_top: 0,
          css_width: 330,
          css_height: 500,
          css_pixel_ratio: window.devicePixelRatio || 1,
          layout_path: resolveModelLayoutPath(layout.cache_dir),
          mood: "Normal",
          motion_group: "Idle",
          ambient_posture: "idle_calm",
          speech_text: "",
          mouth_open: 0,
          client_known_revision: 0,
        });
        if (
          reply
          && reply.status === "supported"
          && typeof reply.outfit_revision === "number"
          && reply.outfit_revision > 0
          && Array.isArray(reply.hit_rects)
          && reply.hit_rects.length > 0
        ) {
          nativeMode = "active";
          nativeMask = {
            revision: reply.outfit_revision,
            aspect: reply.mask_aspect || 0.66,
            hitRects: reply.hit_rects,
            partRects: Array.isArray(reply.hit_part_rects) ? reply.hit_part_rects : undefined,
          };
        }
      } catch {
        nativeMode = "fallback";
      }
      if (epoch !== prewarmEpoch) return null;

      const state: PrewarmedMascotState = {
        layout,
        hitZones,
        nativeMode,
        nativeMask,
      };
      prewarmedMascotCache = state;
      return state;
    } catch {
      return null;
    } finally {
      if (epoch === prewarmEpoch) {
        prewarmInFlight = null;
      }
    }
  })();
  return prewarmInFlight;
}

export default function MascotCanvas({ mouthSignal = CLOSED_MOUTH_SIGNAL, speechText = "", mood = "Normal", motionGroup = "Idle", ambientPosture = "idle_calm", cameraCue = "center", renderScale = 2, displayScale = 1, interactionEnabled = true, syncRender = true, onZoomBy, onDragBy, onDialogueTrigger, onPartClick, onHoverChange }: MascotCanvasProps) {
  const initialPrewarm = prewarmedMascotCache;
  const initialNativeReady = Boolean(
    syncRender && initialPrewarm?.nativeMode === "active" && initialPrewarm.nativeMask,
  );
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const offscreenCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const [layout, setLayout] = useState<MascotLayout | null>(() => initialPrewarm?.layout ?? null);
  const [images, setImages] = useState<Record<string, HTMLImageElement>>({});
  const [loading, setLoading] = useState(() => !initialNativeReady);
  const [error, setError] = useState<string | null>(null);
  const [renderActive, setRenderActive] = useState(!document.hidden);
  const [hitZones, setHitZones] = useState<HitZoneDescriptor[]>(() => initialPrewarm?.hitZones ?? []);
  const [nativeStageMode, setNativeStageMode] = useState<"probing" | "active" | "fallback">(() => {
    if (!syncRender) return "fallback";
    if (initialNativeReady) return "active";
    if (initialPrewarm) return initialPrewarm.nativeMode;
    return "probing";
  });
  const nativeMaskRef = useRef<NativeMaskData | null>(
    initialNativeReady ? initialPrewarm!.nativeMask : null,
  );
  const nativeSyncedLayoutPathRef = useRef<string | null>(
    initialNativeReady && initialPrewarm ? resolveModelLayoutPath(initialPrewarm.layout.cache_dir) : null,
  );
  const nativeLastRectRef = useRef<{ left: number; top: number; width: number; height: number } | null>(null);
  const nativeMouthRef = useRef<number>(0);
  const nativeLastSpeechRef = useRef<string>("");

  const { updateMotion, isMouseOverMascotRef } = useMascotMotion(mouthSignal, mood, motionGroup, ambientPosture, speechText, cameraCue);

  // Ref to track drawn coordinates of each layer for hit testing
  const renderedLayersRef = useRef<RenderedLayer[]>([]);
  const dragStateRef = useRef<{
    pointerId: number;
    startScreenX: number;
    startScreenY: number;
    lastClientX: number;
    lastClientY: number;
    moved: boolean;
  } | null>(null);

  // Load layout from Rust backend on mount (reuses in-flight/completed LoadingScreen prewarm when available).
  useEffect(() => {
    if (layout) return;
    let disposed = false;

    const loadLayout = async () => {
      if (prewarmInFlight) {
        const warmed = await prewarmInFlight;
        if (disposed) return;
        if (warmed) {
          setLayout(warmed.layout);
          setHitZones(warmed.hitZones);
          if (syncRender && warmed.nativeMode === "active" && warmed.nativeMask) {
            nativeMaskRef.current = warmed.nativeMask;
            nativeSyncedLayoutPathRef.current = resolveModelLayoutPath(warmed.layout.cache_dir);
            setNativeStageMode("active");
            setLoading(false);
            setError(null);
          }
          return;
        }
      }
      for (let attempt = 0; attempt < 10; attempt++) {
        try {
          const data = await commandBus.loadMascotLayout<MascotLayout>();
          if (!disposed) setLayout(data);
          return;
        } catch (err) {
          const errText = String(err);
          const isMissingSkin = errText.includes("No skin configured");
          if (!isMissingSkin && attempt < 9) {
            await new Promise((r) => window.setTimeout(r, 1500));
          } else {
            if (!disposed) {
              if (!isMissingSkin) {
                console.error("Failed to load mascot layout:", err);
              }
              setError(errText);
              setLayout(null);
              setLoading(false);
            }
            return;
          }
        }
      }
    };

    void loadLayout();

    if (hitZones.length === 0) {
      commandBus.getHitZones()
        .then((zones) => { if (!disposed) setHitZones(zones); })
        .catch(() => {});
    }

    return () => { disposed = true; };
  }, []);

  // Probe and initialize embedded native D3D11 character stage on Windows.
  // Falls back transparently to Canvas 2D on Linux/macOS, Playwright fixtures, or ELAINA_DISABLE_NATIVE_STAGE=1.
  useEffect(() => {
    if (!syncRender || !layout) return;
    const layoutPath = resolveModelLayoutPath(layout.cache_dir);
    if (
      nativeStageMode === "active"
      && nativeMaskRef.current
      && nativeSyncedLayoutPathRef.current === layoutPath
    ) {
      return () => {
        if (nativeMaskRef.current) {
          void commandBus.hideNativeMascotStage();
        }
      };
    }
    let disposed = false;
    const rect = canvasRef.current?.getBoundingClientRect();
    void commandBus
      .syncNativeMascotStage({
        visible: false,
        css_left: rect?.left ?? 0,
        css_top: rect?.top ?? 0,
        css_width: rect && rect.width > 4 ? rect.width : 330,
        css_height: rect && rect.height > 4 ? rect.height : 500,
        css_pixel_ratio: window.devicePixelRatio || 1,
        layout_path: layoutPath,
        mood,
        motion_group: motionGroup,
        ambient_posture: ambientPosture,
        speech_text: speechText,
        mouth_open: 0,
        client_known_revision: 0,
      })
      .then((reply) => {
        if (disposed) return;
        if (
          reply
          && reply.status === "supported"
          && typeof reply.outfit_revision === "number"
          && reply.outfit_revision > 0
          && Array.isArray(reply.hit_rects)
          && reply.hit_rects.length > 0
        ) {
          nativeMaskRef.current = {
            revision: reply.outfit_revision,
            aspect: reply.mask_aspect || 0.66,
            hitRects: reply.hit_rects,
            partRects: Array.isArray(reply.hit_part_rects) ? reply.hit_part_rects : undefined,
          };
          nativeSyncedLayoutPathRef.current = layoutPath;
          setNativeStageMode("active");
          setLoading(false);
          setError(null);
        } else {
          setNativeStageMode("fallback");
        }
      })
      .catch(() => {
        if (!disposed) setNativeStageMode("fallback");
      });

    return () => {
      disposed = true;
      if (nativeMaskRef.current) {
        void commandBus.hideNativeMascotStage();
      }
    };
  }, [syncRender, layout]);

  // Decode only authored visible layers when Canvas 2D fallback is active; skipped completely in native D3D11 mode.
  useEffect(() => {
    if (!layout || nativeStageMode !== "fallback") return;

    let disposed = false;
    setLoading(true);
    setImages({});
    let loadedCount = 0;
    const loadedImages: Record<string, HTMLImageElement> = {};
    const pending: HTMLImageElement[] = [];
    const layers = layout.layers.filter(layer => layer.visible !== false && (layer.opacity ?? 1) > 0);
    const mouthVariantFiles = Object.values(layout.mouth_variants ?? {}).filter(
      (name): name is string => typeof name === "string" && name.length > 0,
    );
    const eyeVariantFiles = Object.values(layout.eye_variants ?? {}).flatMap((pair) =>
      pair ? [pair.left, pair.right].filter((n): n is string => typeof n === "string" && n.length > 0) : [],
    );
    const variantFiles = Array.from(new Set([...mouthVariantFiles, ...eyeVariantFiles]));
    const filenamesToLoad = Array.from(
      new Set([...layers.map((layer) => layer.filename), ...variantFiles]),
    );

    if (filenamesToLoad.length === 0) {
      setLoading(false);
      return;
    }

    filenamesToLoad.forEach((filename) => {
      const img = new Image();
      pending.push(img);
      img.crossOrigin = "anonymous";
      let fullPath = `${layout.cache_dir}/${filename}`;
      if (fullPath.startsWith("//?/")) {
        fullPath = fullPath.substring(4);
      } else if (fullPath.startsWith("\\\\?\\")) {
        fullPath = fullPath.substring(4);
      }
      fullPath = fullPath.replace(/\\/g, "/");
      img.onload = () => {
        if (disposed) return;
        loadedCount++;
        loadedImages[filename] = img;
        if (loadedCount === filenamesToLoad.length) {
          setImages(loadedImages);
          setLoading(false);
        }
      };
      img.onerror = (e) => {
        if (disposed) return;
        if (!variantFiles.includes(filename)) {
          console.error(`Failed to load image: ${fullPath}`, e);
        }
        loadedCount++;
        if (loadedCount === filenamesToLoad.length) {
          setImages(loadedImages);
          if (Object.keys(loadedImages).length === 0) {
            setError(`所有图层图片加载失败，请检查 Tauri 资源访问权限。最后尝试路径: ${fullPath}`);
          }
          setLoading(false);
        }
      };
      img.src = convertFileSrc(fullPath);
    });
    return () => {
      disposed = true;
      pending.forEach(img => { img.onload = null; img.onerror = null; img.removeAttribute("src"); });
    };
  }, [layout, nativeStageMode]);

  // Cache the canvas content rect. Reading getBoundingClientRect() inside the
  // RAF loop forces a synchronous layout (reflow) every frame. CSS transforms
  // do not trigger ResizeObserver, so scene zoom also invalidates this cache.
  const canvasRectRef = useRef<{ width: number; height: number } | null>(null);
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const measure = () => {
      const r = canvas.getBoundingClientRect();
      canvasRectRef.current = { width: r.width, height: r.height };
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(canvas);
    return () => ro.disconnect();
  }, [loading, displayScale]);

  // Suspend both painting and alpha readback when the WebView or canvas is hidden.
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    let inViewport = true;
    const update = () => setRenderActive(!document.hidden && inViewport);
    const observer = new IntersectionObserver(entries => {
      inViewport = entries.some(entry => entry.isIntersecting);
      update();
    });
    observer.observe(canvas);
    document.addEventListener("visibilitychange", update);
    update();
    return () => { observer.disconnect(); document.removeEventListener("visibilitychange", update); };
  }, [loading]);

  // Main Canvas 2D rendering loop (completely bypassed when native D3D11 stage is active)
  useEffect(() => {
    if (nativeStageMode !== "fallback" || loading || !renderActive || !layout || Object.keys(images).length === 0) return;

    let animId: number;
    const canvas = canvasRef.current;
    if (!canvas) return;

    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.imageSmoothingEnabled = true;
    ctx.imageSmoothingQuality = "high";
    const mipmaps = new MipmapCache();

    // PSD layers are stored back-to-front. Depth is for parallax only and must
    // never replace the authored layer stack.
    const visibleLayers = layout.layers.filter((layer) => layer.visible !== false);
    const sortedLayers = [...visibleLayers].sort((a, b) => a.z_index - b.z_index);

    const finiteDepth = (value: unknown, fallback: number): number =>
      typeof value === "number" && Number.isFinite(value) ? value : fallback;

    let faceDepth = 0.3568;
    let bodyDepth = 0.55;
    for (const l of visibleLayers) {
      if ((l.name.toLowerCase().includes("face") || l.name.includes("脸")) && Number.isFinite(l.depth)) {
        faceDepth = l.depth as number;
        break;
      }
    }
    for (const l of visibleLayers) {
      const lower = l.name.toLowerCase().trim();
      if ((lower === "topwear" || lower.includes("topwear") || l.name.includes("衣")) && Number.isFinite(l.depth)) {
        bodyDepth = l.depth as number;
        if (lower === "topwear") break;
      }
    }

    const preparedLayers = sortedLayers.map((layer) => {
      const nameLower = layer.name.toLowerCase().trim();
      const isHair = nameLower.includes("hair") || nameLower.includes("发") || nameLower.includes("髪");
      const isFrontHair = nameLower.includes("front hair") || nameLower.includes("fronthair") || nameLower.includes("前发");
      const isBackHair = isHair && !isFrontHair;
      const isHeadKeyword = HEAD_KEYWORDS.some((keyword) => nameLower.includes(keyword));
      const isBodyLayer = BODY_KEYWORDS.some((keyword) => nameLower.includes(keyword));
      const isLeft = nameLower.endsWith("-l") || nameLower.endsWith("_l") || nameLower.includes("左");
      const isArm = nameLower.includes("handwear") || nameLower.includes("arm") || nameLower.includes("手");
      const isSkirt = nameLower.includes("bottomwear") || nameLower.includes("skirt") || nameLower.includes("裙");
      const isObject = nameLower.includes("objects") || nameLower.includes("prop") || nameLower.includes("物");
      const isEar = nameLower.includes("ear") || nameLower.includes("耳");
      const isHeadwear = nameLower.includes("headwear") || nameLower.includes("hat") || nameLower.includes("帽");
      const isFootwear = nameLower.includes("footwear") || nameLower.includes("shoe") || nameLower.includes("鞋") || nameLower.includes("脚");
      const isLegwear = nameLower.includes("legwear") || nameLower.includes("leg") || nameLower.includes("腿") || nameLower.includes("袜");
      const isLowerBody = isFootwear || isLegwear;
      const isMouth = nameLower.includes("mouth") || nameLower.includes("嘴");
      const isNose = nameLower.includes("nose") || nameLower.includes("鼻");
      const isEyebrow = nameLower.includes("eyebrow") || nameLower.includes("眉");
      const isIris = nameLower.includes("irides") || nameLower.includes("iris") || nameLower.includes("瞳");
      const isEyeWhite = nameLower.includes("eyewhite") || nameLower.includes("眼白");
      const isEyelash = nameLower.includes("eyelash") || nameLower.includes("睫") || (nameLower.includes("眼") && !nameLower.includes("eyebrow") && !nameLower.includes("眼白") && !nameLower.includes("瞳"));
      const isEye =
        (nameLower.includes("eyelash")
          || nameLower.includes("irides")
          || nameLower.includes("eyewhite")
          || nameLower.includes("眼"))
        && !nameLower.includes("eyebrow");
      const isFaceFeature = isEye || isEyebrow || isNose || isMouth || nameLower.includes("eyewear") || nameLower.includes("cheek") || nameLower.includes("blush");
      return {
        layer,
        isHair,
        isFrontHair,
        isBackHair,
        isHeadwear,
        isBodyLayer,
        isLowerBody,
        isArm,
        isSkirt,
        isObject,
        isEar,
        isFaceFeature,
        isHeadLayer: isHeadKeyword || isHair,
        isMouth,
        isEyebrow,
        isIris,
        isEyeWhite,
        isEyelash,
        isLeft,
        isEye,
        isExactFace: nameLower === "face" || nameLower === "脸",
        shiftDepth: isHair
          ? finiteDepth(layer.depth, faceDepth)
          : isHeadKeyword
            ? faceDepth
            : bodyDepth,
        opacity: Math.max(0, Math.min(1, layer.opacity ?? 1)),
        blendMode: canvasBlendMode(layer.blend_mode),
      };
    });
    const faceLayer = preparedLayers.find((prepared) => prepared.isExactFace)?.layer;
    const faceHeight = faceLayer?.height ?? 140;
    const leftEyeLayer = preparedLayers.find((p) => (p.isIris || p.isEyelash) && p.isLeft)?.layer;
    const rightEyeLayer = preparedLayers.find((p) => (p.isIris || p.isEyelash) && !p.isLeft)?.layer;
    const faceRestRoll = (() => {
      if (!leftEyeLayer || !rightEyeLayer) return 0;
      const lx = leftEyeLayer.x + leftEyeLayer.width * 0.5;
      const ly = leftEyeLayer.y + leftEyeLayer.height * 0.5;
      const rx = rightEyeLayer.x + rightEyeLayer.width * 0.5;
      const ry = rightEyeLayer.y + rightEyeLayer.height * 0.5;
      const dxEyes = lx - rx;
      if (Math.abs(dxEyes) < 8) return 0;
      const raw = dxEyes > 0 ? Math.atan2(ly - ry, dxEyes) : Math.atan2(ry - ly, -dxEyes);
      return Math.max(-0.26, Math.min(0.26, raw));
    })();

    const characterBounds = visibleLayers.reduce(
      (bounds, layer) => ({
        minX: Math.min(bounds.minX, layer.x),
        maxX: Math.max(bounds.maxX, layer.x + layer.width),
        minY: Math.min(bounds.minY, layer.y),
        maxY: Math.max(bounds.maxY, layer.y + layer.height),
      }),
      { minX: Infinity, maxX: -Infinity, minY: Infinity, maxY: -Infinity },
    );
    const charWidth = characterBounds.maxX - characterBounds.minX;
    const charHeight = characterBounds.maxY - characterBounds.minY;
    const characterWidth = charWidth > 0 ? charWidth : layout.canvas_width;
    const characterHeight = charHeight > 0 ? charHeight : layout.canvas_height;
    const characterCenterX = characterBounds.minX + characterWidth / 2;
    const characterCenterY = characterBounds.minY + characterHeight / 2;

    const poseGroups = layout.pose_groups ?? null;
    const allPoseLayerNames = poseGroups
      ? new Set(Object.values(poseGroups).flat())
      : null;
    const poseGroupSets = new Map<string, Set<string>>();
    if (poseGroups) {
      for (const [groupName, names] of Object.entries(poseGroups)) {
        poseGroupSets.set(groupName, new Set(names));
      }
    }
    const defaultPoseLayerNames = poseGroupSets.get("default") ?? null;

    const render = (frameTime: number) => {
      const motion = updateMotion();

      const rect = canvasRectRef.current ?? canvas.getBoundingClientRect();
      const { width: displayWidth, height: displayHeight } = canvasBackingSize(
        rect.width, rect.height, renderScale, window.devicePixelRatio,
      );
      if (displayWidth > 0 && displayHeight > 0) {
        if (canvas.width !== displayWidth || canvas.height !== displayHeight) {
          canvas.width = displayWidth;
          canvas.height = displayHeight;
          ctx.imageSmoothingEnabled = true;
          ctx.imageSmoothingQuality = "high";
        }
      }

      const width = canvas.width;
      const height = canvas.height;

      ctx.clearRect(0, 0, width, height);

      const padding = 0.04;
      const scale = Math.min(
        (width * (1.0 - padding)) / characterWidth,
        (height * (1.0 - padding)) / characterHeight,
      );
      const offsetX = width / 2 - characterCenterX * scale;
      const offsetY = height / 2 - characterCenterY * scale;

      const focusDepth = 0.55;
      const maxShiftX = 4.5;
      const maxShiftY = 3.0;

      // Hierarchical anchors: feet stay grounded; head pivots cleanly at the neck.
      const feetPivotX = offsetX + characterCenterX * scale;
      const feetPivotY = offsetY + (Number.isFinite(characterBounds.maxY) ? characterBounds.maxY : layout.canvas_height) * scale;
      const neckPivotX = faceLayer
        ? offsetX + (faceLayer.x + faceLayer.width * 0.5) * scale
        : feetPivotX;
      const neckPivotY = faceLayer
        ? offsetY + (faceLayer.y + faceLayer.height * 0.96) * scale
        : offsetY + ((Number.isFinite(characterBounds.minY) ? characterBounds.minY : 0) + characterHeight * 0.24) * scale;
      const breathScaleY = 1.0 + motion.breathExpand * 0.0068;
      const breathScaleX = 1.0 + motion.breathExpand * 0.0028;
      const upperRiseY = -motion.breathExpand * characterHeight * 0.0046 * scale;

      const smoothstep = (edge0: number, edge1: number, x: number) => {
        const t = Math.max(0, Math.min(1, (x - edge0) / Math.max(edge1 - edge0, 0.0001)));
        return t * t * (3 - 2 * t);
      };

      // Clear layers info ref
      renderedLayersRef.current = [];

      const activePoseLayerNames = poseGroups
        ? (poseGroupSets.get(motion.activePoseGroup) ?? defaultPoseLayerNames)
        : null;

      ctx.save();
      if (Math.abs(motion.stageZoom - 1) > 0.002 || Math.abs(motion.stageShakeX) > 0.1 || Math.abs(motion.stageShakeY) > 0.1) {
        const camPivotX = neckPivotX;
        const camPivotY = faceLayer
          ? offsetY + (faceLayer.y + faceLayer.height * 0.65) * scale
          : height * 0.38;
        ctx.translate(camPivotX + motion.stageShakeX * scale, camPivotY + motion.stageShakeY * scale);
        ctx.scale(motion.stageZoom, motion.stageZoom);
        ctx.translate(-camPivotX, -camPivotY);
      }

      const nowSec = frameTime * 0.001;
      let headAnchorRect: { x: number; y: number; w: number; h: number } | null = null;

      preparedLayers.forEach((prepared) => {
        const {
          layer,
          isHair,
          isFrontHair,
          isBackHair,
          isHeadwear,
          isBodyLayer,
          isLowerBody,
          isArm,
          isSkirt,
          isObject,
          isEar,
          isFaceFeature,
          isHeadLayer,
          isMouth,
          isEyebrow,
          isIris,
          isEyeWhite,
          isEyelash,
          isLeft,
          isEye,
          isExactFace,
          shiftDepth,
          opacity,
          blendMode,
        } = prepared;
        if (allPoseLayerNames?.has(layer.name) && !activePoseLayerNames?.has(layer.name)) {
          return;
        }
        const img = images[layer.filename];
        if (!img) return;

        const shiftX = (focusDepth - shiftDepth) * maxShiftX * (motion.tilt.x / 24.0);
        const shiftY = (focusDepth - shiftDepth) * maxShiftY * (motion.tilt.y / 18.0);

        // Live2D-style 2.5D face turn parallax: inner features lead, ears & back hair counter-shift.
        let turnParallaxX = 0;
        let turnParallaxY = 0;
        if (isFaceFeature) {
          turnParallaxX = motion.headTurnX * 3.4 * scale;
          turnParallaxY = motion.headTurnY * 2.1 * scale;
        } else if (isFrontHair || isHeadwear) {
          turnParallaxX = motion.headTurnX * 4.2 * scale;
          turnParallaxY = motion.headTurnY * 2.4 * scale;
        } else if (isEar || isBackHair) {
          turnParallaxX = -motion.headTurnX * 2.4 * scale;
          turnParallaxY = -motion.headTurnY * 1.2 * scale;
        }

        let dx = offsetX + (layer.x + shiftX) * scale + turnParallaxX;
        let dy = offsetY + (layer.y + shiftY) * scale + turnParallaxY;
        let dw = layer.width * scale;
        let dh = layer.height * scale;

        if (isHeadLayer) {
          dy += upperRiseY + motion.headY * scale;
        } else if (!isLowerBody) {
          dy += motion.bodyY * scale;
        }

        const eyeClose = isLeft ? motion.blinkLeft : motion.blinkRight;

        if (isEyebrow) {
          dy += (isLeft ? motion.expression.browLeftY : motion.expression.browRightY) * faceHeight * scale;
          dy += eyeClose * faceHeight * 0.014 * scale;
        }

        let drawAlpha = opacity;
        let closedEyelidArc: { x: number; y: number; w: number; h: number; alpha: number; happy: number } | null = null;
        let mouthOverlay:
          | { kind: "sprite"; img: HTMLImageElement; x: number; y: number; w: number; h: number; alpha: number }
          | { kind: "vector"; x: number; y: number; w: number; h: number; alpha: number; open: number; form: number; smile: number }
          | null = null;

        if (isEye) {
          const openRatio = isLeft ? motion.expression.eyeLeftOpen : motion.expression.eyeRightOpen;
          const close = Math.max(0, Math.min(1, eyeClose));
          const origDy = dy;
          const origDh = dh;

          if (isIris || isEyeWhite) {
            // Smoothly fade inner eye instead of squashing iris/sclera into blurry smears.
            drawAlpha = opacity * (1 - smoothstep(0.32, 0.78, close));
            const lidScale = Math.max(0.55, openRatio * (1 - close * 0.42));
            const anchorY = origDy + origDh * 0.62;
            dh = origDh * lidScale;
            dy = anchorY - dh * 0.62;
            if (isIris) {
              dx += motion.gaze.x * Math.min(dw * 0.085, 2.5 * scale);
              dy += motion.gaze.y * Math.min(dh * 0.075, 1.4 * scale);
            }
          } else if (isEyelash) {
            // Lower lash gently toward natural closed line, crossfading into a crisp curved lash arc.
            drawAlpha = opacity * (1 - smoothstep(0.66, 0.92, close));
            const lashScale = Math.max(0.38, openRatio * (1 - close * 0.56));
            const anchorY = origDy + origDh * 0.68;
            dh = origDh * lashScale;
            dy = anchorY - dh * 0.52;
            const arcAlpha = smoothstep(0.54, 0.88, close) * opacity;
            if (arcAlpha > 0.01) {
              closedEyelidArc = {
                x: dx,
                y: origDy + origDh * 0.64,
                w: dw,
                h: Math.max(2.2 * scale, origDh * 0.24),
                alpha: arcAlpha,
                happy: motion.happyEyeArc,
              };
            }
          }
        }

        if (isMouth) {
          const open = motion.mouthOpen;
          const variantKey = resolveMouthVariantKey(motion.mouthVowel, open, motion.mouthSmile);
          const variantFile = layout.mouth_variants?.[variantKey];
          const variantImg = variantFile ? images[variantFile] : undefined;

          if (open >= 0.045) {
            const blend = smoothstep(0.045, 0.20, open);
            drawAlpha = opacity * (1 - blend);
            if (variantImg) {
              const spriteW = variantImg.naturalWidth > 0 ? variantImg.naturalWidth * scale : dw;
              const spriteH = variantImg.naturalHeight > 0 ? variantImg.naturalHeight * scale : dh;
              const cx = dx + dw * 0.5;
              const cy = dy + dh * 0.5;
              mouthOverlay = {
                kind: "sprite",
                img: variantImg,
                x: cx - spriteW * 0.5,
                y: cy - spriteH * 0.5,
                w: spriteW,
                h: spriteH,
                alpha: blend * opacity,
              };
            } else {
              mouthOverlay = {
                kind: "vector",
                x: dx,
                y: dy,
                w: dw,
                h: dh,
                alpha: blend * opacity,
                open,
                form: motion.mouthForm,
                smile: motion.mouthSmile,
              };
            }
          } else if (variantImg && variantKey !== "closed") {
            drawAlpha = 0;
            const spriteW = variantImg.naturalWidth > 0 ? variantImg.naturalWidth * scale : dw;
            const spriteH = variantImg.naturalHeight > 0 ? variantImg.naturalHeight * scale : dh;
            const cx = dx + dw * 0.5;
            const cy = dy + dh * 0.5;
            mouthOverlay = {
              kind: "sprite",
              img: variantImg,
              x: cx - spriteW * 0.5,
              y: cy - spriteH * 0.5,
              w: spriteW,
              h: spriteH,
              alpha: opacity,
            };
          }
        }

        renderedLayersRef.current.push({ name: layer.name, filename: layer.filename, dx, dy, dw, dh });

        ctx.save();
        // 1. Feet-anchored body sway (footwear + legwear rigidly locked together so ankles never shear)
        //    + upper-body chest breathing (calves and shoes never stretch vertically on inhale).
        ctx.translate(feetPivotX, feetPivotY);
        ctx.rotate(motion.bodyAngle);
        if (isBodyLayer && !isLowerBody) {
          ctx.scale(breathScaleX, breathScaleY);
        }
        ctx.translate(-feetPivotX, -feetPivotY);

        // 2. Shoulder-pivoted asymmetric arm/hand gestures (seamless at shoulder joint).
        if (isArm) {
          const shoulderX = isLeft ? dx + dw * 0.18 : dx + dw * 0.82;
          const shoulderY = dy + dh * 0.09;
          ctx.translate(shoulderX, shoulderY);
          ctx.rotate(isLeft ? motion.armLeftAngle : motion.armRightAngle);
          ctx.translate(-shoulderX, -shoulderY);
        }

        // 3. Waist-anchored skirt spring sway + soft hem shear.
        if (isSkirt) {
          const waistX = dx + dw * 0.5;
          const waistY = dy + dh * 0.08;
          ctx.translate(waistX, waistY);
          ctx.rotate(motion.skirtSway * 0.55);
          ctx.transform(1, 0, motion.skirtSway * 0.62, 1, 0, 0);
          ctx.translate(-waistX, -waistY);
        }

        // 4. Held props/objects gentle pendulum follow-through.
        if (isObject) {
          const propPivotX = dx + dw * 0.5;
          const propPivotY = dy + dh * 0.12;
          ctx.translate(propPivotX, propPivotY);
          ctx.rotate(motion.objectAngle);
          ctx.translate(-propPivotX, -propPivotY);
        }

        // 5. Neck-pivoted unified head rotation (zero head/neck detachment).
        if (isHeadLayer) {
          ctx.translate(neckPivotX, neckPivotY);
          ctx.rotate(motion.headAngle);
          ctx.translate(-neckPivotX, -neckPivotY);
        }

        // 6. Second-order spring hair & headwear secondary sway anchored at crown.
        if (isHair || isHeadwear) {
          const shx = isFrontHair || isHeadwear ? motion.hairSwayFront : motion.hairSwayBack;
          const anchorX = dx + dw / 2;
          const anchorY = dy;
          ctx.translate(anchorX, anchorY);
          ctx.transform(1, 0, shx, 1, 0, 0);
          ctx.translate(-anchorX, -anchorY);
        }

        if (isEyebrow) {
          const tilt = isLeft ? motion.expression.browLeftTilt : motion.expression.browRightTilt;
          ctx.translate(dx + dw / 2, dy + dh / 2);
          ctx.rotate(tilt);
          ctx.translate(-(dx + dw / 2), -(dy + dh / 2));
        }

        if (drawAlpha > 0.005) {
          ctx.globalAlpha = drawAlpha;
          ctx.globalCompositeOperation = blendMode;
          let drawImg: HTMLImageElement = img;
          if (isEye && !isEyeWhite && !isEyelash && motion.eyeVariant !== "normal") {
            const pair = layout.eye_variants?.[motion.eyeVariant];
            const eyeFile = pair ? (isLeft ? pair.left : pair.right) : undefined;
            if (eyeFile && images[eyeFile]) {
              drawImg = images[eyeFile];
            }
          }
          const drawSource = mipmaps.get(drawImg, dw, dh);
          ctx.drawImage(drawSource, dx, dy, dw, dh);
          if (isIris && motion.eyeVariant !== "normal") {
            const pair = layout.eye_variants?.[motion.eyeVariant];
            const eyeFile = pair ? (isLeft ? pair.left : pair.right) : undefined;
            if (!eyeFile || !images[eyeFile]) {
              drawProceduralEyeAccent(ctx, motion.eyeVariant, dx, dy, dw, dh, drawAlpha, nowSec);
            }
          }
          if (isExactFace) {
            headAnchorRect = { x: dx, y: dy, w: dw, h: dh };
            if (motion.blushIntensity > 0.01) {
              drawCheekBlush(
                ctx,
                dx,
                dy,
                dw,
                dh,
                motion.blushIntensity,
                faceRestRoll,
                layout.effects,
              );
            }
          }
        }

        if (mouthOverlay && mouthOverlay.alpha > 0.005) {
          if (mouthOverlay.kind === "sprite") {
            ctx.save();
            ctx.globalAlpha = mouthOverlay.alpha;
            ctx.globalCompositeOperation = "source-over";
            const mcx = mouthOverlay.x + mouthOverlay.w / 2;
            const mcy = mouthOverlay.y + mouthOverlay.h / 2;
            ctx.translate(mcx, mcy);
            if (Math.abs(faceRestRoll) > 0.001) {
              ctx.rotate(faceRestRoll);
            }
            const mouthSource = mipmaps.get(mouthOverlay.img, mouthOverlay.w, mouthOverlay.h);
            ctx.drawImage(
              mouthSource,
              -mouthOverlay.w / 2,
              -mouthOverlay.h / 2,
              mouthOverlay.w,
              mouthOverlay.h,
            );
            ctx.restore();
          } else {
            drawAnimeMouth(ctx, {
              x: mouthOverlay.x,
              y: mouthOverlay.y,
              w: mouthOverlay.w,
              h: mouthOverlay.h,
              faceHeightScaled: faceHeight * scale,
              open: mouthOverlay.open,
              form: mouthOverlay.form,
              smile: mouthOverlay.smile,
              alpha: mouthOverlay.alpha,
              roll: faceRestRoll,
            });
          }
        }

        if (closedEyelidArc) {
          ctx.globalAlpha = closedEyelidArc.alpha;
          ctx.globalCompositeOperation = "source-over";
          ctx.strokeStyle = "#3a2e38";
          ctx.lineWidth = Math.max(1.6, 2.25 * scale);
          ctx.lineCap = "round";
          ctx.beginPath();
          const startX = closedEyelidArc.x + closedEyelidArc.w * 0.12;
          const endX = closedEyelidArc.x + closedEyelidArc.w * 0.88;
          const midX = (startX + endX) / 2;
          // Blend cleanly between gentle calm downward arc and cheerful upward smile-eye arc.
          const happyFactor = closedEyelidArc.happy;
          const edgeOffset = (-0.15 * (1 - happyFactor) + 0.35 * happyFactor) * closedEyelidArc.h;
          const ctrlOffset = (0.72 * (1 - happyFactor) - 0.88 * happyFactor) * closedEyelidArc.h;
          ctx.moveTo(startX, closedEyelidArc.y + edgeOffset);
          ctx.quadraticCurveTo(
            midX,
            closedEyelidArc.y + ctrlOffset,
            endX,
            closedEyelidArc.y + edgeOffset,
          );
          ctx.stroke();
        }
        ctx.restore();
      });

      if (motion.manpu.kind !== "none" && motion.manpu.alpha > 0.01 && (headAnchorRect || faceLayer)) {
        const anchor = headAnchorRect ?? {
          x: offsetX + (faceLayer!.x) * scale,
          y: offsetY + (faceLayer!.y) * scale,
          w: faceLayer!.width * scale,
          h: faceLayer!.height * scale,
        };
        ctx.save();
        ctx.translate(feetPivotX, feetPivotY);
        ctx.rotate(motion.bodyAngle);
        ctx.translate(-feetPivotX, -feetPivotY);
        ctx.translate(neckPivotX, neckPivotY);
        ctx.rotate(motion.headAngle);
        ctx.translate(-neckPivotX, -neckPivotY);
        drawManpuEffect(
          ctx,
          motion.manpu.kind,
          anchor.x + anchor.w * 0.5,
          anchor.y + anchor.h * 0.42,
          Math.max(anchor.h, 24),
          motion.manpu.progress,
          nowSec,
          motion.manpu.alpha,
        );
        ctx.restore();
      }
      ctx.restore();
      renderedLayersRef.current.reverse();

      animId = requestAnimationFrame(render);
    };

    function canvasBlendMode(blendMode?: string): GlobalCompositeOperation {
      switch (blendMode) {
        case "multiply":
        case "screen":
        case "overlay":
        case "darken":
        case "lighten":
        case "color-dodge":
        case "color-burn":
        case "hard-light":
        case "soft-light":
        case "difference":
        case "exclusion":
        case "hue":
        case "saturation":
        case "color":
        case "luminosity":
          return blendMode;
        default:
          return "source-over";
      }
    }

    animId = requestAnimationFrame(render);

    return () => {
      cancelAnimationFrame(animId);
      mipmaps.dispose();
      canvas.width = 1;
      canvas.height = 1;
      renderedLayersRef.current = [];
    };
  }, [nativeStageMode, loading, renderActive, images, layout, renderScale, updateMotion]);

  // Native D3D11 stage geometry + Rust AlphaMask hit-region sync (zero browser PNG decode, zero Canvas 2D draw)
  useEffect(() => {
    if (nativeStageMode !== "active" || !syncRender || loading) return;
    const canvas = canvasRef.current;
    if (!canvas) return;
    canvas.width = 1;
    canvas.height = 1;

    const pushNativeGeometry = (force: boolean) => {
      const target = canvasRef.current;
      const mask = nativeMaskRef.current;
      if (!target || !mask) return;
      const rect = target.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) return;

      const prev = nativeLastRectRef.current;
      const movedOrResized =
        !prev
        || Math.abs(rect.left - prev.left) >= 0.5
        || Math.abs(rect.top - prev.top) >= 0.5
        || Math.abs(rect.width - prev.width) >= 0.5
        || Math.abs(rect.height - prev.height) >= 0.5;
      if (!force && !movedOrResized) return;

      const snapshot = { left: rect.left, top: rect.top, width: rect.width, height: rect.height };
      nativeLastRectRef.current = snapshot;

      const bounds = { x: rect.left, y: rect.top, width: rect.width, height: rect.height };
      const hitRegions = interactionEnabled ? projectNativeHitRegions(snapshot, mask) : [];
      syncRenderObject("renderer.mascot", renderActive, 10, renderActive ? bounds : null, renderActive ? hitRegions : []);

      void commandBus
        .syncNativeMascotStage({
          visible: renderActive,
          css_left: rect.left,
          css_top: rect.top,
          css_width: rect.width,
          css_height: rect.height,
          css_pixel_ratio: window.devicePixelRatio || 1,
          client_known_revision: mask.revision,
        })
        .catch(() => {});
    };

    pushNativeGeometry(true);

    const onResize = () => pushNativeGeometry(false);
    window.addEventListener("resize", onResize);
    let ro: ResizeObserver | undefined;
    if (typeof ResizeObserver !== "undefined") {
      ro = new ResizeObserver(() => pushNativeGeometry(false));
      ro.observe(canvas);
    }
    // ResizeObserver + window resize handle live layout changes; keep a slow 1200ms safety
    // reconcile instead of forcing 160ms synchronous getBoundingClientRect() reflows while idle.
    const timer = window.setInterval(() => pushNativeGeometry(false), 1200);

    return () => {
      window.clearInterval(timer);
      window.removeEventListener("resize", onResize);
      ro?.disconnect();
      nativeLastRectRef.current = null;
      syncRenderObject("renderer.mascot", false, 10, null, []);
    };
  }, [nativeStageMode, syncRender, loading, renderActive, interactionEnabled, displayScale]);

  // Forward mood, motion triggers, posture, and deduplicated fallback speech text to native D3D11 stage
  useEffect(() => {
    if (nativeStageMode !== "active" || !syncRender) return;
    const rect = canvasRef.current?.getBoundingClientRect();
    const mask = nativeMaskRef.current;
    const nextSpeech = speechText && speechText !== nativeLastSpeechRef.current ? speechText : undefined;
    if (speechText !== nativeLastSpeechRef.current) {
      nativeLastSpeechRef.current = speechText;
    }
    void commandBus
      .syncNativeMascotStage({
        visible: renderActive,
        css_left: rect?.left ?? 0,
        css_top: rect?.top ?? 0,
        css_width: rect && rect.width > 4 ? rect.width : 330,
        css_height: rect && rect.height > 4 ? rect.height : 500,
        css_pixel_ratio: window.devicePixelRatio || 1,
        mood,
        motion_group: motionGroup,
        ambient_posture: ambientPosture,
        ...(nextSpeech ? { speech_text: nextSpeech } : {}),
        client_known_revision: mask?.revision ?? 0,
      })
      .catch(() => {});
  }, [nativeStageMode, syncRender, renderActive, mood, motionGroup, ambientPosture, speechText]);

  // Forward real-time TTS audio mouth signal only while actively speaking (0 IPC when silent)
  useEffect(() => {
    if (nativeStageMode !== "active" || !syncRender || !renderActive) return;
    const timer = window.setInterval(() => {
      const level = Math.max(0, Math.min(1, mouthSignal.read()));
      const prev = nativeMouthRef.current;
      if (Math.abs(level - prev) < 0.035 && (level === 0) === (prev === 0)) {
        return;
      }
      nativeMouthRef.current = level;
      const rect = canvasRef.current?.getBoundingClientRect();
      const mask = nativeMaskRef.current;
      void commandBus
        .syncNativeMascotStage({
          visible: renderActive,
          css_left: rect?.left ?? 0,
          css_top: rect?.top ?? 0,
          css_width: rect && rect.width > 4 ? rect.width : 330,
          css_height: rect && rect.height > 4 ? rect.height : 500,
          css_pixel_ratio: window.devicePixelRatio || 1,
          mouth_open: level,
          client_known_revision: mask?.revision ?? 0,
        })
        .catch(() => {});
    }, 33);
    return () => window.clearInterval(timer);
  }, [nativeStageMode, syncRender, renderActive, mouthSignal]);

  // Sync mascot bounds and hit regions to backend compositor using CPU-only layer
  // rasterization (Canvas 2D fallback path only).
  useEffect(() => {
    if (nativeStageMode !== "fallback" || !syncRender || loading || !renderActive || !layout || Object.keys(images).length === 0) return;

    const canvas = canvasRef.current;
    if (!canvas) return;
    const sample = document.createElement("canvas");
    let cachedSilhouette: CachedSilhouetteRuns | null = null;
    let cachedWidth = -1;
    let cachedHeight = -1;
    let lastRect: { left: number; top: number; width: number; height: number } | null = null;

    const syncBoundsAndRegions = (force: boolean) => {
      const target = canvasRef.current;
      if (!target) return;
      const rect = target.getBoundingClientRect();
      if (rect.width <= 0 || rect.height <= 0) return;

      const movedOrResized =
        !lastRect
        || Math.abs(rect.left - lastRect.left) >= 0.5
        || Math.abs(rect.top - lastRect.top) >= 0.5
        || Math.abs(rect.width - lastRect.width) >= 0.5
        || Math.abs(rect.height - lastRect.height) >= 0.5;

      if (!force && !movedOrResized) {
        return;
      }

      const sizeChanged =
        Math.abs(rect.width - cachedWidth) >= 0.5
        || Math.abs(rect.height - cachedHeight) >= 0.5;

      if (interactionEnabled && (!cachedSilhouette || sizeChanged)) {
        cachedSilhouette = rasterizeLayerSilhouette(
          target,
          sample,
          rect.width,
          rect.height,
          layout,
          images,
        );
        cachedWidth = rect.width;
        cachedHeight = rect.height;
      }

      lastRect = { left: rect.left, top: rect.top, width: rect.width, height: rect.height };
      const bounds = {
        x: rect.left,
        y: rect.top,
        width: rect.width,
        height: rect.height,
      };
      const hitRegions =
        interactionEnabled && cachedSilhouette
          ? projectSilhouetteToHitRegions(cachedSilhouette, lastRect)
          : [];

      syncRenderObject("renderer.mascot", true, 10, bounds, hitRegions);
    };

    syncBoundsAndRegions(true);

    const onResize = () => syncBoundsAndRegions(false);
    window.addEventListener("resize", onResize);
    let ro: ResizeObserver | undefined;
    if (typeof ResizeObserver !== "undefined") {
      ro = new ResizeObserver(() => syncBoundsAndRegions(false));
      ro.observe(canvas);
    }
    // Lightweight geometry-only check for CSS transform / container drags (0 GPU readback when static).
    const geometryTimer = window.setInterval(() => syncBoundsAndRegions(false), 250);

    return () => {
      window.clearInterval(geometryTimer);
      window.removeEventListener("resize", onResize);
      ro?.disconnect();
      clearCachedAlphaMask(canvasRef.current);
      sample.width = 1;
      sample.height = 1;
      syncRenderObject("renderer.mascot", false, 10, null, []);
    };
  }, [nativeStageMode, syncRender, loading, renderActive, layout, images, interactionEnabled, displayScale]);

  const isOpaqueAt = (canvas: HTMLCanvasElement, clientX: number, clientY: number): boolean => {
    if (nativeStageMode === "active") {
      return hitTestNativeMask(canvas.getBoundingClientRect(), clientX, clientY, nativeMaskRef.current).opaque;
    }
    return isCharacterPixel(canvas, clientX, clientY);
  };

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !interactionEnabled || !onZoomBy) return;
    const wheel = (event: WheelEvent) => {
      if (!event.deltaY || !isOpaqueAt(canvas, event.clientX, event.clientY)) return;
      event.preventDefault();
      event.stopPropagation();
      onZoomBy(event.deltaY * (event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? window.innerHeight : 1));
    };
    canvas.addEventListener("wheel", wheel, { passive: false });
    return () => canvas.removeEventListener("wheel", wheel);
  }, [nativeStageMode, loading, interactionEnabled, onZoomBy]);

  const updateHover = (hovered: boolean) => {
    if (isMouseOverMascotRef.current === hovered) return;
    isMouseOverMascotRef.current = hovered;
    onHoverChange?.(hovered);
  };
  const rubTrackerRef = useRef<{
    part: string | null;
    lastX: number;
    dir: number;
    reversals: number;
    windowStart: number;
    cooldownUntil: number;
  }>({
    part: null,
    lastX: 0,
    dir: 0,
    reversals: 0,
    windowStart: 0,
    cooldownUntil: 0,
  });
  const handlePointerLeave = () => updateHover(false);

  const handlePointerDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (!interactionEnabled || e.button !== 0 || !isOpaqueAt(e.currentTarget, e.clientX, e.clientY)) return;
    e.preventDefault();
    e.stopPropagation();
    e.currentTarget.setPointerCapture(e.pointerId);
    dragStateRef.current = {
      pointerId: e.pointerId,
      startScreenX: e.screenX,
      startScreenY: e.screenY,
      lastClientX: e.clientX,
      lastClientY: e.clientY,
      moved: false,
    };
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const hoveredNow = interactionEnabled && isOpaqueAt(e.currentTarget, e.clientX, e.clientY);
    updateHover(hoveredNow);
    const drag = dragStateRef.current;
    // Continuous gentle rub/pet gesture when hovering without dragging on head/cheek/hand
    if (!drag && hoveredNow && onPartClick) {
      const nowMs = Date.now();
      const tracker = rubTrackerRef.current;
      if (nowMs >= tracker.cooldownUntil) {
        let part: string | null = null;
        if (nativeStageMode === "active") {
          part = hitTestNativeMask(e.currentTarget.getBoundingClientRect(), e.clientX, e.clientY, nativeMaskRef.current).part;
        } else {
          const rect = e.currentTarget.getBoundingClientRect();
          const clickY = ((e.clientY - rect.top) / rect.height) * e.currentTarget.height;
          const layers = renderedLayersRef.current;
          if (layers.length > 0) {
            const ny = clickY / Math.max(e.currentTarget.height, 1);
            if (ny < 0.11) part = "head";
            else if (ny < 0.19) part = "cheek";
          }
        }
        if (part === "head" || part === "cheek" || part === "hand") {
          const dx = e.clientX - tracker.lastX;
          if (tracker.part !== part || nowMs - tracker.windowStart > 1400) {
            tracker.part = part;
            tracker.lastX = e.clientX;
            tracker.dir = 0;
            tracker.reversals = 0;
            tracker.windowStart = nowMs;
          } else if (Math.abs(dx) >= 12) {
            const nextDir = dx > 0 ? 1 : -1;
            if (tracker.dir !== 0 && nextDir !== tracker.dir) {
              tracker.reversals += 1;
            }
            tracker.dir = nextDir;
            tracker.lastX = e.clientX;
            if (tracker.reversals >= 3) {
              tracker.reversals = 0;
              tracker.cooldownUntil = nowMs + 2800;
              handlePartClickWithZones(`${part}:rub`);
            }
          }
        } else {
          tracker.part = null;
          tracker.reversals = 0;
        }
      }
    }
    if (!drag || drag.pointerId !== e.pointerId) return;
    if (!drag.moved && Math.hypot(e.screenX - drag.startScreenX, e.screenY - drag.startScreenY) <= 5) return;
    drag.moved = true;
    if (onDragBy) {
      onDragBy(e.clientX - drag.lastClientX, e.clientY - drag.lastClientY);
      drag.lastClientX = e.clientX;
      drag.lastClientY = e.clientY;
      if (nativeStageMode === "active") {
        window.requestAnimationFrame(() => {
          const target = canvasRef.current;
          const mask = nativeMaskRef.current;
          if (!target || !mask) return;
          const rect = target.getBoundingClientRect();
          if (rect.width <= 0 || rect.height <= 0) return;
          nativeLastRectRef.current = { left: rect.left, top: rect.top, width: rect.width, height: rect.height };
          void commandBus
            .syncNativeMascotStage({
              visible: renderActive,
              css_left: rect.left,
              css_top: rect.top,
              css_width: rect.width,
              css_height: rect.height,
              css_pixel_ratio: window.devicePixelRatio || 1,
              client_known_revision: mask.revision,
            })
            .catch(() => {});
        });
      }
      return;
    }
    // The OS owns motion and per-monitor DPI once the gesture exceeds click slop.
    if (e.currentTarget.hasPointerCapture(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId);
    dragStateRef.current = null;
    void getCurrentWindow().startDragging()
      .catch(error => console.warn("Mascot window drag unavailable:", error));
  };

  const handlePartClickWithZones = (partName: string) => {
    if (hitZones.length > 0) {
      const matched = hitZones.find(
        (z) => z.id === partName || z.name === partName,
      );
      if (matched) {
        if (matched.reaction_type === "dialogue" && matched.dialogue_keys.length > 0) {
          const text = matched.dialogue_keys[0];
          onDialogueTrigger?.(text);
          return;
        }
      }
    }
    onPartClick?.(partName);
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const drag = dragStateRef.current;
    dragStateRef.current = null;
    if (!drag || drag.pointerId !== e.pointerId) return;
    if (e.currentTarget.hasPointerCapture(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId);

    if (interactionEnabled && !drag.moved) {
      if (nativeStageMode === "active") {
        const hit = hitTestNativeMask(e.currentTarget.getBoundingClientRect(), e.clientX, e.clientY, nativeMaskRef.current);
        if (hit.opaque && hit.part) {
          handlePartClickWithZones(hit.part);
        }
        return;
      }
      triggerPartAtClientPoint(
        e.clientX,
        e.clientY,
        e.currentTarget,
        renderedLayersRef.current,
        images,
        offscreenCanvasRef.current,
        handlePartClickWithZones,
      );
    }
  };

  return (
    <div className="relative w-full h-full flex items-center justify-center pointer-events-none select-none">
      {loading ? (
        <div className="text-purple-400 animate-pulse text-sm">正在加载魔女魔法阵...✨</div>
      ) : error ? (
        error.includes("No skin configured") ? (
          <InteractiveSurface
            regionId="mascot_empty_crest"
            onPointerDown={(e) => {
              if (e.button === 0 && !(e.target as HTMLElement).closest("button")) {
                void getCurrentWindow().startDragging().catch(() => {});
              }
            }}
            className="pointer-events-auto mx-3 w-full max-w-[236px] cursor-grab active:cursor-grabbing rounded-2xl border border-[#c4a265]/55 bg-[#faf7f2]/[0.96] px-4 py-4 text-center text-[#261f1d] shadow-[0_14px_36px_rgba(35,31,39,0.22)]"
          >
            <img
              src={elainaPropHat}
              alt=""
              aria-hidden="true"
              className="mx-auto mb-2 h-10 w-10 object-contain opacity-90"
            />
            <div className="font-serif text-xs font-semibold text-[#261f1d]">
              尚未安装本地角色立绘
            </div>
            <p className="mt-1 text-[11px] leading-relaxed text-[#665b56]">
              可先体验《妮可冒险谭》剧场，或将立绘包放入 Characters/Elaina/Clothing/。
            </p>
            <div className="mt-3 flex items-center justify-center gap-2">
              <button
                type="button"
                onClick={() => void commandBus.openWindow(MANAGED_WINDOWS.theater).catch(() => {})}
                className="rounded-lg bg-[#3b66b8] px-3 py-1.5 text-[11px] font-semibold text-white transition hover:bg-[#2a4c8c]"
              >
                打开剧场
              </button>
              <button
                type="button"
                onClick={() => void commandBus.openWindow(MANAGED_WINDOWS.settings).catch(() => {})}
                className="rounded-lg border border-[#c4a265]/60 bg-[#f5f0e8] px-3 py-1.5 text-[11px] font-medium text-[#261f1d] transition hover:bg-[#ebe3d5]"
              >
                星相仪
              </button>
            </div>
          </InteractiveSurface>
        ) : (
          <div className="text-red-400 text-xs px-4 text-center">无法加载看板娘：{error}</div>
        )
      ) : (
        <canvas
          ref={canvasRef}
          data-no-drag
          data-character-canvas
          data-native-stage={nativeStageMode === "active" ? "d3d11" : "canvas2d"}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerCancel={() => {
            dragStateRef.current = null;
          }}
          onLostPointerCapture={() => { dragStateRef.current = null; }}
          onPointerEnter={event => updateHover(interactionEnabled && isOpaqueAt(event.currentTarget, event.clientX, event.clientY))}
          onPointerLeave={handlePointerLeave}
          className="w-full h-full max-w-full max-h-full bg-transparent cursor-grab active:cursor-grabbing touch-none pointer-events-auto"
        />
      )}
    </div>
  );
}
