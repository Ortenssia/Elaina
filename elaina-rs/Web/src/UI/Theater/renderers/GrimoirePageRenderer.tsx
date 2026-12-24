import React from "react";
import type { TheaterStageBeat } from "../../../Service/theaterApi";
import { theaterFoley } from "../theaterFoley";
import { ReaderWaveformIcon } from "../TheaterReaderBar";
import type {
  ExtractedTheaterContent,
  TheaterStatusBlock,
  TheaterWorldbookGlossTerm,
} from "../theaterRichText";
import type { TheaterTypographyConfig } from "../theaterTypography";
import {
  canUseDropCap,
  TheaterInkBleedText,
  TheaterStaticRichText,
  TheaterStatusCard,
} from "./theaterRenderPrimitives";

export interface GrimoireParsedBeat {
  beat: TheaterStageBeat;
  extracted: ExtractedTheaterContent;
}

export interface GrimoirePageRendererProps {
  turnId: string;
  parsedRevealedBeats: GrimoireParsedBeat[];
  isViewingHistory: boolean;
  clampedBeatIndex: number;
  isLiveStreamingTurn: boolean;
  revealNonce: number;
  onBeatRevealDone: (done: boolean) => void;
  onStartEditCurrentPage: () => void;
  typography: TheaterTypographyConfig;
  activeWorldbookGlossTerms: TheaterWorldbookGlossTerm[];
  frontispieceStatusBlocks: TheaterStatusBlock[];
  totalFrontispieceStatusFields: number;
  showStatusDossierBar: boolean;
  statusExpanded: boolean;
  onToggleStatusExpanded: () => void;
  onOpenWideStatusModal: () => void;
  activeReaderParagraphIndex?: number | null;
  readerPlaying?: boolean;
  onStartReadFromParagraph?: (paragraphIndex: number) => void;
  /** Optional empty-prose or prompt-seed guard on CAPUT 1 in Grimoire mode */
  emptyPlaceholderGuard?: {
    kind: "interactive_launcher" | "prompt_seed" | "unsupported_placeholder";
    widgetName?: string;
    rawSnippet?: string;
    hasAlternativeOpenings: boolean;
    onSwitchToTavernCompat?: () => void;
    onOpenOpeningPicker?: () => void;
    onGeneratePromptSeed?: () => void;
  } | null;
}

/**
 * Pure parchment Grimoire page renderer:
 * - Zero iframe / sandbox mount overhead (strictly excludes card HTML widgets).
 * - Renders semantic prose, drop-caps, worldbook glosses, inline foldables/banners,
 *   and structured MVU / extracted parchment status dossiers.
 */
