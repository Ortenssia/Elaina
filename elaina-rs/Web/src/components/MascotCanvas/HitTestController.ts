import { isCharacterPixel } from "./AlphaHitTest";

export interface RenderedLayer {
  name: string;
  filename: string;
  dx: number;
  dy: number;
  dw: number;
  dh: number;
}

// Helper to read pixel alpha from source image using a persistent offscreen canvas
function getPixelAlpha(
  img: HTMLImageElement,
  lx: number,
  ly: number,
  dw: number,
  dh: number,
  offscreenCanvas: HTMLCanvasElement | null
): number {
  const rx = (lx / dw) * img.naturalWidth;
  const ry = (ly / dh) * img.naturalHeight;

  if (rx < 0 || rx >= img.naturalWidth || ry < 0 || ry >= img.naturalHeight) {
    return 0;
  }

  const canvas = offscreenCanvas || document.createElement("canvas");
  canvas.width = 1;
  canvas.height = 1;
  const ctx = canvas.getContext("2d");
  if (!ctx) return 0;

  ctx.clearRect(0, 0, 1, 1);
  ctx.drawImage(img, rx, ry, 1, 1, 0, 0, 1, 1);
  const data = ctx.getImageData(0, 0, 1, 1).data;
  return data[3];
}

function isLayerHit(
  img: HTMLImageElement,
  lx: number,
  ly: number,
  dw: number,
  dh: number,
  offscreenCanvas: HTMLCanvasElement | null
): boolean {
  try {
    return getPixelAlpha(img, lx, ly, dw, dh, offscreenCanvas) > 30;
  } catch {
    return false;
  }
}

function pickLayerAtPoint(
  clickX: number,
  clickY: number,
  renderedLayers: RenderedLayer[],
  images: Record<string, HTMLImageElement>,
  offscreenCanvas: HTMLCanvasElement | null
): string | null {
  for (const layer of renderedLayers) {
    if (clickX >= layer.dx && clickX <= layer.dx + layer.dw && clickY >= layer.dy && clickY <= layer.dy + layer.dh) {
      const img = images[layer.filename];
      if (!img) continue;

      const lx = clickX - layer.dx;
      const ly = clickY - layer.dy;
      if (isLayerHit(img, lx, ly, layer.dw, layer.dh, offscreenCanvas)) {
        return layer.name;
      }
    }
  }
  return null;
}

function semanticPartFromLayer(layerName: string): string {
  const name = layerName.toLowerCase().trim();
  if (name.includes("bottomwear") || name.includes("skirt") || name.includes("裙")) {
    return "skirt";
  }
  if (name.includes("legwear") || name.includes("thigh") || name.includes("leg") || name.includes("腿")) {
    return "thigh";
  }
  if (name.includes("footwear") || name.includes("shoe") || name.includes("foot") || name.includes("脚") || name.includes("鞋")) {
    return "foot";
  }
  if (name.includes("handwear") || name.includes("hand") || name.includes("arm") || name.includes("手")) {
    return "hand";
  }
  if (name.includes("topwear") || name.includes("neck") || name.includes("objects") || name.includes("badge") || name.includes("胸") || name.includes("衣")) {
    return "chest";
  }
  if (name.includes("face") || name.includes("cheek") || name.includes("mouth") || name.includes("nose") || name.includes("脸") || name.includes("嘴") || name.includes("颊")) {
    return "cheek";
  }
  if (
    name.includes("hair") ||
    name.includes("hat") ||
    name.includes("eye") ||
    name.includes("ear") ||
    name.includes("眉") ||
    name.includes("眼") ||
    name.includes("头") ||
    name.includes("帽")
  ) {
    return "head";
  }
  return name;
}

function semanticPartFromPoint(clickX: number, clickY: number, renderedLayers: RenderedLayer[]): string | null {
  if (renderedLayers.length === 0) return null;

  const bounds = renderedLayers.reduce(
    (acc, layer) => ({
      left: Math.min(acc.left, layer.dx),
      top: Math.min(acc.top, layer.dy),
      right: Math.max(acc.right, layer.dx + layer.dw),
      bottom: Math.max(acc.bottom, layer.dy + layer.dh),
    }),
    { left: Number.POSITIVE_INFINITY, top: Number.POSITIVE_INFINITY, right: 0, bottom: 0 }
  );
  const width = bounds.right - bounds.left;
  const height = bounds.bottom - bounds.top;
  if (width <= 0 || height <= 0) return null;
  if (clickX < bounds.left || clickX > bounds.right || clickY < bounds.top || clickY > bounds.bottom) return null;

  const nx = (clickX - bounds.left) / width;
  const ny = (clickY - bounds.top) / height;

  if (ny < 0.11) return "head";
  if (ny < 0.19) return "cheek";
  if (ny >= 0.20 && ny < 0.56 && (nx < 0.23 || nx > 0.77)) return "hand";
  if (ny < 0.33) return "chest";
  if (ny < 0.56) return "skirt";
  if (ny < 0.85) return "thigh";
  return "foot";
}

export function triggerPartAtClientPoint(
  clientX: number,
  clientY: number,
  canvas: HTMLCanvasElement,
  renderedLayers: RenderedLayer[],
  images: Record<string, HTMLImageElement>,
  offscreenCanvas: HTMLCanvasElement | null,
  onPartClick?: (part: string) => void
) {
  if (!isCharacterPixel(canvas, clientX, clientY)) return;
  const rect = canvas.getBoundingClientRect();
  const clickX = ((clientX - rect.left) / rect.width) * canvas.width;
  const clickY = ((clientY - rect.top) / rect.height) * canvas.height;
  const hitPart = pickLayerAtPoint(clickX, clickY, renderedLayers, images, offscreenCanvas);
  const fallbackPart = semanticPartFromPoint(clickX, clickY, renderedLayers);
  if (!onPartClick) return;

  if (hitPart) {
    const semantic = semanticPartFromLayer(hitPart);
    const knownZones = ["head", "cheek", "chest", "skirt", "thigh", "hand", "foot"];
    onPartClick(knownZones.includes(semantic) ? semantic : (fallbackPart ?? semantic));
    return;
  }
  if (fallbackPart) {
    onPartClick(fallbackPart);
  }
}
