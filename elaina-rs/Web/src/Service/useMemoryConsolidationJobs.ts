import { useCallback, useEffect, useRef, useState } from "react";
import { commandBus, type MemoryJobsSnapshot } from "./commandBus";

export function useMemoryConsolidationJobs() {
  const [snapshot, setSnapshot] = useState<MemoryJobsSnapshot | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState<number | null>(null);
  const generation = useRef(0);
  const alive = useRef(false);
  const pendingAction = useRef(false);
  const reload = useCallback(async () => {
    const request = ++generation.current;
    try {
      const result = await commandBus.getMemoryJobs();
      if (alive.current && request === generation.current) { setSnapshot(result); setError(""); }
    } catch (error) {
      if (alive.current && request === generation.current) setError(String(error));
    }
  }, []);
  useEffect(() => {
    alive.current = true;
    void reload();
    const timer = window.setInterval(() => { if (!pendingAction.current) void reload(); }, 10000);
    return () => { alive.current = false; ++generation.current; window.clearInterval(timer); };
  }, [reload]);
  const resolve = useCallback(async (id: number, action: "retry" | "skip", reason: string) => {
    if (pendingAction.current) return;
    pendingAction.current = true;
    ++generation.current;
    setBusy(id);
    setError("");
    try {
      await commandBus.resolveMemoryJob(id, action, reason);
      if (alive.current) await reload();
    } catch (error) { if (alive.current) setError(String(error)); }
    finally { pendingAction.current = false; if (alive.current) setBusy(null); }
  }, [reload]);
  return { snapshot, error, busy, reload, resolve };
}
