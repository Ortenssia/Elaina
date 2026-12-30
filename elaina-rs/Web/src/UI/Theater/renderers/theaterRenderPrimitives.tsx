import React, { useEffect, useMemo, useRef, useState } from "react";
import { theaterFoley } from "../theaterFoley";
import {
  parseLedgerFieldDisplayItems,
  type LedgerFieldPillTone,
} from "../TheaterLedgerFieldParser";
import {
  parseTheaterInlineRuns,
  type TheaterStatusBlock,
  type TheaterStatusField,
  type TheaterWorldbookGlossTerm,
} from "../theaterRichText";
import {
  groupTheaterStyledRunNodes,
  renderTheaterStyledRun,
  type RenderedTheaterRunEntry,
} from "../TheaterStyledRun";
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
  isDarkSurface = false,
}: {
  text: string;
  typography: TheaterTypographyConfig;
  worldbookTerms?: TheaterWorldbookGlossTerm[];
  calmGlossMode?: boolean;
  isDarkSurface?: boolean;
}) {
  const runs = useMemo(
    () =>
      parseTheaterInlineRuns(text, {
        worldbookTerms,
        inferActionDialogue: typography.inferActionDialogue,
      }),
    [text, worldbookTerms, typography.inferActionDialogue],
  );
  const entries: RenderedTheaterRunEntry[] = runs.map((run, idx) => ({
    run,
    index: idx,
    node: renderTheaterStyledRun(
      run,
      run.text,
      `sr-${idx}`,
      typography,
      undefined,
      calmGlossMode,
      isDarkSurface,
    ),
  }));
  return <>{groupTheaterStyledRunNodes(entries, "sr", isDarkSurface)}</>;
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
  isDarkSurface = false,
}: {
  text: string;
  beatKey: string;
  isStreaming?: boolean;
  revealNonce: number;
  onDoneChange: (done: boolean) => void;
  typography: TheaterTypographyConfig;
  worldbookTerms?: TheaterWorldbookGlossTerm[];
  calmGlossMode?: boolean;
  isDarkSurface?: boolean;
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
    () =>
      runs.reduce(
        (acc, r) =>
          acc + (r.isHorizontalRule || r.isLineBreak || r.inlineImage || r.scriptCgTag ? 1 : r.text.length),
        0,
      ),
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

  // Keep identical run keys (`${beatKey}-r-${idx}`) and blockquote wrapper keys (`${beatKey}-bq-${startIdx}`)
  // across streaming & finalized branches so React updates text in place without destroying DOM nodes
  // or resetting Chromium's scroll anchor.
  if (
    isCompletedStream ||
    (!isStreaming && instantReveal) ||
    (typedLen >= totalChars && totalChars > 0)
  ) {
    const finalizedEntries: RenderedTheaterRunEntry[] = runs.map((run, idx) => ({
      run,
      index: idx,
      node: run.isLineBreak ? (
        <br key={`${beatKey}-r-${idx}`} />
      ) : (
        renderTheaterStyledRun(
          run,
          run.text,
          `${beatKey}-r-${idx}`,
          typography,
          undefined,
          calmGlossMode,
          isDarkSurface,
        )
      ),
    }));
    return <>{groupTheaterStyledRunNodes(finalizedEntries, beatKey, isDarkSurface)}</>;
  }

  const freshWindowStart = isStreaming ? Number.POSITIVE_INFINITY : Math.max(0, typedLen - 24);
  let cursor = 0;
  const renderedEntries: RenderedTheaterRunEntry[] = [];

  for (let i = 0; i < runs.length; i++) {
    const run = runs[i];
    const isAtomicVisual = Boolean(run.isHorizontalRule || run.inlineImage || run.scriptCgTag);
    const len = run.isLineBreak || isAtomicVisual ? 1 : run.text.length;
    if (cursor >= typedLen) break;

    const visibleEnd = Math.min(len, typedLen - cursor);
    if (run.isLineBreak) {
      renderedEntries.push({
        run,
        index: i,
        node: <br key={`${beatKey}-r-${i}`} />,
      });
    } else {
      const slice = isAtomicVisual ? run.text : run.text.slice(0, visibleEnd);
      const localFreshStart = Math.max(0, freshWindowStart - cursor);
      renderedEntries.push({
        run,
        index: i,
        node: renderTheaterStyledRun(
          run,
          slice,
          `${beatKey}-r-${i}`,
          typography,
          localFreshStart < slice.length ? localFreshStart : undefined,
          calmGlossMode,
          isDarkSurface,
        ),
      });
    }
    cursor += len;
  }

  return <>{groupTheaterStyledRunNodes(renderedEntries, beatKey, isDarkSurface)}</>;
});

