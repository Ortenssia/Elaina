import { useEffect, useRef, useState } from "react";
import { getCurrentWindow, currentMonitor, primaryMonitor, LogicalSize } from "@tauri-apps/api/window";
import { safeListen } from "./eventBus";

import {
  DESKTOP_LAYOUT_KEY,
  desktopGeometryChanging,
  readRememberedMonitor,
  restoreRememberedMonitor,
  saveRememberedMonitor,
} from "./desktopLayout";

const STORAGE_KEY = "elaina_window_size";
const DEFAULT_SIZE = { width: 850, height: 650 };

/**
 * Single-Monitor Native-DPI Companion Window Lifecycle:
 * - Loading/startup stays a bounded normal window (`850×650`).
 * - Companion desktop mode maximizes `main` onto ONE monitor at that monitor's native DPI
 *   (restoring the persisted `elaina_companion_monitor` when available) and automatically
 *   retires any legacy cross-DPI `elaina_desktop_layout = "true"` flag.
 */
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
    let modalRestoringUntil = 0;
    let unlistenModal: (() => void) | undefined;
    let unlistenRestored: (() => void) | undefined;

    const ensureCompanionSurfaceIfNeeded = () => {
      if (disposed || startupVisible || modalOpen || desktopGeometryChanging()) return;
      void appWindow
        .isMaximized()
        .then((maximized) => {
          if (!disposed) setIsDesktop(maximized);
        })
        .catch(() => {});
    };

    void safeListen<{ open?: boolean }>("in-place-modal-changed", (event) => {
      const nextOpen = Boolean(event.payload?.open);
      if (modalOpen && !nextOpen) {
        modalRestoringUntil = Date.now() + 1500;
      }
      modalOpen = nextOpen;
      if (!nextOpen) {
        window.setTimeout(ensureCompanionSurfaceIfNeeded, 120);
      }
    }).then((cleanup) => {
      if (disposed) cleanup();
      else unlistenModal = cleanup;
    }).catch(() => {});

    void safeListen("companion-restored", () => {
      if (disposed) return;
      modalRestoringUntil = Date.now() + 1500;
      window.setTimeout(ensureCompanionSurfaceIfNeeded, 80);
    }).then((cleanup) => {
      if (disposed) cleanup();
      else unlistenRestored = cleanup;
    }).catch(() => {});

    const save = () => {
      const currentRevision = ++revision;
      window.clearTimeout(timer);
      timer = window.setTimeout(async () => {
        try {
          if (startupVisible || modalOpen || desktopGeometryChanging()) return;
          if (Date.now() < modalRestoringUntil) return;
          const maximized = await appWindow.isMaximized();
          if (disposed || modalOpen || currentRevision !== revision) return;
          setIsDesktop(maximized);
          if (maximized) {
            const cur = await currentMonitor().catch(() => null);
            if (cur && !disposed) {
              saveRememberedMonitor({
                name: cur.name ?? null,
                x: cur.position.x,
                y: cur.position.y,
              });
            }
            return;
          }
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
        if (!startupVisible) {
          // Retire any legacy cross-monitor mixed-DPI layout flag cleanly.
          try {
            localStorage.removeItem(DESKTOP_LAYOUT_KEY);
          } catch {
            // Optional storage cleanup.
          }

          if (readRememberedMonitor()) {
            const migrated = await restoreRememberedMonitor();
            if (migrated && !disposed) {
              setIsDesktop(await appWindow.isMaximized().catch(() => true));
              return;
            }
          }
        }

        let size = DEFAULT_SIZE;
        try {
          const saved = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "null");
          if (
            saved
            && Number.isFinite(saved.width)
            && Number.isFinite(saved.height)
            && saved.width >= 480
            && saved.height >= 360
          ) {
            size = saved;
          }
        } catch {
          // Invalid or unavailable storage falls back to the initial size.
        }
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
        if (!startupVisible && monitor) {
          saveRememberedMonitor({
            name: monitor.name ?? null,
            x: monitor.position.x,
            y: monitor.position.y,
          });
        }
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
      unlistenRestored?.();
      if (listening) {
        window.removeEventListener("resize", save);
        window.removeEventListener("elaina-desktop-geometry-settled", save);
      }
    };
  }, [startupVisible]);
  return { isDesktop, isWindowReady: readyPhase === startupVisible };
}
