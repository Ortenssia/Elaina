import { availableMonitors, getCurrentWindow, PhysicalPosition, PhysicalSize } from "@tauri-apps/api/window";

export const DESKTOP_LAYOUT_KEY = "elaina_desktop_layout";
let changing = false;
let desktopSize: { width: number; height: number } | null = null;
export const desktopGeometryChanging = () => changing;
export const isDesktopLayoutSurface = () => !!desktopSize
  && Math.abs(window.innerWidth - desktopSize.width) < 2
  && Math.abs(window.innerHeight - desktopSize.height) < 2;

export interface DesktopGeometry {
  x: number; y: number; width: number; height: number; scale: number;
}

export function rebaseDesktopScene(
  before: DesktopGeometry, after: DesktopGeometry,
  position: { x: number; y: number }, zoom: number,
) {
  const ratio = before.scale / after.scale;
  return { zoom: zoom * ratio, position: {
    x: (before.x - after.x) / after.scale + (before.width + position.x) * ratio - after.width,
    y: (before.y - after.y) / after.scale + (before.height + position.y) * ratio - after.height,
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
  try {
    before = await geometry();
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
    const after = await geometry();
    if (Math.abs(after.x - x) > 2 || Math.abs(after.y - y) > 2
      || Math.abs(after.width * after.scale - width) > 2 || Math.abs(after.height * after.scale - height) > 2) {
      throw new Error("窗口管理器未允许完整桌面范围");
    }
    desktopSize = { width: after.width, height: after.height };
    try { localStorage.setItem(DESKTOP_LAYOUT_KEY, "true"); } catch { /* Optional preference. */ }
    return { before, after };
  } catch (error) {
    // A rejected desktop transition must leave a usable previous window.
    if (before) {
      try {
        await appWindow.setPosition(new PhysicalPosition(before.x, before.y));
        await appWindow.setSize(new PhysicalSize(before.width * before.scale, before.height * before.scale));
        if (maximized) await appWindow.maximize();
      } catch (restoreError) { console.warn("Unable to restore window geometry:", restoreError); }
    }
    throw error;
  } finally { changing = false; }
}
