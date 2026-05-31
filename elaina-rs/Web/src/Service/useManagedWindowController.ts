import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { commandBus } from "./commandBus";
import { MANAGED_WINDOWS, type ManagedWindowId } from "./managedWindows";

interface ManagedWindowClosedPayload {
  id: string;
}

export const useManagedWindowController = (id: ManagedWindowId) => {
  const [isOpen, setIsOpen] = useState(false);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void listen<ManagedWindowClosedPayload>("managed-window-closed", (event) => {
      if (event.payload.id === id) {
        setIsOpen(false);
      }
    }).then((fn) => {
      unlisten = fn;
    });
    return () => unlisten?.();
  }, [id]);

  const open = useCallback(async () => {
    setIsOpen(true);
    try {
      await commandBus.openWindow(MANAGED_WINDOWS[id]);
    } catch (error) {
      setIsOpen(false);
      throw error;
    }
  }, [id]);

  const close = useCallback(async () => {
    setIsOpen(false);
    await commandBus.closeWindow(id);
  }, [id]);

  return {
    close,
    isOpen,
    open,
  };
};