const STATUS_BADGE_TONE: Record<NonNullable<TheaterStatusField["tone"]>, string> = {
  crimson: "bg-[#F8E7EA] border-[rgba(158,59,73,0.36)] text-[#8C2F3E]",
  indigo: "bg-[#EAEFFA] border-[rgba(56,72,126,0.34)] text-[#2F4478]",
  gold: "bg-[#F7ECD7] border-[rgba(197,162,101,0.48)] text-[#7A5628]",
  muted: "bg-[var(--th-bg-elevated)] border-[var(--th-border)] text-[var(--th-ink-secondary)]",
};

const STATUS_METER_TONE: Record<NonNullable<TheaterStatusField["tone"]>, string> = {
  crimson: "bg-gradient-to-r from-[#C85A6B] to-[#9E3B49]",
  indigo: "bg-gradient-to-r from-[#5B77B8] to-[#38487E]",
  gold: "bg-gradient-to-r from-[#D4AE6A] to-[#A67F3E]",
  muted: "bg-[var(--th-ink-muted)]",
};

const STATUS_TEXT_COLLAPSE_ITEMS = 4;
const STATUS_TEXT_COLLAPSE_CHARS = 220;
const STATUS_TEXT_PREVIEW_CHARS = 200;

function getStatusSubPillClasses(tone: LedgerFieldPillTone | undefined): {
  pill: string;
  dot: string;
} {
  switch (tone) {
    case "ok":
      return {
        pill: "border border-[rgba(16,185,129,0.34)] bg-[rgba(16,185,129,0.12)] text-[var(--th-ink-primary)]",
        dot: "bg-[#10B981]",
      };
    case "info":
      return {
        pill: "border border-[rgba(59,130,246,0.34)] bg-[rgba(59,130,246,0.12)] text-[var(--th-ink-primary)]",
        dot: "bg-[#3B82F6]",
      };
    case "warn":
      return {
        pill: "border border-[rgba(217,119,6,0.38)] bg-[rgba(217,119,6,0.13)] text-[var(--th-ink-primary)]",
        dot: "bg-[#D97706]",
      };
    case "rose":
      return {
        pill: "border border-[rgba(225,29,72,0.34)] bg-[rgba(225,29,72,0.12)] text-[var(--th-ink-primary)]",
        dot: "bg-[#E11D48]",
      };
    default:
      return {
        pill: "border border-[var(--th-border)] bg-[var(--th-bg-subtle)] text-[var(--th-ink-secondary)]",
        dot: "bg-[var(--th-ink-muted)]",
      };
  }
}

