/**
 * Tier 2 skin-agnostic UI primitives shared by both `GrimoirePageRenderer` and
 * `TavernCompatRenderer`.
 *
 * Strictly zero `TheaterHtmlWidget` / `<iframe>` imports here so `GrimoirePageRenderer`
 * preserves its zero-iframe bundle & static-check invariant.
 */

import React, { useEffect, useMemo, useState } from "react";
import type { TheaterInlineIllustration } from "../../../Service/theaterApi";
import { theaterFoley } from "../theaterFoley";
import { ReaderWaveformIcon } from "../TheaterReaderBar";
import {
  sanitizePresetMetaLightHtml,
  type TheaterPresetMetaNote,
  type TheaterStatusBlock,
  type TheaterWorldbookGlossTerm,
} from "../theaterRichText";
import type { TheaterTypographyConfig } from "../theaterTypography";
import { TheaterInlineIllustrationCard } from "./TheaterInlineIllustrationCard";
import {
  resolveIllustrationLayout,
  type TheaterConcreteIllustrationFrameStyle,
  type TheaterIllustrationLayoutMode,
  type TheaterIllustrationLayoutOverride,
} from "./illustratedNovelStyle";
import {
  TheaterInkBleedText,
  TheaterStaticRichText,
  TheaterStatusCard,
} from "./theaterRenderPrimitives";

// ── 1. TheaterEmptyOpeningGuard ─────────────────────────────────────────────────────────────

export interface TheaterEmptyOpeningGuardConfig {
  kind: "interactive_launcher" | "prompt_seed" | "unsupported_placeholder";
  widgetName?: string;
  rawSnippet?: string;
  hasAlternativeOpenings: boolean;
  onSwitchToTavernCompat?: () => void;
  onOpenOpeningPicker?: () => void;
  onGeneratePromptSeed?: () => void;
}

export interface TheaterEmptyOpeningGuardProps {
  guard: TheaterEmptyOpeningGuardConfig;
  variant: "grimoire" | "tavern_compat";
  isDarkSurface: boolean;
}

/**
 * Shared CAPUT 1 opening guard banner for interactive launchers, AI prompt-seed openings,
 * and SillyTavern host-DOM script placeholders. Preserves exact light/dark/parchment styling
 * for both Grimoire and TavernCompat renderers.
 */
export const TheaterEmptyOpeningGuard: React.FC<TheaterEmptyOpeningGuardProps> = ({
  guard,
  variant,
  isDarkSurface,
}) => {
  if (variant === "tavern_compat") {
    const isPromptSeed = guard.kind === "prompt_seed";
    return (
      <div
        onClick={(e) => e.stopPropagation()}
        className={`tavern-prose-column my-2 rounded-[11px] border px-4 py-3 text-[12.5px] leading-relaxed shadow-[0_3px_12px_rgba(72,54,34,0.08)] ${
          isDarkSurface
            ? isPromptSeed
              ? "border-amber-400/35 bg-[#1F2229]/95 text-[#E5E7EB]"
              : "border-rose-400/35 bg-[#231D20]/95 text-[#E5E7EB]"
            : isPromptSeed
              ? "border-[#C5A265]/65 bg-[#FAF3E4]/95 text-[#4E351B]"
              : "border-[#C67B5C]/55 bg-[#FBF1EA]/95 text-[#5C2B1C]"
        }`}
      >
        <div
          className={`flex items-center gap-2 font-semibold ${
            isDarkSurface
              ? isPromptSeed
                ? "text-amber-300"
                : "text-rose-300"
              : isPromptSeed
                ? "text-[#70441A]"
                : "text-[#7A2A1C]"
          }`}
        >
          <span>✦</span>
          <span>
            {isPromptSeed
              ? "AI 触发型短指令开场白（点击下方按钮即可现场生成开场剧情）"
              : "当前开场白为酒馆宿主脚本占位符（无正文内容）"}
          </span>
        </div>
        <p className="mt-1 text-[12px] opacity-90">
          {isPromptSeed ? (
            <>
              本条短指令为「
              <span className="font-medium">{guard.rawSnippet}</span>
              」，用于命中卡内对应世界书并由模型现场生成开场白。
            </>
          ) : (
            <>
              原始开场标记为{" "}
              <code
                className={`rounded px-1 py-0.5 font-mono text-[11px] ${
                  isDarkSurface ? "bg-white/10 text-[#F3F4F6]" : "bg-[#F3DFD4]"
                }`}
              >
                {guard.rawSnippet || "(空)"}
              </code>
              ，该类卡片依赖 SillyTavern 宿主扩展（<code>tavern_helper.scripts</code>）直接改写网页 DOM，未提供常规正则前端或纯文本正文。
              {guard.hasAlternativeOpenings
                ? " 该角色卡另附有可游玩的正文开场白，建议立即切换："
                : " 你仍可直接在下方输入框发送开场行动开始剧情，或切换到其他角色卡。"}
            </>
          )}
        </p>
        <div className="mt-2.5 flex flex-wrap items-center gap-2">
          {isPromptSeed && guard.onGeneratePromptSeed && (
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("brass");
                guard.onGeneratePromptSeed?.();
              }}
              className="rounded-md bg-[#9E3B49] px-3 py-1 text-[11.5px] font-medium text-[#FDF8EE] hover:bg-[#842D39] cursor-pointer"
            >
              ✦ 按此指令生成开场剧情
            </button>
          )}
          {guard.hasAlternativeOpenings && guard.onOpenOpeningPicker && (
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                guard.onOpenOpeningPicker?.();
              }}
              className={`rounded-md px-3 py-1 text-[11.5px] font-medium cursor-pointer ${
                isPromptSeed
                  ? "border border-[#C2A06A]/75 bg-[#FFFBF2] text-[#634423] hover:border-[#9E3B49] hover:text-[#8A2634]"
                  : "bg-[#9E3B49] text-[#FDF8EE] hover:bg-[#842D39]"
              }`}
            >
              {isPromptSeed ? "切换其他开场白" : "预览并切换至正文开场白"}
            </button>
          )}
        </div>
      </div>
    );
  }

  return (
    <div
      onClick={(e) => e.stopPropagation()}
      className={`my-2 rounded-[11px] border px-4 py-3.5 text-[12.5px] leading-relaxed ${
        isDarkSurface
          ? "border-amber-400/30 bg-[#1E2128]/95 text-[#E5E7EB] shadow-[0_3px_12px_rgba(0,0,0,0.32)]"
          : "border-[#C8AE82]/80 bg-[#FAF3E4]/95 text-[#463626] shadow-[0_3px_12px_rgba(72,54,34,0.07)]"
      }`}
    >
      <div
        className={`flex items-center gap-2 font-semibold ${
          isDarkSurface ? "text-[#F3F4F6]" : "text-[#2E2118]"
        }`}
      >
        <span className={isDarkSurface ? "text-[#F2A8B0]" : "text-[#9E3B49]"}>✦</span>
        <span>
          {guard.kind === "interactive_launcher"
            ? `本页为交互式开局入口${guard.widgetName ? `（「${guard.widgetName}」）` : ""}，不含纯文本正文`
            : guard.kind === "prompt_seed"
              ? "本页为 AI 触发型短指令开场白"
              : "本页仅包含酒馆宿主脚本占位符，无独立正文"}
        </span>
      </div>
      <p className={`mt-1.5 text-[12px] ${isDarkSurface ? "text-[#B6C0CE]" : "text-[#6B5741]"}`}>
        {guard.kind === "interactive_launcher"
          ? "你当前处于「书卷视图」（纯羊皮纸排版，不挂载卡内 HTML/JS 界面），因此该页的正文区为空。切回「酒馆原版」即可正常显示开局选单，或直接改选该卡的正文开场白。"
          : guard.kind === "prompt_seed"
            ? `短指令「${guard.rawSnippet || ""}」用于触发卡内对应世界书并由模型现场生成开场剧情。点击下方按钮即可立即生成。`
            : `该开场白原始标记为「${guard.rawSnippet || "(空)"}」，依赖 SillyTavern 宿主扩展注入页面。${
                guard.hasAlternativeOpenings
                  ? "该卡另附有可读正文开场白，点击下方按钮即可预览并切换。"
                  : "你也可以直接在下方输入框写下开场行动开始游玩。"
              }`}
      </p>
      <div className="mt-2.5 flex flex-wrap items-center gap-2">
        {guard.kind === "prompt_seed" && guard.onGeneratePromptSeed && (
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("brass");
              guard.onGeneratePromptSeed?.();
            }}
            className="rounded-md bg-[#9E3B49] px-3 py-1 text-[11.5px] font-medium text-[#FDF8EE] hover:bg-[#842D39] cursor-pointer"
          >
            ✦ 按此指令生成开场剧情
          </button>
        )}
        {guard.kind === "interactive_launcher" && guard.onSwitchToTavernCompat && (
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("brass");
              guard.onSwitchToTavernCompat?.();
            }}
            className="rounded-md bg-[#38487E] px-3 py-1 text-[11.5px] font-medium text-[#FDF8EE] hover:bg-[#2C3A68] cursor-pointer"
          >
            切回「酒馆原版」显示交互页
          </button>
        )}
        {guard.hasAlternativeOpenings && guard.onOpenOpeningPicker && (
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
              guard.onOpenOpeningPicker?.();
            }}
            className={`rounded-md border px-3 py-1 text-[11.5px] font-medium cursor-pointer ${
              isDarkSurface
                ? "border-white/20 bg-white/8 text-[#E5E7EB] hover:border-amber-300/60 hover:bg-white/14"
                : "border-[#B8965E]/70 bg-[#FFFBF2] text-[#6C3A28] hover:border-[#9E3B49] hover:text-[#8A2634]"
            }`}
          >
            预览并切换其他开场白
          </button>
        )}
      </div>
    </div>
  );
};

