import { useRef } from "react";

interface UseWindowLayerCoordinatorParams {
  /** Whether a managed modal window (Settings or Theater) is currently open. */
  settingsOpen: boolean;
  /**
   * The user-configured always-on-top preference for the companion window.
   */
  companionAlwaysOnTop: boolean;
}

/**
 * Coordinates window layer (z-order) policy between the companion main window
 * and managed modal windows (Settings / Theater).
 *
 * **Single-Writer Policy**:
 * Rust `WindowManager::apply_main_topmost_policy` is the single authoritative
 * writer for `main` topmost state, Win32 `WS_EX_TOPMOST` reconciliation, and
 * `NativeStageBridge::set_host_topmost_allowed`.
 *
 * Frontend code must NOT issue direct `appWindow.setAlwaysOnTop(...)` calls:
 * doing so races with Rust in-place modal morphing, promotes `main` without
 * syncing `NativeStageBridge::host_topmost_allowed`, and previously skipped
 * demotion when the user disabled `always_on_top` while Settings was open.
 * On modal open/close, Rust reads the latest `companion.always_on_top` config
 * directly and applies the exact topmost policy unconditionally.
 */
export function useWindowLayerCoordinator({
  settingsOpen,
  companionAlwaysOnTop,
}: UseWindowLayerCoordinatorParams) {
  const desiredTopmostRef = useRef(false);
  desiredTopmostRef.current = !settingsOpen && companionAlwaysOnTop;
}
