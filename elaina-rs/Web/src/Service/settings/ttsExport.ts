import { useCallback, useEffect, useRef, useState } from "react";
import { commandBus } from "../commandBus";
import { listenObjectEvents } from "../eventBus";
import type { TtsExportStatus, TtsModelCatalogEntry } from "../tts";


export function useTtsExport(onCatalogChange?: (entries: TtsModelCatalogEntry[]) => void) {
  const [job, setJob] = useState<TtsExportStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const current = useRef(job);
  const callback = useRef(onCatalogChange); callback.current = onCatalogChange;
  const revision = useRef(0);
  const refreshed = useRef("");
  const live = useRef(false);
  const refreshCatalog = useCallback(async () => {
    try { const entries = await commandBus.getTtsModels(); if (live.current) { callback.current?.(entries); setError(""); } }
    catch (error) { if (live.current) setError(`权重列表刷新失败：${error}`); }
  }, []);
  const apply = useCallback((value: TtsExportStatus | null) => {
    if (!live.current) return;
    if (value?.id === current.current?.id && current.current?.status !== "running" && value?.status === "running") return;
    ++revision.current;
    current.current = value; setJob(value);
    if (value?.status === "finished" && refreshed.current !== value.id) {
      refreshed.current = value.id; void refreshCatalog();
    }
  }, [refreshCatalog]);
  useEffect(() => {
    live.current = true;
    let disposed = false;
    let cleanup: (() => void) | undefined;
    const read = async () => {
      const version = revision.current;
      try { const value = await commandBus.getTtsExport(); if (!disposed && version === revision.current) apply(value); }
      catch (error) { if (!disposed) setError(`转换状态读取失败：${error}`); }
    };
    void read();
    void listenObjectEvents((event) => {
      const payload = event.payload as { schema_id?: string; job?: TtsExportStatus } | undefined;
      if (!disposed && payload?.schema_id === "elaina.tts.export" && payload.job) apply(payload.job);
    }).then((stop) => { if (disposed) stop(); else cleanup = stop; }).catch(() => {});
    const timer = window.setInterval(() => { if (current.current?.status === "running") void read(); }, 1500);
    return () => { disposed = true; live.current = false; cleanup?.(); window.clearInterval(timer); };
  }, [apply]);
  const start = async (model: string) => {
    setBusy(true); setError("");
    const version = revision.current;
    try { const value = await commandBus.startTtsExport(model); if (version === revision.current) apply(value); }
    catch (error) { if (live.current) setError(`无法开始转换：${error}`); }
    finally { if (live.current) setBusy(false); }
  };
  const cancel = async () => {
    if (!current.current) return;
    setBusy(true); setError("");
    try { await commandBus.cancelTtsExport(current.current.id); }
    catch (error) { if (live.current) setError(`取消失败：${error}`); }
    finally { if (live.current) setBusy(false); }
  };
  return { job, busy, error, start, cancel, refreshCatalog };
}