// ── 2. TheaterStatusDossierFooter ───────────────────────────────────────────────────────────

export interface TheaterStatusDossierFooterProps {
  turnId: string;
  variant: "grimoire" | "tavern_compat";
  isDarkSurface: boolean;
  /** Used by `tavern_compat` when stage theme is `vellum` / `nocturne` / `adaptive`. */
  isModernSurface?: boolean;
  statusBlocks: TheaterStatusBlock[];
  totalStatusFields: number;
  statusExpanded: boolean;
  onToggleStatusExpanded: () => void;
  onOpenWideStatusModal: () => void;
  /** TavernCompat-specific metadata & switcher controls: */
  hasStatusWidgets?: boolean;
  statusWidgetTitle?: string;
  staleMvu?: boolean;
  dossierView?: "grimoire" | "card_html";
  onChangeDossierView?: (view: "grimoire" | "card_html") => void;
  /**
   * Optional custom expanded body (e.g., TavernCompat's sandboxed status widget iframe or
   * wide-modal notice). When omitted, renders `<TheaterStatusCard>` list for `statusBlocks`.
   */
  expandedContent?: React.ReactNode;
}

/**
 * Shared expandable MVU/extracted status dossier strip with `宽幅视窗 ⤢` launcher and
 * optional Grimoire/Card-HTML view switcher for TavernCompat.
 */
