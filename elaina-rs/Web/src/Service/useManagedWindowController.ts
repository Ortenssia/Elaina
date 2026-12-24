import { useCallback, useEffect, useRef, useState } from "react";
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import { safeListen } from "./eventBus";
import { commandBus } from "./commandBus";
import { MANAGED_WINDOWS, type ManagedWindowId } from "./managedWindows";

interface ManagedWindowClosedPayload {
  id: string;
}

export const useManagedWindowController = (id: ManagedWindowId) => {
  const [isOpen, setIsOpen] = useState(false);
  const [isResolved, setIsResolved] = useState(false);
  const lifecycleRevisionRef = useRef(0);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    const reconciliationRevision = lifecycleRevisionRef.current;
    setIsResolved(false);
    void (async () => {
      try {
        const cleanup = await safeListen<ManagedWindowClosedPayload>(
          "managed-window-closed",
          (event) => {
            if (event.payload.id === id) {
              lifecycleRevisionRef.current += 1;
              setIsOpen(false);
              setIsResolved(true);
            }
          },
        );
        if (disposed) {
          cleanup();
          return;
        }
        unlisten = cleanup;
        const existing = await WebviewWindow.getByLabel(id);
        const isVisible = existing ? await existing.isVisible().catch(() => false) : false;
        if (!disposed && lifecycleRevisionRef.current === reconciliationRevision) {
          setIsOpen(isVisible);
          setIsResolved(true);
        }
      } catch (error) {
        if (!disposed && lifecycleRevisionRef.current === reconciliationRevision) {
          setIsOpen(false);
          setIsResolved(true);
          console.warn(`Failed to reconcile managed window '${id}':`, error);
        }
      }
    })();
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [id]);

  useEffect(() => {
    if (id !== "settings" && id !== "theater") return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void safeListen<{ id?: string; open?: boolean }>("in-place-modal-changed", (event) => {
      if (disposed || event.payload?.id !== id) return;
      lifecycleRevisionRef.current += 1;
      setIsOpen(Boolean(event.payload?.open));
      setIsResolved(true);
    }).then((cleanup) => {
      if (disposed) cleanup();
      else unlisten = cleanup;
    }).catch(() => {});
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [id]);

  const open = useCallback(async () => {
    lifecycleRevisionRef.current += 1;
    setIsOpen(true);
    setIsResolved(true);
    try {
      await commandBus.openWindow(MANAGED_WINDOWS[id]);
    } catch (error) {
      setIsOpen(false);
      throw error;
    }
  }, [id]);

  const close = useCallback(async () => {
    lifecycleRevisionRef.current += 1;
    try {
      await commandBus.closeWindow(id);
    } finally {
      setIsOpen(false);
      setIsResolved(true);
    }
  }, [id]);

  return {
    close,
    isOpen,
    isResolved,
    open,
  };
};
