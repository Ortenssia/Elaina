import { useEffect, useRef } from "react";
import { emit } from "@tauri-apps/api/event";
import { safeListen } from "./eventBus";
import { isDismissKey, isSummonKey } from "./companionKeys";

interface Actions {
  ready: boolean;
  keyboardOpen: boolean;
  onKeyboardOpenChange: (open: boolean) => void;
  onDismiss: () => void;
  onNotice: (message: string) => void;
}
interface SummonRequest { id: number; force_open: boolean }
interface Pending { open: boolean; id?: number }
export function useCompanionShortcuts(actions: Actions) {
  const latest = useRef(actions);
  latest.current = actions;
  const pending = useRef<Pending | null>(null);
  const desiredOpen = useRef(actions.keyboardOpen);
  if (!pending.current) desiredOpen.current = actions.keyboardOpen;
  const lastNativeId = useRef(0);
  const lastAcknowledged = useRef(0);
  const globalSupported = useRef(false);
  const applyPending = useRef<() => void>(() => {});
  useEffect(() => {
    let disposed = false;
    let frame = 0;
    const cleanup: (() => void)[] = [];
    const acknowledge = (id: number) => {
      lastAcknowledged.current = Math.max(id, lastAcknowledged.current);
      void emit("companion-summon-handled", { id }).catch(console.warn);
    };
    const apply = () => {
      const request = pending.current;
      if (disposed || !request || !latest.current.ready) return;
      latest.current.onKeyboardOpenChange(request.open);
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        if (disposed || pending.current !== request) return;
        if (request.open) {
          const input = document.getElementById("companion-chat-input") as HTMLInputElement | null;
          input?.focus({ preventScroll: true });
          if (!input || document.activeElement !== input) {
            pending.current = null;
            if (request.id !== undefined) acknowledge(request.id);
            return;
          }
        } else {
          const input = document.getElementById("companion-chat-input");
          if (document.activeElement === input) (input as HTMLElement).blur();
        }
        pending.current = null;
        if (request.id !== undefined) acknowledge(request.id);
      });
    };
    applyPending.current = apply;
    const summon = (request?: SummonRequest) => {
      if (request) {
        if (!Number.isSafeInteger(request.id) || request.id <= 0) return;
        if (request.id <= lastNativeId.current) {
          if (request.id <= lastAcknowledged.current) acknowledge(request.id);
          return;
        }
        lastNativeId.current = request.id;
      }
      if (!latest.current.ready) {
        if (request) acknowledge(request.id);
        return;
      }
      desiredOpen.current = request?.force_open ? true : !desiredOpen.current;
      pending.current = { open: desiredOpen.current, id: request?.id ?? pending.current?.id };
      apply();
    };
    const keyDown = (event: KeyboardEvent) => {
      if (latest.current.ready && isSummonKey(event)) {
        event.preventDefault();
        // OS registration owns this chord when available; DOM is only fallback.
        if (!globalSupported.current) summon();
      } else if (latest.current.ready && isDismissKey(event)) {
        event.preventDefault();
        if (pending.current?.id !== undefined) acknowledge(pending.current.id);
        pending.current = null;
        cancelAnimationFrame(frame);
        latest.current.onDismiss();
      }
    };
    window.addEventListener("keydown", keyDown);
    void (async () => {
      const summoned = await safeListen<SummonRequest>("companion-summon", (event) => summon(event.payload));
      if (disposed) { summoned(); return; }
      cleanup.push(summoned);
      const status = await safeListen<{ state: string; message: string }>("companion-shortcut-status", (event) => {
        globalSupported.current = event.payload.state === "supported";
        if (!globalSupported.current) latest.current.onNotice(event.payload.message);
      });
      if (disposed) { status(); return; }
      cleanup.push(status);
      if (!disposed) await emit("companion-shortcuts-ready");
    })().catch(error => console.warn("Companion shortcuts event registration failed:", error));
    return () => {
      disposed = true;
      cancelAnimationFrame(frame);
      window.removeEventListener("keydown", keyDown);
      cleanup.forEach(unlisten => unlisten());
    };
  }, []);
  useEffect(() => {
    if (actions.ready) {
      applyPending.current();
    } else if (pending.current) {
      const droppedId = pending.current.id;
      pending.current = null;
      if (droppedId !== undefined) {
        lastAcknowledged.current = Math.max(droppedId, lastAcknowledged.current);
        void emit("companion-summon-handled", { id: droppedId }).catch(console.warn);
      }
    }
  }, [actions.ready, actions.keyboardOpen]);
}