export const TheaterStatusDossierFooter: React.FC<TheaterStatusDossierFooterProps> = ({
  turnId,
  variant,
  isDarkSurface,
  isModernSurface = false,
  statusBlocks,
  totalStatusFields,
  statusExpanded,
  onToggleStatusExpanded,
  onOpenWideStatusModal,
  hasStatusWidgets = false,
  statusWidgetTitle,
  staleMvu = false,
  dossierView = "grimoire",
  onChangeDossierView,
  expandedContent,
}) => {
  if (variant === "grimoire") {
    if (statusBlocks.length === 0) return null;
    return (
      <div
        onClick={(e) => e.stopPropagation()}
        className={`mt-4 rounded-[10px] border overflow-hidden ${
          isDarkSurface
            ? "border-white/15 bg-[#1B1E24]/94 shadow-[0_2px_10px_rgba(0,0,0,0.3)]"
            : "border-[#C5A265]/48 bg-[#FBF6EB]/92 shadow-[0_2px_10px_rgba(72,54,34,0.06)]"
        }`}
      >
        <div
          className={`flex items-center justify-between gap-2 px-3 py-1.5 text-[11px] ${
            isDarkSurface
              ? "bg-[#22262E]/90 text-[#D8CFC2]"
              : "bg-[#F4EBD7]/80 text-[#5C4426]"
          }`}
        >
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
              onToggleStatusExpanded();
            }}
            aria-expanded={statusExpanded}
            className={`flex min-w-0 flex-1 items-center gap-2 text-left cursor-pointer ${
              isDarkSurface ? "hover:text-[#F2A8B0]" : "hover:text-[#7A2A34]"
            }`}
          >
            <span className={`shrink-0 ${isDarkSurface ? "text-[#D8B986]" : "text-[#8E6F42]"}`}>
              ✦
            </span>
            <span className="truncate font-medium">
              本幕状态档案 · {statusBlocks.length} 节 {totalStatusFields} 项
            </span>
            <span
              className={`shrink-0 text-[10px] ${
                isDarkSurface ? "text-[#A8B0BC]" : "text-[#8A7557]"
              }`}
            >
              {statusExpanded ? "收起 ▴" : "展开 ▾"}
            </span>
          </button>
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("brass");
              onOpenWideStatusModal();
            }}
            className={`shrink-0 font-medium hover:underline cursor-pointer text-[10.5px] ${
              isDarkSurface ? "text-[#93B4F5]" : "text-[#38487E]"
            }`}
            title="在居中宽幅弹窗中查看完整状态档案"
          >
            宽幅视窗 ⤢
          </button>
        </div>

        {statusExpanded && (
          <div
            className={`border-t p-3 space-y-2.5 ${
              isDarkSurface ? "border-white/12" : "border-[#E4D3B3]/80"
            }`}
          >
            {expandedContent ??
              statusBlocks.map((block, bIdx) => (
                <TheaterStatusCard
                  key={`grimoire-footer-status-${turnId}-${bIdx}`}
                  block={block}
                />
              ))}
          </div>
        )}
      </div>
    );
  }

  if (statusBlocks.length === 0 && !hasStatusWidgets) return null;

  return (
    <div
      onClick={(e) => e.stopPropagation()}
      className={`mt-4 rounded-[10px] border overflow-hidden font-sans tracking-normal ${
        statusExpanded ? "" : "tavern-prose-column"
      } ${
        isModernSurface
          ? isDarkSurface
            ? "border-[var(--card-border,rgba(148,163,184,0.24))] bg-[#1F2229]/90"
            : "border-[var(--card-border,rgba(148,163,184,0.28))] bg-white/95 shadow-[0_1px_4px_rgba(15,23,42,0.05)]"
          : "border-[#C5A265]/48 bg-[#FBF6EB]/92 shadow-[0_2px_10px_rgba(72,54,34,0.06)]"
      }`}
    >
      <div
        className={`flex items-center justify-between gap-2 px-3 py-1.5 text-[11px] ${
          isModernSurface
            ? isDarkSurface
              ? "bg-[var(--card-tint,rgba(255,255,255,0.04))] text-[#D1D5DB]"
              : "bg-[var(--card-tint,rgba(107,114,128,0.05))] text-[#374151]"
            : "bg-[#F4EBD7]/80 text-[#5C4426]"
        }`}
      >
        <button
          type="button"
          onClick={() => {
            theaterFoley.playClick("soft");
            onToggleStatusExpanded();
          }}
          aria-expanded={statusExpanded}
          className={`flex min-w-0 flex-1 items-center gap-2 text-left cursor-pointer ${
            isModernSurface ? "hover:text-[var(--card-accent-ink,#111827)]" : "hover:text-[#7A2A34]"
          }`}
        >
          <span
            className="shrink-0"
            style={{ color: isModernSurface ? "var(--card-accent, #6B7280)" : "#8E6F42" }}
          >
            ✦
          </span>
          <span className="truncate font-medium">
            本幕状态档案
            {statusBlocks.length > 0
              ? ` · ${statusBlocks.length} 节 ${totalStatusFields} 项`
              : ` · ${statusWidgetTitle ?? "卡内面板"}`}
          </span>
          {staleMvu && (
            <span
              className="shrink-0 rounded border border-amber-500/40 bg-amber-500/10 px-1.5 py-[0.5px] text-[10px] text-amber-700"
              title="本幕模型未输出 <UpdateVariable> 变量更新块，当前沿用上一版快照；下一幕将自动提醒模型补全更新"
            >
              本幕未更新·沿用旧值
            </span>
          )}
          <span className={`shrink-0 text-[10px] ${isModernSurface ? "opacity-65" : "text-[#8A7557]"}`}>
            {statusExpanded ? "收起 ▴" : "展开 ▾"}
          </span>
        </button>
        <div className="flex shrink-0 items-center gap-2 text-[10.5px]">
          {statusExpanded &&
            hasStatusWidgets &&
            statusBlocks.length > 0 &&
            onChangeDossierView && (
              <>
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    onChangeDossierView("grimoire");
                  }}
                  className={`cursor-pointer ${
                    dossierView === "grimoire"
                      ? isModernSurface
                        ? "font-semibold text-[var(--card-accent-ink,#111827)] underline"
                        : "font-semibold text-[#7A2A34] underline"
                      : isModernSurface
                        ? "opacity-70 hover:opacity-100"
                        : "text-[#867154] hover:text-[#3B2E24]"
                  }`}
                >
                  羊皮纸档案
                </button>
                <span className="opacity-45">·</span>
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    onChangeDossierView("card_html");
                  }}
                  className={`cursor-pointer ${
                    dossierView === "card_html"
                      ? isModernSurface
                        ? "font-semibold text-[var(--card-accent-ink,#111827)] underline"
                        : "font-semibold text-[#38487E] underline"
                      : isModernSurface
                        ? "opacity-70 hover:opacity-100"
                        : "text-[#867154] hover:text-[#3B2E24]"
                  }`}
                >
                  卡内原版面板
                </button>
                <span className="opacity-35">|</span>
              </>
            )}
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("brass");
              onOpenWideStatusModal();
            }}
            className={`font-medium hover:underline cursor-pointer ${
              isModernSurface ? "text-[var(--card-accent-ink,#374151)]" : "text-[#38487E]"
            }`}
            title="在居中宽幅弹窗中查看完整状态档案"
          >
            宽幅视窗 ⤢
          </button>
        </div>
      </div>

      {statusExpanded && (
        <div
          className={`border-t p-3 ${
            isModernSurface
              ? "border-[var(--card-border,rgba(148,163,184,0.24))]"
              : "border-[#E4D3B3]/80"
          }`}
        >
          {expandedContent !== undefined ? (
            expandedContent
          ) : statusBlocks.length > 0 ? (
            <div className="space-y-2.5">
              {statusBlocks.map((block, bIdx) => (
                <TheaterStatusCard
                  key={`tavern-footer-status-${turnId}-${bIdx}`}
                  block={block}
                />
              ))}
            </div>
          ) : null}
        </div>
      )}
    </div>
  );
};

