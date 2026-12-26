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
      if (resolverRef.current) {
        const prevResolve = resolverRef.current;
        resolverRef.current = null;
        prevResolve(false);
      }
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

  useEffect(() => () => {
    if (resolverRef.current) {
      const prevResolve = resolverRef.current;
      resolverRef.current = null;
      prevResolve(false);
    }
  }, []);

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
    <div className="fixed inset-0 z-[9999] flex items-center justify-center bg-[#2C241E]/40">
      <div className="parchment-page mx-4 w-full max-w-sm rounded-2xl border border-[#C5A265]/60 p-5 shadow-[0_18px_44px_rgba(52,38,24,0.26)]">
        <p className="text-sm leading-relaxed text-[#2F2722]">{message}</p>
        <div className="mt-5 flex justify-end gap-3">
          <button
            onClick={onCancel}
            className="rounded-lg border border-[#C5A265]/46 bg-[#FDFBF6] px-4 py-1.5 text-xs font-semibold text-[#5C4E42] transition-colors hover:bg-[#EFE7D6] cursor-pointer"
          >
            取消
          </button>
          <button
            onClick={onConfirm}
            className={`rounded-lg px-4 py-1.5 text-xs font-semibold text-[#FBF7EE] transition-colors cursor-pointer ${
              danger
                ? "bg-[#A13E4C] hover:bg-[#8E2F3D]"
                : "bg-[#38487E] hover:bg-[#2F3D6E]"
            }`}
          >
            {confirmLabel}
          </button>
        </div>
      </div>
    </div>
  );
}
