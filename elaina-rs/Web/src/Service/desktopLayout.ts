import { availableMonitors, currentMonitor, getCurrentWindow } from "@tauri-apps/api/window";
import { commandBus } from "./commandBus";

export const DESKTOP_LAYOUT_KEY = "elaina_desktop_layout";
export const COMPANION_MONITOR_KEY = "elaina_companion_monitor";

export interface VisibleArea {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface DesktopGeometry {
  x: number;
  y: number;
  width: number;
  height: number;
  scale: number;
}

export interface RememberedCompanionMonitor {
  name: string | null;
  x: number;
  y: number;
}

export interface CompanionMonitorInfo {
  name: string | null;
  x: number;
  y: number;
  width: number;
  height: number;
  work_x: number;
  work_y: number;
  work_width: number;
  work_height: number;
  scale_factor: number;
}

export interface CompanionMonitorMigrationResult {
  moved: boolean;
  monitor: CompanionMonitorInfo;
  monitorCount: number;
  cssWidth: number;
  cssHeight: number;
  dpr: number;
}

let changing = false;
export const desktopGeometryChanging = () => changing;

/**
 * Single-monitor native-DPI architecture: `main` never spans mixed-DPI monitors as one
 * giant unmaximized surface. Legacy callers checking `isDesktopLayoutSurface()` treat the
 * current maximized native-DPI monitor as the single visible area.
 */
export const isDesktopLayoutSurface = () => false;

export function layoutVisibleAreas(width: number, height: number): VisibleArea[] {
  return [{ x: 0, y: 0, width, height }];
}

export function rebaseDesktopScene(
  before: DesktopGeometry,
  after: DesktopGeometry,
  position: { x: number; y: number },
  zoom: number,
) {
  const safeBeforeScale = Number.isFinite(before.scale) && before.scale > 0 ? before.scale : 1;
  const safeAfterScale = Number.isFinite(after.scale) && after.scale > 0 ? after.scale : 1;
  const ratio = safeBeforeScale / safeAfterScale;
  return {
    zoom: zoom * ratio,
    position: {
      x: (before.x - after.x) / safeAfterScale + (before.width + position.x) * ratio - after.width,
      y: (before.y - after.y) / safeAfterScale + (before.height + position.y) * ratio - after.height,
    },
  };
}

export function readRememberedMonitor(): RememberedCompanionMonitor | null {
  try {
    const raw = JSON.parse(localStorage.getItem(COMPANION_MONITOR_KEY) ?? "null");
    if (
      raw
      && typeof raw === "object"
      && Number.isFinite(raw.x)
      && Number.isFinite(raw.y)
    ) {
      return {
        name: typeof raw.name === "string" && raw.name.length > 0 ? raw.name : null,
        x: Math.round(raw.x),
        y: Math.round(raw.y),
      };
    }
  } catch {
    // Corrupted storage falls back cleanly to current/primary monitor.
  }
  return null;
}

export function saveRememberedMonitor(monitor: { name?: string | null; x: number; y: number }) {
  try {
    localStorage.setItem(
      COMPANION_MONITOR_KEY,
      JSON.stringify({
        name: monitor.name ?? null,
        x: Math.round(monitor.x),
        y: Math.round(monitor.y),
      }),
    );
    // Retire legacy multi-monitor giant-surface flag once single-monitor native-DPI takes over.
    localStorage.removeItem(DESKTOP_LAYOUT_KEY);
  } catch {
    // Optional preference.
  }
}

export async function getMonitorCount(): Promise<number> {
  try {
    const monitors = await availableMonitors();
    return monitors.length;
  } catch {
    return 1;
  }
}

/**
 * Given a global physical cursor coordinate `(screenX, screenY)` from Win32 `GetCursorPos`,
 * returns the adjacent monitor info if the cursor has crossed at least `marginPx` physical
 * pixels into a monitor different from `main`'s current monitor; otherwise returns `null`.
 */
export async function findAdjacentMonitorForCursor(
  screenX: number,
  screenY: number,
  marginPx = 24,
): Promise<CompanionMonitorInfo | null> {
  try {
    const [monitors, cur] = await Promise.all([availableMonitors(), currentMonitor()]);
    if (monitors.length <= 1) return null;
    const target = monitors.find((m) => {
      const left = m.position.x;
      const top = m.position.y;
      const right = left + m.size.width;
      const bottom = top + m.size.height;
      return screenX >= left && screenX < right && screenY >= top && screenY < bottom;
    });
    if (!target) return null;

    if (cur) {
      const sameName = Boolean(cur.name && target.name && cur.name === target.name);
      const sameRect =
        cur.position.x === target.position.x
        && cur.position.y === target.position.y
        && cur.size.width === target.size.width
        && cur.size.height === target.size.height;
      if (sameName || sameRect) return null;
    }

    const left = target.position.x;
    const top = target.position.y;
    const right = left + target.size.width;
    const bottom = top + target.size.height;
    const insetX = Math.min(screenX - left, right - 1 - screenX);
    const insetY = Math.min(screenY - top, bottom - 1 - screenY);
    if (insetX < marginPx && insetY < marginPx) {
      return null;
    }

    return {
      name: target.name ?? null,
      x: target.position.x,
      y: target.position.y,
      width: target.size.width,
      height: target.size.height,
      work_x: target.workArea.position.x,
      work_y: target.workArea.position.y,
      work_width: target.workArea.size.width,
      work_height: target.workArea.size.height,
      scale_factor:
        Number.isFinite(target.scaleFactor) && target.scaleFactor > 0 ? target.scaleFactor : 1,
    };
  } catch {
    return null;
  }
}

async function waitForViewportSettle(target: CompanionMonitorInfo, timeoutMs = 420) {
  const deadline = performance.now() + timeoutMs;
  const expectedDpr =
    Number.isFinite(target.scale_factor) && target.scale_factor > 0 ? target.scale_factor : 1;
  const expectedCssW = target.work_width / expectedDpr;
  const expectedCssH = target.work_height / expectedDpr;
  const fullCssW = target.width / expectedDpr;
  const fullCssH = target.height / expectedDpr;

  while (performance.now() < deadline) {
    const dpr = Number.isFinite(window.devicePixelRatio) && window.devicePixelRatio > 0
      ? window.devicePixelRatio
      : expectedDpr;
    const w = window.innerWidth || 0;
    const h = window.innerHeight || 0;
    const dprMatched = Math.abs(dpr - expectedDpr) <= 0.08;
    const sizeMatched =
      (Math.abs(w - expectedCssW) <= 28 && Math.abs(h - expectedCssH) <= 48)
      || (Math.abs(w - fullCssW) <= 28 && Math.abs(h - fullCssH) <= 48);
    if (dprMatched && sizeMatched) {
      break;
    }
    await new Promise((resolve) => window.setTimeout(resolve, 25));
  }
  await new Promise((resolve) => window.requestAnimationFrame(() => resolve(undefined)));
}

let activeMigration: Promise<CompanionMonitorMigrationResult> | null = null;

/**
 * Atomically migrates the single-monitor companion `main` window onto a target monitor
 * at that monitor's native DPI (unmaximize -> stage inside target monitor -> maximize),
 * persists the monitor choice, waits for WebView2 DPR/viewport settlement, and emits
 * `elaina-desktop-geometry-settled`.
 */
export function migrateCompanionToMonitor(request: {
  monitorName?: string | null;
  screenX?: number;
  screenY?: number;
  originX?: number;
  originY?: number;
  cycleNext?: boolean;
  maximize?: boolean;
}): Promise<CompanionMonitorMigrationResult> {
  if (activeMigration) return activeMigration;
  activeMigration = performMonitorMigration(request).finally(() => {
    activeMigration = null;
  });
  return activeMigration;
}

async function performMonitorMigration(request: {
  monitorName?: string | null;
  screenX?: number;
  screenY?: number;
  originX?: number;
  originY?: number;
  cycleNext?: boolean;
  maximize?: boolean;
}): Promise<CompanionMonitorMigrationResult> {
  changing = true;
  try {
    const reply = await commandBus.migrateCompanionToMonitor({
      ...(request.monitorName ? { monitor_name: request.monitorName } : {}),
      ...(request.screenX !== undefined ? { screen_x: Math.round(request.screenX) } : {}),
      ...(request.screenY !== undefined ? { screen_y: Math.round(request.screenY) } : {}),
      ...(request.originX !== undefined ? { origin_x: Math.round(request.originX) } : {}),
      ...(request.originY !== undefined ? { origin_y: Math.round(request.originY) } : {}),
      ...(request.cycleNext ? { cycle_next: true } : {}),
      maximize: request.maximize ?? true,
    });
    if (reply.moved) {
      await waitForViewportSettle(reply.monitor);
    }
    saveRememberedMonitor(reply.monitor);
    const dpr = Number.isFinite(window.devicePixelRatio) && window.devicePixelRatio > 0
      ? window.devicePixelRatio
      : reply.monitor.scale_factor;
    return {
      moved: reply.moved,
      monitor: reply.monitor,
      monitorCount: reply.monitor_count,
      cssWidth: Math.max(window.innerWidth || 0, 1),
      cssHeight: Math.max(window.innerHeight || 0, 1),
      dpr,
    };
  } finally {
    changing = false;
    window.dispatchEvent(new Event("elaina-desktop-geometry-settled"));
  }
}

export async function switchToNextMonitor(): Promise<CompanionMonitorMigrationResult> {
  return migrateCompanionToMonitor({ cycleNext: true, maximize: true });
}

export async function restoreRememberedMonitor(): Promise<CompanionMonitorMigrationResult | null> {
  const saved = readRememberedMonitor();
  if (!saved) {
    try {
      const cur = await currentMonitor();
      if (cur) {
        saveRememberedMonitor({
          name: cur.name ?? null,
          x: cur.position.x,
          y: cur.position.y,
        });
      }
    } catch {
      // Non-fatal in headless fixtures.
    }
    return null;
  }
  try {
    return await migrateCompanionToMonitor({
      monitorName: saved.name,
      originX: saved.x,
      originY: saved.y,
      maximize: true,
    });
  } catch {
    return null;
  }
}

/**
 * Ensures the companion window is cleanly maximized on its current native-DPI monitor
 * (never stretching one WebView across mixed-DPI displays) and returns before/after
 * geometry for layout mode entry.
 */
export async function ensureCurrentMonitorDesktop(): Promise<{
  before: DesktopGeometry;
  after: DesktopGeometry;
}> {
  changing = true;
  const appWindow = getCurrentWindow();
  const readGeometry = async (): Promise<DesktopGeometry> => {
    const [position, scale] = await Promise.all([
      appWindow.innerPosition(),
      appWindow.scaleFactor(),
    ]);
    const cssScale = Number.isFinite(window.devicePixelRatio) && window.devicePixelRatio > 0
      ? window.devicePixelRatio
      : Number.isFinite(scale) && scale > 0
        ? scale
        : 1;
    return {
      x: position.x,
      y: position.y,
      width: Math.max(window.innerWidth || 0, 1),
      height: Math.max(window.innerHeight || 0, 1),
      scale: cssScale,
    };
  };
  try {
    const before = await readGeometry();
    const maximized = await appWindow.isMaximized();
    if (!maximized) {
      await appWindow.maximize();
      await new Promise((resolve) => window.setTimeout(resolve, 60));
    }
    const cur = await currentMonitor().catch(() => null);
    if (cur) {
      saveRememberedMonitor({
        name: cur.name ?? null,
        x: cur.position.x,
        y: cur.position.y,
      });
    }
    const after = await readGeometry();
    return { before, after };
  } finally {
    changing = false;
    window.dispatchEvent(new Event("elaina-desktop-geometry-settled"));
  }
}

/**
 * Retained export alias: enters single-monitor native-DPI desktop surface without
 * stretching across mixed-DPI monitors.
 */
export function expandToDesktop() {
  return ensureCurrentMonitorDesktop();
}
