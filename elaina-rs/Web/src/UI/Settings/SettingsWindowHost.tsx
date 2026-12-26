import React, { useCallback, useEffect, useState } from "react";
import { emit } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { isDismissKey } from "../../Service/companionKeys";
import { useSettingsController } from "../../Service/useSettingsController";
import { useRuntimeSnapshot, type RuntimeSnapshotHandle } from "../../Service/useRuntimeSnapshot";
import {
  listenForSkinChanges,
  listenForWardrobeConflict,
  safeListen,
} from "../../Service/eventBus";
import { useSettingsPanelBinding } from "../../Service/useSettingsPanelBinding";
import { useConfirmable } from "./useConfirmable";
import { commandBus } from "../../Service/commandBus";

const SettingsPanel = React.lazy(() => import("../SettingsPanel"));

export default function SettingsWindowHost({
  inPlace = false,
  sharedRuntime,
}: {
  inPlace?: boolean;
  sharedRuntime?: RuntimeSnapshotHandle;
} = {}) {
  const localRuntime = useRuntimeSnapshot();
  const runtime = sharedRuntime ?? localRuntime;
  const closingRef = React.useRef(false);
  const noticeTimerRef = React.useRef<number | undefined>(undefined);
  const [settingsNotice, setSettingsNotice] = useState("");
  const { setCurrentSkinPath, setRuntimeConfig, setSelectedSkinPath } = runtime;
  const { confirmAction, ConfirmDialog } = useConfirmable();
  const showSettingsNotice = useCallback((text: string, durationMs = 3000) => {
    setSettingsNotice(text);
    if (noticeTimerRef.current !== undefined) {
      window.clearTimeout(noticeTimerRef.current);
    }
    noticeTimerRef.current = window.setTimeout(() => {
      setSettingsNotice("");
      noticeTimerRef.current = undefined;
    }, durationMs);
  }, []);
  const settingsController = useSettingsController({
    runtime,
    showSettings: true,
    setMascotMood: () => {},
    showSystemNotice: showSettingsNotice,
    confirmAction,
  });
  const settingsControllerRef = React.useRef(settingsController);
  settingsControllerRef.current = settingsController;

  useEffect(() => () => {
    if (noticeTimerRef.current !== undefined) {
      window.clearTimeout(noticeTimerRef.current);
    }
    void settingsControllerRef.current.appearance.flushWardrobeChanges();
    void settingsControllerRef.current.autoSave.flush();
  }, []);

  // Unified close coordinator: all close entry points (header ×, footer 合上书本,
  // Escape, native close-request) route through this single function.
  const closeSettings = React.useCallback(async (beforeClose?: () => Promise<void>) => {
    if (closingRef.current) return;
    closingRef.current = true;
    try {
      const skinSaved = await settingsController.appearance.flushWardrobeChanges();
      const configSaved = await settingsController.autoSave.flush();
      if (!skinSaved || !configSaved) {
        const discard = await confirmAction("仍有未保存的修改。是否放弃这些修改并关闭？", {
          confirmLabel: "放弃并关闭",
          danger: true,
        });
        if (!discard) {
          closingRef.current = false;
          return;
        }
      }
      try {
        await settingsController.appearance.cancelWardrobePreview();
      } catch (err) {
        console.error("Settings: wardrobe preview cancellation failed:", err);
      }
      await beforeClose?.();
      try {
        await commandBus.closeWindow("settings");
        closingRef.current = false;
      } catch {
        if (!inPlace) {
          await getCurrentWebviewWindow().destroy();
        }
        closingRef.current = false;
      }
    } catch (err) {
      closingRef.current = false;
      console.error("Settings: failed to close managed window:", err);
      showSettingsNotice(`无法合上设定书: ${err}`, 5000);
    }
  }, [inPlace, settingsController.appearance, settingsController.autoSave, confirmAction, showSettingsNotice]);
  const closeSettingsRef = React.useRef(closeSettings);
  closeSettingsRef.current = closeSettings;

  const settingsPanel = useSettingsPanelBinding({
    onClose: closeSettings,
    onSetSelectedSkinPath: setSelectedSkinPath,
    settings: settingsController,
    snapshot: runtime.snapshot,
  });

  const {
    setWardrobeStatus,
    setWardrobeStatusText,
    setHasWardrobePreview,
    setWardrobePreviewToken,
    setWardrobePreviewRevision,
  } = settingsController.appearance;

  useEffect(() => {
    let disposed = false;
    let unlistenSkin: (() => void) | undefined;
    let unlistenConflict: (() => void) | undefined;
    void listenForSkinChanges((path, isPreview) => {
      setCurrentSkinPath(path);
      if (!isPreview) {
        setSelectedSkinPath(path);
        setRuntimeConfig((current) =>
          current
            ? {
                ...current,
                companion: {
                  ...current.companion,
                  skin: path,
                },
              }
            : current,
        );
        setWardrobeStatus("committed");
        setWardrobeStatusText("");
        setHasWardrobePreview(false);
        setWardrobePreviewToken(null);
        setWardrobePreviewRevision(null);
      }
    }).then((cleanup) => {
      if (disposed) {
        cleanup();
      } else {
        unlistenSkin = cleanup;
      }
    });
    void listenForWardrobeConflict((path) => {
      setCurrentSkinPath(path);
      setSelectedSkinPath(path);
      setRuntimeConfig((current) =>
        current
          ? {
              ...current,
              companion: {
                ...current.companion,
                skin: path,
              },
            }
          : current,
      );
      setWardrobeStatus("conflict");
      setWardrobeStatusText("代理人更换了装扮");
      setHasWardrobePreview(false);
      setWardrobePreviewToken(null);
      setWardrobePreviewRevision(null);
    }).then((cleanup) => {
      if (disposed) {
        cleanup();
      } else {
        unlistenConflict = cleanup;
      }
    });
    return () => {
      disposed = true;
      unlistenSkin?.();
      unlistenConflict?.();
    };
  }, [
    setCurrentSkinPath,
    setRuntimeConfig,
    setSelectedSkinPath,
    setWardrobeStatus,
    setWardrobeStatusText,
    setHasWardrobePreview,
    setWardrobePreviewToken,
    setWardrobePreviewRevision,
  ]);

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if (
        event.defaultPrevented ||
        document.querySelector(
          "[data-elaina-select-content], [data-radix-popper-content-wrapper], [role='listbox']",
        )
      ) {
        return;
      }
      if (isDismissKey(event)) {
        event.preventDefault();
        closeSettingsRef.current();
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, []);

  useEffect(() => {
    if (inPlace) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;

    void getCurrentWebviewWindow().onCloseRequested((event) => {
      event.preventDefault();
      void closeSettingsRef.current();
    }).then((fn) => {
      if (disposed) {
        fn();
        return;
      }
      unlisten = fn;
    }).catch((error) => {
      if (!disposed) {
        console.warn("Settings: failed to register onCloseRequested listener:", error);
      }
    });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [inPlace]);

  useEffect(() => {
    if (inPlace) return;
    const isWardrobe = settingsPanel.settingsTab === "wardrobe";
    void emit("settings-wardrobe-preview", { active: isWardrobe }).catch(() => {});
    return () => {
      void emit("settings-wardrobe-preview", { active: false }).catch(() => {});
    };
  }, [inPlace, settingsPanel.settingsTab]);

  useEffect(() => {
    if (inPlace) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void safeListen("managed-window-shown", () => {
      closingRef.current = false;
      void settingsController.refreshRuntimeConfigOnly();
      if (settingsPanel.settingsTab === "wardrobe") {
        void emit("settings-wardrobe-preview", { active: true }).catch(() => {});
      }
    }).then((cleanup) => {
      if (disposed) cleanup();
      else unlisten = cleanup;
    }).catch(() => {});
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [inPlace, settingsController.refreshRuntimeConfigOnly, settingsPanel.settingsTab]);

  return (
    <div className="w-full h-full relative overflow-hidden bg-transparent pointer-events-auto">
      <SettingsPanel
        sections={settingsPanel.sections}
        runtime={settingsPanel.runtime}
        settingsTab={settingsPanel.settingsTab}
        noticeText={settingsNotice}
        registeredProviders={settingsPanel.registeredProviders}
        registeredCapabilities={settingsPanel.registeredCapabilities}
        platformCompatibility={settingsPanel.platformCompatibility}
        ttsProviderMatrix={settingsPanel.ttsProviderMatrix}
        actions={settingsPanel.actions}
      />
      {ConfirmDialog}
    </div>
  );
}
