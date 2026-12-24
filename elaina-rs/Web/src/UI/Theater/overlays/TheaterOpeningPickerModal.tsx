import React, { useEffect, useMemo, useState } from "react";
import { GrimoireButton } from "../../Grimoire/GrimoireControls";
import { theaterFoley } from "../theaterFoley";
import type {
  ClassifiedOpeningGreeting,
  OpeningGreetingKind,
} from "../openingGreetings";

export interface TheaterOpeningPickerModalProps {
  open: boolean;
  cardName: string;
  openings: ClassifiedOpeningGreeting[];
  currentIndex: number;
  /** "switch_current" = CAPUT 1 in-session switcher; "pick_for_new" = Catalog drawer picker */
  mode: "switch_current" | "pick_for_new";
  busy?: boolean;
  onSelect: (greetingIndex: number, startImmediately?: boolean) => void;
  onClose: () => void;
}

function kindBadgeClasses(kind: OpeningGreetingKind): string {
  switch (kind) {
    case "narrative":
      return "border-[#4B6B4F]/45 bg-[#EAF2E8] text-[#2F5234]";
    case "interactive_launcher":
      return "border-[#38487E]/45 bg-[#E8EEF8] text-[#293A6E]";
    case "prompt_seed":
      return "border-[#8A5A2B]/45 bg-[#F8EFE0] text-[#78491E]";
    case "unsupported_placeholder":
      return "border-[#A9563B]/50 bg-[#F9EAE4] text-[#8E3522]";
  }
}

