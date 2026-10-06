import { useEffect, useRef, type RefObject } from "react";

/** Shortcuts of a chat or translation view, shown in the command palette. */
export const STARDUST_CHAT_SHORTCUTS = [
  ["Ctrl+Shift+O", "新话题"],
  ["Shift+Esc", "聚焦输入框"],
  ["Alt+R", "重新生成最后的回答"],
  ["Esc", "停止正在生成的回答"],
] as const;

export interface StardustChatShortcutActions {
  newTopic: () => void;
  regenerate: () => void;
  stopAll: () => void;
  /** Whether any answer is still streaming. */
  streaming: () => boolean;
}

/**
 * Keyboard shortcuts for the view rendered under `root`, active only while it
 * is shown (a hidden kept-alive view has no layout). They run in the capture
 * phase, before the window's Escape navigation, and leave keys alone while a
 * menu, dialog or the composer's model list is open.
 */
export function useStardustChatShortcuts(root: RefObject<HTMLElement | null>, composer: RefObject<HTMLTextAreaElement | null>, actions: StardustChatShortcutActions) {
  const latest = useRef(actions);
  latest.current = actions;
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const element = root.current;
      if (!element || element.offsetParent === null || event.defaultPrevented || event.isComposing) return;
      const command = event.ctrlKey || event.metaKey;
      const overlay = !!document.querySelector('[role="dialog"], [role="menu"], [cmdk-root]');
      const take = (run: () => void) => { event.preventDefault(); run(); };
      if (command && event.shiftKey && !event.altKey && event.code === "KeyO") return take(latest.current.newTopic);
      if (event.altKey && !command && !event.shiftKey && event.code === "KeyR") return take(latest.current.regenerate);
      if (event.key !== "Escape" || command || event.altKey || overlay) return;
      if (event.shiftKey) return take(() => composer.current?.focus());
      if (latest.current.streaming()) take(latest.current.stopAll);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [root, composer]);
}
