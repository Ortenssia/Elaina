import { useCallback, useEffect, useRef, useState } from "react";
import { commandBus } from "./commandBus";
import { safeListen } from "./eventBus";
import { parseGlobalShortcutSnapshot, type GlobalShortcutSnapshot } from "./globalShortcutTypes";

export function useGlobalShortcuts() {
  const [snapshot, setSnapshot] = useState<GlobalShortcutSnapshot | null>(null);
  const [reading, setReading] = useState(true);
  const [readError, setReadError] = useState("");
  const [listenError, setListenError] = useState("");
  const [subscription, setSubscription] = useState(0);
  const alive = useRef(false), reads = useRef(0);
  const read = useCallback(async () => {
    if (!alive.current) return;
    const revision = ++reads.current;
    setReading(true);
    try {
      const result = parseGlobalShortcutSnapshot(await commandBus.getGlobalShortcuts());
      if (alive.current && reads.current === revision) { setSnapshot(result); setReadError(""); }
    } catch (error) {
      if (alive.current && reads.current === revision) setReadError(`快捷键状态读取失败：${String(error)}`);
    } finally {
      if (alive.current && reads.current === revision) setReading(false);
    }
  }, []);

  useEffect(() => {
    alive.current = true;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    setListenError("");
    void read();
    void safeListen("global-shortcuts-changed", () => { if (!disposed) void read(); }).then((stop) => {
      if (disposed) { stop(); return; }
      unlisten = stop;
      // Re-read after subscription so changes during registration are not missed.
      void read();
    }).catch((error) => {
      if (!disposed) setListenError(`快捷键状态自动更新不可用：${String(error)}。请点击刷新重试。`);
    });
    const focus = () => void read();
    window.addEventListener("focus", focus);
    return () => {
      disposed = true;
      alive.current = false;
      ++reads.current;
      unlisten?.();
      window.removeEventListener("focus", focus);
    };
  }, [read, subscription]);

  // A manual retry also repairs a failed event subscription.
  const refresh = useCallback(() => setSubscription((current) => current + 1), []);
  return { snapshot, reading, readError, listenError, refresh };
}
