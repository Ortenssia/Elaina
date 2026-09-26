import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";

export default function WindowControls({ onQuit }: { onQuit: () => void }) {
  const appWindow = getCurrentWebviewWindow();
  const buttonClass = "flex h-8 w-8 items-center justify-center rounded-full text-violet-100/90 transition-colors hover:bg-white/15 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-violet-300";

  return (
    <div
      className="flex shrink-0 items-center gap-1"
      data-no-drag
      role="group"
      aria-label="窗口控制"
    >
      <button
        type="button"
        className={buttonClass}
        title="最小化"
        aria-label="最小化窗口"
        onClick={() => void appWindow.minimize().catch((error) => console.warn("Window minimize failed:", error))}
      >
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.7" aria-hidden="true"><path d="M3 12h10" /></svg>
      </button>
      <button
        type="button"
        className={buttonClass}
        title="最大化或还原"
        aria-label="最大化或还原窗口"
        onClick={() => void appWindow.toggleMaximize().catch((error) => console.warn("Window maximize failed:", error))}
      >
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5" aria-hidden="true"><rect x="3" y="3" width="10" height="10" rx="1.5" /></svg>
      </button>
      <button
        type="button"
        className={`${buttonClass} hover:bg-red-500/70`}
        title="退出伊蕾娜"
        aria-label="退出应用"
        onClick={onQuit}
      >
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" aria-hidden="true"><path d="M4 4l8 8M12 4l-8 8" /></svg>
      </button>
    </div>
  );
}
