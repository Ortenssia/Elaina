import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import MascotCanvas from "../../components/MascotCanvas";
import { elainaLineartFace } from "../../assets/grimoireAssets";
import { commandBus, type ModelCatalogSnapshot } from "../../Service/commandBus";
import { listenObjectEvents } from "../../Service/eventBus";
import {
  broadcastTheaterHostEvent,
  dispatchSessionPromptReady,
  purgeSandboxProxyCache,
} from "../../Service/theaterBridgeHost";
import { createMouthSignal } from "../../Service/mouthSignal";
import { filterEnabledProviderModels } from "../../Service/settings/modelCatalogState";
import {
  detectCardHasTavernFrontend,
  fileToBase64,
  findMatchingModelProfile,
  inferTheaterWeather,
  isSPresetOutputActive,
  isSPresetRequestActive,
  isTheaterNarratorSpeaker,
  mapTheaterCameraToStageCue,
  mapTheaterEmotionToMascotMood,
  resolveCardExpressionSprite,
  resolveTheaterRenderPipeline,
  THEATER_PERSONA_CARD_NATIVE_ID,
  theaterApi,
  type TheaterCharacterCard,
  type TheaterCardGalleryScan,
  type TheaterChronicleEntry,
  type TheaterCompactionSettings,
  type TheaterDrawingConfig,
  type TheaterGenerateCgOptions,
  type TheaterMemoryTable,
  type TheaterPreset,
  type TheaterRenderMode,
  type TheaterSendTurnResponse,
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
import { theaterPresetRuntimeHost } from "../../Service/theaterPresetRuntimeHost";
import BackdropStage from "./BackdropStage";
import type { CodexSection } from "./TheaterCodexView";
const TheaterBranchTree = React.lazy(() =>
  import("./TheaterBranchTree").then((m) => ({ default: m.TheaterBranchTree })),
);
const TheaterCodexView = React.lazy(() =>
  import("./TheaterCodexView").then((m) => ({ default: m.TheaterCodexView })),
);
const TheaterCardWorkshop = React.lazy(() =>
  import("./TheaterCardWorkshop").then((m) => ({ default: m.TheaterCardWorkshop })),
);
const TheaterCatalogDrawer = React.lazy(() =>
  import("./overlays/TheaterCatalogDrawer").then((m) => ({ default: m.TheaterCatalogDrawer })),
);
const TheaterNotesDrawer = React.lazy(() =>
  import("./overlays/TheaterNotesDrawer").then((m) => ({ default: m.TheaterNotesDrawer })),
);
const TheaterCgStudioModal = React.lazy(() =>
  import("./overlays/TheaterCgStudioModal").then((m) => ({ default: m.TheaterCgStudioModal })),
);
const TheaterWideStatusModal = React.lazy(() =>
  import("./overlays/TheaterWideStatusModal").then((m) => ({ default: m.TheaterWideStatusModal })),
);
const TheaterOpeningPickerModal = React.lazy(() =>
  import("./overlays/TheaterOpeningPickerModal").then((m) => ({
    default: m.TheaterOpeningPickerModal,
  })),
);
const TheaterGalleryModal = React.lazy(() =>
  import("./overlays/TheaterGalleryModal").then((m) => ({
    default: m.TheaterGalleryModal,
  })),
);
const TheaterLightboxOverlay = React.lazy(() =>
  import("./overlays/TheaterGalleryModal").then((m) => ({
    default: m.TheaterLightboxOverlay,
  })),
);
const TheaterPresetTuningDrawer = React.lazy(() =>
  import("./overlays/TheaterPresetTuningDrawer").then((m) => ({
    default: m.TheaterPresetTuningDrawer,
  })),
);
import { TheaterSessionScriptHost } from "./TheaterSessionScriptHost";
import { TheaterCanvasStreamHistory } from "./renderers/TheaterCanvasStreamView";
import {
  classifyCardOpenings,
  pickRecommendedDefaultGreetingIndex,
} from "./openingGreetings";
import { analyzeCardCompatibility } from "./cardCompatibility";
import {
  collectCardGalleryItems,
  GALLERY_AUTO_CACHE_EVENT,
  getActiveLocalGallerySandboxMap,
  isGalleryAutoCacheEnabled,
  LIGHTBOX_OPEN_EVENT,
  resolveLocalGalleryOverride,
  setActiveLocalGalleryFiles,
  setGalleryAutoCacheEnabled,
  type CardGalleryItem,
} from "./cardGallery";
import type { TheaterGalleryDownloadProgress } from "./overlays/TheaterGalleryModal";
import { GrimoireButton } from "../Grimoire/GrimoireControls";
import { formatShortModelName, TheaterVendorLogo } from "./TheaterVendorLogo";
import { BUILTIN_FOLEY_PROFILES, theaterFoley } from "./theaterFoley";
import {
  convertStatDataToStatusBlocks,
  extractSessionEntityGlossTerms,
  extractTheaterNativeSparks,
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
import {
  prepareTavernCompatPageContent,
  scriptProducesHtmlSkinWidget,
} from "./renderers/tavernCompatPipeline";
import { TheaterStatusCard } from "./renderers/theaterRenderPrimitives";
import type { CardAccentPalette, TheaterStageSurfaceTheme } from "../../Sandbox/themeTokens";
import {
  createNeutralCardAccentPalette,
  extractAccentFromHtmlSync,
  extractCardAccentPalette,
} from "./cardAccentExtractor";
import { TheaterMemoryDockView } from "./TheaterMemoryLedgerPanel";
import {
  TheaterChapterJumpModal,
  TheaterContextMenu,
  TheaterDeleteChapterModal,
  TheaterSelectionPopover,
  TheaterSessionSearchBar,
  TheaterShortcutsHelpModal,
  type TheaterChapterIndexEntry,
  type TheaterContextMenuItem,
  type TheaterContextMenuState,
  type TheaterPendingDeleteChapter,
  type TheaterSearchMatch,
  type TheaterSelectionAnchor,
} from "./TheaterInteractionOverlays";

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
}: {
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
  restoreDraft?: { id: number; text: string; mode?: "replace_empty" | "append" } | null;
  focusNonce?: number;
  onSubmitText: (content: string) => void;
  onStop?: () => void;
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
    let nextLength = restoreDraft.text.length;
    setInputText((prev) => {
      if (restoreDraft.mode === "append") {
        const joined = prev.trim().length > 0 ? `${prev.replace(/\s+$/, "")}\n${restoreDraft.text}` : restoreDraft.text;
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

  const quillRotation = quillScribbling ? -10 : !inputFocused && inputText.length === 0 ? 28 : !inputFocused ? 14 : 0;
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
              modernStage ? "opacity-75" : "text-[#8A7662]"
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
                    ? "rounded px-1.5 py-0.5 text-[10.5px] opacity-65 hover:opacity-100 cursor-pointer"
                    : "rounded px-1.5 py-0.5 text-[10.5px] text-[#8A7559] hover:bg-[#EDE1C8]/80 hover:text-[#4D3B26] cursor-pointer"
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
                    <circle cx="20" cy="20" r="11.5" fill="none" stroke="#F0D79E" strokeWidth="1" opacity="0.9" />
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
                  <circle cx="20" cy="20" r="11.5" fill="none" stroke="#E5C687" strokeWidth="1" opacity="0.85" />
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
 * Renders every chapter as an individual semantic node up to 48 chapters (compact density beyond 20),
 * and full-range proportional ticks + anchors for ultra-long sessions (> 48 chapters).
 * Supports smooth dragging, single-click jumping, and double-click to open the full chapter navigator.
 */
const TheaterBookmarkRail = React.memo(function TheaterBookmarkRail({
  entries,
  activeIndex,
  onSelectPage,
  onOpenChapterJump,
}: {
  entries: TheaterChapterIndexEntry[];
  activeIndex: number;
  onSelectPage: (index: number) => void;
  onOpenChapterJump: () => void;
}) {
  const railRef = useRef<HTMLDivElement | null>(null);
  const [dragging, setDragging] = useState(false);
  const [hoverIndex, setHoverIndex] = useState<number | null>(null);
  const lastScrubIdxRef = useRef<number>(activeIndex);

  const total = entries.length;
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
  const previewEntry = previewIndex !== null ? entries[previewIndex] : null;

  const densityMode: "diamond" | "compact" | "dense" =
    total <= 20 ? "diamond" : total <= 48 ? "compact" : "dense";

  return (
    <div
      ref={railRef}
      role="slider"
      aria-label="书页进度书签拉条"
      aria-valuemin={1}
      aria-valuemax={total}
      aria-valuenow={activeIndex + 1}
      tabIndex={0}
      title={`共 ${total} 幕（拖动或点击节点跳转，双击打开章节速览）`}
      className={`theater-bookmark-rail ${dragging ? "dragging" : ""}`}
      onDoubleClick={(e) => {
        e.stopPropagation();
        onOpenChapterJump();
      }}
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

        {entries.map((entry, idx) => {
          const pct = (idx / Math.max(1, total - 1)) * 100;
          const isAnchor =
            idx === 0 ||
            idx === total - 1 ||
            (total <= 48 ? (idx + 1) % 5 === 0 : (idx + 1) % 10 === 0) ||
            entry.siblingCount > 1 ||
            entry.hasCg;
          const isHovered = previewIndex === idx;
          const classes = [
            "theater-bookmark-node-dot",
            densityMode === "compact" ? "compact" : densityMode === "dense" ? "dense" : "",
            densityMode !== "diamond" && isAnchor ? "anchor" : "",
            entry.isArchived ? "archived" : idx <= activeIndex ? "passed" : "",
            entry.siblingCount > 1 ? "branched" : "",
            entry.hasCg ? "has-cg" : "",
            isHovered ? "hovered" : "",
          ]
            .filter(Boolean)
            .join(" ");
          return (
            <span
              key={entry.nodeId}
              aria-hidden="true"
              className={classes}
              style={{ top: `${pct}%` }}
            />
          );
        })}

        <div className="theater-bookmark-thumb" style={{ top: `${activePct}%` }}>
          <span className="theater-bookmark-gem" />
          <span className="theater-bookmark-tassel" />
        </div>
      </div>

      {previewEntry && (
        <div
          className="theater-bookmark-preview"
          style={{ top: `${Math.max(5, Math.min(95, previewPct))}%` }}
        >
          <span className="font-mono font-semibold text-[#862D3A]">
            第 {previewEntry.pageNumber}/{total} 幕
          </span>
          {previewEntry.siblingCount > 1 ? (
            <span className="ml-1 text-[10px] text-[#38487E]">
              [稿{previewEntry.siblingIndex + 1}/{previewEntry.siblingCount}]
            </span>
          ) : null}
          {previewEntry.isArchived ? (
            <span className="ml-1 text-[10px] text-[#8A7557]">[归档]</span>
          ) : null}
          {previewEntry.hasCg ? (
            <span className="ml-1 text-[10px] text-[#9A6E26]">✦CG</span>
          ) : null}
          <span className="ml-1.5 text-[#3B2E26]">
            {(previewEntry.userPrompt || previewEntry.preview).slice(0, 18)}
            {(previewEntry.userPrompt || previewEntry.preview).length > 18 ? "…" : ""}
          </span>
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
    mode?: "replace_empty" | "append";
  } | null>(null);
  const [composerFocusNonce, setComposerFocusNonce] = useState(0);
  const [selectionAnchor, setSelectionAnchor] = useState<TheaterSelectionAnchor | null>(null);
  const [contextMenu, setContextMenu] = useState<TheaterContextMenuState | null>(null);
  const [searchOpen, setSearchOpen] = useState(false);
  const [searchQuery, setSearchQuery] = useState("");
  const [searchMatchIdx, setSearchMatchIdx] = useState(0);
  const [shortcutsHelpOpen, setShortcutsHelpOpen] = useState(false);
  const [chapterJumpOpen, setChapterJumpOpen] = useState(false);
  const [pendingDeleteChapter, setPendingDeleteChapter] =
    useState<TheaterPendingDeleteChapter | null>(null);
  const [deletingChapter, setDeletingChapter] = useState(false);
  const [snippetSpeaking, setSnippetSpeaking] = useState(false);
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
  const [workshopOpen, setWorkshopOpen] = useState(false);
  const workshopDirtyRef = useRef(false);
  const [codexInitialSection, setCodexInitialSection] = useState<CodexSection>("presets");
  const [codexInitialPresetSubTab, setCodexInitialPresetSubTab] = useState<
    "basic" | "tuning" | "spreset" | undefined
  >(undefined);
  const [codexInitialWorldbookSeed, setCodexInitialWorldbookSeed] = useState<{
    id: number;
    name: string;
    content: string;
  } | null>(null);
  const [codexInitialModelTarget, setCodexInitialModelTarget] = useState<{
    provider: string;
    model: string;
  } | null>(null);
  const [toolkitMenuOpen, setToolkitMenuOpen] = useState(false);
  const [typography, setTypography] = useState<TheaterTypographyConfig>(() =>
    loadTheaterTypographyConfig(),
  );

  // Sync persisted tactile foley profile & master volume into the acoustic engine live
  useEffect(() => {
    theaterFoley.setConfig({
      profile: typography.foleyProfile,
      volume: typography.foleyVolume,
    });
  }, [typography.foleyProfile, typography.foleyVolume]);
  const [runtimeConfig, setRuntimeConfig] = useState<
    Awaited<ReturnType<typeof commandBus.getRuntimeConfig>> | null
  >(null);
  const [modelCatalog, setModelCatalog] = useState<ModelCatalogSnapshot | null>(null);
  const [modelMenuOpen, setModelMenuOpen] = useState(false);
  const [viewMenuOpen, setViewMenuOpen] = useState(false);
  const [manualModelDraft, setManualModelDraft] = useState("");
  const [manualProviderDraft, setManualProviderDraft] = useState("");
  const [metricsPopoverOpen, setMetricsPopoverOpen] = useState(false);
  const [openingPickerState, setOpeningPickerState] = useState<{
    card: TheaterCharacterCard;
    mode: "switch_current" | "pick_for_new";
  } | null>(null);
  const [galleryOpen, setGalleryOpen] = useState(false);
  const [localGalleryScan, setLocalGalleryScan] = useState<TheaterCardGalleryScan | null>(null);
  const [loadingLocalGallery, setLoadingLocalGallery] = useState(false);
  const [galleryAutoCacheOn, setGalleryAutoCacheOn] = useState<boolean>(() =>
    isGalleryAutoCacheEnabled(),
  );
  const [galleryDownloadProgress, setGalleryDownloadProgress] =
    useState<TheaterGalleryDownloadProgress | null>(null);
  const galleryDownloadCancelRef = useRef(false);
  const [presetTuningOpen, setPresetTuningOpen] = useState(false);
  const [savingPresetTuning, setSavingPresetTuning] = useState(false);
  const [tavernStreamMode, setTavernStreamMode] = useState<boolean>(() => {
    try {
      return localStorage.getItem("elaina_theater_tavern_stream_mode") === "1";
    } catch {
      return false;
    }
  });
  const galleryDownloadRunIdRef = useRef(0);
  const galleryScanTokenRef = useRef(0);
  const activeCardIdRef = useRef<string | null>(null);
  const autoCacheInFlightRef = useRef(0);
  const autoCachedUrlsRef = useRef<Set<string>>(new Set());
  const [lightboxState, setLightboxState] = useState<{
    items: CardGalleryItem[];
    index: number;
  } | null>(null);
  const [switchingGreeting, setSwitchingGreeting] = useState(false);
  const [sparksPopoverOpen, setSparksPopoverOpen] = useState(false);
  const [sparksStyleHint, setSparksStyleHint] = useState<string>("综合");
  const [generatingSparksKey, setGeneratingSparksKey] = useState<string | null>(null);
  const [expandingSparkIdx, setExpandingSparkIdx] = useState<number | null>(null);
  const [sparksCacheByKey, setSparksCacheByKey] = useState<
    Record<string, { sparks: string[]; modelUsed?: string }>
  >({});
  const sparksReqSeqRef = useRef<number>(0);
  const sparksInFlightRef = useRef<Set<string>>(new Set());
  const latestStageTurnIdRef = useRef<string | null>(null);
  const sparksCacheRef = useRef(sparksCacheByKey);
  sparksCacheRef.current = sparksCacheByKey;
  const [thinkingExpanded, setThinkingExpanded] = useState<boolean | null>(null);
  const [leftStatusExpanded, setLeftStatusExpanded] = useState(false);
  const [leftDossierView, setLeftDossierView] = useState<"grimoire" | "card_html">("grimoire");
  const [dockPanelTab, setDockPanelTab] = useState<"auto" | "ledger" | "grimoire" | "card_html">(
    "auto",
  );
  const [wideWidgetModalOpen, setWideWidgetModalOpen] = useState(false);
  const [cardStageThemes, setCardStageThemes] = useState<Record<string, TheaterStageSurfaceTheme>>(() => {
    try {
      const raw = localStorage.getItem("elaina_theater_card_stage_themes");
      if (raw) {
        const parsed = JSON.parse(raw);
        if (parsed && typeof parsed === "object") return parsed as Record<string, TheaterStageSurfaceTheme>;
      }
    } catch {
      // ignore storage errors
    }
    return {};
  });
  const [statusDockOpen, setStatusDockOpen] = useState<boolean>(() => {
    try {
      return localStorage.getItem("elaina_theater_status_dock_open") === "1";
    } catch {
      return false;
    }
  });
  const [tavernShowLeftFolio, setTavernShowLeftFolio] = useState<boolean>(() => {
    try {
      return localStorage.getItem("elaina_theater_tavern_show_left_folio") === "1";
    } catch {
      return false;
    }
  });
  const [composerCollapsed, setComposerCollapsed] = useState<boolean>(false);
  useEffect(() => {
    if (restoreComposerDraft) setComposerCollapsed(false);
  }, [restoreComposerDraft]);
  const [dockReloadCount, setDockReloadCount] = useState(0);
  const [presetHtmlSkinMode, setPresetHtmlSkinMode] = useState<"auto" | "show" | "hide">(() => {
    try {
      const saved = localStorage.getItem("elaina_theater_preset_html_skin_mode");
      if (saved === "show" || saved === "hide" || saved === "auto") return saved;
    } catch {
      // ignore storage errors
    }
    return "auto";
  });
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
  const [stopping, setStopping] = useState(false);
  const [spresetPhase, setSpresetPhase] = useState<
    "idle" | "preparing" | "streaming_tool" | "finalizing"
  >("idle");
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
  const activePresetRef = useRef<TheaterPreset | null>(null);
  const mouthSignalRef = useRef(createMouthSignal(0));
  const lipSyncRafRef = useRef<number | null>(null);
  const manuscriptScrollRef = useRef<HTMLDivElement | null>(null);
  const manuscriptPointerDownRef = useRef<{ x: number; y: number } | null>(null);
  const editDirtyEscConfirmRef = useRef<number>(0);
  const isUserNearBottomRef = useRef(true);
  const lastKnownScrollTopRef = useRef(0);
  const wasLiveStreamingRef = useRef(false);
  const streamedTurnIdRef = useRef<string | null>(null);
  const sendingRef = useRef(false);
  const stoppingRef = useRef(false);
  activeSessionIdRef.current = activeSession?.id ?? null;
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
    setSnippetSpeaking(false);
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
    let toolFormatInFlight = false;
    let toolStreamResetPending = true;
    let latestToolPayload: {
      turnId?: string;
      speakerId?: string;
      calls: Array<Record<string, unknown>>;
      rawText: string;
      thinkingText: string | null;
      existingProse: string;
      continued: boolean;
    } | null = null;

    const cancelPendingProseRaf = () => {
      if (proseRafId !== null) {
        cancelAnimationFrame(proseRafId);
        proseRafId = null;
      }
      pendingProsePayload = null;
      latestToolPayload = null;
    };

    const drainToolFormatQueue = () => {
      if (toolFormatInFlight || disposed || !sendingRef.current) return;
      const job = latestToolPayload;
      if (!job) return;
      latestToolPayload = null;
      const preset = activePresetRef.current;
      if (!preset?.spreset || !isSPresetOutputActive(preset)) return;
      const shouldReset = toolStreamResetPending;
      toolStreamResetPending = false;
      toolFormatInFlight = true;
      void theaterPresetRuntimeHost
        .formatOutput({
          spreset: preset.spreset,
          calls: job.calls,
          buffer: job.rawText,
          final: false,
          resetState: shouldReset,
        })
        .then((formatted) => {
          if (disposed || !sendingRef.current) return;
          if (
            activeStreamTurnIdRef.current &&
            job.turnId &&
            job.turnId !== activeStreamTurnIdRef.current
          ) {
            return;
          }
          const split = extractTheaterThinkingBlocks(formatted.output || "");
          const combinedProse =
            job.continued && job.existingProse
              ? split.prose
                ? `${job.existingProse}\n\n${split.prose}`
                : job.existingProse
              : split.prose;
          const combinedThinking =
            [job.thinkingText?.trim(), split.thinkingText?.trim()]
              .filter((s): s is string => Boolean(s))
              .join("\n\n") || null;
          pendingProsePayload = {
            turnId: job.turnId,
            speakerId: job.speakerId,
            displayText: combinedProse,
            thinkingText: combinedThinking,
          };
          if (proseRafId === null) {
            proseRafId = requestAnimationFrame(flushPendingProseDelta);
          }
        })
        .catch(() => {})
        .finally(() => {
          toolFormatInFlight = false;
          if (!disposed && sendingRef.current && latestToolPayload) {
            drainToolFormatQueue();
          }
        });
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
        toolStreamResetPending = true;
        if (typeof p.turnId === "string" && p.turnId) {
          activeStreamTurnIdRef.current = p.turnId;
        }
        if (!p.continued) {
          setViewingPageIndex(null);
        }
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
      } else if (p.event === "tool_call_delta" && sendingRef.current && Array.isArray(p.calls)) {
        if (
          activeStreamTurnIdRef.current &&
          typeof p.turnId === "string" &&
          p.turnId &&
          p.turnId !== activeStreamTurnIdRef.current
        ) {
          return;
        }
        if (isSPresetOutputActive(activePresetRef.current)) {
          setSpresetPhase("streaming_tool");
          latestToolPayload = {
            turnId: typeof p.turnId === "string" ? p.turnId : undefined,
            speakerId: typeof p.speakerId === "string" ? p.speakerId : undefined,
            calls: p.calls as Array<Record<string, unknown>>,
            rawText: typeof p.rawText === "string" ? p.rawText : "",
            thinkingText: typeof p.thinkingText === "string" ? p.thinkingText : null,
            existingProse: typeof p.existingProse === "string" ? p.existingProse : "",
            continued: Boolean(p.continued),
          };
          drainToolFormatQueue();
        }
      } else if (p.event === "stage_beat" && sendingRef.current && p.beat) {
        if (
          activeStreamTurnIdRef.current &&
          typeof p.turnId === "string" &&
          p.turnId &&
          p.turnId !== activeStreamTurnIdRef.current
        ) {
          return;
        }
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
        if (activeSessionIdRef.current === p.sessionId) {
          const targetSid = p.sessionId;
          void theaterApi
            .getSession(targetSid)
            .then((fresh) => {
              if (activeSessionIdRef.current !== targetSid) return;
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
        if (activeSessionIdRef.current === p.sessionId) {
          const targetSid = p.sessionId;
          void theaterApi
            .getSession(targetSid)
            .then((fresh) => {
              if (activeSessionIdRef.current !== targetSid) return;
              setActiveSession(fresh);
              showNotice("后台已自动将多份小结归并为阶段大总结");
            })
            .catch(() => {});
        }
      } else if (p.event === "memory_tables_updated" && typeof p.sessionId === "string") {
        if (activeSessionIdRef.current === p.sessionId) {
          const targetSid = p.sessionId;
          void theaterApi
            .getSession(targetSid)
            .then((fresh) => {
              if (activeSessionIdRef.current !== targetSid) return;
              setActiveSession(fresh);
            })
            .catch(() => {});
        }
      } else if (p.event === "turn_finished" && sendingRef.current) {
        if (
          activeStreamTurnIdRef.current &&
          typeof p.turnId === "string" &&
          p.turnId &&
          p.turnId !== activeStreamTurnIdRef.current
        ) {
          return;
        }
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

  // Collect active Worldbook primary keywords (merged with session entities below once `activeNodeStatData` resolves)
  const worldbookOnlyGlossTerms = useMemo<TheaterWorldbookGlossTerm[]>(() => {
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
              category: "worldbook",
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

  const latestStageTurnId = latestStageTurn?.id ?? null;
  latestStageTurnIdRef.current = latestStageTurnId;

  useEffect(() => {
    sparksReqSeqRef.current += 1;
    sparksInFlightRef.current.clear();
    setGeneratingSparksKey(null);
    setSparksStyleHint("综合");
    setSparksCacheByKey((prev) => {
      if (!latestStageTurnId) return Object.keys(prev).length > 0 ? {} : prev;
      const prefix = `${latestStageTurnId}::`;
      const next: Record<string, { sparks: string[]; modelUsed?: string }> = {};
      let kept = 0;
      for (const [k, v] of Object.entries(prev)) {
        if (k.startsWith(prefix)) {
          next[k] = v;
          kept += 1;
        }
      }
      return kept === Object.keys(prev).length ? prev : next;
    });
  }, [latestStageTurnId]);

  const activeSparksCacheKey = latestStageTurnId
    ? `${latestStageTurnId}::${sparksStyleHint}`
    : null;
  const generatingSparks = Boolean(
    activeSparksCacheKey && generatingSparksKey === activeSparksCacheKey,
  );

  const sparksSourceInfo = useMemo<{
    sparks: string[];
    source: "sidecar" | "native" | "saved" | "generic" | "empty";
    modelUsed: string | null;
  }>(() => {
    if (!latestStageTurn) return { sparks: [], source: "empty", modelUsed: null };
    const key = `${latestStageTurn.id}::${sparksStyleHint}`;
    const cached = sparksCacheByKey[key];
    if (cached && cached.sparks.length > 0) {
      return {
        sparks: cached.sparks,
        source: "sidecar",
        modelUsed: cached.modelUsed ?? null,
      };
    }
    if (sparksStyleHint !== "综合") {
      return { sparks: [], source: "empty", modelUsed: null };
    }
    const raw = latestStageTurn.beats.map((b) => b.displayText).join("\n");
    const nativeSparks = extractTheaterNativeSparks(raw);
    if (nativeSparks.length > 0) {
      return { sparks: nativeSparks, source: "native", modelUsed: null };
    }
    const saved = (latestStageTurn.suggestedActions ?? []).filter((s) => s.trim().length > 0);
    if (saved.length === 0) {
      return { sparks: [], source: "empty", modelUsed: null };
    }
    const genericFallbackSet = new Set([
      "继续追问细节",
      "轻轻回应她的情绪",
      "推进到下一个场景",
      "顺着刚才的话继续聊下去",
      "打量一下周围的环境",
      "先表达自己的来意",
    ]);
    const isGeneric = saved.every((item) => genericFallbackSet.has(item.trim()));
    return {
      sparks: saved,
      source: isGeneric ? "generic" : "saved",
      modelUsed: null,
    };
  }, [latestStageTurn, sparksStyleHint, sparksCacheByKey]);

  const effectiveSuggestedActions = sparksSourceInfo.sparks;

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
  activePresetRef.current = activePreset;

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

  const presetHasHtmlSkinRegexes = useMemo(
    () => (activePreset?.regexScripts ?? []).some((s) => scriptProducesHtmlSkinWidget(s)),
    [activePreset?.regexScripts],
  );

  const cardHasOwnFrontendRegexes = useMemo(
    () => (activeCard?.regexScripts ?? []).some((s) => scriptProducesHtmlSkinWidget(s)),
    [activeCard?.regexScripts],
  );

  // In `auto` mode, suppress preset-level HTML skin widgets (e.g. Meowssiah pink cards) whenever
  // the character card already ships its own frontend UI, preventing conflicting themes.
  const effectiveHidePresetHtmlSkins =
    presetHtmlSkinMode === "hide" ||
    (presetHtmlSkinMode === "auto" && cardHasOwnFrontendRegexes);

  const mergedDisplayRegexScripts = useMemo(
    () => [
      ...(theaterSnapshot?.regexScripts ?? []),
      ...(activePreset?.regexScripts ?? []),
      ...(activeCard?.regexScripts ?? []),
    ],
    [theaterSnapshot?.regexScripts, activePreset?.regexScripts, activeCard?.regexScripts],
  );

  const tavernDisplayRegexScripts = useMemo(() => {
    if (!effectiveHidePresetHtmlSkins) return mergedDisplayRegexScripts;
    const presetScripts = (activePreset?.regexScripts ?? []).map((s) =>
      scriptProducesHtmlSkinWidget(s) ? { ...s, replaceString: "" } : s,
    );
    return [
      ...(theaterSnapshot?.regexScripts ?? []),
      ...presetScripts,
      ...(activeCard?.regexScripts ?? []),
    ];
  }, [
    effectiveHidePresetHtmlSkins,
    mergedDisplayRegexScripts,
    theaterSnapshot?.regexScripts,
    activePreset?.regexScripts,
    activeCard?.regexScripts,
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
        { userName: activePersonaName, charName: activeCard?.name },
      ),
    }));
  }, [
    effectiveRenderPipeline,
    revealedBeats,
    statusExtractMode,
    mergedDisplayRegexScripts,
    activePersonaName,
    activeCard?.name,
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

  const isWaitingFirstStreamBeat =
    !isViewingHistory && sending && (!streamingTurn || streamingTurn.beats.length === 0);

  const effectiveThinkingText = useMemo(() => {
    const live =
      !isViewingHistory && streamingTurn?.thinkingText ? streamingTurn.thinkingText.trim() : "";
    if (live) return live;
    // While waiting for a brand-new or regenerating turn's first beat, `displayedStageTurn`
    // and `parsedRevealedBeats` still point to the previous page — never bleed old CoT across pages.
    if (isWaitingFirstStreamBeat) return "";
    const saved = displayedStageTurn?.thinkingText?.trim() ?? "";
    if (saved) return saved;
    const inlineParts = parsedRevealedBeats
      .map((item) => item.extracted.thinkingText?.trim() ?? "")
      .filter(Boolean);
    return inlineParts.length > 0 ? inlineParts.join("\n\n") : "";
  }, [
    isViewingHistory,
    isWaitingFirstStreamBeat,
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

  // Merge session structured entities (Memory Tables items/locations/characters + MVU statData items/locations)
  // ahead of Worldbook keywords so tracked items & locations receive distinct category tinting + hover cards.
  const activeWorldbookGlossTerms = useMemo<TheaterWorldbookGlossTerm[]>(() => {
    if (!typography.worldbookGlossEnabled) return [];
    const sessionEntities = extractSessionEntityGlossTerms({
      memoryTables: activeSession?.memoryTables,
      statData: activeNodeStatData,
    });
    if (sessionEntities.length === 0) return worldbookOnlyGlossTerms;
    return [...sessionEntities, ...worldbookOnlyGlossTerms];
  }, [
    typography.worldbookGlossEnabled,
    activeSession?.memoryTables,
    activeNodeStatData,
    worldbookOnlyGlossTerms,
  ]);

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
    if (effectiveRenderPipeline !== "tavern_compat" || isLiveStreamingTurn || isWaitingFirstStreamBeat) {
      return { statusWidgets: [], inlineWidgets: [] };
    }
    return extractCardHtmlWidgets(
      activeTurnRawSource,
      tavernDisplayRegexScripts,
      activeNodeStatData,
    );
  }, [
    effectiveRenderPipeline,
    isLiveStreamingTurn,
    isWaitingFirstStreamBeat,
    activeTurnRawSource,
    tavernDisplayRegexScripts,
    activeNodeStatData,
  ]);

  const activeStageTheme: TheaterStageSurfaceTheme =
    (activeCard?.id ? cardStageThemes[activeCard.id] : undefined) ??
    (effectiveRenderPipeline === "tavern_compat" ? "adaptive" : "parchment");

  const isModernTavernSurface =
    effectiveRenderPipeline === "tavern_compat" && activeStageTheme !== "parchment";

  const cardAvatarUrlForAccent = activeCard?.avatarPath
    ? convertFileSrc(activeCard.avatarPath)
    : null;

  // Keep the last settled card accent per card so live token streaming never flickers or recomputes CSS extraction.
  const lastSettledAccentByCardRef = useRef<Record<string, CardAccentPalette>>({});
  const [avatarAccentByCard, setAvatarAccentByCard] = useState<Record<string, CardAccentPalette>>(
    {},
  );

  const cardAccentHtmlSources = useMemo<string[]>(() => {
    if (effectiveRenderPipeline !== "tavern_compat" || isLiveStreamingTurn || isWaitingFirstStreamBeat) {
      return [];
    }
    const sources: string[] = [];
    for (const w of cardHtmlWidgets.inlineWidgets) {
      if (w.html) sources.push(w.html);
    }
    for (const w of cardHtmlWidgets.statusWidgets) {
      if (w.html) sources.push(w.html);
    }
    if (activeTurnRawSource) {
      sources.push(activeTurnRawSource);
    }
    return sources;
  }, [
    effectiveRenderPipeline,
    isLiveStreamingTurn,
    isWaitingFirstStreamBeat,
    cardHtmlWidgets.inlineWidgets,
    cardHtmlWidgets.statusWidgets,
    activeTurnRawSource,
  ]);

  const syncHtmlAccent = useMemo<CardAccentPalette | null>(() => {
    if (effectiveRenderPipeline !== "tavern_compat") return null;
    if (isLiveStreamingTurn || isWaitingFirstStreamBeat) {
      return (activeCard?.id ? lastSettledAccentByCardRef.current[activeCard.id] : null) ?? null;
    }
    const cardKey = activeCard?.id ?? "anonymous";
    const extracted = extractAccentFromHtmlSync({
      cardId: cardKey,
      htmlSamples: cardAccentHtmlSources,
    });
    if (extracted && activeCard?.id) {
      lastSettledAccentByCardRef.current[activeCard.id] = extracted;
    }
    return extracted;
  }, [
    effectiveRenderPipeline,
    isLiveStreamingTurn,
    isWaitingFirstStreamBeat,
    activeCard?.id,
    cardAccentHtmlSources,
  ]);

  // Async offscreen-canvas fallback on card avatar when HTML CSS has no chromatic accent.
  useEffect(() => {
    if (effectiveRenderPipeline !== "tavern_compat") return;
    if (isLiveStreamingTurn || isWaitingFirstStreamBeat) return;
    const cardId = activeCard?.id;
    if (!cardId) return;
    if (syncHtmlAccent) return;
    if (!cardAvatarUrlForAccent) return;
    let cancelled = false;
    void extractCardAccentPalette({
      cardId,
      htmlSamples: cardAccentHtmlSources,
      avatarUrl: cardAvatarUrlForAccent,
    }).then((palette) => {
      if (cancelled) return;
      lastSettledAccentByCardRef.current[cardId] = palette;
      setAvatarAccentByCard((prev) =>
        prev[cardId]?.accentHex === palette.accentHex &&
        prev[cardId]?.isDarkCard === palette.isDarkCard
          ? prev
          : { ...prev, [cardId]: palette },
      );
    });
    return () => {
      cancelled = true;
    };
  }, [
    effectiveRenderPipeline,
    isLiveStreamingTurn,
    isWaitingFirstStreamBeat,
    activeCard?.id,
    syncHtmlAccent,
    cardAvatarUrlForAccent,
    cardAccentHtmlSources,
  ]);

  const cardAccentPalette = useMemo<CardAccentPalette>(() => {
    const forceDark = activeStageTheme === "nocturne";
    if (effectiveRenderPipeline !== "tavern_compat") {
      return createNeutralCardAccentPalette(forceDark);
    }
    const base =
      syncHtmlAccent ??
      (activeCard?.id ? avatarAccentByCard[activeCard.id] : null) ??
      (activeCard?.id ? lastSettledAccentByCardRef.current[activeCard.id] : null) ??
      createNeutralCardAccentPalette(forceDark);
    if (activeStageTheme === "nocturne" && !base.isDarkCard) {
      return { ...base, isDarkCard: true };
    }
    if (activeStageTheme === "vellum" && base.isDarkCard) {
      return { ...base, isDarkCard: false };
    }
    return base;
  }, [
    effectiveRenderPipeline,
    activeStageTheme,
    syncHtmlAccent,
    activeCard?.id,
    avatarAccentByCard,
  ]);

  const isDarkResolvedSurface =
    activeStageTheme === "nocturne" ||
    (activeStageTheme === "adaptive" && cardAccentPalette.isDarkCard);

  const handleSetCardStageTheme = useCallback(
    (nextTheme: TheaterStageSurfaceTheme) => {
      if (!activeCard?.id) return;
      theaterFoley.playClick("soft");
      setCardStageThemes((prev) => {
        const updated = { ...prev, [activeCard.id]: nextTheme };
        try {
          localStorage.setItem("elaina_theater_card_stage_themes", JSON.stringify(updated));
        } catch {
          // ignore storage errors
        }
        return updated;
      });
      const label =
        nextTheme === "adaptive"
          ? "自适应（随卡变色，零复古干扰）"
          : nextTheme === "nocturne"
            ? "暮夜墨卷（适配暗黑/游戏 HUD 卡）"
            : nextTheme === "vellum"
              ? "素白画纸（适配现代/二次元轻前端卡）"
              : "羊皮纸书卷（默认复古质感）";
      showNotice(`已为「${activeCard.name}」记住舞台底色：${label}`);
    },
    [activeCard?.id, activeCard?.name, showNotice],
  );

  const handleToggleStatusDock = useCallback(() => {
    theaterFoley.playDrawerRustle();
    setStatusDockOpen((prev) => {
      const next = !prev;
      try {
        localStorage.setItem("elaina_theater_status_dock_open", next ? "1" : "0");
      } catch {
        // ignore
      }
      return next;
    });
  }, []);

  const widgetSeedContext = useMemo(
    () =>
      buildWidgetSeedContext({
        statData: activeNodeStatData,
        variables: activeSession?.variables,
        globalVars: theaterSnapshot?.globalVars,
        turns: activeSession?.turns ?? [],
        currentPageIndex: activePageIndex,
        personaName: activePersonaName,
        stageTheme: activeStageTheme,
        cardAccent: isModernTavernSurface ? cardAccentPalette : null,
        card: activeCard,
        worldbooks: theaterSnapshot?.worldbooks ?? [],
        activePreset,
        presets: theaterSnapshot?.presets ?? [],
        regexScripts: mergedDisplayRegexScripts,
        localGallery: localGalleryScan ? getActiveLocalGallerySandboxMap() : null,
      }),
    [
      activeNodeStatData,
      activeSession?.variables,
      theaterSnapshot?.globalVars,
      activeSession?.turns,
      activePageIndex,
      activePersonaName,
      activeStageTheme,
      isModernTavernSurface,
      cardAccentPalette,
      activeCard,
      theaterSnapshot?.worldbooks,
      activePreset,
      theaterSnapshot?.presets,
      mergedDisplayRegexScripts,
      localGalleryScan,
    ],
  );

  const classifiedActiveOpenings = useMemo(
    () => classifyCardOpenings(activeCard, mergedDisplayRegexScripts),
    [activeCard, mergedDisplayRegexScripts],
  );

  activeCardIdRef.current = activeCard?.id ?? null;

  // Refresh local image pack scan whenever active card changes (powers offline filename overrides + Gallery modal)
  const refreshLocalGallery = useCallback(async (cardId?: string | null) => {
    const targetId = cardId ?? activeCardIdRef.current;
    const token = ++galleryScanTokenRef.current;
    if (!targetId) {
      setLocalGalleryScan(null);
      setActiveLocalGalleryFiles(null);
      return;
    }
    setLoadingLocalGallery(true);
    try {
      const scan = await theaterApi.listCardGalleryFiles(targetId);
      if (token !== galleryScanTokenRef.current || activeCardIdRef.current !== targetId) return;
      setLocalGalleryScan(scan);
      setActiveLocalGalleryFiles(scan);
    } catch {
      if (token !== galleryScanTokenRef.current || activeCardIdRef.current !== targetId) return;
      setLocalGalleryScan(null);
      setActiveLocalGalleryFiles(null);
    } finally {
      if (token === galleryScanTokenRef.current) {
        setLoadingLocalGallery(false);
      }
    }
  }, []);

  useEffect(() => {
    galleryDownloadCancelRef.current = true;
    galleryDownloadRunIdRef.current += 1;
    setGalleryDownloadProgress(null);
    autoCachedUrlsRef.current.clear();
    setLightboxState(null);
    setGalleryOpen(false);
    setWideWidgetModalOpen(false);
    setCgOverlayPath(null);
    setOpeningPickerState(null);
    void refreshLocalGallery(activeCard?.id);
  }, [activeCard?.id, activeSession?.id, refreshLocalGallery]);

  const handleDownloadGalleryUrls = useCallback(
    async (urls: string[], showToast = true) => {
      const cardId = activeCardIdRef.current;
      if (!cardId || urls.length === 0) return;
      const unique = Array.from(
        new Set(urls.map((u) => u.trim()).filter((u) => /^https?:\/\//i.test(u))),
      );
      if (unique.length === 0) return;

      const runId = ++galleryDownloadRunIdRef.current;
      galleryDownloadCancelRef.current = false;
      const CHUNK = 24;
      let done = 0;
      let downloaded = 0;
      let skipped = 0;
      let failed = 0;
      let lastError: string | null = null;
      setGalleryDownloadProgress({
        running: true,
        total: unique.length,
        done: 0,
        downloaded: 0,
        skipped: 0,
        failed: 0,
        lastError: null,
      });

      const isStaleRun = () =>
        galleryDownloadRunIdRef.current !== runId || activeCardIdRef.current !== cardId;

      try {
        for (let i = 0; i < unique.length; i += CHUNK) {
          if (galleryDownloadCancelRef.current || isStaleRun()) break;
          const batch = unique.slice(i, i + CHUNK);
          const rep = await theaterApi.downloadCardGalleryImages(cardId, batch);
          if (isStaleRun()) return;
          done += batch.length;
          downloaded += rep.downloaded;
          skipped += rep.skipped;
          failed += rep.failed;
          if (rep.failures && rep.failures.length > 0) {
            lastError = rep.failures[0].reason;
          }
          if (rep.scan) {
            setLocalGalleryScan(rep.scan);
            setActiveLocalGalleryFiles(rep.scan);
          }
          setGalleryDownloadProgress({
            running: !galleryDownloadCancelRef.current && done < unique.length,
            total: unique.length,
            done,
            downloaded,
            skipped,
            failed,
            lastError,
          });
        }
      } catch (err) {
        if (isStaleRun()) return;
        failed += Math.max(1, unique.length - done);
        lastError = String(err);
      } finally {
        if (!isStaleRun()) {
          setGalleryDownloadProgress({
            running: false,
            total: unique.length,
            done,
            downloaded,
            skipped,
            failed,
            lastError,
          });
          if (showToast) {
            showNotice(
              galleryDownloadCancelRef.current
                ? `已中止拉取（已新存 ${downloaded} 张 · 跳过 ${skipped} 张）`
                : `离线拉取结束：新存 ${downloaded} 张 · 跳过 ${skipped} 张${failed > 0 ? ` · 失败 ${failed} 张` : ""}`,
            );
          }
        }
      }
    },
    [showNotice],
  );

  // Background "看过即存" auto-cache listener for viewed inline & Shadow DOM images
  useEffect(() => {
    const onAutoCache = (ev: Event) => {
      const cardId = activeCardIdRef.current;
      if (!cardId || !isGalleryAutoCacheEnabled()) return;
      if (autoCacheInFlightRef.current >= 3) return;
      const url = (ev as CustomEvent<{ url?: string }>).detail?.url?.trim();
      if (!url || !/^https?:\/\//i.test(url)) return;
      if (autoCachedUrlsRef.current.has(url)) return;
      autoCachedUrlsRef.current.add(url);
      autoCacheInFlightRef.current += 1;
      void theaterApi
        .downloadCardGalleryImages(cardId, [url])
        .then((rep) => {
          if (activeCardIdRef.current !== cardId) return;
          if (rep.failed > 0 && rep.downloaded === 0 && rep.skipped === 0) {
            autoCachedUrlsRef.current.delete(url);
          }
          if (rep.downloaded > 0 && rep.scan) {
            setLocalGalleryScan(rep.scan);
            setActiveLocalGalleryFiles(rep.scan);
          }
        })
        .catch(() => {
          autoCachedUrlsRef.current.delete(url);
        })
        .finally(() => {
          autoCacheInFlightRef.current = Math.max(0, autoCacheInFlightRef.current - 1);
        });
    };
    window.addEventListener(GALLERY_AUTO_CACHE_EVENT, onAutoCache);
    return () => window.removeEventListener(GALLERY_AUTO_CACHE_EVENT, onAutoCache);
  }, []);

  const cardGalleryItems = useMemo(
    () =>
      collectCardGalleryItems({
        card: activeCard,
        session: activeSession,
        localScan: localGalleryScan,
      }),
    [activeCard, activeSession, localGalleryScan],
  );

  // Global listener so clicking any inline Markdown/HTML image or Shadow DOM CG opens the unified Lightbox
  useEffect(() => {
    const onOpenLightbox = (ev: Event) => {
      const detail = (ev as CustomEvent<{ src?: string; rawUrl?: string; title?: string }>).detail;
      if (!detail?.src) return;
      const idx = cardGalleryItems.findIndex(
        (item) =>
          item.src === detail.src ||
          (detail.rawUrl && item.rawUrl === detail.rawUrl),
      );
      if (idx >= 0) {
        setLightboxState({ items: cardGalleryItems, index: idx });
      } else {
        setLightboxState({
          items: [
            {
              id: `inline_${Date.now()}`,
              src: detail.src,
              rawUrl: detail.rawUrl || detail.src,
              title: detail.title || "插图",
              source: "session_unlocked",
              sourceLabel: "本幕插图",
              isLocal: !/^https?:\/\//i.test(detail.src),
            },
          ],
          index: 0,
        });
      }
    };
    window.addEventListener(LIGHTBOX_OPEN_EVENT, onOpenLightbox);
    return () => window.removeEventListener(LIGHTBOX_OPEN_EVENT, onOpenLightbox);
  }, [cardGalleryItems]);

  const currentOpeningGreetingIndex = useMemo(() => {
    if (classifiedActiveOpenings.length <= 1) {
      return classifiedActiveOpenings[0]?.index ?? 0;
    }
    const msg0 = widgetSeedContext.chatMessages[0];
    if (msg0 && typeof msg0.swipe_id === "number") return msg0.swipe_id;
    return classifiedActiveOpenings[0]?.index ?? 0;
  }, [classifiedActiveOpenings, widgetSeedContext.chatMessages]);

  const currentClassifiedOpening = useMemo(
    () =>
      classifiedActiveOpenings.find((o) => o.index === currentOpeningGreetingIndex) ??
      classifiedActiveOpenings[0] ??
      null,
    [classifiedActiveOpenings, currentOpeningGreetingIndex],
  );

  const handleSwitchOpeningGreeting = useCallback(
    async (targetIdx: number) => {
      if (!activeSession || sending || switchingGreeting) return;
      const target = classifiedActiveOpenings.find((g) => g.index === targetIdx);
      if (!target) return;
      setSwitchingGreeting(true);
      setOpeningPickerState(null);
      try {
        const res = await theaterApi.bridgeMessagesBatch(activeSession.id, [
          { op: "set", messageId: 0, swipeId: targetIdx },
        ]);
        if (res.session) {
          setActiveSession(res.session);
          setBeatIndex(0);
          setSessions((prev) => upsertSessionSummaryLocal(prev, res.session));
          theaterFoley.playPageTurn("forward");
          showNotice(
            `已切换至 #${target.ordinal}「${target.title}」（${target.badgeLabel}）`,
          );
        }
      } catch (err) {
        showNotice(`切换开场白失败：${String(err)}`);
      } finally {
        setSwitchingGreeting(false);
      }
    },
    [activeSession, sending, switchingGreeting, classifiedActiveOpenings, showNotice],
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
  const hasMemoryLedgerContent = Boolean(
    activeSession?.memoryTableEnabled || (activeSession?.memoryTables?.length ?? 0) > 0,
  );
  const effectiveStatusDockOpen = statusDockOpen;
  const resolvedDockTab: "ledger" | "grimoire" | "card_html" = (() => {
    if (dockPanelTab === "card_html" && cardHtmlWidgets.statusWidgets.length > 0) {
      return "card_html";
    }
    if (dockPanelTab === "grimoire" && frontispieceStatusBlocks.length > 0) {
      return "grimoire";
    }
    if (dockPanelTab === "ledger") {
      return "ledger";
    }
    if (cardHtmlWidgets.statusWidgets.length > 0 && leftDossierView === "card_html") {
      return "card_html";
    }
    if (frontispieceStatusBlocks.length > 0) {
      return "grimoire";
    }
    if (cardHtmlWidgets.statusWidgets.length > 0) {
      return "card_html";
    }
    return "ledger";
  })();
  const dockedStatusIframeActive =
    effectiveStatusDockOpen &&
    !wideWidgetModalOpen &&
    resolvedDockTab === "card_html" &&
    cardHtmlWidgets.statusWidgets.length > 0;
  const showWideFooterStatusBar =
    hasStatusDossierContent &&
    statusDisplayPlacement !== "hidden" &&
    !(effectiveStatusDockOpen && resolvedDockTab !== "ledger");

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
      if (sendingRef.current && activeSessionIdRef.current) {
        void theaterApi.cancelTurn(activeSessionIdRef.current).catch(() => {});
      }
      void theaterApi.flushCatalog().catch(() => {});
      void purgeSandboxProxyCache();
      theaterPresetRuntimeHost.dispose();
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

  const handleSelectSession = useCallback(async (sessionId: string) => {
    setConfirmDeleteSessionId(null);
    setRenamingSessionId(null);
    if (activeSession?.id === sessionId) {
      setDrawerOpen(false);
      return;
    }
    if (sendingRef.current) {
      showNotice("当前篇章正在推演，请先停笔或等待本轮完成后再切换篇章");
      return;
    }
    try {
      stopAudioAndLease();
      const loaded = await theaterApi.getSession(sessionId);
      setStreamingTurn(null);
      setLiveAtmosphere(null);
      setEditingNodeId(null);
      setSelectionAnchor(null);
      setContextMenu(null);
      setSparksPopoverOpen(false);
      sparksReqSeqRef.current += 1;
      sparksInFlightRef.current.clear();
      setGeneratingSparksKey(null);
      setSparksStyleHint("综合");
      setSparksCacheByKey({});
      setActiveSession(loaded);
      setViewingPageIndex(restoreSavedPageIndex(loaded));
      setBeatIndex(0);
      setDrawerOpen(false);
      triggerPageFlip("chapter", true);
    } catch (err) {
      showNotice(`翻阅篇章失败：${String(err)}`);
    }
  }, [activeSession?.id, showNotice, stopAudioAndLease, triggerPageFlip]);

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
    async (cardId: string, greetingIndexOverride?: number) => {
      if (sending) return;
      const targetCard = cards.find((c) => c.id === cardId);
      const recommendedIdx = targetCard
        ? pickRecommendedDefaultGreetingIndex(classifyCardOpenings(targetCard))
        : 0;
      const selectedGreetingIdx =
        greetingIndexOverride !== undefined
          ? greetingIndexOverride
          : (greetingSelections[cardId] ?? recommendedIdx);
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
        if (
          greetingIndexOverride === undefined &&
          greetingSelections[cardId] === undefined &&
          recommendedIdx > 0
        ) {
          showNotice(
            `已自动跳过仅占位符的首条开场白，直接以第 ${recommendedIdx + 1} 条正文开局`,
          );
        }
      } catch (err) {
        showNotice(`新开篇章失败：${String(err)}`);
      }
    },
    [sending, cards, greetingSelections, triggerPageFlip, showNotice],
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
      if (sending && activeSession?.id === sessionId) {
        setConfirmDeleteSessionId(null);
        showNotice("当前篇章正在生成中，请先停笔再删除");
        return;
      }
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
      if (sending && activeSession?.cardId === cardId) {
        setConfirmDeleteCardId(null);
        showNotice("当前角色卡的篇章正在生成中，请先停笔再移除");
        return;
      }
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
    [sending, activeSession?.cardId, editingVoiceCardId, showNotice],
  );

  const handleStopGeneration = useCallback(async () => {
    if (!activeSession || !sendingRef.current || stoppingRef.current) return;
    theaterFoley.playClick("soft");
    stoppingRef.current = true;
    setStopping(true);
    try {
      await theaterApi.cancelTurn(activeSession.id);
    } catch (err) {
      stoppingRef.current = false;
      setStopping(false);
      showNotice(`停笔指令发送失败：${String(err)}`);
    }
  }, [activeSession, showNotice]);

  const runTurnWithSPreset = useCallback(
    async (
      mode: "normal" | "regenerate" | "continue",
      prepParams: {
        sessionId: string;
        text?: string;
        parentNodeId?: string | null;
        nodeId?: string | null;
        guidedInstruction?: string | null;
      },
      execute: (opts?: {
        preparedRequest?: Record<string, unknown> | null;
        storageMutations?: Record<string, string | null>;
        chatMetadata?: Record<string, unknown>;
        deferOutputPreprocess?: boolean;
        prepareToken?: string;
      }) => Promise<TheaterSendTurnResponse>,
    ): Promise<TheaterSendTurnResponse> => {
      const preset = activePresetRef.current;
      const reqActive = isSPresetRequestActive(preset);
      const outActive = isSPresetOutputActive(preset);
      const hasSessionScripts =
        effectiveRenderPipeline === "tavern_compat" &&
        [
          ...(preset?.tavernHelperScripts ?? []),
          ...(activeCard?.tavernHelperScripts ?? []),
        ].some((s) => s.enabled && s.content.trim().length > 0);
      if (!reqActive && !outActive && !hasSessionScripts) {
        return execute();
      }

      let preparedRequest: Record<string, unknown> | null | undefined;
      let storageMutations: Record<string, string | null> | undefined;
      let chatMetadata: Record<string, unknown> | undefined;
      let prepareToken: string | undefined;

      if (reqActive || hasSessionScripts) {
        setSpresetPhase("preparing");
        const prepared = await theaterApi.prepareTurn({
          sessionId: prepParams.sessionId,
          mode,
          text: prepParams.text,
          parentNodeId: prepParams.parentNodeId,
          nodeId: prepParams.nodeId,
          guidedInstruction: prepParams.guidedInstruction,
        });
        if (stoppingRef.current && activeSession) {
          return {
            session: activeSession,
            latestTurn: null,
            loreMatched: 0,
            memoryWriteTarget: "theater_isolated",
            cancelled: true,
            partialSaved: false,
          };
        }
        preparedRequest = prepared.request;
        prepareToken = prepared.prepareToken;

        if (reqActive && preset?.spreset) {
          const sandboxRes = await theaterPresetRuntimeHost.prepareRequest({
            spreset: prepared.spreset ?? preset.spreset,
            request: preparedRequest,
            storage: prepared.storage ?? {},
            context: prepared.context,
          });
          if (stoppingRef.current && activeSession) {
            return {
              session: activeSession,
              latestTurn: null,
              loreMatched: 0,
              memoryWriteTarget: "theater_isolated",
              cancelled: true,
              partialSaved: false,
            };
          }
          preparedRequest = sandboxRes.request;
          if (
            sandboxRes.storageMutations &&
            Object.keys(sandboxRes.storageMutations).length > 0
          ) {
            storageMutations = sandboxRes.storageMutations;
          }
          if (sandboxRes.chatMetadata && typeof sandboxRes.chatMetadata === "object") {
            chatMetadata = sandboxRes.chatMetadata;
          }
          if (sandboxRes.warnings.length > 0) {
            showNotice(`SPreset 提示：${sandboxRes.warnings[0]}`);
          }
        }

        if (
          hasSessionScripts &&
          preparedRequest &&
          Array.isArray((preparedRequest as { messages?: unknown }).messages)
        ) {
          const currentMessages = (
            preparedRequest as { messages: Array<Record<string, unknown>> }
          ).messages;
          const intercepted = await dispatchSessionPromptReady(currentMessages, 2500);
          preparedRequest = {
            ...preparedRequest,
            messages: intercepted,
          };
        }
      }

      setSpresetPhase("idle");
      let res = await execute({
        ...(preparedRequest ? { preparedRequest } : {}),
        ...(storageMutations ? { storageMutations } : {}),
        ...(chatMetadata ? { chatMetadata } : {}),
        ...(outActive ? { deferOutputPreprocess: true } : {}),
        ...(prepareToken ? { prepareToken } : {}),
      });

      if (res.needsOutputPreprocess && res.pendingToken && preset?.spreset) {
        setSpresetPhase("finalizing");
        let processedText = res.rawText ?? "";
        try {
          const formatted = await theaterPresetRuntimeHost.formatOutput({
            spreset: preset.spreset,
            calls: res.toolCalls ?? [],
            buffer: res.rawText ?? "",
            final: true,
            resetState: true,
          });
          processedText = formatted.output;
          if (formatted.warnings.length > 0) {
            showNotice(`SPreset 输出提示：${formatted.warnings[0]}`);
          }
        } catch (err) {
          showNotice(`SPreset 输出格式化已降级为原文：${String(err)}`);
        }
        res = await theaterApi.finalizeTurn({
          pendingToken: res.pendingToken,
          processedText,
        });
      }
      setSpresetPhase("idle");
      return res;
    },
    [activeSession, showNotice, effectiveRenderPipeline, activeCard],
  );

  const handleSend = useCallback(async (contentRaw: string) => {
    if (!activeSession || sendingRef.current || sending) return;
    const content = contentRaw.trim();
    if (!content) return;
    const armedGuide = guidedNote.trim();
    // If browsing an older page, sending naturally spawns a new branch child right under that page!
    const branchParentId = isViewingHistory ? currentStoryNode?.id : undefined;
    sendingRef.current = true;
    stoppingRef.current = false;
    setStopping(false);
    setSpresetPhase("idle");
    activeStreamTurnIdRef.current = null;
    setStreamingTurn(null);
    setThinkingExpanded(null);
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
      const res = await runTurnWithSPreset(
        "normal",
        {
          sessionId: activeSession.id,
          text: content,
          parentNodeId: branchParentId,
          guidedInstruction: armedGuide || undefined,
        },
        (opts) =>
          theaterApi.sendTurn(
            activeSession.id,
            content,
            branchParentId,
            armedGuide || undefined,
            opts,
          ),
      );
      // Commit streaming->persisted handoff + sending=false in ONE synchronous React batch
      // before refreshing the sidebar catalog so `isWaitingFirstStreamBeat` never flashes true
      // and never unmounts/resets the manuscript scroll position.
      sendingRef.current = false;
      stoppingRef.current = false;
      setStopping(false);
      setSpresetPhase("idle");
      activeStreamTurnIdRef.current = null;
      setStreamingTurn(null);
      setPendingUserPrompt(null);
      setPendingNewPage(false);
      setSending(false);
      if (res.cancelled && !res.partialSaved) {
        broadcastTheaterHostEvent("generation_ended", { sessionId: activeSession.id, cancelled: true });
        setRestoreComposerDraft({ id: Date.now(), text: content });
        if (armedGuide) {
          setGuidedNote(armedGuide);
        }
        showNotice("已停笔中止（原文已保留至输入框）");
        return;
      }
      setActiveSession(res.session);
      setViewingPageIndex(null);
      setBeatIndex(0);
      broadcastTheaterHostEvent("message_received", {
        sessionId: res.session.id,
        turnId: res.latestTurn?.id ?? null,
      });
      broadcastTheaterHostEvent("generation_ended", {
        sessionId: res.session.id,
        ...(res.cancelled ? { cancelled: true } : {}),
      });
      setSessions((prev) => upsertSessionSummaryLocal(prev, res.session));
      if (res.cancelled && res.partialSaved) {
        showNotice("已停笔中止（已保留已生成正文，可点「续写」补完）");
      } else if (res.streamWarning) {
        showNotice(`流式输出中断（已保留已生成正文，可点「续写」补完）：${res.streamWarning}`);
      } else if (res.loreMatched > 0) {
        showNotice(`世界书命中 ${res.loreMatched} 条设定`);
      }
    } catch (err) {
      sendingRef.current = false;
      stoppingRef.current = false;
      setStopping(false);
      setSpresetPhase("idle");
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
  }, [activeSession, sending, isViewingHistory, currentStoryNode?.id, guidedNote, runTurnWithSPreset, showNotice]);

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

  const handleGenerateSparks = useCallback(
    async (styleOverride?: string) => {
      if (!activeSession || !latestStageTurn || sending) return;
      const turnId = latestStageTurn.id;
      const chosenStyle = (styleOverride ?? sparksStyleHint).trim() || "综合";
      const cacheKey = `${turnId}::${chosenStyle}`;
      const reqSeq = ++sparksReqSeqRef.current;
      sparksInFlightRef.current.add(cacheKey);
      setGeneratingSparksKey(cacheKey);
      theaterFoley.playClick("soft");
      try {
        const res = await theaterApi.generateSparks(activeSession.id, {
          nodeId: turnId,
          styleHint: chosenStyle !== "综合" ? chosenStyle : null,
        });
        if (latestStageTurnIdRef.current === turnId) {
          setSparksCacheByKey((prev) => ({
            ...prev,
            [cacheKey]: {
              sparks: res.sparks,
              modelUsed: res.modelUsed,
            },
          }));
          if (chosenStyle === "综合") {
            setActiveSession(res.session);
          }
        }
        if (sparksReqSeqRef.current === reqSeq) {
          theaterFoley.playClick("brass");
        }
      } catch (err) {
        if (sparksReqSeqRef.current === reqSeq) {
          showNotice(`生成「${chosenStyle}」续写灵感失败：${String(err)}`);
        }
      } finally {
        sparksInFlightRef.current.delete(cacheKey);
        setGeneratingSparksKey((cur) => (cur === cacheKey ? null : cur));
      }
    },
    [activeSession, latestStageTurn, sending, sparksStyleHint, showNotice],
  );

  const handleSelectSparksChip = useCallback(
    (chip: string) => {
      theaterFoley.playClick("soft");
      setSparksStyleHint(chip);
      if (!latestStageTurnId || sending) return;
      const cacheKey = `${latestStageTurnId}::${chip}`;
      const cached = sparksCacheRef.current[cacheKey];
      if (chip === "综合" || (cached && cached.sparks.length > 0)) {
        // Switching to `综合` or an already-cached direction displays instantly; clear active spinner state.
        sparksReqSeqRef.current += 1;
        setGeneratingSparksKey(null);
        return;
      }
      if (sparksInFlightRef.current.has(cacheKey)) {
        setGeneratingSparksKey(cacheKey);
        return;
      }
      void handleGenerateSparks(chip);
    },
    [latestStageTurnId, sending, handleGenerateSparks],
  );

  const handleExpandSpark = useCallback(
    async (spark: string, idx: number) => {
      if (!activeSession || sending || impersonating || expandingSparkIdx !== null) return;
      setExpandingSparkIdx(idx);
      theaterFoley.playClick("soft");
      try {
        const res = await theaterApi.impersonate(activeSession.id, spark);
        setRestoreComposerDraft({ id: Date.now(), text: res.draft, mode: "append" });
        setSparksPopoverOpen(false);
        theaterFoley.playClick("brass");
        showNotice("已将灵感扩写为完整台词并填入输入框");
      } catch (err) {
        showNotice(`灵感扩写失败：${String(err)}`);
      } finally {
        setExpandingSparkIdx(null);
      }
    },
    [activeSession, sending, impersonating, expandingSparkIdx, showNotice],
  );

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
      upgradeTemplate?: boolean;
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
    [activeSession, showNotice, effectiveRenderPipeline, activeCard],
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
    stoppingRef.current = false;
    setStopping(false);
    setSpresetPhase("idle");
    activeStreamTurnIdRef.current = null;
    setStreamingTurn(null);
    setThinkingExpanded(null);
    setPendingUserPrompt(currentStoryNode.userInput ?? null);
    setPendingNewPage(false);
    setSending(true);
    setEditingNodeId(null);
    broadcastTheaterHostEvent("generation_started", { sessionId: activeSession.id });
    try {
      const res = await runTurnWithSPreset(
        "regenerate",
        {
          sessionId: activeSession.id,
          nodeId: currentStoryNode.id,
        },
        (opts) => theaterApi.regenerateNode(activeSession.id, currentStoryNode.id, opts),
      );
      sendingRef.current = false;
      stoppingRef.current = false;
      setStopping(false);
      setSpresetPhase("idle");
      setStreamingTurn(null);
      setPendingUserPrompt(null);
      setPendingNewPage(false);
      setSending(false);
      if (res.cancelled && !res.partialSaved) {
        broadcastTheaterHostEvent("generation_ended", { sessionId: activeSession.id, cancelled: true });
        showNotice("已停笔中止重演");
        return;
      }
      setActiveSession(res.session);
      setViewingPageIndex(null);
      setBeatIndex(0);
      broadcastTheaterHostEvent("message_received", {
        sessionId: res.session.id,
        turnId: res.latestTurn?.id ?? null,
      });
      broadcastTheaterHostEvent("generation_ended", {
        sessionId: res.session.id,
        ...(res.cancelled ? { cancelled: true } : {}),
      });
      setSessions((prev) => upsertSessionSummaryLocal(prev, res.session));
      if (res.cancelled && res.partialSaved) {
        showNotice("已停笔中止（已保留已生成草稿，可点「续写」补完）");
      } else if (res.streamWarning) {
        showNotice(`重演流式中断（已保留已生成内容）：${res.streamWarning}`);
      } else {
        showNotice("已生成新版草稿（原稿保留在分支树中）");
      }
    } catch (err) {
      sendingRef.current = false;
      stoppingRef.current = false;
      setStopping(false);
      setSpresetPhase("idle");
      setStreamingTurn(null);
      setPendingUserPrompt(null);
      setPendingNewPage(false);
      broadcastTheaterHostEvent("generation_ended", { sessionId: activeSession.id, error: true });
      setSending(false);
      showNotice(`重演失败：${String(err)}`);
    }
  }, [activeSession, currentStoryNode, sending, runTurnWithSPreset, showNotice]);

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
      hiddenNodeIds: hiddenIds,
      unarchivedCount,
      eligibleCount,
      nextBatchCount,
      activeSmallCount,
      archiveRecommended,
    };
  }, [stagePages, activeSession?.chronicles, compactionDraft.keepRecentRawChapters, compactionDraft.archiveBatchSize]);

  const chapterIndexEntries = useMemo<TheaterChapterIndexEntry[]>(() => {
    const byParent = new Map<string, TheaterStoryNode[]>();
    const nodeById = new Map<string, TheaterStoryNode>();
    for (const n of storyNodes) {
      nodeById.set(n.id, n);
      const pk = n.parentId ?? "__root__";
      const list = byParent.get(pk) ?? [];
      list.push(n);
      byParent.set(pk, list);
    }
    return stagePages.map((page, idx) => {
      const nodeId = page.stageTurn.id;
      const node = nodeById.get(nodeId);
      const siblings = node ? (byParent.get(node.parentId ?? "__root__") ?? [node]) : [];
      const siblingIndex = Math.max(0, siblings.findIndex((s) => s.id === nodeId));
      const firstBeat = page.stageTurn.beats[0];
      const preview =
        extractTheaterStatusBlocks(firstBeat?.displayText ?? "")
          .prose.replace(/\s+/g, " ")
          .trim() || "（空白篇章）";
      return {
        pageIndex: idx,
        pageNumber: idx + 1,
        nodeId,
        userPrompt: page.userPrompt ?? undefined,
        preview,
        siblingCount: Math.max(1, siblings.length),
        siblingIndex,
        isArchived: branchChronicleStats.hiddenNodeIds.has(nodeId),
        hasCg: Boolean(page.stageTurn.cgPath),
      };
    });
  }, [stagePages, storyNodes, branchChronicleStats.hiddenNodeIds]);

  const countNodeDescendants = useCallback(
    (nodeId: string): number => {
      const seen = new Set<string>([nodeId]);
      let added = true;
      while (added) {
        added = false;
        for (const n of storyNodes) {
          if (!seen.has(n.id) && n.parentId && seen.has(n.parentId)) {
            seen.add(n.id);
            added = true;
          }
        }
      }
      return Math.max(0, seen.size - 1);
    },
    [storyNodes],
  );

  const requestDeleteChapter = useCallback(
    (entry: { nodeId: string; pageNumber: number; preview: string; siblingCount: number }) => {
      if (sending || storyNodes.length <= 1) {
        showNotice("至少保留一页开篇章节，无法删除整篇唯一节点");
        return;
      }
      setPendingDeleteChapter({
        nodeId: entry.nodeId,
        pageNumber: entry.pageNumber,
        preview: entry.preview,
        siblingCount: entry.siblingCount,
        descendantCount: countNodeDescendants(entry.nodeId),
      });
    },
    [sending, storyNodes.length, countNodeDescendants, showNotice],
  );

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
    [activeSession, showNotice, effectiveRenderPipeline, activeCard],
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
    stoppingRef.current = false;
    setStopping(false);
    setSpresetPhase("idle");
    activeStreamTurnIdRef.current = null;
    setThinkingExpanded(null);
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
      const res = await runTurnWithSPreset(
        "continue",
        {
          sessionId: activeSession.id,
          nodeId: currentStoryNode.id,
        },
        (opts) => theaterApi.continueNode(activeSession.id, currentStoryNode.id, opts),
      );
      sendingRef.current = false;
      stoppingRef.current = false;
      setStopping(false);
      setSpresetPhase("idle");
      setStreamingTurn(null);
      setPendingUserPrompt(null);
      setPendingNewPage(false);
      setSending(false);
      if (res.cancelled && !res.partialSaved) {
        broadcastTheaterHostEvent("generation_ended", { sessionId: activeSession.id, cancelled: true });
        showNotice("已停笔中止续写");
        return;
      }
      setActiveSession(res.session);
      broadcastTheaterHostEvent("message_received", {
        sessionId: res.session.id,
        turnId: res.latestTurn?.id ?? null,
      });
      broadcastTheaterHostEvent("generation_ended", {
        sessionId: res.session.id,
        ...(res.cancelled ? { cancelled: true } : {}),
      });
      setSessions((prev) => upsertSessionSummaryLocal(prev, res.session));
      if (res.cancelled && res.partialSaved) {
        showNotice("已停笔中止（已保留新增续写内容）");
      } else if (res.streamWarning) {
        showNotice(`续写流式中断（已保留新增内容）：${res.streamWarning}`);
      } else {
        showNotice("已原地续写并补全本页手稿");
      }
    } catch (err) {
      sendingRef.current = false;
      stoppingRef.current = false;
      setStopping(false);
      setSpresetPhase("idle");
      setStreamingTurn(null);
      setPendingUserPrompt(null);
      setPendingNewPage(false);
      setSending(false);
      broadcastTheaterHostEvent("generation_ended", { sessionId: activeSession.id, error: true });
      showNotice(`续写失败：${String(err)}`);
    }
  }, [activeSession, currentStoryNode, sending, runTurnWithSPreset, showNotice]);

  // ── Stable memoized collections & callbacks so 31 FPS streaming never breaks React.memo ──
  const sessionHelperScripts = useMemo(
    () => [
      ...(activePreset?.tavernHelperScripts ?? []),
      ...(activeCard?.tavernHelperScripts ?? []),
    ],
    [activePreset?.tavernHelperScripts, activeCard?.tavernHelperScripts],
  );

  const streamHistoryPages = useMemo(
    () =>
      stagePages.slice(0, activePageIndex).map((p, idx) => ({
        index: idx,
        userPrompt: p.userPrompt,
        stageTurn: p.stageTurn,
      })),
    [stagePages, activePageIndex],
  );

  const activeFloorDepth = Math.max(0, totalPages - 1 - activePageIndex);

  const preparedActiveTavernPage = useMemo(() => {
    if (
      effectiveRenderPipeline !== "tavern_compat" ||
      isLiveStreamingTurn ||
      isWaitingFirstStreamBeat
    ) {
      return null;
    }
    return prepareTavernCompatPageContent({
      rawSource: activeTurnRawSource,
      scripts: tavernDisplayRegexScripts,
      statData: activeNodeStatData,
      charName: activeCard?.name,
      userName: activePersonaName,
      floorDepth: activeFloorDepth,
    });
  }, [
    effectiveRenderPipeline,
    isLiveStreamingTurn,
    isWaitingFirstStreamBeat,
    activeTurnRawSource,
    tavernDisplayRegexScripts,
    activeNodeStatData,
    activeCard?.name,
    activePersonaName,
    activeFloorDepth,
  ]);

  const hasPresetManagedThinkingUi = useMemo(() => {
    if (!preparedActiveTavernPage) return false;
    const renderedHtml = [
      ...preparedActiveTavernPage.inlineWidgets.map((w) => `${w.name}\n${w.html}`),
      ...preparedActiveTavernPage.blocks.map((b) =>
        b.kind === "prose" ? b.text : `${b.widget.name}\n${b.widget.html}`,
      ),
    ].join("\n");
    return (
      /<details\b[^>]*class\s*=\s*["'][^"']*(?:think|cot|transam-fold|reasoning)/i.test(
        renderedHtml,
      ) ||
      preparedActiveTavernPage.inlineWidgets.some((w) =>
        /思绪|思考|思维链|think|cot|transam-fold|reasoning/i.test(
          `${w.name}\n${w.html.slice(0, 400)}`,
        ),
      )
    );
  }, [preparedActiveTavernPage]);

  const handleWidgetUpdateStatDataStable = useCallback(
    (nextStat: Record<string, unknown>, merge: boolean) => {
      void handleUpdateWidgetStatData(nextStat, merge);
    },
    [handleUpdateWidgetStatData],
  );
  const handleWidgetSetMessageStable = useCallback(
    (mid: number, msg: string, sid?: number) => {
      void handleWidgetSetMessage(mid, msg, sid);
    },
    [handleWidgetSetMessage],
  );
  const handleWidgetSetInputStable = useCallback((txt: string) => {
    setRestoreComposerDraft({ id: Date.now(), text: txt });
  }, []);
  const handleWidgetNoticeStable = useCallback((msg: string) => {
    setNotice(msg);
  }, []);
  const handleWidgetSessionUpdatedStable = useCallback((nextSession: TheaterSession) => {
    setActiveSession(nextSession);
  }, []);
  const handleWidgetWorldbooksUpdatedStable = useCallback(
    (nextWorldbooks: TheaterStateSnapshot["worldbooks"]) => {
      setTheaterSnapshot((prev) =>
        prev ? { ...prev, worldbooks: nextWorldbooks } : prev,
      );
    },
    [],
  );
  const handleWidgetGlobalVarsUpdatedStable = useCallback(
    (nextGlobalVars: Record<string, string>) => {
      setTheaterSnapshot((prev) =>
        prev ? { ...prev, globalVars: nextGlobalVars } : prev,
      );
    },
    [],
  );
  const handleWidgetPresetUpdatedStable = useCallback((nextPreset: TheaterPreset) => {
    setTheaterSnapshot((prev) =>
      prev
        ? {
            ...prev,
            presets: (prev.presets ?? []).map((p) =>
              p.id === nextPreset.id ? nextPreset : p,
            ),
          }
        : prev,
    );
  }, []);
  const handleWidgetCardUpdatedStable = useCallback((nextCard: TheaterCharacterCard) => {
    setTheaterSnapshot((prev) =>
      prev
        ? {
            ...prev,
            cards: (prev.cards ?? []).map((c) =>
              c.id === nextCard.id ? nextCard : c,
            ),
          }
        : prev,
    );
  }, []);
  const handleWidgetGlobalRegexUpdatedStable = useCallback(
    (nextGlobalRegexes: TheaterStateSnapshot["regexScripts"]) => {
      setTheaterSnapshot((prev) =>
        prev ? { ...prev, regexScripts: nextGlobalRegexes } : prev,
      );
    },
    [],
  );
  const handleWidgetTriggerContinueStable = useCallback(() => {
    void handleContinueCurrentPage();
  }, [handleContinueCurrentPage]);
  const handleStreamJumpToPageStable = useCallback((idx: number) => {
    theaterFoley.playPageTurn("back");
    setViewingPageIndex(idx);
  }, []);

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
    async (nodeId: string, mode: "single" | "prune" = "prune") => {
      if (!activeSession || sending) return;
      setDeletingChapter(true);
      try {
        stopAudioAndLease();
        const prevIdx = activePageIndex;
        const wasLatest = viewingPageIndex === null;
        const updated = await theaterApi.deleteNode(activeSession.id, nodeId, mode);
        setStreamingTurn(null);
        setActiveSession(updated);
        setSessions((prev) => upsertSessionSummaryLocal(prev, updated));
        setPendingDeleteChapter(null);
        const nextPageCount = updated.turns.filter(
          (t) => t.role === "stage" && t.beats.length > 0,
        ).length;
        if (wasLatest || nextPageCount <= 1) {
          setViewingPageIndex(null);
        } else {
          const clampedIdx = Math.max(0, Math.min(nextPageCount - 1, prevIdx));
          setViewingPageIndex(clampedIdx >= nextPageCount - 1 ? null : clampedIdx);
        }
        setBeatIndex(0);
        triggerPageFlip("chapter-back", true);
        showNotice(
          mode === "single"
            ? "已仅删该章并自动衔接后续章节"
            : "已删除该章节节点",
        );
      } catch (err) {
        showNotice(`删除章节失败：${String(err)}`);
      } finally {
        setDeletingChapter(false);
      }
    },
    [
      activePageIndex,
      activeSession,
      sending,
      stopAudioAndLease,
      triggerPageFlip,
      viewingPageIndex,
      showNotice,
    ],
  );

  const handleBranchTreeSelect = useCallback(
    (nodeId: string, followLatest: boolean) => {
      void handleSelectTreeNode(nodeId, followLatest);
      if (!followLatest) setBacklogOpen(false);
    },
    [handleSelectTreeNode],
  );

  const handleBranchTreeDelete = useCallback(
    (nodeId: string, mode: "single" | "prune" = "prune") => {
      void handleDeleteTreeNode(nodeId, mode);
    },
    [handleDeleteTreeNode],
  );

  const handleImportFiles = useCallback(async (files: FileList | null) => {
    if (!files || files.length === 0) return;
    const file = files[0];
    try {
      const b64 = await fileToBase64(file);
      const card = await theaterApi.importCard(b64);
      const compat = analyzeCardCompatibility(card);
      const session = await theaterApi.createSession(
        card.id,
        undefined,
        compat.recommendedGreetingIndex > 0 ? compat.recommendedGreetingIndex : undefined,
      );
      const state = await theaterApi.getState();
      setTheaterSnapshot(state);
      setCards(state.cards);
      setSessions(state.sessions);
      setActiveSession(session);
      setStreamingTurn(null);
      setLiveAtmosphere(null);
      setViewingPageIndex(null);
      setBeatIndex(0);
      setDrawerOpen(false);
      triggerPageFlip("chapter", true);
      const spritePart =
        card.visualKind === "portrait_sprites"
          ? `（${Object.keys(card.expressionSprites ?? {}).length} 张表情差分）`
          : "";
      showNotice(
        `已导入「${card.name}」${spritePart} · ${compat.badgeLabel}：${compat.summary}`,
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

  // ── Desktop Interaction Layer: Selection Popover, Context Menu, In-Session Search & Scoped Shortcuts ──

  const clearSelectionPopover = useCallback(() => {
    setSelectionAnchor(null);
  }, []);

  const copyTextToClipboard = useCallback(
    async (text: string, label = "已复制文本") => {
      const clean = text.trim();
      if (!clean) return;
      try {
        if (navigator.clipboard?.writeText) {
          await navigator.clipboard.writeText(clean);
        } else {
          const ta = document.createElement("textarea");
          ta.value = clean;
          ta.style.position = "fixed";
          ta.style.opacity = "0";
          document.body.appendChild(ta);
          ta.select();
          document.execCommand("copy");
          document.body.removeChild(ta);
        }
        showNotice(label);
      } catch (err) {
        showNotice(`复制失败：${String(err)}`);
      }
    },
    [showNotice],
  );

  const handleQuoteSelectionToComposer = useCallback((text: string) => {
    const clean = text.trim();
    if (!clean) return;
    const clipped = clean.length > 260 ? `${clean.slice(0, 260)}……` : clean;
    setSelectionAnchor(null);
    window.getSelection()?.removeAllRanges();
    setRestoreComposerDraft({
      id: Date.now(),
      text: `关于「${clipped}」：\n`,
      mode: "append",
    });
  }, []);

  const handleRewriteSelectionWithDirector = useCallback(
    (text: string) => {
      const clean = text.trim();
      if (!clean) return;
      const clipped = clean.length > 220 ? `${clean.slice(0, 220)}……` : clean;
      setSelectionAnchor(null);
      window.getSelection()?.removeAllRanges();
      setGuidedNote(`请针对以下片段进行局部改写润色（保持上下文连贯）：「${clipped}」\n改写要求：`);
      setDirectorPopoverOpen(true);
      showNotice("已将选中片段设为导戏局部改写目标，补充要求后点击「重演」或直接发送");
    },
    [showNotice],
  );

  const handleAppendSelectionToNotes = useCallback(
    async (text: string) => {
      const clean = text.trim();
      if (!clean || !activeSession) return;
      setSelectionAnchor(null);
      window.getSelection()?.removeAllRanges();
      const base = (activeSession.storySummary ?? "").trim();
      const nextSummary = base ? `${base}\n\n· 摘录：${clean}` : `· 摘录：${clean}`;
      try {
        const updated = await theaterApi.updateSettings(activeSession.id, {
          storySummary: nextSummary,
        });
        setActiveSession(updated);
        setNoteSummaryDraft(nextSummary);
        theaterFoley.playWaxSeal();
        showNotice("已将选中片段追加至「备忘 · 自由手记」");
      } catch (err) {
        showNotice(`记入备忘失败：${String(err)}`);
      }
    },
    [activeSession, showNotice, effectiveRenderPipeline, activeCard],
  );

  const handleAddSelectionToWorldbook = useCallback((text: string) => {
    const clean = text.trim();
    if (!clean) return;
    setSelectionAnchor(null);
    window.getSelection()?.removeAllRanges();
    const firstSentence = clean.split(/[。！？!?\n]/)[0]?.trim() || clean;
    const name = firstSentence.replace(/^[「“"『【《]+|[」”"』】》]+$/g, "").slice(0, 18) || "摘录词条";
    setCodexInitialSection("worldbooks");
    setCodexInitialPresetSubTab(undefined);
    setCodexInitialWorldbookSeed({ id: Date.now(), name, content: clean });
    setCodexOpen(true);
  }, []);

  const handleSpeakSelectionSnippet = useCallback(
    async (text: string) => {
      const clean = text.trim();
      if (!clean) return;
      if (snippetSpeaking) {
        stopAudioAndLease();
        return;
      }
      setSelectionAnchor(null);
      const binding = activeCard?.voiceBinding;
      const language = binding?.language?.trim() || "zh";
      try {
        stopAudioAndLease();
        setSnippetSpeaking(true);
        const res = await commandBus.prepareCachedSpeech(clean.slice(0, 240), "gentle", language, {
          provider: binding?.provider?.trim() || undefined,
          model: binding?.model?.trim() || undefined,
          refAudioPath: binding?.refAudioPath?.trim() || undefined,
          style: binding?.style?.trim() || undefined,
        });
        const wavPath = res && typeof res.wav_path === "string" ? res.wav_path : null;
        if (!wavPath) {
          setSnippetSpeaking(false);
          showNotice("当前未配置可用语音合成引擎");
          return;
        }
        const lease = await theaterApi.acquireAudioLease().catch(() => null);
        leaseTokenRef.current = typeof lease?.token === "number" ? lease.token : null;
        const audio = new Audio(convertFileSrc(wavPath));
        audio.crossOrigin = "anonymous";
        audioRef.current = audio;
        const finish = () => {
          setAudioPlaying(false);
          setSnippetSpeaking(false);
          if (audioRef.current === audio) audioRef.current = null;
          const token = leaseTokenRef.current;
          if (token !== null) {
            leaseTokenRef.current = null;
            void theaterApi.releaseAudioLease(token).catch(() => {});
          }
        };
        audio.onended = finish;
        audio.onpause = finish;
        setAudioPlaying(true);
        await audio.play();
      } catch (err) {
        stopAudioAndLease();
        showNotice(`朗读选中片段失败：${String(err)}`);
      }
    },
    [snippetSpeaking, activeCard?.voiceBinding, stopAudioAndLease, showNotice],
  );

  const readActiveManuscriptSelection = useCallback((): TheaterSelectionAnchor | null => {
    if (editingNodeId || codexOpen || notesOpen || backlogOpen || drawerOpen || cgStudioOpen) {
      return null;
    }
    const container = manuscriptScrollRef.current;
    const sel = window.getSelection();
    if (!container || !sel || sel.isCollapsed || sel.rangeCount === 0) return null;
    const text = sel.toString().trim();
    if (!text) return null;
    const range = sel.getRangeAt(0);
    const common = range.commonAncestorContainer;
    if (!container.contains(common)) return null;
    const rect = range.getBoundingClientRect();
    if (rect.width === 0 && rect.height === 0) return null;
    return {
      text,
      x: rect.left + rect.width / 2,
      y: rect.top,
      below: rect.top < 84,
    };
  }, [editingNodeId, codexOpen, notesOpen, backlogOpen, drawerOpen, cgStudioOpen]);

  useEffect(() => {
    const onSelectionChange = () => {
      const sel = window.getSelection();
      if (!sel || sel.isCollapsed || !sel.toString().trim()) {
        setSelectionAnchor(null);
      }
    };
    const onMouseUp = () => {
      // Wait one microtask so browser finishes updating selection on click/double-click
      window.setTimeout(() => {
        const next = readActiveManuscriptSelection();
        setSelectionAnchor(next);
      }, 10);
    };
    document.addEventListener("selectionchange", onSelectionChange);
    window.addEventListener("mouseup", onMouseUp);
    return () => {
      document.removeEventListener("selectionchange", onSelectionChange);
      window.removeEventListener("mouseup", onMouseUp);
    };
  }, [readActiveManuscriptSelection]);

  const handleManuscriptPointerDown = useCallback((e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button === 0) {
      manuscriptPointerDownRef.current = { x: e.clientX, y: e.clientY };
    }
  }, []);

  const handleManuscriptClick = useCallback(
    (e: React.MouseEvent<HTMLDivElement>) => {
      setContextMenu(null);
      const start = manuscriptPointerDownRef.current;
      manuscriptPointerDownRef.current = null;
      if (start) {
        const dx = Math.abs(e.clientX - start.x);
        const dy = Math.abs(e.clientY - start.y);
        if (dx > 4 || dy > 4) return;
      }
      const sel = window.getSelection();
      if (sel && !sel.isCollapsed && sel.toString().trim().length > 0) {
        return;
      }
      advanceBeat();
    },
    [advanceBeat],
  );

  // Full-session search matches (`Ctrl+F`)
  const searchMatches = useMemo<TheaterSearchMatch[]>(() => {
    const q = searchQuery.trim().toLowerCase();
    if (!q) return [];
    const results: TheaterSearchMatch[] = [];
    stagePages.forEach((page, pIdx) => {
      if (page.userPrompt) {
        const lowerU = page.userPrompt.toLowerCase();
        const pos = lowerU.indexOf(q);
        if (pos >= 0) {
          const start = Math.max(0, pos - 24);
          const end = Math.min(page.userPrompt.length, pos + q.length + 42);
          results.push({
            pageIndex: pIdx,
            pageNumber: pIdx + 1,
            source: "user",
            excerpt: `${start > 0 ? "…" : ""}${page.userPrompt.slice(start, end).replace(/\s+/g, " ")}${end < page.userPrompt.length ? "…" : ""}`,
          });
        }
      }
      const fullProse = page.stageTurn.beats.map((b) => b.displayText).join("\n");
      const lowerP = fullProse.toLowerCase();
      let cursor = 0;
      let perPageCount = 0;
      while (cursor < lowerP.length && perPageCount < 6) {
        const pos = lowerP.indexOf(q, cursor);
        if (pos < 0) break;
        const start = Math.max(0, pos - 24);
        const end = Math.min(fullProse.length, pos + q.length + 44);
        results.push({
          pageIndex: pIdx,
          pageNumber: pIdx + 1,
          source: "prose",
          excerpt: `${start > 0 ? "…" : ""}${fullProse.slice(start, end).replace(/\s+/g, " ")}${end < fullProse.length ? "…" : ""}`,
        });
        cursor = pos + Math.max(1, q.length);
        perPageCount += 1;
      }
    });
    return results;
  }, [stagePages, searchQuery]);

  const jumpToSearchMatch = useCallback(
    (rawIdx: number) => {
      if (searchMatches.length === 0) return;
      const idx = ((rawIdx % searchMatches.length) + searchMatches.length) % searchMatches.length;
      setSearchMatchIdx(idx);
      const hit = searchMatches[idx];
      if (hit) {
        jumpToPage(hit.pageIndex);
      }
    },
    [searchMatches, jumpToPage],
  );

  useEffect(() => {
    setSearchMatchIdx(0);
    if (searchOpen && searchMatches.length > 0) {
      jumpToPage(searchMatches[0].pageIndex);
    }
  }, [searchQuery]); // eslint-disable-line react-hooks/exhaustive-deps

  const handleAdjustFontSize = useCallback(
    (delta: number | "reset") => {
      const nextSize =
        delta === "reset"
          ? 15
          : Math.max(12, Math.min(24, Math.round((typography.baseFontSize || 15) + delta)));
      const next = { ...typography, baseFontSize: nextSize };
      setTypography(next);
      saveTheaterTypographyConfig(next);
      showNotice(`正文字号：${nextSize}px`);
    },
    [typography, showNotice],
  );

  const handleSwitchSiblingDraft = useCallback(
    (delta: -1 | 1) => {
      if (sending || currentNodeSiblings.length <= 1) return;
      const targetIdx = currentSiblingIdx + delta;
      if (targetIdx < 0 || targetIdx >= currentNodeSiblings.length) return;
      const targetNode = currentNodeSiblings[targetIdx];
      if (targetNode) {
        void handleSelectTreeNode(targetNode.id, true);
      }
    },
    [sending, currentNodeSiblings, currentSiblingIdx, handleSelectTreeNode],
  );

  const handleManuscriptContextMenu = useCallback(
    (e: React.MouseEvent<HTMLDivElement>) => {
      if (e.shiftKey) return; // Shift + Right-Click opens native browser menu
      const target = e.target as HTMLElement | null;
      if (
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.isContentEditable)
      ) {
        return;
      }
      e.preventDefault();
      e.stopPropagation();

      const sel = window.getSelection();
      const selectedText =
        sel && !sel.isCollapsed && manuscriptScrollRef.current?.contains(sel.anchorNode)
          ? sel.toString().trim()
          : "";

      if (selectedText) {
        setSelectionAnchor(null);
        const items: TheaterContextMenuItem[] = [
          {
            id: "sel_copy",
            label: "复制选中文本",
            shortcut: "Ctrl+C",
            onSelect: () => void copyTextToClipboard(selectedText, "已复制选中文本"),
          },
          {
            id: "sel_quote",
            label: "引用到输入框回应",
            onSelect: () => handleQuoteSelectionToComposer(selectedText),
          },
          {
            id: "sel_rewrite",
            label: "设为导戏局部改写目标",
            onSelect: () => handleRewriteSelectionWithDirector(selectedText),
          },
          {
            id: "sel_notes",
            label: "记入「备忘 · 自由手记」",
            dividerBefore: true,
            disabled: !activeSession,
            onSelect: () => void handleAppendSelectionToNotes(selectedText),
          },
          {
            id: "sel_wb",
            label: "收录为世界书词条",
            onSelect: () => handleAddSelectionToWorldbook(selectedText),
          },
          {
            id: "sel_speak",
            label: snippetSpeaking ? "停止朗读选中片段" : "朗读选中片段",
            dividerBefore: true,
            onSelect: () => void handleSpeakSelectionSnippet(selectedText),
          },
        ];
        setContextMenu({
          x: e.clientX,
          y: e.clientY,
          title: `选区（${selectedText.length} 字）`,
          items,
        });
        return;
      }

      const items: TheaterContextMenuItem[] = [
        {
          id: "ms_edit",
          label: "润色本页手稿",
          shortcut: "E",
          disabled: !currentStoryNode || sending,
          onSelect: () => handleStartEditCurrentPage(),
        },
        {
          id: "ms_continue",
          label: "原地续写本页",
          shortcut: "C",
          disabled: !currentStoryNode || sending,
          onSelect: () => void handleContinueCurrentPage(),
        },
        {
          id: "ms_regen",
          label: "重演新版草稿",
          shortcut: "R",
          disabled: !currentStoryNode || sending,
          onSelect: () => void handleRegenerateCurrentPage(),
        },
      ];

      if (currentNodeSiblings.length > 1) {
        items.push(
          {
            id: "ms_prev_draft",
            label: `上一版草稿（${currentSiblingIdx + 1}/${currentNodeSiblings.length}）`,
            shortcut: "[",
            dividerBefore: true,
            disabled: currentSiblingIdx <= 0 || sending,
            onSelect: () => handleSwitchSiblingDraft(-1),
          },
          {
            id: "ms_next_draft",
            label: `下一版草稿（${currentSiblingIdx + 1}/${currentNodeSiblings.length}）`,
            shortcut: "]",
            disabled: currentSiblingIdx >= currentNodeSiblings.length - 1 || sending,
            onSelect: () => handleSwitchSiblingDraft(1),
          },
        );
      }

      if (isViewingHistory && currentStoryNode) {
        items.push({
          id: "ms_branch",
          label: "从此页分岔继续",
          accent: true,
          dividerBefore: currentNodeSiblings.length <= 1,
          disabled: sending,
          onSelect: () => void handleSelectTreeNode(currentStoryNode.id, false),
        });
      }

      items.push(
        {
          id: "ms_copy_prose",
          label: "复制本页正文",
          dividerBefore: true,
          disabled: !activeTurnDisplayText.trim(),
          onSelect: () => void copyTextToClipboard(activeTurnDisplayText, "已复制本页正文"),
        },
        {
          id: "ms_copy_raw",
          label: "复制原始手稿（含标签）",
          disabled: !activeTurnRawSource.trim(),
          onSelect: () => void copyTextToClipboard(activeTurnRawSource, "已复制本页原始手稿"),
        },
        {
          id: "ms_search",
          label: "篇内全文检索",
          shortcut: "Ctrl+F",
          dividerBefore: true,
          onSelect: () => setSearchOpen(true),
        },
        {
          id: "ms_inspector",
          label: "拼装透视查看本页上下文",
          disabled: !activeSession,
          onSelect: () => {
            setCodexInitialSection("inspector");
            setCodexInitialPresetSubTab(undefined);
            setCodexOpen(true);
          },
        },
        {
          id: "ms_delete_page",
          label:
            currentNodeSiblings.length > 1
              ? "删除当前版草稿"
              : `删除第 ${Math.max(1, activePageIndex + 1)} 幕`,
          shortcut: "Shift+Del",
          accent: true,
          dividerBefore: true,
          disabled: !currentStoryNode || sending || storyNodes.length <= 1,
          onSelect: () => {
            const entry = chapterIndexEntries[activePageIndex];
            if (entry) requestDeleteChapter(entry);
          },
        },
      );

      setContextMenu({
        x: e.clientX,
        y: e.clientY,
        title: `第 ${Math.max(1, activePageIndex + 1)} 页 · 手稿操作`,
        items,
      });
    },
    [
      activePageIndex,
      activeSession,
      activeTurnDisplayText,
      activeTurnRawSource,
      chapterIndexEntries,
      copyTextToClipboard,
      currentNodeSiblings.length,
      currentSiblingIdx,
      currentStoryNode,
      handleAddSelectionToWorldbook,
      handleAppendSelectionToNotes,
      handleContinueCurrentPage,
      handleQuoteSelectionToComposer,
      handleRegenerateCurrentPage,
      handleRewriteSelectionWithDirector,
      handleSelectTreeNode,
      handleSpeakSelectionSnippet,
      handleStartEditCurrentPage,
      handleSwitchSiblingDraft,
      isViewingHistory,
      requestDeleteChapter,
      sending,
      snippetSpeaking,
      storyNodes.length,
    ],
  );

  const handleCardContextMenu = useCallback(
    (e: React.MouseEvent<HTMLElement>) => {
      if (e.shiftKey || !activeCard) return;
      e.preventDefault();
      e.stopPropagation();
      const items: TheaterContextMenuItem[] = [
        {
          id: "card_cg",
          label: "打开本幕插画工坊",
          disabled: !activeSession,
          onSelect: () => void handleOpenCgStudio(),
        },
        {
          id: "card_render_toggle",
          label:
            effectiveRenderPipeline === "grimoire"
              ? "切换为「酒馆原版」兼容渲染"
              : "切换为「书卷视图」羊皮纸排版",
          onSelect: () =>
            void handleSetCardRenderMode(
              effectiveRenderPipeline === "grimoire" ? "tavern_compat" : "grimoire",
            ),
        },
        {
          id: "card_voice",
          label: "调整角色声线绑定",
          dividerBefore: true,
          onSelect: () => {
            setDrawerOpen(true);
            setExpandedCardIds((prev) => ({ ...prev, [activeCard.id]: true }));
            setEditingVoiceCardId(activeCard.id);
          },
        },
        {
          id: "card_codex",
          label: "打开藏书阁预设与 SPreset",
          onSelect: () => {
            setCodexInitialSection("presets");
            setCodexInitialPresetSubTab(activePreset?.spreset ? "spreset" : "basic");
            setCodexOpen(true);
          },
        },
        {
          id: "card_shortcuts",
          label: "快捷键与交互速查",
          shortcut: "?",
          dividerBefore: true,
          onSelect: () => setShortcutsHelpOpen(true),
        },
      ];
      setContextMenu({
        x: e.clientX,
        y: e.clientY,
        title: activeCard.name,
        items,
      });
    },
    [
      activeCard,
      activePreset?.spreset,
      activeSession,
      effectiveRenderPipeline,
      handleOpenCgStudio,
      handleSetCardRenderMode,
    ],
  );

  // Scoped Global Keyboard Shortcuts Dispatcher (Focus-Scope Isolated)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const inEditable = Boolean(
        target &&
          (target.tagName === "INPUT" ||
            target.tagName === "TEXTAREA" ||
            target.tagName === "SELECT" ||
            target.isContentEditable),
      );
      const ctrlOrMeta = e.ctrlKey || e.metaKey;

      // 1. In-place edit mode shortcuts (`Ctrl+S` / `Ctrl+Enter` save, `Esc` guarded exit)
      if (editingNodeId) {
        if (ctrlOrMeta && (e.key.toLowerCase() === "s" || e.key === "Enter")) {
          e.preventDefault();
          void handleSaveEditCurrentPage();
          return;
        }
        if (e.key === "Escape") {
          e.preventDefault();
          const originalCombined =
            currentStoryNode?.stageTurn.beats.map((b) => b.displayText).join("\n\n") ?? "";
          const isDirty =
            editProseDraft.trim() !== originalCombined.trim() ||
            (currentStoryNode?.userInput !== undefined &&
              editUserDraft !== (currentStoryNode.userInput ?? ""));
          const now = Date.now();
          if (isDirty && now - editDirtyEscConfirmRef.current > 2400) {
            editDirtyEscConfirmRef.current = now;
            showNotice("当前润色有未保存修改：按 Ctrl+S 保存，或再按一次 Esc 放弃");
            return;
          }
          editDirtyEscConfirmRef.current = 0;
          setEditingNodeId(null);
          return;
        }
        return;
      }

      // 2. Unified layered `Escape` dismissal (works cleanly across all layers)
      if (e.key === "Escape") {
        if (contextMenu) {
          e.preventDefault();
          setContextMenu(null);
          return;
        }
        if (selectionAnchor) {
          e.preventDefault();
          setSelectionAnchor(null);
          window.getSelection()?.removeAllRanges();
          return;
        }
        if (pendingDeleteChapter) {
          e.preventDefault();
          if (!deletingChapter) setPendingDeleteChapter(null);
          return;
        }
        if (chapterJumpOpen) {
          e.preventDefault();
          setChapterJumpOpen(false);
          return;
        }
        if (shortcutsHelpOpen) {
          e.preventDefault();
          setShortcutsHelpOpen(false);
          return;
        }
        if (searchOpen) {
          e.preventDefault();
          setSearchOpen(false);
          return;
        }
        if (lightboxState) {
          e.preventDefault();
          setLightboxState(null);
          return;
        }
        if (presetTuningOpen) {
          e.preventDefault();
          setPresetTuningOpen(false);
          return;
        }
        if (galleryOpen) {
          e.preventDefault();
          setGalleryOpen(false);
          return;
        }
        if (openingPickerState) {
          e.preventDefault();
          setOpeningPickerState(null);
          return;
        }
        if (
          modelMenuOpen ||
          viewMenuOpen ||
          directorPopoverOpen ||
          sparksPopoverOpen ||
          toolkitMenuOpen ||
          metricsPopoverOpen
        ) {
          e.preventDefault();
          setModelMenuOpen(false);
          setViewMenuOpen(false);
          setDirectorPopoverOpen(false);
          setSparksPopoverOpen(false);
          setToolkitMenuOpen(false);
          setMetricsPopoverOpen(false);
          return;
        }
        if (wideWidgetModalOpen) {
          e.preventDefault();
          setWideWidgetModalOpen(false);
          return;
        }
        if (cgStudioOpen) {
          e.preventDefault();
          if (!cgGenerating) setCgStudioOpen(false);
          return;
        }
        if (cgOverlayPath) {
          e.preventDefault();
          setCgOverlayPath(null);
          return;
        }
        if (workshopOpen) {
          e.preventDefault();
          if (
            workshopDirtyRef.current &&
            !window.confirm("写卡工坊有尚未保存的修改，确定放弃修改并返回正页吗？")
          ) {
            return;
          }
          workshopDirtyRef.current = false;
          setWorkshopOpen(false);
          return;
        }
        if (codexOpen) {
          e.preventDefault();
          setCodexOpen(false);
          setCodexInitialPresetSubTab(undefined);
          setCodexInitialWorldbookSeed(null);
          setCodexInitialModelTarget(null);
          return;
        }
        if (notesOpen) {
          e.preventDefault();
          setNotesOpen(false);
          return;
        }
        if (backlogOpen) {
          e.preventDefault();
          setBacklogOpen(false);
          return;
        }
        if (drawerOpen) {
          e.preventDefault();
          setDrawerOpen(false);
          return;
        }
        if (sendingRef.current && !stoppingRef.current && activeSessionIdRef.current) {
          e.preventDefault();
          stoppingRef.current = true;
          setStopping(true);
          void theaterApi.cancelTurn(activeSessionIdRef.current).catch(() => {});
          return;
        }
        return;
      }

      // 3. Global Ctrl/Meta shortcuts (safe even when overlays/inputs exist where appropriate)
      if (ctrlOrMeta) {
        const keyLower = e.key.toLowerCase();
        if (keyLower === "f" && !codexOpen && !cgStudioOpen) {
          e.preventDefault();
          setSearchOpen(true);
          return;
        }
        if (keyLower === "1") {
          e.preventDefault();
          setDrawerOpen((v) => !v);
          return;
        }
        if (keyLower === "2") {
          e.preventDefault();
          setNotesOpen((v) => !v);
          return;
        }
        if (keyLower === "3") {
          e.preventDefault();
          setCodexInitialSection("presets");
          setCodexInitialPresetSubTab(undefined);
          setCodexOpen((v) => !v);
          return;
        }
        if (keyLower === "4") {
          e.preventDefault();
          setBacklogOpen((v) => !v);
          return;
        }
        if (e.key === "=" || e.key === "+") {
          e.preventDefault();
          handleAdjustFontSize(1);
          return;
        }
        if (e.key === "-") {
          e.preventDefault();
          handleAdjustFontSize(-1);
          return;
        }
        if (e.key === "0") {
          e.preventDefault();
          handleAdjustFontSize("reset");
          return;
        }
        const overlayOpen =
          codexOpen ||
          cgStudioOpen ||
          cgOverlayPath !== null ||
          wideWidgetModalOpen ||
          Boolean(openingPickerState) ||
          galleryOpen ||
          Boolean(lightboxState);
        if (e.shiftKey && keyLower === "r" && !inEditable && !overlayOpen && !sending && currentStoryNode) {
          e.preventDefault();
          void handleRegenerateCurrentPage();
          return;
        }
        if (e.shiftKey && keyLower === "c" && !inEditable && !overlayOpen && !sending && currentStoryNode) {
          e.preventDefault();
          void handleContinueCurrentPage();
          return;
        }
        return;
      }

      // 4. Block single-key reading shortcuts when typing or any modal/drawer/overlay is open
      const modalBlocking =
        inEditable ||
        codexOpen ||
        cgStudioOpen ||
        cgOverlayPath !== null ||
        wideWidgetModalOpen ||
        presetTuningOpen ||
        Boolean(openingPickerState) ||
        galleryOpen ||
        Boolean(lightboxState) ||
        notesOpen ||
        backlogOpen ||
        drawerOpen ||
        shortcutsHelpOpen ||
        chapterJumpOpen ||
        Boolean(pendingDeleteChapter) ||
        Boolean(contextMenu);
      if (modalBlocking) return;

      if (e.shiftKey && e.key === "Delete") {
        if (!sending && currentStoryNode && storyNodes.length > 1) {
          e.preventDefault();
          const entry = chapterIndexEntries[activePageIndex];
          if (entry) requestDeleteChapter(entry);
        }
        return;
      }

      // Alt+Left / Alt+Right sibling draft switching
      if (e.altKey && e.key === "ArrowLeft") {
        e.preventDefault();
        handleSwitchSiblingDraft(-1);
        return;
      }
      if (e.altKey && e.key === "ArrowRight") {
        e.preventDefault();
        handleSwitchSiblingDraft(1);
        return;
      }
      if (e.altKey) return;

      if (e.key === "?") {
        e.preventDefault();
        setShortcutsHelpOpen((v) => !v);
      } else if (e.key === "/" || e.key === "i" || e.key === "I") {
        e.preventDefault();
        setComposerCollapsed(false);
        setComposerFocusNonce((n) => n + 1);
      } else if (e.key === "[") {
        e.preventDefault();
        handleSwitchSiblingDraft(-1);
      } else if (e.key === "]") {
        e.preventDefault();
        handleSwitchSiblingDraft(1);
      } else if (e.key === "Home") {
        e.preventDefault();
        if (totalPages > 1) jumpToPage(0);
      } else if (e.key === "End") {
        e.preventDefault();
        if (viewingPageIndex !== null) {
          setViewingPageIndex(null);
          setBeatIndex(0);
          triggerPageFlip("chapter", true);
        }
      } else if (e.key === "e" || e.key === "E") {
        if (!sending && currentStoryNode) {
          e.preventDefault();
          handleStartEditCurrentPage();
        }
      } else if (e.key === "r" || e.key === "R") {
        if (!sending && currentStoryNode) {
          e.preventDefault();
          void handleRegenerateCurrentPage();
        }
      } else if (e.key === "c" || e.key === "C") {
        if (!sending && currentStoryNode) {
          e.preventDefault();
          void handleContinueCurrentPage();
        }
      } else if (e.key === "m" || e.key === "M") {
        e.preventDefault();
        setVoiceOn((v) => {
          const next = !v;
          showNotice(next ? "已开启角色语音播报" : "已静音角色语音播报");
          return next;
        });
      } else if (e.code === "Space") {
        if (!isViewingHistory && currentBeat && (!beatRevealDone || clampedBeatIndex < currentBeats.length - 1)) {
          e.preventDefault();
          advanceBeat();
        }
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
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    activePageIndex,
    advanceBeat,
    backlogOpen,
    beatRevealDone,
    cgGenerating,
    cgOverlayPath,
    cgStudioOpen,
    chapterIndexEntries,
    chapterJumpOpen,
    clampedBeatIndex,
    codexOpen,
    contextMenu,
    currentBeat,
    currentBeats.length,
    currentStoryNode,
    deletingChapter,
    directorPopoverOpen,
    drawerOpen,
    editProseDraft,
    editUserDraft,
    editingNodeId,
    flipToNextPage,
    flipToPreviousPage,
    handleAdjustFontSize,
    handleContinueCurrentPage,
    handleRegenerateCurrentPage,
    handleSaveEditCurrentPage,
    handleStartEditCurrentPage,
    handleSwitchSiblingDraft,
    isViewingHistory,
    jumpToPage,
    metricsPopoverOpen,
    modelMenuOpen,
    viewMenuOpen,
    notesOpen,
    pendingDeleteChapter,
    requestDeleteChapter,
    searchOpen,
    selectionAnchor,
    sending,
    shortcutsHelpOpen,
    showNotice,
    sparksPopoverOpen,
    storyNodes.length,
    toolkitMenuOpen,
    totalPages,
    triggerPageFlip,
    viewingPageIndex,
    wideWidgetModalOpen,
    openingPickerState,
    galleryOpen,
    lightboxState,
    workshopOpen,
  ]);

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
          {isModernTavernSurface ? (
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                setSparksPopoverOpen(false);
                setMetricsPopoverOpen(false);
                setDirectorPopoverOpen(false);
                setToolkitMenuOpen((v) => !v);
              }}
              aria-label="打开剧场设定"
              title="剧场设定（语音 / 音效 / 自动翻页 / 绘插画 / 版式快捷开关）"
              className={`theater-modern-pill ${toolkitMenuOpen ? "is-active" : ""}`}
            >
              <span>设定</span>
              {(voiceOn || cgGenerating) && (
                <span
                  aria-hidden="true"
                  className={`h-1.5 w-1.5 rounded-full ${
                    cgGenerating ? "bg-amber-400 animate-pulse" : "bg-current opacity-85"
                  }`}
                />
              )}
            </button>
          ) : (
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
          )}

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
          {isModernTavernSurface ? (
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                setToolkitMenuOpen(false);
                setSparksPopoverOpen(false);
                setMetricsPopoverOpen(false);
                setDirectorPopoverOpen((v) => !v);
              }}
              title="单次导演引导（OOC 发完自动清空）、快捷指令签与 AI 替我发言（Impersonate）"
              className={`theater-modern-pill ${directorPopoverOpen ? "is-active" : ""}`}
            >
              <span>导戏</span>
              {guidedNote.trim().length > 0 && (
                <span aria-hidden="true" className="h-1.5 w-1.5 rounded-full bg-current opacity-85" />
              )}
            </button>
          ) : (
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
          )}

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

        {showWideFooterStatusBar &&
          (isModernTavernSurface ? (
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                setToolkitMenuOpen(false);
                setDirectorPopoverOpen(false);
                setMetricsPopoverOpen(false);
                setSparksPopoverOpen(false);
                if (cardHtmlWidgets.statusWidgets.length > 0 && frontispieceStatusBlocks.length === 0) {
                  setLeftDossierView("card_html");
                }
                setWideWidgetModalOpen(true);
              }}
              title="打开宽幅状态档案视窗"
              className={`theater-modern-pill ${wideWidgetModalOpen ? "is-active" : ""}`}
            >
              <span>
                状态档案
                {totalFrontispieceStatusFields > 0 ? ` (${totalFrontispieceStatusFields})` : ""}
              </span>
            </button>
          ) : (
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
          ))}

        {!isViewingHistory && latestStageTurn && (
            <div className="relative shrink-0">
              {isModernTavernSurface ? (
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    setToolkitMenuOpen(false);
                    setDirectorPopoverOpen(false);
                    setMetricsPopoverOpen(false);
                    setSparksPopoverOpen((v) => !v);
                  }}
                  title="查看或由副模型实时生成紧扣当前剧情的续写灵感（支持填入微调、AI 扩写或一键直发）"
                  className={`theater-modern-pill ${sparksPopoverOpen ? "is-active" : ""}`}
                >
                  <span>
                    续写灵感
                    {effectiveSuggestedActions.length > 0
                      ? ` (${effectiveSuggestedActions.length})`
                      : ""}
                  </span>
                </button>
              ) : (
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
                  title="查看或由副模型实时生成紧扣当前剧情的续写灵感（支持填入微调、AI 扩写或一键直发）"
                >
                  <span
                    aria-hidden="true"
                    className={`text-[9px] ${sparksPopoverOpen ? "text-[#F2D9A6]" : "text-[#B08A4E]"}`}
                  >
                    ✦
                  </span>
                  <span>
                    续写灵感
                    {effectiveSuggestedActions.length > 0
                      ? ` (${effectiveSuggestedActions.length})`
                      : ""}
                  </span>
                </GrimoireButton>
              )}

              {sparksPopoverOpen && (
                <div className="grimoire-sheet absolute bottom-full left-0 z-50 mb-2 w-[430px] max-w-[82vw] p-3 text-left">
                  <div className="mb-2 flex items-center justify-between gap-2 border-b border-[#D8C29B] pb-1.5 text-[11.5px] font-semibold tracking-[0.06em] text-[#3B2C1D]">
                    <div className="flex items-center gap-2 min-w-0">
                      <span style={{ fontFamily: "var(--font-display)" }} className="shrink-0">
                        ✦ 续写灵感
                      </span>
                      <span className="truncate font-normal text-[10px] tracking-normal text-[#856F52]">
                        {generatingSparks
                          ? `正在构思「${sparksStyleHint}」方向……`
                          : sparksSourceInfo.source === "sidecar" && sparksSourceInfo.modelUsed
                            ? `副模型 · ${formatShortModelName(sparksSourceInfo.modelUsed)}`
                            : sparksSourceInfo.source === "native"
                              ? "本幕剧情选项"
                              : sparksSourceInfo.source === "generic"
                                ? "默认兜底 · 可点右侧实时生成"
                                : sparksSourceInfo.source === "saved"
                                  ? "已绑定本幕灵感"
                                  : "点击生成剧情分支"}
                      </span>
                    </div>
                    <div className="flex items-center gap-1.5 shrink-0">
                      <button
                        type="button"
                        disabled={generatingSparks || sending}
                        onClick={() => void handleGenerateSparks(sparksStyleHint)}
                        title="调用轻量化副模型（不污染主对话 Prompt Cache），基于最近几幕实时生成 3-4 条剧情续写灵感"
                        className="rounded-full border border-[#B08A4E]/60 bg-[#F9F0DD] px-2 py-0.5 text-[10.5px] font-medium text-[#6B4A23] hover:border-[#8E3535] hover:text-[#7D2828] disabled:opacity-50 cursor-pointer"
                      >
                        {generatingSparks ? "构思中…" : "↻ 换一批"}
                      </button>
                      <button
                        type="button"
                        onClick={() => setSparksPopoverOpen(false)}
                        className="text-[#7D6A50] hover:text-[#2F2418] cursor-pointer"
                      >
                        ✕
                      </button>
                    </div>
                  </div>

                  {/* Direction Style Chips */}
                  <div className="mb-2 flex flex-wrap items-center gap-1">
                    {(["综合", "情感拉近", "推进剧情", "试探拉扯", "意外转折"] as const).map(
                      (chip) => {
                        const active = sparksStyleHint === chip;
                        const chipKey = latestStageTurnId ? `${latestStageTurnId}::${chip}` : "";
                        const isCached = Boolean(
                          chip !== "综合" && chipKey && sparksCacheByKey[chipKey]?.sparks.length,
                        );
                        const isChipLoading = Boolean(chipKey && generatingSparksKey === chipKey);
                        return (
                          <button
                            key={chip}
                            type="button"
                            disabled={sending}
                            onClick={() => handleSelectSparksChip(chip)}
                            className={`inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[10.5px] transition-colors cursor-pointer disabled:opacity-50 ${
                              active
                                ? "border-[#9E3B49]/60 bg-[#F6E4DE] font-medium text-[#7D2828]"
                                : "border-[#D8C29B]/75 bg-[#FBF6EA] text-[#6D5B47] hover:border-[#B08A4E] hover:text-[#2F2418]"
                            }`}
                          >
                            <span>{chip}</span>
                            {isChipLoading ? (
                              <span className="h-1.5 w-1.5 rounded-full bg-[#9E3B49] animate-pulse" />
                            ) : isCached ? (
                              <span
                                aria-hidden="true"
                                className="h-1 w-1 rounded-full bg-[#B08A4E]"
                                title="已缓存本幕该方向灵感"
                              />
                            ) : null}
                          </button>
                        );
                      },
                    )}
                  </div>

                  <div className="flex flex-col gap-1">
                    {generatingSparks ? (
                      <div className="space-y-1.5 rounded-[8px] border border-[#DFCFAF]/80 bg-[#FAF4E7]/80 px-3 py-2.5">
                        <div className="text-[11px] text-[#7A5E36]">
                          ✦ 副模型正在构思「{sparksStyleHint}」方向灵感……
                        </div>
                        <div className="h-5 w-[92%] animate-pulse rounded bg-[#EADBC0]/75" />
                        <div className="h-5 w-[84%] animate-pulse rounded bg-[#EADBC0]/65" />
                        <div className="h-5 w-[76%] animate-pulse rounded bg-[#EADBC0]/55" />
                      </div>
                    ) : effectiveSuggestedActions.length === 0 ? (
                      <div className="rounded-[8px] border border-dashed border-[#D8C29B] bg-[#FAF4E7]/75 px-3 py-3 text-center text-[11.5px] text-[#7D6A50]">
                        {sparksStyleHint === "综合"
                          ? "当前幕尚未附带选项，点击右上角「↻ 换一批」由副模型结合近文即时构思。"
                          : `暂无「${sparksStyleHint}」方向灵感，点击右上角「↻ 换一批」重试生成。`}
                      </div>
                    ) : (
                      effectiveSuggestedActions.map((spark, idx) => {
                        const isExpanding = expandingSparkIdx === idx;
                        return (
                          <div
                            key={`pop-spark-${idx}-${spark}`}
                            className="flex items-center gap-1"
                          >
                            <button
                              type="button"
                              onClick={() => {
                                theaterFoley.playClick("soft");
                                setRestoreComposerDraft({
                                  id: Date.now(),
                                  text: spark,
                                  mode: "append",
                                });
                                setSparksPopoverOpen(false);
                              }}
                              title="点击填入输入框微调后再发送"
                              className="theater-ink-choice flex-1"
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
                            <button
                              type="button"
                              disabled={sending || impersonating || expandingSparkIdx !== null}
                              onClick={() => void handleExpandSpark(spark, idx)}
                              title="以这条灵感为方向，让 AI 替你扩写成完整动作与台词并填入输入框"
                              className="shrink-0 rounded border border-[#D8C29B]/80 bg-[#F7EFE0]/90 px-1.5 py-1 text-[10.5px] text-[#6E5637] hover:border-[#B08A4E] hover:text-[#2F2418] disabled:opacity-45 cursor-pointer"
                            >
                              {isExpanding ? "扩写…" : "扩写"}
                            </button>
                            <button
                              type="button"
                              disabled={sending}
                              onClick={() => {
                                theaterFoley.playClick("brass");
                                setSparksPopoverOpen(false);
                                void handleSend(spark);
                              }}
                              title="立即以此灵感推进剧情"
                              className="shrink-0 rounded border border-[#9E3B49]/45 bg-[#F8EAEB]/90 px-1.5 py-1 text-[10.5px] font-medium text-[#7D2828] hover:border-[#8E3535] hover:bg-[#F3DDE0] disabled:opacity-45 cursor-pointer"
                            >
                              直发 ↵
                            </button>
                          </div>
                        );
                      })
                    )}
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
    handleGenerateSparks,
    handleSelectSparksChip,
    handleExpandSpark,
    sparksStyleHint,
    sparksCacheByKey,
    generatingSparks,
    generatingSparksKey,
    latestStageTurnId,
    expandingSparkIdx,
    sparksSourceInfo,
    handleGenerateCg,
    patchTypography,
    showNotice,
    isModernTavernSurface,
  ]);

  return (
    <div
      data-stage-theme={activeStageTheme}
      data-render-pipeline={effectiveRenderPipeline}
      data-adaptive-dark={isDarkResolvedSurface ? "1" : "0"}
      style={
        isModernTavernSurface
          ? ({
              "--card-accent": cardAccentPalette.accentHex,
              "--card-accent-ink": cardAccentPalette.accentInkHex,
              "--card-tint": cardAccentPalette.tintRgba,
              "--card-border": cardAccentPalette.borderRgba,
              "--card-is-dark": isDarkResolvedSurface ? "1" : "0",
            } as React.CSSProperties)
          : undefined
      }
      className={
        isModernTavernSurface
          ? "theater-stage-root theater-modern-stage relative w-full h-full overflow-hidden select-none flex flex-col gap-1.5 p-2.5 rounded-2xl border font-sans"
          : "theater-stage-root parchment-page relative w-full h-full overflow-hidden select-none text-[#2F2722] flex flex-col gap-1.5 p-2.5 rounded-2xl border border-[#C5A265]/58 shadow-[inset_0_0_0_1px_rgba(255,253,246,0.75),0_20px_48px_rgba(52,38,24,0.22)] font-sans"
      }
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
      {/* Delicate Single Brass Inner Frame (Grimoire / Parchment only) */}
      {!isModernTavernSurface && (
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-[5px] rounded-[12px] border border-[#C5A265]/28"
        />
      )}

      {/* Compact Book / Adaptive Stage Header */}
      <header
        data-tauri-drag-region
        className={`relative z-20 flex items-center justify-between border-b pb-1.5 px-1 cursor-move select-none gap-2 ${
          isModernTavernSurface ? "" : "border-[#C5A265]/26"
        }`}
        style={
          isModernTavernSurface
            ? { borderColor: "var(--card-border, rgba(148, 163, 184, 0.24))" }
            : undefined
        }
      >
        <div className="flex items-center gap-2 min-w-0" data-tauri-drag-region>
          <span
            className={
              isModernTavernSurface
                ? "relative flex h-6 w-6 shrink-0 items-center justify-center rounded-full border bg-white/90 overflow-hidden"
                : "relative flex h-6 w-6 shrink-0 items-center justify-center rounded-full border border-[#C5A265]/60 bg-[#FBF7EE] shadow-[0_1px_3px_rgba(72,54,34,0.08)] overflow-hidden"
            }
            style={
              isModernTavernSurface
                ? { borderColor: "var(--card-border, rgba(148, 163, 184, 0.32))" }
                : undefined
            }
          >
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
            style={isModernTavernSurface ? undefined : { fontFamily: "var(--font-display)" }}
            className={
              isModernTavernSurface
                ? `text-[14px] font-semibold tracking-[0.02em] shrink-0 ${
                    isDarkResolvedSurface ? "text-[#F3F4F6]" : "text-[#1F2328]"
                  }`
                : "text-[15.5px] font-semibold tracking-[0.1em] text-[#2B231E] shrink-0"
            }
          >
            《妮可冒险谭》
          </h1>

          {/* Quiet Clickable Model Switcher Stamp with Optional Vendor Logo */}
          {activeSession && (
            <div className="relative flex items-center" data-no-drag>
              <span
                className={`mr-2.5 h-3.5 w-px ${
                  isModernTavernSurface ? "bg-current opacity-15" : "bg-[#C5A265]/40"
                }`}
                aria-hidden="true"
              />
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  setViewMenuOpen(false);
                  setModelMenuOpen((v) => !v);
                  setManualProviderDraft(effectiveProvider || availableModelGroups[0]?.provider || "");
                  setManualModelDraft(effectiveModel || "");
                }}
                title={`当前模型：${effectiveProvider || "默认"} / ${effectiveModel || "未配置"}（点击切换本篇模型）`}
                className={
                  isModernTavernSurface
                    ? `theater-modern-pill !py-0.5 !text-[11px] ${
                        modelMenuOpen || isCustomModelOverride ? "is-active" : ""
                      }`
                    : `inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[11.5px] transition-colors cursor-pointer ${
                        modelMenuOpen || isCustomModelOverride
                          ? "border-[#9E3B49]/55 bg-[#F6E4DE]/80 text-[#7A2A34]"
                          : "border-[#C5A265]/45 bg-[#FBF7EE]/85 text-[#5D4C3E] hover:border-[#A88652] hover:text-[#2B231E]"
                      }`
                }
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

          {/* Consolidated Per-Card View Popover (`视图 ▾`: Pipeline / Stage Theme / Preset Skin / HUD Wing) */}
          {activeSession && activeCard && (
            <div className="relative flex items-center gap-1.5" data-no-drag>
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  setModelMenuOpen(false);
                  setViewMenuOpen((v) => !v);
                }}
                aria-expanded={viewMenuOpen}
                title={`当前视图：${effectiveRenderPipeline === "tavern_compat" ? "酒馆原版" : "书卷视图"} · 舞台底色：${activeStageTheme === "adaptive" ? "自适应（随卡变色）" : activeStageTheme === "nocturne" ? "暮夜墨卷" : activeStageTheme === "vellum" ? "素白画纸" : "羊皮纸"}（点击调整渲染模式、底色、预设皮肤与右侧翼栏）`}
                className={
                  isModernTavernSurface
                    ? `theater-modern-pill !py-0.5 !text-[11px] ${viewMenuOpen ? "is-active" : ""}`
                    : `inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[11px] transition-colors cursor-pointer ${
                        viewMenuOpen
                          ? "border-[#9E3B49]/55 bg-[#F6E4DE]/85 text-[#7A2A34]"
                          : "border-[#C5A265]/45 bg-[#FBF7EE]/85 text-[#5D4C3E] hover:border-[#A88652] hover:text-[#2B231E]"
                      }`
                }
              >
                <span
                  aria-hidden="true"
                  className="h-2.5 w-2.5 rounded-full border border-black/20 shrink-0"
                  style={{
                    backgroundColor:
                      activeStageTheme === "adaptive"
                        ? cardAccentPalette.accentHex
                        : activeStageTheme === "nocturne"
                          ? "#231F1D"
                          : activeStageTheme === "vellum"
                            ? "#FFFFFF"
                            : "#EFE2C6",
                  }}
                />
                <span>
                  视图 · {effectiveRenderPipeline === "tavern_compat" ? "原版" : "书卷"}
                </span>
                {effectiveStatusDockOpen && (
                  <span
                    className="h-1.5 w-1.5 rounded-full bg-[#9E3B49]"
                    title="右侧状态翼栏已开启"
                  />
                )}
                <span className="text-[9.5px] opacity-65">▾</span>
              </button>

              {viewMenuOpen && (
                <div className="absolute left-0 top-full z-50 mt-1.5 w-[280px] rounded-[11px] border border-[#C8B289] bg-[#FBF6EA] p-3 shadow-[0_14px_34px_rgba(68,50,30,0.24)] text-[#2F2418]">
                  <div className="mb-2.5 flex items-center justify-between border-b border-[#E3D3B3] pb-1.5">
                    <span className="text-[12px] font-semibold">舞台与视觉偏好</span>
                    <button
                      type="button"
                      onClick={() => setViewMenuOpen(false)}
                      className="text-[11px] text-[#7D6A50] hover:text-[#2F2418] cursor-pointer"
                    >
                      ✕
                    </button>
                  </div>

                  {/* 1. Render Pipeline */}
                  <div className="mb-3">
                    <div className="mb-1 flex items-center justify-between text-[10.5px] text-[#7D6A50]">
                      <span>渲染管线（按本卡记住）</span>
                      <span className="text-[10px]">
                        {cardRenderModePref === "auto"
                          ? `自动·${autoDetectedTavernFrontend ? "原版" : "书卷"}`
                          : "已固定"}
                      </span>
                    </div>
                    <div
                      role="group"
                      aria-label="渲染模式切换"
                      className="grid grid-cols-3 gap-1 rounded-[8px] border border-[#DFCEA9] bg-[#F4EAD6]/70 p-0.5 text-[11px]"
                    >
                      <button
                        type="button"
                        onClick={() => void handleSetCardRenderMode("grimoire")}
                        className={`rounded-[6px] py-1 transition-colors cursor-pointer ${
                          cardRenderModePref === "grimoire" ||
                          (cardRenderModePref === "auto" &&
                            effectiveRenderPipeline === "grimoire")
                            ? "bg-[#9E3B49] font-medium text-[#FDF8EE] shadow-xs"
                            : "text-[#6D5B47] hover:text-[#2B231E]"
                        }`}
                      >
                        书卷视图
                      </button>
                      <button
                        type="button"
                        onClick={() => void handleSetCardRenderMode("tavern_compat")}
                        className={`rounded-[6px] py-1 transition-colors cursor-pointer ${
                          cardRenderModePref === "tavern_compat" ||
                          (cardRenderModePref === "auto" &&
                            effectiveRenderPipeline === "tavern_compat")
                            ? "bg-[#38487E] font-medium text-[#FDF8EE] shadow-xs"
                            : "text-[#6D5B47] hover:text-[#2B231E]"
                        }`}
                      >
                        酒馆原版
                      </button>
                      <button
                        type="button"
                        onClick={() => void handleSetCardRenderMode("auto")}
                        className={`rounded-[6px] py-1 transition-colors cursor-pointer ${
                          cardRenderModePref === "auto"
                            ? "bg-[#3B2E24] font-medium text-[#FBF5E8] shadow-xs"
                            : "text-[#6D5B47] hover:text-[#2B231E]"
                        }`}
                        title={`恢复自动识别（本卡自动识别为：${autoDetectedTavernFrontend ? "酒馆原版" : "书卷视图"}）`}
                      >
                        自动
                      </button>
                    </div>
                  </div>

                  {/* 2. Per-Card Stage Surface Theme */}
                  <div className="mb-3">
                    <div className="mb-1 text-[10.5px] text-[#7D6A50]">
                      舞台底色（同步 --SmartTheme）
                    </div>
                    <div
                      role="group"
                      aria-label="舞台底色切换"
                      className="grid grid-cols-2 gap-1 rounded-[8px] border border-[#DFCEA9] bg-[#F4EAD6]/70 p-0.5 text-[11px]"
                    >
                      {(
                        [
                          {
                            id: "adaptive",
                            label: "自适应（随卡变色）",
                            title: "自动提取角色卡主色与明暗，零复古干扰（酒馆原版推荐默认）",
                            swatch: cardAccentPalette.accentHex,
                          },
                          {
                            id: "vellum",
                            label: "素白",
                            title: "素白画纸（清爽中性，适配现代/二次元卡）",
                            swatch: "#FFFFFF",
                          },
                          {
                            id: "nocturne",
                            label: "暮夜墨",
                            title: "暮夜墨卷（暖深暗色，适配暗黑/游戏 HUD 卡）",
                            swatch: "#231F1D",
                          },
                          {
                            id: "parchment",
                            label: "羊皮纸",
                            title: "羊皮纸书卷（经典复古暖纸质感）",
                            swatch: "#EFE2C6",
                          },
                        ] as const
                      ).map((item) => {
                        const active = activeStageTheme === item.id;
                        return (
                          <button
                            key={item.id}
                            type="button"
                            onClick={() => handleSetCardStageTheme(item.id)}
                            title={item.title}
                            className={`inline-flex items-center justify-center gap-1 rounded-[6px] py-1 px-1.5 transition-colors cursor-pointer ${
                              active
                                ? "bg-[#3B2E24] font-medium text-[#FBF5E8] shadow-xs"
                                : "text-[#6D5B47] hover:text-[#2B231E]"
                            }`}
                          >
                            <span
                              aria-hidden="true"
                              className="h-2.5 w-2.5 rounded-full border border-[#8E744F]/55 shrink-0"
                              style={{ backgroundColor: item.swatch }}
                            />
                            <span className="truncate">{item.label}</span>
                          </button>
                        );
                      })}
                    </div>
                  </div>

                  {/* 3. Preset HTML Skin Isolation Toggle */}
                  {effectiveRenderPipeline === "tavern_compat" && presetHasHtmlSkinRegexes && (
                    <div className="mb-3">
                      <div className="mb-1 text-[10.5px] text-[#7D6A50]">
                        预设美化 HTML 皮肤
                      </div>
                      <div className="grid grid-cols-2 gap-1 rounded-[8px] border border-[#DFCEA9] bg-[#F4EAD6]/70 p-0.5 text-[11px]">
                        <button
                          type="button"
                          onClick={() => {
                            theaterFoley.playClick("soft");
                            setPresetHtmlSkinMode("hide");
                            try {
                              localStorage.setItem("elaina_theater_preset_html_skin_mode", "hide");
                            } catch {
                              // ignore
                            }
                            showNotice(
                              "已屏蔽预设美化皮肤，保留角色卡自带轻前端（预设选项仍可在「续写灵感」中点选）",
                            );
                          }}
                          className={`rounded-[6px] py-1 transition-colors cursor-pointer ${
                            effectiveHidePresetHtmlSkins
                              ? "bg-[#3B2E24] font-medium text-[#FBF5E8]"
                              : "text-[#6D5B47] hover:text-[#2B231E]"
                          }`}
                        >
                          仅卡内前端
                        </button>
                        <button
                          type="button"
                          onClick={() => {
                            theaterFoley.playClick("soft");
                            setPresetHtmlSkinMode("show");
                            try {
                              localStorage.setItem("elaina_theater_preset_html_skin_mode", "show");
                            } catch {
                              // ignore
                            }
                            showNotice("已恢复显示预设美化皮肤组件");
                          }}
                          className={`rounded-[6px] py-1 transition-colors cursor-pointer ${
                            !effectiveHidePresetHtmlSkins
                              ? "bg-[#9E3B49] font-medium text-[#FDF8EE]"
                              : "text-[#6D5B47] hover:text-[#2B231E]"
                          }`}
                        >
                          含预设皮肤
                        </button>
                      </div>
                    </div>
                  )}

                  {/* 4. Tactile Acoustic Foley Profile & Volume */}
                  <div className="mb-3 border-t border-[#E3D3B3] pt-2.5">
                    <div className="mb-1 flex items-center justify-between text-[10.5px] text-[#7D6A50]">
                      <span>交互音效（实体声学 / 静音）</span>
                      <span className="font-mono text-[10px]">
                        {typography.foleyProfile === "silent"
                          ? "静音"
                          : `${Math.round(typography.foleyVolume * 100)}%`}
                      </span>
                    </div>
                    <div className="grid grid-cols-3 gap-1 rounded-[8px] border border-[#DFCEA9] bg-[#F4EAD6]/70 p-0.5 text-[11px]">
                      {BUILTIN_FOLEY_PROFILES.map((prof) => {
                        const active = typography.foleyProfile === prof.id;
                        return (
                          <button
                            key={prof.id}
                            type="button"
                            title={prof.hint}
                            onClick={() => {
                              patchTypography({ foleyProfile: prof.id });
                              theaterFoley.setConfig({
                                profile: prof.id,
                                volume: typography.foleyVolume,
                              });
                              if (prof.id !== "silent") {
                                theaterFoley.playCue("click_primary", { forcePreview: true });
                              }
                            }}
                            className={`rounded-[6px] py-1 transition-colors cursor-pointer ${
                              active
                                ? "bg-[#3B2E24] font-medium text-[#FBF5E8] shadow-xs"
                                : "text-[#6D5B47] hover:text-[#2B231E]"
                            }`}
                          >
                            {prof.label}
                          </button>
                        );
                      })}
                    </div>
                    {typography.foleyProfile !== "silent" && (
                      <div className="mt-1.5 flex items-center gap-2">
                        <input
                          type="range"
                          min={0}
                          max={1}
                          step={0.05}
                          aria-label="交互音效音量"
                          value={typography.foleyVolume}
                          onChange={(e) => {
                            const nextVol = Number(e.target.value);
                            patchTypography({ foleyVolume: nextVol });
                            theaterFoley.setConfig({
                              profile: typography.foleyProfile,
                              volume: nextVol,
                            });
                          }}
                          className="h-1 flex-1 accent-[#8E3535] cursor-pointer"
                        />
                        <button
                          type="button"
                          onClick={() => theaterFoley.playCue("page_forward", { forcePreview: true })}
                          className="rounded border border-[#D4BD95] bg-[#FAF2E2] px-1.5 py-0.5 text-[10px] text-[#6B5233] hover:border-[#8E3535] cursor-pointer"
                          title="试听棉纸翻页声"
                        >
                          试听
                        </button>
                      </div>
                    )}
                  </div>

                  {/* 5. Full-Width Stage & Right Dockable Status Wing */}
                  <div className="border-t border-[#E3D3B3] pt-2.5 space-y-1.5">
                    {effectiveRenderPipeline === "tavern_compat" && (
                      <>
                        <button
                          type="button"
                          onClick={() => {
                            theaterFoley.playClick("soft");
                            setTavernShowLeftFolio((prev) => {
                              const next = !prev;
                              try {
                                localStorage.setItem(
                                  "elaina_theater_tavern_show_left_folio",
                                  next ? "1" : "0",
                                );
                              } catch {
                                // ignore
                              }
                              return next;
                            });
                          }}
                          className={`flex w-full items-center justify-between rounded-[7px] border px-2.5 py-1.5 text-[11.5px] transition-colors cursor-pointer ${
                            !tavernShowLeftFolio
                              ? "border-[#38487E]/50 bg-[#EAEFF9] font-medium text-[#2A3B6A]"
                              : "border-[#DFCEA9] bg-[#FFFDF8] text-[#4C3B28] hover:border-[#B08A4E]"
                          }`}
                          title="酒馆原版默认隐藏左侧立绘栏以全宽展开卡内界面，可随时在此切回"
                        >
                          <span>酒馆原版全宽展开（隐藏左栏）</span>
                          <span className="text-[10.5px]">
                            {!tavernShowLeftFolio ? "已开启" : "已显示左栏"}
                          </span>
                        </button>
                        <button
                          type="button"
                          onClick={() => {
                            theaterFoley.playClick("soft");
                            setTavernStreamMode((prev) => {
                              const next = !prev;
                              try {
                                localStorage.setItem(
                                  "elaina_theater_tavern_stream_mode",
                                  next ? "1" : "0",
                                );
                              } catch {
                                // ignore
                              }
                              return next;
                            });
                          }}
                          className={`flex w-full items-center justify-between rounded-[7px] border px-2.5 py-1.5 text-[11.5px] transition-colors cursor-pointer ${
                            tavernStreamMode
                              ? "border-[#38487E]/50 bg-[#EAEFF9] font-medium text-[#2A3B6A]"
                              : "border-[#DFCEA9] bg-[#FFFDF8] text-[#4C3B28] hover:border-[#B08A4E]"
                          }`}
                          title="在酒馆原版下开启连续对话流（将近期历史楼层直接呈现在当前幕上方）"
                        >
                          <span>连续对话流（Canvas Stream）</span>
                          <span className="text-[10.5px]">
                            {tavernStreamMode ? "已开启" : "单页模式"}
                          </span>
                        </button>
                      </>
                    )}
                    <button
                      type="button"
                      onClick={() => {
                        handleToggleStatusDock();
                        setViewMenuOpen(false);
                      }}
                      className={`flex w-full items-center justify-between rounded-[7px] border px-2.5 py-1.5 text-[11.5px] transition-colors cursor-pointer ${
                        effectiveStatusDockOpen
                          ? "border-[#9E3B49]/55 bg-[#F4E3D7]/80 font-medium text-[#7D2828]"
                          : "border-[#DFCEA9] bg-[#FFFDF8] text-[#4C3B28] hover:border-[#B08A4E]"
                      }`}
                    >
                      <span>右侧状态与世界账簿翼栏</span>
                      <span className="text-[10.5px]">
                        {effectiveStatusDockOpen ? "已开启" : "已收起"}
                      </span>
                    </button>
                  </div>
                </div>
              )}

              {activePreset && (
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playDrawerRustle();
                    setViewMenuOpen(false);
                    setPresetTuningOpen(true);
                  }}
                  className={
                    isModernTavernSurface
                      ? "theater-modern-pill !py-0.5 !text-[10.5px]"
                      : "inline-flex items-center gap-1 rounded-full border border-[#C5A265]/45 bg-[#FBF7EE]/85 px-2 py-0.5 text-[10.5px] text-[#5C4426] hover:border-[#38487E] hover:text-[#2F3D6E] transition-colors cursor-pointer"
                  }
                  title={`打开「${activePreset.name}」预设调优台：一键拨动条目开关与角色后处理`}
                >
                  <span>⚙</span>
                  <span>调优台</span>
                </button>
              )}

              {activePreset?.spreset && (() => {
                const sp = activePreset.spreset;
                const reqOn = isSPresetRequestActive(activePreset);
                const outOn = isSPresetOutputActive(activePreset);
                const anyOn = reqOn || outOn;
                const enabledTools = Object.values(sp.toolBindings ?? {}).filter((t) => t.enabled).length;
                const activeModules: string[] = [];
                if (sp.finalRequestProcessing?.enabled && sp.finalRequestProcessing.script?.trim()) {
                  activeModules.push("请求终审脚本");
                }
                if (enabledTools > 0) activeModules.push(`虚拟工具×${enabledTools}`);
                if (outOn) activeModules.push("输出/工具流格式化");
                if (sp.chatSquash?.enabled) activeModules.push("消息压平");
                return (
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playDrawerRustle();
                      setViewMenuOpen(false);
                      setCodexInitialSection("presets");
                      setCodexInitialPresetSubTab("spreset");
                      setCodexOpen(true);
                    }}
                    className={`inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[10.5px] transition-colors cursor-pointer ${
                      anyOn
                        ? "border-[#9E3B49]/45 bg-[#F8E9E4]/90 text-[#862D3A] hover:bg-[#F3DDD6]"
                        : "border-[#C5A265]/40 bg-[#FBF7EE]/75 text-[#8A7557] hover:text-[#3A2B1D]"
                    }`}
                    title={
                      anyOn
                        ? `SPreset 隔离管线已启用：${activeModules.join(" · ")}（点击进入藏书阁调整）`
                        : "当前预设包含 SPreset 扩展，但处于旁路停用状态（点击进入藏书阁开启）"
                    }
                  >
                    <span className="text-[9.5px]">{anyOn ? "✦" : "○"}</span>
                    <span>{anyOn ? "SPreset" : "SPreset 旁路"}</span>
                  </button>
                );
              })()}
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
              setGalleryOpen((v) => !v);
            }}
            className={`theater-marginalia-btn inline-flex items-center gap-1 ${galleryOpen ? "active" : ""}`}
            title="打开本卡图库：汇总本篇已触发插图、卡内全部 CG/立绘与本地离线图包"
          >
            <span>图库</span>
            {cardGalleryItems.length > 0 && (
              <span className="text-[10.5px] opacity-75">({cardGalleryItems.length})</span>
            )}
          </button>
          <span className="h-3 w-px bg-[#C5A265]/35" aria-hidden="true" />
          <button
            type="button"
            onClick={() => {
              if (
                workshopOpen &&
                workshopDirtyRef.current &&
                !window.confirm("写卡工坊有尚未保存的修改，确定放弃修改并切换到藏书阁吗？")
              ) {
                return;
              }
              theaterFoley.playDrawerRustle();
              if (workshopOpen) {
                workshopDirtyRef.current = false;
                setWorkshopOpen(false);
              }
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
              if (
                workshopOpen &&
                workshopDirtyRef.current &&
                !window.confirm("写卡工坊有尚未保存的修改，确定放弃修改并返回正页吗？")
              ) {
                return;
              }
              theaterFoley.playDrawerRustle();
              setCodexOpen(false);
              if (workshopOpen) workshopDirtyRef.current = false;
              setWorkshopOpen((v) => !v);
            }}
            className={`theater-marginalia-btn ${workshopOpen ? "active" : ""}`}
            title="打开写卡工坊（新建/二创角色卡、世界书、轻前端预览、AI 副驾驶与 PNG 导出）"
          >
            <span>工坊</span>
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
            onClick={() => {
              theaterFoley.playClick("soft");
              setShortcutsHelpOpen((v) => !v);
            }}
            aria-label="快捷键与交互速查"
            title="快捷键与交互速查 (?)"
            className={`flex h-6 w-6 items-center justify-center rounded-full border text-[11px] font-mono transition-colors cursor-pointer ${
              shortcutsHelpOpen
                ? "border-[#9E3B49]/55 bg-[#F8E9E4] text-[#862D3A]"
                : "border-[#C5A265]/40 text-[#7A6347] hover:border-[#A88652] hover:bg-[#EFE7D6] hover:text-[#2B231E]"
            }`}
          >
            ?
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

      {/* Open Double-Page (or Full-Width Tavern Stage / 3-Column Dock) Book Spread */}
      {(() => {
        const showLeftFolio =
          effectiveRenderPipeline !== "tavern_compat" || tavernShowLeftFolio;
        const isZeroChromeCanvas =
          effectiveRenderPipeline === "tavern_compat" && !showLeftFolio;
        return (
      <div
        className={`theater-book-spread relative z-10 flex-1 min-h-0 overflow-hidden ${
          effectiveStatusDockOpen ? "has-status-dock" : ""
        } ${!showLeftFolio ? "no-left-folio" : ""} ${
          isZeroChromeCanvas ? "tavern-canvas-stage" : ""
        }`}
      >
        {/* LEFT FOLIO PAGE: Shown in Grimoire mode (and optionally in Tavern Compat via View menu) */}
        {showLeftFolio && (
        <section
          onContextMenu={handleCardContextMenu}
          className="theater-folio-left relative flex flex-col min-h-0 p-2.5"
        >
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
        )}

        {/* RIGHT FOLIO PAGE: Expanded Reading Surface + Compact Single-Line Rubric + End-of-Page Choices */}
        <section
          className={`group/page theater-folio-right flex flex-col min-h-0 ${
            effectiveRenderPipeline === "tavern_compat"
              ? "tavern-compat-surface pt-1.5 pb-1.5 px-2.5 gap-1"
              : "pt-2 pb-2 pl-5 pr-4 gap-1.5"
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

          {/* Center-Spine Linear Silk-Thread Bookmark Rail Scrubber (Grimoire spread only; hidden on zero-chrome/modern tavern stages) */}
          {!isZeroChromeCanvas && !isModernTavernSurface && (
            <TheaterBookmarkRail
              entries={chapterIndexEntries}
              activeIndex={activePageIndex}
              onSelectPage={jumpToPage}
              onOpenChapterJump={() => setChapterJumpOpen(true)}
            />
          )}

          {/* Compact Single-Line Literary Rubric Header */}
          <div
            className={`flex items-center justify-between gap-2 border-b pb-1.5 ${
              isModernTavernSurface ? "" : "border-[#C5A265]/42"
            }`}
            style={
              isModernTavernSurface
                ? { borderColor: "var(--card-border, rgba(148, 163, 184, 0.24))" }
                : undefined
            }
          >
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
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    setChapterJumpOpen(true);
                  }}
                  style={isZeroChromeCanvas || isModernTavernSurface ? undefined : { fontFamily: "var(--font-grimoire)" }}
                  className={
                    isZeroChromeCanvas || isModernTavernSurface
                      ? `shrink-0 inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] font-medium transition-colors cursor-pointer ${
                          isDarkResolvedSurface
                            ? "text-[#9CA3AF] hover:bg-white/5 hover:text-[#F3F4F6]"
                            : "text-[#4B5563] hover:bg-black/5 hover:text-[#111827]"
                        }`
                      : "shrink-0 inline-flex items-center gap-1 rounded px-1 py-0.5 text-[10px] tracking-[0.18em] text-[#8E6F42] uppercase transition-colors hover:bg-[#EFE4CE]/75 hover:text-[#7A2A34] cursor-pointer"
                  }
                  title={`第 ${displayedPageNumber} / ${displayedTotalPages} 幕（点击打开章节速览、页码直达与快捷删除）`}
                >
                  {isZeroChromeCanvas ? (
                    <span>
                      第 {displayedPageNumber} / {displayedTotalPages} 幕 ▾
                    </span>
                  ) : (
                    <>
                      <span>
                        CAPUT {toRomanNumeral(displayedPageNumber)}
                        {displayedTotalPages > 1 ? ` · ${toRomanNumeral(displayedTotalPages)}` : ""}
                      </span>
                      <span className="font-mono text-[9.5px] tracking-normal opacity-80">
                        ({displayedPageNumber}/{displayedTotalPages}) ▾
                      </span>
                    </>
                  )}
                </button>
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
              {displayedPageNumber === 1 &&
                classifiedActiveOpenings.length > 1 &&
                !sending &&
                activeSession &&
                activeCard && (() => {
                  const pos = Math.max(
                    0,
                    classifiedActiveOpenings.findIndex(
                      (g) => g.index === currentOpeningGreetingIndex,
                    ),
                  );
                  const currentItem = classifiedActiveOpenings[pos];
                  const prevItem = pos > 0 ? classifiedActiveOpenings[pos - 1] : null;
                  const nextItem =
                    pos < classifiedActiveOpenings.length - 1
                      ? classifiedActiveOpenings[pos + 1]
                      : null;
                  return (
                    <div className="relative flex shrink-0 items-center gap-0.5 rounded-full border border-[#D4BC93] bg-[#F8F0DF]/90 px-1.5 py-0.5 text-[10.5px] text-[#6E5332]">
                      <button
                        type="button"
                        disabled={!prevItem || switchingGreeting}
                        onClick={() => prevItem && void handleSwitchOpeningGreeting(prevItem.index)}
                        className="px-1 leading-none text-[#7E5E36] hover:text-[#8E3535] disabled:opacity-30 cursor-pointer"
                        title="上一个开场白"
                        aria-label="上一个开场白"
                      >
                        ‹
                      </button>
                      <button
                        type="button"
                        disabled={switchingGreeting}
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          setOpeningPickerState({ card: activeCard, mode: "switch_current" });
                        }}
                        className="inline-flex items-center gap-1.5 px-1 font-medium text-[#5A3F22] hover:text-[#8E3535] cursor-pointer"
                        title="打开双栏开场白预览器：完整阅读正文并区分正文开局、交互入口与占位符"
                      >
                        <span>
                          {switchingGreeting
                            ? "切换中…"
                            : `开场白 ${pos + 1}/${classifiedActiveOpenings.length}`}
                        </span>
                        {currentItem && currentItem.kind !== "narrative" && (
                          <span
                            className={`rounded px-1 py-[0.5px] text-[9px] font-medium ${
                              currentItem.kind === "interactive_launcher"
                                ? "bg-[#E4ECF9] text-[#2B3E73]"
                                : currentItem.kind === "prompt_seed"
                                  ? "bg-[#F7ECD8] text-[#7A4B1C]"
                                  : "bg-[#F8E4DD] text-[#8E3220]"
                            }`}
                          >
                            {currentItem.kind === "interactive_launcher"
                              ? "交互"
                              : currentItem.kind === "prompt_seed"
                                ? "AI触发"
                                : "占位符"}
                          </span>
                        )}
                        <span className="text-[9px] opacity-75">▾</span>
                      </button>
                      <button
                        type="button"
                        disabled={!nextItem || switchingGreeting}
                        onClick={() => nextItem && void handleSwitchOpeningGreeting(nextItem.index)}
                        className="px-1 leading-none text-[#7E5E36] hover:text-[#8E3535] disabled:opacity-30 cursor-pointer"
                        title="下一个开场白"
                        aria-label="下一个开场白"
                      >
                        ›
                      </button>
                    </div>
                  );
                })()}
              {!showLeftFolio && activeCard && (
                <>
                  <span
                    className={`h-3 w-px shrink-0 ${
                      isModernTavernSurface ? "bg-current opacity-15" : "bg-[#C5A265]/40"
                    }`}
                    aria-hidden="true"
                  />
                  <div className="flex min-w-0 items-center gap-1.5">
                    {(avatarSrc || spriteSrc) && (
                      <img
                        src={avatarSrc ?? spriteSrc ?? ""}
                        alt={activeCard.name}
                        className={`h-5 w-5 shrink-0 rounded-full border object-cover ${
                          isModernTavernSurface ? "" : "border-[#C5A265]/55"
                        }`}
                        style={
                          isModernTavernSurface
                            ? { borderColor: "var(--card-border, rgba(148, 163, 184, 0.35))" }
                            : undefined
                        }
                      />
                    )}
                    <span
                      style={isModernTavernSurface ? undefined : { fontFamily: "var(--font-display)" }}
                      title={activeCard.name}
                      className={`max-w-[180px] truncate text-[12.5px] font-semibold ${
                        isModernTavernSurface
                          ? isDarkResolvedSurface
                            ? "text-[#F3F4F6]"
                            : "text-[#1F2328]"
                          : "text-[#2B231E]"
                      }`}
                    >
                      {activeCard.name}
                    </span>
                    <button
                      type="button"
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        setCodexInitialSection("inspector");
                        setCodexOpen(true);
                      }}
                      className={
                        isModernTavernSurface
                          ? "theater-modern-pill !py-[1px] !px-2 !text-[10px]"
                          : "shrink-0 rounded-full border border-[#C5A265]/45 bg-[#FBF6EA]/85 px-1.5 py-[1px] text-[10px] text-[#38487E] hover:border-[#38487E]/50 cursor-pointer"
                      }
                      title="查看本卡世界书与拼装透视"
                    >
                      世界书 {activeCard.lorebook?.length ?? 0}
                    </button>
                  </div>
                </>
              )}
              {(() => {
                const speakerLabel = currentBeat?.speakerId ?? activeCard?.name ?? "旁白";
                // Avoid duplicate card title right beside the Left Folio frontispiece or compact card chip when identical.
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
                    title="保留当前版本，重新生成一版新草稿 (R)"
                  >
                    重演
                  </button>
                  {storyNodes.length > 1 && (
                    <button
                      type="button"
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        const entry = chapterIndexEntries[activePageIndex];
                        if (entry) requestDeleteChapter(entry);
                      }}
                      className="theater-marginalia-btn text-[11px] hover:!text-[#9E3B49]"
                      title="删除本页章节（支持仅删此章或连同后续剪除，快捷键 Shift+Delete）"
                    >
                      删除
                    </button>
                  )}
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

          {/* Compact Full-Session Search Strip (`Ctrl+F`) */}
          <TheaterSessionSearchBar
            open={searchOpen}
            query={searchQuery}
            matches={searchMatches}
            activeMatchIndex={searchMatchIdx}
            onQueryChange={setSearchQuery}
            onPrev={() => jumpToSearchMatch(searchMatchIdx - 1)}
            onNext={() => jumpToSearchMatch(searchMatchIdx + 1)}
            onJumpToMatch={(idx) => jumpToSearchMatch(idx)}
            onClose={() => setSearchOpen(false)}
          />

          {/* Manuscript Reading Surface: Expanded Scroll Area with End-of-Page Choices */}
          <div
            ref={manuscriptScrollRef}
            onPointerDown={handleManuscriptPointerDown}
            onClick={handleManuscriptClick}
            onContextMenu={handleManuscriptContextMenu}
            onWheel={handleManuscriptWheel}
            onScroll={(e) => {
              const el = e.currentTarget;
              lastKnownScrollTopRef.current = el.scrollTop;
              isUserNearBottomRef.current =
                el.scrollHeight - el.scrollTop - el.clientHeight < 96;
              if (selectionAnchor) clearSelectionPopover();
            }}
            className={`theater-manuscript-leaf flex-1 min-h-0 overflow-y-auto overflow-x-hidden pr-1.5 select-text cursor-text flex flex-col justify-between ${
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
              className={`min-w-0 break-words font-serif tracking-[0.02em] ${
                editingNodeId && currentStoryNode?.id === editingNodeId
                  ? "flex-1 min-h-0 flex flex-col"
                  : ""
              }`}
              style={{
                fontSize: `${typography.baseFontSize}px`,
                lineHeight: typography.lineHeight,
                color: isModernTavernSurface
                  ? isDarkResolvedSurface
                    ? "#E5E7EB"
                    : "#1F2328"
                  : typography.roles.narration.color,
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
                  {/* Isolated Session-Level Script Host (`extensions.tavern_helper` + dynamic `replaceScriptButtons`) */}
                  {effectiveRenderPipeline === "tavern_compat" && (
                      <TheaterSessionScriptHost
                        sessionId={activeSession?.id ?? null}
                        scripts={sessionHelperScripts}
                        seed={widgetSeedContext}
                        onUpdateStatData={handleWidgetUpdateStatDataStable}
                        onSetMessage={handleWidgetSetMessageStable}
                        onCreateMessages={handleWidgetCreateMessages}
                        onSendText={handleWidgetSendText}
                        onSetInput={handleWidgetSetInputStable}
                        onNotice={handleWidgetNoticeStable}
                        onSessionUpdated={handleWidgetSessionUpdatedStable}
                        onWorldbooksUpdated={handleWidgetWorldbooksUpdatedStable}
                        onGlobalVarsUpdated={handleWidgetGlobalVarsUpdatedStable}
                        onPresetUpdated={handleWidgetPresetUpdatedStable}
                        onCardUpdated={handleWidgetCardUpdatedStable}
                        onGlobalRegexUpdated={handleWidgetGlobalRegexUpdatedStable}
                        onTriggerContinue={handleWidgetTriggerContinueStable}
                      />
                    )}

                  {/* Continuous Floor Stream (`Canvas Stream` mode in `tavern_compat`) */}
                  {effectiveRenderPipeline === "tavern_compat" &&
                    tavernStreamMode &&
                    !isViewingHistory &&
                    activePageIndex > 0 && (
                      <TheaterCanvasStreamHistory
                        pages={streamHistoryPages}
                        activePageIndex={activePageIndex}
                        mergedDisplayRegexScripts={tavernDisplayRegexScripts}
                        typography={typography}
                        worldbookTerms={activeWorldbookGlossTerms}
                        stageTheme={activeStageTheme}
                        cardAccent={isModernTavernSurface ? cardAccentPalette : null}
                        charName={activeCard?.name}
                        userName={activePersonaName}
                        onJumpToPage={handleStreamJumpToPageStable}
                      />
                    )}

                  {displayedUserPrompt && (
                    <div
                      className={`${
                        effectiveRenderPipeline === "tavern_compat" ? "tavern-prose-column " : ""
                      }${
                        isModernTavernSurface
                          ? `mb-3 pl-3 border-l-2 text-[13px] leading-relaxed select-text ${
                              isDarkResolvedSurface ? "text-[#9CA3AF]" : "text-[#4B5563]"
                            }`
                          : "mb-3 pl-3 border-l-2 border-[#C5A265]/65 text-[13px] text-[#6E5B4C] leading-relaxed select-text"
                      }`}
                      style={
                        isModernTavernSurface
                          ? { borderColor: "var(--card-accent, #9CA3AF)" }
                          : undefined
                      }
                    >
                      「{displayedUserPrompt}」
                    </div>
                  )}

                  {/* Collapsible CoT Foldout (`✦ 思绪折页`) with memoized post-regex auto chrome de-duplication */}
                  {typography.showThinkingPanel &&
                    effectiveThinkingText &&
                    (isWaitingFirstStreamBeat ||
                      effectiveRenderPipeline !== "tavern_compat" ||
                      !hasPresetManagedThinkingUi) && (() => {
                    const isThinkingOpen = thinkingExpanded ?? isWaitingFirstStreamBeat;
                    return (
                      <div
                        onClick={(e) => e.stopPropagation()}
                        className={`${
                          effectiveRenderPipeline === "tavern_compat" ? "tavern-prose-column " : ""
                        }${
                          isModernTavernSurface
                            ? `mb-3 rounded-[10px] border text-[12px] ${
                                isDarkResolvedSurface ? "text-[#D1D5DB]" : "text-[#4B5563]"
                              }`
                            : "mb-3 rounded-[9px] border border-[#D4C09B]/80 bg-[#F6EFE0]/88 text-[12px] text-[#5D4C3B] shadow-[inset_0_1px_0_rgba(255,253,246,0.7)]"
                        }`}
                        style={
                          isModernTavernSurface
                            ? {
                                borderColor: "var(--card-border, rgba(148, 163, 184, 0.28))",
                                backgroundColor: "var(--card-tint, rgba(107, 114, 128, 0.05))",
                              }
                            : undefined
                        }
                      >
                        <button
                          type="button"
                          onClick={() => {
                            theaterFoley.playClick("soft");
                            setThinkingExpanded(!isThinkingOpen);
                          }}
                          className={`flex w-full items-center justify-between gap-2 px-3 py-1.5 text-left rounded-[9px] transition-colors cursor-pointer ${
                            isModernTavernSurface ? "hover:bg-black/5" : "hover:bg-[#EFE4CE]/65"
                          }`}
                        >
                          <span
                            className={`inline-flex items-center gap-1.5 font-medium ${
                              isModernTavernSurface ? "" : "text-[#7A5E36]"
                            }`}
                            style={
                              isModernTavernSurface
                                ? { color: "var(--card-accent-ink, #374151)" }
                                : undefined
                            }
                          >
                            <span
                              className={`text-[11px] ${
                                isWaitingFirstStreamBeat ? "animate-pulse" : ""
                              } ${!isModernTavernSurface && isWaitingFirstStreamBeat ? "text-[#9E3B49]" : ""}`}
                            >
                              ✦
                            </span>
                            <span>
                              {isWaitingFirstStreamBeat
                                ? `正在构思剧情……（已推演 ${effectiveThinkingText.length} 字）`
                                : `思绪折页 · 已收录 ${effectiveThinkingText.length} 字推演`}
                            </span>
                          </span>
                          <span className="shrink-0 text-[10.5px] opacity-70">
                            {isThinkingOpen ? "收起 ▴" : "展开 ▾"}
                          </span>
                        </button>
                        {isThinkingOpen && (
                          <div
                            className={`max-h-[200px] overflow-y-auto border-t px-3 py-2 font-serif text-[12px] leading-[1.7] whitespace-pre-wrap select-text ${
                              isModernTavernSurface
                                ? isDarkResolvedSurface
                                  ? "text-[#D1D5DB]"
                                  : "text-[#4B5563]"
                                : "border-[#DFCFAF]/75 text-[#6B5947]"
                            }`}
                            style={
                              isModernTavernSurface
                                ? { borderColor: "var(--card-border, rgba(148, 163, 184, 0.22))" }
                                : undefined
                            }
                          >
                            {effectiveThinkingText}
                          </div>
                        )}
                      </div>
                    );
                  })()}

                  {isWaitingFirstStreamBeat ? (
                    effectiveThinkingText ? null : (
                      <div
                        className={`flex flex-wrap items-center gap-3 ${
                          effectiveRenderPipeline === "tavern_compat" ? "tavern-prose-column" : ""
                        }`}
                      >
                        <p className="theater-manuscript-para newly-arrived text-[#7B6452]">
                          {stopping
                            ? "正在收笔中止……"
                            : spresetPhase === "preparing"
                              ? "正在经由 SPreset 隔离沙盒改写请求……"
                              : spresetPhase === "finalizing"
                                ? "正在经由 SPreset 整理虚拟工具与正文……"
                                : spresetPhase === "streaming_tool"
                                  ? "正在接收虚拟工具正文流……"
                                  : (activeSession?.streamOutput ?? true)
                                    ? "正在翻开这一页旅途……"
                                    : "正在一次性生成整页手稿，请稍候……"}
                        </p>
                        <button
                          type="button"
                          disabled={stopping}
                          onClick={() => void handleStopGeneration()}
                          className="rounded-full border border-[#9E3B49]/40 bg-[#9E3B49]/8 px-2.5 py-0.5 text-[11.5px] font-medium text-[#8B2B39] transition hover:bg-[#9E3B49]/16 disabled:opacity-50"
                          title="立即中止本次生成 (Esc)"
                        >
                          {stopping ? "收笔中…" : "■ 停笔中止"}
                        </button>
                      </div>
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
                          mergedDisplayRegexScripts={tavernDisplayRegexScripts}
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
                          stageTheme={activeStageTheme}
                          cardAccent={isModernTavernSurface ? cardAccentPalette : null}
                          floorDepth={activeFloorDepth}
                          precomputedPage={preparedActiveTavernPage}
                          dockedStatusIframeActive={dockedStatusIframeActive}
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
                          onGlobalVarsUpdated={(nextGlobalVars) =>
                            setTheaterSnapshot((prev) =>
                              prev ? { ...prev, globalVars: nextGlobalVars } : prev,
                            )
                          }
                          onPresetUpdated={(nextPreset) =>
                            setTheaterSnapshot((prev) =>
                              prev
                                ? {
                                    ...prev,
                                    presets: (prev.presets ?? []).map((p) =>
                                      p.id === nextPreset.id ? nextPreset : p,
                                    ),
                                  }
                                : prev,
                            )
                          }
                          onCardUpdated={(nextCard) =>
                            setTheaterSnapshot((prev) =>
                              prev
                                ? {
                                    ...prev,
                                    cards: (prev.cards ?? []).map((c) =>
                                      c.id === nextCard.id ? nextCard : c,
                                    ),
                                  }
                                : prev,
                            )
                          }
                          onGlobalRegexUpdated={(nextGlobalRegexes) =>
                            setTheaterSnapshot((prev) =>
                              prev ? { ...prev, regexScripts: nextGlobalRegexes } : prev,
                            )
                          }
                          onTriggerContinue={() => void handleContinueCurrentPage()}
                          unsupportedPlaceholderBanner={
                            displayedPageNumber === 1 &&
                            (currentClassifiedOpening?.kind === "unsupported_placeholder" ||
                              currentClassifiedOpening?.kind === "prompt_seed") &&
                            activeCard
                              ? {
                                  kind: currentClassifiedOpening.kind,
                                  rawSnippet: currentClassifiedOpening.rawSnippet,
                                  hasAlternativeOpenings: classifiedActiveOpenings.length > 1,
                                  onOpenOpeningPicker: () =>
                                    setOpeningPickerState({
                                      card: activeCard,
                                      mode: "switch_current",
                                    }),
                                  onGeneratePromptSeed: () => void handleContinueCurrentPage(),
                                }
                              : null
                          }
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
                          emptyPlaceholderGuard={
                            displayedPageNumber === 1 &&
                            currentClassifiedOpening &&
                            currentClassifiedOpening.kind !== "narrative" &&
                            activeCard
                              ? {
                                  kind: currentClassifiedOpening.kind,
                                  widgetName: currentClassifiedOpening.matchedWidgetName,
                                  rawSnippet: currentClassifiedOpening.rawSnippet,
                                  hasAlternativeOpenings: classifiedActiveOpenings.length > 1,
                                  onSwitchToTavernCompat: () =>
                                    void handleSetCardRenderMode("tavern_compat"),
                                  onOpenOpeningPicker: () =>
                                    setOpeningPickerState({
                                      card: activeCard,
                                      mode: "switch_current",
                                    }),
                                  onGeneratePromptSeed: () => void handleContinueCurrentPage(),
                                }
                              : null
                          }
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

          {/* Isolated Composer (Tilted Quill in Grimoire / Clean Modern Composer in Adaptive Tavern Compat) */}
          <TheaterQuillComposer
            disabled={!activeSession}
            sending={sending}
            stopping={stopping}
            compact={effectiveRenderPipeline === "tavern_compat"}
            cleanModern={isZeroChromeCanvas}
            modernStage={isModernTavernSurface}
            collapsed={composerCollapsed}
            onToggleCollapsed={() => setComposerCollapsed((v) => !v)}
            restoreDraft={restoreComposerDraft}
            focusNonce={composerFocusNonce}
            placeholder={
              isModernTavernSurface
                ? isViewingHistory
                  ? `从第 ${displayedPageNumber} 幕分岔续写……`
                  : "输入对话或行动……"
                : isViewingHistory
                  ? `从第 ${displayedPageNumber} 页分岔续写新的走向……`
                  : "蘸墨写下你的话语或行动……"
            }
            footerLeft={composerFooterLeft}
            onSubmitText={handleComposerSubmit}
            onStop={() => void handleStopGeneration()}
          />
        </section>

        {/* Layer 3: Right Dockable World Ledger / Card HUD / Status Wing */}
        {effectiveStatusDockOpen && (
          <aside
            aria-label="卡内仪表盘与世界账簿翼栏"
            className="theater-folio-dock flex flex-col min-h-0 overflow-hidden"
          >
            <div className="flex shrink-0 items-center justify-between gap-2 border-b border-[#C5A265]/30 px-3 py-2 text-[11px]">
              <div className="flex min-w-0 items-center gap-1.5 font-semibold">
                <span className="text-[#B08A4E]">✦</span>
                <span className="truncate">
                  {resolvedDockTab === "ledger"
                    ? "世界账簿"
                    : resolvedDockTab === "card_html"
                      ? cardHtmlWidgets.statusWidgets[0]?.name || "卡内面板"
                      : "状态档案"}
                </span>
              </div>
              <div className="flex shrink-0 items-center gap-1 text-[10px]">
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    setDockPanelTab("ledger");
                  }}
                  className={`rounded border px-1.5 py-0.5 cursor-pointer ${
                    resolvedDockTab === "ledger"
                      ? "border-[#9E3B49]/65 bg-[#9E3B49] text-[#FDF8EE] font-medium"
                      : "border-[#C5A265]/40 hover:border-[#A88652]"
                  }`}
                  title="查看与编辑六表世界账簿（场景 / 地图 / 人物衣装与状态 / 背包物品 / 约定 / 事件）"
                >
                  账簿
                  {hasMemoryLedgerContent && (activeSession?.memoryTables?.length ?? 0) > 0
                    ? `·${(activeSession?.memoryTables ?? []).reduce((a, t) => a + t.rows.length, 0)}`
                    : ""}
                </button>
                {frontispieceStatusBlocks.length > 0 && (
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      setDockPanelTab("grimoire");
                    }}
                    className={`rounded border px-1.5 py-0.5 cursor-pointer ${
                      resolvedDockTab === "grimoire"
                        ? "border-[#9E3B49]/65 bg-[#9E3B49] text-[#FDF8EE] font-medium"
                        : "border-[#C5A265]/40 hover:border-[#A88652]"
                    }`}
                    title="查看 MVU / 文本状态档案"
                  >
                    状态
                  </button>
                )}
                {cardHtmlWidgets.statusWidgets.length > 0 && (
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      setDockPanelTab("card_html");
                      setLeftDossierView("card_html");
                    }}
                    className={`rounded border px-1.5 py-0.5 cursor-pointer ${
                      resolvedDockTab === "card_html"
                        ? "border-[#38487E]/65 bg-[#38487E] text-[#FDF8EE] font-medium"
                        : "border-[#C5A265]/40 hover:border-[#A88652]"
                    }`}
                    title="查看角色卡原版 HTML/JS 仪表盘"
                  >
                    原版
                  </button>
                )}
                {dockedStatusIframeActive && (
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      setDockReloadCount((c) => c + 1);
                    }}
                    className="rounded border border-[#C5A265]/40 px-1.5 py-0.5 hover:border-[#A88652] cursor-pointer"
                    title="重载侧翼面板"
                  >
                    ↻
                  </button>
                )}
                {hasStatusDossierContent && resolvedDockTab !== "ledger" && (
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("brass");
                      setWideWidgetModalOpen(true);
                    }}
                    className="rounded border border-[#C5A265]/40 px-1.5 py-0.5 hover:border-[#A88652] cursor-pointer"
                    title="宽幅弹窗查看"
                  >
                    ⤢
                  </button>
                )}
                <button
                  type="button"
                  onClick={handleToggleStatusDock}
                  className="rounded px-1 py-0.5 opacity-70 hover:opacity-100 cursor-pointer"
                  title="收起状态翼栏"
                >
                  ✕
                </button>
              </div>
            </div>

            <div className="theater-scroll flex-1 min-h-0 overflow-y-auto p-2.5">
              {resolvedDockTab === "ledger" ? (
                <TheaterMemoryDockView
                  tables={activeSession?.memoryTables ?? []}
                  enabled={Boolean(activeSession?.memoryTableEnabled)}
                  updateMode={activeSession?.memoryTableUpdateMode}
                  busy={savingMemoryTables}
                  refreshing={refreshingMemoryTables}
                  onUpdate={handleUpdateMemoryTables}
                  onRefreshWithAi={handleRefreshMemoryTables}
                  onOpenFullEditor={() => {
                    setNotesTab("tables");
                    setNotesOpen(true);
                  }}
                />
              ) : dockedStatusIframeActive ? (
                <TheaterHtmlWidget
                  sessionId={activeSession?.id ?? null}
                  key={`dock-status-${cardHtmlWidgets.statusWidgets[0].id}-${displayedStageTurn?.id ?? "none"}`}
                  widget={cardHtmlWidgets.statusWidgets[0]}
                  seed={widgetSeedContext}
                  minHeight={260}
                  maxHeight={16000}
                  reloadVersion={dockReloadCount}
                  onUpdateStatData={(nextStat, merge) =>
                    void handleUpdateWidgetStatData(nextStat, merge)
                  }
                  onSetMessage={(mid, msg, sid) => void handleWidgetSetMessage(mid, msg, sid)}
                  onCreateMessages={handleWidgetCreateMessages}
                  onSendText={handleWidgetSendText}
                  onSetInput={(txt) => setRestoreComposerDraft({ id: Date.now(), text: txt })}
                  onNotice={(msg) => setNotice(msg)}
                  onFallbackToGrimoire={() => void handleSetCardRenderMode("grimoire")}
                  onSessionUpdated={(nextSession) => setActiveSession(nextSession)}
                  onWorldbooksUpdated={(nextWorldbooks) =>
                    setTheaterSnapshot((prev) =>
                      prev ? { ...prev, worldbooks: nextWorldbooks } : prev,
                    )
                  }
                  onGlobalVarsUpdated={(nextGlobalVars) =>
                    setTheaterSnapshot((prev) =>
                      prev ? { ...prev, globalVars: nextGlobalVars } : prev,
                    )
                  }
                  onTriggerContinue={() => void handleContinueCurrentPage()}
                />
              ) : frontispieceStatusBlocks.length > 0 ? (
                <div className="space-y-2.5">
                  {frontispieceStatusBlocks.map((block, bIdx) => (
                    <TheaterStatusCard
                      key={`dock-status-block-${displayedStageTurn?.id ?? "none"}-${bIdx}`}
                      block={block}
                    />
                  ))}
                </div>
              ) : (
                <div className="p-3 text-center text-[11.5px] opacity-70">
                  宽幅视窗已打开，关闭后自动恢复侧翼面板。
                </div>
              )}
            </div>
          </aside>
        )}
      </div>
        );
      })()}

      {/* Unified Character-Card & Chapters Bookcase Drawer (Lazy-loaded) */}
      {drawerOpen && (
        <React.Suspense fallback={null}>
          <TheaterCatalogDrawer
            cards={cards}
            sessions={sessions}
            activeSession={activeSession}
            activeCard={activeCard}
            theaterSnapshot={theaterSnapshot}
            fileInputRef={fileInputRef}
            drawerSearch={drawerSearch}
            setDrawerSearch={setDrawerSearch}
            bookcaseData={bookcaseData}
            expandedCardIds={expandedCardIds}
            setExpandedCardIds={setExpandedCardIds}
            greetingSelections={greetingSelections}
            setGreetingSelections={setGreetingSelections}
            editingVoiceCardId={editingVoiceCardId}
            setEditingVoiceCardId={setEditingVoiceCardId}
            voiceDraftMode={voiceDraftMode}
            setVoiceDraftMode={setVoiceDraftMode}
            voiceDraftModel={voiceDraftModel}
            setVoiceDraftModel={setVoiceDraftModel}
            voiceDraftLang={voiceDraftLang}
            setVoiceDraftLang={setVoiceDraftLang}
            voiceDraftRefAudio={voiceDraftRefAudio}
            setVoiceDraftRefAudio={setVoiceDraftRefAudio}
            confirmDeleteSessionId={confirmDeleteSessionId}
            setConfirmDeleteSessionId={setConfirmDeleteSessionId}
            renamingSessionId={renamingSessionId}
            setRenamingSessionId={setRenamingSessionId}
            renameSessionDraft={renameSessionDraft}
            setRenameSessionDraft={setRenameSessionDraft}
            confirmDeleteCardId={confirmDeleteCardId}
            setConfirmDeleteCardId={setConfirmDeleteCardId}
            resolveCardThumbPath={(card) => resolveCardExpressionSprite(card, "gentle")}
            formatRelativeTimeShort={formatRelativeTimeShort}
            onClose={() => setDrawerOpen(false)}
            onImportFiles={handleImportFiles}
            onToggleMemoryScope={handleToggleMemoryScope}
            onToggleFlowback={handleToggleFlowback}
            onSessionUpdated={setActiveSession}
            onRefreshCatalog={refreshTheaterCatalog}
            onSelectSession={handleSelectSession}
            onCreateSessionForCard={handleCreateSessionForCard}
            onOpenOpeningPicker={(card) =>
              setOpeningPickerState({ card, mode: "pick_for_new" })
            }
            onRenameSession={handleRenameSession}
            onDeleteSession={handleDeleteSession}
            onDeleteCard={handleDeleteCard}
            onSaveCardVoice={handleSaveCardVoice}
            onShowNotice={showNotice}
          />
        </React.Suspense>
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

      {/* Story Notes & Long-Term Compaction Slide-Over (Lazy-loaded) */}
      {notesOpen && activeSession && (
        <React.Suspense fallback={null}>
          <TheaterNotesDrawer
            activeSession={activeSession}
            theaterSnapshot={theaterSnapshot}
            notesTab={notesTab}
            setNotesTab={setNotesTab}
            totalPages={totalPages}
            sending={sending}
            effectiveModel={effectiveModel}
            availableModelGroups={availableModelGroups}
            branchChronicleStats={branchChronicleStats}
            compactionDraft={compactionDraft}
            setCompactionDraft={setCompactionDraft}
            archivingBatch={archivingBatch}
            consolidatingChronicles={consolidatingChronicles}
            editingChronicleId={editingChronicleId}
            setEditingChronicleId={setEditingChronicleId}
            editingChronicleTitle={editingChronicleTitle}
            setEditingChronicleTitle={setEditingChronicleTitle}
            editingChronicleContent={editingChronicleContent}
            setEditingChronicleContent={setEditingChronicleContent}
            savingMemoryTables={savingMemoryTables}
            refreshingMemoryTables={refreshingMemoryTables}
            savingNotes={savingNotes}
            summarizingSession={summarizingSession}
            notePersonaDraft={notePersonaDraft}
            setNotePersonaDraft={setNotePersonaDraft}
            noteUserNameOverrideDraft={noteUserNameOverrideDraft}
            setNoteUserNameOverrideDraft={setNoteUserNameOverrideDraft}
            noteDepthDraft={noteDepthDraft}
            setNoteDepthDraft={setNoteDepthDraft}
            noteRoleDraft={noteRoleDraft}
            setNoteRoleDraft={setNoteRoleDraft}
            noteAuthorDraft={noteAuthorDraft}
            setNoteAuthorDraft={setNoteAuthorDraft}
            noteSummaryDraft={noteSummaryDraft}
            setNoteSummaryDraft={setNoteSummaryDraft}
            onClose={() => setNotesOpen(false)}
            onOpenCodexSection={(sec) => {
              setNotesOpen(false);
              setCodexInitialSection(sec);
              setCodexOpen(true);
            }}
            onUpdateMemoryTables={handleUpdateMemoryTables}
            onRefreshMemoryTables={handleRefreshMemoryTables}
            onArchiveBatch={handleArchiveBatch}
            onConsolidateChronicles={handleConsolidateChronicles}
            onToggleChronicleHide={handleToggleChronicleHide}
            onSaveChronicleEdit={handleSaveChronicleEdit}
            onPromoteChronicle={handlePromoteChronicle}
            onDeleteChronicle={handleDeleteChronicle}
            onSummarizeCurrentSession={handleSummarizeCurrentSession}
            onSaveStoryNotes={handleSaveStoryNotes}
          />
        </React.Suspense>
      )}

      {/* Integrated Character Card Authoring Workbench (`写卡工坊`) */}
      {workshopOpen && (
        <div className="absolute inset-x-3 bottom-3 top-[52px] z-40 shadow-[0_14px_40px_rgba(68,50,30,0.24)]">
          <React.Suspense
            fallback={
              <div className="parchment-page flex h-full w-full items-center justify-center rounded-2xl border border-[#C5A265]/45 text-xs text-[#7D6E5F]">
                正在打开写卡工坊…
              </div>
            }
          >
            <TheaterCardWorkshop
              cards={cards}
              initialCardId={activeCard?.id ?? null}
              effectiveProvider={effectiveProvider}
              effectiveModel={effectiveModel}
              onRefreshState={refreshTheaterCatalog}
              onHotPlaytest={async (card) => {
                const session = await theaterApi.createSession(card.id);
                await refreshTheaterCatalog();
                setActiveSession(session);
                setStreamingTurn(null);
                setLiveAtmosphere(null);
                setViewingPageIndex(null);
                setBeatIndex(0);
                setWorkshopOpen(false);
                workshopDirtyRef.current = false;
                triggerPageFlip("chapter", true);
                showNotice(`已用草稿「${card.name}」开启热试玩篇章`);
              }}
              onDirtyChange={(isDirty) => {
                workshopDirtyRef.current = isDirty;
              }}
              onClose={() => {
                workshopDirtyRef.current = false;
                setWorkshopOpen(false);
              }}
            />
          </React.Suspense>
        </div>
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
              initialPresetSubTab={codexInitialPresetSubTab}
              initialWorldbookSeed={codexInitialWorldbookSeed}
              initialModelTarget={codexInitialModelTarget}
              onRefreshState={refreshTheaterCatalog}
              onSessionUpdated={(updated) => setActiveSession(updated)}
              onClose={() => {
                theaterFoley.playDrawerRustle();
                setCodexOpen(false);
                setCodexInitialPresetSubTab(undefined);
                setCodexInitialWorldbookSeed(null);
                setCodexInitialModelTarget(null);
              }}
            />
          </React.Suspense>
        </div>
      )}

      {/* Sunlit Parchment Illustration Studio Modal (Lazy-loaded) */}
      {cgStudioOpen && (
        <React.Suspense fallback={null}>
          <TheaterCgStudioModal
            displayedPageRoman={toRomanNumeral(displayedPageNumber)}
            hasExistingCg={Boolean(displayedStageTurn?.cgPath)}
            drawingDraft={drawingDraft}
            setDrawingDraft={setDrawingDraft}
            compatibleDrawingProviders={compatibleDrawingProviders}
            globalImagePrimary={runtimeConfig?.image_primary}
            cgPromptDraft={cgPromptDraft}
            setCgPromptDraft={setCgPromptDraft}
            cgPromptUsedLlm={cgPromptUsedLlm}
            cgDraftingPrompt={cgDraftingPrompt}
            cgGenerating={cgGenerating}
            savingDrawingCfg={savingDrawingCfg}
            onDraftPrompt={handleDraftCgPrompt}
            onSaveConfig={handleSaveDrawingConfig}
            onGenerateCg={handleGenerateCg}
            onClose={() => setCgStudioOpen(false)}
          />
        </React.Suspense>
      )}

      {/* Wide Status Dossier Modal (Lazy-loaded) */}
      {wideWidgetModalOpen && hasStatusDossierContent && (
        <React.Suspense fallback={null}>
          <TheaterWideStatusModal
            sessionId={activeSession?.id ?? null}
            turnId={displayedStageTurn?.id ?? "init"}
            cardName={activeCard?.name ?? "本幕"}
            effectiveRenderPipeline={effectiveRenderPipeline}
            leftDossierView={leftDossierView}
            setLeftDossierView={setLeftDossierView}
            totalFields={totalFrontispieceStatusFields}
            frontispieceStatusBlocks={frontispieceStatusBlocks}
            statusWidgets={cardHtmlWidgets.statusWidgets}
            widgetSeedContext={widgetSeedContext}
            onClose={() => setWideWidgetModalOpen(false)}
            onOpenCompactionSettings={() => {
              setNotesTab("chronicles");
              setNotesOpen(true);
            }}
            onUpdateStatData={(nextStat, merge) =>
              void handleUpdateWidgetStatData(nextStat, merge)
            }
            onSetMessage={(mid, msg, sid) => void handleWidgetSetMessage(mid, msg, sid)}
            onCreateMessages={handleWidgetCreateMessages}
            onSendText={handleWidgetSendText}
            onSetInput={(txt) => setRestoreComposerDraft({ id: Date.now(), text: txt })}
            onNotice={(msg) => setNotice(msg)}
            onFallbackToGrimoire={() => void handleSetCardRenderMode("grimoire")}
            onSessionUpdated={(nextSession) => setActiveSession(nextSession)}
            onWorldbooksUpdated={(nextWorldbooks) =>
              setTheaterSnapshot((prev) =>
                prev ? { ...prev, worldbooks: nextWorldbooks } : prev,
              )
            }
            onGlobalVarsUpdated={(nextGlobalVars) =>
              setTheaterSnapshot((prev) =>
                prev ? { ...prev, globalVars: nextGlobalVars } : prev,
              )
            }
            onTriggerContinue={() => void handleContinueCurrentPage()}
          />
        </React.Suspense>
      )}

      {/* Floating Sunlit-Parchment Text Selection Popover */}
      <TheaterSelectionPopover
        anchor={selectionAnchor}
        speaking={snippetSpeaking}
        onCopy={(text) => {
          setSelectionAnchor(null);
          void copyTextToClipboard(text, "已复制选中文本");
        }}
        onQuoteToComposer={handleQuoteSelectionToComposer}
        onRewriteWithDirector={handleRewriteSelectionWithDirector}
        onAppendToNotes={(text) => void handleAppendSelectionToNotes(text)}
        onAddToWorldbook={handleAddSelectionToWorldbook}
        onSpeakSnippet={(text) => void handleSpeakSelectionSnippet(text)}
      />

      {/* Semantic Sunlit-Parchment Context Menu (Shift+Right-Click preserves native menu) */}
      <TheaterContextMenu menu={contextMenu} onClose={() => setContextMenu(null)} />

      {/* Clickable Chapter Navigator & Quick Delete Modal (`CAPUT X · Y`) */}
      <TheaterChapterJumpModal
        open={chapterJumpOpen}
        entries={chapterIndexEntries}
        activeIndex={activePageIndex}
        busy={sending || deletingChapter}
        canDelete={storyNodes.length > 1}
        onJumpToPage={jumpToPage}
        onRequestDelete={(entry) => {
          setChapterJumpOpen(false);
          requestDeleteChapter(entry);
        }}
        onClose={() => setChapterJumpOpen(false)}
      />

      {/* Calm Single-Chapter Stitch vs Subtree Prune Delete Confirmation Modal */}
      <TheaterDeleteChapterModal
        target={pendingDeleteChapter}
        busy={deletingChapter}
        onConfirm={(nodeId, mode) => void handleDeleteTreeNode(nodeId, mode)}
        onCancel={() => setPendingDeleteChapter(null)}
      />

      {/* Keyboard Shortcuts & Interaction Cheat-Sheet Modal (`?`) */}
      <TheaterShortcutsHelpModal
        open={shortcutsHelpOpen}
        onClose={() => setShortcutsHelpOpen(false)}
      />

      {/* Two-Column Sunlit Parchment Opening Greeting Picker Modal (Lazy-loaded) */}
      {openingPickerState && (() => {
        const pickerCard = openingPickerState.card;
        const pickerOpenings =
          openingPickerState.mode === "switch_current" && pickerCard.id === activeCard?.id
            ? classifiedActiveOpenings
            : classifyCardOpenings(pickerCard);
        const pickerCurrentIndex =
          openingPickerState.mode === "switch_current"
            ? currentOpeningGreetingIndex
            : (greetingSelections[pickerCard.id] ??
              pickRecommendedDefaultGreetingIndex(pickerOpenings));
        return (
          <React.Suspense fallback={null}>
            <TheaterOpeningPickerModal
              open={true}
              cardName={pickerCard.name}
              openings={pickerOpenings}
              currentIndex={pickerCurrentIndex}
              mode={openingPickerState.mode}
              busy={switchingGreeting || sending}
              onSelect={(idx, startImmediately) => {
                if (openingPickerState.mode === "switch_current") {
                  if (idx === currentOpeningGreetingIndex) {
                    setOpeningPickerState(null);
                    return;
                  }
                  void handleSwitchOpeningGreeting(idx);
                } else {
                  setGreetingSelections((prev) => ({ ...prev, [pickerCard.id]: idx }));
                  setOpeningPickerState(null);
                  if (startImmediately) {
                    void handleCreateSessionForCard(pickerCard.id, idx);
                  } else {
                    showNotice(`已为「${pickerCard.name}」选定开场白 #${idx + 1}`);
                  }
                }
              }}
              onClose={() => setOpeningPickerState(null)}
            />
          </React.Suspense>
        );
      })()}

      {/* Unified Lazy Card Gallery Modal (`图库`) */}
      {galleryOpen && activeCard && (
        <React.Suspense fallback={null}>
          <TheaterGalleryModal
            open={true}
            cardName={activeCard.name}
            items={cardGalleryItems}
            localScan={localGalleryScan}
            loadingLocal={loadingLocalGallery}
            autoCacheEnabled={galleryAutoCacheOn}
            downloadProgress={galleryDownloadProgress}
            onToggleAutoCache={(next) => {
              setGalleryAutoCacheOn(next);
              setGalleryAutoCacheEnabled(next);
              showNotice(
                next
                  ? "已开启「看过即存」：浏览正文时加载成功的外链插图会自动保存到本地图包"
                  : "已关闭「看过即存」",
              );
            }}
            onDownloadRemoteUrls={(urls) => handleDownloadGalleryUrls(urls, true)}
            onCancelDownload={() => {
              galleryDownloadCancelRef.current = true;
            }}
            onBindLocalDir={async (dirPath) => {
              try {
                const scan = await theaterApi.setCardGalleryDir(activeCard.id, dirPath);
                setLocalGalleryScan(scan);
                setActiveLocalGalleryFiles(scan);
                showNotice(
                  dirPath
                    ? `已绑定本地图包目录（扫描到 ${scan.files.length} 张图片）`
                    : `已恢复默认图包目录（${scan.files.length} 张图片）`,
                );
              } catch (err) {
                showNotice(`绑定图包目录失败：${String(err)}`);
              }
            }}
            onOpenLocalDir={async () => {
              try {
                const res = await theaterApi.openCardGalleryDir(activeCard.id);
                showNotice(`已打开图包目录：${res.directory}`);
              } catch (err) {
                showNotice(`打开目录失败：${String(err)}`);
              }
            }}
            onRefreshLocal={async () => {
              await refreshLocalGallery(activeCard.id);
              showNotice("已重新扫描本地图包");
            }}
            onOpenLightbox={(list, idx) => setLightboxState({ items: list, index: idx })}
            onClose={() => setGalleryOpen(false)}
          />
        </React.Suspense>
      )}

      {/* Unified Multi-Image Full-Screen Lightbox */}
      {lightboxState && (
        <React.Suspense fallback={null}>
          <TheaterLightboxOverlay
            items={lightboxState.items}
            index={lightboxState.index}
            onChangeIndex={(nextIndex) =>
              setLightboxState((prev) => (prev ? { ...prev, index: nextIndex } : null))
            }
            onSaveToLocal={async (url) => {
              if (!activeCard?.id) return;
              try {
                const rep = await theaterApi.downloadCardGalleryImages(activeCard.id, [url]);
                if (rep.scan) {
                  setLocalGalleryScan(rep.scan);
                  setActiveLocalGalleryFiles(rep.scan);
                  const freshLocal = resolveLocalGalleryOverride(url);
                  if (freshLocal) {
                    setLightboxState((prev) =>
                      prev
                        ? {
                            ...prev,
                            items: prev.items.map((it) =>
                              it.rawUrl === url || it.src === url
                                ? { ...it, src: freshLocal, isLocal: true }
                                : it,
                            ),
                          }
                        : null,
                    );
                  }
                }
                if (rep.downloaded > 0) {
                  showNotice("已将此插图保存到本卡本地图包");
                } else if (rep.skipped > 0) {
                  showNotice("本地图包中已存在同名图片");
                } else {
                  showNotice(
                    `保存失败：${rep.failures?.[0]?.reason || "远端图床不可达"}`,
                  );
                }
              } catch (err) {
                showNotice(`保存失败：${String(err)}`);
              }
            }}
            onClose={() => setLightboxState(null)}
            onNotice={showNotice}
          />
        </React.Suspense>
      )}

      {/* Top-Bar First-Class Preset Tuning Drawer (`预设调优台`) */}
      {presetTuningOpen && activePreset && (
        <React.Suspense fallback={null}>
          <TheaterPresetTuningDrawer
            open={true}
            preset={activePreset}
            saving={savingPresetTuning}
            onSavePreset={async (nextPreset) => {
              setSavingPresetTuning(true);
              try {
                const saved = await theaterApi.savePreset(nextPreset);
                setTheaterSnapshot((prev) =>
                  prev
                    ? {
                        ...prev,
                        presets: (prev.presets ?? []).map((p) => (p.id === saved.id ? saved : p)),
                      }
                    : prev,
                );
              } catch (err) {
                showNotice(`保存预设调整失败：${String(err)}`);
              } finally {
                setSavingPresetTuning(false);
              }
            }}
            onOpenFullCodex={() => {
              setCodexInitialSection("presets");
              setCodexInitialPresetSubTab("basic");
              setCodexOpen(true);
            }}
            onClose={() => setPresetTuningOpen(false)}
          />
        </React.Suspense>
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
