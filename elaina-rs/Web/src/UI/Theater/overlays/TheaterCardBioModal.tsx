import React, { useEffect, useMemo, useState } from "react";
import { createPortal } from "react-dom";
import { convertFileSrc } from "@tauri-apps/api/core";
import {
  resolveCardExpressionSprite,
  theaterApi,
  type TheaterCharacterCard,
  type TheaterLorebookEntry,
} from "../../../Service/theaterApi";
import { theaterFoley } from "../theaterFoley";
import { getTheaterPortalContainer } from "../theaterPortal";
import { TheaterLightShadowWidget } from "../renderers/TheaterLightShadowWidget";
import { BookOpenIcon, CheckIcon, FileTextIcon, XIcon } from "../TheaterIcons";

export type TheaterCardBioTabKey =
  | "creatorNotes"
  | "description"
  | "persona"
  | "opening"
  | "lorebook"
  | "overview";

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
  /** Optional pre-resolved thumbnail/avatar URL or local path; automatically normalized via `convertFileSrc`. */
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

function isUrlScheme(raw: string): boolean {
  return /^(?:https?:|data:|blob:|asset:|tauri:|\/)/i.test(raw);
}

function isAbsoluteFsPath(raw: string): boolean {
  return /^(?:[a-zA-Z]:[\\/]|\\\\|\/)/.test(raw);
}

function toDisplayAssetUrl(raw: string | null | undefined): string | null {
  const trimmed = (raw ?? "").trim();
  if (!trimmed) return null;
  if (isUrlScheme(trimmed)) return trimmed;
  try {
    return convertFileSrc(trimmed);
  } catch {
    return null;
  }
}

/**
 * Resolves the best displayable avatar URL for a card:
 * prefers explicit `avatarSrc`, then the caller's catalog card path (which `theater_state`
 * resolves to an absolute path) before falling back to `fullCard` (whose `avatarPath` may be
 * relative on some saves), always normalizing raw filesystem paths via `convertFileSrc`.
 */
function resolveAutoAvatarUrl(
  callerCard: TheaterCharacterCard | null,
  fullCard: TheaterCharacterCard | null,
  avatarSrc?: string | null,
): string | null {
  const explicit = toDisplayAssetUrl(avatarSrc);
  if (explicit) return explicit;

  const callerPath = resolveCardExpressionSprite(callerCard, "gentle");
  const fullPath = resolveCardExpressionSprite(fullCard, "gentle");

  if (callerPath && (isUrlScheme(callerPath) || isAbsoluteFsPath(callerPath))) {
    return toDisplayAssetUrl(callerPath);
  }
  if (fullPath && (isUrlScheme(fullPath) || isAbsoluteFsPath(fullPath))) {
    return toDisplayAssetUrl(fullPath);
  }
  return toDisplayAssetUrl(callerPath || fullPath);
}

export function stripHiddenCbsComments(raw?: string | null): string {
  if (!raw) return "";
  return raw.replace(/\{\{\/\/[\s\S]*?\}\}/g, "").trim();
}

function isInitVarLorebookEntry(entry: TheaterLorebookEntry): boolean {
  const name = (entry.name ?? "").trim();
  return /^\[?\s*initvar\s*\]?/i.test(name) || /\[initvar\]/i.test(name);
}

function getReadableLorebookEntries(card: TheaterCharacterCard | null): TheaterLorebookEntry[] {
  if (!card?.lorebook?.length) return [];
  const out: TheaterLorebookEntry[] = [];
  for (const entry of card.lorebook) {
    if (!entry || isInitVarLorebookEntry(entry)) continue;
    const cleaned = stripHiddenCbsComments(entry.content);
    if (!cleaned) continue;
    out.push(cleaned === entry.content ? entry : { ...entry, content: cleaned });
  }
  return out;
}

function getCardOpenings(
  card: TheaterCharacterCard | null,
): Array<{ label: string; text: string }> {
  if (!card) return [];
  const list: Array<{ label: string; text: string }> = [];
  const first = stripHiddenCbsComments(card.firstMes);
  if (first) {
    list.push({ label: "主开场白", text: first });
  }
  const alts = card.alternateGreetings ?? [];
  for (let i = 0; i < alts.length; i++) {
    const trimmed = stripHiddenCbsComments(alts[i]);
    if (trimmed) {
      list.push({ label: `备用开场白 #${i + 1}`, text: trimmed });
    }
  }
  return list;
}

