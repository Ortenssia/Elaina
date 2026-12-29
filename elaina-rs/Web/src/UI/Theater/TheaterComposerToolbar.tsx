import React, { useEffect, useMemo, useRef, useState } from "react";
import { commandBus } from "../../Service/commandBus";
import {
  theaterApi,
  type TheaterModelProfile,
  type TheaterSession,
  type TheaterTurn,
  type TheaterTurnMetrics,
} from "../../Service/theaterApi";
import type { TheaterStageSurfaceTheme } from "../../Sandbox/themeTokens";
import { GrimoireButton } from "../Grimoire/GrimoireControls";
import { Select } from "../ui/select";
import {
  THEATER_AMBIENT_PRESETS,
  theaterAmbientAudio,
  type TheaterAmbientMode,
  type TheaterAmbientSnapshot,
} from "./theaterAmbientAudio";
import { theaterFoley } from "./theaterFoley";
import { theaterMemoryStore, useTheaterMemoryStore } from "./stores/theaterMemoryStore";
import {
  extractTheaterNativeSparks,
  type TheaterStatusDisplayPlacement,
  type TheaterStatusExtractMode,
} from "./theaterRichText";
import {
  formatCompactTokens,
  formatTurnCost,
  resolveTurnCostUsd,
  type TheaterTypographyConfig,
} from "./theaterTypography";
import { formatShortModelName, TheaterVendorLogo } from "./TheaterVendorLogo";
import type { CodexSection } from "./TheaterCodexView";
import type { TheaterScriptShortcutItem } from "./TheaterSessionScriptHost";
import { isTheaterMobileRuntime } from "./utils/mobileRuntime";
import { theaterOverlayStore, theaterSessionStore } from "./stores";
import {
  ChevronDownIcon,
  ExternalLinkIcon,
  FileTextIcon,
  MicIcon,
  MusicIcon,
  PencilIcon,
  RefreshCwIcon,
  SlidersIcon,
  SparklesIcon,
  XIcon,
} from "./TheaterIcons";

export interface TheaterComposerToolbarProps {
  activeSession: TheaterSession | null;
  sending: boolean;
  isViewingHistory: boolean;
  latestStageTurn: TheaterTurn | null;
  displayedStageTurn: TheaterTurn | null;
  toolkitMenuOpen: boolean;
  setToolkitMenuOpen: React.Dispatch<React.SetStateAction<boolean>>;
  directorPopoverOpen: boolean;
  setDirectorPopoverOpen: React.Dispatch<React.SetStateAction<boolean>>;
  sparksPopoverOpen: boolean;
  setSparksPopoverOpen: React.Dispatch<React.SetStateAction<boolean>>;
  metricsPopoverOpen: boolean;
  setMetricsPopoverOpen: React.Dispatch<React.SetStateAction<boolean>>;
  voiceOn: boolean;
  setVoiceOn: React.Dispatch<React.SetStateAction<boolean>>;
  foleyOn: boolean;
  setFoleyOn: React.Dispatch<React.SetStateAction<boolean>>;
  autoPlay: boolean;
  setAutoPlay: React.Dispatch<React.SetStateAction<boolean>>;
  cgGenerating: boolean;
  effectiveProvider: string;
  effectiveModel: string;
  showWideFooterStatusBar: boolean;
  wideWidgetModalOpen: boolean;
  totalFrontispieceStatusFields: number;
  hasStatusWidgets: boolean;
  hasFrontispieceStatusBlocks: boolean;
  guidedNote: string;
  setGuidedNote: React.Dispatch<React.SetStateAction<string>>;
  impersonating: boolean;
  typography: TheaterTypographyConfig;
  statusDisplayPlacement: TheaterStatusDisplayPlacement;
  statusExtractMode: TheaterStatusExtractMode;
  currentTurnMetrics: TheaterTurnMetrics | null;
  currentTurnModelProfile: TheaterModelProfile | null;
  sessionLedgerTotals: {
    turns: number;
    totalTurnsWithMetrics?: number;
    promptTokens: number;
    completionTokens: number;
    cachedTokens?: number;
    cacheReportedTurns?: number;
    cacheReportedPromptTokens?: number;
    cacheRatio?: number | null;
    totalCostUsd: number | null;
  };
  sparksStyleHint: string;
  sparksCacheByKey: Record<string, { sparks: string[]; modelUsed?: string }>;
  generatingSparks: boolean;
  generatingSparksKey: string | null;
  sparksError?: string | null;
  latestStageTurnId: string | null;
  expandingSparkIdx: number | null;
  sparksSourceInfo: {
    sparks: string[];
    source: "sidecar" | "native" | "saved" | "generic" | "empty";
    modelUsed?: string | null;
  };
  effectiveSuggestedActions: string[];
  isModernTavernSurface: boolean;
  isDarkResolvedSurface: boolean;
  activeStageTheme: TheaterStageSurfaceTheme;
  onOpenCgStudio: () => void;
  onOpenCgOverlay: (path: string) => void;
  onToggleStreamOutput: () => void;
  onOpenCodex: (section: CodexSection, modelTarget?: { provider: string; model: string } | null) => void;
  onOpenWideStatusModal: () => void;
  onImpersonate: () => void;
  onGenerateSparks: (hint: string) => void;
  onSelectSparksChip: (chip: string) => void;
  onExpandSpark: (spark: string, idx: number) => void;
  onRestoreComposerDraft: (draft: { id: number; text: string; mode?: "replace_empty" | "replace" | "append" }) => void;
  onSend: (text: string) => void;
  onPatchTypography: (patch: Partial<TheaterTypographyConfig>) => void;
  scriptShortcuts?: TheaterScriptShortcutItem[];
  hasScriptHostWidget?: boolean;
  scriptViewportExpanded?: boolean;
  onTriggerScriptButton?: (btn: TheaterScriptShortcutItem) => void;
  onToggleScriptViewport?: () => void;
  contextBudgetTokens?: number | null;
  multiSpeakerEnabled?: boolean;
  onToggleMultiSpeaker?: () => void;
  quickReplyCount?: number;
  quickReplyBarOpen?: boolean;
  onToggleQuickReplyBar?: () => void;
  consciousnessEnabled?: boolean;
  consciousnessRunning?: boolean;
  consciousnessModeLabel?: string;
  onToggleConsciousnessEnabled?: () => void;
  onOpenConsciousnessDrawer?: () => void;
  worldInferenceEnabled?: boolean;
  worldInferenceSaving?: boolean;
  onToggleWorldInference?: () => void;
  universalStatusEnabled?: boolean;
  universalStatusRunning?: boolean;
  universalStatusThemeLabel?: string;
  hasCardNativeStatusBar?: boolean;
  onToggleUniversalStatus?: () => void;
  onCloseTopBarPopovers?: () => void;
  closeLocalPopoversNonce?: number;
}

const SCENE_CONSTRAINT_MAX_COUNT = 8;
const SCENE_CONSTRAINT_MAX_CHARS = 160;
const QUICK_PIN_SCENE_CONSTRAINTS = [
  "已被支开的角色无召唤不得再来打扰",
  "本场景禁止门外敲门或偷听打断",
  "当前场景保持在场角色独处",
] as const;

function normalizeSceneConstraintKey(raw: string): string {
  return raw.trim().replace(/\s+/g, " ").toLowerCase();
}

function sanitizeSceneConstraintsClient(items: string[]): string[] {
  const out: string[] = [];
  const seen = new Set<string>();
  for (const raw of items) {
    const trimmed = raw.trim();
    if (!trimmed) continue;
    const capped = Array.from(trimmed).slice(0, SCENE_CONSTRAINT_MAX_CHARS).join("").trim();
    if (!capped) continue;
    const key = normalizeSceneConstraintKey(capped);
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(capped);
    if (out.length >= SCENE_CONSTRAINT_MAX_COUNT) break;
  }
  return out;
}

/**
 * Isolated composer footer toolbar (`设定`, `导戏`, `状态档案`, `续写灵感`, metrics ledger).
 */
