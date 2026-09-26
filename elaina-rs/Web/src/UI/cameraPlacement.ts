export interface CameraRect { left: number; top: number; width: number; height: number }
const right = (r: CameraRect) => r.left + r.width;
const bottom = (r: CameraRect) => r.top + r.height;
const clamp = (n: number, low: number, high: number) => Math.max(low, Math.min(n, high));

/** Work areas are already in WebView CSS coordinates, including mixed-DPI desktops. */
export function placeCameraPreview(anchor: CameraRect, areas: CameraRect[], aspect = 4 / 3): CameraRect {
  const cx = anchor.left + anchor.width / 2, cy = anchor.top + anchor.height / 2;
  const distance = (r: CameraRect) => (cx - clamp(cx, r.left, right(r))) ** 2 + (cy - clamp(cy, r.top, bottom(r))) ** 2;
  const chosen = [...areas].sort((a, b) => distance(a) - distance(b))[0];
  const area = { left: chosen.left + 8, top: chosen.top + 8, width: Math.max(1, chosen.width - 16), height: Math.max(1, chosen.height - 16) };
  const gap = 12, width = Math.min(320, area.width);
  const ratio = Number.isFinite(aspect) && aspect > 0 ? aspect : 4 / 3;
  const height = Math.min(314, width / ratio + 74, area.height);
  const below = clamp(bottom(anchor) + gap, area.top, bottom(area));
  const beside = clamp(right(anchor) + gap, area.left, right(area));
  const slots: CameraRect[] = [
    { ...area, height: clamp(anchor.top - gap, area.top, bottom(area)) - area.top },
    { ...area, top: below, height: bottom(area) - below },
    { ...area, width: clamp(anchor.left - gap, area.left, right(area)) - area.left },
    { ...area, left: beside, width: right(area) - beside },
  ];
  const slot = slots.find(s => s.width >= width && s.height >= height)
    ?? slots.filter(s => s.width >= Math.min(width, 160) && s.height >= 110).sort((a, b) => b.width * b.height - a.width * a.height)[0]
    ?? area;
  const w = Math.min(width, slot.width), h = Math.min(height, slot.height);
  return { left: clamp(right(anchor) - w, slot.left, right(slot) - w),
    top: clamp(anchor.top - gap - h, slot.top, bottom(slot) - h), width: w, height: h };
}
