import type { Bounds, HitRegion } from "../../Service/commandBus";

const ALPHA_THRESHOLD = 30;

interface CachedAlphaMask {
  width: number;
  height: number;
  data: Uint8ClampedArray;
}

const alphaMaskCache = new WeakMap<HTMLCanvasElement, CachedAlphaMask>();

export function clearCachedAlphaMask(canvas: HTMLCanvasElement | null | undefined): void {
  if (canvas) alphaMaskCache.delete(canvas);
}

/** Test the rendered frame, including transforms and transparent holes. Fail closed. */
export function isCharacterPixel(canvas: HTMLCanvasElement, clientX: number, clientY: number): boolean {
  const rect = canvas.getBoundingClientRect();
  if (!rect.width || !rect.height || clientX < rect.left || clientY < rect.top
    || clientX >= rect.right || clientY >= rect.bottom) return false;
  const cached = alphaMaskCache.get(canvas);
  if (cached && cached.width > 0 && cached.height > 0) {
    const x = Math.min(cached.width - 1, Math.max(0, Math.floor(((clientX - rect.left) * cached.width) / rect.width)));
    const y = Math.min(cached.height - 1, Math.max(0, Math.floor(((clientY - rect.top) * cached.height) / rect.height)));
    return (cached.data[(y * cached.width + x) * 4 + 3] ?? 0) > ALPHA_THRESHOLD;
  }
  try {
    const x = Math.floor((clientX - rect.left) * canvas.width / rect.width);
    const y = Math.floor((clientY - rect.top) * canvas.height / rect.height);
    return (canvas.getContext("2d")?.getImageData(x, y, 1, 1).data[3] ?? 0) > ALPHA_THRESHOLD;
  } catch { return false; }
}

/** Merge equal opaque scanline runs; never bridge transparent holes with a bounding box. */
export function alphaRuns(data: Uint8ClampedArray, width: number, height: number): Bounds[] {
  const runs: Bounds[] = [];
  let previous: Bounds[] = [];
  let next: Bounds[] = [];
  for (let y = 0; y < height; y++) {
    next.length = 0;
    let previousIndex = 0;
    for (let x = 0; x < width;) {
      if (data[(y * width + x) * 4 + 3] <= ALPHA_THRESHOLD) { x++; continue; }
      const start = x++;
      while (x < width && data[(y * width + x) * 4 + 3] > ALPHA_THRESHOLD) x++;
      // Both rows are ordered by x, so matching runs needs one linear merge,
      // with no per-run string keys or per-row hash tables.
      while (previousIndex < previous.length && previous[previousIndex].x < start) previousIndex++;
      const candidate = previous[previousIndex];
      const matches = candidate?.x === start && candidate.width === x - start;
      const run = matches ? candidate : { x: start, y, width: x - start, height: 0 };
      if (!matches) runs.push(run);
      run.height++;
      next.push(run);
    }
    [previous, next] = [next, previous];
  }
  return runs;
}

export interface LayerAlphaRasterInput {
  canvas_width: number;
  canvas_height: number;
  layers: ReadonlyArray<{
    filename: string;
    x: number;
    y: number;
    width: number;
    height: number;
    z_index: number;
    visible?: boolean;
    opacity?: number;
  }>;
}

export interface CachedSilhouetteRuns {
  sampleWidth: number;
  sampleHeight: number;
  runs: Bounds[];
}

export function projectSilhouetteToHitRegions(
  silhouette: CachedSilhouetteRuns,
  rect: { left: number; top: number; width: number; height: number },
): HitRegion[] {
  if (silhouette.sampleWidth <= 0 || silhouette.sampleHeight <= 0 || rect.width <= 0 || rect.height <= 0) {
    return [];
  }
  const sx = rect.width / silhouette.sampleWidth;
  const sy = rect.height / silhouette.sampleHeight;
  return silhouette.runs.map((run, index) => ({
    id: `character_${index}`,
    behavior: "interactive",
    bounds: {
      x: rect.left + run.x * sx,
      y: rect.top + run.y * sy,
      width: run.width * sx,
      height: run.height * sy,
    },
  }));
}

/**
 * Rasterize the mascot alpha silhouette purely on a CPU-backed canvas from decoded
 * layer images, avoiding synchronous GPU->CPU getImageData() stalls on the display canvas.
 */