export const TheaterOpeningPickerModal: React.FC<TheaterOpeningPickerModalProps> = ({
  open,
  cardName,
  openings,
  currentIndex,
  mode,
  busy = false,
  onSelect,
  onClose,
}) => {
  const [focusedIndex, setFocusedIndex] = useState<number>(currentIndex);
  const [hidePlaceholders, setHidePlaceholders] = useState<boolean>(false);

  useEffect(() => {
    if (!open) return;
    setFocusedIndex(currentIndex);
  }, [open, currentIndex]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        onClose();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [open, onClose]);

  const counts = useMemo(() => {
    let narrative = 0;
    let interactive = 0;
    let promptSeed = 0;
    let placeholder = 0;
    for (const o of openings) {
      if (o.kind === "narrative") narrative += 1;
      else if (o.kind === "interactive_launcher") interactive += 1;
      else if (o.kind === "prompt_seed") promptSeed += 1;
      else placeholder += 1;
    }
    return { narrative, interactive, promptSeed, placeholder };
  }, [openings]);

  const visibleOpenings = useMemo(
    () =>
      hidePlaceholders
        ? openings.filter((o) => o.kind !== "unsupported_placeholder")
        : openings,
    [openings, hidePlaceholders],
  );

  const focusedItem = useMemo(
    () =>
      openings.find((o) => o.index === focusedIndex) ??
      visibleOpenings[0] ??
      openings[0] ??
      null,
    [openings, visibleOpenings, focusedIndex],
  );

  if (!open || openings.length === 0) return null;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={`挑选「${cardName}」开场白`}
      onClick={onClose}
      className="fixed inset-0 z-[75] flex items-center justify-center bg-[#231910]/45 p-4 backdrop-blur-[2px]"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="parchment-page theater-subpanel flex h-[min(78vh,680px)] w-[min(92vw,920px)] flex-col overflow-hidden rounded-[14px] border border-[#C5A265]/75 shadow-[0_24px_60px_rgba(38,24,12,0.34)] text-[#2F231D]"
      >
        {/* Header */}
        <div className="flex shrink-0 items-center justify-between gap-3 border-b border-[#D6BE94] bg-[#F5ECDA]/90 px-4 py-3">
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <h3
                style={{ fontFamily: "var(--font-display)" }}
                className="truncate text-[15px] font-semibold text-[#2B1F16]"
              >
                挑选开场白 · {cardName}
              </h3>
              <span className="shrink-0 rounded-full border border-[#C5A265]/55 bg-[#FBF6EA] px-2 py-0.5 text-[10.5px] text-[#7A5926]">
                共 {openings.length} 条
              </span>
            </div>
            <div className="mt-0.5 flex flex-wrap items-center gap-2 text-[11px] text-[#735E46]">
              <span>正文开局 {counts.narrative}</span>
              {counts.interactive > 0 && (
                <>
                  <span>·</span>
                  <span className="text-[#2D4178]">交互入口 {counts.interactive}</span>
                </>
              )}
              {counts.promptSeed > 0 && (
                <>
                  <span>·</span>
                  <span className="text-[#78491E]">AI 触发开局 {counts.promptSeed}</span>
                </>
              )}
              {counts.placeholder > 0 && (
                <>
                  <span>·</span>
                  <span className="text-[#963B25]">仅占位符/无正文 {counts.placeholder}</span>
                </>
              )}
            </div>
          </div>

          <div className="flex shrink-0 items-center gap-2">
            {counts.placeholder > 0 && counts.narrative + counts.interactive > 0 && (
              <button
                type="button"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  setHidePlaceholders((v) => !v);
                }}
                className={`rounded-md border px-2 py-1 text-[11px] transition-colors cursor-pointer ${
                  hidePlaceholders
                    ? "border-[#4B6B4F]/55 bg-[#E6EFE4] text-[#2B4E30]"
                    : "border-[#D4BE95] bg-[#FBF6EB] text-[#6E5940] hover:border-[#A88652]"
                }`}
              >
                {hidePlaceholders ? "已隐藏占位符" : "仅看可玩开局"}
              </button>
            )}
            <button
              type="button"
              onClick={onClose}
              className="rounded-md px-2 py-1 text-xs text-[#6E5C48] hover:bg-[#EAE0CA] hover:text-[#2B1F16] cursor-pointer"
            >
              关闭 ✕
            </button>
          </div>
        </div>

        {/* Two-Column Body: Left = Classified List, Right = Full Readable Preview */}
        <div className="grid min-h-0 flex-1 grid-cols-[minmax(250px,320px)_1fr] divide-x divide-[#DEC9A2]">
          {/* Left Column: Opening List */}
          <div className="theater-scroll min-h-0 overflow-y-auto bg-[#F8F1E2]/70 p-2.5 space-y-1.5">
            {visibleOpenings.map((item) => {
              const isFocused = focusedItem?.index === item.index;
              const isCurrent = item.index === currentIndex;
              return (
                <button
                  key={item.index}
                  type="button"
                  onClick={() => {
                    theaterFoley.playClick("soft");
                    setFocusedIndex(item.index);
                  }}
                  onDoubleClick={() => {
                    if (busy) return;
                    onSelect(item.index, mode === "pick_for_new");
                  }}
                  className={`w-full rounded-[9px] border px-2.5 py-2 text-left transition-all cursor-pointer ${
                    isFocused
                      ? "border-[#9E3B49]/70 bg-[#FFFBF2] shadow-[inset_3px_0_0_#9E3B49,0_2px_8px_rgba(72,50,24,0.08)]"
                      : "border-[#E3D3B4]/80 bg-[#FBF6EB]/75 hover:border-[#C5A265] hover:bg-[#FFFDF7]"
                  }`}
                >
                  <div className="flex items-center justify-between gap-1.5">
                    <span className="min-w-0 truncate text-[12px] font-semibold text-[#2E2118]">
                      #{item.ordinal} {item.title}
                    </span>
                    <span
                      className={`shrink-0 rounded border px-1.5 py-[1px] text-[9.5px] font-medium ${kindBadgeClasses(item.kind)}`}
                    >
                      {item.badgeLabel}
                    </span>
                  </div>
                  <div className="mt-1 line-clamp-2 font-serif text-[11px] leading-[1.45] text-[#6A5743]">
                    {item.previewSnippet}
                  </div>
                  <div className="mt-1 flex items-center justify-between text-[10px] text-[#8E785D]">
                    <span>
                      {item.kind === "narrative"
                        ? `约 ${item.proseCharCount} 字`
                        : item.kind === "interactive_launcher"
                          ? "卡内前端页面"
                          : item.kind === "prompt_seed"
                            ? "短指令 · AI 现场生成"
                            : "无独立正文"}
                    </span>
                    {isCurrent && (
                      <span className="font-medium text-[#9E3B49]">
                        {mode === "switch_current" ? "当前使用" : "当前已选"}
                      </span>
                    )}
                  </div>
                </button>
              );
            })}
          </div>

          {/* Right Column: Full Content Preview */}
          <div className="flex min-h-0 flex-col bg-[#FDF9F0]">
            {focusedItem ? (
              <>
                <div className="flex shrink-0 items-center justify-between gap-2 border-b border-[#E6D7BA] px-4 py-2.5">
                  <div className="flex min-w-0 items-center gap-2">
                    <span
                      style={{ fontFamily: "var(--font-display)" }}
                      className="truncate text-[14px] font-semibold text-[#2A1E15]"
                    >
                      #{focusedItem.ordinal} · {focusedItem.title}
                    </span>
                    <span
                      className={`shrink-0 rounded border px-1.5 py-0.5 text-[10px] font-medium ${kindBadgeClasses(focusedItem.kind)}`}
                    >
                      {focusedItem.badgeLabel}
                    </span>
                  </div>
                  {focusedItem.kind === "narrative" && (
                    <span className="shrink-0 font-mono text-[10.5px] text-[#8A7459]">
                      {focusedItem.proseCharCount} 字
                    </span>
                  )}
                </div>

                <div className="theater-scroll min-h-0 flex-1 overflow-y-auto px-5 py-4">
                  {focusedItem.kind === "unsupported_placeholder" && (
                    <div className="mb-3 rounded-[9px] border border-[#C67B5C]/55 bg-[#FBF0EA] px-3.5 py-2.5 text-[12px] leading-relaxed text-[#7A3220]">
                      <div className="font-semibold">提示：这是一条占位符开场白（非正文剧情）</div>
                      <p className="mt-1 text-[11.5px]">
                        该开场白仅包含酒馆宿主脚本标记（
                        <code className="rounded bg-[#F3DFD4] px-1 py-0.5 font-mono text-[11px]">
                          {focusedItem.rawSnippet || "(空)"}
                        </code>
                        ），依赖 SillyTavern 宿主扩展向聊天框直接注入页面，本身不含可读故事文本。
                        {counts.narrative + counts.interactive > 0
                          ? " 建议从左侧选择带有「正文开局」或「交互入口」标记的开场白。"
                          : " 该卡未提供其他备用正文开场白，你仍可直接在输入框写下开场指令开始游玩。"}
                      </p>
                    </div>
                  )}

                  {focusedItem.kind === "prompt_seed" && (
                    <div className="mb-3 rounded-[9px] border border-[#B98B4E]/50 bg-[#FAF2E3] px-3.5 py-2.5 text-[12px] leading-relaxed text-[#65401C]">
                      <div className="font-semibold">AI 触发型短指令开场白</div>
                      <p className="mt-1 text-[11.5px]">
                        作者未在此条预写长篇正文，而是写了一句短指令用于触发对应的世界书设定。切换至此开场白后，点击页面上的「✦ 按此指令生成开场」或「续写」，即可由当前模型现场生成本路线的完整开场剧情。
                      </p>
                    </div>
                  )}

                  {focusedItem.kind === "interactive_launcher" && (
                    <div className="mb-3 rounded-[9px] border border-[#38487E]/35 bg-[#EEF2FA] px-3.5 py-2.5 text-[12px] leading-relaxed text-[#2A3B6A]">
                      <div className="font-semibold">
                        交互式开局入口
                        {focusedItem.matchedWidgetName
                          ? ` · 「${focusedItem.matchedWidgetName}」`
                          : ""}
                      </div>
                      <p className="mt-1 text-[11.5px]">
                        该开场白用于渲染角色卡自带的开局选角 / 路线配置 / 封面界面（需保持顶部视图为「酒馆原版」）。若你想跳过选单直接读剧情，也可在左侧直接选「正文开局」。
                      </p>
                    </div>
                  )}

                  {focusedItem.fullReadableText ? (
                    <div className="whitespace-pre-wrap break-words font-serif text-[13.5px] leading-[1.85] text-[#2F231B] select-text">
                      {focusedItem.fullReadableText}
                    </div>
                  ) : (
                    <div className="rounded-[8px] border border-dashed border-[#D8C49E] bg-[#F7F0E2]/70 p-4 font-mono text-[11.5px] text-[#7D6850] whitespace-pre-wrap break-all">
                      {focusedItem.rawSnippet || "（此开场白无纯文本内容）"}
                    </div>
                  )}
                </div>

                {/* Footer Action Bar */}
                <div className="flex shrink-0 items-center justify-between gap-3 border-t border-[#E6D7BA] bg-[#F7EFE0]/85 px-4 py-2.5">
                  <div className="text-[11px] text-[#7C674E]">
                    {mode === "switch_current"
                      ? "切换仅替换第 1 幕开场内容，随时可切回"
                      : "双击左侧条目可直接选用；支持先选定或立即新开篇章"}
                  </div>
                  <div className="flex shrink-0 items-center gap-2">
                    <GrimoireButton variant="parchment" size="sm" onClick={onClose}>
                      取消
                    </GrimoireButton>
                    {mode === "pick_for_new" && (
                      <GrimoireButton
                        variant="parchment"
                        size="sm"
                        disabled={busy}
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          onSelect(focusedItem.index, false);
                        }}
                      >
                        仅记住此选择
                      </GrimoireButton>
                    )}
                    <GrimoireButton
                      variant="seal"
                      size="sm"
                      disabled={busy}
                      onClick={() => {
                        theaterFoley.playClick("brass");
                        onSelect(focusedItem.index, mode === "pick_for_new");
                      }}
                    >
                      {busy
                        ? "切换中…"
                        : mode === "switch_current"
                          ? focusedItem.index === currentIndex
                            ? "保持此开场白"
                            : `切换至 #${focusedItem.ordinal}`
                          : `以 #${focusedItem.ordinal} 新开篇章`}
                    </GrimoireButton>
                  </div>
                </div>
              </>
            ) : null}
          </div>
        </div>
      </div>
    </div>
  );
};
