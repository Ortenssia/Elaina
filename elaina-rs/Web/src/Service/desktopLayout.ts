import { availableMonitors, getCurrentWindow, PhysicalPosition, PhysicalSize } from "@tauri-apps/api/window";

export const DESKTOP_LAYOUT_KEY = "elaina_desktop_layout";
export interface VisibleArea { x: number; y: number; width: number; height: number }
let desktopAreas: VisibleArea[] = [];
let changing = false;
let desktopSize: { width: number; height: number } | null = null;
export const desktopGeometryChanging = () => changing;
export const isDesktopLayoutSurface = () => !!desktopSize
  && Math.abs(window.innerWidth - desktopSize.width) <= 8
  && Math.abs(window.innerHeight - desktopSize.height) <= 8;

export function layoutVisibleAreas(width: number, height: number): VisibleArea[] {
  return isDesktopLayoutSurface() && desktopAreas.length ? desktopAreas : [{ x: 0, y: 0, width, height }];
}

export interface DesktopGeometry {
  x: number; y: number; width: number; height: number; scale: number;
}

export function rebaseDesktopScene(
  before: DesktopGeometry, after: DesktopGeometry,
  position: { x: number; y: number }, zoom: number,
) {
  const safeBeforeScale = Number.isFinite(before.scale) && before.scale > 0 ? before.scale : 1;
  const safeAfterScale = Number.isFinite(after.scale) && after.scale > 0 ? after.scale : 1;
  const ratio = safeBeforeScale / safeAfterScale;
  return { zoom: zoom * ratio, position: {
    x: (before.x - after.x) / safeAfterScale + (before.width + position.x) * ratio - after.width,
    y: (before.y - after.y) / safeAfterScale + (before.height + position.y) * ratio - after.height,
  } };
}

/** Physical monitor union supports displays left/above the primary and mixed DPI. */
let expansion: Promise<{ before: DesktopGeometry; after: DesktopGeometry }> | null = null;
export function expandToDesktop() {
  // StrictMode/remount callers share one native transition.
  return expansion ??= performDesktopExpansion().finally(() => { expansion = null; });
}

async function performDesktopExpansion() {
  changing = true;
  const appWindow = getCurrentWindow();
  const geometry = async (): Promise<DesktopGeometry> => {
    const [position, size, scale] = await Promise.all([
      appWindow.innerPosition(), appWindow.innerSize(), appWindow.scaleFactor(),
    ]);
    return { x: position.x, y: position.y, width: size.width / scale, height: size.height / scale, scale };
  };
  let before: DesktopGeometry | undefined;
  let maximized = false;
  let beforeOuter: PhysicalPosition | undefined;
  try {
    before = await geometry();
    beforeOuter = await appWindow.outerPosition();
    const sceneBefore = { ...before, width: window.innerWidth, height: window.innerHeight, scale: window.devicePixelRatio };
    maximized = await appWindow.isMaximized();
    const monitors = await availableMonitors();
    if (!monitors.length) throw new Error("无法取得显示器范围");
    const x = Math.min(...monitors.map(m => m.position.x));
    const y = Math.min(...monitors.map(m => m.position.y));
    const width = Math.max(...monitors.map(m => m.position.x + m.size.width)) - x;
    const height = Math.max(...monitors.map(m => m.position.y + m.size.height)) - y;
    if (maximized) await appWindow.unmaximize();
    await appWindow.setPosition(new PhysicalPosition(x, y));
    await appWindow.setSize(new PhysicalSize(width, height));
    // setPosition targets the outer window, while the scene uses its client
    // origin. Windows keeps an invisible resize frame even without decorations;
    // moving across DPI boundaries changes that inset. Correct after sizing.
    let after = await geometry();
    for (let attempt = 0; attempt < 4; attempt++) {
      const dx = x - after.x, dy = y - after.y;
      if (Math.abs(dx) > 1 || Math.abs(dy) > 1) {
        const outer = await appWindow.outerPosition();
        await appWindow.setPosition(new PhysicalPosition(outer.x + dx, outer.y + dy));
      }
      if (Math.abs(after.width * after.scale - width) > 2 || Math.abs(after.height * after.scale - height) > 2) {
        await appWindow.setSize(new PhysicalSize(width, height));
      }
      await new Promise(resolve => window.setTimeout(resolve, 80));
      after = await geometry();
      const dprTolerance = Math.max(16, Math.ceil((window.devicePixelRatio || after.scale || 1) * 12));
      if (Math.abs(after.x - x) <= 4 && Math.abs(after.y - y) <= 4
        && Math.abs(after.width * after.scale - width) <= 4 && Math.abs(after.height * after.scale - height) <= 4
        && Math.abs(window.innerWidth * window.devicePixelRatio - width) <= dprTolerance
        && Math.abs(window.innerHeight * window.devicePixelRatio - height) <= dprTolerance) break;
    }
    const finalDprTolerance = Math.max(16, Math.ceil((window.devicePixelRatio || after.scale || 1) * 12));
    if (Math.abs(after.x - x) > 4 || Math.abs(after.y - y) > 4
      || Math.abs(after.width * after.scale - width) > 4 || Math.abs(after.height * after.scale - height) > 4
      || Math.abs(window.innerWidth * window.devicePixelRatio - width) > finalDprTolerance
      || Math.abs(window.innerHeight * window.devicePixelRatio - height) > finalDprTolerance) {
      throw new Error("窗口管理器未允许完整桌面范围");
    }
    // Match the actual WebView's rounded CSS viewport for scene anchoring.
    const cssScale = Number.isFinite(window.devicePixelRatio) && window.devicePixelRatio > 0
      ? window.devicePixelRatio
      : after.scale;
    after = { ...after, width: window.innerWidth, height: window.innerHeight, scale: cssScale };
    desktopSize = { width: after.width, height: after.height };
    desktopAreas = monitors.map(m => ({
      x: (m.position.x - after.x) / cssScale,
      y: (m.position.y - after.y) / cssScale,
      width: m.size.width / cssScale,
      height: m.size.height / cssScale,
    }));
    try { localStorage.setItem(DESKTOP_LAYOUT_KEY, "true"); } catch { /* Optional preference. */ }
    return { before: sceneBefore, after };
  } catch (error) {
    // A rejected desktop transition must leave a usable previous window.
    if (before) {
      try {
        await appWindow.setPosition(beforeOuter ?? new PhysicalPosition(before.x, before.y));
        await appWindow.setSize(new PhysicalSize(Math.round(before.width * before.scale), Math.round(before.height * before.scale)));
        if (maximized) await appWindow.maximize();
      } catch (restoreError) { console.warn("Unable to restore window geometry:", restoreError); }
    }
    throw error;
  } finally {
    changing = false;
    window.dispatchEvent(new Event("elaina-desktop-geometry-settled"));
  }
}
