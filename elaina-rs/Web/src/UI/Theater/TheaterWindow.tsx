import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import MascotCanvas from "../../components/MascotCanvas";
import { elainaLineartFace } from "../../assets/grimoireAssets";
import { commandBus, type ModelCatalogSnapshot } from "../../Service/commandBus";
import { listenObjectEvents } from "../../Service/eventBus";
import { createMouthSignal } from "../../Service/mouthSignal";
import {
  fileToBase64,
  inferTheaterWeather,
  isTheaterNarratorSpeaker,
  mapTheaterCameraToStageCue,
  mapTheaterEmotionToMascotMood,
  resolveCardExpressionSprite,
  theaterApi,
  type TheaterCharacterCard,
  type TheaterSession,
  type TheaterSessionSummary,
  type TheaterStageBeat,
  type TheaterStateSnapshot,
  type TheaterStoryNode,
  type TheaterTurn,
  type TheaterTurnMetrics,
  type TheaterVoiceBinding,
  type TheaterWeatherKind,
} from "../../Service/theaterApi";
import BackdropStage from "./BackdropStage";
import { TheaterBranchTree } from "./TheaterBranchTree";
import { TheaterCodexView } from "./TheaterCodexView";
import { formatShortModelName, TheaterVendorLogo } from "./TheaterVendorLogo";
import { theaterFoley } from "./theaterFoley";
import {
  extractTheaterStatusBlocks,
  parseTheaterInlineRuns,
  type TheaterStatusBlock,
  type TheaterStatusField,
  type TheaterWorldbookGlossTerm,
} from "./theaterRichText";
import { renderTheaterStyledRun } from "./TheaterStyledRun";
import {
  formatCompactTokens,
  formatTurnCost,
  loadTheaterTypographyConfig,
  resolveTurnCostUsd,
  subscribeTheaterTypography,
  type TheaterTypographyConfig,
} from "./theaterTypography";
import "./TheaterFolio.css";

const TheaterStaticRichText = React.memo(function TheaterStaticRichText({
  text,
  typography,
  worldbookTerms,
}: {
  text: string;
  typography: TheaterTypographyConfig;
  worldbookTerms?: TheaterWorldbookGlossTerm[];
}) {
  const runs = useMemo(
    () =>
      parseTheaterInlineRuns(text, {
        worldbookTerms,
        inferActionDialogue: typography.inferActionDialogue,
      }),
    [text, worldbookTerms, typography.inferActionDialogue],
  );
  return (
    <>
      {runs.map((run, idx) => renderTheaterStyledRun(run, run.text, `sr-${idx}`, typography))}
    </>
  );
});

const TheaterInkBleedText = React.memo(function TheaterInkBleedText({
  text,
  beatKey,
  isStreaming,
  revealNonce,
  onDoneChange,
  typography,
  worldbookTerms,
}: {
  text: string;
  beatKey: string;
  isStreaming?: boolean;
  revealNonce: number;
  onDoneChange: (done: boolean) => void;
  typography: TheaterTypographyConfig;
  worldbookTerms?: TheaterWorldbookGlossTerm[];
}) {
  const runs = useMemo(
    () =>
      parseTheaterInlineRuns(text, {
        worldbookTerms,
        inferActionDialogue: typography.inferActionDialogue,
      }),
    [text, worldbookTerms, typography.inferActionDialogue],
  );
  const totalChars = useMemo(
    () => runs.reduce((acc, r) => acc + (r.isLineBreak ? 1 : r.text.length), 0),
    [runs],
  );

  const [typedLen, setTypedLen] = useState(0);
  const [instantReveal, setInstantReveal] = useState(false);
  const typedLenRef = useRef(0);
  const onDoneRef = useRef(onDoneChange);
  onDoneRef.current = onDoneChange;
  const totalCharsRef = useRef(totalChars);
  totalCharsRef.current = totalChars;
  // Remember beats that were live-streamed so finalizing the same turn never replays from 0
  const streamedBeatKeyRef = useRef<string | null>(null);
  const prevBeatKeyRef = useRef<string>(beatKey);
  if (isStreaming) {
    streamedBeatKeyRef.current = beatKey;
  }

  // Reset reveal progress ONLY when beatKey actually changes (never on streaming growth)
  useEffect(() => {
    if (prevBeatKeyRef.current !== beatKey) {
      prevBeatKeyRef.current = beatKey;
      typedLenRef.current = 0;
      setInstantReveal(false);
      setTypedLen(0);
    }
  }, [beatKey]);

  // Native 60/120/144Hz rAF chase-buffer for both live streaming (smooths bursty relays)
  // and non-streamed beat ink reveal, never resetting to 0 mid-stream.
  useEffect(() => {
    if (!isStreaming && streamedBeatKeyRef.current === beatKey) {
      typedLenRef.current = totalCharsRef.current;
      setInstantReveal(true);
      setTypedLen(totalCharsRef.current);
      onDoneRef.current(true);
      return;
    }
    if (!isStreaming && totalChars === 0) {
      typedLenRef.current = 0;
      setTypedLen(0);
      onDoneRef.current(true);
      return;
    }

    if (isStreaming) {
      setInstantReveal(false);
      onDoneRef.current(false);
    } else {
      onDoneRef.current(false);
    }

    if (typedLenRef.current >= totalCharsRef.current) {
      if (!isStreaming) {
        onDoneRef.current(true);
      }
      return;
    }

    let rafId = 0;
    let lastTs = 0;
    const step = (ts: number) => {
      const target = totalCharsRef.current;
      const dtMs = lastTs > 0 ? Math.min(48, Math.max(4, ts - lastTs)) : 16.67;
      lastTs = ts;
      const prev = typedLenRef.current;
      if (prev >= target) {
        if (!isStreaming) {
          onDoneRef.current(true);
        }
        return;
      }
      const deficit = target - prev;
      const inc = isStreaming
        ? deficit <= 2
          ? 1
          : Math.min(deficit, Math.max(1, Math.ceil(deficit * 0.24 * (dtMs / 16.67))))
        : Math.min(deficit, Math.max(2, Math.round(dtMs / 6)));
      const next = Math.min(target, prev + inc);
      typedLenRef.current = next;
      setTypedLen(next);
      if (next < target) {
        rafId = requestAnimationFrame(step);
      } else if (!isStreaming) {
        onDoneRef.current(true);
      }
    };

    rafId = requestAnimationFrame(step);
    return () => cancelAnimationFrame(rafId);
  }, [beatKey, isStreaming, totalChars]);

  useEffect(() => {
    if (revealNonce === 0) return;
    typedLenRef.current = totalCharsRef.current;
    setInstantReveal(true);
    setTypedLen(totalCharsRef.current);
    onDoneRef.current(true);
  }, [revealNonce]);

  if ((!isStreaming && instantReveal) || (typedLen >= totalChars && totalChars > 0)) {
    return (
      <>
        {runs.map((run, idx) =>
          renderTheaterStyledRun(run, run.text, `${beatKey}-d-${idx}`, typography),
        )}
      </>
    );
  }

  const freshWindowStart = isStreaming ? Number.POSITIVE_INFINITY : Math.max(0, typedLen - 24);
  let cursor = 0;
  const rendered: React.ReactNode[] = [];

  for (let i = 0; i < runs.length; i++) {
    const run = runs[i];
    const len = run.isLineBreak ? 1 : run.text.length;
    if (cursor >= typedLen) break;

    const visibleEnd = Math.min(len, typedLen - cursor);
    if (run.isLineBreak) {
      rendered.push(<br key={`${beatKey}-r-${i}`} />);
    } else {
      const slice = run.text.slice(0, visibleEnd);
      const localFreshStart = Math.max(0, freshWindowStart - cursor);
      rendered.push(
        renderTheaterStyledRun(
          run,
          slice,
          `${beatKey}-r-${i}`,
          typography,
          localFreshStart < slice.length ? localFreshStart : undefined,
        ),
      );
    }
    cursor += len;
  }

  return <>{rendered}</>;
});

const STATUS_BADGE_TONE: Record<NonNullable<TheaterStatusField["tone"]>, string> = {
  crimson: "bg-[#F8E7EA] border-[#9E3B49]/38 text-[#8C2F3E]",
  indigo: "bg-[#EAEFFA] border-[#38487E]/34 text-[#2F4478]",
  gold: "bg-[#F7ECD7] border-[#C5A265]/52 text-[#7A5628]",
  muted: "bg-[#EFE8DA] border-[#C5A265]/35 text-[#6E6053]",
};

const STATUS_METER_TONE: Record<NonNullable<TheaterStatusField["tone"]>, string> = {
  crimson: "bg-gradient-to-r from-[#B85866] to-[#9E3B49]",
  indigo: "bg-gradient-to-r from-[#566EA8] to-[#38487E]",
  gold: "bg-gradient-to-r from-[#CFA968] to-[#A67F3E]",
  muted: "bg-[#A89A89]",
};

