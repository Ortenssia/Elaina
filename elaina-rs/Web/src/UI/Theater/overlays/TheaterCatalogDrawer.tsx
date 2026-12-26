import React, { useEffect, useMemo, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { elainaLineartFace } from "../../../assets/grimoireAssets";
import {
  theaterApi,
  type TheaterCharacterCard,
  type TheaterSession,
  type TheaterSessionSummary,
  type TheaterStateSnapshot,
} from "../../../Service/theaterApi";
import { GrimoireButton } from "../../Grimoire/GrimoireControls";
import { theaterFoley } from "../theaterFoley";
import { analyzeCardCompatibility } from "../cardCompatibility";
import { classifyTheaterPreset, classifyTheaterWorldbook } from "../theaterAssetBadges";
import { isTheaterMobileRuntime } from "../utils/mobileRuntime";

export interface TheaterBookcaseEntry {
  card: TheaterCharacterCard;
  sessions: TheaterSessionSummary[];
  isCurrentCard: boolean;
}

export interface TheaterCatalogDrawerProps {
  cards: TheaterCharacterCard[];
  sessions: TheaterSessionSummary[];
  activeSession: TheaterSession | null;
  activeCard: TheaterCharacterCard | null;
  theaterSnapshot: TheaterStateSnapshot | null;
  fileInputRef: React.RefObject<HTMLInputElement | null>;
  drawerSearch: string;
  setDrawerSearch: (v: string) => void;
  bookcaseData: {
    entries: TheaterBookcaseEntry[];
    orphanedSessions: TheaterSessionSummary[];
  };
  expandedCardIds: Record<string, boolean>;
  setExpandedCardIds: React.Dispatch<React.SetStateAction<Record<string, boolean>>>;
  greetingSelections: Record<string, number>;
  setGreetingSelections: React.Dispatch<React.SetStateAction<Record<string, number>>>;
  editingVoiceCardId: string | null;
  setEditingVoiceCardId: (id: string | null) => void;
  voiceDraftMode: "default" | "gpt-sovits-v5turbo";
  setVoiceDraftMode: (m: "default" | "gpt-sovits-v5turbo") => void;
  voiceDraftModel: string;
  setVoiceDraftModel: (v: string) => void;
  voiceDraftLang: string;
  setVoiceDraftLang: (v: string) => void;
  voiceDraftRefAudio: string;
  setVoiceDraftRefAudio: (v: string) => void;
  confirmDeleteSessionId: string | null;
  setConfirmDeleteSessionId: (id: string | null) => void;
  renamingSessionId: string | null;
  setRenamingSessionId: (id: string | null) => void;
  renameSessionDraft: string;
  setRenameSessionDraft: (v: string) => void;
  confirmDeleteCardId: string | null;
  setConfirmDeleteCardId: (id: string | null) => void;
  resolveCardThumbPath: (card: TheaterCharacterCard) => string | null;
  formatRelativeTimeShort: (iso?: string | null) => string;
  onClose: () => void;
  onImportFiles: (files: FileList | null) => Promise<void>;
  onToggleMemoryScope: () => void;
  onToggleFlowback: () => void;
  onSessionUpdated: (session: TheaterSession) => void;
  onRefreshCatalog: () => Promise<void>;
  onSelectSession: (sessionId: string) => Promise<void>;
  onCreateSessionForCard: (cardId: string, greetingIndexOverride?: number) => Promise<void>;
  onEnsureFullCard?: (cardId: string) => Promise<TheaterCharacterCard | null>;
  onOpenOpeningPicker: (card: TheaterCharacterCard) => void;
  onRenameSession: (sessionId: string) => Promise<void>;
  onDeleteSession: (sessionId: string) => Promise<void>;
  onDeleteCard: (cardId: string) => Promise<void>;
  onSaveCardVoice: (cardId: string) => Promise<void>;
  onImportJsonlForCard?: (
    cardId: string,
    jsonlContent: string,
    title?: string,
  ) => void | Promise<void>;
  onExportSessionJsonl?: (sessionId: string) => void | Promise<void>;
  onExportSessionLightNovel?: (
    sessionId: string,
    format: "markdown" | "html",
  ) => void | Promise<void>;
  onShowNotice: (msg: string) => void;
}

type CatalogFilterKind = "all" | "pinned" | "has_sessions" | "frontend";
type CatalogSortKind = "recent" | "sessions" | "name" | "openings";
type CatalogViewMode = "shelf" | "list";

const PINNED_STORAGE_KEY = "elaina_theater_pinned_cards_v1";
const VIEW_MODE_STORAGE_KEY = "elaina_theater_catalog_view_v1";

function loadPinnedCards(): string[] {
  try {
    const raw = localStorage.getItem(PINNED_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed.filter((x): x is string => typeof x === "string") : [];
  } catch {
    return [];
  }
}

function loadViewMode(): CatalogViewMode {
  try {
    const raw = localStorage.getItem(VIEW_MODE_STORAGE_KEY);
    return raw === "list" ? "list" : "shelf";
  } catch {
    return "shelf";
  }
}

export const TheaterCatalogDrawer: React.FC<TheaterCatalogDrawerProps> = ({
  cards,
  sessions,
  activeSession,
  activeCard,
  theaterSnapshot,
  fileInputRef,
  drawerSearch,
  setDrawerSearch,
  bookcaseData,
  expandedCardIds: _expandedCardIds,
  setExpandedCardIds,
  greetingSelections,
  setGreetingSelections: _setGreetingSelections,
  editingVoiceCardId,
  setEditingVoiceCardId,
  voiceDraftMode,
  setVoiceDraftMode,
  voiceDraftModel,
  setVoiceDraftModel,
  voiceDraftLang,
  setVoiceDraftLang,
  voiceDraftRefAudio,
  setVoiceDraftRefAudio,
  confirmDeleteSessionId,
  setConfirmDeleteSessionId,
  renamingSessionId,
  setRenamingSessionId,
  renameSessionDraft,
  setRenameSessionDraft,
  confirmDeleteCardId,
  setConfirmDeleteCardId,
  resolveCardThumbPath,
  formatRelativeTimeShort,
  onClose,
  onImportFiles,
  onToggleMemoryScope,
  onToggleFlowback,
  onSessionUpdated,
  onRefreshCatalog,
  onSelectSession,
  onCreateSessionForCard,
  onEnsureFullCard,
  onOpenOpeningPicker,
  onRenameSession,
  onDeleteSession,
  onDeleteCard,
  onSaveCardVoice,
  onImportJsonlForCard,
  onExportSessionJsonl,
  onExportSessionLightNovel,
  onShowNotice,
}) => {
  const [pinnedIds, setPinnedIds] = useState<string[]>(loadPinnedCards);
  const [viewMode, setViewMode] = useState<CatalogViewMode>(loadViewMode);
  const [filterKind, setFilterKind] = useState<CatalogFilterKind>("all");
  const [activeTag, setActiveTag] = useState<string | null>(null);
  const [sortKind, setSortKind] = useState<CatalogSortKind>("recent");
  const [selectedCardId, setSelectedCardId] = useState<string | null>(
    () => activeCard?.id ?? bookcaseData.entries[0]?.card.id ?? null,
  );
  const [sessionFilter, setSessionFilter] = useState("");
  const [batchMode, setBatchMode] = useState(false);
  const [batchSelectedIds, setBatchSelectedIds] = useState<string[]>([]);
  const [confirmBatchDelete, setConfirmBatchDelete] = useState(false);
  const [batchDeleting, setBatchDeleting] = useState(false);
  const [importingJsonl, setImportingJsonl] = useState(false);
  const [updatingCover, setUpdatingCover] = useState(false);
  const [exportingKey, setExportingKey] = useState<string | null>(null);
  const [booksPerShelf, setBooksPerShelf] = useState(4);
  const shelfWallRef = useRef<HTMLDivElement | null>(null);
  const hydratedCardIdsRef = useRef<Set<string>>(new Set());
  const jsonlInputRef = useRef<HTMLInputElement | null>(null);
  const jsonlTargetCardIdRef = useRef<string | null>(null);
  const coverInputRef = useRef<HTMLInputElement | null>(null);
  const coverTargetCardRef = useRef<TheaterCharacterCard | null>(null);

  const handleCoverFilePicked = async (file: File | null) => {
    const target = coverTargetCardRef.current;
    coverTargetCardRef.current = null;
    if (!file || !target) return;
    setUpdatingCover(true);
    try {
      const dataUrl = await new Promise<string>((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(String(reader.result || ""));
        reader.onerror = () => reject(new Error("读取图片文件失败"));
        reader.readAsDataURL(file);
      });
      const fullCard = target.isSummary
        ? ((await theaterApi.getCard(target.id)) ?? target)
        : target;
      await theaterApi.saveCard(fullCard, dataUrl);
      await onRefreshCatalog();
      onShowNotice(`已为「${target.name}」更新封面`);
    } catch (err) {
      onShowNotice(`更换封面失败：${String(err)}`);
    } finally {
      setUpdatingCover(false);
    }
  };

  const pinnedSet = useMemo(() => new Set(pinnedIds), [pinnedIds]);

  const togglePinCard = (cardId: string, cardName: string) => {
    theaterFoley.playClick("soft");
    setPinnedIds((prev) => {
      const exists = prev.includes(cardId);
      const next = exists ? prev.filter((id) => id !== cardId) : [cardId, ...prev];
      try {
        localStorage.setItem(PINNED_STORAGE_KEY, JSON.stringify(next));
      } catch {
        // ignore quota errors
      }
      onShowNotice(exists ? `已取下「${cardName}」置顶书签` : `已为「${cardName}」夹上置顶书签`);
      return next;
    });
  };

  const handleSetViewMode = (mode: CatalogViewMode) => {
    theaterFoley.playClick("soft");
    setViewMode(mode);
    try {
      localStorage.setItem(VIEW_MODE_STORAGE_KEY, mode);
    } catch {
      // ignore
    }
  };

  // Measure the left bookshelf wall width so every row sits on a properly fitted physical shelf plank.
  useEffect(() => {
    const el = shelfWallRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const updateCols = (w: number) => {
      const next = w >= 740 ? 4 : w >= 500 ? 3 : 2;
      setBooksPerShelf((prev) => (prev === next ? prev : next));
    };
    updateCols(el.clientWidth);
    const ro = new ResizeObserver((entries) => {
      const w = entries[0]?.contentRect.width ?? el.clientWidth;
      if (w > 0) updateCols(w);
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // Keep selectedCardId pointing to a valid card if cards change or current card switches.
  useEffect(() => {
    if (selectedCardId && cards.some((c) => c.id === selectedCardId)) return;
    setSelectedCardId(activeCard?.id ?? bookcaseData.entries[0]?.card.id ?? null);
  }, [selectedCardId, cards, activeCard?.id, bookcaseData.entries]);

  // Reset per-card transient states when selecting a different book.
  useEffect(() => {
    setSessionFilter("");
    setBatchMode(false);
    setBatchSelectedIds([]);
    setConfirmBatchDelete(false);
  }, [selectedCardId]);

  // Cancel pending batch delete confirmation if the selection changes or empties.
  useEffect(() => {
    setConfirmBatchDelete(false);
  }, [batchSelectedIds]);

  // Collect card tags across the library for the optional shelf tag filter strip.
  const libraryTags = useMemo(() => {
    const counts = new Map<string, number>();
    for (const c of cards) {
      for (const raw of c.tags ?? []) {
        const tag = raw.trim();
        if (tag) counts.set(tag, (counts.get(tag) ?? 0) + 1);
      }
    }
    return Array.from(counts.entries())
      .sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0], "zh-CN"))
      .slice(0, 18);
  }, [cards]);

  // Pre-compute lightweight compatibility once per entry (safe on slim summary cards, zero hydration).
  const enrichedEntries = useMemo(() => {
    return bookcaseData.entries.map((entry) => {
      const compat = analyzeCardCompatibility(entry.card);
      const isFrontend =
        Boolean(entry.card.hasTavernFrontend) || compat.tier === "frontend_ready";
      const greetingCount =
        1 + (entry.card.alternateGreetingCount ?? entry.card.alternateGreetings?.length ?? 0);
      const latestMs = Date.parse(entry.sessions[0]?.updatedAt || "") || 0;
      return {
        ...entry,
        compat,
        isFrontend,
        greetingCount,
        latestMs,
      };
    });
  }, [bookcaseData.entries]);

  const displayedEntries = useMemo(() => {
    const filtered = enrichedEntries.filter((e) => {
      if (filterKind === "pinned" && !pinnedSet.has(e.card.id)) return false;
      if (filterKind === "has_sessions" && e.sessions.length === 0) return false;
      if (filterKind === "frontend" && !e.isFrontend) return false;
      if (activeTag && !(e.card.tags ?? []).some((t) => t.trim() === activeTag)) return false;
      return true;
    });

    const sorted = [...filtered];
    sorted.sort((a, b) => {
      const pinA = pinnedSet.has(a.card.id);
      const pinB = pinnedSet.has(b.card.id);
      if (pinA !== pinB) return pinA ? -1 : 1;
      if (sortKind === "sessions") {
        if (b.sessions.length !== a.sessions.length) return b.sessions.length - a.sessions.length;
      } else if (sortKind === "name") {
        return a.card.name.localeCompare(b.card.name, "zh-CN");
      } else if (sortKind === "openings") {
        if (b.greetingCount !== a.greetingCount) return b.greetingCount - a.greetingCount;
      } else {
        // Default "recent": keep current reading card on top, then latest activity.
        if (a.isCurrentCard !== b.isCurrentCard) return a.isCurrentCard ? -1 : 1;
        if (b.latestMs !== a.latestMs) return b.latestMs - a.latestMs;
      }
      return b.sessions.length - a.sessions.length;
    });
    return sorted;
  }, [enrichedEntries, filterKind, activeTag, sortKind, pinnedSet]);

  const shelfRows = useMemo(() => {
    const rows: Array<typeof displayedEntries> = [];
    for (let i = 0; i < displayedEntries.length; i += booksPerShelf) {
      rows.push(displayedEntries.slice(i, i + booksPerShelf));
    }
    return rows;
  }, [displayedEntries, booksPerShelf]);

  const selectedEntry = useMemo(() => {
    return (
      enrichedEntries.find((e) => e.card.id === selectedCardId) ??
      displayedEntries[0] ??
      enrichedEntries[0] ??
      null
    );
  }, [enrichedEntries, displayedEntries, selectedCardId]);

  const handleSelectBook = (card: TheaterCharacterCard) => {
    theaterFoley.playClick("soft");
    setSelectedCardId(card.id);
    setExpandedCardIds((prev) => ({ ...prev, [card.id]: true }));
    if (card.isSummary) {
      void onEnsureFullCard?.(card.id);
    }
  };

  const handleBatchDeleteSessions = async () => {
    if (batchSelectedIds.length === 0 || batchDeleting) return;
    setBatchDeleting(true);
    try {
      for (const sid of batchSelectedIds) {
        await onDeleteSession(sid);
      }
      setBatchSelectedIds([]);
      setConfirmBatchDelete(false);
      setBatchMode(false);
    } finally {
      setBatchDeleting(false);
    }
  };

  const handleJsonlFileChange = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0] ?? null;
    e.target.value = "";
    const targetCardId = jsonlTargetCardIdRef.current ?? selectedCard?.id ?? null;
    jsonlTargetCardIdRef.current = null;
    if (!file || !targetCardId || !onImportJsonlForCard) return;
    if (file.size > 32 * 1024 * 1024) {
      onShowNotice("存档文件超过 32 MiB 限制，无法导入");
      return;
    }
    setImportingJsonl(true);
    try {
      const content = await file.text();
      if (!content.trim()) {
        onShowNotice("所选 .jsonl 文件为空");
        return;
      }
      const derivedTitle = file.name.replace(/\.(?:jsonl|txt)$/i, "").trim() || undefined;
      await onImportJsonlForCard(targetCardId, content, derivedTitle);
    } catch (err) {
      onShowNotice(`导入 .jsonl 存档失败：${String(err)}`);
    } finally {
      setImportingJsonl(false);
    }
  };

  const handleExportJsonl = async (sessionId: string) => {
    if (!onExportSessionJsonl || exportingKey) return;
    theaterFoley.playClick("soft");
    const key = `${sessionId}:jsonl`;
    setExportingKey(key);
    try {
      await onExportSessionJsonl(sessionId);
    } catch (err) {
      onShowNotice(`导出 .jsonl 失败：${String(err)}`);
    } finally {
      setExportingKey((cur) => (cur === key ? null : cur));
    }
  };

  const handleExportLightNovel = async (sessionId: string, format: "markdown" | "html") => {
    if (!onExportSessionLightNovel || exportingKey) return;
    theaterFoley.playClick("soft");
    const key = `${sessionId}:${format}`;
    setExportingKey(key);
    try {
      await onExportSessionLightNovel(sessionId, format);
    } catch (err) {
      onShowNotice(`导出轻小说失败：${String(err)}`);
    } finally {
      setExportingKey((cur) => (cur === key ? null : cur));
    }
  };

  const renderBookThumb = (card: TheaterCharacterCard) => {
    const thumbPath = resolveCardThumbPath(card);
    const thumbSrc = thumbPath ? convertFileSrc(thumbPath) : null;
    if (thumbSrc) {
      return (
        <img
          src={thumbSrc}
          alt={card.name}
          loading="lazy"
          className="h-full w-full object-cover object-top"
        />
      );
    }
    return (
      <div className="theater-book-fallback flex h-full w-full flex-col items-center justify-center p-2">
        <img
          src={elainaLineartFace}
          alt={card.name}
          className="theater-book-fallback-img h-3/4 w-3/4 object-contain opacity-85"
        />
      </div>
    );
  };

  const selectedCard = selectedEntry?.card ?? null;
  const selectedCardIdForHydration = selectedCard?.id ?? null;
  const selectedCardIsSummary = Boolean(selectedCard?.isSummary);

  // Auto-hydrate summary cards as soon as they become selected (including initial drawer open)
  // so opening greetings and picker buttons render immediately without requiring a second click.
  useEffect(() => {
    if (!selectedCardIdForHydration || !selectedCardIsSummary || !onEnsureFullCard) return;
    if (hydratedCardIdsRef.current.has(selectedCardIdForHydration)) return;
    hydratedCardIdsRef.current.add(selectedCardIdForHydration);
    void onEnsureFullCard(selectedCardIdForHydration).catch(() => {
      hydratedCardIdsRef.current.delete(selectedCardIdForHydration);
    });
  }, [selectedCardIdForHydration, selectedCardIsSummary, onEnsureFullCard]);

  const batchIncludesActiveSession = Boolean(
    activeSession && batchSelectedIds.includes(activeSession.id),
  );
  const selectedSessions = selectedEntry?.sessions ?? [];
  const selectedCompat = selectedEntry?.compat ?? null;
  const selectedGreetingCount = selectedEntry?.greetingCount ?? 1;
  const selectedRecommendedIdx = selectedCompat?.recommendedGreetingIndex ?? 0;
  const selectedGreetingIdx = selectedCard
    ? (greetingSelections[selectedCard.id] ?? selectedRecommendedIdx)
    : 0;
  const selectedOpening =
    selectedCompat?.openings.find((o) => o.index === selectedGreetingIdx) ??
    selectedCompat?.openings[0] ??
    null;
  const selectedLorebookCount = selectedCard
    ? (selectedCard.lorebookCount ?? selectedCard.lorebook.length)
    : 0;
  const isEditingSelectedVoice = Boolean(selectedCard && editingVoiceCardId === selectedCard.id);
  const filteredDeskSessions = useMemo(() => {
    const q = sessionFilter.trim().toLowerCase();
    if (!q) return selectedSessions;
    return selectedSessions.filter(
      (s) =>
        s.title.toLowerCase().includes(q) ||
        (s.openingPreview ?? "").toLowerCase().includes(q),
    );
  }, [selectedSessions, sessionFilter]);

  return (
    <aside
      aria-label="冒险谭角色藏书架"
      className="parchment-page theater-subpanel absolute top-[52px] inset-x-0 bottom-0 z-40 border-t border-[#C5A265]/65 flex flex-col text-[#2F231D] shadow-[0_14px_40px_rgba(68,50,30,0.22)] overflow-hidden"
    >
      <input
        ref={fileInputRef}
        type="file"
        accept=".png,.jpg,.jpeg,.webp,.json,.charx"
        className="hidden"
        onChange={(e) => void onImportFiles(e.target.files)}
      />
      {onImportJsonlForCard && (
        <input
          ref={jsonlInputRef}
          type="file"
          accept=".jsonl,.txt"
          className="hidden"
          onChange={(e) => void handleJsonlFileChange(e)}
        />
      )}

      {/* Compact Single-Row Top Toolbar */}
      <div className="flex shrink-0 flex-wrap items-center gap-2 border-b border-[#C5A265]/35 px-4 py-2.5">
        <div className="flex items-baseline gap-2 shrink-0 mr-1">
          <h2
            style={{ fontFamily: "var(--font-display)" }}
            className="text-[15px] font-semibold text-[#2F231D]"
          >
            冒险谭 · 藏书架
          </h2>
          <span className="text-[11px] text-[#8E6F42] tabular-nums">
            {cards.length} 册 · {sessions.length} 卷
          </span>
        </div>

        <input
          type="search"
          value={drawerSearch}
          onChange={(e) => setDrawerSearch(e.target.value)}
          placeholder="检索角色名、标签或篇章标题……"
          className="grimoire-ledger-input !w-auto flex-1 min-w-[160px] max-w-[270px] !py-1 !text-[12px]"
        />

        <div className="flex items-center gap-1 flex-wrap text-[11.5px]">
          {(
            [
              ["all", "全部"],
              ["pinned", `★ 置顶${pinnedIds.length > 0 ? ` (${pinnedIds.length})` : ""}`],
              ["has_sessions", "有存档"],
              ["frontend", "前端卡"],
            ] as Array<[CatalogFilterKind, string]>
          ).map(([kind, label]) => (
            <button
              key={kind}
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                setFilterKind(kind);
              }}
              className={`theater-shelf-pill rounded-full px-2.5 py-0.5 cursor-pointer ${
                filterKind === kind ? "is-active" : ""
              }`}
            >
              {label}
            </button>
          ))}
        </div>

        <div className="ml-auto flex items-center gap-1.5 shrink-0">
          <select
            value={sortKind}
            onChange={(e) => setSortKind(e.target.value as CatalogSortKind)}
            aria-label="排架排序"
            title="排架顺序"
            className="grimoire-ledger-input !w-auto !py-1 !text-[11.5px] cursor-pointer"
          >
            <option value="recent">最近翻阅</option>
            <option value="sessions">存档最多</option>
            <option value="name">角色名称</option>
            <option value="openings">开场白多</option>
          </select>

          <div
            role="group"
            aria-label="书架视图切换"
            className="inline-flex items-center rounded-lg border border-[#C5A265]/40 p-0.5 text-[11px]"
          >
            <button
              type="button"
              onClick={() => handleSetViewMode("shelf")}
              className={`theater-shelf-pill !border-0 rounded-md px-2 py-0.5 cursor-pointer ${
                viewMode === "shelf" ? "is-active" : "!bg-transparent"
              }`}
            >
              书架
            </button>
            <button
              type="button"
              onClick={() => handleSetViewMode("list")}
              className={`theater-shelf-pill !border-0 rounded-md px-2 py-0.5 cursor-pointer ${
                viewMode === "list" ? "is-active" : "!bg-transparent"
              }`}
            >
              列表
            </button>
          </div>

          <GrimoireButton
            variant="seal"
            size="xs"
            onClick={() => {
              theaterFoley.playClick("soft");
              fileInputRef.current?.click();
            }}
            title="导入酒馆角色卡 (PNG / CHARX / JPEG / WebP / JSON)"
          >
            <span>✦</span>
            <span>导入角色卡</span>
          </GrimoireButton>

          <button
            type="button"
            onClick={() => {
              theaterFoley.playDrawerRustle();
              onClose();
            }}
            className="ml-1 shrink-0 rounded-md px-2 py-1 text-[12px] font-medium text-[#6F6256] hover:text-[#2F231D] cursor-pointer"
          >
            收起 ✕
          </button>
        </div>
      </div>

      {/* Optional Dynamic Tag Strip (only renders when cards actually carry tags) */}
      {libraryTags.length > 0 && (
        <div className="flex shrink-0 items-center gap-1.5 overflow-x-auto whitespace-nowrap border-b border-[#C5A265]/25 px-4 py-1.5 text-[11px]">
          <span className="shrink-0 text-[#8E6F42]">标签：</span>
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
              setActiveTag(null);
            }}
            className={`theater-shelf-pill shrink-0 rounded-full px-2 py-0.5 cursor-pointer ${
              activeTag === null ? "is-active" : ""
            }`}
          >
            全部标签
          </button>
          {libraryTags.map(([tag, count]) => (
            <button
              key={tag}
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                setActiveTag((prev) => (prev === tag ? null : tag));
              }}
              className={`theater-shelf-pill shrink-0 rounded-full px-2 py-0.5 cursor-pointer ${
                activeTag === tag ? "is-active" : ""
              }`}
            >
              #{tag} <span className="opacity-65">{count}</span>
            </button>
          ))}
        </div>
      )}

      {/* Main Split Body: Left Bookshelf Wall + Right Reading Desk */}
      <div className="flex min-h-0 flex-1 flex-col md:flex-row overflow-y-auto md:overflow-hidden">
        {/* LEFT PANE: Physical Bookshelf Wall / Compact Spine List */}
        <section
          ref={shelfWallRef}
          className="theater-bookshelf-wall flex min-h-0 min-w-0 max-h-[38dvh] md:max-h-none shrink-0 md:shrink md:flex-1 flex-col border-b md:border-b-0 md:border-r border-[#C5A265]/35"
        >
          <div className="flex shrink-0 items-center justify-between px-4 py-1.5 text-[11px] text-[#7D6C5C]">
            <span>
              显示 {displayedEntries.length} / {cards.length} 册角色卡
            </span>
            <span className="hidden sm:inline opacity-80">
              单击取书到右侧查看存档 · 双击或点「继续」直接进入
            </span>
          </div>

          <div className="theater-scroll flex-1 min-h-0 overflow-y-auto px-4 pb-5">
            {displayedEntries.length === 0 && bookcaseData.orphanedSessions.length === 0 ? (
              <div className="py-16 text-center text-[12px] text-[#8E7B68]">
                {drawerSearch.trim()
                  ? `没有匹配「${drawerSearch}」的角色或篇章`
                  : "当前筛选条件下暂无角色卡"}
              </div>
            ) : viewMode === "shelf" ? (
              <div className="space-y-6 pt-3">
                {shelfRows.map((row, rowIdx) => (
                  <div key={`shelf-row-${rowIdx}`}>
                    <div
                      className="grid items-end gap-4 px-2"
                      style={{
                        gridTemplateColumns: `repeat(${booksPerShelf}, minmax(0, 1fr))`,
                      }}
                    >
                      {row.map(({ card, sessions: cardSessions, isCurrentCard, compat, greetingCount }) => {
                        const isSelected = selectedCard?.id === card.id;
                        const isPinned = pinnedSet.has(card.id);
                        const lorebookCount = card.lorebookCount ?? card.lorebook.length;
                        const latestCardSession = cardSessions[0] ?? null;

                        return (
                          <div
                            key={card.id}
                            data-catalog-card={card.id}
                            onClick={() => handleSelectBook(card)}
                            onDoubleClick={() => {
                              if (latestCardSession) {
                                void onSelectSession(latestCardSession.id);
                              } else {
                                void onCreateSessionForCard(card.id);
                              }
                            }}
                            className="group/book flex flex-col cursor-pointer select-none"
                          >
                            <div
                              className={`theater-book-volume aspect-[3/4] w-full overflow-hidden ${
                                isSelected ? "is-selected" : ""
                              }`}
                            >
                              {renderBookThumb(card)}

                              {/* Silk Bookmark Ribbon (Pin / Favorite) */}
                              <button
                                type="button"
                                onClick={(e) => {
                                  e.stopPropagation();
                                  togglePinCard(card.id, card.name);
                                }}
                                title={isPinned ? "取消书签置顶" : "夹上书签置顶"}
                                aria-label={isPinned ? "取消书签置顶" : "夹上书签置顶"}
                                className={`theater-bookmark-ribbon cursor-pointer ${
                                  isPinned
                                    ? "is-pinned opacity-100"
                                    : "opacity-0 group-hover/book:opacity-90 focus-visible:opacity-100"
                                }`}
                              >
                                {isPinned ? "★" : "☆"}
                              </button>

                              {/* Top-Left Status / Compat Badges */}
                              <div className="absolute left-3 top-2 z-10 flex flex-col items-start gap-1">
                                {isCurrentCard && (
                                  <span className="theater-book-cover-btn rounded-full px-2 py-0.5 text-[10px] font-medium shadow">
                                    阅读中
                                  </span>
                                )}
                                {!isCurrentCard && compat.tier !== "native" && (
                                  <span
                                    title={compat.summary}
                                    className="rounded px-1.5 py-0.5 text-[9.5px] font-medium shadow-sm"
                                    style={{
                                      background: "rgba(18, 16, 22, 0.72)",
                                      color: "#F3EFEA",
                                    }}
                                  >
                                    {compat.badgeLabel}
                                  </span>
                                )}
                              </div>

                              {/* Bottom Book Cover Title & Direct Action Plate */}
                              <div className="theater-book-cover-plate absolute inset-x-0 bottom-0 z-10 pl-3.5 pr-2 pt-7 pb-2">
                                <div
                                  style={{ fontFamily: "var(--font-display)" }}
                                  title={card.name}
                                  className="text-[12.5px] font-semibold leading-snug line-clamp-2 drop-shadow-sm"
                                >
                                  {card.name}
                                </div>
                                <div className="mt-1.5 flex items-center justify-between gap-1 text-[10.5px] opacity-90">
                                  <span className="truncate">
                                    世界书 {lorebookCount} · {cardSessions.length} 卷
                                    {greetingCount > 1 ? ` · ${greetingCount}开场` : ""}
                                  </span>
                                  {isCurrentCard ? (
                                    <span className="shrink-0 rounded px-1.5 py-0.5 text-[10px] opacity-85">
                                      当前
                                    </span>
                                  ) : latestCardSession ? (
                                    <button
                                      type="button"
                                      onClick={(e) => {
                                        e.stopPropagation();
                                        void onSelectSession(latestCardSession.id);
                                      }}
                                      title={`继续阅读「${latestCardSession.title}」`}
                                      className="theater-book-cover-btn shrink-0 rounded px-2 py-0.5 text-[10.5px] font-medium cursor-pointer"
                                    >
                                      继续
                                    </button>
                                  ) : (
                                    <button
                                      type="button"
                                      onClick={(e) => {
                                        e.stopPropagation();
                                        void onCreateSessionForCard(card.id);
                                      }}
                                      title={`开始阅读「${card.name}」`}
                                      className="theater-book-cover-btn shrink-0 rounded px-2 py-0.5 text-[10.5px] font-medium cursor-pointer"
                                    >
                                      开始
                                    </button>
                                  )}
                                </div>
                              </div>
                            </div>
                          </div>
                        );
                      })}
                    </div>
                    <div data-testid="bookshelf-plank" className="theater-shelf-plank mt-0.5" />
                  </div>
                ))}
              </div>
            ) : (
              /* High-Density Compact Spine List Mode */
              <div className="flex flex-col gap-1.5 pt-1">
                {displayedEntries.map(({ card, sessions: cardSessions, isCurrentCard, compat, greetingCount }) => {
                  const isSelected = selectedCard?.id === card.id;
                  const isPinned = pinnedSet.has(card.id);
                  const lorebookCount = card.lorebookCount ?? card.lorebook.length;
                  const latestCardSession = cardSessions[0] ?? null;

                  return (
                    <div
                      key={card.id}
                      data-catalog-card={card.id}
                      onClick={() => handleSelectBook(card)}
                      onDoubleClick={() => {
                        if (latestCardSession) void onSelectSession(latestCardSession.id);
                        else void onCreateSessionForCard(card.id);
                      }}
                      className={`grimoire-folio-pane flex items-center gap-2.5 px-2.5 py-2 cursor-pointer transition-colors ${
                        isSelected
                          ? "!border-[#9E3B49]/75 shadow-[inset_3px_0_0_#9E3B49]"
                          : "hover:!border-[#B08A4E]/75"
                      }`}
                    >
                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          togglePinCard(card.id, card.name);
                        }}
                        title={isPinned ? "取消置顶" : "收藏置顶"}
                        className={`shrink-0 text-[13px] cursor-pointer ${
                          isPinned ? "text-[#C58A2B]" : "opacity-45 hover:opacity-100"
                        }`}
                      >
                        {isPinned ? "★" : "☆"}
                      </button>

                      <div className="h-11 w-8 shrink-0 overflow-hidden rounded-[2px] border border-[#C5A265]/55">
                        {renderBookThumb(card)}
                      </div>

                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-1.5">
                          <span
                            style={{ fontFamily: "var(--font-display)" }}
                            className="truncate text-[13px] font-semibold text-[#2F231D]"
                          >
                            {card.name}
                          </span>
                          {compat.tier !== "native" && (
                            <span
                              title={compat.summary}
                              className="grimoire-stamp shrink-0 !text-[9.5px] !py-0"
                            >
                              {compat.badgeLabel}
                            </span>
                          )}
                        </div>
                        <div className="mt-0.5 flex flex-wrap items-center gap-1.5 text-[11px] text-[#6E5C4B]">
                          <span>世界书 {lorebookCount}</span>
                          <span>·</span>
                          <span className="font-medium">{cardSessions.length} 卷</span>
                          {greetingCount > 1 && (
                            <>
                              <span>·</span>
                              <span>{greetingCount} 开场白</span>
                            </>
                          )}
                          {latestCardSession?.updatedAt && (
                            <>
                              <span>·</span>
                              <span>{formatRelativeTimeShort(latestCardSession.updatedAt)}</span>
                            </>
                          )}
                        </div>
                      </div>

                      {isCurrentCard ? (
                        <span className="grimoire-stamp shrink-0">阅读中</span>
                      ) : latestCardSession ? (
                        <GrimoireButton
                          variant="parchment"
                          size="xs"
                          onClick={(e) => {
                            e.stopPropagation();
                            void onSelectSession(latestCardSession.id);
                          }}
                          className="shrink-0"
                          title={`继续阅读「${latestCardSession.title}」`}
                        >
                          继续
                        </GrimoireButton>
                      ) : (
                        <GrimoireButton
                          variant="seal"
                          size="xs"
                          onClick={(e) => {
                            e.stopPropagation();
                            void onCreateSessionForCard(card.id);
                          }}
                          className="shrink-0"
                        >
                          开始
                        </GrimoireButton>
                      )}
                    </div>
                  );
                })}
              </div>
            )}

            {/* Orphaned Sessions Foldout */}
            {bookcaseData.orphanedSessions.length > 0 && (
              <details className="mt-5 rounded-xl border border-[#C5A265]/35 bg-[#F4ECDC]/70 p-2.5 text-[11.5px]">
                <summary className="cursor-pointer select-none font-medium text-[#7A6347]">
                  已移除角色的旧档（{bookcaseData.orphanedSessions.length}）
                </summary>
                <div className="mt-2 space-y-1.5">
                  {bookcaseData.orphanedSessions.map((s) => {
                    const isConfirmingDel = confirmDeleteSessionId === s.id;
                    return (
                      <div
                        key={s.id}
                        className="grimoire-folio-pane flex items-center gap-2 px-2.5 py-1.5"
                      >
                        <button
                          type="button"
                          onClick={() => void onSelectSession(s.id)}
                          className="min-w-0 flex-1 text-left cursor-pointer"
                        >
                          <div className="truncate font-medium text-[#2F231D]">{s.title}</div>
                          <div className="text-[10.5px] text-[#7D6C5C]">共 {s.turnCount} 幕</div>
                        </button>
                        {isConfirmingDel ? (
                          <div
                            className="flex shrink-0 items-center gap-1"
                            onClick={(e) => e.stopPropagation()}
                          >
                            <button
                              type="button"
                              onClick={(e) => {
                                e.stopPropagation();
                                void onDeleteSession(s.id);
                              }}
                              className="shrink-0 rounded bg-[#8E2D2D] px-1.5 py-0.5 text-[10.5px] text-[#FFF8EC] hover:bg-[#742222] cursor-pointer"
                            >
                              确认删
                            </button>
                            <button
                              type="button"
                              onClick={(e) => {
                                e.stopPropagation();
                                setConfirmDeleteSessionId(null);
                              }}
                              className="shrink-0 rounded border border-[#D4C2A2] bg-[#FAF5EA] px-1.5 py-0.5 text-[10.5px] text-[#6B5A48] cursor-pointer"
                            >
                              取消
                            </button>
                          </div>
                        ) : (
                          <button
                            type="button"
                            onClick={(e) => {
                              e.stopPropagation();
                              setConfirmDeleteSessionId(s.id);
                            }}
                            className="shrink-0 rounded px-1.5 py-0.5 text-[10.5px] text-[#8E6F42] hover:text-[#8E2D2D] cursor-pointer"
                          >
                            删除
                          </button>
                        )}
                      </div>
                    );
                  })}
                </div>
              </details>
            )}
          </div>
        </section>

        {/* RIGHT PANE: Open Book Reading Desk (Selected Card Details & Conversations) */}
        <section
          data-testid="bookshelf-desk"
          className="theater-bookshelf-desk flex min-h-0 w-full md:w-[370px] lg:w-[420px] shrink-0 flex-col overflow-visible md:overflow-hidden"
        >
          {selectedCard && selectedEntry ? (
            <>
              {/* Open Book Frontispiece Header */}
              <div className="shrink-0 space-y-3 border-b border-[#C5A265]/35 p-4">
                <div className="flex items-start gap-3">
                  <div className="theater-book-volume is-static aspect-[3/4] w-[66px] shrink-0 overflow-hidden">
                    {renderBookThumb(selectedCard)}
                  </div>
                  <div className="min-w-0 flex-1 space-y-1">
                    <div className="flex items-start justify-between gap-2">
                      <h3
                        style={{ fontFamily: "var(--font-display)" }}
                        className="text-[14.5px] font-semibold leading-snug text-[#2F231D] break-words"
                      >
                        {selectedCard.name}
                      </h3>
                      <button
                        type="button"
                        onClick={() => togglePinCard(selectedCard.id, selectedCard.name)}
                        title={pinnedSet.has(selectedCard.id) ? "取消书签置顶" : "夹上书签置顶"}
                        className={`shrink-0 text-[15px] leading-none cursor-pointer ${
                          pinnedSet.has(selectedCard.id)
                            ? "text-[#C58A2B]"
                            : "text-[#8E7B68] hover:text-[#2F231D]"
                        }`}
                      >
                        {pinnedSet.has(selectedCard.id) ? "★" : "☆"}
                      </button>
                    </div>

                    <div className="flex flex-wrap items-center gap-1.5 text-[11px] text-[#6E5C4B]">
                      <span>
                        {selectedCard.memoryScope === "companion_shared" ? "主伴侣" : "酒馆卡"}
                      </span>
                      <span>·</span>
                      <span>世界书 {selectedLorebookCount}</span>
                      <span>·</span>
                      <span>{selectedSessions.length} 卷存档</span>
                      {selectedCompat && selectedCompat.tier !== "native" && (
                        <span
                          title={selectedCompat.summary}
                          className="grimoire-stamp !py-0 !text-[10px]"
                        >
                          {selectedCompat.badgeLabel}
                        </span>
                      )}
                    </div>

                    {(selectedCard.summaryPreview || selectedCard.description) && (
                      <p className="line-clamp-2 text-[11.5px] leading-relaxed text-[#6F6256]">
                        {selectedCard.summaryPreview || selectedCard.description}
                      </p>
                    )}

                    {(selectedCard.tags?.length ?? 0) > 0 && (
                      <div className="flex flex-wrap gap-1 pt-0.5">
                        {selectedCard.tags.slice(0, 6).map((tag) => (
                          <span
                            key={tag}
                            className="grimoire-stamp !py-0 !px-1.5 !text-[10px] opacity-85"
                          >
                            #{tag}
                          </span>
                        ))}
                      </div>
                    )}
                  </div>
                </div>

                {selectedCompat && selectedCompat.warnings.length > 0 && (
                  <div className="rounded-[7px] border border-[#C67B5C]/45 bg-[#FBF0EA] px-2.5 py-1.5 text-[11px] leading-snug text-[#7E3422]">
                    ▲ {selectedCompat.warnings[0]}
                  </div>
                )}

                {/* Book Actions Row */}
                <div className="flex flex-wrap items-center gap-1.5">
                  <GrimoireButton
                    variant="seal"
                    size="xs"
                    onClick={() => void onCreateSessionForCard(selectedCard.id)}
                  >
                    + 新开一篇
                  </GrimoireButton>

                  {onImportJsonlForCard && (
                    <GrimoireButton
                      variant="parchment"
                      size="xs"
                      disabled={importingJsonl}
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        jsonlTargetCardIdRef.current = selectedCard.id;
                        jsonlInputRef.current?.click();
                      }}
                      title="导入 SillyTavern / 酒馆 .jsonl 聊天存档为本角色卡的新篇章"
                    >
                      {importingJsonl ? "导入中…" : "导入 .jsonl 存档"}
                    </GrimoireButton>
                  )}

                  {selectedOpening &&
                    (selectedGreetingCount > 1 || selectedOpening.kind !== "narrative") && (
                      <GrimoireButton
                        variant="parchment"
                        size="xs"
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          onOpenOpeningPicker(selectedCard);
                        }}
                        title="打开双栏开场白预览器挑选开场白"
                      >
                        开场白 {selectedGreetingIdx + 1}/{selectedGreetingCount} ▾
                      </GrimoireButton>
                    )}

                  <input
                    ref={coverInputRef}
                    type="file"
                    accept="image/png,image/jpeg,image/webp"
                    className="hidden"
                    onChange={(e) => {
                      const f = e.target.files?.[0] ?? null;
                      e.target.value = "";
                      void handleCoverFilePicked(f);
                    }}
                  />

                  {selectedCard.id !== "companion.elaina" && (
                    <GrimoireButton
                      variant="parchment"
                      size="xs"
                      disabled={updatingCover}
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        coverTargetCardRef.current = selectedCard;
                        coverInputRef.current?.click();
                      }}
                      title="为该角色卡设置或更换 PNG/JPG/WebP 封面立绘"
                    >
                      {updatingCover ? "换封面中…" : selectedCard.avatarPath ? "换封面" : "补封面"}
                    </GrimoireButton>
                  )}

                  {!isTheaterMobileRuntime() && (
                    <GrimoireButton
                      variant="parchment"
                      size="xs"
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        if (isEditingSelectedVoice) {
                          setEditingVoiceCardId(null);
                        } else {
                          setEditingVoiceCardId(selectedCard.id);
                          setVoiceDraftMode(
                            selectedCard.voiceBinding?.provider === "gpt-sovits-v5turbo"
                              ? "gpt-sovits-v5turbo"
                              : "default",
                          );
                          setVoiceDraftModel(selectedCard.voiceBinding?.model ?? "");
                          setVoiceDraftLang(selectedCard.voiceBinding?.language ?? "ja");
                          setVoiceDraftRefAudio(selectedCard.voiceBinding?.refAudioPath ?? "");
                        }
                      }}
                    >
                      声线
                    </GrimoireButton>
                  )}

                  {selectedCard.id !== "companion.elaina" &&
                    (confirmDeleteCardId === selectedCard.id ? (
                      <div className="ml-auto flex items-center gap-1">
                        <button
                          type="button"
                          onClick={() => void onDeleteCard(selectedCard.id)}
                          className="rounded-md bg-[#8E2D2D] px-2 py-1 text-[11px] font-medium text-[#FFF8EC] cursor-pointer"
                        >
                          确认移卡
                        </button>
                        <button
                          type="button"
                          onClick={() => setConfirmDeleteCardId(null)}
                          className="theater-shelf-pill rounded-md px-2 py-1 text-[11px] cursor-pointer"
                        >
                          取消
                        </button>
                      </div>
                    ) : (
                      <button
                        type="button"
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          setConfirmDeleteCardId(selectedCard.id);
                        }}
                        className="ml-auto rounded-md px-2 py-1 text-[11px] text-[#8E6F42] hover:bg-[#FBEDE9] hover:text-[#8E2D2D] cursor-pointer"
                      >
                        移卡
                      </button>
                    ))}
                </div>

                {/* Inline Voice Binding Editor */}
                {!isTheaterMobileRuntime() && isEditingSelectedVoice && (
                  <div className="grimoire-folio-pane flex flex-col gap-1.5 p-2.5 text-[11.5px]">
                    <div className="flex items-center gap-1.5">
                      <select
                        value={voiceDraftMode}
                        onChange={(e) =>
                          setVoiceDraftMode(e.target.value as "default" | "gpt-sovits-v5turbo")
                        }
                        className="grimoire-ledger-input flex-1 !py-1 !text-[11.5px]"
                      >
                        <option value="default">跟随当前伴侣主声擎</option>
                        <option value="gpt-sovits-v5turbo">GPT-SoVITS V5Turbo 专属音色</option>
                      </select>
                      <select
                        value={voiceDraftLang}
                        onChange={(e) => setVoiceDraftLang(e.target.value)}
                        className="grimoire-ledger-input !w-auto !py-1 !text-[11.5px]"
                      >
                        <option value="ja">日语</option>
                        <option value="zh">中文</option>
                        <option value="en">英文</option>
                      </select>
                    </div>
                    {voiceDraftMode === "gpt-sovits-v5turbo" && (
                      <input
                        type="text"
                        value={voiceDraftModel}
                        onChange={(e) => setVoiceDraftModel(e.target.value)}
                        placeholder="模型权重名（如 Fran / Saya）"
                        className="grimoire-ledger-input !py-1 !text-[11.5px]"
                      />
                    )}
                    <input
                      type="text"
                      value={voiceDraftRefAudio}
                      onChange={(e) => setVoiceDraftRefAudio(e.target.value)}
                      placeholder="参考音频路径（Data/Theater/Voices/xxx.wav）"
                      className="grimoire-ledger-input !py-1 !text-[11.5px]"
                    />
                    <div className="mt-0.5 flex justify-end gap-1.5">
                      <GrimoireButton
                        variant="parchment"
                        size="xs"
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          setEditingVoiceCardId(null);
                        }}
                      >
                        取消
                      </GrimoireButton>
                      <GrimoireButton
                        variant="seal"
                        size="xs"
                        onClick={() => void onSaveCardVoice(selectedCard.id)}
                      >
                        保存声线
                      </GrimoireButton>
                    </div>
                  </div>
                )}

                {/* Active-Session Settings Strip (only when inspecting the currently active book) */}
                {selectedEntry.isCurrentCard && activeSession && (
                  <div className="grimoire-folio-pane space-y-2 p-2.5 text-[11px]">
                    <div className="flex flex-wrap items-center gap-1.5">
                      <button
                        type="button"
                        onClick={onToggleMemoryScope}
                        className={`grimoire-stamp shrink-0 cursor-pointer ${
                          activeSession.memoryScope === "companion_shared" ? "" : "indigo"
                        }`}
                        title="记忆防火墙：外部角色卡独立存档、不污染主桌宠长期记忆"
                      >
                        {activeSession.memoryScope === "companion_shared"
                          ? "共享记忆"
                          : "记忆隔离"}
                      </button>
                      {activeSession.memoryScope === "companion_shared" && (
                        <button
                          type="button"
                          onClick={onToggleFlowback}
                          className={`grimoire-stamp shrink-0 cursor-pointer ${
                            activeSession.flowbackOptIn ? "" : "brass"
                          }`}
                          title="是否允许本篇章剧情回流到主伴侣长期记忆"
                        >
                          {activeSession.flowbackOptIn ? "回流开" : "回流关"}
                        </button>
                      )}

                      {(theaterSnapshot?.presets?.length ?? 0) > 0 &&
                        (() => {
                          const pinnedPid = activeSession.presetId ?? "";
                          const globalPreset = (theaterSnapshot?.presets ?? []).find(
                            (p) => p.id === theaterSnapshot?.activePresetId,
                          );
                          const effectivePid =
                            pinnedPid || theaterSnapshot?.activePresetId || "";
                          const isGlobalDefault =
                            Boolean(effectivePid) &&
                            effectivePid === theaterSnapshot?.activePresetId;
                          return (
                            <div className="flex min-w-0 flex-1 items-center gap-1">
                              <select
                                value={pinnedPid}
                                onChange={async (e) => {
                                  const pid = e.target.value;
                                  try {
                                    const updated = await theaterApi.updateSettings(
                                      activeSession.id,
                                      { presetId: pid ? pid : null },
                                    );
                                    onSessionUpdated(updated);
                                    await onRefreshCatalog();
                                    onShowNotice(
                                      pid
                                        ? "已切换本场叙事预设"
                                        : "本场已恢复跟随全局默认预设",
                                    );
                                  } catch (err) {
                                    onShowNotice(`切换预设失败：${String(err)}`);
                                  }
                                }}
                                className="grimoire-ledger-input min-w-0 flex-1 !py-0.5 !text-[11px]"
                                title="切换本场使用的叙事预设（选「跟随全局默认」可取消单场锁定）"
                              >
                                <option value="">
                                  {globalPreset
                                    ? `跟随全局默认（${globalPreset.name}）`
                                    : "跟随全局默认"}
                                </option>
                                {(theaterSnapshot?.presets ?? []).map((p) => {
                                  const cls = classifyTheaterPreset(p);
                                  const tagBits: string[] = [];
                                  if (cls.effectiveScopeTag) tagBits.push(cls.effectiveScopeTag);
                                  if (cls.hasSpreset) tagBits.push("SPreset");
                                  if (cls.helperScriptCount > 0) tagBits.push("含脚本");
                                  const suffix =
                                    tagBits.length > 0 ? ` [${tagBits.slice(0, 2).join("·")}]` : "";
                                  return (
                                    <option key={p.id} value={p.id}>
                                      预设：{p.name}
                                      {suffix}
                                    </option>
                                  );
                                })}
                              </select>
                              <button
                                type="button"
                                disabled={!effectivePid || isGlobalDefault}
                                onClick={async () => {
                                  if (!effectivePid || isGlobalDefault) return;
                                  try {
                                    await theaterApi.setActivePreset(effectivePid);
                                    await onRefreshCatalog();
                                    onShowNotice("已将该预设设为全局默认");
                                  } catch (err) {
                                    onShowNotice(`设为默认预设失败：${String(err)}`);
                                  }
                                }}
                                className={`theater-shelf-pill shrink-0 rounded px-1.5 py-0.5 text-[10.5px] ${
                                  isGlobalDefault ? "opacity-60 cursor-default" : "cursor-pointer"
                                }`}
                              >
                                {isGlobalDefault ? "默认" : "设默认"}
                              </button>
                            </div>
                          );
                        })()}
                    </div>

                    {(theaterSnapshot?.worldbooks?.length ?? 0) > 0 && (
                      <div className="flex flex-wrap gap-1">
                        {(theaterSnapshot?.worldbooks ?? []).map((wb) => {
                          const normWbName = wb.name
                            .trim()
                            .replace(/\.json$/i, "")
                            .trim()
                            .toLowerCase();
                          const isCardLinked = Boolean(
                            normWbName &&
                              (activeCard?.linkedWorldbooks ?? []).some(
                                (link) =>
                                  link
                                    .trim()
                                    .replace(/\.json$/i, "")
                                    .trim()
                                    .toLowerCase() === normWbName,
                              ),
                          );
                          const isManuallyMounted = (activeSession.worldbookIds ?? []).includes(
                            wb.id,
                          );
                          const lockedAuto = wb.enabledGlobally || isCardLinked;
                          const mounted = lockedAuto || isManuallyMounted;
                          const wbCls = classifyTheaterWorldbook(
                            wb,
                            theaterSnapshot?.regexScripts ?? [],
                          );
                          const shortTag =
                            wbCls.category === "gvu_plugin"
                              ? "GVU"
                              : wbCls.category === "model_patch"
                                ? "补丁"
                                : wbCls.category === "card_bound"
                                  ? "专卡"
                                  : wbCls.isExplicitScopeTag && wbCls.effectiveScopeTag
                                    ? wbCls.effectiveScopeTag.slice(0, 4)
                                    : "";
                          const wbTipParts = [
                            `${wb.name}（${wb.entries.length} 条）`,
                            wbCls.effectiveScopeTag ? `分类：${wbCls.effectiveScopeTag}` : "",
                            wbCls.linkedGlobalRegexIds.length > 0
                              ? `GVU 配套全局正则：${wbCls.linkedGlobalRegexEnabledCount}/${wbCls.linkedGlobalRegexIds.length} 启用`
                              : "",
                            wb.enabledGlobally
                              ? "已全局常驻激活"
                              : isCardLinked
                                ? "角色卡内声明绑定，自动生效"
                                : isManuallyMounted
                                  ? "已挂载到当前篇章，点击取消挂载"
                                  : "点击挂载到当前篇章",
                          ].filter(Boolean);
                          return (
                            <button
                              key={wb.id}
                              type="button"
                              disabled={lockedAuto}
                              title={wbTipParts.join(" · ")}
                              onClick={async () => {
                                const set = new Set(activeSession.worldbookIds ?? []);
                                if (set.has(wb.id)) set.delete(wb.id);
                                else set.add(wb.id);
                                try {
                                  const updated = await theaterApi.updateSettings(
                                    activeSession.id,
                                    { worldbookIds: Array.from(set) },
                                  );
                                  onSessionUpdated(updated);
                                  await onRefreshCatalog();
                                } catch (err) {
                                  onShowNotice(`挂载世界书失败：${String(err)}`);
                                }
                              }}
                              className={`grimoire-stamp ${
                                lockedAuto ? "cursor-default" : "cursor-pointer"
                              } ${mounted ? "" : "brass opacity-70"}`}
                            >
                              {wb.enabledGlobally
                                ? "★ "
                                : isCardLinked
                                  ? "🔗 "
                                  : isManuallyMounted
                                    ? "✓ "
                                    : "+ "}
                              {wb.name}
                              {shortTag ? ` · ${shortTag}` : ""}
                            </button>
                          );
                        })}
                      </div>
                    )}
                  </div>
                )}
              </div>

              {/* Per-Card Conversations Header */}
              <div className="flex shrink-0 items-center justify-between gap-2 border-b border-[#C5A265]/25 px-4 py-2 text-[12px]">
                <div className="font-semibold text-[#2F231D]">
                  该角色的篇章存档{" "}
                  <span className="font-normal text-[#8E6F42]">({selectedSessions.length})</span>
                </div>
                <div className="flex items-center gap-1.5">
                  {selectedSessions.length >= 4 && !batchMode && (
                    <input
                      type="search"
                      value={sessionFilter}
                      onChange={(e) => setSessionFilter(e.target.value)}
                      placeholder="筛本卡存档…"
                      className="grimoire-ledger-input !w-[120px] !py-0.5 !text-[11px]"
                    />
                  )}
                  {selectedSessions.length > 1 &&
                    (batchMode ? (
                      confirmBatchDelete ? (
                        <>
                          <button
                            type="button"
                            disabled={batchSelectedIds.length === 0 || batchDeleting}
                            onClick={() => void handleBatchDeleteSessions()}
                            className="rounded-md bg-[#8E2D2D] px-2 py-0.5 text-[11px] font-medium text-[#FFF8EC] disabled:opacity-40 cursor-pointer"
                          >
                            {batchDeleting
                              ? "清理中…"
                              : `确认删 (${batchSelectedIds.length})`}
                          </button>
                          <button
                            type="button"
                            disabled={batchDeleting}
                            onClick={() => setConfirmBatchDelete(false)}
                            className="theater-shelf-pill rounded-md px-2 py-0.5 text-[11px] disabled:opacity-40 cursor-pointer"
                          >
                            取消
                          </button>
                        </>
                      ) : (
                        <>
                          <button
                            type="button"
                            disabled={batchSelectedIds.length === 0 || batchDeleting}
                            onClick={() => {
                              theaterFoley.playClick("soft");
                              setConfirmBatchDelete(true);
                            }}
                            className="rounded-md bg-[#8E2D2D] px-2 py-0.5 text-[11px] font-medium text-[#FFF8EC] disabled:opacity-40 cursor-pointer"
                          >
                            {`删已选 (${batchSelectedIds.length})`}
                          </button>
                          <button
                            type="button"
                            onClick={() => {
                              setBatchMode(false);
                              setBatchSelectedIds([]);
                              setConfirmBatchDelete(false);
                            }}
                            className="theater-shelf-pill rounded-md px-2 py-0.5 text-[11px] cursor-pointer"
                          >
                            完成
                          </button>
                        </>
                      )
                    ) : (
                      <button
                        type="button"
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          setBatchMode(true);
                          setBatchSelectedIds([]);
                          setConfirmBatchDelete(false);
                          setRenamingSessionId(null);
                          setConfirmDeleteSessionId(null);
                        }}
                        className="theater-shelf-pill rounded-md px-2 py-0.5 text-[11px] cursor-pointer"
                      >
                        批量管理
                      </button>
                    ))}
                </div>
              </div>

              {batchMode && confirmBatchDelete && batchSelectedIds.length > 0 && (
                <div className="flex shrink-0 items-center justify-between gap-2 border-b border-[#C67B5C]/45 bg-[#FBF0EA] px-4 py-1.5 text-[11px] text-[#7E3422]">
                  <span>
                    ▲ 将永久删除已选 {batchSelectedIds.length} 卷存档，无法撤销
                    {batchIncludesActiveSession ? "（含当前正在阅读的篇章！）" : "。"}
                  </span>
                </div>
              )}

              {/* Per-Card Conversations Scroll List */}
              <div className="theater-scroll flex-1 min-h-0 overflow-y-auto p-3 space-y-2">
                {filteredDeskSessions.length === 0 ? (
                  <div className="py-10 text-center space-y-2.5">
                    <div className="text-[12px] text-[#8B7A68]">
                      {selectedSessions.length === 0
                        ? "这册角色卡尚无存档，点击下方开启第一篇旅程。"
                        : "没有匹配的篇章存档"}
                    </div>
                    {selectedSessions.length === 0 && (
                      <GrimoireButton
                        variant="seal"
                        size="xs"
                        onClick={() => void onCreateSessionForCard(selectedCard.id)}
                      >
                        + 开启第一篇
                      </GrimoireButton>
                    )}
                  </div>
                ) : (
                  filteredDeskSessions.map((s) => {
                    const isCurrentSess = activeSession?.id === s.id;
                    const isConfirmingDel = confirmDeleteSessionId === s.id;
                    const isRenaming = renamingSessionId === s.id;
                    const isBatchChecked = batchSelectedIds.includes(s.id);

                    return (
                      <div
                        key={s.id}
                        className={`grimoire-folio-pane p-2.5 space-y-1.5 transition-colors ${
                          isCurrentSess
                            ? "!border-[#9E3B49]/70 shadow-[inset_3px_0_0_#9E3B49]"
                            : ""
                        }`}
                      >
                        {isRenaming ? (
                          <div className="flex items-center gap-1.5">
                            <input
                              type="text"
                              autoFocus
                              value={renameSessionDraft}
                              onChange={(e) => setRenameSessionDraft(e.target.value)}
                              onKeyDown={(e) => {
                                if (e.key === "Enter") void onRenameSession(s.id);
                                else if (e.key === "Escape") {
                                  e.preventDefault();
                                  e.stopPropagation();
                                  setRenamingSessionId(null);
                                }
                              }}
                              className="grimoire-ledger-input min-w-0 flex-1 !py-1 !text-[12px]"
                            />
                            <GrimoireButton
                              variant="seal"
                              size="xs"
                              onClick={() => void onRenameSession(s.id)}
                            >
                              保存
                            </GrimoireButton>
                            <button
                              type="button"
                              onClick={() => setRenamingSessionId(null)}
                              className="theater-shelf-pill rounded-md px-2 py-1 text-[11px] cursor-pointer"
                            >
                              取消
                            </button>
                          </div>
                        ) : (
                          <>
                            <div className="flex items-start gap-2">
                              {batchMode && (
                                <input
                                  type="checkbox"
                                  checked={isBatchChecked}
                                  onChange={(e) => {
                                    const checked = e.target.checked;
                                    setBatchSelectedIds((prev) =>
                                      checked
                                        ? [...prev, s.id]
                                        : prev.filter((id) => id !== s.id),
                                    );
                                  }}
                                  className="mt-1 shrink-0 cursor-pointer"
                                />
                              )}
                              <button
                                type="button"
                                onClick={() => {
                                  if (batchMode) return;
                                  void onSelectSession(s.id);
                                }}
                                className="min-w-0 flex-1 text-left cursor-pointer"
                              >
                                <div className="flex items-center gap-1.5 flex-wrap">
                                  <span className="text-[12.5px] font-semibold leading-snug text-[#2F231D] break-words">
                                    {s.title}
                                  </span>
                                  {isCurrentSess && (
                                    <span className="grimoire-stamp !py-0 !text-[10px]">
                                      阅读中
                                    </span>
                                  )}
                                </div>
                                <div className="mt-1 flex flex-wrap items-center gap-1.5 text-[11px] text-[#7D6C5C]">
                                  <span>共 {s.turnCount} 幕</span>
                                  {s.updatedAt && (
                                    <>
                                      <span>·</span>
                                      <span>{formatRelativeTimeShort(s.updatedAt)}</span>
                                    </>
                                  )}
                                  {typeof s.greetingIndex === "number" && (
                                    <span className="grimoire-stamp !py-0 !px-1.5 !text-[10px]">
                                      开场白 {s.greetingIndex + 1}
                                    </span>
                                  )}
                                </div>
                              </button>
                            </div>

                            {s.openingPreview && (
                              <p
                                className={`line-clamp-2 font-serif text-[11.5px] leading-relaxed text-[#7A6B5C] ${
                                  batchMode ? "pl-5" : ""
                                }`}
                              >
                                {s.openingPreview}
                              </p>
                            )}

                            {!batchMode && (
                              <div className="space-y-1.5 border-t border-[#E6D7BC]/75 pt-1.5 text-[11.5px]">
                                <div className="flex items-center justify-between gap-2">
                                  <button
                                    type="button"
                                    onClick={() => void onSelectSession(s.id)}
                                    className="font-medium text-[#862D3A] hover:underline cursor-pointer"
                                  >
                                    {isCurrentSess ? "返回此篇 →" : "继续阅读 →"}
                                  </button>

                                  {isConfirmingDel ? (
                                    <div
                                      className="flex shrink-0 items-center gap-1.5"
                                      onClick={(e) => e.stopPropagation()}
                                    >
                                      <button
                                        type="button"
                                        onClick={(e) => {
                                          e.stopPropagation();
                                          void onDeleteSession(s.id);
                                        }}
                                        className="rounded bg-[#8E2D2D] px-2 py-0.5 text-[11px] font-medium text-[#FFF8EC] hover:bg-[#742222] cursor-pointer"
                                      >
                                        确认删
                                      </button>
                                      <button
                                        type="button"
                                        onClick={(e) => {
                                          e.stopPropagation();
                                          setConfirmDeleteSessionId(null);
                                        }}
                                        className="theater-shelf-pill rounded px-2 py-0.5 text-[11px] cursor-pointer"
                                      >
                                        取消
                                      </button>
                                    </div>
                                  ) : (
                                    <div
                                      className="flex shrink-0 items-center gap-2.5 text-[#7D6C5C]"
                                      onClick={(e) => e.stopPropagation()}
                                    >
                                      <button
                                        type="button"
                                        onClick={(e) => {
                                          e.stopPropagation();
                                          theaterFoley.playClick("soft");
                                          setConfirmDeleteSessionId(null);
                                          setRenamingSessionId(s.id);
                                          setRenameSessionDraft(s.title);
                                        }}
                                        title="重命名此篇章"
                                        className="hover:text-[#2F231D] hover:underline cursor-pointer"
                                      >
                                        重命名
                                      </button>
                                      <button
                                        type="button"
                                        onClick={(e) => {
                                          e.stopPropagation();
                                          theaterFoley.playClick("soft");
                                          setRenamingSessionId(null);
                                          setConfirmDeleteSessionId(s.id);
                                        }}
                                        title="删除此篇章存档"
                                        className="text-[#8E6F42] hover:text-[#8E2D2D] hover:underline cursor-pointer"
                                      >
                                        删除
                                      </button>
                                    </div>
                                  )}
                                </div>

                                {(onExportSessionJsonl || onExportSessionLightNovel) &&
                                  !isConfirmingDel && (
                                    <div
                                      className="flex flex-wrap items-center gap-1.5 text-[10.5px] text-[#7A6347]"
                                      onClick={(e) => e.stopPropagation()}
                                    >
                                      <span className="text-[10px] text-[#9A8466] select-none">
                                        导出
                                      </span>
                                      {onExportSessionJsonl && (
                                        <button
                                          type="button"
                                          disabled={exportingKey !== null}
                                          onClick={(e) => {
                                            e.stopPropagation();
                                            void handleExportJsonl(s.id);
                                          }}
                                          title="导出 SillyTavern 兼容 .jsonl 存档"
                                          className="theater-shelf-pill rounded px-1.5 py-0.5 text-[10.5px] cursor-pointer disabled:opacity-50"
                                        >
                                          {exportingKey === `${s.id}:jsonl`
                                            ? "导出中…"
                                            : "⬇ .jsonl"}
                                        </button>
                                      )}
                                      {onExportSessionLightNovel && (
                                        <>
                                          <button
                                            type="button"
                                            disabled={exportingKey !== null}
                                            onClick={(e) => {
                                              e.stopPropagation();
                                              void handleExportLightNovel(s.id, "markdown");
                                            }}
                                            title="导出纯正文 Markdown 轻小说"
                                            className="theater-shelf-pill rounded px-1.5 py-0.5 text-[10.5px] cursor-pointer disabled:opacity-50"
                                          >
                                            {exportingKey === `${s.id}:markdown`
                                              ? "导出中…"
                                              : "📄 MD轻小说"}
                                          </button>
                                          <button
                                            type="button"
                                            disabled={exportingKey !== null}
                                            onClick={(e) => {
                                              e.stopPropagation();
                                              void handleExportLightNovel(s.id, "html");
                                            }}
                                            title="导出内嵌插图与书卷排版的典藏 HTML 轻小说"
                                            className="theater-shelf-pill rounded px-1.5 py-0.5 text-[10.5px] cursor-pointer disabled:opacity-50"
                                          >
                                            {exportingKey === `${s.id}:html`
                                              ? "导出中…"
                                              : "📖 典藏HTML"}
                                          </button>
                                        </>
                                      )}
                                    </div>
                                  )}
                              </div>
                            )}
                          </>
                        )}
                      </div>
                    );
                  })
                )}
              </div>
            </>
          ) : (
            <div className="flex flex-1 items-center justify-center p-6 text-[12px] text-[#8E7B68]">
              从左侧书架选一册角色卡查看存档
            </div>
          )}
        </section>
      </div>
    </aside>
  );
};