export const GrimoirePageRenderer: React.FC<GrimoirePageRendererProps> = ({
  turnId,
  parsedRevealedBeats,
  isViewingHistory,
  clampedBeatIndex,
  isLiveStreamingTurn,
  revealNonce,
  onBeatRevealDone,
  onStartEditCurrentPage: _onStartEditCurrentPage,
  typography,
  activeWorldbookGlossTerms,
  frontispieceStatusBlocks,
  totalFrontispieceStatusFields,
  showStatusDossierBar,
  statusExpanded,
  onToggleStatusExpanded,
  onOpenWideStatusModal,
  activeReaderParagraphIndex = null,
  readerPlaying = false,
  onStartReadFromParagraph,
  emptyPlaceholderGuard,
}) => {
  let renderedGrimoireParaCounter = 0;
  const hasVisibleProseContent = parsedRevealedBeats.some(
    ({ extracted }) =>
      Boolean(extracted.prose?.trim()) ||
      (extracted.inlineFoldBlocks?.length ?? 0) > 0 ||
      (extracted.inlineBannerBlocks?.length ?? 0) > 0,
  );
  return (
    <>
      {((!hasVisibleProseContent && !isLiveStreamingTurn) ||
        emptyPlaceholderGuard?.kind === "prompt_seed") &&
        emptyPlaceholderGuard && (
        <div
          onClick={(e) => e.stopPropagation()}
          className="my-2 rounded-[11px] border border-[#C8AE82]/80 bg-[#FAF3E4]/95 px-4 py-3.5 text-[12.5px] leading-relaxed text-[#463626] shadow-[0_3px_12px_rgba(72,54,34,0.07)]"
        >
          <div className="flex items-center gap-2 font-semibold text-[#2E2118]">
            <span className="text-[#9E3B49]">✦</span>
            <span>
              {emptyPlaceholderGuard.kind === "interactive_launcher"
                ? `本页为交互式开局入口${emptyPlaceholderGuard.widgetName ? `（「${emptyPlaceholderGuard.widgetName}」）` : ""}，不含纯文本正文`
                : emptyPlaceholderGuard.kind === "prompt_seed"
                  ? "本页为 AI 触发型短指令开场白"
                  : "本页仅包含酒馆宿主脚本占位符，无独立正文"}
            </span>
          </div>
          <p className="mt-1.5 text-[12px] text-[#6B5741]">
            {emptyPlaceholderGuard.kind === "interactive_launcher"
              ? "你当前处于「书卷视图」（纯羊皮纸排版，不挂载卡内 HTML/JS 界面），因此该页的正文区为空。切回「酒馆原版」即可正常显示开局选单，或直接改选该卡的正文开场白。"
              : emptyPlaceholderGuard.kind === "prompt_seed"
                ? `短指令「${emptyPlaceholderGuard.rawSnippet || ""}」用于触发卡内对应世界书并由模型现场生成开场剧情。点击下方按钮即可立即生成。`
                : `该开场白原始标记为「${emptyPlaceholderGuard.rawSnippet || "(空)"}」，依赖 SillyTavern 宿主扩展注入页面。${
                    emptyPlaceholderGuard.hasAlternativeOpenings
                      ? "该卡另附有可读正文开场白，点击下方按钮即可预览并切换。"
                      : "你也可以直接在下方输入框写下开场行动开始游玩。"
                  }`}
          </p>
          <div className="mt-2.5 flex flex-wrap items-center gap-2">
            {emptyPlaceholderGuard.kind === "prompt_seed" &&
              emptyPlaceholderGuard.onGeneratePromptSeed && (
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("brass");
                    emptyPlaceholderGuard.onGeneratePromptSeed?.();
                  }}
                  className="rounded-md bg-[#9E3B49] px-3 py-1 text-[11.5px] font-medium text-[#FDF8EE] hover:bg-[#842D39] cursor-pointer"
                >
                  ✦ 按此指令生成开场剧情
                </button>
              )}
            {emptyPlaceholderGuard.kind === "interactive_launcher" &&
              emptyPlaceholderGuard.onSwitchToTavernCompat && (
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("brass");
                    emptyPlaceholderGuard.onSwitchToTavernCompat?.();
                  }}
                  className="rounded-md bg-[#38487E] px-3 py-1 text-[11.5px] font-medium text-[#FDF8EE] hover:bg-[#2C3A68] cursor-pointer"
                >
                  切回「酒馆原版」显示交互页
                </button>
              )}
            {emptyPlaceholderGuard.hasAlternativeOpenings &&
              emptyPlaceholderGuard.onOpenOpeningPicker && (
                <button
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    emptyPlaceholderGuard.onOpenOpeningPicker?.();
                  }}
                  className="rounded-md border border-[#B8965E]/70 bg-[#FFFBF2] px-3 py-1 text-[11.5px] font-medium text-[#6C3A28] hover:border-[#9E3B49] hover:text-[#8A2634] cursor-pointer"
                >
                  预览并切换其他开场白
                </button>
              )}
          </div>
        </div>
      )}
      {parsedRevealedBeats.map(({ beat, extracted }, idx) => {
        const isActive = !isViewingHistory && idx === clampedBeatIndex;
        const proseText = extracted.prose;
        const foldBlocks = extracted.inlineFoldBlocks ?? [];
        const bannerBlocks = extracted.inlineBannerBlocks ?? [];
        if (
          !proseText &&
          foldBlocks.length === 0 &&
          bannerBlocks.length === 0 &&
          extracted.statusBlocks.length > 0
        ) {
          return null;
        }
        const beatSpeakerDiffers =
          idx > 0 &&
          beat.speakerId &&
          beat.speakerId !== parsedRevealedBeats[idx - 1]?.beat.speakerId;

        const segments: Array<
          | { kind: "text"; text: string }
          | { kind: "fold"; blockIndex: number }
          | { kind: "banner"; blockIndex: number }
        > = [];
        if (
          proseText &&
          (foldBlocks.length > 0 || bannerBlocks.length > 0) &&
          proseText.includes("@@ELAINA_")
        ) {
          const markerRe = /@@ELAINA_(FOLD|BANNER)_BLOCK_(\d+)@@/g;
          let lastIdx = 0;
          let m: RegExpExecArray | null;
          while ((m = markerRe.exec(proseText)) !== null) {
            const chunk = proseText.slice(lastIdx, m.index).trim();
            if (chunk) segments.push({ kind: "text", text: chunk });
            segments.push({
              kind: m[1] === "FOLD" ? "fold" : "banner",
              blockIndex: Number(m[2]),
            });
            lastIdx = m.index + m[0].length;
          }
          const tail = proseText.slice(lastIdx).trim();
          if (tail) segments.push({ kind: "text", text: tail });
        } else if (proseText) {
          segments.push({ kind: "text", text: proseText });
        }

        let renderedFirstText = false;
        return (
          <React.Fragment key={`${turnId}:${beat.sequence}`}>
            {segments.map((seg, sIdx) => {
              if (seg.kind === "fold") {
                const foldBlock = foldBlocks[seg.blockIndex];
                if (!foldBlock) return null;
                return (
                  <details
                    key={`beat-fold-${beat.sequence}-${seg.blockIndex}`}
                    onClick={(e) => e.stopPropagation()}
                    className={`my-2.5 rounded-[9px] border text-[12px] shadow-[inset_0_1px_0_rgba(255,253,246,0.7)] ${
                      foldBlock.isTruncated
                        ? "border-[#C48358]/70 bg-[#F9EFE4]/92 text-[#7A3F24]"
                        : "border-[#D4C09B]/80 bg-[#F6EFE0]/88 text-[#5D4C3B]"
                    }`}
                  >
                    <summary className="flex cursor-pointer list-none items-center justify-between gap-2 px-3 py-1.5 text-left hover:bg-[#EFE4CE]/65 rounded-[9px] transition-colors select-none">
                      <span className="inline-flex min-w-0 items-center gap-1.5 font-medium">
                        <span
                          className={`shrink-0 text-[11px] ${
                            foldBlock.isTruncated ? "text-[#A84A28]" : "text-[#8A683B]"
                          }`}
                        >
                          {foldBlock.isTruncated ? "▲" : "✦"}
                        </span>
                        <span className="truncate">{foldBlock.summary}</span>
                      </span>
                      <span className="shrink-0 text-[10.5px] text-[#8A7557]">展开 ▾</span>
                    </summary>
                    {foldBlock.body && (
                      <div className="max-h-[260px] overflow-y-auto border-t border-[#DFCFAF]/75 px-3 py-2 font-serif text-[12px] leading-[1.72] text-[#665442] whitespace-pre-wrap break-words select-text">
                        {foldBlock.body}
                      </div>
                    )}
                  </details>
                );
              }

              if (seg.kind === "banner") {
                const bannerBlock = bannerBlocks[seg.blockIndex];
                if (!bannerBlock) return null;
                return (
                  <div
                    key={`beat-banner-${beat.sequence}-${seg.blockIndex}`}
                    onClick={(e) => e.stopPropagation()}
                    className="my-2.5 inline-flex max-w-full items-center gap-2 rounded-[4px] border border-[#C9B38C]/75 border-l-2 border-l-[#8F2F3B] bg-[#F5ECD9]/90 px-2.5 py-1 text-[11.5px] text-[#5B4736] shadow-[0_1px_4px_rgba(72,54,34,0.06)]"
                  >
                    {bannerBlock.label && (
                      <span className="font-mono text-[10px] tracking-[0.12em] uppercase text-[#8A6B44] opacity-85">
                        {bannerBlock.label}
                      </span>
                    )}
                    <span className="font-serif font-semibold tracking-[0.03em] text-[#6E2630] break-words">
                      {bannerBlock.text}
                    </span>
                  </div>
                );
              }

              const isFirstChunk = !renderedFirstText;
              renderedFirstText = true;
              const globalParaIdx = renderedGrimoireParaCounter++;
              const isActiveReaderPara = activeReaderParagraphIndex === globalParaIdx;
              const plainLead = seg.text.replace(
                /^(?:\*\*|__|\*|~~|<(?:b|strong|i|em|u|s|del|strike|span|font)(?:\s[^>]*)?>)+/i,
                "",
              );
              const useDropCap = idx === 0 && isFirstChunk && canUseDropCap(plainLead);
              const isLastChunk = sIdx === segments.length - 1;
              return (
                <p
                  key={`beat-txt-${beat.sequence}-${sIdx}`}
                  data-reader-para={globalParaIdx}
                  className={`group/para theater-manuscript-para theater-reader-para whitespace-pre-wrap select-text ${
                    useDropCap ? "drop-cap" : ""
                  } ${isActive ? "newly-arrived text-[#2A1F19]" : "text-[#46382E]"} ${
                    isActiveReaderPara ? "theater-reader-para-active" : ""
                  }`}
                >
                  {onStartReadFromParagraph && (
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        theaterFoley.playClick("soft");
                        onStartReadFromParagraph(globalParaIdx);
                      }}
                      title="从本段开始朗读"
                      aria-label="从本段开始朗读"
                      className={`theater-para-read-btn ${
                        isActiveReaderPara
                          ? "opacity-90"
                          : "opacity-0 group-hover/para:opacity-70 hover:!opacity-100 focus-visible:opacity-100"
                      }`}
                    >
                      <ReaderWaveformIcon
                        active={isActiveReaderPara && readerPlaying}
                        className="h-3 w-3"
                      />
                    </button>
                  )}
                  {beatSpeakerDiffers && isFirstChunk ? (
                    <span
                      style={{ fontFamily: "var(--font-display)" }}
                      className="mr-1.5 text-[13.5px] font-semibold text-[#7C2432]"
                    >
                      {beat.speakerId}：
                    </span>
                  ) : null}
                  {isActive && isLastChunk ? (
                    <TheaterInkBleedText
                      text={seg.text}
                      beatKey={`${turnId}:${beat.sequence}:${sIdx}`}
                      isStreaming={isLiveStreamingTurn}
                      revealNonce={revealNonce}
                      onDoneChange={onBeatRevealDone}
                      typography={typography}
                      worldbookTerms={activeWorldbookGlossTerms}
                    />
                  ) : (
                    <TheaterStaticRichText
                      text={seg.text}
                      typography={typography}
                      worldbookTerms={activeWorldbookGlossTerms}
                    />
                  )}
                </p>
              );
            })}
          </React.Fragment>
        );
      })}

      {/* Full-Width Collapsible Parchment Status Dossier Strip (Zero-iframe MVU/Extracted Cards) */}
      {showStatusDossierBar && frontispieceStatusBlocks.length > 0 && (
        <div
          onClick={(e) => e.stopPropagation()}
          className="mt-4 rounded-[10px] border border-[#C5A265]/48 bg-[#FBF6EB]/92 shadow-[0_2px_10px_rgba(72,54,34,0.06)] overflow-hidden"
        >
          <div className="flex items-center justify-between gap-2 bg-[#F4EBD7]/80 px-3 py-1.5 text-[11px] text-[#5C4426]">
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                onToggleStatusExpanded();
              }}
              className="flex min-w-0 flex-1 items-center gap-2 text-left hover:text-[#7A2A34] cursor-pointer"
            >
              <span className="shrink-0 text-[#8E6F42]">✦</span>
              <span className="truncate font-medium">
                本幕状态档案 · {frontispieceStatusBlocks.length} 节 {totalFrontispieceStatusFields} 项
              </span>
              <span className="shrink-0 text-[10px] text-[#8A7557]">
                {statusExpanded ? "收起 ▴" : "展开 ▾"}
              </span>
            </button>
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("brass");
                onOpenWideStatusModal();
              }}
              className="shrink-0 font-medium text-[#38487E] hover:underline cursor-pointer text-[10.5px]"
              title="在居中宽幅弹窗中查看完整状态档案"
            >
              宽幅视窗 ⤢
            </button>
          </div>

          {statusExpanded && (
            <div className="border-t border-[#E4D3B3]/80 p-3 space-y-2.5">
              {frontispieceStatusBlocks.map((block, bIdx) => (
                <TheaterStatusCard
                  key={`grimoire-footer-status-${turnId}-${bIdx}`}
                  block={block}
                />
              ))}
            </div>
          )}
        </div>
      )}
    </>
  );
};
