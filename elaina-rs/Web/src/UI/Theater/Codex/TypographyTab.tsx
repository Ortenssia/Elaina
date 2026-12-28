import { useEffect, useMemo, useState } from "react";
import { theaterApi } from "../../../Service/theaterApi";
import { Select } from "../../ui/select";
import {
  BUILTIN_FOLEY_PROFILES,
  theaterFoley,
  type TheaterFoleyCueId,
} from "../theaterFoley";
import { parseTheaterInlineRuns } from "../theaterRichText";
import { renderTheaterStyledRun } from "../TheaterStyledRun";
import {
  applyPalettePreset,
  createDefaultTypographyConfig,
  loadTheaterTypographyConfig,
  PARCHMENT_INK_SWATCHES,
  resolveEffectiveTavernTypography,
  saveTheaterTypographyConfig,
  SEMANTIC_ROLE_META,
  subscribeTheaterTypography,
  TYPOGRAPHY_PALETTE_PRESETS,
  type TheaterRoleStyle,
  type TheaterSemanticRole,
  type TheaterTypographyConfig,
} from "../theaterTypography";
import { TYPOGRAPHY_PREVIEW_SAMPLE, TYPOGRAPHY_PREVIEW_TERMS } from "./codexHelpers";
import type { CodexSharedTabProps } from "./codexTypes";
import {
  ILLUSTRATION_FRAME_STYLE_OPTIONS,
  ILLUSTRATION_LAYOUT_MODE_OPTIONS,
  resolveIllustrationFrameStyle,
} from "../renderers/illustratedNovelStyle";
import { useTheaterSessionStore } from "../stores/theaterSessionStore";

export interface TypographyTabProps extends CodexSharedTabProps {
  snapshotInjectTypographyGuide?: boolean;
  onRefreshState?: () => Promise<void>;
}

