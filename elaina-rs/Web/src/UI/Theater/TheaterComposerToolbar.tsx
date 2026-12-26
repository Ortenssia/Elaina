import React, { useEffect, useMemo, useRef, useState } from "react";
import type {
  TheaterModelProfile,
  TheaterSession,
  TheaterTurn,
  TheaterTurnMetrics,
} from "../../Service/theaterApi";
import type { TheaterStageSurfaceTheme } from "../../Sandbox/themeTokens";
import { GrimoireButton } from "../Grimoire/GrimoireControls";
import {
  THEATER_AMBIENT_PRESETS,
  theaterAmbientAudio,
  type TheaterAmbientMode,
  type TheaterAmbientSnapshot,
} from "./theaterAmbientAudio";
import { theaterFoley } from "./theaterFoley";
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
    promptTokens: number;
    completionTokens: number;
    totalCostUsd: number | null;
  };
  sparksStyleHint: string;
  sparksCacheByKey: Record<string, { sparks: string[]; modelUsed?: string }>;
  generatingSparks: boolean;
  generatingSparksKey: string | null;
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
}: TheaterComposerToolbarProps) {
  const [scriptPopoverOpen, setScriptPopoverOpen] = useState(false);
  const [ambientPopoverOpen, setAmbientPopoverOpen] = useState(false);
  const [ambientSnap, setAmbientSnap] = useState<TheaterAmbientSnapshot>(() =>
    theaterAmbientAudio.getSnapshot(),
  );
  const [addingQuickPrompt, setAddingQuickPrompt] = useState(false);
  const [newQpLabel, setNewQpLabel] = useState("");
  const [newQpText, setNewQpText] = useState("");
  const [newQpKind, setNewQpKind] = useState<"ooc" | "send">("ooc");
  const toolbarRootRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => theaterAmbientAudio.subscribe(setAmbientSnap), []);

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
      className="relative flex min-w-0 flex-wrap items-center gap-1.5 sm:flex-nowrap sm:gap-2"
    >
      {/* Settings Button (`设定`) */}
      <div className="relative shrink-0">
        {isModernTavernSurface ? (
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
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
              setScriptPopoverOpen(false);
              setAmbientPopoverOpen(false);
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
          <div className="grimoire-sheet theater-subpanel absolute bottom-full left-0 z-50 mb-2 w-[364px] max-w-[92vw] p-3 text-left text-[11.5px] text-[#2F2418]">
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
                  <span className="text-[10.5px] text-[#9E3B49]">✦</span>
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
                    className={
                      statusDisplayPlacement !== "hidden"
                        ? "text-[#7A2A34] font-medium"
                        : "text-[#8D7B64]"
                    }
                  >
                    {statusDisplayPlacement === "footer"
                      ? "● 页尾"
                      : statusDisplayPlacement === "hidden"
                        ? "○ 隐藏"
                        : "● 自动"}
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
                    onPatchTypography({ inferActionDialogue: !typography.inferActionDialogue });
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
                    onPatchTypography({ showThinkingPanel: !typography.showThinkingPanel });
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
                    onPatchTypography({ showMetricsFooter: !typography.showMetricsFooter });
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
                  onClick={onToggleStreamOutput}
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
                    onPatchTypography({ wheelPageFlip: !typography.wheelPageFlip });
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
                  onOpenCodex("typography", null);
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
                  onOpenCodex(
                    "models",
                    effectiveModel ? { provider: effectiveProvider, model: effectiveModel } : null,
                  );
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
                  onOpenCodex("inspector", null);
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
              setScriptPopoverOpen(false);
              setAmbientPopoverOpen(false);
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
              setScriptPopoverOpen(false);
              setAmbientPopoverOpen(false);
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
          <div className="grimoire-sheet theater-subpanel absolute bottom-full left-0 z-50 mb-2 w-[388px] max-w-[78vw] p-3 text-left text-[11.5px] text-[#2F2418] space-y-2.5">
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
                onClick={onImpersonate}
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
                          onRestoreComposerDraft({ id: Date.now(), text: qp.text });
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
                        onPatchTypography({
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
              <span>脚本 ({scriptShortcuts.length}) ▾</span>
            </button>
          ) : (
            <GrimoireButton
              variant={scriptPopoverOpen ? "seal" : "parchment"}
              size="xs"
              data-testid="composer-script-shortcuts-btn"
              onClick={() => {
                theaterFoley.playClick("soft");
                setToolkitMenuOpen(false);
                setDirectorPopoverOpen(false);
                setMetricsPopoverOpen(false);
                setSparksPopoverOpen(false);
                setAmbientPopoverOpen(false);
                setScriptPopoverOpen((v) => !v);
              }}
              title="卡内助手脚本快捷操作（变量重算/初始化等）"
            >
              <span>脚本 ({scriptShortcuts.length}) ▾</span>
            </GrimoireButton>
          )}

          {scriptPopoverOpen && (
            <div className="grimoire-sheet theater-subpanel absolute bottom-full left-0 z-50 mb-2 w-[260px] max-w-[82vw] p-2.5 text-left">
              <div className="mb-2 flex items-center justify-between border-b border-[#D8C29B] pb-1.5 text-[11.5px] font-semibold text-[#3B2C1D]">
                <span>卡内脚本快捷操作</span>
                <button
                  type="button"
                  onClick={() => setScriptPopoverOpen(false)}
                  className="text-[#7D6A50] hover:text-[#2F2418] cursor-pointer"
                >
                  ✕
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
                    className="grimoire-choice-plate flex w-full items-center justify-between rounded-lg border px-2.5 py-1.5 text-left text-[11.5px] cursor-pointer"
                    title={`触发脚本「${btn.scriptName}」按钮：${btn.buttonName}`}
                  >
                    <span className="truncate font-medium">{btn.buttonName}</span>
                    <span className="ml-2 shrink-0 text-[10px] opacity-65">运行</span>
                  </button>
                ))}
              </div>
              {hasScriptHostWidget && onToggleScriptViewport && (
                <div className="mt-2 border-t border-[#D8C29B]/70 pt-1.5 flex items-center justify-between text-[10.5px]">
                  <span className="opacity-70">调试视口</span>
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      onToggleScriptViewport();
                      setScriptPopoverOpen(false);
                    }}
                    className="font-medium text-[#862D3A] hover:underline cursor-pointer"
                  >
                    {scriptViewportExpanded ? "隐藏脚本视口 ▴" : "展开脚本视口 ▾"}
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
            <span aria-hidden="true" className="text-[9px] text-[#B08A4E]">
              ✦
            </span>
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
              <span
                aria-hidden="true"
                className={`text-[9px] ${sparksPopoverOpen ? "text-[#F2D9A6]" : "text-[#B08A4E]"}`}
              >
                ✦
              </span>
              <span>
                {isViewingHistory ? "本页选项" : "续写灵感"}
                {displayedSparksList.length > 0 ? ` (${displayedSparksList.length})` : ""}
              </span>
            </GrimoireButton>
          )}

          {sparksPopoverOpen && (
            <div className="grimoire-sheet theater-subpanel absolute bottom-full left-0 z-50 mb-2 w-[430px] max-w-[82vw] p-3 text-left">
              <div className="mb-2 flex items-center justify-between gap-2 border-b border-[#D8C29B] pb-1.5 text-[11.5px] font-semibold tracking-[0.06em] text-[#3B2C1D]">
                <div className="flex items-center gap-2 min-w-0">
                  <span style={{ fontFamily: "var(--font-display)" }} className="shrink-0">
                    {isViewingHistory ? "✦ 本页历史选项" : "✦ 续写灵感"}
                  </span>
                  <span className="truncate font-normal text-[10px] tracking-normal text-[#856F52]">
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
                      className="rounded-full border border-[#B08A4E]/60 bg-[#F9F0DD] px-2 py-0.5 text-[10.5px] font-medium text-[#6B4A23] hover:border-[#8E3535] hover:text-[#7D2828] disabled:opacity-50 cursor-pointer"
                    >
                      {generatingSparks ? "构思中…" : "↻ 换一批"}
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => setSparksPopoverOpen(false)}
                    className="text-[#7D6A50] hover:text-[#2F2418] cursor-pointer"
                  >
                    ✕
                  </button>
                </div>
              </div>

              {/* Direction Style Chips (live page only) */}
              {!isViewingHistory && (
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
                          onClick={() => onSelectSparksChip(chip)}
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
              )}

              <div className="flex flex-col gap-1">
                {!isViewingHistory && generatingSparks ? (
                  <div className="space-y-1.5 rounded-[8px] border border-[#DFCFAF]/80 bg-[#FAF4E7]/80 px-3 py-2.5">
                    <div className="text-[11px] text-[#7A5E36]">
                      ✦ 副模型正在构思「{sparksStyleHint}」方向灵感……
                    </div>
                    <div className="h-5 w-[92%] animate-pulse rounded bg-[#EADBC0]/75" />
                    <div className="h-5 w-[84%] animate-pulse rounded bg-[#EADBC0]/65" />
                    <div className="h-5 w-[76%] animate-pulse rounded bg-[#EADBC0]/55" />
                  </div>
                ) : displayedSparksList.length === 0 ? (
                  <div className="rounded-[8px] border border-dashed border-[#D8C29B] bg-[#FAF4E7]/75 px-3 py-3 text-center text-[11.5px] text-[#7D6A50]">
                    {sparksStyleHint === "综合"
                      ? "当前幕尚未附带选项，点击右上角「↻ 换一批」由副模型结合近文即时构思。"
                      : `暂无「${sparksStyleHint}」方向灵感，点击右上角「↻ 换一批」重试生成。`}
                  </div>
                ) : (
                  displayedSparksList.map((spark, idx) => {
                    const isExpanding = !isViewingHistory && expandingSparkIdx === idx;
                    return (
                      <div key={`pop-spark-${idx}-${spark}`} className="flex items-center gap-1">
                        <button
                          type="button"
                          onClick={() => {
                            theaterFoley.playClick("soft");
                            onRestoreComposerDraft({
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
                        {!isViewingHistory && (
                          <>
                            <button
                              type="button"
                              disabled={sending || impersonating || expandingSparkIdx !== null}
                              onClick={() => onExpandSpark(spark, idx)}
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
                                onSend(spark);
                              }}
                              title="不经修改直接作为本轮行动发送"
                              className="shrink-0 rounded border border-[#9E3B49]/45 bg-[#F8E9E4]/90 px-1.5 py-1 text-[10.5px] font-medium text-[#862D3A] hover:bg-[#9E3B49] hover:text-[#FDF8EE] disabled:opacity-45 cursor-pointer"
                            >
                              直发
                            </button>
                          </>
                        )}
                      </div>
                    );
                  })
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
            <span aria-hidden="true" className="text-[10px]">
              ♪
            </span>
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
          <div className="grimoire-sheet theater-subpanel absolute bottom-full left-0 z-50 mb-2 w-[288px] max-w-[88vw] p-3 text-left text-[11.5px] text-[#2F2418] space-y-2.5">
            <div className="flex items-center justify-between border-b border-[#D8C29B] pb-1.5">
              <span
                style={{ fontFamily: "var(--font-display)" }}
                className="text-[12px] font-semibold tracking-[0.06em] text-[#3B2C1D]"
              >
                ♪ 环境声景
              </span>
              <button
                type="button"
                onClick={() => setAmbientPopoverOpen(false)}
                className="text-[11px] text-[#7D6A50] hover:text-[#2F2418] cursor-pointer"
              >
                ✕
              </button>
            </div>

            <div className="flex items-center justify-between gap-2">
              <span className="text-[11px] text-[#4E3E2E]">启用环境声景铺底</span>
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  const next = !ambientSnap.enabled;
                  theaterAmbientAudio.setEnabled(next);
                  if (next) theaterAmbientAudio.unlockFromUserGesture();
                }}
                className={`rounded-full border px-2.5 py-0.5 text-[10.5px] font-medium transition-colors cursor-pointer ${
                  ambientSnap.enabled
                    ? "border-[#8A2E3A]/60 bg-[#F6E4DE] text-[#7A2A34]"
                    : "border-[#D5C09B] bg-[#FBF6EA] text-[#7D6A50]"
                }`}
              >
                {ambientSnap.enabled ? "● 已开启" : "○ 已关闭"}
              </button>
            </div>

            <div className="space-y-1">
              <div className="flex items-center justify-between text-[10.5px] text-[#7B674E]">
                <span>氛围模式</span>
                {ambientSnap.mode === "auto" && (
                  <span className="text-[10px] text-[#8E6A3A]">
                    当前跟随：
                    {THEATER_AMBIENT_PRESETS.find((p) => p.id === ambientSnap.resolvedPreset)
                      ?.label ?? ambientSnap.resolvedPreset}
                  </span>
                )}
              </div>
              <div className="grid grid-cols-3 gap-1">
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
                      className={`rounded-md border px-1.5 py-1 text-[10.5px] transition-colors cursor-pointer truncate ${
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
              <div className="flex items-center justify-between text-[10.5px] text-[#7B674E]">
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
              className="grimoire-ledger-row flex w-full items-center justify-between border-t border-[#E3D3B3] px-1 pt-2 pb-0.5 text-[11px] cursor-pointer"
              title="当角色卡自带背景音乐时，一键静默内置环境声景以避免叠加"
            >
              <span>卡内 BGM 互斥静音</span>
              <span
                className={
                  ambientSnap.mutedForCardBgm ? "font-medium text-[#8A2E3A]" : "text-[#8D7B64]"
                }
              >
                {ambientSnap.mutedForCardBgm ? "● 已静音" : "○ 未静音"}
              </span>
            </button>

            {(ambientSnap.ducked || ambientSnap.awaitingGesture) && (
              <div className="text-[10px] text-[#856F52]">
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
            <span>多角色配音</span>
            <span
              aria-hidden="true"
              className={`h-1.5 w-1.5 rounded-full ${
                multiSpeakerEnabled ? "bg-[#F5E0B5]" : "bg-[#B8A587]/65"
              }`}
            />
          </GrimoireButton>
        ))}

      {typography.showMetricsFooter && currentTurnMetrics && (
        <div className="relative min-w-0">
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
              setToolkitMenuOpen(false);
              setDirectorPopoverOpen(false);
              setScriptPopoverOpen(false);
              setAmbientPopoverOpen(false);
              setSparksPopoverOpen(false);
              setMetricsPopoverOpen((v) => !v);
            }}
            title="点击查看本轮与整篇 Token / 缓存 / 速率 / 费用账簿"
            style={{ fontVariantNumeric: "tabular-nums" }}
            className={`flex items-center gap-1.5 truncate font-sans tabular-nums text-[11px] transition-colors cursor-pointer ${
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
            {currentTurnMetrics.cachedTokens > 0 && (
              <span
                className={
                  isDarkResolvedSurface
                    ? "font-medium text-[#6EE7B7]"
                    : isModernTavernSurface || activeStageTheme === "vellum"
                      ? "font-medium text-[#166534]"
                      : "font-medium text-[#244B37]"
                }
              >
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
            <div className="theater-subpanel absolute bottom-full left-0 z-50 mb-2 w-[300px] rounded-[10px] border border-[#C8B289] bg-[#FBF6EA] p-3 text-left text-[11.5px] text-[#2F2418] shadow-[0_12px_32px_rgba(68,50,30,0.24)]">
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
              {typeof contextBudgetTokens === "number" && contextBudgetTokens > 0 && (() => {
                const promptTok = Math.max(0, currentTurnMetrics.promptTokens);
                const cachedTok = Math.min(promptTok, Math.max(0, currentTurnMetrics.cachedTokens));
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
                  <div className="mt-2 border-t border-[#E3D3B3] pt-2 space-y-1">
                    <div className="flex items-center justify-between text-[10.5px]">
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
                    <div className="flex items-center justify-between text-[10px] text-[#7D6A50]">
                      <span className="inline-flex items-center gap-1">
                        <span className="h-1.5 w-1.5 rounded-full bg-[#3E7C59]" />
                        缓存 {formatCompactTokens(cachedTok)}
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
      )}
    </div>
  );
});
