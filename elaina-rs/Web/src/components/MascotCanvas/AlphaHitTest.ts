import type { Bounds, HitRegion } from "../../Service/commandBus";

const ALPHA_THRESHOLD = 30;

/** Test the rendered frame, including transforms and transparent holes. Fail closed. */
export function isCharacterPixel(canvas: HTMLCanvasElement, clientX: number, clientY: number): boolean {
  const rect = canvas.getBoundingClientRect();
  if (!rect.width || !rect.height || clientX < rect.left || clientY < rect.top
    || clientX >= rect.right || clientY >= rect.bottom) return false;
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
    const runs = alphaRuns(ctx.getImageData(0, 0, sample.width, sample.height).data, sample.width, sample.height);
    const sx = rect.width / sample.width, sy = rect.height / sample.height;
    return runs.map((run, index) => ({ id: `character_${index}`, behavior: "interactive", bounds: {
      x: rect.left + run.x * sx, y: rect.top + run.y * sy, width: run.width * sx, height: run.height * sy,
    } }));
  } catch { return []; }
}