// ── 3. TheaterParagraphInlineMedia & TheaterReaderParagraphShell ────────────────────────────

export interface TheaterParagraphInlineMediaProps {
  illustrations?: TheaterInlineIllustration[] | null;
  isModernSurface: boolean;
  isDarkSurface: boolean;
  layoutMode?: TheaterIllustrationLayoutMode;
  frameStyle?: TheaterConcreteIllustrationFrameStyle;
  layoutOverrides?: Record<string, TheaterIllustrationLayoutOverride>;
  figureIndexById?: ReadonlyMap<string, number>;
  /**
   * Filter which resolved layouts this invocation emits so renderers can place
   * floated illustrations before their anchor paragraph and banner/spread blocks after it.
   */
  filterMode?: "all" | "floats" | "blocks";
  busyId?: string | null;
  onOpenOverlay?: (path: string) => void;
  onRender?: (illustrationId: string, force?: boolean) => void;
  onDelete?: (illustrationId: string) => void;
  onChangeLayout?: (illustrationId: string, next: TheaterIllustrationLayoutOverride) => void;
  /** Optional wrapper container className (e.g. `"space-y-2"` or `"tavern-prose-column space-y-2"`). */
  wrapperClassName?: string;
}

/**
 * Shared inline-CG illustration renderer used around individual paragraphs and for
 * unmatched trailing illustrations in both Grimoire and TavernCompat renderers.
 */
export const TheaterParagraphInlineMedia: React.FC<TheaterParagraphInlineMediaProps> = ({
  illustrations,
  isModernSurface,
  isDarkSurface,
  layoutMode = "illustrated_novel",
  frameStyle = "parchment",
  layoutOverrides,
  figureIndexById,
  filterMode = "all",
  busyId = null,
  onOpenOverlay,
  onRender,
  onDelete,
  onChangeLayout,
  wrapperClassName,
}) => {
  if (!illustrations || illustrations.length === 0 || layoutMode === "text_only") return null;

  const entries = illustrations
    .map((ill, idx) => {
      const figureIndex = figureIndexById?.get(ill.id) ?? idx;
      const layout = resolveIllustrationLayout(
        ill,
        figureIndex,
        layoutMode,
        layoutOverrides?.[ill.id],
      );
      return { ill, figureIndex, layout };
    })
    .filter(({ layout }) => {
      if (layout === "hidden") return false;
      if (filterMode === "floats") return layout === "float-left" || layout === "float-right";
      if (filterMode === "blocks") return layout === "banner" || layout === "spread";
      return true;
    });

  if (entries.length === 0) return null;

  const items = entries.map(({ ill, figureIndex, layout }) => (
    <TheaterInlineIllustrationCard
      key={ill.id}
      item={ill}
      isModernSurface={isModernSurface}
      isDarkSurface={isDarkSurface}
      layout={layout}
      frameStyle={frameStyle}
      figureIndex={figureIndex}
      allowLayoutControls={layoutMode === "illustrated_novel"}
      busy={busyId === ill.id || busyId === "*"}
      onOpenOverlay={onOpenOverlay}
      onRender={onRender}
      onDelete={onDelete}
      onChangeLayout={onChangeLayout ? (next) => onChangeLayout(ill.id, next) : undefined}
    />
  ));
  if (wrapperClassName) {
    return <div className={wrapperClassName}>{items}</div>;
  }
  return <>{items}</>;
};

export function hasLeadingFloatIllustration(
  illustrations: TheaterInlineIllustration[] | null | undefined,
  layoutMode: TheaterIllustrationLayoutMode = "illustrated_novel",
  layoutOverrides?: Record<string, TheaterIllustrationLayoutOverride>,
  figureIndexById?: ReadonlyMap<string, number>,
): boolean {
  if (layoutMode !== "illustrated_novel" || !illustrations || illustrations.length === 0) {
    return false;
  }
  return illustrations.some((ill, iIdx) => {
    const figIdx = figureIndexById?.get(ill.id) ?? iIdx;
    const resolved = resolveIllustrationLayout(
      ill,
      figIdx,
      layoutMode,
      layoutOverrides?.[ill.id],
    );
    return resolved === "float-left" || resolved === "float-right";
  });
}

const ELAINA_INLINE_SPECIAL_RE =
  /<span data-elaina-spoiler="1">([\s\S]*?)<\/span>|<ruby\b[^>]*>([\s\S]*?)<\/ruby\s*>/gi;

interface ParsedRubySegment {
  base: string;
  rt: string;
}

function parseRubyInnerSegments(rawInner: string): ParsedRubySegment[] {
  const withoutRp = rawInner.replace(/<rp\b[^>]*>[\s\S]*?<\/rp\s*>/gi, "");
  const stripInlineTags = (s: string) => s.replace(/<\/?[a-zA-Z][^>]*>/g, "");
  const rtRe = /<rt\b[^>]*>([\s\S]*?)<\/rt\s*>/gi;
  const pairs: ParsedRubySegment[] = [];
  let cursor = 0;
  let m: RegExpExecArray | null;
  while ((m = rtRe.exec(withoutRp)) !== null) {
    const base = stripInlineTags(withoutRp.slice(cursor, m.index));
    const rt = stripInlineTags(m[1] ?? "").trim();
    if (base || rt) {
      pairs.push({ base, rt });
    }
    cursor = m.index + m[0].length;
  }
  const tail = stripInlineTags(withoutRp.slice(cursor));
  if (tail) {
    pairs.push({ base: tail, rt: "" });
  }
  return pairs;
}

