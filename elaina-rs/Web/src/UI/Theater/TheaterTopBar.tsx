import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { elainaLineartFace } from "../../assets/grimoireAssets";
import {
  findMatchingModelProfile,
  isSPresetOutputActive,
  isSPresetRequestActive,
  type TheaterCharacterCard,
  type TheaterModelProfile,
  type TheaterPreset,
  type TheaterRenderMode,
  type TheaterSession,
} from "../../Service/theaterApi";
import type { CardAccentPalette, TheaterStageSurfaceTheme } from "../../Sandbox/themeTokens";
import { BUILTIN_FOLEY_PROFILES, theaterFoley } from "./theaterFoley";
import { theaterMemoryStore, useTheaterMemoryStore } from "./stores/theaterMemoryStore";
import type { TheaterTypographyConfig } from "./theaterTypography";
import { formatShortModelName, TheaterVendorLogo } from "./TheaterVendorLogo";
import type { CodexSection } from "./TheaterCodexView";
import { Select } from "../ui/select";
import { SyncArrowsIcon } from "./overlays/TheaterSyncModal";
import { TheaterPopoverSurface } from "./components/TheaterPopoverSurface";
import type { TheaterPcPeerStatus } from "./stores";
import {
  ChevronDownIcon,
  SettingsIcon,
  SlidersIcon,
  SparklesIcon,
} from "./TheaterIcons";

export interface TheaterTopBarProps {
  activeSession: TheaterSession | null;
  activeCard: TheaterCharacterCard | null;
  activePreset: TheaterPreset | null;
  sessionsCount: number;
  cardGalleryCount: number;
  storyNodesCount: number;
  totalPages: number;
  effectiveRenderPipeline: "grimoire" | "tavern_compat";
  activeStageTheme: TheaterStageSurfaceTheme;
  cardAccentPalette: CardAccentPalette;
  isModernTavernSurface: boolean;
  isDarkResolvedSurface: boolean;
  effectiveProvider: string;
  effectiveModel: string;
  isCustomModelOverride: boolean;
  activeModelProfile: TheaterModelProfile | null;
  modelProfiles?: TheaterModelProfile[];
  globalReasonModel?: string | null;
  theaterDefaultProvider?: string | null;
  hasDedicatedTheaterDefault?: boolean;
  availableModelGroups: Array<{ provider: string; models: string[] }>;
  typography: TheaterTypographyConfig;
  cardRenderModePref: TheaterRenderMode;
  autoDetectedTavernFrontend: boolean;
  presetHasHtmlSkinRegexes: boolean;
  effectiveHidePresetHtmlSkins: boolean;
  tavernShowLeftFolio: boolean;
  tavernStreamMode: boolean;
  effectiveStatusDockOpen: boolean;
  modelMenuOpen: boolean;
  setModelMenuOpen: React.Dispatch<React.SetStateAction<boolean>>;
  viewMenuOpen: boolean;
  setViewMenuOpen: React.Dispatch<React.SetStateAction<boolean>>;
  drawerOpen: boolean;
  consciousnessOpen: boolean;
  consciousnessEnabled: boolean;
  notesOpen: boolean;
  galleryOpen: boolean;
  codexOpen: boolean;
  spresetCodexOpen?: boolean;
  workshopOpen: boolean;
  backlogOpen: boolean;
  presetTuningOpen: boolean;
  shortcutsHelpOpen: boolean;
  syncOpen: boolean;
  isWindowMaximized: boolean;
  zenMode?: boolean;
  isMobileRuntime?: boolean;
  isCompactViewport?: boolean;
  pcPeerStatus?: TheaterPcPeerStatus;
  pcRemoteTtsReady?: boolean;
  archiveRecommended: boolean;
  hasSessionNotesIndicator: boolean;
  personaAnalyzerRunning?: boolean;
  onToggleMaximizeWindow: () => void;
  onToggleZenMode?: () => void;
  onSelectSessionModel: (provider: string | null, model: string | null) => void;
  onSetTheaterDefaultModel?: (provider: string, model: string) => void;
  onOpenCodexModelConfig: (provider: string, model: string) => void;
  onSetCardRenderMode: (mode: TheaterRenderMode) => void;
  onSetCardStageTheme: (theme: TheaterStageSurfaceTheme) => void;
  onSetPresetHtmlSkinMode: (mode: "hide" | "show") => void;
  onPatchTypography: (patch: Partial<TheaterTypographyConfig>) => void;
  onAdjustFontSize: (delta: number | "reset") => void;
  onToggleTavernShowLeftFolio: () => void;
  onToggleTavernStreamMode: () => void;
  onToggleStatusDock: () => void;
  onOpenPresetTuning: () => void;
  onOpenSPresetCodex: () => void;
  onToggleDrawer: () => void;
  onToggleConsciousness: () => void;
  onToggleNotes: () => void;
  onToggleGallery: () => void;
  onToggleCodex: (section: CodexSection) => void;
  onToggleWorkshop: () => void;
  onToggleBacklog: () => void;
  onToggleSync: () => void;
  onToggleShortcutsHelp: () => void;
  onCloseComposerPopovers?: () => void;
  onCloseWindow: () => void;
  onShowNotice: (msg: string) => void;
}

/**
 * Top bar header for `《妮可冒险谭》`:
 * Model switcher stamp, View / Stage Theme / Foley / Stream popover, Preset Tuning / SPreset pills,
 * and right-hand drawers (`目录`, `图库`, keyboard-accessible `更多` menu in `tavern_compat`, or full marginalia in `grimoire`).
 */