export const TheaterComposerToolbar = React.memo(function TheaterComposerToolbar({
  activeSession,
  sending,
  isViewingHistory,
  latestStageTurn,
  displayedStageTurn,
  toolkitMenuOpen,
  setToolkitMenuOpen,
  directorPopoverOpen,
  setDirectorPopoverOpen,
  sparksPopoverOpen,
  setSparksPopoverOpen,
  metricsPopoverOpen,
  setMetricsPopoverOpen,
  voiceOn,
  setVoiceOn,
  foleyOn,
  setFoleyOn,
  autoPlay,
  setAutoPlay,
  cgGenerating,
  effectiveProvider,
  effectiveModel,
  showWideFooterStatusBar,
  wideWidgetModalOpen,
  totalFrontispieceStatusFields,
  guidedNote,
  setGuidedNote,
  impersonating,
  typography,
  statusDisplayPlacement,
  statusExtractMode,
  currentTurnMetrics,
  currentTurnModelProfile,
  sessionLedgerTotals,
  sparksStyleHint,
  sparksCacheByKey,
  generatingSparks,
  generatingSparksKey,
  sparksError = null,
  latestStageTurnId,
  expandingSparkIdx,
  sparksSourceInfo,
  effectiveSuggestedActions,
  isModernTavernSurface,
  isDarkResolvedSurface,
  activeStageTheme,
  onOpenCgStudio,
  onOpenCgOverlay,
  onToggleStreamOutput,
  onOpenCodex,
  onOpenWideStatusModal,
  onImpersonate,
  onGenerateSparks,
  onSelectSparksChip,
  onExpandSpark,
  onRestoreComposerDraft,
  onSend,
  onPatchTypography,
  scriptShortcuts = [],
  hasScriptHostWidget = false,
  scriptViewportExpanded = false,
  onTriggerScriptButton,
  onToggleScriptViewport,
  contextBudgetTokens = null,
  multiSpeakerEnabled = false,
  onToggleMultiSpeaker,
  quickReplyCount = 0,
  quickReplyBarOpen = false,
  onToggleQuickReplyBar,
  consciousnessEnabled = false,
  consciousnessRunning = false,
  consciousnessModeLabel,
  onToggleConsciousnessEnabled,
  onOpenConsciousnessDrawer,
  worldInferenceEnabled = false,
  worldInferenceSaving = false,
  onToggleWorldInference,
  universalStatusEnabled = false,
  universalStatusRunning = false,
  universalStatusThemeLabel,
  hasCardNativeStatusBar = false,
  onToggleUniversalStatus,
  onCloseTopBarPopovers,
  closeLocalPopoversNonce = 0,
}: TheaterComposerToolbarProps) {
  const [scriptPopoverOpen, setScriptPopoverOpen] = useState(false);
  const [ambientPopoverOpen, setAmbientPopoverOpen] = useState(false);
  const personaAnalyzerCancelling = useTheaterMemoryStore(
    (s) => s.personaAnalyzerCancelling,
  );
  const [ambientSnap, setAmbientSnap] = useState<TheaterAmbientSnapshot>(() =>
    theaterAmbientAudio.getSnapshot(),
  );
  const [addingQuickPrompt, setAddingQuickPrompt] = useState(false);
  const [newQpLabel, setNewQpLabel] = useState("");
  const [newQpText, setNewQpText] = useState("");
  const [newQpKind, setNewQpKind] = useState<"ooc" | "send">("ooc");
  const [constraintDraft, setConstraintDraft] = useState("");
  const [savingConstraints, setSavingConstraints] = useState(false);
  const [constraintError, setConstraintError] = useState<string | null>(null);

  const pinnedConstraints = useMemo(
    () => activeSession?.sceneConstraints ?? [],
    [activeSession?.sceneConstraints],
  );
  const pinnedConstraintKeySet = useMemo(
    () => new Set(pinnedConstraints.map(normalizeSceneConstraintKey)),
    [pinnedConstraints],
  );

  const persistSceneConstraints = async (nextRaw: string[]) => {
    const sessionId = activeSession?.id;
    if (!sessionId || savingConstraints) return;
    const sanitized = sanitizeSceneConstraintsClient(nextRaw);
    setSavingConstraints(true);
    setConstraintError(null);
    try {
      const updated = await theaterApi.updateSettings(sessionId, {
        sceneConstraints: sanitized,
      });
      const handlers = theaterSessionStore.getHandlers();
      handlers.onSessionUpdated(updated);
      handlers.setActiveSession((prev) => (prev && prev.id === updated.id ? updated : prev));
    } catch (err) {
      setConstraintError(`保存失败：${String(err)}`);
    } finally {
      setSavingConstraints(false);
    }
  };

  const handleAddSceneConstraint = (rawText?: string) => {
    const candidate = (rawText ?? constraintDraft).trim();
    if (!candidate) return;
    if (pinnedConstraints.length >= SCENE_CONSTRAINT_MAX_COUNT) {
      setConstraintError(`最多可同时钉选 ${SCENE_CONSTRAINT_MAX_COUNT} 条本场硬约束`);
      return;
    }
    const key = normalizeSceneConstraintKey(candidate);
    if (pinnedConstraintKeySet.has(key)) {
      if (rawText === undefined) setConstraintDraft("");
      return;
    }
    theaterFoley.playClick("soft");
    if (rawText === undefined) setConstraintDraft("");
    void persistSceneConstraints([...pinnedConstraints, candidate]);
  };
  const [desktopNotifyEnabled, setDesktopNotifyEnabled] = useState<boolean>(() => {
    try {
      return localStorage.getItem("elaina_theater_desktop_notify") !== "0";
    } catch {
      return true;
    }
  });
  const toolbarRootRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => theaterAmbientAudio.subscribe(setAmbientSnap), []);

  useEffect(() => {
    if (!closeLocalPopoversNonce) return;
    setScriptPopoverOpen(false);
    setAmbientPopoverOpen(false);
  }, [closeLocalPopoversNonce]);

  const anyLocalToolbarPopoverOpen = scriptPopoverOpen || ambientPopoverOpen;
  useEffect(() => {
    if (!anyLocalToolbarPopoverOpen) return;
    theaterOverlayStore.adjustLocalPopoverCount(1);
    return () => theaterOverlayStore.adjustLocalPopoverCount(-1);
  }, [anyLocalToolbarPopoverOpen]);

  const historicalPageOptions = useMemo(() => {
    if (!isViewingHistory || !displayedStageTurn) return [];
    const fromRaw = displayedStageTurn.rawOutput?.trim()
      ? extractTheaterNativeSparks(displayedStageTurn.rawOutput)
      : [];
    if (fromRaw.length > 0) return fromRaw;
    const fromBeats = extractTheaterNativeSparks(
      (displayedStageTurn.beats ?? []).map((b) => b.displayText).join("\n"),
    );
    if (fromBeats.length > 0) return fromBeats;
    return (displayedStageTurn.suggestedActions ?? []).filter((s) => Boolean(s?.trim()));
  }, [isViewingHistory, displayedStageTurn]);

  const showSparksButton =
    (!isViewingHistory && Boolean(latestStageTurn)) ||
    (isViewingHistory && Boolean(displayedStageTurn) && historicalPageOptions.length > 0);
  const displayedSparksList = isViewingHistory
    ? historicalPageOptions
    : effectiveSuggestedActions;

  const anyPopoverOpen =
    toolkitMenuOpen ||
    directorPopoverOpen ||
    scriptPopoverOpen ||
    ambientPopoverOpen ||
    sparksPopoverOpen ||
    metricsPopoverOpen;

  useEffect(() => {
    if (!anyPopoverOpen) return;
    const onMouseDown = (e: MouseEvent) => {
      if (e.target instanceof Element && e.target.closest("[data-elaina-select-content]")) return;
      const root = toolbarRootRef.current;
      if (root && root.contains(e.target as Node)) return;
      setToolkitMenuOpen(false);
      setDirectorPopoverOpen(false);
      setScriptPopoverOpen(false);
      setAmbientPopoverOpen(false);
      setSparksPopoverOpen(false);
      setMetricsPopoverOpen(false);
    };
    document.addEventListener("mousedown", onMouseDown, true);
    return () => document.removeEventListener("mousedown", onMouseDown, true);
  }, [
    anyPopoverOpen,
    setToolkitMenuOpen,
    setDirectorPopoverOpen,
    setSparksPopoverOpen,
    setMetricsPopoverOpen,
  ]);

  useEffect(() => {
    if (!scriptPopoverOpen && !ambientPopoverOpen) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopImmediatePropagation();
        setScriptPopoverOpen(false);
        setAmbientPopoverOpen(false);
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [scriptPopoverOpen, ambientPopoverOpen]);

  if (sending) return null;

  return (
    <div
      ref={toolbarRootRef}
      className="relative flex min-w-0 flex-wrap items-center gap-1.5 sm:gap-2"
    >
      {/* Settings Button (`设定`) */}
      <div className="relative shrink-0">
        {isModernTavernSurface ? (
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
              onCloseTopBarPopovers?.();
              setSparksPopoverOpen(false);
              setMetricsPopoverOpen(false);
              setDirectorPopoverOpen(false);
              setScriptPopoverOpen(false);
              setAmbientPopoverOpen(false);
              setToolkitMenuOpen((v) => !v);
            }}
            aria-label="打开剧场设定"
            title="剧场设定（语音 / 音效 / 自动翻页 / 绘插画 / 版式快捷开关）"
            className={`theater-modern-pill ${toolkitMenuOpen ? "is-active" : ""}`}
          >
            <SlidersIcon className="h-3.5 w-3.5 shrink-0" />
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
              onCloseTopBarPopovers?.();
              setSparksPopoverOpen(false);
              setMetricsPopoverOpen(false);
              setDirectorPopoverOpen(false);
              setScriptPopoverOpen(false);
              setAmbientPopoverOpen(false);
              setToolkitMenuOpen((v) => !v);
            }}
            aria-label="打开剧场设定"
            title="剧场设定（语音 / 音效 / 自动翻页 / 绘插画 / 版式快捷开关）"
          >
            <SlidersIcon className="h-3.5 w-3.5 shrink-0" />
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
          <div className="grimoire-sheet theater-subpanel absolute bottom-full left-0 z-50 mb-2 w-[392px] max-w-[92vw] p-3.5 text-left text-[12.5px] text-[#2F2418]">
            <div className="mb-2.5 flex items-center justify-between border-b border-[#D8C29B] pb-1.5">
              <span
                style={{ fontFamily: "var(--font-display)" }}
                className="inline-flex items-center gap-1.5 text-[13.5px] font-semibold tracking-[0.06em] text-[#3B2C1D]"
              >
                <SparklesIcon className="h-3.5 w-3.5 text-[#B08A4E]" />
                <span>剧场设定</span>
              </span>
              <button
                type="button"
                onClick={() => setToolkitMenuOpen(false)}
                aria-label="关闭剧场设定"
                className="inline-flex h-6 w-6 items-center justify-center rounded-md text-[#7D6A50] hover:bg-black/5 hover:text-[#2F2418] cursor-pointer"
              >
                <XIcon className="h-3.5 w-3.5" />
              </button>
            </div>

            <div className="grid grid-cols-2 gap-3.5">
              {/* Column 1: Audio & Stage */}
              <div>
                <div className="grimoire-section-rule mb-1 !text-[12px]">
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
                  <span
                    className={`inline-flex items-center gap-1.5 text-[12px] ${
                      voiceOn ? "text-[#8A2E3A] font-medium" : "text-[#8D7B64]"
                    }`}
                  >
                    <span
                      className={`h-1.5 w-1.5 rounded-full ${
                        voiceOn ? "bg-current" : "border border-current opacity-65"
                      }`}
                    />
                    {voiceOn ? "闻声" : "静音"}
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
                  <span
                    className={`inline-flex items-center gap-1.5 text-[12px] ${
                      foleyOn ? "text-[#8A2E3A] font-medium" : "text-[#8D7B64]"
                    }`}
                  >
                    <span
                      className={`h-1.5 w-1.5 rounded-full ${
                        foleyOn ? "bg-current" : "border border-current opacity-65"
                      }`}
                    />
                    {foleyOn ? "开" : "关"}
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
                  <span
                    className={`inline-flex items-center gap-1.5 text-[12px] ${
                      autoPlay ? "text-[#8A2E3A] font-medium" : "text-[#8D7B64]"
                    }`}
                  >
                    <span
                      className={`h-1.5 w-1.5 rounded-full ${
                        autoPlay ? "bg-current" : "border border-current opacity-65"
                      }`}
                    />
                    {autoPlay ? "开" : "关"}
                  </span>
                </button>
                <button
                  type="button"
                  disabled={cgGenerating || !(displayedStageTurn ?? latestStageTurn)}
                  onClick={onOpenCgStudio}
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
                  <SparklesIcon className="h-3.5 w-3.5 text-[#9E3B49]" />
                </button>
                {displayedStageTurn?.cgPath && (
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("brass");
                      setToolkitMenuOpen(false);
                      onOpenCgOverlay(displayedStageTurn.cgPath!);
                    }}
                    className="grimoire-ledger-row flex w-full items-center justify-between px-1 py-1.5 text-[#7A2A34] cursor-pointer"
                  >
                    <span>全屏赏阅</span>
                    <ExternalLinkIcon className="h-3.5 w-3.5" />
                  </button>
                )}
              </div>

              {/* Column 2: Reading & Page Switches */}
              <div className="border-l border-[#E2D1B2] pl-3">
                <div className="grimoire-section-rule mb-1 !text-[12px]">
                  <span>II</span>
                  <span>书页与显隐</span>
                </div>
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    const order: TheaterStatusDisplayPlacement[] = [
                      "smart",
                      "footer",
                      "hidden",
                    ];
                    const current =
                      statusDisplayPlacement === "left" ? "smart" : statusDisplayPlacement;
                    const next = order[(order.indexOf(current) + 1) % order.length];
                    onPatchTypography({
                      statusDisplayPlacement: next,
                      showLeftStatusPanel: next !== "hidden",
                    });
                  }}
                  className="grimoire-ledger-row flex w-full items-center justify-between px-1 py-1.5 cursor-pointer"
                  title="自动（翼栏优先）/ 页尾折叠条 / 隐藏本幕状态档案入口"
                >
                  <span>状态档案</span>
                  <span
                    className={`inline-flex items-center gap-1.5 text-[12px] ${
                      statusDisplayPlacement !== "hidden"
                        ? "text-[#7A2A34] font-medium"
                        : "text-[#8D7B64]"
                    }`}
                  >
                    <span
                      className={`h-1.5 w-1.5 rounded-full ${
                        statusDisplayPlacement !== "hidden"
                          ? "bg-current"
                          : "border border-current opacity-65"
                      }`}
                    />
                    {statusDisplayPlacement === "footer"
                      ? "页尾"
                      : statusDisplayPlacement === "hidden"
                        ? "隐藏"
                        : "自动"}
                  </span>
                </button>
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    const order: TheaterStatusExtractMode[] = [
                      "auto",
                      "standard_only",
                      "preserve_raw",
                    ];
                    const next = order[(order.indexOf(statusExtractMode) + 1) % order.length];
                    onPatchTypography({ statusExtractMode: next });
                  }}
                  className="grimoire-ledger-row flex w-full items-center justify-between px-1 py-1.5 cursor-pointer"
                  title="通用自动：兼容 [STATUS]/<status>/制表符边框/代码块/表格状态栏；原文等宽：不抽离，直接等宽嵌框原样显示"
                >
                  <span>状态识别</span>
                  <span
                    className={`inline-flex items-center gap-1.5 text-[12px] ${
                      statusExtractMode === "auto"
                        ? "text-[#7A2A34] font-medium"
                        : statusExtractMode === "standard_only"
                          ? "text-[#38487E] font-medium"
                          : "text-[#8D7B64]"
                    }`}
                  >
                    <span
                      className={`h-1.5 w-1.5 rounded-full ${
                        statusExtractMode !== "preserve_raw"
                          ? "bg-current"
                          : "border border-current opacity-65"
                      }`}
                    />
                    {statusExtractMode === "auto"
                      ? "通用自动"
                      : statusExtractMode === "standard_only"
                        ? "仅标准"
                        : "原文等宽"}
                  </span>
                </button>
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    onPatchTypography({ inferActionDialogue: !typography.inferActionDialogue });
                  }}
                  className="grimoire-ledger-row flex w-full items-center justify-between px-1 py-1.5 cursor-pointer"
                >
                  <span>台词识别</span>
                  <span
                    className={`inline-flex items-center gap-1.5 text-[12px] ${
                      typography.inferActionDialogue
                        ? "text-[#7A2A34] font-medium"
                        : "text-[#8D7B64]"
                    }`}
                  >
                    <span
                      className={`h-1.5 w-1.5 rounded-full ${
                        typography.inferActionDialogue
                          ? "bg-current"
                          : "border border-current opacity-65"
                      }`}
                    />
                    {typography.inferActionDialogue ? "开" : "关"}
                  </span>
                </button>
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    onPatchTypography({ showThinkingPanel: !typography.showThinkingPanel });
                  }}
                  className="grimoire-ledger-row flex w-full items-center justify-between px-1 py-1.5 cursor-pointer"
                >
                  <span>思绪折页</span>
                  <span
                    className={`inline-flex items-center gap-1.5 text-[12px] ${
                      typography.showThinkingPanel
                        ? "text-[#7A2A34] font-medium"
                        : "text-[#8D7B64]"
                    }`}
                  >
                    <span
                      className={`h-1.5 w-1.5 rounded-full ${
                        typography.showThinkingPanel
                          ? "bg-current"
                          : "border border-current opacity-65"
                      }`}
                    />
                    {typography.showThinkingPanel ? "显" : "隐"}
                  </span>
                </button>
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    onPatchTypography({ showMetricsFooter: !typography.showMetricsFooter });
                  }}
                  className="grimoire-ledger-row flex w-full items-center justify-between px-1 py-1.5 cursor-pointer"
                >
                  <span>用量账本</span>
                  <span
                    className={`inline-flex items-center gap-1.5 text-[12px] ${
                      typography.showMetricsFooter
                        ? "text-[#7A2A34] font-medium"
                        : "text-[#8D7B64]"
                    }`}
                  >
                    <span
                      className={`h-1.5 w-1.5 rounded-full ${
                        typography.showMetricsFooter
                          ? "bg-current"
                          : "border border-current opacity-65"
                      }`}
                    />
                    {typography.showMetricsFooter ? "显" : "隐"}
                  </span>
                </button>
                <button
                  type="button"
                  disabled={!activeSession || sending}
                  onClick={onToggleStreamOutput}
                  className="grimoire-ledger-row flex w-full items-center justify-between px-1 py-1.5 cursor-pointer disabled:opacity-45"
                  title="切换 SSE 流式逐字输出或非流式一次性整页生成"
                >
                  <span>生成方式</span>
                  <span
                    className={`inline-flex items-center gap-1.5 text-[12px] ${
                      (activeSession?.streamOutput ?? true)
                        ? "text-[#7A2A34] font-medium"
                        : "text-[#38487E] font-medium"
                    }`}
                  >
                    <span className="h-1.5 w-1.5 rounded-full bg-current" />
                    {(activeSession?.streamOutput ?? true) ? "流式" : "一次性"}
                  </span>
                </button>
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    onPatchTypography({ wheelPageFlip: !typography.wheelPageFlip });
                  }}
                  className="grimoire-ledger-row flex w-full items-center justify-between px-1 py-1.5 cursor-pointer"
                  title="关闭时仅通过页眉 ‹/›、书脊书签、←/→ 或 Alt+滚轮切页，避免滚轮阅读时误翻；开启后需在页首/页尾停顿后连续滚动方可切页"
                >
                  <span>滚轮切页</span>
                  <span
                    className={`inline-flex items-center gap-1.5 text-[12px] ${
                      typography.wheelPageFlip
                        ? "text-[#7A2A34] font-medium"
                        : "text-[#8D7B64]"
                    }`}
                  >
                    <span
                      className={`h-1.5 w-1.5 rounded-full ${
                        typography.wheelPageFlip
                          ? "bg-current"
                          : "border border-current opacity-65"
                      }`}
                    />
                    {typography.wheelPageFlip ? "边缘连滚" : "关"}
                  </span>
                </button>
              </div>
            </div>

            {/* Consciousness Engine Quick Toggle & Drawer Entry */}
            {activeSession && (onToggleConsciousnessEnabled || onOpenConsciousnessDrawer) && (
              <div className="mt-2 border-t border-[#E2D1B2] pt-2">
                <div className="flex items-center justify-between gap-2 px-1 py-0.5">
                  <div className="flex min-w-0 items-center gap-1.5">
                    <span className="text-[12.5px] font-medium text-[#2F2418] shrink-0">
                      意识引擎
                    </span>
                    <span
                      className={`inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[12px] leading-tight truncate ${
                        consciousnessRunning
                          ? "border-[#9E3B49]/55 bg-[#F8E9E4] font-medium text-[#8A2E3A]"
                          : consciousnessEnabled
                            ? "border-[#C5A265]/55 bg-[#F5EBDA] font-medium text-[#5C4426]"
                            : "border-[#DFCEA9] bg-[#F7EEDC] text-[#7D6A50]"
                      }`}
                    >
                      <span
                        aria-hidden="true"
                        className={`h-1.5 w-1.5 shrink-0 rounded-full ${
                          consciousnessRunning
                            ? "bg-current animate-pulse"
                            : consciousnessEnabled
                              ? "bg-current"
                              : "border border-current opacity-65"
                        }`}
                      />
                      <span className="truncate">
                        {consciousnessRunning
                          ? "推演中…"
                          : consciousnessEnabled
                            ? consciousnessModeLabel || "已开启"
                            : "未开启"}
                      </span>
                    </span>
                  </div>
                  <div className="flex shrink-0 items-center gap-1.5">
                    {consciousnessRunning && (
                      <button
                        type="button"
                        data-testid="composer-consciousness-cancel-btn"
                        disabled={personaAnalyzerCancelling}
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          void theaterMemoryStore.getHandlers().onCancelPersonaAnalyzer();
                        }}
                        title="立即中止当前进行中的动态人设分析"
                        className="rounded-md border border-[#9E3B49] bg-[#9E3B49] px-2 py-0.5 text-[11.5px] font-medium text-[#FFF9F2] transition-colors hover:bg-[#822B38] disabled:cursor-not-allowed disabled:opacity-60 cursor-pointer"
                      >
                        {personaAnalyzerCancelling ? "正在中止…" : "中止分析"}
                      </button>
                    )}
                    {onToggleConsciousnessEnabled && (
                      <button
                        type="button"
                        role="switch"
                        aria-checked={consciousnessEnabled}
                        aria-label="快捷开关意识引擎"
                        data-testid="composer-consciousness-toggle"
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          onToggleConsciousnessEnabled();
                        }}
                        title={
                          consciousnessEnabled
                            ? "点击快捷关闭意识引擎（关闭即零缓存损耗）"
                            : "点击快捷开启意识引擎（首次默认日常松弛）"
                        }
                        className={`inline-flex items-center gap-1 rounded-full border px-2.5 py-0.5 text-[12px] font-medium transition-colors cursor-pointer ${
                          consciousnessEnabled
                            ? "border-[#9E3B49] bg-[#9E3B49] text-[#FDF8EE] hover:bg-[#862D3A]"
                            : "border-[#D4BD95] bg-[#FAF2E2] text-[#6D5B47] hover:border-[#A88652] hover:text-[#2F2418]"
                        }`}
                      >
                        <span>{consciousnessEnabled ? "已开" : "已关"}</span>
                      </button>
                    )}
                    {onOpenConsciousnessDrawer && (
                      <button
                        type="button"
                        onClick={() => {
                          theaterFoley.playDrawerRustle();
                          setToolkitMenuOpen(false);
                          onOpenConsciousnessDrawer();
                        }}
                        className="rounded-[6px] border border-[#D4BD95] bg-[#FAF2E2] px-2 py-0.5 text-[12px] text-[#5C4426] hover:border-[#A88652] hover:text-[#2F2418] transition-colors cursor-pointer"
                        title="打开意识抽屉配置模式、节奏与旁路模型"
                      >
                        配置
                      </button>
                    )}
                  </div>
                </div>
              </div>
            )}

            {/* World Inference (0 extra LLM calls) Quick Toggle */}
            {activeSession && onToggleWorldInference && (
              <div className="mt-2 border-t border-[#E2D1B2] pt-2">
                <div className="flex items-center justify-between gap-2 px-1 py-0.5">
                  <div className="flex min-w-0 items-center gap-1.5">
                    <span className="text-[12.5px] font-medium text-[#2F2418] shrink-0">
                      世界细节
                    </span>
                    <span className="truncate text-[11.5px] text-[#7D6A50]">
                      本地推演 · 0 额外调用
                    </span>
                  </div>
                  <div className="flex shrink-0 items-center gap-1.5">
                    <button
                      type="button"
                      role="switch"
                      aria-checked={worldInferenceEnabled}
                      aria-label="快捷开关世界细节"
                      data-testid="composer-world-inference-toggle"
                      disabled={worldInferenceSaving}
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        onToggleWorldInference();
                      }}
                      title={
                        worldInferenceEnabled
                          ? "点击关闭世界细节（纯本地规则推演，0 额外模型调用）"
                          : "点击开启世界细节（纯本地推演，0 额外模型调用，自动检查公开前提与故事时钟）"
                      }
                      className={`inline-flex items-center gap-1 rounded-full border px-2.5 py-0.5 text-[12px] font-medium transition-colors cursor-pointer disabled:opacity-50 ${
                        worldInferenceEnabled
                          ? "border-[#9E3B49] bg-[#9E3B49] text-[#FDF8EE] hover:bg-[#862D3A]"
                          : "border-[#D4BD95] bg-[#FAF2E2] text-[#6D5B47] hover:border-[#A88652] hover:text-[#2F2418]"
                      }`}
                    >
                      <span>
                        {worldInferenceSaving
                          ? "保存中…"
                          : worldInferenceEnabled
                            ? "已开"
                            : "已关"}
                      </span>
                    </button>
                  </div>
                </div>
              </div>
            )}

            {/* Global Desktop Completion Bubble Quick Toggle */}
            <div className="mt-2 border-t border-[#E2D1B2] pt-2">
              <div className="flex items-center justify-between gap-2 px-1 py-0.5">
                <div className="flex min-w-0 items-center gap-1.5">
                  <span className="text-[12.5px] font-medium text-[#2F2418] shrink-0">
                    后台完成提醒
                  </span>
                  <span className="truncate text-[11.5px] text-[#7D6A50]">
                    {desktopNotifyEnabled ? "切出时弹气泡一键切回" : "已关闭"}
                  </span>
                </div>
                <div className="flex shrink-0 items-center gap-1.5">
                  <button
                    type="button"
                    role="switch"
                    aria-checked={desktopNotifyEnabled}
                    aria-label="快捷开关后台生成完成桌面提醒"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      setDesktopNotifyEnabled((prev) => {
                        const next = !prev;
                        try {
                          localStorage.setItem(
                            "elaina_theater_desktop_notify",
                            next ? "1" : "0",
                          );
                        } catch {
                          // ignore
                        }
                        return next;
                      });
                    }}
                    title={
                      desktopNotifyEnabled
                        ? "切出剧场等待生成时，写好后弹出桌面浮窗提醒（点击可立即切回剧场）"
                        : "点击开启后台生成完成桌面气泡提醒"
                    }
                    className={`inline-flex items-center gap-1 rounded-full border px-2.5 py-0.5 text-[12px] font-medium transition-colors cursor-pointer ${
                      desktopNotifyEnabled
                        ? "border-[#9E3B49] bg-[#9E3B49] text-[#FDF8EE] hover:bg-[#862D3A]"
                        : "border-[#D4BD95] bg-[#FAF2E2] text-[#6D5B47] hover:border-[#A88652] hover:text-[#2F2418]"
                    }`}
                  >
                    <span>{desktopNotifyEnabled ? "已开" : "已关"}</span>
                  </button>
                  {desktopNotifyEnabled && (
                    <button
                      type="button"
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        void commandBus
                          .notifyTheaterTurnReady({
                            card_name: activeSession?.title || "《妮可冒险谭》",
                            preview_text:
                              "这是桌面完成提醒气泡预览：切出窗口等待生成时，写好后会在此弹出，点击卡片即可一键切回剧场。",
                            force_show: true,
                          })
                          .catch(() => {});
                      }}
                      className="rounded-[6px] border border-[#D4BD95] bg-[#FAF2E2] px-2 py-0.5 text-[12px] text-[#5C4426] hover:border-[#A88652] hover:text-[#2F2418] transition-colors cursor-pointer"
                      title="立刻在当前屏幕右下角预览桌面完成提醒气泡"
                    >
                      预览
                    </button>
                  )}
                </div>
              </div>
            </div>

            {/* Universal Fallback Status Bar Quick Toggle */}
            {activeSession && onToggleUniversalStatus && (
              <div className="mt-2 border-t border-[#E2D1B2] pt-2">
                <div className="flex items-center justify-between gap-2 px-1 py-0.5">
                  <div className="flex min-w-0 items-center gap-1.5">
                    <span className="text-[12.5px] font-medium text-[#2F2418] shrink-0">
                      通用状态栏
                    </span>
                    <span
                      className={`inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[12px] leading-tight truncate ${
                        universalStatusRunning
                          ? "border-[#9E3B49]/55 bg-[#F8E9E4] font-medium text-[#8A2E3A]"
                          : universalStatusEnabled
                            ? "border-[#C5A265]/55 bg-[#F5EBDA] font-medium text-[#5C4426]"
                            : "border-[#DFCEA9] bg-[#F7EEDC] text-[#7D6A50]"
                      }`}
                    >
                      <span
                        aria-hidden="true"
                        className={`h-1.5 w-1.5 shrink-0 rounded-full ${
                          universalStatusRunning
                            ? "bg-current animate-pulse"
                            : universalStatusEnabled
                              ? "bg-current"
                              : "border border-current opacity-65"
                        }`}
                      />
                      <span className="truncate">
                        {universalStatusRunning
                          ? "推演中…"
                          : universalStatusEnabled
                            ? universalStatusThemeLabel && universalStatusThemeLabel !== "未开启"
                              ? `${universalStatusThemeLabel} · 补全`
                              : "已开启"
                            : hasCardNativeStatusBar
                              ? "原卡自带"
                              : "未开启"}
                      </span>
                    </span>
                  </div>
                  <div className="flex shrink-0 items-center gap-1.5">
                    <button
                      type="button"
                      role="switch"
                      aria-checked={universalStatusEnabled}
                      aria-label="快捷开关通用状态栏"
                      data-testid="composer-universal-status-toggle"
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        onToggleUniversalStatus();
                      }}
                      title={
                        universalStatusEnabled
                          ? "点击关闭通用状态栏（关闭后不再注入 @D2 投影与后台推演）"
                          : hasCardNativeStatusBar
                            ? "原卡自带状态栏；点击仍可手动开启通用状态栏补全"
                            : "点击开启通用状态栏（自动按题材补全人物/场景/关系/互动地图）"
                      }
                      className={`inline-flex items-center gap-1 rounded-full border px-2.5 py-0.5 text-[12px] font-medium transition-colors cursor-pointer ${
                        universalStatusEnabled
                          ? "border-[#9E3B49] bg-[#9E3B49] text-[#FDF8EE] hover:bg-[#862D3A]"
                          : "border-[#D4BD95] bg-[#FAF2E2] text-[#6D5B47] hover:border-[#A88652] hover:text-[#2F2418]"
                      }`}
                    >
                      <span>{universalStatusEnabled ? "已开" : "已关"}</span>
                    </button>
                  </div>
                </div>
              </div>
            )}

            {/* SillyTavern Quick Reply (.json) Entry inside Settings Popover */}
            {onToggleQuickReplyBar && (
              <div className="mt-2 border-t border-[#E2D1B2] pt-1.5">
                <button
                  type="button"
                  data-testid="settings-quick-reply-toggle"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    setToolkitMenuOpen(false);
                    onToggleQuickReplyBar();
                  }}
                  className="grimoire-ledger-row flex w-full items-center justify-between px-1 py-1.5 cursor-pointer"
                  title="展开或收起酒馆 Quick Reply（.json）快捷指令栏，可导入或管理快捷指令集"
                >
                  <span>快捷指令 (酒馆 QR)</span>
                  <span
                    className={`inline-flex items-center gap-1.5 text-[12px] ${
                      quickReplyBarOpen || quickReplyCount > 0
                        ? "text-[#7A2A34] font-medium"
                        : "text-[#8D7B64]"
                    }`}
                  >
                    <span
                      className={`h-1.5 w-1.5 rounded-full ${
                        quickReplyBarOpen
                          ? "bg-current"
                          : "border border-current opacity-65"
                      }`}
                    />
                    {quickReplyCount > 0
                      ? `${quickReplyCount} 条`
                      : quickReplyBarOpen
                        ? "已展开"
                        : "未导入"}
                  </span>
                </button>
              </div>
            )}

            {/* Unified Quiet Marginalia Jump Bar */}
            <div className="mt-2.5 flex items-center justify-around border-t border-[#DECBA8] pt-2 text-[12px]">
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  setToolkitMenuOpen(false);
                  onOpenCodex("typography", null);
                }}
                className="theater-marginalia-btn !text-[12px]"
              >
                墨韵排版
              </button>
              <span className="text-[#D4BF98]">·</span>
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  setToolkitMenuOpen(false);
                  onOpenCodex(
                    "models",
                    effectiveModel ? { provider: effectiveProvider, model: effectiveModel } : null,
                  );
                }}
                className="theater-marginalia-btn !text-[12px] !text-[#7A2A34]"
              >
                当前模型配置
              </button>
              <span className="text-[#D4BF98]">·</span>
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  setToolkitMenuOpen(false);
                  onOpenCodex("inspector", null);
                }}
                className="theater-marginalia-btn !text-[12px] !text-[#38487E]"
              >
                拼装透视
              </button>
            </div>
          </div>
        )}
      </div>

      {/* Director Guide / Pinned Scene Constraints / Impersonate / Quick Prompts (`导戏`) */}
      <div className="relative shrink-0">
        {(() => {
          const hasActiveDirectorRule =
            guidedNote.trim().length > 0 || pinnedConstraints.length > 0;
          const directorTooltip =
            pinnedConstraints.length > 0
              ? `单次导演引导、本场硬约束（已钉选 ${pinnedConstraints.length} 条，跨预设生效）、快捷指令签与 AI 替我发言`
              : "单次导演引导（OOC 发完自动清空）、本场硬约束（Pin）、快捷指令签与 AI 替我发言（Impersonate）";
          return isModernTavernSurface ? (
            <button
              type="button"
              data-testid="director-popover-trigger"
              onClick={() => {
                theaterFoley.playClick("soft");
                onCloseTopBarPopovers?.();
                setToolkitMenuOpen(false);
                setSparksPopoverOpen(false);
                setMetricsPopoverOpen(false);
                setScriptPopoverOpen(false);
                setAmbientPopoverOpen(false);
                setDirectorPopoverOpen((v) => !v);
              }}
              title={directorTooltip}
              className={`theater-modern-pill ${directorPopoverOpen ? "is-active" : ""}`}
            >
              <PencilIcon className="h-3.5 w-3.5 shrink-0" />
              <span>导戏</span>
              {pinnedConstraints.length > 0 && (
                <span className="font-mono text-[10.5px] opacity-85">
                  {pinnedConstraints.length}
                </span>
              )}
              {hasActiveDirectorRule && (
                <span aria-hidden="true" className="h-1.5 w-1.5 rounded-full bg-current opacity-85" />
              )}
            </button>
          ) : (
            <GrimoireButton
              variant={directorPopoverOpen ? "seal" : "parchment"}
              size="xs"
              data-testid="director-popover-trigger"
              onClick={() => {
                theaterFoley.playClick("soft");
                onCloseTopBarPopovers?.();
                setToolkitMenuOpen(false);
                setSparksPopoverOpen(false);
                setMetricsPopoverOpen(false);
                setScriptPopoverOpen(false);
                setAmbientPopoverOpen(false);
                setDirectorPopoverOpen((v) => !v);
              }}
              title={directorTooltip}
            >
              <PencilIcon className="h-3.5 w-3.5 shrink-0" />
              <span>导戏</span>
              {pinnedConstraints.length > 0 && (
                <span className="font-mono text-[10.5px] opacity-85">
                  {pinnedConstraints.length}
                </span>
              )}
              {hasActiveDirectorRule && (
                <span
                  aria-hidden="true"
                  className={`h-1.5 w-1.5 rounded-full ${
                    directorPopoverOpen ? "bg-[#F5E0B5]" : "bg-[#9E3B49]"
                  }`}
                />
              )}
            </GrimoireButton>
          );
        })()}

        {directorPopoverOpen && (
          <div className="grimoire-sheet theater-subpanel absolute bottom-full left-0 z-50 mb-2 w-[424px] max-w-[88vw] max-h-[78vh] overflow-y-auto p-3.5 text-left text-[12.5px] text-[#2F2418] space-y-2.5">
            <div className="flex items-center justify-between border-b border-[#D8C29B] pb-1.5">
              <span
                style={{ fontFamily: "var(--font-display)" }}
                className="inline-flex items-center gap-1.5 text-[13px] font-semibold tracking-[0.04em] text-[#3B2C1D]"
              >
                <SparklesIcon className="h-3.5 w-3.5 text-[#B08A4E]" />
                <span>导戏引导 · 本场硬约束 · 替我发言</span>
              </span>
              <button
                type="button"
                onClick={() => setDirectorPopoverOpen(false)}
                aria-label="关闭导戏面板"
                className="inline-flex h-6 w-6 items-center justify-center rounded-md text-[#7D6A50] hover:bg-black/5 hover:text-[#2F2418] cursor-pointer"
              >
                <XIcon className="h-3.5 w-3.5" />
              </button>
            </div>

            {/* Single-Turn OOC Guided Instruction */}
            <div className="space-y-1">
              <div className="flex items-center justify-between text-[12px] text-[#7D6A50]">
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
                className="w-full resize-none rounded-md border border-[#D8C29B] bg-[#FBF6EB] px-2.5 py-1.5 text-[12.5px] leading-relaxed text-[#2F231D] focus:border-[#7A2A34] focus:outline-none"
              />
            </div>

            {/* Pinned Scene Constraints (`本场硬约束`) */}
            <div
              data-testid="director-scene-constraints-section"
              className={`rounded-lg border p-2.5 space-y-2 ${
                isDarkResolvedSurface
                  ? "border-white/12 bg-white/[0.04]"
                  : "border-[#DEC9A4] bg-[#FBF6EB]/85"
              }`}
            >
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-1.5 min-w-0">
                  <span
                    className={`text-[12px] font-semibold ${
                      isDarkResolvedSurface ? "text-[#F0DFB9]" : "text-[#463423]"
                    }`}
                  >
                    本场硬约束（Pin · 跨预设生效）
                  </span>
                  <span
                    className={`rounded-full px-1.5 py-0 font-mono text-[10.5px] ${
                      isDarkResolvedSurface
                        ? "bg-white/10 text-[#D8CFC2]"
                        : "bg-[#EFE3CA] text-[#6B5439]"
                    }`}
                  >
                    {pinnedConstraints.length}/{SCENE_CONSTRAINT_MAX_COUNT}
                  </span>
                </div>
                {pinnedConstraints.length > 0 && (
                  <button
                    type="button"
                    disabled={savingConstraints}
                    data-testid="scene-constraints-clear-btn"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      void persistSceneConstraints([]);
                    }}
                    className={`text-[11.5px] hover:underline cursor-pointer disabled:opacity-50 ${
                      isDarkResolvedSurface ? "text-rose-300" : "text-[#963434]"
                    }`}
                  >
                    清空
                  </button>
                )}
              </div>
              <p
                className={`m-0 text-[11px] leading-snug ${
                  isDarkResolvedSurface ? "text-[#9CA3AF]" : "text-[#7D6A50]"
                }`}
              >
                置顶注入近端上下文，切预设/更新预设不丢失，换场景可一键清空
              </p>

              {pinnedConstraints.length > 0 && (
                <div className="space-y-1">
                  {pinnedConstraints.map((item, idx) => (
                    <div
                      key={`${idx}-${item}`}
                      data-testid="scene-constraint-pill"
                      className={`flex items-start justify-between gap-1.5 rounded-md border px-2 py-1 text-[11.5px] leading-snug ${
                        isDarkResolvedSurface
                          ? "border-[#D8B986]/35 bg-[#D8B986]/10 text-[#EFE7D8]"
                          : "border-[#D4BA8B] bg-[#FFFDF8] text-[#3B2C1D]"
                      }`}
                    >
                      <span className="min-w-0 flex-1 break-words">{item}</span>
                      <button
                        type="button"
                        disabled={savingConstraints}
                        aria-label={`取消钉选约束：${item}`}
                        title="移除此条硬约束"
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          void persistSceneConstraints(
                            pinnedConstraints.filter((_, i) => i !== idx),
                          );
                        }}
                        className={`inline-flex h-4 w-4 shrink-0 items-center justify-center rounded transition-colors cursor-pointer disabled:opacity-40 ${
                          isDarkResolvedSurface
                            ? "text-[#B8B0A2] hover:bg-white/10 hover:text-rose-300"
                            : "text-[#8E7858] hover:bg-black/5 hover:text-[#8E313D]"
                        }`}
                      >
                        <XIcon className="h-3 w-3" />
                      </button>
                    </div>
                  ))}
                </div>
              )}

              <div className="flex items-center gap-1.5">
                <input
                  type="text"
                  maxLength={SCENE_CONSTRAINT_MAX_CHARS}
                  disabled={!activeSession?.id || savingConstraints}
                  data-testid="scene-constraint-input"
                  value={constraintDraft}
                  onChange={(e) => {
                    setConstraintDraft(e.target.value);
                    if (constraintError) setConstraintError(null);
                  }}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && !e.nativeEvent.isComposing) {
                      e.preventDefault();
                      handleAddSceneConstraint();
                    }
                  }}
                  placeholder={
                    pinnedConstraints.length >= SCENE_CONSTRAINT_MAX_COUNT
                      ? "已达 8 条上限，可先移除旧约束"
                      : "输入本场硬约束（回车钉选，最多 160 字）……"
                  }
                  className={`min-w-0 flex-1 rounded border px-2.5 py-1 text-[12px] focus:outline-none disabled:opacity-55 ${
                    isDarkResolvedSurface
                      ? "border-white/15 bg-[#161920] text-[#E5E7EB] placeholder:text-[#7E8694] focus:border-[#D8B986]"
                      : "border-[#D8C29B] bg-white/90 text-[#2F231D] focus:border-[#7A2A34]"
                  }`}
                />
                <GrimoireButton
                  variant="seal"
                  size="xs"
                  data-testid="scene-constraint-pin-btn"
                  disabled={
                    !activeSession?.id ||
                    savingConstraints ||
                    !constraintDraft.trim() ||
                    pinnedConstraints.length >= SCENE_CONSTRAINT_MAX_COUNT
                  }
                  onClick={() => handleAddSceneConstraint()}
                >
                  {savingConstraints ? "保存…" : "钉选"}
                </GrimoireButton>
              </div>

              <div className="flex flex-wrap gap-1">
                {QUICK_PIN_SCENE_CONSTRAINTS.map((presetText) => {
                  const alreadyPinned = pinnedConstraintKeySet.has(
                    normalizeSceneConstraintKey(presetText),
                  );
                  const disabled =
                    !activeSession?.id ||
                    savingConstraints ||
                    alreadyPinned ||
                    pinnedConstraints.length >= SCENE_CONSTRAINT_MAX_COUNT;
                  return (
                    <button
                      key={presetText}
                      type="button"
                      disabled={disabled}
                      data-testid="scene-constraint-quick-pin"
                      onClick={() => handleAddSceneConstraint(presetText)}
                      className={`rounded-full border px-2 py-0.5 text-[11px] transition-colors ${
                        alreadyPinned
                          ? isDarkResolvedSurface
                            ? "border-emerald-400/35 bg-emerald-500/15 text-emerald-200 cursor-default"
                            : "border-[#8FB89D] bg-[#EAF4EC] text-[#2F5334] cursor-default"
                          : disabled
                            ? "border-[#D6C3A0]/50 opacity-45 cursor-not-allowed"
                            : isDarkResolvedSurface
                              ? "border-white/15 bg-white/[0.04] text-[#D1C7B7] hover:bg-white/10 cursor-pointer"
                              : "border-[#D6BE96] bg-[#FFFDF8] text-[#5B452E] hover:bg-[#EFE2C6] cursor-pointer"
                      }`}
                    >
                      {alreadyPinned ? `✓ ${presetText}` : `+ ${presetText}`}
                    </button>
                  );
                })}
              </div>

              {constraintError && (
                <div
                  className={`text-[11px] ${
                    isDarkResolvedSurface ? "text-rose-300" : "text-[#963434]"
                  }`}
                >
                  {constraintError}
                </div>
              )}
            </div>

            {/* Impersonate Action */}
            <div className="flex items-center justify-between gap-2 border-y border-[#E6D7BA] py-2">
              <span className="text-[12px] text-[#6E5B48]">
                让模型以玩家视角代写回复并填入输入框
              </span>
              <GrimoireButton
                variant="seal"
                size="xs"
                disabled={impersonating || sending}
                onClick={onImpersonate}
              >
                <SparklesIcon className="h-3.5 w-3.5" />
                <span>{impersonating ? "代写中…" : "替我发言"}</span>
              </GrimoireButton>
            </div>

            {/* Quick Prompt Chips */}
            <div className="space-y-1.5">
              <div className="flex items-center justify-between text-[12px] text-[#7D6A50]">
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
                    className="group inline-flex items-center rounded-full border border-[#D6BE96] bg-[#FBF6EB] text-[12px] text-[#463628] overflow-hidden"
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
                          onRestoreComposerDraft({ id: Date.now(), text: qp.text });
                          setDirectorPopoverOpen(false);
                        }
                      }}
                      title={`${qp.kind === "ooc" ? "[单次导戏] " : "[填入发言] "}${qp.text}`}
                      className="px-2.5 py-0.5 hover:bg-[#EFE2C6] cursor-pointer flex items-center gap-1"
                    >
                      <span
                        className={
                          qp.kind === "ooc"
                            ? "text-[11px] font-semibold text-[#7A2A34]"
                            : "text-[11px] font-semibold text-[#38487E]"
                        }
                      >
                        {qp.kind === "ooc" ? "导" : "言"}
                      </span>
                      <span>{qp.label}</span>
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        onPatchTypography({
                          quickPrompts: (typography.quickPrompts ?? []).filter(
                            (item) => item.id !== qp.id,
                          ),
                        });
                      }}
                      title="移除该快捷签"
                      aria-label={`移除快捷签 ${qp.label}`}
                      className="inline-flex h-5 w-5 items-center justify-center text-[#9B8568] hover:text-[#8E313D] cursor-pointer"
                    >
                      <XIcon className="h-3 w-3" />
                    </button>
                  </div>
                ))}
              </div>

              {addingQuickPrompt && (
                <div className="rounded-md border border-[#D8C29B] bg-[#FBF6EB] p-2.5 space-y-2">
                  <div className="flex items-center gap-1.5">
                    <input
                      type="text"
                      value={newQpLabel}
                      onChange={(e) => setNewQpLabel(e.target.value)}
                      placeholder="短标题（如：加快节奏）"
                      className="flex-1 rounded border border-[#D8C29B] bg-white/85 px-2.5 py-1 text-[12px] focus:border-[#7A2A34] focus:outline-none"
                    />
                    <Select
                      tone="auto"
                      size="xs"
                      aria-label="快捷指令类型"
                      value={newQpKind}
                      onChange={(val) => setNewQpKind(val as "ooc" | "send")}
                      className="w-auto min-w-[92px] shrink-0"
                      options={[
                        { value: "ooc", label: "单次导戏" },
                        { value: "send", label: "填入发言" },
                      ]}
                    />
                  </div>
                  <input
                    type="text"
                    value={newQpText}
                    onChange={(e) => setNewQpText(e.target.value)}
                    placeholder="指令内容…"
                    className="w-full rounded border border-[#D8C29B] bg-white/85 px-2.5 py-1 text-[12px] focus:border-[#7A2A34] focus:outline-none"
                  />
                  <div className="flex justify-end">
                    <GrimoireButton
                      variant="seal"
                      size="xs"
                      onClick={() => {
                        const label = newQpLabel.trim();
                        const text = newQpText.trim();
                        if (!label || !text) return;
                        onPatchTypography({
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

      {scriptShortcuts.length > 0 && (
        <div className="relative shrink-0">
          {isModernTavernSurface ? (
            <button
              type="button"
              data-testid="composer-script-shortcuts-btn"
              onClick={() => {
                theaterFoley.playClick("soft");
                onCloseTopBarPopovers?.();
                setToolkitMenuOpen(false);
                setDirectorPopoverOpen(false);
                setMetricsPopoverOpen(false);
                setSparksPopoverOpen(false);
                setAmbientPopoverOpen(false);
                setScriptPopoverOpen((v) => !v);
              }}
              title="卡内助手脚本快捷操作（变量重算/初始化等）"
              className={`theater-modern-pill ${scriptPopoverOpen ? "is-active" : ""}`}
            >
              <span>脚本 ({scriptShortcuts.length})</span>
              <ChevronDownIcon className="h-3.5 w-3.5 opacity-75" />
            </button>
          ) : (
            <GrimoireButton
              variant={scriptPopoverOpen ? "seal" : "parchment"}
              size="xs"
              data-testid="composer-script-shortcuts-btn"
              onClick={() => {
                theaterFoley.playClick("soft");
                onCloseTopBarPopovers?.();
                setToolkitMenuOpen(false);
                setDirectorPopoverOpen(false);
                setMetricsPopoverOpen(false);
                setSparksPopoverOpen(false);
                setAmbientPopoverOpen(false);
                setScriptPopoverOpen((v) => !v);
              }}
              title="卡内助手脚本快捷操作（变量重算/初始化等）"
            >
              <span>脚本 ({scriptShortcuts.length})</span>
              <ChevronDownIcon className="h-3.5 w-3.5 opacity-75" />
            </GrimoireButton>
          )}

          {scriptPopoverOpen && (
            <div className="grimoire-sheet theater-subpanel absolute bottom-full left-0 z-50 mb-2 w-[280px] max-w-[82vw] p-3 text-left">
              <div className="mb-2 flex items-center justify-between border-b border-[#D8C29B] pb-1.5 text-[13px] font-semibold text-[#3B2C1D]">
                <span>卡内脚本快捷操作</span>
                <button
                  type="button"
                  onClick={() => setScriptPopoverOpen(false)}
                  aria-label="关闭脚本快捷操作"
                  className="inline-flex h-6 w-6 items-center justify-center rounded-md text-[#7D6A50] hover:bg-black/5 hover:text-[#2F2418] cursor-pointer"
                >
                  <XIcon className="h-3.5 w-3.5" />
                </button>
              </div>
              <div className="flex flex-col gap-1">
                {scriptShortcuts.map((btn) => (
                  <button
                    key={`${btn.scriptId}:${btn.buttonName}`}
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      onTriggerScriptButton?.(btn);
                      setScriptPopoverOpen(false);
                    }}
                    className="grimoire-choice-plate flex w-full items-center justify-between rounded-lg border px-2.5 py-1.5 text-left text-[12.5px] cursor-pointer"
                    title={`触发脚本「${btn.scriptName}」按钮：${btn.buttonName}`}
                  >
                    <span className="truncate font-medium">{btn.buttonName}</span>
                    <span className="ml-2 shrink-0 text-[11.5px] opacity-70">运行</span>
                  </button>
                ))}
              </div>
              {hasScriptHostWidget && onToggleScriptViewport && (
                <div className="mt-2 border-t border-[#D8C29B]/70 pt-1.5 flex items-center justify-between text-[12px]">
                  <span className="opacity-70">调试视口</span>
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      onToggleScriptViewport();
                      setScriptPopoverOpen(false);
                    }}
                    className="inline-flex items-center gap-1 font-medium text-[#862D3A] hover:underline cursor-pointer"
                  >
                    <span>{scriptViewportExpanded ? "隐藏脚本视口" : "展开脚本视口"}</span>
                    <ChevronDownIcon
                      className={`h-3.5 w-3.5 ${scriptViewportExpanded ? "rotate-180" : ""}`}
                    />
                  </button>
                </div>
              )}
            </div>
          )}
        </div>
      )}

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
              setScriptPopoverOpen(false);
              setAmbientPopoverOpen(false);
              onOpenWideStatusModal();
            }}
            title="打开宽幅状态档案视窗"
            className={`theater-modern-pill ${wideWidgetModalOpen ? "is-active" : ""}`}
          >
            <FileTextIcon className="h-3.5 w-3.5 shrink-0" />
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
              setScriptPopoverOpen(false);
              setAmbientPopoverOpen(false);
              onOpenWideStatusModal();
            }}
            title="打开宽幅状态档案视窗（支持羊皮纸多栏总览与卡内原版交互面板）"
          >
            <FileTextIcon className="h-3.5 w-3.5 shrink-0" />
            <span>
              状态档案
              {totalFrontispieceStatusFields > 0 ? ` (${totalFrontispieceStatusFields})` : ""}
            </span>
          </GrimoireButton>
        ))}

      {showSparksButton && (
        <div className="relative shrink-0">
          {isModernTavernSurface ? (
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                onCloseTopBarPopovers?.();
                setToolkitMenuOpen(false);
                setDirectorPopoverOpen(false);
                setMetricsPopoverOpen(false);
                setScriptPopoverOpen(false);
                setAmbientPopoverOpen(false);
                setSparksPopoverOpen((v) => !v);
              }}
              title={
                isViewingHistory
                  ? "查看本历史页附带的剧情选项（点击可填入输入框）"
                  : "查看或由副模型实时生成紧扣当前剧情的续写灵感（支持填入微调、AI 扩写或一键直发）"
              }
              className={`theater-modern-pill ${sparksPopoverOpen ? "is-active" : ""}`}
            >
              <SparklesIcon className="h-3.5 w-3.5 shrink-0" />
              <span>
                {isViewingHistory ? "本页选项" : "续写灵感"}
                {displayedSparksList.length > 0 ? ` (${displayedSparksList.length})` : ""}
              </span>
            </button>
          ) : (
            <GrimoireButton
              variant={sparksPopoverOpen ? "seal" : "parchment"}
              size="xs"
              onClick={() => {
                theaterFoley.playClick("soft");
                onCloseTopBarPopovers?.();
                setToolkitMenuOpen(false);
                setDirectorPopoverOpen(false);
                setMetricsPopoverOpen(false);
                setScriptPopoverOpen(false);
                setAmbientPopoverOpen(false);
                setSparksPopoverOpen((v) => !v);
              }}
              title={
                isViewingHistory
                  ? "查看本历史页附带的剧情选项（点击可填入输入框）"
                  : "查看或由副模型实时生成紧扣当前剧情的续写灵感（支持填入微调、AI 扩写或一键直发）"
              }
            >
              <SparklesIcon
                className={`h-3.5 w-3.5 shrink-0 ${sparksPopoverOpen ? "text-[#F2D9A6]" : "text-[#B08A4E]"}`}
              />
              <span>
                {isViewingHistory ? "本页选项" : "续写灵感"}
                {displayedSparksList.length > 0 ? ` (${displayedSparksList.length})` : ""}
              </span>
            </GrimoireButton>
          )}

          {sparksPopoverOpen && (
            <div className="grimoire-sheet theater-subpanel absolute bottom-full left-0 z-50 mb-2 w-[448px] max-w-[86vw] p-3.5 text-left">
              <div className="mb-2 flex items-center justify-between gap-2 border-b border-[#D8C29B] pb-1.5 text-[13px] font-semibold tracking-[0.04em] text-[#3B2C1D]">
                <div className="flex items-center gap-2 min-w-0">
                  <span
                    style={{ fontFamily: "var(--font-display)" }}
                    className="inline-flex shrink-0 items-center gap-1"
                  >
                    <SparklesIcon className="h-3.5 w-3.5 text-[#B08A4E]" />
                    <span>{isViewingHistory ? "本页历史选项" : "续写灵感"}</span>
                  </span>
                  <span className="truncate font-normal text-[11.5px] tracking-normal text-[#856F52]">
                    {isViewingHistory
                      ? "点选填入输入框参考"
                      : generatingSparks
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
                  {!isViewingHistory && (
                    <button
                      type="button"
                      disabled={generatingSparks || sending}
                      onClick={() => onGenerateSparks(sparksStyleHint)}
                      title="调用轻量化副模型（不污染主对话 Prompt Cache），基于最近几幕实时生成 3-4 条剧情续写灵感"
                      className="inline-flex items-center gap-1 rounded-full border border-[#B08A4E]/60 bg-[#F9F0DD] px-2.5 py-0.5 text-[12px] font-medium text-[#6B4A23] hover:border-[#8E3535] hover:text-[#7D2828] disabled:opacity-50 cursor-pointer"
                    >
                      <RefreshCwIcon
                        className={`h-3 w-3 ${generatingSparks ? "animate-spin" : ""}`}
                      />
                      <span>{generatingSparks ? "构思中…" : "换一批"}</span>
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => setSparksPopoverOpen(false)}
                    aria-label="关闭续写灵感"
                    className="inline-flex h-6 w-6 items-center justify-center rounded-md text-[#7D6A50] hover:bg-black/5 hover:text-[#2F2418] cursor-pointer"
                  >
                    <XIcon className="h-3.5 w-3.5" />
                  </button>
                </div>
              </div>

              {/* Direction Style Chips (live page only) */}
              {!isViewingHistory && (
                <div className="mb-2 flex flex-wrap items-center gap-1.5">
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
                          onClick={() => onSelectSparksChip(chip)}
                          className={`inline-flex items-center gap-1 rounded-full border px-2.5 py-0.5 text-[12px] transition-colors cursor-pointer disabled:opacity-50 ${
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
                              className="h-1.5 w-1.5 rounded-full bg-[#B08A4E]"
                              title="已缓存本幕该方向灵感"
                            />
                          ) : null}
                        </button>
                      );
                    },
                  )}
                </div>
              )}

              <div className="flex flex-col gap-1">
                {!isViewingHistory && generatingSparks ? (
                  <div className="space-y-1.5 rounded-[8px] border border-[#DFCFAF]/80 bg-[#FAF4E7]/80 px-3 py-2.5">
                    <div className="inline-flex items-center gap-1.5 text-[12px] text-[#7A5E36]">
                      <SparklesIcon className="h-3.5 w-3.5" />
                      <span>副模型正在构思「{sparksStyleHint}」方向灵感……</span>
                    </div>
                    <div className="h-5 w-[92%] animate-pulse rounded bg-[#EADBC0]/75" />
                    <div className="h-5 w-[84%] animate-pulse rounded bg-[#EADBC0]/65" />
                    <div className="h-5 w-[76%] animate-pulse rounded bg-[#EADBC0]/55" />
                  </div>
                ) : (
                  <>
                    {!isViewingHistory && sparksError && (
                      <div
                        role="alert"
                        data-testid="sparks-inline-error"
                        className={`flex items-start justify-between gap-2.5 rounded-[8px] border px-3 py-2 text-[12px] leading-snug ${
                          isDarkResolvedSurface
                            ? "border-[#E07A86]/45 bg-[#2A1B1E]/90 text-[#FDE8EA]"
                            : "border-[#C8646E]/50 bg-[#FDF2F0] text-[#7A232D]"
                        }`}
                      >
                        <div className="min-w-0 flex-1 space-y-0.5">
                          <div className="font-medium">
                            生成「{sparksStyleHint}」方向灵感失败
                          </div>
                          <div
                            className={`line-clamp-3 break-words text-[11.5px] ${
                              isDarkResolvedSurface ? "text-[#F4C4CA]" : "text-[#8A3B44]"
                            }`}
                          >
                            {sparksError}
                          </div>
                        </div>
                        <button
                          type="button"
                          disabled={generatingSparks || sending}
                          onClick={() => onGenerateSparks(sparksStyleHint)}
                          data-testid="sparks-inline-retry-btn"
                          className={`shrink-0 inline-flex items-center gap-1 rounded-full border px-2.5 py-1 text-[11.5px] font-medium transition-colors cursor-pointer disabled:opacity-50 ${
                            isDarkResolvedSurface
                              ? "border-[#E07A86]/55 bg-[#9E3B49]/35 text-[#FDE8EA] hover:bg-[#9E3B49]/55"
                              : "border-[#9E3B49]/60 bg-[#9E3B49] text-[#FDF8EE] hover:bg-[#862D3A]"
                          }`}
                        >
                          <RefreshCwIcon className="h-3 w-3" />
                          <span>重试</span>
                        </button>
                      </div>
                    )}
                    {displayedSparksList.length === 0 ? (
                      !sparksError ? (
                        <div className="rounded-[8px] border border-dashed border-[#D8C29B] bg-[#FAF4E7]/75 px-3 py-3 text-center text-[12.5px] text-[#7D6A50]">
                          {sparksStyleHint === "综合"
                            ? "当前幕尚未附带选项，点击右上角「换一批」由副模型结合近文即时构思。"
                            : `暂无「${sparksStyleHint}」方向灵感，点击右上角「换一批」重试生成。`}
                        </div>
                      ) : null
                    ) : (
                      displayedSparksList.map((spark, idx) => {
                        const isExpanding = !isViewingHistory && expandingSparkIdx === idx;
                        return (
                          <div key={`pop-spark-${idx}-${spark}`} className="flex items-center gap-1.5">
                            <button
                              type="button"
                              onClick={() => {
                                theaterFoley.playClick("soft");
                                onRestoreComposerDraft({
                                  id: Date.now(),
                                  text: spark,
                                  mode: "replace",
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
                            {!isViewingHistory && (
                              <>
                                <button
                                  type="button"
                                  disabled={sending || impersonating || expandingSparkIdx !== null}
                                  onClick={() => onExpandSpark(spark, idx)}
                                  title="以这条灵感为方向，让 AI 替你扩写成完整动作与台词并填入输入框"
                                  className="shrink-0 rounded-md border border-[#D8C29B]/80 bg-[#F7EFE0]/90 px-2 py-1 text-[12px] text-[#6E5637] hover:border-[#B08A4E] hover:text-[#2F2418] disabled:opacity-45 cursor-pointer"
                                >
                                  {isExpanding ? "扩写…" : "扩写"}
                                </button>
                                <button
                                  type="button"
                                  disabled={sending}
                                  onClick={() => {
                                    theaterFoley.playClick("brass");
                                    setSparksPopoverOpen(false);
                                    onSend(spark);
                                  }}
                                  title="不经修改直接作为本轮行动发送"
                                  className="shrink-0 rounded-md border border-[#9E3B49]/45 bg-[#F8E9E4]/90 px-2 py-1 text-[12px] font-medium text-[#862D3A] hover:bg-[#9E3B49] hover:text-[#FDF8EE] disabled:opacity-45 cursor-pointer"
                                >
                                  直发
                                </button>
                              </>
                            )}
                          </div>
                        );
                      })
                    )}
                  </>
                )}
              </div>
            </div>
          )}
        </div>
      )}

      {/* Compact Ambient Soundscape Popover */}
      <div className="relative shrink-0">
        {isModernTavernSurface ? (
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
              theaterAmbientAudio.unlockFromUserGesture();
              onCloseTopBarPopovers?.();
              setToolkitMenuOpen(false);
              setDirectorPopoverOpen(false);
              setScriptPopoverOpen(false);
              setSparksPopoverOpen(false);
              setMetricsPopoverOpen(false);
              setAmbientPopoverOpen((v) => !v);
            }}
            aria-label="环境声景控制"
            title={`环境声景：${ambientSnap.enabled ? (ambientSnap.mutedForCardBgm ? "已为卡内 BGM 静音" : "已开启") : "已关闭"}`}
            className={`theater-modern-pill ${ambientPopoverOpen || (ambientSnap.enabled && !ambientSnap.mutedForCardBgm) ? "is-active" : ""}`}
          >
            <MusicIcon className="h-3.5 w-3.5 shrink-0" />
            <span>声景</span>
            {ambientSnap.enabled && !ambientSnap.mutedForCardBgm && (
              <span
                aria-hidden="true"
                className={`h-1.5 w-1.5 rounded-full ${
                  ambientSnap.ducked ? "bg-amber-400" : "bg-current opacity-85"
                }`}
              />
            )}
          </button>
        ) : (
          <GrimoireButton
            variant={ambientPopoverOpen ? "seal" : "parchment"}
            size="xs"
            onClick={() => {
              theaterFoley.playClick("soft");
              theaterAmbientAudio.unlockFromUserGesture();
              onCloseTopBarPopovers?.();
              setToolkitMenuOpen(false);
              setDirectorPopoverOpen(false);
              setScriptPopoverOpen(false);
              setSparksPopoverOpen(false);
              setMetricsPopoverOpen(false);
              setAmbientPopoverOpen((v) => !v);
            }}
            aria-label="环境声景控制"
            title={`环境声景：${ambientSnap.enabled ? (ambientSnap.mutedForCardBgm ? "已为卡内 BGM 静音" : "已开启") : "已关闭"}`}
          >
            <MusicIcon className="h-3.5 w-3.5 shrink-0" />
            <span>声景</span>
            {ambientSnap.enabled && !ambientSnap.mutedForCardBgm && (
              <span
                aria-hidden="true"
                className={`h-1.5 w-1.5 rounded-full ${
                  ambientSnap.ducked
                    ? "bg-[#D9A74A]"
                    : ambientPopoverOpen
                      ? "bg-[#F5E0B5]"
                      : "bg-[#2E6B4E]"
                }`}
              />
            )}
          </GrimoireButton>
        )}

        {ambientPopoverOpen && (
          <div className="grimoire-sheet theater-subpanel absolute bottom-full left-0 z-50 mb-2 w-[308px] max-w-[88vw] p-3.5 text-left text-[12.5px] text-[#2F2418] space-y-2.5">
            <div className="flex items-center justify-between border-b border-[#D8C29B] pb-1.5">
              <span
                style={{ fontFamily: "var(--font-display)" }}
                className="inline-flex items-center gap-1.5 text-[13px] font-semibold tracking-[0.04em] text-[#3B2C1D]"
              >
                <MusicIcon className="h-3.5 w-3.5 text-[#B08A4E]" />
                <span>环境声景</span>
              </span>
              <button
                type="button"
                onClick={() => setAmbientPopoverOpen(false)}
                aria-label="关闭环境声景面板"
                className="inline-flex h-6 w-6 items-center justify-center rounded-md text-[#7D6A50] hover:bg-black/5 hover:text-[#2F2418] cursor-pointer"
              >
                <XIcon className="h-3.5 w-3.5" />
              </button>
            </div>

            <div className="flex items-center justify-between gap-2">
              <span className="text-[12.5px] text-[#4E3E2E]">启用环境声景铺底</span>
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  const next = !ambientSnap.enabled;
                  theaterAmbientAudio.setEnabled(next);
                  if (next) theaterAmbientAudio.unlockFromUserGesture();
                }}
                className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[12px] font-medium transition-colors cursor-pointer ${
                  ambientSnap.enabled
                    ? "border-[#8A2E3A]/60 bg-[#F6E4DE] text-[#7A2A34]"
                    : "border-[#D5C09B] bg-[#FBF6EA] text-[#7D6A50]"
                }`}
              >
                <span
                  className={`h-1.5 w-1.5 rounded-full ${
                    ambientSnap.enabled ? "bg-current" : "border border-current opacity-65"
                  }`}
                />
                {ambientSnap.enabled ? "已开启" : "已关闭"}
              </button>
            </div>

            <div className="space-y-1.5">
              <div className="flex items-center justify-between text-[12px] text-[#7B674E]">
                <span>氛围模式</span>
                {ambientSnap.mode === "auto" && (
                  <span className="text-[11.5px] text-[#8E6A3A]">
                    当前跟随：
                    {THEATER_AMBIENT_PRESETS.find((p) => p.id === ambientSnap.resolvedPreset)
                      ?.label ?? ambientSnap.resolvedPreset}
                  </span>
                )}
              </div>
              <div className="grid grid-cols-3 gap-1.5">
                {(
                  [
                    { id: "auto" as TheaterAmbientMode, label: "自动", hint: "随剧情氛围自动平滑切换" },
                    ...THEATER_AMBIENT_PRESETS.filter((p) => p.id !== "silent").map((p) => ({
                      id: p.id as TheaterAmbientMode,
                      label: p.label,
                      hint: p.hint,
                    })),
                  ] as const
                ).map((item) => {
                  const active = ambientSnap.mode === item.id;
                  return (
                    <button
                      key={item.id}
                      type="button"
                      title={item.hint}
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        theaterAmbientAudio.setMode(item.id);
                        if (ambientSnap.enabled) theaterAmbientAudio.unlockFromUserGesture();
                      }}
                      className={`rounded-md border px-2 py-1 text-[12px] transition-colors cursor-pointer truncate ${
                        active
                          ? "border-[#9E3B49]/65 bg-[#F6E4DE] font-medium text-[#7A2A34]"
                          : "border-[#D8C29B]/80 bg-[#FBF6EA] text-[#5B4937] hover:border-[#B08A4E] hover:text-[#2F2418]"
                      }`}
                    >
                      {item.label}
                    </button>
                  );
                })}
              </div>
            </div>

            <div className="space-y-1">
              <div className="flex items-center justify-between text-[12px] text-[#7B674E]">
                <span>环境音量</span>
                <span className="font-mono text-[#4E3E2E]">
                  {Math.round(ambientSnap.volume * 100)}%
                </span>
              </div>
              <input
                type="range"
                min={0}
                max={100}
                step={2}
                value={Math.round(ambientSnap.volume * 100)}
                onChange={(e) => {
                  theaterAmbientAudio.setVolume(Number(e.target.value) / 100);
                }}
                aria-label="环境声景音量"
                className="w-full accent-[#9E3B49] cursor-pointer"
              />
            </div>

            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                theaterAmbientAudio.setMutedForCardBgm(!ambientSnap.mutedForCardBgm);
              }}
              className="grimoire-ledger-row flex w-full items-center justify-between border-t border-[#E3D3B3] px-1 pt-2 pb-0.5 text-[12px] cursor-pointer"
              title="当角色卡自带背景音乐时，一键静默内置环境声景以避免叠加"
            >
              <span>卡内 BGM 互斥静音</span>
              <span
                className={`inline-flex items-center gap-1.5 ${
                  ambientSnap.mutedForCardBgm ? "font-medium text-[#8A2E3A]" : "text-[#8D7B64]"
                }`}
              >
                <span
                  className={`h-1.5 w-1.5 rounded-full ${
                    ambientSnap.mutedForCardBgm
                      ? "bg-current"
                      : "border border-current opacity-65"
                  }`}
                />
                {ambientSnap.mutedForCardBgm ? "已静音" : "未静音"}
              </span>
            </button>

            {(ambientSnap.ducked || ambientSnap.awaitingGesture) && (
              <div className="text-[11.5px] text-[#856F52]">
                {ambientSnap.ducked
                  ? "语音朗读中：环境音已自动压低 (-12dB)"
                  : "点击页面任意位置即可解锁浏览器音频输出"}
              </div>
            )}
          </div>
        )}
      </div>

      {/* Compact Multi-Speaker Voice Casting Toggle Pill */}
      {!isTheaterMobileRuntime() &&
        onToggleMultiSpeaker &&
        (isModernTavernSurface ? (
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
              onToggleMultiSpeaker();
            }}
            title="切换多角色自动配音（依据说话人/客串卡/声线映射自动分声线朗读）"
            className={`theater-modern-pill shrink-0 ${multiSpeakerEnabled ? "is-active" : ""}`}
          >
            <MicIcon className="h-3.5 w-3.5 shrink-0" />
            <span>多角色配音</span>
            {multiSpeakerEnabled && (
              <span aria-hidden="true" className="h-1.5 w-1.5 rounded-full bg-current opacity-85" />
            )}
          </button>
        ) : (
          <GrimoireButton
            variant={multiSpeakerEnabled ? "seal" : "parchment"}
            size="xs"
            onClick={() => {
              theaterFoley.playClick("soft");
              onToggleMultiSpeaker();
            }}
            title="切换多角色自动配音（依据说话人/客串卡/声线映射自动分声线朗读）"
          >
            <MicIcon className="h-3.5 w-3.5 shrink-0" />
            <span>多角色配音</span>
            <span
              aria-hidden="true"
              className={`h-1.5 w-1.5 rounded-full ${
                multiSpeakerEnabled ? "bg-[#F5E0B5]" : "bg-[#B8A587]/65"
              }`}
            />
          </GrimoireButton>
        ))}

      {onToggleQuickReplyBar &&
        (quickReplyCount > 0 || quickReplyBarOpen) &&
        (isModernTavernSurface ? (
          <button
            type="button"
            data-testid="composer-quick-reply-btn"
            onClick={() => {
              theaterFoley.playClick("soft");
              onToggleQuickReplyBar();
            }}
            title="打开或收起酒馆 Quick Reply（.json）快捷指令栏"
            className={`theater-modern-pill shrink-0 ${quickReplyBarOpen ? "is-active" : ""}`}
          >
            <span>快捷指令{quickReplyCount > 0 ? ` (${quickReplyCount})` : ""}</span>
          </button>
        ) : (
          <GrimoireButton
            variant={quickReplyBarOpen ? "seal" : "parchment"}
            size="xs"
            data-testid="composer-quick-reply-btn"
            onClick={() => {
              theaterFoley.playClick("soft");
              onToggleQuickReplyBar();
            }}
            title="打开或收起酒馆 Quick Reply（.json）快捷指令栏"
          >
            <span>快捷指令{quickReplyCount > 0 ? ` (${quickReplyCount})` : ""}</span>
          </GrimoireButton>
        ))}

      {typography.showMetricsFooter && currentTurnMetrics && (() => {
        const formatMsCompact = (ms: number): string =>
          ms >= 1000 ? `${(ms / 1000).toFixed(2)}s` : `${Math.round(ms)}ms`;
        const turnCached =
          typeof currentTurnMetrics.cachedTokens === "number" &&
          Number.isFinite(currentTurnMetrics.cachedTokens)
            ? Math.max(0, currentTurnMetrics.cachedTokens)
            : null;
        const turnCacheRatio =
          turnCached === null
            ? null
            : typeof currentTurnMetrics.cacheHitRatio === "number" &&
                Number.isFinite(currentTurnMetrics.cacheHitRatio)
              ? currentTurnMetrics.cacheHitRatio
              : currentTurnMetrics.promptTokens > 0
                ? turnCached / currentTurnMetrics.promptTokens
                : 0;
        const turnCachePct =
          turnCacheRatio === null ? null : Math.round(turnCacheRatio * 100);
        const totalMetricTurns =
          sessionLedgerTotals.totalTurnsWithMetrics ?? sessionLedgerTotals.turns;
        const cacheReportedTurns = sessionLedgerTotals.cacheReportedTurns ?? 0;

        return (
          <div className="relative min-w-0">
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                onCloseTopBarPopovers?.();
                setToolkitMenuOpen(false);
                setDirectorPopoverOpen(false);
                setScriptPopoverOpen(false);
                setAmbientPopoverOpen(false);
                setSparksPopoverOpen(false);
                setMetricsPopoverOpen((v) => !v);
              }}
              title="点击查看本轮与整篇 Token / 缓存 / 速率 / 费用账簿"
              style={{ fontVariantNumeric: "tabular-nums" }}
              className={`flex items-center gap-1.5 truncate font-sans tabular-nums text-[12px] transition-colors cursor-pointer ${
                isDarkResolvedSurface
                  ? "text-[#D1D5DB] hover:text-[#F9FAFB]"
                  : isModernTavernSurface || activeStageTheme === "vellum"
                    ? "text-[#374151] hover:text-[#111827]"
                    : "text-[#5C4936] hover:text-[#2F231D]"
              }`}
            >
              <span>
                {currentTurnMetrics.usageEstimated ? "~" : ""}
                {formatCompactTokens(currentTurnMetrics.promptTokens)}↑{" "}
                {formatCompactTokens(currentTurnMetrics.completionTokens)}↓
              </span>
              {turnCached !== null && turnCached > 0 && turnCachePct !== null && (
                <span
                  className={
                    isDarkResolvedSurface
                      ? "font-medium text-[#6EE7B7]"
                      : isModernTavernSurface || activeStageTheme === "vellum"
                        ? "font-medium text-[#166534]"
                        : "font-medium text-[#244B37]"
                  }
                >
                  缓存{turnCachePct}%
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
              <div className="theater-subpanel absolute bottom-full left-0 z-50 mb-2 w-[328px] rounded-[11px] border border-[#C8B289] bg-[#FBF6EA] p-3.5 text-left text-[12.5px] text-[#2F2418] shadow-[0_12px_32px_rgba(68,50,30,0.24)]">
                <div className="mb-2 flex items-center justify-between border-b border-[#E3D3B3] pb-1.5">
                  <div className="flex items-center gap-1.5 text-[13px] font-semibold">
                    {typography.showModelLogo && (
                      <TheaterVendorLogo
                        provider={currentTurnMetrics.provider}
                        model={currentTurnMetrics.model}
                        vendorOverride={currentTurnModelProfile?.vendorLogo}
                      />
                    )}
                    <span className="truncate max-w-[200px]">
                      {currentTurnModelProfile?.displayName || currentTurnMetrics.model}
                    </span>
                  </div>
                  <button
                    type="button"
                    onClick={() => setMetricsPopoverOpen(false)}
                    aria-label="关闭用量账本"
                    className="inline-flex h-6 w-6 items-center justify-center rounded-md text-[#7D6A50] hover:bg-black/5 hover:text-[#2F2418] cursor-pointer"
                  >
                    <XIcon className="h-3.5 w-3.5" />
                  </button>
                </div>
                <div className="grid grid-cols-2 gap-x-3 gap-y-1.5 text-[12px]">
                  <span className="text-[#7B674E]">本轮输入 Token</span>
                  <span className="text-right font-mono">
                    {currentTurnMetrics.usageEstimated ? "~" : ""}
                    {currentTurnMetrics.promptTokens.toLocaleString()}
                  </span>
                  <span className="text-[#7B674E]">缓存命中 (Cache)</span>
                  <span
                    className={`text-right font-mono ${
                      turnCached === null
                        ? "text-[#8E7757]"
                        : turnCached > 0
                          ? "text-[#2E5641]"
                          : "text-[#6E5B45]"
                    }`}
                  >
                    {turnCached === null
                      ? "未报告"
                      : `${turnCached.toLocaleString()} (${turnCachePct ?? 0}%)`}
                  </span>
                  <span className="text-[#7B674E]">本轮输出 Token</span>
                  <span className="text-right font-mono">
                    {currentTurnMetrics.completionTokens.toLocaleString()}
                  </span>
                  <span className="text-[#7B674E]">首字(TTFT)</span>
                  <span className="text-right font-mono">
                    {formatMsCompact(currentTurnMetrics.ttftMs)}
                  </span>
                  {typeof currentTurnMetrics.firstProseMs === "number" && (
                    <>
                      <span className="text-[#7B674E]">首正文</span>
                      <span className="text-right font-mono">
                        {formatMsCompact(currentTurnMetrics.firstProseMs)}
                      </span>
                    </>
                  )}
                  {typeof currentTurnMetrics.promptAssembleMs === "number" && (
                    <>
                      <span className="text-[#7B674E]">组装</span>
                      <span className="text-right font-mono">
                        {formatMsCompact(currentTurnMetrics.promptAssembleMs)}
                      </span>
                    </>
                  )}
                  {typeof currentTurnMetrics.scriptMs === "number" && (
                    <>
                      <span className="text-[#7B674E]">脚本</span>
                      <span className="text-right font-mono">
                        {formatMsCompact(currentTurnMetrics.scriptMs)}
                      </span>
                    </>
                  )}
                  <span className="text-[#7B674E]">总耗时</span>
                  <span className="text-right font-mono">
                    {formatMsCompact(currentTurnMetrics.totalMs)}
                  </span>
                  <span className="text-[#7B674E]">生成速率 (TPS)</span>
                  <span className="text-right font-mono">
                    {currentTurnMetrics.tps.toFixed(1)} tok/s
                  </span>
                  <span className="text-[#7B674E]">本轮参考费用</span>
                  <span className="text-right font-mono font-semibold text-[#7A2A34]">
                    {formatTurnCost(
                      resolveTurnCostUsd(currentTurnMetrics, typography, currentTurnModelProfile),
                      typography,
                    )}
                  </span>
                </div>
                {typeof contextBudgetTokens === "number" && contextBudgetTokens > 0 && (() => {
                  const promptTok = Math.max(0, currentTurnMetrics.promptTokens);
                  const cachedTok = turnCached !== null ? Math.min(promptTok, turnCached) : 0;
                  const uncachedTok = Math.max(0, promptTok - cachedTok);
                  const remainingTok = Math.max(0, contextBudgetTokens - promptTok);
                  const ratio = promptTok / contextBudgetTokens;
                  const cachedPct = Math.min(100, (cachedTok / contextBudgetTokens) * 100);
                  const uncachedPct = Math.min(
                    Math.max(0, 100 - cachedPct),
                    (uncachedTok / contextBudgetTokens) * 100,
                  );
                  const uncachedBarColor =
                    ratio >= 0.9 ? "#9E3B49" : ratio >= 0.75 ? "#C27D2C" : "#B08A4E";
                  return (
                    <div className="mt-2.5 border-t border-[#E3D3B3] pt-2 space-y-1.5">
                      <div className="flex items-center justify-between text-[12px]">
                        <span className="text-[#7B674E]">上下文 Token 预算</span>
                        <span
                          className={`font-mono ${
                            ratio >= 0.9
                              ? "font-semibold text-[#9E3B49]"
                              : "text-[#4E3E2E]"
                          }`}
                        >
                          {formatCompactTokens(promptTok)} / {formatCompactTokens(contextBudgetTokens)}{" "}
                          ({Math.round(ratio * 100)}%)
                        </span>
                      </div>
                      <div
                        className="flex h-2 w-full overflow-hidden rounded-full bg-[#E8DCC3]"
                        role="progressbar"
                        aria-valuenow={promptTok}
                        aria-valuemin={0}
                        aria-valuemax={contextBudgetTokens}
                        aria-label="上下文 Token 预算占用"
                      >
                        {cachedPct > 0 && (
                          <div
                            style={{ width: `${cachedPct}%`, backgroundColor: "#3E7C59" }}
                            title={`缓存命中：${cachedTok.toLocaleString()} tok`}
                          />
                        )}
                        {uncachedPct > 0 && (
                          <div
                            style={{ width: `${uncachedPct}%`, backgroundColor: uncachedBarColor }}
                            title={`未缓存提示：${uncachedTok.toLocaleString()} tok`}
                          />
                        )}
                      </div>
                      <div className="flex items-center justify-between text-[11.5px] text-[#7D6A50]">
                        <span className="inline-flex items-center gap-1">
                          <span className="h-1.5 w-1.5 rounded-full bg-[#3E7C59]" />
                          缓存 {turnCached === null ? "未报告" : formatCompactTokens(cachedTok)}
                        </span>
                        <span className="inline-flex items-center gap-1">
                          <span
                            className="h-1.5 w-1.5 rounded-full"
                            style={{ backgroundColor: uncachedBarColor }}
                          />
                          提示 {formatCompactTokens(uncachedTok)}
                        </span>
                        <span>
                          {promptTok > contextBudgetTokens
                            ? `超出 ${formatCompactTokens(promptTok - contextBudgetTokens)}`
                            : `余量 ${formatCompactTokens(remainingTok)}`}
                        </span>
                      </div>
                    </div>
                  );
                })()}
                {sessionLedgerTotals.turns > 1 && (
                  <div className="mt-2 border-t border-[#E3D3B3] pt-2 text-[12px] text-[#6E5B45] space-y-1">
                    <div className="flex justify-between gap-2">
                      <span>本篇累计（{sessionLedgerTotals.turns} 轮）</span>
                      <span className="font-mono">
                        {formatCompactTokens(sessionLedgerTotals.promptTokens)}↑ /{" "}
                        {formatCompactTokens(sessionLedgerTotals.completionTokens)}↓ ·{" "}
                        {formatTurnCost(sessionLedgerTotals.totalCostUsd, typography)}
                      </span>
                    </div>
                    <div className="flex justify-between gap-2 text-[11.5px] text-[#7D6A50]">
                      <span>本篇缓存覆盖</span>
                      <span className="font-mono">
                        {cacheReportedTurns === 0
                          ? `未报告 (0/${totalMetricTurns} 幕)`
                          : `${formatCompactTokens(sessionLedgerTotals.cachedTokens ?? 0)} (${Math.round((sessionLedgerTotals.cacheRatio ?? 0) * 100)}%) · 已上报 ${cacheReportedTurns}/${totalMetricTurns} 幕`}
                      </span>
                    </div>
                  </div>
                )}
                <div className="mt-2 flex items-center justify-between border-t border-[#E3D3B3] pt-2 text-[12px]">
                  <span className="text-[#8E7757]">
                    {currentTurnMetrics.usageEstimated
                      ? "接口未返回 usage，按字符估算"
                      : "来自模型接口真实 usage"}
                  </span>
                  <div className="flex items-center gap-2.5">
                    <button
                      type="button"
                      onClick={() => {
                        setMetricsPopoverOpen(false);
                        onOpenCodex("models", {
                          provider: currentTurnMetrics.provider,
                          model: currentTurnMetrics.model,
                        });
                      }}
                      className="text-[#7A2A34] hover:underline cursor-pointer"
                    >
                      定制单价
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setMetricsPopoverOpen(false);
                        onOpenCodex("typography", null);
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
        );
      })()}
    </div>
  );
});