export default function TypographyTab({
  ui,
  isDarkCodex,
  setNotice,
  showFlash,
  reloadAll,
  snapshotInjectTypographyGuide,
  onRefreshState,
}: TypographyTabProps) {
  const { cardBg, selectTone, btnInk, checkCls } = ui;

  const [typography, setTypography] = useState<TheaterTypographyConfig>(() =>
    loadTheaterTypographyConfig(),
  );
  const [customFoleyNames, setCustomFoleyNames] = useState<
    Partial<Record<TheaterFoleyCueId, string>>
  >(() => theaterFoley.getCustomSampleNames());
  const [previewSurfaceOverride, setPreviewSurfaceOverride] = useState<
    "dark" | "parchment" | null
  >(null);

  useEffect(() => subscribeTheaterTypography(setTypography), []);

  useEffect(() => {
    if (typeof snapshotInjectTypographyGuide === "boolean") {
      setTypography((prev) =>
        prev.injectTypographyGuide === snapshotInjectTypographyGuide
          ? prev
          : { ...prev, injectTypographyGuide: Boolean(snapshotInjectTypographyGuide) },
      );
    }
  }, [snapshotInjectTypographyGuide]);

  const darkAdaptedTypography = useMemo(
    () =>
      resolveEffectiveTavernTypography({
        typography,
        stageTheme: "nocturne",
      }),
    [typography],
  );
  const previewIsDark = previewSurfaceOverride
    ? previewSurfaceOverride === "dark"
    : isDarkCodex;
  const previewTypography = previewIsDark ? darkAdaptedTypography : typography;
  const activeCard = useTheaterSessionStore((s) => s.activeCard);
  const resolvedPreviewFrameStyle = useMemo(
    () =>
      resolveIllustrationFrameStyle(
        typography.illustrationFrameStyle,
        activeCard,
        previewIsDark,
      ),
    [typography.illustrationFrameStyle, activeCard, previewIsDark],
  );

  const darkPresetPreviewDots = useMemo(() => {
    const base = createDefaultTypographyConfig();
    const out: Record<string, [string, string, string, string]> = {};
    for (const preset of TYPOGRAPHY_PALETTE_PRESETS) {
      const adapted = resolveEffectiveTavernTypography({
        typography: applyPalettePreset(base, preset.id),
        stageTheme: "nocturne",
      });
      out[preset.id] = [
        adapted.roles.narration.color,
        adapted.roles.dialogue.color,
        adapted.roles.term.color,
        adapted.roles.location.color,
      ];
    }
    return out;
  }, []);

  const updateTypography = (next: TheaterTypographyConfig) => {
    setTypography(next);
    saveTheaterTypographyConfig(next);
  };

  const updateRoleStyle = (role: TheaterSemanticRole, patch: Partial<TheaterRoleStyle>) => {
    updateTypography({
      ...typography,
      presetId: "custom",
      roles: {
        ...typography.roles,
        [role]: {
          ...typography.roles[role],
          ...patch,
        },
      },
    });
  };

  const samplePreviewRuns = useMemo(
    () =>
      parseTheaterInlineRuns(TYPOGRAPHY_PREVIEW_SAMPLE, {
        worldbookTerms: typography.worldbookGlossEnabled ? TYPOGRAPHY_PREVIEW_TERMS : undefined,
        inferActionDialogue: typography.inferActionDialogue,
      }),
    [typography.worldbookGlossEnabled, typography.inferActionDialogue],
  );

  return (
    <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 overflow-y-auto p-3.5 lg:overflow-hidden lg:grid-cols-[minmax(0,1.2fr)_minmax(280px,0.8fr)]">
      {/* Left: Reference Palettes + Global Size + Per-Role Ink Controls */}
      <div className={`${cardBg} flex min-h-0 flex-col overflow-hidden`}>
        <div className="min-h-0 flex-1 space-y-4 overflow-y-auto p-3.5">
          {/* Reference Palette Presets */}
          <div>
            <div className="mb-2 flex items-center justify-between">
              <span className="text-[13.5px] font-medium text-[#3A2C1D]">
                参考色盘方案（一键切换，随时可微调任意单项）
              </span>
              <button
                type="button"
                onClick={() => {
                  updateTypography(createDefaultTypographyConfig());
                  void theaterApi
                    .setTypographyGuide(false)
                    .then(() => reloadAll())
                    .catch(() => {
                      /* non-fatal */
                    });
                  showFlash("已恢复默认「四墨典籍」排版");
                }}
                className={btnInk}
              >
                恢复默认
              </button>
            </div>
            <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
              {TYPOGRAPHY_PALETTE_PRESETS.map((p) => {
                const active = typography.presetId === p.id;
                const dots = isDarkCodex
                  ? (darkPresetPreviewDots[p.id] ?? p.previewDots)
                  : p.previewDots;
                return (
                  <button
                    key={p.id}
                    type="button"
                    onClick={() => updateTypography(applyPalettePreset(typography, p.id))}
                    className={`rounded-[8px] border p-2.5 text-left transition-colors cursor-pointer ${
                      active
                        ? "border-[#9C3B3B] bg-[#F4E3D7]/70"
                        : "border-[#E4D6BA] bg-[#FFFDF8] hover:border-[#C5AE86]"
                    }`}
                  >
                    <div className="flex items-center justify-between gap-1">
                      <span className="text-[13px] font-medium text-[#2C2116]">{p.name}</span>
                      <span className="flex items-center gap-1">
                        {dots.map((hex, i) => (
                          <span
                            key={i}
                            className={`h-2.5 w-2.5 rounded-full border ${
                              isDarkCodex ? "border-white/25" : "border-black/15"
                            }`}
                            style={{ backgroundColor: hex }}
                          />
                        ))}
                      </span>
                    </div>
                    <div className="mt-1 line-clamp-2 text-[12px] leading-snug text-[#7D694F]">
                      {p.hint}
                    </div>
                  </button>
                );
              })}
            </div>
          </div>

          {/* Global Reading Size, Line Height & Worldbook Gloss */}
          <div className="rounded-[8px] border border-[#E5D7BC] bg-[#F7EFE0]/70 p-3.5">
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <div>
                <div className="mb-1 flex items-center justify-between text-[12.5px] text-[#5A4731]">
                  <span>正文字号</span>
                  <span className="font-mono">{typography.baseFontSize.toFixed(1)} px</span>
                </div>
                <input
                  type="range"
                  min="13"
                  max="21"
                  step="0.5"
                  className="w-full cursor-pointer accent-[#8E3535]"
                  value={typography.baseFontSize}
                  onChange={(e) =>
                    updateTypography({
                      ...typography,
                      baseFontSize: Number(e.target.value),
                    })
                  }
                />
              </div>
              <div>
                <div className="mb-1 flex items-center justify-between text-[12.5px] text-[#5A4731]">
                  <span>行距疏密</span>
                  <span className="font-mono">{typography.lineHeight.toFixed(2)}</span>
                </div>
                <input
                  type="range"
                  min="1.55"
                  max="2.2"
                  step="0.05"
                  className="w-full cursor-pointer accent-[#8E3535]"
                  value={typography.lineHeight}
                  onChange={(e) =>
                    updateTypography({
                      ...typography,
                      lineHeight: Number(e.target.value),
                    })
                  }
                />
              </div>
            </div>

            <div className="mt-2.5 space-y-2 border-t border-[#E4D5B8] pt-2.5 text-[12.5px]">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <label className="inline-flex cursor-pointer items-center gap-1.5 text-[#4C3B28]">
                  <input
                    type="checkbox"
                    className={checkCls}
                    checked={typography.inferActionDialogue}
                    onChange={(e) =>
                      updateTypography({
                        ...typography,
                        inferActionDialogue: e.target.checked,
                      })
                    }
                  />
                  自动识别括号动作外的裸台词为角色对白（兼容不写引号的剧本式回复）
                </label>
              </div>

              <div className="flex flex-wrap items-center justify-between gap-2">
                <label className="inline-flex cursor-pointer items-center gap-1.5 text-[#4C3B28]">
                  <input
                    type="checkbox"
                    className={checkCls}
                    checked={typography.worldbookGlossEnabled}
                    onChange={(e) =>
                      updateTypography({
                        ...typography,
                        worldbookGlossEnabled: e.target.checked,
                      })
                    }
                  />
                  正文自动着色标注世界书与动态实体（物品 / 地点 / 人物 + 悬停查看注脚）
                </label>
                {typography.worldbookGlossEnabled && (
                  <label className="inline-flex items-center gap-1.5 text-[12px] text-[#6E5A42]">
                    <span>典籍注脚墨色</span>
                    <input
                      type="color"
                      value={typography.worldbookGlossColor}
                      onChange={(e) =>
                        updateTypography({
                          ...typography,
                          worldbookGlossColor: e.target.value,
                        })
                      }
                      className="h-5 w-6 cursor-pointer rounded border border-[#D4C2A2] bg-transparent p-0"
                    />
                  </label>
                )}
              </div>

              <div className="flex flex-col gap-1 border-t border-[#E8DAC0]/70 pt-2">
                <label className="inline-flex cursor-pointer items-center gap-1.5 text-[#4C3B28]">
                  <input
                    type="checkbox"
                    className={checkCls}
                    checked={typography.injectTypographyGuide}
                    onChange={(e) => {
                      const nextEnabled = e.target.checked;
                      updateTypography({
                        ...typography,
                        injectTypographyGuide: nextEnabled,
                      });
                      void theaterApi
                        .setTypographyGuide(nextEnabled)
                        .then(() => {
                          setNotice(
                            nextEnabled
                              ? "已开启外部预设标点提示注入（模型将用『』标物品/专名、【】标场景抬头）"
                              : "已关闭外部预设标点提示注入",
                          );
                          return onRefreshState?.();
                        })
                        .catch((err) => {
                          setNotice(`同步标点提示开关失败：${String(err)}`);
                        });
                    }}
                  />
                  向外部预设注入语义标点引导（提示模型用『』标关键物品/法术/专名、【】标场景抬头）
                </label>
                <p className="pl-5 text-[12px] leading-relaxed text-[#836F54]">
                  默认关闭；内置预设已自带该约定。使用 Meowssiah 等外部预设时可按需开启——注入位于静态系统前缀，首次开关会刷新一次云端 Prompt Cache，后续轮次保持高命中。
                </p>
              </div>

              {/* Tactile Acoustic Foley & Custom Sample-Pack Extensibility */}
              <div className="space-y-2 border-t border-[#E8DAC0] pt-2.5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="font-medium text-[#4C3B28]">
                    交互音效与可扩展音色包（物理声学 / 真实采样槽位）
                  </span>
                  <div className="flex flex-wrap items-center gap-1.5">
                    {(
                      [
                        ["click_primary", "试听轻点"],
                        ["page_forward", "试听翻页"],
                        ["seal", "试听落印"],
                      ] as const
                    ).map(([cue, lbl]) => (
                      <button
                        key={cue}
                        type="button"
                        onClick={() => theaterFoley.playCue(cue, { forcePreview: true })}
                        className="rounded border border-[#D4C09B] bg-[#FBF6EA] px-2.5 py-0.5 text-[12px] text-[#5B452E] hover:border-[#8E3535] hover:text-[#7D2828] cursor-pointer"
                      >
                        {lbl}
                      </button>
                    ))}
                  </div>
                </div>

                <div className="flex flex-wrap items-center gap-2">
                  <div className="inline-flex items-center gap-1 rounded-[8px] border border-[#DFCEA9] bg-[#F4EAD6]/70 p-0.5 text-[12px]">
                    {BUILTIN_FOLEY_PROFILES.map((prof) => {
                      const active = typography.foleyProfile === prof.id;
                      return (
                        <button
                          key={prof.id}
                          type="button"
                          title={prof.hint}
                          onClick={() => {
                            updateTypography({ ...typography, foleyProfile: prof.id });
                            theaterFoley.setConfig({
                              profile: prof.id,
                              volume: typography.foleyVolume,
                            });
                            if (prof.id !== "silent") {
                              theaterFoley.playCue("click_soft", { forcePreview: true });
                            }
                          }}
                          className={`rounded-[6px] px-2.5 py-0.5 transition-colors cursor-pointer ${
                            active
                              ? "bg-[#3B2E24] font-medium text-[#FBF5E8]"
                              : "text-[#6D5B47] hover:text-[#2B231E]"
                          }`}
                        >
                          {prof.label}
                        </button>
                      );
                    })}
                  </div>

                  {typography.foleyProfile !== "silent" && (
                    <label className="inline-flex items-center gap-2 text-[12px] text-[#6E5A42]">
                      <span>音量 {Math.round(typography.foleyVolume * 100)}%</span>
                      <input
                        type="range"
                        min={0}
                        max={1}
                        step={0.05}
                        value={typography.foleyVolume}
                        onChange={(e) => {
                          const nextVol = Number(e.target.value);
                          updateTypography({ ...typography, foleyVolume: nextVol });
                          theaterFoley.setConfig({
                            profile: typography.foleyProfile,
                            volume: nextVol,
                          });
                        }}
                        className="w-24 accent-[#8E3535] cursor-pointer"
                      />
                    </label>
                  )}
                </div>

                <div className="flex flex-wrap items-center gap-1.5 text-[12px] text-[#7D6A50]">
                  <span>挂载真实音频采样（.wav/.ogg/.mp3）：</span>
                  {(
                    [
                      ["click_soft", "轻点"],
                      ["page_forward", "翻页"],
                      ["seal", "落印"],
                    ] as const
                  ).map(([cue, lbl]) => (
                    <label
                      key={`custom-sample-${cue}`}
                      className="inline-flex cursor-pointer items-center gap-1 rounded border border-[#D4C09B] bg-[#FFFDF8] px-2.5 py-0.5 text-[#5B452E] hover:border-[#8E3535]"
                    >
                      <span>
                        {customFoleyNames[cue] ? `${lbl}: ${customFoleyNames[cue]}` : `替换${lbl}`}
                      </span>
                      <input
                        type="file"
                        accept="audio/wav,audio/ogg,audio/mpeg,.wav,.ogg,.mp3"
                        className="hidden"
                        onChange={(e) => {
                          const f = e.target.files?.[0];
                          e.target.value = "";
                          if (!f) return;
                          void f.arrayBuffer().then(async (buf) => {
                            const ok = await theaterFoley.loadCustomSample(cue, buf, f.name);
                            if (ok) {
                              setCustomFoleyNames(theaterFoley.getCustomSampleNames());
                              theaterFoley.playCue(cue, { forcePreview: true });
                              setNotice(`已为「${lbl}」挂载自定义音频采样：${f.name}`);
                            } else {
                              setNotice(`音频解码失败：${f.name}`);
                            }
                          });
                        }}
                      />
                    </label>
                  ))}
                </div>
              </div>

              <div className="flex flex-wrap items-center gap-x-4 gap-y-1.5 border-t border-[#E8DAC0] pt-2">
                <label className="inline-flex cursor-pointer items-center gap-1.5 text-[#4C3B28]">
                  <input
                    type="checkbox"
                    className={checkCls}
                    checked={typography.showThinkingPanel}
                    onChange={(e) =>
                      updateTypography({
                        ...typography,
                        showThinkingPanel: e.target.checked,
                      })
                    }
                  />
                  显示思考链「✦ 思绪折页」
                </label>
                <label className="inline-flex cursor-pointer items-center gap-1.5 text-[#4C3B28]">
                  <input
                    type="checkbox"
                    className={checkCls}
                    checked={typography.showModelLogo}
                    onChange={(e) =>
                      updateTypography({
                        ...typography,
                        showModelLogo: e.target.checked,
                      })
                    }
                  />
                  显示模型厂商 Logo
                </label>
                <label className="inline-flex cursor-pointer items-center gap-1.5 text-[#4C3B28]">
                  <input
                    type="checkbox"
                    className={checkCls}
                    checked={typography.showMetricsFooter}
                    onChange={(e) =>
                      updateTypography({
                        ...typography,
                        showMetricsFooter: e.target.checked,
                      })
                    }
                  />
                  显示消耗 / TPS / 缓存 / 费用铭文
                </label>
                <div className="inline-flex items-center gap-1.5 text-[12px] text-[#6E5A42]">
                  <span>计价币种</span>
                  <Select
                    tone={selectTone}
                    size="xs"
                    aria-label="计价币种"
                    className="w-auto min-w-[138px]"
                    value={typography.currencyUnit}
                    onChange={(val) =>
                      updateTypography({
                        ...typography,
                        currencyUnit: val === "USD" ? "USD" : "CNY",
                      })
                    }
                    options={[
                      { value: "CNY", label: `¥ 人民币 (按 ${typography.cnyRate})` },
                      { value: "USD", label: "$ 美元" },
                    ]}
                  />
                </div>
              </div>

              {/* Illustrated Novel Layout & Frame Style Controls */}
              <div
                data-testid="typography-illustrated-novel-section"
                className="space-y-2.5 border-t border-[#E8DAC0] pt-3"
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="text-[13px] font-medium text-[#3A2C1D]">
                    插画小说排版
                  </span>
                  <span className="text-[11.5px] text-[#8A7557]">
                    图文环绕、画框质感与移动端自适应（点击插画底部可单独切换单图排版）
                  </span>
                </div>

                <div className="flex flex-wrap items-center gap-2">
                  <span className="text-[12px] text-[#6E5A42]">插画布局</span>
                  <div className="inline-flex flex-wrap items-center gap-1 rounded-[8px] border border-[#DFCEA9] bg-[#F4EAD6]/70 p-0.5 text-[12px]">
                    {ILLUSTRATION_LAYOUT_MODE_OPTIONS.map((opt) => {
                      const active = typography.illustrationLayoutMode === opt.value;
                      return (
                        <button
                          key={opt.value}
                          type="button"
                          title={opt.hint}
                          aria-pressed={active}
                          data-testid={`illus-layout-mode-${opt.value}`}
                          onClick={() => {
                            theaterFoley.playClick("soft");
                            updateTypography({
                              ...typography,
                              illustrationLayoutMode: opt.value,
                            });
                          }}
                          className={`rounded-[6px] px-2.5 py-0.5 transition-colors cursor-pointer ${
                            active
                              ? "bg-[#3B2E24] font-medium text-[#FBF5E8]"
                              : "text-[#6D5B47] hover:text-[#2B231E]"
                          }`}
                        >
                          {opt.label}
                        </button>
                      );
                    })}
                  </div>
                </div>

                <div className="space-y-1.5">
                  <div className="flex flex-wrap items-center justify-between gap-2 text-[12px] text-[#6E5A42]">
                    <span>画框风格</span>
                    {typography.illustrationFrameStyle === "auto" && (
                      <span className="text-[11px] text-[#8E7858]">
                        当前题材匹配：
                        {ILLUSTRATION_FRAME_STYLE_OPTIONS.find(
                          (o) => o.value === resolvedPreviewFrameStyle,
                        )?.label ?? resolvedPreviewFrameStyle}
                      </span>
                    )}
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {ILLUSTRATION_FRAME_STYLE_OPTIONS.map((opt) => {
                      const active = typography.illustrationFrameStyle === opt.value;
                      return (
                        <button
                          key={opt.value}
                          type="button"
                          title={opt.hint}
                          aria-pressed={active}
                          data-testid={`illus-frame-style-${opt.value}`}
                          onClick={() => {
                            theaterFoley.playClick("soft");
                            updateTypography({
                              ...typography,
                              illustrationFrameStyle: opt.value,
                            });
                          }}
                          className={`rounded-[7px] border px-2.5 py-1 text-[11.5px] transition-colors cursor-pointer ${
                            active
                              ? "border-[#8E3535] bg-[#3B2E24] font-medium text-[#FBF5E8]"
                              : "border-[#DECBA6] bg-[#FFFDF8] text-[#5B452E] hover:border-[#B8965E]"
                          }`}
                        >
                          {opt.label}
                        </button>
                      );
                    })}
                  </div>
                </div>

                {/* Live Mini Preview of Selected Illustration Layout & Frame */}
                <div
                  data-testid="illus-style-live-preview"
                  className="theater-novel-prose-flow rounded-[9px] border p-3 text-[12px] leading-[1.72]"
                  style={{
                    backgroundColor: previewIsDark ? "#1B1D22" : "#FBF7EE",
                    borderColor: previewIsDark ? "rgba(148, 163, 184, 0.26)" : "#E2D2B2",
                    color: previewTypography.roles.narration.color,
                  }}
                >
                  {typography.illustrationLayoutMode === "text_only" ? (
                    <div
                      className={`mb-2 inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[11px] ${
                        previewIsDark
                          ? "border-white/15 bg-white/5 text-[#9CA3AF]"
                          : "border-[#D9C6A3] bg-[#F5ECD9] text-[#7D6950]"
                      }`}
                    >
                      <span>纯文字阅读已开启 · 舞台正文中所有行内插画将自动隐藏</span>
                    </div>
                  ) : (
                    <figure
                      className={`theater-novel-illus theater-novel-frame--${resolvedPreviewFrameStyle} ${
                        previewIsDark ? "is-dark" : ""
                      }`}
                      style={{
                        float:
                          typography.illustrationLayoutMode === "illustrated_novel"
                            ? "right"
                            : "none",
                        width:
                          typography.illustrationLayoutMode === "illustrated_novel"
                            ? "128px"
                            : "210px",
                        margin:
                          typography.illustrationLayoutMode === "illustrated_novel"
                            ? "0.1rem 0 0.45rem 0.9rem"
                            : "0 auto 0.65rem",
                        clear:
                          typography.illustrationLayoutMode === "classic" ? "both" : undefined,
                      }}
                    >
                      {resolvedPreviewFrameStyle === "dossier" && (
                        <div className="theater-novel-illus-dossier-bar">
                          <span>FIG.01</span>
                          <span>ARCHIVE</span>
                        </div>
                      )}
                      {resolvedPreviewFrameStyle === "holo" && (
                        <div className="theater-novel-illus-holo-bar">
                          <span>OPTIC // 01</span>
                          <span>SYNC</span>
                        </div>
                      )}
                      <div className="theater-novel-illus-frame">
                        <div
                          className="theater-novel-illus-media"
                          style={{
                            aspectRatio: "4 / 3",
                            background: previewIsDark
                              ? "linear-gradient(135deg, #273248 0%, #3F2C43 52%, #1E2430 100%)"
                              : "linear-gradient(135deg, #E8D5B7 0%, #C9A97E 48%, #7E6249 100%)",
                          }}
                        >
                          <div className="flex h-full w-full flex-col items-center justify-center gap-0.5 text-[10px] tracking-[0.14em] uppercase opacity-80">
                            <span
                              style={{
                                color: previewIsDark ? "#E5D0A8" : "#FFFDF8",
                              }}
                            >
                              ✦ SCENE 01
                            </span>
                          </div>
                        </div>
                        {resolvedPreviewFrameStyle === "ink" && (
                          <span className="theater-novel-illus-ink-seal" aria-hidden="true">
                            绘
                          </span>
                        )}
                      </div>
                      <figcaption className="theater-novel-illus-caption">
                        <span>暮色钟楼下的重逢</span>
                      </figcaption>
                    </figure>
                  )}
                  <p className="m-0">
                    黄昏的钟声从石阶尽头缓缓荡开，微风拂过敞开的羊皮书页。插画环绕排版会让行内插图自然嵌入段落侧翼，正文如轻小说插页般流淌其旁；切换至窄屏时将自动平滑退回全宽居中，不产生横向溢出。
                  </p>
                </div>
              </div>
            </div>
          </div>

          {/* Per-Semantic-Role Customizer */}
          <div className="space-y-2">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="text-[13.5px] font-medium text-[#3A2C1D]">
                分项文本样式（颜色 / 粗体 / 斜体 / 下划线 / 微底纹 / 字号比例）
              </span>
              {isDarkCodex && (
                <span className="text-[12px] text-[#8E7858]">
                  当前为暗夜模式 · 墨色已自动按所选色相提亮适配
                </span>
              )}
            </div>
            {SEMANTIC_ROLE_META.map(({ key, label, tokenHint }) => {
              const st = typography.roles[key];
              const displaySt = isDarkCodex ? darkAdaptedTypography.roles[key] : st;
              return (
                <div
                  key={key}
                  className="rounded-[8px] border border-[#E4D5B8] bg-[#FFFDF8] p-3"
                >
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex items-baseline gap-2">
                      <span
                        data-testid={`typography-role-label-${key}`}
                        className={
                          displaySt.subtleBg
                            ? "rounded-[4px] px-1.5 py-[1px] text-[13.5px]"
                            : "text-[13.5px]"
                        }
                        style={{
                          color: displaySt.color,
                          fontWeight: displaySt.bold ? (key === "dialogue" ? 500 : 600) : 400,
                          fontStyle: displaySt.italic ? "italic" : "normal",
                          textDecoration: displaySt.underline ? "underline dotted" : "none",
                          backgroundColor: displaySt.subtleBg
                            ? `${displaySt.color}18`
                            : undefined,
                        }}
                      >
                        {label}
                      </span>
                      <span className="text-[12px] text-[#8E7858]">{tokenHint}</span>
                    </div>

                    <div className="flex flex-wrap items-center gap-1.5 text-[12px]">
                      <button
                        type="button"
                        onClick={() => updateRoleStyle(key, { bold: !st.bold })}
                        className={`rounded border px-2 py-0.5 font-semibold transition-colors cursor-pointer ${
                          st.bold
                            ? "border-[#8E3535] bg-[#F5E1DC] text-[#7D2828]"
                            : "border-[#DDD0B6] bg-[#FAF4E8] text-[#6E5C45]"
                        }`}
                        title="切换粗体"
                      >
                        B 粗体
                      </button>
                      <button
                        type="button"
                        onClick={() => updateRoleStyle(key, { italic: !st.italic })}
                        className={`rounded border px-2 py-0.5 italic transition-colors cursor-pointer ${
                          st.italic
                            ? "border-[#8E3535] bg-[#F5E1DC] text-[#7D2828]"
                            : "border-[#DDD0B6] bg-[#FAF4E8] text-[#6E5C45]"
                        }`}
                        title="切换斜体"
                      >
                        I 斜体
                      </button>
                      <button
                        type="button"
                        onClick={() => updateRoleStyle(key, { underline: !st.underline })}
                        className={`rounded border px-2 py-0.5 underline transition-colors cursor-pointer ${
                          st.underline
                            ? "border-[#8E3535] bg-[#F5E1DC] text-[#7D2828]"
                            : "border-[#DDD0B6] bg-[#FAF4E8] text-[#6E5C45]"
                        }`}
                        title="切换下划线"
                      >
                        U 划线
                      </button>
                      <button
                        type="button"
                        onClick={() => updateRoleStyle(key, { subtleBg: !st.subtleBg })}
                        className={`rounded border px-2 py-0.5 transition-colors cursor-pointer ${
                          st.subtleBg
                            ? "border-[#8E3535] bg-[#F5E1DC] text-[#7D2828]"
                            : "border-[#DDD0B6] bg-[#FAF4E8] text-[#6E5C45]"
                        }`}
                        title="切换淡纸底纹"
                      >
                        微底纹
                      </button>
                      <Select
                        tone={selectTone}
                        size="xs"
                        aria-label={`${label} 相对正文字号缩放`}
                        className="w-auto min-w-[72px]"
                        value={String(st.fontScale)}
                        onChange={(val) => updateRoleStyle(key, { fontScale: Number(val) })}
                        title="相对正文字号缩放"
                        options={[
                          { value: "0.9", label: "90%" },
                          { value: "0.95", label: "95%" },
                          { value: "0.97", label: "97%" },
                          { value: "1", label: "100%" },
                          { value: "1.02", label: "102%" },
                          { value: "1.05", label: "105%" },
                          { value: "1.1", label: "110%" },
                        ]}
                      />
                    </div>
                  </div>

                  {/* Ink swatches + free color picker */}
                  <div className="mt-2 flex flex-wrap items-center gap-1.5">
                    {PARCHMENT_INK_SWATCHES.map((sw) => {
                      const selected = st.color.toLowerCase() === sw.hex.toLowerCase();
                      return (
                        <button
                          key={sw.hex}
                          type="button"
                          onClick={() => updateRoleStyle(key, { color: sw.hex })}
                          title={`${sw.name} (${sw.hex})`}
                          className={`h-5 w-5 rounded-full border transition-transform cursor-pointer ${
                            selected
                              ? isDarkCodex
                                ? "scale-110 border-white ring-2 ring-[#E2C287]"
                                : "scale-110 border-[#2B1F16] ring-2 ring-[#C5A265]"
                              : isDarkCodex
                                ? "border-white/30 hover:scale-105"
                                : "border-black/20 hover:scale-105"
                          }`}
                          style={{ backgroundColor: sw.hex }}
                        />
                      );
                    })}
                    <label
                      className="ml-1 inline-flex cursor-pointer items-center gap-1 rounded border border-[#DDD0B6] bg-[#FAF4E8] px-2 py-0.5 text-[12px] text-[#6B5842]"
                      title={
                        isDarkCodex
                          ? `自由取色（原色 ${st.color.toUpperCase()} · 暗夜适配 ${displaySt.color.toUpperCase()}）`
                          : "自由取色"
                      }
                    >
                      <input
                        type="color"
                        value={st.color}
                        onChange={(e) => updateRoleStyle(key, { color: e.target.value })}
                        className="h-3.5 w-4 cursor-pointer border-0 bg-transparent p-0"
                      />
                      <span className="font-mono">{st.color.toUpperCase()}</span>
                    </label>
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      </div>

      {/* Right: Real-time Sample Page Preview (`暗夜实景` / `羊皮纸实景`) */}
      <div className={`${cardBg} flex min-h-0 flex-col overflow-hidden p-4`}>
        <div className="mb-2 flex flex-wrap items-center justify-between gap-2 border-b border-[#E3D3B3] pb-2">
          <div className="flex flex-col">
            <span className="text-[13.5px] font-semibold text-[#2E2317]">
              {previewIsDark ? "暗夜实景样张预览" : "羊皮纸实景样张预览"}
            </span>
            <span className="text-[12px] text-[#8A7557]">
              实时同步至《妮可冒险谭》· 悬停虚线词可看世界书注脚
            </span>
          </div>
          <div
            role="group"
            aria-label="预览底色切换"
            className="inline-flex shrink-0 items-center gap-0.5 rounded-[7px] border p-0.5 text-[12px]"
            style={{
              backgroundColor: isDarkCodex ? "#17191E" : "rgba(244, 234, 214, 0.78)",
              borderColor: isDarkCodex ? "rgba(148, 163, 184, 0.28)" : "#DFCEA9",
            }}
          >
            <button
              type="button"
              data-testid="typography-preview-toggle-dark"
              aria-pressed={previewIsDark}
              onClick={() => setPreviewSurfaceOverride("dark")}
              className="rounded-[5px] px-2 py-0.5 transition-colors cursor-pointer"
              style={
                previewIsDark
                  ? {
                      backgroundColor: isDarkCodex ? "#E2C287" : "#252932",
                      color: isDarkCodex ? "#15171C" : "#F3F4F6",
                      fontWeight: 600,
                    }
                  : {
                      backgroundColor: "transparent",
                      color: isDarkCodex ? "#9CA3AF" : "#6D5B47",
                    }
              }
            >
              暗夜实景
            </button>
            <button
              type="button"
              data-testid="typography-preview-toggle-parchment"
              aria-pressed={!previewIsDark}
              onClick={() => setPreviewSurfaceOverride("parchment")}
              className="rounded-[5px] px-2 py-0.5 transition-colors cursor-pointer"
              style={
                !previewIsDark
                  ? {
                      backgroundColor: isDarkCodex ? "#E2C287" : "#3B2E24",
                      color: isDarkCodex ? "#15171C" : "#FBF5E8",
                      fontWeight: 600,
                    }
                  : {
                      backgroundColor: "transparent",
                      color: isDarkCodex ? "#9CA3AF" : "#6D5B47",
                    }
              }
            >
              羊皮纸实景
            </button>
          </div>
        </div>
        <div
          data-testid="typography-preview-box"
          data-preview-surface={previewIsDark ? "dark" : "parchment"}
          className="min-h-0 flex-1 overflow-y-auto rounded-[10px] border p-4 whitespace-pre-wrap shadow-inner"
          style={{
            backgroundColor: previewIsDark ? "#1B1D22" : "#FBF7EE",
            borderColor: previewIsDark ? "rgba(148, 163, 184, 0.26)" : "#E2D2B2",
            color: previewTypography.roles.narration.color,
            fontSize: `${typography.baseFontSize}px`,
            lineHeight: typography.lineHeight,
          }}
        >
          {samplePreviewRuns.map((run, idx) =>
            renderTheaterStyledRun(
              run,
              run.text,
              `tp-${idx}`,
              previewTypography,
              undefined,
              false,
              previewIsDark,
            ),
          )}
        </div>
        <div className="mt-2.5 text-[12px] leading-relaxed text-[#7D6950]">
          注：暗夜与自适应舞台会自动按所选色相提升亮度以保证可读性；角色卡若自带显式{" "}
          <code className="font-mono">&lt;font color&gt;</code> 或{" "}
          <code className="font-mono">&lt;span style=&quot;color&quot;&gt;</code>{" "}
          标签，将自动优先保留卡片原色并适配当前明暗对比度。
        </div>
      </div>
    </div>
  );
}
