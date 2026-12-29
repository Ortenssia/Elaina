import React, { useEffect, useMemo, useState } from "react";
import { createPortal } from "react-dom";
import { convertFileSrc } from "@tauri-apps/api/core";
import { theaterApi, type TheaterCharacterCard } from "../../../Service/theaterApi";
import { theaterFoley } from "../theaterFoley";
import { TheaterLightShadowWidget } from "../renderers/TheaterLightShadowWidget";
import { BookOpenIcon, CheckIcon, FileTextIcon, XIcon } from "../TheaterIcons";

const CopyGlyph: React.FC<{ size?: number }> = ({ size = 13 }) => (
  <svg
    width={size}
    height={size}
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    strokeWidth="2"
    strokeLinecap="round"
    strokeLinejoin="round"
    aria-hidden="true"
  >
    <rect x="9" y="9" width="13" height="13" rx="2" ry="2" />
    <path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" />
  </svg>
);

export type TheaterCardBioTabKey = "creatorNotes" | "description" | "persona" | "overview";

const FULL_CARD_CACHE_MAX = 64;
const fullCardCache = new Map<string, TheaterCharacterCard>();

function rememberFullCard(card: TheaterCharacterCard): TheaterCharacterCard {
  if (!card?.id) return card;
  const normalized: TheaterCharacterCard = {
    ...card,
    isSummary: false,
    lorebookCount: card.lorebookCount ?? card.lorebook?.length ?? 0,
  };
  if (fullCardCache.has(normalized.id)) {
    fullCardCache.delete(normalized.id);
  } else if (fullCardCache.size >= FULL_CARD_CACHE_MAX) {
    const oldestKey = fullCardCache.keys().next().value;
    if (oldestKey) fullCardCache.delete(oldestKey);
  }
  fullCardCache.set(normalized.id, normalized);
  return normalized;
}

export function getCachedFullCard(cardId: string): TheaterCharacterCard | null {
  return fullCardCache.get(cardId) ?? null;
}

/**
 * Fetches a full character card via existing `theater_card` IPC on demand with a bounded
 * in-memory LRU cache so reopening the bio viewer is instant without inflating slim catalog IPC.
 */
export async function fetchFullCardCached(
  cardId: string,
  initialCard?: TheaterCharacterCard | null,
): Promise<TheaterCharacterCard> {
  if (initialCard && initialCard.id === cardId && initialCard.isSummary === false) {
    return rememberFullCard(initialCard);
  }
  const cached = fullCardCache.get(cardId);
  if (cached) {
    return cached;
  }
  const fetched = await theaterApi.getCard(cardId);
  return rememberFullCard(fetched);
}

export interface TheaterCardBioModalProps {
  card: TheaterCharacterCard | null;
  onClose: () => void;
  /** Optional dark-surface override; auto-detects from `document.body.dataset.theaterStageDark` when omitted. */
  isDark?: boolean;
  /** Optional pre-resolved thumbnail/avatar URL; falls back to `convertFileSrc(card.avatarPath)`. */
  avatarSrc?: string | null;
  initialTab?: TheaterCardBioTabKey;
  onNotice?: (msg: string) => void;
}

