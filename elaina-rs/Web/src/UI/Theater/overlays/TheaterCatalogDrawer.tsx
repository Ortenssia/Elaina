import React, { useEffect, useMemo, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { elainaLineartFace } from "../../../assets/grimoireAssets";
import {
  THEATER_PERSONA_CARD_NATIVE_ID,
  theaterApi,
  type TheaterCharacterCard,
  type TheaterSession,
  type TheaterSessionSummary,
  type TheaterStateSnapshot,
} from "../../../Service/theaterApi";
import { GrimoireButton } from "../../Grimoire/GrimoireControls";
import { Select } from "../../ui/select";
import { theaterFoley } from "../theaterFoley";
import { analyzeCardCompatibility } from "../cardCompatibility";
import {
  assetBadgeToneClass,
  classifyTheaterPreset,
  classifyTheaterWorldbook,
  worldbookMatchesCardLinks,
} from "../theaterAssetBadges";
import { detectCardNativeUserProfile } from "../utils/cardNativeUserDetector";
import { selectCanUseTts, useTheaterSessionStore } from "../stores";
import { TheaterCardBioModal } from "./TheaterCardBioModal";
import {
  BookmarkIcon,
  BookOpenIcon,
  CheckIcon,
  ChevronDownIcon,
  ChevronRightIcon,
  DownloadIcon,
  FileTextIcon,
  GridIcon,
  ImageIcon,
  ListIcon,
  MicIcon,
  MoreHorizontalIcon,
  PencilIcon,
  PlusIcon,
  SearchIcon,
  SlidersIcon,
  SparklesIcon,
  Trash2Icon,
  UploadIcon,
  UsersIcon,
  XIcon,
} from "../TheaterIcons";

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

const PINNED_BTN_STYLE: React.CSSProperties = {
  borderColor: "rgba(197, 138, 43, 0.72)",
  backgroundColor: "rgba(197, 138, 43, 0.16)",
  color: "#D49B38",
  boxShadow: "0 2px 10px rgba(197, 138, 43, 0.22)",
};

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

interface NormalizedCardPersonaPref {
  personaId: string | null;
  userNameOverride: string | null;
}

function normalizeCardPersonaPref(
  raw:
    | string
    | { personaId?: string | null; userNameOverride?: string | null }
    | null
    | undefined,
): NormalizedCardPersonaPref | null {
  if (!raw) return null;
  if (typeof raw === "string") {
    const trimmed = raw.trim();
    return trimmed ? { personaId: trimmed, userNameOverride: null } : null;
  }
  const personaId = raw.personaId?.trim() || null;
  const userNameOverride = raw.userNameOverride?.trim() || null;
  if (!personaId && !userNameOverride) return null;
  return { personaId, userNameOverride };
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
  const canUseTts = useTheaterSessionStore(selectCanUseTts);
  const [pinnedIds, setPinnedIds] = useState<string[]>(loadPinnedCards);
  const [viewMode, setViewMode] = useState<CatalogViewMode>(loadViewMode);
  const [filterKind, setFilterKind] = useState<CatalogFilterKind>("all");
  const [activeTag, setActiveTag] = useState<string | null>(null);
  const [tagPopoverOpen, setTagPopoverOpen] = useState(false);
  const [tagSearch, setTagSearch] = useState("");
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
  const [bioModalCard, setBioModalCard] = useState<TheaterCharacterCard | null>(null);
  const [booksPerShelf, setBooksPerShelf] = useState(4);
  const [wbPickerOpen, setWbPickerOpen] = useState(false);
  const [wbSearch, setWbSearch] = useState("");
  const [savingCardPersona, setSavingCardPersona] = useState(false);
  const [cardMenuOpen, setCardMenuOpen] = useState(false);
  const [openSessionMenu, setOpenSessionMenu] = useState<{
    sessionId: string;
    top?: number;
    bottom?: number;
    right: number;
  } | null>(null);
  const openSessionMenuId = openSessionMenu?.sessionId ?? null;

  const asideRef = useRef<HTMLElement | null>(null);
  const shelfWallRef = useRef<HTMLDivElement | null>(null);
  const shelfScrollRef = useRef<HTMLDivElement | null>(null);
  const deskSessionsScrollRef = useRef<HTMLDivElement | null>(null);
  const hydratedCardIdsRef = useRef<Set<string>>(new Set());
  const jsonlInputRef = useRef<HTMLInputElement | null>(null);
  const jsonlTargetCardIdRef = useRef<string | null>(null);
  const coverInputRef = useRef<HTMLInputElement | null>(null);
  const coverTargetCardRef = useRef<TheaterCharacterCard | null>(null);
  const tagPopoverRef = useRef<HTMLDivElement | null>(null);
  const cardMenuRef = useRef<HTMLDivElement | null>(null);
  const sessionMenuRef = useRef<HTMLDivElement | null>(null);

  // Close popovers on outside click, Escape (stopping propagation so Escape does not close Catalog), or resize
  useEffect(() => {
    if (!tagPopoverOpen && !cardMenuOpen && !openSessionMenuId) return;

    const handleMouseDown = (e: MouseEvent) => {
      const target = e.target as Node | null;
      if (!target) return;
      if (tagPopoverOpen && tagPopoverRef.current && !tagPopoverRef.current.contains(target)) {
        setTagPopoverOpen(false);
      }
      if (cardMenuOpen && cardMenuRef.current && !cardMenuRef.current.contains(target)) {
        setCardMenuOpen(false);
      }
      if (openSessionMenuId) {
        const insideMenu = Boolean(sessionMenuRef.current?.contains(target));
        const insideTrigger =
          target instanceof Element && Boolean(target.closest("[data-session-menu-trigger]"));
        if (!insideMenu && !insideTrigger) {
          setOpenSessionMenu(null);
        }
      }
    };

    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      setTagPopoverOpen(false);
      setCardMenuOpen(false);
      setOpenSessionMenu(null);
    };

    const handleResize = () => {
      if (openSessionMenuId) setOpenSessionMenu(null);
    };

    document.addEventListener("mousedown", handleMouseDown);
    window.addEventListener("keydown", handleKeyDown, true);
    window.addEventListener("resize", handleResize);
    return () => {
      document.removeEventListener("mousedown", handleMouseDown);
      window.removeEventListener("keydown", handleKeyDown, true);
      window.removeEventListener("resize", handleResize);
    };
  }, [tagPopoverOpen, cardMenuOpen, openSessionMenuId]);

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
      const next = w >= 740 ? 4 : w >= 480 ? 3 : 2;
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
    setWbPickerOpen(false);
    setWbSearch("");
    setCardMenuOpen(false);
    setOpenSessionMenu(null);
  }, [selectedCardId]);

  // Reset right-desk conversations scroll position when switching card or filtering sessions.
  useEffect(() => {
    if (deskSessionsScrollRef.current) {
      deskSessionsScrollRef.current.scrollTop = 0;
    }
  }, [selectedCardId, sessionFilter]);

  // Reset left bookshelf scroll position when shelf filters, sort, or search change.
  useEffect(() => {
    if (shelfScrollRef.current) {
      shelfScrollRef.current.scrollTop = 0;
    }
  }, [filterKind, activeTag, sortKind, drawerSearch]);

  // Cancel pending batch delete confirmation if the selection changes or empties.
  useEffect(() => {
    setConfirmBatchDelete(false);
  }, [batchSelectedIds]);

  // Collect card tags across the library for the collapsible tag filter popover.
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
      .slice(0, 36);
  }, [cards]);

  const filteredLibraryTags = useMemo(() => {
    const q = tagSearch.trim().toLowerCase();
    if (!q) return libraryTags;
    return libraryTags.filter(([tag]) => tag.toLowerCase().includes(q));
  }, [libraryTags, tagSearch]);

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
  const cardWorldbookPrefs = theaterSnapshot?.cardWorldbookPrefs ?? {};
  const cardPresetPrefs = theaterSnapshot?.cardPresetPrefs ?? {};
  const cardPersonaPrefs = theaterSnapshot?.cardPersonaPrefs ?? {};
  const allWorldbooks = theaterSnapshot?.worldbooks ?? [];
  const allPresets = theaterSnapshot?.presets ?? [];
  const allPersonas = theaterSnapshot?.personas ?? [];
  const defaultPersonaId = theaterSnapshot?.defaultPersonaId ?? null;
  const defaultPersona = defaultPersonaId
    ? (allPersonas.find((p) => p.id === defaultPersonaId) ?? null)
    : (allPersonas[0] ?? null);
  const defaultPersonaName = defaultPersona?.name?.trim() || "旅人";

  const selectedOpeningText = useMemo(() => {
    if (!selectedCard) return null;
    if (selectedGreetingIdx > 0) {
      const alt = selectedCard.alternateGreetings?.[selectedGreetingIdx - 1];
      if (alt?.trim()) return alt;
    }
    return selectedCard.firstMes?.trim() ? selectedCard.firstMes : null;
  }, [selectedCard, selectedGreetingIdx]);

  const detectedCardNativeUser = useMemo(
    () => detectCardNativeUserProfile(selectedCard, selectedOpeningText),
    [selectedCard, selectedOpeningText],
  );

  const selectedCardPersonaPref = selectedCard
    ? normalizeCardPersonaPref(cardPersonaPrefs[selectedCard.id])
    : null;
  const activeSessionBelongsToSelectedCard = Boolean(
    selectedCard && activeSession && activeSession.cardId === selectedCard.id,
  );
  const hasCardPersonaBinding = Boolean(
    selectedCardPersonaPref?.personaId || selectedCardPersonaPref?.userNameOverride,
  );
  const rawSelectedCardPersonaId =
    selectedCardPersonaPref?.personaId ??
    (activeSessionBelongsToSelectedCard ? (activeSession?.personaId ?? null) : null);
  const selectedCardPersonaValue =
    rawSelectedCardPersonaId === THEATER_PERSONA_CARD_NATIVE_ID ||
    (rawSelectedCardPersonaId && allPersonas.some((p) => p.id === rawSelectedCardPersonaId))
      ? rawSelectedCardPersonaId
      : "";

  const cardPersonaOptions = useMemo(() => {
    const nativeHint = detectedCardNativeUser
      ? detectedCardNativeUser.detectedName
        ? `主角「${detectedCardNativeUser.detectedName}」· ${detectedCardNativeUser.source}`
        : detectedCardNativeUser.source
      : null;
    return [
      {
        value: "",
        label: `跟随全局默认（${defaultPersonaName}）`,
      },
      {
        value: THEATER_PERSONA_CARD_NATIVE_ID,
        label: nativeHint
          ? `卡内自带身份（${nativeHint}）`
          : "卡内自带身份（不注入全局人设）",
        selectedLabel: detectedCardNativeUser?.detectedName
          ? `卡内自带身份（${detectedCardNativeUser.detectedName}）`
          : "卡内自带身份（不注入全局人设）",
      },
      ...allPersonas.map((p) => {
        const collapsedDesc = p.description.replace(/\s+/g, " ").trim();
        const shortDesc =
          collapsedDesc.length > 20 ? `${collapsedDesc.slice(0, 20)}…` : collapsedDesc;
        return {
          value: p.id,
          label: `${p.name}${shortDesc ? ` · ${shortDesc}` : ""}`,
        };
      }),
    ];
  }, [allPersonas, defaultPersonaName, detectedCardNativeUser]);

  const handleChangeCardPersona = async (nextVal: string) => {
    if (!selectedCard || savingCardPersona) return;
    const targetCardId = selectedCard.id;
    const targetCardName = selectedCard.name;
    const applyToSessionId =
      activeSession && activeSession.cardId === targetCardId ? activeSession.id : null;
    const clear = !nextVal;
    const personaId = clear ? null : nextVal;
    theaterFoley.playClick("soft");
    setSavingCardPersona(true);
    try {
      const userNameOverride =
        !clear && nextVal === THEATER_PERSONA_CARD_NATIVE_ID
          ? (detectedCardNativeUser?.detectedName ?? null)
          : null;
      const res = await theaterApi.setCardPersonaPref({
        cardId: targetCardId,
        personaId,
        userNameOverride,
        clear,
        applyToSessionId,
      });
      if (res?.session) {
        onSessionUpdated(res.session);
      } else if (applyToSessionId) {
        try {
          const freshSession = await theaterApi.getSession(applyToSessionId);
          onSessionUpdated(freshSession);
        } catch {
          // Catalog refresh below reconciles summary state
        }
      }
      await onRefreshCatalog();
      if (clear) {
        onShowNotice(
          applyToSessionId
            ? `已清除「${targetCardName}」的专属身份绑定并同步当前篇章`
            : `已清除「${targetCardName}」的专属身份绑定，恢复跟随全局默认`,
        );
      } else if (nextVal === THEATER_PERSONA_CARD_NATIVE_ID) {
        onShowNotice(
          applyToSessionId
            ? `已将「${targetCardName}」绑定为卡内自带身份并同步当前篇章（不影响全局默认）`
            : `已将「${targetCardName}」绑定为卡内自带身份（不影响全局默认）`,
        );
      } else {
        const matched = allPersonas.find((p) => p.id === nextVal);
        const label = matched?.name?.trim() || nextVal;
        onShowNotice(
          applyToSessionId
            ? `已将「${targetCardName}」专属身份设为「${label}」并同步当前篇章（不影响全局默认）`
            : `已将「${targetCardName}」专属身份设为「${label}」（不影响全局默认）`,
        );
      }
    } catch (err) {
      onShowNotice(`切换本卡玩家身份失败：${String(err)}`);
    } finally {
      setSavingCardPersona(false);
    }
  };

  const getCardBindingMeta = (card: TheaterCharacterCard) => {
    const linkedNames = new Set<string>();
    for (const raw of card.linkedWorldbooks ?? []) {
      const trimmed = raw.trim();
      if (trimmed) linkedNames.add(trimmed);
    }
    const prefIds = cardWorldbookPrefs[card.id] ?? [];
    for (const wb of allWorldbooks) {
      if (worldbookMatchesCardLinks(wb, card) || prefIds.includes(wb.id)) {
        linkedNames.add(wb.name);
      }
    }
    const boundPresetId = cardPresetPrefs[card.id] ?? "";
    const boundPreset = boundPresetId
      ? (allPresets.find((p) => p.id === boundPresetId) ?? null)
      : null;
    return {
      externalWbNames: Array.from(linkedNames),
      boundPreset,
    };
  };

  const selectedBindingMeta = selectedCard ? getCardBindingMeta(selectedCard) : null;
  const isSelectedPinned = Boolean(selectedCard && pinnedSet.has(selectedCard.id));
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

  const activeSessionWorldbookRows = useMemo(() => {
    if (!activeSession || allWorldbooks.length === 0) return [];
    const mountedIds = new Set(activeSession.worldbookIds ?? []);
    const regexScripts = theaterSnapshot?.regexScripts ?? [];
    const rows = allWorldbooks.map((wb) => {
      const isCardLinked = worldbookMatchesCardLinks(wb, activeCard);
      const isManuallyMounted = mountedIds.has(wb.id);
      const isActive = wb.enabledGlobally || isCardLinked || isManuallyMounted;
      const lockedAuto = wb.enabledGlobally || isCardLinked;
      const wbCls = classifyTheaterWorldbook(wb, regexScripts, {
        cards,
        cardWorldbookPrefs,
        sessions,
      });
      const shortTag =
        wbCls.category === "gvu_plugin"
          ? "GVU"
          : wbCls.category === "model_patch"
            ? "补丁"
            : wbCls.cardBinding.isCardBound && !isCardLinked
              ? wbCls.cardBinding.boundCards.length > 0
                ? `绑${wbCls.cardBinding.boundCards.length}卡`
                : "专卡"
              : wbCls.category === "card_bound"
                ? "专卡"
                : wbCls.isExplicitScopeTag && wbCls.effectiveScopeTag
                  ? wbCls.effectiveScopeTag.slice(0, 4)
                  : "";
      const tipParts = [
        `${wb.name}（${wb.entryCount ?? wb.entries?.length ?? 0} 条）`,
        wbCls.effectiveScopeTag ? `分类：${wbCls.effectiveScopeTag}` : "",
        wbCls.cardBinding.tooltip,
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
      const sortRank = wb.enabledGlobally
        ? 0
        : isCardLinked
          ? 1
          : isManuallyMounted
            ? 2
            : 3;
      return {
        wb,
        isCardLinked,
        isManuallyMounted,
        isActive,
        lockedAuto,
        shortTag,
        tooltip: tipParts.join(" · "),
        sortRank,
      };
    });
    rows.sort((a, b) => a.sortRank - b.sortRank || a.wb.name.localeCompare(b.wb.name, "zh-CN"));
    return rows;
  }, [
    activeSession,
    activeCard,
    allWorldbooks,
    theaterSnapshot?.regexScripts,
    cards,
    cardWorldbookPrefs,
    sessions,
  ]);

  const activeWorldbookCount = useMemo(
    () => activeSessionWorldbookRows.filter((r) => r.isActive).length,
    [activeSessionWorldbookRows],
  );

  const filteredWorldbookRows = useMemo(() => {
    const q = wbSearch.trim().toLowerCase();
    if (!q) return activeSessionWorldbookRows;
    return activeSessionWorldbookRows.filter(
      (r) =>
        r.wb.name.toLowerCase().includes(q) ||
        r.shortTag.toLowerCase().includes(q),
    );
  }, [activeSessionWorldbookRows, wbSearch]);

  const toggleSessionMenu = (sessionId: string, triggerEl: HTMLElement) => {
    if (openSessionMenu?.sessionId === sessionId) {
      setOpenSessionMenu(null);
      return;
    }
    const btnRect = triggerEl.getBoundingClientRect();
    const asideRect = asideRef.current?.getBoundingClientRect() ?? {
      top: 0,
      bottom: window.innerHeight,
      right: window.innerWidth,
      height: window.innerHeight,
    };
    const menuEstHeight =
      onExportSessionJsonl || onExportSessionLightNovel ? 210 : 100;
    const spaceBelow = asideRect.bottom - btnRect.bottom;
    const spaceAbove = btnRect.top - asideRect.top;
    const openUpward = spaceBelow < menuEstHeight + 12 && spaceAbove > spaceBelow;
    const right = Math.max(8, asideRect.right - btnRect.right);
    if (openUpward && spaceAbove >= menuEstHeight + 12) {
      setOpenSessionMenu({
        sessionId,
        bottom: Math.max(8, asideRect.bottom - btnRect.top + 4),
        right,
      });
    } else {
      const top = Math.max(
        8,
        Math.min(btnRect.bottom - asideRect.top + 4, Math.max(8, asideRect.height - menuEstHeight - 8)),
      );
      setOpenSessionMenu({ sessionId, top, right });
    }
    setCardMenuOpen(false);
    setTagPopoverOpen(false);
  };

  const activeMenuSession = openSessionMenu
    ? (filteredDeskSessions.find((s) => s.id === openSessionMenu.sessionId) ??
      selectedSessions.find((s) => s.id === openSessionMenu.sessionId) ??
      null)
    : null;

  return (
    <aside
      ref={asideRef}
      aria-label="冒险谭角色藏书架"
      className="parchment-page theater-subpanel absolute inset-0 z-40 flex flex-col text-[#2F231D] shadow-[0_14px_40px_rgba(68,50,30,0.22)] overflow-hidden"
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

      {/* Row 1: Primary Header */}
      <div className="flex shrink-0 flex-wrap items-center gap-3 border-b border-[#C5A265]/30 px-5 py-3">
        <div className="flex items-baseline gap-2.5 shrink-0">
          <h2
            style={{ fontFamily: "var(--font-display)" }}
            className="text-[16px] font-semibold tracking-tight text-[#2F231D]"
          >
            冒险谭 · 藏书架
          </h2>
          <span className="text-[12px] text-[#7D6C5C] tabular-nums">
            {cards.length} 册 · {sessions.length} 卷
          </span>
        </div>

        {/* Comfortable Search Input */}
        <div className="relative flex-1 min-w-[200px] max-w-[340px]">
          <SearchIcon
            size={15}
            className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-[#8E7B68]"
          />
          <input
            type="text"
            value={drawerSearch}
            onChange={(e) => setDrawerSearch(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape" && drawerSearch) {
                e.preventDefault();
                e.stopPropagation();
                setDrawerSearch("");
              }
            }}
            placeholder="检索角色名、标签或篇章标题…"
            className="grimoire-ledger-input h-8 !w-full !rounded-lg !pl-9 !pr-8 !py-1 !text-[13px]"
          />
          {drawerSearch && (
            <button
              type="button"
              onClick={() => setDrawerSearch("")}
              aria-label="清空检索"
              title="清空检索"
              className="absolute right-2 top-1/2 -translate-y-1/2 inline-flex h-5 w-5 items-center justify-center rounded text-[#8E7B68] hover:text-[#2F231D] cursor-pointer"
            >
              <XIcon size={14} />
            </button>
          )}
        </div>

        <div className="ml-auto flex items-center gap-2 shrink-0">
          {/* Segmented View Toggle */}
          <div
            role="group"
            aria-label="书架视图切换"
            className="inline-flex items-center rounded-lg border border-[#C5A265]/40 p-0.5 text-[12.5px]"
          >
            <button
              type="button"
              onClick={() => handleSetViewMode("shelf")}
              className={`theater-shelf-pill inline-flex items-center gap-1.5 !border-0 !rounded-md !px-2.5 !py-1 text-[12.5px] cursor-pointer ${
                viewMode === "shelf" ? "is-active" : "!bg-transparent"
              }`}
            >
              <GridIcon size={14} />
              <span>书架</span>
            </button>
            <button
              type="button"
              onClick={() => handleSetViewMode("list")}
              className={`theater-shelf-pill inline-flex items-center gap-1.5 !border-0 !rounded-md !px-2.5 !py-1 text-[12.5px] cursor-pointer ${
                viewMode === "list" ? "is-active" : "!bg-transparent"
              }`}
            >
              <ListIcon size={14} />
              <span>列表</span>
            </button>
          </div>

          <GrimoireButton
            variant="seal"
            size="sm"
            onClick={() => {
              theaterFoley.playClick("soft");
              fileInputRef.current?.click();
            }}
            title="导入酒馆角色卡 (PNG / CHARX / JPEG / WebP / JSON)"
          >
            <SparklesIcon size={14} />
            <span>导入角色卡</span>
          </GrimoireButton>

          <button
            type="button"
            onClick={() => {
              theaterFoley.playDrawerRustle();
              onClose();
            }}
            className="inline-flex shrink-0 items-center gap-1 rounded-lg px-2.5 py-1.5 text-[13px] font-medium text-[#6F6256] hover:bg-[#EFE7D6]/60 hover:text-[#2F231D] transition-colors cursor-pointer"
          >
            <XIcon size={15} />
            <span>收起</span>
          </button>
        </div>
      </div>

      {/* Row 2: Unified Filter, Collapsible Tag Popover & Sort Bar */}
      <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-[#C5A265]/25 px-5 py-2">
        <div className="flex flex-wrap items-center gap-1.5">
          {(
            [
              ["all", "全部"],
              ["pinned", "置顶"],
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
              className={`theater-shelf-pill inline-flex items-center gap-1.5 rounded-full px-3 py-1 text-[12.5px] cursor-pointer ${
                filterKind === kind ? "is-active" : ""
              }`}
            >
              {kind === "pinned" && (
                <BookmarkIcon size={13} filled={filterKind === "pinned"} />
              )}
              <span>{label}</span>
              {kind === "pinned" && pinnedIds.length > 0 && (
                <span className="tabular-nums opacity-75">{pinnedIds.length}</span>
              )}
            </button>
          ))}

          {/* Collapsible Tag Popover Button */}
          {libraryTags.length > 0 && (
            <div ref={tagPopoverRef} className="relative">
              <button
                type="button"
                aria-expanded={tagPopoverOpen}
                onClick={() => {
                  theaterFoley.playClick("soft");
                  setTagPopoverOpen((prev) => !prev);
                  setCardMenuOpen(false);
                  setOpenSessionMenu(null);
                }}
                className={`theater-shelf-pill inline-flex items-center gap-1.5 rounded-full px-3 py-1 text-[12.5px] cursor-pointer ${
                  tagPopoverOpen || activeTag !== null ? "is-active" : ""
                }`}
              >
                <SlidersIcon size={13} />
                <span>标签 ({libraryTags.length})</span>
                <ChevronDownIcon
                  size={13}
                  className={`shrink-0 transition-transform duration-150 ${
                    tagPopoverOpen ? "rotate-180" : ""
                  }`}
                />
              </button>

              {tagPopoverOpen && (
                <div className="theater-catalog-menu absolute left-0 top-full z-30 mt-1.5 w-[320px] max-w-[85vw] p-3">
                  <div className="mb-2 flex items-center justify-between gap-2">
                    <span className="text-[12.5px] font-semibold text-[#2F231D]">
                      按标签筛选
                    </span>
                    {activeTag && (
                      <button
                        type="button"
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          setActiveTag(null);
                          setTagPopoverOpen(false);
                        }}
                        className="text-[12px] font-medium text-[#862D3A] hover:underline cursor-pointer"
                      >
                        清除筛选
                      </button>
                    )}
                  </div>

                  {libraryTags.length > 8 && (
                    <div className="relative mb-2.5">
                      <SearchIcon
                        size={14}
                        className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-[#8E7B68]"
                      />
                      <input
                        type="text"
                        value={tagSearch}
                        onChange={(e) => setTagSearch(e.target.value)}
                        placeholder="过滤标签…"
                        className="grimoire-ledger-input h-8 !w-full !rounded-lg !pl-8 !pr-7 !py-1 !text-[12.5px]"
                      />
                      {tagSearch && (
                        <button
                          type="button"
                          onClick={() => setTagSearch("")}
                          aria-label="清空标签过滤"
                          className="absolute right-2 top-1/2 -translate-y-1/2 text-[#8E7B68] hover:text-[#2F231D] cursor-pointer"
                        >
                          <XIcon size={13} />
                        </button>
                      )}
                    </div>
                  )}

                  <div className="theater-scroll flex max-h-[220px] flex-wrap gap-1.5 overflow-y-auto pr-0.5">
                    <button
                      type="button"
                      onClick={() => {
                        theaterFoley.playClick("soft");
                        setActiveTag(null);
                        setTagPopoverOpen(false);
                      }}
                      className={`theater-shelf-pill rounded-full px-2.5 py-1 text-[12px] cursor-pointer ${
                        activeTag === null ? "is-active" : ""
                      }`}
                    >
                      全部标签
                    </button>
                    {filteredLibraryTags.map(([tag, count]) => (
                      <button
                        key={tag}
                        type="button"
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          setActiveTag((prev) => (prev === tag ? null : tag));
                          setTagPopoverOpen(false);
                        }}
                        className={`theater-shelf-pill inline-flex items-center gap-1 rounded-full px-2.5 py-1 text-[12px] cursor-pointer ${
                          activeTag === tag ? "is-active" : ""
                        }`}
                      >
                        <span>#{tag}</span>
                        <span className="tabular-nums opacity-65">{count}</span>
                      </button>
                    ))}
                    {filteredLibraryTags.length === 0 && (
                      <div className="w-full py-4 text-center text-[12px] text-[#8E7B68]">
                        没有匹配的标签
                      </div>
                    )}
                  </div>
                </div>
              )}
            </div>
          )}

          {/* Inline Active Tag Chip */}
          {activeTag && (
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                setActiveTag(null);
              }}
              title={`点击清除标签 #${activeTag}`}
              className="theater-shelf-pill is-active inline-flex items-center gap-1 rounded-full px-2.5 py-1 text-[12px] cursor-pointer"
            >
              <span>#{activeTag}</span>
              <XIcon size={12} />
            </button>
          )}
        </div>

        <div className="ml-auto flex items-center gap-2.5 shrink-0">
          <span className="text-[12px] text-[#7D6C5C] tabular-nums">
            显示 {displayedEntries.length} / {cards.length} 册
          </span>

          <Select
            tone="auto"
            size="sm"
            value={sortKind}
            onChange={(val) => setSortKind(val as CatalogSortKind)}
            aria-label="排架排序"
            title="排架顺序"
            className="w-auto min-w-[108px] rounded-lg"
            options={[
              { value: "recent", label: "最近翻阅" },
              { value: "sessions", label: "存档最多" },
              { value: "name", label: "角色名称" },
              { value: "openings", label: "开场白多" },
            ]}
          />
        </div>
      </div>

      {/* Main Split Body: Left Bookshelf Wall + Right Reading Desk */}
      <div className="flex min-h-0 flex-1 flex-col md:flex-row overflow-y-auto md:overflow-hidden">
        {/* LEFT PANE: Physical Bookshelf Wall / Compact Spine List */}
        <section
          ref={shelfWallRef}
          className="theater-bookshelf-wall flex min-h-0 min-w-0 max-h-[38dvh] md:max-h-none shrink-0 md:shrink md:flex-1 flex-col border-b md:border-b-0 md:border-r border-[#C5A265]/30"
        >
          <div
            ref={shelfScrollRef}
            className="theater-scroll flex-1 min-h-0 overflow-y-auto px-5 pt-4 pb-6"
          >
            {displayedEntries.length === 0 && bookcaseData.orphanedSessions.length === 0 ? (
              <div className="py-16 text-center text-[13px] text-[#8E7B68]">
                {drawerSearch.trim()
                  ? `没有匹配「${drawerSearch}」的角色或篇章`
                  : "当前筛选条件下暂无角色卡"}
              </div>
            ) : viewMode === "shelf" ? (
              <div className="space-y-6">
                {shelfRows.map((row, rowIdx) => (
                  <div key={`shelf-row-${rowIdx}`}>
                    <div
                      className="grid items-end gap-4 px-2"
                      style={{
                        gridTemplateColumns: `repeat(${booksPerShelf}, minmax(0, 1fr))`,
                      }}
                    >
                      {row.map(({ card, sessions: cardSessions, isCurrentCard, compat }) => {
                        const isSelected = selectedCard?.id === card.id;
                        const isPinned = pinnedSet.has(card.id);
                        const lorebookCount = card.lorebookCount ?? card.lorebook.length;
                        const latestCardSession = cardSessions[0] ?? null;
                        const bindingMeta = getCardBindingMeta(card);
                        const hasBoundResources =
                          Boolean(bindingMeta.boundPreset) ||
                          bindingMeta.externalWbNames.length > 0;
                        const boundResourceTooltipParts: string[] = [];
                        if (bindingMeta.boundPreset) {
                          boundResourceTooltipParts.push(
                            `已绑专属预设：${bindingMeta.boundPreset.name}`,
                          );
                        }
                        if (bindingMeta.externalWbNames.length > 0) {
                          boundResourceTooltipParts.push(
                            `外挂世界书 (${bindingMeta.externalWbNames.length})：${bindingMeta.externalWbNames.join("、")}`,
                          );
                        }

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

                              {/* Crafted Frosted/Gold Bookmark Badge (Pin / Favorite) */}
                              <button
                                type="button"
                                onClick={(e) => {
                                  e.stopPropagation();
                                  togglePinCard(card.id, card.name);
                                }}
                                title={isPinned ? "取消书签置顶" : "夹上书签置顶"}
                                aria-label={isPinned ? "取消书签置顶" : "夹上书签置顶"}
                                className={`theater-bookmark-badge cursor-pointer ${
                                  isPinned
                                    ? "is-pinned opacity-100"
                                    : "opacity-0 group-hover/book:opacity-100 focus-visible:opacity-100"
                                }`}
                              >
                                <BookmarkIcon size={16} filled={isPinned} />
                              </button>

                              {/* Top-Left Status Badges (strictly capped to at most 2 clean pills) */}
                              <div className="absolute left-3 top-2.5 z-10 flex flex-col items-start gap-1.5">
                                {isCurrentCard ? (
                                  <span className="theater-book-cover-btn rounded-full px-2.5 py-0.5 text-[11.5px] font-medium shadow">
                                    阅读中
                                  </span>
                                ) : compat.tier !== "native" ? (
                                  <span
                                    title={compat.summary}
                                    className="rounded-md px-2 py-0.5 text-[11.5px] font-medium shadow-sm backdrop-blur-sm"
                                    style={{
                                      background: "rgba(18, 16, 22, 0.72)",
                                      color: "#F3EFEA",
                                    }}
                                  >
                                    {compat.badgeLabel}
                                  </span>
                                ) : null}

                                {hasBoundResources && (
                                  <span
                                    title={boundResourceTooltipParts.join(" · ")}
                                    className="inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[11.5px] font-medium shadow-sm backdrop-blur-sm"
                                    style={{
                                      background: "rgba(38, 48, 82, 0.82)",
                                      color: "#F3F6FD",
                                    }}
                                  >
                                    <span>已绑资源</span>
                                  </span>
                                )}
                              </div>

                              {/* Bottom Book Cover Title & Direct Action Plate */}
                              <div className="theater-book-cover-plate absolute inset-x-0 bottom-0 z-10 pl-3.5 pr-2.5 pt-8 pb-2.5">
                                <div
                                  title={card.name}
                                  className="font-sans text-[14.5px] font-semibold leading-[1.3] line-clamp-2 drop-shadow-sm"
                                >
                                  {card.name}
                                </div>
                                <div className="mt-1.5 flex items-center justify-between gap-2 text-[12px] opacity-95">
                                  <span className="truncate">
                                    世界书 {lorebookCount} · {cardSessions.length} 卷
                                  </span>
                                  {isCurrentCard ? (
                                    <span className="theater-book-cover-btn is-current shrink-0 rounded-md px-2 py-0.5 text-[12px] font-medium">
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
                                      className="theater-book-cover-btn shrink-0 rounded-md px-2.5 py-1 text-[12px] font-medium leading-none cursor-pointer"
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
                                      className="theater-book-cover-btn shrink-0 rounded-md px-2.5 py-1 text-[12px] font-medium leading-none cursor-pointer"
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
              /* Compact Spine List Mode */
              <div className="flex flex-col gap-2">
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
                      className={`grimoire-folio-pane flex items-center gap-3 rounded-xl px-3 py-2.5 cursor-pointer transition-colors ${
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
                        aria-label={isPinned ? "取消置顶" : "收藏置顶"}
                        style={isPinned ? PINNED_BTN_STYLE : undefined}
                        className={`inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-md border transition-colors cursor-pointer ${
                          isPinned
                            ? ""
                            : "border-transparent text-[#8E7B68] opacity-60 hover:opacity-100 hover:bg-[#EFE7D6]/60"
                        }`}
                      >
                        <BookmarkIcon size={15} filled={isPinned} />
                      </button>

                      <div className="h-12 w-9 shrink-0 overflow-hidden rounded-[4px] border border-[#C5A265]/45">
                        {renderBookThumb(card)}
                      </div>

                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-2">
                          <span className="truncate font-sans text-[14px] font-semibold text-[#2F231D]">
                            {card.name}
                          </span>
                          {compat.tier !== "native" && (
                            <span
                              title={compat.summary}
                              className="grimoire-stamp shrink-0 !text-[11px]"
                            >
                              {compat.badgeLabel}
                            </span>
                          )}
                        </div>
                        <div className="mt-0.5 flex flex-wrap items-center gap-1.5 text-[12px] text-[#6E5C4B]">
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
                        <span className="grimoire-stamp shrink-0 !text-[11.5px]">阅读中</span>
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
              <details className="mt-6 rounded-xl border border-[#C5A265]/35 bg-[#F4ECDC]/70 p-3 text-[12.5px]">
                <summary className="cursor-pointer select-none font-medium text-[#7A6347]">
                  已移除角色的旧档（{bookcaseData.orphanedSessions.length}）
                </summary>
                <div className="mt-2.5 space-y-2">
                  {bookcaseData.orphanedSessions.map((s) => {
                    const isConfirmingDel = confirmDeleteSessionId === s.id;
                    return (
                      <div
                        key={s.id}
                        className="grimoire-folio-pane flex items-center gap-2.5 rounded-lg px-3 py-2"
                      >
                        <button
                          type="button"
                          onClick={() => void onSelectSession(s.id)}
                          className="min-w-0 flex-1 text-left cursor-pointer"
                        >
                          <div className="truncate text-[13px] font-medium text-[#2F231D]">
                            {s.title}
                          </div>
                          <div className="text-[12px] text-[#7D6C5C]">共 {s.turnCount} 幕</div>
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
                              className="shrink-0 rounded-md bg-[#8E2D2D] px-2.5 py-1 text-[12px] font-medium text-[#FFF8EC] hover:bg-[#742222] cursor-pointer"
                            >
                              确认删
                            </button>
                            <button
                              type="button"
                              onClick={(e) => {
                                e.stopPropagation();
                                setConfirmDeleteSessionId(null);
                              }}
                              className="theater-shelf-pill shrink-0 !rounded-md !px-2.5 !py-1 text-[12px] cursor-pointer"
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
                            className="inline-flex shrink-0 items-center gap-1 rounded-md px-2 py-1 text-[12px] text-[#8E6F42] hover:text-[#8E2D2D] cursor-pointer"
                          >
                            <Trash2Icon size={13} />
                            <span>删除</span>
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
          className="theater-bookshelf-desk flex min-h-0 w-full md:w-[400px] lg:w-[450px] shrink-0 flex-col overflow-visible md:overflow-hidden"
        >
          {selectedCard && selectedEntry ? (
            <>
              {/* Open Book Frontispiece Header */}
              <div className="shrink-0 space-y-3.5 border-b border-[#C5A265]/30 p-4">
                <div className="flex items-start gap-3.5">
                  <div className="theater-book-volume is-static h-[102px] w-[76px] shrink-0 overflow-hidden">
                    {renderBookThumb(selectedCard)}
                  </div>
                  <div className="min-w-0 flex-1 space-y-1.5">
                    <div className="flex items-start justify-between gap-2">
                      <h3
                        style={{ fontFamily: "var(--font-display)" }}
                        className="text-[17px] font-semibold leading-snug text-[#2F231D] break-words"
                      >
                        {selectedCard.name}
                      </h3>
                      <button
                        type="button"
                        onClick={() => togglePinCard(selectedCard.id, selectedCard.name)}
                        title={isSelectedPinned ? "取消书签置顶" : "夹上书签置顶"}
                        aria-label={isSelectedPinned ? "取消书签置顶" : "夹上书签置顶"}
                        style={isSelectedPinned ? PINNED_BTN_STYLE : undefined}
                        className={`inline-flex h-[34px] w-[34px] shrink-0 items-center justify-center !rounded-lg !p-0 border transition-all cursor-pointer ${
                          isSelectedPinned ? "" : "theater-shelf-pill"
                        }`}
                      >
                        <BookmarkIcon size={16} filled={isSelectedPinned} />
                      </button>
                    </div>

                    <div className="flex flex-wrap items-center gap-x-1.5 gap-y-1 text-[12px] text-[#6E5C4B]">
                      <span>
                        {selectedCard.memoryScope === "companion_shared" ? "主伴侣" : "酒馆卡"}
                      </span>
                      <span>·</span>
                      <span>世界书 {selectedLorebookCount}</span>
                      <span>·</span>
                      <span>{selectedSessions.length} 卷存档</span>
                      {selectedBindingMeta && selectedBindingMeta.externalWbNames.length > 0 && (
                        <span
                          title={`绑卡外挂世界书：${selectedBindingMeta.externalWbNames.join("、")}`}
                          className={`rounded-full border px-2 py-0 text-[11.5px] font-medium ${assetBadgeToneClass(
                            "indigo",
                          )}`}
                        >
                          外挂书 {selectedBindingMeta.externalWbNames.length}
                        </span>
                      )}
                      {selectedBindingMeta?.boundPreset && (
                        <span
                          title={`本卡专属绑定预设：${selectedBindingMeta.boundPreset.name}（新开篇章自动应用）`}
                          className={`max-w-[170px] truncate rounded-full border px-2 py-0 text-[11.5px] font-medium ${assetBadgeToneClass(
                            "crimson",
                          )}`}
                        >
                          绑预设 · {selectedBindingMeta.boundPreset.name}
                        </span>
                      )}
                      {selectedCompat && selectedCompat.tier !== "native" && (
                        <span
                          title={selectedCompat.summary}
                          className="grimoire-stamp !text-[11px]"
                        >
                          {selectedCompat.badgeLabel}
                        </span>
                      )}
                    </div>

                    <div className="space-y-1">
                      {(selectedCard.summaryPreview || selectedCard.description) && (
                        <button
                          type="button"
                          onClick={() => {
                            theaterFoley.playClick("soft");
                            setBioModalCard(selectedCard);
                          }}
                          title="点击查看完整简介与作者备注"
                          className="group -mx-1.5 block w-[calc(100%+0.75rem)] rounded-md px-1.5 py-1 text-left transition-colors hover:bg-[#EFE7D6]/75 cursor-pointer"
                        >
                          <p className="line-clamp-2 text-[12.5px] leading-relaxed text-[#6F6256] group-hover:text-[#3A2B1F]">
                            {selectedCard.summaryPreview || selectedCard.description}
                          </p>
                        </button>
                      )}
                      <div className="flex flex-wrap items-center gap-1.5">
                        <button
                          type="button"
                          data-testid="catalog-view-card-bio-btn"
                          onClick={() => {
                            theaterFoley.playClick("soft");
                            setBioModalCard(selectedCard);
                          }}
                          title="查看完整角色设定、性格场景与作者备注"
                          className="inline-flex items-center gap-1 rounded-md border border-[#D4C09B]/85 bg-[#FFFDF8]/90 px-2 py-0.5 text-[11.5px] font-medium text-[#6C5234] transition-colors hover:border-[#B68E53] hover:bg-[#F5EBD7] cursor-pointer"
                        >
                          <BookOpenIcon size={12} />
                          <span>查看简介</span>
                        </button>
                      </div>
                    </div>

                    {(selectedCard.tags?.length ?? 0) > 0 && (
                      <div className="flex flex-wrap gap-1 pt-0.5">
                        {selectedCard.tags.slice(0, 6).map((tag) => {
                          const normalizedTag = tag.trim();
                          if (!normalizedTag) return null;
                          const isTagActive = activeTag === normalizedTag;
                          return (
                            <button
                              key={normalizedTag}
                              type="button"
                              aria-pressed={isTagActive}
                              title={
                                isTagActive
                                  ? `点击取消按 #${normalizedTag} 筛选`
                                  : `点击按 #${normalizedTag} 筛选书架`
                              }
                              onClick={() => {
                                theaterFoley.playClick("soft");
                                setActiveTag((prev) =>
                                  prev === normalizedTag ? null : normalizedTag,
                                );
                              }}
                              className={
                                isTagActive
                                  ? "theater-shelf-pill is-active rounded-full !px-2 !py-0.5 !text-[11px] cursor-pointer"
                                  : "grimoire-stamp !px-2 !text-[11px] opacity-85 transition-opacity hover:opacity-100 cursor-pointer"
                              }
                            >
                              #{normalizedTag}
                            </button>
                          );
                        })}
                      </div>
                    )}
                  </div>
                </div>

                {selectedCompat && selectedCompat.warnings.length > 0 && (
                  <div className="rounded-lg border border-[#C67B5C]/45 bg-[#FBF0EA] px-3 py-2 text-[12px] leading-snug text-[#7E3422]">
                    {selectedCompat.warnings[0]}
                  </div>
                )}

                {/* Action Hierarchy: Primary Row + Secondary Sleek Utility Strip */}
                <div className="space-y-2">
                  <div className="flex items-center gap-2">
                    <GrimoireButton
                      variant="seal"
                      size="sm"
                      className="flex-1"
                      onClick={() => void onCreateSessionForCard(selectedCard.id)}
                    >
                      <PlusIcon size={15} />
                      <span>新开一篇</span>
                    </GrimoireButton>

                    {selectedOpening &&
                      (selectedGreetingCount > 1 || selectedOpening.kind !== "narrative") && (
                        <GrimoireButton
                          variant="parchment"
                          size="sm"
                          onClick={() => {
                            theaterFoley.playClick("soft");
                            onOpenOpeningPicker(selectedCard);
                          }}
                          title="打开双栏开场白预览器挑选开场白"
                        >
                          <span>
                            开场白 {selectedGreetingIdx + 1}/{selectedGreetingCount}
                          </span>
                          <ChevronDownIcon size={14} />
                        </GrimoireButton>
                      )}
                  </div>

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

                  <div className="flex items-center gap-1.5">
                    {onImportJsonlForCard && (
                      <button
                        type="button"
                        disabled={importingJsonl}
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          jsonlTargetCardIdRef.current = selectedCard.id;
                          jsonlInputRef.current?.click();
                        }}
                        title="导入 SillyTavern / 酒馆 .jsonl 聊天存档为本角色卡的新篇章"
                        className="theater-shelf-pill inline-flex h-8 flex-1 items-center justify-center gap-1.5 !rounded-lg !px-2.5 !py-0 text-[12.5px] font-medium cursor-pointer disabled:opacity-50"
                      >
                        <UploadIcon size={14} />
                        <span>{importingJsonl ? "导入中…" : "导入存档"}</span>
                      </button>
                    )}

                    {selectedCard.id !== "companion.elaina" && (
                      <button
                        type="button"
                        disabled={updatingCover}
                        onClick={() => {
                          theaterFoley.playClick("soft");
                          coverTargetCardRef.current = selectedCard;
                          coverInputRef.current?.click();
                        }}
                        title="为该角色卡设置或更换 PNG/JPG/WebP 封面立绘"
                        className="theater-shelf-pill inline-flex h-8 flex-1 items-center justify-center gap-1.5 !rounded-lg !px-2.5 !py-0 text-[12.5px] font-medium cursor-pointer disabled:opacity-50"
                      >
                        <ImageIcon size={14} />
                        <span>
                          {updatingCover
                            ? "更换中…"
                            : selectedCard.avatarPath
                              ? "换封面"
                              : "补封面"}
                        </span>
                      </button>
                    )}

                    {canUseTts && (
                      <button
                        type="button"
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
                        className={`theater-shelf-pill inline-flex h-8 flex-1 items-center justify-center gap-1.5 !rounded-lg !px-2.5 !py-0 text-[12.5px] font-medium cursor-pointer ${
                          isEditingSelectedVoice ? "is-active" : ""
                        }`}
                      >
                        <MicIcon size={14} />
                        <span>声线</span>
                      </button>
                    )}

                    {selectedCard.id !== "companion.elaina" && (
                      <div ref={cardMenuRef} className="relative shrink-0">
                        <button
                          type="button"
                          aria-label="更多角色卡操作"
                          aria-expanded={cardMenuOpen}
                          title="更多角色卡操作"
                          onClick={(e) => {
                            e.stopPropagation();
                            theaterFoley.playClick("soft");
                            setCardMenuOpen((prev) => !prev);
                            setOpenSessionMenu(null);
                            setTagPopoverOpen(false);
                          }}
                          className={`theater-shelf-pill inline-flex h-8 w-8 items-center justify-center !rounded-lg !p-0 cursor-pointer ${
                            cardMenuOpen ? "is-active" : ""
                          }`}
                        >
                          <MoreHorizontalIcon size={15} />
                        </button>

                        {cardMenuOpen && (
                          <div className="theater-catalog-menu absolute right-0 top-full z-30 mt-1 w-[156px] p-1.5 text-[13px]">
                            <button
                              type="button"
                              onClick={(e) => {
                                e.stopPropagation();
                                theaterFoley.playClick("soft");
                                setCardMenuOpen(false);
                                setConfirmDeleteCardId(selectedCard.id);
                              }}
                              className="flex w-full items-center gap-2.5 rounded-lg px-2.5 py-1.5 text-left font-medium text-[#8E2D2D] hover:bg-[#EFE7D6]/80 transition-colors cursor-pointer"
                            >
                              <Trash2Icon size={14} />
                              <span>移卡</span>
                            </button>
                          </div>
                        )}
                      </div>
                    )}
                  </div>

                  {/* Clean Inline Card Delete Confirmation Bar */}
                  {selectedCard.id !== "companion.elaina" &&
                    confirmDeleteCardId === selectedCard.id && (
                      <div className="flex items-center justify-between gap-2 rounded-lg border border-[#C67B5C]/45 bg-[#FBF0EA] px-3 py-2 text-[12px] text-[#7E3422]">
                        <span className="truncate font-medium">
                          确认移除此角色卡？（旧档将保留）
                        </span>
                        <div className="flex shrink-0 items-center gap-1.5">
                          <button
                            type="button"
                            onClick={() => void onDeleteCard(selectedCard.id)}
                            className="rounded-md bg-[#8E2D2D] px-2.5 py-1 text-[12px] font-medium text-[#FFF8EC] hover:bg-[#742222] cursor-pointer"
                          >
                            确认移卡
                          </button>
                          <button
                            type="button"
                            onClick={() => setConfirmDeleteCardId(null)}
                            className="theater-shelf-pill !rounded-md !px-2.5 !py-1 text-[12px] cursor-pointer"
                          >
                            取消
                          </button>
                        </div>
                      </div>
                    )}
                </div>

                {/* Inline Voice Binding Editor */}
                {canUseTts && isEditingSelectedVoice && (
                  <div className="grimoire-folio-pane flex flex-col gap-2 rounded-xl p-3 text-[12.5px]">
                    <div className="flex items-center gap-2">
                      <Select
                        tone="auto"
                        size="sm"
                        aria-label="角色卡声线模式"
                        value={voiceDraftMode}
                        onChange={(val) =>
                          setVoiceDraftMode(val as "default" | "gpt-sovits-v5turbo")
                        }
                        className="flex-1"
                        options={[
                          { value: "default", label: "跟随当前伴侣主声擎" },
                          { value: "gpt-sovits-v5turbo", label: "GPT-SoVITS V5Turbo 专属音色" },
                        ]}
                      />
                      <Select
                        tone="auto"
                        size="sm"
                        aria-label="角色卡声线语种"
                        value={voiceDraftLang}
                        onChange={(val) => setVoiceDraftLang(val)}
                        className="w-auto min-w-[80px]"
                        options={[
                          { value: "ja", label: "日语" },
                          { value: "zh", label: "中文" },
                          { value: "en", label: "英文" },
                        ]}
                      />
                    </div>
                    {voiceDraftMode === "gpt-sovits-v5turbo" && (
                      <input
                        type="text"
                        value={voiceDraftModel}
                        onChange={(e) => setVoiceDraftModel(e.target.value)}
                        placeholder="模型权重名（如 Fran / Saya）"
                        className="grimoire-ledger-input !py-1.5 !text-[12.5px]"
                      />
                    )}
                    <input
                      type="text"
                      value={voiceDraftRefAudio}
                      onChange={(e) => setVoiceDraftRefAudio(e.target.value)}
                      placeholder="参考音频路径（Data/Theater/Voices/xxx.wav）"
                      className="grimoire-ledger-input !py-1.5 !text-[12.5px]"
                    />
                    <div className="mt-0.5 flex justify-end gap-2">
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

                {/* Active-Session Config (`本场配置`) & Per-Card Player Identity Quick Selector */}
                {(() => {
                  const showActiveSessionConfig = Boolean(
                    selectedEntry.isCurrentCard && activeSession,
                  );
                  const cardPersonaQuickRow = (
                    <div
                      data-testid="card-persona-quick-picker"
                      className={
                        showActiveSessionConfig
                          ? "space-y-1.5 border-t border-[#C5A265]/20 pt-2"
                          : "space-y-1.5"
                      }
                    >
                      <div className="flex flex-wrap items-center justify-between gap-1.5">
                        <div className="flex min-w-0 items-center gap-1.5">
                          <UsersIcon size={13} className="shrink-0 text-[#7D6C5C]" />
                          <span className="text-[12px] font-semibold text-[#6E5C4B]">
                            玩家身份
                          </span>
                          <span className="font-mono text-[11px] text-[#8E7B68]">
                            {"{{user}}"}
                          </span>
                        </div>
                        <div className="flex flex-wrap items-center gap-1">
                          {detectedCardNativeUser && (
                            <span
                              title={`检测到卡内自带主角设定：${detectedCardNativeUser.source}${
                                detectedCardNativeUser.detectedName
                                  ? ` · 主角「${detectedCardNativeUser.detectedName}」`
                                  : ""
                              }`}
                              className="grimoire-stamp brass shrink-0 !px-1.5 !py-0 !text-[11px]"
                            >
                              卡内自带
                              {detectedCardNativeUser.detectedName
                                ? ` · ${detectedCardNativeUser.detectedName}`
                                : ""}
                            </span>
                          )}
                          {hasCardPersonaBinding && (
                            <span
                              title={
                                selectedCardPersonaPref?.userNameOverride
                                  ? `已绑卡专属身份（称呼覆盖：${selectedCardPersonaPref.userNameOverride}），不修改全局默认人设`
                                  : "已仅绑定给本角色卡（新开篇章自动沿用，不修改全局默认人设）"
                              }
                              className="grimoire-stamp shrink-0 !px-1.5 !py-0 !text-[11px]"
                            >
                              已绑卡
                            </span>
                          )}
                        </div>
                      </div>
                      <div className="flex min-w-0 items-center gap-1.5">
                        <Select
                          tone="auto"
                          size="sm"
                          aria-label="切换本卡玩家身份"
                          data-testid="card-persona-select"
                          disabled={savingCardPersona}
                          value={selectedCardPersonaValue}
                          onChange={(val) => void handleChangeCardPersona(val)}
                          className="min-w-0 flex-1"
                          title="一键为本角色卡绑定专属玩家身份（仅作用于本卡，不修改全局默认人设；新开篇章自动沿用）"
                          options={cardPersonaOptions}
                        />
                        {(hasCardPersonaBinding || Boolean(selectedCardPersonaValue)) && (
                          <button
                            type="button"
                            disabled={savingCardPersona}
                            onClick={() => void handleChangeCardPersona("")}
                            title={
                              hasCardPersonaBinding
                                ? "清除本卡专属身份绑定，恢复跟随全局默认"
                                : "恢复跟随全局默认玩家身份"
                            }
                            className="theater-shelf-pill h-8 shrink-0 !rounded-lg !px-2.5 !py-0 text-[12px] font-medium cursor-pointer disabled:opacity-45"
                          >
                            {hasCardPersonaBinding ? "重置" : "默认"}
                          </button>
                        )}
                      </div>
                    </div>
                  );

                  if (!showActiveSessionConfig || !activeSession) {
                    return (
                      <div className="grimoire-folio-pane rounded-xl p-3 text-[12.5px]">
                        {cardPersonaQuickRow}
                      </div>
                    );
                  }

                  return (
                    <div className="grimoire-folio-pane space-y-2.5 rounded-xl p-3 text-[12.5px]">
                      {/* Calm Summary Row: Memory Scope + Collapsible Worldbook Toggle */}
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <div className="flex flex-wrap items-center gap-1.5">
                          <span className="text-[12px] font-semibold text-[#6E5C4B]">本场配置</span>
                          <button
                            type="button"
                            onClick={onToggleMemoryScope}
                            className={`grimoire-stamp shrink-0 !text-[11.5px] cursor-pointer ${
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
                              className={`grimoire-stamp shrink-0 !text-[11.5px] cursor-pointer ${
                                activeSession.flowbackOptIn ? "" : "brass"
                              }`}
                              title="是否允许本篇章剧情回流到主伴侣长期记忆"
                            >
                              {activeSession.flowbackOptIn ? "回流开" : "回流关"}
                            </button>
                          )}
                        </div>

                        {allWorldbooks.length > 0 && (
                          <button
                            type="button"
                            aria-expanded={wbPickerOpen}
                            onClick={() => {
                              theaterFoley.playClick("soft");
                              setWbPickerOpen((prev) => !prev);
                            }}
                            title="展开管理本场挂载的世界书"
                            className={`theater-shelf-pill inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-[12px] cursor-pointer ${
                              wbPickerOpen ? "is-active" : ""
                            }`}
                          >
                            <span className="tabular-nums">
                              世界书：已生效 {activeWorldbookCount} / {allWorldbooks.length}
                            </span>
                            <ChevronDownIcon
                              size={13}
                              className={`shrink-0 transition-transform duration-150 ${
                                wbPickerOpen ? "rotate-180" : ""
                              }`}
                            />
                          </button>
                        )}
                      </div>

                      {/* Preset Row */}
                      {allPresets.length > 0 &&
                        (() => {
                          const pinnedPid = activeSession.presetId ?? "";
                          const globalPreset = allPresets.find(
                            (p) => p.id === theaterSnapshot?.activePresetId,
                          );
                          const effectivePid =
                            pinnedPid || theaterSnapshot?.activePresetId || "";
                          const isGlobalDefault =
                            Boolean(effectivePid) &&
                            effectivePid === theaterSnapshot?.activePresetId;
                          const boundCardPresetId = activeCard
                            ? (cardPresetPrefs[activeCard.id] ?? "")
                            : "";
                          const isBoundToActiveCard =
                            Boolean(effectivePid) && effectivePid === boundCardPresetId;
                          return (
                            <div className="flex min-w-0 items-center gap-1.5">
                              <Select
                                tone="auto"
                                size="sm"
                                aria-label="切换本场叙事预设"
                                value={pinnedPid}
                                onChange={async (pid) => {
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
                                className="min-w-0 flex-1"
                                title="切换本场使用的叙事预设（选「跟随全局默认」可取消单场锁定）"
                                options={[
                                  {
                                    value: "",
                                    label: globalPreset
                                      ? `跟随全局默认（${globalPreset.name}）`
                                      : "跟随全局默认",
                                  },
                                  ...allPresets.map((p) => {
                                    const cls = classifyTheaterPreset(p, {
                                      cards,
                                      cardPresetPrefs,
                                      sessions,
                                      activePresetId: theaterSnapshot?.activePresetId,
                                    });
                                    const tagBits: string[] = [];
                                    if (p.id === boundCardPresetId) {
                                      tagBits.push("本卡专属");
                                    } else if (cls.cardBinding.isCardBound) {
                                      tagBits.push(cls.cardBinding.summaryLabel);
                                    }
                                    if (cls.effectiveScopeTag) tagBits.push(cls.effectiveScopeTag);
                                    if (cls.hasSpreset) tagBits.push("SPreset");
                                    if (cls.helperScriptCount > 0) tagBits.push("含脚本");
                                    const suffix =
                                      tagBits.length > 0 ? ` [${tagBits.slice(0, 2).join("·")}]` : "";
                                    return {
                                      value: p.id,
                                      label: `预设：${p.name}${suffix}`,
                                    };
                                  }),
                                ]}
                              />
                              {activeCard && effectivePid && (
                                <button
                                  type="button"
                                  onClick={async () => {
                                    try {
                                      await theaterApi.setCardPresetPref(
                                        activeCard.id,
                                        isBoundToActiveCard ? null : effectivePid,
                                      );
                                      await onRefreshCatalog();
                                      onShowNotice(
                                        isBoundToActiveCard
                                          ? `已取消「${activeCard.name}」的专属预设绑定`
                                          : `已将当前预设绑定为「${activeCard.name}」专属预设`,
                                      );
                                    } catch (err) {
                                      onShowNotice(`绑定角色预设失败：${String(err)}`);
                                    }
                                  }}
                                  title={
                                    isBoundToActiveCard
                                      ? "点击取消本卡专属预设绑定"
                                      : "将当前预设绑定给本角色卡（以后新开篇章自动使用）"
                                  }
                                  className={`h-8 shrink-0 !rounded-lg border !px-2.5 !py-0 text-[12px] font-medium cursor-pointer transition-colors ${
                                    isBoundToActiveCard
                                      ? assetBadgeToneClass("crimson")
                                      : "theater-shelf-pill"
                                  }`}
                                >
                                  {isBoundToActiveCard ? "已绑卡" : "绑卡"}
                                </button>
                              )}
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
                                className={`theater-shelf-pill h-8 shrink-0 !rounded-lg !px-2.5 !py-0 text-[12px] font-medium ${
                                  isGlobalDefault ? "opacity-55 cursor-default" : "cursor-pointer"
                                }`}
                              >
                                {isGlobalDefault ? "默认" : "设默认"}
                              </button>
                            </div>
                          );
                        })()}

                      {/* Per-Card Player Identity (`{{user}}`) Quick Selector */}
                      {cardPersonaQuickRow}

                      {/* Expandable Searchable Worldbook Checklist */}
                      {wbPickerOpen && allWorldbooks.length > 0 && (
                        <div className="space-y-2 border-t border-[#C5A265]/25 pt-2.5">
                          {allWorldbooks.length >= 5 && (
                            <div className="relative">
                              <SearchIcon
                                size={14}
                                className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-[#8E7B68]"
                              />
                              <input
                                type="text"
                                value={wbSearch}
                                onChange={(e) => setWbSearch(e.target.value)}
                                placeholder="筛选世界书名称…"
                                className="grimoire-ledger-input h-8 !w-full !rounded-lg !pl-8 !pr-7 !py-1 !text-[12.5px]"
                              />
                              {wbSearch && (
                                <button
                                  type="button"
                                  onClick={() => setWbSearch("")}
                                  aria-label="清空世界书筛选"
                                  className="absolute right-2 top-1/2 -translate-y-1/2 text-[#8E7B68] hover:text-[#2F231D] cursor-pointer"
                                >
                                  <XIcon size={13} />
                                </button>
                              )}
                            </div>
                          )}

                          <div className="theater-scroll max-h-[220px] space-y-1 overflow-y-auto pr-0.5">
                            {filteredWorldbookRows.map((row) => {
                              const {
                                wb,
                                isCardLinked,
                                isManuallyMounted,
                                lockedAuto,
                                shortTag,
                                tooltip,
                              } = row;
                              const badgeTone = wb.enabledGlobally
                                ? assetBadgeToneClass("emerald")
                                : isCardLinked
                                  ? assetBadgeToneClass("crimson")
                                  : isManuallyMounted
                                    ? assetBadgeToneClass("indigo")
                                    : "theater-shelf-pill";
                              return (
                                <div
                                  key={wb.id}
                                  title={tooltip}
                                  className="flex items-center justify-between gap-2 rounded-lg px-2 py-1.5 text-[12.5px] hover:bg-[#EFE7D6]/55 transition-colors"
                                >
                                  <div className="min-w-0 flex-1">
                                    <div className="flex items-center gap-1.5">
                                      <span className="truncate font-medium text-[#2F231D]">
                                        {wb.name}
                                      </span>
                                      {shortTag && (
                                        <span className="grimoire-stamp shrink-0 !px-1.5 !text-[11px]">
                                          {shortTag}
                                        </span>
                                      )}
                                    </div>
                                    <div className="text-[11.5px] text-[#7D6C5C] tabular-nums">
                                      {wb.entryCount ?? wb.entries?.length ?? 0} 条词条
                                    </div>
                                  </div>

                                  <button
                                    type="button"
                                    disabled={lockedAuto}
                                    title={tooltip}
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
                                    className={`inline-flex shrink-0 items-center gap-1 rounded-full border !px-2.5 !py-0.5 text-[12px] font-medium transition-colors ${badgeTone} ${
                                      lockedAuto ? "cursor-default" : "cursor-pointer"
                                    }`}
                                  >
                                    {wb.enabledGlobally ? (
                                      <span>全局常驻</span>
                                    ) : isCardLinked ? (
                                      <span>随卡绑定</span>
                                    ) : isManuallyMounted ? (
                                      <>
                                        <CheckIcon size={12} />
                                        <span>本场挂载</span>
                                      </>
                                    ) : (
                                      <>
                                        <PlusIcon size={12} />
                                        <span>挂载</span>
                                      </>
                                    )}
                                  </button>
                                </div>
                              );
                            })}
                            {filteredWorldbookRows.length === 0 && (
                              <div className="py-4 text-center text-[12px] text-[#8E7B68]">
                                没有匹配的世界书
                              </div>
                            )}
                          </div>
                        </div>
                      )}
                    </div>
                  );
                })()}
              </div>

              {/* Per-Card Conversations Header */}
              <div className="flex shrink-0 items-center justify-between gap-2 border-b border-[#C5A265]/25 px-4 py-2.5 text-[13px]">
                <div className="font-semibold text-[#2F231D]">
                  该角色的篇章存档{" "}
                  <span className="font-normal text-[#7D6C5C] tabular-nums">
                    ({selectedSessions.length})
                  </span>
                </div>
                <div className="flex items-center gap-1.5">
                  {selectedSessions.length >= 4 && !batchMode && (
                    <div className="relative">
                      <SearchIcon
                        size={13}
                        className="pointer-events-none absolute left-2 top-1/2 -translate-y-1/2 text-[#8E7B68]"
                      />
                      <input
                        type="text"
                        value={sessionFilter}
                        onChange={(e) => setSessionFilter(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === "Escape" && sessionFilter) {
                            e.preventDefault();
                            e.stopPropagation();
                            setSessionFilter("");
                          }
                        }}
                        placeholder="筛本卡存档…"
                        className="grimoire-ledger-input h-7 !w-[136px] !rounded-lg !pl-7 !pr-2 !py-0.5 !text-[12px]"
                      />
                    </div>
                  )}
                  {selectedSessions.length > 1 &&
                    (batchMode ? (
                      confirmBatchDelete ? (
                        <>
                          <button
                            type="button"
                            disabled={batchSelectedIds.length === 0 || batchDeleting}
                            onClick={() => void handleBatchDeleteSessions()}
                            className="rounded-md bg-[#8E2D2D] px-2.5 py-1 text-[12px] font-medium text-[#FFF8EC] disabled:opacity-40 cursor-pointer"
                          >
                            {batchDeleting
                              ? "清理中…"
                              : `确认删 (${batchSelectedIds.length})`}
                          </button>
                          <button
                            type="button"
                            disabled={batchDeleting}
                            onClick={() => setConfirmBatchDelete(false)}
                            className="theater-shelf-pill !rounded-md !px-2.5 !py-1 text-[12px] disabled:opacity-40 cursor-pointer"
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
                            className="rounded-md bg-[#8E2D2D] px-2.5 py-1 text-[12px] font-medium text-[#FFF8EC] disabled:opacity-40 cursor-pointer"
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
                            className="theater-shelf-pill !rounded-md !px-2.5 !py-1 text-[12px] cursor-pointer"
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
                          setOpenSessionMenu(null);
                        }}
                        className="theater-shelf-pill !rounded-md !px-2.5 !py-1 text-[12px] cursor-pointer"
                      >
                        批量管理
                      </button>
                    ))}
                </div>
              </div>

              {batchMode && confirmBatchDelete && batchSelectedIds.length > 0 && (
                <div className="flex shrink-0 items-center justify-between gap-2 border-b border-[#C67B5C]/45 bg-[#FBF0EA] px-4 py-2 text-[12px] text-[#7E3422]">
                  <span>
                    将永久删除已选 {batchSelectedIds.length} 卷存档，无法撤销
                    {batchIncludesActiveSession ? "（含当前正在阅读的篇章！）" : "。"}
                  </span>
                </div>
              )}

              {/* Per-Card Conversations Scroll List */}
              <div
                ref={deskSessionsScrollRef}
                onScroll={() => {
                  if (openSessionMenu) setOpenSessionMenu(null);
                }}
                className="theater-scroll flex-1 min-h-0 overflow-y-auto p-3.5 space-y-2.5"
              >
                {filteredDeskSessions.length === 0 ? (
                  <div className="py-12 text-center space-y-3">
                    <div className="text-[13px] text-[#8B7A68]">
                      {selectedSessions.length === 0
                        ? "这册角色卡尚无存档，点击下方开启第一篇旅程。"
                        : "没有匹配的篇章存档"}
                    </div>
                    {selectedSessions.length === 0 && (
                      <GrimoireButton
                        variant="seal"
                        size="sm"
                        onClick={() => void onCreateSessionForCard(selectedCard.id)}
                      >
                        <PlusIcon size={15} />
                        <span>开启第一篇</span>
                      </GrimoireButton>
                    )}
                  </div>
                ) : (
                  filteredDeskSessions.map((s) => {
                    const isCurrentSess = activeSession?.id === s.id;
                    const isConfirmingDel = confirmDeleteSessionId === s.id;
                    const isRenaming = renamingSessionId === s.id;
                    const isBatchChecked = batchSelectedIds.includes(s.id);
                    const isMenuOpen = openSessionMenuId === s.id;
                    const isWholeCardClickable = !isRenaming && !isConfirmingDel;

                    const handleCardActivate = () => {
                      if (!isWholeCardClickable) return;
                      if (batchMode) {
                        setBatchSelectedIds((prev) =>
                          prev.includes(s.id)
                            ? prev.filter((id) => id !== s.id)
                            : [...prev, s.id],
                        );
                        return;
                      }
                      void onSelectSession(s.id);
                    };

                    return (
                      <div
                        key={s.id}
                        role={isWholeCardClickable ? "button" : undefined}
                        tabIndex={isWholeCardClickable ? 0 : undefined}
                        onClick={handleCardActivate}
                        onKeyDown={(e) => {
                          if (!isWholeCardClickable || e.target !== e.currentTarget) return;
                          if (e.key === "Enter" || e.key === " ") {
                            e.preventDefault();
                            handleCardActivate();
                          }
                        }}
                        className={`theater-session-card group/sess relative !flex-col !items-stretch !gap-0 rounded-xl p-3 transition-all ${
                          isCurrentSess ? "is-active" : ""
                        } ${isWholeCardClickable ? "cursor-pointer" : ""} ${
                          isMenuOpen ? "z-20" : ""
                        }`}
                      >
                        {isRenaming ? (
                          <div
                            className="flex items-center gap-2"
                            onClick={(e) => e.stopPropagation()}
                          >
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
                              className="grimoire-ledger-input min-w-0 flex-1 !py-1.5 !text-[13px]"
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
                              className="theater-shelf-pill !rounded-md !px-2.5 !py-1 text-[12px] cursor-pointer"
                            >
                              取消
                            </button>
                          </div>
                        ) : (
                          <>
                            <div className="flex items-start gap-2.5">
                              {batchMode && (
                                <input
                                  type="checkbox"
                                  checked={isBatchChecked}
                                  onClick={(e) => e.stopPropagation()}
                                  onChange={(e) => {
                                    const checked = e.target.checked;
                                    setBatchSelectedIds((prev) =>
                                      checked
                                        ? [...prev, s.id]
                                        : prev.filter((id) => id !== s.id),
                                    );
                                  }}
                                  className="mt-1 h-4 w-4 shrink-0 cursor-pointer"
                                />
                              )}

                              <div className="min-w-0 flex-1">
                                <div className="flex flex-wrap items-center gap-2">
                                  <span className="text-[14px] font-semibold leading-snug text-[#2F231D] break-words">
                                    {s.title}
                                  </span>
                                  {isCurrentSess && (
                                    <span className="grimoire-stamp shrink-0 !text-[11px]">
                                      阅读中
                                    </span>
                                  )}
                                </div>

                                <div className="mt-1 flex flex-wrap items-center gap-1.5 text-[12px] text-[#7D6C5C]">
                                  <span>共 {s.turnCount} 幕</span>
                                  {s.updatedAt && (
                                    <>
                                      <span>·</span>
                                      <span>{formatRelativeTimeShort(s.updatedAt)}</span>
                                    </>
                                  )}
                                  {typeof s.greetingIndex === "number" && (
                                    <>
                                      <span>·</span>
                                      <span>开场白 {s.greetingIndex + 1}</span>
                                    </>
                                  )}
                                </div>
                              </div>

                              {/* Top-Right Hover Chevron + Single Overflow Menu Trigger */}
                              {!batchMode && !isConfirmingDel && (
                                <div
                                  className="relative flex shrink-0 items-center gap-1"
                                  onClick={(e) => e.stopPropagation()}
                                >
                                  <ChevronRightIcon
                                    size={16}
                                    className="pointer-events-none shrink-0 text-[#8E7B68] opacity-0 transition-all duration-150 group-hover/sess:translate-x-0.5 group-hover/sess:opacity-85"
                                  />
                                  <button
                                    type="button"
                                    data-session-menu-trigger={s.id}
                                    aria-label="存档更多操作"
                                    aria-expanded={isMenuOpen}
                                    title="重命名、导出或删除"
                                    onClick={(e) => {
                                      e.stopPropagation();
                                      theaterFoley.playClick("soft");
                                      toggleSessionMenu(s.id, e.currentTarget);
                                    }}
                                    className={`inline-flex h-7 w-7 items-center justify-center rounded-md text-[#7D6C5C] transition-colors cursor-pointer hover:bg-[#EFE7D6]/80 hover:text-[#2F231D] ${
                                      isMenuOpen
                                        ? "bg-[#EFE7D6]/80 text-[#2F231D] opacity-100"
                                        : "opacity-70 group-hover/sess:opacity-100"
                                    }`}
                                  >
                                    <MoreHorizontalIcon size={15} />
                                  </button>
                                </div>
                              )}
                            </div>

                            {s.openingPreview && (
                              <p
                                className={`mt-1.5 line-clamp-2 font-serif text-[12.5px] leading-relaxed text-[#7A6B5C] ${
                                  batchMode ? "pl-6" : ""
                                }`}
                              >
                                {s.openingPreview}
                              </p>
                            )}

                            {/* Clean Inline Delete Confirmation Strip */}
                            {!batchMode && isConfirmingDel && (
                              <div
                                className="mt-2.5 flex items-center justify-between gap-2 rounded-lg border border-[#C67B5C]/45 bg-[#FBF0EA] px-2.5 py-1.5 text-[12px] text-[#7E3422]"
                                onClick={(e) => e.stopPropagation()}
                              >
                                <span className="truncate font-medium">确认删除此篇存档？</span>
                                <div className="flex shrink-0 items-center gap-1.5">
                                  <button
                                    type="button"
                                    onClick={(e) => {
                                      e.stopPropagation();
                                      void onDeleteSession(s.id);
                                    }}
                                    className="rounded-md bg-[#8E2D2D] px-2.5 py-1 text-[12px] font-medium text-[#FFF8EC] hover:bg-[#742222] cursor-pointer"
                                  >
                                    确认删
                                  </button>
                                  <button
                                    type="button"
                                    onClick={(e) => {
                                      e.stopPropagation();
                                      setConfirmDeleteSessionId(null);
                                    }}
                                    className="theater-shelf-pill !rounded-md !px-2.5 !py-1 text-[12px] cursor-pointer"
                                  >
                                    取消
                                  </button>
                                </div>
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
            <div className="flex flex-1 items-center justify-center p-6 text-[13px] text-[#8E7B68]">
              从左侧书架选一册角色卡查看存档
            </div>
          )}
        </section>
      </div>

      {/* Unclipped Session Overflow Menu (rendered directly inside Catalog aside, outside .theater-scroll) */}
      {openSessionMenu && activeMenuSession && (
        <div
          ref={sessionMenuRef}
          style={{
            top: openSessionMenu.top,
            bottom: openSessionMenu.bottom,
            right: openSessionMenu.right,
          }}
          onClick={(e) => e.stopPropagation()}
          className="theater-catalog-menu absolute z-50 w-[196px] p-1.5 text-[13px]"
        >
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              theaterFoley.playClick("soft");
              setOpenSessionMenu(null);
              setConfirmDeleteSessionId(null);
              setRenamingSessionId(activeMenuSession.id);
              setRenameSessionDraft(activeMenuSession.title);
            }}
            className="flex w-full items-center gap-2.5 rounded-lg px-2.5 py-1.5 text-left text-[#2F231D] hover:bg-[#EFE7D6]/80 transition-colors cursor-pointer"
          >
            <PencilIcon size={14} />
            <span>重命名</span>
          </button>

          {(onExportSessionJsonl || onExportSessionLightNovel) && (
            <>
              <div className="my-1 border-t border-[#C5A265]/25" />
              {onExportSessionJsonl && (
                <button
                  type="button"
                  disabled={exportingKey !== null}
                  onClick={(e) => {
                    e.stopPropagation();
                    setOpenSessionMenu(null);
                    void handleExportJsonl(activeMenuSession.id);
                  }}
                  className="flex w-full items-center gap-2.5 rounded-lg px-2.5 py-1.5 text-left text-[#2F231D] hover:bg-[#EFE7D6]/80 transition-colors cursor-pointer disabled:opacity-50"
                >
                  <DownloadIcon size={14} />
                  <span>
                    {exportingKey === `${activeMenuSession.id}:jsonl`
                      ? "导出中…"
                      : "导出 .jsonl 存档"}
                  </span>
                </button>
              )}
              {onExportSessionLightNovel && (
                <>
                  <button
                    type="button"
                    disabled={exportingKey !== null}
                    onClick={(e) => {
                      e.stopPropagation();
                      setOpenSessionMenu(null);
                      void handleExportLightNovel(activeMenuSession.id, "markdown");
                    }}
                    className="flex w-full items-center gap-2.5 rounded-lg px-2.5 py-1.5 text-left text-[#2F231D] hover:bg-[#EFE7D6]/80 transition-colors cursor-pointer disabled:opacity-50"
                  >
                    <FileTextIcon size={14} />
                    <span>
                      {exportingKey === `${activeMenuSession.id}:markdown`
                        ? "导出中…"
                        : "导出 Markdown 轻小说"}
                    </span>
                  </button>
                  <button
                    type="button"
                    disabled={exportingKey !== null}
                    onClick={(e) => {
                      e.stopPropagation();
                      setOpenSessionMenu(null);
                      void handleExportLightNovel(activeMenuSession.id, "html");
                    }}
                    className="flex w-full items-center gap-2.5 rounded-lg px-2.5 py-1.5 text-left text-[#2F231D] hover:bg-[#EFE7D6]/80 transition-colors cursor-pointer disabled:opacity-50"
                  >
                    <BookOpenIcon size={14} />
                    <span>
                      {exportingKey === `${activeMenuSession.id}:html`
                        ? "导出中…"
                        : "导出典藏 HTML 轻小说"}
                    </span>
                  </button>
                </>
              )}
            </>
          )}

          <div className="my-1 border-t border-[#C5A265]/25" />
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              theaterFoley.playClick("soft");
              setOpenSessionMenu(null);
              setRenamingSessionId(null);
              setConfirmDeleteSessionId(activeMenuSession.id);
            }}
            className="flex w-full items-center gap-2.5 rounded-lg px-2.5 py-1.5 text-left font-medium text-[#8E2D2D] hover:bg-[#EFE7D6]/80 transition-colors cursor-pointer"
          >
            <Trash2Icon size={14} />
            <span>删除此篇存档</span>
          </button>
        </div>
      )}

      <TheaterCardBioModal
        card={bioModalCard}
        avatarSrc={
          bioModalCard
            ? (() => {
                const p = resolveCardThumbPath(bioModalCard);
                return p ? convertFileSrc(p) : null;
              })()
            : null
        }
        onClose={() => setBioModalCard(null)}
        onNotice={onShowNotice}
      />
    </aside>
  );
};