export const TheaterTopBar = React.memo(function TheaterTopBar({
  activeSession,
  activeCard,
  activePreset,
  sessionsCount,
  cardGalleryCount,
  storyNodesCount,
  totalPages,
  effectiveRenderPipeline,
  activeStageTheme,
  cardAccentPalette,
  isModernTavernSurface,
  isDarkResolvedSurface,
  effectiveProvider,
  effectiveModel,
  isCustomModelOverride,
  activeModelProfile,
  modelProfiles,
  globalReasonModel,
  theaterDefaultProvider,
  hasDedicatedTheaterDefault = false,
  availableModelGroups,
  typography,
  cardRenderModePref,
  autoDetectedTavernFrontend,
  presetHasHtmlSkinRegexes,
  effectiveHidePresetHtmlSkins,
  tavernShowLeftFolio,
  tavernStreamMode,
  effectiveStatusDockOpen,
  modelMenuOpen,
  setModelMenuOpen,
  viewMenuOpen,
  setViewMenuOpen,
  drawerOpen,
  consciousnessOpen,
  consciousnessEnabled,
  notesOpen,
  galleryOpen,
  codexOpen,
  spresetCodexOpen = false,
  workshopOpen,
  backlogOpen,
  presetTuningOpen,
  shortcutsHelpOpen,
  syncOpen,
  isWindowMaximized,
  zenMode = false,
  isMobileRuntime = false,
  isCompactViewport = false,
  pcPeerStatus = "unpaired",
  pcRemoteTtsReady = false,
  archiveRecommended,
  hasSessionNotesIndicator,
  personaAnalyzerRunning = false,
  onToggleMaximizeWindow,
  onToggleZenMode,
  onSelectSessionModel,
  onSetTheaterDefaultModel,
  onOpenCodexModelConfig,
  onSetCardRenderMode,
  onSetCardStageTheme,
  onSetPresetHtmlSkinMode,
  onPatchTypography,
  onAdjustFontSize,
  onToggleTavernShowLeftFolio,
  onToggleTavernStreamMode,
  onToggleStatusDock,
  onOpenPresetTuning,
  onOpenSPresetCodex,
  onToggleDrawer,
  onToggleConsciousness,
  onToggleNotes,
  onToggleGallery,
  onToggleCodex,
  onToggleWorkshop,
  onToggleBacklog,
  onToggleSync,
  onToggleShortcutsHelp,
  onCloseComposerPopovers,
  onCloseWindow,
  onShowNotice,
}: TheaterTopBarProps) {
  const [manualModelDraft, setManualModelDraft] = useState("");
  const [manualProviderDraft, setManualProviderDraft] = useState("");
  const [mobileMenuOpen, setMobileMenuOpen] = useState(false);
  const mobileMenuRef = useRef<HTMLDivElement | null>(null);
  const modelMenuRef = useRef<HTMLDivElement | null>(null);
  const viewMenuRef = useRef<HTMLDivElement | null>(null);
  const isCompactBar = Boolean(isCompactViewport || isMobileRuntime);
  const customProviderOptions = useMemo(() => {
    const seen = new Set<string>();
    const opts: Array<{ value: string; label: string }> = [];
    const push = (provider: string | undefined | null) => {
      const trimmed = (provider ?? "").trim();
      if (!trimmed || seen.has(trimmed)) return;
      seen.add(trimmed);
      opts.push({ value: trimmed, label: trimmed });
    };
    for (const group of availableModelGroups) {
      push(group.provider);
    }
    push(effectiveProvider);
    push(manualProviderDraft);
    return opts;
  }, [availableModelGroups, effectiveProvider, manualProviderDraft]);
  const resolvedManualProvider =
    manualProviderDraft || effectiveProvider || availableModelGroups[0]?.provider || "";
  const handleApplyManualModel = useCallback(() => {
    const trimmed = manualModelDraft.trim();
    if (!trimmed) return;
    onSelectSessionModel(resolvedManualProvider || null, trimmed);
  }, [manualModelDraft, onSelectSessionModel, resolvedManualProvider]);
  const handleSetManualModelDefault = useCallback(() => {
    const trimmed = manualModelDraft.trim();
    if (!trimmed || !onSetTheaterDefaultModel) return;
    onSetTheaterDefaultModel(resolvedManualProvider, trimmed);
  }, [manualModelDraft, onSetTheaterDefaultModel, resolvedManualProvider]);
  const personaAnalyzerCancelling = useTheaterMemoryStore(
    (s) => s.personaAnalyzerCancelling,
  );
  const consciousnessState: "off" | "on" | "running" = personaAnalyzerRunning
    ? "running"
    : consciousnessEnabled
      ? "on"
      : "off";

  useEffect(() => {
    if (!mobileMenuOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (mobileMenuRef.current && mobileMenuRef.current.contains(e.target as Node)) return;
      setMobileMenuOpen(false);
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        e.stopImmediatePropagation();
        setMobileMenuOpen(false);
      }
    };
    document.addEventListener("mousedown", onPointerDown, true);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      document.removeEventListener("mousedown", onPointerDown, true);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [mobileMenuOpen]);

  useEffect(() => {
    if (!modelMenuOpen && !viewMenuOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      const target = e.target as Node;
      const targetEl = target instanceof Element ? target : target.parentElement;
      if (targetEl?.closest("[data-radix-popper-content-wrapper], [role='listbox']")) {
        return;
      }
      if (modelMenuOpen && !(modelMenuRef.current && modelMenuRef.current.contains(target))) {
        setModelMenuOpen(false);
      }
      if (viewMenuOpen && !(viewMenuRef.current && viewMenuRef.current.contains(target))) {
        setViewMenuOpen(false);
      }
    };
    document.addEventListener("mousedown", onPointerDown, true);
    return () => {
      document.removeEventListener("mousedown", onPointerDown, true);
    };
  }, [modelMenuOpen, viewMenuOpen, setModelMenuOpen, setViewMenuOpen]);

  const handleMinimizeWindow = useCallback(async () => {
    theaterFoley.playClick("soft");
    try {
      await getCurrentWindow().minimize();
    } catch {
      // ignore in non-Tauri preview
    }
  }, []);

  return (
    <header
      data-tauri-drag-region={isCompactBar ? undefined : true}
      data-compact-bar={isCompactBar ? "1" : "0"}
      onDoubleClick={(e) => {
        if (isCompactBar) return;
        const target = e.target as HTMLElement | null;
        if (target?.closest("[data-no-drag], button, input, select, a")) return;
        onToggleMaximizeWindow();
      }}
      className={`relative z-[60] flex shrink-0 items-center justify-between border-b select-none gap-1.5 sm:gap-2 ${
        isCompactBar
          ? "min-h-[48px] px-1 pb-1 cursor-default"
          : isWindowMaximized
            ? "px-2 pt-1 pb-1 cursor-move"
            : "px-3 pt-2 pb-1.5 cursor-move"
      } ${isModernTavernSurface ? "" : "border-[#C5A265]/26"}`}
      style={{
        ...(isModernTavernSurface
          ? { borderColor: "var(--card-border, rgba(148, 163, 184, 0.24))" }
          : {}),
        ...(isMobileRuntime ? { paddingTop: "env(safe-area-inset-top, 0px)" } : {}),
      }}
    >
      <div
        className="flex flex-1 items-center gap-1.5 min-w-0"
        data-tauri-drag-region={isCompactBar ? undefined : true}
      >
        {isCompactBar ? (
          <>
            <button
              type="button"
              data-no-drag
              onClick={() => {
                theaterFoley.playDrawerRustle();
                setMobileMenuOpen(false);
                onToggleDrawer();
              }}
              className={`theater-marginalia-btn shrink-0 px-1.5 py-1 text-[13px] ${
                drawerOpen ? "active" : ""
              }`}
            >
              <span>目录</span>
            </button>
            <span
              className={`min-w-0 truncate text-[13.5px] font-semibold tracking-[0.02em] ${
                isDarkResolvedSurface
                  ? "text-[#F3F4F6]"
                  : isModernTavernSurface
                    ? "text-[#1F2328]"
                    : "text-[#2B231E]"
              }`}
              title={activeCard?.name || "《妮可冒险谭》"}
            >
              {activeCard?.name || "《妮可冒险谭》"}
            </span>
          </>
        ) : (
          <>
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
              style={{ fontFamily: "var(--font-display)" }}
              className={
                isModernTavernSurface
                  ? `text-[16px] leading-tight font-semibold tracking-[0.04em] shrink-0 max-[1240px]:hidden ${
                      isDarkResolvedSurface ? "text-[#F3F4F6]" : "text-[#1F2328]"
                    }`
                  : "text-[16.5px] leading-tight font-semibold tracking-[0.08em] text-[#2B231E] shrink-0 max-[1240px]:hidden"
              }
            >
              《妮可冒险谭》
            </h1>
          </>
        )}

        {/* Quiet Clickable Model Switcher Stamp with Optional Vendor Logo */}
        {activeSession && (
          <div ref={modelMenuRef} className="relative flex min-w-0 shrink items-center" data-no-drag>
            {!isCompactBar && (
              <span
                className={`mr-2 h-3.5 w-px shrink-0 max-[1240px]:hidden ${
                  isModernTavernSurface ? "bg-current opacity-15" : "bg-[#C5A265]/40"
                }`}
                aria-hidden="true"
              />
            )}
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                setViewMenuOpen(false);
                setMobileMenuOpen(false);
                onCloseComposerPopovers?.();
                setModelMenuOpen((v) => !v);
                setManualProviderDraft(
                  effectiveProvider || availableModelGroups[0]?.provider || "",
                );
                setManualModelDraft(effectiveModel || "");
              }}
              title={`当前模型：${effectiveProvider || "默认"} / ${effectiveModel || "未配置"}（点击切换本篇模型）`}
              className={
                isModernTavernSurface
                  ? `theater-modern-pill h-7 min-w-0 max-w-full !py-0 ${
                      isCompactBar ? "!px-2 !text-[12px]" : "!px-2.5 !text-[12.5px]"
                    } ${modelMenuOpen || isCustomModelOverride ? "is-active" : ""}`
                  : `inline-flex h-7 min-w-0 max-w-full items-center gap-1.5 rounded-full border ${
                      isCompactBar ? "px-2 text-[12px]" : "px-2.5 text-[12.5px]"
                    } font-sans font-medium leading-tight transition-colors cursor-pointer ${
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
              <span
                className={
                  isCompactBar
                    ? "min-w-0 max-w-[84px] truncate text-[12px]"
                    : "min-w-0 max-w-[165px] max-[1380px]:max-w-[128px] max-[1120px]:max-w-[92px] truncate text-[12.5px]"
                }
              >
                {activeModelProfile?.displayName || formatShortModelName(effectiveModel)}
              </span>
              {activeModelProfile && (
                <span
                  className="h-1.5 w-1.5 rounded-full bg-[#B08A4E]"
                  title="已启用本模型专属配置"
                />
              )}
              <ChevronDownIcon className="h-3.5 w-3.5 shrink-0 opacity-75" />
            </button>

            {modelMenuOpen && (
              <TheaterPopoverSurface
                placement="bottom"
                widthClassName={isCompactBar ? "w-[min(376px,calc(100vw-16px))]" : "w-[368px]"}
                maxHeightClassName={isCompactBar ? "max-h-[76dvh]" : "max-h-[min(78vh,600px)]"}
                bodyClassName="p-3"
                className={
                  isCompactBar
                    ? "theater-subpanel !fixed !left-2 !right-2 !top-[calc(env(safe-area-inset-top,0px)+54px)] !mt-0 mx-auto"
                    : "theater-subpanel !left-2.5 !mt-1.5"
                }
                title="本篇推理模型"
                headerExtra={
                  effectiveModel ? (
                    <button
                      type="button"
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        setModelMenuOpen(false);
                        onOpenCodexModelConfig(effectiveProvider, effectiveModel);
                      }}
                      className="inline-flex items-center gap-1 rounded-md border border-[var(--th-border-strong,#D4BD95)] bg-[var(--th-bg-subtle,#FAF2E2)] px-2 py-0.5 text-[12px] text-[var(--th-ink-secondary,#6B5233)] hover:border-[var(--th-accent,#A88652)] hover:text-[var(--th-ink-primary,#2B231E)] cursor-pointer"
                      title="为当前模型单独设置 max_tokens / 温度 / 协议兼容 / 单价"
                    >
                      <SettingsIcon className="h-3.5 w-3.5" />
                      <span>专属配置</span>
                    </button>
                  ) : undefined
                }
                onClose={() => setModelMenuOpen(false)}
                closeAriaLabel="关闭模型切换菜单"
              >

                <button
                  type="button"
                  onClick={() => onSelectSessionModel(null, null)}
                  className={`mb-2 flex w-full items-center justify-between gap-2 rounded-[7px] border px-2.5 py-1.5 text-left text-[12.5px] cursor-pointer ${
                    !isCustomModelOverride
                      ? "border-[#9C3B3B] bg-[#F4E3D7]/70 font-medium text-[#7D2828]"
                      : "border-[#E4D6BA] bg-[#FFFDF8] text-[#4C3B28] hover:border-[#C5AE86]"
                  }`}
                >
                  <span className="flex min-w-0 items-center gap-1.5">
                    <SparklesIcon className="h-3.5 w-3.5 shrink-0 opacity-80" />
                    <span className="truncate">
                      跟随剧场默认（{formatShortModelName(globalReasonModel)}）
                    </span>
                  </span>
                  <span className="shrink-0 rounded bg-[#ECE1CB] px-1.5 py-0.5 text-[10.5px] font-normal text-[#6C583E]">
                    {hasDedicatedTheaterDefault ? "剧场专属" : "沿用全局"}
                  </span>
                </button>

                <div className="max-h-[228px] space-y-2 overflow-y-auto pr-0.5">
                  {availableModelGroups.map((group) => (
                    <div key={group.provider}>
                      <div className="mb-1 px-1 text-[11.5px] font-medium uppercase tracking-wider text-[#8C7554]">
                        {group.provider}
                      </div>
                      <div className="space-y-1">
                        {group.models.map((m) => {
                          const selected =
                            isCustomModelOverride &&
                            activeSession.providerOverride === group.provider &&
                            activeSession.modelOverride === m;
                          const isCurrentTheaterDefault =
                            hasDedicatedTheaterDefault &&
                            (theaterDefaultProvider ?? "") === group.provider &&
                            (globalReasonModel ?? "") === m;
                          return (
                            <div
                              key={`${group.provider}:${m}`}
                              className={`group flex w-full items-center gap-1 rounded-[6px] border pr-1 transition-colors ${
                                selected
                                  ? "border-[#9C3B3B] bg-[#F4E3D7]/75 font-semibold text-[#7D2828]"
                                  : "border-transparent bg-[#FFFDF8] text-[#3B2E22] hover:border-[#D6C3A0]"
                              }`}
                            >
                              <button
                                type="button"
                                onClick={() => onSelectSessionModel(group.provider, m)}
                                className="flex min-w-0 flex-1 items-center gap-1.5 px-2.5 py-1.5 text-left font-mono text-[12px] cursor-pointer"
                                title={`仅本篇切换为 ${group.provider} / ${m}`}
                              >
                                {typography.showModelLogo && (
                                  <TheaterVendorLogo
                                    provider={group.provider}
                                    model={m}
                                    vendorOverride={
                                      findMatchingModelProfile(modelProfiles, group.provider, m)
                                        ?.vendorLogo
                                    }
                                  />
                                )}
                                <span className="truncate">{m}</span>
                              </button>
                              {isCurrentTheaterDefault ? (
                                <span className="shrink-0 rounded bg-[#E6D9C0] px-1.5 py-0.5 text-[10.5px] font-medium text-[#6C5233]">
                                  默认
                                </span>
                              ) : onSetTheaterDefaultModel ? (
                                <button
                                  type="button"
                                  onClick={(e) => {
                                    e.stopPropagation();
                                    onSetTheaterDefaultModel(group.provider, m);
                                  }}
                                  title={`将 ${group.provider} / ${m} 设为《妮可冒险谭》默认主模型（不影响桌宠与副模型）`}
                                  className="shrink-0 rounded px-1.5 py-0.5 text-[11px] font-sans font-normal text-[#876F4F] opacity-65 transition hover:bg-[#EFE2C6] hover:text-[#2F2418] hover:opacity-100 group-hover:opacity-100 cursor-pointer"
                                >
                                  设默认
                                </button>
                              ) : null}
                            </div>
                          );
                        })}
                      </div>
                    </div>
                  ))}
                </div>

                {/* Manual model ID entry for relay/custom models */}
                <div className="mt-2.5 border-t border-[#E3D3B3] pt-2">
                  <div className="mb-1 text-[12px] text-[#7D6A50]">自定义指定模型 ID</div>
                  <div className="flex items-center gap-1.5">
                    {customProviderOptions.length > 0 && (
                      <Select
                        tone="auto"
                        size="xs"
                        aria-label="自定义模型服务商"
                        title="选择该自定义模型所属的服务商"
                        value={resolvedManualProvider}
                        onChange={(val) => setManualProviderDraft(val)}
                        options={customProviderOptions}
                        className="w-[96px] shrink-0 font-mono"
                      />
                    )}
                    <input
                      className="min-w-0 flex-1 rounded-[6px] border border-[#D4C2A2] bg-[#FFFDF8] px-2 py-1.5 font-mono text-[12px] text-[#2F2418] focus:border-[#9E3C3C] focus:outline-none"
                      placeholder="如 deepseek-chat / claude-sonnet-4"
                      value={manualModelDraft}
                      onChange={(e) => setManualModelDraft(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key !== "Enter") return;
                        if (e.nativeEvent.isComposing || e.keyCode === 229) return;
                        e.preventDefault();
                        handleApplyManualModel();
                      }}
                    />
                    <button
                      type="button"
                      disabled={!manualModelDraft.trim()}
                      onClick={handleApplyManualModel}
                      title="仅应用到当前篇章"
                      className="shrink-0 rounded-[6px] border border-[#8E3535] bg-[#8E3535] px-2.5 py-1.5 text-[12px] font-medium text-[#FDF8EE] disabled:opacity-45 cursor-pointer"
                    >
                      本篇
                    </button>
                    {onSetTheaterDefaultModel && (
                      <button
                        type="button"
                        disabled={!manualModelDraft.trim()}
                        onClick={handleSetManualModelDefault}
                        title="设为《妮可冒险谭》默认主模型（不影响桌宠与副模型）"
                        className="shrink-0 rounded-[6px] border border-[#C9AE82] bg-[#FAF2E2] px-2 py-1.5 text-[12px] font-medium text-[#6B5233] hover:border-[#A88652] hover:text-[#2B231E] disabled:opacity-45 cursor-pointer"
                      >
                        设默认
                      </button>
                    )}
                  </div>
                </div>
              </TheaterPopoverSurface>
            )}
          </div>
        )}

        {/* Consolidated Per-Card View Popover (`视图 ▾`: Pipeline / Stage Theme / Preset Skin / HUD Wing) */}
        {activeSession && activeCard && (
          <div ref={viewMenuRef} className="relative flex shrink-0 items-center gap-1.5" data-no-drag>
            {!isCompactBar && (
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  setModelMenuOpen(false);
                  setMobileMenuOpen(false);
                  onCloseComposerPopovers?.();
                  setViewMenuOpen((v) => !v);
                }}
                aria-expanded={viewMenuOpen}
                title={`当前视图：${effectiveRenderPipeline === "tavern_compat" ? "酒馆原版" : "书卷视图"} · 舞台底色：${activeStageTheme === "adaptive" ? "自适应（随卡变色）" : activeStageTheme === "nocturne" ? "暮夜墨卷" : activeStageTheme === "vellum" ? "素白画纸" : "羊皮纸"}（点击调整渲染模式、底色、预设皮肤与右侧翼栏）`}
                className={
                  isModernTavernSurface
                    ? `theater-modern-pill h-7 !py-0 !px-2.5 !text-[12.5px] ${viewMenuOpen ? "is-active" : ""}`
                    : `inline-flex h-7 items-center gap-1.5 rounded-full border px-2.5 font-sans text-[12.5px] font-medium leading-tight transition-colors cursor-pointer ${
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
                  <span className="max-[1380px]:hidden">视图 · </span>
                  {effectiveRenderPipeline === "tavern_compat" ? "原版" : "书卷"}
                </span>
                {effectiveStatusDockOpen && (
                  <span
                    className="h-1.5 w-1.5 rounded-full bg-[#9E3B49]"
                    title="右侧状态翼栏已开启"
                  />
                )}
                <ChevronDownIcon className="h-3.5 w-3.5 shrink-0 opacity-75" />
              </button>
            )}

            {viewMenuOpen && (
              <TheaterPopoverSurface
                placement="bottom"
                widthClassName={isCompactBar ? "w-[min(360px,calc(100vw-16px))]" : "w-[304px]"}
                maxHeightClassName={isCompactBar ? "max-h-[78dvh]" : "max-h-[min(78vh,620px)]"}
                bodyClassName="p-3"
                className={
                  isCompactBar
                    ? "theater-subpanel !fixed !left-2 !right-2 !top-[calc(env(safe-area-inset-top,0px)+54px)] !mt-0 mx-auto"
                    : "theater-subpanel !mt-1.5"
                }
                title="舞台与视觉偏好"
                onClose={() => setViewMenuOpen(false)}
                closeAriaLabel="关闭视图偏好菜单"
              >

                {/* 1. Render Pipeline */}
                <div className="mb-3">
                  <div className="mb-1.5 flex items-center justify-between text-[12px] text-[#7D6A50]">
                    <span>渲染管线（按本卡记住）</span>
                    <span className="text-[11.5px]">
                      {cardRenderModePref === "auto"
                        ? `自动·${autoDetectedTavernFrontend ? "原版" : "书卷"}`
                        : "已固定"}
                    </span>
                  </div>
                  <div
                    role="group"
                    aria-label="渲染模式切换"
                    className="grid grid-cols-3 gap-1 rounded-[8px] border border-[#DFCEA9] bg-[#F4EAD6]/70 p-0.5 text-[12px]"
                  >
                    <button
                      type="button"
                      aria-pressed={cardRenderModePref === "grimoire"}
                      onClick={() => onSetCardRenderMode("grimoire")}
                      title={
                        cardRenderModePref === "auto" &&
                        effectiveRenderPipeline === "grimoire"
                          ? "当前由自动模式启用书卷视图（点击固定为书卷视图）"
                          : "固定使用书卷视图"
                      }
                      className={`inline-flex items-center justify-center gap-1 rounded-[6px] py-1 transition-colors cursor-pointer ${
                        cardRenderModePref === "grimoire"
                          ? "bg-[#9E3B49] font-medium text-[#FDF8EE] shadow-xs"
                          : cardRenderModePref === "auto" &&
                              effectiveRenderPipeline === "grimoire"
                            ? "font-medium text-[#4B3A29] hover:text-[#2B231E]"
                            : "text-[#6D5B47] hover:text-[#2B231E]"
                      }`}
                    >
                      {cardRenderModePref === "auto" &&
                        effectiveRenderPipeline === "grimoire" && (
                          <span
                            aria-hidden="true"
                            className="h-1.5 w-1.5 shrink-0 rounded-full bg-[#9E3B49]/75"
                          />
                        )}
                      <span>书卷视图</span>
                    </button>
                    <button
                      type="button"
                      aria-pressed={cardRenderModePref === "tavern_compat"}
                      onClick={() => onSetCardRenderMode("tavern_compat")}
                      title={
                        cardRenderModePref === "auto" &&
                        effectiveRenderPipeline === "tavern_compat"
                          ? "当前由自动模式启用酒馆原版（点击固定为酒馆原版）"
                          : "固定使用酒馆原版"
                      }
                      className={`inline-flex items-center justify-center gap-1 rounded-[6px] py-1 transition-colors cursor-pointer ${
                        cardRenderModePref === "tavern_compat"
                          ? "bg-[#38487E] font-medium text-[#FDF8EE] shadow-xs"
                          : cardRenderModePref === "auto" &&
                              effectiveRenderPipeline === "tavern_compat"
                            ? "font-medium text-[#4B3A29] hover:text-[#2B231E]"
                            : "text-[#6D5B47] hover:text-[#2B231E]"
                      }`}
                    >
                      {cardRenderModePref === "auto" &&
                        effectiveRenderPipeline === "tavern_compat" && (
                          <span
                            aria-hidden="true"
                            className="h-1.5 w-1.5 shrink-0 rounded-full bg-[#38487E]/75"
                          />
                        )}
                      <span>酒馆原版</span>
                    </button>
                    <button
                      type="button"
                      aria-pressed={cardRenderModePref === "auto"}
                      onClick={() => onSetCardRenderMode("auto")}
                      className={`rounded-[6px] py-1 transition-colors cursor-pointer ${
                        cardRenderModePref === "auto"
                          ? isDarkResolvedSurface
                            ? "bg-[#9E3B49] font-medium text-[#FDF8EE] shadow-xs"
                            : "bg-[#3B2E24] font-medium text-[#FBF5E8] shadow-xs"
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
                  <div className="mb-1.5 text-[12px] text-[#7D6A50]">
                    舞台底色（同步 --SmartTheme）
                  </div>
                  <div
                    role="group"
                    aria-label="舞台底色切换"
                    className="grid grid-cols-2 gap-1 rounded-[8px] border border-[#DFCEA9] bg-[#F4EAD6]/70 p-0.5 text-[12px]"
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
                          onClick={() => onSetCardStageTheme(item.id)}
                          title={item.title}
                          className={`inline-flex items-center justify-center gap-1.5 rounded-[6px] py-1 px-1.5 transition-colors cursor-pointer ${
                            active
                              ? isDarkResolvedSurface
                                ? "bg-[#9E3B49] font-medium text-[#FDF8EE] shadow-xs"
                                : "bg-[#3B2E24] font-medium text-[#FBF5E8] shadow-xs"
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

                {/* 3. Quick Prose Font Size (`A- / 字号 / A+`) */}
                <div className="mb-3 border-t border-[#E3D3B3] pt-2.5">
                  <div className="mb-1.5 flex items-center justify-between text-[12px] text-[#7D6A50]">
                    <span>正文字号</span>
                    <span className="font-mono text-[11.5px]">Ctrl+= / - / 0</span>
                  </div>
                  <div
                    role="group"
                    aria-label="正文字号调节"
                    title="快捷调节正文字号（快捷键 Ctrl+= / Ctrl+- / Ctrl+0）"
                    className="grid grid-cols-3 gap-1 rounded-[8px] border border-[#DFCEA9] bg-[#F4EAD6]/70 p-0.5 text-[12px]"
                  >
                    <button
                      type="button"
                      disabled={typography.baseFontSize <= 12}
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        onAdjustFontSize(-1);
                      }}
                      aria-label="减小正文字号"
                      title="减小正文字号（快捷键 Ctrl+-）"
                      className="rounded-[6px] py-1 font-medium text-[#4C3B28] hover:bg-[#FFFDF8] disabled:opacity-40 cursor-pointer transition-colors"
                    >
                      A-
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        onAdjustFontSize("reset");
                      }}
                      aria-label="重置正文字号"
                      title="点击重置为默认字号 16.5px（快捷键 Ctrl+0）"
                      className="rounded-[6px] bg-[#FFFDF8] py-1 font-mono tabular-nums font-semibold text-[#2F2418] shadow-xs cursor-pointer transition-colors"
                    >
                      {typography.baseFontSize}px
                    </button>
                    <button
                      type="button"
                      disabled={typography.baseFontSize >= 24}
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        onAdjustFontSize(1);
                      }}
                      aria-label="增大正文字号"
                      title="增大正文字号（快捷键 Ctrl+=）"
                      className="rounded-[6px] py-1 font-medium text-[#4C3B28] hover:bg-[#FFFDF8] disabled:opacity-40 cursor-pointer transition-colors"
                    >
                      A+
                    </button>
                  </div>
                </div>

                {/* 4. Preset HTML Skin Isolation Toggle */}
                {effectiveRenderPipeline === "tavern_compat" && presetHasHtmlSkinRegexes && (
                  <div className="mb-3">
                    <div className="mb-1.5 text-[12px] text-[#7D6A50]">
                      预设美化 HTML 皮肤
                    </div>
                    <div className="grid grid-cols-2 gap-1 rounded-[8px] border border-[#DFCEA9] bg-[#F4EAD6]/70 p-0.5 text-[12px]">
                      <button
                        type="button"
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          onSetPresetHtmlSkinMode("hide");
                          onShowNotice(
                            "已屏蔽预设美化皮肤，正文仅保留剧情与角色卡状态栏（预设附注/小结在顶栏「附注」，选项在「续写灵感」）",
                          );
                        }}
                        className={`rounded-[6px] py-1 transition-colors cursor-pointer ${
                          effectiveHidePresetHtmlSkins
                            ? isDarkResolvedSurface
                              ? "bg-[#9E3B49] font-medium text-[#FDF8EE]"
                              : "bg-[#3B2E24] font-medium text-[#FBF5E8]"
                            : "text-[#6D5B47] hover:text-[#2B231E]"
                        }`}
                      >
                        纯净正文
                      </button>
                      <button
                        type="button"
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          onSetPresetHtmlSkinMode("show");
                          onShowNotice("已恢复显示预设美化皮肤组件");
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
                  <div className="mb-1.5 flex items-center justify-between text-[12px] text-[#7D6A50]">
                    <span>交互音效（实体声学 / 静音）</span>
                    <span className="font-mono text-[11.5px]">
                      {typography.foleyProfile === "silent"
                        ? "静音"
                        : `${Math.round(typography.foleyVolume * 100)}%`}
                    </span>
                  </div>
                  <div className="grid grid-cols-3 gap-1 rounded-[8px] border border-[#DFCEA9] bg-[#F4EAD6]/70 p-0.5 text-[12px]">
                    {BUILTIN_FOLEY_PROFILES.map((prof) => {
                      const active = typography.foleyProfile === prof.id;
                      return (
                        <button
                          key={prof.id}
                          type="button"
                          title={prof.hint}
                          onClick={() => {
                            onPatchTypography({ foleyProfile: prof.id });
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
                              ? isDarkResolvedSurface
                                ? "bg-[#9E3B49] font-medium text-[#FDF8EE] shadow-xs"
                                : "bg-[#3B2E24] font-medium text-[#FBF5E8] shadow-xs"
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
                          onPatchTypography({ foleyVolume: nextVol });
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
                        className="rounded-md border border-[#D4BD95] bg-[#FAF2E2] px-2 py-0.5 text-[11.5px] text-[#6B5233] hover:border-[#8E3535] cursor-pointer"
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
                          onToggleTavernShowLeftFolio();
                        }}
                        className={`flex w-full items-center justify-between rounded-[7px] border px-2.5 py-1.5 text-[12px] transition-colors cursor-pointer ${
                          !tavernShowLeftFolio
                            ? "border-[#38487E]/50 bg-[#EEF2FA] font-medium text-[#2A3B6A]"
                            : "border-[#DFCEA9] bg-[#FFFDF8] text-[#4C3B28] hover:border-[#B08A4E]"
                        }`}
                        title="酒馆原版默认隐藏左侧立绘栏以全宽展开卡内界面，可随时在此切回"
                      >
                        <span>酒馆原版全宽展开（隐藏左栏）</span>
                        <span className="text-[11.5px]">
                          {!tavernShowLeftFolio ? "已开启" : "已显示左栏"}
                        </span>
                      </button>
                      <button
                        type="button"
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          onToggleTavernStreamMode();
                        }}
                        className={`flex w-full items-center justify-between rounded-[7px] border px-2.5 py-1.5 text-[12px] transition-colors cursor-pointer ${
                          tavernStreamMode
                            ? "border-[#38487E]/50 bg-[#EEF2FA] font-medium text-[#2A3B6A]"
                            : "border-[#DFCEA9] bg-[#FFFDF8] text-[#4C3B28] hover:border-[#B08A4E]"
                        }`}
                        title="在酒馆原版下开启连续对话流（将近期历史楼层直接呈现在当前幕上方）"
                      >
                        <span>连续对话流（Canvas Stream）</span>
                        <span className="text-[11.5px]">
                          {tavernStreamMode ? "已开启" : "单页模式"}
                        </span>
                      </button>
                    </>
                  )}
                  <button
                    type="button"
                    onClick={() => {
                      onToggleStatusDock();
                      setViewMenuOpen(false);
                    }}
                    className={`flex w-full items-center justify-between rounded-[7px] border px-2.5 py-1.5 text-[12px] transition-colors cursor-pointer ${
                      effectiveStatusDockOpen
                        ? "border-[#9E3B49]/55 bg-[#F4E3D7]/80 font-medium text-[#7D2828]"
                        : "border-[#DFCEA9] bg-[#FFFDF8] text-[#4C3B28] hover:border-[#B08A4E]"
                    }`}
                  >
                    <span>右侧状态与世界账簿翼栏</span>
                    <span className="text-[11.5px]">
                      {effectiveStatusDockOpen ? "已开启" : "已收起"}
                    </span>
                  </button>
                </div>
              </TheaterPopoverSurface>
            )}

            {!isCompactBar && activePreset && (
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playDrawerRustle();
                  setViewMenuOpen(false);
                  onOpenPresetTuning();
                }}
                className={
                  isModernTavernSurface
                    ? `theater-modern-pill h-7 !py-0 !px-2.5 !text-[12.5px] ${presetTuningOpen ? "is-active" : ""}`
                    : `inline-flex h-7 items-center gap-1.5 rounded-full border px-2.5 font-sans text-[12.5px] font-medium leading-tight transition-colors cursor-pointer ${
                        presetTuningOpen
                          ? "border-[#38487E]/65 bg-[#E9EEF8] text-[#2B3D70]"
                          : "border-[#C5A265]/45 bg-[#FBF7EE]/85 text-[#5C4426] hover:border-[#38487E] hover:text-[#2F3D6E]"
                      }`
                }
                title="当前预设与条目开关"
                aria-label="预设"
              >
                <SlidersIcon className="h-3.5 w-3.5" />
                <span className="max-[1120px]:hidden">预设</span>
              </button>
            )}

            {!isCompactBar &&
              activePreset?.spreset &&
              (() => {
                const sp = activePreset.spreset;
                const reqOn = isSPresetRequestActive(activePreset);
                const outOn = isSPresetOutputActive(activePreset);
                const anyOn = reqOn || outOn;
                const enabledTools = Object.values(sp.toolBindings ?? {}).filter(
                  (t) => t.enabled,
                ).length;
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
                    aria-pressed={spresetCodexOpen}
                    onClick={() => {
                      theaterFoley.playDrawerRustle();
                      setViewMenuOpen(false);
                      onOpenSPresetCodex();
                    }}
                    className={
                      isModernTavernSurface
                        ? `theater-modern-pill h-7 !py-0 !px-2.5 !text-[12.5px] ${
                            spresetCodexOpen || anyOn ? "is-active" : ""
                          } ${spresetCodexOpen ? "ring-1 ring-current/35" : ""}`
                        : `inline-flex h-7 items-center gap-1.5 rounded-full border px-2.5 font-sans text-[12.5px] font-medium leading-tight transition-colors cursor-pointer ${
                            spresetCodexOpen
                              ? "border-[#9E3B49] bg-[#F3D8D0] text-[#7A202E] ring-1 ring-[#9E3B49]/35"
                              : anyOn
                                ? "border-[#9E3B49]/45 bg-[#F8E9E4]/90 text-[#862D3A] hover:bg-[#F3DDD6]"
                                : "border-[#C5A265]/40 bg-[#FBF7EE]/75 text-[#5C4A36] hover:text-[#3A2B1D]"
                          }`
                    }
                    title={
                      spresetCodexOpen
                        ? "再次点击关闭 SPreset 藏书阁面板"
                        : anyOn
                          ? `SPreset 隔离管线已启用：${activeModules.join(" · ")}（点击进入藏书阁调整，再点关闭）`
                          : "当前预设包含 SPreset 扩展，但处于旁路停用状态（点击进入藏书阁开启，再点关闭）"
                    }
                  >
                    {anyOn ? (
                      <SparklesIcon className="h-3.5 w-3.5 shrink-0" />
                    ) : (
                      <span
                        className="h-2 w-2 shrink-0 rounded-full border border-current opacity-70"
                        aria-hidden="true"
                      />
                    )}
                    <span className="max-[1120px]:hidden">{anyOn ? "SPreset" : "SPreset 旁路"}</span>
                  </button>
                );
              })()}
          </div>
        )}
      </div>

      {isCompactBar ? (
        <div
          ref={mobileMenuRef}
          className="relative flex items-center gap-1 shrink-0"
          data-no-drag
        >
          <button
            type="button"
            data-testid="topbar-sync-btn"
            data-pc-peer-status={isMobileRuntime ? pcPeerStatus : undefined}
            onClick={() => {
              theaterFoley.playClick("soft");
              setMobileMenuOpen(false);
              onToggleSync();
            }}
            aria-label={
              isMobileRuntime && pcPeerStatus === "online"
                ? pcRemoteTtsReady
                  ? "多端同步（PC 在线 · 语音可用）"
                  : "多端同步（PC 在线）"
                : isMobileRuntime && pcPeerStatus === "offline"
                  ? "多端同步（PC 离线 · 纯文本云端游玩）"
                  : "多端同步"
            }
            title={
              isMobileRuntime && pcPeerStatus === "online"
                ? pcRemoteTtsReady
                  ? "PC 在线 · 远程语音可用"
                  : "PC 在线 · 点击同步"
                : isMobileRuntime && pcPeerStatus === "offline"
                  ? "PC 离线 · 当前为纯文本云端游玩"
                  : "局域网 / WebDAV 多端同步"
            }
            className={`inline-flex h-8 items-center gap-1 rounded-full border px-2 text-[12px] transition-colors cursor-pointer ${
              syncOpen
                ? isModernTavernSurface
                  ? "border-[var(--card-accent,#374151)] bg-[var(--card-accent,#374151)] text-white"
                  : "border-[#9E3B49]/55 bg-[#F6E4DE] text-[#7A2A34]"
                : isDarkResolvedSurface
                  ? "border-white/20 text-[#E5E7EB] hover:bg-white/10"
                  : isModernTavernSurface
                    ? "border-black/15 text-[#374151] hover:bg-black/5"
                    : "border-[#C5A265]/45 bg-[#FBF7EE]/85 text-[#5C4936] hover:border-[#A88652]"
            }`}
          >
            <SyncArrowsIcon className="h-3.5 w-3.5" />
            <span className="max-[340px]:hidden">同步</span>
            {isMobileRuntime && pcPeerStatus !== "unpaired" && (
              <span
                data-testid="topbar-pc-status-dot"
                aria-hidden="true"
                className={`h-1.5 w-1.5 shrink-0 rounded-full ${
                  pcPeerStatus === "online" ? "bg-emerald-500" : "bg-amber-400/85"
                }`}
              />
            )}
          </button>

          <button
            type="button"
            data-testid="mobile-menu-btn"
            aria-label="打开更多菜单"
            aria-expanded={mobileMenuOpen}
            onClick={() => {
              theaterFoley.playClick("soft");
              setModelMenuOpen(false);
              setViewMenuOpen(false);
              onCloseComposerPopovers?.();
              setMobileMenuOpen((v) => !v);
            }}
            className={`inline-flex h-8 w-8 items-center justify-center rounded-full border transition-colors cursor-pointer ${
              mobileMenuOpen
                ? isModernTavernSurface
                  ? "border-[var(--card-accent,#374151)] bg-[var(--card-accent,#374151)] text-white"
                  : "border-[#9E3B49]/55 bg-[#F6E4DE] text-[#7A2A34]"
                : isDarkResolvedSurface
                  ? "border-white/20 text-[#E5E7EB] hover:bg-white/10"
                  : isModernTavernSurface
                    ? "border-black/15 text-[#374151] hover:bg-black/5"
                    : "border-[#C5A265]/45 bg-[#FBF7EE]/85 text-[#5C4936] hover:border-[#A88652]"
            }`}
          >
            <svg
              viewBox="0 0 16 16"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.5"
              strokeLinecap="round"
              className="h-4 w-4"
              aria-hidden="true"
            >
              <path d="M2.5 4.25 H13.5 M2.5 8 H13.5 M2.5 11.75 H13.5" />
            </svg>
          </button>

          {!isMobileRuntime && (
            <button
              type="button"
              onClick={onCloseWindow}
              aria-label="关闭妮可冒险谭"
              title="关闭妮可冒险谭"
              className={`flex h-8 w-8 items-center justify-center rounded-full border border-transparent transition-colors cursor-pointer ${
                isDarkResolvedSurface
                  ? "text-[#D1D5DB] hover:bg-red-500/18 hover:text-red-300"
                  : "text-[#5C4936] hover:bg-red-500/10 hover:text-red-600"
              }`}
            >
              <svg
                viewBox="0 0 16 16"
                fill="none"
                stroke="currentColor"
                strokeWidth="1.6"
                strokeLinecap="round"
                className="h-3.5 w-3.5"
                aria-hidden="true"
              >
                <path d="M4 4 L12 12 M12 4 L4 12" />
              </svg>
            </button>
          )}

          {mobileMenuOpen && (
            <TheaterPopoverSurface
              placement="bottom"
              align="right"
              widthClassName="w-[210px]"
              maxHeightClassName="max-h-[78dvh]"
              bodyClassName="p-2"
              data-testid="mobile-menu-sheet"
              className="theater-subpanel !fixed !left-auto !right-2 !top-[calc(env(safe-area-inset-top,0px)+54px)] !mt-0 !max-w-[calc(100vw-16px)]"
            >
              <div className="grid grid-cols-1 gap-1 text-[13px]">
                {activeSession && activeCard && (
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playClick("soft");
                      setMobileMenuOpen(false);
                      setViewMenuOpen(true);
                    }}
                    className="flex w-full items-center justify-between rounded-[8px] px-2.5 py-2 text-left hover:bg-[#EFE4CE] cursor-pointer"
                  >
                    <span>视图与底色</span>
                    <span className="text-[12px] opacity-65">
                      {effectiveRenderPipeline === "tavern_compat" ? "原版" : "书卷"}
                    </span>
                  </button>
                )}
                <button
                  type="button"
                  data-consciousness-state={consciousnessState}
                  onClick={() => {
                    theaterFoley.playDrawerRustle();
                    setMobileMenuOpen(false);
                    onToggleConsciousness();
                  }}
                  className="flex w-full items-center justify-between rounded-[8px] px-2.5 py-2 text-left hover:bg-[#EFE4CE] cursor-pointer"
                >
                  <span>意识 · 角色心智</span>
                  {personaAnalyzerRunning ? (
                    <span
                      data-testid="persona-analyzer-running-dot"
                      className="h-1.5 w-1.5 rounded-full bg-[#9E3B49] animate-pulse"
                      aria-label="意识引擎后台推演中"
                    />
                  ) : consciousnessEnabled ? (
                    <span
                      data-testid="consciousness-enabled-dot"
                      className="h-1.5 w-1.5 rounded-full bg-[#9E3B49]"
                      aria-label="意识引擎已开启"
                    />
                  ) : (
                    <span className="text-[12px] opacity-55">未开</span>
                  )}
                </button>
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playDrawerRustle();
                    setMobileMenuOpen(false);
                    onToggleNotes();
                  }}
                  className="flex w-full items-center justify-between rounded-[8px] px-2.5 py-2 text-left hover:bg-[#EFE4CE] cursor-pointer"
                >
                  <span>记忆 · 人设与编年史</span>
                  {(archiveRecommended || hasSessionNotesIndicator) && (
                    <span className="h-1.5 w-1.5 rounded-full bg-[#9E3B49]" aria-hidden="true" />
                  )}
                </button>
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playDrawerRustle();
                    setMobileMenuOpen(false);
                    onToggleGallery();
                  }}
                  className="flex w-full items-center justify-between rounded-[8px] px-2.5 py-2 text-left hover:bg-[#EFE4CE] cursor-pointer"
                >
                  <span>图库</span>
                  {cardGalleryCount > 0 && (
                    <span className="text-[12px] tabular-nums opacity-65">{cardGalleryCount}</span>
                  )}
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setMobileMenuOpen(false);
                    onToggleCodex("presets");
                  }}
                  className="flex w-full items-center justify-between rounded-[8px] px-2.5 py-2 text-left hover:bg-[#EFE4CE] cursor-pointer"
                >
                  <span>藏书阁</span>
                </button>
                {activePreset && (
                  <button
                    type="button"
                    onClick={() => {
                      theaterFoley.playDrawerRustle();
                      setMobileMenuOpen(false);
                      onOpenPresetTuning();
                    }}
                    className="flex w-full items-center justify-between rounded-[8px] px-2.5 py-2 text-left hover:bg-[#EFE4CE] cursor-pointer"
                  >
                    <span>预设</span>
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playDrawerRustle();
                    setMobileMenuOpen(false);
                    onToggleBacklog();
                  }}
                  className="flex w-full items-center justify-between rounded-[8px] px-2.5 py-2 text-left hover:bg-[#EFE4CE] cursor-pointer"
                >
                  <span>分支树</span>
                  {storyNodesCount > totalPages && (
                    <span className="text-[12px] tabular-nums opacity-65">{storyNodesCount}</span>
                  )}
                </button>
                {!isMobileRuntime && (
                  <button
                    type="button"
                    onClick={() => {
                      setMobileMenuOpen(false);
                      onToggleWorkshop();
                    }}
                    className="flex w-full items-center justify-between rounded-[8px] px-2.5 py-2 text-left hover:bg-[#EFE4CE] cursor-pointer"
                  >
                    <span>写卡工坊</span>
                  </button>
                )}
                <div className="my-0.5 h-px bg-[#DFCEA9]" />
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    setMobileMenuOpen(false);
                    onToggleSync();
                  }}
                  className="flex w-full items-center justify-between rounded-[8px] px-2.5 py-2 text-left font-medium text-[#7A2A34] hover:bg-[#F4E3D7] cursor-pointer"
                >
                  <span>多端同步</span>
                  <SyncArrowsIcon className="h-3.5 w-3.5" />
                </button>
              </div>
            </TheaterPopoverSurface>
          )}
        </div>
      ) : (
        <div className="flex items-center gap-1 max-[1380px]:gap-0.5 shrink-0" data-no-drag>
        <button
          type="button"
          onClick={() => {
            theaterFoley.playDrawerRustle();
            onToggleDrawer();
          }}
          className={`theater-marginalia-btn ${drawerOpen ? "active" : ""}`}
        >
          <span>目录</span>
          {sessionsCount > 1 ? <span className="text-[12px] tabular-nums opacity-75">({sessionsCount})</span> : null}
        </button>

        <button
          type="button"
          data-consciousness-state={consciousnessState}
          onClick={() => {
            theaterFoley.playDrawerRustle();
            onToggleConsciousness();
          }}
          className={`theater-marginalia-btn inline-flex items-center gap-1 ${consciousnessOpen ? "active" : ""}`}
          title={
            personaAnalyzerRunning
              ? "意识引擎后台推演中（点击查看心智档案与配置）"
              : consciousnessEnabled
                ? "意识引擎已开启：角色心智、知情边界与潜台词推演"
                : "意识引擎（未开启）：点击开启或配置角色心智与知情边界"
          }
        >
          <span>意识</span>
          {personaAnalyzerRunning ? (
            <span
              data-testid="persona-analyzer-running-dot"
              className="h-1.5 w-1.5 rounded-full animate-pulse"
              style={{
                backgroundColor: isModernTavernSurface
                  ? "var(--card-accent, #4B5563)"
                  : "#9E3B49",
              }}
              title="意识引擎后台推演中"
              aria-label="意识引擎后台推演中"
            />
          ) : consciousnessEnabled ? (
            <span
              data-testid="consciousness-enabled-dot"
              className="h-1.5 w-1.5 rounded-full opacity-85"
              style={{
                backgroundColor: isModernTavernSurface
                  ? "var(--card-accent, #4B5563)"
                  : "#9E3B49",
              }}
              title="意识引擎已开启"
              aria-label="意识引擎已开启"
            />
          ) : null}
        </button>
        {personaAnalyzerRunning && (
          <button
            type="button"
            data-testid="topbar-persona-analyzer-cancel-btn"
            disabled={personaAnalyzerCancelling}
            onClick={() => {
              theaterFoley.playClick("soft");
              void theaterMemoryStore.getHandlers().onCancelPersonaAnalyzer();
            }}
            title="立即中止正在运行的动态人设分析"
            className="inline-flex items-center rounded-full border border-[#9E3B49]/75 bg-[#9E3B49] px-2 py-0.5 text-[11px] font-medium leading-tight text-[#FFF9F2] transition-colors hover:bg-[#822B38] disabled:cursor-not-allowed disabled:opacity-60 cursor-pointer"
          >
            {personaAnalyzerCancelling ? "正在中止…" : "中止分析"}
          </button>
        )}

        <button
          type="button"
          onClick={() => {
            theaterFoley.playDrawerRustle();
            onToggleNotes();
          }}
          className={`theater-marginalia-btn inline-flex items-center gap-1 ${notesOpen ? "active" : ""}`}
          title="本篇玩家人设、编年史归档、作者注释 (@D) 与记忆表格"
        >
          <span>记忆</span>
          {archiveRecommended ? (
            <>
              <span
                className={`text-[11.5px] font-medium max-[1380px]:hidden ${
                  isModernTavernSurface
                    ? isDarkResolvedSurface
                      ? "text-[#FCA5A5]"
                      : "text-[var(--card-accent-ink,#374151)]"
                    : "text-[#8E3535]"
                }`}
              >
                ·可归档
              </span>
              <span
                className="hidden max-[1380px]:inline-block h-1.5 w-1.5 rounded-full bg-[#C2410C]"
                title="长篇卷宗已达到建议归档阈值"
                aria-hidden="true"
              />
            </>
          ) : hasSessionNotesIndicator ? (
            <span
              className="h-1.5 w-1.5 rounded-full"
              style={{
                backgroundColor: isModernTavernSurface
                  ? "var(--card-accent, #4B5563)"
                  : "#9E3B49",
              }}
              aria-hidden="true"
            />
          ) : null}
        </button>

        <button
          type="button"
          onClick={() => {
            theaterFoley.playDrawerRustle();
            onToggleGallery();
          }}
          className={`theater-marginalia-btn inline-flex items-center gap-1 ${galleryOpen ? "active" : ""}`}
          title="打开本卡图库：汇总本篇已触发插图、卡内全部 CG/立绘与本地离线图包"
        >
          <span>图库</span>
          {cardGalleryCount > 0 && (
            <span className="text-[12px] tabular-nums opacity-75">({cardGalleryCount})</span>
          )}
        </button>

        <button
          type="button"
          onClick={() => onToggleCodex("presets")}
          className={`theater-marginalia-btn ${codexOpen ? "active" : ""}`}
        >
          <span>藏书阁</span>
        </button>

        <button
          type="button"
          onClick={onToggleWorkshop}
          className={`theater-marginalia-btn ${workshopOpen ? "active" : ""}`}
          title="打开写卡工坊（新建/二创角色卡、世界书、轻前端预览、AI 副驾驶与 PNG 导出）"
        >
          <span>工坊</span>
        </button>

        <button
          type="button"
          onClick={() => {
            theaterFoley.playDrawerRustle();
            onToggleBacklog();
          }}
          className={`theater-marginalia-btn ${backlogOpen ? "active" : ""}`}
        >
          <span>分支树</span>
          {storyNodesCount > totalPages ? (
            <span className="text-[12px] tabular-nums opacity-75">({storyNodesCount})</span>
          ) : null}
        </button>

        <button
          type="button"
          data-testid="topbar-sync-btn"
          onClick={() => {
            theaterFoley.playDrawerRustle();
            onToggleSync();
          }}
          className={`theater-marginalia-btn inline-flex items-center gap-1 ${syncOpen ? "active" : ""}`}
          title="PC ↔ Android 局域网扫码直连 / WebDAV 云端故事树增量同步"
        >
          <SyncArrowsIcon className="h-3.5 w-3.5" />
          <span>同步</span>
        </button>

        <span
          className={`mx-1 h-3.5 w-px ${isModernTavernSurface ? "bg-current opacity-20" : "bg-[#C5A265]/35"}`}
          aria-hidden="true"
        />

        {onToggleZenMode && (
          <button
            type="button"
            data-testid="topbar-zen-btn"
            onClick={() => {
              theaterFoley.playClick("soft");
              onToggleZenMode();
            }}
            aria-pressed={zenMode}
            aria-label={zenMode ? "退出沉浸画布 (F11)" : "沉浸全屏画布 (F11)"}
            title={zenMode ? "退出沉浸画布 (F11 / Esc)" : "沉浸全屏画布：折叠顶栏、章回栏与输入栏，释放 ~94% 视口高度 (F11)"}
            className={`flex h-7 w-7 items-center justify-center rounded-full border text-[12px] transition-colors cursor-pointer ${
              zenMode
                ? isModernTavernSurface
                  ? "border-[var(--card-accent,#374151)] bg-[var(--card-accent,#374151)] text-white"
                  : "border-[#9E3B49]/55 bg-[#F8E9E4] text-[#862D3A]"
                : isDarkResolvedSurface
                  ? "border-white/20 text-[#E5E7EB] hover:bg-white/10 hover:text-white"
                  : isModernTavernSurface || activeStageTheme === "vellum"
                    ? "border-black/20 text-[#374151] hover:bg-black/5 hover:text-[#111827]"
                    : "border-[#C5A265]/40 text-[#5C4936] hover:border-[#A88652] hover:bg-[#EFE7D6] hover:text-[#2B231E]"
            }`}
          >
            <svg
              viewBox="0 0 16 16"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.45"
              strokeLinecap="round"
              strokeLinejoin="round"
              className="h-3.5 w-3.5"
              aria-hidden="true"
            >
              <path d="M2.75 6 V2.75 H6 M10 2.75 H13.25 V6 M13.25 10 V13.25 H10 M6 13.25 H2.75 V10" />
            </svg>
          </button>
        )}

        <button
          type="button"
          onClick={() => {
            theaterFoley.playClick("soft");
            onToggleShortcutsHelp();
          }}
          aria-label="快捷键与交互速查"
          title="快捷键与交互速查 (?)"
          className={`flex h-7 w-7 items-center justify-center rounded-full border text-[12.5px] font-sans tabular-nums font-medium transition-colors cursor-pointer ${
            shortcutsHelpOpen
              ? isModernTavernSurface
                ? "border-[var(--card-accent,#374151)] bg-[var(--card-accent,#374151)] text-white"
                : "border-[#9E3B49]/55 bg-[#F8E9E4] text-[#862D3A]"
              : isDarkResolvedSurface
                ? "border-white/20 text-[#E5E7EB] hover:bg-white/10 hover:text-white"
                : isModernTavernSurface || activeStageTheme === "vellum"
                  ? "border-black/20 text-[#374151] hover:bg-black/5 hover:text-[#111827]"
                  : "border-[#C5A265]/40 text-[#5C4936] hover:border-[#A88652] hover:bg-[#EFE7D6] hover:text-[#2B231E]"
          }`}
        >
          ?
        </button>

        <span
          className={`mx-0.5 h-3.5 w-px ${isModernTavernSurface ? "bg-current opacity-20" : "bg-[#C5A265]/35"}`}
          aria-hidden="true"
        />

        <div className="flex items-center gap-0.5">
          <button
            type="button"
            onClick={() => void handleMinimizeWindow()}
            aria-label="最小化妮可冒险谭"
            title="最小化"
            className={`flex h-7 w-7 items-center justify-center rounded-full border border-transparent transition-colors cursor-pointer ${
              isDarkResolvedSurface
                ? "text-[#D1D5DB] hover:border-white/20 hover:bg-white/10 hover:text-white"
                : isModernTavernSurface || activeStageTheme === "vellum"
                  ? "text-[#374151] hover:border-black/15 hover:bg-black/5 hover:text-[#111827]"
                  : "text-[#5C4936] hover:border-[#C5A265]/50 hover:bg-[#EFE7D6] hover:text-[#2B231E]"
            }`}
          >
            <svg
              viewBox="0 0 16 16"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.5"
              strokeLinecap="round"
              className="h-3.5 w-3.5"
              aria-hidden="true"
            >
              <path d="M3.5 8.5 H12.5" />
            </svg>
          </button>

          <button
            type="button"
            onClick={onToggleMaximizeWindow}
            aria-label={isWindowMaximized ? "还原妮可冒险谭窗口" : "最大化妮可冒险谭窗口"}
            title={isWindowMaximized ? "还原窗口" : "最大化"}
            className={`flex h-7 w-7 items-center justify-center rounded-full border border-transparent transition-colors cursor-pointer ${
              isDarkResolvedSurface
                ? "text-[#D1D5DB] hover:border-white/20 hover:bg-white/10 hover:text-white"
                : isModernTavernSurface || activeStageTheme === "vellum"
                  ? "text-[#374151] hover:border-black/15 hover:bg-black/5 hover:text-[#111827]"
                  : "text-[#5C4936] hover:border-[#C5A265]/50 hover:bg-[#EFE7D6] hover:text-[#2B231E]"
            }`}
          >
            {isWindowMaximized ? (
              <svg
                viewBox="0 0 16 16"
                fill="none"
                stroke="currentColor"
                strokeWidth="1.35"
                strokeLinejoin="round"
                className="h-3.5 w-3.5"
                aria-hidden="true"
              >
                <rect x="3.2" y="5.2" width="7.2" height="7.2" rx="1" />
                <path d="M5.6 5.2 V3.6 C5.6 3.1 6 2.8 6.5 2.8 H12.2 C12.7 2.8 13 3.2 13 3.6 V9.4 C13 9.9 12.6 10.2 12.1 10.2 H10.4" />
              </svg>
            ) : (
              <svg
                viewBox="0 0 16 16"
                fill="none"
                stroke="currentColor"
                strokeWidth="1.4"
                strokeLinejoin="round"
                className="h-3.5 w-3.5"
                aria-hidden="true"
              >
                <rect x="3.5" y="3.5" width="9" height="9" rx="1.1" />
              </svg>
            )}
          </button>

          <button
            type="button"
            onClick={onCloseWindow}
            aria-label="关闭妮可冒险谭"
            title="关闭妮可冒险谭"
            className={`flex h-7 w-7 items-center justify-center rounded-full border border-transparent transition-colors cursor-pointer ${
              isDarkResolvedSurface
                ? "text-[#D1D5DB] hover:border-red-400/35 hover:bg-red-500/18 hover:text-red-300"
                : isModernTavernSurface || activeStageTheme === "vellum"
                  ? "text-[#374151] hover:border-red-500/25 hover:bg-red-500/10 hover:text-red-600"
                  : "text-[#5C4936] hover:border-[#C5A265]/50 hover:bg-[#EFE7D6] hover:text-[#2B231E]"
            }`}
          >
            <svg
              viewBox="0 0 16 16"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.6"
              strokeLinecap="round"
              className="h-3.5 w-3.5"
              aria-hidden="true"
            >
              <path d="M4 4 L12 12 M12 4 L4 12" />
            </svg>
          </button>
        </div>
        </div>
      )}
    </header>
  );
});
