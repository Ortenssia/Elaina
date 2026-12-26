import { useEffect, useRef } from "react";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";

interface UseWindowLayerCoordinatorParams {
  /** Whether the Settings managed window is currently open. */
  settingsOpen: boolean;
  /**
   * The user‑configured always‑on‑top preference for the companion window.
   * This is captured before demotion and restored when Settings closes.
   */
  companionAlwaysOnTop: boolean;
}

/**
 * Coordinates window layer (z‑order) between the companion main window and
 * the Settings managed window.
 *
 * **Policy**: While Settings is open, temporarily demote the companion main
 * window from always‑on‑top so the user can interact with Settings without
 * the companion rendering above it. Restore the original preference when
 * Settings closes.
 *
 * **Platform support**:
 * - Windows / macOS / Linux (X11): `setAlwaysOnTop` is supported.
 * - Linux (Wayland) / unsupported compositors: degrades silently — the
 *   companion may remain above Settings. The user can still interact with
 *   Settings through the taskbar.
 */
export function useWindowLayerCoordinator({
  settingsOpen,
  companionAlwaysOnTop,
}: UseWindowLayerCoordinatorParams) {
  // Snapshot the user's configured preference the last time Settings was
  // closed, so we restore exactly what they chose — not a transient state.
  const preferredTopmostRef = useRef(companionAlwaysOnTop);

  // Update the captured preference only while Settings is closed (i.e.
  // when we are not the one controlling always‑on‑top).
  if (!settingsOpen) {
    preferredTopmostRef.current = companionAlwaysOnTop;
  }

  useEffect(() => {
    const appWindow = getCurrentWebviewWindow();

    if (settingsOpen) {
      // Unconditionally demote while an in-place modal (Settings or Theater) is
      // active so maximizing or Alt+Tab never traps the window above other OS apps.
      appWindow.setAlwaysOnTop(false).catch((err) => {
        console.warn("useWindowLayerCoordinator: failed to demote companion window:", err);
      });
    } else if (preferredTopmostRef.current) {
      // Restore the user's configured always-on-top preference once modals close.
      appWindow.setAlwaysOnTop(preferredTopmostRef.current).catch((err) => {
        console.warn("useWindowLayerCoordinator: failed to restore companion window layer:", err);
      });
    }
  }, [settingsOpen, companionAlwaysOnTop]);
}
