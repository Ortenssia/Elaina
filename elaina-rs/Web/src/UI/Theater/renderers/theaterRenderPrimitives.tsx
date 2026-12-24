import React, { useEffect, useMemo, useRef, useState } from "react";
import { theaterFoley } from "../theaterFoley";
import {
  parseTheaterInlineRuns,
  type TheaterStatusBlock,
  type TheaterStatusField,
  type TheaterWorldbookGlossTerm,
} from "../theaterRichText";
import { renderTheaterStyledRun } from "../TheaterStyledRun";
import type { TheaterTypographyConfig } from "../theaterTypography";

export function canUseDropCap(text: string): boolean {
  const first = text.trimStart().charAt(0);
  if (!first) return false;
  return /[\p{L}\p{Script=Han}]/u.test(first);
}

export const TheaterStaticRichText = React.memo(function TheaterStaticRichText({
  text,
  typography,
  worldbookTerms,
  calmGlossMode = false,
}: {
  text: string;
  typography: TheaterTypographyConfig;
  worldbookTerms?: TheaterWorldbookGlossTerm[];
  calmGlossMode?: boolean;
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
      {runs.map((run, idx) =>
        renderTheaterStyledRun(run, run.text, `sr-${idx}`, typography, undefined, calmGlossMode),
      )}
    </>
  );
});

