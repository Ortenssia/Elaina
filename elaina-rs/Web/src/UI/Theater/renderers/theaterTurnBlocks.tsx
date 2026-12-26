/**
 * Tier 2 skin-agnostic UI primitives shared by both `GrimoirePageRenderer` and
 * `TavernCompatRenderer`.
 *
 * Strictly zero `TheaterHtmlWidget` / `<iframe>` imports here so `GrimoirePageRenderer`
 * preserves its zero-iframe bundle & static-check invariant.
 */

import React from "react";
import type { TheaterInlineIllustration } from "../../../Service/theaterApi";
import { theaterFoley } from "../theaterFoley";
import { ReaderWaveformIcon } from "../TheaterReaderBar";
import type { TheaterStatusBlock } from "../theaterRichText";
import { TheaterInlineIllustrationCard } from "./TheaterInlineIllustrationCard";
import { TheaterStatusCard } from "./theaterRenderPrimitives";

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
  busyId?: string | null;
  onOpenOverlay?: (path: string) => void;
  onRender?: (illustrationId: string, force?: boolean) => void;
  onDelete?: (illustrationId: string) => void;
  /** Optional wrapper container className (e.g. `"space-y-2"` or `"tavern-prose-column space-y-2"`). */
  wrapperClassName?: string;
}

/**
 * Shared inline-CG illustration renderer used after individual paragraphs and for
 * unmatched trailing illustrations in both Grimoire and TavernCompat renderers.
 */
export const TheaterParagraphInlineMedia: React.FC<TheaterParagraphInlineMediaProps> = ({
  illustrations,
  isModernSurface,
  isDarkSurface,
  busyId = null,
  onOpenOverlay,
  onRender,
  onDelete,
  wrapperClassName,
}) => {
  if (!illustrations || illustrations.length === 0) return null;
  const items = illustrations.map((ill) => (
    <TheaterInlineIllustrationCard
      key={ill.id}
      item={ill}
      isModernSurface={isModernSurface}
      isDarkSurface={isDarkSurface}
      busy={busyId === ill.id || busyId === "*"}
      onOpenOverlay={onOpenOverlay}
      onRender={onRender}
      onDelete={onDelete}
    />
  ));
  if (wrapperClassName) {
    return <div className={wrapperClassName}>{items}</div>;
  }
  return <>{items}</>;
};

export interface TheaterReaderParagraphShellProps {
  paragraphIndex: number;
  isActiveReaderParagraph: boolean;
  readerPlaying: boolean;
  hasReadableText: boolean;
  onStartReadFromParagraph?: (paragraphIndex: number) => void;
  paragraphClassName: string;
  children: React.ReactNode;
  illustrations?: TheaterInlineIllustration[] | null;
  isModernSurface: boolean;
  isDarkSurface: boolean;
  inlineCgBusyId?: string | null;
  onOpenCgOverlay?: (path: string) => void;
  onRenderInlineIllustration?: (illustrationId: string, force?: boolean) => void;
  onDeleteInlineIllustration?: (illustrationId: string) => void;
}

/**
 * Shared paragraph wrapper providing `data-reader-para`, hover TTS play trigger, active reader
 * highlight, and trailing matched inline CG illustrations.
 */
export const TheaterReaderParagraphShell: React.FC<TheaterReaderParagraphShellProps> = ({
  paragraphIndex,
  isActiveReaderParagraph,
  readerPlaying,
  hasReadableText,
  onStartReadFromParagraph,
  paragraphClassName,
  children,
  illustrations,
  isModernSurface,
  isDarkSurface,
  inlineCgBusyId = null,
  onOpenCgOverlay,
  onRenderInlineIllustration,
  onDeleteInlineIllustration,
}) => (
  <>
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
      busyId={inlineCgBusyId}
      onOpenOverlay={onOpenCgOverlay}
      onRender={onRenderInlineIllustration}
      onDelete={onDeleteInlineIllustration}
    />
  </>
);
