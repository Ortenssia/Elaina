import { isDismissKey } from "../../Service/companionKeys";
import { useState, useCallback, useRef, useEffect } from "react";

/**
 * Provides an async confirmation dialog that replaces browser-native
 * `confirm()`. The returned `confirmAction` function returns a Promise
 * that resolves to `true` (confirmed) or `false` (cancelled).
 *
 * Usage:
 *   const { confirmAction, ConfirmDialog } = useConfirmable();
 *   // pass confirmAction into domain hooks
 *   // render <ConfirmDialog /> in the panel
 */
export function useConfirmable() {
  const [state, setState] = useState<{
    isOpen: boolean;
    message: string;
    confirmLabel?: string;
    danger?: boolean;
  }>({ isOpen: false, message: "" });

  const resolverRef = useRef<((result: boolean) => void) | null>(null);

  const confirmAction = useCallback(
    (message: string, options?: { confirmLabel?: string; danger?: boolean }): Promise<boolean> => {
      return new Promise<boolean>((resolve) => {
        resolverRef.current = resolve;
        setState({
          isOpen: true,
          message,
          confirmLabel: options?.confirmLabel,
          danger: options?.danger,
        });
      });
    },
    [],
  );

  const handleConfirm = useCallback(() => {
    setState((prev) => ({ ...prev, isOpen: false }));
    resolverRef.current?.(true);
    resolverRef.current = null;
  }, []);

  const handleCancel = useCallback(() => {
    setState((prev) => ({ ...prev, isOpen: false }));
    resolverRef.current?.(false);
    resolverRef.current = null;
  }, []);

  useEffect(() => {
    if (!state.isOpen) return;
    const dismiss = (event: KeyboardEvent) => {
      if (!isDismissKey(event)) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      handleCancel();
    };
    window.addEventListener("keydown", dismiss, true);
    return () => window.removeEventListener("keydown", dismiss, true);
  }, [state.isOpen, handleCancel]);

  const ConfirmDialog = (
    <SettingsConfirmDialog
      isOpen={state.isOpen}
      message={state.message}
      confirmLabel={state.confirmLabel}
      danger={state.danger}
      onConfirm={handleConfirm}
      onCancel={handleCancel}
    />
  );

  return { confirmAction, ConfirmDialog };
}

// ── Confirm Dialog Component ────────────────────────────────────────

interface SettingsConfirmDialogProps {
  isOpen: boolean;
  message: string;
  confirmLabel?: string;
  danger?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}

function SettingsConfirmDialog({
  isOpen,
  message,
  confirmLabel = "确定",
  danger = false,
  onConfirm,
  onCancel,
}: SettingsConfirmDialogProps) {
  if (!isOpen) return null;

  return (
    <div className="fixed inset-0 z-[9999] flex items-center justify-center bg-black/55 backdrop-blur-sm">
      <div className="mx-4 w-full max-w-sm rounded-2xl border border-[var(--elaina-border-glass)] bg-[#1a1030] p-5 shadow-[0_16px_48px_rgba(0,0,0,0.7)]">
        <p className="text-sm leading-relaxed text-[var(--elaina-text-main)]">{message}</p>
        <div className="mt-5 flex justify-end gap-3">
          <button
            onClick={onCancel}
            className="rounded-lg border border-white/15 bg-white/5 px-4 py-1.5 text-xs font-bold text-[var(--elaina-text-muted)] transition-colors hover:bg-white/10"
          >
            取消
          </button>
          <button
            onClick={onConfirm}
            className={`rounded-lg px-4 py-1.5 text-xs font-bold text-white transition-colors ${
              danger
                ? "bg-red-600/90 hover:bg-red-500 shadow-[0_2px_8px_rgba(220,38,38,0.3)]"
                : "bg-emerald-600/90 hover:bg-emerald-500 shadow-[0_2px_8px_rgba(5,150,105,0.3)]"
            }`}
          >
            {confirmLabel}
          </button>
        </div>
      </div>
    </div>
  );
}
