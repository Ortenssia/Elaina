import { useEffect, useRef, useState } from "react";
import { getCurrentWindow, currentMonitor, primaryMonitor, LogicalSize } from "@tauri-apps/api/window";
import { safeListen } from "./eventBus";

import { DESKTOP_LAYOUT_KEY, desktopGeometryChanging, expandToDesktop, isDesktopLayoutSurface } from "./desktopLayout";

const STORAGE_KEY = "elaina_window_size";
const DEFAULT_SIZE = { width: 850, height: 650 };

/** Window geometry is a local presentation preference, in logical pixels. */
export function useFreeWindowSize(startupVisible = false) {
  const [isDesktop, setIsDesktop] = useState(false);
  const [readyPhase, setReadyPhase] = useState<boolean | null>(null);
  const transition = useRef<Promise<void>>(Promise.resolve());
  useEffect(() => {
    const appWindow = getCurrentWindow();
    let disposed = false;
    let timer: number | undefined;
    let listening = false;
    let revision = 0;
    let modalOpen = false;
    let unlistenModal: (() => void) | undefined;
    void safeListen<{ open?: boolean }>("in-place-modal-changed", (event) => {
      modalOpen = Boolean(event.payload?.open);
    }).then((cleanup) => {
      if (disposed) cleanup();
      else unlistenModal = cleanup;
    }).catch(() => {});
    const save = () => {
      const currentRevision = ++revision;
      window.clearTimeout(timer);
      timer = window.setTimeout(async () => {
        try {
          if (startupVisible || modalOpen || desktopGeometryChanging()) return;
          const maximized = await appWindow.isMaximized();
          if (disposed || modalOpen || currentRevision !== revision) return;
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
      if (disposed) return;
      try {
        if (!startupVisible && localStorage.getItem(DESKTOP_LAYOUT_KEY) === "true") {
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
        if (startupVisible && maximized) await appWindow.unmaximize();
        if (disposed) return;
        if (startupVisible || !maximized) {
          await appWindow.setSize(new LogicalSize(
            Math.max(480, Math.min(size.width, startupVisible ? DEFAULT_SIZE.width : Infinity, available?.width ?? 4096)),
            Math.max(360, Math.min(size.height, startupVisible ? DEFAULT_SIZE.height : Infinity, available?.height ?? 2160)),
          ));
        }
        if (disposed) return;
        // Only the companion surface may expand; loading stays a bounded window.
        if (!startupVisible && !maximized) await appWindow.maximize();
        if (!disposed) setIsDesktop(await appWindow.isMaximized());
      } catch (error) {
        console.warn("Desktop layout unavailable; using a normal window:", error);
        if (!disposed) setIsDesktop(false);
      } finally {
        if (!disposed) {
          window.addEventListener("resize", save);
          window.addEventListener("elaina-desktop-geometry-settled", save);
          listening = true;
          setReadyPhase(startupVisible);
        }
      }
    };
    // Queue native mutations so a dismissed/StrictMode effect cannot finish late
    // and resize an already-restored companion desktop.
    transition.current = transition.current.then(restore, restore);
    return () => {
      disposed = true;
      window.clearTimeout(timer);
      unlistenModal?.();
      if (listening) {
        window.removeEventListener("resize", save);
        window.removeEventListener("elaina-desktop-geometry-settled", save);
      }
    };
  }, [startupVisible]);
  return { isDesktop, isWindowReady: readyPhase === startupVisible };
}