function renderStatusCategoryIcon(
  label: string,
  size: number = 14,
  className: string = "shrink-0",
): React.ReactNode {
  const s = (label || "").trim();
  const baseProps = {
    width: size,
    height: size,
    viewBox: "0 0 24 24",
    fill: "none",
    stroke: "currentColor",
    strokeWidth: 1.85,
    strokeLinecap: "round" as const,
    strokeLinejoin: "round" as const,
    className,
    "aria-hidden": true as const,
  };

  if (/时间|日期|天气|阶段|昼夜|时空|节气|日历|回合/.test(s)) {
    return (
      <svg {...baseProps}>
        <circle cx="12" cy="12" r="10" />
        <polyline points="12 6 12 12 16 14" />
      </svg>
    );
  }
  if (/地点|位置|场景|区域|地图|所在|去向|场所|环境/.test(s)) {
    return (
      <svg {...baseProps}>
        <path d="M20 10c0 6-8 12-8 12s-8-6-8-12a8 8 0 0 1 16 0Z" />
        <circle cx="12" cy="10" r="3" />
      </svg>
    );
  }
  if (/外貌|衣装|穿着|衣着|服饰|发型|造型|装扮|外观|身体/.test(s)) {
    return (
      <svg {...baseProps}>
        <path d="M20.38 3.46 16 2a4 4 0 0 1-8 0L3.62 3.46a2 2 0 0 0-1.34 2.23l.58 3.47a1 1 0 0 0 .99.84H6v10c0 1.1.9 2 2 2h8a2 2 0 0 0 2-2V10h2.15a1 1 0 0 0 .99-.84l.58-3.47a2 2 0 0 0-1.34-2.23z" />
      </svg>
    );
  }
  if (/好感|关系|亲密|情绪|心情|态度|心境|信任|爱意|依赖|羞耻|欲/.test(s)) {
    return (
      <svg {...baseProps}>
        <path d="M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z" />
      </svg>
    );
  }
  if (/零钱|金钱|资金|余额|亲属卡|资产|存款|货币|积分|债务|财|消费/.test(s)) {
    return (
      <svg {...baseProps}>
        <rect x="2" y="5" width="20" height="14" rx="2" />
        <line x1="2" y1="10" x2="22" y2="10" />
      </svg>
    );
  }
  if (/物品|背包|道具|持有|装备|收藏|存放|钥匙|饰品/.test(s)) {
    return (
      <svg {...baseProps}>
        <path d="m7.5 4.27 9 5.15" />
        <path d="M21 8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16Z" />
        <path d="m3.3 7 8.7 5 8.7-5" />
        <path d="M12 22V12" />
      </svg>
    );
  }
  if (/任务|约定|承诺|目标|秘密|情报|线索|伏笔|事件|风险|进度/.test(s)) {
    return (
      <svg {...baseProps}>
        <path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z" />
        <path d="m9 12 2 2 4-4" />
      </svg>
    );
  }
  if (/角色|人物|姓名|身份|主角|档案|属性|性格|基础|基本/.test(s)) {
    return (
      <svg {...baseProps}>
        <path d="M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2" />
        <circle cx="12" cy="7" r="4" />
      </svg>
    );
  }
  if (/精力|体力|生命|数值|理智|能量|状态|等级|hp|mp|san/i.test(s)) {
    return (
      <svg {...baseProps}>
        <polyline points="22 12 18 12 15 21 9 3 6 12 2 12" />
      </svg>
    );
  }
  return (
    <svg {...baseProps}>
      <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z" />
      <polyline points="14 2 14 8 20 8" />
      <line x1="16" y1="13" x2="8" y2="13" />
      <line x1="16" y1="17" x2="8" y2="17" />
    </svg>
  );
}

function isBlankStatusPlaceholder(value: string): boolean {
  const trimmed = (value ?? "").trim();
  return (
    trimmed === "" ||
    trimmed === '""' ||
    trimmed === "''" ||
    trimmed === "—" ||
    trimmed === "——" ||
    trimmed === "-" ||
    trimmed === "--"
  );
}

interface GroupedStatusEntity {
  prefix: string;
  fields: TheaterStatusField[];
  summaryBadges: TheaterStatusField[];
}