export function rasterizeLayerSilhouette(
  targetCanvas: HTMLCanvasElement,
  sample: HTMLCanvasElement,
  rectWidth: number,
  rectHeight: number,
  layout: LayerAlphaRasterInput,
  images: Record<string, HTMLImageElement>,
): CachedSilhouetteRuns | null {
  if (rectWidth <= 0 || rectHeight <= 0) return null;
  const sampleWidth = Math.max(1, Math.min(4096, Math.ceil(rectWidth)));
  const sampleHeight = Math.max(1, Math.min(4096, Math.ceil(rectHeight)));
  if (sample.width !== sampleWidth) sample.width = sampleWidth;
  if (sample.height !== sampleHeight) sample.height = sampleHeight;
  const ctx = sample.getContext("2d", { willReadFrequently: true });
  if (!ctx || !sample.width || !sample.height) return null;

  const visibleLayers = layout.layers
    .filter((layer) => layer.visible !== false && (layer.opacity ?? 1) > 0)
    .sort((a, b) => a.z_index - b.z_index);
  if (visibleLayers.length === 0) {
    alphaMaskCache.delete(targetCanvas);
    return { sampleWidth, sampleHeight, runs: [] };
  }

  const bounds = visibleLayers.reduce(
    (acc, layer) => ({
      minX: Math.min(acc.minX, layer.x),
      maxX: Math.max(acc.maxX, layer.x + layer.width),
      minY: Math.min(acc.minY, layer.y),
      maxY: Math.max(acc.maxY, layer.y + layer.height),
    }),
    { minX: Infinity, maxX: -Infinity, minY: Infinity, maxY: -Infinity },
  );
  const charW = bounds.maxX - bounds.minX;
  const charH = bounds.maxY - bounds.minY;
  const characterWidth = charW > 0 ? charW : layout.canvas_width;
  const characterHeight = charH > 0 ? charH : layout.canvas_height;
  const centerX = bounds.minX + characterWidth / 2;
  const centerY = bounds.minY + characterHeight / 2;
  const padding = 0.04;
  const scale = Math.min(
    (sampleWidth * (1.0 - padding)) / characterWidth,
    (sampleHeight * (1.0 - padding)) / characterHeight,
  );
  const offsetX = sampleWidth / 2 - centerX * scale;
  const offsetY = sampleHeight / 2 - centerY * scale;

  try {
    ctx.clearRect(0, 0, sampleWidth, sampleHeight);
    ctx.imageSmoothingEnabled = true;
    for (const layer of visibleLayers) {
      const img = images[layer.filename];
      if (!img) continue;
      ctx.globalAlpha = Math.max(0, Math.min(1, layer.opacity ?? 1));
      ctx.drawImage(
        img,
        offsetX + layer.x * scale,
        offsetY + layer.y * scale,
        layer.width * scale,
        layer.height * scale,
      );
    }
    ctx.globalAlpha = 1;
    const data = ctx.getImageData(0, 0, sampleWidth, sampleHeight).data;
    alphaMaskCache.set(targetCanvas, { width: sampleWidth, height: sampleHeight, data });
    const runs = alphaRuns(data, sampleWidth, sampleHeight);
    return { sampleWidth, sampleHeight, runs };
  } catch {
    return null;
  }
}

export function characterHitRegions(canvas: HTMLCanvasElement, sample: HTMLCanvasElement): HitRegion[] {
  const rect = canvas.getBoundingClientRect();
  if (rect.width <= 0 || rect.height <= 0) return [];
  // At most one sample per CSS pixel; source resolution is the upper bound.
  const width = Math.min(canvas.width, Math.ceil(rect.width));
  const height = Math.min(canvas.height, Math.ceil(rect.height));
  if (sample.width !== width) sample.width = width;
  if (sample.height !== height) sample.height = height;
  const ctx = sample.getContext("2d", { willReadFrequently: true });
  if (!ctx || !sample.width || !sample.height) return [];
  try {
    // Reusing the surface requires clearing the previous silhouette before draw.
    ctx.clearRect(0, 0, sample.width, sample.height);
    ctx.drawImage(canvas, 0, 0, sample.width, sample.height);
    const data = ctx.getImageData(0, 0, sample.width, sample.height).data;
    alphaMaskCache.set(canvas, { width: sample.width, height: sample.height, data });
    const runs = alphaRuns(data, sample.width, sample.height);
    const sx = rect.width / sample.width, sy = rect.height / sample.height;
    return runs.map((run, index) => ({ id: `character_${index}`, behavior: "interactive", bounds: {
      x: rect.left + run.x * sx, y: rect.top + run.y * sy, width: run.width * sx, height: run.height * sy,
    } }));
  } catch { return []; }
}
