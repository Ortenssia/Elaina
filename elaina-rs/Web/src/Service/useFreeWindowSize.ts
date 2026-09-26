import { useEffect, useState } from "react";
import { getCurrentWindow, currentMonitor, primaryMonitor, LogicalSize } from "@tauri-apps/api/window";

import { DESKTOP_LAYOUT_KEY, desktopGeometryChanging, expandToDesktop, isDesktopLayoutSurface } from "./desktopLayout";

const STORAGE_KEY = "elaina_window_size";
const DEFAULT_SIZE = { width: 850, height: 650 };

/** Window geometry is a local presentation preference, in logical pixels. */
export function useFreeWindowSize() {
  const [isDesktop, setIsDesktop] = useState(false);
  const [isWindowReady, setIsWindowReady] = useState(false);
  useEffect(() => {
    const appWindow = getCurrentWindow();
    let disposed = false;
    let timer: number | undefined;
    let listening = false;
    let revision = 0;
    const save = () => {
      const currentRevision = ++revision;
      window.clearTimeout(timer);
      timer = window.setTimeout(async () => {
        try {
          if (desktopGeometryChanging()) return;
          const maximized = await appWindow.isMaximized();
          if (disposed || currentRevision !== revision) return;
          const desktop = isDesktopLayoutSurface();
          setIsDesktop(maximized || desktop);
          if (maximized || desktop) return;
          localStorage.removeItem(DESKTOP_LAYOUT_KEY);
          const { innerWidth: width, innerHeight: height } = window;
          if (width >= 480 && height >= 360) {
            localStorage.setItem(STORAGE_KEY, JSON.stringify({ width, height }));
          }
        } catch (error) {
          console.warn("Unable to remember companion window size:", error);
        }
      }, 180);
    };

    const restore = async () => {
      try {
        if (localStorage.getItem(DESKTOP_LAYOUT_KEY) === "true") {
          try {
            await expandToDesktop();
            if (!disposed) setIsDesktop(true);
            return;
          } catch (error) { console.warn("Saved desktop layout unavailable; restoring window:", error); }
        }
        let size = DEFAULT_SIZE;
        try {
          const saved = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "null");
          if (saved && Number.isFinite(saved.width) && Number.isFinite(saved.height)
            && saved.width >= 480 && saved.height >= 360) size = saved;
        } catch { /* Invalid or unavailable storage falls back to the initial size. */ }
        const monitor = (await currentMonitor()) ?? (await primaryMonitor());
        const available = monitor?.workArea.size.toLogical(monitor.scaleFactor);
        const maximized = await appWindow.isMaximized();
        if (disposed) return;
        if (!maximized) {
          await appWindow.setSize(new LogicalSize(
            Math.max(480, Math.min(size.width, available?.width ?? 4096)),
            Math.max(360, Math.min(size.height, available?.height ?? 2160)),
          ));
        }
        if (disposed) return;
        // Keep a normal restore size, then use the monitor work area for layout.
        if (!maximized) await appWindow.maximize();
        if (!disposed) setIsDesktop(await appWindow.isMaximized());
      } catch (error) {
        console.warn("Desktop layout unavailable; using a normal window:", error);
        if (!disposed) setIsDesktop(false);
      } finally {
        if (!disposed) {
          window.addEventListener("resize", save);
          window.addEventListener("elaina-desktop-geometry-settled", save);
          listening = true;
          setIsWindowReady(true);
        }
      }
    };
    void restore();
    return () => {
      disposed = true;
      window.clearTimeout(timer);
      if (listening) {
        window.removeEventListener("resize", save);
        window.removeEventListener("elaina-desktop-geometry-settled", save);
      }
    };
  }, []);
  return { isDesktop, isWindowReady };
}
