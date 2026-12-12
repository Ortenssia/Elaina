import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import MascotCanvas from "../../components/MascotCanvas";
import { elainaLineartFace } from "../../assets/grimoireAssets";
import { commandBus, type ModelCatalogSnapshot } from "../../Service/commandBus";
import { listenObjectEvents } from "../../Service/eventBus";
import {
  broadcastTheaterHostEvent,
  purgeSandboxProxyCache,
} from "../../Service/theaterBridgeHost";
import { createMouthSignal } from "../../Service/mouthSignal";
import { filterEnabledProviderModels } from "../../Service/settings/modelCatalogState";
import {
  detectCardHasTavernFrontend,
  fileToBase64,
  findMatchingModelProfile,
  inferTheaterWeather,
  isTheaterNarratorSpeaker,
  mapTheaterCameraToStageCue,
  mapTheaterEmotionToMascotMood,
  resolveCardExpressionSprite,
  resolveTheaterRenderPipeline,
  THEATER_PERSONA_CARD_NATIVE_ID,
  theaterApi,
  type TheaterCharacterCard,
  type TheaterChronicleEntry,
  type TheaterCompactionSettings,
  type TheaterDrawingConfig,
  type TheaterGenerateCgOptions,
  type TheaterMemoryTable,
  type TheaterRenderMode,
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
import type { CodexSection } from "./TheaterCodexView";
const TheaterBranchTree = React.lazy(() =>
  import("./TheaterBranchTree").then((m) => ({ default: m.TheaterBranchTree })),
);
const TheaterCodexView = React.lazy(() =>
  import("./TheaterCodexView").then((m) => ({ default: m.TheaterCodexView })),
);
import { GrimoireButton, GrimoireCheckbox } from "../Grimoire/GrimoireControls";
import { formatShortModelName, TheaterVendorLogo } from "./TheaterVendorLogo";
import { theaterFoley } from "./theaterFoley";
import {
  convertStatDataToStatusBlocks,
  extractTheaterStatusBlocks,
  extractTheaterThinkingBlocks,
  type TheaterStatusBlock,
  type TheaterStatusDisplayPlacement,
  type TheaterStatusExtractMode,
  type TheaterWorldbookGlossTerm,
} from "./theaterRichText";
import {
  buildWidgetSeedContext,
  extractCardHtmlWidgets,
  TheaterHtmlWidget,
} from "./TheaterHtmlWidget";
import { GrimoirePageRenderer } from "./renderers/GrimoirePageRenderer";
import { TavernCompatRenderer } from "./renderers/TavernCompatRenderer";
import { TheaterStatusCard } from "./renderers/theaterRenderPrimitives";
import { TheaterMemoryLedgerPanel } from "./TheaterMemoryLedgerPanel";

const THEATER_READING_STATE_KEY = "elaina_theater_reading_state_v1";

interface TheaterReadingMemory {
  lastSessionId?: string | null;
  pageBySession: Record<string, number | null>;
}

function loadTheaterReadingMemory(): TheaterReadingMemory {
  if (typeof window === "undefined") return { pageBySession: {} };
  try {
    const raw = window.localStorage.getItem(THEATER_READING_STATE_KEY);
    if (!raw) return { pageBySession: {} };
    const parsed = JSON.parse(raw) as Partial<TheaterReadingMemory>;
    return {
      lastSessionId: typeof parsed.lastSessionId === "string" ? parsed.lastSessionId : null,
      pageBySession:
        parsed.pageBySession && typeof parsed.pageBySession === "object"
          ? parsed.pageBySession
          : {},
    };
  } catch {
    return { pageBySession: {} };
  }
}

function saveTheaterReadingMemory(updater: (prev: TheaterReadingMemory) => TheaterReadingMemory) {
  if (typeof window === "undefined") return;
  try {
    const next = updater(loadTheaterReadingMemory());
    window.localStorage.setItem(THEATER_READING_STATE_KEY, JSON.stringify(next));
  } catch {
    // ignore storage quota failures
  }
}

function formatRelativeTimeShort(iso?: string | null): string {
  if (!iso) return "";
  const ts = Date.parse(iso);
  if (!Number.isFinite(ts)) return "";
  const diffSec = Math.max(0, Math.floor((Date.now() - ts) / 1000));
  if (diffSec < 60) return "刚刚";
  const mins = Math.floor(diffSec / 60);
  if (mins < 60) return `${mins}分钟前`;
  const hrs = Math.floor(mins / 60);
  if (hrs < 24) return `${hrs}小时前`;
  const days = Math.floor(hrs / 24);
  if (days < 30) return `${days}天前`;
  return new Date(ts).toLocaleDateString();
}

function countStagePagesInSession(session: TheaterSession): number {
  let count = 0;
  for (const t of session.turns ?? []) {
    if (t.role === "stage" && t.beats.length > 0) count += 1;
  }
  return count;
}

function restoreSavedPageIndex(session: TheaterSession): number | null {
  const mem = loadTheaterReadingMemory();
  const saved = mem.pageBySession[session.id];
  if (typeof saved !== "number" || !Number.isFinite(saved) || saved < 0) return null;
  const total = countStagePagesInSession(session);
  if (total <= 1 || saved >= total - 1) return null;
  return Math.floor(saved);
}
import {
  formatCompactTokens,
  formatTurnCost,
  loadTheaterTypographyConfig,
  resolveTurnCostUsd,
  saveTheaterTypographyConfig,
  subscribeTheaterTypography,
  type TheaterTypographyConfig,
} from "./theaterTypography";
import "./TheaterFolio.css";

/**
 * Isolated Quill Stationery Composer so keystrokes, mirror caret measurement,
 * and quill animation NEVER re-render BackdropStage, MascotCanvas, or manuscript prose.
 */
const TheaterQuillComposer = React.memo(function TheaterQuillComposer({
  disabled,
  sending,
  placeholder,
  footerLeft,
  restoreDraft,
  onSubmitText,
}: {
  disabled: boolean;
  sending: boolean;
  placeholder?: string;
  footerLeft?: React.ReactNode;
  restoreDraft?: { id: number; text: string } | null;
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
  const lastRestoredDraftIdRef = useRef<number>(0);

  useEffect(() => {
    if (!restoreDraft || restoreDraft.id === lastRestoredDraftIdRef.current) return;
    lastRestoredDraftIdRef.current = restoreDraft.id;
    setInputText((prev) => (prev.trim().length === 0 ? restoreDraft.text : prev));
    setCaretIndex(restoreDraft.text.length);
    window.setTimeout(() => {
      const ta = textareaRef.current;
      if (!ta) return;
      ta.focus();
      const end = ta.value.length;
      ta.setSelectionRange(end, end);
    }, 0);
  }, [restoreDraft]);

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


function upsertSessionSummaryLocal(
  prev: TheaterSessionSummary[],
  session: TheaterSession,
): TheaterSessionSummary[] {
  const existing = prev.find((s) => s.id === session.id);
  const firstStageBeat = session.turns.find((t) => t.role === "stage")?.beats?.[0]?.displayText;
  const openingPreview =
    existing?.openingPreview ??
    (firstStageBeat ? firstStageBeat.replace(/\s+/g, " ").trim().slice(0, 120) : null);
  const summary: TheaterSessionSummary = {
    id: session.id,
    title: session.title,
    cardId: session.cardId,
    greetingIndex: session.greetingIndex ?? existing?.greetingIndex ?? null,
    openingPreview,
    memoryScope: session.memoryScope,
    flowbackOptIn: session.flowbackOptIn,
    presetId: session.presetId ?? null,
    personaId: session.personaId ?? null,
    userNameOverride: session.userNameOverride ?? null,
    providerOverride: session.providerOverride ?? null,
    modelOverride: session.modelOverride ?? null,
    worldbookIds: session.worldbookIds,
    turnCount: session.turns.length,
    currentSceneTag: session.currentSceneTag ?? null,
    currentBackgroundPath: session.currentBackgroundPath ?? null,
    updatedAt: session.updatedAt,
  };
  const rest = prev.filter((s) => s.id !== session.id);
  return [summary, ...rest];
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
  const [pendingUserPrompt, setPendingUserPrompt] = useState<string | null>(null);
  const [pendingNewPage, setPendingNewPage] = useState(false);
  const [restoreComposerDraft, setRestoreComposerDraft] = useState<{
    id: number;
    text: string;
  } | null>(null);
  const [liveAtmosphere, setLiveAtmosphere] = useState<{
    lighting?: string | null;
    bgmMood?: string | null;
    weather?: TheaterWeatherKind;
  } | null>(null);

  const [drawerOpen, setDrawerOpen] = useState(false);
  const [backlogOpen, setBacklogOpen] = useState(false);
  const [notesOpen, setNotesOpen] = useState(false);
  const [notesTab, setNotesTab] = useState<"persona" | "chronicles" | "tables">("chronicles");
  const [savingMemoryTables, setSavingMemoryTables] = useState(false);
  const [refreshingMemoryTables, setRefreshingMemoryTables] = useState(false);
  const [directorPopoverOpen, setDirectorPopoverOpen] = useState(false);
  const [guidedNote, setGuidedNote] = useState("");
  const [impersonating, setImpersonating] = useState(false);
  const [addingQuickPrompt, setAddingQuickPrompt] = useState(false);
  const [newQpLabel, setNewQpLabel] = useState("");
  const [newQpText, setNewQpText] = useState("");
  const [newQpKind, setNewQpKind] = useState<"ooc" | "send">("ooc");
  const [noteAuthorDraft, setNoteAuthorDraft] = useState("");
  const [noteDepthDraft, setNoteDepthDraft] = useState(4);
  const [noteRoleDraft, setNoteRoleDraft] = useState<"system" | "user" | "assistant">("system");
  const [noteSummaryDraft, setNoteSummaryDraft] = useState("");
  const [notePersonaDraft, setNotePersonaDraft] = useState<string>("");
  const [noteUserNameOverrideDraft, setNoteUserNameOverrideDraft] = useState<string>("");
  const [compactionDraft, setCompactionDraft] = useState<TheaterCompactionSettings>({
    pruneOldStatusBlocks: true,
    keepRecentStatusTurns: 2,
    keepRecentRawChapters: 6,
    archiveBatchSize: 10,
    summaryProvider: null,
    summaryModel: null,
    autoArchiveEnabled: false,
    autoConsolidateThreshold: 4,
    historyRagEnabled: true,
    customSummaryPrompt: null,
  });
  const [archivingBatch, setArchivingBatch] = useState(false);
  const [consolidatingChronicles, setConsolidatingChronicles] = useState(false);
  const [editingChronicleId, setEditingChronicleId] = useState<string | null>(null);
  const [editingChronicleTitle, setEditingChronicleTitle] = useState("");
  const [editingChronicleContent, setEditingChronicleContent] = useState("");
  const [savingNotes, setSavingNotes] = useState(false);
  const [summarizingSession, setSummarizingSession] = useState(false);
  const [codexOpen, setCodexOpen] = useState(false);
  const [codexInitialSection, setCodexInitialSection] = useState<CodexSection>("presets");
  const [codexInitialModelTarget, setCodexInitialModelTarget] = useState<{
    provider: string;
    model: string;
  } | null>(null);
  const [toolkitMenuOpen, setToolkitMenuOpen] = useState(false);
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
  const [thinkingExpanded, setThinkingExpanded] = useState<boolean | null>(null);
  const [leftStatusExpanded, setLeftStatusExpanded] = useState(false);
  const [leftDossierView, setLeftDossierView] = useState<"grimoire" | "card_html">("grimoire");
  const [wideWidgetModalOpen, setWideWidgetModalOpen] = useState(false);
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
  const [cgStudioOpen, setCgStudioOpen] = useState(false);
  const [cgDraftingPrompt, setCgDraftingPrompt] = useState(false);
  const [cgPromptDraft, setCgPromptDraft] = useState("");
  const [cgPromptTurnId, setCgPromptTurnId] = useState<string | null>(null);
  const [cgPromptUsedLlm, setCgPromptUsedLlm] = useState(false);
  const [savingDrawingCfg, setSavingDrawingCfg] = useState(false);
  const [drawingDraft, setDrawingDraft] = useState<TheaterDrawingConfig>({
    provider: null,
    model: null,
    size: "1536x1024",
    quality: "auto",
    stylePrefix: "",
    distillPromptWithLlm: true,
    useCardReference: true,
    autoBackdrop: false,
  });
  const [notice, setNotice] = useState<string | null>(null);
  const [dragOver, setDragOver] = useState(false);

  const [pageFlipMode, setPageFlipMode] = useState<"none" | "chapter" | "chapter-back" | "leaf">("none");

  // In-place manuscript editing ("润色")
  const [editingNodeId, setEditingNodeId] = useState<string | null>(null);
  const [editUserDraft, setEditUserDraft] = useState("");
  const [editProseDraft, setEditProseDraft] = useState("");
  const [savingEdit, setSavingEdit] = useState(false);

  const [editingVoiceCardId, setEditingVoiceCardId] = useState<string | null>(null);
  const [confirmDeleteSessionId, setConfirmDeleteSessionId] = useState<string | null>(null);
  const [confirmDeleteCardId, setConfirmDeleteCardId] = useState<string | null>(null);
  const [drawerSearch, setDrawerSearch] = useState("");
  const [expandedCardIds, setExpandedCardIds] = useState<Record<string, boolean>>({});
  const [renamingSessionId, setRenamingSessionId] = useState<string | null>(null);
  const [renameSessionDraft, setRenameSessionDraft] = useState("");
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
  const lastKnownScrollTopRef = useRef(0);
  const wasLiveStreamingRef = useRef(false);
  const streamedTurnIdRef = useRef<string | null>(null);
  const sendingRef = useRef(false);
  const activeStreamTurnIdRef = useRef<string | null>(null);
  const recentWidgetSendAtRef = useRef<number>(0);
  const lastScrolledPageKeyRef = useRef<string>("");
  const lastScrolledBeatRef = useRef<number>(0);
  const pageFlipTimerRef = useRef<number | null>(null);
  const wheelAccumRef = useRef(0);
  const wheelResetTimerRef = useRef<number | null>(null);
  const lastWheelFlipAtRef = useRef(0);
  const lastInnerScrollAtRef = useRef(0);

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
      const readingMem = loadTheaterReadingMemory();
      const rememberedExists =
        readingMem.lastSessionId &&
        state.sessions.some((s) => s.id === readingMem.lastSessionId)
          ? readingMem.lastSessionId
          : undefined;
      const mostRecentlyActive = [...state.sessions].sort((a, b) => {
        const dt = Date.parse(b.updatedAt || "") - Date.parse(a.updatedAt || "");
        if (Number.isFinite(dt) && dt !== 0) return dt;
        return b.turnCount - a.turnCount;
      })[0]?.id;
      const targetId = selectSessionId ?? rememberedExists ?? mostRecentlyActive ?? state.sessions[0]?.id;
      if (targetId) {
        const loaded = await theaterApi.getSession(targetId);
        setActiveSession(loaded);
        setStreamingTurn(null);
        setLiveAtmosphere(null);
        setViewingPageIndex(selectSessionId ? null : restoreSavedPageIndex(loaded));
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

  // Persist last opened session & reading page index so reopening returns seamlessly
  useEffect(() => {
    if (!activeSession?.id) return;
    const sid = activeSession.id;
    saveTheaterReadingMemory((prev) => ({
      lastSessionId: sid,
      pageBySession: {
        ...prev.pageBySession,
        [sid]: viewingPageIndex,
      },
    }));
  }, [activeSession?.id, viewingPageIndex]);

  // Auto-expand the active character card whenever the drawer opens
  useEffect(() => {
    if (!drawerOpen || !activeSession?.cardId) return;
    setExpandedCardIds((prev) => ({ ...prev, [activeSession.cardId]: true }));
  }, [drawerOpen, activeSession?.cardId]);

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
    let pendingProsePayload: {
      turnId?: string;
      speakerId?: string;
      displayText: string;
      thinkingText: string | null;
    } | null = null;
    let proseRafId: number | null = null;

    const cancelPendingProseRaf = () => {
      if (proseRafId !== null) {
        cancelAnimationFrame(proseRafId);
        proseRafId = null;
      }
      pendingProsePayload = null;
    };

    const flushPendingProseDelta = () => {
      proseRafId = null;
      const queued = pendingProsePayload;
      pendingProsePayload = null;
      if (!queued || !sendingRef.current) return;
      const liveBeat: TheaterStageBeat | null = queued.displayText
        ? {
            schemaId: "elaina.stage_beat.v1",
            sequence: 1,
            surface: "theater",
            speakerId: queued.speakerId ?? "旁白",
            displayText: queued.displayText,
            speechText: "",
            speechLanguage: "zh",
            emotion: "gentle",
            motion: "none",
            pauseAfterMs: 0,
            camera: "focus_speaker",
            finalBeat: false,
          }
        : null;
      setStreamingTurn((prev) => ({
        id: queued.turnId ?? prev?.id ?? "streaming_turn",
        role: "stage",
        beats: liveBeat ? [liveBeat] : (prev?.beats ?? []),
        suggestedActions: prev?.suggestedActions ?? [],
        thinkingText: queued.thinkingText ?? prev?.thinkingText ?? null,
        createdAt: prev?.createdAt ?? new Date().toISOString(),
      }));
    };

    void listenObjectEvents((parsed) => {
      if (parsed.source !== "runtime.theater") return;
      const p = parsed.payload as any;
      if (!p || p.sessionId !== activeSessionIdRef.current) return;

      if (p.event === "turn_started" && sendingRef.current) {
        cancelPendingProseRaf();
        if (typeof p.turnId === "string" && p.turnId) {
          activeStreamTurnIdRef.current = p.turnId;
        }
        setViewingPageIndex(null);
        setBeatIndex(0);
        setSparksPopoverOpen(false);
        setThinkingExpanded(null);
        isUserNearBottomRef.current = true;
        if (p.continued) {
          triggerPageFlip("leaf", false);
        } else {
          triggerPageFlip("chapter", true);
        }
        setStreamingTurn((prev) => ({
          id: p.turnId ?? "streaming_turn",
          role: "stage",
          beats: p.continued ? (prev?.beats ?? []) : [],
          suggestedActions: [],
          thinkingText: p.continued ? (prev?.thinkingText ?? null) : null,
          createdAt: new Date().toISOString(),
        }));
      } else if (
        p.event === "prose_delta" &&
        sendingRef.current &&
        (typeof p.displayText === "string" || typeof p.thinkingText === "string")
      ) {
        if (
          activeStreamTurnIdRef.current &&
          typeof p.turnId === "string" &&
          p.turnId &&
          p.turnId !== activeStreamTurnIdRef.current
        ) {
          return;
        }
        pendingProsePayload = {
          turnId: typeof p.turnId === "string" ? p.turnId : undefined,
          speakerId: typeof p.speakerId === "string" ? p.speakerId : undefined,
          displayText: typeof p.displayText === "string" ? p.displayText : "",
          thinkingText: typeof p.thinkingText === "string" ? p.thinkingText : null,
        };
        if (proseRafId === null) {
          proseRafId = requestAnimationFrame(flushPendingProseDelta);
        }
      } else if (p.event === "stage_beat" && sendingRef.current && p.beat) {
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
      } else if (p.event === "chronicle_archived" && typeof p.sessionId === "string") {
        if (activeSession?.id === p.sessionId) {
          void theaterApi
            .getSession(p.sessionId)
            .then((fresh) => {
              setActiveSession(fresh);
              const title =
                typeof (p.entry as { title?: string } | undefined)?.title === "string"
                  ? (p.entry as { title: string }).title
                  : "新卷宗小结";
              showNotice(`后台已自动归档「${title}」并隐藏旧幕原文`);
            })
            .catch(() => {});
        }
      } else if (p.event === "chronicle_consolidated" && typeof p.sessionId === "string") {
        if (activeSession?.id === p.sessionId) {
          void theaterApi
            .getSession(p.sessionId)
            .then((fresh) => {
              setActiveSession(fresh);
              showNotice("后台已自动将多份小结归并为阶段大总结");
            })
            .catch(() => {});
        }
      } else if (p.event === "memory_tables_updated" && typeof p.sessionId === "string") {
        if (activeSession?.id === p.sessionId) {
          void theaterApi
            .getSession(p.sessionId)
            .then((fresh) => {
              setActiveSession(fresh);
            })
            .catch(() => {});
        }
      } else if (p.event === "turn_finished" && sendingRef.current) {
        if (pendingProsePayload) {
          if (proseRafId !== null) {
            cancelAnimationFrame(proseRafId);
            proseRafId = null;
          }
          flushPendingProseDelta();
        }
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
      cancelPendingProseRaf();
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
    if (!isViewingHistory && (sending || Boolean(streamingTurn)) && pendingUserPrompt !== null) {
      return pendingUserPrompt;
    }
    return stagePages[activePageIndex]?.userPrompt ?? null;
  }, [isViewingHistory, sending, streamingTurn, pendingUserPrompt, stagePages, activePageIndex]);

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
    setThinkingExpanded(null);
  }, [displayedStageTurn?.id, activeSession?.id]);

  const currentBeats = useMemo(
    () => displayedStageTurn?.beats ?? [],
    [displayedStageTurn?.beats],
  );
  const clampedBeatIndex = isViewingHistory
    ? Math.max(0, currentBeats.length - 1)
    : Math.min(beatIndex, Math.max(0, currentBeats.length - 1));
  const currentBeat: TheaterStageBeat | null = currentBeats[clampedBeatIndex] ?? null;
  const revealedBeats = useMemo(
    () => (isViewingHistory ? currentBeats : currentBeats.slice(0, clampedBeatIndex + 1)),
    [isViewingHistory, currentBeats, clampedBeatIndex],
  );

  const statusExtractMode: TheaterStatusExtractMode = typography.statusExtractMode ?? "auto";
  const statusDisplayPlacement: TheaterStatusDisplayPlacement =
    typography.statusDisplayPlacement ?? (typography.showLeftStatusPanel ? "smart" : "hidden");

  const activePreset = useMemo(() => {
    const pid = activeSession?.presetId ?? theaterSnapshot?.activePresetId;
    if (!pid) return null;
    return theaterSnapshot?.presets?.find((p) => p.id === pid) ?? null;
  }, [activeSession?.presetId, theaterSnapshot?.activePresetId, theaterSnapshot?.presets]);

  const isLiveStreamingTurn =
    !isViewingHistory &&
    Boolean(
      streamingTurn &&
        streamingTurn.beats.length > 0 &&
        displayedStageTurn?.id === streamingTurn.id,
    );

  const activeTurnRawSource = useMemo(
    () =>
      displayedStageTurn?.rawOutput ??
      displayedStageTurn?.beats.map((b) => b.displayText).join("\n\n") ??
      "",
    [displayedStageTurn?.rawOutput, displayedStageTurn?.beats],
  );

  const activeTurnDisplayText = useMemo(
    () => revealedBeats.map((b) => b.displayText).join("\n\n"),
    [revealedBeats],
  );

  const cardRenderModePref: TheaterRenderMode = activeCard
    ? (theaterSnapshot?.cardRenderModePrefs?.[activeCard.id] ?? "auto")
    : "auto";

  const autoDetectedTavernFrontend = useMemo(
    () =>
      detectCardHasTavernFrontend({
        card: activeCard,
        turnRawOutput: displayedStageTurn?.rawOutput,
        turnDisplayText: activeTurnDisplayText,
      }),
    [activeCard, displayedStageTurn?.rawOutput, activeTurnDisplayText],
  );

  const effectiveRenderPipeline = useMemo(
    () =>
      resolveTheaterRenderPipeline({
        preferredMode: cardRenderModePref,
        card: activeCard,
        turnRawOutput: displayedStageTurn?.rawOutput,
        turnDisplayText: activeTurnDisplayText,
      }),
    [cardRenderModePref, activeCard, displayedStageTurn?.rawOutput, activeTurnDisplayText],
  );

  const mergedDisplayRegexScripts = useMemo(
    () => [
      ...(theaterSnapshot?.regexScripts ?? []),
      ...(activePreset?.regexScripts ?? []),
      ...(activeCard?.regexScripts ?? []),
    ],
    [theaterSnapshot?.regexScripts, activePreset?.regexScripts, activeCard?.regexScripts],
  );

  const parsedRevealedBeats = useMemo(() => {
    if (effectiveRenderPipeline === "tavern_compat") {
      // TavernCompat mode skips Grimoire heuristic status-panel disassembly completely.
      return revealedBeats.map((beat) => {
        const split = extractTheaterThinkingBlocks(beat.displayText);
        return {
          beat,
          extracted: {
            prose: split.prose,
            statusBlocks: [],
            thinkingText: split.thinkingText,
          },
        };
      });
    }
    return revealedBeats.map((beat) => ({
      beat,
      extracted: extractTheaterStatusBlocks(
        beat.displayText,
        statusExtractMode,
        false,
        mergedDisplayRegexScripts,
      ),
    }));
  }, [
    effectiveRenderPipeline,
    revealedBeats,
    statusExtractMode,
    mergedDisplayRegexScripts,
  ]);

  const extractedStatusBlocks = useMemo(() => {
    const blocks: TheaterStatusBlock[] = [];
    for (const item of parsedRevealedBeats) {
      for (const b of item.extracted.statusBlocks) {
        blocks.push(b);
      }
    }
    return blocks;
  }, [parsedRevealedBeats]);

  const effectiveThinkingText = useMemo(() => {
    const live =
      !isViewingHistory && streamingTurn?.thinkingText ? streamingTurn.thinkingText.trim() : "";
    if (live) return live;
    const saved = displayedStageTurn?.thinkingText?.trim() ?? "";
    if (saved) return saved;
    const inlineParts = parsedRevealedBeats
      .map((item) => item.extracted.thinkingText?.trim() ?? "")
      .filter(Boolean);
    return inlineParts.length > 0 ? inlineParts.join("\n\n") : "";
  }, [
    isViewingHistory,
    streamingTurn?.thinkingText,
    displayedStageTurn?.thinkingText,
    parsedRevealedBeats,
  ]);

  // Resolve active branch MVU `statData` snapshot (falling back to latest ancestor page with statData)
  const activeNodeStatData = useMemo<Record<string, unknown> | null>(() => {
    const direct = displayedStageTurn?.statData;
    if (direct && typeof direct === "object" && Object.keys(direct).length > 0) {
      return direct;
    }
    for (let i = activePageIndex; i >= 0; i--) {
      const sd = stagePages[i]?.stageTurn?.statData;
      if (sd && typeof sd === "object" && Object.keys(sd).length > 0) {
        return sd;
      }
    }
    return null;
  }, [displayedStageTurn?.statData, stagePages, activePageIndex]);

  const mvuStatusBlocks = useMemo<TheaterStatusBlock[]>(
    () => convertStatDataToStatusBlocks(activeNodeStatData),
    [activeNodeStatData],
  );

  // Fallback to the most recent status block along the active timeline so the dossier
  // stays alive even on turns where the model didn't repeat a status block.
  // Memoized separately from live streaming tokens so streaming never rescans 50-500+ historical floors.
  const historicalFallbackStatusBlocks = useMemo<TheaterStatusBlock[]>(() => {
    if (effectiveRenderPipeline === "tavern_compat") return [];
    for (let i = activePageIndex; i >= 0; i--) {
      const turn = stagePages[i]?.stageTurn;
      if (!turn) continue;
      for (let b = turn.beats.length - 1; b >= 0; b--) {
        const res = extractTheaterStatusBlocks(turn.beats[b].displayText, statusExtractMode, false);
        if (res.statusBlocks.length > 0) return res.statusBlocks;
      }
    }
    return [];
  }, [effectiveRenderPipeline, stagePages, activePageIndex, statusExtractMode]);

  const frontispieceStatusBlocks = useMemo<TheaterStatusBlock[]>(() => {
    if (mvuStatusBlocks.length > 0) return mvuStatusBlocks;
    if (effectiveRenderPipeline === "tavern_compat") return [];
    if (extractedStatusBlocks.length > 0) return extractedStatusBlocks;
    return historicalFallbackStatusBlocks;
  }, [
    mvuStatusBlocks,
    effectiveRenderPipeline,
    extractedStatusBlocks,
    historicalFallbackStatusBlocks,
  ]);

  const cardHtmlWidgets = useMemo(() => {
    // Zero iframe extraction overhead in Grimoire mode or while tokens are actively streaming.
    if (effectiveRenderPipeline !== "tavern_compat" || isLiveStreamingTurn) {
      return { statusWidgets: [], inlineWidgets: [] };
    }
    return extractCardHtmlWidgets(
      activeTurnRawSource,
      mergedDisplayRegexScripts,
      activeNodeStatData,
    );
  }, [
    effectiveRenderPipeline,
    isLiveStreamingTurn,
    activeTurnRawSource,
    mergedDisplayRegexScripts,
    activeNodeStatData,
  ]);
  const activePersonaName = useMemo(() => {
    const customName = activeSession?.userNameOverride?.trim();
    if (customName) return customName;
    const pid = activeSession?.personaId;
    if (pid && pid !== THEATER_PERSONA_CARD_NATIVE_ID) {
      const found = theaterSnapshot?.personas?.find((p) => p.id === pid);
      if (found?.name?.trim()) return found.name.trim();
    }
    const defPid = theaterSnapshot?.defaultPersonaId;
    const defFound = theaterSnapshot?.personas?.find((p) => p.id === defPid);
    return defFound?.name?.trim() || theaterSnapshot?.personas?.[0]?.name?.trim() || "旅人";
  }, [
    activeSession?.userNameOverride,
    activeSession?.personaId,
    theaterSnapshot?.defaultPersonaId,
    theaterSnapshot?.personas,
  ]);

  const widgetSeedContext = useMemo(
    () =>
      buildWidgetSeedContext({
        statData: activeNodeStatData,
        variables: activeSession?.variables,
        turns: activeSession?.turns ?? [],
        currentPageIndex: activePageIndex,
        personaName: activePersonaName,
        card: activeCard,
      }),
    [
      activeNodeStatData,
      activeSession?.variables,
      activeSession?.turns,
      activePageIndex,
      activePersonaName,
      activeCard,
    ],
  );

  const handleUpdateWidgetStatData = useCallback(
    async (nextStat: Record<string, unknown>, merge: boolean) => {
      if (!activeSession?.id) return;
      try {
        const updated = await theaterApi.updateStatData(activeSession.id, nextStat, {
          nodeId: displayedStageTurn?.id ?? null,
          merge,
        });
        setActiveSession(updated);
      } catch (err) {
        setNotice(`状态变量写回失败：${String(err)}`);
      }
    },
    [activeSession?.id, displayedStageTurn?.id],
  );

  const totalFrontispieceStatusFields = useMemo(
    () => frontispieceStatusBlocks.reduce((acc, b) => acc + b.fields.length, 0),
    [frontispieceStatusBlocks],
  );
  const hasStatusDossierContent =
    frontispieceStatusBlocks.length > 0 || cardHtmlWidgets.statusWidgets.length > 0;
  const showWideFooterStatusBar =
    hasStatusDossierContent && statusDisplayPlacement !== "hidden";

  const effectiveProvider =
    activeSession?.providerOverride || runtimeConfig?.reason_primary?.provider || "";
  const effectiveModel =
    activeSession?.modelOverride || runtimeConfig?.reason_primary?.model || "";
  const isCustomModelOverride = Boolean(
    activeSession?.providerOverride || activeSession?.modelOverride,
  );
  const activeModelProfile = useMemo(
    () =>
      findMatchingModelProfile(
        theaterSnapshot?.modelProfiles,
        effectiveProvider,
        effectiveModel,
      ),
    [theaterSnapshot?.modelProfiles, effectiveProvider, effectiveModel],
  );

  const patchTypography = useCallback(
    (patch: Partial<TheaterTypographyConfig>) => {
      const next = { ...typography, ...patch };
      setTypography(next);
      saveTheaterTypographyConfig(next);
    },
    [typography],
  );

  // Refresh runtimeConfig & modelCatalog when opening the model switcher so any
  // selective `enabled_models` changes saved in Settings take effect immediately.
  useEffect(() => {
    if (!modelMenuOpen) return;
    void Promise.all([
      commandBus.getRuntimeConfig().catch(() => null),
      commandBus.getModelCatalog().catch(() => null),
    ]).then(([cfg, cat]) => {
      if (cfg) setRuntimeConfig(cfg);
      if (cat) setModelCatalog(cat);
    });
  }, [modelMenuOpen]);

  // Build available provider -> models list from RuntimeConfig + ModelCatalog (respecting `enabled_models` allowlist)
  const availableModelGroups = useMemo(() => {
    const groups: Array<{ provider: string; models: string[] }> = [];
    const providerKeys = Object.keys(runtimeConfig?.providers ?? {});
    const allKeys = new Set<string>(
      providerKeys.length > 0 ? providerKeys : Object.keys(modelCatalog?.providers ?? {}),
    );
    for (const prov of allKeys) {
      const provCfg = runtimeConfig?.providers?.[prov];
      const seen = new Set<string>();
      const keepActive: string[] = [];
      if (runtimeConfig?.reason_primary?.provider === prov && runtimeConfig.reason_primary.model) {
        keepActive.push(runtimeConfig.reason_primary.model);
      }
      if (runtimeConfig?.reason_backup?.provider === prov && runtimeConfig.reason_backup.model) {
        keepActive.push(runtimeConfig.reason_backup.model);
      }
      if (activeSession?.providerOverride === prov && activeSession.modelOverride) {
        keepActive.push(activeSession.modelOverride);
      }
      const catModels = filterEnabledProviderModels(
        modelCatalog?.providers?.[prov]?.models ?? [],
        provCfg,
        keepActive,
      );
      for (const m of catModels) {
        if (m.id?.trim()) seen.add(m.id.trim());
      }
      for (const id of provCfg?.enabled_models ?? []) {
        if (id?.trim()) seen.add(id.trim());
      }
      for (const id of keepActive) {
        if (id?.trim()) seen.add(id.trim());
      }
      if (seen.size > 0 || providerKeys.includes(prov)) {
        groups.push({ provider: prov, models: Array.from(seen) });
      }
    }
    return groups;
  }, [runtimeConfig, modelCatalog, activeSession?.providerOverride, activeSession?.modelOverride]);

  // Turn & cumulative session usage ledger
  const currentTurnMetrics: TheaterTurnMetrics | null = useMemo(() => {
    if (displayedStageTurn?.metrics) return displayedStageTurn.metrics;
    for (let i = stagePages.length - 1; i >= 0; i--) {
      if (stagePages[i]?.stageTurn.metrics) return stagePages[i].stageTurn.metrics ?? null;
    }
    return null;
  }, [displayedStageTurn?.metrics, stagePages]);

  const currentTurnModelProfile = useMemo(
    () =>
      currentTurnMetrics
        ? findMatchingModelProfile(
            theaterSnapshot?.modelProfiles,
            currentTurnMetrics.provider,
            currentTurnMetrics.model,
          )
        : activeModelProfile,
    [theaterSnapshot?.modelProfiles, currentTurnMetrics, activeModelProfile],
  );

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
      const prof = findMatchingModelProfile(
        theaterSnapshot?.modelProfiles,
        m.provider,
        m.model,
      );
      const c = resolveTurnCostUsd(m, typography, prof);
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
  }, [stagePages, typography, theaterSnapshot?.modelProfiles]);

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

  sendingRef.current = sending;

  const handleSetCardRenderMode = useCallback(
    async (nextMode: TheaterRenderMode) => {
      if (!activeCard?.id) return;
      const cardId = activeCard.id;
      theaterFoley.playClick("soft");
      setTheaterSnapshot((prev) => {
        if (!prev) return prev;
        const nextPrefs = { ...(prev.cardRenderModePrefs ?? {}) };
        if (nextMode === "auto") {
          delete nextPrefs[cardId];
        } else {
          nextPrefs[cardId] = nextMode;
        }
        return { ...prev, cardRenderModePrefs: nextPrefs };
      });
      try {
        const res = await theaterApi.setCardRenderMode(cardId, nextMode);
        setTheaterSnapshot((prev) =>
          prev ? { ...prev, cardRenderModePrefs: res.cardRenderModePrefs } : prev,
        );
        showNotice(
          nextMode === "grimoire"
            ? "已为当前角色卡切换为「书卷视图」（纯羊皮纸排版，零沙盒开销）"
            : nextMode === "tavern_compat"
              ? "已为当前角色卡切换为「酒馆原版」兼容渲染"
              : `已恢复自动识别（当前：${autoDetectedTavernFrontend ? "酒馆原版" : "书卷视图"}）`,
        );
      } catch (err) {
        showNotice(`切换渲染视图失败：${String(err)}`);
        void refreshTheaterCatalog();
      }
    },
    [activeCard?.id, autoDetectedTavernFrontend, refreshTheaterCatalog, showNotice],
  );
  const currentBeatProse =
    parsedRevealedBeats[parsedRevealedBeats.length - 1]?.extracted.prose ?? "";

  // Flush debounced Theater catalog writes & purge elaina-sandbox proxy LRU cache
  // when Theater backgrounds (`visibilitychange`) or unmounts (desktop close / mobile OS pause).
  useEffect(() => {
    const onVisibility = () => {
      if (document.visibilityState === "hidden") {
        void theaterApi.flushCatalog().catch(() => {});
        void purgeSandboxProxyCache();
      }
    };
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      document.removeEventListener("visibilitychange", onVisibility);
      void theaterApi.flushCatalog().catch(() => {});
      void purgeSandboxProxyCache();
    };
  }, []);

  useEffect(() => {
    if (
      isViewingHistory ||
      !currentBeat ||
      currentBeatProse.length === 0 ||
      (effectiveRenderPipeline === "tavern_compat" && !isLiveStreamingTurn)
    ) {
      setBeatRevealDone(true);
    } else if (
      !isLiveStreamingTurn &&
      !(displayedStageTurn?.id && streamedTurnIdRef.current === displayedStageTurn.id)
    ) {
      setBeatRevealDone(false);
    }
  }, [
    isViewingHistory,
    currentBeat?.sequence,
    displayedStageTurn?.id,
    isLiveStreamingTurn,
    effectiveRenderPipeline,
    currentBeatProse.length,
  ]);

  useLayoutEffect(() => {
    const el = manuscriptScrollRef.current;
    if (!el) return;
    const pageKey = `${activeSession?.id ?? ""}:${isViewingHistory ? "H" : "L"}:${activePageIndex}:${displayedStageTurn?.id ?? ""}`;

    if (isLiveStreamingTurn) {
      wasLiveStreamingRef.current = true;
      streamedTurnIdRef.current = displayedStageTurn?.id ?? null;
      lastScrolledPageKeyRef.current = pageKey;
      lastScrolledBeatRef.current = clampedBeatIndex;
      if (isUserNearBottomRef.current) {
        el.scrollTop = el.scrollHeight;
        lastKnownScrollTopRef.current = el.scrollTop;
      }
      return;
    }

    // Synchronously preserve reader's exact scroll position when live streaming hands off
    // to the persisted turn (before browser paint so there is zero flash or jump to top).
    if (wasLiveStreamingRef.current && !isViewingHistory) {
      wasLiveStreamingRef.current = false;
      lastScrolledPageKeyRef.current = pageKey;
      lastScrolledBeatRef.current = clampedBeatIndex;
      if (isUserNearBottomRef.current) {
        el.scrollTop = el.scrollHeight;
        lastKnownScrollTopRef.current = el.scrollTop;
        requestAnimationFrame(() => {
          const node = manuscriptScrollRef.current;
          if (node && isUserNearBottomRef.current) {
            node.scrollTop = node.scrollHeight;
            lastKnownScrollTopRef.current = node.scrollTop;
          }
        });
      } else {
        el.scrollTop = lastKnownScrollTopRef.current;
      }
      return;
    }
    wasLiveStreamingRef.current = false;

    const pageChanged = lastScrolledPageKeyRef.current !== pageKey;
    const beatChanged = lastScrolledBeatRef.current !== clampedBeatIndex;
    lastScrolledPageKeyRef.current = pageKey;
    lastScrolledBeatRef.current = clampedBeatIndex;

    const justFinishedThisStream =
      !isViewingHistory &&
      Boolean(displayedStageTurn?.id && displayedStageTurn.id === streamedTurnIdRef.current);

    if (pageChanged && !justFinishedThisStream && (isViewingHistory || clampedBeatIndex === 0)) {
      el.scrollTop = 0;
      lastKnownScrollTopRef.current = 0;
      isUserNearBottomRef.current = true;
    } else if (!isViewingHistory && beatChanged && clampedBeatIndex > 0) {
      el.scrollTo({ top: el.scrollHeight, behavior: "smooth" });
    }
  }, [
    activeSession?.id,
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
      if (totalPages <= 1 || sending) return;
      const el = manuscriptScrollRef.current;
      if (!el) return;

      const now = performance.now();

      // Deliberate Alt + Wheel shortcut always flips pages cleanly without fighting reading scroll.
      if (e.altKey) {
        if (Math.abs(e.deltaY) < 30 || now - lastWheelFlipAtRef.current < 420) return;
        if (e.deltaY < 0 && activePageIndex > 0) {
          e.preventDefault();
          lastWheelFlipAtRef.current = now;
          flipToPreviousPage();
        } else if (e.deltaY > 0 && activePageIndex < totalPages - 1) {
          e.preventDefault();
          lastWheelFlipAtRef.current = now;
          flipToNextPage();
        }
        return;
      }

      // By default, bare wheel scrolling never flips pages so long-text reading never misfires.
      if (!typography.wheelPageFlip) return;

      const atTop = el.scrollTop <= 2;
      const atBottom = el.scrollTop + el.clientHeight >= el.scrollHeight - 2;
      const wantsPrev = e.deltaY < 0 && atTop && activePageIndex > 0;
      const wantsNext = e.deltaY > 0 && atBottom && activePageIndex < totalPages - 1;

      if (!wantsPrev && !wantsNext) {
        wheelAccumRef.current = 0;
        lastInnerScrollAtRef.current = now;
        return;
      }

      // Edge-dwell lock: ignore residual momentum immediately after reaching the top/bottom edge.
      if (now - lastInnerScrollAtRef.current < 500 || now - lastWheelFlipAtRef.current < 850) {
        wheelAccumRef.current = 0;
        return;
      }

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
      }, 320);

      if (wheelAccumRef.current <= -360 && wantsPrev) {
        wheelAccumRef.current = 0;
        lastWheelFlipAtRef.current = now;
        flipToPreviousPage();
      } else if (wheelAccumRef.current >= 360 && wantsNext) {
        wheelAccumRef.current = 0;
        lastWheelFlipAtRef.current = now;
        flipToNextPage();
      }
    },
    [totalPages, sending, activePageIndex, typography.wheelPageFlip, flipToPreviousPage, flipToNextPage],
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
        else if (wideWidgetModalOpen) setWideWidgetModalOpen(false);
        else if (cgOverlayPath) setCgOverlayPath(null);
        else if (notesOpen) setNotesOpen(false);
        else if (backlogOpen) setBacklogOpen(false);
        else if (drawerOpen) setDrawerOpen(false);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [advanceBeat, flipToPreviousPage, flipToNextPage, editingNodeId, wideWidgetModalOpen, cgOverlayPath, notesOpen, backlogOpen, drawerOpen]);

  const handleSelectSession = useCallback(async (sessionId: string) => {
    setConfirmDeleteSessionId(null);
    setRenamingSessionId(null);
    if (activeSession?.id === sessionId) {
      setDrawerOpen(false);
      return;
    }
    try {
      const loaded = await theaterApi.getSession(sessionId);
      setStreamingTurn(null);
      setLiveAtmosphere(null);
      setActiveSession(loaded);
      setViewingPageIndex(restoreSavedPageIndex(loaded));
      setBeatIndex(0);
      setDrawerOpen(false);
      triggerPageFlip("chapter", true);
    } catch (err) {
      showNotice(`翻阅篇章失败：${String(err)}`);
    }
  }, [activeSession?.id, showNotice, triggerPageFlip]);

  const handleRenameSession = useCallback(
    async (sessionId: string) => {
      const nextTitle = renameSessionDraft.trim();
      if (!nextTitle) {
        showNotice("篇章标题不能为空");
        return;
      }
      try {
        theaterFoley.playClick("soft");
        const updated = await theaterApi.updateSettings(sessionId, { title: nextTitle });
        if (activeSession?.id === sessionId) {
          setActiveSession(updated);
        }
        await refreshTheaterCatalog();
        setRenamingSessionId(null);
        showNotice("已更新篇章标题");
      } catch (err) {
        showNotice(`重命名失败：${String(err)}`);
      }
    },
    [renameSessionDraft, activeSession?.id, refreshTheaterCatalog, showNotice],
  );

  const handleCreateSessionForCard = useCallback(
    async (cardId: string) => {
      if (sending) return;
      const selectedGreetingIdx = greetingSelections[cardId] ?? 0;
      try {
        const created = await theaterApi.createSession(
          cardId,
          undefined,
          selectedGreetingIdx > 0 ? selectedGreetingIdx : undefined,
        );
        setStreamingTurn(null);
        setLiveAtmosphere(null);
        setActiveSession(created);
        setViewingPageIndex(null);
        setBeatIndex(0);
        const state = await theaterApi.getState();
        setTheaterSnapshot(state);
        setCards(state.cards);
        setSessions(state.sessions);
        setExpandedCardIds((prev) => ({ ...prev, [cardId]: true }));
        setDrawerOpen(false);
        triggerPageFlip("chapter", true);
      } catch (err) {
        showNotice(`新开篇章失败：${String(err)}`);
      }
    },
    [sending, greetingSelections, triggerPageFlip, showNotice],
  );

  // Unified Card -> Sessions bookcase grouping (sorted by active card first, then recent activity)
  const bookcaseData = useMemo(() => {
    const byCard = new Map<string, TheaterSessionSummary[]>();
    for (const s of sessions) {
      const list = byCard.get(s.cardId) ?? [];
      list.push(s);
      byCard.set(s.cardId, list);
    }
    for (const list of byCard.values()) {
      list.sort((a, b) => Date.parse(b.updatedAt || "") - Date.parse(a.updatedAt || ""));
    }

    const q = drawerSearch.trim().toLowerCase();
    const cardIds = new Set(cards.map((c) => c.id));
    const entries = cards
      .map((card) => {
        const cardSessions = byCard.get(card.id) ?? [];
        const latestUpdatedAt = cardSessions[0]?.updatedAt ?? "";
        const isCurrentCard = activeSession?.cardId === card.id;
        return { card, sessions: cardSessions, latestUpdatedAt, isCurrentCard };
      })
      .filter(({ card, sessions: cardSessions }) => {
        if (!q) return true;
        if (card.name.toLowerCase().includes(q)) return true;
        if (card.tags?.some((t) => t.toLowerCase().includes(q))) return true;
        return cardSessions.some((s) => s.title.toLowerCase().includes(q));
      });

    entries.sort((a, b) => {
      if (a.isCurrentCard !== b.isCurrentCard) return a.isCurrentCard ? -1 : 1;
      const ta = Date.parse(a.latestUpdatedAt || "") || 0;
      const tb = Date.parse(b.latestUpdatedAt || "") || 0;
      if (tb !== ta) return tb - ta;
      return b.sessions.length - a.sessions.length;
    });

    const orphanedSessions = sessions
      .filter((s) => !cardIds.has(s.cardId))
      .filter((s) => !q || s.title.toLowerCase().includes(q))
      .sort((a, b) => Date.parse(b.updatedAt || "") - Date.parse(a.updatedAt || ""));

    return { entries, orphanedSessions };
  }, [cards, sessions, drawerSearch, activeSession?.cardId]);

  const handleDeleteSession = useCallback(
    async (sessionId: string) => {
      if (sending) return;
      try {
        theaterFoley.playClick("soft");
        await theaterApi.deleteSession(sessionId);
        setConfirmDeleteSessionId(null);
        const state = await theaterApi.getState();
        setTheaterSnapshot(state);
        setCards(state.cards);
        setSessions(state.sessions);
        if (activeSession?.id === sessionId) {
          stopAudioAndLease();
          setStreamingTurn(null);
          setLiveAtmosphere(null);
          setViewingPageIndex(null);
          setBeatIndex(0);
          if (state.sessions.length > 0) {
            const next = await theaterApi.getSession(state.sessions[0].id);
            setActiveSession(next);
          } else if (state.cards.length > 0) {
            const created = await theaterApi.createSession(state.cards[0].id);
            setActiveSession(created);
            const refreshed = await theaterApi.getState();
            setTheaterSnapshot(refreshed);
            setSessions(refreshed.sessions);
          } else {
            setActiveSession(null);
          }
        }
        showNotice("已删除篇章存档");
      } catch (err) {
        showNotice(`删除篇章失败：${String(err)}`);
      }
    },
    [sending, activeSession?.id, stopAudioAndLease, showNotice],
  );

  const handleDeleteCard = useCallback(
    async (cardId: string) => {
      if (sending) return;
      try {
        theaterFoley.playClick("soft");
        await theaterApi.deleteCard(cardId);
        setConfirmDeleteCardId(null);
        if (editingVoiceCardId === cardId) setEditingVoiceCardId(null);
        const state = await theaterApi.getState();
        setTheaterSnapshot(state);
        setCards(state.cards);
        setSessions(state.sessions);
        showNotice("已移除该角色卡（已有篇章存档不受影响）");
      } catch (err) {
        showNotice(`删除角色卡失败：${String(err)}`);
      }
    },
    [sending, editingVoiceCardId, showNotice],
  );

  const handleSend = useCallback(async (contentRaw: string) => {
    if (!activeSession || sendingRef.current || sending) return;
    const content = contentRaw.trim();
    if (!content) return;
    const armedGuide = guidedNote.trim();
    // If browsing an older page, sending naturally spawns a new branch child right under that page!
    const branchParentId = isViewingHistory ? currentStoryNode?.id : undefined;
    sendingRef.current = true;
    activeStreamTurnIdRef.current = null;
    setViewingPageIndex(null);
    setPendingUserPrompt(content);
    setPendingNewPage(true);
    setDirectorPopoverOpen(false);
    if (armedGuide) {
      setGuidedNote("");
    }
    setSending(true);
    broadcastTheaterHostEvent("generation_started", { sessionId: activeSession.id });
    try {
      const res = await theaterApi.sendTurn(
        activeSession.id,
        content,
        branchParentId,
        armedGuide || undefined,
      );
      // Commit streaming->persisted handoff + sending=false in ONE synchronous React batch
      // before refreshing the sidebar catalog so `isWaitingFirstStreamBeat` never flashes true
      // and never unmounts/resets the manuscript scroll position.
      sendingRef.current = false;
      activeStreamTurnIdRef.current = null;
      setStreamingTurn(null);
      setActiveSession(res.session);
      setViewingPageIndex(null);
      setBeatIndex(0);
      setPendingUserPrompt(null);
      setPendingNewPage(false);
      setSending(false);
      broadcastTheaterHostEvent("message_received", {
        sessionId: res.session.id,
        turnId: res.latestTurn?.id ?? null,
      });
      broadcastTheaterHostEvent("generation_ended", { sessionId: res.session.id });
      setSessions((prev) => upsertSessionSummaryLocal(prev, res.session));
      if (res.streamWarning) {
        showNotice(`流式输出中断（已保留已生成正文，可点「续写」补完）：${res.streamWarning}`);
      } else if (res.loreMatched > 0) {
        showNotice(`世界书命中 ${res.loreMatched} 条设定`);
      }
    } catch (err) {
      sendingRef.current = false;
      setStreamingTurn(null);
      setPendingUserPrompt(null);
      setPendingNewPage(false);
      setSending(false);
      broadcastTheaterHostEvent("generation_ended", { sessionId: activeSession.id, error: true });
      setRestoreComposerDraft({ id: Date.now(), text: content });
      if (armedGuide) {
        setGuidedNote(armedGuide);
      }
      showNotice(`推进篇章失败（已保留原文至输入框）：${String(err)}`);
    }
  }, [activeSession, sending, isViewingHistory, currentStoryNode?.id, guidedNote, showNotice]);

  const handleImpersonate = useCallback(async () => {
    if (!activeSession || sending || impersonating) return;
    setImpersonating(true);
    try {
      const res = await theaterApi.impersonate(activeSession.id, guidedNote.trim() || null);
      setRestoreComposerDraft({ id: Date.now(), text: res.draft });
      setDirectorPopoverOpen(false);
      theaterFoley.playClick("brass");
      showNotice("已代写玩家发言填入输入框，可调整后落墨封缄");
    } catch (err) {
      showNotice(`替我发言生成失败：${String(err)}`);
    } finally {
      setImpersonating(false);
    }
  }, [activeSession, sending, impersonating, guidedNote, showNotice]);

  const handleWidgetSetMessage = useCallback(
    async (messageId: number, message: string, swipeId?: number) => {
      if (!activeSession || !message.trim()) return;
      const targetTurn =
        activeSession.turns[messageId]?.role === "stage"
          ? activeSession.turns[messageId]
          : stagePages[messageId]?.stageTurn ?? stagePages[0]?.stageTurn;
      if (!targetTurn?.id) return;
      try {
        const updated = await theaterApi.editNode(activeSession.id, targetTurn.id, {
          displayText: message,
          ...(swipeId !== undefined ? { greetingIndex: swipeId } : {}),
        });
        setActiveSession(updated);
        setBeatIndex(0);
        setSessions((prev) => upsertSessionSummaryLocal(prev, updated));
        theaterFoley.playPageTurn("forward");
        showNotice(
          swipeId !== undefined ? `已切换至开场白 ${swipeId + 1}` : "已同步更新本页内容",
        );
      } catch (err) {
        showNotice(`切换开局失败：${String(err)}`);
      }
    },
    [activeSession, stagePages, showNotice],
  );

  const handleWidgetCreateMessages = useCallback(
    (messages: Array<{ role: "user" | "assistant"; message: string }>) => {
      const firstUser = messages.find((m) => m.role === "user" && m.message.trim());
      if (firstUser) {
        recentWidgetSendAtRef.current = Date.now();
        void handleSend(firstUser.message);
      }
    },
    [handleSend],
  );

  const handleWidgetSendText = useCallback(
    (txt: string) => {
      const trimmed = txt.trim();
      if (!trimmed) return;
      // Ignore follow-up `/trigger` ("继续") fired immediately after `createChatMessages`
      // by opening-card widgets, which would otherwise attempt a duplicate turn.
      if (
        (trimmed === "继续" || sendingRef.current) &&
        Date.now() - recentWidgetSendAtRef.current < 3000
      ) {
        return;
      }
      void handleSend(trimmed);
    },
    [handleSend],
  );

  const handleUpdateMemoryTables = useCallback(
    async (opts: {
      tables?: TheaterMemoryTable[];
      enabled?: boolean;
      autoExtract?: boolean;
      updateMode?: "sidecar" | "inline" | "manual";
      initDefault?: boolean;
    }) => {
      if (!activeSession) return;
      setSavingMemoryTables(true);
      try {
        const updated = await theaterApi.updateMemoryTables(activeSession.id, opts);
        setActiveSession(updated);
      } catch (err) {
        showNotice(`更新记忆表册失败：${String(err)}`);
      } finally {
        setSavingMemoryTables(false);
      }
    },
    [activeSession, showNotice],
  );

  const handleRefreshMemoryTables = useCallback(async () => {
    if (!activeSession || refreshingMemoryTables) return;
    setRefreshingMemoryTables(true);
    try {
      const res = await theaterApi.refreshMemoryTables(activeSession.id);
      setActiveSession(res.session);
      theaterFoley.playWaxSeal();
      showNotice(
        res.appliedOps > 0
          ? `AI 已梳理近期剧情并更新 ${res.appliedOps} 条记忆表项`
          : "AI 已核对近期剧情，当前记忆表册无需改动",
      );
    } catch (err) {
      showNotice(`AI 梳理填表失败：${String(err)}`);
    } finally {
      setRefreshingMemoryTables(false);
    }
  }, [activeSession, refreshingMemoryTables, showNotice]);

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
    if (!activeSession || !currentStoryNode || sendingRef.current || sending) return;
    theaterFoley.playPageTurn("forward");
    sendingRef.current = true;
    activeStreamTurnIdRef.current = null;
    setPendingUserPrompt(currentStoryNode.userInput ?? null);
    setPendingNewPage(false);
    setSending(true);
    setEditingNodeId(null);
    broadcastTheaterHostEvent("generation_started", { sessionId: activeSession.id });
    try {
      const res = await theaterApi.regenerateNode(activeSession.id, currentStoryNode.id);
      sendingRef.current = false;
      setStreamingTurn(null);
      setActiveSession(res.session);
      setViewingPageIndex(null);
      setBeatIndex(0);
      setPendingUserPrompt(null);
      setPendingNewPage(false);
      setSending(false);
      broadcastTheaterHostEvent("message_received", {
        sessionId: res.session.id,
        turnId: res.latestTurn?.id ?? null,
      });
      broadcastTheaterHostEvent("generation_ended", { sessionId: res.session.id });
      setSessions((prev) => upsertSessionSummaryLocal(prev, res.session));
      if (res.streamWarning) {
        showNotice(`重演流式中断（已保留已生成内容）：${res.streamWarning}`);
      } else {
        showNotice("已生成新版草稿（原稿保留在分支树中）");
      }
    } catch (err) {
      sendingRef.current = false;
      setStreamingTurn(null);
      setPendingUserPrompt(null);
      setPendingNewPage(false);
      broadcastTheaterHostEvent("generation_ended", { sessionId: activeSession.id, error: true });
      setSending(false);
      showNotice(`重演失败：${String(err)}`);
    }
  }, [activeSession, currentStoryNode, sending, showNotice]);

  useEffect(() => {
    if (!activeSession) return;
    setNoteAuthorDraft(activeSession.authorNote ?? "");
    setNoteDepthDraft(
      typeof activeSession.authorNoteDepth === "number" ? activeSession.authorNoteDepth : 4,
    );
    setNoteRoleDraft(activeSession.authorNoteRole ?? "system");
    setNoteSummaryDraft(activeSession.storySummary ?? "");
    setNotePersonaDraft(activeSession.personaId ?? "");
    setNoteUserNameOverrideDraft(activeSession.userNameOverride ?? "");
    setCompactionDraft({
      pruneOldStatusBlocks: activeSession.compaction?.pruneOldStatusBlocks ?? true,
      keepRecentStatusTurns: activeSession.compaction?.keepRecentStatusTurns ?? 2,
      keepRecentRawChapters: activeSession.compaction?.keepRecentRawChapters ?? 6,
      archiveBatchSize: activeSession.compaction?.archiveBatchSize ?? 10,
      summaryProvider: activeSession.compaction?.summaryProvider ?? null,
      summaryModel: activeSession.compaction?.summaryModel ?? null,
      autoArchiveEnabled: activeSession.compaction?.autoArchiveEnabled ?? false,
      autoConsolidateThreshold: activeSession.compaction?.autoConsolidateThreshold ?? 4,
      historyRagEnabled: activeSession.compaction?.historyRagEnabled ?? true,
      customSummaryPrompt: activeSession.compaction?.customSummaryPrompt ?? null,
    });
    setEditingChronicleId(null);
  }, [
    activeSession?.id,
    activeSession?.authorNote,
    activeSession?.authorNoteDepth,
    activeSession?.authorNoteRole,
    activeSession?.storySummary,
    activeSession?.personaId,
    activeSession?.userNameOverride,
    activeSession?.compaction,
  ]);

  const branchChronicleStats = useMemo(() => {
    const pathNodeIds = stagePages.map((p) => p.stageTurn.id);
    const pathNodeSet = new Set(pathNodeIds);
    const lastNodeId = pathNodeIds[pathNodeIds.length - 1] ?? null;
    const all = activeSession?.chronicles ?? [];
    const onBranch = all
      .filter(
        (c) =>
          c.coveredNodeIds.length === 0 ||
          c.coveredNodeIds.every((nid) => pathNodeSet.has(nid)),
      )
      .sort((a, b) => {
        const ra = a.tier === "grand" ? 0 : 1;
        const rb = b.tier === "grand" ? 0 : 1;
        if (ra !== rb) return ra - rb;
        return a.startChapter - b.startChapter;
      });
    const hiddenIds = new Set<string>();
    for (const c of onBranch) {
      if (!c.enabled || !c.hideCoveredTurns) continue;
      for (const nid of c.coveredNodeIds) {
        if (nid !== lastNodeId) hiddenIds.add(nid);
      }
    }
    const unarchivedCount = pathNodeIds.filter((id) => !hiddenIds.has(id)).length;
    const keepRecent = Math.max(1, compactionDraft.keepRecentRawChapters || 6);
    const batchSize = Math.max(2, compactionDraft.archiveBatchSize || 10);
    const eligibleCount = Math.max(0, unarchivedCount - keepRecent);
    const nextBatchCount = Math.min(eligibleCount, batchSize);
    const activeSmallCount = onBranch.filter((c) => c.enabled && c.tier === "small").length;
    const archiveRecommended = unarchivedCount >= keepRecent + batchSize;
    return {
      onBranch,
      hiddenCount: hiddenIds.size,
      unarchivedCount,
      eligibleCount,
      nextBatchCount,
      activeSmallCount,
      archiveRecommended,
    };
  }, [stagePages, activeSession?.chronicles, compactionDraft.keepRecentRawChapters, compactionDraft.archiveBatchSize]);

  const handleSaveStoryNotes = useCallback(async () => {
    if (!activeSession || savingNotes) return;
    setSavingNotes(true);
    try {
      const updated = await theaterApi.updateSettings(activeSession.id, {
        personaId: notePersonaDraft.trim() ? notePersonaDraft.trim() : null,
        userNameOverride: noteUserNameOverrideDraft.trim()
          ? noteUserNameOverrideDraft.trim()
          : null,
        authorNote: noteAuthorDraft,
        authorNoteDepth: Math.max(0, Math.min(24, Math.round(noteDepthDraft || 0))),
        authorNoteRole: noteRoleDraft,
        storySummary: noteSummaryDraft,
        compaction: compactionDraft,
      });
      theaterFoley.playWaxSeal();
      setActiveSession(updated);
      await refreshTheaterCatalog();
      showNotice("已保存本篇人设、作者注与压缩策略");
    } catch (err) {
      showNotice(`保存剧情备忘失败：${String(err)}`);
    } finally {
      setSavingNotes(false);
    }
  }, [
    activeSession,
    savingNotes,
    notePersonaDraft,
    noteUserNameOverrideDraft,
    noteAuthorDraft,
    noteDepthDraft,
    noteRoleDraft,
    noteSummaryDraft,
    compactionDraft,
    refreshTheaterCatalog,
    showNotice,
  ]);

  const handleArchiveBatch = useCallback(async () => {
    if (!activeSession || archivingBatch || sending) return;
    setArchivingBatch(true);
    try {
      // Persist any edited compaction strategy (e.g. dedicated summary model) first
      await theaterApi.updateSettings(activeSession.id, { compaction: compactionDraft });
      const res = await theaterApi.archiveBatch(activeSession.id, {
        batchSize: compactionDraft.archiveBatchSize,
        keepRecent: compactionDraft.keepRecentRawChapters,
      });
      theaterFoley.playWaxSeal();
      setActiveSession(res.session);
      showNotice(`已归档「${res.entry.title}」并隐藏对应旧幕原文`);
    } catch (err) {
      showNotice(`批量归档失败：${String(err)}`);
    } finally {
      setArchivingBatch(false);
    }
  }, [activeSession, archivingBatch, sending, compactionDraft, showNotice]);

  const handleConsolidateChronicles = useCallback(async () => {
    if (!activeSession || consolidatingChronicles || sending) return;
    setConsolidatingChronicles(true);
    try {
      await theaterApi.updateSettings(activeSession.id, { compaction: compactionDraft });
      const res = await theaterApi.consolidateChronicles(activeSession.id);
      theaterFoley.playWaxSeal();
      setActiveSession(res.session);
      showNotice(`已将 ${res.replacedCount} 条小总结合成为「${res.entry.title}」`);
    } catch (err) {
      showNotice(`合并大总结失败：${String(err)}`);
    } finally {
      setConsolidatingChronicles(false);
    }
  }, [activeSession, consolidatingChronicles, sending, compactionDraft, showNotice]);

  const handleToggleChronicleHide = useCallback(
    async (entry: TheaterChronicleEntry) => {
      if (!activeSession) return;
      try {
        const updated = await theaterApi.updateChronicle(activeSession.id, entry.id, {
          hideCoveredTurns: !entry.hideCoveredTurns,
        });
        setActiveSession(updated);
        showNotice(
          !entry.hideCoveredTurns
            ? `已隐藏「${entry.title}」覆盖的旧幕原文`
            : `已恢复「${entry.title}」覆盖的旧幕原文进入上下文`,
        );
      } catch (err) {
        showNotice(`更新卷宗状态失败：${String(err)}`);
      }
    },
    [activeSession, showNotice],
  );

  const handleSaveChronicleEdit = useCallback(async () => {
    if (!activeSession || !editingChronicleId) return;
    try {
      const updated = await theaterApi.updateChronicle(activeSession.id, editingChronicleId, {
        title: editingChronicleTitle,
        content: editingChronicleContent,
      });
      theaterFoley.playWaxSeal();
      setActiveSession(updated);
      setEditingChronicleId(null);
      showNotice("已保存卷宗修订");
    } catch (err) {
      showNotice(`保存卷宗失败：${String(err)}`);
    }
  }, [activeSession, editingChronicleId, editingChronicleTitle, editingChronicleContent, showNotice]);

  const handleDeleteChronicle = useCallback(
    async (entry: TheaterChronicleEntry) => {
      if (!activeSession) return;
      try {
        const updated = await theaterApi.deleteChronicle(activeSession.id, entry.id);
        setActiveSession(updated);
        if (editingChronicleId === entry.id) setEditingChronicleId(null);
        showNotice(`已移除「${entry.title}」（对应旧幕原文已恢复可见）`);
      } catch (err) {
        showNotice(`移除卷宗失败：${String(err)}`);
      }
    },
    [activeSession, editingChronicleId, showNotice],
  );

  const handlePromoteChronicle = useCallback(
    async (entry: TheaterChronicleEntry) => {
      if (!activeSession) return;
      try {
        const res = await theaterApi.promoteChronicleToWorldbook(activeSession.id, entry.id);
        theaterFoley.playWaxSeal();
        setActiveSession(res.session);
        await refreshTheaterCatalog();
        showNotice(`已将「${entry.title}」固化至世界书《${res.worldbook.name}》`);
      } catch (err) {
        showNotice(`固化至世界书失败：${String(err)}`);
      }
    },
    [activeSession, refreshTheaterCatalog, showNotice],
  );

  const handleSummarizeCurrentSession = useCallback(async () => {
    if (!activeSession || summarizingSession || sending) return;
    theaterFoley.playClick("brass");
    setSummarizingSession(true);
    try {
      const res = await theaterApi.summarizeSession(activeSession.id);
      setActiveSession(res.session);
      setNoteSummaryDraft(res.summary);
      showNotice("已由 AI 提炼并更新本篇前情提要");
    } catch (err) {
      showNotice(`提炼前情提要失败：${String(err)}`);
    } finally {
      setSummarizingSession(false);
    }
  }, [activeSession, summarizingSession, sending, showNotice]);

  const handleContinueCurrentPage = useCallback(async () => {
    if (!activeSession || !currentStoryNode || sendingRef.current || sending) return;
    theaterFoley.playClick("soft");
    sendingRef.current = true;
    activeStreamTurnIdRef.current = null;
    setPendingUserPrompt(currentStoryNode.userInput ?? null);
    setPendingNewPage(false);
    setSending(true);
    setEditingNodeId(null);
    broadcastTheaterHostEvent("generation_started", { sessionId: activeSession.id });
    // Pre-seed streamingTurn with existing page content so the reader watches seamless append
    setStreamingTurn({
      ...currentStoryNode.stageTurn,
      beats: currentStoryNode.stageTurn.beats,
    });
    try {
      const res = await theaterApi.continueNode(activeSession.id, currentStoryNode.id);
      sendingRef.current = false;
      setStreamingTurn(null);
      setActiveSession(res.session);
      setPendingUserPrompt(null);
      setPendingNewPage(false);
      setSending(false);
      broadcastTheaterHostEvent("message_received", {
        sessionId: res.session.id,
        turnId: res.latestTurn?.id ?? null,
      });
      broadcastTheaterHostEvent("generation_ended", { sessionId: res.session.id });
      setSessions((prev) => upsertSessionSummaryLocal(prev, res.session));
      if (res.streamWarning) {
        showNotice(`续写流式中断（已保留新增内容）：${res.streamWarning}`);
      } else {
        showNotice("已原地续写并补全本页手稿");
      }
    } catch (err) {
      sendingRef.current = false;
      setStreamingTurn(null);
      setPendingUserPrompt(null);
      setPendingNewPage(false);
      setSending(false);
      broadcastTheaterHostEvent("generation_ended", { sessionId: activeSession.id, error: true });
      showNotice(`续写失败：${String(err)}`);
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

  const handleBranchTreeSelect = useCallback(
    (nodeId: string, followLatest: boolean) => {
      void handleSelectTreeNode(nodeId, followLatest);
      if (!followLatest) setBacklogOpen(false);
    },
    [handleSelectTreeNode],
  );

  const handleBranchTreeDelete = useCallback(
    (nodeId: string) => {
      void handleDeleteTreeNode(nodeId);
    },
    [handleDeleteTreeNode],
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

  const compatibleDrawingProviders = useMemo(() => {
    const allowed = new Set(["openai_chat", "openai_responses", "gemini", "vertex_ai"]);
    const entries: Array<{
      name: string;
      apiType: string;
      protocolLabel: string;
      models: Array<{ id: string; isImage: boolean }>;
    }> = [];
    for (const [provName, provCfg] of Object.entries(runtimeConfig?.providers ?? {})) {
      const apiType = provCfg.api_type ?? "openai_chat";
      if (!allowed.has(apiType)) continue;
      const protocolLabel =
        apiType === "vertex_ai"
          ? "Vertex AI 原生"
          : apiType === "gemini"
            ? "Gemini 原生"
            : apiType === "openai_responses"
              ? "OpenAI Responses"
              : "OpenAI 兼容";
      const rawCat = modelCatalog?.providers?.[provName]?.models ?? [];
      const seen = new Map<string, boolean>();
      for (const m of rawCat) {
        if (!m.id?.trim()) continue;
        const isImage =
          (m.capabilities ?? []).includes("capability.image_generation") ||
          /image|imagen|dall-e|flux|sdxl|seedream|kontext/i.test(m.id);
        seen.set(m.id.trim(), isImage);
      }
      if (runtimeConfig?.image_primary?.provider === provName && runtimeConfig.image_primary.model) {
        if (!seen.has(runtimeConfig.image_primary.model)) {
          seen.set(runtimeConfig.image_primary.model, true);
        }
      }
      if (drawingDraft.provider === provName && drawingDraft.model) {
        if (!seen.has(drawingDraft.model)) {
          seen.set(drawingDraft.model, true);
        }
      }
      const sorted = Array.from(seen.entries())
        .map(([id, isImage]) => ({ id, isImage }))
        .sort((a, b) => Number(b.isImage) - Number(a.isImage) || a.id.localeCompare(b.id));
      entries.push({ name: provName, apiType, protocolLabel, models: sorted });
    }
    return entries;
  }, [runtimeConfig, modelCatalog, drawingDraft.provider, drawingDraft.model]);

  useEffect(() => {
    if (!activeSession) return;
    const d = activeSession.drawing;
    setDrawingDraft({
      provider: d?.provider ?? null,
      model: d?.model ?? null,
      size: d?.size ?? "1536x1024",
      quality: d?.quality ?? "auto",
      stylePrefix: d?.stylePrefix ?? "",
      distillPromptWithLlm: d?.distillPromptWithLlm ?? true,
      useCardReference: d?.useCardReference ?? true,
      autoBackdrop: d?.autoBackdrop ?? false,
    });
  }, [activeSession?.id, activeSession?.drawing]);

  const handleDraftCgPrompt = useCallback(
    async (explicitTurnId?: string) => {
      const targetTurnId = explicitTurnId ?? (displayedStageTurn ?? latestStageTurn)?.id;
      if (!activeSession || !targetTurnId || cgDraftingPrompt) return;
      setCgDraftingPrompt(true);
      try {
        const res = await theaterApi.draftCgPrompt(activeSession.id, targetTurnId);
        setCgPromptDraft(res.prompt);
        setCgPromptTurnId(targetTurnId);
        setCgPromptUsedLlm(res.usedLlm);
      } catch (err) {
        showNotice(`提炼画面描述失败：${String(err)}`);
      } finally {
        setCgDraftingPrompt(false);
      }
    },
    [activeSession, displayedStageTurn, latestStageTurn, cgDraftingPrompt, showNotice],
  );

  const handleOpenCgStudio = useCallback(async () => {
    const targetTurn = displayedStageTurn ?? latestStageTurn;
    if (!activeSession || !targetTurn) return;
    theaterFoley.playClick("brass");
    setToolkitMenuOpen(false);
    setCgStudioOpen(true);
    // Refresh runtime config & model catalog so newly added providers/models appear immediately
    void Promise.all([
      commandBus.getRuntimeConfig().catch(() => null),
      commandBus.getModelCatalog().catch(() => null),
    ]).then(([cfg, cat]) => {
      if (cfg) setRuntimeConfig(cfg);
      if (cat) setModelCatalog(cat);
    });
    if (cgPromptTurnId !== targetTurn.id || !cgPromptDraft.trim()) {
      void handleDraftCgPrompt(targetTurn.id);
    }
  }, [activeSession, displayedStageTurn, latestStageTurn, cgPromptTurnId, cgPromptDraft, handleDraftCgPrompt]);

  const handleSaveDrawingConfig = useCallback(
    async (silent = false) => {
      if (!activeSession || savingDrawingCfg) return;
      setSavingDrawingCfg(true);
      try {
        const updated = await theaterApi.updateSettings(activeSession.id, {
          drawing: drawingDraft,
        });
        setActiveSession(updated);
        if (!silent) {
          theaterFoley.playWaxSeal();
          showNotice("已保存本篇插画配置");
        }
      } catch (err) {
        if (!silent) showNotice(`保存插画配置失败：${String(err)}`);
      } finally {
        setSavingDrawingCfg(false);
      }
    },
    [activeSession, savingDrawingCfg, drawingDraft, showNotice],
  );

  const handleGenerateCg = useCallback(
    async (opts?: TheaterGenerateCgOptions) => {
      const targetTurn = displayedStageTurn ?? latestStageTurn;
      if (!activeSession || !targetTurn || cgGenerating) return;
      theaterFoley.playClick("brass");
      setToolkitMenuOpen(false);
      setCgGenerating(true);
      try {
        const res = await theaterApi.generateCg(activeSession.id, targetTurn.id, opts);
        if (res.imagePath) {
          setCgStudioOpen(false);
          setCgOverlayPath(res.imagePath);
          const reloaded = await theaterApi.getSession(activeSession.id);
          setActiveSession(reloaded);
          showNotice(
            res.status === "cache_hit"
              ? "已加载本幕缓存插画"
              : `已绘就本幕插画并镶入书页${res.model ? `（${res.model}）` : ""}`,
          );
        } else {
          showNotice(res.detail ?? "请先在插画工坊或魔力回路中选择绘图模型");
        }
      } catch (err) {
        showNotice(`插画绘制失败：${String(err)}`);
      } finally {
        setCgGenerating(false);
      }
    },
    [activeSession, displayedStageTurn, latestStageTurn, cgGenerating, showNotice],
  );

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

  const isWaitingFirstStreamBeat = !isViewingHistory && sending && (!streamingTurn || streamingTurn.beats.length === 0);
  const displayedTotalPages = !isViewingHistory && pendingNewPage ? totalPages + 1 : totalPages;
  const displayedPageNumber =
    !isViewingHistory && pendingNewPage
      ? Math.max(1, totalPages + 1)
      : Math.max(1, activePageIndex + 1);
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
      <div className="relative flex min-w-0 items-center gap-2">
        {/* Filigree Settings Button (`设定`) positioned cleanly before `续写灵感` */}
        <div className="relative shrink-0">
          <GrimoireButton
            variant={toolkitMenuOpen ? "seal" : "parchment"}
            size="xs"
            onClick={() => {
              theaterFoley.playClick("soft");
              setSparksPopoverOpen(false);
              setMetricsPopoverOpen(false);
              setDirectorPopoverOpen(false);
              setToolkitMenuOpen((v) => !v);
            }}
            aria-label="打开剧场设定"
            title="剧场设定（语音 / 音效 / 自动翻页 / 绘插画 / 版式快捷开关）"
          >
            <svg
              viewBox="0 0 16 16"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.35"
              strokeLinecap="round"
              className="h-3 w-3 shrink-0"
              aria-hidden="true"
            >
              <path d="M2.5 4.2 H13.5 M2.5 8 H13.5 M2.5 11.8 H13.5" strokeOpacity="0.7" />
              <circle cx="5.5" cy="4.2" r="1.35" fill={toolkitMenuOpen ? "#8e333c" : "#fbf6ea"} />
              <circle cx="10.5" cy="8" r="1.35" fill={toolkitMenuOpen ? "#8e333c" : "#fbf6ea"} />
              <circle cx="6.8" cy="11.8" r="1.35" fill={toolkitMenuOpen ? "#8e333c" : "#fbf6ea"} />
            </svg>
            <span>设定</span>
            {(voiceOn || cgGenerating) && (
              <span
                aria-hidden="true"
                className={`h-1.5 w-1.5 rounded-full ${
                  cgGenerating
                    ? "bg-[#E2BA74] animate-pulse"
                    : toolkitMenuOpen
                      ? "bg-[#F5E0B5]"
                      : "bg-[#9E3B49]"
                }`}
              />
            )}
          </GrimoireButton>

          {toolkitMenuOpen && (
            <div className="grimoire-sheet absolute bottom-full left-0 z-50 mb-2 w-[364px] max-w-[92vw] p-3 text-left text-[11.5px] text-[#2F2418]">
              <div className="mb-2.5 flex items-center justify-between border-b border-[#D8C29B] pb-1.5">
                <span
                  style={{ fontFamily: "var(--font-display)" }}
                  className="text-[12.5px] font-semibold tracking-[0.08em] text-[#3B2C1D]"
                >
                  ✦ 剧场设定
                </span>
                <button
                  type="button"
                  onClick={() => setToolkitMenuOpen(false)}
                  className="text-[11px] text-[#7D6A50] hover:text-[#2F2418] cursor-pointer"
                >
                  ✕
                </button>
              </div>

              {/* Clean Two-Column Archival Layout: Left = Audio & Stage, Right = Page & Diagnostics */}
              <div className="grid grid-cols-2 gap-3.5">
                {/* Column 1: Audio & Stage */}
                <div>
                  <div className="grimoire-section-rule mb-1 !text-[10.5px]">
                    <span>I</span>
                    <span>声画与演出</span>
                  </div>
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      setVoiceOn((v) => !v);
                    }}
                    className="grimoire-ledger-row flex w-full items-center justify-between px-1 py-1.5 cursor-pointer"
                  >
                    <span>角色朗读</span>
                    <span className={voiceOn ? "text-[#8A2E3A] font-medium" : "text-[#8D7B64]"}>
                      {voiceOn ? "● 闻声" : "○ 静音"}
                    </span>
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      const next = !foleyOn;
                      theaterFoley.setEnabled(next);
                      setFoleyOn(next);
                      if (next) theaterFoley.playClick("brass");
                    }}
                    className="grimoire-ledger-row flex w-full items-center justify-between px-1 py-1.5 cursor-pointer"
                  >
                    <span>落笔音效</span>
                    <span className={foleyOn ? "text-[#8A2E3A] font-medium" : "text-[#8D7B64]"}>
                      {foleyOn ? "● 开" : "○ 关"}
                    </span>
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      setAutoPlay((v) => !v);
                    }}
                    className="grimoire-ledger-row flex w-full items-center justify-between px-1 py-1.5 cursor-pointer"
                  >
                    <span>自动翻阅</span>
                    <span className={autoPlay ? "text-[#8A2E3A] font-medium" : "text-[#8D7B64]"}>
                      {autoPlay ? "● 开" : "○ 关"}
                    </span>
                  </button>
                  <button
                    type="button"
                    disabled={cgGenerating || !(displayedStageTurn ?? latestStageTurn)}
                    onClick={() => void handleOpenCgStudio()}
                    className="grimoire-ledger-row flex w-full items-center justify-between px-1 py-1.5 text-[#5E3A26] disabled:opacity-45 cursor-pointer"
                    title="打开本幕插画工坊：选择兼容模型（OpenAI / Gemini / Vertex AI）、构图尺寸并提炼/微调画面描述"
                  >
                    <span>
                      {cgGenerating
                        ? "绘就插画中…"
                        : displayedStageTurn?.cgPath
                          ? "插画工坊 / 重绘"
                          : "插画工坊 / 绘图"}
                    </span>
                    <span className="text-[10.5px] text-[#9E3B49]">✦</span>
                  </button>
                  {displayedStageTurn?.cgPath && (
                    <button
                      type="button"
                      onClick={() => {
                        theaterFoley.playClick("brass");
                        setToolkitMenuOpen(false);
                        setCgOverlayPath(displayedStageTurn.cgPath ?? null);
                      }}
                      className="grimoire-ledger-row flex w-full items-center justify-between px-1 py-1.5 text-[#7A2A34] cursor-pointer"
                    >
                      <span>全屏赏阅</span>
                      <span className="text-[10px]">↗</span>
                    </button>
                  )}
                </div>

                {/* Column 2: Reading & Page Switches */}
                <div className="border-l border-[#E2D1B2] pl-3">
                  <div className="grimoire-section-rule mb-1 !text-[10.5px]">
                    <span>II</span>
                    <span>书页与显隐</span>
                  </div>
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      const order: TheaterStatusDisplayPlacement[] = ["smart", "left", "footer", "hidden"];
                      const next = order[(order.indexOf(statusDisplayPlacement) + 1) % order.length];
                      patchTypography({
                        statusDisplayPlacement: next,
                        showLeftStatusPanel: next !== "hidden",
                      });
                    }}
                    className="grimoire-ledger-row flex w-full items-center justify-between px-1 py-1.5 cursor-pointer"
                    title="智能：短数值常驻左侧立绘下，长文/多分节档案在左侧页内一键上拉展开（不遮挡右侧正文）；也可锁定左侧、正文页尾或隐藏"
                  >
                    <span>状态档案</span>
                    <span
                      className={
                        statusDisplayPlacement !== "hidden"
                          ? "text-[#7A2A34] font-medium"
                          : "text-[#8D7B64]"
                      }
                    >
                      {statusDisplayPlacement === "smart"
                        ? "● 智能"
                        : statusDisplayPlacement === "left"
                          ? "● 左侧"
                          : statusDisplayPlacement === "footer"
                            ? "● 页尾"
                            : "○ 隐藏"}
                    </span>
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      const order: TheaterStatusExtractMode[] = ["auto", "standard_only", "preserve_raw"];
                      const next = order[(order.indexOf(statusExtractMode) + 1) % order.length];
                      patchTypography({ statusExtractMode: next });
                    }}
                    className="grimoire-ledger-row flex w-full items-center justify-between px-1 py-1.5 cursor-pointer"
                    title="通用自动：兼容 [STATUS]/<status>/制表符边框/代码块/表格状态栏；原文等宽：不抽离，直接等宽嵌框原样显示"
                  >
                    <span>状态识别</span>
                    <span
                      className={
                        statusExtractMode === "auto"
                          ? "text-[#7A2A34] font-medium"
                          : statusExtractMode === "standard_only"
                            ? "text-[#38487E] font-medium"
                            : "text-[#8D7B64]"
                      }
                    >
                      {statusExtractMode === "auto"
                        ? "● 通用自动"
                        : statusExtractMode === "standard_only"
                          ? "◆ 仅标准"
                          : "○ 原文等宽"}
                    </span>
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      patchTypography({
                        enableCardHtmlWidgets: !(typography.enableCardHtmlWidgets ?? true),
                      });
                    }}
                    className="grimoire-ledger-row flex w-full items-center justify-between px-1 py-1.5 cursor-pointer"
                    title="在无宿主权限的沙箱 iframe 内渲染角色卡自带的 HTML/CSS/JS 状态面板与首页交互组件"
                  >
                    <span>卡内前端</span>
                    <span
                      className={
                        (typography.enableCardHtmlWidgets ?? true)
                          ? "text-[#7A2A34] font-medium"
                          : "text-[#8D7B64]"
                      }
                    >
                      {(typography.enableCardHtmlWidgets ?? true) ? "● 沙箱启用" : "○ 仅羊皮纸"}
                    </span>
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      patchTypography({ inferActionDialogue: !typography.inferActionDialogue });
                    }}
                    className="grimoire-ledger-row flex w-full items-center justify-between px-1 py-1.5 cursor-pointer"
                  >
                    <span>台词识别</span>
                    <span
                      className={
                        typography.inferActionDialogue
                          ? "text-[#7A2A34] font-medium"
                          : "text-[#8D7B64]"
                      }
                    >
                      {typography.inferActionDialogue ? "● 开" : "○ 关"}
                    </span>
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      patchTypography({ showThinkingPanel: !typography.showThinkingPanel });
                    }}
                    className="grimoire-ledger-row flex w-full items-center justify-between px-1 py-1.5 cursor-pointer"
                  >
                    <span>思绪折页</span>
                    <span
                      className={
                        typography.showThinkingPanel
                          ? "text-[#7A2A34] font-medium"
                          : "text-[#8D7B64]"
                      }
                    >
                      {typography.showThinkingPanel ? "● 显" : "○ 隐"}
                    </span>
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      patchTypography({ showMetricsFooter: !typography.showMetricsFooter });
                    }}
                    className="grimoire-ledger-row flex w-full items-center justify-between px-1 py-1.5 cursor-pointer"
                  >
                    <span>用量账本</span>
                    <span
                      className={
                        typography.showMetricsFooter
                          ? "text-[#7A2A34] font-medium"
                          : "text-[#8D7B64]"
                      }
                    >
                      {typography.showMetricsFooter ? "● 显" : "○ 隐"}
                    </span>
                  </button>
                  <button
                    type="button"
                    disabled={!activeSession || sending}
                    onClick={() => {
                      if (!activeSession || sending) return;
                      theaterFoley.playClick("soft");
                      const nextStream = !(activeSession.streamOutput ?? true);
                      void theaterApi
                        .updateSettings(activeSession.id, { streamOutput: nextStream })
                        .then((updated) => {
                          setActiveSession(updated);
                          showNotice(
                            nextStream
                              ? "已切换为「流式逐字输出」"
                              : "已切换为「一次性生成（非流式）」，将等待整页完成后呈现",
                          );
                        })
                        .catch((err) => showNotice(`切换输出模式失败：${String(err)}`));
                    }}
                    className="grimoire-ledger-row flex w-full items-center justify-between px-1 py-1.5 cursor-pointer disabled:opacity-45"
                    title="切换 SSE 流式逐字输出或非流式一次性整页生成"
                  >
                    <span>生成方式</span>
                    <span
                      className={
                        (activeSession?.streamOutput ?? true)
                          ? "text-[#7A2A34] font-medium"
                          : "text-[#38487E] font-medium"
                      }
                    >
                      {(activeSession?.streamOutput ?? true) ? "● 流式" : "◆ 一次性"}
                    </span>
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      patchTypography({ wheelPageFlip: !typography.wheelPageFlip });
                    }}
                    className="grimoire-ledger-row flex w-full items-center justify-between px-1 py-1.5 cursor-pointer"
                    title="关闭时仅通过页眉 ‹/›、书脊书签、←/→ 或 Alt+滚轮切页，避免滚轮阅读时误翻；开启后需在页首/页尾停顿后连续滚动方可切页"
                  >
                    <span>滚轮切页</span>
                    <span
                      className={
                        typography.wheelPageFlip
                          ? "text-[#7A2A34] font-medium"
                          : "text-[#8D7B64]"
                      }
                    >
                      {typography.wheelPageFlip ? "● 边缘连滚" : "○ 关"}
                    </span>
                  </button>
                </div>
              </div>

              {/* Unified Quiet Marginalia Jump Bar */}
              <div className="mt-2.5 flex items-center justify-around border-t border-[#DECBA8] pt-2 text-[11px]">
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    setToolkitMenuOpen(false);
                    setCodexInitialModelTarget(null);
                    setCodexInitialSection("typography");
                    setCodexOpen(true);
                  }}
                  className="theater-marginalia-btn !text-[11px]"
                >
                  墨韵排版
                </button>
                <span className="text-[#D4BF98]">·</span>
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    setToolkitMenuOpen(false);
                    setCodexInitialModelTarget(
                      effectiveModel
                        ? { provider: effectiveProvider, model: effectiveModel }
                        : null,
                    );
                    setCodexInitialSection("models");
                    setCodexOpen(true);
                  }}
                  className="theater-marginalia-btn !text-[11px] !text-[#7A2A34]"
                >
                  当前模型配置
                </button>
                <span className="text-[#D4BF98]">·</span>
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    setToolkitMenuOpen(false);
                    setCodexInitialModelTarget(null);
                    setCodexInitialSection("inspector");
                    setCodexOpen(true);
                  }}
                  className="theater-marginalia-btn !text-[11px] !text-[#38487E]"
                >
                  拼装透视
                </button>
              </div>
            </div>
          )}
        </div>

        {/* Director Guide / Impersonate / Quick Prompts (`导戏`) */}
        <div className="relative shrink-0">
          <GrimoireButton
            variant={directorPopoverOpen ? "seal" : "parchment"}
            size="xs"
            onClick={() => {
              theaterFoley.playClick("soft");
              setToolkitMenuOpen(false);
              setSparksPopoverOpen(false);
              setMetricsPopoverOpen(false);
              setDirectorPopoverOpen((v) => !v);
            }}
            title="单次导演引导（OOC 发完自动清空）、快捷指令签与 AI 替我发言（Impersonate）"
          >
            <span>导戏</span>
            {guidedNote.trim().length > 0 && (
              <span
                aria-hidden="true"
                className={`h-1.5 w-1.5 rounded-full ${
                  directorPopoverOpen ? "bg-[#F5E0B5]" : "bg-[#9E3B49]"
                }`}
              />
            )}
          </GrimoireButton>

          {directorPopoverOpen && (
            <div className="grimoire-sheet absolute bottom-full left-0 z-50 mb-2 w-[388px] max-w-[78vw] p-3 text-left text-[11.5px] text-[#2F2418] space-y-2.5">
              <div className="flex items-center justify-between border-b border-[#D8C29B] pb-1.5">
                <span
                  style={{ fontFamily: "var(--font-display)" }}
                  className="text-[12px] font-semibold tracking-[0.06em] text-[#3B2C1D]"
                >
                  ✦ 导戏引导 · 替我发言 · 快捷签
                </span>
                <button
                  type="button"
                  onClick={() => setDirectorPopoverOpen(false)}
                  className="text-[#7D6A50] hover:text-[#2F2418] cursor-pointer"
                >
                  ✕
                </button>
              </div>

              {/* Single-Turn OOC Guided Instruction */}
              <div className="space-y-1">
                <div className="flex items-center justify-between text-[10.5px] text-[#7D6A50]">
                  <span>本轮导演引导（仅下一幕生效，发送后自动清空）</span>
                  {guidedNote.trim().length > 0 && (
                    <button
                      type="button"
                      onClick={() => setGuidedNote("")}
                      className="text-[#963434] hover:underline cursor-pointer"
                    >
                      清空
                    </button>
                  )}
                </div>
                <textarea
                  rows={2}
                  value={guidedNote}
                  onChange={(e) => setGuidedNote(e.target.value)}
                  placeholder="例：推进到次日清晨，让角色主动提起昨夜的约定；或作为「替我发言」的意图提示……"
                  className="w-full resize-none rounded-md border border-[#D8C29B] bg-[#FBF6EB] px-2.5 py-1.5 text-[11.5px] leading-relaxed text-[#2F231D] focus:border-[#7A2A34] focus:outline-none"
                />
              </div>

              {/* Impersonate Action */}
              <div className="flex items-center justify-between gap-2 border-y border-[#E6D7BA] py-2">
                <span className="text-[10.5px] text-[#6E5B48]">
                  让模型以玩家视角代写回复并填入输入框
                </span>
                <GrimoireButton
                  variant="seal"
                  size="xs"
                  disabled={impersonating || sending}
                  onClick={() => void handleImpersonate()}
                >
                  {impersonating ? "代写中…" : "✦ 替我发言"}
                </GrimoireButton>
              </div>

              {/* Quick Prompt Chips */}
              <div className="space-y-1.5">
                <div className="flex items-center justify-between text-[10.5px] text-[#7D6A50]">
                  <span>快捷指令签（点击即填入导戏或直接预填正文）</span>
                  <button
                    type="button"
                    onClick={() => setAddingQuickPrompt((v) => !v)}
                    className="text-[#38487E] hover:underline cursor-pointer"
                  >
                    {addingQuickPrompt ? "收起" : "+ 自定义"}
                  </button>
                </div>
                <div className="flex flex-wrap gap-1.5">
                  {(typography.quickPrompts ?? []).map((qp) => (
                    <div
                      key={qp.id}
                      className="group inline-flex items-center rounded-full border border-[#D6BE96] bg-[#FBF6EB] text-[10.5px] text-[#463628] overflow-hidden"
                    >
                      <button
                        type="button"
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          if (qp.kind === "ooc") {
                            setGuidedNote((prev) =>
                              prev.trim() ? `${prev.trim()}；${qp.text}` : qp.text,
                            );
                          } else {
                            setRestoreComposerDraft({ id: Date.now(), text: qp.text });
                            setDirectorPopoverOpen(false);
                          }
                        }}
                        title={`${qp.kind === "ooc" ? "[单次导戏] " : "[填入发言] "}${qp.text}`}
                        className="px-2 py-0.5 hover:bg-[#EFE2C6] cursor-pointer flex items-center gap-1"
                      >
                        <span
                          className={
                            qp.kind === "ooc"
                              ? "text-[9px] text-[#7A2A34]"
                              : "text-[9px] text-[#38487E]"
                          }
                        >
                          {qp.kind === "ooc" ? "导" : "言"}
                        </span>
                        <span>{qp.label}</span>
                      </button>
                      <button
                        type="button"
                        onClick={() => {
                          patchTypography({
                            quickPrompts: (typography.quickPrompts ?? []).filter(
                              (item) => item.id !== qp.id,
                            ),
                          });
                        }}
                        title="移除该快捷签"
                        className="pr-1.5 pl-0.5 text-[#9B8568] hover:text-[#8E313D] cursor-pointer"
                      >
                        ×
                      </button>
                    </div>
                  ))}
                </div>

                {addingQuickPrompt && (
                  <div className="rounded-md border border-[#D8C29B] bg-[#FBF6EB] p-2 space-y-1.5">
                    <div className="flex items-center gap-1.5">
                      <input
                        type="text"
                        value={newQpLabel}
                        onChange={(e) => setNewQpLabel(e.target.value)}
                        placeholder="短标题（如：加快节奏）"
                        className="flex-1 rounded border border-[#D8C29B] bg-white/85 px-2 py-1 text-[11px] focus:border-[#7A2A34] focus:outline-none"
                      />
                      <select
                        value={newQpKind}
                        onChange={(e) => setNewQpKind(e.target.value as "ooc" | "send")}
                        className="rounded border border-[#D8C29B] bg-white/85 px-1.5 py-1 text-[11px]"
                      >
                        <option value="ooc">单次导戏</option>
                        <option value="send">填入发言</option>
                      </select>
                    </div>
                    <input
                      type="text"
                      value={newQpText}
                      onChange={(e) => setNewQpText(e.target.value)}
                      placeholder="指令内容…"
                      className="w-full rounded border border-[#D8C29B] bg-white/85 px-2 py-1 text-[11px] focus:border-[#7A2A34] focus:outline-none"
                    />
                    <div className="flex justify-end">
                      <GrimoireButton
                        variant="seal"
                        size="xs"
                        onClick={() => {
                          const label = newQpLabel.trim();
                          const text = newQpText.trim();
                          if (!label || !text) return;
                          patchTypography({
                            quickPrompts: [
                              ...(typography.quickPrompts ?? []),
                              {
                                id: `qp_${Date.now().toString(36)}`,
                                label,
                                kind: newQpKind,
                                text,
                              },
                            ],
                          });
                          setNewQpLabel("");
                          setNewQpText("");
                          setAddingQuickPrompt(false);
                        }}
                      >
                        保存快捷签
                      </GrimoireButton>
                    </div>
                  </div>
                )}
              </div>
            </div>
          )}
        </div>

        {showWideFooterStatusBar && (
          <GrimoireButton
            variant={wideWidgetModalOpen ? "seal" : "parchment"}
            size="xs"
            onClick={() => {
              theaterFoley.playClick("brass");
              setToolkitMenuOpen(false);
              setDirectorPopoverOpen(false);
              setMetricsPopoverOpen(false);
              setSparksPopoverOpen(false);
              if (cardHtmlWidgets.statusWidgets.length > 0 && frontispieceStatusBlocks.length === 0) {
                setLeftDossierView("card_html");
              }
              setWideWidgetModalOpen(true);
            }}
            title="打开宽幅状态档案视窗（支持羊皮纸多栏总览与卡内原版交互面板）"
          >
            <span aria-hidden="true" className="text-[9px] text-[#B08A4E]">
              ✦
            </span>
            <span>
              状态档案
              {totalFrontispieceStatusFields > 0 ? ` (${totalFrontispieceStatusFields})` : ""}
            </span>
          </GrimoireButton>
        )}

        {!isViewingHistory &&
          latestStageTurn &&
          latestStageTurn.suggestedActions.length > 0 && (
            <div className="relative shrink-0">
              <GrimoireButton
                variant={sparksPopoverOpen ? "seal" : "parchment"}
                size="xs"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  setToolkitMenuOpen(false);
                  setDirectorPopoverOpen(false);
                  setMetricsPopoverOpen(false);
                  setSparksPopoverOpen((v) => !v);
                }}
                title="快速展开本轮续写建议（页尾正文下方也可直接点选）"
              >
                <span
                  aria-hidden="true"
                  className={`text-[9px] ${sparksPopoverOpen ? "text-[#F2D9A6]" : "text-[#B08A4E]"}`}
                >
                  ✦
                </span>
                <span>续写灵感 ({latestStageTurn.suggestedActions.length})</span>
              </GrimoireButton>

              {sparksPopoverOpen && (
                <div className="grimoire-sheet absolute bottom-full left-0 z-50 mb-2 w-[360px] max-w-[70vw] p-2.5 text-left">
                  <div className="mb-1.5 flex items-center justify-between border-b border-[#D8C29B] pb-1.5 text-[11.5px] font-semibold tracking-[0.06em] text-[#3B2C1D]">
                    <span style={{ fontFamily: "var(--font-display)" }}>✦ 续写灵感</span>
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
                setToolkitMenuOpen(false);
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
                  resolveTurnCostUsd(currentTurnMetrics, typography, currentTurnModelProfile),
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
                        vendorOverride={currentTurnModelProfile?.vendorLogo}
                      />
                    )}
                    <span className="truncate max-w-[180px]">
                      {currentTurnModelProfile?.displayName || currentTurnMetrics.model}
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
                      resolveTurnCostUsd(currentTurnMetrics, typography, currentTurnModelProfile),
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
                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      onClick={() => {
                        setMetricsPopoverOpen(false);
                        setCodexInitialModelTarget({
                          provider: currentTurnMetrics.provider,
                          model: currentTurnMetrics.model,
                        });
                        setCodexInitialSection("models");
                        setCodexOpen(true);
                      }}
                      className="text-[#7A2A34] hover:underline cursor-pointer"
                    >
                      定制单价
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setMetricsPopoverOpen(false);
                        setCodexInitialModelTarget(null);
                        setCodexInitialSection("typography");
                        setCodexOpen(true);
                      }}
                      className="text-[#38487E] hover:underline cursor-pointer"
                    >
                      显示设置
                    </button>
                  </div>
                </div>
              </div>
            )}
          </div>
        )}
      </div>
    );
  }, [
    activeSession,
    sending,
    isViewingHistory,
    latestStageTurn,
    displayedStageTurn,
    toolkitMenuOpen,
    voiceOn,
    foleyOn,
    autoPlay,
    cgGenerating,
    effectiveProvider,
    effectiveModel,
    sparksPopoverOpen,
    showWideFooterStatusBar,
    wideWidgetModalOpen,
    totalFrontispieceStatusFields,
    cardHtmlWidgets.statusWidgets.length,
    frontispieceStatusBlocks.length,
    directorPopoverOpen,
    guidedNote,
    impersonating,
    addingQuickPrompt,
    newQpLabel,
    newQpText,
    newQpKind,
    typography,
    currentTurnMetrics,
    currentTurnModelProfile,
    metricsPopoverOpen,
    sessionLedgerTotals,
    handleSend,
    handleImpersonate,
    handleGenerateCg,
    patchTypography,
    showNotice,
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
                  <TheaterVendorLogo
                    provider={effectiveProvider}
                    model={effectiveModel}
                    vendorOverride={activeModelProfile?.vendorLogo}
                  />
                )}
                <span className="max-w-[160px] truncate font-mono text-[11px]">
                  {activeModelProfile?.displayName || formatShortModelName(effectiveModel)}
                </span>
                {activeModelProfile && (
                  <span
                    className="h-1.5 w-1.5 rounded-full bg-[#B08A4E]"
                    title="已启用本模型专属配置"
                  />
                )}
                <span className="text-[9.5px] opacity-65">▾</span>
              </button>

              {modelMenuOpen && (
                <div className="absolute left-2.5 top-full z-50 mt-1.5 w-[310px] rounded-[11px] border border-[#C8B289] bg-[#FBF6EA] p-2.5 shadow-[0_14px_34px_rgba(68,50,30,0.24)] text-[#2F2418]">
                  <div className="mb-2 flex items-center justify-between border-b border-[#E3D3B3] pb-1.5">
                    <span className="text-[12px] font-semibold">本篇推理模型</span>
                    <div className="flex items-center gap-2">
                      {effectiveModel && (
                        <button
                          type="button"
                          onClick={() => {
                            theaterFoley.playClick("soft");
                            setModelMenuOpen(false);
                            setCodexInitialModelTarget({
                              provider: effectiveProvider,
                              model: effectiveModel,
                            });
                            setCodexInitialSection("models");
                            setCodexOpen(true);
                          }}
                          className="rounded border border-[#D4BD95] bg-[#FAF2E2] px-1.5 py-0.5 text-[10.5px] text-[#6B5233] hover:border-[#A88652] hover:text-[#2B231E] cursor-pointer"
                          title="为当前模型单独设置 max_tokens / 温度 / 协议兼容 / 单价"
                        >
                          ⚙ 专属配置
                        </button>
                      )}
                      <button
                        type="button"
                        onClick={() => setModelMenuOpen(false)}
                        className="text-[11px] text-[#7D6A50] hover:text-[#2F2418] cursor-pointer"
                      >
                        ✕
                      </button>
                    </div>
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

          {/* Compact Per-Card Dual-Pipeline Render Mode Toggle (`书卷视图` / `酒馆原版`) */}
          {activeSession && activeCard && (
            <div className="flex items-center gap-1" data-no-drag>
              <div
                role="group"
                aria-label="渲染模式切换"
                className="inline-flex items-center rounded-full border border-[#C5A265]/45 bg-[#FBF7EE]/85 p-0.5 text-[10.5px]"
                title={
                  cardRenderModePref === "auto"
                    ? `当前自动识别为：${effectiveRenderPipeline === "tavern_compat" ? "酒馆原版" : "书卷视图"}（点击可为本角色卡固定视图）`
                    : `已为「${activeCard.name}」记住：${effectiveRenderPipeline === "tavern_compat" ? "酒馆原版" : "书卷视图"}`
                }
              >
                <button
                  type="button"
                  onClick={() => void handleSetCardRenderMode("grimoire")}
                  className={`rounded-full px-2 py-0.5 transition-colors cursor-pointer ${
                    effectiveRenderPipeline === "grimoire"
                      ? "bg-[#9E3B49] text-[#FDF8EE] font-medium shadow-[0_1px_2px_rgba(92,32,40,0.2)]"
                      : "text-[#6D5B47] hover:text-[#2B231E]"
                  }`}
                >
                  书卷视图
                </button>
                <button
                  type="button"
                  onClick={() => void handleSetCardRenderMode("tavern_compat")}
                  className={`rounded-full px-2 py-0.5 transition-colors cursor-pointer ${
                    effectiveRenderPipeline === "tavern_compat"
                      ? "bg-[#38487E] text-[#FDF8EE] font-medium shadow-[0_1px_2px_rgba(38,52,96,0.22)]"
                      : "text-[#6D5B47] hover:text-[#2B231E]"
                  }`}
                >
                  酒馆原版
                </button>
              </div>
              {cardRenderModePref !== "auto" && (
                <button
                  type="button"
                  onClick={() => void handleSetCardRenderMode("auto")}
                  className="rounded-full border border-[#C5A265]/40 bg-[#FBF7EE]/80 px-1.5 py-0.5 text-[10px] text-[#7D684A] hover:border-[#A88652] hover:text-[#2B231E] cursor-pointer"
                  title={`恢复自动识别（本卡自动识别为：${autoDetectedTavernFrontend ? "酒馆原版" : "书卷视图"}）`}
                >
                  自动
                </button>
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
              if (!notesOpen && branchChronicleStats.archiveRecommended) {
                setNotesTab("chronicles");
              }
              setNotesOpen((v) => !v);
            }}
            className={`theater-marginalia-btn inline-flex items-center gap-1 ${notesOpen ? "active" : ""}`}
            title="本篇玩家人设、作者注释 (@D) 与长篇卷宗压缩归档"
          >
            <span>备忘</span>
            {branchChronicleStats.archiveRecommended ? (
              <span className="text-[10px] font-medium text-[#8E3535]">·可归档</span>
            ) : Boolean(
                activeSession?.authorNote?.trim() ||
                  activeSession?.storySummary?.trim() ||
                  branchChronicleStats.onBranch.length > 0,
              ) ? (
              <span className="h-1.5 w-1.5 rounded-full bg-[#9E3B49]" aria-hidden="true" />
            ) : null}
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
        {/* LEFT FOLIO PAGE: Slim Illustrated Frontispiece + Floating Bronze Toolkit Medallion */}
        <section className="theater-folio-left relative flex flex-col min-h-0 p-2.5">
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
              <div className="mt-0.5 flex max-w-full items-center justify-center">
                <span
                  style={{ fontFamily: "var(--font-display)" }}
                  title={currentBeat?.speakerId ?? activeCard?.name ?? "伊蕾娜"}
                  className="truncate max-w-[196px] text-[13.5px] font-semibold tracking-[0.05em] text-[#2B231E]"
                >
                  {currentBeat?.speakerId ?? activeCard?.name ?? "伊蕾娜"}
                </span>
              </div>
              <div
                aria-hidden="true"
                className="mt-1 h-px w-20 bg-gradient-to-r from-transparent via-[#C5A265]/55 to-transparent"
              />
            </div>

            <div className="relative z-10 flex-1 min-h-0 w-full flex items-center justify-center overflow-hidden px-1.5 py-1.5">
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
                  <div className="w-full h-full flex items-center justify-center pointer-events-none">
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

            {/* Lower Frontispiece Preset & Worldbook Plate (status dossier relocated to wide footer/modal) */}
            <div className="relative z-20 shrink-0 mx-2 mb-2 rounded-[9px] border border-[#C5A265]/42 bg-[#FBF6EB]/92 px-2.5 py-1.5 shadow-[0_2px_8px_rgba(72,54,34,0.06)]">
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
            </div>
          </div>
        </section>

        {/* RIGHT FOLIO PAGE: Expanded Reading Surface + Compact Single-Line Rubric + End-of-Page Choices */}
        <section
          className={`group/page theater-folio-right flex flex-col min-h-0 pt-2 pb-2 gap-1.5 ${
            effectiveRenderPipeline === "tavern_compat"
              ? "tavern-compat-surface px-3"
              : "pl-5 pr-4"
          }`}
        >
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
              <div className="flex shrink-0 items-center gap-1">
                {displayedTotalPages > 1 && (
                  <button
                    type="button"
                    disabled={sending || activePageIndex <= 0}
                    onClick={flipToPreviousPage}
                    className="theater-marginalia-btn px-1 text-[13px] leading-none disabled:opacity-30"
                    title="上一页（快捷键 ← 或 Alt + 滚轮）"
                    aria-label="上一页"
                  >
                    ‹
                  </button>
                )}
                <span
                  style={{ fontFamily: "var(--font-grimoire)" }}
                  className="shrink-0 text-[10px] tracking-[0.2em] text-[#8E6F42] uppercase"
                >
                  CAPUT {toRomanNumeral(displayedPageNumber)}
                  {displayedTotalPages > 1 ? ` · ${toRomanNumeral(displayedTotalPages)}` : ""}
                </span>
                {displayedTotalPages > 1 && (
                  <button
                    type="button"
                    disabled={sending || activePageIndex >= totalPages - 1}
                    onClick={flipToNextPage}
                    className="theater-marginalia-btn px-1 text-[13px] leading-none disabled:opacity-30"
                    title="下一页（快捷键 → 或 Alt + 滚轮）"
                    aria-label="下一页"
                  >
                    ›
                  </button>
                )}
              </div>
              {(() => {
                const speakerLabel = currentBeat?.speakerId ?? activeCard?.name ?? "旁白";
                // Avoid duplicate card title right beside the Left Folio frontispiece when identical.
                if (
                  activeCard?.name &&
                  speakerLabel.trim() === activeCard.name.trim()
                ) {
                  return null;
                }
                return (
                  <>
                    <span className="h-3 w-px shrink-0 bg-[#C5A265]/40" aria-hidden="true" />
                    <span
                      style={{ fontFamily: "var(--font-display)" }}
                      title={speakerLabel}
                      className="text-[14px] font-semibold tracking-[0.04em] text-[#2B231E] truncate"
                    >
                      {speakerLabel}
                    </span>
                  </>
                );
              })()}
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
                    onClick={() => void handleContinueCurrentPage()}
                    className="theater-marginalia-btn text-[11px]"
                    title="紧接本页末尾原地续写（适合回复被截断或意犹未尽时补全）"
                  >
                    续写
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
              lastKnownScrollTopRef.current = el.scrollTop;
              isUserNearBottomRef.current =
                el.scrollHeight - el.scrollTop - el.clientHeight < 96;
            }}
            className={`theater-manuscript-leaf flex-1 min-h-0 overflow-y-auto overflow-x-hidden pr-1.5 cursor-pointer flex flex-col justify-between ${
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
              className={`min-w-0 font-serif tracking-[0.02em] break-words ${
                editingNodeId && currentStoryNode?.id === editingNodeId
                  ? "flex-1 min-h-0 flex flex-col"
                  : ""
              }`}
              style={{
                fontSize: `${typography.baseFontSize}px`,
                lineHeight: typography.lineHeight,
                color: typography.roles.narration.color,
              }}
            >
              {editingNodeId && currentStoryNode?.id === editingNodeId ? (
                <div
                  onClick={(e) => e.stopPropagation()}
                  className="flex-1 min-h-0 flex flex-col gap-2.5 pb-1 select-text"
                >
                  {currentStoryNode.userInput !== undefined && (
                    <input
                      type="text"
                      value={editUserDraft}
                      onChange={(e) => setEditUserDraft(e.target.value)}
                      placeholder="本页触发台词（可留空）"
                      className="grimoire-ledger-input shrink-0 font-serif !text-[13.5px] !text-[#5C4B3E]"
                    />
                  )}
                  <textarea
                    value={editProseDraft}
                    onChange={(e) => setEditProseDraft(e.target.value)}
                    className="grimoire-ledger-area flex-1 min-h-[380px] w-full p-3.5 font-serif !text-[15px] !leading-[1.85] text-[#2F231D] resize-y"
                  />
                  <div className="flex shrink-0 items-center justify-end gap-2.5 pt-0.5 text-[12px]">
                    <GrimoireButton
                      variant="parchment"
                      size="sm"
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        setEditingNodeId(null);
                      }}
                    >
                      放弃
                    </GrimoireButton>
                    <GrimoireButton
                      variant="seal"
                      size="sm"
                      disabled={savingEdit}
                      onClick={() => void handleSaveEditCurrentPage()}
                    >
                      {savingEdit ? "落笔中…" : "落笔保存"}
                    </GrimoireButton>
                  </div>
                </div>
              ) : (
                <>
                  {displayedUserPrompt && (
                    <div className="mb-3 pl-3 border-l-2 border-[#C5A265]/65 text-[13px] text-[#6E5B4C] leading-relaxed">
                      「{displayedUserPrompt}」
                    </div>
                  )}

                  {/* Collapsible Sunlit Parchment CoT Foldout (`✦ 思绪折页`) */}
                  {typography.showThinkingPanel && effectiveThinkingText && (() => {
                    const isThinkingOpen = thinkingExpanded ?? isWaitingFirstStreamBeat;
                    return (
                      <div
                        onClick={(e) => e.stopPropagation()}
                        className="mb-3 rounded-[9px] border border-[#D4C09B]/80 bg-[#F6EFE0]/88 text-[12px] text-[#5D4C3B] shadow-[inset_0_1px_0_rgba(255,253,246,0.7)]"
                      >
                        <button
                          type="button"
                          onClick={() => {
                            theaterFoley.playClick("soft");
                            setThinkingExpanded(!isThinkingOpen);
                          }}
                          className="flex w-full items-center justify-between gap-2 px-3 py-1.5 text-left hover:bg-[#EFE4CE]/65 rounded-[9px] transition-colors cursor-pointer"
                        >
                          <span className="inline-flex items-center gap-1.5 font-medium text-[#7A5E36]">
                            <span
                              className={`text-[11px] ${
                                isWaitingFirstStreamBeat ? "animate-pulse text-[#9E3B49]" : ""
                              }`}
                            >
                              ✦
                            </span>
                            <span>
                              {isWaitingFirstStreamBeat
                                ? `正在构思剧情……（已推演 ${effectiveThinkingText.length} 字）`
                                : `思绪折页 · 已收录 ${effectiveThinkingText.length} 字推演`}
                            </span>
                          </span>
                          <span className="shrink-0 text-[10.5px] text-[#8A7557]">
                            {isThinkingOpen ? "收起 ▴" : "展开 ▾"}
                          </span>
                        </button>
                        {isThinkingOpen && (
                          <div className="max-h-[200px] overflow-y-auto border-t border-[#DFCFAF]/75 px-3 py-2 font-serif text-[12px] leading-[1.7] text-[#6B5947] whitespace-pre-wrap select-text">
                            {effectiveThinkingText}
                          </div>
                        )}
                      </div>
                    );
                  })()}

                  {isWaitingFirstStreamBeat ? (
                    effectiveThinkingText ? null : (
                      <p className="theater-manuscript-para newly-arrived text-[#7B6452]">
                        {(activeSession?.streamOutput ?? true)
                          ? "正在翻开这一页旅途……"
                          : "正在一次性生成整页手稿，请稍候……"}
                      </p>
                    )
                  ) : parsedRevealedBeats.length > 0 ? (
                    <>
                      {effectiveRenderPipeline === "tavern_compat" ? (
                        <TavernCompatRenderer
                          sessionId={activeSession?.id ?? null}
                          turnId={displayedStageTurn?.id ?? "none"}
                          rawSource={activeTurnRawSource}
                          streamingPreviewText={activeTurnDisplayText}
                          isLiveStreamingTurn={isLiveStreamingTurn}
                          revealNonce={revealNonce}
                          onBeatRevealDone={setBeatRevealDone}
                          onStartEditCurrentPage={handleStartEditCurrentPage}
                          mergedDisplayRegexScripts={mergedDisplayRegexScripts}
                          activeNodeStatData={activeNodeStatData}
                          widgetSeedContext={widgetSeedContext}
                          typography={typography}
                          activeWorldbookGlossTerms={activeWorldbookGlossTerms}
                          frontispieceStatusBlocks={frontispieceStatusBlocks}
                          totalFrontispieceStatusFields={totalFrontispieceStatusFields}
                          showStatusDossierBar={showWideFooterStatusBar}
                          statusExpanded={leftStatusExpanded}
                          dossierView={leftDossierView}
                          wideWidgetModalOpen={wideWidgetModalOpen}
                          onToggleStatusExpanded={() => setLeftStatusExpanded((v) => !v)}
                          onChangeDossierView={setLeftDossierView}
                          onOpenWideStatusModal={() => setWideWidgetModalOpen(true)}
                          onSwitchToGrimoireMode={() => void handleSetCardRenderMode("grimoire")}
                          onUpdateStatData={(nextStat, merge) =>
                            void handleUpdateWidgetStatData(nextStat, merge)
                          }
                          onSetMessage={(mid, msg, sid) =>
                            void handleWidgetSetMessage(mid, msg, sid)
                          }
                          onCreateMessages={handleWidgetCreateMessages}
                          onSendText={handleWidgetSendText}
                          onSetInput={(txt) =>
                            setRestoreComposerDraft({ id: Date.now(), text: txt })
                          }
                          onNotice={(msg) => setNotice(msg)}
                          onSessionUpdated={(nextSession) => setActiveSession(nextSession)}
                          onWorldbooksUpdated={(nextWorldbooks) =>
                            setTheaterSnapshot((prev) =>
                              prev ? { ...prev, worldbooks: nextWorldbooks } : prev,
                            )
                          }
                          onTriggerContinue={() => void handleContinueCurrentPage()}
                        />
                      ) : (
                        <GrimoirePageRenderer
                          turnId={displayedStageTurn?.id ?? "none"}
                          parsedRevealedBeats={parsedRevealedBeats}
                          isViewingHistory={isViewingHistory}
                          clampedBeatIndex={clampedBeatIndex}
                          isLiveStreamingTurn={isLiveStreamingTurn}
                          revealNonce={revealNonce}
                          onBeatRevealDone={setBeatRevealDone}
                          onStartEditCurrentPage={handleStartEditCurrentPage}
                          typography={typography}
                          activeWorldbookGlossTerms={activeWorldbookGlossTerms}
                          frontispieceStatusBlocks={frontispieceStatusBlocks}
                          totalFrontispieceStatusFields={totalFrontispieceStatusFields}
                          showStatusDossierBar={showWideFooterStatusBar}
                          statusExpanded={leftStatusExpanded}
                          onToggleStatusExpanded={() => setLeftStatusExpanded((v) => !v)}
                          onOpenWideStatusModal={() => setWideWidgetModalOpen(true)}
                        />
                      )}

                      {/* Inline Light-Novel Event CG Illustration Plate embedded permanently on this page */}
                      {displayedStageTurn?.cgPath && (
                        <figure
                          onClick={(e) => e.stopPropagation()}
                          className="my-3.5 rounded-[11px] border border-[#C5A265]/58 bg-[#FBF6EB] p-2 shadow-[inset_0_0_0_1px_rgba(255,253,246,0.85),0_6px_18px_rgba(72,54,34,0.10)]"
                        >
                          <button
                            type="button"
                            onClick={() => {
                              theaterFoley.playClick("brass");
                              setCgOverlayPath(displayedStageTurn.cgPath ?? null);
                            }}
                            title="点击全屏鉴赏本幕插画"
                            className="group relative block w-full overflow-hidden rounded-[7px] border border-[#C5A265]/38 bg-[#EFE5D1] cursor-zoom-in"
                          >
                            <img
                              src={convertFileSrc(displayedStageTurn.cgPath)}
                              alt={`CAPUT ${toRomanNumeral(displayedPageNumber)} 剧情插画`}
                              className="w-full max-h-[260px] object-cover transition-transform duration-300 group-hover:scale-[1.015]"
                            />
                            <span className="pointer-events-none absolute right-2 bottom-2 rounded-full border border-[#E5C98E]/70 bg-[#231B16]/72 px-2 py-0.5 text-[10px] text-[#F9F2E4] opacity-0 transition-opacity group-hover:opacity-100">
                              点击全屏赏阅
                            </span>
                          </button>
                          <figcaption className="mt-1.5 flex items-center justify-between px-1 text-[10.5px] text-[#826C4F]">
                            <span className="italic">
                              ✦ CAPUT {toRomanNumeral(displayedPageNumber)} · 本幕剧情插画
                            </span>
                            <div className="flex items-center gap-2.5 not-italic">
                              <button
                                type="button"
                                disabled={cgGenerating}
                                onClick={() => void handleOpenCgStudio()}
                                className="hover:text-[#7A2A34] disabled:opacity-45 cursor-pointer"
                                title="在插画工坊调整提示词、画幅或模型后重绘"
                              >
                                调整重绘
                              </button>
                              <button
                                type="button"
                                disabled={cgGenerating}
                                onClick={() =>
                                  void handleGenerateCg({
                                    force: true,
                                    size: drawingDraft.size ?? undefined,
                                    quality: drawingDraft.quality ?? undefined,
                                    provider: drawingDraft.provider,
                                    model: drawingDraft.model,
                                    useCardReference: drawingDraft.useCardReference,
                                  })
                                }
                                className="hover:text-[#7A2A34] disabled:opacity-45 cursor-pointer"
                                title="直接按当前配置强制重新绘制一版插画"
                              >
                                {cgGenerating ? "重绘中…" : "直接重绘"}
                              </button>
                              <button
                                type="button"
                                onClick={() => {
                                  theaterFoley.playClick("brass");
                                  setCgOverlayPath(displayedStageTurn.cgPath ?? null);
                                }}
                                className="text-[#38487E] hover:underline cursor-pointer"
                              >
                                全屏
                              </button>
                            </div>
                          </figcaption>
                        </figure>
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
            restoreDraft={restoreComposerDraft}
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

      {/* Unified Character-Card & Chapters Bookcase Drawer (Sunlit Parchment Grimoire) */}
      {drawerOpen && (
        <aside className="parchment-page absolute inset-y-0 left-0 z-40 w-[396px] max-w-[92vw] border-r border-[#C5A265]/65 p-4 flex flex-col gap-3 shadow-[14px_0_40px_rgba(68,50,30,0.22)] text-[#2F231D]">
          {/* Drawer Header */}
          <div className="flex items-center justify-between gap-2 border-b border-[#C5A265]/35 pb-2">
            <div className="min-w-0">
              <h2
                style={{ fontFamily: "var(--font-display)" }}
                className="text-[15px] font-semibold text-[#2F231D] truncate"
              >
                冒险谭 · 角色与卷宗
              </h2>
              <div className="text-[10px] text-[#8E6F42]">
                {cards.length} 位人物 · {sessions.length} 篇存档（自动记忆阅读进度）
              </div>
            </div>
            <button
              type="button"
              onClick={() => {
                theaterFoley.playDrawerRustle();
                setDrawerOpen(false);
              }}
              className="shrink-0 text-[#6F6256] hover:text-[#2F231D] text-xs font-medium cursor-pointer"
            >
              收起 ✕
            </button>
          </div>

          {/* Prominent Full-Width Filigree Card Import Button */}
          <div>
            <input
              ref={fileInputRef}
              type="file"
              accept=".png,.jpg,.jpeg,.webp,.json,.charx"
              className="hidden"
              onChange={(e) => void handleImportFiles(e.target.files)}
            />
            <GrimoireButton
              variant="seal"
              size="md"
              onClick={() => {
                theaterFoley.playClick("soft");
                fileInputRef.current?.click();
              }}
              title="导入酒馆角色卡 (PNG / CHARX / JPEG / WebP / JSON)"
              className="w-full py-2"
            >
              <span>✦</span>
              <span>导入酒馆角色卡（PNG / CHARX / JSON）</span>
            </GrimoireButton>
          </div>

          {/* Focused Active Session Strip (Preset & Memory Scope — zero duplicate Codex links) */}
          {activeSession && (
            <div className="border-b border-[#D8C39C] pb-2.5 flex flex-col gap-2 text-[11px]">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-1.5 min-w-0">
                  <button
                    type="button"
                    onClick={handleToggleMemoryScope}
                    className={`grimoire-stamp shrink-0 cursor-pointer ${
                      activeSession.memoryScope === "companion_shared" ? "" : "indigo"
                    }`}
                    title="记忆防火墙：外部角色卡独立存档、不污染主桌宠长期记忆"
                  >
                    {activeSession.memoryScope === "companion_shared" ? "共享记忆" : "记忆隔离"}
                  </button>
                  {activeSession.memoryScope === "companion_shared" && (
                    <button
                      type="button"
                      onClick={handleToggleFlowback}
                      className={`grimoire-stamp shrink-0 cursor-pointer ${
                        activeSession.flowbackOptIn ? "" : "brass"
                      }`}
                      title="是否允许本篇章剧情回流到主伴侣长期记忆"
                    >
                      {activeSession.flowbackOptIn ? "回流开" : "回流关"}
                    </button>
                  )}
                </div>
                {(theaterSnapshot?.presets?.length ?? 0) > 0 && (() => {
                  const currentPid =
                    activeSession.presetId ?? theaterSnapshot?.activePresetId ?? "";
                  const isGlobalDefault =
                    Boolean(currentPid) && currentPid === theaterSnapshot?.activePresetId;
                  return (
                    <div className="flex items-center gap-1 min-w-0">
                      <select
                        value={currentPid}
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
                        className="grimoire-ledger-input !w-auto max-w-[168px] !py-0.5 !text-[11px]"
                        title="切换本场使用的叙事预设"
                      >
                        {(theaterSnapshot?.presets ?? []).map((p) => (
                          <option key={p.id} value={p.id}>
                            预设：{p.name}
                          </option>
                        ))}
                      </select>
                      <button
                        type="button"
                        disabled={!currentPid || isGlobalDefault}
                        onClick={async () => {
                          if (!currentPid || isGlobalDefault) return;
                          try {
                            await theaterApi.setActivePreset(currentPid);
                            await refreshTheaterCatalog();
                            showNotice("已将该预设设为全局默认（后续新开篇章自动沿用）");
                          } catch (err) {
                            showNotice(`设为默认预设失败：${String(err)}`);
                          }
                        }}
                        className={`shrink-0 rounded-[4px] border px-1.5 py-0.5 text-[10px] transition-colors ${
                          isGlobalDefault
                            ? "border-[#C5A265]/45 bg-[#EFE4CE]/70 text-[#8A714C] cursor-default"
                            : "border-[#9C3845]/50 bg-[#FBF4E7] text-[#7A2A34] hover:bg-[#F3E2D4] cursor-pointer"
                        }`}
                        title={
                          isGlobalDefault
                            ? "当前预设已是全局默认，新开篇章会自动使用"
                            : "设为全局默认预设，后续所有新开角色卡篇章都会自动使用此预设"
                        }
                      >
                        {isGlobalDefault ? "全局默认" : "设为默认"}
                      </button>
                    </div>
                  );
                })()}
              </div>

              {(theaterSnapshot?.worldbooks?.length ?? 0) > 0 && (
                <div className="flex flex-wrap gap-1">
                  {(theaterSnapshot?.worldbooks ?? []).map((wb) => {
                    const normWbName = wb.name
                      .trim()
                      .replace(/\.json$/i, "")
                      .trim()
                      .toLowerCase();
                    const isCardLinked = Boolean(
                      normWbName &&
                        (activeCard?.linkedWorldbooks ?? []).some(
                          (link) =>
                            link
                              .trim()
                              .replace(/\.json$/i, "")
                              .trim()
                              .toLowerCase() === normWbName,
                        ),
                    );
                    const isManuallyMounted = (activeSession.worldbookIds ?? []).includes(wb.id);
                    const lockedAuto = wb.enabledGlobally || isCardLinked;
                    const mounted = lockedAuto || isManuallyMounted;
                    return (
                      <button
                        key={wb.id}
                        type="button"
                        disabled={lockedAuto}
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
                        title={
                          wb.enabledGlobally
                            ? "全局启用世界书（所有角色卡自动引用）"
                            : isCardLinked
                              ? "角色卡声明绑定的专用世界书（自动引用）"
                              : isManuallyMounted
                                ? "已挂载并按角色卡记住（同卡新开篇章自动沿用，点击取消）"
                                : "点击挂载到当前角色卡（自动按卡记忆）"
                        }
                        className={`grimoire-stamp ${
                          lockedAuto ? "cursor-default" : "cursor-pointer"
                        } ${mounted ? "" : "brass opacity-75"}`}
                      >
                        {wb.enabledGlobally
                          ? "★ "
                          : isCardLinked
                            ? "🔗 "
                            : isManuallyMounted
                              ? "✓ "
                              : "+ "}
                        {wb.name}
                      </button>
                    );
                  })}
                </div>
              )}
            </div>
          )}

          {/* Unified Search Input (Ruled Manuscript Field) */}
          <input
            type="search"
            value={drawerSearch}
            onChange={(e) => setDrawerSearch(e.target.value)}
            placeholder="检索角色名或篇章标题……"
            className="grimoire-ledger-input !text-[11.5px]"
          />

          {/* Unified Character-Card Bookcase (`角色卡 -> 嵌套篇章`) */}
          <div className="flex-1 min-h-0 overflow-y-auto flex flex-col gap-2 pr-1">
            {bookcaseData.entries.map(({ card, sessions: cardSessions, isCurrentCard }) => {
              const expanded = Boolean(expandedCardIds[card.id] || drawerSearch.trim());
              const greetingCount = 1 + (card.alternateGreetings?.length ?? 0);
              const selectedGreetingIdx = greetingSelections[card.id] ?? 0;
              const isEditingVoice = editingVoiceCardId === card.id;
              const thumbPath = resolveCardExpressionSprite(card, "gentle");
              const thumbSrc = thumbPath ? convertFileSrc(thumbPath) : null;
              const latestCardSession = cardSessions[0] ?? null;

              return (
                <div
                  key={card.id}
                  className={`grimoire-folio-pane transition-colors ${
                    isCurrentCard
                      ? "!border-[#8E3535]/60 shadow-[inset_3px_0_0_#8E3535]"
                      : "hover:!border-[#B08A4E]/75"
                  }`}
                >
                  {/* Card Accordion Header */}
                  <div className="flex items-center gap-2.5 px-2.5 py-2">
                    <button
                      type="button"
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        setExpandedCardIds((prev) => ({ ...prev, [card.id]: !expanded }));
                      }}
                      className="flex min-w-0 flex-1 items-center gap-2.5 text-left cursor-pointer"
                    >
                      <div className="h-9 w-9 shrink-0 overflow-hidden rounded-[2px] border border-[#C5A265]/65 bg-[#F3EBD8] flex items-center justify-center">
                        {thumbSrc ? (
                          <img
                            src={thumbSrc}
                            alt={card.name}
                            className="h-full w-full object-cover"
                          />
                        ) : (
                          <img
                            src={elainaLineartFace}
                            alt={card.name}
                            className="h-full w-full object-cover opacity-85"
                            style={{ mixBlendMode: "multiply" }}
                          />
                        )}
                      </div>
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-1.5">
                          <span
                            style={{ fontFamily: "var(--font-display)" }}
                            className="truncate text-[12.5px] font-semibold text-[#2F231D]"
                          >
                            {card.name}
                          </span>
                          <span className="shrink-0 text-[10px] text-[#8E6F42]">
                            {expanded ? "▴" : "▾"}
                          </span>
                        </div>
                        <div className="mt-0.5 flex items-center gap-1.5 text-[10px] text-[#6E5C4B]">
                          <span>
                            {card.memoryScope === "companion_shared" ? "主伴侣" : "酒馆卡"}
                          </span>
                          <span>·</span>
                          <span>世界书 {card.lorebook.length}</span>
                          <span>·</span>
                          <span className="font-medium text-[#7A5926]">
                            {cardSessions.length} 卷
                          </span>
                        </div>
                      </div>
                    </button>

                    {/* Primary One-Click Action: Continue latest or Start first */}
                    {isCurrentCard ? (
                      <span className="grimoire-stamp shrink-0">阅读中</span>
                    ) : latestCardSession ? (
                      <GrimoireButton
                        variant="parchment"
                        size="xs"
                        onClick={() => void handleSelectSession(latestCardSession.id)}
                        className="shrink-0"
                        title={`继续阅读「${latestCardSession.title}」`}
                      >
                        继续
                      </GrimoireButton>
                    ) : (
                      <GrimoireButton
                        variant="seal"
                        size="xs"
                        onClick={() => void handleCreateSessionForCard(card.id)}
                        className="shrink-0"
                      >
                        开始
                      </GrimoireButton>
                    )}
                  </div>

                  {/* Expanded Nested Sessions + Card Utilities */}
                  {expanded && (
                    <div className="border-t border-[#D8C39C]/75 bg-[#FAF4E7]/85 px-2.5 py-2 space-y-2">
                      {/* Nested Session Archives for This Character */}
                      {cardSessions.length > 0 ? (
                        <div className="divide-y divide-[#E4D5B8]/65">
                          {cardSessions.map((s) => {
                            const isCurrentSess = activeSession?.id === s.id;
                            const isConfirmingDel = confirmDeleteSessionId === s.id;
                            const isRenaming = renamingSessionId === s.id;
                            return (
                              <div
                                key={s.id}
                                className={`group/sess flex items-center gap-1.5 px-2 py-1.5 transition-colors ${
                                  isCurrentSess
                                    ? "bg-[#F3E5D8]/75 shadow-[inset_2px_0_0_#8E3535]"
                                    : "hover:bg-[#F3E9D6]/65"
                                }`}
                              >
                                {isRenaming ? (
                                  <div className="flex min-w-0 flex-1 items-center gap-1">
                                    <input
                                      type="text"
                                      autoFocus
                                      value={renameSessionDraft}
                                      onChange={(e) => setRenameSessionDraft(e.target.value)}
                                      onKeyDown={(e) => {
                                        if (e.key === "Enter") void handleRenameSession(s.id);
                                        else if (e.key === "Escape") setRenamingSessionId(null);
                                      }}
                                      className="min-w-0 flex-1 rounded border border-[#38487E]/55 bg-[#FFFDF8] px-1.5 py-0.5 text-[11px] text-[#2F231D] focus:outline-none"
                                    />
                                    <button
                                      type="button"
                                      onClick={() => void handleRenameSession(s.id)}
                                      className="shrink-0 rounded bg-[#38487E] px-1.5 py-0.5 text-[10px] text-[#FFF8EC] cursor-pointer"
                                    >
                                      存
                                    </button>
                                    <button
                                      type="button"
                                      onClick={() => setRenamingSessionId(null)}
                                      className="shrink-0 rounded border border-[#D4C2A2] px-1 py-0.5 text-[10px] text-[#6B5A48] cursor-pointer"
                                    >
                                      ✕
                                    </button>
                                  </div>
                                ) : (
                                  <>
                                    <button
                                      type="button"
                                      onClick={() => void handleSelectSession(s.id)}
                                      className="min-w-0 flex-1 text-left cursor-pointer"
                                    >
                                      <div className="flex items-center gap-1.5 min-w-0">
                                        <span className="truncate text-[11.5px] font-medium text-[#2F231D]">
                                          {s.title}
                                        </span>
                                        {typeof s.greetingIndex === "number" && (
                                          <span className="shrink-0 rounded border border-[#C5A265]/55 bg-[#F4E9D6] px-1 py-[0.5px] text-[9.5px] font-medium text-[#7A4F24]">
                                            开场白 {s.greetingIndex + 1}
                                          </span>
                                        )}
                                      </div>
                                      <div className="mt-0.5 text-[10px] text-[#7D6C5C]">
                                        共 {s.turnCount} 幕
                                        {s.updatedAt ? ` · ${formatRelativeTimeShort(s.updatedAt)}` : ""}
                                      </div>
                                      {s.openingPreview && (
                                        <div className="mt-0.5 truncate font-serif text-[10px] text-[#8E7B64]">
                                          {s.openingPreview}
                                        </div>
                                      )}
                                    </button>

                                    {isConfirmingDel ? (
                                      <div className="flex shrink-0 items-center gap-1">
                                        <button
                                          type="button"
                                          onClick={() => void handleDeleteSession(s.id)}
                                          className="rounded bg-[#8E2D2D] px-1.5 py-0.5 text-[10px] font-medium text-[#FFF8EC] hover:bg-[#742222] cursor-pointer"
                                        >
                                          确认删
                                        </button>
                                        <button
                                          type="button"
                                          onClick={() => setConfirmDeleteSessionId(null)}
                                          className="rounded border border-[#D4C2A2] bg-[#FAF5EA] px-1 py-0.5 text-[10px] text-[#6B5A48] cursor-pointer"
                                        >
                                          取消
                                        </button>
                                      </div>
                                    ) : (
                                      <div className="flex shrink-0 items-center gap-0.5 opacity-45 group-hover/sess:opacity-100 transition-opacity">
                                        <button
                                          type="button"
                                          onClick={() => {
                                            theaterFoley.playClick("soft");
                                            setConfirmDeleteSessionId(null);
                                            setRenamingSessionId(s.id);
                                            setRenameSessionDraft(s.title);
                                          }}
                                          title="重命名此篇章"
                                          className="rounded px-1 py-0.5 text-[10.5px] text-[#6E5A44] hover:bg-[#EDE2CC] hover:text-[#2F231D] cursor-pointer"
                                        >
                                          ✎
                                        </button>
                                        <button
                                          type="button"
                                          onClick={() => {
                                            theaterFoley.playClick("soft");
                                            setRenamingSessionId(null);
                                            setConfirmDeleteSessionId(s.id);
                                          }}
                                          title="删除此篇章存档"
                                          className="rounded px-1.5 py-0.5 text-[10px] text-[#8E6F42] hover:bg-[#FBEDE9] hover:text-[#8E2D2D] cursor-pointer"
                                        >
                                          删除
                                        </button>
                                      </div>
                                    )}
                                  </>
                                )}
                              </div>
                            );
                          })}
                        </div>
                      ) : (
                        <div className="px-1 text-[10.5px] text-[#8B7A68]">
                          尚无存档，点击下方「+ 新开一篇」开启新旅程。
                        </div>
                      )}

                      {/* Card Footer Utilities: + New Session / Greeting Switcher / Voice / Remove Card */}
                      <div className="flex flex-wrap items-center justify-between gap-1.5 border-t border-[#E6D7BC] pt-1.5 text-[10.5px]">
                        <div className="flex items-center gap-1.5">
                          <button
                            type="button"
                            onClick={() => void handleCreateSessionForCard(card.id)}
                            className="rounded-md bg-[#9E3B49] hover:bg-[#862E3B] px-2 py-0.5 text-[10.5px] font-medium text-[#FAF7F2] cursor-pointer"
                          >
                            + 新开一篇
                          </button>
                          {greetingCount > 1 && (
                            <button
                              type="button"
                              onClick={() => {
                                theaterFoley.playClick("soft");
                                setGreetingSelections((prev) => ({
                                  ...prev,
                                  [card.id]: (selectedGreetingIdx + 1) % greetingCount,
                                }));
                              }}
                              title="切换新开篇章时使用的候选开场白版本"
                              className="rounded-md border border-[#C5A265]/45 bg-[#F4ECE0] px-1.5 py-0.5 text-[10px] text-[#5C4936] hover:border-[#38487E]/50 hover:text-[#38487E] cursor-pointer"
                            >
                              开场白 {selectedGreetingIdx + 1}/{greetingCount} ↻
                            </button>
                          )}
                        </div>

                        <div className="flex items-center gap-1">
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
                            className={`rounded-md border px-1.5 py-0.5 text-[10px] cursor-pointer ${
                              isEditingVoice
                                ? "border-[#38487E]/55 bg-[#E6ECF8] text-[#2D4178]"
                                : "border-[#C5A265]/40 bg-[#F4ECE0] text-[#5C4B3B] hover:border-[#A88652]"
                            }`}
                          >
                            声线
                          </button>
                          {card.id !== "companion.elaina" &&
                            (confirmDeleteCardId === card.id ? (
                              <button
                                type="button"
                                onClick={() => void handleDeleteCard(card.id)}
                                className="rounded-md bg-[#8E2D2D] px-1.5 py-0.5 text-[10px] font-medium text-[#FFF8EC] cursor-pointer"
                              >
                                确认移卡
                              </button>
                            ) : (
                              <button
                                type="button"
                                onClick={() => {
                                  theaterFoley.playClick("soft");
                                  setConfirmDeleteCardId(card.id);
                                }}
                                className="rounded-md border border-transparent px-1.5 py-0.5 text-[10px] text-[#8E6F42] hover:border-[#D49D96] hover:bg-[#FBEDE9] hover:text-[#8E2D2D] cursor-pointer"
                              >
                                移卡
                              </button>
                            ))}
                        </div>
                      </div>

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
                  )}
                </div>
              );
            })}

            {bookcaseData.entries.length === 0 && bookcaseData.orphanedSessions.length === 0 && (
              <div className="py-8 text-center text-xs text-[#8E7B68]">
                没有匹配「{drawerSearch}」的角色或篇章
              </div>
            )}

            {/* Orphaned Sessions belonging to removed character cards */}
            {bookcaseData.orphanedSessions.length > 0 && (
              <details className="rounded-xl border border-[#C5A265]/35 bg-[#F4ECDC]/70 p-2.5 text-[11px]">
                <summary className="cursor-pointer select-none font-medium text-[#7A6347]">
                  已移除角色的旧档（{bookcaseData.orphanedSessions.length}）
                </summary>
                <div className="mt-2 space-y-1">
                  {bookcaseData.orphanedSessions.map((s) => {
                    const isConfirmingDel = confirmDeleteSessionId === s.id;
                    return (
                      <div
                        key={s.id}
                        className="flex items-center gap-1.5 rounded-lg border border-[#DFCFAF] bg-[#FAF5E9] px-2.5 py-1.5"
                      >
                        <button
                          type="button"
                          onClick={() => void handleSelectSession(s.id)}
                          className="min-w-0 flex-1 text-left cursor-pointer"
                        >
                          <div className="truncate font-medium text-[#2F231D]">{s.title}</div>
                          <div className="text-[10px] text-[#7D6C5C]">共 {s.turnCount} 幕</div>
                        </button>
                        {isConfirmingDel ? (
                          <button
                            type="button"
                            onClick={() => void handleDeleteSession(s.id)}
                            className="shrink-0 rounded bg-[#8E2D2D] px-1.5 py-0.5 text-[10px] text-[#FFF8EC] cursor-pointer"
                          >
                            确认删
                          </button>
                        ) : (
                          <button
                            type="button"
                            onClick={() => setConfirmDeleteSessionId(s.id)}
                            className="shrink-0 rounded px-1.5 py-0.5 text-[10px] text-[#8E6F42] hover:text-[#8E2D2D] cursor-pointer"
                          >
                            删除
                          </button>
                        )}
                      </div>
                    );
                  })}
                </div>
              </details>
            )}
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

          <React.Suspense
            fallback={
              <div className="flex h-40 items-center justify-center text-xs text-[#7D6E5F]">
                正在展开脉络树…
              </div>
            }
          >
            <TheaterBranchTree
              nodes={storyNodes}
              activeLeafId={activeSession.activeLeafId}
              currentPageNodeId={currentStoryNode?.id}
              busy={sending}
              onSelectNode={handleBranchTreeSelect}
              onDeleteNode={handleBranchTreeDelete}
            />
          </React.Suspense>
        </aside>
      )}

      {/* Story Notes & Long-Term Compaction Slide-Over (`备忘`: Chronicles / Persona / Author's Note @D) */}
      {notesOpen && activeSession && (
        <aside
          className={`grimoire-sheet absolute right-3 top-[52px] bottom-3 z-40 max-w-[94vw] flex flex-col text-[#2F2418] overflow-hidden transition-[width] duration-200 ${
            notesTab === "tables" ? "w-[580px]" : "w-[436px]"
          }`}
        >
          <div className="flex items-center justify-between border-b border-[#D8C29B] bg-[#F4E9D6]/65 px-4 py-2.5">
            <div>
              <div
                style={{ fontFamily: "var(--font-display)" }}
                className="text-[14px] font-semibold tracking-[0.06em] text-[#332418]"
              >
                ✦ 剧情备忘与长篇卷宗
              </div>
              <div className="text-[10.5px] text-[#7D6A50]">
                仅对当前篇章生效 · 批量归档隐藏保缓存 · 结构化记忆表册
              </div>
            </div>
            <button
              type="button"
              onClick={() => setNotesOpen(false)}
              className="px-1.5 py-0.5 text-[12px] text-[#7D6A50] hover:text-[#2F2418] cursor-pointer"
            >
              ✕
            </button>
          </div>

          <div className="grimoire-subtab-bar px-4 pt-1.5 bg-[#F8F1E2]/75">
            <button
              type="button"
              onClick={() => setNotesTab("chronicles")}
              className={`grimoire-subtab ${notesTab === "chronicles" ? "active" : ""}`}
            >
              ✦ 卷宗压缩 ({branchChronicleStats.onBranch.length})
            </button>
            <button
              type="button"
              onClick={() => setNotesTab("tables")}
              className={`grimoire-subtab ${notesTab === "tables" ? "active" : ""}`}
            >
              ▤ 记忆表册
              {activeSession.memoryTableEnabled
                ? ` (${(activeSession.memoryTables ?? []).reduce((a, t) => a + t.rows.length, 0)})`
                : ""}
            </button>
            <button
              type="button"
              onClick={() => setNotesTab("persona")}
              className={`grimoire-subtab ${notesTab === "persona" ? "active" : ""}`}
            >
              ◆ 人设 · 作者注
            </button>
          </div>

          {notesTab === "tables" ? (
            <TheaterMemoryLedgerPanel
              tables={activeSession.memoryTables ?? []}
              enabled={Boolean(activeSession.memoryTableEnabled)}
              autoExtract={activeSession.memoryTableAutoExtract ?? true}
              updateMode={
                activeSession.memoryTableUpdateMode ??
                (activeSession.memoryTableAutoExtract === false ? "manual" : "sidecar")
              }
              busy={savingMemoryTables}
              refreshing={refreshingMemoryTables}
              onUpdate={handleUpdateMemoryTables}
              onRefreshWithAi={handleRefreshMemoryTables}
            />
          ) : notesTab === "chronicles" ? (
            <div className="flex-1 min-h-0 overflow-y-auto space-y-4 p-4 text-[12px]">
              {/* Live Context Compaction Meter + Primary Actions */}
              <div className="border-b border-[#DECBA8] pb-3 space-y-2.5">
                <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] text-[#5D4A35]">
                  <span>
                    本分支共 <strong className="font-mono text-[#2F231D]">{totalPages}</strong> 幕 ·
                    已归档隐藏{" "}
                    <strong className="font-mono text-[#38487E]">
                      {branchChronicleStats.hiddenCount}
                    </strong>{" "}
                    幕 · 活跃原文{" "}
                    <strong className="font-mono text-[#8E3535]">
                      {branchChronicleStats.unarchivedCount}
                    </strong>{" "}
                    幕
                  </span>
                </div>

                {branchChronicleStats.archiveRecommended && (
                  <div className="border-l-2 border-[#8E3535] bg-[#F4E6D8]/70 px-2.5 py-1.5 text-[11px] text-[#6E262E]">
                    未归档原文已达批次水位，建议点击下方「批量归档」锁入卷宗，保持前端 Prompt 静止以维持高缓存命中。
                  </div>
                )}

                <div className="flex flex-wrap items-center gap-2">
                  <GrimoireButton
                    variant="seal"
                    size="sm"
                    disabled={
                      archivingBatch ||
                      sending ||
                      branchChronicleStats.nextBatchCount < 1
                    }
                    onClick={() => void handleArchiveBatch()}
                    title="将最早一批未归档旧幕压成锁定「小总结」并隐藏其原文"
                  >
                    {archivingBatch
                      ? "正在编纂卷宗…"
                      : branchChronicleStats.nextBatchCount > 0
                        ? `✦ 批量归档前 ${branchChronicleStats.nextBatchCount} 幕（小总结）`
                        : `保留最近 ${compactionDraft.keepRecentRawChapters} 幕内暂无需归档`}
                  </GrimoireButton>
                  <GrimoireButton
                    variant="parchment"
                    size="sm"
                    disabled={
                      consolidatingChronicles ||
                      sending ||
                      branchChronicleStats.activeSmallCount < 2
                    }
                    onClick={() => void handleConsolidateChronicles()}
                    title="当本分支积累 ≥2 条小总结时，可合并压缩为一条阶段大总结"
                  >
                    {consolidatingChronicles
                      ? "合并大总结中…"
                      : `✦ 合并大总结 (${branchChronicleStats.activeSmallCount})`}
                  </GrimoireButton>
                </div>
              </div>

              {/* Active Branch Chronicle Cards */}
              <div className="space-y-2.5">
                <div className="grimoire-section-rule justify-between">
                  <span>当前分支已锁定卷宗</span>
                  <span className="font-normal text-[10px] text-[#8A7455]">
                    回退分岔自动隔离不同时间线
                  </span>
                </div>

                {branchChronicleStats.onBranch.length === 0 ? (
                  <div className="border border-dashed border-[#D6C19B] bg-[#FBF6EA]/70 px-3 py-4 text-center text-[11px] leading-relaxed text-[#7F6B51]">
                    暂无归档卷宗。长对话超过{" "}
                    <span className="font-mono">
                      {compactionDraft.keepRecentRawChapters + compactionDraft.archiveBatchSize}
                    </span>{" "}
                    幕时，批量压成「小总结」并隐藏旧原文，即可长篇不失忆且保住云端 Prompt Cache。
                  </div>
                ) : (
                  <div className="divide-y divide-[#E2D0B0]/85 border-y border-[#D8C29B]/80">
                    {branchChronicleStats.onBranch.map((entry) => {
                      const isEditing = editingChronicleId === entry.id;
                      return (
                        <div key={entry.id} className="py-2.5 space-y-1.5">
                          <div className="flex items-center justify-between gap-2">
                            <div className="flex min-w-0 items-center gap-1.5">
                              <span
                                className={`grimoire-stamp shrink-0 ${
                                  entry.tier === "grand" ? "" : "indigo"
                                }`}
                              >
                                {entry.tier === "grand" ? "大总结" : "小总结"}
                              </span>
                              <span className="truncate font-semibold text-[#2F231D]">
                                {entry.title}
                              </span>
                              {entry.coveredNodeIds.length > 0 && (
                                <span className="shrink-0 font-mono text-[10px] text-[#8C7554]">
                                  {entry.coveredNodeIds.length} 幕
                                </span>
                              )}
                            </div>
                            <div className="flex shrink-0 items-center gap-1.5 text-[10.5px]">
                              <button
                                type="button"
                                onClick={() => void handleToggleChronicleHide(entry)}
                                className={`cursor-pointer px-1.5 py-0.5 border text-[10px] ${
                                  entry.hideCoveredTurns
                                    ? "border-[#38487E]/45 bg-[#38487E]/10 text-[#2E3C6C]"
                                    : "border-[#C5A265]/45 bg-[#F5ECD9] text-[#7D6648]"
                                }`}
                                title="切换是否对模型隐藏该卷宗覆盖的原始楼层（仅影响上下文，不影响翻书回看）"
                              >
                                {entry.hideCoveredTurns ? "已隐藏原文" : "保留原文"}
                              </button>
                            </div>
                          </div>

                          {isEditing ? (
                            <div className="space-y-2 pt-1">
                              <input
                                type="text"
                                value={editingChronicleTitle}
                                onChange={(e) => setEditingChronicleTitle(e.target.value)}
                                className="grimoire-ledger-input !text-[11.5px]"
                              />
                              <textarea
                                rows={5}
                                value={editingChronicleContent}
                                onChange={(e) => setEditingChronicleContent(e.target.value)}
                                className="grimoire-ledger-area font-serif !text-[11.5px] resize-y"
                              />
                              <div className="flex justify-end gap-2">
                                <GrimoireButton
                                  variant="subtle"
                                  size="xs"
                                  onClick={() => setEditingChronicleId(null)}
                                >
                                  取消
                                </GrimoireButton>
                                <GrimoireButton
                                  variant="seal"
                                  size="xs"
                                  onClick={() => void handleSaveChronicleEdit()}
                                >
                                  保存修订
                                </GrimoireButton>
                              </div>
                            </div>
                          ) : (
                            <>
                              <p className="font-serif text-[11.5px] leading-[1.65] text-[#463626] whitespace-pre-wrap select-text">
                                {entry.content}
                              </p>
                              <div className="flex flex-wrap items-center justify-end gap-2.5 pt-0.5 text-[10.5px]">
                                <button
                                  type="button"
                                  onClick={() => {
                                    setEditingChronicleId(entry.id);
                                    setEditingChronicleTitle(entry.title);
                                    setEditingChronicleContent(entry.content);
                                  }}
                                  className="text-[#6E5941] hover:text-[#2F231D] cursor-pointer"
                                >
                                  编辑
                                </button>
                                <button
                                  type="button"
                                  onClick={() => void handlePromoteChronicle(entry)}
                                  className="text-[#38487E] hover:underline cursor-pointer"
                                  title="将此段重要剧情固化为当前角色卡的记忆世界书词条"
                                >
                                  固化至世界书
                                </button>
                                <button
                                  type="button"
                                  onClick={() => void handleDeleteChronicle(entry)}
                                  className="text-[#9E3B49] hover:underline cursor-pointer"
                                  title="删除该卷宗并恢复其覆盖的原始幕次进入上下文"
                                >
                                  撤销归档
                                </button>
                              </div>
                            </>
                          )}
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>

              {/* Quiet Compaction Strategy Controls (Zero Accordions) */}
              <div className="space-y-2.5 border-t border-[#DECBA8] pt-3">
                <div className="grimoire-section-rule">
                  <span>压缩策略与专用书记官模型</span>
                </div>

                <div className="space-y-2">
                  <div className="flex items-start gap-2">
                    <GrimoireCheckbox
                      checked={compactionDraft.pruneOldStatusBlocks}
                      onChange={(checked) =>
                        setCompactionDraft((prev) => ({
                          ...prev,
                          pruneOldStatusBlocks: checked,
                        }))
                      }
                      ariaLabel="历史旧状态块自动减脂"
                      className="mt-0.5 shrink-0"
                    />
                    <button
                      type="button"
                      onClick={() =>
                        setCompactionDraft((prev) => ({
                          ...prev,
                          pruneOldStatusBlocks: !prev.pruneOldStatusBlocks,
                        }))
                      }
                      className="text-left text-[11.5px] leading-snug text-[#3E2F20] cursor-pointer"
                    >
                      历史旧 <code className="font-mono text-[10.5px]">[STATUS]</code> 自动减脂
                      <span className="ml-1 text-[10.5px] text-[#836C4E]">
                        （仅保留最新 {compactionDraft.keepRecentStatusTurns} 轮状态块）
                      </span>
                    </button>
                  </div>
                  <div className="flex items-start gap-2">
                    <GrimoireCheckbox
                      checked={compactionDraft.autoArchiveEnabled}
                      onChange={(checked) =>
                        setCompactionDraft((prev) => ({
                          ...prev,
                          autoArchiveEnabled: checked,
                        }))
                      }
                      ariaLabel="满批次后后台自动归档"
                      className="mt-0.5 shrink-0"
                    />
                    <button
                      type="button"
                      onClick={() =>
                        setCompactionDraft((prev) => ({
                          ...prev,
                          autoArchiveEnabled: !prev.autoArchiveEnabled,
                        }))
                      }
                      className="text-left text-[11.5px] leading-snug text-[#3E2F20] cursor-pointer"
                    >
                      满批次后后台自动归档
                      <span className="ml-1 text-[10.5px] text-[#836C4E]">
                        （默认关闭，开启后每满一批异步压卷）
                      </span>
                    </button>
                  </div>
                  <div className="flex items-start gap-2">
                    <GrimoireCheckbox
                      checked={compactionDraft.historyRagEnabled ?? true}
                      onChange={(checked) =>
                        setCompactionDraft((prev) => ({
                          ...prev,
                          historyRagEnabled: checked,
                        }))
                      }
                      ariaLabel="远古剧情精准召回 (本分支历史 RAG)"
                      className="mt-0.5 shrink-0"
                    />
                    <button
                      type="button"
                      onClick={() =>
                        setCompactionDraft((prev) => ({
                          ...prev,
                          historyRagEnabled: !(prev.historyRagEnabled ?? true),
                        }))
                      }
                      className="text-left text-[11.5px] leading-snug text-[#3E2F20] cursor-pointer"
                    >
                      远古剧情精准召回（本分支历史 RAG）
                      <span className="ml-1 text-[10.5px] text-[#836C4E]">
                        （自动检索已归档与窗口外原文片段，严格不跨分支）
                      </span>
                    </button>
                  </div>
                </div>

                <div className="flex flex-wrap items-center gap-x-4 gap-y-2 text-[11px] text-[#5C4934]">
                  <label className="inline-flex items-center gap-1.5">
                    <span>每批归档</span>
                    <input
                      type="number"
                      min={3}
                      max={50}
                      value={compactionDraft.archiveBatchSize}
                      onChange={(e) =>
                        setCompactionDraft((prev) => ({
                          ...prev,
                          archiveBatchSize: Math.max(
                            3,
                            Math.min(50, Number(e.target.value) || 10),
                          ),
                        }))
                      }
                      className="grimoire-ledger-input !w-12 !px-1 !py-0.5 text-center font-mono !text-[11px]"
                    />
                    <span>幕</span>
                  </label>
                  <label className="inline-flex items-center gap-1.5">
                    <span>保留原文</span>
                    <input
                      type="number"
                      min={2}
                      max={40}
                      value={compactionDraft.keepRecentRawChapters}
                      onChange={(e) =>
                        setCompactionDraft((prev) => ({
                          ...prev,
                          keepRecentRawChapters: Math.max(
                            2,
                            Math.min(40, Number(e.target.value) || 6),
                          ),
                        }))
                      }
                      className="grimoire-ledger-input !w-12 !px-1 !py-0.5 text-center font-mono !text-[11px]"
                    />
                    <span>幕</span>
                  </label>
                  <label className="inline-flex items-center gap-1.5">
                    <span>状态留存</span>
                    <input
                      type="number"
                      min={0}
                      max={12}
                      value={compactionDraft.keepRecentStatusTurns}
                      onChange={(e) =>
                        setCompactionDraft((prev) => ({
                          ...prev,
                          keepRecentStatusTurns: Math.max(
                            0,
                            Math.min(12, Number(e.target.value) || 0),
                          ),
                        }))
                      }
                      className="grimoire-ledger-input !w-10 !px-1 !py-0.5 text-center font-mono !text-[11px]"
                    />
                    <span>轮</span>
                  </label>
                </div>

                <label className="block space-y-1">
                  <span className="text-[11px] text-[#6E5941]">
                    专用摘要模型（可选，推荐便宜快速模型如 Flash）
                  </span>
                  <select
                    value={
                      compactionDraft.summaryProvider && compactionDraft.summaryModel
                        ? `${compactionDraft.summaryProvider}::${compactionDraft.summaryModel}`
                        : ""
                    }
                    onChange={(e) => {
                      const v = e.target.value;
                      if (!v) {
                        setCompactionDraft((prev) => ({
                          ...prev,
                          summaryProvider: null,
                          summaryModel: null,
                        }));
                        return;
                      }
                      const idx = v.indexOf("::");
                      if (idx > 0) {
                        setCompactionDraft((prev) => ({
                          ...prev,
                          summaryProvider: v.slice(0, idx),
                          summaryModel: v.slice(idx + 2),
                        }));
                      }
                    }}
                    className="grimoire-ledger-input !text-[11.5px]"
                  >
                    <option value="">跟随当前篇章主模型（{effectiveModel || "默认"}）</option>
                    {availableModelGroups.map((g) => (
                      <optgroup key={g.provider} label={g.provider}>
                        {g.models.map((m) => (
                          <option key={`${g.provider}::${m}`} value={`${g.provider}::${m}`}>
                            {g.provider} · {m}
                          </option>
                        ))}
                      </optgroup>
                    ))}
                  </select>
                </label>
              </div>
            </div>
          ) : (
            <div className="flex-1 min-h-0 overflow-y-auto space-y-5 p-4 text-[12px]">
              {/* 1. Active Session Persona */}
              <div className="space-y-2">
                <div className="grimoire-section-rule justify-between">
                  <div className="flex items-center gap-2">
                    <span>I</span>
                    <label>
                      玩家人设（<code className="font-mono text-[10.5px]">{"{{user}}"}</code>）
                    </label>
                  </div>
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      setNotesOpen(false);
                      setCodexInitialSection("personas");
                      setCodexOpen(true);
                    }}
                    className="text-[10.5px] font-normal text-[#7A2A34] hover:underline cursor-pointer"
                  >
                    管理人设档案 →
                  </button>
                </div>
                <select
                  value={notePersonaDraft}
                  onChange={(e) => setNotePersonaDraft(e.target.value)}
                  className="grimoire-ledger-input !text-[12px]"
                >
                  <option value="">
                    跟随全局默认（
                    {theaterSnapshot?.personas?.find(
                      (p) => p.id === theaterSnapshot?.defaultPersonaId,
                    )?.name ?? "旅人"}
                    ）
                  </option>
                  <option value={THEATER_PERSONA_CARD_NATIVE_ID}>
                    ✦ 跟随卡内自带身份（不注入外部人设描述）
                  </option>
                  {(theaterSnapshot?.personas ?? []).map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.name}
                      {p.description.trim() ? ` · ${p.description.trim().slice(0, 18)}` : ""}
                    </option>
                  ))}
                </select>
                {notePersonaDraft === THEATER_PERSONA_CARD_NATIVE_ID && (
                  <p className="text-[10.5px] leading-relaxed text-[#7A5B3A] bg-[#F4EAD8]/75 border border-[#C9B38C]/50 rounded-[3px] px-2.5 py-1.5">
                    已关闭外部人设描述注入，本篇完全遵循角色卡与世界书自带的主角身份；保存后该卡下次新开篇章将自动沿用此设定。
                  </p>
                )}
                <div className="space-y-1 pt-0.5">
                  <div className="flex items-center justify-between text-[10.5px] text-[#6E5B45]">
                    <span>
                      本篇称呼覆盖（替换{" "}
                      <code className="font-mono text-[10px]">{"{{user}}"}</code>，留空沿用上方人设名）
                    </span>
                    <span className="text-[10px] text-[#8E775E]">按卡记忆</span>
                  </div>
                  <input
                    type="text"
                    value={noteUserNameOverrideDraft}
                    onChange={(e) => setNoteUserNameOverrideDraft(e.target.value)}
                    placeholder={`留空沿用当前称呼（如：${
                      theaterSnapshot?.personas?.find(
                        (p) =>
                          p.id ===
                          (notePersonaDraft && notePersonaDraft !== THEATER_PERSONA_CARD_NATIVE_ID
                            ? notePersonaDraft
                            : theaterSnapshot?.defaultPersonaId),
                      )?.name ?? "旅人"
                    }）`}
                    className="grimoire-ledger-input !text-[12px]"
                  />
                </div>
              </div>

              {/* 2. Author's Note (@D) */}
              <div className="space-y-2">
                <div className="grimoire-section-rule justify-between">
                  <div className="flex items-center gap-2">
                    <span>II</span>
                    <span>作者注释（Author&apos;s Note）</span>
                  </div>
                  <div className="flex items-center gap-1.5 font-normal text-[10.5px] text-[#6E5B45]">
                    <span>@D</span>
                    <input
                      type="number"
                      min={0}
                      max={24}
                      value={noteDepthDraft}
                      onChange={(e) =>
                        setNoteDepthDraft(Math.max(0, Math.min(24, Number(e.target.value) || 0)))
                      }
                      className="grimoire-ledger-input !w-10 !px-1 !py-0.5 text-center font-mono !text-[11px]"
                      title="插入深度：0=最新消息之后，4=倒数第4条消息前（推荐 2~4）"
                    />
                    <select
                      value={noteRoleDraft}
                      onChange={(e) =>
                        setNoteRoleDraft(e.target.value as "system" | "user" | "assistant")
                      }
                      className="grimoire-ledger-input !w-auto !px-1 !py-0.5 !text-[10.5px]"
                    >
                      <option value="system">System</option>
                      <option value="user">User</option>
                      <option value="assistant">Assistant</option>
                    </select>
                  </div>
                </div>
                <textarea
                  rows={4}
                  value={noteAuthorDraft}
                  onChange={(e) => setNoteAuthorDraft(e.target.value)}
                  placeholder="例如：本幕保持黄昏细雨的细腻抒情笔调；强调角色克制中的暗流涌动，不要急于推进结局……"
                  className="grimoire-ledger-area font-serif resize-y"
                />
                <div className="text-[10px] leading-snug text-[#8C7554]">
                  自动插入倒数第 {noteDepthDraft} 条消息之前（推荐 @D2~@D4），用于稳住当前文风、节奏或短期伏笔，支持 CBS 宏。
                </div>
              </div>

              {/* 3. Freeform Story Summary / Notes */}
              <div className="space-y-2">
                <div className="grimoire-section-rule justify-between">
                  <div className="flex items-center gap-2">
                    <span>III</span>
                    <span>自由手记 / 补充前情</span>
                  </div>
                  <GrimoireButton
                    variant="parchment"
                    size="xs"
                    disabled={summarizingSession || sending || totalPages === 0}
                    onClick={() => void handleSummarizeCurrentSession()}
                    className="!text-[#7A2A34]"
                  >
                    {summarizingSession ? "提炼中…" : "✦ AI 快速提炼"}
                  </GrimoireButton>
                </div>
                <textarea
                  rows={6}
                  value={noteSummaryDraft}
                  onChange={(e) => setNoteSummaryDraft(e.target.value)}
                  placeholder="随时手写补充设定、临时约定或全局提要（会与左侧「卷宗压缩」共同注入历史记录之前）。"
                  className="grimoire-ledger-area font-serif resize-y"
                />
              </div>
            </div>
          )}

          {notesTab !== "tables" && (
            <div className="flex items-center justify-between gap-2 border-t border-[#D8C29B] bg-[#F4E9D6]/85 px-4 py-2.5">
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  setNotesOpen(false);
                  setCodexInitialSection("inspector");
                  setCodexOpen(true);
                }}
                className="theater-marginalia-btn !text-[11px] !text-[#38487E]"
              >
                拼装透视查看注入 →
              </button>
              <GrimoireButton
                variant="seal"
                size="md"
                disabled={savingNotes}
                onClick={() => void handleSaveStoryNotes()}
              >
                {savingNotes ? "保存中…" : "落笔保存"}
              </GrimoireButton>
            </div>
          )}
        </aside>
      )}

      {/* Sunlit Parchment Codex Overlay (`藏书阁`: Presets / Worldbooks / Regex / Prompt Inspector) */}
      {codexOpen && (
        <div className="absolute inset-x-3 bottom-3 top-[52px] z-40 shadow-[0_14px_40px_rgba(68,50,30,0.24)]">
          <React.Suspense
            fallback={
              <div className="parchment-page flex h-full w-full items-center justify-center rounded-2xl border border-[#C5A265]/45 text-xs text-[#7D6E5F]">
                正在打开藏书阁…
              </div>
            }
          >
            <TheaterCodexView
              snapshot={theaterSnapshot}
              activeSession={activeSession}
              activeCard={activeCard}
              initialSection={codexInitialSection}
              initialModelTarget={codexInitialModelTarget}
              onRefreshState={refreshTheaterCatalog}
              onSessionUpdated={(updated) => setActiveSession(updated)}
              onClose={() => {
                theaterFoley.playDrawerRustle();
                setCodexOpen(false);
                setCodexInitialModelTarget(null);
              }}
            />
          </React.Suspense>
        </div>
      )}

      {/* Sunlit Parchment Illustration Studio Modal (`✦ 本幕插画工坊`) */}
      {cgStudioOpen && (
        <div
          onClick={() => {
            if (!cgGenerating) {
              theaterFoley.playClick("soft");
              setCgStudioOpen(false);
            }
          }}
          className="absolute inset-0 z-50 flex items-center justify-center bg-[#231B16]/52 p-4"
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="grimoire-floating-card flex max-h-[88vh] w-full max-w-[660px] flex-col overflow-hidden rounded-[14px]"
          >
            {/* Header */}
            <div className="flex items-center justify-between border-b border-[#D8C29B] bg-[#F4E9D6]/90 px-4 py-2.5">
              <div className="flex items-center gap-2 min-w-0">
                <span className="text-[#9E3B49] text-[12px]">✦</span>
                <span
                  style={{ fontFamily: "var(--font-display)" }}
                  className="text-[14px] font-semibold tracking-[0.04em] text-[#2F231A]"
                >
                  本幕插画工坊
                </span>
                <span className="text-[11px] text-[#846D4E] truncate">
                  CAPUT {toRomanNumeral(displayedPageNumber)} · 兼容 OpenAI / Gemini / Vertex AI
                </span>
              </div>
              <button
                type="button"
                disabled={cgGenerating}
                onClick={() => {
                  theaterFoley.playClick("soft");
                  setCgStudioOpen(false);
                }}
                className="text-[12px] text-[#7D6A50] hover:text-[#2F2418] disabled:opacity-40 cursor-pointer"
              >
                ✕
              </button>
            </div>

            {/* Body */}
            <div className="flex-1 overflow-y-auto px-4 py-3.5 space-y-4 text-[12px] text-[#3B2E24]">
              {/* Section I: Compatible Provider & Model Route */}
              <div className="space-y-2">
                <div className="grimoire-section-rule justify-between">
                  <div className="flex items-center gap-2">
                    <span>I</span>
                    <span>绘图接口与模型（可覆盖全局魔力回路）</span>
                  </div>
                  <span className="text-[10.5px] font-normal text-[#7E684A]">
                    {(() => {
                      const effProv =
                        drawingDraft.provider || runtimeConfig?.image_primary?.provider || "";
                      const effModel =
                        drawingDraft.model || runtimeConfig?.image_primary?.model || "";
                      const found = compatibleDrawingProviders.find((p) => p.name === effProv);
                      if (!effProv || !effModel) return "尚未指定生图模型";
                      return `${found?.protocolLabel ?? "自定义"} · ${effProv} / ${effModel}`;
                    })()}
                  </span>
                </div>

                <div className="grid grid-cols-2 gap-2.5">
                  <div className="space-y-1">
                    <label className="block text-[10.5px] text-[#7A6447]">绘图供应商</label>
                    <select
                      value={drawingDraft.provider ?? ""}
                      onChange={(e) => {
                        const nextProv = e.target.value || null;
                        const match = compatibleDrawingProviders.find((p) => p.name === nextProv);
                        const firstImageModel = match?.models.find((m) => m.isImage)?.id ?? match?.models[0]?.id ?? null;
                        setDrawingDraft((prev) => ({
                          ...prev,
                          provider: nextProv,
                          model: nextProv ? firstImageModel : null,
                        }));
                      }}
                      className="grimoire-ledger-input w-full !py-1.5 !text-[12px]"
                    >
                      <option value="">
                        跟随全局魔力回路
                        {runtimeConfig?.image_primary?.provider && runtimeConfig?.image_primary?.model
                          ? `（${runtimeConfig.image_primary.provider} · ${runtimeConfig.image_primary.model}）`
                          : "（未配置）"}
                      </option>
                      {compatibleDrawingProviders.map((p) => (
                        <option key={p.name} value={p.name}>
                          {p.name} · {p.protocolLabel}
                        </option>
                      ))}
                    </select>
                  </div>

                  <div className="space-y-1">
                    <label className="block text-[10.5px] text-[#7A6447]">
                      生图模型（可下拉选择或直接填写模型 ID）
                    </label>
                    {drawingDraft.provider ? (
                      <div className="flex gap-1.5">
                        <input
                          type="text"
                          list="theater-drawing-model-list"
                          value={drawingDraft.model ?? ""}
                          onChange={(e) =>
                            setDrawingDraft((prev) => ({
                              ...prev,
                              model: e.target.value || null,
                            }))
                          }
                          placeholder="如 gemini-2.5-flash-image / imagen-3.0-generate-002 / gpt-image-1"
                          className="grimoire-ledger-input flex-1 !py-1.5 !text-[12px] font-mono"
                        />
                        <datalist id="theater-drawing-model-list">
                          {(
                            compatibleDrawingProviders.find((p) => p.name === drawingDraft.provider)
                              ?.models ?? []
                          ).map((m) => (
                            <option key={m.id} value={m.id}>
                              {m.isImage ? `${m.id}（推荐生图）` : m.id}
                            </option>
                          ))}
                        </datalist>
                      </div>
                    ) : (
                      <div className="rounded-[7px] border border-[#DFCEA9] bg-[#F6EFE0]/80 px-2.5 py-1.5 text-[11.5px] text-[#6E5C45]">
                        {runtimeConfig?.image_primary?.model
                          ? `全局模型：${runtimeConfig.image_primary.model}`
                          : "请在左侧选一个供应商，或前往「星相仪 → 魔力回路」配置全局绘图模型"}
                      </div>
                    )}
                  </div>
                </div>
              </div>

              {/* Section II: Framing, Reference & Policy */}
              <div className="space-y-2">
                <div className="grimoire-section-rule">
                  <span>II</span>
                  <span>画幅、参考图与风格</span>
                </div>

                <div className="grid grid-cols-2 gap-2.5">
                  <div className="space-y-1">
                    <label className="block text-[10.5px] text-[#7A6447]">画面尺寸 / 比例</label>
                    <select
                      value={drawingDraft.size ?? "1536x1024"}
                      onChange={(e) =>
                        setDrawingDraft((prev) => ({ ...prev, size: e.target.value }))
                      }
                      className="grimoire-ledger-input w-full !py-1.5 !text-[12px]"
                    >
                      <option value="1536x1024">横幅轻小说 3:2（1536×1024 · 推荐）</option>
                      <option value="1792x1024">宽银幕 16:9（1792×1024）</option>
                      <option value="1024x1536">竖幅立绘 2:3（1024×1536）</option>
                      <option value="1024x1792">长竖幅 9:16（1024×1792）</option>
                      <option value="1024x1024">方图 1:1（1024×1024）</option>
                      <option value="auto">由模型自动决定</option>
                    </select>
                  </div>

                  <div className="space-y-1">
                    <label className="block text-[10.5px] text-[#7A6447]">画质档位（OpenAI 接口生效）</label>
                    <select
                      value={drawingDraft.quality ?? "auto"}
                      onChange={(e) =>
                        setDrawingDraft((prev) => ({ ...prev, quality: e.target.value }))
                      }
                      className="grimoire-ledger-input w-full !py-1.5 !text-[12px]"
                    >
                      <option value="auto">自动（默认）</option>
                      <option value="standard">标准（standard）</option>
                      <option value="hd">高清（hd）</option>
                      <option value="high">高精细（high）</option>
                      <option value="medium">中等（medium）</option>
                    </select>
                  </div>
                </div>

                <div className="space-y-1">
                  <label className="block text-[10.5px] text-[#7A6447]">
                    固定画风前缀（可选，自动叠加在提炼提示词前）
                  </label>
                  <input
                    type="text"
                    value={drawingDraft.stylePrefix}
                    onChange={(e) =>
                      setDrawingDraft((prev) => ({ ...prev, stylePrefix: e.target.value }))
                    }
                    placeholder="例如：anime light novel watercolor illustration, warm sunlight, soft cel shading"
                    className="grimoire-ledger-input w-full !py-1.5 !text-[12px]"
                  />
                </div>

                <div className="grid grid-cols-3 gap-2 pt-0.5 text-[11.5px]">
                  <label className="flex items-center gap-1.5 cursor-pointer select-none">
                    <GrimoireCheckbox
                      checked={drawingDraft.useCardReference}
                      onChange={(checked) =>
                        setDrawingDraft((prev) => ({ ...prev, useCardReference: checked }))
                      }
                    />
                    <span title="外部角色卡将携带该卡自带头像/立绘作多图参考（绝不套用伊蕾娜人设）；仅原版伊蕾娜卡使用官方设定集">
                      携带角色立绘参考
                    </span>
                  </label>
                  <label className="flex items-center gap-1.5 cursor-pointer select-none">
                    <GrimoireCheckbox
                      checked={drawingDraft.distillPromptWithLlm}
                      onChange={(checked) =>
                        setDrawingDraft((prev) => ({ ...prev, distillPromptWithLlm: checked }))
                      }
                    />
                    <span title="使用当前剧情 LLM 将本页正文提炼为纯净画面描述（自动剔除状态栏与思绪）">
                      AI 自动提炼画面
                    </span>
                  </label>
                  <label className="flex items-center gap-1.5 cursor-pointer select-none">
                    <GrimoireCheckbox
                      checked={drawingDraft.autoBackdrop}
                      onChange={(checked) =>
                        setDrawingDraft((prev) => ({ ...prev, autoBackdrop: checked }))
                      }
                    />
                    <span title="默认关闭以节省额度；开启后场景切换时才会在后台静默绘制空景背景">
                      转场自动绘背景
                    </span>
                  </label>
                </div>
              </div>

              {/* Section III: Visual Prompt Editor */}
              <div className="space-y-1.5">
                <div className="grimoire-section-rule justify-between">
                  <div className="flex items-center gap-2">
                    <span>III</span>
                    <span>本幕画面提示词</span>
                    {cgPromptUsedLlm && (
                      <span className="rounded border border-[#C5A265]/55 bg-[#F7ECD7] px-1.5 py-0.2 text-[10px] font-normal text-[#7A5628]">
                        AI 已提炼
                      </span>
                    )}
                  </div>
                  <GrimoireButton
                    variant="parchment"
                    size="xs"
                    disabled={cgDraftingPrompt || cgGenerating}
                    onClick={() => void handleDraftCgPrompt()}
                    className="!text-[#7A2A34]"
                  >
                    {cgDraftingPrompt ? "提炼中…" : "✦ 重新提炼本幕画面"}
                  </GrimoireButton>
                </div>
                <textarea
                  rows={5}
                  value={cgPromptDraft}
                  onChange={(e) => setCgPromptDraft(e.target.value)}
                  placeholder={
                    cgDraftingPrompt
                      ? "正在根据本页正文与角色设定提炼纯净画面提示词……"
                      : "可在此直接微调画面主体、表情、动作、构图与光影；自动剔除状态栏文本"
                  }
                  className="grimoire-ledger-area w-full font-serif !text-[12.5px] !leading-[1.7] resize-y"
                />
                <div className="text-[10.5px] text-[#846D4E]">
                  提示：Gemini 原生生图（如 <code className="font-mono">gemini-2.5-flash-image</code>）与 OpenAI <code className="font-mono">gpt-image-1</code> 均支持携带角色立绘作参考图；Vertex / Gemini 的 <code className="font-mono">imagen-*</code> 走纯文本生图接口。
                </div>
              </div>
            </div>

            {/* Footer */}
            <div className="flex items-center justify-between gap-2 border-t border-[#D8C29B] bg-[#F4E9D6]/85 px-4 py-2.5">
              <GrimoireButton
                variant="parchment"
                size="sm"
                disabled={savingDrawingCfg || cgGenerating}
                onClick={() => void handleSaveDrawingConfig(false)}
              >
                {savingDrawingCfg ? "保存中…" : "仅保存配置"}
              </GrimoireButton>
              <div className="flex items-center gap-2">
                <GrimoireButton
                  variant="parchment"
                  size="sm"
                  disabled={cgGenerating}
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    setCgStudioOpen(false);
                  }}
                >
                  取消
                </GrimoireButton>
                <GrimoireButton
                  variant="seal"
                  size="md"
                  disabled={cgGenerating || cgDraftingPrompt}
                  onClick={() => {
                    void (async () => {
                      await handleSaveDrawingConfig(true);
                      await handleGenerateCg({
                        prompt: cgPromptDraft.trim() || undefined,
                        force: true,
                        size: drawingDraft.size ?? undefined,
                        quality: drawingDraft.quality ?? undefined,
                        provider: drawingDraft.provider,
                        model: drawingDraft.model,
                        useCardReference: drawingDraft.useCardReference,
                      });
                    })();
                  }}
                >
                  {cgGenerating
                    ? "绘就中…"
                    : displayedStageTurn?.cgPath
                      ? "✦ 强制重绘本幕"
                      : "✦ 落笔绘就插画"}
                </GrimoireButton>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* Wide Status Dossier Modal (both spacious Grimoire cards & sandboxed Card HTML HUD) */}
      {wideWidgetModalOpen && hasStatusDossierContent && (() => {
        const showingCardHtmlHud =
          effectiveRenderPipeline === "tavern_compat" &&
          (leftDossierView === "card_html" || frontispieceStatusBlocks.length === 0) &&
          cardHtmlWidgets.statusWidgets.length > 0;
        return (
          <div
            onClick={() => {
              theaterFoley.playClick("soft");
              setWideWidgetModalOpen(false);
            }}
            className="absolute inset-0 z-50 bg-[#141318]/72 flex items-center justify-center p-5"
          >
            <div
              onClick={(e) => e.stopPropagation()}
              className={`w-[min(980px,95vw)] max-h-[90vh] flex flex-col rounded-[14px] border shadow-[0_18px_48px_rgba(16,14,22,0.42)] overflow-hidden ${
                showingCardHtmlHud
                  ? "border-[#3A384A] bg-[#16151C] text-[#E6E2DC]"
                  : "border-[#C5A265]/75 bg-[#FAF4E7] text-[#2F231D]"
              }`}
            >
              <div
                className={`flex shrink-0 items-center justify-between gap-3 border-b px-4 py-2 ${
                  showingCardHtmlHud
                    ? "border-[#2D2B3A] bg-[#1D1B26]"
                    : "border-[#DFCEB0] bg-[#F3E8D3]"
                }`}
              >
                <div className="flex items-center gap-3 min-w-0">
                  <span
                    className={`text-[12.5px] font-semibold truncate ${
                      showingCardHtmlHud ? "text-[#EAE4D9]" : "text-[#5E4122]"
                    }`}
                  >
                    ✦ {activeCard?.name ?? "本幕"} · 状态档案
                    {totalFrontispieceStatusFields > 0
                      ? `（${totalFrontispieceStatusFields} 项）`
                      : ""}
                  </span>
                  {effectiveRenderPipeline === "tavern_compat" &&
                    cardHtmlWidgets.statusWidgets.length > 0 &&
                    frontispieceStatusBlocks.length > 0 && (
                      <div className="inline-flex items-center gap-2 text-[11px]">
                        <button
                          type="button"
                          onClick={() => {
                            theaterFoley.playClick("soft");
                            setLeftDossierView("grimoire");
                          }}
                          className={`cursor-pointer transition-colors ${
                            leftDossierView === "grimoire"
                              ? showingCardHtmlHud
                                ? "font-semibold text-[#F0D4A0] underline underline-offset-[3px]"
                                : "font-semibold text-[#7A2A34] underline decoration-[#C5A265]/80 underline-offset-[3px]"
                              : showingCardHtmlHud
                                ? "text-[#9C96AA] hover:text-[#EAE4D9]"
                                : "text-[#867154] hover:text-[#3B2E24]"
                          }`}
                        >
                          羊皮纸档案
                        </button>
                        <span className={showingCardHtmlHud ? "text-[#4D4A5E]" : "text-[#C5A265]/60"}>
                          ·
                        </span>
                        <button
                          type="button"
                          onClick={() => {
                            theaterFoley.playClick("soft");
                            setLeftDossierView("card_html");
                          }}
                          className={`cursor-pointer transition-colors ${
                            leftDossierView === "card_html"
                              ? showingCardHtmlHud
                                ? "font-semibold text-[#A7B9F8] underline underline-offset-[3px]"
                                : "font-semibold text-[#38487E] underline decoration-[#38487E]/70 underline-offset-[3px]"
                              : showingCardHtmlHud
                                ? "text-[#9C96AA] hover:text-[#EAE4D9]"
                                : "text-[#867154] hover:text-[#3B2E24]"
                          }`}
                        >
                          卡内原版面板
                        </button>
                      </div>
                    )}
                </div>
                <div className="flex shrink-0 items-center gap-2">
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      setWideWidgetModalOpen(false);
                      setNotesTab("chronicles");
                      setNotesOpen(true);
                    }}
                    className={`text-[10.5px] hover:underline cursor-pointer ${
                      showingCardHtmlHud
                        ? "text-[#9C96AA] hover:text-[#E6E2DC]"
                        : "text-[#7D684A] hover:text-[#38487E]"
                    }`}
                  >
                    旧状态减脂设置
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      setWideWidgetModalOpen(false);
                    }}
                    className={`shrink-0 rounded-md border px-2.5 py-1 text-[11px] font-medium cursor-pointer ${
                      showingCardHtmlHud
                        ? "border-[#413E52] bg-[#252331] text-[#EAE4D9] hover:bg-[#312E40]"
                        : "border-[#C5A265]/60 bg-[#FBF6EB] text-[#7A2A34] hover:bg-[#F5EBD6]"
                    }`}
                  >
                    关闭 ✕
                  </button>
                </div>
              </div>
              <div
                className={`flex-1 min-h-0 overflow-y-auto overflow-x-hidden select-text ${
                  showingCardHtmlHud ? "p-0" : "p-4 space-y-3"
                }`}
              >
                {showingCardHtmlHud ? (
                  cardHtmlWidgets.statusWidgets.slice(0, 1).map((w) => (
                    <TheaterHtmlWidget
                      sessionId={activeSession?.id ?? null}
                      key={`wide-widget-${w.id}-${displayedStageTurn?.id ?? "init"}`}
                      widget={w}
                      seed={widgetSeedContext}
                      minHeight={240}
                      maxHeight={16000}
                      onUpdateStatData={(nextStat, merge) =>
                        void handleUpdateWidgetStatData(nextStat, merge)
                      }
                      onSetMessage={(mid, msg, sid) => {
                        setWideWidgetModalOpen(false);
                        void handleWidgetSetMessage(mid, msg, sid);
                      }}
                      onCreateMessages={(msgs) => {
                        setWideWidgetModalOpen(false);
                        handleWidgetCreateMessages(msgs);
                      }}
                      onSendText={(txt) => {
                        setWideWidgetModalOpen(false);
                        handleWidgetSendText(txt);
                      }}
                      onSetInput={(txt) => {
                        setWideWidgetModalOpen(false);
                        setRestoreComposerDraft({ id: Date.now(), text: txt });
                      }}
                      onNotice={(msg) => setNotice(msg)}
                      onFallbackToGrimoire={() => {
                        setWideWidgetModalOpen(false);
                        void handleSetCardRenderMode("grimoire");
                      }}
                      onSessionUpdated={(nextSession) => setActiveSession(nextSession)}
                      onWorldbooksUpdated={(nextWorldbooks) =>
                        setTheaterSnapshot((prev) =>
                          prev ? { ...prev, worldbooks: nextWorldbooks } : prev,
                        )
                      }
                      onTriggerContinue={() => {
                        setWideWidgetModalOpen(false);
                        void handleContinueCurrentPage();
                      }}
                    />
                  ))
                ) : (
                  <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                    {frontispieceStatusBlocks.map((block, bIdx) => (
                      <TheaterStatusCard
                        key={`wide-modal-status-${displayedStageTurn?.id ?? "none"}-${bIdx}`}
                        block={block}
                      />
                    ))}
                  </div>
                )}
              </div>
            </div>
          </div>
        );
      })()}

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
