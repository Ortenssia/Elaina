export interface JourneyRect {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** Place the reader in the free space beside (or above/below) the character. */
export function placeJourney(
  mascot: JourneyRect,
  viewport: { width: number; height: number },
  open: boolean,
): JourneyRect {
  const margin = 12;
  const gap = 16;
  const top = Math.min(72, viewport.height * .12);
  const bottom = Math.max(top + 60, viewport.height - 88);
  const right = Math.max(margin, viewport.width - margin);
  const clamp = (n: number, min: number, max: number) => Math.max(min, Math.min(n, max));
  const available: JourneyRect[] = [
    { left: margin, top, width: clamp(mascot.left - gap, margin, right) - margin, height: bottom - top },
    { left: clamp(mascot.left + mascot.width + gap, margin, right), top,
      width: right - clamp(mascot.left + mascot.width + gap, margin, right), height: bottom - top },
    { left: margin, top, width: right - margin, height: clamp(mascot.top - gap, top, bottom) - top },
    { left: margin, top: clamp(mascot.top + mascot.height + gap, top, bottom), width: right - margin,
      height: bottom - clamp(mascot.top + mascot.height + gap, top, bottom) },
  ];
  const desiredWidth = open ? 348 : 216;
  const desiredHeight = open ? 480 : 60;
  // Prefer a readable column; a short strip is useful only for the reminder.
  const score = (rect: JourneyRect) => {
    const area = Math.min(rect.width, desiredWidth) * Math.min(rect.height, desiredHeight);
    return area * (rect.width >= (open ? 240 : 180) && rect.height >= (open ? 240 : 60) ? 2 : 1);
  };
  const free = available.reduce((best, rect) => score(rect) > score(best) ? rect : best);
  const area = free.width >= 120 && free.height >= 60
    ? free
    : { left: margin, top, width: right - margin, height: bottom - top };
  const width = Math.min(desiredWidth, area.width);
  const height = Math.min(desiredHeight, area.height);
  return {
    left: clamp(mascot.left - gap - width, area.left, area.left + area.width - width),
    top: clamp(mascot.top + 24, area.top, area.top + area.height - height),
    width,
    height,
  };
}
