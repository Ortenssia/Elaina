import { useEffect, useRef, useState } from "react";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";

interface Props {
  onQuit: () => void | Promise<void>;
  closeDisabled?: boolean;
  closeLabel?: string;
  closeTitle?: string;
  closeNavigation?: string;
  variant?: "default" | "folio" | "parchment";
}

/** Delicate Wandering Witch filigree minimize glyph: gilded fold line with centered diamond bead. */
const FiligreeMinimizeIcon = () => (
  <svg width="15" height="15" viewBox="0 0 18 18" fill="none" aria-hidden="true">
    <path d="M3.5 11.5 H7.2 M10.8 11.5 H14.5" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" />
    <path d="M9 9.5 L10.8 11.5 L9 13.5 L7.2 11.5 Z" stroke="currentColor" strokeWidth="1.1" fill="#7CC2F0" fillOpacity="0.45" />
    <circle cx="3.5" cy="11.5" r="0.7" fill="currentColor" />
    <circle cx="14.5" cy="11.5" r="0.7" fill="currentColor" />
  </svg>
);

/** Delicate Wandering Witch filigree maximize / restore glyph: chamfered star-frame. */
const FiligreeMaximizeIcon = ({ restored }: { restored: boolean }) =>
  restored ? (
    <svg width="15" height="15" viewBox="0 0 18 18" fill="none" aria-hidden="true">
      <path d="M6.5 5.2 V4.2 C6.5 3.6 7 3.2 7.6 3.2 H13.8 C14.4 3.2 14.8 3.6 14.8 4.2 V10.4 C14.8 11 14.4 11.5 13.8 11.5 H12.8" stroke="currentColor" strokeWidth="1.2" strokeLinecap="round" />
      <rect x="3.4" y="6.3" width="8.3" height="8.3" rx="1.5" stroke="currentColor" strokeWidth="1.25" />
      <path d="M7.55 8.8 L8.25 10.45 L7.55 12.1 L6.85 10.45 Z" fill="#7CC2F0" fillOpacity="0.72" />
    </svg>
  ) : (
    <svg width="15" height="15" viewBox="0 0 18 18" fill="none" aria-hidden="true">
      <path d="M3.5 6.8 V4.6 C3.5 3.9 4 3.5 4.7 3.5 H6.8" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" />
      <path d="M11.2 3.5 H13.3 C14 3.5 14.5 3.9 14.5 4.6 V6.8" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" />
      <path d="M14.5 11.2 V13.4 C14.5 14.1 14 14.5 13.3 14.5 H11.2" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" />
      <path d="M6.8 14.5 H4.7 C4 14.5 3.5 14.1 3.5 13.4 V11.2" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" />
      <path d="M9 6.6 L9.9 8.1 L11.4 9 L9.9 9.9 L9 11.4 L8.1 9.9 L6.6 9 L8.1 8.1 Z" fill="currentColor" fillOpacity="0.82" />
      <circle cx="9" cy="9" r="0.95" fill="#7CC2F0" />
    </svg>
  );

/** Delicate Wandering Witch filigree farewell/close glyph: crossed star-seal. */
const FiligreeCloseIcon = () => (
  <svg width="15" height="15" viewBox="0 0 18 18" fill="none" aria-hidden="true">
    <path d="M4.6 4.6 L13.4 13.4 M13.4 4.6 L4.6 13.4" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" />
    <path d="M9 6.7 L10.3 9 L9 11.3 L7.7 9 Z" fill="#1B1724" stroke="currentColor" strokeWidth="1" />
    <circle cx="9" cy="9" r="0.95" fill="currentColor" />
  </svg>
);

export default function WindowControls({
  onQuit,
  closeDisabled = false,
  closeLabel = "退出应用",
  closeTitle = "退出伊蕾娜",
  closeNavigation,
  variant = "default",
}: Props) {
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
  const isFolio = variant === "folio";
  const isParchment = variant === "parchment";
  const hitAttr = isFolio ? { "data-brooch-hit": "" } : {};
  const buttonClass = isFolio
    ? "pointer-events-auto flex h-6 w-6 items-center justify-center rounded-full border border-[#C4A265]/24 bg-[#241E2E]/72 text-[#D8CBB8] transition-all duration-150 cursor-pointer hover:border-[#DFC086]/65 hover:bg-[#C4A265]/18 hover:text-[#F4DEAF] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[#7CC2F0] disabled:cursor-not-allowed disabled:opacity-35"
    : isParchment
      ? "flex h-7 w-7 items-center justify-center rounded-full border border-transparent text-[#5C4E42] transition-all duration-150 cursor-pointer hover:border-[#C5A265]/45 hover:bg-[#EFE7D6] hover:text-[#2C241E] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[#38487E] disabled:cursor-not-allowed disabled:opacity-35"
      : "flex h-7 w-7 items-center justify-center rounded-full border border-transparent text-[#DDD6DF]/82 transition-all duration-150 cursor-pointer hover:border-[#C4A265]/42 hover:bg-[#C4A265]/18 hover:text-[#DFC086] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[#7CC2F0] disabled:cursor-not-allowed disabled:opacity-35";
  const closeHoverClass = isParchment
    ? "hover:border-[#A13E4C]/55 hover:bg-[#A13E4C]/12 hover:text-[#8E2F3D]"
    : "hover:border-[#C86474]/60 hover:bg-[#9E3B49]/36 hover:text-[#FCE7EA]";

  return (
    <div
      className={`relative flex shrink-0 items-center ${isFolio ? "gap-1.5" : "gap-1"}`}
      data-no-drag
      role="group"
      aria-label="窗口控制"
    >
      <button
        type="button"
        {...hitAttr}
        className={buttonClass}
        title="最小化"
        aria-label="最小化窗口"
        disabled={busy}
        onClick={(e) => { e.stopPropagation(); void operate("最小化", () => appWindow.minimize()); }}
      >
        <FiligreeMinimizeIcon />
      </button>
      <button
        type="button"
        {...hitAttr}
        className={buttonClass}
        title={maximized === true ? "还原" : maximized === false ? "最大化" : "最大化或还原"}
        aria-label={maximized === true ? "还原窗口" : maximized === false ? "最大化窗口" : "最大化或还原窗口"}
        aria-pressed={maximized == null ? undefined : maximized}
        data-window-maximized={maximized == null ? "unknown" : String(maximized)}
        disabled={busy}
        onClick={(e) => { e.stopPropagation(); void operate("切换窗口大小", async () => { await appWindow.toggleMaximize(); await observeMaximum(); }); }}
      >
        <FiligreeMaximizeIcon restored={maximized === true} />
      </button>
      <button
        type="button"
        {...hitAttr}
        className={`${buttonClass} ${closeHoverClass}`}
        title={closeTitle}
        aria-label={closeLabel}
        data-conversation-navigation={closeNavigation}
        disabled={closeDisabled || busy}
        onClick={(e) => { e.stopPropagation(); if (!closeDisabled) void operate("关闭窗口", onQuit); }}
      >
        <FiligreeCloseIcon />
      </button>
      {error && <p data-window-control-error role="status" aria-live="polite" className="absolute right-0 top-full z-40 mt-2 w-72 rounded-xl border border-[#9E3B49]/50 bg-[rgba(29,25,34,0.96)] p-3 text-xs leading-6 text-[#F5C2CA] shadow-lg">{error}</p>}
    </div>
  );
}
