import { useEffect, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { PhysicalPosition } from "@tauri-apps/api/dpi";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { commandBus, type HitZoneDescriptor } from "../Service/commandBus";
import { MascotLayout, drawMoodOverlays, drawProceduralMouth, drawRestingMouth } from "./MascotCanvas/MascotDrawing";
import { useMascotMotion } from "./MascotCanvas/MotionController";
import { RenderedLayer, triggerPartAtClientPoint } from "./MascotCanvas/HitTestController";
import { syncRenderObject } from "../Renderer/RenderObjectSync";
import type { MouthSignal } from "../Service/mouthSignal";

const CLOSED_MOUTH_SIGNAL: MouthSignal = Object.freeze({ read: () => 0 });

interface MascotCanvasProps {
  mouthSignal?: MouthSignal;
  mood?: string; // e.g. "Normal", "Happy", "Teasing", "Sulking", "Angry", "Proud", "Sad", "Depressed"
  motionGroup?: string; // "Idle", "Tap", "Flick"
  renderScale?: number;
  onDialogueTrigger?: (text: string) => void;
  onPartClick?: (partName: string) => void;
  onHoverChange?: (hovered: boolean) => void;
}

const HEAD_KEYWORDS = [
  "face", "eyebrow", "eyelash", "irides", "eyewhite", "eyewear",
  "ears", "nose", "mouth", "cheek", "blush", "眼", "眉", "嘴", "鼻", "脸", "耳"
];

const BODY_KEYWORDS = [
  "neck", "topwear", "bottomwear", "legwear", "footwear",
  "handwear", "objects", "body", "torso", "arm", "hand", "leg",
  "脖", "颈", "衣", "裙", "腿", "脚", "鞋", "手", "身体"
];

export default function MascotCanvas({ mouthSignal = CLOSED_MOUTH_SIGNAL, mood = "Normal", motionGroup = "Idle", renderScale = 2, onDialogueTrigger, onPartClick, onHoverChange }: MascotCanvasProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const offscreenCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const [layout, setLayout] = useState<MascotLayout | null>(null);
  const [images, setImages] = useState<Record<string, HTMLImageElement>>({});
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [hitZones, setHitZones] = useState<HitZoneDescriptor[]>([]);

  const { updateMotion, isMouseOverMascotRef } = useMascotMotion(mouthSignal, mood, motionGroup);

  // The animation effect reads mood from this ref so prop changes do not
  // tear down and relaunch the RAF loop on every parent render.
  const moodRef = useRef(mood);
  moodRef.current = mood;

  // Ref to track drawn coordinates of each layer for hit testing
  const renderedLayersRef = useRef<RenderedLayer[]>([]);
  const dragStateRef = useRef<{
    pointerId: number;
    startScreenX: number;
    startScreenY: number;
    startWindowX: number;
    startWindowY: number;
    scaleFactor: number;
    moved: boolean;
  } | null>(null);

  // Load layout from Rust backend on mount.
  // The backend may still be bootstrapping when this component first
  // mounts behind the loading screen — retry with backoff.
  useEffect(() => {
    let disposed = false;

    const loadLayout = async () => {
      for (let attempt = 0; attempt < 10; attempt++) {
        try {
          const data = await commandBus.loadMascotLayout<MascotLayout>();
          if (!disposed) setLayout(data);
          return;
        } catch (err) {
          if (attempt < 9) {
            await new Promise((r) => window.setTimeout(r, 1500));
          } else {
            if (!disposed) {
              console.error("Failed to load mascot layout:", err);
              setError(String(err));
              setLayout(null);
              setLoading(false);
            }
          }
        }
      }
    };

    void loadLayout();

    commandBus.getHitZones()
      .then((zones) => { if (!disposed) setHitZones(zones); })
      .catch(() => {});

    return () => { disposed = true; };
  }, []);

  // Pre-load all image layers
  useEffect(() => {
    if (!layout) return;

    let loadedCount = 0;
    const loadedImages: Record<string, HTMLImageElement> = {};
    const layers = layout.layers;

    if (layers.length === 0) {
      setLoading(false);
      return;
    }

    layers.forEach((layer) => {
      const img = new Image();
      img.crossOrigin = "anonymous";
      let fullPath = `${layout.cache_dir}/${layer.filename}`;
      if (fullPath.startsWith("//?/")) {
        fullPath = fullPath.substring(4);
      } else if (fullPath.startsWith("\\\\?\\")) {
        fullPath = fullPath.substring(4);
      }
      fullPath = fullPath.replace(/\\/g, "/");
      img.src = convertFileSrc(fullPath);
      img.onload = () => {
        loadedCount++;
        loadedImages[layer.filename] = img;
        if (loadedCount === layers.length) {
          setImages(loadedImages);
          setLoading(false);
        }
      };
      img.onerror = (e) => {
        console.error(`Failed to load image: ${fullPath}`, e);
        loadedCount++;
        if (loadedCount === layers.length) {
          setImages(loadedImages);
          if (Object.keys(loadedImages).length === 0) {
            setError(`所有图层图片加载失败，请检查 Tauri 资源访问权限。最后尝试路径: ${fullPath}`);
          }
          setLoading(false);
        }
      };
    });
  }, [layout]);

  // Cache the canvas content rect. Reading getBoundingClientRect() inside the
  // RAF loop forces a synchronous layout (reflow) every frame.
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
  }, [loading]);

  // Main rendering loop
  useEffect(() => {
    if (loading || !layout || Object.keys(images).length === 0) return;

    let animId: number;
    const canvas = canvasRef.current;
    if (!canvas) return;

    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.imageSmoothingEnabled = true;
    ctx.imageSmoothingQuality = "medium";

    // PSD layers are stored back-to-front. Depth is for parallax only and must
    // never replace the authored layer stack.
    const visibleLayers = layout.layers.filter((layer) => layer.visible !== false);
    const sortedLayers = [...visibleLayers].sort((a, b) => a.z_index - b.z_index);

    let faceDepth = 0.3568;
    let bodyDepth = 0.55;
    for (const l of visibleLayers) {
      if (l.name.toLowerCase().includes("face") || l.name.includes("脸")) {
        faceDepth = l.depth;
        break;
      }
    }
    for (const l of visibleLayers) {
      if (l.name.toLowerCase().includes("topwear") || l.name.includes("衣")) {
        bodyDepth = l.depth;
        break;
      }
    }

    const preparedLayers = sortedLayers.map((layer) => {
      const nameLower = layer.name.toLowerCase().trim();
      const isHair = nameLower.includes("hair") || nameLower.includes("发") || nameLower.includes("髪");
      const isHeadKeyword = HEAD_KEYWORDS.some((keyword) => nameLower.includes(keyword));
      const isBodyLayer = BODY_KEYWORDS.some((keyword) => nameLower.includes(keyword));
      return {
        layer,
        isHair,
        isFrontHair: nameLower.includes("front hair") || nameLower.includes("fronthair") || nameLower.includes("前发"),
        isBodyLayer,
        isHeadLayer: isHeadKeyword || isHair,
        isMouth: nameLower.includes("mouth") || nameLower.includes("嘴"),
        isEyebrow: nameLower.includes("eyebrow") || nameLower.includes("眉"),
        isIris: nameLower.includes("irides") || nameLower.includes("iris") || nameLower.includes("瞳"),
        isLeft: nameLower.endsWith("-l") || nameLower.endsWith("_l") || nameLower.includes("左"),
        isEye:
          (nameLower.includes("eyelash")
            || nameLower.includes("irides")
            || nameLower.includes("eyewhite")
            || nameLower.includes("眼"))
          && !nameLower.includes("eyebrow"),
        isExactFace: nameLower === "face" || nameLower === "脸",
        isFaceCandidate:
          (nameLower.includes("face") || nameLower.includes("脸"))
          && !nameLower.includes("shadow")
          && !nameLower.includes("eyebrow")
          && !nameLower.includes("eyelash"),
        shiftDepth: isHair ? layer.depth : isHeadKeyword ? faceDepth : bodyDepth,
        opacity: Math.max(0, Math.min(1, layer.opacity ?? 1)),
        blendMode: canvasBlendMode(layer.blend_mode),
      };
    });
    const faceLayer = preparedLayers.find((prepared) => prepared.isExactFace)?.layer;
    const faceHeight = faceLayer?.height ?? 140;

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

    let lastPaintAt = 0;
    const render = (frameTime: number) => {
      const motion = updateMotion();
      if (!motion.highFrequency && frameTime - lastPaintAt < 1000 / 30) {
        animId = requestAnimationFrame(render);
        return;
      }
      lastPaintAt = frameTime;

      const now = Date.now() / 1000;
      const mood = moodRef.current;

      const rect = canvasRectRef.current ?? canvas.getBoundingClientRect();
      const dpr = Math.min(3, Math.max(2, renderScale));
      const displayWidth = Math.floor(rect.width * dpr);
      const displayHeight = Math.floor(rect.height * dpr);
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
      const maxShiftX = 8.0;
      const maxShiftY = 5.0;

      let faceBounds: [number, number, number, number] | null = null;
      let mouthBounds: [number, number, number, number] | null = null;

      // Clear layers info ref
      renderedLayersRef.current = [];

      preparedLayers.forEach((prepared) => {
        const {
          layer,
          isHair,
          isFrontHair,
          isBodyLayer,
          isHeadLayer,
          isMouth,
          isEyebrow,
          isIris,
          isLeft,
          isEye,
          isExactFace,
          isFaceCandidate,
          shiftDepth,
          opacity,
          blendMode,
        } = prepared;
        const img = images[layer.filename];
        if (!img) return;

        const shiftX = (focusDepth - shiftDepth) * maxShiftX * (motion.tilt.x / 30.0);
        const shiftY = (focusDepth - shiftDepth) * maxShiftY * (motion.tilt.y / 30.0);

        let dx = offsetX + (layer.x + shiftX) * scale;
        let dy = offsetY + (layer.y + shiftY) * scale;
        let dw = layer.width * scale;
        let dh = layer.height * scale;

        if (isHeadLayer) {
          dx += motion.headX * scale;
          dy += (motion.breathOffset * 0.55 + motion.headY) * scale;
        } else {
          if (isBodyLayer) {
            const originalH = dh;
            dh = dh * (1.0 + motion.breathExpand * 0.006);
            dy -= (dh - originalH) * 0.42;
          }
          dy += (motion.breathOffset * 0.22 + motion.bodyY) * scale;
        }

        if (isExactFace) {
          faceBounds = [dx, dy, dw, dh];
        } else if (!faceBounds && isFaceCandidate) {
          faceBounds = [dx, dy, dw, dh];
        }

        if (isEyebrow) {
          dy += (isLeft ? motion.expression.browLeftY : motion.expression.browRightY) * faceHeight * scale;
        }

        if (isEye) {
          const centerY = dy + dh / 2;
          dh *= motion.blinkScaleY * (isLeft ? motion.expression.eyeLeftOpen : motion.expression.eyeRightOpen);
          dy = centerY - dh / 2;
          if (isIris) {
            dx += motion.gaze.x * Math.min(dw * 0.075, 2.2 * scale);
            dy += motion.gaze.y * Math.min(dh * 0.07, 1.2 * scale);
          }
        }

        if (isMouth) {
          const baseScaleW = 1.0 + 0.15 * motion.mouthVisual;
          const baseScaleH = 1.0 + 0.45 * motion.mouthVisual;
          const originalW = dw;
          const originalH = dh;
          dw = Math.max(dw * baseScaleW, 4.0 * scale);
          dh = Math.max(dh * baseScaleH, 1.2 * scale);
          dx -= (dw - originalW) / 2.0;
          dy -= (dh - originalH) / 2.0;
          mouthBounds = [dx, dy, dw, dh];
        }

        renderedLayersRef.current.push({ name: layer.name, filename: layer.filename, dx, dy, dw, dh });

        ctx.save();
        ctx.globalAlpha = opacity;
        ctx.globalCompositeOperation = blendMode;
        if (isHair) {
          const headSway = -motion.tilt.x * (isFrontHair ? 0.0005 : 0.0008);
          const motionSway = -motion.headX * (isFrontHair ? 0.002 : 0.003);
          const shx = (isFrontHair ? 0.009 : 0.015) * Math.sin(now * (isFrontHair ? 1.6 : 1.25)) + headSway + motionSway;
          const anchorX = dx + dw / 2;
          const anchorY = dy;
          ctx.translate(anchorX, anchorY);
          ctx.transform(1, 0, shx, 1, 0, 0); // shear X
          ctx.translate(-anchorX, -anchorY);
        }
        if (isEyebrow) {
          const tilt = isLeft ? motion.expression.browLeftTilt : motion.expression.browRightTilt;
          ctx.translate(dx + dw / 2, dy + dh / 2);
          ctx.rotate(tilt);
          ctx.translate(-(dx + dw / 2), -(dy + dh / 2));
        }

        if (isMouth) {
          const openVal = motion.mouthVisual;
          if (openVal < 0.15) {
            ctx.save();
            ctx.globalAlpha = opacity * (1.0 - openVal / 0.15) * (1 - motion.expression.mouthMix);
            ctx.drawImage(img, dx, dy, dw, dh);
            ctx.restore();
          }
          if (openVal < 0.15 && motion.expression.mouthMix > 0.01) {
            ctx.save();
            ctx.globalAlpha = opacity * (1.0 - openVal / 0.15) * motion.expression.mouthMix;
            drawRestingMouth(ctx, mouthBounds ?? [dx, dy, dw, dh], faceBounds, motion.expression);
            ctx.restore();
          }
          if (openVal > 0.05) {
            ctx.save();
            ctx.globalAlpha = opacity * (openVal < 0.15 ? (openVal - 0.05) / 0.10 : 1.0);
            drawProceduralMouth(ctx, mouthBounds ?? [dx, dy, dw, dh], faceBounds, openVal, mood);
            ctx.restore();
          }
        } else {
          ctx.drawImage(img, dx, dy, dw, dh);
          if (isIris && motion.blinkScaleY < 0.6) {
            const closed = Math.min(1, (0.6 - motion.blinkScaleY) / 0.4);
            const eyeCenterX = dx + dw / 2;
            const eyeCenterY = dy + dh / 2;
            const halfWidth = dw * 0.8;
            ctx.strokeStyle = `rgba(88, 62, 82, ${closed * 0.85})`;
            ctx.lineWidth = Math.max(1, faceHeight * scale * 0.009);
            ctx.lineCap = "round";
            ctx.beginPath();
            ctx.moveTo(eyeCenterX - halfWidth, eyeCenterY);
            ctx.quadraticCurveTo(eyeCenterX, eyeCenterY + faceHeight * scale * 0.012, eyeCenterX + halfWidth, eyeCenterY);
            ctx.stroke();
          }
        }
        ctx.restore();
      });
      renderedLayersRef.current.reverse();

      if (faceBounds !== null) {
        drawMoodOverlays(ctx, faceBounds[0], faceBounds[1], faceBounds[2], faceBounds[3], mouthBounds, mood, layout.effects ?? null);
      }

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

    return () => cancelAnimationFrame(animId);
  }, [loading, images, layout, renderScale, updateMotion]);

  // Sync mascot bounds and hit regions to backend compositor
  useEffect(() => {
    if (loading || !layout || Object.keys(images).length === 0) return;

    const syncInterval = setInterval(() => {
      const canvas = canvasRef.current;
      if (!canvas) return;

      const rect = canvas.getBoundingClientRect();
      const bounds = {
        x: rect.left,
        y: rect.top,
        width: rect.width,
        height: rect.height,
      };

      const hitRegions = renderedLayersRef.current.map((layer) => {
        const x = rect.left + (layer.dx / canvas.width) * rect.width;
        const y = rect.top + (layer.dy / canvas.height) * rect.height;
        const width = (layer.dw / canvas.width) * rect.width;
        const height = (layer.dh / canvas.height) * rect.height;

        return {
          id: layer.name,
          bounds: { x, y, width, height },
          behavior: "interactive" as const,
        };
      });

      syncRenderObject("renderer.mascot", true, 10, bounds, hitRegions);
    }, 250);

    return () => {
      clearInterval(syncInterval);
      syncRenderObject("renderer.mascot", false, 10, null, []);
    };
  }, [loading, layout, images]);

  const handlePointerEnter = () => {
    isMouseOverMascotRef.current = true;
    onHoverChange?.(true);
  };

  const handlePointerLeave = () => {
    isMouseOverMascotRef.current = false;
    onHoverChange?.(false);
  };

  const handlePointerDown = async (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (e.button !== 0) return;
    // React synthetic events clear `currentTarget` to null once propagation ends.
    // The awaits below yield the microtask, so we must read the node first.
    const canvas = e.currentTarget;
    const appWindow = getCurrentWindow();
    const pos = await appWindow.outerPosition();
    const scaleFactor = await appWindow.scaleFactor();
    if (!canvas) return;
    canvas.setPointerCapture(e.pointerId);
    dragStateRef.current = {
      pointerId: e.pointerId,
      startScreenX: e.screenX,
      startScreenY: e.screenY,
      startWindowX: pos.x,
      startWindowY: pos.y,
      scaleFactor,
      moved: false,
    };
  };

  const handlePointerMove = async (e: React.PointerEvent<HTMLCanvasElement>) => {
    const drag = dragStateRef.current;
    if (!drag || drag.pointerId !== e.pointerId) return;

    const dx = e.screenX - drag.startScreenX;
    const dy = e.screenY - drag.startScreenY;
    if (!drag.moved && Math.hypot(dx, dy) <= 5) return;

    drag.moved = true;
    await getCurrentWindow().setPosition(new PhysicalPosition(
      Math.round(drag.startWindowX + dx * drag.scaleFactor),
      Math.round(drag.startWindowY + dy * drag.scaleFactor),
    ));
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
    e.currentTarget.releasePointerCapture(e.pointerId);

    if (!drag.moved) {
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
        <div className="text-red-400 text-xs px-4 text-center">无法加载看板娘：{error}</div>
      ) : (
        <canvas
          ref={canvasRef}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerCancel={() => {
            dragStateRef.current = null;
          }}
          onPointerEnter={handlePointerEnter}
          onPointerLeave={handlePointerLeave}
          className="w-full h-full max-w-full max-h-full bg-transparent cursor-pointer pointer-events-auto"
        />
      )}
    </div>
  );
}