const TheaterInlineRuby: React.FC<{
  rawInner: string;
  isDarkSurface: boolean;
}> = ({ rawInner, isDarkSurface }) => {
  const segments = useMemo(() => parseRubyInnerSegments(rawInner), [rawInner]);
  if (segments.length === 0) return null;
  return (
    <ruby className="mx-[0.5px]">
      {segments.map((seg, idx) => (
        <React.Fragment key={idx}>
          {seg.base}
          {seg.rt ? (
            <>
              <rp>(</rp>
              <rt
                className={`text-[0.64em] leading-none font-normal select-none ${
                  isDarkSurface ? "text-[#C7BEB0]" : "text-[#7A664F]"
                }`}
              >
                {seg.rt}
              </rt>
              <rp>)</rp>
            </>
          ) : null}
        </React.Fragment>
      ))}
    </ruby>
  );
};

const TheaterInlineSpoiler: React.FC<{
  text: string;
  isDarkSurface: boolean;
}> = ({ text, isDarkSurface }) => {
  const [revealed, setRevealed] = useState(false);
  const toggle = (e: React.SyntheticEvent) => {
    e.stopPropagation();
    theaterFoley.playClick("soft");
    setRevealed((v) => !v);
  };
  return (
    <span
      role="button"
      tabIndex={0}
      aria-expanded={revealed}
      title={revealed ? "点击重新遮盖人物心声" : "点击查看隐藏的人物心声"}
      onClick={toggle}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          toggle(e);
        }
      }}
      className={`mx-0.5 inline rounded-[4px] px-1.5 py-[1px] transition-colors cursor-pointer ${
        revealed
          ? isDarkSurface
            ? "bg-white/10 text-[#E5DFD3] italic select-text"
            : "bg-[#EFE4CF]/85 text-[#5E4835] italic select-text"
          : isDarkSurface
            ? "border border-white/15 bg-[#3A4150]/85 text-transparent select-none hover:bg-[#495264]"
            : "border border-[#BFA374]/55 bg-[#6E5B47]/28 text-transparent select-none hover:bg-[#6E5B47]/38"
      }`}
    >
      {text}
    </span>
  );
};

const RevealDoneNotifier: React.FC<{
  onDoneChange?: (done: boolean) => void;
}> = ({ onDoneChange }) => {
  useEffect(() => {
    onDoneChange?.(true);
  }, [onDoneChange]);
  return null;
};

export interface TheaterParagraphRichContentProps {
  text: string;
  beatKey?: string;
  useInkBleed?: boolean;
  isStreaming?: boolean;
  revealNonce?: number;
  onDoneChange?: (done: boolean) => void;
  typography: TheaterTypographyConfig;
  worldbookTerms?: TheaterWorldbookGlossTerm[];
  calmGlossMode?: boolean;
  isDarkSurface: boolean;
}

/**
 * Shared rich-text paragraph body renderer supporting inline concealed spoilers
 * (`<span data-elaina-spoiler="1">`), Ruby furigana (`<ruby><rt>`), worldbook glosses,
 * and optional incremental ink-bleed reveal across both Grimoire and TavernCompat.
 */
export const TheaterParagraphRichContent: React.FC<TheaterParagraphRichContentProps> = ({
  text,
  beatKey = "para",
  useInkBleed = false,
  isStreaming = false,
  revealNonce = 0,
  onDoneChange,
  typography,
  worldbookTerms,
  calmGlossMode = false,
  isDarkSurface,
}) => {
  const hasSpecialInline =
    text.includes('data-elaina-spoiler="1"') || /<ruby\b/i.test(text);
  if (!hasSpecialInline) {
    return useInkBleed && onDoneChange ? (
      <TheaterInkBleedText
        text={text}
        beatKey={beatKey}
        isStreaming={isStreaming}
        revealNonce={revealNonce}
        onDoneChange={onDoneChange}
        typography={typography}
        worldbookTerms={worldbookTerms}
        calmGlossMode={calmGlossMode}
        isDarkSurface={isDarkSurface}
      />
    ) : (
      <TheaterStaticRichText
        text={text}
        typography={typography}
        worldbookTerms={worldbookTerms}
        calmGlossMode={calmGlossMode}
        isDarkSurface={isDarkSurface}
      />
    );
  }

  const parts: Array<{ kind: "text" | "spoiler" | "ruby"; value: string }> = [];
  ELAINA_INLINE_SPECIAL_RE.lastIndex = 0;
  let lastIdx = 0;
  let m: RegExpExecArray | null;
  while ((m = ELAINA_INLINE_SPECIAL_RE.exec(text)) !== null) {
    if (m.index > lastIdx) {
      parts.push({ kind: "text", value: text.slice(lastIdx, m.index) });
    }
    if (m[1] !== undefined) {
      const inner = m[1].trim();
      if (inner) {
        parts.push({ kind: "spoiler", value: inner });
      }
    } else if (m[2] !== undefined) {
      if (m[2].trim()) {
        parts.push({ kind: "ruby", value: m[2] });
      }
    }
    lastIdx = m.index + m[0].length;
  }
  if (lastIdx < text.length) {
    parts.push({ kind: "text", value: text.slice(lastIdx) });
  }

  let lastTextPartIdx = -1;
  if (useInkBleed) {
    for (let i = parts.length - 1; i >= 0; i--) {
      if (parts[i].kind === "text" && parts[i].value.length > 0) {
        lastTextPartIdx = i;
        break;
      }
    }
  }

  return (
    <>
      {useInkBleed && lastTextPartIdx === -1 && (
        <RevealDoneNotifier onDoneChange={onDoneChange} />
      )}
      {parts.map((part, pIdx) => {
        if (part.kind === "spoiler") {
          return (
            <TheaterInlineSpoiler
              key={`${beatKey}-sp-${pIdx}`}
              text={part.value}
              isDarkSurface={isDarkSurface}
            />
          );
        }
        if (part.kind === "ruby") {
          return (
            <TheaterInlineRuby
              key={`${beatKey}-rb-${pIdx}`}
              rawInner={part.value}
              isDarkSurface={isDarkSurface}
            />
          );
        }
        if (useInkBleed && onDoneChange && pIdx === lastTextPartIdx) {
          return (
            <TheaterInkBleedText
              key={`${beatKey}-tx-${pIdx}`}
              text={part.value}
              beatKey={`${beatKey}:p${pIdx}`}
              isStreaming={isStreaming}
              revealNonce={revealNonce}
              onDoneChange={onDoneChange}
              typography={typography}
              worldbookTerms={worldbookTerms}
              calmGlossMode={calmGlossMode}
              isDarkSurface={isDarkSurface}
            />
          );
        }
        return (
          <TheaterStaticRichText
            key={`${beatKey}-tx-${pIdx}`}
            text={part.value}
            typography={typography}
            worldbookTerms={worldbookTerms}
            calmGlossMode={calmGlossMode}
            isDarkSurface={isDarkSurface}
          />
        );
      })}
    </>
  );
};