const RICH_MARKDOWN_OR_HTML_RE =
  /<(?:details|summary|div|p|section|article|blockquote|ul|ol|li|table|h[1-6]|hr|br|span|strong|em|b|i|a|code|pre|img|style)\b|^[ \t]*(?:>|(?:---+|\*\*\*+|___+)[ \t]*$|#{1,6}[ \t]+\S|(?:[-*+]|\d+\.)[ \t]+\S)|\*\*[^*\n]+\*\*|```|`[^`\n]+`/im;

const BLOCK_HTML_OR_MD_RE =
  /<(?:details|div|p|section|article|blockquote|ul|ol|table|h[1-6]|hr)\b|^[ \t]*(?:>|(?:---+|\*\*\*+|___+)[ \t]*$|#{1,6}[ \t]+\S|(?:[-*+]|\d+\.)[ \t]+\S)|```/im;

function hasRichMarkup(text: string): boolean {
  return Boolean(text && RICH_MARKDOWN_OR_HTML_RE.test(text));
}

function hasBlockMarkup(text: string): boolean {
  return Boolean(text && BLOCK_HTML_OR_MD_RE.test(text));
}

function resolveAutoAvatarUrl(card: TheaterCharacterCard | null, avatarSrc?: string | null): string | null {
  if (avatarSrc) return avatarSrc;
  const raw = card?.avatarPath?.trim();
  if (!raw) return null;
  if (/^(?:https?:|data:|blob:|asset:|tauri:)/i.test(raw)) return raw;
  try {
    return convertFileSrc(raw);
  } catch {
    return null;
  }
}

function pickDefaultTab(
  card: TheaterCharacterCard | null,
  initialTab?: TheaterCardBioTabKey,
): TheaterCardBioTabKey {
  if (initialTab) return initialTab;
  if (card?.creatorNotes?.trim()) return "creatorNotes";
  if (card?.description?.trim()) return "description";
  if (card?.personality?.trim() || card?.scenario?.trim()) return "persona";
  return "overview";
}

function renderRichOrPlainSection(
  rawText: string,
  title: string,
  isDark: boolean,
  emptyLabel: string,
) {
  const trimmed = (rawText || "").trim();
  if (!trimmed) {
    return (
      <div
        className={`rounded-xl border border-dashed px-4 py-8 text-center text-[13px] ${
          isDark
            ? "border-white/12 bg-white/[0.02] text-[#8E96A4]"
            : "border-[#D7C4A2] bg-[#FAF4E8]/60 text-[#8A7557]"
        }`}
      >
        {emptyLabel}
      </div>
    );
  }

  if (hasRichMarkup(trimmed)) {
    const useBlockLayout = hasBlockMarkup(trimmed);
    return (
      <div
        className={`min-w-0 max-w-full overflow-x-hidden rounded-xl border px-3.5 py-3 text-[13.5px] leading-[1.72] select-text ${
          isDark
            ? "border-white/10 bg-[#14171D]/85 text-[#E5E7EB]"
            : "border-[#E3D3B5] bg-[#FFFDF8] text-[#2F251E]"
        }`}
      >
        <TheaterLightShadowWidget
          html={trimmed}
          title={title}
          stageTheme={isDark ? "nocturne" : "parchment"}
          preserveWhitespace={!useBlockLayout}
        />
      </div>
    );
  }

  return (
    <div
      className={`min-w-0 max-w-full overflow-x-hidden rounded-xl border px-4 py-3.5 font-serif text-[13.5px] leading-[1.76] whitespace-pre-wrap break-words select-text ${
        isDark
          ? "border-white/10 bg-[#14171D]/85 text-[#E5E7EB]"
          : "border-[#E3D3B5] bg-[#FFFDF8] text-[#2F251E]"
      }`}
    >
      {trimmed}
    </div>
  );
}

export const TheaterCardBioModal: React.FC<TheaterCardBioModalProps> = ({
  card,
  onClose,
  isDark: isDarkProp,
  avatarSrc,
  initialTab,
  onNotice,
}) => {
  const isDark =
    typeof isDarkProp === "boolean"
      ? isDarkProp
      : typeof document !== "undefined" && document.body.dataset.theaterStageDark === "1";

  const cardId = card?.id ?? null;
  const [fullCard, setFullCard] = useState<TheaterCharacterCard | null>(() => {
    if (!card) return null;
    if (card.isSummary === false) return rememberFullCard(card);
    return getCachedFullCard(card.id) ?? card;
  });
  const [loading, setLoading] = useState<boolean>(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [activeTab, setActiveTab] = useState<TheaterCardBioTabKey>(() =>
    pickDefaultTab(fullCard, initialTab),
  );
  const [userPickedTab, setUserPickedTab] = useState<boolean>(false);
  const [copied, setCopied] = useState<boolean>(false);

  // Sync & fetch full card on demand when `cardId` changes
  useEffect(() => {
    if (!card || !cardId) {
      setFullCard(null);
      setLoading(false);
      setLoadError(null);
      setUserPickedTab(false);
      return;
    }

    setLoadError(null);
    setUserPickedTab(false);
    setCopied(false);

    if (card.isSummary === false) {
      const normalized = rememberFullCard(card);
      setFullCard(normalized);
      setActiveTab(pickDefaultTab(normalized, initialTab));
      setLoading(false);
      return;
    }

    const cached = getCachedFullCard(cardId);
    if (cached) {
      setFullCard(cached);
      setActiveTab(pickDefaultTab(cached, initialTab));
      setLoading(false);
      return;
    }

    setFullCard(card);
    setActiveTab(pickDefaultTab(card, initialTab));
    setLoading(true);
    let cancelled = false;

    void fetchFullCardCached(cardId, card)
      .then((loaded) => {
        if (cancelled) return;
        setFullCard(loaded);
        setLoading(false);
      })
      .catch((err) => {
        if (cancelled) return;
        setLoadError(String(err));
        setLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [cardId, card, initialTab]);

  // Once the full card finishes hydrating, auto-select `creatorNotes` if the user hasn't manually switched tabs
  useEffect(() => {
    if (!fullCard || fullCard.isSummary || userPickedTab || initialTab) return;
    setActiveTab(pickDefaultTab(fullCard));
  }, [fullCard, userPickedTab, initialTab]);

  // Escape-to-close (capturing phase so underlying drawers/modals stay open)
  useEffect(() => {
    if (!cardId) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        e.stopImmediatePropagation();
        theaterFoley.playClick("soft");
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [cardId, onClose]);

  const resolvedAvatar = useMemo(
    () => resolveAutoAvatarUrl(fullCard ?? card, avatarSrc),
    [fullCard, card, avatarSrc],
  );

  const effectiveCard = fullCard ?? card;
  const creatorNotes = effectiveCard?.creatorNotes?.trim() ?? "";
  const description = effectiveCard?.description?.trim() ?? "";
  const personality = effectiveCard?.personality?.trim() ?? "";
  const scenario = effectiveCard?.scenario?.trim() ?? "";
  const systemPrompt = effectiveCard?.systemPrompt?.trim() ?? "";

  const lorebookCount =
    effectiveCard?.lorebookCount ?? effectiveCard?.lorebook?.length ?? 0;
  const greetingCount =
    1 +
    (effectiveCard?.alternateGreetingCount ??
      effectiveCard?.alternateGreetings?.filter((g) => Boolean(g?.trim())).length ??
      0);
  const regexCount =
    effectiveCard?.regexCount ?? effectiveCard?.regexScripts?.length ?? 0;

  const activeCopyText = useMemo(() => {
    if (!effectiveCard) return "";
    if (activeTab === "creatorNotes") return creatorNotes;
    if (activeTab === "description") return description;
    if (activeTab === "persona") {
      const parts: string[] = [];
      if (personality) parts.push(`【性格设定】\n${personality}`);
      if (scenario) parts.push(`【场景设定】\n${scenario}`);
      return parts.join("\n\n");
    }
    const sections: string[] = [];
    if (creatorNotes) sections.push(`## 作者备注\n${creatorNotes}`);
    if (description) sections.push(`## 角色设定\n${description}`);
    if (personality) sections.push(`## 性格设定\n${personality}`);
    if (scenario) sections.push(`## 场景设定\n${scenario}`);
    if (systemPrompt) sections.push(`## 系统指令\n${systemPrompt}`);
    return sections.join("\n\n");
  }, [activeTab, effectiveCard, creatorNotes, description, personality, scenario, systemPrompt]);

  if (!effectiveCard || typeof document === "undefined") return null;

  const handleCopyCurrent = async () => {
    if (!activeCopyText.trim()) return;
    theaterFoley.playClick("soft");
    try {
      await navigator.clipboard.writeText(activeCopyText);
      setCopied(true);
      onNotice?.("已复制当前页内容到剪贴板");
      window.setTimeout(() => setCopied(false), 1600);
    } catch {
      onNotice?.("复制失败：当前环境不支持剪贴板写入");
    }
  };

  const tabs: Array<{ key: TheaterCardBioTabKey; label: string; hasContent: boolean }> = [
    { key: "creatorNotes", label: "作者备注", hasContent: Boolean(creatorNotes) },
    { key: "description", label: "角色设定", hasContent: Boolean(description) },
    { key: "persona", label: "性格与场景", hasContent: Boolean(personality || scenario) },
    {
      key: "overview",
      label: "全文总览",
      hasContent: Boolean(creatorNotes || description || personality || scenario || systemPrompt),
    },
  ];

  const modal = (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={`${effectiveCard.name} 角色简介与作者备注`}
      data-testid="theater-card-bio-modal"
      onClick={() => {
        theaterFoley.playClick("soft");
        onClose();
      }}
      className={`fixed inset-0 z-[90] flex items-center justify-center overflow-x-hidden p-2 sm:p-4 ${
        isDark
          ? "bg-[#0D0F14]/76 backdrop-blur-[2px]"
          : "bg-[#231912]/48 backdrop-blur-[2px]"
      }`}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className={`flex w-full max-w-[860px] max-h-[90vh] min-w-0 flex-col overflow-hidden rounded-2xl border shadow-[0_22px_54px_rgba(24,16,10,0.38)] ${
          isDark
            ? "border-[rgba(148,163,184,0.26)] bg-[#191C22] text-[#E5E7EB]"
            : "border-[#C5A265]/75 bg-[#FAF4E8] text-[#2F251E]"
        }`}
      >
        {/* Header */}
        <div
          className={`flex flex-wrap items-start justify-between gap-3 border-b px-4 py-3 sm:px-5 ${
            isDark
              ? "border-white/10 bg-[#14171D]"
              : "border-[#DFC9A1] bg-[#F4EBD7]"
          }`}
        >
          <div className="flex min-w-0 flex-1 items-start gap-3">
            {resolvedAvatar && (
              <img
                src={resolvedAvatar}
                alt={effectiveCard.name}
                className={`h-12 w-12 shrink-0 rounded-xl border object-cover ${
                  isDark ? "border-white/15" : "border-[#C9B186]/75"
                }`}
              />
            )}
            <div className="min-w-0 flex-1 space-y-1">
              <div className="flex flex-wrap items-center gap-2">
                <h2
                  style={{ fontFamily: "var(--font-display)" }}
                  className={`truncate text-[16px] font-semibold tracking-[0.02em] ${
                    isDark ? "text-[#F3ECE0]" : "text-[#2B2019]"
                  }`}
                >
                  {effectiveCard.name}
                </h2>
                {effectiveCard.characterVersion?.trim() && (
                  <span
                    className={`rounded-full border px-2 py-0 text-[11px] font-mono ${
                      isDark
                        ? "border-white/15 bg-white/5 text-[#C4B8A5]"
                        : "border-[#D4BE96] bg-[#FFFDF8] text-[#7A6142]"
                    }`}
                  >
                    v{effectiveCard.characterVersion.trim()}
                  </span>
                )}
              </div>

              <div
                className={`flex flex-wrap items-center gap-x-2 gap-y-0.5 text-[11.5px] ${
                  isDark ? "text-[#9CA3AF]" : "text-[#7A654D]"
                }`}
              >
                <span>世界书 {lorebookCount}</span>
                <span>·</span>
                <span>开场白 {greetingCount}</span>
                <span>·</span>
                <span>正则 {regexCount}</span>
              </div>

              {(effectiveCard.tags?.length ?? 0) > 0 && (
                <div className="flex flex-wrap gap-1 pt-0.5">
                  {effectiveCard.tags.slice(0, 12).map((tag) => {
                    const t = tag.trim();
                    if (!t) return null;
                    return (
                      <span
                        key={t}
                        className={`rounded-full border px-2 py-0 text-[10.5px] ${
                          isDark
                            ? "border-white/12 bg-white/[0.05] text-[#D1C4AD]"
                            : "border-[#D7C29B] bg-[#FFFDF8] text-[#6B5439]"
                        }`}
                      >
                        #{t}
                      </span>
                    );
                  })}
                </div>
              )}
            </div>
          </div>

          <div className="flex shrink-0 items-center gap-1.5">
            <button
              type="button"
              disabled={!activeCopyText.trim()}
              onClick={() => void handleCopyCurrent()}
              data-testid="card-bio-copy-btn"
              className={`inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-[12px] transition-colors cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed ${
                isDark
                  ? "border-white/15 bg-white/[0.06] text-[#E5E7EB] hover:bg-white/12"
                  : "border-[#CFB88E] bg-[#FFFDF8] text-[#5B452E] hover:bg-[#EFE4CE]"
              }`}
              title="复制当前标签页文本"
            >
              {copied ? <CheckIcon size={13} /> : <CopyGlyph size={13} />}
              <span>{copied ? "已复制" : "复制当前页"}</span>
            </button>
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                onClose();
              }}
              data-testid="card-bio-close-btn"
              className={`inline-flex items-center gap-1 rounded-lg border px-2.5 py-1 text-[12px] transition-colors cursor-pointer ${
                isDark
                  ? "border-white/15 bg-white/[0.06] text-[#D1D5DB] hover:bg-white/12"
                  : "border-[#CFB88E] bg-[#FFFDF8] text-[#5B452E] hover:bg-[#EFE4CE]"
              }`}
              title="关闭 (Esc)"
            >
              <XIcon size={13} />
              <span className="hidden sm:inline">关闭 (Esc)</span>
            </button>
          </div>
        </div>

        {/* Tab Strip */}
        <div
          className={`flex flex-wrap items-center gap-1.5 border-b px-4 py-2 sm:px-5 ${
            isDark
              ? "border-white/10 bg-[#161920]"
              : "border-[#E5D5B6] bg-[#F7F0E0]"
          }`}
        >
          {tabs.map((tab) => {
            const active = activeTab === tab.key;
            return (
              <button
                key={tab.key}
                type="button"
                role="tab"
                aria-selected={active}
                data-testid={`card-bio-tab-${tab.key}`}
                onClick={() => {
                  theaterFoley.playClick("soft");
                  setUserPickedTab(true);
                  setActiveTab(tab.key);
                }}
                className={`inline-flex items-center gap-1.5 rounded-lg border px-3 py-1 text-[12.5px] transition-colors cursor-pointer ${
                  active
                    ? isDark
                      ? "border-[#D8B986]/60 bg-[#D8B986]/18 font-semibold text-[#F4E6C8]"
                      : "border-[#9E3B49]/55 bg-[#3B2E24] font-semibold text-[#FBF5E8]"
                    : isDark
                      ? "border-white/10 bg-transparent text-[#9CA3AF] hover:bg-white/[0.06] hover:text-[#E5E7EB]"
                      : "border-[#DFCFAF] bg-[#FFFDF8]/75 text-[#68533B] hover:bg-[#EFE4CE]"
                }`}
              >
                {tab.key === "creatorNotes" ? (
                  <BookOpenIcon size={13} />
                ) : (
                  <FileTextIcon size={13} />
                )}
                <span>{tab.label}</span>
                {!tab.hasContent && !loading && (
                  <span className="text-[10.5px] opacity-60">(空)</span>
                )}
              </button>
            );
          })}
        </div>

        {/* Scrollable Body */}
        <div className="min-h-0 flex-1 overflow-y-auto overflow-x-hidden px-4 py-3.5 sm:px-5">
          {loading ? (
            <div className="flex flex-col items-center justify-center gap-2.5 py-12 text-[13px]">
              <span
                className={`h-5 w-5 animate-spin rounded-full border-2 border-t-transparent ${
                  isDark ? "border-[#D8B986]" : "border-[#8E3535]"
                }`}
              />
              <span className={isDark ? "text-[#9CA3AF]" : "text-[#7A654D]"}>
                正在按需读取完整角色卡设定与作者备注……
              </span>
            </div>
          ) : loadError ? (
            <div
              className={`rounded-xl border px-4 py-3 text-[12.5px] ${
                isDark
                  ? "border-rose-400/35 bg-rose-950/35 text-rose-200"
                  : "border-[#C67B5C]/50 bg-[#FBF0EA] text-[#7E3422]"
              }`}
            >
              加载完整角色卡失败：{loadError}
            </div>
          ) : (
            <>
              {activeTab === "creatorNotes" &&
                renderRichOrPlainSection(
                  creatorNotes,
                  `${effectiveCard.name} · 作者备注`,
                  isDark,
                  "该角色卡未填写作者备注（Creator Notes）。可切换上方「角色设定」查看详细设定。",
                )}

              {activeTab === "description" &&
                renderRichOrPlainSection(
                  description,
                  `${effectiveCard.name} · 角色设定`,
                  isDark,
                  "该角色卡未填写角色设定（Description）。",
                )}

              {activeTab === "persona" && (
                <div className="space-y-4">
                  <section className="space-y-1.5">
                    <h3
                      className={`text-[12.5px] font-semibold tracking-[0.04em] ${
                        isDark ? "text-[#E2C287]" : "text-[#7A5730]"
                      }`}
                    >
                      性格设定（Personality）
                    </h3>
                    {renderRichOrPlainSection(
                      personality,
                      `${effectiveCard.name} · 性格设定`,
                      isDark,
                      "该角色卡未单独填写性格字段。",
                    )}
                  </section>

                  <section className="space-y-1.5">
                    <h3
                      className={`text-[12.5px] font-semibold tracking-[0.04em] ${
                        isDark ? "text-[#E2C287]" : "text-[#7A5730]"
                      }`}
                    >
                      场景设定（Scenario）
                    </h3>
                    {renderRichOrPlainSection(
                      scenario,
                      `${effectiveCard.name} · 场景设定`,
                      isDark,
                      "该角色卡未单独填写场景字段。",
                    )}
                  </section>
                </div>
              )}

              {activeTab === "overview" && (
                <div className="space-y-4">
                  {[
                    { key: "notes", heading: "作者备注（Creator Notes）", text: creatorNotes },
                    { key: "desc", heading: "角色设定（Description）", text: description },
                    { key: "pers", heading: "性格设定（Personality）", text: personality },
                    { key: "scen", heading: "场景设定（Scenario）", text: scenario },
                    { key: "sys", heading: "系统指令（System Prompt）", text: systemPrompt },
                  ]
                    .filter((sec) => Boolean(sec.text))
                    .map((sec) => (
                      <section key={sec.key} className="space-y-1.5">
                        <h3
                          className={`text-[12.5px] font-semibold tracking-[0.04em] ${
                            isDark ? "text-[#E2C287]" : "text-[#7A5730]"
                          }`}
                        >
                          {sec.heading}
                        </h3>
                        {renderRichOrPlainSection(
                          sec.text,
                          `${effectiveCard.name} · ${sec.heading}`,
                          isDark,
                          "",
                        )}
                      </section>
                    ))}
                  {!creatorNotes && !description && !personality && !scenario && !systemPrompt && (
                    <div
                      className={`rounded-xl border border-dashed px-4 py-8 text-center text-[13px] ${
                        isDark
                          ? "border-white/12 bg-white/[0.02] text-[#8E96A4]"
                          : "border-[#D7C4A2] bg-[#FAF4E8]/60 text-[#8A7557]"
                      }`}
                    >
                      该角色卡暂无可展示的简介或备注内容。
                    </div>
                  )}
                </div>
              )}
            </>
          )}
        </div>
      </div>
    </div>
  );

  return createPortal(modal, document.body);
};
