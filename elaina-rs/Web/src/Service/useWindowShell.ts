import { useEffect, type MouseEvent } from "react";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { LogicalSize, currentMonitor, primaryMonitor } from "@tauri-apps/api/window";
import { commandBus } from "./commandBus";
import { useManagedWindowController } from "./useManagedWindowController";
import type { AudioStopReason } from "./audio";

const appWindow = getCurrentWebviewWindow();

interface WindowShellAudio {
  hasActiveAudio: () => boolean;
  stopAudio: (reason?: AudioStopReason) => void;
}

interface UseWindowShellParams {
  alwaysOnTop?: boolean;
  audio: WindowShellAudio;
  setStatusText: (statusText: string) => void;
  windowSizePref?: string;
}

export const useWindowShell = ({
  alwaysOnTop = true,
  audio,
  setStatusText,
  windowSizePref,
}: UseWindowShellParams) => {
  const platformWindow = useManagedWindowController("platform");

  const quitApp = () => {
    void commandBus.quitApp().catch(() => appWindow.close());
  };

  const startWindowDrag = (event: MouseEvent<HTMLElement>) => {
    if (event.button !== 0) return;
    const target = event.target as HTMLElement | null;
    if (target?.closest("button, input, textarea, select, a, [data-no-drag]")) return;
    event.preventDefault();
    event.stopPropagation();
    void appWindow.startDragging().catch((err) => console.debug("Window drag ignored:", err));
  };

  useEffect(() => {
    // Tauri already created the configured initial viewport. Waiting for the
    // runtime preference avoids a provisional monitor-sized overlay flash.
    if (!windowSizePref) return;
    const adjustWindow = async () => {
      try {
        if (!(await appWindow.isMaximized())) {
          if (windowSizePref === "desktop_overlay") {
            const monitor = (await currentMonitor()) ?? (await primaryMonitor());
            if (monitor) {
              const size = monitor.workArea.size.toLogical(monitor.scaleFactor);
              const position = monitor.workArea.position.toLogical(monitor.scaleFactor);
              await appWindow.setPosition(position);
              await appWindow.setSize(size);
            }
          } else {
            let width = 850;
            let height = 650;
            if (windowSizePref === "800x600") {
              width = 800;
              height = 600;
            } else if (windowSizePref === "900x675") {
              width = 900;
              height = 675;
            } else if (windowSizePref === "1000x750") {
              width = 1000;
              height = 750;
            }
            await appWindow.setSize(new LogicalSize(width, height));
          }
        }
        await appWindow.setAlwaysOnTop(alwaysOnTop);

        if (audio.hasActiveAudio()) {
          audio.stopAudio("window_change");
          setStatusText("ready");
        }
      } catch (err) {
        console.warn("Failed to update window dimensions / layer properties:", err);
      }
    };

    adjustWindow();
  }, [alwaysOnTop, windowSizePref]);

  return {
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