export interface TheaterNativeOptionsCardProps {
  turnId: string;
  options: string[];
  isViewingHistory?: boolean;
  isModernSurface?: boolean;
  isDarkSurface: boolean;
  onSelectOption?: (optionText: string) => void;
  onSendOption?: (optionText: string) => void;
  dataTestId?: string;
  className?: string;
}

/**
 * Shared clickable choice list for native preset options (`<options>` / `<ta_choices>` /
 * `<action_options>` / `<small>`), used directly in Grimoire and as fallback in TavernCompat
 * when no card HTML widget captured options.
 */
export const TheaterNativeOptionsCard: React.FC<TheaterNativeOptionsCardProps> = ({
  turnId,
  options,
  isViewingHistory = false,
  isModernSurface = false,
  isDarkSurface,
  onSelectOption,
  onSendOption,
  dataTestId = "grimoire-native-options",
  className = "",
}) => {
  if (!options || options.length === 0) return null;
  return (
    <div
      onClick={(e) => e.stopPropagation()}
      data-testid={dataTestId}
      className={`mt-4 rounded-[10px] border px-3 py-2.5 ${
        isDarkSurface
          ? "border-white/14 bg-[#1B1E25]/90 text-[#D8CFC2] shadow-[0_2px_10px_rgba(0,0,0,0.28)]"
          : isModernSurface
            ? "border-[var(--card-border,rgba(148,163,184,0.32))] bg-[var(--card-tint,rgba(248,250,252,0.9))] text-[#2F3542] shadow-[0_2px_8px_rgba(15,23,42,0.05)]"
            : "border-[#C9B186]/65 bg-[#FAF4E7]/90 text-[#4B3A2A] shadow-[inset_0_1px_0_rgba(255,253,246,0.75),0_2px_8px_rgba(72,54,34,0.05)]"
      } ${className}`}
    >
      <div className="mb-2 flex items-center justify-between gap-2 text-[11px]">
        <span
          style={{ fontFamily: "var(--font-display)" }}
          className={`inline-flex items-center gap-1.5 font-semibold tracking-[0.06em] ${
            isDarkSurface
              ? "text-[#E5D0A8]"
              : isModernSurface
                ? "text-[var(--card-accent-ink,#374151)]"
                : "text-[#6B4E2B]"
          }`}
        >
          <span aria-hidden="true" className="text-[10px]">
            ✦
          </span>
          <span>本幕选项</span>
        </span>
        <span
          className={`text-[10px] ${
            isDarkSurface ? "text-[#9CA3AF]" : isModernSurface ? "text-[#6B7280]" : "text-[#8A7456]"
          }`}
        >
          {isViewingHistory
            ? onSelectOption
              ? "历史选项 · 点选填入输入框"
              : "历史选项"
            : onSelectOption
              ? "点选填入微调 · 右侧可直发"
              : "参考分支"}
        </span>
      </div>
      <div className="flex flex-col gap-1.5">
        {options.map((opt, optIdx) => (
          <div key={`native-opt-${turnId}-${optIdx}`} className="flex items-stretch gap-1.5">
            {onSelectOption ? (
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  onSelectOption(opt);
                }}
                title="点击填入输入框微调后再发送"
                className={`flex min-w-0 flex-1 items-start gap-2 rounded-[7px] border px-2.5 py-1.5 text-left font-serif text-[12.5px] leading-snug transition-colors cursor-pointer ${
                  isDarkSurface
                    ? "border-white/12 bg-white/[0.04] text-[#E5E7EB] hover:border-[#D8B986]/55 hover:bg-white/[0.09]"
                    : isModernSurface
                      ? "border-[var(--card-border,rgba(148,163,184,0.3))] bg-white/90 text-[#1F2328] hover:border-[var(--card-accent,#4B5563)] hover:bg-white"
                      : "border-[#D8C39C]/75 bg-[#FFFDF8]/82 text-[#3B2C1F] hover:border-[#9E3B49]/55 hover:bg-[#F7ECD7]"
                }`}
              >
                <span
                  aria-hidden="true"
                  className={`mt-[3px] shrink-0 text-[9px] ${
                    isDarkSurface
                      ? "text-[#D8B986]"
                      : isModernSurface
                        ? "text-[var(--card-accent,#6B7280)]"
                        : "text-[#A78246]"
                  }`}
                >
                  ◆
                </span>
                <span className="min-w-0 break-words">{opt}</span>
              </button>
            ) : (
              <div
                className={`flex min-w-0 flex-1 items-start gap-2 rounded-[7px] border px-2.5 py-1.5 text-left font-serif text-[12.5px] leading-snug select-text ${
                  isDarkSurface
                    ? "border-white/10 bg-white/[0.03] text-[#D1D5DB]"
                    : isModernSurface
                      ? "border-[var(--card-border,rgba(148,163,184,0.26))] bg-white/75 text-[#374151]"
                      : "border-[#D8C39C]/60 bg-[#FFFDF8]/65 text-[#4E3E2F]"
                }`}
              >
                <span
                  aria-hidden="true"
                  className={`mt-[3px] shrink-0 text-[9px] ${
                    isDarkSurface ? "text-[#D8B986]" : "text-[#A78246]"
                  }`}
                >
                  ◆
                </span>
                <span className="min-w-0 break-words">{opt}</span>
              </div>
            )}
            {!isViewingHistory && onSendOption && (
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("brass");
                  onSendOption(opt);
                }}
                title="不经修改直接作为本轮行动发送"
                className={`shrink-0 rounded-[7px] border px-2 py-1 text-[11px] font-medium transition-colors cursor-pointer ${
                  isDarkSurface
                    ? "border-rose-400/35 bg-rose-500/12 text-rose-200 hover:bg-rose-500/25"
                    : isModernSurface
                      ? "border-[var(--card-border,rgba(148,163,184,0.34))] bg-[var(--card-tint,rgba(107,114,128,0.08))] text-[var(--card-accent-ink,#374151)] hover:bg-[var(--card-accent,#374151)] hover:text-white"
                      : "border-[#9E3B49]/40 bg-[#F8E9E4]/90 text-[#862D3A] hover:bg-[#9E3B49] hover:text-[#FDF8EE]"
                }`}
              >
                直发
              </button>
            )}
          </div>
        ))}
      </div>
    </div>
  );
};

