/**
 * Lightweight imperative confirm-dialog store for Theater (replaces native
 * `window.confirm` / `tauri.localhost` WebView2 popups with a theme-adaptive
 * in-app Grimoire/Theater modal dialog).
 */

export type TheaterConfirmTone = "warning" | "danger" | "info";

export interface TheaterConfirmOptions {
  title?: string;
  message: string;
  confirmLabel?: string;
  cancelLabel?: string;
  tone?: TheaterConfirmTone;
}

export interface PendingTheaterConfirm {
  id: number;
  title: string;
  message: string;
  confirmLabel: string;
  cancelLabel: string;
  tone: TheaterConfirmTone;
  resolve: (confirmed: boolean) => void;
}

type Listener = (pending: PendingTheaterConfirm | null) => void;

let nextConfirmId = 1;
const queue: PendingTheaterConfirm[] = [];
const listeners = new Set<Listener>();

function currentPending(): PendingTheaterConfirm | null {
  return queue[0] ?? null;
}

function notify(): void {
  const head = currentPending();
  for (const listener of listeners) {
    listener(head);
  }
}

export function subscribeTheaterConfirm(listener: Listener): () => void {
  listeners.add(listener);
  listener(currentPending());
  return () => {
    listeners.delete(listener);
  };
}

/**
 * Show a theme-adaptive Theater confirmation dialog and resolve `true` if the
 * user confirms, or `false` if cancelled/dismissed.
 */
export function confirmTheaterAction(
  input: string | TheaterConfirmOptions,
): Promise<boolean> {
  const opts: TheaterConfirmOptions =
    typeof input === "string" ? { message: input } : input;

  // Fallback only if no `<TheaterConfirmDialogHost />` is mounted (e.g. isolated tests).
  if (listeners.size === 0) {
    return Promise.resolve(true);
  }

  return new Promise<boolean>((resolve) => {
    queue.push({
      id: nextConfirmId++,
      title: opts.title?.trim() || "放弃未保存的修改？",
      message: opts.message,
      confirmLabel: opts.confirmLabel?.trim() || "确定放弃",
      cancelLabel: opts.cancelLabel?.trim() || "继续编辑",
      tone: opts.tone ?? "warning",
      resolve,
    });
    if (queue.length === 1) {
      notify();
    }
  });
}

export function resolveActiveTheaterConfirm(confirmed: boolean): void {
  const head = queue.shift();
  if (!head) return;
  notify();
  head.resolve(confirmed);
}
