// Render at the monitor's physical density, capped by the user's quality setting.
// The hard budget prevents scene zoom from allocating unbounded backing stores.
export const MAX_BACKING_PIXELS = 4 * 1024 * 1024;
export function canvasBackingSize(width: number, height: number, quality: number, deviceScale: number) {
  if (!Number.isFinite(width) || !Number.isFinite(height) || width <= 0 || height <= 0) return { width: 1, height: 1 };
  const ceiling = Number.isFinite(quality) ? Math.max(1, Math.min(3, quality)) : 2;
  const density = Math.min(ceiling, Number.isFinite(deviceScale) ? Math.max(1, deviceScale) : 1);
  const w = Math.min(width, 100_000) * density, h = Math.min(height, 100_000) * density;
  const ratio = Math.min(1, 4096 / w, 4096 / h, Math.sqrt(MAX_BACKING_PIXELS / (w * h)));
  return { width: Math.max(1, Math.floor(w * ratio)), height: Math.max(1, Math.floor(h * ratio)) };
}