export interface TheaterReaderParagraphShellProps {
  paragraphIndex: number;
  isActiveReaderParagraph?: boolean;
  readerPlaying?: boolean;
  hasReadableText?: boolean;
  onStartReadFromParagraph?: (paragraphIndex: number) => void;
  paragraphClassName: string;
  children: React.ReactNode;
  illustrations?: TheaterInlineIllustration[] | null;
  isModernSurface: boolean;
  isDarkSurface: boolean;
  layoutMode?: TheaterIllustrationLayoutMode;
  frameStyle?: TheaterConcreteIllustrationFrameStyle;
  layoutOverrides?: Record<string, TheaterIllustrationLayoutOverride>;
  figureIndexById?: ReadonlyMap<string, number>;
  inlineCgBusyId?: string | null;
  onOpenCgOverlay?: (path: string) => void;
  onRenderInlineIllustration?: (illustrationId: string, force?: boolean) => void;
  onDeleteInlineIllustration?: (illustrationId: string) => void;
}

/**
 * Canonical shared paragraph wrapper providing leading floated illustrations, `data-reader-para`,
 * hover TTS play trigger, active reader highlight, and trailing banner/spread inline CG illustrations.
 */
export const TheaterReaderParagraphShell: React.FC<TheaterReaderParagraphShellProps> = ({
  paragraphIndex,
  isActiveReaderParagraph = false,
  readerPlaying = false,
  hasReadableText = true,
  onStartReadFromParagraph,
  paragraphClassName,
  children,
  illustrations,
  isModernSurface,
  isDarkSurface,
  layoutMode = "illustrated_novel",
  frameStyle = "parchment",
  layoutOverrides,
  figureIndexById,
  inlineCgBusyId = null,
  onOpenCgOverlay,
  onRenderInlineIllustration,
  onDeleteInlineIllustration,
}) => (
  <>
    <TheaterParagraphInlineMedia
      illustrations={illustrations}
      isModernSurface={isModernSurface}
      isDarkSurface={isDarkSurface}
      layoutMode={layoutMode}
      frameStyle={frameStyle}
      layoutOverrides={layoutOverrides}
      figureIndexById={figureIndexById}
      filterMode="floats"
      busyId={inlineCgBusyId}
      onOpenOverlay={onOpenCgOverlay}
      onRender={onRenderInlineIllustration}
      onDelete={onDeleteInlineIllustration}
    />
    <div
      data-reader-para={paragraphIndex}
      className={`group/para theater-reader-para ${
        isActiveReaderParagraph ? "theater-reader-para-active" : ""
      }`}
    >
      {onStartReadFromParagraph && hasReadableText && (
        <button
          type="button"
          onClick={(e) => {
            e.stopPropagation();
            theaterFoley.playClick("soft");
            onStartReadFromParagraph(paragraphIndex);
          }}
          title="从本段开始朗读"
          aria-label="从本段开始朗读"
          className={`theater-para-read-btn ${
            isActiveReaderParagraph
              ? "opacity-90"
              : "opacity-0 group-hover/para:opacity-70 hover:!opacity-100 focus-visible:opacity-100"
          }`}
        >
          <ReaderWaveformIcon
            active={isActiveReaderParagraph && readerPlaying}
            className="h-3 w-3"
          />
        </button>
      )}
      <p className={paragraphClassName}>{children}</p>
    </div>
    <TheaterParagraphInlineMedia
      illustrations={illustrations}
      isModernSurface={isModernSurface}
      isDarkSurface={isDarkSurface}
      layoutMode={layoutMode}
      frameStyle={frameStyle}
      layoutOverrides={layoutOverrides}
      figureIndexById={figureIndexById}
      filterMode="blocks"
      busyId={inlineCgBusyId}
      onOpenOverlay={onOpenCgOverlay}
      onRender={onRenderInlineIllustration}
      onDelete={onDeleteInlineIllustration}
    />
  </>
);

// ── 4. TheaterPresetMetaRail ────────────────────────────────────────────────────────────────

export interface TheaterPresetMetaRailProps {
  notes: TheaterPresetMetaNote[];
  turnId: string;
  isDarkSurface: boolean;
  /** True when rendering on a modern light/dark surface (`vellum` / `nocturne` / `adaptive`). */
  isModernSurface?: boolean;
  /** Optional outer container class (e.g. `"tavern-prose-column"`). */
  className?: string;
}