function partitionStatusFieldsForDisplay(fields: TheaterStatusField[]): {
  visibleFields: TheaterStatusField[];
  omittedCount: number;
  ungroupedFields: TheaterStatusField[];
  entityGroups: GroupedStatusEntity[];
} {
  let visibleFields = fields;
  let omittedCount = 0;
  if (fields.length > 16) {
    const filtered = fields.filter((f) => !isBlankStatusPlaceholder(f.value));
    if (filtered.length > 0) {
      omittedCount = fields.length - filtered.length;
      visibleFields = filtered;
    }
  }

  if (visibleFields.length <= 12) {
    return { visibleFields, omittedCount, ungroupedFields: visibleFields, entityGroups: [] };
  }

  const prefixCounts = new Map<string, number>();
  const parsed: Array<{ field: TheaterStatusField; prefix: string | null; restKey: string }> = [];
  for (const field of visibleFields) {
    const sepIdx = field.key.indexOf("·");
    if (sepIdx > 0 && sepIdx < field.key.length - 1) {
      const prefix = field.key.slice(0, sepIdx).trim();
      const restKey = field.key.slice(sepIdx + 1).trim();
      if (prefix && restKey && prefix.length <= 24) {
        prefixCounts.set(prefix, (prefixCounts.get(prefix) ?? 0) + 1);
        parsed.push({ field, prefix, restKey });
        continue;
      }
    }
    parsed.push({ field, prefix: null, restKey: field.key });
  }

  const repeatedPrefixes = new Set<string>();
  for (const [prefix, count] of prefixCounts.entries()) {
    if (count >= 2) repeatedPrefixes.add(prefix);
  }
  if (repeatedPrefixes.size < 2) {
    return { visibleFields, omittedCount, ungroupedFields: visibleFields, entityGroups: [] };
  }

  const ungroupedFields: TheaterStatusField[] = [];
  const groupMap = new Map<string, TheaterStatusField[]>();
  for (const item of parsed) {
    if (item.prefix && repeatedPrefixes.has(item.prefix)) {
      let list = groupMap.get(item.prefix);
      if (!list) {
        list = [];
        groupMap.set(item.prefix, list);
      }
      list.push({ ...item.field, key: item.restKey });
    } else {
      ungroupedFields.push(item.field);
    }
  }

  const entityGroups: GroupedStatusEntity[] = Array.from(groupMap.entries()).map(
    ([prefix, groupFields]) => ({
      prefix,
      fields: groupFields,
      summaryBadges: groupFields.filter((f) => f.kind !== "text").slice(0, 2),
    }),
  );

  return { visibleFields, omittedCount, ungroupedFields, entityGroups };
}