const TheaterStatusCard = React.memo(function TheaterStatusCard({
  block,
}: {
  block: TheaterStatusBlock;
}) {
  const [expanded, setExpanded] = useState(true);
  const preview = block.fields.slice(0, 3);

  return (
    <div
      onClick={(e) => e.stopPropagation()}
      className="theater-status-card mt-3 rounded-xl px-3.5 py-2.5 text-[#2F231D] select-text"
    >
      <button
        type="button"
        onClick={() => {
          theaterFoley.playClick("soft");
          setExpanded((v) => !v);
        }}
        className="w-full flex items-center justify-between gap-2 text-left cursor-pointer"
      >
        <div className="flex items-center gap-2 min-w-0">
          <svg viewBox="0 0 12 12" className="h-2.5 w-2.5 text-[#B08A4E] shrink-0" fill="currentColor" aria-hidden="true">
            <path d="M6 0.6 L11.4 6 L6 11.4 L0.6 6 Z" />
          </svg>
          <span
            style={{ fontFamily: "var(--font-display)" }}
            className="text-[12.5px] font-semibold tracking-[0.08em] text-[#5C4426] shrink-0"
          >
            {block.title}
          </span>
          {!expanded && preview.length > 0 && (
            <span className="text-[11px] text-[#7D6D5E] truncate">
              {preview.map((f) => `${f.key} ${f.value}`).join(" · ")}
            </span>
          )}
        </div>
        <span className="text-[11px] text-[#8E6F42] shrink-0">
          {expanded ? "收起 ▴" : "展开 ▾"}
        </span>
      </button>

      {expanded && (
        <div className="mt-2.5 pt-2.5 border-t border-[#C5A265]/28 grid grid-cols-2 sm:grid-cols-3 gap-x-4 gap-y-2.5">
          {block.fields.map((field, idx) => {
            const tone = field.tone ?? "gold";
            if (field.kind === "meter") {
              return (
                <div key={`${field.key}-${idx}`} className="flex flex-col gap-1 min-w-0">
                  <div className="flex items-baseline justify-between gap-1.5">
                    <span className="text-[11px] text-[#7A6857] truncate">{field.key}</span>
                    <span className="font-mono text-[11px] font-semibold text-[#3A2B22] shrink-0">
                      {field.value}
                    </span>
                  </div>
                  <div className="theater-status-meter-track">
                    <div
                      className={`theater-status-meter-fill ${STATUS_METER_TONE[tone]}`}
                      style={{ width: `${Math.max(0, Math.min(100, field.percent ?? 0))}%` }}
                    />
                  </div>
                </div>
              );
            }
            if (field.kind === "badge") {
              return (
                <div
                  key={`${field.key}-${idx}`}
                  className="flex items-center justify-between gap-1.5 min-w-0"
                >
                  <span className="text-[11px] text-[#7A6857] truncate">{field.key}</span>
                  <span
                    className={`px-2 py-0.5 rounded-full text-[10.5px] font-medium border shrink-0 ${STATUS_BADGE_TONE[tone]}`}
                  >
                    {field.value}
                  </span>
                </div>
              );
            }
            return (
              <div
                key={`${field.key}-${idx}`}
                className="col-span-2 sm:col-span-3 flex items-baseline gap-2 text-[11.5px] leading-relaxed"
              >
                <span className="text-[#7A6857] shrink-0">{field.key}：</span>
                <span className="text-[#3A2B22]">{field.value}</span>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
});

/**
 * Isolated Quill Stationery Composer so keystrokes, mirror caret measurement,
 * and quill animation NEVER re-render BackdropStage, MascotCanvas, or manuscript prose.
 */
const TheaterQuillComposer = React.memo(function TheaterQuillComposer({
  disabled,
  sending,
  placeholder,
  footerLeft,
  onSubmitText,
}: {
  disabled: boolean;
  sending: boolean;
  placeholder?: string;
  footerLeft?: React.ReactNode;
  onSubmitText: (content: string) => void;
}) {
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

  const syncQuillToCaret = useCallback(
    (animateScribble: boolean) => {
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
    [inputFocused],
  );

  // Resize textarea height strictly when user edits text (never on parent streaming ticks!)
  useLayoutEffect(() => {
    const ta = textareaRef.current;
    if (!ta) return;
    ta.style.height = "auto";
    ta.style.height = `${Math.min(82, Math.max(34, ta.scrollHeight))}px`;
  }, [inputText]);

  useLayoutEffect(() => {
    syncQuillToCaret(false);
  }, [inputText, caretIndex, inputFocused, syncQuillToCaret]);

  useEffect(() => {
    const onResize = () => syncQuillToCaret(false);
    window.addEventListener("resize", onResize);
    return () => {
      window.removeEventListener("resize", onResize);
      if (quillTimerRef.current !== null) window.clearTimeout(quillTimerRef.current);
    };
  }, [syncQuillToCaret]);

  const commit = useCallback(
    (viaFlick: boolean) => {
      if (disabled || sending) return;
      const content = inputText.trim();
      if (!content) return;
      theaterFoley.playWaxSeal();
      setSealStamped(true);
      if (viaFlick) setSheetFlicking(true);
      window.setTimeout(() => {
        setSealStamped(false);
        setSheetFlicking(false);
      }, 360);
      setInputText("");
      setCaretIndex(0);
      onSubmitText(content);
    },
    [disabled, sending, inputText, onSubmitText],
  );

  const quillRotation = quillScribbling ? -10 : !inputFocused && inputText.length === 0 ? 28 : !inputFocused ? 14 : 0;
  const quillLift = quillScribbling ? -2 : 0;

  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        commit(false);
      }}
      className={`theater-quill-desk relative z-20 mt-0.5 ${sheetFlicking ? "flicking-away" : ""}`}
      style={
        flickDragDy < 0
          ? { transform: `translateY(${Math.max(flickDragDy * 0.62, -46)}px) rotate(-0.4deg)` }
          : undefined
      }
    >
      <div
        className="theater-deckle-shell"
        onPointerDown={(e) => {
          if ((e.target as HTMLElement).closest("textarea, button")) return;
          flickStartYRef.current = e.clientY;
          e.currentTarget.setPointerCapture(e.pointerId);
        }}
        onPointerMove={(e) => {
          if (flickStartYRef.current === null) return;
          const dy = e.clientY - flickStartYRef.current;
          if (dy < 0) setFlickDragDy(dy);
        }}
        onPointerUp={(e) => {
          if (flickStartYRef.current === null) return;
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
        <div aria-hidden="true" className="theater-deckle-bg" />

        <div className="theater-writing-zone">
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

          <textarea
            ref={textareaRef}
            rows={1}
            value={inputText}
            disabled={disabled || sending}
            onFocus={(e) => {
              setInputFocused(true);
              setCaretIndex(e.currentTarget.selectionStart ?? e.currentTarget.value.length);
              theaterFoley.playQuillTouch();
            }}
            onBlur={() => setInputFocused(false)}
            onScroll={() => syncQuillToCaret(false)}
            onChange={(e) => {
              const nextVal = e.target.value;
              const nextCaret = e.target.selectionStart ?? nextVal.length;
              setInputText(nextVal);
              setCaretIndex(nextCaret);
              theaterFoley.playQuillScratch();
              requestAnimationFrame(() => syncQuillToCaret(true));
            }}
            onSelect={(e) => {
              setCaretIndex(e.currentTarget.selectionStart ?? e.currentTarget.value.length);
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                commit(false);
              }
            }}
            placeholder={placeholder || "蘸墨写下你的话语或行动……"}
            className="theater-stationery-textarea"
          />
        </div>

        <div className="relative z-[1] mt-1 flex items-center justify-between gap-2 border-t border-[#C5A265]/22 pt-1">
          <div className="flex min-w-0 flex-1 items-center gap-2 text-[11px] text-[#8A7662]">
            {sending ? <span>墨迹落纸中……</span> : footerLeft}
          </div>

          <button
            type="submit"
            disabled={disabled || sending || !inputText.trim()}
            className={`theater-wax-seal shrink-0 ${sealStamped ? "stamped" : ""}`}
            title="落墨封缄 (Enter)"
          >
            <span>{sending ? "续写中…" : "落墨封缄"}</span>
            <svg width="22" height="22" viewBox="0 0 40 40" fill="none" aria-hidden="true">
              <path
                d="M20 3 C25 2, 30 5, 34 9 C38 14, 38 20, 36 26 C34 32, 28 37, 21 37 C14 38, 7 34, 4 27 C2 20, 4 12, 9 7 C13 3, 16 4, 20 3 Z"
                fill="#9E3B49"
                stroke="#6E202C"
                strokeWidth="1.5"
              />
              <circle cx="20" cy="20" r="11.5" fill="none" stroke="#E5C687" strokeWidth="1" opacity="0.85" />
              <polygon
                points="20,10.5 22.3,17.2 29.2,17.5 23.7,21.5 25.6,28 20,24.1 14.4,28 16.3,21.5 10.8,17.5 17.7,17.2"
                fill="#E5C687"
                opacity="0.92"
              />
            </svg>
          </button>
        </div>
      </div>
    </form>
  );
});

const EMOTION_SEAL: Record<string, { label: string; className: string }> = {
  gentle: { label: "温柔", className: "text-[#7A5628] border-[#C5A265]/60 bg-[#F7ECD8]" },
  happy: { label: "开心", className: "text-[#7D5821] border-[#C5A265]/70 bg-[#FAF0D7]" },
  surprised: { label: "惊讶", className: "text-[#2E4B85] border-[#38487E]/45 bg-[#E9F0FA]" },
  shy: { label: "害羞", className: "text-[#8C2F3E] border-[#9E3B49]/45 bg-[#F8E7EA]" },
  sad: { label: "低落", className: "text-[#3E4B68] border-[#66789E]/45 bg-[#ECEFF6]" },
  angry: { label: "生气", className: "text-[#8C2433] border-[#9E3B49]/58 bg-[#F9E1E5]" },
  teasing: { label: "打趣", className: "text-[#6F3853] border-[#8E526B]/45 bg-[#F4E8EE]" },
  proud: { label: "得意", className: "text-[#7A5628] border-[#C5A265]/65 bg-[#F8EED8]" },
  smug: { label: "狡黠", className: "text-[#6F3853] border-[#8E526B]/45 bg-[#F4E8EE]" },
  calm: { label: "平静", className: "text-[#5D5045] border-[#C5A265]/45 bg-[#F2EADF]" },
};

const SCENE_TAG_LABELS: Record<string, string> = {
  opening_scene: "旅途初章",
  inn: "旅店窗畔",
  parlor: "午后茶室",
  harbor: "雾港长堤",
  snowy_street: "初雪街巷",
  sakura_hill: "落樱山坡",
};

function formatSceneLabel(sceneTag?: string | null, fallbackName?: string): string {
  const raw = sceneTag?.trim();
  if (!raw) return fallbackName ? `插画 · ${fallbackName}` : "旅途插画";
  const mapped = SCENE_TAG_LABELS[raw.toLowerCase()];
  if (mapped) return mapped;
  if (/^[a-z0-9_ -]+$/i.test(raw)) {
    return fallbackName ? `插画 · ${fallbackName}` : "旅途插画";
  }
  return raw;
}

function toRomanNumeral(n: number): string {
  const map: [number, string][] = [
    [50, "L"], [40, "XL"], [10, "X"], [9, "IX"], [5, "V"], [4, "IV"], [1, "I"],
  ];
  let rem = Math.max(1, Math.min(99, n));
  let out = "";
  for (const [val, sym] of map) {
    while (rem >= val) {
      out += sym;
      rem -= val;
    }
  }
  return out;
}

function canUseDropCap(text: string): boolean {
  const first = text.trimStart().charAt(0);
  if (!first) return false;
  return /[\p{L}\p{Script=Han}]/u.test(first);
}

/** Sunlit watercolor parchment washes so Live2D integrates naturally into the left folio page. */
function parchmentWashForMood(lighting?: string | null, bgmMood?: string | null): string {
  const key = `${lighting ?? ""} ${bgmMood ?? ""}`.toLowerCase();
  if (key.includes("snow") || key.includes("moon")) {
    return "radial-gradient(ellipse at 50% 34%, #F9F8F5 0%, #EAEAEF 56%, #DDDCE4 100%)";
  }
  if (key.includes("rain") || key.includes("night")) {
    return "radial-gradient(ellipse at 50% 34%, #F6F2EC 0%, #EAE2DC 56%, #DDD3CD 100%)";
  }
  if (key.includes("warm") || key.includes("fire") || key.includes("sunset") || key.includes("dusk")) {
    return "radial-gradient(ellipse at 50% 34%, #FDF9EE 0%, #F4E7CF 56%, #E8D5B5 100%)";
  }
  if (key.includes("forest") || key.includes("morning") || key.includes("sakura")) {
    return "radial-gradient(ellipse at 50% 34%, #FDF8F5 0%, #F3E6E2 56%, #E8D7D2 100%)";
  }
  return "radial-gradient(ellipse at 50% 34%, #FCF8EE 0%, #F2E8D5 58%, #E6D8BE 100%)";
}

function cameraTransformClass(camera?: string | null): string {
  switch (camera) {
    case "close_up":
      return "scale-[1.06] translate-y-1.5";
    case "wide":
      return "scale-[0.94] -translate-y-1";
    case "shake":
      return "scale-[1.02]";
    case "focus_speaker":
    default:
      return "scale-100 translate-y-0";
  }
}

interface StagePageEntry {
  stageTurn: TheaterTurn;
  userPrompt: string | null;
  pageNumber: number;
}

/**
 * Linear Antique-Brass & Crimson-Silk Bookmark Rail Scrubber.
 * Supports smooth continuous dragging or direct clicking to jump between conversation pages.
 */
const TheaterBookmarkRail = React.memo(function TheaterBookmarkRail({
  pages,
  activeIndex,
  onSelectPage,
}: {
  pages: StagePageEntry[];
  activeIndex: number;
  onSelectPage: (index: number) => void;
}) {
  const railRef = useRef<HTMLDivElement | null>(null);
  const [dragging, setDragging] = useState(false);
  const [hoverIndex, setHoverIndex] = useState<number | null>(null);
  const lastScrubIdxRef = useRef<number>(activeIndex);

  const total = pages.length;
  if (total <= 1) return null;

  const indexFromClientY = (clientY: number): number => {
    const rect = railRef.current?.getBoundingClientRect();
    if (!rect || rect.height <= 0) return activeIndex;
    const ratio = Math.max(0, Math.min(1, (clientY - rect.top) / rect.height));
    return Math.round(ratio * (total - 1));
  };

  const previewIndex = dragging ? lastScrubIdxRef.current : hoverIndex;
  const activePct = (activeIndex / Math.max(1, total - 1)) * 100;
  const previewPct =
    previewIndex !== null ? (previewIndex / Math.max(1, total - 1)) * 100 : activePct;

  const getPageLabel = (idx: number): string => {
    const page = pages[idx];
    const firstBeat = page?.stageTurn.beats[0];
    const rawSnippet =
      page?.userPrompt ||
      extractTheaterStatusBlocks(firstBeat?.displayText ?? "").prose ||
      firstBeat?.speakerId ||
      `第 ${idx + 1} 页`;
    const compact = rawSnippet.replace(/\s+/g, " ").slice(0, 18);
    return `${toRomanNumeral(idx + 1)} · ${compact}${rawSnippet.length > 18 ? "…" : ""}`;
  };

  // Show evenly spaced tiny brass diamond stops (max 12 so long sessions stay clean)
  const stopIndices: number[] = [];
  if (total <= 12) {
    for (let i = 0; i < total; i++) stopIndices.push(i);
  } else {
    for (let i = 0; i < 10; i++) {
      stopIndices.push(Math.round((i / 9) * (total - 1)));
    }
  }

  return (
    <div
      ref={railRef}
      role="slider"
      aria-label="书页进度书签拉条"
      aria-valuemin={1}
      aria-valuemax={total}
      aria-valuenow={activeIndex + 1}
      tabIndex={0}
      className={`theater-bookmark-rail ${dragging ? "dragging" : ""}`}
      onPointerDown={(e) => {
        e.stopPropagation();
        e.currentTarget.setPointerCapture(e.pointerId);
        setDragging(true);
        const idx = indexFromClientY(e.clientY);
        lastScrubIdxRef.current = idx;
        setHoverIndex(idx);
        if (idx !== activeIndex) {
          onSelectPage(idx);
        }
      }}
      onPointerMove={(e) => {
        const idx = indexFromClientY(e.clientY);
        setHoverIndex(idx);
        if (dragging && idx !== lastScrubIdxRef.current) {
          lastScrubIdxRef.current = idx;
          onSelectPage(idx);
        }
      }}
      onPointerUp={() => {
        setDragging(false);
      }}
      onPointerCancel={() => {
        setDragging(false);
        setHoverIndex(null);
      }}
      onPointerLeave={() => {
        if (!dragging) setHoverIndex(null);
      }}
      onKeyDown={(e) => {
        if (e.key === "ArrowUp" || e.key === "ArrowLeft") {
          e.preventDefault();
          if (activeIndex > 0) onSelectPage(activeIndex - 1);
        } else if (e.key === "ArrowDown" || e.key === "ArrowRight") {
          e.preventDefault();
          if (activeIndex < total - 1) onSelectPage(activeIndex + 1);
        }
      }}
    >
      <div className="theater-bookmark-track">
        <div className="theater-bookmark-fill" style={{ height: `${activePct}%` }} />

        {stopIndices.map((idx) => {
          const pct = (idx / Math.max(1, total - 1)) * 100;
          return (
            <span
              key={idx}
              aria-hidden="true"
              className={`theater-bookmark-node-dot ${idx <= activeIndex ? "passed" : ""}`}
              style={{ top: `${pct}%` }}
            />
          );
        })}

        <div className="theater-bookmark-thumb" style={{ top: `${activePct}%` }}>
          <span className="theater-bookmark-gem" />
          <span className="theater-bookmark-tassel" />
        </div>
      </div>

      {previewIndex !== null && (
        <div
          className="theater-bookmark-preview"
          style={{ top: `${Math.max(4, Math.min(96, previewPct))}%` }}
        >
          {getPageLabel(previewIndex)}
        </div>
      )}
    </div>
  );
});

export default function TheaterWindow() {
  const [theaterSnapshot, setTheaterSnapshot] = useState<TheaterStateSnapshot | null>(null);
  const [cards, setCards] = useState<TheaterCharacterCard[]>([]);
  const [sessions, setSessions] = useState<TheaterSessionSummary[]>([]);
  const [activeSession, setActiveSession] = useState<TheaterSession | null>(null);
  const [streamingTurn, setStreamingTurn] = useState<TheaterTurn | null>(null);
  const [liveAtmosphere, setLiveAtmosphere] = useState<{
    lighting?: string | null;
    bgmMood?: string | null;
    weather?: TheaterWeatherKind;
  } | null>(null);

  const [drawerOpen, setDrawerOpen] = useState(false);
  const [backlogOpen, setBacklogOpen] = useState(false);
  const [codexOpen, setCodexOpen] = useState(false);
  const [codexInitialSection, setCodexInitialSection] = useState<
    "presets" | "worldbooks" | "regex" | "typography" | "inspector"
  >("presets");
  const [typography, setTypography] = useState<TheaterTypographyConfig>(() =>
    loadTheaterTypographyConfig(),
  );
  const [runtimeConfig, setRuntimeConfig] = useState<
    Awaited<ReturnType<typeof commandBus.getRuntimeConfig>> | null
  >(null);
  const [modelCatalog, setModelCatalog] = useState<ModelCatalogSnapshot | null>(null);
  const [modelMenuOpen, setModelMenuOpen] = useState(false);
  const [manualModelDraft, setManualModelDraft] = useState("");
  const [manualProviderDraft, setManualProviderDraft] = useState("");
  const [metricsPopoverOpen, setMetricsPopoverOpen] = useState(false);
  const [sparksPopoverOpen, setSparksPopoverOpen] = useState(false);
  const [cgOverlayPath, setCgOverlayPath] = useState<string | null>(null);

  // Direct turn-by-turn book page navigation (null = pinned to latest page)
  const [viewingPageIndex, setViewingPageIndex] = useState<number | null>(null);
  const [beatIndex, setBeatIndex] = useState(0);
  const [beatRevealDone, setBeatRevealDone] = useState(true);
  const [revealNonce, setRevealNonce] = useState(0);
  const [autoPlay, setAutoPlay] = useState(false);
  const [voiceOn, setVoiceOn] = useState(true);
  const [foleyOn, setFoleyOn] = useState(true);
  const [audioPlaying, setAudioPlaying] = useState(false);

  const [sending, setSending] = useState(false);
  const [cgGenerating, setCgGenerating] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [dragOver, setDragOver] = useState(false);

  const [pageFlipMode, setPageFlipMode] = useState<"none" | "chapter" | "chapter-back" | "leaf">("none");

  // In-place manuscript editing ("润色")
  const [editingNodeId, setEditingNodeId] = useState<string | null>(null);
  const [editUserDraft, setEditUserDraft] = useState("");
  const [editProseDraft, setEditProseDraft] = useState("");
  const [savingEdit, setSavingEdit] = useState(false);

  const [editingVoiceCardId, setEditingVoiceCardId] = useState<string | null>(null);
  const [voiceDraftMode, setVoiceDraftMode] = useState<"default" | "gpt-sovits-v5turbo">("default");
  const [voiceDraftModel, setVoiceDraftModel] = useState("");
  const [voiceDraftLang, setVoiceDraftLang] = useState("ja");
  const [voiceDraftRefAudio, setVoiceDraftRefAudio] = useState("");
  const [greetingSelections, setGreetingSelections] = useState<Record<string, number>>({});

  const audioRef = useRef<HTMLAudioElement | null>(null);
  const audioCtxRef = useRef<AudioContext | null>(null);
  const leaseTokenRef = useRef<number | null>(null);
  const prefetchCacheRef = useRef<Map<string, Promise<string | null>>>(new Map());
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const activeSessionIdRef = useRef<string | null>(null);
  const mouthSignalRef = useRef(createMouthSignal(0));
  const lipSyncRafRef = useRef<number | null>(null);
  const manuscriptScrollRef = useRef<HTMLDivElement | null>(null);
  const isUserNearBottomRef = useRef(true);
  const pageFlipTimerRef = useRef<number | null>(null);
  const wheelAccumRef = useRef(0);
  const wheelResetTimerRef = useRef<number | null>(null);
  const lastWheelFlipAtRef = useRef(0);

  useEffect(() => {
    theaterFoley.setEnabled(foleyOn);
  }, [foleyOn]);

  useEffect(() => subscribeTheaterTypography(setTypography), []);

  const triggerPageFlip = useCallback(
    (mode: "chapter" | "chapter-back" | "leaf", withSound = true) => {
      if (withSound) {
        theaterFoley.playPageTurn(mode === "chapter-back" ? "back" : "forward");
      }
      if (pageFlipTimerRef.current !== null) {
        window.clearTimeout(pageFlipTimerRef.current);
      }
      setPageFlipMode("none");
      requestAnimationFrame(() => {
        setPageFlipMode(mode);
        pageFlipTimerRef.current = window.setTimeout(
          () => {
            setPageFlipMode("none");
            pageFlipTimerRef.current = null;
          },
          mode === "leaf" ? 240 : 340,
        );
      });
    },
    [],
  );

  useEffect(() => {
    const prevId = activeSessionIdRef.current;
    const nextId = activeSession?.id ?? null;
    activeSessionIdRef.current = nextId;
    if (prevId && nextId && prevId !== nextId) {
      prefetchCacheRef.current.clear();
    }
  }, [activeSession?.id]);

  const closeActiveAudioContext = useCallback(() => {
    const ctx = audioCtxRef.current;
    if (ctx) {
      audioCtxRef.current = null;
      if (ctx.state !== "closed") {
        void ctx.close().catch(() => {});
      }
    }
  }, []);

  const stopAudioAndLease = useCallback(() => {
    if (lipSyncRafRef.current !== null) {
      cancelAnimationFrame(lipSyncRafRef.current);
      lipSyncRafRef.current = null;
    }
    mouthSignalRef.current.reset();
    if (audioRef.current) {
      const activeAudio = audioRef.current;
      audioRef.current = null;
      activeAudio.onended = null;
      activeAudio.onpause = null;
      activeAudio.pause();
      if (typeof activeAudio.removeAttribute === "function") {
        activeAudio.removeAttribute("src");
      } else {
        activeAudio.src = "";
      }
      if (typeof activeAudio.load === "function") {
        activeAudio.load();
      }
    }
    closeActiveAudioContext();
    setAudioPlaying(false);
    const token = leaseTokenRef.current;
    if (token !== null) {
      leaseTokenRef.current = null;
      void theaterApi.releaseAudioLease(token).catch(() => {});
    }
  }, [closeActiveAudioContext]);

  useEffect(() => () => {
    stopAudioAndLease();
    prefetchCacheRef.current.clear();
    theaterFoley.dispose();
    if (pageFlipTimerRef.current !== null) window.clearTimeout(pageFlipTimerRef.current);
    if (wheelResetTimerRef.current !== null) window.clearTimeout(wheelResetTimerRef.current);
  }, [stopAudioAndLease]);

  const showNotice = useCallback((msg: string) => {
    setNotice(msg);
    window.setTimeout(() => {
      setNotice((prev) => (prev === msg ? null : prev));
    }, 3600);
  }, []);

  const loadState = useCallback(async (selectSessionId?: string) => {
    try {
      const state = await theaterApi.getState();
      setTheaterSnapshot(state);
      setCards(state.cards);
      setSessions(state.sessions);
      const targetId = selectSessionId ?? state.sessions[0]?.id;
      if (targetId) {
        const loaded = await theaterApi.getSession(targetId);
        setActiveSession(loaded);
        setStreamingTurn(null);
        setLiveAtmosphere(null);
        setViewingPageIndex(null);
        setBeatIndex(0);
      } else if (state.cards.length > 0) {
        const created = await theaterApi.createSession(state.cards[0].id);
        setActiveSession(created);
        setStreamingTurn(null);
        setLiveAtmosphere(null);
        setViewingPageIndex(null);
        setBeatIndex(0);
        const refreshed = await theaterApi.getState();
        setTheaterSnapshot(refreshed);
        setSessions(refreshed.sessions);
      }
    } catch (err) {
      showNotice(`冒险谭载入失败：${String(err)}`);
    }
  }, [showNotice]);

  const refreshTheaterCatalog = useCallback(async () => {
    const state = await theaterApi.getState();
    setTheaterSnapshot(state);
    setCards(state.cards);
    setSessions(state.sessions);
  }, []);

  useEffect(() => {
    void loadState();
    Promise.all([
      commandBus.getRuntimeConfig().catch(() => null),
      commandBus.getModelCatalog().catch(() => null),
    ]).then(([cfg, cat]) => {
      if (cfg) setRuntimeConfig(cfg);
      if (cat) setModelCatalog(cat);
    });
  }, [loadState]);

  // Subscribe to incremental Theater StageBeat & async Backdrop events
  useEffect(() => {
    let unlistenFn: (() => void) | null = null;
    let disposed = false;

    void listenObjectEvents((parsed) => {
      if (parsed.source !== "runtime.theater") return;
      const p = parsed.payload as any;
      if (!p || p.sessionId !== activeSessionIdRef.current) return;

      if (p.event === "turn_started") {
        setViewingPageIndex(null);
        setBeatIndex(0);
        setSparksPopoverOpen(false);
        isUserNearBottomRef.current = true;
        triggerPageFlip("chapter", true);
        setStreamingTurn({
          id: p.turnId ?? "streaming_turn",
          role: "stage",
          beats: [],
          suggestedActions: [],
          createdAt: new Date().toISOString(),
        });
      } else if (p.event === "prose_delta" && typeof p.displayText === "string") {
        const liveBeat: TheaterStageBeat = {
          schemaId: "elaina.stage_beat.v1",
          sequence: 1,
          surface: "theater",
          speakerId: p.speakerId ?? "旁白",
          displayText: p.displayText,
          speechText: "",
          speechLanguage: "zh",
          emotion: "gentle",
          motion: "none",
          pauseAfterMs: 0,
          camera: "focus_speaker",
          finalBeat: false,
        };
        setStreamingTurn((prev) => ({
          id: p.turnId ?? prev?.id ?? "streaming_turn",
          role: "stage",
          beats: [liveBeat],
          suggestedActions: prev?.suggestedActions ?? [],
          createdAt: prev?.createdAt ?? new Date().toISOString(),
        }));
      } else if (p.event === "stage_beat" && p.beat) {
        const incomingBeat = p.beat as TheaterStageBeat;
        setStreamingTurn((prev) => {
          const base: TheaterTurn = prev ?? {
            id: p.turnId ?? "streaming_turn",
            role: "stage",
            beats: [],
            suggestedActions: [],
            createdAt: new Date().toISOString(),
          };
          const existingIdx = base.beats.findIndex((b) => b.sequence === incomingBeat.sequence);
          if (existingIdx >= 0) {
            const nextBeats = [...base.beats];
            nextBeats[existingIdx] = incomingBeat;
            return { ...base, beats: nextBeats };
          }
          return {
            ...base,
            beats: [...base.beats, incomingBeat],
          };
        });
      } else if (p.event === "atmosphere_changed") {
        setLiveAtmosphere({
          lighting: p.lighting ?? null,
          bgmMood: p.bgmMood ?? null,
          weather: (p.weather as TheaterWeatherKind) ?? "none",
        });
        setActiveSession((prev) =>
          prev
            ? {
                ...prev,
                currentSceneTag: p.sceneTag ?? prev.currentSceneTag,
                currentLighting: p.lighting ?? prev.currentLighting,
                currentBgmMood: p.bgmMood ?? prev.currentBgmMood,
              }
            : prev,
        );
      } else if (p.event === "backdrop_ready" && p.backgroundPath) {
        setActiveSession((prev) =>
          prev
            ? {
                ...prev,
                currentSceneTag: p.sceneTag ?? prev.currentSceneTag,
                currentLighting: p.lighting ?? prev.currentLighting,
                currentBackgroundPath: p.backgroundPath,
              }
            : prev,
        );
      } else if (p.event === "turn_finished") {
        setStreamingTurn((prev) =>
          prev
            ? {
                ...prev,
                suggestedActions: Array.isArray(p.suggestedActions) ? p.suggestedActions : prev.suggestedActions,
              }
            : prev,
        );
      }
    }).then((fn) => {
      if (disposed) {
        fn();
      } else {
        unlistenFn = fn;
      }
    });

    return () => {
      disposed = true;
      unlistenFn?.();
    };
  }, [triggerPageFlip]);

  const activeCard = useMemo(
    () => cards.find((c) => c.id === activeSession?.cardId) ?? cards[0] ?? null,
    [cards, activeSession?.cardId],
  );

  // Collect active Worldbook primary keywords for zero-token inline dotted glossing + hover notes
  const activeWorldbookGlossTerms = useMemo<TheaterWorldbookGlossTerm[]>(() => {
    if (!typography.worldbookGlossEnabled) return [];
    const terms: TheaterWorldbookGlossTerm[] = [];
    const pushEntries = (
      wbName: string,
      entries: Array<{ name?: string; keys: string[]; content: string; enabled?: boolean }>,
    ) => {
      for (const e of entries) {
        if (e.enabled === false || !e.content.trim()) continue;
        const entryName =
          e.name && !/^lore_\d+$/.test(e.name.trim()) ? e.name.trim() : e.keys[0] || "世界书词条";
        for (const k of e.keys ?? []) {
          const t = k.trim();
          if (t.length >= 2 && !(t.startsWith("/") && t.lastIndexOf("/") > 0)) {
            terms.push({
              term: t,
              entryName,
              worldbookName: wbName,
              content: e.content.trim(),
            });
          }
        }
      }
    };
    if (activeCard?.lorebook?.length) {
      pushEntries(`${activeCard.name} · 内嵌世界书`, activeCard.lorebook);
    }
    const mountedIds = new Set(activeSession?.worldbookIds ?? []);
    for (const wb of theaterSnapshot?.worldbooks ?? []) {
      if (wb.enabledGlobally || mountedIds.has(wb.id)) {
        pushEntries(wb.name, wb.entries);
      }
    }
    return terms;
  }, [
    typography.worldbookGlossEnabled,
    activeCard,
    activeSession?.worldbookIds,
    theaterSnapshot?.worldbooks,
  ]);

  // Pair each stage turn with its preceding user prompt as a browsable folio page
  const stagePages = useMemo<StagePageEntry[]>(() => {
    if (!activeSession) return [];
    const pages: StagePageEntry[] = [];
    let pendingUserPrompt: string | null = null;
    for (const turn of activeSession.turns) {
      if (turn.role === "user") {
        pendingUserPrompt = turn.userInput?.trim() || null;
      } else if (turn.role === "stage" && turn.beats.length > 0) {
        pages.push({
          stageTurn: turn,
          userPrompt: pendingUserPrompt,
          pageNumber: pages.length + 1,
        });
        pendingUserPrompt = null;
      }
    }
    return pages;
  }, [activeSession]);

  const totalPages = stagePages.length;
  const isViewingHistory =
    viewingPageIndex !== null &&
    totalPages > 0 &&
    viewingPageIndex >= 0 &&
    viewingPageIndex < totalPages - 1;

  const activePageIndex = isViewingHistory
    ? viewingPageIndex
    : Math.max(0, totalPages - 1);

  const displayedStageTurn = useMemo(() => {
    if (!isViewingHistory && streamingTurn && streamingTurn.beats.length > 0) {
      return streamingTurn;
    }
    return stagePages[activePageIndex]?.stageTurn ?? null;
  }, [isViewingHistory, streamingTurn, stagePages, activePageIndex]);

  const displayedUserPrompt = useMemo(() => {
    if (!isViewingHistory && streamingTurn && activeSession) {
      for (let i = activeSession.turns.length - 1; i >= 0; i--) {
        if (activeSession.turns[i].role === "user" && activeSession.turns[i].userInput) {
          return activeSession.turns[i].userInput ?? null;
        }
      }
    }
    return stagePages[activePageIndex]?.userPrompt ?? null;
  }, [isViewingHistory, streamingTurn, activeSession, stagePages, activePageIndex]);

  const latestStageTurn = useMemo(() => {
    if (streamingTurn && streamingTurn.beats.length > 0) return streamingTurn;
    return stagePages[stagePages.length - 1]?.stageTurn ?? null;
  }, [streamingTurn, stagePages]);

  // All story tree nodes (hydrated from backend or synthesized cleanly from active turns)
  const storyNodes = useMemo<TheaterStoryNode[]>(() => {
    if (activeSession?.storyNodes && activeSession.storyNodes.length > 0) {
      return activeSession.storyNodes;
    }
    return stagePages.map((p, idx) => ({
      id: p.stageTurn.id,
      parentId: idx > 0 ? stagePages[idx - 1].stageTurn.id : null,
      userInput: p.userPrompt,
      stageTurn: p.stageTurn,
      createdAt: p.stageTurn.createdAt,
    }));
  }, [activeSession?.storyNodes, stagePages]);

  const currentStoryNode = useMemo<TheaterStoryNode | null>(() => {
    const id = displayedStageTurn?.id;
    if (!id) return null;
    return storyNodes.find((n) => n.id === id) ?? null;
  }, [storyNodes, displayedStageTurn?.id]);

  const currentNodeSiblings = useMemo<TheaterStoryNode[]>(() => {
    if (!currentStoryNode) return [];
    const pid = currentStoryNode.parentId ?? null;
    return storyNodes.filter((n) => (n.parentId ?? null) === pid);
  }, [storyNodes, currentStoryNode]);

  const currentSiblingIdx = useMemo(() => {
    if (!currentStoryNode) return 0;
    return Math.max(0, currentNodeSiblings.findIndex((n) => n.id === currentStoryNode.id));
  }, [currentNodeSiblings, currentStoryNode]);

  // Exit inline edit & quick popovers cleanly when switching pages/sessions
  useEffect(() => {
    setEditingNodeId(null);
    setSparksPopoverOpen(false);
  }, [displayedStageTurn?.id, activeSession?.id]);

  const currentBeats = displayedStageTurn?.beats ?? [];
  const clampedBeatIndex = isViewingHistory
    ? Math.max(0, currentBeats.length - 1)
    : Math.min(beatIndex, Math.max(0, currentBeats.length - 1));
  const currentBeat: TheaterStageBeat | null = currentBeats[clampedBeatIndex] ?? null;
  const revealedBeats = isViewingHistory
    ? currentBeats
    : currentBeats.slice(0, clampedBeatIndex + 1);

  const parsedRevealedBeats = useMemo(
    () =>
      revealedBeats.map((beat) => ({
        beat,
        extracted: extractTheaterStatusBlocks(beat.displayText),
      })),
    [revealedBeats],
  );

  const extractedStatusBlocks = useMemo(() => {
    const blocks: TheaterStatusBlock[] = [];
    for (const item of parsedRevealedBeats) {
      for (const b of item.extracted.statusBlocks) {
        blocks.push(b);
      }
    }
    return blocks;
  }, [parsedRevealedBeats]);

  // Fallback to the most recent status block along the active timeline so the left frontispiece
  // stays alive even on turns where the model didn't repeat [STATUS].
  const frontispieceStatusBlocks = useMemo<TheaterStatusBlock[]>(() => {
    if (extractedStatusBlocks.length > 0) return extractedStatusBlocks;
    for (let i = activePageIndex; i >= 0; i--) {
      const turn = stagePages[i]?.stageTurn;
      if (!turn) continue;
      for (let b = turn.beats.length - 1; b >= 0; b--) {
        const res = extractTheaterStatusBlocks(turn.beats[b].displayText);
        if (res.statusBlocks.length > 0) return res.statusBlocks;
      }
    }
    return [];
  }, [extractedStatusBlocks, stagePages, activePageIndex]);

  const effectiveProvider =
    activeSession?.providerOverride || runtimeConfig?.reason_primary?.provider || "";
  const effectiveModel =
    activeSession?.modelOverride || runtimeConfig?.reason_primary?.model || "";
  const isCustomModelOverride = Boolean(
    activeSession?.providerOverride || activeSession?.modelOverride,
  );

  // Build available provider -> models list from RuntimeConfig + ModelCatalog
  const availableModelGroups = useMemo(() => {
    const groups: Array<{ provider: string; models: string[] }> = [];
    const providerKeys = Object.keys(runtimeConfig?.providers ?? {});
    const allKeys = new Set<string>([
      ...providerKeys,
      ...Object.keys(modelCatalog?.providers ?? {}),
    ]);
    for (const prov of allKeys) {
      const seen = new Set<string>();
      const catModels = modelCatalog?.providers?.[prov]?.models ?? [];
      for (const m of catModels) {
        if (m.id?.trim()) seen.add(m.id.trim());
      }
      if (runtimeConfig?.reason_primary?.provider === prov && runtimeConfig.reason_primary.model) {
        seen.add(runtimeConfig.reason_primary.model);
      }
      if (runtimeConfig?.reason_backup?.provider === prov && runtimeConfig.reason_backup.model) {
        seen.add(runtimeConfig.reason_backup.model);
      }
      if (seen.size > 0 || providerKeys.includes(prov)) {
        groups.push({ provider: prov, models: Array.from(seen) });
      }
    }
    return groups;
  }, [runtimeConfig, modelCatalog]);

  // Turn & cumulative session usage ledger
  const currentTurnMetrics: TheaterTurnMetrics | null = useMemo(() => {
    if (displayedStageTurn?.metrics) return displayedStageTurn.metrics;
    for (let i = stagePages.length - 1; i >= 0; i--) {
      if (stagePages[i]?.stageTurn.metrics) return stagePages[i].stageTurn.metrics ?? null;
    }
    return null;
  }, [displayedStageTurn?.metrics, stagePages]);

  const sessionLedgerTotals = useMemo(() => {
    let turns = 0;
    let promptTokens = 0;
    let completionTokens = 0;
    let cachedTokens = 0;
    let totalCostUsd = 0;
    let hasKnownCost = false;
    for (const page of stagePages) {
      const m = page.stageTurn.metrics;
      if (!m) continue;
      turns += 1;
      promptTokens += m.promptTokens;
      completionTokens += m.completionTokens;
      cachedTokens += m.cachedTokens;
      const c = resolveTurnCostUsd(m, typography);
      if (c !== null) {
        totalCostUsd += c;
        hasKnownCost = true;
      }
    }
    return {
      turns,
      promptTokens,
      completionTokens,
      cachedTokens,
      cacheRatio: promptTokens > 0 ? cachedTokens / promptTokens : 0,
      totalCostUsd: hasKnownCost ? totalCostUsd : null,
    };
  }, [stagePages, typography]);

  const handleSelectSessionModel = useCallback(
    async (providerOverride: string | null, modelOverride: string | null) => {
      if (!activeSession) return;
      try {
        theaterFoley.playClick("soft");
        const updated = await theaterApi.updateSettings(activeSession.id, {
          providerOverride,
          modelOverride,
        });
        setActiveSession(updated);
        setModelMenuOpen(false);
        await refreshTheaterCatalog();
        showNotice(
          modelOverride
            ? `本篇已切换至 ${modelOverride}`
            : "本篇已恢复跟随全局主推理模型",
        );
      } catch (err) {
        showNotice(`切换模型失败：${String(err)}`);
      }
    },
    [activeSession, refreshTheaterCatalog, showNotice],
  );

  const isLiveStreamingTurn =
    !isViewingHistory &&
    Boolean(streamingTurn && streamingTurn.beats.length > 0 && displayedStageTurn?.id === streamingTurn.id);

  const currentBeatProse =
    parsedRevealedBeats[parsedRevealedBeats.length - 1]?.extracted.prose ?? "";

  useEffect(() => {
    if (isViewingHistory || !currentBeat || currentBeatProse.length === 0) {
      setBeatRevealDone(true);
    } else if (!isLiveStreamingTurn) {
      setBeatRevealDone(false);
    }
  }, [isViewingHistory, currentBeat?.sequence, displayedStageTurn?.id, isLiveStreamingTurn]);

  useEffect(() => {
    const el = manuscriptScrollRef.current;
    if (!el) return;
    if (isViewingHistory || (clampedBeatIndex === 0 && !isLiveStreamingTurn)) {
      el.scrollTop = 0;
      isUserNearBottomRef.current = true;
    } else if (isLiveStreamingTurn) {
      if (isUserNearBottomRef.current) {
        el.scrollTop = el.scrollHeight;
      }
    } else {
      el.scrollTo({ top: el.scrollHeight, behavior: "smooth" });
    }
  }, [
    isViewingHistory,
    activePageIndex,
    clampedBeatIndex,
    displayedStageTurn?.id,
    currentBeat?.sequence,
    isLiveStreamingTurn,
    currentBeatProse.length,
  ]);

  const flipToPreviousPage = useCallback(() => {
    if (totalPages <= 1 || activePageIndex <= 0) return;
    stopAudioAndLease();
    setViewingPageIndex(activePageIndex - 1);
    triggerPageFlip("chapter-back", true);
  }, [totalPages, activePageIndex, stopAudioAndLease, triggerPageFlip]);

  const flipToNextPage = useCallback(() => {
    if (totalPages <= 1 || activePageIndex >= totalPages - 1) return;
    const nextIdx = activePageIndex + 1;
    setViewingPageIndex(nextIdx >= totalPages - 1 ? null : nextIdx);
    setBeatIndex(0);
    triggerPageFlip("chapter", true);
  }, [totalPages, activePageIndex, triggerPageFlip]);

  const jumpToPage = useCallback(
    (targetIdx: number) => {
      if (totalPages <= 1 || targetIdx < 0 || targetIdx >= totalPages) return;
      if (targetIdx === activePageIndex) return;
      const goingBack = targetIdx < activePageIndex;
      if (goingBack) stopAudioAndLease();
      setViewingPageIndex(targetIdx >= totalPages - 1 ? null : targetIdx);
      setBeatIndex(0);
      triggerPageFlip(goingBack ? "chapter-back" : "chapter", true);
    },
    [totalPages, activePageIndex, stopAudioAndLease, triggerPageFlip],
  );

  const handleManuscriptWheel = useCallback(
    (e: React.WheelEvent<HTMLDivElement>) => {
      if (totalPages <= 1) return;
      const el = manuscriptScrollRef.current;
      if (!el) return;

      const atTop = el.scrollTop <= 2;
      const atBottom = el.scrollTop + el.clientHeight >= el.scrollHeight - 2;
      const wantsPrev = e.deltaY < 0 && atTop && activePageIndex > 0;
      const wantsNext = e.deltaY > 0 && atBottom && activePageIndex < totalPages - 1;

      if (!wantsPrev && !wantsNext) {
        wheelAccumRef.current = 0;
        return;
      }

      const now = performance.now();
      if (now - lastWheelFlipAtRef.current < 420) return;

      // Reset accumulator if wheel direction flips
      if (
        (wheelAccumRef.current > 0 && e.deltaY < 0) ||
        (wheelAccumRef.current < 0 && e.deltaY > 0)
      ) {
        wheelAccumRef.current = 0;
      }

      wheelAccumRef.current += e.deltaY;
      if (wheelResetTimerRef.current !== null) {
        window.clearTimeout(wheelResetTimerRef.current);
      }
      wheelResetTimerRef.current = window.setTimeout(() => {
        wheelAccumRef.current = 0;
        wheelResetTimerRef.current = null;
      }, 260);

      if (wheelAccumRef.current <= -85 && wantsPrev) {
        wheelAccumRef.current = 0;
        lastWheelFlipAtRef.current = now;
        flipToPreviousPage();
      } else if (wheelAccumRef.current >= 85 && wantsNext) {
        wheelAccumRef.current = 0;
        lastWheelFlipAtRef.current = now;
        flipToNextPage();
      }
    },
    [totalPages, activePageIndex, flipToPreviousPage, flipToNextPage],
  );

  const synthesizeBeat = useCallback(
    (beat: TheaterStageBeat): Promise<string | null> => {
      if (isTheaterNarratorSpeaker(beat.speakerId)) {
        return Promise.resolve(null);
      }
      const text = beat.speechText?.trim();
      if (!text) return Promise.resolve(null);

      const binding = activeCard?.voiceBinding;
      const language = binding?.language?.trim() || beat.speechLanguage || "ja";
      const provider = binding?.provider?.trim() || undefined;
      const model = binding?.model?.trim() || undefined;
      const refAudioPath = binding?.refAudioPath?.trim() || undefined;
      const style = binding?.style?.trim() || undefined;

      const key = `${beat.speakerId}|${provider ?? ""}|${model ?? ""}|${refAudioPath ?? ""}|${language}|${text}`;
      const existing = prefetchCacheRef.current.get(key);
      if (existing) return existing;

      const job = commandBus
        .prepareCachedSpeech(text, beat.emotion, language, {
          provider,
          model,
          refAudioPath,
          style,
        })
        .then((res) => (res && typeof res.wav_path === "string" ? res.wav_path : null))
        .catch(() => null);
      const cache = prefetchCacheRef.current;
      if (cache.size >= 24) {
        const oldestKey = cache.keys().next().value;
        if (oldestKey !== undefined) {
          cache.delete(oldestKey);
        }
      }
      cache.set(key, job);
      return job;
    },
    [activeCard?.voiceBinding],
  );

  useEffect(() => {
    if (!voiceOn || isViewingHistory || !currentBeat) {
      stopAudioAndLease();
      return;
    }
    let cancelled = false;
    const nextBeat = currentBeats[clampedBeatIndex + 1];
    if (nextBeat && nextBeat.speechText?.trim() && !isTheaterNarratorSpeaker(nextBeat.speakerId)) {
      void synthesizeBeat(nextBeat);
    }

    if (isTheaterNarratorSpeaker(currentBeat.speakerId) || !currentBeat.speechText?.trim()) {
      stopAudioAndLease();
      return;
    }

    void synthesizeBeat(currentBeat).then(async (wavPath) => {
      if (cancelled || !wavPath) return;
      try {
        stopAudioAndLease();
        const lease = await theaterApi.acquireAudioLease().catch(() => null);
        if (cancelled) {
          if (typeof lease?.token === "number") {
            void theaterApi.releaseAudioLease(lease.token).catch(() => {});
          }
          return;
        }
        leaseTokenRef.current = typeof lease?.token === "number" ? lease.token : null;

        const audio = new Audio(convertFileSrc(wavPath));
        audio.crossOrigin = "anonymous";
        audioRef.current = audio;

        let analyser: AnalyserNode | null = null;
        let freqData: Uint8Array<ArrayBuffer> | null = null;
        try {
          const AudioCtx = window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
          if (AudioCtx) {
            const audioCtx = new AudioCtx();
            audioCtxRef.current = audioCtx;
            const source = audioCtx.createMediaElementSource(audio);
            analyser = audioCtx.createAnalyser();
            analyser.fftSize = 64;
            source.connect(analyser);
            analyser.connect(audioCtx.destination);
            freqData = new Uint8Array(analyser.frequencyBinCount);
          }
        } catch {
          closeActiveAudioContext();
          analyser = null;
        }

        const driveLipSync = () => {
          if (cancelled || audio.paused || audio.ended) {
            mouthSignalRef.current.reset();
            return;
          }
          if (analyser && freqData) {
            analyser.getByteFrequencyData(freqData);
            let sum = 0;
            let low = 0;
            let high = 0;
            for (let i = 0; i < freqData.length; i++) {
              const v = freqData[i] / 255;
              sum += v;
              if (i < freqData.length / 2) low += v;
              else high += v;
            }
            const avg = Math.min(1, (sum / Math.max(1, freqData.length)) * 2.2);
            const form = low + high > 0.05 ? (high - low) / (low + high) : 0;
            mouthSignalRef.current.publish(avg, form);
          } else {
            mouthSignalRef.current.publish(0.42, Math.sin(performance.now() * 0.015) * 0.5);
          }
          lipSyncRafRef.current = requestAnimationFrame(driveLipSync);
        };

        const cleanupPlayback = () => {
          setAudioPlaying(false);
          mouthSignalRef.current.reset();
          if (lipSyncRafRef.current !== null) {
            cancelAnimationFrame(lipSyncRafRef.current);
            lipSyncRafRef.current = null;
          }
          if (audioRef.current === audio) {
            audioRef.current = null;
          }
          audio.onended = null;
          audio.onpause = null;
          if (typeof audio.removeAttribute === "function") {
            audio.removeAttribute("src");
          } else {
            audio.src = "";
          }
          if (typeof audio.load === "function") {
            audio.load();
          }
          const token = leaseTokenRef.current;
          if (token !== null) {
            leaseTokenRef.current = null;
            void theaterApi.releaseAudioLease(token).catch(() => {});
          }
          closeActiveAudioContext();
        };

        audio.onended = cleanupPlayback;
        audio.onpause = cleanupPlayback;
        setAudioPlaying(true);
        lipSyncRafRef.current = requestAnimationFrame(driveLipSync);
        await audio.play();
      } catch {
        stopAudioAndLease();
      }
    });

    return () => {
      cancelled = true;
    };
  }, [voiceOn, isViewingHistory, currentBeat, clampedBeatIndex, currentBeats, synthesizeBeat, stopAudioAndLease, closeActiveAudioContext]);

  const advanceBeat = useCallback(() => {
    if (isViewingHistory || !currentBeat) return;
    if (!beatRevealDone) {
      setRevealNonce((n) => n + 1);
      setBeatRevealDone(true);
      return;
    }
    if (clampedBeatIndex < currentBeats.length - 1) {
      triggerPageFlip("leaf", true);
      setBeatIndex((i) => i + 1);
    }
  }, [isViewingHistory, currentBeat, beatRevealDone, clampedBeatIndex, currentBeats.length, triggerPageFlip]);

  useEffect(() => {
    if (!autoPlay || isViewingHistory || !currentBeat) return;
    if (!beatRevealDone) return;
    if (clampedBeatIndex >= currentBeats.length - 1) return;
    const wait = Math.max(1200, currentBeat.pauseAfterMs + 1400);
    const timer = window.setTimeout(() => {
      triggerPageFlip("leaf", true);
      setBeatIndex((i) => i + 1);
    }, wait);
    return () => window.clearTimeout(timer);
  }, [autoPlay, isViewingHistory, currentBeat, beatRevealDone, clampedBeatIndex, currentBeats.length, triggerPageFlip]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA")) return;
      if (e.code === "Space") {
        e.preventDefault();
        advanceBeat();
      } else if (e.key === "ArrowLeft" || e.key === "PageUp" || e.code === "Numpad8") {
        e.preventDefault();
        flipToPreviousPage();
      } else if (e.key === "ArrowRight" || e.key === "PageDown" || e.code === "Numpad2") {
        e.preventDefault();
        flipToNextPage();
      } else if (e.key === "ArrowUp") {
        const el = manuscriptScrollRef.current;
        if (!el || el.scrollTop <= 2) {
          e.preventDefault();
          flipToPreviousPage();
        } else {
          e.preventDefault();
          el.scrollBy({ top: -96, behavior: "smooth" });
        }
      } else if (e.key === "ArrowDown") {
        const el = manuscriptScrollRef.current;
        if (!el || el.scrollTop + el.clientHeight >= el.scrollHeight - 2) {
          e.preventDefault();
          flipToNextPage();
        } else {
          e.preventDefault();
          el.scrollBy({ top: 96, behavior: "smooth" });
        }
      } else if (e.key === "Escape") {
        if (editingNodeId) setEditingNodeId(null);
        else if (cgOverlayPath) setCgOverlayPath(null);
        else if (backlogOpen) setBacklogOpen(false);
        else if (drawerOpen) setDrawerOpen(false);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [advanceBeat, flipToPreviousPage, flipToNextPage, editingNodeId, cgOverlayPath, backlogOpen, drawerOpen]);

  const handleSelectSession = useCallback(async (sessionId: string) => {
    if (activeSession?.id === sessionId) {
      setDrawerOpen(false);
      return;
    }
    try {
      const loaded = await theaterApi.getSession(sessionId);
      setStreamingTurn(null);
      setLiveAtmosphere(null);
      setActiveSession(loaded);
      setViewingPageIndex(null);
      setBeatIndex(0);
      setDrawerOpen(false);
      triggerPageFlip("chapter", true);
    } catch (err) {
      showNotice(`翻阅篇章失败：${String(err)}`);
    }
  }, [activeSession?.id, showNotice, triggerPageFlip]);

  const handleSend = useCallback(async (contentRaw: string) => {
    if (!activeSession || sending) return;
    const content = contentRaw.trim();
    if (!content) return;
    // If browsing an older page, sending naturally spawns a new branch child right under that page!
    const branchParentId = isViewingHistory ? currentStoryNode?.id : undefined;
    setViewingPageIndex(null);
    setSending(true);
    try {
      const res = await theaterApi.sendTurn(activeSession.id, content, branchParentId);
      setStreamingTurn(null);
      setActiveSession(res.session);
      setViewingPageIndex(null);
      setBeatIndex(0);
      const refreshed = await theaterApi.getState();
      setSessions(refreshed.sessions);
      if (res.loreMatched > 0) {
        showNotice(`世界书命中 ${res.loreMatched} 条设定`);
      }
    } catch (err) {
      setStreamingTurn(null);
      showNotice(`推进篇章失败：${String(err)}`);
    } finally {
      setSending(false);
    }
  }, [activeSession, sending, isViewingHistory, currentStoryNode?.id, showNotice]);

  const handleStartEditCurrentPage = useCallback(() => {
    if (!currentStoryNode || sending) return;
    theaterFoley.playClick("soft");
    setEditUserDraft(currentStoryNode.userInput ?? "");
    const combinedProse = currentStoryNode.stageTurn.beats
      .map((b) => b.displayText)
      .join("\n\n");
    setEditProseDraft(combinedProse);
    setEditingNodeId(currentStoryNode.id);
  }, [currentStoryNode, sending]);

  const handleSaveEditCurrentPage = useCallback(async () => {
    if (!activeSession || !editingNodeId || savingEdit) return;
    const trimmedProse = editProseDraft.trim();
    if (!trimmedProse) {
      showNotice("正文不能为空");
      return;
    }
    setSavingEdit(true);
    try {
      const updated = await theaterApi.editNode(activeSession.id, editingNodeId, {
        ...(currentStoryNode?.userInput !== undefined ? { userInput: editUserDraft } : {}),
        displayText: trimmedProse,
      });
      theaterFoley.playWaxSeal();
      setActiveSession(updated);
      setEditingNodeId(null);
      showNotice("已润色并保存本页手稿");
    } catch (err) {
      showNotice(`润色保存失败：${String(err)}`);
    } finally {
      setSavingEdit(false);
    }
  }, [activeSession, editingNodeId, savingEdit, editProseDraft, editUserDraft, currentStoryNode?.userInput, showNotice]);

  const handleRegenerateCurrentPage = useCallback(async () => {
    if (!activeSession || !currentStoryNode || sending) return;
    theaterFoley.playPageTurn("forward");
    setSending(true);
    setEditingNodeId(null);
    try {
      const res = await theaterApi.regenerateNode(activeSession.id, currentStoryNode.id);
      setStreamingTurn(null);
      setActiveSession(res.session);
      setViewingPageIndex(null);
      setBeatIndex(0);
      const refreshed = await theaterApi.getState();
      setSessions(refreshed.sessions);
      showNotice("已生成新版草稿（原稿保留在分支树中）");
    } catch (err) {
      setStreamingTurn(null);
      showNotice(`重演失败：${String(err)}`);
    } finally {
      setSending(false);
    }
  }, [activeSession, currentStoryNode, sending, showNotice]);

  const handleSelectTreeNode = useCallback(
    async (nodeId: string, followLatestDescendant: boolean) => {
      if (!activeSession || sending) return;
      try {
        stopAudioAndLease();
        const updated = await theaterApi.selectNode(
          activeSession.id,
          nodeId,
          followLatestDescendant,
        );
        setStreamingTurn(null);
        setActiveSession(updated);
        // Find where the chosen node sits along the newly activated path
        const pathStageIds = updated.turns
          .filter((t) => t.role === "stage" && t.beats.length > 0)
          .map((t) => t.id);
        const targetPos = pathStageIds.indexOf(nodeId);
        if (followLatestDescendant && targetPos >= 0 && targetPos < pathStageIds.length - 1) {
          setViewingPageIndex(targetPos);
        } else {
          setViewingPageIndex(null);
        }
        setBeatIndex(0);
        triggerPageFlip("chapter", true);
        if (!followLatestDescendant) {
          showNotice("已定位到此分支起点，下一次书写将由此分岔");
        }
      } catch (err) {
        showNotice(`切换分支失败：${String(err)}`);
      }
    },
    [activeSession, sending, stopAudioAndLease, triggerPageFlip, showNotice],
  );

  const handleDeleteTreeNode = useCallback(
    async (nodeId: string) => {
      if (!activeSession || sending) return;
      try {
        stopAudioAndLease();
        const updated = await theaterApi.deleteNode(activeSession.id, nodeId);
        setStreamingTurn(null);
        setActiveSession(updated);
        setViewingPageIndex(null);
        setBeatIndex(0);
        triggerPageFlip("chapter-back", true);
        showNotice("已剪除该分支节点");
      } catch (err) {
        showNotice(`剪枝失败：${String(err)}`);
      }
    },
    [activeSession, sending, stopAudioAndLease, triggerPageFlip, showNotice],
  );

  const handleImportFiles = useCallback(async (files: FileList | null) => {
    if (!files || files.length === 0) return;
    const file = files[0];
    try {
      const b64 = await fileToBase64(file);
      const card = await theaterApi.importCard(b64);
      const session = await theaterApi.createSession(card.id);
      const state = await theaterApi.getState();
      setCards(state.cards);
      setSessions(state.sessions);
      setActiveSession(session);
      setStreamingTurn(null);
      setLiveAtmosphere(null);
      setViewingPageIndex(null);
      setBeatIndex(0);
      setDrawerOpen(false);
      triggerPageFlip("chapter", true);
      showNotice(
        card.visualKind === "portrait_sprites"
          ? `已导入差分角色卡「${card.name}」（提取 ${Object.keys(card.expressionSprites ?? {}).length} 张表情立绘）`
          : `已导入角色卡「${card.name}」（默认记忆隔离）`,
      );
    } catch (err) {
      showNotice(`角色卡导入失败：${String(err)}`);
    }
  }, [showNotice, triggerPageFlip]);

  const handleToggleMemoryScope = useCallback(async () => {
    if (!activeSession) return;
    theaterFoley.playClick("soft");
    const nextScope =
      activeSession.memoryScope === "isolated" ? "companion_shared" : "isolated";
    try {
      const updated = await theaterApi.updateSettings(activeSession.id, {
        memoryScope: nextScope,
      });
      setActiveSession(updated);
      showNotice(
        nextScope === "companion_shared"
          ? "已切换为与主伴侣共享记忆（仅读取；回流需单独开启）"
          : "已切换为严格记忆隔离",
      );
    } catch (err) {
      showNotice(String(err));
    }
  }, [activeSession, showNotice]);

  const handleToggleFlowback = useCallback(async () => {
    if (!activeSession) return;
    theaterFoley.playClick("soft");
    try {
      const updated = await theaterApi.updateSettings(activeSession.id, {
        flowbackOptIn: !activeSession.flowbackOptIn,
      });
      setActiveSession(updated);
      showNotice(
        updated.flowbackOptIn ? "已开启篇章记忆回流至主伴侣" : "已关闭篇章记忆回流",
      );
    } catch (err) {
      showNotice(String(err));
    }
  }, [activeSession, showNotice]);

  const handleGenerateCg = useCallback(async () => {
    if (!activeSession || !latestStageTurn || cgGenerating) return;
    theaterFoley.playClick("brass");
    setCgGenerating(true);
    try {
      const res = await theaterApi.generateCg(activeSession.id, latestStageTurn.id);
      if (res.imagePath) {
        setCgOverlayPath(res.imagePath);
        const reloaded = await theaterApi.getSession(activeSession.id);
        setActiveSession(reloaded);
        showNotice(res.status === "cache_hit" ? "已加载缓存插画" : "已绘就这一刻的插画");
      } else {
        showNotice(res.detail ?? "请先在设置中配置生图模型以绘制插画");
      }
    } catch (err) {
      showNotice(`插画绘制失败：${String(err)}`);
    } finally {
      setCgGenerating(false);
    }
  }, [activeSession, latestStageTurn, cgGenerating, showNotice]);

  const handleSaveCardVoice = useCallback(async (cardId: string) => {
    theaterFoley.playClick("brass");
    try {
      const binding: TheaterVoiceBinding | null =
        voiceDraftMode === "default" && !voiceDraftRefAudio.trim()
          ? null
          : {
              provider: voiceDraftMode === "default" ? null : voiceDraftMode,
              model: voiceDraftModel.trim() || "default",
              language: voiceDraftLang,
              refAudioPath: voiceDraftRefAudio.trim() || null,
            };
      const updated = await theaterApi.updateCardVoice(cardId, binding);
      setCards((prev) => prev.map((c) => (c.id === updated.id ? updated : c)));
      setEditingVoiceCardId(null);
      prefetchCacheRef.current.clear();
      showNotice(binding ? `已更新「${updated.name}」的剧场声线绑定` : `已恢复「${updated.name}」为默认声线`);
    } catch (err) {
      showNotice(`声线绑定保存失败：${String(err)}`);
    }
  }, [voiceDraftMode, voiceDraftModel, voiceDraftLang, voiceDraftRefAudio, showNotice]);

  const handleCloseWindow = useCallback(() => {
    theaterFoley.playClick("soft");
    stopAudioAndLease();
    void commandBus.closeWindow("theater").catch(() => {});
  }, [stopAudioAndLease]);

  const backgroundSrc = activeSession?.currentBackgroundPath
    ? convertFileSrc(activeSession.currentBackgroundPath)
    : null;
  const effectiveLighting = liveAtmosphere?.lighting ?? activeSession?.currentLighting;
  const effectiveBgmMood = liveAtmosphere?.bgmMood ?? activeSession?.currentBgmMood;
  const effectiveWeather: TheaterWeatherKind =
    liveAtmosphere?.weather ??
    inferTheaterWeather(effectiveLighting, effectiveBgmMood, activeSession?.currentSceneTag);

  const resolvedSpritePath = resolveCardExpressionSprite(activeCard, currentBeat?.emotion);
  const spriteSrc = resolvedSpritePath ? convertFileSrc(resolvedSpritePath) : null;
  const avatarSrc = activeCard?.avatarPath ? convertFileSrc(activeCard.avatarPath) : null;
  const isNarrator = isTheaterNarratorSpeaker(currentBeat?.speakerId);

  const emotionMeta =
    EMOTION_SEAL[currentBeat?.emotion?.toLowerCase() ?? "calm"] ?? EMOTION_SEAL.calm;

  const isWaitingFirstStreamBeat = !isViewingHistory && sending && (!streamingTurn || streamingTurn.beats.length === 0);
  const displayedPageNumber = Math.max(1, activePageIndex + 1);
  const washGradient = useMemo(
    () => parchmentWashForMood(effectiveLighting, effectiveBgmMood),
    [effectiveLighting, effectiveBgmMood],
  );

  const handleComposerSubmit = useCallback(
    (content: string) => {
      void handleSend(content);
    },
    [handleSend],
  );

  const composerFooterLeft = useMemo(() => {
    if (sending) return null;
    return (
      <div className="relative flex min-w-0 items-center gap-2.5">
        {!isViewingHistory &&
          latestStageTurn &&
          latestStageTurn.suggestedActions.length > 0 && (
            <div className="relative shrink-0">
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  setMetricsPopoverOpen(false);
                  setSparksPopoverOpen((v) => !v);
                }}
                title="快速展开本轮续写建议（页尾正文下方也可直接点选）"
                className={`inline-flex items-center gap-1 rounded-full border px-2 py-[1px] text-[10.5px] transition-colors cursor-pointer ${
                  sparksPopoverOpen
                    ? "border-[#9E3B49]/55 bg-[#F6E4DE]/85 text-[#7A2A34]"
                    : "border-[#C5A265]/48 bg-[#FBF7EE]/85 text-[#6A553E] hover:border-[#A88652] hover:text-[#2B231E]"
                }`}
              >
                <span aria-hidden="true" className="text-[9px] text-[#B08A4E]">
                  ✦
                </span>
                <span>灵感签({latestStageTurn.suggestedActions.length})</span>
              </button>

              {sparksPopoverOpen && (
                <div className="absolute bottom-full left-0 z-50 mb-2 w-[360px] max-w-[70vw] rounded-[10px] border border-[#C8B289] bg-[#FBF6EA] p-2.5 text-left shadow-[0_12px_32px_rgba(68,50,30,0.24)]">
                  <div className="mb-1.5 flex items-center justify-between border-b border-[#E3D3B3] pb-1 text-[11px] font-medium text-[#7A5E38]">
                    <span>✦ 续写灵感签</span>
                    <button
                      type="button"
                      onClick={() => setSparksPopoverOpen(false)}
                      className="text-[#7D6A50] hover:text-[#2F2418] cursor-pointer"
                    >
                      ✕
                    </button>
                  </div>
                  <div className="flex flex-col gap-0.5">
                    {latestStageTurn.suggestedActions.map((spark, idx) => (
                      <button
                        type="button"
                        key={`pop-spark-${idx}-${spark}`}
                        onClick={() => {
                          theaterFoley.playClick("brass");
                          setSparksPopoverOpen(false);
                          void handleSend(spark);
                        }}
                        className="theater-ink-choice"
                      >
                        <svg
                          viewBox="0 0 12 12"
                          className="theater-ink-choice-ornament h-2.5 w-2.5"
                          fill="currentColor"
                          aria-hidden="true"
                        >
                          <path d="M6 0.8 L11.2 6 L6 11.2 L0.8 6 Z" />
                        </svg>
                        <span className="leading-snug">{spark}</span>
                      </button>
                    ))}
                  </div>
                </div>
              )}
            </div>
          )}

        {typography.showMetricsFooter && currentTurnMetrics && (
          <div className="relative min-w-0">
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                setSparksPopoverOpen(false);
                setMetricsPopoverOpen((v) => !v);
              }}
              title="点击查看本轮与整篇 Token / 缓存 / 速率 / 费用账簿"
              className="flex items-center gap-1.5 truncate font-mono text-[10.5px] text-[#836E55] hover:text-[#2F231D] transition-colors cursor-pointer"
            >
              <span>
                {currentTurnMetrics.usageEstimated ? "~" : ""}
                {formatCompactTokens(currentTurnMetrics.promptTokens)}↑{" "}
                {formatCompactTokens(currentTurnMetrics.completionTokens)}↓
              </span>
              {currentTurnMetrics.cachedTokens > 0 && (
                <span className="text-[#2E5641]">
                  缓存{Math.round(currentTurnMetrics.cacheHitRatio * 100)}%
                </span>
              )}
              <span>{currentTurnMetrics.tps.toFixed(1)}t/s</span>
              <span>
                {formatTurnCost(
                  resolveTurnCostUsd(currentTurnMetrics, typography),
                  typography,
                )}
              </span>
            </button>

            {metricsPopoverOpen && (
              <div className="absolute bottom-full left-0 z-50 mb-2 w-[300px] rounded-[10px] border border-[#C8B289] bg-[#FBF6EA] p-3 text-left text-[11.5px] text-[#2F2418] shadow-[0_12px_32px_rgba(68,50,30,0.24)]">
                <div className="mb-2 flex items-center justify-between border-b border-[#E3D3B3] pb-1.5">
                  <div className="flex items-center gap-1.5 font-semibold">
                    {typography.showModelLogo && (
                      <TheaterVendorLogo
                        provider={currentTurnMetrics.provider}
                        model={currentTurnMetrics.model}
                      />
                    )}
                    <span className="truncate max-w-[180px]">
                      {currentTurnMetrics.model}
                    </span>
                  </div>
                  <button
                    type="button"
                    onClick={() => setMetricsPopoverOpen(false)}
                    className="text-[#7D6A50] hover:text-[#2F2418] cursor-pointer"
                  >
                    ✕
                  </button>
                </div>
                <div className="grid grid-cols-2 gap-x-3 gap-y-1 text-[11px]">
                  <span className="text-[#7B674E]">本轮输入 Token</span>
                  <span className="text-right font-mono">
                    {currentTurnMetrics.usageEstimated ? "~" : ""}
                    {currentTurnMetrics.promptTokens.toLocaleString()}
                  </span>
                  <span className="text-[#7B674E]">缓存命中 (Cache)</span>
                  <span className="text-right font-mono text-[#2E5641]">
                    {currentTurnMetrics.cachedTokens.toLocaleString()} (
                    {Math.round(currentTurnMetrics.cacheHitRatio * 100)}%)
                  </span>
                  <span className="text-[#7B674E]">本轮输出 Token</span>
                  <span className="text-right font-mono">
                    {currentTurnMetrics.completionTokens.toLocaleString()}
                  </span>
                  <span className="text-[#7B674E]">首字延迟 (TTFT)</span>
                  <span className="text-right font-mono">
                    {currentTurnMetrics.ttftMs >= 1000
                      ? `${(currentTurnMetrics.ttftMs / 1000).toFixed(2)}s`
                      : `${currentTurnMetrics.ttftMs}ms`}
                  </span>
                  <span className="text-[#7B674E]">生成速率 (TPS)</span>
                  <span className="text-right font-mono">
                    {currentTurnMetrics.tps.toFixed(1)} tok/s ·{" "}
                    {(currentTurnMetrics.totalMs / 1000).toFixed(1)}s
                  </span>
                  <span className="text-[#7B674E]">本轮参考费用</span>
                  <span className="text-right font-mono font-semibold text-[#7A2A34]">
                    {formatTurnCost(
                      resolveTurnCostUsd(currentTurnMetrics, typography),
                      typography,
                    )}
                  </span>
                </div>
                {sessionLedgerTotals.turns > 1 && (
                  <div className="mt-2 border-t border-[#E3D3B3] pt-1.5 text-[10.5px] text-[#6E5B45]">
                    <div className="flex justify-between">
                      <span>本篇累计（{sessionLedgerTotals.turns} 轮）</span>
                      <span className="font-mono">
                        {formatCompactTokens(sessionLedgerTotals.promptTokens)}↑ /{" "}
                        {formatCompactTokens(sessionLedgerTotals.completionTokens)}↓ ·{" "}
                        {formatTurnCost(sessionLedgerTotals.totalCostUsd, typography)}
                      </span>
                    </div>
                  </div>
                )}
                <div className="mt-2 flex items-center justify-between border-t border-[#E3D3B3] pt-1.5 text-[10.5px]">
                  <span className="text-[#8E7757]">
                    {currentTurnMetrics.usageEstimated
                      ? "接口未返回 usage，按字符估算"
                      : "来自模型接口真实 usage"}
                  </span>
                  <button
                    type="button"
                    onClick={() => {
                      setMetricsPopoverOpen(false);
                      setCodexInitialSection("typography");
                      setCodexOpen(true);
                    }}
                    className="text-[#38487E] hover:underline cursor-pointer"
                  >
                    显示设置
                  </button>
                </div>
              </div>
            )}
          </div>
        )}
      </div>
    );
  }, [
    sending,
    isViewingHistory,
    latestStageTurn,
    sparksPopoverOpen,
    typography,
    currentTurnMetrics,
    metricsPopoverOpen,
    sessionLedgerTotals,
    handleSend,
  ]);

  return (
    <div
      className="parchment-page relative w-full h-full overflow-hidden select-none text-[#2F2722] flex flex-col gap-1.5 p-2.5 rounded-2xl border border-[#C5A265]/58 shadow-[inset_0_0_0_1px_rgba(255,253,246,0.75),0_20px_48px_rgba(52,38,24,0.22)] font-sans"
      onDragOver={(e) => {
        e.preventDefault();
        setDragOver(true);
      }}
      onDragLeave={() => setDragOver(false)}
      onDrop={(e) => {
        e.preventDefault();
        setDragOver(false);
        void handleImportFiles(e.dataTransfer.files);
      }}
    >
      {/* Delicate Single Brass Inner Frame */}
      <div
        aria-hidden="true"
        className="pointer-events-none absolute inset-[5px] rounded-[12px] border border-[#C5A265]/28"
      />

      {/* Compact Sunlit Parchment Book Header */}
      <header
        data-tauri-drag-region
        className="relative z-20 flex items-center justify-between border-b border-[#C5A265]/26 pb-1.5 px-1 cursor-move select-none gap-2"
      >
        <div className="flex items-center gap-2 min-w-0" data-tauri-drag-region>
          <span className="relative flex h-6 w-6 shrink-0 items-center justify-center rounded-full border border-[#C5A265]/60 bg-[#FBF7EE] shadow-[0_1px_3px_rgba(72,54,34,0.08)] overflow-hidden">
            <img
              src={elainaLineartFace}
              alt=""
              aria-hidden="true"
              className="h-full w-full object-cover pointer-events-none"
              style={{ mixBlendMode: "multiply" }}
            />
          </span>
          <h1
            data-tauri-drag-region
            style={{ fontFamily: "var(--font-display)" }}
            className="text-[15.5px] font-semibold tracking-[0.1em] text-[#2B231E] shrink-0"
          >
            《妮可冒险谭》
          </h1>

          {/* Quiet Clickable Model Switcher Stamp with Optional Vendor Logo */}
          {activeSession && (
            <div className="relative flex items-center" data-no-drag>
              <span className="mr-2.5 h-3.5 w-px bg-[#C5A265]/40" aria-hidden="true" />
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  setModelMenuOpen((v) => !v);
                  setManualProviderDraft(effectiveProvider || availableModelGroups[0]?.provider || "");
                  setManualModelDraft(effectiveModel || "");
                }}
                title={`当前模型：${effectiveProvider || "默认"} / ${effectiveModel || "未配置"}（点击切换本篇模型）`}
                className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[11.5px] transition-colors cursor-pointer ${
                  modelMenuOpen || isCustomModelOverride
                    ? "border-[#9E3B49]/55 bg-[#F6E4DE]/80 text-[#7A2A34]"
                    : "border-[#C5A265]/45 bg-[#FBF7EE]/85 text-[#5D4C3E] hover:border-[#A88652] hover:text-[#2B231E]"
                }`}
              >
                {typography.showModelLogo && (
                  <TheaterVendorLogo provider={effectiveProvider} model={effectiveModel} />
                )}
                <span className="max-w-[160px] truncate font-mono text-[11px]">
                  {formatShortModelName(effectiveModel)}
                </span>
                <span className="text-[9.5px] opacity-65">▾</span>
              </button>

              {modelMenuOpen && (
                <div className="absolute left-2.5 top-full z-50 mt-1.5 w-[310px] rounded-[11px] border border-[#C8B289] bg-[#FBF6EA] p-2.5 shadow-[0_14px_34px_rgba(68,50,30,0.24)] text-[#2F2418]">
                  <div className="mb-2 flex items-center justify-between border-b border-[#E3D3B3] pb-1.5">
                    <span className="text-[12px] font-semibold">本篇推理模型</span>
                    <button
                      type="button"
                      onClick={() => setModelMenuOpen(false)}
                      className="text-[11px] text-[#7D6A50] hover:text-[#2F2418] cursor-pointer"
                    >
                      ✕
                    </button>
                  </div>

                  <button
                    type="button"
                    onClick={() => void handleSelectSessionModel(null, null)}
                    className={`mb-2 flex w-full items-center justify-between rounded-[7px] border px-2.5 py-1.5 text-left text-[11.5px] cursor-pointer ${
                      !isCustomModelOverride
                        ? "border-[#9C3B3B] bg-[#F4E3D7]/70 font-medium text-[#7D2828]"
                        : "border-[#E4D6BA] bg-[#FFFDF8] text-[#4C3B28] hover:border-[#C5AE86]"
                    }`}
                  >
                    <span className="truncate">
                      ✦ 跟随全局主模型（{formatShortModelName(runtimeConfig?.reason_primary?.model)}）
                    </span>
                  </button>

                  <div className="max-h-[220px] space-y-2 overflow-y-auto pr-0.5">
                    {availableModelGroups.map((group) => (
                      <div key={group.provider}>
                        <div className="mb-1 px-1 text-[10.5px] font-medium uppercase tracking-wider text-[#8C7554]">
                          {group.provider}
                        </div>
                        <div className="space-y-1">
                          {group.models.map((m) => {
                            const selected =
                              isCustomModelOverride &&
                              activeSession.providerOverride === group.provider &&
                              activeSession.modelOverride === m;
                            return (
                              <button
                                key={`${group.provider}:${m}`}
                                type="button"
                                onClick={() => void handleSelectSessionModel(group.provider, m)}
                                className={`flex w-full items-center gap-1.5 rounded-[6px] border px-2 py-1 text-left font-mono text-[11px] cursor-pointer ${
                                  selected
                                    ? "border-[#9C3B3B] bg-[#F4E3D7]/75 font-semibold text-[#7D2828]"
                                    : "border-transparent bg-[#FFFDF8] text-[#3B2E22] hover:border-[#D6C3A0]"
                                }`}
                              >
                                {typography.showModelLogo && (
                                  <TheaterVendorLogo provider={group.provider} model={m} />
                                )}
                                <span className="truncate">{m}</span>
                              </button>
                            );
                          })}
                        </div>
                      </div>
                    ))}
                  </div>

                  {/* Manual model ID entry for relay/custom models */}
                  <div className="mt-2 border-t border-[#E3D3B3] pt-2">
                    <div className="mb-1 text-[10.5px] text-[#7D6A50]">自定义指定模型 ID</div>
                    <div className="flex gap-1">
                      <input
                        className="min-w-0 flex-1 rounded-[6px] border border-[#D4C2A2] bg-[#FFFDF8] px-2 py-1 font-mono text-[11px] text-[#2F2418] focus:border-[#9E3C3C] focus:outline-none"
                        placeholder="如 deepseek-chat / claude-sonnet-4"
                        value={manualModelDraft}
                        onChange={(e) => setManualModelDraft(e.target.value)}
                      />
                      <button
                        type="button"
                        disabled={!manualModelDraft.trim()}
                        onClick={() =>
                          void handleSelectSessionModel(
                            manualProviderDraft || effectiveProvider || null,
                            manualModelDraft.trim(),
                          )
                        }
                        className="rounded-[6px] border border-[#8E3535] bg-[#8E3535] px-2.5 py-1 text-[11px] text-[#FDF8EE] disabled:opacity-45 cursor-pointer"
                      >
                        应用
                      </button>
                    </div>
                  </div>
                </div>
              )}
            </div>
          )}
        </div>

        <div className="flex items-center gap-3.5 shrink-0" data-no-drag>
          <button
            type="button"
            onClick={() => {
              theaterFoley.playDrawerRustle();
              setDrawerOpen((v) => !v);
            }}
            className={`theater-marginalia-btn ${drawerOpen ? "active" : ""}`}
          >
            <span>目录</span>
            {sessions.length > 1 ? <span className="text-[10.5px] opacity-75">({sessions.length})</span> : null}
          </button>
          <span className="h-3 w-px bg-[#C5A265]/35" aria-hidden="true" />
          <button
            type="button"
            onClick={() => {
              theaterFoley.playDrawerRustle();
              setCodexInitialSection("presets");
              setCodexOpen((v) => !v);
            }}
            className={`theater-marginalia-btn ${codexOpen ? "active" : ""}`}
          >
            <span>藏书阁</span>
          </button>
          <span className="h-3 w-px bg-[#C5A265]/35" aria-hidden="true" />
          <button
            type="button"
            onClick={() => {
              theaterFoley.playDrawerRustle();
              setBacklogOpen((v) => !v);
            }}
            className={`theater-marginalia-btn ${backlogOpen ? "active" : ""}`}
          >
            <span>分支树</span>
            {storyNodes.length > totalPages ? (
              <span className="text-[10.5px] opacity-75">({storyNodes.length})</span>
            ) : null}
          </button>
          <button
            type="button"
            onClick={handleCloseWindow}
            aria-label="关闭妮可冒险谭"
            title="关闭妮可冒险谭"
            className="ml-0.5 flex h-7 w-7 items-center justify-center rounded-full border border-transparent text-[#6C5E50] hover:border-[#C5A265]/50 hover:bg-[#EFE7D6] hover:text-[#2B231E] transition-colors cursor-pointer"
          >
            <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" className="h-3.5 w-3.5">
              <path d="M4 4 L12 12 M12 4 L4 12" />
            </svg>
          </button>
        </div>
      </header>

      {/* Editorial Toast Notice */}
      {notice && (
        <div
          role="status"
          className="absolute top-14 left-1/2 -translate-x-1/2 z-50 px-4 py-1.5 rounded-full bg-[#FBF7EE] border border-[#C5A265]/75 text-xs font-medium text-[#2F231D] shadow-[0_8px_22px_rgba(68,50,30,0.18)]"
        >
          {notice}
        </div>
      )}

      {/* Drag-and-Drop Overlay for SillyTavern PNG / JPG / WebP / JSON / CHARX */}
      {dragOver && (
        <div className="absolute inset-0 z-50 bg-[#F9F4E8]/96 border-2 border-dashed border-[#B08A4E] m-4 rounded-2xl flex flex-col items-center justify-center gap-2 text-[#2F231D]">
          <div style={{ fontFamily: "var(--font-display)" }} className="text-lg font-semibold text-[#7A5628]">
            松开即可导入酒馆角色卡 (PNG / CHARX / JPEG / WebP / JSON)
          </div>
          <div className="text-xs text-[#6B5D51]">
            自动解压多表情差分立绘、CBS 宏与内置 Lorebook 世界书，默认开启严格记忆隔离
          </div>
        </div>
      )}

      {/* Open Double-Page Sunlit Parchment Book Spread */}
      <div className="theater-book-spread relative z-10 flex-1 min-h-0 overflow-hidden">
        {/* LEFT FOLIO PAGE: Slim Illustrated Frontispiece with Engraved Arch Crest, Portrait & Live Dossier */}
        <section className="theater-folio-left flex flex-col min-h-0 p-2.5 pb-2 gap-1.5 overflow-hidden">
          <div className="relative flex-1 min-h-0 flex flex-col rounded-t-[108px] rounded-b-[10px] border border-[#C5A265]/52 bg-[#F7F1E5] shadow-[inset_0_0_0_1px_rgba(255,253,246,0.72),0_4px_14px_rgba(72,54,34,0.06)] overflow-hidden">
            <div
              aria-hidden="true"
              className="pointer-events-none absolute inset-[5px] z-20 rounded-t-[102px] rounded-b-[7px] border border-[#C5A265]/34"
            />

            {/* Only animate weather canvas when scene actually specifies weather (zero idle canvas burn) */}
            <BackdropStage
              src={backgroundSrc}
              washGradient={washGradient}
              camera={currentBeat?.camera}
              weather={effectiveWeather}
              theme="parchment"
            />

            {/* Upper Arch Engraved Title Plate */}
            <div className="relative z-20 flex shrink-0 flex-col items-center px-4 pt-3.5 pb-0.5 text-center">
              <div className="flex items-center gap-1 text-[9.5px] tracking-[0.16em] text-[#8E6F42]">
                <span aria-hidden="true">✦</span>
                <span className="truncate max-w-[155px]">
                  {formatSceneLabel(activeSession?.currentSceneTag, activeCard?.name)}
                </span>
                <span aria-hidden="true">✦</span>
              </div>
              <div className="mt-0.5 flex max-w-full items-center justify-center gap-1">
                <span
                  style={{ fontFamily: "var(--font-display)" }}
                  title={currentBeat?.speakerId ?? activeCard?.name ?? "伊蕾娜"}
                  className="truncate max-w-[148px] text-[13.5px] font-semibold tracking-[0.05em] text-[#2B231E]"
                >
                  {currentBeat?.speakerId ?? activeCard?.name ?? "伊蕾娜"}
                </span>
                <span
                  className={`shrink-0 rounded-full border px-1.5 py-[0.5px] text-[9.5px] font-medium ${emotionMeta.className}`}
                >
                  {emotionMeta.label}
                </span>
              </div>
              <div
                aria-hidden="true"
                className="mt-1 h-px w-20 bg-gradient-to-r from-transparent via-[#C5A265]/55 to-transparent"
              />
            </div>

            <div className="relative z-10 flex-1 min-h-0 w-full flex items-center justify-center overflow-hidden px-2.5 py-1">
              <div
                aria-hidden="true"
                className="pointer-events-none absolute left-1/2 top-[45%] -translate-x-1/2 -translate-y-1/2 w-[220px] h-[220px] rounded-full"
                style={{
                  background:
                    "radial-gradient(circle, rgba(255,252,244,0.75) 0%, rgba(226,204,162,0.22) 52%, transparent 74%)",
                }}
              />
              <div
                className={`relative flex h-full w-full flex-col items-center justify-center transition-all duration-500 ease-out ${cameraTransformClass(
                  currentBeat?.camera,
                )} ${isNarrator ? "opacity-85" : "opacity-100"}`}
              >
                {activeCard?.visualKind === "layered_rig" ? (
                  <div className="w-[260px] h-full max-h-[500px] flex items-end justify-center pointer-events-none translate-y-2">
                    <MascotCanvas
                      mood={mapTheaterEmotionToMascotMood(currentBeat?.emotion)}
                      motionGroup={
                        currentBeat?.motion && currentBeat.motion !== "none"
                          ? currentBeat.motion
                          : "Idle"
                      }
                      cameraCue={mapTheaterCameraToStageCue(currentBeat?.camera)}
                      speechText={currentBeat?.speechText ?? ""}
                      mouthSignal={mouthSignalRef.current}
                      renderScale={1.5}
                      interactionEnabled={false}
                      syncRender={false}
                    />
                  </div>
                ) : activeCard?.visualKind === "portrait_sprites" && spriteSrc ? (
                  <img
                    src={spriteSrc}
                    alt={activeCard.name}
                    className={`max-h-full max-w-full object-contain transition-transform duration-500 ${
                      audioPlaying ? "scale-[1.015]" : "scale-100"
                    }`}
                  />
                ) : avatarSrc ? (
                  <div className="relative max-h-full max-w-full p-1 rounded-xl bg-[#FBF7EE] border border-[#C5A265]/65 shadow-[0_6px_18px_rgba(72,54,34,0.12)]">
                    <img
                      src={avatarSrc}
                      alt={activeCard?.name ?? "Character"}
                      className={`max-h-[42vh] max-w-full object-contain rounded-lg transition-transform duration-500 ${
                        audioPlaying ? "scale-[1.012]" : "scale-100"
                      }`}
                    />
                  </div>
                ) : (
                  <div className="w-full max-w-[200px] rounded-t-full rounded-b-xl bg-[#FBF7EE]/94 border border-[#C5A265]/60 shadow-[0_8px_20px_rgba(72,54,34,0.12)] flex flex-col items-center justify-center gap-1.5 p-4 text-center">
                    <div className="w-12 h-12 rounded-full bg-[#FBF7EE] border border-[#C5A265]/70 overflow-hidden flex items-center justify-center">
                      <img
                        src={elainaLineartFace}
                        alt=""
                        className="w-full h-full object-cover"
                        style={{ mixBlendMode: "multiply" }}
                      />
                    </div>
                    <div style={{ fontFamily: "var(--font-display)" }} className="text-sm font-semibold text-[#2F231D]">
                      {activeCard?.name ?? "伊蕾娜"}
                    </div>
                    <div className="font-serif text-[11px] text-[#6F6256] leading-relaxed line-clamp-3">
                      {activeCard?.description}
                    </div>
                  </div>
                )}
              </div>
            </div>

            {/* Lower Frontispiece Live Status / Character Dossier Plate */}
            {typography.showLeftStatusPanel && (
              <div className="relative z-20 shrink-0 mx-2 mb-2 rounded-[9px] border border-[#C5A265]/42 bg-[#FBF6EB]/92 px-2.5 py-1.5 shadow-[0_2px_8px_rgba(72,54,34,0.06)]">
                {frontispieceStatusBlocks.length > 0 ? (
                  <div className="max-h-[118px] space-y-1 overflow-y-auto pr-0.5">
                    {frontispieceStatusBlocks.map((block, bIdx) => (
                      <div key={`lf-st-${bIdx}`} className="space-y-1">
                        <div className="flex items-center justify-between text-[10px] font-medium text-[#8B6A3A]">
                          <span>✦ {block.title}</span>
                          <span className="opacity-75">{block.fields.length} 项</span>
                        </div>
                        <div className="grid grid-cols-2 gap-x-2 gap-y-0.5 text-[10.5px]">
                          {block.fields.map((field, fIdx) => (
                            <div key={fIdx} className="min-w-0">
                              <div className="flex items-center justify-between gap-1">
                                <span className="truncate text-[#6E5B48]">{field.key}</span>
                                <span
                                  className={`shrink-0 font-medium ${
                                    field.tone === "crimson"
                                      ? "text-[#8E313D]"
                                      : field.tone === "indigo"
                                        ? "text-[#31477A]"
                                        : field.tone === "muted"
                                          ? "text-[#8A7B6B]"
                                          : "text-[#7A5726]"
                                  }`}
                                >
                                  {field.value}
                                </span>
                              </div>
                              {field.kind === "meter" && typeof field.percent === "number" && (
                                <div className="mt-0.5 h-[3px] w-full overflow-hidden rounded-full bg-[#E6DAC4]">
                                  <div
                                    className="h-full rounded-full transition-all duration-300"
                                    style={{
                                      width: `${Math.max(0, Math.min(100, field.percent))}%`,
                                      backgroundColor:
                                        field.tone === "crimson"
                                          ? "#9E3B49"
                                          : field.tone === "indigo"
                                            ? "#3B5288"
                                            : "#B08A4E",
                                    }}
                                  />
                                </div>
                              )}
                            </div>
                          ))}
                        </div>
                      </div>
                    ))}
                  </div>
                ) : (
                  <div className="flex flex-col gap-0.5 text-[10.5px] text-[#6B5A48]">
                    <div className="flex items-center justify-between gap-1.5">
                      <span className="truncate font-medium text-[#463628]">
                        {theaterSnapshot?.presets?.find(
                          (p) => p.id === (activeSession?.presetId ?? theaterSnapshot?.activePresetId),
                        )?.name ?? "叙事卷轴"}
                      </span>
                      <button
                        type="button"
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          setCodexInitialSection("inspector");
                          setCodexOpen(true);
                        }}
                        className="shrink-0 text-[10px] text-[#38487E] hover:underline cursor-pointer"
                      >
                        世界书 {activeCard?.lorebook?.length ?? 0}
                        {(activeSession?.lastPromptTrace?.lorebookHits?.length ?? 0) > 0
                          ? ` · 命中 ${activeSession?.lastPromptTrace?.lorebookHits?.length}`
                          : ""}
                      </button>
                    </div>
                    {(activeCard?.personality || (activeCard?.tags?.length ?? 0) > 0) && (
                      <div className="line-clamp-2 text-[10px] leading-snug text-[#7E6B56]">
                        {activeCard?.personality || activeCard?.tags.join(" · ")}
                      </div>
                    )}
                  </div>
                )}
              </div>
            )}
          </div>

          {/* Left-Page Quiet Etched Marginalia Controls (uncluttered; metrics live in right composer bar) */}
          <div className="flex items-center justify-center gap-2.5 border-t border-[#C5A265]/28 pt-1.5 px-0.5 text-[11px] text-[#7D6D5E]">
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                setVoiceOn((v) => !v);
              }}
              className={`theater-marginalia-btn ${voiceOn ? "active" : ""}`}
              title={voiceOn ? "点击关闭角色语音" : "点击开启角色语音"}
            >
              <span
                aria-hidden="true"
                className={`h-1.5 w-1.5 rounded-full ${voiceOn ? "bg-[#9E3B49]" : "bg-[#B5A694]"}`}
              />
              <span>{voiceOn ? "闻声" : "静音"}</span>
            </button>
            <button
              type="button"
              onClick={() => {
                const next = !foleyOn;
                theaterFoley.setEnabled(next);
                setFoleyOn(next);
                if (next) theaterFoley.playClick("brass");
              }}
              className={`theater-marginalia-btn ${foleyOn ? "active" : ""}`}
              title={foleyOn ? "关闭落笔与翻页器物音效" : "开启落笔与翻页器物音效"}
            >
              <span>{foleyOn ? "器物音" : "无音效"}</span>
            </button>
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                setAutoPlay((v) => !v);
              }}
              className={`theater-marginalia-btn ${autoPlay ? "active" : ""}`}
              title="自动翻阅对话"
            >
              <span>{autoPlay ? "自动中" : "自动"}</span>
            </button>
            <button
              type="button"
              onClick={handleGenerateCg}
              disabled={cgGenerating || !latestStageTurn}
              className="theater-marginalia-btn"
            >
              <span>{cgGenerating ? "绘图中…" : "绘插画"}</span>
            </button>
            {latestStageTurn?.cgPath && (
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("brass");
                  setCgOverlayPath(latestStageTurn.cgPath ?? null);
                }}
                className="theater-marginalia-btn active"
              >
                <span>赏插画</span>
              </button>
            )}
          </div>
        </section>

        {/* RIGHT FOLIO PAGE: Expanded Reading Surface + Compact Single-Line Rubric + End-of-Page Choices */}
        <section className="group/page theater-folio-right flex flex-col min-h-0 pl-5 pr-4 pt-2 pb-2 gap-1.5">
          {/* Translucent Parchment Sheen Sweep During Page Turn (clipped strictly to right page) */}
          {pageFlipMode === "chapter" || pageFlipMode === "chapter-back" ? (
            <div aria-hidden="true" className="pointer-events-none absolute inset-0 overflow-hidden z-[18]">
              <div
                className={`theater-page-sheen ${
                  pageFlipMode === "chapter-back" ? "sweep-back" : "sweep-forward"
                }`}
              />
            </div>
          ) : null}

          {/* Center-Spine Linear Silk-Thread Bookmark Rail Scrubber (straddling left/right book seam) */}
          <TheaterBookmarkRail
            pages={stagePages}
            activeIndex={activePageIndex}
            onSelectPage={jumpToPage}
          />

          {/* Compact Single-Line Literary Rubric Header */}
          <div className="flex items-center justify-between gap-2 border-b border-[#C5A265]/42 pb-1.5">
            <div className="flex items-center gap-2 min-w-0 flex-1">
              <span
                style={{ fontFamily: "var(--font-grimoire)" }}
                className="shrink-0 text-[10px] tracking-[0.2em] text-[#8E6F42] uppercase"
              >
                CAPUT {toRomanNumeral(displayedPageNumber)}
                {totalPages > 1 ? ` · ${toRomanNumeral(totalPages)}` : ""}
              </span>
              <span className="h-3 w-px shrink-0 bg-[#C5A265]/40" aria-hidden="true" />
              <span
                style={{ fontFamily: "var(--font-display)" }}
                title={currentBeat?.speakerId ?? activeCard?.name ?? "旁白"}
                className="text-[14px] font-semibold tracking-[0.04em] text-[#2B231E] truncate"
              >
                {currentBeat?.speakerId ?? activeCard?.name ?? "旁白"}
              </span>
              <span
                className={`px-1.5 py-[0.5px] rounded-full text-[10px] font-medium border shrink-0 ${emotionMeta.className}`}
              >
                {emotionMeta.label}
              </span>
            </div>

            {/* Quiet Serif Marginalia Actions: Draft Switcher + 润色 · 重演 · 从此分岔 */}
            {currentStoryNode && !sending && (
              <div className="flex items-center gap-2 shrink-0 text-[11px]">
                {currentNodeSiblings.length > 1 && (
                  <div className="flex items-center gap-1 text-[#8E6F42] font-serif">
                    <button
                      type="button"
                      disabled={currentSiblingIdx <= 0}
                      onClick={() => {
                        const prevSib = currentNodeSiblings[currentSiblingIdx - 1];
                        if (prevSib) void handleSelectTreeNode(prevSib.id, true);
                      }}
                      className="theater-marginalia-btn px-1 text-[12px]"
                      title="切换上一版草稿"
                    >
                      ‹
                    </button>
                    <span className="text-[11px] text-[#7A5E38]">
                      稿 {currentSiblingIdx + 1}/{currentNodeSiblings.length}
                    </span>
                    <button
                      type="button"
                      disabled={currentSiblingIdx >= currentNodeSiblings.length - 1}
                      onClick={() => {
                        const nextSib = currentNodeSiblings[currentSiblingIdx + 1];
                        if (nextSib) void handleSelectTreeNode(nextSib.id, true);
                      }}
                      className="theater-marginalia-btn px-1 text-[12px]"
                      title="切换下一版草稿"
                    >
                      ›
                    </button>
                  </div>
                )}

                <div className="flex items-center gap-1.5 opacity-45 group-hover/page:opacity-100 focus-within:opacity-100 transition-opacity">
                  <button
                    type="button"
                    onClick={handleStartEditCurrentPage}
                    className={`theater-marginalia-btn text-[11px] ${editingNodeId ? "active" : ""}`}
                    title="原位修改本页正文与台词"
                  >
                    润色
                  </button>
                  <button
                    type="button"
                    onClick={() => void handleRegenerateCurrentPage()}
                    className="theater-marginalia-btn text-[11px]"
                    title="保留当前版本，重新生成一版新草稿"
                  >
                    重演
                  </button>
                  {isViewingHistory && (
                    <button
                      type="button"
                      onClick={() => void handleSelectTreeNode(currentStoryNode.id, false)}
                      className="theater-marginalia-btn active text-[11px]"
                      title="从此页分岔继续（原后续分支仍保留在分支树中）"
                    >
                      从此分岔
                    </button>
                  )}
                </div>
              </div>
            )}
          </div>

          {/* Manuscript Reading Surface: Expanded Scroll Area with End-of-Page Choices */}
          <div
            ref={manuscriptScrollRef}
            onClick={advanceBeat}
            onWheel={handleManuscriptWheel}
            onScroll={(e) => {
              const el = e.currentTarget;
              isUserNearBottomRef.current =
                el.scrollHeight - el.scrollTop - el.clientHeight < 96;
            }}
            className={`theater-manuscript-leaf flex-1 min-h-0 overflow-y-auto pr-1.5 cursor-pointer flex flex-col justify-between ${
              pageFlipMode === "chapter"
                ? "turn-forward"
                : pageFlipMode === "chapter-back"
                  ? "turn-back"
                  : pageFlipMode === "leaf"
                    ? "turn-soft"
                    : ""
            }`}
          >
            <div
              className="font-serif tracking-[0.02em]"
              style={{
                fontSize: `${typography.baseFontSize}px`,
                lineHeight: typography.lineHeight,
                color: typography.roles.narration.color,
              }}
            >
              {editingNodeId && currentStoryNode?.id === editingNodeId ? (
                <div
                  onClick={(e) => e.stopPropagation()}
                  className="flex flex-col gap-2.5 select-text"
                >
                  {currentStoryNode.userInput !== undefined && (
                    <input
                      type="text"
                      value={editUserDraft}
                      onChange={(e) => setEditUserDraft(e.target.value)}
                      placeholder="本页触发台词（可留空）"
                      className="w-full bg-[#FBF7EE] border-b border-[#C5A265]/65 px-2.5 py-1.5 font-serif text-[13.5px] text-[#5C4B3E] focus:outline-none focus:border-[#9E3B49]"
                    />
                  )}
                  <textarea
                    rows={8}
                    value={editProseDraft}
                    onChange={(e) => setEditProseDraft(e.target.value)}
                    className="w-full min-h-[180px] rounded-lg bg-[#FBF7EE]/90 border border-[#C5A265]/55 p-3 font-serif text-[15px] leading-[1.85] text-[#2F231D] focus:outline-none focus:border-[#9E3B49]/70 resize-y"
                  />
                  <div className="flex items-center justify-end gap-3 text-[12px]">
                    <button
                      type="button"
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        setEditingNodeId(null);
                      }}
                      className="theater-marginalia-btn"
                    >
                      放弃
                    </button>
                    <button
                      type="button"
                      disabled={savingEdit}
                      onClick={() => void handleSaveEditCurrentPage()}
                      className="theater-marginalia-btn active font-semibold"
                    >
                      {savingEdit ? "落笔中…" : "落笔保存"}
                    </button>
                  </div>
                </div>
              ) : (
                <>
                  {displayedUserPrompt && !isWaitingFirstStreamBeat && (
                    <div className="mb-3 pl-3 border-l-2 border-[#C5A265]/65 text-[13px] text-[#6E5B4C] leading-relaxed">
                      「{displayedUserPrompt}」
                    </div>
                  )}

                  {isWaitingFirstStreamBeat ? (
                    <p className="theater-manuscript-para newly-arrived text-[#7B6452]">
                      正在翻开这一页旅途……
                    </p>
                  ) : parsedRevealedBeats.length > 0 ? (
                    <>
                      {parsedRevealedBeats.map(({ beat, extracted }, idx) => {
                        const isActive = !isViewingHistory && idx === clampedBeatIndex;
                        const proseText = extracted.prose;
                        if (!proseText && extracted.statusBlocks.length > 0) {
                          return null;
                        }
                        const plainLead = proseText.replace(/^(?:\*\*|__|\*|~~|<[^>]+>)+/, "");
                        const useDropCap = idx === 0 && canUseDropCap(plainLead);
                        const beatSpeakerDiffers =
                          idx > 0 && beat.speakerId && beat.speakerId !== parsedRevealedBeats[idx - 1]?.beat.speakerId;
                        return (
                          <p
                            key={`${displayedStageTurn?.id ?? "none"}:${beat.sequence}`}
                            onDoubleClick={(e) => {
                              e.stopPropagation();
                              handleStartEditCurrentPage();
                            }}
                            className={`theater-manuscript-para whitespace-pre-wrap ${
                              useDropCap ? "drop-cap" : ""
                            } ${isActive ? "newly-arrived text-[#2A1F19]" : "text-[#46382E]"}`}
                          >
                            {beatSpeakerDiffers ? (
                              <span
                                style={{ fontFamily: "var(--font-display)" }}
                                className="mr-1.5 text-[13.5px] font-semibold text-[#7C2432]"
                              >
                                {beat.speakerId}：
                              </span>
                            ) : null}
                            {isActive ? (
                              <TheaterInkBleedText
                                text={proseText}
                                beatKey={`${displayedStageTurn?.id ?? "none"}:${beat.sequence}`}
                                isStreaming={isLiveStreamingTurn}
                                revealNonce={revealNonce}
                                onDoneChange={setBeatRevealDone}
                                typography={typography}
                                worldbookTerms={activeWorldbookGlossTerms}
                              />
                            ) : (
                              <TheaterStaticRichText
                                text={proseText}
                                typography={typography}
                                worldbookTerms={activeWorldbookGlossTerms}
                              />
                            )}
                          </p>
                        );
                      })}

                      {!typography.showLeftStatusPanel &&
                        extractedStatusBlocks.map((block, bIdx) => (
                          <TheaterStatusCard
                            key={`status-${displayedStageTurn?.id ?? "none"}-${bIdx}`}
                            block={block}
                          />
                        ))}

                      {/* End-of-Page Suggested Choices inside manuscript flow (Plan A) */}
                      {!isViewingHistory &&
                        !sending &&
                        latestStageTurn &&
                        latestStageTurn.suggestedActions.length > 0 && (
                          <div
                            onClick={(e) => e.stopPropagation()}
                            className="mt-4 border-t border-[#C5A265]/34 pt-2.5 pb-1 flex flex-col gap-0.5"
                          >
                            <div className="mb-1 flex items-center gap-1.5 text-[10.5px] tracking-[0.14em] text-[#8E6F42]">
                              <span aria-hidden="true">✦</span>
                              <span>续写灵感</span>
                            </div>
                            {latestStageTurn.suggestedActions.map((spark, idx) => (
                              <button
                                type="button"
                                key={`end-spark-${idx}-${spark}`}
                                onClick={() => {
                                  theaterFoley.playClick("brass");
                                  setSparksPopoverOpen(false);
                                  void handleSend(spark);
                                }}
                                className="theater-ink-choice"
                              >
                                <svg
                                  viewBox="0 0 12 12"
                                  className="theater-ink-choice-ornament h-2.5 w-2.5"
                                  fill="currentColor"
                                  aria-hidden="true"
                                >
                                  <path d="M6 0.8 L11.2 6 L6 11.2 L0.8 6 Z" />
                                </svg>
                                <span className="leading-snug">{spark}</span>
                              </button>
                            ))}
                          </div>
                        )}
                    </>
                  ) : (
                    <p className="theater-manuscript-para drop-cap text-[#4A3B31]">
                      写下一句话或一个举动，翻开《妮可冒险谭》的新一页。
                    </p>
                  )}
                </>
              )}
            </div>

            {!isViewingHistory && currentBeat && clampedBeatIndex < currentBeats.length - 1 && (
              <div className="pt-2 text-right text-[11.5px] font-medium text-[#8B6A3A]">
                点击书页继续 ▾
              </div>
            )}
          </div>

          {/* Isolated Tilted Straightening Quill Composer + Quick Sparks Popover & Metrics Ledger */}
          <TheaterQuillComposer
            disabled={!activeSession}
            sending={sending}
            placeholder={
              isViewingHistory
                ? `从第 ${displayedPageNumber} 页分岔续写新的走向……`
                : "蘸墨写下你的话语或行动……"
            }
            footerLeft={composerFooterLeft}
            onSubmitText={handleComposerSubmit}
          />
        </section>
      </div>

      {/* Characters & Chapters Drawer (Sunlit Parchment Grimoire) */}
      {drawerOpen && (
        <aside className="parchment-page absolute inset-y-0 left-0 z-40 w-[372px] border-r border-[#C5A265]/65 p-5 flex flex-col gap-4 shadow-[14px_0_40px_rgba(68,50,30,0.22)] text-[#2F231D]">
          <div className="flex items-center justify-between border-b border-[#C5A265]/35 pb-3">
            <h2 style={{ fontFamily: "var(--font-display)" }} className="text-base font-semibold text-[#2F231D]">
              冒险谭 · 人物与篇章
            </h2>
            <button
              type="button"
              onClick={() => {
                theaterFoley.playDrawerRustle();
                setDrawerOpen(false);
              }}
              className="text-[#6F6256] hover:text-[#2F231D] text-xs font-medium cursor-pointer"
            >
              收起 ✕
            </button>
          </div>

          {activeSession && (
            <div className="parchment-card rounded-xl px-3 py-2.5 flex items-center justify-between gap-2 text-[11px]">
              <span className="text-[#7A6A5B]">当前篇章记忆</span>
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  onClick={handleToggleMemoryScope}
                  className={`px-2 py-0.5 rounded-md border transition-colors cursor-pointer ${
                    activeSession.memoryScope === "companion_shared"
                      ? "bg-[#F8EAEB] border-[#9E3B49]/40 text-[#8C2F3E]"
                      : "bg-[#EEF3FA] border-[#38487E]/34 text-[#38487E]"
                  }`}
                  title="点击切换记忆防火墙策略（外部角色卡强制隔离）"
                >
                  {activeSession.memoryScope === "companion_shared" ? "共享记忆" : "记忆隔离"}
                </button>
                {activeSession.memoryScope === "companion_shared" && (
                  <button
                    type="button"
                    onClick={handleToggleFlowback}
                    className={`px-2 py-0.5 rounded-md border transition-colors cursor-pointer ${
                      activeSession.flowbackOptIn
                        ? "bg-[#F3E8EE] border-[#8E526B]/45 text-[#6F3853]"
                        : "bg-[#EFE7D6] border-[#C5A265]/40 text-[#6F6256]"
                    }`}
                    title="是否允许本篇章剧情回流到主伴侣长期记忆"
                  >
                    {activeSession.flowbackOptIn ? "回流已开" : "回流关闭"}
                  </button>
                )}
              </div>
            </div>
          )}

          <div>
            <input
              ref={fileInputRef}
              type="file"
              accept=".png,.jpg,.jpeg,.webp,.json,.charx"
              className="hidden"
              onChange={(e) => void handleImportFiles(e.target.files)}
            />
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                fileInputRef.current?.click();
              }}
              className="w-full py-2.5 px-3 rounded-xl border border-dashed border-[#B08A4E]/75 bg-[#F3EAD8] hover:bg-[#EAE0CA] text-xs font-semibold text-[#5C4426] transition-colors cursor-pointer"
            >
              + 导入酒馆角色卡 (PNG / CHARX / JSON)
            </button>
          </div>

          <div className="flex flex-col gap-1.5 border-b border-[#C5A265]/30 pb-2.5">
            <div className="flex items-center justify-between text-[11px] font-semibold tracking-wider text-[#8E6F42]">
              <span>本场卷轴与典籍</span>
              <div className="flex items-center gap-2 font-normal">
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    setDrawerOpen(false);
                    setCodexInitialSection("typography");
                    setCodexOpen(true);
                  }}
                  className="text-[#6E5231] hover:underline cursor-pointer"
                >
                  墨韵排版
                </button>
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    setDrawerOpen(false);
                    setCodexInitialSection("inspector");
                    setCodexOpen(true);
                  }}
                  className="text-[#38487E] hover:underline cursor-pointer"
                >
                  命中透视
                </button>
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    setDrawerOpen(false);
                    setCodexInitialSection("presets");
                    setCodexOpen(true);
                  }}
                  className="text-[#9E3B49] hover:underline cursor-pointer"
                >
                  打开藏书阁
                </button>
              </div>
            </div>
            {activeSession && (theaterSnapshot?.presets?.length ?? 0) > 0 && (
              <select
                value={activeSession.presetId ?? theaterSnapshot?.activePresetId ?? ""}
                onChange={async (e) => {
                  const pid = e.target.value;
                  try {
                    const updated = await theaterApi.updateSettings(activeSession.id, {
                      presetId: pid,
                    });
                    setActiveSession(updated);
                    await refreshTheaterCatalog();
                    showNotice("已切换本场叙事预设");
                  } catch (err) {
                    showNotice(`切换预设失败：${String(err)}`);
                  }
                }}
                className="w-full rounded-lg border border-[#C5A265]/50 bg-[#FAF5E9] px-2.5 py-1.5 text-[11.5px] text-[#2F231D]"
              >
                {(theaterSnapshot?.presets ?? []).map((p) => (
                  <option key={p.id} value={p.id}>
                    预设：{p.name}
                  </option>
                ))}
              </select>
            )}
            {activeSession && (theaterSnapshot?.worldbooks?.length ?? 0) > 0 && (
              <div className="flex flex-wrap gap-1.5 pt-0.5">
                {(theaterSnapshot?.worldbooks ?? []).map((wb) => {
                  const mounted =
                    wb.enabledGlobally || (activeSession.worldbookIds ?? []).includes(wb.id);
                  return (
                    <button
                      key={wb.id}
                      type="button"
                      disabled={wb.enabledGlobally}
                      onClick={async () => {
                        const set = new Set(activeSession.worldbookIds ?? []);
                        if (set.has(wb.id)) set.delete(wb.id);
                        else set.add(wb.id);
                        try {
                          const updated = await theaterApi.updateSettings(activeSession.id, {
                            worldbookIds: Array.from(set),
                          });
                          setActiveSession(updated);
                          await refreshTheaterCatalog();
                        } catch (err) {
                          showNotice(`挂载世界书失败：${String(err)}`);
                        }
                      }}
                      className={`rounded-md border px-2 py-0.5 text-[10.5px] transition-colors cursor-pointer ${
                        mounted
                          ? "border-[#9E3B49]/60 bg-[#F6E2DD] text-[#7D2B37]"
                          : "border-[#C5A265]/40 bg-[#FAF5E9] text-[#6A5A4B]"
                      }`}
                    >
                      {wb.enabledGlobally ? "★ " : mounted ? "✓ " : "+ "}
                      {wb.name}
                    </button>
                  );
                })}
              </div>
            )}
          </div>

          <div className="flex flex-col gap-2 overflow-y-auto max-h-[38%] pr-1">
            <div className="text-[11px] text-[#8E6F42] font-semibold tracking-wider">同行人物</div>
            {cards.map((card) => {
              const greetingCount = 1 + (card.alternateGreetings?.length ?? 0);
              const selectedGreetingIdx = greetingSelections[card.id] ?? 0;
              const isEditingVoice = editingVoiceCardId === card.id;
              return (
                <div
                  key={card.id}
                  className="parchment-card flex flex-col gap-2 px-3 py-2.5 rounded-xl"
                >
                  <div className="flex items-center justify-between gap-2">
                    <div className="min-w-0 pr-1">
                      <div style={{ fontFamily: "var(--font-display)" }} className="text-xs font-semibold text-[#2F231D] truncate">
                        {card.name}
                      </div>
                      <div className="text-[10.5px] text-[#38487E] mt-0.5">
                        {card.memoryScope === "companion_shared" ? "主伴侣" : "隔离卡"} ·{" "}
                        {card.visualKind === "layered_rig"
                          ? "2.5D立绘"
                          : card.visualKind === "portrait_sprites"
                            ? `差分×${Object.keys(card.expressionSprites ?? {}).length}`
                            : "单图卡"}{" "}
                        · 世界书 {card.lorebook.length}
                      </div>
                    </div>
                    <div className="flex items-center gap-1 shrink-0">
                      <button
                        type="button"
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          if (isEditingVoice) {
                            setEditingVoiceCardId(null);
                          } else {
                            setEditingVoiceCardId(card.id);
                            setVoiceDraftMode(
                              card.voiceBinding?.provider === "gpt-sovits-v5turbo"
                                ? "gpt-sovits-v5turbo"
                                : "default",
                            );
                            setVoiceDraftModel(card.voiceBinding?.model ?? "");
                            setVoiceDraftLang(card.voiceBinding?.language ?? "ja");
                            setVoiceDraftRefAudio(card.voiceBinding?.refAudioPath ?? "");
                          }
                        }}
                        className="px-2 py-1 rounded-lg bg-[#EFE7D6] hover:bg-[#E5D9C2] border border-[#C5A265]/45 text-[10.5px] font-medium text-[#4F4035] cursor-pointer"
                      >
                        声线
                      </button>
                      <button
                        type="button"
                        onClick={async () => {
                          const created = await theaterApi.createSession(
                            card.id,
                            undefined,
                            selectedGreetingIdx > 0 ? selectedGreetingIdx : undefined,
                          );
                          setStreamingTurn(null);
                          setLiveAtmosphere(null);
                          setActiveSession(created);
                          setViewingPageIndex(null);
                          setBeatIndex(0);
                          const state = await theaterApi.getState();
                          setSessions(state.sessions);
                          setDrawerOpen(false);
                          triggerPageFlip("chapter", true);
                        }}
                        className="px-2.5 py-1 rounded-lg bg-[#9E3B49] hover:bg-[#862E3B] text-[11px] font-medium text-[#FAF7F2] cursor-pointer"
                      >
                        新开一篇
                      </button>
                    </div>
                  </div>

                  {greetingCount > 1 && (
                    <div className="flex items-center justify-between text-[10.5px] text-[#6F6256] pt-1 border-t border-[#C5A265]/28">
                      <span>开场白版本：{selectedGreetingIdx + 1} / {greetingCount}</span>
                      <button
                        type="button"
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          setGreetingSelections((prev) => ({
                            ...prev,
                            [card.id]: (selectedGreetingIdx + 1) % greetingCount,
                          }));
                        }}
                        className="text-[#38487E] hover:underline font-medium cursor-pointer"
                      >
                        切换开场白
                      </button>
                    </div>
                  )}

                  {isEditingVoice && (
                    <div className="flex flex-col gap-1.5 pt-2 border-t border-[#C5A265]/30 text-[11px]">
                      <div className="flex items-center gap-1.5">
                        <select
                          value={voiceDraftMode}
                          onChange={(e) =>
                            setVoiceDraftMode(e.target.value as "default" | "gpt-sovits-v5turbo")
                          }
                          className="flex-1 px-2 py-1 rounded-lg bg-[#FAF5E9] border border-[#C5A265]/50 text-[#2F231D]"
                        >
                          <option value="default">跟随当前伴侣主声擎</option>
                          <option value="gpt-sovits-v5turbo">GPT-SoVITS V5Turbo 专属音色</option>
                        </select>
                        <select
                          value={voiceDraftLang}
                          onChange={(e) => setVoiceDraftLang(e.target.value)}
                          className="px-2 py-1 rounded-lg bg-[#FAF5E9] border border-[#C5A265]/50 text-[#2F231D]"
                        >
                          <option value="ja">日语</option>
                          <option value="zh">中文</option>
                          <option value="en">英文</option>
                        </select>
                      </div>
                      {voiceDraftMode === "gpt-sovits-v5turbo" && (
                        <input
                          type="text"
                          value={voiceDraftModel}
                          onChange={(e) => setVoiceDraftModel(e.target.value)}
                          placeholder="模型权重名（如 Fran / Saya）"
                          className="px-2.5 py-1 rounded-lg bg-[#FAF5E9] border border-[#C5A265]/50 text-[#2F231D] placeholder:text-[#8E7D6E]"
                        />
                      )}
                      <input
                        type="text"
                        value={voiceDraftRefAudio}
                        onChange={(e) => setVoiceDraftRefAudio(e.target.value)}
                        placeholder="参考音频路径（Data/Theater/Voices/xxx.wav）"
                        className="px-2.5 py-1 rounded-lg bg-[#FAF5E9] border border-[#C5A265]/50 text-[#2F231D] placeholder:text-[#8E7D6E]"
                      />
                      <div className="flex justify-end gap-1.5 mt-0.5">
                        <button
                          type="button"
                          onClick={() => {
                            theaterFoley.playClick("soft");
                            setEditingVoiceCardId(null);
                          }}
                          className="px-2.5 py-1 rounded-lg bg-[#EFE7D6] text-[#5D4F44] cursor-pointer"
                        >
                          取消
                        </button>
                        <button
                          type="button"
                          onClick={() => void handleSaveCardVoice(card.id)}
                          className="px-2.5 py-1 rounded-lg bg-[#38487E] text-[#FBF7EE] font-medium cursor-pointer"
                        >
                          保存声线
                        </button>
                      </div>
                    </div>
                  )}
                </div>
              );
            })}
          </div>

          <div className="flex flex-col gap-1.5 flex-1 overflow-y-auto pr-1">
            <div className="text-[11px] text-[#8E6F42] font-semibold tracking-wider">篇章存档</div>
            {sessions.map((s) => (
              <button
                type="button"
                key={s.id}
                onClick={() => void handleSelectSession(s.id)}
                className={`text-left px-3 py-2.5 rounded-xl border transition-colors cursor-pointer ${
                  activeSession?.id === s.id
                    ? "bg-[#FBF7EE] border-[#38487E]/60 shadow-[inset_3px_0_0_#38487E]"
                    : "bg-[#F4ECDC]/80 border-[#C5A265]/32 hover:bg-[#FBF7EE]"
                }`}
              >
                <div style={{ fontFamily: "var(--font-display)" }} className="text-xs font-semibold text-[#2F231D] truncate">
                  {s.title}
                </div>
                <div className="text-[10.5px] text-[#7A6A5B] mt-0.5">
                  共 {s.turnCount} 幕 · {s.memoryScope === "companion_shared" ? "共享记忆" : "记忆隔离"}
                </div>
              </button>
            ))}
          </div>
        </aside>
      )}

      {/* Visual Story Branch Tree Drawer (Sunlit Parchment Grimoire) */}
      {backlogOpen && activeSession && (
        <aside className="parchment-page absolute inset-y-0 right-0 z-40 w-[430px] border-l border-[#C5A265]/65 p-5 flex flex-col gap-3 shadow-[-14px_0_40px_rgba(68,50,30,0.22)] text-[#2F231D]">
          <div className="flex items-center justify-between border-b border-[#C5A265]/35 pb-3">
            <div className="flex items-baseline gap-2">
              <h2 style={{ fontFamily: "var(--font-display)" }} className="text-base font-semibold text-[#2F231D]">
                篇章分支树
              </h2>
              <span className="text-[11px] text-[#8E6F42]">
                共 {storyNodes.length} 个节点
              </span>
            </div>
            <button
              type="button"
              onClick={() => {
                theaterFoley.playDrawerRustle();
                setBacklogOpen(false);
              }}
              className="text-[#6F6256] hover:text-[#2F231D] text-xs font-medium cursor-pointer"
            >
              关闭 ✕
            </button>
          </div>

          <TheaterBranchTree
            nodes={storyNodes}
            activeLeafId={activeSession.activeLeafId}
            currentPageNodeId={currentStoryNode?.id}
            busy={sending}
            onSelectNode={(nodeId, followLatest) => {
              void handleSelectTreeNode(nodeId, followLatest);
              if (!followLatest) setBacklogOpen(false);
            }}
            onDeleteNode={(nodeId) => void handleDeleteTreeNode(nodeId)}
          />
        </aside>
      )}

      {/* Sunlit Parchment Codex Overlay (`藏书阁`: Presets / Worldbooks / Regex / Prompt Inspector) */}
      {codexOpen && (
        <div className="absolute inset-x-3 bottom-3 top-[52px] z-40 shadow-[0_14px_40px_rgba(68,50,30,0.24)]">
          <TheaterCodexView
            snapshot={theaterSnapshot}
            activeSession={activeSession}
            activeCard={activeCard}
            initialSection={codexInitialSection}
            onRefreshState={refreshTheaterCatalog}
            onSessionUpdated={(updated) => setActiveSession(updated)}
            onClose={() => {
              theaterFoley.playDrawerRustle();
              setCodexOpen(false);
            }}
          />
        </div>
      )}

      {/* Full Event CG Overlay */}
      {cgOverlayPath && (
        <div
          onClick={() => {
            theaterFoley.playClick("soft");
            setCgOverlayPath(null);
          }}
          className="absolute inset-0 z-50 bg-[#17131C]/92 flex flex-col items-center justify-center p-8 cursor-pointer"
        >
          <img
            src={convertFileSrc(cgOverlayPath)}
            alt="Event CG"
            className="max-w-full max-h-[82vh] rounded-2xl shadow-2xl border-2 border-[#C5A265]/65"
          />
          <span className="mt-3 text-xs text-[#E6CA8E]">点击任意处返回《妮可冒险谭》</span>
        </div>
      )}
    </div>
  );
}