/**
 * Quiet single-row micro-pill bar for cross-preset auxiliary notes (`本幕小结`, `作者附注`,
 * `摘要`, `Previous events`, `背景剧情`, `内心`, `创作简报`, `简短存档`, `当时的选项`, etc.).
 *
 * Clicking a pill opens a single clean expandable card directly underneath; clicking the active
 * pill again collapses it, clicking another pill swaps content in place (never stacks multiple
 * open boxes), and pressing `Esc` collapses the card cleanly.
 */
export const TheaterPresetMetaRail: React.FC<TheaterPresetMetaRailProps> = ({
  notes,
  turnId,
  isDarkSurface,
  isModernSurface = false,
  className,
}) => {
  const [activeNoteId, setActiveNoteId] = useState<string | null>(null);

  useEffect(() => {
    setActiveNoteId(null);
  }, [turnId]);

  const activeNote =
    activeNoteId !== null ? (notes.find((n) => n.id === activeNoteId) ?? null) : null;

  useEffect(() => {
    if (!activeNote) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setActiveNoteId(null);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [activeNote]);

  if (!notes || notes.length === 0) return null;

  return (
    <div
      onClick={(e) => e.stopPropagation()}
      className={`${className ? `${className} ` : ""}mt-2 mb-1 font-sans tracking-normal`}
    >
      <div
        data-testid="preset-meta-rail"
        className="flex flex-wrap items-center justify-end gap-1.5"
      >
        {notes.map((note) => {
          const isOpen = activeNote?.id === note.id;
          return (
            <button
              key={note.id}
              type="button"
              data-testid="preset-meta-pill"
              data-meta-kind={note.kind}
              aria-expanded={isOpen}
              onClick={() => {
                theaterFoley.playClick("soft");
                setActiveNoteId((prev) => (prev === note.id ? null : note.id));
              }}
              className={`inline-flex h-6 items-center gap-1 rounded-full border px-2.5 text-[12px] leading-none transition-colors cursor-pointer select-none ${
                isDarkSurface
                  ? isOpen
                    ? "border-[#D8B986]/45 bg-[#D8B986]/12 text-[#F3F4F6]"
                    : "border-white/10 bg-white/[0.03] text-[#9CA3AF] hover:border-white/20 hover:bg-white/[0.07] hover:text-[#E5E7EB]"
                  : isModernSurface
                    ? isOpen
                      ? "border-[#9E3B49]/40 bg-[#9E3B49]/[0.07] text-[#2A1F19] font-medium"
                      : "border-black/10 bg-black/[0.025] text-[#6B7280] hover:border-black/20 hover:bg-black/[0.05] hover:text-[#1F2937]"
                    : isOpen
                      ? "border-[#B08A4E]/75 bg-[#F4E8D0]/95 text-[#3B2C1E] font-medium"
                      : "border-[#C5A265]/30 bg-[#FBF6EA]/60 text-[#7A664E] hover:border-[#C5A265]/60 hover:bg-[#F5EBD6]/75 hover:text-[#3B2C1E]"
              }`}
            >
              <span aria-hidden="true" className="text-[10px] opacity-70">
                ✦
              </span>
              <span className="max-w-[160px] truncate">{note.label}</span>
              <span aria-hidden="true" className="text-[9.5px] opacity-65">
                {isOpen ? "▴" : "▾"}
              </span>
            </button>
          );
        })}
      </div>

      {activeNote && (
        <div
          data-testid="preset-meta-body"
          role="region"
          aria-label={activeNote.label}
          className={`mt-1.5 overflow-hidden rounded-[9px] border ${
            isDarkSurface
              ? "border-white/12 bg-[#1A1D24]/92 text-[#D8DDE6] shadow-[0_2px_10px_rgba(0,0,0,0.28)]"
              : isModernSurface
                ? "border-black/10 bg-white/95 text-[#374151] shadow-[0_1px_6px_rgba(15,23,42,0.06)]"
                : "border-[#C5A265]/42 bg-[#FBF6EA]/92 text-[#463626] shadow-[0_2px_8px_rgba(72,54,34,0.06)]"
          }`}
        >
          <div
            className={`flex items-center justify-between gap-2 border-b px-3 py-1 text-[11.5px] ${
              isDarkSurface
                ? "border-white/10 bg-white/[0.03] text-[#C8CFD9]"
                : isModernSurface
                  ? "border-black/8 bg-black/[0.02] text-[#4B5563]"
                  : "border-[#E3D2B2]/75 bg-[#F5ECD9]/75 text-[#664F33]"
            }`}
          >
            <span className="inline-flex min-w-0 items-center gap-1.5 font-medium">
              <span aria-hidden="true" className="text-[10px] opacity-75">
                ✦
              </span>
              <span className="truncate">{activeNote.label}</span>
            </span>
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                setActiveNoteId(null);
              }}
              title="收起 (Esc)"
              aria-label="收起附注"
              className={`inline-flex h-5 w-5 shrink-0 items-center justify-center rounded text-[13px] leading-none transition-colors cursor-pointer ${
                isDarkSurface
                  ? "text-[#9CA3AF] hover:bg-white/10 hover:text-[#F3F4F6]"
                  : "text-[#7A664E] hover:bg-black/5 hover:text-[#2A1F19]"
              }`}
            >
              ×
            </button>
          </div>
          <div className="max-h-[340px] overflow-y-auto px-3 py-2 text-[12.5px] leading-[1.7] select-text break-words">
            {activeNote.isHtml ? (
              <div
                className="[&_p]:my-1 [&_ul]:my-1 [&_ul]:list-disc [&_ul]:pl-4 [&_ol]:my-1 [&_ol]:list-decimal [&_ol]:pl-4 [&_li]:my-0.5 [&_blockquote]:my-1 [&_blockquote]:border-l-2 [&_blockquote]:border-current/25 [&_blockquote]:pl-2.5 [&_blockquote]:opacity-85 [&_code]:rounded [&_code]:bg-current/10 [&_code]:px-1 [&_code]:text-[0.92em]"
                dangerouslySetInnerHTML={{
                  __html: sanitizePresetMetaLightHtml(activeNote.content),
                }}
              />
            ) : (
              <div className="whitespace-pre-wrap">{activeNote.content}</div>
            )}
          </div>
        </div>
      )}
    </div>
  );
};
