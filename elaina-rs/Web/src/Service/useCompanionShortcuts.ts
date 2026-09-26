import { useEffect, useRef } from "react";
import { emit } from "@tauri-apps/api/event";
import { safeListen } from "./eventBus";
import { isDismissKey, isSummonKey } from "./companionKeys";

interface Actions {
  ready: boolean;
  onSummon: () => void;
  onDismiss: () => void;
  onNotice: (message: string) => void;
}
export function useCompanionShortcuts(actions: Actions) {
  const latest = useRef(actions);
  latest.current = actions;
  const pending = useRef(false);
  const applyPending = useRef<() => void>(() => {});
  useEffect(() => {
    let disposed = false;
    let frame = 0;
    const cleanup: (() => void)[] = [];
    const apply = () => {
      if (disposed || !pending.current || !latest.current.ready) return;
      pending.current = false;
      latest.current.onSummon();
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        if (disposed) return;
        const input = document.getElementById("companion-chat-input") as HTMLInputElement | null;
        input?.focus({ preventScroll: true });
        if (input && document.activeElement === input) {
          void emit("companion-summon-handled").catch(console.warn);
        } else {
          pending.current = true;
        }
      });
    };
    applyPending.current = apply;
    const summon = () => { pending.current = true; apply(); };
    const keyDown = (event: KeyboardEvent) => {
      if (isSummonKey(event)) { event.preventDefault(); summon(); }
      else if (latest.current.ready && isDismissKey(event)) {
        event.preventDefault();
        latest.current.onDismiss();
      }
    };
    window.addEventListener("keydown", keyDown);
    void (async () => {
      const summoned = await safeListen("companion-summon", summon);
      if (disposed) { summoned(); return; }
      cleanup.push(summoned);
      const status = await safeListen<{ state: string; message: string }>("companion-shortcut-status", (event) => {
        if (event.payload.state !== "supported") latest.current.onNotice(event.payload.message);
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
  useEffect(() => { if (actions.ready) applyPending.current(); }, [actions.ready]);
}
