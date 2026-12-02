import { useEffect, useRef, useState } from "react";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";

interface Props {
  onQuit: () => void | Promise<void>;
  closeDisabled?: boolean;
  closeLabel?: string;
  closeTitle?: string;
  closeNavigation?: string;
}

export default function WindowControls({ onQuit, closeDisabled = false, closeLabel = "退出应用", closeTitle = "退出伊蕾娜", closeNavigation }: Props) {
  const appWindow = useRef(getCurrentWebviewWindow()).current;
  const [maximized, setMaximized] = useState<boolean | null>(null), [busy, setBusy] = useState(false), [error, setError] = useState("");
  const alive = useRef(false), revision = useRef(0), lock = useRef(false);
  const observeMaximum = async () => {
    const token = ++revision.current;
    try {
      const actual = await appWindow.isMaximized();
      if (alive.current && token === revision.current) { if (typeof actual !== "boolean") throw new Error("窗口状态不可用"); setMaximized(actual); }
    } catch (reason) { if (alive.current && token === revision.current) setError(`无法读取窗口状态：${String(reason)}`); }
  };
  useEffect(() => {
    alive.current = true; void observeMaximum(); let disposed = false, unlisten: (() => void) | undefined;
    void appWindow.onResized(() => void observeMaximum()).then((cleanup) => { if (disposed) cleanup(); else unlisten = cleanup; }).catch((reason) => { if (!disposed) setError(`无法观察窗口状态：${String(reason)}`); });
    return () => { disposed = true; alive.current = false; ++revision.current; unlisten?.(); };
  }, [appWindow]);
  const operate = async (label: string, operation: () => void | Promise<void>) => {
    if (lock.current) return;
    lock.current = true; setBusy(true); setError("");
    try { await operation(); }
    catch (reason) { if (alive.current) setError(`${label}失败：${String(reason)}`); }
    finally { lock.current = false; if (alive.current) setBusy(false); }
  };
  const buttonClass = "flex h-7 w-7 items-center justify-center rounded-full text-[#465166] transition-colors hover:bg-[#3B6CC4]/13 hover:text-[#1A2130] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[#3B6CC4] disabled:cursor-not-allowed disabled:opacity-35";

  return (
    <div
      className="relative flex shrink-0 items-center gap-0.5"
      data-no-drag
      role="group"
      aria-label="窗口控制"
    >
      <button
        type="button"
        className={buttonClass}
        title="最小化"
        aria-label="最小化窗口"
        disabled={busy}
        onClick={() => void operate("最小化", () => appWindow.minimize())}
      >
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.7" aria-hidden="true"><path d="M3 12h10" /></svg>
      </button>
      <button
        type="button"
        className={buttonClass}
        title={maximized === true ? "还原" : maximized === false ? "最大化" : "最大化或还原"}
        aria-label={maximized === true ? "还原窗口" : maximized === false ? "最大化窗口" : "最大化或还原窗口"}
        aria-pressed={maximized == null ? undefined : maximized}
        data-window-maximized={maximized == null ? "unknown" : String(maximized)}
        disabled={busy}
        onClick={() => void operate("切换窗口大小", async () => { await appWindow.toggleMaximize(); await observeMaximum(); })}
      >
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" aria-hidden="true"><rect x="3" y="3" width="10" height="10" rx="1.5" /></svg>
      </button>
      <button
        type="button"
        className={`${buttonClass} hover:bg-[#D94C4C]/15 hover:text-[#B83232]`}
        title={closeTitle}
        aria-label={closeLabel}
        data-conversation-navigation={closeNavigation}
        disabled={closeDisabled || busy}
        onClick={() => { if (!closeDisabled) void operate("关闭窗口", onQuit); }}
      >
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" aria-hidden="true"><path d="M4 4l8 8M12 4l-8 8" /></svg>
      </button>
      {error && <p data-window-control-error role="status" aria-live="polite" className="absolute right-0 top-full z-40 mt-2 w-72 rounded-xl border border-white/45 ring-1 ring-[#C94A5A]/25 bg-[rgba(236,240,247,0.88)] backdrop-blur-xl p-3 text-xs leading-6 text-[#9E2A38] shadow-lg">{error}</p>}
    </div>
  );
}