function renderStatusFieldCollection(
  fields: TheaterStatusField[],
  keyPrefix: string,
  expandedTextFields: Record<string, boolean>,
  onToggleTextField: (fieldKey: string) => void,
) {
  const compactFields = fields.filter((f) => f.kind !== "text");
  const textFields = fields.filter((f) => f.kind === "text");
  return (
    <div className="space-y-3">
      {compactFields.length > 0 && (
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
          {compactFields.map((field, idx) => {
            const tone = field.tone ?? "gold";
            if (field.kind === "meter") {
              return (
                <div
                  key={`${keyPrefix}-${field.key}-${idx}`}
                  className="theater-status-tile rounded-lg border border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-3 py-2 flex flex-col gap-1.5 min-w-0"
                >
                  <div className="flex items-baseline justify-between gap-2 min-w-0">
                    <span className="theater-status-field-key inline-flex min-w-0 items-center gap-1.5 text-[12px] font-medium text-[var(--th-ink-secondary)] break-words">
                      {renderStatusCategoryIcon(field.key, 13, "shrink-0 text-[var(--th-ink-muted)]")}
                      <span className="break-words">{field.key}</span>
                    </span>
                    <span className="theater-status-field-value font-mono text-[12.5px] font-semibold tabular-nums text-[var(--th-ink-primary)] shrink-0">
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
                key={`${keyPrefix}-${field.key}-${idx}`}
                className="theater-status-tile rounded-lg border border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-3 py-2 flex flex-col gap-1.5 min-w-0"
              >
                <span className="theater-status-field-key inline-flex items-center gap-1.5 text-[12px] font-medium text-[var(--th-ink-muted)] break-words">
                  {renderStatusCategoryIcon(field.key, 13, "shrink-0 text-[var(--th-ink-muted)]")}
                  <span className="break-words">{field.key}</span>
                </span>
                <span
                  data-tone={tone}
                  className={`theater-status-pill inline-flex self-start items-center rounded-md px-2 py-0.5 text-[12.5px] font-medium border break-words leading-snug ${STATUS_BADGE_TONE[tone]}`}
                >
                  {field.value}
                </span>
              </div>
            );
          })}
        </div>
      )}

      {textFields.length > 0 && (
        <div className="space-y-3">
          {textFields.map((field, idx) => {
            const fieldKey = `${keyPrefix}-txt-${idx}`;
            const isExpanded = Boolean(expandedTextFields[fieldKey]);
            const items = parseLedgerFieldDisplayItems(field.value);
            const isSingleUntaggedProse =
              items.length === 0 || (items.length === 1 && !items[0].tag);
            const singleText = items.length === 1 ? items[0].text : field.value;
            const isLongSingleProse =
              isSingleUntaggedProse && singleText.length > STATUS_TEXT_COLLAPSE_CHARS;
            const isCollapsibleList =
              !isSingleUntaggedProse && items.length > STATUS_TEXT_COLLAPSE_ITEMS;
            const visibleItems =
              isCollapsibleList && !isExpanded
                ? items.slice(0, STATUS_TEXT_COLLAPSE_ITEMS)
                : items;
            const hiddenCount = items.length - visibleItems.length;

            return (
              <div
                key={`${keyPrefix}-txt-${field.key}-${idx}`}
                className={`theater-status-text-row space-y-1.5 ${
                  idx > 0 || compactFields.length > 0
                    ? "border-t border-[var(--th-border)] pt-2.5"
                    : ""
                }`}
              >
                <div className="flex items-center justify-between gap-2">
                  <div className="theater-status-field-key inline-flex min-w-0 items-center gap-1.5 text-[12.5px] font-semibold text-[var(--th-ink-secondary)]">
                    {renderStatusCategoryIcon(field.key, 14, "shrink-0 text-[var(--th-ink-muted)]")}
                    <span className="break-words">{field.key}</span>
                  </div>
                  {!isSingleUntaggedProse && items.length > 1 && (
                    <span className="shrink-0 font-mono text-[11.5px] tabular-nums text-[var(--th-ink-muted)]">
                      {items.length} 项
                    </span>
                  )}
                </div>

                {isSingleUntaggedProse ? (
                  <div className="text-[13px] leading-[1.65] text-[var(--th-ink-primary)] break-words">
                    <span className="theater-status-field-value whitespace-pre-wrap">
                      {isLongSingleProse && !isExpanded
                        ? `${singleText.slice(0, STATUS_TEXT_PREVIEW_CHARS).trimEnd()}…`
                        : singleText}
                    </span>
                    {isLongSingleProse && (
                      <div className="mt-1.5">
                        <button
                          type="button"
                          onClick={() => onToggleTextField(fieldKey)}
                          className="text-[12px] font-medium text-[var(--th-accent)] hover:underline cursor-pointer"
                        >
                          {isExpanded ? "收起 ▴" : "展开全文 ▾"}
                        </button>
                      </div>
                    )}
                  </div>
                ) : (
                  <div className="space-y-1.5 text-[13px] leading-[1.65] text-[var(--th-ink-primary)]">
                    {visibleItems.map((item, itemIdx) => {
                      const pillTheme = item.tag
                        ? getStatusSubPillClasses(item.tone)
                        : null;
                      return (
                        <div key={itemIdx} className="flex items-start gap-2">
                          {item.tag && pillTheme ? (
                            <span
                              className={`mt-[2px] inline-flex shrink-0 items-center gap-1.5 rounded px-1.5 py-0.5 text-[11.5px] font-medium leading-tight ${pillTheme.pill}`}
                            >
                              <span
                                className={`h-1.5 w-1.5 rounded-full ${pillTheme.dot}`}
                                aria-hidden="true"
                              />
                              {item.tag}
                            </span>
                          ) : (
                            <span
                              className="mt-[9px] h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--th-border-strong)]"
                              aria-hidden="true"
                            />
                          )}
                          <span className="theater-status-field-value min-w-0 flex-1 break-words whitespace-pre-wrap">
                            {item.text}
                          </span>
                        </div>
                      );
                    })}
                    {isCollapsibleList && (
                      <button
                        type="button"
                        onClick={() => onToggleTextField(fieldKey)}
                        className="pt-0.5 inline-flex items-center gap-1 text-[12px] font-medium text-[var(--th-accent)] hover:underline cursor-pointer"
                      >
                        {isExpanded ? "收起 ▴" : `展开其余 ${hiddenCount} 项 ▾`}
                      </button>
                    )}
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}

export interface TheaterStatusCardProps {
  block: TheaterStatusBlock;
  onOpenDrawer?: () => void;
  defaultExpanded?: boolean;
}

export const TheaterStatusCard = React.memo(function TheaterStatusCard({
  block,
  onOpenDrawer,
  defaultExpanded = true,
}: TheaterStatusCardProps) {
  const [expanded, setExpanded] = useState(defaultExpanded);
  const [collapsedEntities, setCollapsedEntities] = useState<Record<string, boolean>>({});
  const [expandedTextFields, setExpandedTextFields] = useState<Record<string, boolean>>({});
  const { visibleFields, omittedCount, ungroupedFields, entityGroups } = useMemo(
    () => partitionStatusFieldsForDisplay(block.fields),
    [block.fields],
  );
  const previewFields = useMemo(() => {
    const compact = visibleFields.filter((f) => f.kind !== "text");
    return (compact.length > 0 ? compact : visibleFields).slice(0, 3);
  }, [visibleFields]);
  const hasEntityGroups = entityGroups.length > 0;

  const toggleTextField = (fieldKey: string) => {
    setExpandedTextFields((prev) => ({
      ...prev,
      [fieldKey]: !prev[fieldKey],
    }));
  };

  return (
    <div
      onClick={(e) => e.stopPropagation()}
      className="theater-status-card rounded-[var(--th-radius-card,12px)] border border-[var(--th-border)] bg-[var(--th-bg-surface)] px-4 py-3 text-[var(--th-ink-primary)] select-text"
    >
      <div className="flex items-start justify-between gap-2.5">
        <button
          type="button"
          onClick={() => {
            theaterFoley.playClick("soft");
            setExpanded((v) => !v);
          }}
          className="flex flex-1 min-w-0 items-center gap-2 text-left cursor-pointer"
        >
          <span className="theater-status-card-icon shrink-0 text-[var(--th-accent)]">
            {renderStatusCategoryIcon(block.title, 15)}
          </span>
          <span className="theater-status-card-title text-[13.5px] font-semibold tracking-[0.01em] text-[var(--th-ink-primary)] break-words">
            {block.title}
          </span>
          <span className="theater-status-card-count shrink-0 rounded-full border border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-2 py-0.5 font-mono text-[11.5px] tabular-nums text-[var(--th-ink-muted)]">
            {hasEntityGroups
              ? `${entityGroups.length} 组 · ${visibleFields.length} 项`
              : `${visibleFields.length} 项`}
            {omittedCount > 0 ? ` · 略 ${omittedCount}` : ""}
          </span>
        </button>
        <div className="flex shrink-0 items-center gap-2 text-[12px]">
          {onOpenDrawer && (
            <button
              type="button"
              onClick={onOpenDrawer}
              className="theater-status-card-action text-[var(--th-accent)] hover:underline cursor-pointer"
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
            className="theater-status-card-action rounded-[var(--th-radius-control,7px)] px-2 py-0.5 text-[12px] text-[var(--th-ink-secondary)] hover:bg-[var(--th-bg-hover)] hover:text-[var(--th-ink-primary)] cursor-pointer"
          >
            {expanded ? "收起 ▴" : "展开 ▾"}
          </button>
        </div>
      </div>

      {!expanded && previewFields.length > 0 && (
        <div className="theater-status-card-preview mt-2 flex flex-wrap items-center gap-1.5">
          {previewFields.map((pf, pIdx) => {
            const tone = pf.tone ?? "muted";
            const summaryVal =
              pf.value.length > 26 ? `${pf.value.slice(0, 24).trimEnd()}…` : pf.value;
            return (
              <span
                key={`preview-${pIdx}`}
                data-tone={tone}
                className={`theater-status-pill inline-flex items-center gap-1 rounded-md border px-2 py-0.5 text-[11.5px] font-medium ${STATUS_BADGE_TONE[tone]}`}
              >
                <span className="opacity-75">{pf.key}</span>
                <span>{summaryVal}</span>
              </span>
            );
          })}
        </div>
      )}

      {expanded && (
        <div className="theater-status-card-body mt-3 pt-3 border-t border-[var(--th-border)] space-y-3">
          {!hasEntityGroups ? (
            renderStatusFieldCollection(
              visibleFields,
              "flat",
              expandedTextFields,
              toggleTextField,
            )
          ) : (
            <>
              {ungroupedFields.length > 0 &&
                renderStatusFieldCollection(
                  ungroupedFields,
                  "ungrouped",
                  expandedTextFields,
                  toggleTextField,
                )}
              <div className="space-y-2.5">
                {entityGroups.map((group, groupIdx) => {
                  const defaultCollapsed = groupIdx >= 2;
                  const isCollapsed = collapsedEntities[group.prefix] ?? defaultCollapsed;
                  return (
                    <div
                      key={group.prefix}
                      className="rounded-lg border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-3 py-2.5"
                    >
                      <button
                        type="button"
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          setCollapsedEntities((prev) => ({
                            ...prev,
                            [group.prefix]: !isCollapsed,
                          }));
                        }}
                        className="flex w-full items-center justify-between gap-2 text-left cursor-pointer"
                      >
                        <div className="flex min-w-0 items-center gap-2 flex-wrap">
                          <span className="theater-status-card-title text-[12.5px] font-semibold text-[var(--th-ink-primary)] shrink-0">
                            {group.prefix}
                          </span>
                          <span className="theater-status-card-count font-mono text-[11.5px] tabular-nums text-[var(--th-ink-muted)] shrink-0">
                            {group.fields.length} 项
                          </span>
                          {isCollapsed &&
                            group.summaryBadges.map((badge, bIdx) => {
                              const tone = badge.tone ?? "muted";
                              return (
                                <span
                                  key={`${group.prefix}-sum-${bIdx}`}
                                  data-tone={tone}
                                  className={`theater-status-pill rounded-md px-2 py-0.5 text-[11.5px] font-medium border ${STATUS_BADGE_TONE[tone]}`}
                                >
                                  {badge.key}: {badge.value}
                                </span>
                              );
                            })}
                        </div>
                        <span className="theater-status-card-action text-[12px] text-[var(--th-ink-secondary)] shrink-0">
                          {isCollapsed ? "展开 ▾" : "收起 ▴"}
                        </span>
                      </button>
                      {!isCollapsed && (
                        <div className="mt-2.5 pt-2.5 border-t border-[var(--th-border)]">
                          {renderStatusFieldCollection(
                            group.fields,
                            `grp-${groupIdx}`,
                            expandedTextFields,
                            toggleTextField,
                          )}
                        </div>
                      )}
                    </div>
                  );
                })}
              </div>
            </>
          )}
        </div>
      )}
    </div>
  );
});

export interface TheaterStatusDossierCollectionProps {
  blocks: TheaterStatusBlock[];
  turnKey: string;
  layout?: "stack" | "grid";
  onOpenDrawer?: () => void;
}

/**
 * Structured multi-section status dossier viewer with section filter pills (`全部` + per-section
 * counts when `> 2` sections) and smart default collapse for dense `> 3`-section MVU snapshots.
 */
export const TheaterStatusDossierCollection = React.memo(function TheaterStatusDossierCollection({
  blocks,
  turnKey,
  layout = "stack",
  onOpenDrawer,
}: TheaterStatusDossierCollectionProps) {
  const [activeSectionKey, setActiveSectionKey] = useState<string>("all");

  useEffect(() => {
    setActiveSectionKey("all");
  }, [turnKey]);

  const resolvedSectionKey =
    activeSectionKey === "all" ||
    (Number.isInteger(Number(activeSectionKey)) &&
      Number(activeSectionKey) >= 0 &&
      Number(activeSectionKey) < blocks.length)
      ? activeSectionKey
      : "all";

  if (blocks.length === 0) return null;

  const showSectionNav = blocks.length > 2;
  const isSingleSection = resolvedSectionKey !== "all";
  const singleIdx = isSingleSection ? Number(resolvedSectionKey) : -1;
  const singleBlock = isSingleSection ? blocks[singleIdx] ?? null : null;

  return (
    <div className="space-y-3" data-testid="theater-status-dossier-collection">
      {showSectionNav && (
        <div
          role="tablist"
          aria-label="状态档案分节筛选"
          className="flex flex-wrap items-center gap-1.5 pb-1"
        >
          <button
            type="button"
            role="tab"
            aria-selected={resolvedSectionKey === "all"}
            onClick={() => {
              theaterFoley.playClick("soft");
              setActiveSectionKey("all");
            }}
            className={`inline-flex items-center gap-1 rounded-[var(--th-radius-control,7px)] border px-2.5 py-1 text-[12px] transition-colors cursor-pointer ${
              resolvedSectionKey === "all"
                ? "border-[var(--th-accent)] bg-[var(--th-accent)] text-[var(--th-accent-ink)] font-medium"
                : "border-[var(--th-border)] bg-[var(--th-bg-elevated)] text-[var(--th-ink-secondary)] hover:border-[var(--th-border-strong)] hover:bg-[var(--th-bg-hover)] hover:text-[var(--th-ink-primary)]"
            }`}
          >
            <span>全部</span>
            <span className="font-mono text-[11.5px] tabular-nums opacity-85">
              {blocks.length} 节
            </span>
          </button>
          {blocks.map((block, idx) => {
            const key = String(idx);
            const selected = resolvedSectionKey === key;
            const visibleCount = partitionStatusFieldsForDisplay(block.fields).visibleFields.length;
            return (
              <button
                key={`${turnKey}-sec-pill-${idx}-${block.title}`}
                type="button"
                role="tab"
                aria-selected={selected}
                onClick={() => {
                  theaterFoley.playClick("soft");
                  setActiveSectionKey(key);
                }}
                className={`inline-flex max-w-[180px] items-center gap-1.5 rounded-[var(--th-radius-control,7px)] border px-2.5 py-1 text-[12px] transition-colors cursor-pointer ${
                  selected
                    ? "border-[var(--th-accent)] bg-[var(--th-accent)] text-[var(--th-accent-ink)] font-medium"
                    : "border-[var(--th-border)] bg-[var(--th-bg-elevated)] text-[var(--th-ink-secondary)] hover:border-[var(--th-border-strong)] hover:bg-[var(--th-bg-hover)] hover:text-[var(--th-ink-primary)]"
                }`}
                title={`${block.title}（${visibleCount} 项）`}
              >
                {renderStatusCategoryIcon(
                  block.title,
                  13,
                  selected ? "shrink-0" : "shrink-0 text-[var(--th-ink-muted)]",
                )}
                <span className="truncate">{block.title}</span>
                <span className="shrink-0 font-mono text-[11.5px] tabular-nums opacity-80">
                  {visibleCount}
                </span>
              </button>
            );
          })}
        </div>
      )}

      {isSingleSection && singleBlock ? (
        <div className="space-y-3">
          <TheaterStatusCard
            key={`${turnKey}-single-${singleIdx}-${singleBlock.title}`}
            block={singleBlock}
            onOpenDrawer={onOpenDrawer}
            defaultExpanded={true}
          />
        </div>
      ) : (
        <div
          className={
            layout === "grid"
              ? "grid grid-cols-1 md:grid-cols-2 gap-3 items-start"
              : "space-y-3"
          }
        >
          {blocks.map((block, bIdx) => (
            <TheaterStatusCard
              key={`${turnKey}-all-${bIdx}-${block.title}`}
              block={block}
              onOpenDrawer={onOpenDrawer}
              defaultExpanded={blocks.length > 3 ? bIdx < 2 : true}
            />
          ))}
        </div>
      )}
    </div>
  );
});
