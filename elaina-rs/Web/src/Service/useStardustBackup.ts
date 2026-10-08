import { useCallback, useEffect, useRef, useState } from "react";
import { commandBus } from "./commandBus";
import type { StardustBackupStatus } from "./stardustBackupTypes";

/** Local operations and backend scheduling share one visible busy state. */
export function useStardustBackup(disabled: boolean, onBusyChange?: (busy: boolean) => void) {
  const [status, setStatus] = useState<StardustBackupStatus | null>(null);
  const [reading, setReading] = useState(true);
  const [pending, setPending] = useState<"backup" | "directory" | null>(null);
  const [readError, setReadError] = useState("");
  const [actionError, setActionError] = useState("");
  const [message, setMessage] = useState("");
  const alive = useRef(true), reads = useRef(0), lock = useRef(false);
  const current = useRef({ disabled, status, reading });
  current.current = { disabled, status, reading };
  const busy = pending !== null || status?.running === true;

  const refresh = useCallback(async () => {
    const read = ++reads.current;
    setReading(true);
    try {
      const next = await commandBus.getStardustBackupStatus();
      if (!alive.current || read !== reads.current) return;
      setStatus(next);
      setReadError("");
    } catch (error) {
      if (alive.current && read === reads.current) setReadError(`备份状态读取失败：${String(error)}`);
    } finally {
      if (alive.current && read === reads.current) setReading(false);
    }
  }, []);

  useEffect(() => {
    alive.current = true;
    void refresh();
    const focus = () => void refresh();
    window.addEventListener("focus", focus);
    return () => { alive.current = false; ++reads.current; window.removeEventListener("focus", focus); };
  }, [refresh]);
  useEffect(() => {
    const timer = window.setInterval(() => void refresh(), status?.running ? 2_000 : 30_000);
    return () => window.clearInterval(timer);
  }, [refresh, status?.running]);
  useEffect(() => { onBusyChange?.(busy); }, [busy, onBusyChange]);
  useEffect(() => () => onBusyChange?.(false), [onBusyChange]);
  // A saved schedule can change the next due time without changing the draft.
  useEffect(() => { if (!disabled && current.current.status) void refresh(); }, [disabled, refresh]);

  const begin = (operation: "backup" | "directory") => {
    if (lock.current || current.current.disabled || current.current.reading || current.current.status?.running) return false;
    lock.current = true;
    ++reads.current; // A pre-operation read cannot replace its result.
    setReading(false);
    setPending(operation);
    setActionError("");
    setMessage("");
    onBusyChange?.(true);
    return true;
  };
  const finish = () => { lock.current = false; if (alive.current) setPending(null); };

  const create = async (directory: string) => {
    if (!directory.trim() || !begin("backup")) return;
    try {
      const report = await commandBus.createStardustBackup(directory);
      if (!alive.current) return;
      setStatus((previous) => ({
        running: false, lastAttempt: report.createdAt, nextDue: previous?.nextDue ?? null,
        lastSuccess: report, error: null, retentionWarning: null,
      }));
      setMessage("备份已完成。");
    } catch (error) {
      if (alive.current) setActionError(`备份失败：${String(error)}`);
    } finally {
      if (alive.current) await refresh();
      finish();
    }
  };
  const chooseDirectory = async (directory: string): Promise<string | null> => {
    if (!begin("directory")) return null;
    try {
      return await commandBus.pickStardustOutputDirectory(directory.trim() ? directory : undefined);
    } catch (error) {
      if (alive.current) setActionError(`目录选择失败：${String(error)}`);
      return null;
    } finally { finish(); }
  };

  return { status, reading, pending, busy, readError, actionError, message, refresh, create, chooseDirectory };
}
