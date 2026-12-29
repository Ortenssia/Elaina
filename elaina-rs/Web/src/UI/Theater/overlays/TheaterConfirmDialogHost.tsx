import React, { useEffect, useRef, useState } from "react";
import { GrimoireButton } from "../../Grimoire/GrimoireControls";
import { theaterFoley } from "../theaterFoley";
import { XIcon } from "../TheaterIcons";
import {
  resolveActiveTheaterConfirm,
  subscribeTheaterConfirm,
  type PendingTheaterConfirm,
} from "../theaterConfirmStore";

/**
 * Theme-adaptive in-app confirmation modal mounted inside `.theater-stage-root`
 * so `.parchment-page.theater-subpanel` automatically matches Parchment,
 * Modern Chrome Light, Adaptive Dark, and Nocturne themes — completely replacing
 * native WebView2 `tauri.localhost 显示` `window.confirm()` dialogs.
 */
export const TheaterConfirmDialogHost: React.FC = () => {
  const [pending, setPending] = useState<PendingTheaterConfirm | null>(null);
  const dialogRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => subscribeTheaterConfirm(setPending), []);

  useEffect(() => {
    if (!pending) return;
    const raf = window.requestAnimationFrame(() => {
      dialogRef.current?.focus();
    });
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        theaterFoley.playClick("soft");
        resolveActiveTheaterConfirm(false);
      } else if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
        e.preventDefault();
        e.stopPropagation();
        theaterFoley.playClick("brass");
        resolveActiveTheaterConfirm(true);
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.cancelAnimationFrame(raf);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [pending]);

  if (!pending) return null;

  const isDanger = pending.tone === "danger";

  return (
    <div
      data-testid="theater-confirm-backdrop"
      onClick={() => {
        theaterFoley.playClick("soft");
        resolveActiveTheaterConfirm(false);
      }}
      className="fixed inset-0 z-[var(--th-z-confirm,120)] flex items-center justify-center bg-[var(--th-bg-overlay)] backdrop-blur-[2px] p-4"
    >
      <div
        ref={dialogRef}
        tabIndex={-1}
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="theater-confirm-title"
        aria-describedby="theater-confirm-message"
        data-testid="theater-confirm-dialog"
        onClick={(e) => e.stopPropagation()}
        style={{ boxShadow: "var(--th-shadow-popover)" }}
        className="grimoire-sheet theater-subpanel w-full max-w-[420px] rounded-xl border border-[var(--th-border-strong)] bg-[var(--th-bg-surface)] text-[var(--th-ink-primary)] overflow-hidden outline-none"
      >
        <div className="flex items-start justify-between gap-3 border-b border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-4 py-3">
          <div className="flex items-center gap-2.5 min-w-0">
            <span
              className={`inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border ${
                isDanger
                  ? "border-[var(--th-danger)]/50 bg-[var(--th-danger-soft)] text-[var(--th-danger)]"
                  : "border-[var(--th-border-strong)] bg-[var(--th-accent-soft)] text-[var(--th-accent)]"
              }`}
            >
              <svg
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                strokeWidth="2"
                strokeLinecap="round"
                strokeLinejoin="round"
                className="h-4 w-4"
                aria-hidden="true"
              >
                <path d="M10.29 3.86 1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0Z" />
                <line x1="12" y1="9" x2="12" y2="13" />
                <line x1="12" y1="17" x2="12.01" y2="17" />
              </svg>
            </span>
            <h3
              id="theater-confirm-title"
              style={{ fontFamily: "var(--font-display)" }}
              className="truncate text-[14.5px] font-semibold tracking-[0.02em] text-[var(--th-ink-primary)]"
            >
              {pending.title}
            </h3>
          </div>
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
              resolveActiveTheaterConfirm(false);
            }}
            aria-label="关闭确认弹窗"
            className="inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-md border border-[var(--th-border)] bg-[var(--th-bg-elevated)] text-[var(--th-ink-muted)] transition-colors hover:bg-[var(--th-bg-hover)] hover:text-[var(--th-ink-primary)] cursor-pointer"
          >
            <XIcon className="h-3.5 w-3.5" />
          </button>
        </div>

        <div className="px-4 py-4">
          <p
            id="theater-confirm-message"
            className="text-[13.5px] leading-[1.7] text-[var(--th-ink-secondary)] whitespace-pre-wrap break-words"
          >
            {pending.message}
          </p>
        </div>

        <div className="flex items-center justify-end gap-2 border-t border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-4 py-3">
          <GrimoireButton
            variant="parchment"
            size="sm"
            onClick={() => {
              theaterFoley.playClick("soft");
              resolveActiveTheaterConfirm(false);
            }}
          >
            {pending.cancelLabel}
          </GrimoireButton>
          <GrimoireButton
            variant="seal"
            size="sm"
            onClick={() => {
              theaterFoley.playClick("brass");
              resolveActiveTheaterConfirm(true);
            }}
          >
            {pending.confirmLabel}
          </GrimoireButton>
        </div>
      </div>
    </div>
  );
};
