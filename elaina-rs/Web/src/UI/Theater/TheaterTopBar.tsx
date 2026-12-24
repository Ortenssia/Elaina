import React, { useEffect, useRef, useState } from "react";
import { elainaLineartFace } from "../../assets/grimoireAssets";
import {
  isSPresetOutputActive,
  isSPresetRequestActive,
  type TheaterCharacterCard,
  type TheaterPreset,
  type TheaterRenderMode,
  type TheaterSession,
} from "../../Service/theaterApi";
import type { CardAccentPalette, TheaterStageSurfaceTheme } from "../../Sandbox/themeTokens";
import type { TheaterModelProfile } from "../../Service/theaterApi";
import { BUILTIN_FOLEY_PROFILES, theaterFoley } from "./theaterFoley";
import type { TheaterTypographyConfig } from "./theaterTypography";
import { formatShortModelName, TheaterVendorLogo } from "./TheaterVendorLogo";
import type { CodexSection } from "./TheaterCodexView";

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
  globalReasonModel?: string | null;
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
  notesOpen: boolean;
  galleryOpen: boolean;
  codexOpen: boolean;
  workshopOpen: boolean;
  backlogOpen: boolean;
  shortcutsHelpOpen: boolean;
  archiveRecommended: boolean;
  hasSessionNotesIndicator: boolean;
  onSelectSessionModel: (provider: string | null, model: string | null) => void;
  onOpenCodexModelConfig: (provider: string, model: string) => void;
  onSetCardRenderMode: (mode: TheaterRenderMode) => void;
  onSetCardStageTheme: (theme: TheaterStageSurfaceTheme) => void;
  onSetPresetHtmlSkinMode: (mode: "hide" | "show") => void;
  onPatchTypography: (patch: Partial<TheaterTypographyConfig>) => void;
  onToggleTavernShowLeftFolio: () => void;
  onToggleTavernStreamMode: () => void;
  onToggleStatusDock: () => void;
  onOpenPresetTuning: () => void;
  onOpenSPresetCodex: () => void;
  onToggleDrawer: () => void;
  onToggleNotes: () => void;
  onToggleGallery: () => void;
  onToggleCodex: (section: CodexSection) => void;
  onToggleWorkshop: () => void;
  onToggleBacklog: () => void;
  onToggleShortcutsHelp: () => void;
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
  globalReasonModel,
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
  notesOpen,
  galleryOpen,
  codexOpen,
  workshopOpen,
  backlogOpen,
  shortcutsHelpOpen,
  archiveRecommended,
  hasSessionNotesIndicator,
  onSelectSessionModel,
  onOpenCodexModelConfig,
  onSetCardRenderMode,
  onSetCardStageTheme,
  onSetPresetHtmlSkinMode,
  onPatchTypography,
  onToggleTavernShowLeftFolio,
  onToggleTavernStreamMode,
  onToggleStatusDock,
  onOpenPresetTuning,
  onOpenSPresetCodex,
  onToggleDrawer,
  onToggleNotes,
  onToggleGallery,
  onToggleCodex,
  onToggleWorkshop,
  onToggleBacklog,
  onToggleShortcutsHelp,
  onCloseWindow,
  onShowNotice,
}: TheaterTopBarProps) {
  const [manualModelDraft, setManualModelDraft] = useState("");
  const [manualProviderDraft, setManualProviderDraft] = useState("");
  const [moreMenuOpen, setMoreMenuOpen] = useState(false);
  const moreMenuRef = useRef<HTMLDivElement | null>(null);
  const moreMenuButtonRef = useRef<HTMLButtonElement | null>(null);

  useEffect(() => {
    if (!moreMenuOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (moreMenuRef.current && !moreMenuRef.current.contains(e.target as Node)) {
        setMoreMenuOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        setMoreMenuOpen(false);
        moreMenuButtonRef.current?.focus();
      } else if (
        e.key === "ArrowDown" ||
        e.key === "ArrowUp" ||
        e.key === "Home" ||
        e.key === "End"
      ) {
        const items = Array.from(
          moreMenuRef.current?.querySelectorAll<HTMLButtonElement>('[role="menuitem"]') ?? [],
        );
        if (items.length === 0) return;
        e.preventDefault();
        const curIdx = items.indexOf(document.activeElement as HTMLButtonElement);
        const nextIdx =
          e.key === "Home"
            ? 0
            : e.key === "End"
              ? items.length - 1
              : e.key === "ArrowDown"
                ? curIdx < 0
                  ? 0
                  : (curIdx + 1) % items.length
                : curIdx <= 0
                  ? items.length - 1
                  : curIdx - 1;
        items[nextIdx]?.focus();
      }
    };
    window.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [moreMenuOpen]);

  return (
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
                setMoreMenuOpen(false);
                setModelMenuOpen((v) => !v);
                setManualProviderDraft(
                  effectiveProvider || availableModelGroups[0]?.provider || "",
                );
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
              <span className="text-[9.5px] opacity-80">▾</span>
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
                          onOpenCodexModelConfig(effectiveProvider, effectiveModel);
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
                  onClick={() => onSelectSessionModel(null, null)}
                  className={`mb-2 flex w-full items-center justify-between rounded-[7px] border px-2.5 py-1.5 text-left text-[11.5px] cursor-pointer ${
                    !isCustomModelOverride
                      ? "border-[#9C3B3B] bg-[#F4E3D7]/70 font-medium text-[#7D2828]"
                      : "border-[#E4D6BA] bg-[#FFFDF8] text-[#4C3B28] hover:border-[#C5AE86]"
                  }`}
                >
                  <span className="truncate">
                    ✦ 跟随全局主模型（{formatShortModelName(globalReasonModel)}）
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
                              onClick={() => onSelectSessionModel(group.provider, m)}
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
                        onSelectSessionModel(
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
                setMoreMenuOpen(false);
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
              <span className="text-[9.5px] opacity-80">▾</span>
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
                      onClick={() => onSetCardRenderMode("grimoire")}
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
                      onClick={() => onSetCardRenderMode("tavern_compat")}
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
                      onClick={() => onSetCardRenderMode("auto")}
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
                          onClick={() => onSetCardStageTheme(item.id)}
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
                          onSetPresetHtmlSkinMode("hide");
                          onShowNotice(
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
                          onToggleTavernShowLeftFolio();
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
                          onToggleTavernStreamMode();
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
                      onToggleStatusDock();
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
                  onOpenPresetTuning();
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

            {activePreset?.spreset &&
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
                    onClick={() => {
                      theaterFoley.playDrawerRustle();
                      setViewMenuOpen(false);
                      onOpenSPresetCodex();
                    }}
                    className={
                      isModernTavernSurface
                        ? `theater-modern-pill !py-0.5 !text-[10.5px] ${anyOn ? "is-active" : ""}`
                        : `inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[10.5px] transition-colors cursor-pointer ${
                            anyOn
                              ? "border-[#9E3B49]/45 bg-[#F8E9E4]/90 text-[#862D3A] hover:bg-[#F3DDD6]"
                              : "border-[#C5A265]/40 bg-[#FBF7EE]/75 text-[#5C4A36] hover:text-[#3A2B1D]"
                          }`
                    }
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

      <div className="flex items-center gap-3 shrink-0" data-no-drag>
        <button
          type="button"
          onClick={() => {
            theaterFoley.playDrawerRustle();
            setMoreMenuOpen(false);
            onToggleDrawer();
          }}
          className={`theater-marginalia-btn ${drawerOpen ? "active" : ""}`}
        >
          <span>目录</span>
          {sessionsCount > 1 ? <span className="text-[10.5px]">({sessionsCount})</span> : null}
        </button>

        {effectiveRenderPipeline !== "tavern_compat" && (
          <>
            <span className="h-3 w-px bg-[#C5A265]/35" aria-hidden="true" />
            <button
              type="button"
              onClick={() => {
                theaterFoley.playDrawerRustle();
                onToggleNotes();
              }}
              className={`theater-marginalia-btn inline-flex items-center gap-1 ${notesOpen ? "active" : ""}`}
              title="本篇玩家人设、作者注释 (@D) 与长篇卷宗压缩归档"
            >
              <span>备忘</span>
              {archiveRecommended ? (
                <span className="text-[10px] font-medium text-[#8E3535]">·可归档</span>
              ) : hasSessionNotesIndicator ? (
                <span className="h-1.5 w-1.5 rounded-full bg-[#9E3B49]" aria-hidden="true" />
              ) : null}
            </button>
          </>
        )}

        <span
          className={`h-3 w-px ${isModernTavernSurface ? "bg-current opacity-20" : "bg-[#C5A265]/35"}`}
          aria-hidden="true"
        />
        <button
          type="button"
          onClick={() => {
            theaterFoley.playDrawerRustle();
            setMoreMenuOpen(false);
            onToggleGallery();
          }}
          className={`theater-marginalia-btn inline-flex items-center gap-1 ${galleryOpen ? "active" : ""}`}
          title="打开本卡图库：汇总本篇已触发插图、卡内全部 CG/立绘与本地离线图包"
        >
          <span>图库</span>
          {cardGalleryCount > 0 && <span className="text-[10.5px]">({cardGalleryCount})</span>}
        </button>

        {effectiveRenderPipeline === "tavern_compat" ? (
          <>
            <span
              className={`h-3 w-px ${isModernTavernSurface ? "bg-current opacity-20" : "bg-[#C5A265]/35"}`}
              aria-hidden="true"
            />
            <div ref={moreMenuRef} className="relative">
              <button
                ref={moreMenuButtonRef}
                type="button"
                aria-haspopup="menu"
                aria-expanded={moreMenuOpen}
                onClick={() => {
                  theaterFoley.playClick("soft");
                  setModelMenuOpen(false);
                  setViewMenuOpen(false);
                  setMoreMenuOpen((v) => !v);
                }}
                onKeyDown={(e) => {
                  if (e.key === "ArrowDown" && !moreMenuOpen) {
                    e.preventDefault();
                    setMoreMenuOpen(true);
                  }
                }}
                className={`theater-marginalia-btn inline-flex items-center gap-1 ${
                  moreMenuOpen || notesOpen || codexOpen || workshopOpen || backlogOpen
                    ? "active"
                    : ""
                }`}
                title="更多工具：备忘、藏书阁、写卡工坊、分支树"
              >
                <span>更多</span>
                {(archiveRecommended || notesOpen || codexOpen || workshopOpen || backlogOpen) && (
                  <span
                    aria-hidden="true"
                    className="h-1.5 w-1.5 rounded-full"
                    style={{
                      backgroundColor: isModernTavernSurface
                        ? "var(--card-accent, #374151)"
                        : "#9E3B49",
                    }}
                  />
                )}
                <span className="text-[9.5px]">▾</span>
              </button>

              {moreMenuOpen && (
                <div
                  role="menu"
                  aria-label="更多剧场工具"
                  className={`absolute right-0 top-full z-50 mt-1.5 w-[188px] rounded-[11px] border p-1.5 shadow-[0_14px_34px_rgba(15,23,42,0.22)] text-[12px] ${
                    isDarkResolvedSurface
                      ? "border-[var(--card-border,rgba(148,163,184,0.28))] bg-[#1F2229] text-[#F3F4F6]"
                      : isModernTavernSurface || activeStageTheme === "vellum"
                        ? "border-[var(--card-border,rgba(148,163,184,0.34))] bg-white text-[#1F2328]"
                        : "border-[#C8B289] bg-[#FBF6EA] text-[#2F2418]"
                  }`}
                >
                  <button
                    type="button"
                    role="menuitem"
                    onClick={() => {
                      theaterFoley.playDrawerRustle();
                      setMoreMenuOpen(false);
                      onToggleNotes();
                    }}
                    className={`flex w-full items-center justify-between gap-2 rounded-[7px] px-2.5 py-1.5 text-left transition-colors cursor-pointer ${
                      isDarkResolvedSurface
                        ? "hover:bg-white/10 focus:bg-white/10 focus:outline-none"
                        : "hover:bg-black/5 focus:bg-black/5 focus:outline-none"
                    }`}
                    title="本篇玩家人设、作者注释 (@D) 与长篇卷宗压缩归档"
                  >
                    <span>备忘</span>
                    {archiveRecommended ? (
                      <span
                        className={`text-[10.5px] font-medium ${
                          isDarkResolvedSurface ? "text-[#FCA5A5]" : "text-[#9E3B49]"
                        }`}
                      >
                        可归档
                      </span>
                    ) : hasSessionNotesIndicator ? (
                      <span
                        className="h-1.5 w-1.5 rounded-full"
                        style={{
                          backgroundColor: isModernTavernSurface
                            ? "var(--card-accent, #374151)"
                            : "#9E3B49",
                        }}
                        aria-hidden="true"
                      />
                    ) : null}
                  </button>

                  <button
                    type="button"
                    role="menuitem"
                    onClick={() => {
                      setMoreMenuOpen(false);
                      onToggleCodex("presets");
                    }}
                    className={`flex w-full items-center justify-between gap-2 rounded-[7px] px-2.5 py-1.5 text-left transition-colors cursor-pointer ${
                      isDarkResolvedSurface
                        ? "hover:bg-white/10 focus:bg-white/10 focus:outline-none"
                        : "hover:bg-black/5 focus:bg-black/5 focus:outline-none"
                    }`}
                  >
                    <span>藏书阁</span>
                    {codexOpen && <span className="text-[10.5px]">●</span>}
                  </button>

                  <button
                    type="button"
                    role="menuitem"
                    onClick={() => {
                      setMoreMenuOpen(false);
                      onToggleWorkshop();
                    }}
                    className={`flex w-full items-center justify-between gap-2 rounded-[7px] px-2.5 py-1.5 text-left transition-colors cursor-pointer ${
                      isDarkResolvedSurface
                        ? "hover:bg-white/10 focus:bg-white/10 focus:outline-none"
                        : "hover:bg-black/5 focus:bg-black/5 focus:outline-none"
                    }`}
                    title="打开写卡工坊（新建/二创角色卡、世界书、轻前端预览、AI 副驾驶与 PNG 导出）"
                  >
                    <span>工坊</span>
                    {workshopOpen && <span className="text-[10.5px]">●</span>}
                  </button>

                  <button
                    type="button"
                    role="menuitem"
                    onClick={() => {
                      theaterFoley.playDrawerRustle();
                      setMoreMenuOpen(false);
                      onToggleBacklog();
                    }}
                    className={`flex w-full items-center justify-between gap-2 rounded-[7px] px-2.5 py-1.5 text-left transition-colors cursor-pointer ${
                      isDarkResolvedSurface
                        ? "hover:bg-white/10 focus:bg-white/10 focus:outline-none"
                        : "hover:bg-black/5 focus:bg-black/5 focus:outline-none"
                    }`}
                  >
                    <span>分支树</span>
                    {storyNodesCount > 0 && (
                      <span
                        className={`text-[11px] tabular-nums ${
                          isDarkResolvedSurface ? "text-[#D1D5DB]" : "text-[#4B5563]"
                        }`}
                      >
                        ({storyNodesCount})
                      </span>
                    )}
                  </button>
                </div>
              )}
            </div>
          </>
        ) : (
          <>
            <span className="h-3 w-px bg-[#C5A265]/35" aria-hidden="true" />
            <button
              type="button"
              onClick={() => onToggleCodex("presets")}
              className={`theater-marginalia-btn ${codexOpen ? "active" : ""}`}
            >
              <span>藏书阁</span>
            </button>
            <span className="h-3 w-px bg-[#C5A265]/35" aria-hidden="true" />
            <button
              type="button"
              onClick={onToggleWorkshop}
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
                onToggleBacklog();
              }}
              className={`theater-marginalia-btn ${backlogOpen ? "active" : ""}`}
            >
              <span>分支树</span>
              {storyNodesCount > totalPages ? (
                <span className="text-[10.5px]">({storyNodesCount})</span>
              ) : null}
            </button>
          </>
        )}
        <button
          type="button"
          onClick={() => {
            theaterFoley.playClick("soft");
            onToggleShortcutsHelp();
          }}
          aria-label="快捷键与交互速查"
          title="快捷键与交互速查 (?)"
          className={`flex h-6 w-6 items-center justify-center rounded-full border text-[11px] font-sans tabular-nums font-medium transition-colors cursor-pointer ${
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
        <button
          type="button"
          onClick={onCloseWindow}
          aria-label="关闭妮可冒险谭"
          title="关闭妮可冒险谭"
          className={`ml-0.5 flex h-7 w-7 items-center justify-center rounded-full border border-transparent transition-colors cursor-pointer ${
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
            strokeWidth="1.6"
            strokeLinecap="round"
            className="h-3.5 w-3.5"
          >
            <path d="M4 4 L12 12 M12 4 L4 12" />
          </svg>
        </button>
      </div>
    </header>
  );
});