function pickDefaultTab(
  card: TheaterCharacterCard | null,
  initialTab?: TheaterCardBioTabKey,
): TheaterCardBioTabKey {
  if (initialTab) return initialTab;
  if (stripHiddenCbsComments(card?.creatorNotes)) return "creatorNotes";
  if (stripHiddenCbsComments(card?.description)) return "description";
  if (
    stripHiddenCbsComments(card?.personality) ||
    stripHiddenCbsComments(card?.scenario)
  ) {
    return "persona";
  }
  if (getCardOpenings(card).length > 0) return "opening";
  if (getReadableLorebookEntries(card).length > 0) return "lorebook";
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
      <div className="rounded-xl border border-dashed border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-4 py-8 text-center text-[13px] text-[var(--th-ink-muted)]">
        {emptyLabel}
      </div>
    );
  }

  if (hasRichMarkup(trimmed)) {
    const useBlockLayout = hasBlockMarkup(trimmed);
    return (
      <div className="min-w-0 max-w-full overflow-x-hidden rounded-xl border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-3.5 py-3 text-[13.5px] leading-[1.72] text-[var(--th-ink-primary)] select-text">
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
    <div className="min-w-0 max-w-full overflow-x-hidden rounded-xl border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-4 py-3.5 font-serif text-[13.5px] leading-[1.76] text-[var(--th-ink-primary)] whitespace-pre-wrap break-words select-text">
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
  const [openingIdx, setOpeningIdx] = useState<number>(0);
  const [expandedLoreIds, setExpandedLoreIds] = useState<Record<string, boolean>>({});
  const [copied, setCopied] = useState<boolean>(false);
  const [avatarFailed, setAvatarFailed] = useState<boolean>(false);

  // Sync & fetch full card on demand when `cardId` changes
  useEffect(() => {
    if (!card || !cardId) {
      setFullCard(null);
      setLoading(false);
      setLoadError(null);
      setUserPickedTab(false);
      setOpeningIdx(0);
      setExpandedLoreIds({});
      return;
    }

    setLoadError(null);
    setUserPickedTab(false);
    setOpeningIdx(0);
    setExpandedLoreIds({});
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

  // Once the full card finishes hydrating, auto-select the best populated tab if user hasn't picked one manually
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
    () => resolveAutoAvatarUrl(card, fullCard, avatarSrc),
    [card, fullCard, avatarSrc],
  );

  useEffect(() => {
    setAvatarFailed(false);
  }, [resolvedAvatar, cardId]);

  const effectiveCard = fullCard ?? card;
  const creatorNotes = stripHiddenCbsComments(effectiveCard?.creatorNotes);
  const description = stripHiddenCbsComments(effectiveCard?.description);
  const personality = stripHiddenCbsComments(effectiveCard?.personality);
  const scenario = stripHiddenCbsComments(effectiveCard?.scenario);
  const systemPrompt = stripHiddenCbsComments(effectiveCard?.systemPrompt);

  const openings = useMemo(() => getCardOpenings(effectiveCard), [effectiveCard]);
  const safeOpeningIdx = Math.max(0, Math.min(openingIdx, Math.max(0, openings.length - 1)));
  const activeOpening = openings[safeOpeningIdx] ?? null;

  const readableLorebookEntries = useMemo(
    () => getReadableLorebookEntries(effectiveCard),
    [effectiveCard],
  );
  const enabledReadableLorebookEntries = useMemo(
    () => readableLorebookEntries.filter((entry) => entry.enabled !== false),
    [readableLorebookEntries],
  );

  // Auto-expand first 2 lorebook entries when opening a fresh card
  useEffect(() => {
    if (readableLorebookEntries.length === 0) return;
    setExpandedLoreIds((prev) => {
      if (Object.keys(prev).length > 0) return prev;
      const initial: Record<string, boolean> = {};
      readableLorebookEntries.slice(0, 2).forEach((entry, idx) => {
        initial[entry.id || `lore_${idx}`] = true;
      });
      return initial;
    });
  }, [readableLorebookEntries]);

  const lorebookCount =
    effectiveCard?.lorebookCount ?? effectiveCard?.lorebook?.length ?? 0;
  const greetingCount =
    openings.length > 0
      ? openings.length
      : 1 +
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
    if (activeTab === "opening") {
      return activeOpening?.text ?? "";
    }
    if (activeTab === "lorebook") {
      return readableLorebookEntries
        .map((entry, idx) => {
          const title = entry.name?.trim() || `词条 #${idx + 1}`;
          return `### ${title}\n${entry.content.trim()}`;
        })
        .join("\n\n");
    }
    const sections: string[] = [];
    if (creatorNotes) sections.push(`## 作者备注\n${creatorNotes}`);
    if (description) sections.push(`## 角色设定\n${description}`);
    if (personality) sections.push(`## 性格设定\n${personality}`);
    if (scenario) sections.push(`## 场景设定\n${scenario}`);
    if (systemPrompt) sections.push(`## 系统指令\n${systemPrompt}`);
    if (!creatorNotes && !description) {
      if (openings[0]?.text) {
        sections.push(`## 主开场白\n${openings[0].text}`);
      }
      if (enabledReadableLorebookEntries.length > 0) {
        const loreDump = enabledReadableLorebookEntries
          .map((e, i) => `### ${e.name?.trim() || `词条 #${i + 1}`}\n${e.content.trim()}`)
          .join("\n\n");
        sections.push(`## 世界书设定概览\n${loreDump}`);
      }
    }
    return sections.join("\n\n");
  }, [
    activeTab,
    effectiveCard,
    creatorNotes,
    description,
    personality,
    scenario,
    systemPrompt,
    activeOpening,
    openings,
    readableLorebookEntries,
    enabledReadableLorebookEntries,
  ]);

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

  const overviewHasPrimaryBio = Boolean(creatorNotes || description);
  const overviewHasAnyContent = Boolean(
    creatorNotes ||
      description ||
      personality ||
      scenario ||
      systemPrompt ||
      openings.length > 0 ||
      enabledReadableLorebookEntries.length > 0,
  );

  const tabs: Array<{ key: TheaterCardBioTabKey; label: string; hasContent: boolean }> = [
    { key: "creatorNotes", label: "作者备注", hasContent: Boolean(creatorNotes) },
    { key: "description", label: "角色设定", hasContent: Boolean(description) },
    { key: "persona", label: "性格与场景", hasContent: Boolean(personality || scenario) },
    { key: "opening", label: "开场白", hasContent: openings.length > 0 },
    {
      key: "lorebook",
      label:
        readableLorebookEntries.length > 0
          ? `世界书概览 (${readableLorebookEntries.length})`
          : "世界书概览",
      hasContent: readableLorebookEntries.length > 0,
    },
    { key: "overview", label: "全文总览", hasContent: overviewHasAnyContent },
  ];

  const cardInitial = (effectiveCard.name || "角").trim().slice(0, 1).toUpperCase();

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
      className="fixed inset-0 z-[var(--th-z-modal,80)] flex items-center justify-center overflow-x-hidden bg-[var(--th-bg-overlay)] p-2 backdrop-blur-[2px] sm:p-4"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        style={{ boxShadow: "var(--th-shadow-popover)" }}
        className="flex w-full max-w-[860px] max-h-[90vh] min-w-0 flex-col overflow-hidden rounded-2xl border border-[var(--th-border-strong)] bg-[var(--th-bg-surface)] text-[var(--th-ink-primary)]"
      >
        {/* Header */}
        <div className="flex flex-wrap items-start justify-between gap-3 border-b border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-4 py-3 sm:px-5">
          <div className="flex min-w-0 flex-1 items-start gap-3">
            {resolvedAvatar && !avatarFailed ? (
              <img
                src={resolvedAvatar}
                alt={effectiveCard.name}
                onError={() => setAvatarFailed(true)}
                className="h-12 w-12 shrink-0 rounded-xl border border-[var(--th-border-strong)] object-cover object-top"
              />
            ) : (
              <div
                aria-hidden="true"
                style={{ fontFamily: "var(--font-display)" }}
                className="flex h-12 w-12 shrink-0 items-center justify-center rounded-xl border border-[var(--th-border-strong)] bg-[var(--th-bg-elevated)] text-[18px] font-semibold text-[var(--th-accent)] select-none"
              >
                {cardInitial}
              </div>
            )}
            <div className="min-w-0 flex-1 space-y-1">
              <div className="flex flex-wrap items-center gap-2">
                <h2
                  style={{ fontFamily: "var(--font-display)" }}
                  className="truncate text-[16px] font-semibold tracking-[0.02em] text-[var(--th-ink-primary)]"
                >
                  {effectiveCard.name}
                </h2>
                {effectiveCard.characterVersion?.trim() && (
                  <span className="rounded-full border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-2 py-0 text-[11px] font-mono text-[var(--th-ink-muted)]">
                    v{effectiveCard.characterVersion.trim()}
                  </span>
                )}
              </div>

              <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-[11.5px] text-[var(--th-ink-muted)]">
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
                        className="rounded-full border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-2 py-0 text-[10.5px] text-[var(--th-ink-secondary)]"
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
              className="inline-flex items-center gap-1.5 rounded-lg border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-2.5 py-1 text-[12px] text-[var(--th-ink-secondary)] transition-colors hover:bg-[var(--th-bg-hover)] hover:text-[var(--th-ink-primary)] cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed"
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
              className="inline-flex items-center gap-1 rounded-lg border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-2.5 py-1 text-[12px] text-[var(--th-ink-secondary)] transition-colors hover:bg-[var(--th-bg-hover)] hover:text-[var(--th-ink-primary)] cursor-pointer"
              title="关闭 (Esc)"
            >
              <XIcon size={13} />
              <span className="hidden sm:inline">关闭 (Esc)</span>
            </button>
          </div>
        </div>

        {/* Tab Strip */}
        <div className="flex flex-wrap items-center gap-1.5 border-b border-[var(--th-border)] bg-[var(--th-bg-canvas)] px-4 py-2 sm:px-5">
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
                    ? "border-[var(--th-accent)] bg-[var(--th-accent)] font-semibold text-[var(--th-accent-ink)]"
                    : "border-[var(--th-border)] bg-[var(--th-bg-elevated)] text-[var(--th-ink-secondary)] hover:bg-[var(--th-bg-hover)] hover:text-[var(--th-ink-primary)]"
                }`}
              >
                {tab.key === "creatorNotes" || tab.key === "lorebook" ? (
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
              <span className="h-5 w-5 animate-spin rounded-full border-2 border-[var(--th-accent)] border-t-transparent" />
              <span className="text-[var(--th-ink-muted)]">
                正在按需读取完整角色卡设定与作者备注……
              </span>
            </div>
          ) : loadError ? (
            <div className="rounded-xl border border-[var(--th-danger)]/45 bg-[var(--th-danger-soft)] px-4 py-3 text-[12.5px] text-[var(--th-danger)]">
              加载完整角色卡失败：{loadError}
            </div>
          ) : (
            <>
              {activeTab === "creatorNotes" &&
                renderRichOrPlainSection(
                  creatorNotes,
                  `${effectiveCard.name} · 作者备注`,
                  isDark,
                  "该角色卡未填写作者备注（Creator Notes）。可切换上方「角色设定」「开场白」或「世界书概览」查看设定。",
                )}

              {activeTab === "description" &&
                renderRichOrPlainSection(
                  description,
                  `${effectiveCard.name} · 角色设定`,
                  isDark,
                  "该角色卡未填写角色设定（Description），设定可能主要写在「开场白」或「世界书概览」中。",
                )}

              {activeTab === "persona" && (
                <div className="space-y-4">
                  <section className="space-y-1.5">
                    <h3 className="text-[12.5px] font-semibold tracking-[0.04em] text-[var(--th-accent)]">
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
                    <h3 className="text-[12.5px] font-semibold tracking-[0.04em] text-[var(--th-accent)]">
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

              {activeTab === "opening" && (
                <div className="space-y-3">
                  {openings.length > 1 && (
                    <div className="flex flex-wrap items-center gap-1.5">
                      {openings.map((op, idx) => {
                        const active = idx === safeOpeningIdx;
                        return (
                          <button
                            key={op.label}
                            type="button"
                            onClick={() => {
                              theaterFoley.playClick("soft");
                              setOpeningIdx(idx);
                            }}
                            className={`rounded-lg border px-2.5 py-1 text-[12px] transition-colors cursor-pointer ${
                              active
                                ? "border-[var(--th-accent)] bg-[var(--th-accent)] font-medium text-[var(--th-accent-ink)]"
                                : "border-[var(--th-border)] bg-[var(--th-bg-elevated)] text-[var(--th-ink-secondary)] hover:bg-[var(--th-bg-hover)] hover:text-[var(--th-ink-primary)]"
                            }`}
                          >
                            {op.label}
                          </button>
                        );
                      })}
                    </div>
                  )}
                  {renderRichOrPlainSection(
                    activeOpening?.text ?? "",
                    `${effectiveCard.name} · ${activeOpening?.label ?? "开场白"}`,
                    isDark,
                    "该角色卡未填写开场白（First Message）。",
                  )}
                </div>
              )}

              {activeTab === "lorebook" && (
                <div className="space-y-2.5">
                  {readableLorebookEntries.length === 0 ? (
                    <div className="rounded-xl border border-dashed border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-4 py-8 text-center text-[13px] text-[var(--th-ink-muted)]">
                      该角色卡暂无可展示的内嵌世界书词条。
                    </div>
                  ) : (
                    <>
                      <div className="flex flex-wrap items-center justify-between gap-2 text-[12px]">
                        <span className="text-[var(--th-ink-muted)]">
                          共 {readableLorebookEntries.length} 条设定词条（已自动隐藏 [InitVar] 与空词条）
                        </span>
                        <div className="flex items-center gap-1.5">
                          <button
                            type="button"
                            onClick={() => {
                              theaterFoley.playClick("soft");
                              const next: Record<string, boolean> = {};
                              readableLorebookEntries.forEach((e, i) => {
                                next[e.id || `lore_${i}`] = true;
                              });
                              setExpandedLoreIds(next);
                            }}
                            className="rounded-md border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-2 py-0.5 text-[11.5px] text-[var(--th-ink-secondary)] transition-colors hover:bg-[var(--th-bg-hover)] hover:text-[var(--th-ink-primary)] cursor-pointer"
                          >
                            全部展开
                          </button>
                          <button
                            type="button"
                            onClick={() => {
                              theaterFoley.playClick("soft");
                              setExpandedLoreIds({});
                            }}
                            className="rounded-md border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-2 py-0.5 text-[11.5px] text-[var(--th-ink-secondary)] transition-colors hover:bg-[var(--th-bg-hover)] hover:text-[var(--th-ink-primary)] cursor-pointer"
                          >
                            全部收起
                          </button>
                        </div>
                      </div>

                      <div className="space-y-2">
                        {readableLorebookEntries.map((entry, idx) => {
                          const keyId = entry.id || `lore_${idx}`;
                          const isOpen = Boolean(expandedLoreIds[keyId]);
                          const isDisabled = entry.enabled === false;
                          const isConstant = Boolean(entry.constant);
                          const keys = (entry.keys ?? []).filter((k) => Boolean(k?.trim()));
                          return (
                            <div
                              key={keyId}
                              className="overflow-hidden rounded-xl border border-[var(--th-border)] bg-[var(--th-bg-elevated)]"
                            >
                              <button
                                type="button"
                                aria-expanded={isOpen}
                                onClick={() => {
                                  theaterFoley.playClick("soft");
                                  setExpandedLoreIds((prev) => ({
                                    ...prev,
                                    [keyId]: !prev[keyId],
                                  }));
                                }}
                                className="flex w-full flex-wrap items-center justify-between gap-2 px-3.5 py-2 text-left transition-colors hover:bg-[var(--th-bg-hover)] cursor-pointer"
                              >
                                <div className="flex min-w-0 flex-1 items-center gap-2">
                                  <span className="shrink-0 text-[10px] opacity-70">
                                    {isOpen ? "▾" : "▸"}
                                  </span>
                                  <span
                                    className={`truncate text-[13px] font-medium ${
                                      isDisabled ? "line-through opacity-55" : ""
                                    }`}
                                  >
                                    {entry.name?.trim() || `词条 #${idx + 1}`}
                                  </span>
                                </div>
                                <div className="flex shrink-0 flex-wrap items-center gap-1">
                                  {isDisabled ? (
                                    <span className="rounded-full border border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-2 py-0 text-[10.5px] text-[var(--th-ink-muted)]">
                                      已禁用
                                    </span>
                                  ) : isConstant ? (
                                    <span className="rounded-full border border-[var(--th-border-strong)] bg-[var(--th-accent-soft)] px-2 py-0 text-[10.5px] font-medium text-[var(--th-accent)]">
                                      常驻
                                    </span>
                                  ) : (
                                    <span className="rounded-full border border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-2 py-0 text-[10.5px] text-[var(--th-ink-secondary)]">
                                      触发
                                    </span>
                                  )}
                                  <span className="text-[10.5px] opacity-60">
                                    {entry.content.trim().length} 字
                                  </span>
                                </div>
                              </button>

                              {isOpen && (
                                <div className="space-y-2 border-t border-[var(--th-border)] px-3.5 py-2.5">
                                  {keys.length > 0 && (
                                    <div className="flex flex-wrap gap-1">
                                      {keys.slice(0, 6).map((kw) => (
                                        <span
                                          key={kw}
                                          className="rounded border border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-1.5 py-0 text-[10.5px] text-[var(--th-ink-secondary)]"
                                        >
                                          {kw}
                                        </span>
                                      ))}
                                      {keys.length > 6 && (
                                        <span className="text-[10.5px] opacity-60">
                                          +{keys.length - 6}
                                        </span>
                                      )}
                                    </div>
                                  )}
                                  <div className="font-serif text-[13px] leading-[1.72] whitespace-pre-wrap break-words select-text">
                                    {entry.content.trim()}
                                  </div>
                                </div>
                              )}
                            </div>
                          );
                        })}
                      </div>
                    </>
                  )}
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
                        <h3 className="text-[12.5px] font-semibold tracking-[0.04em] text-[var(--th-accent)]">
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

                  {!overviewHasPrimaryBio && openings[0]?.text && (
                    <section className="space-y-1.5">
                      <h3 className="text-[12.5px] font-semibold tracking-[0.04em] text-[var(--th-accent)]">
                        主开场白（First Message）
                      </h3>
                      {renderRichOrPlainSection(
                        openings[0].text,
                        `${effectiveCard.name} · 主开场白`,
                        isDark,
                        "",
                      )}
                    </section>
                  )}

                  {!overviewHasPrimaryBio && enabledReadableLorebookEntries.length > 0 && (
                    <section className="space-y-2">
                      <div className="flex items-center justify-between gap-2">
                        <h3 className="text-[12.5px] font-semibold tracking-[0.04em] text-[var(--th-accent)]">
                          世界书设定概览（启用 {enabledReadableLorebookEntries.length} 条）
                        </h3>
                        <button
                          type="button"
                          onClick={() => {
                            theaterFoley.playClick("soft");
                            setUserPickedTab(true);
                            setActiveTab("lorebook");
                          }}
                          className="text-[11.5px] text-[var(--th-accent)] underline-offset-2 hover:underline cursor-pointer"
                        >
                          查看全部词条 →
                        </button>
                      </div>
                      <div className="space-y-2">
                        {enabledReadableLorebookEntries.slice(0, 8).map((entry, idx) => (
                          <div
                            key={entry.id || `ov_lore_${idx}`}
                            className="rounded-xl border border-[var(--th-border)] bg-[var(--th-bg-elevated)] px-3.5 py-2.5"
                          >
                            <div className="mb-1 flex items-center justify-between gap-2">
                              <span className="text-[12.5px] font-semibold">
                                {entry.name?.trim() || `词条 #${idx + 1}`}
                              </span>
                              {entry.constant && (
                                <span className="rounded-full border border-[var(--th-border-strong)] bg-[var(--th-accent-soft)] px-2 py-0 text-[10px] text-[var(--th-accent)]">
                                  常驻
                                </span>
                              )}
                            </div>
                            <p className="line-clamp-4 font-serif text-[12.5px] leading-relaxed whitespace-pre-wrap break-words opacity-90 select-text">
                              {entry.content.trim()}
                            </p>
                          </div>
                        ))}
                      </div>
                    </section>
                  )}

                  {!overviewHasAnyContent && (
                    <div className="rounded-xl border border-dashed border-[var(--th-border)] bg-[var(--th-bg-subtle)] px-4 py-8 text-center text-[13px] text-[var(--th-ink-muted)]">
                      该角色卡暂无可展示的简介、备注、开场白或世界书内容。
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

  return createPortal(modal, getTheaterPortalContainer());
};
