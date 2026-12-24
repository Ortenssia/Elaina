import React, { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { theaterFoley } from "./theaterFoley";

export interface TheaterQuillComposerProps {
  disabled: boolean;
  sending: boolean;
  stopping?: boolean;
  compact?: boolean;
  cleanModern?: boolean;
  modernStage?: boolean;
  collapsed?: boolean;
  onToggleCollapsed?: () => void;
  placeholder?: string;
  footerLeft?: React.ReactNode;
  restoreDraft?: { id: number; text: string; mode?: "replace_empty" | "replace" | "append" } | null;
  focusNonce?: number;
  onSubmitText: (content: string) => void;
  onStop?: () => void;
}

/**
 * Isolated Quill Stationery Composer so keystrokes, mirror caret measurement,
 * and quill animation NEVER re-render BackdropStage, MascotCanvas, or manuscript prose.
 */
export const TheaterQuillComposer = React.memo(function TheaterQuillComposer({
  disabled,
  sending,
  stopping,
  compact = false,
  cleanModern = false,
  modernStage = false,
  collapsed = false,
  onToggleCollapsed,
  placeholder,
  footerLeft,
  restoreDraft,
  focusNonce,
  onSubmitText,
  onStop,
}: TheaterQuillComposerProps) {
  const [inputText, setInputText] = useState("");
  const [caretIndex, setCaretIndex] = useState(0);
  const [inputFocused, setInputFocused] = useState(false);
  const [quillPos, setQuillPos] = useState({ left: 320, top: -24 });
  const [quillScribbling, setQuillScribbling] = useState(false);
  const [sealStamped, setSealStamped] = useState(false);
  const [sheetFlicking, setSheetFlicking] = useState(false);
  const [flickDragDy, setFlickDragDy] = useState(0);

  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const caretMarkerRef = useRef<HTMLSpanElement | null>(null);
  const quillTimerRef = useRef<number | null>(null);
  const flickStartYRef = useRef<number | null>(null);
  const lastRestoredDraftIdRef = useRef<number>(0);

  useEffect(() => {
    if (!restoreDraft || restoreDraft.id === lastRestoredDraftIdRef.current) return;
    lastRestoredDraftIdRef.current = restoreDraft.id;
    let nextLength = restoreDraft.text.length;
    setInputText((prev) => {
      if (restoreDraft.mode === "replace") {
        nextLength = restoreDraft.text.length;
        return restoreDraft.text;
      }
      if (restoreDraft.mode === "append") {
        const joined =
          prev.trim().length > 0
            ? `${prev.replace(/\s+$/, "")}\n${restoreDraft.text}`
            : restoreDraft.text;
        nextLength = joined.length;
        return joined;
      }
      if (prev.trim().length === 0) {
        nextLength = restoreDraft.text.length;
        return restoreDraft.text;
      }
      nextLength = prev.length;
      return prev;
    });
    setCaretIndex(nextLength);
    window.setTimeout(() => {
      const ta = textareaRef.current;
      if (!ta) return;
      ta.focus();
      const end = ta.value.length;
      ta.setSelectionRange(end, end);
    }, 0);
  }, [restoreDraft]);

  useEffect(() => {
    if (!focusNonce) return;
    const ta = textareaRef.current;
    if (!ta || ta.disabled) return;
    ta.focus();
    const end = ta.value.length;
    ta.setSelectionRange(end, end);
  }, [focusNonce]);

  const syncQuillToCaret = useCallback(
    (animateScribble: boolean) => {
      if (modernStage) return;
      const marker = caretMarkerRef.current;
      const ta = textareaRef.current;
      if (!marker || !ta) return;

      const nibOffsetX = 6;
      const nibOffsetY = 43;
      const scrollTop = ta.scrollTop || 0;
      const maxX = Math.max(24, ta.clientWidth - 28);
      const maxY = Math.max(20, ta.clientHeight - 6);

      // When unfocused & empty, rest the quill calmly on the right margin away from the left placeholder.
      const isEmptyIdle = !inputFocused && ta.value.length === 0;
      const rawX = isEmptyIdle
        ? Math.max(88, ta.clientWidth - 46)
        : Math.min(maxX, Math.max(4, marker.offsetLeft));
      const rawBaselineY = isEmptyIdle
        ? 24
        : Math.min(maxY, Math.max(18, marker.offsetTop - scrollTop + 19));

      setQuillPos({
        left: Math.round(rawX - nibOffsetX),
        top: Math.round(rawBaselineY - nibOffsetY),
      });

      if (animateScribble) {
        setQuillScribbling(true);
        if (quillTimerRef.current !== null) {
          window.clearTimeout(quillTimerRef.current);
        }
        quillTimerRef.current = window.setTimeout(() => {
          setQuillScribbling(false);
          quillTimerRef.current = null;
        }, 125);
      }
    },
    [inputFocused, modernStage],
  );

  // Resize textarea height strictly when user edits text (never on parent streaming ticks!)
  useLayoutEffect(() => {
    const ta = textareaRef.current;
    if (!ta) return;
    ta.style.height = "auto";
    const minH = compact ? 26 : 34;
    const maxH = compact ? 68 : 82;
    ta.style.height = `${Math.min(maxH, Math.max(minH, ta.scrollHeight))}px`;
  }, [inputText, compact]);

  useLayoutEffect(() => {
    if (modernStage) return;
    syncQuillToCaret(false);
  }, [inputText, caretIndex, inputFocused, modernStage, syncQuillToCaret]);

  useEffect(() => {
    if (modernStage) return;
    const onResize = () => syncQuillToCaret(false);
    window.addEventListener("resize", onResize);
    return () => {
      window.removeEventListener("resize", onResize);
      if (quillTimerRef.current !== null) window.clearTimeout(quillTimerRef.current);
    };
  }, [modernStage, syncQuillToCaret]);

  const commit = useCallback(
    (viaFlick: boolean) => {
      if (disabled || sending) return;
      const content = inputText.trim();
      if (!content) return;
      if (modernStage) {
        theaterFoley.playClick("soft");
      } else {
        theaterFoley.playWaxSeal();
        setSealStamped(true);
        if (viaFlick) setSheetFlicking(true);
        window.setTimeout(() => {
          setSealStamped(false);
          setSheetFlicking(false);
        }, 360);
      }
      setInputText("");
      setCaretIndex(0);
      onSubmitText(content);
    },
    [disabled, sending, inputText, modernStage, onSubmitText],
  );

  const quillRotation = quillScribbling
    ? -10
    : !inputFocused && inputText.length === 0
      ? 28
      : !inputFocused
        ? 14
        : 0;
  const quillLift = quillScribbling ? -2 : 0;

  if (collapsed && !sending) {
    return (
      <div
        className={
          modernStage
            ? "relative z-20 flex items-center justify-between gap-2 rounded-[10px] border px-2.5 py-1 text-[11px]"
            : "relative z-20 flex items-center justify-between gap-2 rounded-[8px] border border-[#C5A265]/42 bg-[#F8F1E3]/92 px-2.5 py-1 text-[11px] text-[#6B5742]"
        }
        style={
          modernStage
            ? {
                borderColor: "var(--card-border, rgba(148, 163, 184, 0.30))",
                backgroundColor: "var(--card-tint, rgba(107, 114, 128, 0.05))",
              }
            : undefined
        }
      >
        <div className="flex min-w-0 flex-1 items-center gap-2 overflow-hidden">
          {footerLeft}
        </div>
        <button
          type="button"
          onClick={() => {
            theaterFoley.playClick("soft");
            onToggleCollapsed?.();
          }}
          className={
            modernStage
              ? "theater-modern-pill shrink-0"
              : "shrink-0 inline-flex items-center gap-1 rounded-md border border-[#C5A265]/50 bg-[#FFFBF2] px-2 py-0.5 text-[11px] font-medium text-[#6B3B28] hover:border-[#9E3B49] hover:text-[#8E2A38] cursor-pointer"
          }
          title={modernStage ? "展开底部输入框（快捷键 / 或 I）" : "展开底部书写框（快捷键 / 或 I）"}
        >
          <span>{modernStage ? "展开输入" : "✎ 展开书写栏"}</span>
          <span className="text-[9.5px]">▴</span>
        </button>
      </div>
    );
  }

  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        commit(false);
      }}
      className={`theater-quill-desk relative z-20 ${compact ? "is-compact" : "mt-0.5"} ${cleanModern || modernStage ? "is-clean-modern" : ""} ${sheetFlicking ? "flicking-away" : ""}`}
      style={
        !modernStage && flickDragDy < 0
          ? { transform: `translateY(${Math.max(flickDragDy * 0.62, -46)}px) rotate(-0.4deg)` }
          : undefined
      }
    >
      <div
        className="theater-deckle-shell"
        onPointerDown={(e) => {
          if (modernStage || (e.target as HTMLElement).closest("textarea, button")) return;
          flickStartYRef.current = e.clientY;
          e.currentTarget.setPointerCapture(e.pointerId);
        }}
        onPointerMove={(e) => {
          if (modernStage || flickStartYRef.current === null) return;
          const dy = e.clientY - flickStartYRef.current;
          if (dy < 0) setFlickDragDy(dy);
        }}
        onPointerUp={(e) => {
          if (modernStage || flickStartYRef.current === null) return;
          const dy = e.clientY - flickStartYRef.current;
          flickStartYRef.current = null;
          setFlickDragDy(0);
          if (dy < -32 && inputText.trim()) {
            commit(true);
          }
        }}
        onPointerCancel={() => {
          flickStartYRef.current = null;
          setFlickDragDy(0);
        }}
      >
        {!modernStage && <div aria-hidden="true" className="theater-deckle-bg" />}

        <div className="theater-writing-zone">
          {!modernStage && (
            <>
              <div aria-hidden="true" className="theater-caret-mirror">
                {inputText.slice(0, caretIndex)}
                <span ref={caretMarkerRef}>{"\u200b"}</span>
              </div>

              <svg
                aria-hidden="true"
                viewBox="0 0 80 80"
                fill="none"
                className="theater-floating-quill"
                style={{
                  opacity: !inputFocused && inputText.length === 0 ? 0.56 : 1,
                  transform: `translate3d(${quillPos.left}px, ${quillPos.top + quillLift}px, 0) rotate(${quillRotation}deg)`,
                }}
              >
                <path d="M10 72 L24 54" stroke="#4A3728" strokeWidth="2.3" strokeLinecap="round" />
                <path d="M10 72 L15 65 L18 68 Z" fill="#2B1D14" />
                <path
                  d="M22 57 C 26 34, 46 14, 72 6 C 66 26, 49 48, 22 57 Z"
                  fill="#FBF8F1"
                  stroke="#9C8D7C"
                  strokeWidth="1.2"
                />
                <path d="M20 59 Q 45 33, 70 8" stroke="#C5A265" strokeWidth="1.25" />
              </svg>
            </>
          )}

          <textarea
            ref={textareaRef}
            rows={1}
            value={inputText}
            disabled={disabled || sending}
            onFocus={(e) => {
              setInputFocused(true);
              setCaretIndex(e.currentTarget.selectionStart ?? e.currentTarget.value.length);
              if (!modernStage) theaterFoley.playQuillTouch();
            }}
            onBlur={() => setInputFocused(false)}
            onScroll={() => {
              if (!modernStage) syncQuillToCaret(false);
            }}
            onChange={(e) => {
              const nextVal = e.target.value;
              const nextCaret = e.target.selectionStart ?? nextVal.length;
              setInputText(nextVal);
              setCaretIndex(nextCaret);
              if (!modernStage) {
                theaterFoley.playQuillScratch();
                requestAnimationFrame(() => syncQuillToCaret(true));
              }
            }}
            onSelect={(e) => {
              setCaretIndex(e.currentTarget.selectionStart ?? e.currentTarget.value.length);
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                commit(false);
              } else if (e.key === "Escape") {
                e.preventDefault();
                e.stopPropagation();
                if (sending && onStop) {
                  onStop();
                } else {
                  e.currentTarget.blur();
                }
              }
            }}
            placeholder={
              placeholder ||
              (modernStage ? "输入对话或行动……" : "蘸墨写下你的话语或行动……")
            }
            className="theater-stationery-textarea"
          />
        </div>

        <div
          className={`relative z-[1] mt-1 flex items-center justify-between gap-2 border-t pt-1 ${
            modernStage ? "" : "border-[#C5A265]/22"
          }`}
          style={
            modernStage
              ? { borderColor: "var(--card-border, rgba(148, 163, 184, 0.22))" }
              : undefined
          }
        >
          <div
            className={`flex min-w-0 flex-1 items-center gap-2 text-[11px] ${
              modernStage ? "" : "text-[#8A7662]"
            }`}
          >
            {sending ? (
              <span>
                {modernStage
                  ? stopping
                    ? "正在停止……"
                    : "生成中……（Esc 停止）"
                  : stopping
                    ? "正在收笔中止……"
                    : "墨迹落纸中……（按 Esc 或点右侧停笔）"}
              </span>
            ) : (
              footerLeft
            )}
          </div>

          <div className="flex shrink-0 items-center gap-1.5">
            {onToggleCollapsed && !sending && (
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  onToggleCollapsed();
                }}
                className={
                  modernStage
                    ? "rounded px-1.5 py-0.5 text-[10.5px] opacity-80 hover:opacity-100 cursor-pointer"
                    : "rounded px-1.5 py-0.5 text-[10.5px] text-[#6E5A42] hover:bg-[#EDE1C8]/80 hover:text-[#4D3B26] cursor-pointer"
                }
                title="收起底部输入栏，释放更多浏览空间"
              >
                收起 ▾
              </button>
            )}
            {sending ? (
              modernStage ? (
                <button
                  type="button"
                  disabled={Boolean(stopping)}
                  onClick={() => onStop?.()}
                  className="theater-modern-stop-btn shrink-0"
                  title="停止当前生成 (Esc)"
                >
                  <span>{stopping ? "停止中…" : "停止"}</span>
                </button>
              ) : (
                <button
                  type="button"
                  disabled={Boolean(stopping)}
                  onClick={() => onStop?.()}
                  className="theater-wax-seal is-stop shrink-0"
                  title="停笔中止当前生成 (Esc)"
                >
                  <span>{stopping ? "收笔中…" : "停笔中止"}</span>
                  <svg width="22" height="22" viewBox="0 0 40 40" fill="none" aria-hidden="true">
                    <path
                      d="M20 3 C25 2, 30 5, 34 9 C38 14, 38 20, 36 26 C34 32, 28 37, 21 37 C14 38, 7 34, 4 27 C2 20, 4 12, 9 7 C13 3, 16 4, 20 3 Z"
                      fill="#8B2B39"
                      stroke="#5A1520"
                      strokeWidth="1.5"
                    />
                    <circle
                      cx="20"
                      cy="20"
                      r="11.5"
                      fill="none"
                      stroke="#F0D79E"
                      strokeWidth="1"
                      opacity="0.9"
                    />
                    <rect x="14.5" y="14.5" width="11" height="11" rx="2" fill="#FBF2DD" />
                  </svg>
                </button>
              )
            ) : modernStage ? (
              <button
                type="submit"
                disabled={disabled || !inputText.trim()}
                className="theater-modern-send-btn shrink-0"
                title="发送 (Enter)"
              >
                <span>发送</span>
              </button>
            ) : (
              <button
                type="submit"
                disabled={disabled || !inputText.trim()}
                className={`theater-wax-seal shrink-0 ${sealStamped ? "stamped" : ""}`}
                title="落墨封缄 (Enter)"
              >
                <span>落墨封缄</span>
                <svg width="22" height="22" viewBox="0 0 40 40" fill="none" aria-hidden="true">
                  <path
                    d="M20 3 C25 2, 30 5, 34 9 C38 14, 38 20, 36 26 C34 32, 28 37, 21 37 C14 38, 7 34, 4 27 C2 20, 4 12, 9 7 C13 3, 16 4, 20 3 Z"
                    fill="#9E3B49"
                    stroke="#6E202C"
                    strokeWidth="1.5"
                  />
                  <circle
                    cx="20"
                    cy="20"
                    r="11.5"
                    fill="none"
                    stroke="#E5C687"
                    strokeWidth="1"
                    opacity="0.85"
                  />
                  <polygon
                    points="20,10.5 22.3,17.2 29.2,17.5 23.7,21.5 25.6,28 20,24.1 14.4,28 16.3,21.5 10.8,17.5 17.7,17.2"
                    fill="#E5C687"
                    opacity="0.92"
                  />
                </svg>
              </button>
            )}
          </div>
        </div>
      </div>
    </form>
  );
});