export const TheaterInkBleedText = React.memo(function TheaterInkBleedText({
  text,
  beatKey,
  isStreaming,
  revealNonce,
  onDoneChange,
  typography,
  worldbookTerms,
  calmGlossMode = false,
}: {
  text: string;
  beatKey: string;
  isStreaming?: boolean;
  revealNonce: number;
  onDoneChange: (done: boolean) => void;
  typography: TheaterTypographyConfig;
  worldbookTerms?: TheaterWorldbookGlossTerm[];
  calmGlossMode?: boolean;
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
  // Remember live-streamed text so finalizing a turn (even if beatKey shifts from
  // streaming ID to persisted turn ID or segment count changes) never replays from 0.
  const streamedBeatKeyRef = useRef<string | null>(null);
  const wasStreamingRef = useRef<boolean>(false);
  const lastStreamedLeadRef = useRef<string>("");
  const prevBeatKeyRef = useRef<string>(beatKey);
  if (isStreaming) {
    streamedBeatKeyRef.current = beatKey;
    wasStreamingRef.current = true;
    const lead = text.trimStart().slice(0, 48);
    if (lead) lastStreamedLeadRef.current = lead;
  }

  // Reset reveal progress ONLY when switching to genuinely new unstreamed content
  useEffect(() => {
    if (prevBeatKeyRef.current !== beatKey) {
      prevBeatKeyRef.current = beatKey;
      const curLead = text.trimStart().slice(0, 48);
      const sameStreamedProse =
        !isStreaming &&
        wasStreamingRef.current &&
        lastStreamedLeadRef.current.length >= 4 &&
        (curLead.startsWith(lastStreamedLeadRef.current.slice(0, 16)) ||
          lastStreamedLeadRef.current.startsWith(curLead.slice(0, 16)));
      if (sameStreamedProse) {
        streamedBeatKeyRef.current = beatKey;
        wasStreamingRef.current = false;
        typedLenRef.current = totalCharsRef.current;
        setInstantReveal(true);
        setTypedLen(totalCharsRef.current);
        onDoneRef.current(true);
      } else if (!isStreaming) {
        wasStreamingRef.current = false;
        typedLenRef.current = 0;
        setInstantReveal(false);
        setTypedLen(0);
      }
    }
  }, [beatKey, isStreaming, text]);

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

  // Synchronous completion check avoids a 1-frame DOM teardown/re-render flash when streaming ends.
  const isCompletedStream = !isStreaming && streamedBeatKeyRef.current === beatKey;

  // Keep identical run keys (`${beatKey}-r-${idx}`) across streaming & finalized branches so
  // React updates text in place without destroying DOM nodes or resetting Chromium's scroll anchor.
  if (
    isCompletedStream ||
    (!isStreaming && instantReveal) ||
    (typedLen >= totalChars && totalChars > 0)
  ) {
    return (
      <>
        {runs.map((run, idx) =>
          run.isLineBreak ? (
            <br key={`${beatKey}-r-${idx}`} />
          ) : (
            renderTheaterStyledRun(
              run,
              run.text,
              `${beatKey}-r-${idx}`,
              typography,
              undefined,
              calmGlossMode,
            )
          ),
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
          calmGlossMode,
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

export const TheaterStatusCard = React.memo(function TheaterStatusCard({
  block,
  onOpenDrawer,
}: {
  block: TheaterStatusBlock;
  onOpenDrawer?: () => void;
}) {
  const [expanded, setExpanded] = useState(true);
  const preview = block.fields.slice(0, 3);
  const compactFields = block.fields.filter((f) => f.kind !== "text");
  const textFields = block.fields.filter((f) => f.kind === "text");

  return (
    <div
      onClick={(e) => e.stopPropagation()}
      className="theater-status-card mt-3 rounded-xl px-3.5 py-2.5 text-[#2F231D] select-text"
    >
      <div className="flex items-center justify-between gap-2">
        <button
          type="button"
          onClick={() => {
            theaterFoley.playClick("soft");
            setExpanded((v) => !v);
          }}
          className="flex flex-1 min-w-0 items-center gap-2 text-left cursor-pointer"
        >
          <svg
            viewBox="0 0 12 12"
            className="theater-status-card-icon h-2.5 w-2.5 text-[#B08A4E] shrink-0"
            fill="currentColor"
            aria-hidden="true"
          >
            <path d="M6 0.6 L11.4 6 L6 11.4 L0.6 6 Z" />
          </svg>
          <span
            style={{ fontFamily: "var(--font-display)" }}
            className="theater-status-card-title text-[12.5px] font-semibold tracking-[0.06em] text-[#5C4426] shrink-0"
          >
            {block.title}
          </span>
          <span className="theater-status-card-count text-[10.5px] text-[#9A8362] shrink-0">
            {block.fields.length} 项
          </span>
          {!expanded && preview.length > 0 && (
            <span className="theater-status-card-preview text-[11px] text-[#7D6D5E] truncate">
              {preview.map((f) => `${f.key} ${f.value}`).join(" · ")}
            </span>
          )}
        </button>
        <div className="flex shrink-0 items-center gap-2 text-[11px]">
          {onOpenDrawer && (
            <button
              type="button"
              onClick={onOpenDrawer}
              className="theater-status-card-action text-[#38487E] hover:underline cursor-pointer"
              title="在左侧书页内全高展开状态档案"
            >
              左侧展开 ↙
            </button>
          )}
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
              setExpanded((v) => !v);
            }}
            className="theater-status-card-action text-[#8E6F42] hover:text-[#5C4426] cursor-pointer"
          >
            {expanded ? "收起 ▴" : "展开 ▾"}
          </button>
        </div>
      </div>

      {expanded && (
        <div className="theater-status-card-body mt-2.5 pt-2.5 border-t border-[#C5A265]/28 space-y-2.5">
          {compactFields.length > 0 && (
            <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-x-4 gap-y-2">
              {compactFields.map((field, idx) => {
                const tone = field.tone ?? "gold";
                if (field.kind === "meter") {
                  return (
                    <div key={`${field.key}-${idx}`} className="flex flex-col gap-1 min-w-0 overflow-hidden">
                      <div className="flex items-baseline justify-between gap-1.5 min-w-0">
                        <span className="theater-status-field-key text-[11px] text-[#7A6857] truncate" title={field.key}>
                          {field.key}
                        </span>
                        <span className="theater-status-field-value font-mono text-[11px] font-semibold text-[#3A2B22] shrink-0">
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
                return (
                  <div
                    key={`${field.key}-${idx}`}
                    className="flex items-center justify-between gap-2 min-w-0 overflow-hidden"
                  >
                    <span className="theater-status-field-key text-[11px] text-[#7A6857] min-w-0 flex-1 truncate" title={field.key}>
                      {field.key}
                    </span>
                    <span
                      title={field.value}
                      data-tone={tone}
                      className={`theater-status-pill max-w-[62%] truncate px-2 py-0.5 rounded-full text-[10.5px] font-medium border shrink-0 ${STATUS_BADGE_TONE[tone]}`}
                    >
                      {field.value}
                    </span>
                  </div>
                );
              })}
            </div>
          )}

          {textFields.length > 0 && (
            <div className="space-y-1.5">
              {textFields.map((field, idx) => (
                <div
                  key={`txt-${field.key}-${idx}`}
                  className={`theater-status-text-row text-[12px] leading-[1.68] ${
                    idx > 0 || compactFields.length > 0
                      ? "border-t border-[#E6D7BA]/70 pt-1.5"
                      : ""
                  }`}
                >
                  <span className="theater-status-field-key font-medium text-[#6B4E2D] mr-1.5">
                    {field.key}：
                  </span>
                  <span className="theater-status-field-value text-[#352820] whitespace-pre-wrap">
                    {field.value}
                  </span>
                </div>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  );
});
