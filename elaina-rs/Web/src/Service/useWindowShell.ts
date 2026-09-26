import { useEffect, type MouseEvent } from "react";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { useFreeWindowSize } from "./useFreeWindowSize";
import { commandBus } from "./commandBus";
import { useManagedWindowController } from "./useManagedWindowController";

const appWindow = getCurrentWebviewWindow();

interface UseWindowShellParams {
  alwaysOnTop?: boolean;
  startupVisible?: boolean;
}

export const useWindowShell = ({ alwaysOnTop = true, startupVisible = false }: UseWindowShellParams) => {
  const { isDesktop, isWindowReady } = useFreeWindowSize(startupVisible);
  const platformWindow = useManagedWindowController("platform");

  const quitApp = () => {
    void commandBus.quitApp().catch(() => appWindow.close());
  };

  const startWindowDrag = (event: MouseEvent<HTMLElement>) => {
    if (event.button !== 0) return;
    const target = event.target as HTMLElement | null;
    if (target?.closest("button, input, textarea, select, a, label, summary, [contenteditable], [role=button], [role=slider], [data-no-drag]")) return;
    event.preventDefault();
    event.stopPropagation();
    void appWindow.startDragging().catch((err) => console.debug("Window drag ignored:", err));
  };

  useEffect(() => {
    void appWindow.setAlwaysOnTop(alwaysOnTop).catch((error) => {
      console.warn("Failed to update window layer:", error);
    });
  }, [alwaysOnTop]);

  return {
    isDesktop,
    isWindowReady,
    showPlatform: platformWindow.isOpen,
    platformWindowResolved: platformWindow.isResolved,
    openPlatform: () => {
      void platformWindow.open();
    },
    closePlatform: () => {
      void platformWindow.close();
    },
    quitApp,
    dismissMain: (action: "minimize" | "hide" = "minimize") => {
      const operation = action === "hide" ? appWindow.hide() : appWindow.minimize();
      void operation.catch(error => console.warn("Main window dismissal failed:", error));
    },
    startWindowDrag,
  };
};
