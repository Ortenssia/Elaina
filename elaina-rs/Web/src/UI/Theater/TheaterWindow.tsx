import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { commandBus, type ModelCatalogSnapshot } from "../../Service/commandBus";
import { safeListen } from "../../Service/eventBus";
import {
  broadcastTheaterHostEvent,
  dispatchSessionPromptReady,
  purgeSandboxProxyCache,
} from "../../Service/theaterBridgeHost";
import { createMouthSignal } from "../../Service/mouthSignal";
import { filterEnabledProviderModels } from "../../Service/settings/modelCatalogState";
import {
  detectCardHasTavernFrontend,
  fileToBase64,
  findMatchingModelProfile,
  inferTheaterWeather,
  isSPresetOutputActive,
  isSPresetRequestActive,
  isTheaterNarratorSpeaker,
  resolveCardExpressionSprite,
  resolveTheaterRenderPipeline,
  THEATER_PERSONA_CARD_NATIVE_ID,
  theaterApi,
  type TheaterCharacterCard,
  type TheaterChronicleEntry,
  type TheaterCompactionSettings,
  type TheaterDrawingConfig,
  type TheaterGenerateCgOptions,
  type TheaterMemoryTable,
  type TheaterPersonaAnalyzerConfig,
  type TheaterPersonaDossierGroup,
  type TheaterPreset,
  type TheaterRenderMode,
  type TheaterSendTurnResponse,
  type TheaterSession,
  type TheaterSessionSummary,
  type TheaterStageBeat,
  type TheaterStateSnapshot,
  type TheaterStoryNode,
  type TheaterTurn,
  type TheaterTurnMetrics,
  type TheaterVoiceBinding,
  type TheaterWeatherKind,
} from "../../Service/theaterApi";
import { theaterPresetRuntimeHost } from "../../Service/theaterPresetRuntimeHost";
import type { CodexSection } from "./TheaterCodexView";
import {
  classifyCardOpenings,
  pickRecommendedDefaultGreetingIndex,
} from "./openingGreetings";
import { analyzeCardCompatibility } from "./cardCompatibility";
import { getActiveLocalGallerySandboxMap } from "./cardGallery";
import { theaterFoley } from "./theaterFoley";
import {
  convertStatDataToStatusBlocks,
  extractSessionEntityGlossTerms,
  extractTheaterNativeSparks,
  extractTheaterStatusBlocks,
  extractTheaterThinkingBlocks,
  type TheaterStatusBlock,
  type TheaterStatusDisplayPlacement,
  type TheaterStatusExtractMode,
  type TheaterWorldbookGlossTerm,
} from "./theaterRichText";
import { buildWidgetSeedContext } from "./TheaterHtmlWidget";
import {
  prepareTavernCompatPageContent,
  scriptProducesHtmlSkinWidget,
} from "./renderers/tavernCompatPipeline";
import type { TheaterStageSurfaceTheme } from "../../Sandbox/themeTokens";
import { useTheaterCardAccent } from "./hooks/useTheaterCardAccent";
import {
  parchmentWashForMood,
  restoreSavedPageIndex,
  saveTheaterReadingMemory,
  loadTheaterReadingMemory,
  upsertSessionSummaryLocal,
  type StagePageEntry,
} from "./theaterReadingHelpers";
import { TheaterQuillComposer } from "./TheaterQuillComposer";
import { TheaterBookmarkRail } from "./TheaterBookmarkRail";
import { TheaterTopBar } from "./TheaterTopBar";
import { TheaterLeftFolio } from "./TheaterLeftFolio";
import { TheaterChapterBar } from "./TheaterChapterBar";
import { TheaterComposerToolbar } from "./TheaterComposerToolbar";
import { TheaterStatusDockWing } from "./TheaterStatusDockWing";
import { TheaterManuscriptStage } from "./TheaterManuscriptStage";
import { TheaterReaderBar } from "./TheaterReaderBar";
import { TheaterStageOverlays } from "./TheaterStageOverlays";
import { useTheaterEventStream } from "./hooks/useTheaterEventStream";
import { useTheaterGalleryCache } from "./hooks/useTheaterGalleryCache";
import { useTheaterReader } from "./hooks/useTheaterReader";
import { useTheaterContextMenus } from "./hooks/useTheaterContextMenus";
import { useTheaterKeyboardShortcuts } from "./hooks/useTheaterKeyboardShortcuts";
import {
  extractPlainProseParagraphsFromGrimoireBeats,
  extractPlainProseParagraphsFromPreparedPage,
} from "./theaterReadingSegments";
import {
  TheaterSessionSearchBar,
  type TheaterChapterIndexEntry,
  type TheaterContextMenuState,
  type TheaterPendingDeleteChapter,
  type TheaterSearchMatch,
  type TheaterSelectionAnchor,
} from "./TheaterInteractionOverlays";
import {
  loadTheaterTypographyConfig,
  resolveTurnCostUsd,
  saveTheaterTypographyConfig,
  subscribeTheaterTypography,
  type TheaterTypographyConfig,
} from "./theaterTypography";
import "./TheaterFolio.css";

interface TheaterWarmModuleCache {
  snapshot: TheaterStateSnapshot | null;
  cards: TheaterCharacterCard[];
  sessions: TheaterSessionSummary[];
  activeSession: TheaterSession | null;
  fullCardsById: Map<string, TheaterCharacterCard>;
}

type TheaterSubPanelId =
  | "drawer"
  | "notes"
  | "gallery"
  | "codex"
  | "workshop"
  | "branchTree"
  | "presetTuning"
  | "shortcutHelp"
  | "wideStatus"
  | "chapterJump"
  | "openingPicker"
  | "cgStudio";

const theaterWarmCache: TheaterWarmModuleCache = {
  snapshot: null,
  cards: [],
  sessions: [],
  activeSession: null,
  fullCardsById: new Map(),
};

function mergeSlimCardsWithCache(incomingCards: TheaterCharacterCard[]): TheaterCharacterCard[] {
  return incomingCards.map((card) => {
    if (!card.isSummary) {
      theaterWarmCache.fullCardsById.set(card.id, card);
      return card;
    }
    const cachedFull = theaterWarmCache.fullCardsById.get(card.id);
    if (cachedFull) {
      return {
        ...cachedFull,
        name: card.name,
        characterVersion: card.characterVersion ?? cachedFull.characterVersion,
        tags: card.tags,
        avatarPath: card.avatarPath ?? cachedFull.avatarPath,
        memoryScope: card.memoryScope,
        linkedWorldbooks: card.linkedWorldbooks ?? cachedFull.linkedWorldbooks,
        lorebookCount: card.lorebookCount ?? cachedFull.lorebook.length,
        regexCount: card.regexCount ?? cachedFull.regexScripts?.length ?? 0,
        tavernHelperScriptCount:
          card.tavernHelperScriptCount ?? cachedFull.tavernHelperScripts?.length ?? 0,
        alternateGreetingCount:
          card.alternateGreetingCount ?? cachedFull.alternateGreetings?.length ?? 0,
        hasTavernFrontend: card.hasTavernFrontend ?? cachedFull.hasTavernFrontend,
        summaryPreview: card.summaryPreview ?? cachedFull.summaryPreview,
        isSummary: false,
      };
    }
    return card;
  });
}

export default function TheaterWindow() {
  const [theaterSnapshot, setTheaterSnapshot] = useState<TheaterStateSnapshot | null>(
    () => theaterWarmCache.snapshot,
  );
  const [cards, setCards] = useState<TheaterCharacterCard[]>(() => theaterWarmCache.cards);
  const [sessions, setSessions] = useState<TheaterSessionSummary[]>(
    () => theaterWarmCache.sessions,
  );
  const [activeSession, setActiveSession] = useState<TheaterSession | null>(
    () => theaterWarmCache.activeSession,
  );
  const cardsRef = useRef<TheaterCharacterCard[]>(theaterWarmCache.cards);
  cardsRef.current = cards;
  const fullCardInFlightRef = useRef<Map<string, Promise<TheaterCharacterCard | null>>>(new Map());
  const [streamingTurn, setStreamingTurn] = useState<TheaterTurn | null>(null);
  const [pendingUserPrompt, setPendingUserPrompt] = useState<string | null>(null);
  const [pendingNewPage, setPendingNewPage] = useState(false);
  const [restoreComposerDraft, setRestoreComposerDraft] = useState<{
    id: number;
    text: string;
    mode?: "replace_empty" | "replace" | "append";
  } | null>(null);
  const composerDraftSeqRef = useRef(0);
  const [composerFocusNonce, setComposerFocusNonce] = useState(0);
  const [selectionAnchor, setSelectionAnchor] = useState<TheaterSelectionAnchor | null>(null);
  const [contextMenu, setContextMenu] = useState<TheaterContextMenuState | null>(null);
  const [searchOpen, setSearchOpen] = useState(false);
  const [searchQuery, setSearchQuery] = useState("");
  const [searchMatchIdx, setSearchMatchIdx] = useState(0);
  const [shortcutsHelpOpen, setShortcutsHelpOpen] = useState(false);
  const [chapterJumpOpen, setChapterJumpOpen] = useState(false);
  const [isWindowMaximized, setIsWindowMaximized] = useState(false);
  const [pendingDeleteChapter, setPendingDeleteChapter] =
    useState<TheaterPendingDeleteChapter | null>(null);
  const [deletingChapter, setDeletingChapter] = useState(false);
  const [liveAtmosphere, setLiveAtmosphere] = useState<{
    lighting?: string | null;
    bgmMood?: string | null;
    weather?: TheaterWeatherKind;
  } | null>(null);

  const [drawerOpen, setDrawerOpen] = useState(false);
  const [backlogOpen, setBacklogOpen] = useState(false);
  const [notesOpen, setNotesOpen] = useState(false);
  const [notesTab, setNotesTab] = useState<"persona" | "chronicles" | "tables" | "analyzer">(
    "chronicles",
  );
  const [savingMemoryTables, setSavingMemoryTables] = useState(false);
  const [refreshingMemoryTables, setRefreshingMemoryTables] = useState(false);
  const [personaAnalyzerRunning, setPersonaAnalyzerRunning] = useState(false);
  const [personaAnalyzerSaving, setPersonaAnalyzerSaving] = useState(false);
  const [directorPopoverOpen, setDirectorPopoverOpen] = useState(false);
  const [guidedNote, setGuidedNote] = useState("");
  const [impersonating, setImpersonating] = useState(false);
  const [noteAuthorDraft, setNoteAuthorDraft] = useState("");
  const [noteDepthDraft, setNoteDepthDraft] = useState(4);
  const [noteRoleDraft, setNoteRoleDraft] = useState<"system" | "user" | "assistant">("system");
  const [noteSummaryDraft, setNoteSummaryDraft] = useState("");
  const [notePersonaDraft, setNotePersonaDraft] = useState<string>("");
  const [noteUserNameOverrideDraft, setNoteUserNameOverrideDraft] = useState<string>("");
  const [compactionDraft, setCompactionDraft] = useState<TheaterCompactionSettings>({
    pruneOldStatusBlocks: true,
    keepRecentStatusTurns: 2,
    keepRecentRawChapters: 6,
    archiveBatchSize: 10,
    summaryProvider: null,
    summaryModel: null,
    autoArchiveEnabled: false,
    autoConsolidateThreshold: 4,
    historyRagEnabled: true,
    customSummaryPrompt: null,
  });
  const [archivingBatch, setArchivingBatch] = useState(false);
  const [consolidatingChronicles, setConsolidatingChronicles] = useState(false);
  const [editingChronicleId, setEditingChronicleId] = useState<string | null>(null);
  const [editingChronicleTitle, setEditingChronicleTitle] = useState("");
  const [editingChronicleContent, setEditingChronicleContent] = useState("");
  const [savingNotes, setSavingNotes] = useState(false);
  const [summarizingSession, setSummarizingSession] = useState(false);
  const [codexOpen, setCodexOpen] = useState(false);
  const [workshopOpen, setWorkshopOpen] = useState(false);
  const workshopDirtyRef = useRef(false);
  const [codexInitialSection, setCodexInitialSection] = useState<CodexSection>("presets");
  const [codexInitialPresetSubTab, setCodexInitialPresetSubTab] = useState<
    "basic" | "tuning" | "spreset" | undefined
  >(undefined);
  const [codexInitialWorldbookSeed, setCodexInitialWorldbookSeed] = useState<{
    id: number;
    name: string;
    content: string;
  } | null>(null);
  const [codexInitialModelTarget, setCodexInitialModelTarget] = useState<{
    provider: string;
    model: string;
  } | null>(null);
  const [toolkitMenuOpen, setToolkitMenuOpen] = useState(false);
  const [typography, setTypography] = useState<TheaterTypographyConfig>(() =>
    loadTheaterTypographyConfig(),
  );

  // Sync persisted tactile foley profile & master volume into the acoustic engine live
  useEffect(() => {
    theaterFoley.setConfig({
      profile: typography.foleyProfile,
      volume: typography.foleyVolume,
    });
  }, [typography.foleyProfile, typography.foleyVolume]);
  const [runtimeConfig, setRuntimeConfig] = useState<
    Awaited<ReturnType<typeof commandBus.getRuntimeConfig>> | null
  >(null);
  const [modelCatalog, setModelCatalog] = useState<ModelCatalogSnapshot | null>(null);
  const [modelMenuOpen, setModelMenuOpen] = useState(false);
  const [viewMenuOpen, setViewMenuOpen] = useState(false);
  const [metricsPopoverOpen, setMetricsPopoverOpen] = useState(false);
  const [openingPickerState, setOpeningPickerState] = useState<{
    card: TheaterCharacterCard;
    mode: "switch_current" | "pick_for_new";
  } | null>(null);
  const [presetTuningOpen, setPresetTuningOpen] = useState(false);
  const [savingPresetTuning, setSavingPresetTuning] = useState(false);
  const [tavernStreamMode, setTavernStreamMode] = useState<boolean>(() => {
    try {
      return localStorage.getItem("elaina_theater_tavern_stream_mode") === "1";
    } catch {
      return false;
    }
  });
  const activeCardIdRef = useRef<string | null>(null);
  const [switchingGreeting, setSwitchingGreeting] = useState(false);
  const [sparksPopoverOpen, setSparksPopoverOpen] = useState(false);
  const [sparksStyleHint, setSparksStyleHint] = useState<string>("综合");
  const [generatingSparksKey, setGeneratingSparksKey] = useState<string | null>(null);
  const [expandingSparkIdx, setExpandingSparkIdx] = useState<number | null>(null);
  const [sparksCacheByKey, setSparksCacheByKey] = useState<
    Record<string, { sparks: string[]; modelUsed?: string }>
  >({});
  const sparksReqSeqRef = useRef<number>(0);
  const sparksInFlightRef = useRef<Set<string>>(new Set());
  const latestStageTurnIdRef = useRef<string | null>(null);
  const sparksCacheRef = useRef(sparksCacheByKey);
  sparksCacheRef.current = sparksCacheByKey;
  const [thinkingExpanded, setThinkingExpanded] = useState<boolean | null>(null);
  const [leftStatusExpanded, setLeftStatusExpanded] = useState(false);
  const [dossierViewOverride, setDossierViewOverride] = useState<"grimoire" | "card_html" | null>(
    null,
  );
  const setLeftDossierView = useCallback(
    (action: React.SetStateAction<"grimoire" | "card_html">) => {
      setDossierViewOverride((prev) =>
        typeof action === "function" ? action(prev ?? "grimoire") : action,
      );
    },
    [],
  );
  const [dockPanelTab, setDockPanelTab] = useState<"auto" | "ledger" | "grimoire" | "card_html">(
    "auto",
  );
  const [wideWidgetModalOpen, setWideWidgetModalOpen] = useState(false);
  const [cardStageThemes, setCardStageThemes] = useState<Record<string, TheaterStageSurfaceTheme>>(() => {
    try {
      const raw = localStorage.getItem("elaina_theater_card_stage_themes");
      if (raw) {
        const parsed = JSON.parse(raw);
        if (parsed && typeof parsed === "object") return parsed as Record<string, TheaterStageSurfaceTheme>;
      }
    } catch {
      // ignore storage errors
    }
    return {};
  });
  const [statusDockOpen, setStatusDockOpen] = useState<boolean>(() => {
    try {
      return localStorage.getItem("elaina_theater_status_dock_open") === "1";
    } catch {
      return false;
    }
  });
  const [tavernShowLeftFolio, setTavernShowLeftFolio] = useState<boolean>(() => {
    try {
      return localStorage.getItem("elaina_theater_tavern_show_left_folio") === "1";
    } catch {
      return false;
    }
  });
  const [composerCollapsed, setComposerCollapsed] = useState<boolean>(false);
  useEffect(() => {
    if (restoreComposerDraft) setComposerCollapsed(false);
  }, [restoreComposerDraft]);
  const [dockReloadCount, setDockReloadCount] = useState(0);
  const [presetHtmlSkinMode, setPresetHtmlSkinMode] = useState<"auto" | "show" | "hide">(() => {
    try {
      const saved = localStorage.getItem("elaina_theater_preset_html_skin_mode");
      if (saved === "show" || saved === "hide" || saved === "auto") return saved;
    } catch {
      // ignore storage errors
    }
    return "auto";
  });
  const [cgOverlayPath, setCgOverlayPath] = useState<string | null>(null);

  // Direct turn-by-turn book page navigation (null = pinned to latest page)
  const [viewingPageIndex, setViewingPageIndex] = useState<number | null>(null);
  const [beatIndex, setBeatIndex] = useState(0);
  const [beatRevealDone, setBeatRevealDone] = useState(true);
  const [revealNonce, setRevealNonce] = useState(0);
  const [autoPlay, setAutoPlay] = useState(false);
  const [voiceOn, setVoiceOn] = useState(true);
  const [foleyOn, setFoleyOn] = useState(true);
  const [audioPlaying, setAudioPlaying] = useState(false);

  const [sending, setSending] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [spresetPhase, setSpresetPhase] = useState<
    "idle" | "preparing" | "streaming_tool" | "finalizing"
  >("idle");
  const [cgGenerating, setCgGenerating] = useState(false);
  const [cgStudioOpen, setCgStudioOpen] = useState(false);
  const [cgDraftingPrompt, setCgDraftingPrompt] = useState(false);
  const [cgPromptDraft, setCgPromptDraft] = useState("");
  const [cgPromptTurnId, setCgPromptTurnId] = useState<string | null>(null);
  const [cgPromptUsedLlm, setCgPromptUsedLlm] = useState(false);
  const [savingDrawingCfg, setSavingDrawingCfg] = useState(false);
  const [drawingDraft, setDrawingDraft] = useState<TheaterDrawingConfig>({
    provider: null,
    model: null,
    size: "1536x1024",
    quality: "auto",
    stylePrefix: "",
    distillPromptWithLlm: true,
    useCardReference: true,
    autoBackdrop: false,
  });
  const [notice, setNotice] = useState<string | null>(null);
  const [dragOver, setDragOver] = useState(false);

  const [pageFlipMode, setPageFlipMode] = useState<"none" | "chapter" | "chapter-back" | "leaf">("none");

  // In-place manuscript editing ("润色")
  const [editingNodeId, setEditingNodeId] = useState<string | null>(null);
  const [editUserDraft, setEditUserDraft] = useState("");
  const [editProseDraft, setEditProseDraft] = useState("");
  const [savingEdit, setSavingEdit] = useState(false);

  const [editingVoiceCardId, setEditingVoiceCardId] = useState<string | null>(null);
  const [confirmDeleteSessionId, setConfirmDeleteSessionId] = useState<string | null>(null);
  const [confirmDeleteCardId, setConfirmDeleteCardId] = useState<string | null>(null);
  const [drawerSearch, setDrawerSearch] = useState("");
  const [expandedCardIds, setExpandedCardIds] = useState<Record<string, boolean>>({});
  const [renamingSessionId, setRenamingSessionId] = useState<string | null>(null);
  const [renameSessionDraft, setRenameSessionDraft] = useState("");
  const [voiceDraftMode, setVoiceDraftMode] = useState<"default" | "gpt-sovits-v5turbo">("default");
  const [voiceDraftModel, setVoiceDraftModel] = useState("");
  const [voiceDraftLang, setVoiceDraftLang] = useState("ja");
  const [voiceDraftRefAudio, setVoiceDraftRefAudio] = useState("");
  const [greetingSelections, setGreetingSelections] = useState<Record<string, number>>({});

  const audioRef = useRef<HTMLAudioElement | null>(null);
  const audioCtxRef = useRef<AudioContext | null>(null);
  const leaseTokenRef = useRef<number | null>(null);
  const prefetchCacheRef = useRef<Map<string, Promise<string | null>>>(new Map());
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const activeSessionIdRef = useRef<string | null>(null);
  const activePresetRef = useRef<TheaterPreset | null>(null);
  const mouthSignalRef = useRef(createMouthSignal(0));
  const lipSyncRafRef = useRef<number | null>(null);
  const manuscriptScrollRef = useRef<HTMLDivElement | null>(null);
  const manuscriptPointerDownRef = useRef<{ x: number; y: number } | null>(null);
  const editDirtyEscConfirmRef = useRef<number>(0);
  const isUserNearBottomRef = useRef(true);
  const lastKnownScrollTopRef = useRef(0);
  const wasLiveStreamingRef = useRef(false);
  const streamedTurnIdRef = useRef<string | null>(null);
  const sendingRef = useRef(false);
  const stoppingRef = useRef(false);
  activeSessionIdRef.current = activeSession?.id ?? null;
  const activeStreamTurnIdRef = useRef<string | null>(null);
  const recentWidgetSendAtRef = useRef<number>(0);
  const lastScrolledPageKeyRef = useRef<string>("");
  const lastScrolledBeatRef = useRef<number>(0);
  const pageFlipTimerRef = useRef<number | null>(null);
  const wheelAccumRef = useRef(0);
  const wheelResetTimerRef = useRef<number | null>(null);
  const lastWheelFlipAtRef = useRef(0);
  const lastInnerScrollAtRef = useRef(0);

  useEffect(() => {
    theaterFoley.setEnabled(foleyOn);
  }, [foleyOn]);

  useEffect(() => subscribeTheaterTypography(setTypography), []);

  const triggerPageFlip = useCallback(
    (mode: "chapter" | "chapter-back" | "leaf", withSound = true) => {
      if (withSound) {
        theaterFoley.playPageTurn(mode === "chapter-back" ? "back" : "forward");
      }
      if (pageFlipTimerRef.current !== null) {
        window.clearTimeout(pageFlipTimerRef.current);
      }
      setPageFlipMode("none");
      requestAnimationFrame(() => {
        setPageFlipMode(mode);
        pageFlipTimerRef.current = window.setTimeout(
          () => {
            setPageFlipMode("none");
            pageFlipTimerRef.current = null;
          },
          mode === "leaf" ? 240 : 340,
        );
      });
    },
    [],
  );

  useEffect(() => {
    const prevId = activeSessionIdRef.current;
    const nextId = activeSession?.id ?? null;
    activeSessionIdRef.current = nextId;
    if (prevId && nextId && prevId !== nextId) {
      prefetchCacheRef.current.clear();
    }
  }, [activeSession?.id]);

  const closeActiveAudioContext = useCallback(() => {
    const ctx = audioCtxRef.current;
    if (ctx) {
      audioCtxRef.current = null;
      if (ctx.state !== "closed") {
        void ctx.close().catch(() => {});
      }
    }
  }, []);

  const stopAudioAndLease = useCallback(() => {
    if (lipSyncRafRef.current !== null) {
      cancelAnimationFrame(lipSyncRafRef.current);
      lipSyncRafRef.current = null;
    }
    mouthSignalRef.current.reset();
    if (audioRef.current) {
      const activeAudio = audioRef.current;
      audioRef.current = null;
      activeAudio.onended = null;
      activeAudio.onpause = null;
      activeAudio.pause();
      if (typeof activeAudio.removeAttribute === "function") {
        activeAudio.removeAttribute("src");
      } else {
        activeAudio.src = "";
      }
      if (typeof activeAudio.load === "function") {
        activeAudio.load();
      }
    }
    closeActiveAudioContext();
    setAudioPlaying(false);
    const token = leaseTokenRef.current;
    if (token !== null) {
      leaseTokenRef.current = null;
      void theaterApi.releaseAudioLease(token).catch(() => {});
    }
  }, [closeActiveAudioContext]);

  useEffect(() => () => {
    stopAudioAndLease();
    prefetchCacheRef.current.clear();
    theaterFoley.dispose();
    if (pageFlipTimerRef.current !== null) window.clearTimeout(pageFlipTimerRef.current);
    if (wheelResetTimerRef.current !== null) window.clearTimeout(wheelResetTimerRef.current);
  }, [stopAudioAndLease]);

  const showNotice = useCallback((msg: string) => {
    setNotice(msg);
    window.setTimeout(() => {
      setNotice((prev) => (prev === msg ? null : prev));
    }, 3600);
  }, []);

  const applySlimSnapshot = useCallback((rawState: TheaterStateSnapshot) => {
    const mergedCards = mergeSlimCardsWithCache(rawState.cards ?? []);
    const mergedSnapshot: TheaterStateSnapshot = {
      ...rawState,
      cards: mergedCards,
    };
    theaterWarmCache.snapshot = mergedSnapshot;
    theaterWarmCache.cards = mergedCards;
    theaterWarmCache.sessions = rawState.sessions;
    setTheaterSnapshot(mergedSnapshot);
    setCards(mergedCards);
    setSessions(rawState.sessions);
    return mergedSnapshot;
  }, []);

  const ensureFullCard = useCallback(
    async (cardId: string, force = false): Promise<TheaterCharacterCard | null> => {
      if (!cardId) return null;
      if (!force) {
        const cached = theaterWarmCache.fullCardsById.get(cardId);
        if (cached && !cached.isSummary) return cached;
        const local = cardsRef.current.find((c) => c.id === cardId);
        if (local && !local.isSummary) {
          theaterWarmCache.fullCardsById.set(cardId, local);
          return local;
        }
      }
      const existingPromise = fullCardInFlightRef.current.get(cardId);
      if (existingPromise) return existingPromise;

      const req = theaterApi
        .getCard(cardId)
        .then((fullCard) => {
          const normalized: TheaterCharacterCard = { ...fullCard, isSummary: false };
          theaterWarmCache.fullCardsById.set(cardId, normalized);
          setCards((prev) => {
            const next = prev.map((c) => (c.id === cardId ? normalized : c));
            theaterWarmCache.cards = next;
            return next;
          });
          setTheaterSnapshot((prev) => {
            if (!prev) return prev;
            const nextSnap: TheaterStateSnapshot = {
              ...prev,
              cards: prev.cards.map((c) => (c.id === cardId ? normalized : c)),
            };
            theaterWarmCache.snapshot = nextSnap;
            return nextSnap;
          });
          return normalized;
        })
        .catch(() => {
          return cardsRef.current.find((c) => c.id === cardId) ?? null;
        })
        .finally(() => {
          fullCardInFlightRef.current.delete(cardId);
        });
      fullCardInFlightRef.current.set(cardId, req);
      return req;
    },
    [],
  );

  const loadState = useCallback(
    async (selectSessionId?: string) => {
      try {
        const readingMem = loadTheaterReadingMemory();
        const speculativeSessionId = selectSessionId ?? readingMem.lastSessionId ?? undefined;
        const speculativeCardId =
          readingMem.lastCardId ?? activeCardIdRef.current ?? theaterWarmCache.activeSession?.cardId ?? null;

        const [rawState, speculativeSession] = await Promise.all([
          theaterApi.getState({ slim: true, activeCardId: speculativeCardId }),
          speculativeSessionId
            ? theaterApi.getSession(speculativeSessionId).catch(() => null)
            : Promise.resolve(null),
        ]);
        const state = applySlimSnapshot(rawState);

        const rememberedExists =
          readingMem.lastSessionId &&
          state.sessions.some((s) => s.id === readingMem.lastSessionId)
            ? readingMem.lastSessionId
            : undefined;
        const mostRecentlyActive = [...state.sessions].sort((a, b) => {
          const dt = Date.parse(b.updatedAt || "") - Date.parse(a.updatedAt || "");
          if (Number.isFinite(dt) && dt !== 0) return dt;
          return b.turnCount - a.turnCount;
        })[0]?.id;
        const targetId =
          selectSessionId ?? rememberedExists ?? mostRecentlyActive ?? state.sessions[0]?.id;

        if (targetId) {
          const loaded =
            speculativeSession && speculativeSession.id === targetId
              ? speculativeSession
              : await theaterApi.getSession(targetId);
          theaterWarmCache.activeSession = loaded;
          setActiveSession(loaded);
          setStreamingTurn(null);
          setLiveAtmosphere(null);
          setViewingPageIndex(selectSessionId ? null : restoreSavedPageIndex(loaded));
          setBeatIndex(0);
          const matchedCard = state.cards.find((c) => c.id === loaded.cardId);
          if (matchedCard?.isSummary) {
            void ensureFullCard(loaded.cardId);
          }
        } else if (state.cards.length > 0) {
          const created = await theaterApi.createSession(state.cards[0].id);
          theaterWarmCache.activeSession = created;
          setActiveSession(created);
          setStreamingTurn(null);
          setLiveAtmosphere(null);
          setViewingPageIndex(null);
          setBeatIndex(0);
          const refreshed = await theaterApi.getState({
            slim: true,
            activeCardId: state.cards[0].id,
          });
          applySlimSnapshot(refreshed);
        }
      } catch (err) {
        showNotice(`冒险谭载入失败：${String(err)}`);
      }
    },
    [applySlimSnapshot, ensureFullCard, showNotice],
  );

  // Persist last opened session, card ID & reading page index so reopening returns seamlessly
  useEffect(() => {
    if (!activeSession?.id) return;
    theaterWarmCache.activeSession = activeSession;
    const sid = activeSession.id;
    const cid = activeSession.cardId ?? null;
    saveTheaterReadingMemory((prev) => ({
      lastSessionId: sid,
      lastCardId: cid,
      pageBySession: {
        ...prev.pageBySession,
        [sid]: viewingPageIndex,
      },
    }));
  }, [activeSession, viewingPageIndex]);

  // Auto-expand the active character card whenever the drawer opens
  useEffect(() => {
    if (!drawerOpen || !activeSession?.cardId) return;
    setExpandedCardIds((prev) => ({ ...prev, [activeSession.cardId]: true }));
  }, [drawerOpen, activeSession?.cardId]);

  const refreshTheaterCatalog = useCallback(async () => {
    const state = await theaterApi.getState({
      slim: true,
      activeCardId: activeCardIdRef.current,
    });
    // Clear cached non-active full cards so edits made in Workshop/Codex never serve stale entries;
    // the active card itself arrives fresh (`isSummary: false`) in this very `state` snapshot.
    theaterWarmCache.fullCardsById.clear();
    applySlimSnapshot(state);
  }, [applySlimSnapshot]);

  useEffect(() => {
    void loadState();
    Promise.all([
      commandBus.getRuntimeConfig().catch(() => null),
      commandBus.getModelCatalog().catch(() => null),
    ]).then(([cfg, cat]) => {
      if (cfg) setRuntimeConfig(cfg);
      if (cat) setModelCatalog(cat);
    });
  }, [loadState]);

  // Subscribe to incremental Theater StageBeat & async Backdrop events
  useTheaterEventStream({
    activeSessionIdRef,
    activePresetRef,
    sendingRef,
    activeStreamTurnIdRef,
    isUserNearBottomRef,
    triggerPageFlip,
    setViewingPageIndex,
    setBeatIndex,
    setSparksPopoverOpen,
    setThinkingExpanded,
    setStreamingTurn,
    setSpresetPhase,
    setLiveAtmosphere,
    setActiveSession,
    setPersonaAnalyzerRunning,
    showNotice,
  });

  // Listen to direct Tauri background event `theater-persona-analyzer-updated`
  useEffect(() => {
    if (
      typeof window === "undefined" ||
      !(window as unknown as Record<string, unknown>).__TAURI_INTERNALS__
    ) {
      return;
    }
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void safeListen<{
      sessionId?: string;
      status?: "running" | "done" | "error" | string;
      taskName?: string;
      error?: string;
    }>("theater-persona-analyzer-updated", (event) => {
      const payload = event.payload;
      if (!payload || typeof payload !== "object") return;
      if (payload.sessionId && payload.sessionId !== activeSessionIdRef.current) return;
      if (payload.status === "running") {
        setPersonaAnalyzerRunning(true);
      } else if (payload.status === "done") {
        setPersonaAnalyzerRunning(false);
        const sid = payload.sessionId || activeSessionIdRef.current;
        if (sid) {
          void theaterApi
            .getSession(sid)
            .then((fresh) => {
              if (activeSessionIdRef.current !== sid) return;
              setActiveSession(fresh);
            })
            .catch(() => {});
        }
      } else if (payload.status === "error") {
        setPersonaAnalyzerRunning(false);
        const detail = payload.error?.trim() ? `：${payload.error.trim()}` : "";
        showNotice(`动态人设后台分析未完成${detail}`);
      }
    })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => {});
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [showNotice]);

  const activeCard = useMemo(
    () => cards.find((c) => c.id === activeSession?.cardId) ?? cards[0] ?? null,
    [cards, activeSession?.cardId],
  );

  // Automatically hydrate activeCard whenever a session points at a slim summary card
  useEffect(() => {
    if (activeCard?.id && activeCard.isSummary) {
      void ensureFullCard(activeCard.id);
    }
  }, [activeCard?.id, activeCard?.isSummary, ensureFullCard]);

  // Collect active Worldbook primary keywords (merged with session entities below once `activeNodeStatData` resolves)
  const worldbookOnlyGlossTerms = useMemo<TheaterWorldbookGlossTerm[]>(() => {
    if (!typography.worldbookGlossEnabled) return [];
    const terms: TheaterWorldbookGlossTerm[] = [];
    const pushEntries = (
      wbName: string,
      entries: Array<{ name?: string; keys: string[]; content: string; enabled?: boolean }>,
    ) => {
      for (const e of entries) {
        if (e.enabled === false || !e.content.trim()) continue;
        const entryName =
          e.name && !/^lore_\d+$/.test(e.name.trim()) ? e.name.trim() : e.keys[0] || "世界书词条";
        for (const k of e.keys ?? []) {
          const t = k.trim();
          if (t.length >= 2 && !(t.startsWith("/") && t.lastIndexOf("/") > 0)) {
            terms.push({
              term: t,
              entryName,
              worldbookName: wbName,
              content: e.content.trim(),
              category: "worldbook",
            });
          }
        }
      }
    };
    if (activeCard?.lorebook?.length) {
      pushEntries(`${activeCard.name} · 内嵌世界书`, activeCard.lorebook);
    }
    const mountedIds = new Set(activeSession?.worldbookIds ?? []);
    for (const wb of theaterSnapshot?.worldbooks ?? []) {
      if (wb.enabledGlobally || mountedIds.has(wb.id)) {
        pushEntries(wb.name, wb.entries);
      }
    }
    return terms;
  }, [
    typography.worldbookGlossEnabled,
    activeCard,
    activeSession?.worldbookIds,
    theaterSnapshot?.worldbooks,
  ]);

  // Pair each stage turn with its preceding user prompt as a browsable folio page
  const stagePages = useMemo<StagePageEntry[]>(() => {
    if (!activeSession) return [];
    const pages: StagePageEntry[] = [];
    let pendingUserPrompt: string | null = null;
    for (const turn of activeSession.turns) {
      if (turn.role === "user") {
        pendingUserPrompt = turn.userInput?.trim() || null;
      } else if (turn.role === "stage" && turn.beats.length > 0) {
        pages.push({
          stageTurn: turn,
          userPrompt: pendingUserPrompt,
          pageNumber: pages.length + 1,
        });
        pendingUserPrompt = null;
      }
    }
    return pages;
  }, [activeSession]);

  const totalPages = stagePages.length;
  const isViewingHistory =
    viewingPageIndex !== null &&
    totalPages > 0 &&
    viewingPageIndex >= 0 &&
    viewingPageIndex < totalPages - 1;

  const activePageIndex = isViewingHistory
    ? viewingPageIndex
    : Math.max(0, totalPages - 1);

  const displayedStageTurn = useMemo(() => {
    if (!isViewingHistory && streamingTurn && streamingTurn.beats.length > 0) {
      return streamingTurn;
    }
    return stagePages[activePageIndex]?.stageTurn ?? null;
  }, [isViewingHistory, streamingTurn, stagePages, activePageIndex]);

  const displayedUserPrompt = useMemo(() => {
    if (!isViewingHistory && (sending || Boolean(streamingTurn)) && pendingUserPrompt !== null) {
      return pendingUserPrompt;
    }
    return stagePages[activePageIndex]?.userPrompt ?? null;
  }, [isViewingHistory, sending, streamingTurn, pendingUserPrompt, stagePages, activePageIndex]);

  const latestStageTurn = useMemo(() => {
    if (streamingTurn && streamingTurn.beats.length > 0) return streamingTurn;
    return stagePages[stagePages.length - 1]?.stageTurn ?? null;
  }, [streamingTurn, stagePages]);

  const latestStageTurnId = latestStageTurn?.id ?? null;
  latestStageTurnIdRef.current = latestStageTurnId;

  useEffect(() => {
    sparksReqSeqRef.current += 1;
    sparksInFlightRef.current.clear();
    setGeneratingSparksKey(null);
    setSparksStyleHint("综合");
    setSparksCacheByKey((prev) => {
      if (!latestStageTurnId) return Object.keys(prev).length > 0 ? {} : prev;
      const prefix = `${latestStageTurnId}::`;
      const next: Record<string, { sparks: string[]; modelUsed?: string }> = {};
      let kept = 0;
      for (const [k, v] of Object.entries(prev)) {
        if (k.startsWith(prefix)) {
          next[k] = v;
          kept += 1;
        }
      }
      return kept === Object.keys(prev).length ? prev : next;
    });
  }, [latestStageTurnId]);

  const activeSparksCacheKey = latestStageTurnId
    ? `${latestStageTurnId}::${sparksStyleHint}`
    : null;
  const generatingSparks = Boolean(
    activeSparksCacheKey && generatingSparksKey === activeSparksCacheKey,
  );

  const sparksSourceInfo = useMemo<{
    sparks: string[];
    source: "sidecar" | "native" | "saved" | "generic" | "empty";
    modelUsed: string | null;
  }>(() => {
    if (!latestStageTurn) return { sparks: [], source: "empty", modelUsed: null };
    const key = `${latestStageTurn.id}::${sparksStyleHint}`;
    const cached = sparksCacheByKey[key];
    if (cached && cached.sparks.length > 0) {
      return {
        sparks: cached.sparks,
        source: "sidecar",
        modelUsed: cached.modelUsed ?? null,
      };
    }
    if (sparksStyleHint !== "综合") {
      return { sparks: [], source: "empty", modelUsed: null };
    }
    const raw = latestStageTurn.beats.map((b) => b.displayText).join("\n");
    const nativeSparks = extractTheaterNativeSparks(raw);
    if (nativeSparks.length > 0) {
      return { sparks: nativeSparks, source: "native", modelUsed: null };
    }
    const saved = (latestStageTurn.suggestedActions ?? []).filter((s) => s.trim().length > 0);
    if (saved.length === 0) {
      return { sparks: [], source: "empty", modelUsed: null };
    }
    const genericFallbackSet = new Set([
      "继续追问细节",
      "轻轻回应她的情绪",
      "推进到下一个场景",
      "顺着刚才的话继续聊下去",
      "打量一下周围的环境",
      "先表达自己的来意",
    ]);
    const isGeneric = saved.every((item) => genericFallbackSet.has(item.trim()));
    return {
      sparks: saved,
      source: isGeneric ? "generic" : "saved",
      modelUsed: null,
    };
  }, [latestStageTurn, sparksStyleHint, sparksCacheByKey]);

  const effectiveSuggestedActions = sparksSourceInfo.sparks;

  // All story tree nodes (hydrated from backend or synthesized cleanly from active turns)
  const storyNodes = useMemo<TheaterStoryNode[]>(() => {
    if (activeSession?.storyNodes && activeSession.storyNodes.length > 0) {
      return activeSession.storyNodes;
    }
    return stagePages.map((p, idx) => ({
      id: p.stageTurn.id,
      parentId: idx > 0 ? stagePages[idx - 1].stageTurn.id : null,
      userInput: p.userPrompt,
      stageTurn: p.stageTurn,
      createdAt: p.stageTurn.createdAt,
    }));
  }, [activeSession?.storyNodes, stagePages]);

  const currentStoryNode = useMemo<TheaterStoryNode | null>(() => {
    const id = displayedStageTurn?.id;
    if (!id) return null;
    return storyNodes.find((n) => n.id === id) ?? null;
  }, [storyNodes, displayedStageTurn?.id]);

  const currentNodeSiblings = useMemo<TheaterStoryNode[]>(() => {
    if (!currentStoryNode) return [];
    const pid = currentStoryNode.parentId ?? null;
    return storyNodes.filter((n) => (n.parentId ?? null) === pid);
  }, [storyNodes, currentStoryNode]);

  const currentSiblingIdx = useMemo(() => {
    if (!currentStoryNode) return 0;
    return Math.max(0, currentNodeSiblings.findIndex((n) => n.id === currentStoryNode.id));
  }, [currentNodeSiblings, currentStoryNode]);

  // Exit inline edit & quick popovers cleanly when switching pages/sessions
  useEffect(() => {
    setEditingNodeId(null);
    setSparksPopoverOpen(false);
    setThinkingExpanded(null);
  }, [displayedStageTurn?.id, activeSession?.id]);

  const currentBeats = useMemo(
    () => displayedStageTurn?.beats ?? [],
    [displayedStageTurn?.beats],
  );
  const clampedBeatIndex = isViewingHistory
    ? Math.max(0, currentBeats.length - 1)
    : Math.min(beatIndex, Math.max(0, currentBeats.length - 1));
  const currentBeat: TheaterStageBeat | null = currentBeats[clampedBeatIndex] ?? null;
  const revealedBeats = useMemo(
    () => (isViewingHistory ? currentBeats : currentBeats.slice(0, clampedBeatIndex + 1)),
    [isViewingHistory, currentBeats, clampedBeatIndex],
  );

  const statusExtractMode: TheaterStatusExtractMode = typography.statusExtractMode ?? "auto";
  const statusDisplayPlacement: TheaterStatusDisplayPlacement =
    typography.statusDisplayPlacement ?? (typography.showLeftStatusPanel ? "smart" : "hidden");

  const activePreset = useMemo(() => {
    const pid = activeSession?.presetId ?? theaterSnapshot?.activePresetId;
    if (!pid) return null;
    return theaterSnapshot?.presets?.find((p) => p.id === pid) ?? null;
  }, [activeSession?.presetId, theaterSnapshot?.activePresetId, theaterSnapshot?.presets]);
  activePresetRef.current = activePreset;

  const isLiveStreamingTurn =
    !isViewingHistory &&
    Boolean(
      streamingTurn &&
        streamingTurn.beats.length > 0 &&
        displayedStageTurn?.id === streamingTurn.id,
    );

  const activeTurnRawSource = useMemo(
    () =>
      displayedStageTurn?.rawOutput ??
      displayedStageTurn?.beats.map((b) => b.displayText).join("\n\n") ??
      "",
    [displayedStageTurn?.rawOutput, displayedStageTurn?.beats],
  );

  const activeTurnDisplayText = useMemo(
    () => revealedBeats.map((b) => b.displayText).join("\n\n"),
    [revealedBeats],
  );

  const cardRenderModePref: TheaterRenderMode = activeCard
    ? (theaterSnapshot?.cardRenderModePrefs?.[activeCard.id] ?? "auto")
    : "auto";

  const autoDetectedTavernFrontend = useMemo(
    () =>
      detectCardHasTavernFrontend({
        card: activeCard,
        turnRawOutput: displayedStageTurn?.rawOutput,
        turnDisplayText: activeTurnDisplayText,
      }),
    [activeCard, displayedStageTurn?.rawOutput, activeTurnDisplayText],
  );

  const effectiveRenderPipeline = useMemo(
    () =>
      resolveTheaterRenderPipeline({
        preferredMode: cardRenderModePref,
        card: activeCard,
        turnRawOutput: displayedStageTurn?.rawOutput,
        turnDisplayText: activeTurnDisplayText,
      }),
    [cardRenderModePref, activeCard, displayedStageTurn?.rawOutput, activeTurnDisplayText],
  );

  const presetHasHtmlSkinRegexes = useMemo(
    () => (activePreset?.regexScripts ?? []).some((s) => scriptProducesHtmlSkinWidget(s)),
    [activePreset?.regexScripts],
  );

  const cardHasOwnFrontendRegexes = useMemo(
    () => (activeCard?.regexScripts ?? []).some((s) => scriptProducesHtmlSkinWidget(s)),
    [activeCard?.regexScripts],
  );

  // In `auto` mode, suppress preset-level HTML skin widgets (e.g. Meowssiah pink cards) whenever
  // the character card already ships its own frontend UI, preventing conflicting themes.
  const effectiveHidePresetHtmlSkins =
    presetHtmlSkinMode === "hide" ||
    (presetHtmlSkinMode === "auto" && cardHasOwnFrontendRegexes);

  const mergedDisplayRegexScripts = useMemo(
    () => [
      ...(theaterSnapshot?.regexScripts ?? []),
      ...(activePreset?.regexScripts ?? []),
      ...(activeCard?.regexScripts ?? []),
    ],
    [theaterSnapshot?.regexScripts, activePreset?.regexScripts, activeCard?.regexScripts],
  );

  const tavernDisplayRegexScripts = useMemo(() => {
    if (!effectiveHidePresetHtmlSkins) return mergedDisplayRegexScripts;
    const presetScripts = (activePreset?.regexScripts ?? []).map((s) =>
      scriptProducesHtmlSkinWidget(s) ? { ...s, replaceString: "" } : s,
    );
    return [
      ...(theaterSnapshot?.regexScripts ?? []),
      ...presetScripts,
      ...(activeCard?.regexScripts ?? []),
    ];
  }, [
    effectiveHidePresetHtmlSkins,
    mergedDisplayRegexScripts,
    theaterSnapshot?.regexScripts,
    activePreset?.regexScripts,
    activeCard?.regexScripts,
  ]);

  const activePersonaName = useMemo(() => {
    const customName = activeSession?.userNameOverride?.trim();
    if (customName) return customName;
    const pid = activeSession?.personaId;
    if (pid && pid !== THEATER_PERSONA_CARD_NATIVE_ID) {
      const found = theaterSnapshot?.personas?.find((p) => p.id === pid);
      if (found?.name?.trim()) return found.name.trim();
    }
    const defPid = theaterSnapshot?.defaultPersonaId;
    const defFound = theaterSnapshot?.personas?.find((p) => p.id === defPid);
    return defFound?.name?.trim() || theaterSnapshot?.personas?.[0]?.name?.trim() || "旅人";
  }, [
    activeSession?.userNameOverride,
    activeSession?.personaId,
    theaterSnapshot?.defaultPersonaId,
    theaterSnapshot?.personas,
  ]);

  const parsedRevealedBeats = useMemo(() => {
    if (effectiveRenderPipeline === "tavern_compat") {
      // TavernCompat mode skips Grimoire heuristic status-panel disassembly completely.
      return revealedBeats.map((beat) => {
        const split = extractTheaterThinkingBlocks(beat.displayText);
        return {
          beat,
          extracted: {
            prose: split.prose,
            statusBlocks: [],
            thinkingText: split.thinkingText,
          },
        };
      });
    }
    return revealedBeats.map((beat) => ({
      beat,
      extracted: extractTheaterStatusBlocks(
        beat.displayText,
        statusExtractMode,
        false,
        mergedDisplayRegexScripts,
        { userName: activePersonaName, charName: activeCard?.name },
      ),
    }));
  }, [
    effectiveRenderPipeline,
    revealedBeats,
    statusExtractMode,
    mergedDisplayRegexScripts,
    activePersonaName,
    activeCard?.name,
  ]);

  const extractedStatusBlocks = useMemo(() => {
    const blocks: TheaterStatusBlock[] = [];
    for (const item of parsedRevealedBeats) {
      for (const b of item.extracted.statusBlocks) {
        blocks.push(b);
      }
    }
    return blocks;
  }, [parsedRevealedBeats]);

  const isWaitingFirstStreamBeat =
    !isViewingHistory && sending && (!streamingTurn || streamingTurn.beats.length === 0);

  const effectiveThinkingText = useMemo(() => {
    const live =
      !isViewingHistory && streamingTurn?.thinkingText ? streamingTurn.thinkingText.trim() : "";
    if (live) return live;
    // While waiting for a brand-new or regenerating turn's first beat, `displayedStageTurn`
    // and `parsedRevealedBeats` still point to the previous page — never bleed old CoT across pages.
    if (isWaitingFirstStreamBeat) return "";
    const saved = displayedStageTurn?.thinkingText?.trim() ?? "";
    if (saved) return saved;
    const inlineParts = parsedRevealedBeats
      .map((item) => item.extracted.thinkingText?.trim() ?? "")
      .filter(Boolean);
    return inlineParts.length > 0 ? inlineParts.join("\n\n") : "";
  }, [
    isViewingHistory,
    isWaitingFirstStreamBeat,
    streamingTurn?.thinkingText,
    displayedStageTurn?.thinkingText,
    parsedRevealedBeats,
  ]);

  // Resolve active branch MVU `statData` snapshot (falling back to latest ancestor page with statData)
  const activeNodeStatData = useMemo<Record<string, unknown> | null>(() => {
    const direct = displayedStageTurn?.statData;
    if (direct && typeof direct === "object" && Object.keys(direct).length > 0) {
      return direct;
    }
    for (let i = activePageIndex; i >= 0; i--) {
      const sd = stagePages[i]?.stageTurn?.statData;
      if (sd && typeof sd === "object" && Object.keys(sd).length > 0) {
        return sd;
      }
    }
    return null;
  }, [displayedStageTurn?.statData, stagePages, activePageIndex]);

  const mvuStatusBlocks = useMemo<TheaterStatusBlock[]>(
    () => convertStatDataToStatusBlocks(activeNodeStatData),
    [activeNodeStatData],
  );

  // Merge session structured entities (Memory Tables items/locations/characters + MVU statData items/locations)
  // ahead of Worldbook keywords so tracked items & locations receive distinct category tinting + hover cards.
  const activeWorldbookGlossTerms = useMemo<TheaterWorldbookGlossTerm[]>(() => {
    if (!typography.worldbookGlossEnabled) return [];
    const sessionEntities = extractSessionEntityGlossTerms({
      memoryTables: activeSession?.memoryTables,
      statData: activeNodeStatData,
    });
    if (sessionEntities.length === 0) return worldbookOnlyGlossTerms;
    return [...sessionEntities, ...worldbookOnlyGlossTerms];
  }, [
    typography.worldbookGlossEnabled,
    activeSession?.memoryTables,
    activeNodeStatData,
    worldbookOnlyGlossTerms,
  ]);

  // Fallback to the most recent status block along the active timeline so the dossier
  // stays alive even on turns where the model didn't repeat a status block.
  // Memoized separately from live streaming tokens so streaming never rescans 50-500+ historical floors.
  const historicalFallbackStatusBlocks = useMemo<TheaterStatusBlock[]>(() => {
    if (effectiveRenderPipeline === "tavern_compat") return [];
    for (let i = activePageIndex; i >= 0; i--) {
      const turn = stagePages[i]?.stageTurn;
      if (!turn) continue;
      for (let b = turn.beats.length - 1; b >= 0; b--) {
        const res = extractTheaterStatusBlocks(turn.beats[b].displayText, statusExtractMode, false);
        if (res.statusBlocks.length > 0) return res.statusBlocks;
      }
    }
    return [];
  }, [effectiveRenderPipeline, stagePages, activePageIndex, statusExtractMode]);

  const frontispieceStatusBlocks = useMemo<TheaterStatusBlock[]>(() => {
    if (mvuStatusBlocks.length > 0) return mvuStatusBlocks;
    if (effectiveRenderPipeline === "tavern_compat") return [];
    if (extractedStatusBlocks.length > 0) return extractedStatusBlocks;
    return historicalFallbackStatusBlocks;
  }, [
    mvuStatusBlocks,
    effectiveRenderPipeline,
    extractedStatusBlocks,
    historicalFallbackStatusBlocks,
  ]);

  const activeFloorDepth = Math.max(0, totalPages - 1 - activePageIndex);

  const preparedActiveTavernPage = useMemo(() => {
    if (
      effectiveRenderPipeline !== "tavern_compat" ||
      isLiveStreamingTurn ||
      isWaitingFirstStreamBeat
    ) {
      return null;
    }
    return prepareTavernCompatPageContent({
      rawSource: activeTurnRawSource,
      scripts: tavernDisplayRegexScripts,
      statData: activeNodeStatData,
      charName: activeCard?.name,
      userName: activePersonaName,
      floorDepth: activeFloorDepth,
    });
  }, [
    effectiveRenderPipeline,
    isLiveStreamingTurn,
    isWaitingFirstStreamBeat,
    activeTurnRawSource,
    tavernDisplayRegexScripts,
    activeNodeStatData,
    activeCard?.name,
    activePersonaName,
    activeFloorDepth,
  ]);

  // Derive card HTML widgets directly from `preparedActiveTavernPage` to avoid running display regexes twice!
  const cardHtmlWidgets = useMemo(() => {
    if (!preparedActiveTavernPage) {
      return { statusWidgets: [], inlineWidgets: [] };
    }
    return {
      statusWidgets: preparedActiveTavernPage.statusWidgets,
      inlineWidgets: preparedActiveTavernPage.inlineWidgets,
    };
  }, [preparedActiveTavernPage]);

  const activeStageTheme: TheaterStageSurfaceTheme =
    (activeCard?.id ? cardStageThemes[activeCard.id] : undefined) ??
    (effectiveRenderPipeline === "tavern_compat" ? "adaptive" : "parchment");

  const { cardAccentPalette, isModernTavernSurface, isDarkResolvedSurface } = useTheaterCardAccent({
    activeCard,
    effectiveRenderPipeline,
    activeStageTheme,
    isLiveStreamingTurn,
    isWaitingFirstStreamBeat,
    inlineWidgets: cardHtmlWidgets.inlineWidgets,
    statusWidgets: cardHtmlWidgets.statusWidgets,
    activeTurnRawSource,
  });

  const handleSetCardStageTheme = useCallback(
    (nextTheme: TheaterStageSurfaceTheme) => {
      if (!activeCard?.id) return;
      theaterFoley.playClick("soft");
      setCardStageThemes((prev) => {
        const updated = { ...prev, [activeCard.id]: nextTheme };
        try {
          localStorage.setItem("elaina_theater_card_stage_themes", JSON.stringify(updated));
        } catch {
          // ignore storage errors
        }
        return updated;
      });
      const label =
        nextTheme === "adaptive"
          ? "自适应（随卡变色，零复古干扰）"
          : nextTheme === "nocturne"
            ? "暮夜墨卷（适配暗黑/游戏 HUD 卡）"
            : nextTheme === "vellum"
              ? "素白画纸（适配现代/二次元轻前端卡）"
              : "羊皮纸书卷（默认复古质感）";
      showNotice(`已为「${activeCard.name}」记住舞台底色：${label}`);
    },
    [activeCard?.id, activeCard?.name, showNotice],
  );

  const handleToggleStatusDock = useCallback(() => {
    theaterFoley.playDrawerRustle();
    setStatusDockOpen((prev) => {
      const next = !prev;
      try {
        localStorage.setItem("elaina_theater_status_dock_open", next ? "1" : "0");
      } catch {
        // ignore
      }
      return next;
    });
  }, []);

  const handleResetCardOverlays = useCallback(() => {
    setWideWidgetModalOpen(false);
    setCgOverlayPath(null);
    setOpeningPickerState(null);
  }, []);

  const {
    galleryOpen,
    setGalleryOpen,
    localGalleryScan,
    setLocalGalleryScan,
    loadingLocalGallery,
    galleryAutoCacheOn,
    setGalleryAutoCacheOn,
    galleryDownloadProgress,
    galleryDownloadCancelRef,
    lightboxState,
    setLightboxState,
    cardGalleryItems,
    cardGalleryCount,
    refreshLocalGallery,
    handleDownloadGalleryUrls,
  } = useTheaterGalleryCache({
    activeCard,
    activeSession,
    activeCardIdRef,
    onResetCardOverlays: handleResetCardOverlays,
    showNotice,
  });

  const closeAllSubPanels = useCallback(
    (except?: TheaterSubPanelId): boolean => {
      if (
        workshopOpen &&
        except !== "workshop" &&
        workshopDirtyRef.current &&
        !window.confirm("写卡工坊有尚未保存的修改，确定放弃修改并切换面板吗？")
      ) {
        return false;
      }
      if (except !== "workshop") {
        workshopDirtyRef.current = false;
        setWorkshopOpen(false);
      }
      if (except !== "drawer") setDrawerOpen(false);
      if (except !== "notes") setNotesOpen(false);
      if (except !== "gallery") setGalleryOpen(false);
      if (except !== "codex") setCodexOpen(false);
      if (except !== "branchTree") setBacklogOpen(false);
      if (except !== "presetTuning") setPresetTuningOpen(false);
      if (except !== "shortcutHelp") setShortcutsHelpOpen(false);
      if (except !== "wideStatus") setWideWidgetModalOpen(false);
      if (except !== "chapterJump") setChapterJumpOpen(false);
      if (except !== "openingPicker") setOpeningPickerState(null);
      if (except !== "cgStudio") setCgStudioOpen(false);
      setModelMenuOpen(false);
      setViewMenuOpen(false);
      setDirectorPopoverOpen(false);
      setSparksPopoverOpen(false);
      setToolkitMenuOpen(false);
      setMetricsPopoverOpen(false);
      setContextMenu(null);
      setSelectionAnchor(null);
      return true;
    },
    [workshopOpen, setGalleryOpen],
  );

  const widgetSeedContext = useMemo(
    () =>
      buildWidgetSeedContext({
        statData: activeNodeStatData,
        variables: activeSession?.variables,
        globalVars: theaterSnapshot?.globalVars,
        turns: activeSession?.turns ?? [],
        currentPageIndex: activePageIndex,
        personaName: activePersonaName,
        stageTheme: activeStageTheme,
        cardAccent: isModernTavernSurface ? cardAccentPalette : null,
        card: activeCard,
        worldbooks: theaterSnapshot?.worldbooks ?? [],
        activePreset,
        presets: theaterSnapshot?.presets ?? [],
        regexScripts: mergedDisplayRegexScripts,
        localGallery: localGalleryScan ? getActiveLocalGallerySandboxMap() : null,
      }),
    [
      activeNodeStatData,
      activeSession?.variables,
      theaterSnapshot?.globalVars,
      activeSession?.turns,
      activePageIndex,
      activePersonaName,
      activeStageTheme,
      isModernTavernSurface,
      cardAccentPalette,
      activeCard,
      theaterSnapshot?.worldbooks,
      activePreset,
      theaterSnapshot?.presets,
      mergedDisplayRegexScripts,
      localGalleryScan,
    ],
  );

  const currentPageOrdinal = totalPages > 0 ? activePageIndex + 1 : 0;

  const classifiedActiveOpenings = useMemo(() => {
    if (currentPageOrdinal > 1 && !openingPickerState) return [];
    return classifyCardOpenings(activeCard, mergedDisplayRegexScripts);
  }, [currentPageOrdinal, openingPickerState, activeCard, mergedDisplayRegexScripts]);

  activeCardIdRef.current = activeCard?.id ?? null;

  const currentOpeningGreetingIndex = useMemo(() => {
    if (classifiedActiveOpenings.length <= 1) {
      return classifiedActiveOpenings[0]?.index ?? 0;
    }
    const msg0 = widgetSeedContext.chatMessages[0];
    if (msg0 && typeof msg0.swipe_id === "number") return msg0.swipe_id;
    return classifiedActiveOpenings[0]?.index ?? 0;
  }, [classifiedActiveOpenings, widgetSeedContext.chatMessages]);

  const currentClassifiedOpening = useMemo(
    () =>
      classifiedActiveOpenings.find((o) => o.index === currentOpeningGreetingIndex) ??
      classifiedActiveOpenings[0] ??
      null,
    [classifiedActiveOpenings, currentOpeningGreetingIndex],
  );

  const handleSwitchOpeningGreeting = useCallback(
    async (targetIdx: number) => {
      if (!activeSession || sending || switchingGreeting) return;
      const target = classifiedActiveOpenings.find((g) => g.index === targetIdx);
      if (!target) return;
      setSwitchingGreeting(true);
      setOpeningPickerState(null);
      try {
        const res = await theaterApi.bridgeMessagesBatch(activeSession.id, [
          { op: "set", messageId: 0, swipeId: targetIdx },
        ]);
        if (res.session) {
          setActiveSession(res.session);
          setBeatIndex(0);
          setSessions((prev) => upsertSessionSummaryLocal(prev, res.session));
          theaterFoley.playPageTurn("forward");
          showNotice(
            `已切换至 #${target.ordinal}「${target.title}」（${target.badgeLabel}）`,
          );
        }
      } catch (err) {
        showNotice(`切换开场白失败：${String(err)}`);
      } finally {
        setSwitchingGreeting(false);
      }
    },
    [activeSession, sending, switchingGreeting, classifiedActiveOpenings, showNotice],
  );

  const handleUpdateWidgetStatData = useCallback(
    async (nextStat: Record<string, unknown>, merge: boolean) => {
      if (!activeSession?.id) return;
      try {
        const updated = await theaterApi.updateStatData(activeSession.id, nextStat, {
          nodeId: displayedStageTurn?.id ?? null,
          merge,
        });
        setActiveSession(updated);
      } catch (err) {
        setNotice(`状态变量写回失败：${String(err)}`);
      }
    },
    [activeSession?.id, displayedStageTurn?.id],
  );

  const totalFrontispieceStatusFields = useMemo(
    () => frontispieceStatusBlocks.reduce((acc, b) => acc + b.fields.length, 0),
    [frontispieceStatusBlocks],
  );
  useEffect(() => {
    setDossierViewOverride(null);
  }, [activeSession?.id, activeCard?.id, effectiveRenderPipeline]);

  const leftDossierView: "grimoire" | "card_html" =
    dossierViewOverride ??
    (effectiveRenderPipeline === "tavern_compat" && cardHtmlWidgets.statusWidgets.length > 0
      ? "card_html"
      : "grimoire");

  const hasStatusDossierContent =
    frontispieceStatusBlocks.length > 0 || cardHtmlWidgets.statusWidgets.length > 0;
  const hasMemoryLedgerContent = Boolean(
    activeSession?.memoryTableEnabled || (activeSession?.memoryTables?.length ?? 0) > 0,
  );
  const effectiveStatusDockOpen = statusDockOpen;
  const resolvedDockTab: "ledger" | "grimoire" | "card_html" = (() => {
    if (dockPanelTab === "card_html" && cardHtmlWidgets.statusWidgets.length > 0) {
      return "card_html";
    }
    if (dockPanelTab === "grimoire" && frontispieceStatusBlocks.length > 0) {
      return "grimoire";
    }
    if (dockPanelTab === "ledger") {
      return "ledger";
    }
    if (cardHtmlWidgets.statusWidgets.length > 0 && leftDossierView === "card_html") {
      return "card_html";
    }
    if (frontispieceStatusBlocks.length > 0) {
      return "grimoire";
    }
    if (cardHtmlWidgets.statusWidgets.length > 0) {
      return "card_html";
    }
    return "ledger";
  })();
  const dockedStatusIframeActive =
    effectiveStatusDockOpen &&
    !wideWidgetModalOpen &&
    resolvedDockTab === "card_html" &&
    cardHtmlWidgets.statusWidgets.length > 0;
  const showWideFooterStatusBar =
    hasStatusDossierContent &&
    statusDisplayPlacement !== "hidden" &&
    !(effectiveStatusDockOpen && resolvedDockTab !== "ledger");

  const effectiveProvider =
    activeSession?.providerOverride || runtimeConfig?.reason_primary?.provider || "";
  const effectiveModel =
    activeSession?.modelOverride || runtimeConfig?.reason_primary?.model || "";
  const isCustomModelOverride = Boolean(
    activeSession?.providerOverride || activeSession?.modelOverride,
  );
  const activeModelProfile = useMemo(
    () =>
      findMatchingModelProfile(
        theaterSnapshot?.modelProfiles,
        effectiveProvider,
        effectiveModel,
      ),
    [theaterSnapshot?.modelProfiles, effectiveProvider, effectiveModel],
  );

  const patchTypography = useCallback(
    (patch: Partial<TheaterTypographyConfig>) => {
      const next = { ...typography, ...patch };
      setTypography(next);
      saveTheaterTypographyConfig(next);
    },
    [typography],
  );

  // Refresh runtimeConfig & modelCatalog when opening the model switcher so any
  // selective `enabled_models` changes saved in Settings take effect immediately.
  useEffect(() => {
    if (!modelMenuOpen) return;
    void Promise.all([
      commandBus.getRuntimeConfig().catch(() => null),
      commandBus.getModelCatalog().catch(() => null),
    ]).then(([cfg, cat]) => {
      if (cfg) setRuntimeConfig(cfg);
      if (cat) setModelCatalog(cat);
    });
  }, [modelMenuOpen]);

  // Build available provider -> models list from RuntimeConfig + ModelCatalog (respecting `enabled_models` allowlist)
  const availableModelGroups = useMemo(() => {
    const groups: Array<{ provider: string; models: string[] }> = [];
    const providerKeys = Object.keys(runtimeConfig?.providers ?? {});
    const allKeys = new Set<string>(
      providerKeys.length > 0 ? providerKeys : Object.keys(modelCatalog?.providers ?? {}),
    );
    for (const prov of allKeys) {
      const provCfg = runtimeConfig?.providers?.[prov];
      const seen = new Set<string>();
      const keepActive: string[] = [];
      if (runtimeConfig?.reason_primary?.provider === prov && runtimeConfig.reason_primary.model) {
        keepActive.push(runtimeConfig.reason_primary.model);
      }
      if (runtimeConfig?.reason_backup?.provider === prov && runtimeConfig.reason_backup.model) {
        keepActive.push(runtimeConfig.reason_backup.model);
      }
      if (activeSession?.providerOverride === prov && activeSession.modelOverride) {
        keepActive.push(activeSession.modelOverride);
      }
      const catModels = filterEnabledProviderModels(
        modelCatalog?.providers?.[prov]?.models ?? [],
        provCfg,
        keepActive,
      );
      for (const m of catModels) {
        if (m.id?.trim()) seen.add(m.id.trim());
      }
      for (const id of provCfg?.enabled_models ?? []) {
        if (id?.trim()) seen.add(id.trim());
      }
      for (const id of keepActive) {
        if (id?.trim()) seen.add(id.trim());
      }
      if (seen.size > 0 || providerKeys.includes(prov)) {
        groups.push({ provider: prov, models: Array.from(seen) });
      }
    }
    return groups;
  }, [runtimeConfig, modelCatalog, activeSession?.providerOverride, activeSession?.modelOverride]);

  // Turn & cumulative session usage ledger
  const currentTurnMetrics: TheaterTurnMetrics | null = useMemo(() => {
    if (displayedStageTurn?.metrics) return displayedStageTurn.metrics;
    for (let i = stagePages.length - 1; i >= 0; i--) {
      if (stagePages[i]?.stageTurn.metrics) return stagePages[i].stageTurn.metrics ?? null;
    }
    return null;
  }, [displayedStageTurn?.metrics, stagePages]);

  const currentTurnModelProfile = useMemo(
    () =>
      currentTurnMetrics
        ? findMatchingModelProfile(
            theaterSnapshot?.modelProfiles,
            currentTurnMetrics.provider,
            currentTurnMetrics.model,
          )
        : activeModelProfile,
    [theaterSnapshot?.modelProfiles, currentTurnMetrics, activeModelProfile],
  );

  const sessionLedgerTotals = useMemo(() => {
    let turns = 0;
    let promptTokens = 0;
    let completionTokens = 0;
    let cachedTokens = 0;
    let totalCostUsd = 0;
    let hasKnownCost = false;
    for (const page of stagePages) {
      const m = page.stageTurn.metrics;
      if (!m) continue;
      turns += 1;
      promptTokens += m.promptTokens;
      completionTokens += m.completionTokens;
      cachedTokens += m.cachedTokens;
      const prof = findMatchingModelProfile(
        theaterSnapshot?.modelProfiles,
        m.provider,
        m.model,
      );
      const c = resolveTurnCostUsd(m, typography, prof);
      if (c !== null) {
        totalCostUsd += c;
        hasKnownCost = true;
      }
    }
    return {
      turns,
      promptTokens,
      completionTokens,
      cachedTokens,
      cacheRatio: promptTokens > 0 ? cachedTokens / promptTokens : 0,
      totalCostUsd: hasKnownCost ? totalCostUsd : null,
    };
  }, [stagePages, typography, theaterSnapshot?.modelProfiles]);

  const handleSelectSessionModel = useCallback(
    async (providerOverride: string | null, modelOverride: string | null) => {
      if (!activeSession) return;
      try {
        theaterFoley.playClick("soft");
        const updated = await theaterApi.updateSettings(activeSession.id, {
          providerOverride,
          modelOverride,
        });
        setActiveSession(updated);
        setModelMenuOpen(false);
        await refreshTheaterCatalog();
        showNotice(
          modelOverride
            ? `本篇已切换至 ${modelOverride}`
            : "本篇已恢复跟随全局主推理模型",
        );
      } catch (err) {
        showNotice(`切换模型失败：${String(err)}`);
      }
    },
    [activeSession, refreshTheaterCatalog, showNotice],
  );

  sendingRef.current = sending;

  const handleSetCardRenderMode = useCallback(
    async (nextMode: TheaterRenderMode) => {
      if (!activeCard?.id) return;
      const cardId = activeCard.id;
      theaterFoley.playClick("soft");
      setTheaterSnapshot((prev) => {
        if (!prev) return prev;
        const nextPrefs = { ...(prev.cardRenderModePrefs ?? {}) };
        if (nextMode === "auto") {
          delete nextPrefs[cardId];
        } else {
          nextPrefs[cardId] = nextMode;
        }
        return { ...prev, cardRenderModePrefs: nextPrefs };
      });
      try {
        const res = await theaterApi.setCardRenderMode(cardId, nextMode);
        setTheaterSnapshot((prev) =>
          prev ? { ...prev, cardRenderModePrefs: res.cardRenderModePrefs } : prev,
        );
        showNotice(
          nextMode === "grimoire"
            ? "已为当前角色卡切换为「书卷视图」（纯羊皮纸排版，零沙盒开销）"
            : nextMode === "tavern_compat"
              ? "已为当前角色卡切换为「酒馆原版」兼容渲染"
              : `已恢复自动识别（当前：${autoDetectedTavernFrontend ? "酒馆原版" : "书卷视图"}）`,
        );
      } catch (err) {
        showNotice(`切换渲染视图失败：${String(err)}`);
        void refreshTheaterCatalog();
      }
    },
    [activeCard?.id, autoDetectedTavernFrontend, refreshTheaterCatalog, showNotice],
  );
  const currentBeatProse =
    parsedRevealedBeats[parsedRevealedBeats.length - 1]?.extracted.prose ?? "";

  // Flush debounced Theater catalog writes & purge elaina-sandbox proxy LRU cache
  // when Theater backgrounds (`visibilitychange`) or unmounts (desktop close / mobile OS pause).
  useEffect(() => {
    const onVisibility = () => {
      if (document.visibilityState === "hidden") {
        void theaterApi.flushCatalog().catch(() => {});
        void purgeSandboxProxyCache();
      }
    };
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      document.removeEventListener("visibilitychange", onVisibility);
      if (sendingRef.current && activeSessionIdRef.current) {
        void theaterApi.cancelTurn(activeSessionIdRef.current).catch(() => {});
      }
      void theaterApi.flushCatalog().catch(() => {});
      void purgeSandboxProxyCache();
      theaterPresetRuntimeHost.dispose();
    };
  }, []);

  useEffect(() => {
    if (
      isViewingHistory ||
      !currentBeat ||
      currentBeatProse.length === 0 ||
      (effectiveRenderPipeline === "tavern_compat" && !isLiveStreamingTurn)
    ) {
      setBeatRevealDone(true);
    } else if (
      !isLiveStreamingTurn &&
      !(displayedStageTurn?.id && streamedTurnIdRef.current === displayedStageTurn.id)
    ) {
      setBeatRevealDone(false);
    }
  }, [
    isViewingHistory,
    currentBeat?.sequence,
    displayedStageTurn?.id,
    isLiveStreamingTurn,
    effectiveRenderPipeline,
    currentBeatProse.length,
  ]);

  useLayoutEffect(() => {
    const el = manuscriptScrollRef.current;
    if (!el) return;
    const pageKey = `${activeSession?.id ?? ""}:${isViewingHistory ? "H" : "L"}:${activePageIndex}:${displayedStageTurn?.id ?? ""}`;

    if (isLiveStreamingTurn) {
      wasLiveStreamingRef.current = true;
      streamedTurnIdRef.current = displayedStageTurn?.id ?? null;
      lastScrolledPageKeyRef.current = pageKey;
      lastScrolledBeatRef.current = clampedBeatIndex;
      if (isUserNearBottomRef.current) {
        el.scrollTop = el.scrollHeight;
        lastKnownScrollTopRef.current = el.scrollTop;
      }
      return;
    }

    // Synchronously preserve reader's exact scroll position when live streaming hands off
    // to the persisted turn (before browser paint so there is zero flash or jump to top).
    if (wasLiveStreamingRef.current && !isViewingHistory) {
      wasLiveStreamingRef.current = false;
      lastScrolledPageKeyRef.current = pageKey;
      lastScrolledBeatRef.current = clampedBeatIndex;
      if (isUserNearBottomRef.current) {
        el.scrollTop = el.scrollHeight;
        lastKnownScrollTopRef.current = el.scrollTop;
        requestAnimationFrame(() => {
          const node = manuscriptScrollRef.current;
          if (node && isUserNearBottomRef.current) {
            node.scrollTop = node.scrollHeight;
            lastKnownScrollTopRef.current = node.scrollTop;
          }
        });
      } else {
        el.scrollTop = lastKnownScrollTopRef.current;
      }
      return;
    }
    wasLiveStreamingRef.current = false;

    const pageChanged = lastScrolledPageKeyRef.current !== pageKey;
    const beatChanged = lastScrolledBeatRef.current !== clampedBeatIndex;
    lastScrolledPageKeyRef.current = pageKey;
    lastScrolledBeatRef.current = clampedBeatIndex;

    const justFinishedThisStream =
      !isViewingHistory &&
      Boolean(displayedStageTurn?.id && displayedStageTurn.id === streamedTurnIdRef.current);

    if (pageChanged && !justFinishedThisStream && (isViewingHistory || clampedBeatIndex === 0)) {
      el.scrollTop = 0;
      lastKnownScrollTopRef.current = 0;
      isUserNearBottomRef.current = true;
    } else if (!isViewingHistory && beatChanged && clampedBeatIndex > 0) {
      el.scrollTo({ top: el.scrollHeight, behavior: "smooth" });
    }
  }, [
    activeSession?.id,
    isViewingHistory,
    activePageIndex,
    clampedBeatIndex,
    displayedStageTurn?.id,
    currentBeat?.sequence,
    isLiveStreamingTurn,
    currentBeatProse.length,
  ]);

  const flipToPreviousPage = useCallback(() => {
    if (totalPages <= 1 || activePageIndex <= 0) return;
    stopAudioAndLease();
    setViewingPageIndex(activePageIndex - 1);
    triggerPageFlip("chapter-back", true);
  }, [totalPages, activePageIndex, stopAudioAndLease, triggerPageFlip]);

  const flipToNextPage = useCallback(() => {
    if (totalPages <= 1 || activePageIndex >= totalPages - 1) return;
    const nextIdx = activePageIndex + 1;
    setViewingPageIndex(nextIdx >= totalPages - 1 ? null : nextIdx);
    setBeatIndex(0);
    triggerPageFlip("chapter", true);
  }, [totalPages, activePageIndex, triggerPageFlip]);

  const jumpToPage = useCallback(
    (targetIdx: number) => {
      if (totalPages <= 1 || targetIdx < 0 || targetIdx >= totalPages) return;
      if (targetIdx === activePageIndex) return;
      const goingBack = targetIdx < activePageIndex;
      if (goingBack) stopAudioAndLease();
      setViewingPageIndex(targetIdx >= totalPages - 1 ? null : targetIdx);
      setBeatIndex(0);
      triggerPageFlip(goingBack ? "chapter-back" : "chapter", true);
    },
    [totalPages, activePageIndex, stopAudioAndLease, triggerPageFlip],
  );

  const handleManuscriptWheel = useCallback(
    (e: React.WheelEvent<HTMLDivElement>) => {
      if (totalPages <= 1 || sending) return;
      const el = manuscriptScrollRef.current;
      if (!el) return;

      const now = performance.now();

      // Deliberate Alt + Wheel shortcut always flips pages cleanly without fighting reading scroll.
      if (e.altKey) {
        if (Math.abs(e.deltaY) < 30 || now - lastWheelFlipAtRef.current < 420) return;
        if (e.deltaY < 0 && activePageIndex > 0) {
          e.preventDefault();
          lastWheelFlipAtRef.current = now;
          flipToPreviousPage();
        } else if (e.deltaY > 0 && activePageIndex < totalPages - 1) {
          e.preventDefault();
          lastWheelFlipAtRef.current = now;
          flipToNextPage();
        }
        return;
      }

      // By default, bare wheel scrolling never flips pages so long-text reading never misfires.
      if (!typography.wheelPageFlip) return;

      const atTop = el.scrollTop <= 2;
      const atBottom = el.scrollTop + el.clientHeight >= el.scrollHeight - 2;
      const wantsPrev = e.deltaY < 0 && atTop && activePageIndex > 0;
      const wantsNext = e.deltaY > 0 && atBottom && activePageIndex < totalPages - 1;

      if (!wantsPrev && !wantsNext) {
        wheelAccumRef.current = 0;
        lastInnerScrollAtRef.current = now;
        return;
      }

      // Edge-dwell lock: ignore residual momentum immediately after reaching the top/bottom edge.
      if (now - lastInnerScrollAtRef.current < 500 || now - lastWheelFlipAtRef.current < 850) {
        wheelAccumRef.current = 0;
        return;
      }

      // Reset accumulator if wheel direction flips
      if (
        (wheelAccumRef.current > 0 && e.deltaY < 0) ||
        (wheelAccumRef.current < 0 && e.deltaY > 0)
      ) {
        wheelAccumRef.current = 0;
      }

      wheelAccumRef.current += e.deltaY;
      if (wheelResetTimerRef.current !== null) {
        window.clearTimeout(wheelResetTimerRef.current);
      }
      wheelResetTimerRef.current = window.setTimeout(() => {
        wheelAccumRef.current = 0;
        wheelResetTimerRef.current = null;
      }, 320);

      if (wheelAccumRef.current <= -360 && wantsPrev) {
        wheelAccumRef.current = 0;
        lastWheelFlipAtRef.current = now;
        flipToPreviousPage();
      } else if (wheelAccumRef.current >= 360 && wantsNext) {
        wheelAccumRef.current = 0;
        lastWheelFlipAtRef.current = now;
        flipToNextPage();
      }
    },
    [totalPages, sending, activePageIndex, typography.wheelPageFlip, flipToPreviousPage, flipToNextPage],
  );

  const synthesizeBeat = useCallback(
    (beat: TheaterStageBeat): Promise<string | null> => {
      if (isTheaterNarratorSpeaker(beat.speakerId)) {
        return Promise.resolve(null);
      }
      const text = beat.speechText?.trim();
      if (!text) return Promise.resolve(null);

      const binding = activeCard?.voiceBinding;
      const language = binding?.language?.trim() || beat.speechLanguage || "ja";
      const provider = binding?.provider?.trim() || undefined;
      const model = binding?.model?.trim() || undefined;
      const refAudioPath = binding?.refAudioPath?.trim() || undefined;
      const style = binding?.style?.trim() || undefined;

      const key = `${beat.speakerId}|${provider ?? ""}|${model ?? ""}|${refAudioPath ?? ""}|${language}|${text}`;
      const existing = prefetchCacheRef.current.get(key);
      if (existing) return existing;

      const job = commandBus
        .prepareCachedSpeech(text, beat.emotion, language, {
          provider,
          model,
          refAudioPath,
          style,
        })
        .then((res) => (res && typeof res.wav_path === "string" ? res.wav_path : null))
        .catch(() => null);
      const cache = prefetchCacheRef.current;
      if (cache.size >= 24) {
        const oldestKey = cache.keys().next().value;
        if (oldestKey !== undefined) {
          cache.delete(oldestKey);
        }
      }
      cache.set(key, job);
      return job;
    },
    [activeCard?.voiceBinding],
  );

  useEffect(() => {
    if (!voiceOn || isViewingHistory || !currentBeat) {
      stopAudioAndLease();
      return;
    }
    let cancelled = false;
    const nextBeat = currentBeats[clampedBeatIndex + 1];
    if (nextBeat && nextBeat.speechText?.trim() && !isTheaterNarratorSpeaker(nextBeat.speakerId)) {
      void synthesizeBeat(nextBeat);
    }

    if (isTheaterNarratorSpeaker(currentBeat.speakerId) || !currentBeat.speechText?.trim()) {
      stopAudioAndLease();
      return;
    }

    void synthesizeBeat(currentBeat).then(async (wavPath) => {
      if (cancelled || !wavPath) return;
      try {
        stopAudioAndLease();
        const lease = await theaterApi.acquireAudioLease().catch(() => null);
        if (cancelled) {
          if (typeof lease?.token === "number") {
            void theaterApi.releaseAudioLease(lease.token).catch(() => {});
          }
          return;
        }
        leaseTokenRef.current = typeof lease?.token === "number" ? lease.token : null;

        const audio = new Audio(convertFileSrc(wavPath));
        audio.crossOrigin = "anonymous";
        audioRef.current = audio;

        let analyser: AnalyserNode | null = null;
        let freqData: Uint8Array<ArrayBuffer> | null = null;
        try {
          const AudioCtx = window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
          if (AudioCtx) {
            const audioCtx = new AudioCtx();
            audioCtxRef.current = audioCtx;
            const source = audioCtx.createMediaElementSource(audio);
            analyser = audioCtx.createAnalyser();
            analyser.fftSize = 64;
            source.connect(analyser);
            analyser.connect(audioCtx.destination);
            freqData = new Uint8Array(analyser.frequencyBinCount);
          }
        } catch {
          closeActiveAudioContext();
          analyser = null;
        }

        const driveLipSync = () => {
          if (cancelled || audio.paused || audio.ended) {
            mouthSignalRef.current.reset();
            return;
          }
          if (analyser && freqData) {
            analyser.getByteFrequencyData(freqData);
            let sum = 0;
            let low = 0;
            let high = 0;
            for (let i = 0; i < freqData.length; i++) {
              const v = freqData[i] / 255;
              sum += v;
              if (i < freqData.length / 2) low += v;
              else high += v;
            }
            const avg = Math.min(1, (sum / Math.max(1, freqData.length)) * 2.2);
            const form = low + high > 0.05 ? (high - low) / (low + high) : 0;
            mouthSignalRef.current.publish(avg, form);
          } else {
            mouthSignalRef.current.publish(0.42, Math.sin(performance.now() * 0.015) * 0.5);
          }
          lipSyncRafRef.current = requestAnimationFrame(driveLipSync);
        };

        const cleanupPlayback = () => {
          setAudioPlaying(false);
          mouthSignalRef.current.reset();
          if (lipSyncRafRef.current !== null) {
            cancelAnimationFrame(lipSyncRafRef.current);
            lipSyncRafRef.current = null;
          }
          if (audioRef.current === audio) {
            audioRef.current = null;
          }
          audio.onended = null;
          audio.onpause = null;
          if (typeof audio.removeAttribute === "function") {
            audio.removeAttribute("src");
          } else {
            audio.src = "";
          }
          if (typeof audio.load === "function") {
            audio.load();
          }
          const token = leaseTokenRef.current;
          if (token !== null) {
            leaseTokenRef.current = null;
            void theaterApi.releaseAudioLease(token).catch(() => {});
          }
          closeActiveAudioContext();
        };

        audio.onended = cleanupPlayback;
        audio.onpause = cleanupPlayback;
        setAudioPlaying(true);
        lipSyncRafRef.current = requestAnimationFrame(driveLipSync);
        await audio.play();
      } catch {
        stopAudioAndLease();
      }
    });

    return () => {
      cancelled = true;
    };
  }, [voiceOn, isViewingHistory, currentBeat, clampedBeatIndex, currentBeats, synthesizeBeat, stopAudioAndLease, closeActiveAudioContext]);

  const advanceBeat = useCallback(() => {
    if (isViewingHistory || !currentBeat) return;
    if (!beatRevealDone) {
      setRevealNonce((n) => n + 1);
      setBeatRevealDone(true);
      return;
    }
    if (clampedBeatIndex < currentBeats.length - 1) {
      triggerPageFlip("leaf", true);
      setBeatIndex((i) => i + 1);
    }
  }, [isViewingHistory, currentBeat, beatRevealDone, clampedBeatIndex, currentBeats.length, triggerPageFlip]);

  useEffect(() => {
    if (!autoPlay || isViewingHistory || !currentBeat) return;
    if (!beatRevealDone) return;
    if (clampedBeatIndex >= currentBeats.length - 1) return;
    const wait = Math.max(1200, currentBeat.pauseAfterMs + 1400);
    const timer = window.setTimeout(() => {
      triggerPageFlip("leaf", true);
      setBeatIndex((i) => i + 1);
    }, wait);
    return () => window.clearTimeout(timer);
  }, [autoPlay, isViewingHistory, currentBeat, beatRevealDone, clampedBeatIndex, currentBeats.length, triggerPageFlip]);

  const handleSelectSession = useCallback(async (sessionId: string) => {
    setConfirmDeleteSessionId(null);
    setRenamingSessionId(null);
    if (activeSession?.id === sessionId) {
      setDrawerOpen(false);
      return;
    }
    if (sendingRef.current) {
      showNotice("当前篇章正在推演，请先停笔或等待本轮完成后再切换篇章");
      return;
    }
    try {
      stopAudioAndLease();
      const targetSummary = sessions.find((s) => s.id === sessionId);
      const [loaded] = await Promise.all([
        theaterApi.getSession(sessionId),
        targetSummary?.cardId ? ensureFullCard(targetSummary.cardId) : Promise.resolve(null),
      ]);
      if (loaded.cardId && loaded.cardId !== targetSummary?.cardId) {
        void ensureFullCard(loaded.cardId);
      }
      setStreamingTurn(null);
      setLiveAtmosphere(null);
      setEditingNodeId(null);
      setSelectionAnchor(null);
      setContextMenu(null);
      setSparksPopoverOpen(false);
      sparksReqSeqRef.current += 1;
      sparksInFlightRef.current.clear();
      setGeneratingSparksKey(null);
      setSparksStyleHint("综合");
      setSparksCacheByKey({});
      setActiveSession(loaded);
      setViewingPageIndex(restoreSavedPageIndex(loaded));
      setBeatIndex(0);
      setDrawerOpen(false);
      triggerPageFlip("chapter", true);
    } catch (err) {
      showNotice(`翻阅篇章失败：${String(err)}`);
    }
  }, [activeSession?.id, ensureFullCard, sessions, showNotice, stopAudioAndLease, triggerPageFlip]);

  const handleRenameSession = useCallback(
    async (sessionId: string) => {
      const nextTitle = renameSessionDraft.trim();
      if (!nextTitle) {
        showNotice("篇章标题不能为空");
        return;
      }
      try {
        theaterFoley.playClick("soft");
        const updated = await theaterApi.updateSettings(sessionId, { title: nextTitle });
        if (activeSession?.id === sessionId) {
          setActiveSession(updated);
        }
        await refreshTheaterCatalog();
        setRenamingSessionId(null);
        showNotice("已更新篇章标题");
      } catch (err) {
        showNotice(`重命名失败：${String(err)}`);
      }
    },
    [renameSessionDraft, activeSession?.id, refreshTheaterCatalog, showNotice],
  );

  const handleCreateSessionForCard = useCallback(
    async (cardId: string, greetingIndexOverride?: number) => {
      if (sending) return;
      let targetCard = cards.find((c) => c.id === cardId) ?? null;
      if (targetCard?.isSummary) {
        targetCard = (await ensureFullCard(cardId)) ?? targetCard;
      }
      const recommendedIdx = targetCard
        ? pickRecommendedDefaultGreetingIndex(classifyCardOpenings(targetCard))
        : 0;
      const selectedGreetingIdx =
        greetingIndexOverride !== undefined
          ? greetingIndexOverride
          : (greetingSelections[cardId] ?? recommendedIdx);
      try {
        const created = await theaterApi.createSession(
          cardId,
          undefined,
          selectedGreetingIdx > 0 ? selectedGreetingIdx : undefined,
        );
        setStreamingTurn(null);
        setLiveAtmosphere(null);
        setActiveSession(created);
        setViewingPageIndex(null);
        setBeatIndex(0);
        const state = await theaterApi.getState({ slim: true, activeCardId: cardId });
        applySlimSnapshot(state);
        setExpandedCardIds((prev) => ({ ...prev, [cardId]: true }));
        setDrawerOpen(false);
        triggerPageFlip("chapter", true);
        if (
          greetingIndexOverride === undefined &&
          greetingSelections[cardId] === undefined &&
          recommendedIdx > 0
        ) {
          showNotice(
            `已自动跳过仅占位符的首条开场白，直接以第 ${recommendedIdx + 1} 条正文开局`,
          );
        }
      } catch (err) {
        showNotice(`新开篇章失败：${String(err)}`);
      }
    },
    [sending, cards, greetingSelections, ensureFullCard, applySlimSnapshot, triggerPageFlip, showNotice],
  );

  // Unified Card -> Sessions bookcase grouping (gated on drawerOpen so closed drawer pays zero mount cost)
  const bookcaseData = useMemo(() => {
    if (!drawerOpen) {
      return { entries: [], orphanedSessions: [] };
    }
    const byCard = new Map<string, TheaterSessionSummary[]>();
    for (const s of sessions) {
      const list = byCard.get(s.cardId) ?? [];
      list.push(s);
      byCard.set(s.cardId, list);
    }
    for (const list of byCard.values()) {
      list.sort((a, b) => Date.parse(b.updatedAt || "") - Date.parse(a.updatedAt || ""));
    }

    const q = drawerSearch.trim().toLowerCase();
    const cardIds = new Set(cards.map((c) => c.id));
    const entries = cards
      .map((card) => {
        const cardSessions = byCard.get(card.id) ?? [];
        const latestUpdatedAt = cardSessions[0]?.updatedAt ?? "";
        const isCurrentCard = activeSession?.cardId === card.id;
        return { card, sessions: cardSessions, latestUpdatedAt, isCurrentCard };
      })
      .filter(({ card, sessions: cardSessions }) => {
        if (!q) return true;
        if (card.name.toLowerCase().includes(q)) return true;
        if (card.summaryPreview?.toLowerCase().includes(q)) return true;
        if (card.tags?.some((t) => t.toLowerCase().includes(q))) return true;
        return cardSessions.some((s) => s.title.toLowerCase().includes(q));
      });

    entries.sort((a, b) => {
      if (a.isCurrentCard !== b.isCurrentCard) return a.isCurrentCard ? -1 : 1;
      const ta = Date.parse(a.latestUpdatedAt || "") || 0;
      const tb = Date.parse(b.latestUpdatedAt || "") || 0;
      if (tb !== ta) return tb - ta;
      return b.sessions.length - a.sessions.length;
    });

    const orphanedSessions = sessions
      .filter((s) => !cardIds.has(s.cardId))
      .filter((s) => !q || s.title.toLowerCase().includes(q))
      .sort((a, b) => Date.parse(b.updatedAt || "") - Date.parse(a.updatedAt || ""));

    return { entries, orphanedSessions };
  }, [drawerOpen, cards, sessions, drawerSearch, activeSession?.cardId]);

  const handleDeleteSession = useCallback(
    async (sessionId: string) => {
      if (sending && activeSession?.id === sessionId) {
        setConfirmDeleteSessionId(null);
        showNotice("当前篇章正在生成中，请先停笔再删除");
        return;
      }
      try {
        theaterFoley.playClick("soft");
        await theaterApi.deleteSession(sessionId);
        setConfirmDeleteSessionId(null);
        const state = await theaterApi.getState({
          slim: true,
          activeCardId: activeCardIdRef.current,
        });
        applySlimSnapshot(state);
        if (activeSession?.id === sessionId) {
          stopAudioAndLease();
          setStreamingTurn(null);
          setLiveAtmosphere(null);
          setViewingPageIndex(null);
          setBeatIndex(0);
          if (state.sessions.length > 0) {
            const next = await theaterApi.getSession(state.sessions[0].id);
            setActiveSession(next);
          } else if (state.cards.length > 0) {
            const created = await theaterApi.createSession(state.cards[0].id);
            setActiveSession(created);
            const refreshed = await theaterApi.getState({
              slim: true,
              activeCardId: state.cards[0].id,
            });
            applySlimSnapshot(refreshed);
          } else {
            setActiveSession(null);
          }
        }
        showNotice("已删除篇章存档");
      } catch (err) {
        showNotice(`删除篇章失败：${String(err)}`);
      }
    },
    [sending, activeSession?.id, applySlimSnapshot, stopAudioAndLease, showNotice],
  );

  const handleDeleteCard = useCallback(
    async (cardId: string) => {
      if (sending && activeSession?.cardId === cardId) {
        setConfirmDeleteCardId(null);
        showNotice("当前角色卡的篇章正在生成中，请先停笔再移除");
        return;
      }
      try {
        theaterFoley.playClick("soft");
        await theaterApi.deleteCard(cardId);
        theaterWarmCache.fullCardsById.delete(cardId);
        setConfirmDeleteCardId(null);
        if (editingVoiceCardId === cardId) setEditingVoiceCardId(null);
        const state = await theaterApi.getState({
          slim: true,
          activeCardId: activeCardIdRef.current,
        });
        applySlimSnapshot(state);
        showNotice("已移除该角色卡（已有篇章存档不受影响）");
      } catch (err) {
        showNotice(`删除角色卡失败：${String(err)}`);
      }
    },
    [sending, activeSession?.cardId, editingVoiceCardId, applySlimSnapshot, showNotice],
  );

  const handleStopGeneration = useCallback(async () => {
    if (!activeSession || !sendingRef.current || stoppingRef.current) return;
    theaterFoley.playClick("soft");
    stoppingRef.current = true;
    setStopping(true);
    try {
      await theaterApi.cancelTurn(activeSession.id);
    } catch (err) {
      stoppingRef.current = false;
      setStopping(false);
      showNotice(`停笔指令发送失败：${String(err)}`);
    }
  }, [activeSession, showNotice]);

  const runTurnWithSPreset = useCallback(
    async (
      mode: "normal" | "regenerate" | "continue",
      prepParams: {
        sessionId: string;
        text?: string;
        parentNodeId?: string | null;
        nodeId?: string | null;
        guidedInstruction?: string | null;
      },
      execute: (opts?: {
        preparedRequest?: Record<string, unknown> | null;
        storageMutations?: Record<string, string | null>;
        chatMetadata?: Record<string, unknown>;
        deferOutputPreprocess?: boolean;
        prepareToken?: string;
      }) => Promise<TheaterSendTurnResponse>,
    ): Promise<TheaterSendTurnResponse> => {
      const preset = activePresetRef.current;
      const reqActive = isSPresetRequestActive(preset);
      const outActive = isSPresetOutputActive(preset);
      const hasSessionScripts =
        effectiveRenderPipeline === "tavern_compat" &&
        [
          ...(preset?.tavernHelperScripts ?? []),
          ...(activeCard?.tavernHelperScripts ?? []),
        ].some((s) => s.enabled && s.content.trim().length > 0);
      if (!reqActive && !outActive && !hasSessionScripts) {
        return execute();
      }

      let preparedRequest: Record<string, unknown> | null | undefined;
      let storageMutations: Record<string, string | null> | undefined;
      let chatMetadata: Record<string, unknown> | undefined;
      let prepareToken: string | undefined;

      if (reqActive || hasSessionScripts) {
        setSpresetPhase("preparing");
        const prepared = await theaterApi.prepareTurn({
          sessionId: prepParams.sessionId,
          mode,
          text: prepParams.text,
          parentNodeId: prepParams.parentNodeId,
          nodeId: prepParams.nodeId,
          guidedInstruction: prepParams.guidedInstruction,
        });
        if (stoppingRef.current && activeSession) {
          return {
            session: activeSession,
            latestTurn: null,
            loreMatched: 0,
            memoryWriteTarget: "theater_isolated",
            cancelled: true,
            partialSaved: false,
          };
        }
        preparedRequest = prepared.request;
        prepareToken = prepared.prepareToken;

        if (reqActive && preset?.spreset) {
          const sandboxRes = await theaterPresetRuntimeHost.prepareRequest({
            spreset: prepared.spreset ?? preset.spreset,
            request: preparedRequest,
            storage: prepared.storage ?? {},
            context: prepared.context,
          });
          if (stoppingRef.current && activeSession) {
            return {
              session: activeSession,
              latestTurn: null,
              loreMatched: 0,
              memoryWriteTarget: "theater_isolated",
              cancelled: true,
              partialSaved: false,
            };
          }
          preparedRequest = sandboxRes.request;
          if (
            sandboxRes.storageMutations &&
            Object.keys(sandboxRes.storageMutations).length > 0
          ) {
            storageMutations = sandboxRes.storageMutations;
          }
          if (sandboxRes.chatMetadata && typeof sandboxRes.chatMetadata === "object") {
            chatMetadata = sandboxRes.chatMetadata;
          }
          if (sandboxRes.warnings.length > 0) {
            showNotice(`SPreset 提示：${sandboxRes.warnings[0]}`);
          }
        }

        if (
          hasSessionScripts &&
          preparedRequest &&
          Array.isArray((preparedRequest as { messages?: unknown }).messages)
        ) {
          const currentMessages = (
            preparedRequest as { messages: Array<Record<string, unknown>> }
          ).messages;
          const intercepted = await dispatchSessionPromptReady(currentMessages, 2500);
          preparedRequest = {
            ...preparedRequest,
            messages: intercepted,
          };
        }
      }

      setSpresetPhase("idle");
      let res = await execute({
        ...(preparedRequest ? { preparedRequest } : {}),
        ...(storageMutations ? { storageMutations } : {}),
        ...(chatMetadata ? { chatMetadata } : {}),
        ...(outActive ? { deferOutputPreprocess: true } : {}),
        ...(prepareToken ? { prepareToken } : {}),
      });

      if (res.needsOutputPreprocess && res.pendingToken && preset?.spreset) {
        setSpresetPhase("finalizing");
        let processedText = res.rawText ?? "";
        try {
          const formatted = await theaterPresetRuntimeHost.formatOutput({
            spreset: preset.spreset,
            calls: res.toolCalls ?? [],
            buffer: res.rawText ?? "",
            final: true,
            resetState: true,
          });
          processedText = formatted.output;
          if (formatted.warnings.length > 0) {
            showNotice(`SPreset 输出提示：${formatted.warnings[0]}`);
          }
        } catch (err) {
          showNotice(`SPreset 输出格式化已降级为原文：${String(err)}`);
        }
        res = await theaterApi.finalizeTurn({
          pendingToken: res.pendingToken,
          processedText,
        });
      }
      setSpresetPhase("idle");
      return res;
    },
    [activeSession, showNotice, effectiveRenderPipeline, activeCard],
  );

  const handleSend = useCallback(async (contentRaw: string) => {
    if (!activeSession || sendingRef.current || sending) return;
    const content = contentRaw.trim();
    if (!content) return;
    const armedGuide = guidedNote.trim();
    // If browsing an older page, sending naturally spawns a new branch child right under that page!
    const branchParentId = isViewingHistory ? currentStoryNode?.id : undefined;
    sendingRef.current = true;
    stoppingRef.current = false;
    setStopping(false);
    setSpresetPhase("idle");
    activeStreamTurnIdRef.current = null;
    setStreamingTurn(null);
    setThinkingExpanded(null);
    setViewingPageIndex(null);
    setPendingUserPrompt(content);
    setPendingNewPage(true);
    setDirectorPopoverOpen(false);
    if (armedGuide) {
      setGuidedNote("");
    }
    setSending(true);
    broadcastTheaterHostEvent("generation_started", { sessionId: activeSession.id });
    try {
      const res = await runTurnWithSPreset(
        "normal",
        {
          sessionId: activeSession.id,
          text: content,
          parentNodeId: branchParentId,
          guidedInstruction: armedGuide || undefined,
        },
        (opts) =>
          theaterApi.sendTurn(
            activeSession.id,
            content,
            branchParentId,
            armedGuide || undefined,
            opts,
          ),
      );
      // Commit streaming->persisted handoff + sending=false in ONE synchronous React batch
      // before refreshing the sidebar catalog so `isWaitingFirstStreamBeat` never flashes true
      // and never unmounts/resets the manuscript scroll position.
      sendingRef.current = false;
      stoppingRef.current = false;
      setStopping(false);
      setSpresetPhase("idle");
      activeStreamTurnIdRef.current = null;
      setStreamingTurn(null);
      setPendingUserPrompt(null);
      setPendingNewPage(false);
      setSending(false);
      if (res.cancelled && !res.partialSaved) {
        broadcastTheaterHostEvent("generation_ended", { sessionId: activeSession.id, cancelled: true });
        setRestoreComposerDraft({ id: Date.now(), text: content });
        if (armedGuide) {
          setGuidedNote(armedGuide);
        }
        showNotice("已停笔中止（原文已保留至输入框）");
        return;
      }
      setActiveSession(res.session);
      setViewingPageIndex(null);
      setBeatIndex(0);
      broadcastTheaterHostEvent("message_received", {
        sessionId: res.session.id,
        turnId: res.latestTurn?.id ?? null,
      });
      broadcastTheaterHostEvent("generation_ended", {
        sessionId: res.session.id,
        ...(res.cancelled ? { cancelled: true } : {}),
      });
      setSessions((prev) => upsertSessionSummaryLocal(prev, res.session));
      if (res.cancelled && res.partialSaved) {
        showNotice("已停笔中止（已保留已生成正文，可点「续写」补完）");
      } else if (res.streamWarning) {
        showNotice(`流式输出中断（已保留已生成正文，可点「续写」补完）：${res.streamWarning}`);
      } else if (res.loreMatched > 0) {
        showNotice(`世界书命中 ${res.loreMatched} 条设定`);
      }
    } catch (err) {
      sendingRef.current = false;
      stoppingRef.current = false;
      setStopping(false);
      setSpresetPhase("idle");
      setStreamingTurn(null);
      setPendingUserPrompt(null);
      setPendingNewPage(false);
      setSending(false);
      broadcastTheaterHostEvent("generation_ended", { sessionId: activeSession.id, error: true });
      setRestoreComposerDraft({ id: Date.now(), text: content });
      if (armedGuide) {
        setGuidedNote(armedGuide);
      }
      showNotice(`推进篇章失败（已保留原文至输入框）：${String(err)}`);
    }
  }, [activeSession, sending, isViewingHistory, currentStoryNode?.id, guidedNote, runTurnWithSPreset, showNotice]);

  const handleImpersonate = useCallback(async () => {
    if (!activeSession || sending || impersonating) return;
    setImpersonating(true);
    try {
      const res = await theaterApi.impersonate(activeSession.id, guidedNote.trim() || null);
      setRestoreComposerDraft({ id: Date.now(), text: res.draft });
      setDirectorPopoverOpen(false);
      theaterFoley.playClick("brass");
      showNotice("已代写玩家发言填入输入框，可调整后落墨封缄");
    } catch (err) {
      showNotice(`替我发言生成失败：${String(err)}`);
    } finally {
      setImpersonating(false);
    }
  }, [activeSession, sending, impersonating, guidedNote, showNotice]);

  const handleGenerateSparks = useCallback(
    async (styleOverride?: string) => {
      if (!activeSession || !latestStageTurn || sending) return;
      const turnId = latestStageTurn.id;
      const chosenStyle = (styleOverride ?? sparksStyleHint).trim() || "综合";
      const cacheKey = `${turnId}::${chosenStyle}`;
      const reqSeq = ++sparksReqSeqRef.current;
      sparksInFlightRef.current.add(cacheKey);
      setGeneratingSparksKey(cacheKey);
      theaterFoley.playClick("soft");
      try {
        const res = await theaterApi.generateSparks(activeSession.id, {
          nodeId: turnId,
          styleHint: chosenStyle !== "综合" ? chosenStyle : null,
        });
        if (latestStageTurnIdRef.current === turnId) {
          setSparksCacheByKey((prev) => ({
            ...prev,
            [cacheKey]: {
              sparks: res.sparks,
              modelUsed: res.modelUsed,
            },
          }));
          if (chosenStyle === "综合") {
            setActiveSession(res.session);
          }
        }
        if (sparksReqSeqRef.current === reqSeq) {
          theaterFoley.playClick("brass");
        }
      } catch (err) {
        if (sparksReqSeqRef.current === reqSeq) {
          showNotice(`生成「${chosenStyle}」续写灵感失败：${String(err)}`);
        }
      } finally {
        sparksInFlightRef.current.delete(cacheKey);
        setGeneratingSparksKey((cur) => (cur === cacheKey ? null : cur));
      }
    },
    [activeSession, latestStageTurn, sending, sparksStyleHint, showNotice],
  );

  const handleSelectSparksChip = useCallback(
    (chip: string) => {
      theaterFoley.playClick("soft");
      setSparksStyleHint(chip);
      if (!latestStageTurnId || sending) return;
      const cacheKey = `${latestStageTurnId}::${chip}`;
      const cached = sparksCacheRef.current[cacheKey];
      if (chip === "综合" || (cached && cached.sparks.length > 0)) {
        // Switching to `综合` or an already-cached direction displays instantly; clear active spinner state.
        sparksReqSeqRef.current += 1;
        setGeneratingSparksKey(null);
        return;
      }
      if (sparksInFlightRef.current.has(cacheKey)) {
        setGeneratingSparksKey(cacheKey);
        return;
      }
      void handleGenerateSparks(chip);
    },
    [latestStageTurnId, sending, handleGenerateSparks],
  );

  const handleExpandSpark = useCallback(
    async (spark: string, idx: number) => {
      if (!activeSession || sending || impersonating || expandingSparkIdx !== null) return;
      setExpandingSparkIdx(idx);
      theaterFoley.playClick("soft");
      try {
        const res = await theaterApi.impersonate(activeSession.id, spark);
        setRestoreComposerDraft({ id: Date.now(), text: res.draft, mode: "append" });
        setSparksPopoverOpen(false);
        theaterFoley.playClick("brass");
        showNotice("已将灵感扩写为完整台词并填入输入框");
      } catch (err) {
        showNotice(`灵感扩写失败：${String(err)}`);
      } finally {
        setExpandingSparkIdx(null);
      }
    },
    [activeSession, sending, impersonating, expandingSparkIdx, showNotice],
  );

  const handleWidgetSetMessage = useCallback(
    async (messageId: number, message: string, swipeId?: number) => {
      if (!activeSession || !message.trim()) return;
      const targetTurn =
        activeSession.turns[messageId]?.role === "stage"
          ? activeSession.turns[messageId]
          : stagePages[messageId]?.stageTurn ?? stagePages[0]?.stageTurn;
      if (!targetTurn?.id) return;
      try {
        const updated = await theaterApi.editNode(activeSession.id, targetTurn.id, {
          displayText: message,
          ...(swipeId !== undefined ? { greetingIndex: swipeId } : {}),
        });
        setActiveSession(updated);
        setBeatIndex(0);
        setSessions((prev) => upsertSessionSummaryLocal(prev, updated));
        theaterFoley.playPageTurn("forward");
        showNotice(
          swipeId !== undefined ? `已切换至开场白 ${swipeId + 1}` : "已同步更新本页内容",
        );
      } catch (err) {
        showNotice(`切换开局失败：${String(err)}`);
      }
    },
    [activeSession, stagePages, showNotice],
  );

  const handleWidgetCreateMessages = useCallback(
    (messages: Array<{ role: "user" | "assistant"; message: string }>) => {
      const firstUser = messages.find((m) => m.role === "user" && m.message.trim());
      if (firstUser) {
        recentWidgetSendAtRef.current = Date.now();
        void handleSend(firstUser.message);
      }
    },
    [handleSend],
  );

  const handleWidgetSendText = useCallback(
    (txt: string) => {
      const trimmed = txt.trim();
      if (!trimmed) return;
      // Ignore follow-up `/trigger` ("继续") fired immediately after `createChatMessages`
      // by opening-card widgets, which would otherwise attempt a duplicate turn.
      if (
        (trimmed === "继续" || sendingRef.current) &&
        Date.now() - recentWidgetSendAtRef.current < 3000
      ) {
        return;
      }
      void handleSend(trimmed);
    },
    [handleSend],
  );

  const handleUpdateMemoryTables = useCallback(
    async (opts: {
      tables?: TheaterMemoryTable[];
      enabled?: boolean;
      autoExtract?: boolean;
      updateMode?: "sidecar" | "inline" | "manual";
      initDefault?: boolean;
      upgradeTemplate?: boolean;
    }) => {
      if (!activeSession) return;
      setSavingMemoryTables(true);
      try {
        const updated = await theaterApi.updateMemoryTables(activeSession.id, opts);
        setActiveSession(updated);
      } catch (err) {
        showNotice(`更新记忆表册失败：${String(err)}`);
      } finally {
        setSavingMemoryTables(false);
      }
    },
    [activeSession, showNotice, effectiveRenderPipeline, activeCard],
  );

  const handleRefreshMemoryTables = useCallback(async () => {
    if (!activeSession || refreshingMemoryTables) return;
    setRefreshingMemoryTables(true);
    try {
      const res = await theaterApi.refreshMemoryTables(activeSession.id);
      setActiveSession(res.session);
      theaterFoley.playWaxSeal();
      showNotice(
        res.appliedOps > 0
          ? `AI 已梳理近期剧情并更新 ${res.appliedOps} 条记忆表项`
          : "AI 已核对近期剧情，当前记忆表册无需改动",
      );
    } catch (err) {
      showNotice(`AI 梳理填表失败：${String(err)}`);
    } finally {
      setRefreshingMemoryTables(false);
    }
  }, [activeSession, refreshingMemoryTables, showNotice]);

  const handleStartEditCurrentPage = useCallback(() => {
    if (!currentStoryNode || sending) return;
    theaterFoley.playClick("soft");
    setEditUserDraft(currentStoryNode.userInput ?? "");
    const combinedProse = currentStoryNode.stageTurn.beats
      .map((b) => b.displayText)
      .join("\n\n");
    setEditProseDraft(combinedProse);
    setEditingNodeId(currentStoryNode.id);
  }, [currentStoryNode, sending]);

  const handleSaveEditCurrentPage = useCallback(async () => {
    if (!activeSession || !editingNodeId || savingEdit) return;
    const trimmedProse = editProseDraft.trim();
    if (!trimmedProse) {
      showNotice("正文不能为空");
      return;
    }
    setSavingEdit(true);
    try {
      const updated = await theaterApi.editNode(activeSession.id, editingNodeId, {
        ...(currentStoryNode?.userInput !== undefined ? { userInput: editUserDraft } : {}),
        displayText: trimmedProse,
      });
      theaterFoley.playWaxSeal();
      setActiveSession(updated);
      setEditingNodeId(null);
      showNotice("已润色并保存本页手稿");
    } catch (err) {
      showNotice(`润色保存失败：${String(err)}`);
    } finally {
      setSavingEdit(false);
    }
  }, [activeSession, editingNodeId, savingEdit, editProseDraft, editUserDraft, currentStoryNode?.userInput, showNotice]);

  const handleRegenerateCurrentPage = useCallback(async () => {
    if (!activeSession || !currentStoryNode || sendingRef.current || sending) return;
    theaterFoley.playPageTurn("forward");
    sendingRef.current = true;
    stoppingRef.current = false;
    setStopping(false);
    setSpresetPhase("idle");
    activeStreamTurnIdRef.current = null;
    setStreamingTurn(null);
    setThinkingExpanded(null);
    setPendingUserPrompt(currentStoryNode.userInput ?? null);
    setPendingNewPage(false);
    setSending(true);
    setEditingNodeId(null);
    broadcastTheaterHostEvent("generation_started", { sessionId: activeSession.id });
    try {
      const res = await runTurnWithSPreset(
        "regenerate",
        {
          sessionId: activeSession.id,
          nodeId: currentStoryNode.id,
        },
        (opts) => theaterApi.regenerateNode(activeSession.id, currentStoryNode.id, opts),
      );
      sendingRef.current = false;
      stoppingRef.current = false;
      setStopping(false);
      setSpresetPhase("idle");
      setStreamingTurn(null);
      setPendingUserPrompt(null);
      setPendingNewPage(false);
      setSending(false);
      if (res.cancelled && !res.partialSaved) {
        broadcastTheaterHostEvent("generation_ended", { sessionId: activeSession.id, cancelled: true });
        showNotice("已停笔中止重演");
        return;
      }
      setActiveSession(res.session);
      setViewingPageIndex(null);
      setBeatIndex(0);
      broadcastTheaterHostEvent("message_received", {
        sessionId: res.session.id,
        turnId: res.latestTurn?.id ?? null,
      });
      broadcastTheaterHostEvent("generation_ended", {
        sessionId: res.session.id,
        ...(res.cancelled ? { cancelled: true } : {}),
      });
      setSessions((prev) => upsertSessionSummaryLocal(prev, res.session));
      if (res.cancelled && res.partialSaved) {
        showNotice("已停笔中止（已保留已生成草稿，可点「续写」补完）");
      } else if (res.streamWarning) {
        showNotice(`重演流式中断（已保留已生成内容）：${res.streamWarning}`);
      } else {
        showNotice("已生成新版草稿（原稿保留在分支树中）");
      }
    } catch (err) {
      sendingRef.current = false;
      stoppingRef.current = false;
      setStopping(false);
      setSpresetPhase("idle");
      setStreamingTurn(null);
      setPendingUserPrompt(null);
      setPendingNewPage(false);
      broadcastTheaterHostEvent("generation_ended", { sessionId: activeSession.id, error: true });
      setSending(false);
      showNotice(`重演失败：${String(err)}`);
    }
  }, [activeSession, currentStoryNode, sending, runTurnWithSPreset, showNotice]);

  useEffect(() => {
    if (!activeSession) return;
    setNoteAuthorDraft(activeSession.authorNote ?? "");
    setNoteDepthDraft(
      typeof activeSession.authorNoteDepth === "number" ? activeSession.authorNoteDepth : 4,
    );
    setNoteRoleDraft(activeSession.authorNoteRole ?? "system");
    setNoteSummaryDraft(activeSession.storySummary ?? "");
    setNotePersonaDraft(activeSession.personaId ?? "");
    setNoteUserNameOverrideDraft(activeSession.userNameOverride ?? "");
    setCompactionDraft({
      pruneOldStatusBlocks: activeSession.compaction?.pruneOldStatusBlocks ?? true,
      keepRecentStatusTurns: activeSession.compaction?.keepRecentStatusTurns ?? 2,
      keepRecentRawChapters: activeSession.compaction?.keepRecentRawChapters ?? 6,
      archiveBatchSize: activeSession.compaction?.archiveBatchSize ?? 10,
      summaryProvider: activeSession.compaction?.summaryProvider ?? null,
      summaryModel: activeSession.compaction?.summaryModel ?? null,
      autoArchiveEnabled: activeSession.compaction?.autoArchiveEnabled ?? false,
      autoConsolidateThreshold: activeSession.compaction?.autoConsolidateThreshold ?? 4,
      historyRagEnabled: activeSession.compaction?.historyRagEnabled ?? true,
      customSummaryPrompt: activeSession.compaction?.customSummaryPrompt ?? null,
    });
    setEditingChronicleId(null);
  }, [
    activeSession?.id,
    activeSession?.authorNote,
    activeSession?.authorNoteDepth,
    activeSession?.authorNoteRole,
    activeSession?.storySummary,
    activeSession?.personaId,
    activeSession?.userNameOverride,
    activeSession?.compaction,
  ]);

  const branchChronicleStats = useMemo(() => {
    const pathNodeIds = stagePages.map((p) => p.stageTurn.id);
    const pathNodeSet = new Set(pathNodeIds);
    const lastNodeId = pathNodeIds[pathNodeIds.length - 1] ?? null;
    const all = activeSession?.chronicles ?? [];
    const onBranch = all
      .filter(
        (c) =>
          c.coveredNodeIds.length === 0 ||
          c.coveredNodeIds.every((nid) => pathNodeSet.has(nid)),
      )
      .sort((a, b) => {
        const ra = a.tier === "grand" ? 0 : 1;
        const rb = b.tier === "grand" ? 0 : 1;
        if (ra !== rb) return ra - rb;
        return a.startChapter - b.startChapter;
      });
    const hiddenIds = new Set<string>();
    for (const c of onBranch) {
      if (!c.enabled || !c.hideCoveredTurns) continue;
      for (const nid of c.coveredNodeIds) {
        if (nid !== lastNodeId) hiddenIds.add(nid);
      }
    }
    const unarchivedCount = pathNodeIds.filter((id) => !hiddenIds.has(id)).length;
    const keepRecent = Math.max(1, compactionDraft.keepRecentRawChapters || 6);
    const batchSize = Math.max(2, compactionDraft.archiveBatchSize || 10);
    const eligibleCount = Math.max(0, unarchivedCount - keepRecent);
    const nextBatchCount = Math.min(eligibleCount, batchSize);
    const activeSmallCount = onBranch.filter((c) => c.enabled && c.tier === "small").length;
    const archiveRecommended = unarchivedCount >= keepRecent + batchSize;
    return {
      onBranch,
      hiddenCount: hiddenIds.size,
      hiddenNodeIds: hiddenIds,
      unarchivedCount,
      eligibleCount,
      nextBatchCount,
      activeSmallCount,
      archiveRecommended,
    };
  }, [stagePages, activeSession?.chronicles, compactionDraft.keepRecentRawChapters, compactionDraft.archiveBatchSize]);

  const chapterIndexEntries = useMemo<TheaterChapterIndexEntry[]>(() => {
    const bookmarkRailHidden =
      effectiveRenderPipeline === "tavern_compat" && (!tavernShowLeftFolio || isModernTavernSurface);
    if (!chapterJumpOpen && bookmarkRailHidden) {
      return [];
    }
    const byParent = new Map<string, TheaterStoryNode[]>();
    const nodeById = new Map<string, TheaterStoryNode>();
    for (const n of storyNodes) {
      nodeById.set(n.id, n);
      const pk = n.parentId ?? "__root__";
      const list = byParent.get(pk) ?? [];
      list.push(n);
      byParent.set(pk, list);
    }
    return stagePages.map((page, idx) => {
      const nodeId = page.stageTurn.id;
      const node = nodeById.get(nodeId);
      const siblings = node ? (byParent.get(node.parentId ?? "__root__") ?? [node]) : [];
      const siblingIndex = Math.max(0, siblings.findIndex((s) => s.id === nodeId));
      const firstBeat = page.stageTurn.beats[0];
      const preview =
        extractTheaterStatusBlocks(firstBeat?.displayText ?? "")
          .prose.replace(/\s+/g, " ")
          .trim() || "（空白篇章）";
      return {
        pageIndex: idx,
        pageNumber: idx + 1,
        nodeId,
        userPrompt: page.userPrompt ?? undefined,
        preview,
        siblingCount: Math.max(1, siblings.length),
        siblingIndex,
        isArchived: branchChronicleStats.hiddenNodeIds.has(nodeId),
        hasCg: Boolean(page.stageTurn.cgPath),
      };
    });
  }, [
    chapterJumpOpen,
    effectiveRenderPipeline,
    tavernShowLeftFolio,
    isModernTavernSurface,
    stagePages,
    storyNodes,
    branchChronicleStats.hiddenNodeIds,
  ]);

  const countNodeDescendants = useCallback(
    (nodeId: string): number => {
      const seen = new Set<string>([nodeId]);
      let added = true;
      while (added) {
        added = false;
        for (const n of storyNodes) {
          if (!seen.has(n.id) && n.parentId && seen.has(n.parentId)) {
            seen.add(n.id);
            added = true;
          }
        }
      }
      return Math.max(0, seen.size - 1);
    },
    [storyNodes],
  );

  const requestDeleteChapter = useCallback(
    (entry: { nodeId: string; pageNumber: number; preview: string; siblingCount: number }) => {
      if (sending || storyNodes.length <= 1) {
        showNotice("至少保留一页开篇章节，无法删除整篇唯一节点");
        return;
      }
      setPendingDeleteChapter({
        nodeId: entry.nodeId,
        pageNumber: entry.pageNumber,
        preview: entry.preview,
        siblingCount: entry.siblingCount,
        descendantCount: countNodeDescendants(entry.nodeId),
      });
    },
    [sending, storyNodes.length, countNodeDescendants, showNotice],
  );

  const handleSaveStoryNotes = useCallback(async () => {
    if (!activeSession || savingNotes) return;
    setSavingNotes(true);
    try {
      const updated = await theaterApi.updateSettings(activeSession.id, {
        personaId: notePersonaDraft.trim() ? notePersonaDraft.trim() : null,
        userNameOverride: noteUserNameOverrideDraft.trim()
          ? noteUserNameOverrideDraft.trim()
          : null,
        authorNote: noteAuthorDraft,
        authorNoteDepth: Math.max(0, Math.min(24, Math.round(noteDepthDraft || 0))),
        authorNoteRole: noteRoleDraft,
        storySummary: noteSummaryDraft,
        compaction: compactionDraft,
      });
      theaterFoley.playWaxSeal();
      setActiveSession(updated);
      await refreshTheaterCatalog();
      showNotice("已保存本篇人设、作者注与压缩策略");
    } catch (err) {
      showNotice(`保存剧情备忘失败：${String(err)}`);
    } finally {
      setSavingNotes(false);
    }
  }, [
    activeSession,
    savingNotes,
    notePersonaDraft,
    noteUserNameOverrideDraft,
    noteAuthorDraft,
    noteDepthDraft,
    noteRoleDraft,
    noteSummaryDraft,
    compactionDraft,
    refreshTheaterCatalog,
    showNotice,
  ]);

  const handleArchiveBatch = useCallback(async () => {
    if (!activeSession || archivingBatch || sending) return;
    setArchivingBatch(true);
    try {
      // Persist any edited compaction strategy (e.g. dedicated summary model) first
      await theaterApi.updateSettings(activeSession.id, { compaction: compactionDraft });
      const res = await theaterApi.archiveBatch(activeSession.id, {
        batchSize: compactionDraft.archiveBatchSize,
        keepRecent: compactionDraft.keepRecentRawChapters,
      });
      theaterFoley.playWaxSeal();
      setActiveSession(res.session);
      showNotice(`已归档「${res.entry.title}」并隐藏对应旧幕原文`);
    } catch (err) {
      showNotice(`批量归档失败：${String(err)}`);
    } finally {
      setArchivingBatch(false);
    }
  }, [activeSession, archivingBatch, sending, compactionDraft, showNotice]);

  const handleConsolidateChronicles = useCallback(async () => {
    if (!activeSession || consolidatingChronicles || sending) return;
    setConsolidatingChronicles(true);
    try {
      await theaterApi.updateSettings(activeSession.id, { compaction: compactionDraft });
      const res = await theaterApi.consolidateChronicles(activeSession.id);
      theaterFoley.playWaxSeal();
      setActiveSession(res.session);
      showNotice(`已将 ${res.replacedCount} 条小总结合成为「${res.entry.title}」`);
    } catch (err) {
      showNotice(`合并大总结失败：${String(err)}`);
    } finally {
      setConsolidatingChronicles(false);
    }
  }, [activeSession, consolidatingChronicles, sending, compactionDraft, showNotice]);

  const handleToggleChronicleHide = useCallback(
    async (entry: TheaterChronicleEntry) => {
      if (!activeSession) return;
      try {
        const updated = await theaterApi.updateChronicle(activeSession.id, entry.id, {
          hideCoveredTurns: !entry.hideCoveredTurns,
        });
        setActiveSession(updated);
        showNotice(
          !entry.hideCoveredTurns
            ? `已隐藏「${entry.title}」覆盖的旧幕原文`
            : `已恢复「${entry.title}」覆盖的旧幕原文进入上下文`,
        );
      } catch (err) {
        showNotice(`更新卷宗状态失败：${String(err)}`);
      }
    },
    [activeSession, showNotice, effectiveRenderPipeline, activeCard],
  );

  const handleSaveChronicleEdit = useCallback(async () => {
    if (!activeSession || !editingChronicleId) return;
    try {
      const updated = await theaterApi.updateChronicle(activeSession.id, editingChronicleId, {
        title: editingChronicleTitle,
        content: editingChronicleContent,
      });
      theaterFoley.playWaxSeal();
      setActiveSession(updated);
      setEditingChronicleId(null);
      showNotice("已保存卷宗修订");
    } catch (err) {
      showNotice(`保存卷宗失败：${String(err)}`);
    }
  }, [activeSession, editingChronicleId, editingChronicleTitle, editingChronicleContent, showNotice]);

  const handleDeleteChronicle = useCallback(
    async (entry: TheaterChronicleEntry) => {
      if (!activeSession) return;
      try {
        const updated = await theaterApi.deleteChronicle(activeSession.id, entry.id);
        setActiveSession(updated);
        if (editingChronicleId === entry.id) setEditingChronicleId(null);
        showNotice(`已移除「${entry.title}」（对应旧幕原文已恢复可见）`);
      } catch (err) {
        showNotice(`移除卷宗失败：${String(err)}`);
      }
    },
    [activeSession, editingChronicleId, showNotice],
  );

  const handlePromoteChronicle = useCallback(
    async (entry: TheaterChronicleEntry) => {
      if (!activeSession) return;
      try {
        const res = await theaterApi.promoteChronicleToWorldbook(activeSession.id, entry.id);
        theaterFoley.playWaxSeal();
        setActiveSession(res.session);
        await refreshTheaterCatalog();
        showNotice(`已将「${entry.title}」固化至世界书《${res.worldbook.name}》`);
      } catch (err) {
        showNotice(`固化至世界书失败：${String(err)}`);
      }
    },
    [activeSession, refreshTheaterCatalog, showNotice],
  );

  const handleSummarizeCurrentSession = useCallback(async () => {
    if (!activeSession || summarizingSession || sending) return;
    theaterFoley.playClick("brass");
    setSummarizingSession(true);
    try {
      const res = await theaterApi.summarizeSession(activeSession.id);
      setActiveSession(res.session);
      setNoteSummaryDraft(res.summary);
      showNotice("已由 AI 提炼并更新本篇前情提要");
    } catch (err) {
      showNotice(`提炼前情提要失败：${String(err)}`);
    } finally {
      setSummarizingSession(false);
    }
  }, [activeSession, summarizingSession, sending, showNotice]);

  const handleContinueCurrentPage = useCallback(async () => {
    if (!activeSession || !currentStoryNode || sendingRef.current || sending) return;
    theaterFoley.playClick("soft");
    sendingRef.current = true;
    stoppingRef.current = false;
    setStopping(false);
    setSpresetPhase("idle");
    activeStreamTurnIdRef.current = null;
    setThinkingExpanded(null);
    setPendingUserPrompt(currentStoryNode.userInput ?? null);
    setPendingNewPage(false);
    setSending(true);
    setEditingNodeId(null);
    broadcastTheaterHostEvent("generation_started", { sessionId: activeSession.id });
    // Pre-seed streamingTurn with existing page content so the reader watches seamless append
    setStreamingTurn({
      ...currentStoryNode.stageTurn,
      beats: currentStoryNode.stageTurn.beats,
    });
    try {
      const res = await runTurnWithSPreset(
        "continue",
        {
          sessionId: activeSession.id,
          nodeId: currentStoryNode.id,
        },
        (opts) => theaterApi.continueNode(activeSession.id, currentStoryNode.id, opts),
      );
      sendingRef.current = false;
      stoppingRef.current = false;
      setStopping(false);
      setSpresetPhase("idle");
      setStreamingTurn(null);
      setPendingUserPrompt(null);
      setPendingNewPage(false);
      setSending(false);
      if (res.cancelled && !res.partialSaved) {
        broadcastTheaterHostEvent("generation_ended", { sessionId: activeSession.id, cancelled: true });
        showNotice("已停笔中止续写");
        return;
      }
      setActiveSession(res.session);
      broadcastTheaterHostEvent("message_received", {
        sessionId: res.session.id,
        turnId: res.latestTurn?.id ?? null,
      });
      broadcastTheaterHostEvent("generation_ended", {
        sessionId: res.session.id,
        ...(res.cancelled ? { cancelled: true } : {}),
      });
      setSessions((prev) => upsertSessionSummaryLocal(prev, res.session));
      if (res.cancelled && res.partialSaved) {
        showNotice("已停笔中止（已保留新增续写内容）");
      } else if (res.streamWarning) {
        showNotice(`续写流式中断（已保留新增内容）：${res.streamWarning}`);
      } else {
        showNotice("已原地续写并补全本页手稿");
      }
    } catch (err) {
      sendingRef.current = false;
      stoppingRef.current = false;
      setStopping(false);
      setSpresetPhase("idle");
      setStreamingTurn(null);
      setPendingUserPrompt(null);
      setPendingNewPage(false);
      setSending(false);
      broadcastTheaterHostEvent("generation_ended", { sessionId: activeSession.id, error: true });
      showNotice(`续写失败：${String(err)}`);
    }
  }, [activeSession, currentStoryNode, sending, runTurnWithSPreset, showNotice]);

  // ── Stable memoized collections & callbacks so 31 FPS streaming never breaks React.memo ──
  const sessionHelperScripts = useMemo(
    () => [
      ...(activePreset?.tavernHelperScripts ?? []),
      ...(activeCard?.tavernHelperScripts ?? []),
    ],
    [activePreset?.tavernHelperScripts, activeCard?.tavernHelperScripts],
  );

  const streamHistoryPages = useMemo(
    () =>
      stagePages.slice(0, activePageIndex).map((p, idx) => ({
        index: idx,
        userPrompt: p.userPrompt,
        stageTurn: p.stageTurn,
      })),
    [stagePages, activePageIndex],
  );

  const hasPresetManagedThinkingUi = useMemo(() => {
    if (!preparedActiveTavernPage) return false;
    const renderedHtml = [
      ...preparedActiveTavernPage.inlineWidgets.map((w) => `${w.name}\n${w.html}`),
      ...preparedActiveTavernPage.blocks.map((b) =>
        b.kind === "prose" ? b.text : `${b.widget.name}\n${b.widget.html}`,
      ),
    ].join("\n");
    return (
      /<details\b[^>]*class\s*=\s*["'][^"']*(?:think|cot|transam-fold|reasoning)/i.test(
        renderedHtml,
      ) ||
      preparedActiveTavernPage.inlineWidgets.some((w) =>
        /思绪|思考|思维链|think|cot|transam-fold|reasoning/i.test(
          `${w.name}\n${w.html.slice(0, 400)}`,
        ),
      )
    );
  }, [preparedActiveTavernPage]);

  const handleWidgetUpdateStatDataStable = useCallback(
    (nextStat: Record<string, unknown>, merge: boolean) => {
      void handleUpdateWidgetStatData(nextStat, merge);
    },
    [handleUpdateWidgetStatData],
  );
  const handleWidgetSetMessageStable = useCallback(
    (mid: number, msg: string, sid?: number) => {
      void handleWidgetSetMessage(mid, msg, sid);
    },
    [handleWidgetSetMessage],
  );
  const handleWidgetSetInputStable = useCallback((txt: string) => {
    composerDraftSeqRef.current += 1;
    setRestoreComposerDraft({
      id: Date.now() * 1000 + (composerDraftSeqRef.current % 1000),
      text: txt,
      mode: "replace",
    });
  }, []);
  const handleWidgetNoticeStable = useCallback((msg: string) => {
    setNotice(msg);
  }, []);
  const handleWidgetSessionUpdatedStable = useCallback((nextSession: TheaterSession) => {
    setActiveSession(nextSession);
  }, []);
  const handleWidgetWorldbooksUpdatedStable = useCallback(
    (nextWorldbooks: TheaterStateSnapshot["worldbooks"]) => {
      setTheaterSnapshot((prev) =>
        prev ? { ...prev, worldbooks: nextWorldbooks } : prev,
      );
    },
    [],
  );
  const handleWidgetGlobalVarsUpdatedStable = useCallback(
    (nextGlobalVars: Record<string, string>) => {
      setTheaterSnapshot((prev) =>
        prev ? { ...prev, globalVars: nextGlobalVars } : prev,
      );
    },
    [],
  );
  const handleWidgetPresetUpdatedStable = useCallback((nextPreset: TheaterPreset) => {
    setTheaterSnapshot((prev) =>
      prev
        ? {
            ...prev,
            presets: (prev.presets ?? []).map((p) =>
              p.id === nextPreset.id ? nextPreset : p,
            ),
          }
        : prev,
    );
  }, []);
  const handleWidgetCardUpdatedStable = useCallback((nextCard: TheaterCharacterCard) => {
    setTheaterSnapshot((prev) =>
      prev
        ? {
            ...prev,
            cards: (prev.cards ?? []).map((c) =>
              c.id === nextCard.id ? nextCard : c,
            ),
          }
        : prev,
    );
  }, []);
  const handleWidgetGlobalRegexUpdatedStable = useCallback(
    (nextGlobalRegexes: TheaterStateSnapshot["regexScripts"]) => {
      setTheaterSnapshot((prev) =>
        prev ? { ...prev, regexScripts: nextGlobalRegexes } : prev,
      );
    },
    [],
  );
  const handleWidgetTriggerContinueStable = useCallback(() => {
    void handleContinueCurrentPage();
  }, [handleContinueCurrentPage]);
  const handleStreamJumpToPageStable = useCallback((idx: number) => {
    theaterFoley.playPageTurn("back");
    setViewingPageIndex(idx);
  }, []);

  const handleSelectTreeNode = useCallback(
    async (nodeId: string, followLatestDescendant: boolean) => {
      if (!activeSession || sending) return;
      try {
        stopAudioAndLease();
        const updated = await theaterApi.selectNode(
          activeSession.id,
          nodeId,
          followLatestDescendant,
        );
        setStreamingTurn(null);
        setActiveSession(updated);
        // Find where the chosen node sits along the newly activated path
        const pathStageIds = updated.turns
          .filter((t) => t.role === "stage" && t.beats.length > 0)
          .map((t) => t.id);
        const targetPos = pathStageIds.indexOf(nodeId);
        if (followLatestDescendant && targetPos >= 0 && targetPos < pathStageIds.length - 1) {
          setViewingPageIndex(targetPos);
        } else {
          setViewingPageIndex(null);
        }
        setBeatIndex(0);
        triggerPageFlip("chapter", true);
        if (!followLatestDescendant) {
          showNotice("已定位到此分支起点，下一次书写将由此分岔");
        }
      } catch (err) {
        showNotice(`切换分支失败：${String(err)}`);
      }
    },
    [activeSession, sending, stopAudioAndLease, triggerPageFlip, showNotice],
  );

  const handleDeleteTreeNode = useCallback(
    async (nodeId: string, mode: "single" | "prune" = "prune") => {
      if (!activeSession || sending) return;
      setDeletingChapter(true);
      try {
        stopAudioAndLease();
        const prevIdx = activePageIndex;
        const wasLatest = viewingPageIndex === null;
        const updated = await theaterApi.deleteNode(activeSession.id, nodeId, mode);
        setStreamingTurn(null);
        setActiveSession(updated);
        setSessions((prev) => upsertSessionSummaryLocal(prev, updated));
        setPendingDeleteChapter(null);
        const nextPageCount = updated.turns.filter(
          (t) => t.role === "stage" && t.beats.length > 0,
        ).length;
        if (wasLatest || nextPageCount <= 1) {
          setViewingPageIndex(null);
        } else {
          const clampedIdx = Math.max(0, Math.min(nextPageCount - 1, prevIdx));
          setViewingPageIndex(clampedIdx >= nextPageCount - 1 ? null : clampedIdx);
        }
        setBeatIndex(0);
        triggerPageFlip("chapter-back", true);
        showNotice(
          mode === "single"
            ? "已仅删该章并自动衔接后续章节"
            : "已删除该章节节点",
        );
      } catch (err) {
        showNotice(`删除章节失败：${String(err)}`);
      } finally {
        setDeletingChapter(false);
      }
    },
    [
      activePageIndex,
      activeSession,
      sending,
      stopAudioAndLease,
      triggerPageFlip,
      viewingPageIndex,
      showNotice,
    ],
  );

  const handleBranchTreeSelect = useCallback(
    (nodeId: string, followLatest: boolean) => {
      void handleSelectTreeNode(nodeId, followLatest);
      if (!followLatest) setBacklogOpen(false);
    },
    [handleSelectTreeNode],
  );

  const handleBranchTreeDelete = useCallback(
    (nodeId: string, mode: "single" | "prune" = "prune") => {
      void handleDeleteTreeNode(nodeId, mode);
    },
    [handleDeleteTreeNode],
  );

  const handleImportFiles = useCallback(async (files: FileList | null) => {
    if (!files || files.length === 0) return;
    const file = files[0];
    try {
      const b64 = await fileToBase64(file);
      const card = await theaterApi.importCard(b64);
      theaterWarmCache.fullCardsById.set(card.id, { ...card, isSummary: false });
      const compat = analyzeCardCompatibility(card);
      const session = await theaterApi.createSession(
        card.id,
        undefined,
        compat.recommendedGreetingIndex > 0 ? compat.recommendedGreetingIndex : undefined,
      );
      const state = await theaterApi.getState({ slim: true, activeCardId: card.id });
      applySlimSnapshot(state);
      setActiveSession(session);
      setStreamingTurn(null);
      setLiveAtmosphere(null);
      setViewingPageIndex(null);
      setBeatIndex(0);
      setDrawerOpen(false);
      triggerPageFlip("chapter", true);
      const spritePart =
        card.visualKind === "portrait_sprites"
          ? `（${Object.keys(card.expressionSprites ?? {}).length} 张表情差分）`
          : "";
      showNotice(
        `已导入「${card.name}」${spritePart} · ${compat.badgeLabel}：${compat.summary}`,
      );
    } catch (err) {
      showNotice(`角色卡导入失败：${String(err)}`);
    }
  }, [showNotice, triggerPageFlip]);

  const handleToggleMemoryScope = useCallback(async () => {
    if (!activeSession) return;
    theaterFoley.playClick("soft");
    const nextScope =
      activeSession.memoryScope === "isolated" ? "companion_shared" : "isolated";
    try {
      const updated = await theaterApi.updateSettings(activeSession.id, {
        memoryScope: nextScope,
      });
      setActiveSession(updated);
      showNotice(
        nextScope === "companion_shared"
          ? "已切换为与主伴侣共享记忆（仅读取；回流需单独开启）"
          : "已切换为严格记忆隔离",
      );
    } catch (err) {
      showNotice(String(err));
    }
  }, [activeSession, showNotice]);

  const handleToggleFlowback = useCallback(async () => {
    if (!activeSession) return;
    theaterFoley.playClick("soft");
    try {
      const updated = await theaterApi.updateSettings(activeSession.id, {
        flowbackOptIn: !activeSession.flowbackOptIn,
      });
      setActiveSession(updated);
      showNotice(
        updated.flowbackOptIn ? "已开启篇章记忆回流至主伴侣" : "已关闭篇章记忆回流",
      );
    } catch (err) {
      showNotice(String(err));
    }
  }, [activeSession, showNotice]);

  const compatibleDrawingProviders = useMemo(() => {
    const allowed = new Set(["openai_chat", "openai_responses", "gemini", "vertex_ai"]);
    const entries: Array<{
      name: string;
      apiType: string;
      protocolLabel: string;
      models: Array<{ id: string; isImage: boolean }>;
    }> = [];
    for (const [provName, provCfg] of Object.entries(runtimeConfig?.providers ?? {})) {
      const apiType = provCfg.api_type ?? "openai_chat";
      if (!allowed.has(apiType)) continue;
      const protocolLabel =
        apiType === "vertex_ai"
          ? "Vertex AI 原生"
          : apiType === "gemini"
            ? "Gemini 原生"
            : apiType === "openai_responses"
              ? "OpenAI Responses"
              : "OpenAI 兼容";
      const rawCat = modelCatalog?.providers?.[provName]?.models ?? [];
      const seen = new Map<string, boolean>();
      for (const m of rawCat) {
        if (!m.id?.trim()) continue;
        const isImage =
          (m.capabilities ?? []).includes("capability.image_generation") ||
          /image|imagen|dall-e|flux|sdxl|seedream|kontext/i.test(m.id);
        seen.set(m.id.trim(), isImage);
      }
      if (runtimeConfig?.image_primary?.provider === provName && runtimeConfig.image_primary.model) {
        if (!seen.has(runtimeConfig.image_primary.model)) {
          seen.set(runtimeConfig.image_primary.model, true);
        }
      }
      if (drawingDraft.provider === provName && drawingDraft.model) {
        if (!seen.has(drawingDraft.model)) {
          seen.set(drawingDraft.model, true);
        }
      }
      const sorted = Array.from(seen.entries())
        .map(([id, isImage]) => ({ id, isImage }))
        .sort((a, b) => Number(b.isImage) - Number(a.isImage) || a.id.localeCompare(b.id));
      entries.push({ name: provName, apiType, protocolLabel, models: sorted });
    }
    return entries;
  }, [runtimeConfig, modelCatalog, drawingDraft.provider, drawingDraft.model]);

  useEffect(() => {
    if (!activeSession) return;
    const d = activeSession.drawing;
    setDrawingDraft({
      provider: d?.provider ?? null,
      model: d?.model ?? null,
      size: d?.size ?? "1536x1024",
      quality: d?.quality ?? "auto",
      stylePrefix: d?.stylePrefix ?? "",
      distillPromptWithLlm: d?.distillPromptWithLlm ?? true,
      useCardReference: d?.useCardReference ?? true,
      autoBackdrop: d?.autoBackdrop ?? false,
    });
  }, [activeSession?.id, activeSession?.drawing]);

  const handleDraftCgPrompt = useCallback(
    async (explicitTurnId?: string) => {
      const targetTurnId = explicitTurnId ?? (displayedStageTurn ?? latestStageTurn)?.id;
      if (!activeSession || !targetTurnId || cgDraftingPrompt) return;
      setCgDraftingPrompt(true);
      try {
        const res = await theaterApi.draftCgPrompt(activeSession.id, targetTurnId);
        setCgPromptDraft(res.prompt);
        setCgPromptTurnId(targetTurnId);
        setCgPromptUsedLlm(res.usedLlm);
      } catch (err) {
        showNotice(`提炼画面描述失败：${String(err)}`);
      } finally {
        setCgDraftingPrompt(false);
      }
    },
    [activeSession, displayedStageTurn, latestStageTurn, cgDraftingPrompt, showNotice],
  );

  const handleOpenCgStudio = useCallback(async () => {
    const targetTurn = displayedStageTurn ?? latestStageTurn;
    if (!activeSession || !targetTurn) return;
    if (!closeAllSubPanels("cgStudio")) return;
    theaterFoley.playClick("brass");
    setCgStudioOpen(true);
    // Refresh runtime config & model catalog so newly added providers/models appear immediately
    void Promise.all([
      commandBus.getRuntimeConfig().catch(() => null),
      commandBus.getModelCatalog().catch(() => null),
    ]).then(([cfg, cat]) => {
      if (cfg) setRuntimeConfig(cfg);
      if (cat) setModelCatalog(cat);
    });
    if (cgPromptTurnId !== targetTurn.id || !cgPromptDraft.trim()) {
      void handleDraftCgPrompt(targetTurn.id);
    }
  }, [activeSession, closeAllSubPanels, displayedStageTurn, latestStageTurn, cgPromptTurnId, cgPromptDraft, handleDraftCgPrompt]);

  const handleSaveDrawingConfig = useCallback(
    async (silent = false) => {
      if (!activeSession || savingDrawingCfg) return;
      setSavingDrawingCfg(true);
      try {
        const updated = await theaterApi.updateSettings(activeSession.id, {
          drawing: drawingDraft,
        });
        setActiveSession(updated);
        if (!silent) {
          theaterFoley.playWaxSeal();
          showNotice("已保存本篇插画配置");
        }
      } catch (err) {
        if (!silent) showNotice(`保存插画配置失败：${String(err)}`);
      } finally {
        setSavingDrawingCfg(false);
      }
    },
    [activeSession, savingDrawingCfg, drawingDraft, showNotice],
  );

  const handleGenerateCg = useCallback(
    async (opts?: TheaterGenerateCgOptions) => {
      const targetTurn = displayedStageTurn ?? latestStageTurn;
      if (!activeSession || !targetTurn || cgGenerating) return;
      theaterFoley.playClick("brass");
      setToolkitMenuOpen(false);
      setCgGenerating(true);
      try {
        const res = await theaterApi.generateCg(activeSession.id, targetTurn.id, opts);
        if (res.imagePath) {
          setCgStudioOpen(false);
          setCgOverlayPath(res.imagePath);
          const reloaded = await theaterApi.getSession(activeSession.id);
          setActiveSession(reloaded);
          showNotice(
            res.status === "cache_hit"
              ? "已加载本幕缓存插画"
              : `已绘就本幕插画并镶入书页${res.model ? `（${res.model}）` : ""}`,
          );
        } else {
          showNotice(res.detail ?? "请先在插画工坊或魔力回路中选择绘图模型");
        }
      } catch (err) {
        showNotice(`插画绘制失败：${String(err)}`);
      } finally {
        setCgGenerating(false);
      }
    },
    [activeSession, displayedStageTurn, latestStageTurn, cgGenerating, showNotice],
  );

  const handleSaveCardVoice = useCallback(async (cardId: string) => {
    theaterFoley.playClick("brass");
    try {
      const binding: TheaterVoiceBinding | null =
        voiceDraftMode === "default" && !voiceDraftRefAudio.trim()
          ? null
          : {
              provider: voiceDraftMode === "default" ? null : voiceDraftMode,
              model: voiceDraftModel.trim() || "default",
              language: voiceDraftLang,
              refAudioPath: voiceDraftRefAudio.trim() || null,
            };
      const updated = await theaterApi.updateCardVoice(cardId, binding);
      setCards((prev) => prev.map((c) => (c.id === updated.id ? updated : c)));
      setEditingVoiceCardId(null);
      prefetchCacheRef.current.clear();
      showNotice(binding ? `已更新「${updated.name}」的剧场声线绑定` : `已恢复「${updated.name}」为默认声线`);
    } catch (err) {
      showNotice(`声线绑定保存失败：${String(err)}`);
    }
  }, [voiceDraftMode, voiceDraftModel, voiceDraftLang, voiceDraftRefAudio, showNotice]);

  // ── Desktop Interaction Layer: Selection Popover, Context Menu, In-Session Search & Scoped Shortcuts ──

  const clearSelectionPopover = useCallback(() => {
    setSelectionAnchor(null);
  }, []);

  const copyTextToClipboard = useCallback(
    async (text: string, label = "已复制文本") => {
      const clean = text.trim();
      if (!clean) return;
      try {
        if (navigator.clipboard?.writeText) {
          await navigator.clipboard.writeText(clean);
        } else {
          const ta = document.createElement("textarea");
          ta.value = clean;
          ta.style.position = "fixed";
          ta.style.opacity = "0";
          document.body.appendChild(ta);
          ta.select();
          document.execCommand("copy");
          document.body.removeChild(ta);
        }
        showNotice(label);
      } catch (err) {
        showNotice(`复制失败：${String(err)}`);
      }
    },
    [showNotice],
  );

  const handleQuoteSelectionToComposer = useCallback((text: string) => {
    const clean = text.trim();
    if (!clean) return;
    const clipped = clean.length > 260 ? `${clean.slice(0, 260)}……` : clean;
    setSelectionAnchor(null);
    window.getSelection()?.removeAllRanges();
    setRestoreComposerDraft({
      id: Date.now(),
      text: `关于「${clipped}」：\n`,
      mode: "append",
    });
  }, []);

  const handleRewriteSelectionWithDirector = useCallback(
    (text: string) => {
      const clean = text.trim();
      if (!clean) return;
      const clipped = clean.length > 220 ? `${clean.slice(0, 220)}……` : clean;
      setSelectionAnchor(null);
      window.getSelection()?.removeAllRanges();
      setGuidedNote(`请针对以下片段进行局部改写润色（保持上下文连贯）：「${clipped}」\n改写要求：`);
      setDirectorPopoverOpen(true);
      showNotice("已将选中片段设为导戏局部改写目标，补充要求后点击「重演」或直接发送");
    },
    [showNotice],
  );

  const handleAppendSelectionToNotes = useCallback(
    async (text: string) => {
      const clean = text.trim();
      if (!clean || !activeSession) return;
      setSelectionAnchor(null);
      window.getSelection()?.removeAllRanges();
      const base = (activeSession.storySummary ?? "").trim();
      const nextSummary = base ? `${base}\n\n· 摘录：${clean}` : `· 摘录：${clean}`;
      try {
        const updated = await theaterApi.updateSettings(activeSession.id, {
          storySummary: nextSummary,
        });
        setActiveSession(updated);
        setNoteSummaryDraft(nextSummary);
        theaterFoley.playWaxSeal();
        showNotice("已将选中片段追加至「备忘 · 自由手记」");
      } catch (err) {
        showNotice(`记入备忘失败：${String(err)}`);
      }
    },
    [activeSession, showNotice, effectiveRenderPipeline, activeCard],
  );

  const handleAddSelectionToWorldbook = useCallback((text: string) => {
    const clean = text.trim();
    if (!clean) return;
    setSelectionAnchor(null);
    window.getSelection()?.removeAllRanges();
    const firstSentence = clean.split(/[。！？!?\n]/)[0]?.trim() || clean;
    const name = firstSentence.replace(/^[「“"『【《]+|[」”"』】》]+$/g, "").slice(0, 18) || "摘录词条";
    setCodexInitialSection("worldbooks");
    setCodexInitialPresetSubTab(undefined);
    setCodexInitialWorldbookSeed({ id: Date.now(), name, content: clean });
    setCodexOpen(true);
  }, []);

  const currentPageReadableParagraphs = useMemo(() => {
    if (effectiveRenderPipeline === "tavern_compat") {
      return extractPlainProseParagraphsFromPreparedPage(preparedActiveTavernPage);
    }
    return extractPlainProseParagraphsFromGrimoireBeats(parsedRevealedBeats);
  }, [effectiveRenderPipeline, preparedActiveTavernPage, parsedRevealedBeats]);

  const theaterReader = useTheaterReader({
    pageParagraphs: currentPageReadableParagraphs,
    activeCard,
    pageIdentityKey: `${activeSession?.id ?? ""}::${activeCard?.id ?? ""}::${displayedStageTurn?.id ?? ""}::${activePageIndex}`,
    sending,
    isLiveStreamingTurn,
    manuscriptScrollRef,
    onBeforeStartPlayback: stopAudioAndLease,
    onNotice: showNotice,
  });

  const isSelectionReaderActive =
    theaterReader.isSelectionMode && theaterReader.status !== "idle";

  const handleSpeakSelectionSnippet = useCallback(
    async (text: string) => {
      const clean = text.trim();
      if (!clean) return;
      if (isSelectionReaderActive) {
        theaterReader.stop();
        return;
      }
      setSelectionAnchor(null);
      theaterReader.speakSelection(clean);
    },
    [isSelectionReaderActive, theaterReader],
  );

  const readActiveManuscriptSelection = useCallback((): TheaterSelectionAnchor | null => {
    if (editingNodeId || codexOpen || notesOpen || backlogOpen || drawerOpen || cgStudioOpen) {
      return null;
    }
    const container = manuscriptScrollRef.current;
    const sel = window.getSelection();
    if (!container || !sel || sel.isCollapsed || sel.rangeCount === 0) return null;
    const text = sel.toString().trim();
    if (!text) return null;
    const range = sel.getRangeAt(0);
    const common = range.commonAncestorContainer;
    if (!container.contains(common)) return null;
    const rect = range.getBoundingClientRect();
    if (rect.width === 0 && rect.height === 0) return null;
    return {
      text,
      x: rect.left + rect.width / 2,
      y: rect.top,
      below: rect.top < 84,
    };
  }, [editingNodeId, codexOpen, notesOpen, backlogOpen, drawerOpen, cgStudioOpen]);

  useEffect(() => {
    const onSelectionChange = () => {
      const sel = window.getSelection();
      if (!sel || sel.isCollapsed || !sel.toString().trim()) {
        setSelectionAnchor(null);
      }
    };
    const onMouseUp = () => {
      // Wait one microtask so browser finishes updating selection on click/double-click
      window.setTimeout(() => {
        const next = readActiveManuscriptSelection();
        setSelectionAnchor(next);
      }, 10);
    };
    document.addEventListener("selectionchange", onSelectionChange);
    window.addEventListener("mouseup", onMouseUp);
    return () => {
      document.removeEventListener("selectionchange", onSelectionChange);
      window.removeEventListener("mouseup", onMouseUp);
    };
  }, [readActiveManuscriptSelection]);

  const handleManuscriptPointerDown = useCallback((e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button === 0) {
      manuscriptPointerDownRef.current = { x: e.clientX, y: e.clientY };
    }
  }, []);

  const handleManuscriptClick = useCallback(
    (e: React.MouseEvent<HTMLDivElement>) => {
      setContextMenu(null);
      const start = manuscriptPointerDownRef.current;
      manuscriptPointerDownRef.current = null;
      if (start) {
        const dx = Math.abs(e.clientX - start.x);
        const dy = Math.abs(e.clientY - start.y);
        if (dx > 4 || dy > 4) return;
      }
      const sel = window.getSelection();
      if (sel && !sel.isCollapsed && sel.toString().trim().length > 0) {
        return;
      }
      advanceBeat();
    },
    [advanceBeat],
  );

  // Full-session search matches (`Ctrl+F`)
  const searchMatches = useMemo<TheaterSearchMatch[]>(() => {
    const q = searchQuery.trim().toLowerCase();
    if (!q) return [];
    const results: TheaterSearchMatch[] = [];
    stagePages.forEach((page, pIdx) => {
      if (page.userPrompt) {
        const lowerU = page.userPrompt.toLowerCase();
        const pos = lowerU.indexOf(q);
        if (pos >= 0) {
          const start = Math.max(0, pos - 24);
          const end = Math.min(page.userPrompt.length, pos + q.length + 42);
          results.push({
            pageIndex: pIdx,
            pageNumber: pIdx + 1,
            source: "user",
            excerpt: `${start > 0 ? "…" : ""}${page.userPrompt.slice(start, end).replace(/\s+/g, " ")}${end < page.userPrompt.length ? "…" : ""}`,
          });
        }
      }
      const fullProse = page.stageTurn.beats.map((b) => b.displayText).join("\n");
      const lowerP = fullProse.toLowerCase();
      let cursor = 0;
      let perPageCount = 0;
      while (cursor < lowerP.length && perPageCount < 6) {
        const pos = lowerP.indexOf(q, cursor);
        if (pos < 0) break;
        const start = Math.max(0, pos - 24);
        const end = Math.min(fullProse.length, pos + q.length + 44);
        results.push({
          pageIndex: pIdx,
          pageNumber: pIdx + 1,
          source: "prose",
          excerpt: `${start > 0 ? "…" : ""}${fullProse.slice(start, end).replace(/\s+/g, " ")}${end < fullProse.length ? "…" : ""}`,
        });
        cursor = pos + Math.max(1, q.length);
        perPageCount += 1;
      }
    });
    return results;
  }, [stagePages, searchQuery]);

  const jumpToSearchMatch = useCallback(
    (rawIdx: number) => {
      if (searchMatches.length === 0) return;
      const idx = ((rawIdx % searchMatches.length) + searchMatches.length) % searchMatches.length;
      setSearchMatchIdx(idx);
      const hit = searchMatches[idx];
      if (hit) {
        jumpToPage(hit.pageIndex);
      }
    },
    [searchMatches, jumpToPage],
  );

  useEffect(() => {
    setSearchMatchIdx(0);
    if (searchOpen && searchMatches.length > 0) {
      jumpToPage(searchMatches[0].pageIndex);
    }
  }, [searchQuery]); // eslint-disable-line react-hooks/exhaustive-deps

  const handleAdjustFontSize = useCallback(
    (delta: number | "reset") => {
      const nextSize =
        delta === "reset"
          ? 16.5
          : Math.max(
              12,
              Math.min(24, Math.round(((typography.baseFontSize || 16.5) + delta) * 2) / 2),
            );
      const next = { ...typography, baseFontSize: nextSize };
      setTypography(next);
      saveTheaterTypographyConfig(next);
      showNotice(`正文字号：${nextSize}px`);
    },
    [typography, showNotice],
  );

  const handleSwitchSiblingDraft = useCallback(
    (delta: -1 | 1) => {
      if (sending || currentNodeSiblings.length <= 1) return;
      const targetIdx = currentSiblingIdx + delta;
      if (targetIdx < 0 || targetIdx >= currentNodeSiblings.length) return;
      const targetNode = currentNodeSiblings[targetIdx];
      if (targetNode) {
        void handleSelectTreeNode(targetNode.id, true);
      }
    },
    [sending, currentNodeSiblings, currentSiblingIdx, handleSelectTreeNode],
  );

  const { handleManuscriptContextMenu, handleCardContextMenu } = useTheaterContextMenus({
    manuscriptScrollRef,
    activeCard,
    activePreset,
    activeSession,
    activePageIndex,
    activeTurnDisplayText,
    activeTurnRawSource,
    chapterIndexEntries,
    currentNodeSiblingsCount: currentNodeSiblings.length,
    currentSiblingIdx,
    currentStoryNode,
    effectiveRenderPipeline,
    isViewingHistory,
    sending,
    snippetSpeaking: isSelectionReaderActive,
    storyNodesCount: storyNodes.length,
    setSelectionAnchor,
    setContextMenu,
    setSearchOpen,
    setCodexInitialSection,
    setCodexInitialPresetSubTab,
    setCodexOpen,
    setDrawerOpen,
    setExpandedCardIds,
    setEditingVoiceCardId,
    setShortcutsHelpOpen,
    copyTextToClipboard,
    handleQuoteSelectionToComposer,
    handleRewriteSelectionWithDirector,
    handleAppendSelectionToNotes,
    handleAddSelectionToWorldbook,
    handleSpeakSelectionSnippet,
    handleStartEditCurrentPage,
    handleContinueCurrentPage,
    handleRegenerateCurrentPage,
    handleSwitchSiblingDraft,
    handleSelectTreeNode,
    requestDeleteChapter,
    handleOpenCgStudio,
    handleSetCardRenderMode,
  });

  // Scoped Global Keyboard Shortcuts Dispatcher (Focus-Scope Isolated)
  useTheaterKeyboardShortcuts({
    activePageIndex,
    activeSessionIdRef,
    sendingRef,
    stoppingRef,
    workshopDirtyRef,
    editDirtyEscConfirmRef,
    manuscriptScrollRef,
    advanceBeat,
    backlogOpen,
    beatRevealDone,
    cgGenerating,
    cgOverlayPath,
    cgStudioOpen,
    chapterIndexEntries,
    chapterJumpOpen,
    clampedBeatIndex,
    codexOpen,
    contextMenu,
    currentBeat,
    currentBeatsLength: currentBeats.length,
    currentStoryNode,
    deletingChapter,
    directorPopoverOpen,
    drawerOpen,
    editProseDraft,
    editUserDraft,
    editingNodeId,
    flipToNextPage,
    flipToPreviousPage,
    galleryOpen,
    handleAdjustFontSize,
    handleContinueCurrentPage,
    handleRegenerateCurrentPage,
    handleSaveEditCurrentPage,
    handleStartEditCurrentPage,
    handleSwitchSiblingDraft,
    isViewingHistory,
    jumpToPage,
    lightboxState,
    metricsPopoverOpen,
    modelMenuOpen,
    notesOpen,
    openingPickerState,
    pendingDeleteChapter,
    presetTuningOpen,
    requestDeleteChapter,
    searchOpen,
    selectionAnchor,
    sending,
    shortcutsHelpOpen,
    showNotice,
    sparksPopoverOpen,
    storyNodesLength: storyNodes.length,
    toolkitMenuOpen,
    totalPages,
    triggerPageFlip,
    viewMenuOpen,
    viewingPageIndex,
    wideWidgetModalOpen,
    workshopOpen,
    setBacklogOpen,
    setBeatIndex,
    setCgOverlayPath,
    setCgStudioOpen,
    setChapterJumpOpen,
    setCodexInitialModelTarget,
    setCodexInitialPresetSubTab,
    setCodexInitialSection,
    setCodexInitialWorldbookSeed,
    setCodexOpen,
    setComposerCollapsed,
    setComposerFocusNonce,
    setContextMenu,
    setDirectorPopoverOpen,
    setDrawerOpen,
    setEditingNodeId,
    setGalleryOpen,
    setLightboxState,
    setMetricsPopoverOpen,
    setModelMenuOpen,
    setNotesOpen,
    setOpeningPickerState,
    setPendingDeleteChapter,
    setPresetTuningOpen,
    setSearchOpen,
    setSelectionAnchor,
    setShortcutsHelpOpen,
    setSparksPopoverOpen,
    setStopping,
    setToolkitMenuOpen,
    setViewMenuOpen,
    setViewingPageIndex,
    setVoiceOn,
    setWideWidgetModalOpen,
    setWorkshopOpen,
  });

  const toggleSubPanel = useCallback(
    (panel: TheaterSubPanelId, opts?: { codexSection?: CodexSection }) => {
      const isCurrentlyOpen =
        panel === "drawer"
          ? drawerOpen
          : panel === "notes"
            ? notesOpen
            : panel === "gallery"
              ? galleryOpen
              : panel === "codex"
                ? codexOpen
                : panel === "workshop"
                  ? workshopOpen
                  : panel === "branchTree"
                    ? backlogOpen
                    : panel === "presetTuning"
                      ? presetTuningOpen
                      : panel === "shortcutHelp"
                        ? shortcutsHelpOpen
                        : panel === "wideStatus"
                          ? wideWidgetModalOpen
                          : panel === "chapterJump"
                            ? chapterJumpOpen
                            : panel === "cgStudio"
                              ? cgStudioOpen
                              : Boolean(openingPickerState);

      if (isCurrentlyOpen) {
        if (
          panel === "workshop" &&
          workshopDirtyRef.current &&
          !window.confirm("写卡工坊有尚未保存的修改，确定放弃修改并返回正页吗？")
        ) {
          return;
        }
        if (panel === "workshop") workshopDirtyRef.current = false;
        closeAllSubPanels();
        return;
      }

      if (!closeAllSubPanels(panel)) return;

      if (panel === "drawer") setDrawerOpen(true);
      else if (panel === "notes") {
        if (branchChronicleStats.archiveRecommended) {
          setNotesTab("chronicles");
        }
        setNotesOpen(true);
      } else if (panel === "gallery") setGalleryOpen(true);
      else if (panel === "codex") {
        if (opts?.codexSection) setCodexInitialSection(opts.codexSection);
        setCodexOpen(true);
      } else if (panel === "workshop") setWorkshopOpen(true);
      else if (panel === "branchTree") setBacklogOpen(true);
      else if (panel === "presetTuning") setPresetTuningOpen(true);
      else if (panel === "shortcutHelp") setShortcutsHelpOpen(true);
      else if (panel === "wideStatus") setWideWidgetModalOpen(true);
      else if (panel === "chapterJump") setChapterJumpOpen(true);
      else if (panel === "cgStudio") setCgStudioOpen(true);
    },
    [
      backlogOpen,
      branchChronicleStats.archiveRecommended,
      cgStudioOpen,
      chapterJumpOpen,
      closeAllSubPanels,
      codexOpen,
      drawerOpen,
      galleryOpen,
      notesOpen,
      openingPickerState,
      presetTuningOpen,
      setGalleryOpen,
      shortcutsHelpOpen,
      wideWidgetModalOpen,
      workshopOpen,
    ],
  );

  useEffect(() => {
    if (
      typeof window === "undefined" ||
      !(window as unknown as Record<string, unknown>).__TAURI_INTERNALS__
    ) {
      return;
    }
    let cancelled = false;
    let unlistenResize: (() => void) | null = null;
    try {
      const win = getCurrentWindow();
      void win
        .isMaximized()
        .then((v) => {
          if (!cancelled) setIsWindowMaximized(Boolean(v));
        })
        .catch(() => {});
      void win
        .onResized(() => {
          void win
            .isMaximized()
            .then((v) => {
              if (!cancelled) setIsWindowMaximized(Boolean(v));
            })
            .catch(() => {});
        })
        .then((fn) => {
          if (cancelled) fn();
          else unlistenResize = fn;
        })
        .catch(() => {});
    } catch {
      // ignore in non-Tauri preview environments
    }
    return () => {
      cancelled = true;
      try {
        unlistenResize?.();
      } catch {
        // ignore
      }
    };
  }, []);

  const handleToggleMaximizeWindow = useCallback(() => {
    theaterFoley.playClick("soft");
    void (async () => {
      try {
        const win = getCurrentWindow();
        await win.toggleMaximize();
        const next = await win.isMaximized().catch(() => !isWindowMaximized);
        setIsWindowMaximized(Boolean(next));
      } catch {
        setIsWindowMaximized((v) => !v);
      }
    })();
  }, [isWindowMaximized]);

  const handleUpdatePersonaAnalyzer = useCallback(
    async (payload: {
      enabled?: boolean;
      config?: TheaterPersonaAnalyzerConfig;
      initDefault?: boolean;
      importRubyJson?: string;
    }) => {
      if (!activeSession) return;
      setPersonaAnalyzerSaving(true);
      try {
        const res = await theaterApi.updatePersonaAnalyzer({
          sessionId: activeSession.id,
          ...payload,
        });
        if (res?.session) {
          setActiveSession(res.session);
        }
        if (payload.importRubyJson) {
          showNotice("已导入 RUBY 动态人设模板并应用到当前篇章");
        } else if (payload.initDefault) {
          showNotice("已应用通用默认动态人设模板");
        }
      } catch (err) {
        showNotice(`更新动态人设配置失败：${String(err)}`);
      } finally {
        setPersonaAnalyzerSaving(false);
      }
    },
    [activeSession, showNotice],
  );

  const handleRunPersonaAnalyzer = useCallback(
    async (taskId?: string) => {
      if (!activeSession || personaAnalyzerRunning) return;
      setPersonaAnalyzerRunning(true);
      try {
        const res = await theaterApi.runPersonaAnalyzer({
          sessionId: activeSession.id,
          taskId,
        });
        if (res?.session) {
          setActiveSession(res.session);
        }
        const ranCount = typeof res?.ranCount === "number" ? res.ranCount : 1;
        showNotice(`动态人设分析完成（更新 ${ranCount} 项任务）`);
      } catch (err) {
        showNotice(`执行动态人设分析失败：${String(err)}`);
      } finally {
        setPersonaAnalyzerRunning(false);
      }
    },
    [activeSession, personaAnalyzerRunning, showNotice],
  );

  const handleUpdatePersonaDossierEntry = useCallback(
    async (payload: {
      entryId: string;
      title?: string;
      content?: string;
      group?: TheaterPersonaDossierGroup;
      enabled?: boolean;
      constant?: boolean;
      extraKeys?: string[];
      delete?: boolean;
    }) => {
      if (!activeSession) return;
      setPersonaAnalyzerSaving(true);
      try {
        const res = await theaterApi.updatePersonaDossierEntry({
          sessionId: activeSession.id,
          ...payload,
        });
        if (res?.session) {
          setActiveSession(res.session);
        }
        if (payload.delete) {
          showNotice("已从当前分支移除该动态人设条目");
        }
      } catch (err) {
        showNotice(`更新动态人设条目失败：${String(err)}`);
      } finally {
        setPersonaAnalyzerSaving(false);
      }
    },
    [activeSession, showNotice],
  );

  const handleCloseWindow = useCallback(() => {
    theaterFoley.playClick("soft");
    stopAudioAndLease();
    void commandBus.closeWindow("theater").catch(() => {});
  }, [stopAudioAndLease]);

  const backgroundSrc = activeSession?.currentBackgroundPath
    ? convertFileSrc(activeSession.currentBackgroundPath)
    : null;
  const effectiveLighting = liveAtmosphere?.lighting ?? activeSession?.currentLighting;
  const effectiveBgmMood = liveAtmosphere?.bgmMood ?? activeSession?.currentBgmMood;
  const effectiveWeather: TheaterWeatherKind =
    liveAtmosphere?.weather ??
    inferTheaterWeather(effectiveLighting, effectiveBgmMood, activeSession?.currentSceneTag);

  const resolvedSpritePath = resolveCardExpressionSprite(activeCard, currentBeat?.emotion);
  const spriteSrc = resolvedSpritePath ? convertFileSrc(resolvedSpritePath) : null;
  const avatarSrc = activeCard?.avatarPath ? convertFileSrc(activeCard.avatarPath) : null;
  const isNarrator = isTheaterNarratorSpeaker(currentBeat?.speakerId);

  const displayedTotalPages = !isViewingHistory && pendingNewPage ? totalPages + 1 : totalPages;
  const displayedPageNumber =
    !isViewingHistory && pendingNewPage
      ? Math.max(1, totalPages + 1)
      : Math.max(1, activePageIndex + 1);
  const washGradient = useMemo(
    () => parchmentWashForMood(effectiveLighting, effectiveBgmMood),
    [effectiveLighting, effectiveBgmMood],
  );

  const handleComposerSubmit = useCallback(
    (content: string) => {
      void handleSend(content);
    },
    [handleSend],
  );

  const handleToggleStreamOutput = useCallback(() => {
    if (!activeSession || sending) return;
    theaterFoley.playClick("soft");
    const nextStream = !(activeSession.streamOutput ?? true);
    void theaterApi
      .updateSettings(activeSession.id, { streamOutput: nextStream })
      .then((updated) => {
        setActiveSession(updated);
        showNotice(
          nextStream
            ? "已切换为「流式逐字输出」"
            : "已切换为「一次性生成（非流式）」，将等待整页完成后呈现",
        );
      })
      .catch((err) => showNotice(`切换输出模式失败：${String(err)}`));
  }, [activeSession, sending, showNotice]);

  const handleOpenCodexFromToolbar = useCallback(
    (section: CodexSection, modelTarget?: { provider: string; model: string } | null) => {
      setCodexInitialModelTarget(modelTarget ?? null);
      setCodexInitialSection(section);
      setCodexOpen(true);
    },
    [],
  );

  const handleOpenWideStatusFromToolbar = useCallback(() => {
    if (
      cardHtmlWidgets.statusWidgets.length > 0 &&
      (frontispieceStatusBlocks.length === 0 ||
        (effectiveRenderPipeline === "tavern_compat" && dossierViewOverride === null))
    ) {
      setLeftDossierView("card_html");
    }
    setWideWidgetModalOpen(true);
  }, [
    cardHtmlWidgets.statusWidgets.length,
    frontispieceStatusBlocks.length,
    effectiveRenderPipeline,
    dossierViewOverride,
    setLeftDossierView,
  ]);

  const handleSendFromToolbar = useCallback((text: string) => void handleSend(text), [handleSend]);
  const handleImpersonateFromToolbar = useCallback(() => void handleImpersonate(), [handleImpersonate]);
  const handleGenerateSparksFromToolbar = useCallback(
    (hint: string) => void handleGenerateSparks(hint),
    [handleGenerateSparks],
  );
  const handleExpandSparkFromToolbar = useCallback(
    (spark: string, idx: number) => void handleExpandSpark(spark, idx),
    [handleExpandSpark],
  );
  const handleOpenCgStudioFromToolbar = useCallback(() => void handleOpenCgStudio(), [handleOpenCgStudio]);
  const handleOpenCgOverlayFromToolbar = useCallback((path: string) => setCgOverlayPath(path), []);

  const composerFooterLeft = useMemo(
    () => (
      <TheaterComposerToolbar
        activeSession={activeSession}
        sending={sending}
        isViewingHistory={isViewingHistory}
        latestStageTurn={latestStageTurn}
        displayedStageTurn={displayedStageTurn}
        toolkitMenuOpen={toolkitMenuOpen}
        setToolkitMenuOpen={setToolkitMenuOpen}
        directorPopoverOpen={directorPopoverOpen}
        setDirectorPopoverOpen={setDirectorPopoverOpen}
        sparksPopoverOpen={sparksPopoverOpen}
        setSparksPopoverOpen={setSparksPopoverOpen}
        metricsPopoverOpen={metricsPopoverOpen}
        setMetricsPopoverOpen={setMetricsPopoverOpen}
        voiceOn={voiceOn}
        setVoiceOn={setVoiceOn}
        foleyOn={foleyOn}
        setFoleyOn={setFoleyOn}
        autoPlay={autoPlay}
        setAutoPlay={setAutoPlay}
        cgGenerating={cgGenerating}
        effectiveProvider={effectiveProvider}
        effectiveModel={effectiveModel}
        showWideFooterStatusBar={showWideFooterStatusBar}
        wideWidgetModalOpen={wideWidgetModalOpen}
        totalFrontispieceStatusFields={totalFrontispieceStatusFields}
        hasStatusWidgets={cardHtmlWidgets.statusWidgets.length > 0}
        hasFrontispieceStatusBlocks={frontispieceStatusBlocks.length > 0}
        guidedNote={guidedNote}
        setGuidedNote={setGuidedNote}
        impersonating={impersonating}
        typography={typography}
        statusDisplayPlacement={statusDisplayPlacement}
        statusExtractMode={statusExtractMode}
        currentTurnMetrics={currentTurnMetrics}
        currentTurnModelProfile={currentTurnModelProfile}
        sessionLedgerTotals={sessionLedgerTotals}
        sparksStyleHint={sparksStyleHint}
        sparksCacheByKey={sparksCacheByKey}
        generatingSparks={generatingSparks}
        generatingSparksKey={generatingSparksKey}
        latestStageTurnId={latestStageTurnId}
        expandingSparkIdx={expandingSparkIdx}
        sparksSourceInfo={sparksSourceInfo}
        effectiveSuggestedActions={effectiveSuggestedActions}
        isModernTavernSurface={isModernTavernSurface}
        isDarkResolvedSurface={isDarkResolvedSurface}
        activeStageTheme={activeStageTheme}
        onOpenCgStudio={handleOpenCgStudioFromToolbar}
        onOpenCgOverlay={handleOpenCgOverlayFromToolbar}
        onToggleStreamOutput={handleToggleStreamOutput}
        onOpenCodex={handleOpenCodexFromToolbar}
        onOpenWideStatusModal={handleOpenWideStatusFromToolbar}
        onImpersonate={handleImpersonateFromToolbar}
        onGenerateSparks={handleGenerateSparksFromToolbar}
        onSelectSparksChip={handleSelectSparksChip}
        onExpandSpark={handleExpandSparkFromToolbar}
        onRestoreComposerDraft={setRestoreComposerDraft}
        onSend={handleSendFromToolbar}
        onPatchTypography={patchTypography}
      />
    ),
    [
      activeSession,
      sending,
      isViewingHistory,
      latestStageTurn,
      displayedStageTurn,
      toolkitMenuOpen,
      directorPopoverOpen,
      sparksPopoverOpen,
      metricsPopoverOpen,
      voiceOn,
      foleyOn,
      autoPlay,
      cgGenerating,
      effectiveProvider,
      effectiveModel,
      showWideFooterStatusBar,
      wideWidgetModalOpen,
      totalFrontispieceStatusFields,
      cardHtmlWidgets.statusWidgets.length,
      frontispieceStatusBlocks.length,
      guidedNote,
      impersonating,
      typography,
      statusDisplayPlacement,
      statusExtractMode,
      currentTurnMetrics,
      currentTurnModelProfile,
      sessionLedgerTotals,
      sparksStyleHint,
      sparksCacheByKey,
      generatingSparks,
      generatingSparksKey,
      latestStageTurnId,
      expandingSparkIdx,
      sparksSourceInfo,
      effectiveSuggestedActions,
      isModernTavernSurface,
      isDarkResolvedSurface,
      activeStageTheme,
      handleOpenCgStudioFromToolbar,
      handleOpenCgOverlayFromToolbar,
      handleToggleStreamOutput,
      handleOpenCodexFromToolbar,
      handleOpenWideStatusFromToolbar,
      handleImpersonateFromToolbar,
      handleGenerateSparksFromToolbar,
      handleSelectSparksChip,
      handleExpandSparkFromToolbar,
      handleSendFromToolbar,
      patchTypography,
    ],
  );

  return (
    <div
      data-stage-theme={activeStageTheme}
      data-render-pipeline={effectiveRenderPipeline}
      data-adaptive-dark={isDarkResolvedSurface ? "1" : "0"}
      data-modern-chrome={isModernTavernSurface ? "1" : "0"}
      data-window-maximized={isWindowMaximized ? "1" : "0"}
      style={
        isModernTavernSurface
          ? ({
              "--card-accent": cardAccentPalette.accentHex,
              "--card-accent-ink": cardAccentPalette.accentInkHex,
              "--card-tint": cardAccentPalette.tintRgba,
              "--card-border": cardAccentPalette.borderRgba,
              "--card-is-dark": isDarkResolvedSurface ? "1" : "0",
            } as React.CSSProperties)
          : undefined
      }
      className={
        isModernTavernSurface
          ? `theater-stage-root theater-modern-stage relative w-full h-full overflow-hidden select-none flex flex-col gap-1.5 p-2.5 font-sans ${
              isWindowMaximized ? "rounded-none border-0" : "rounded-2xl border"
            }`
          : `theater-stage-root parchment-page relative w-full h-full overflow-hidden select-none text-[#2F2722] flex flex-col gap-1.5 p-2.5 font-sans ${
              isWindowMaximized
                ? "rounded-none border-0"
                : "rounded-2xl border border-[#C5A265]/58 shadow-[inset_0_0_0_1px_rgba(255,253,246,0.75),0_20px_48px_rgba(52,38,24,0.22)]"
            }`
      }
      onDragOver={(e) => {
        e.preventDefault();
        setDragOver(true);
      }}
      onDragLeave={() => setDragOver(false)}
      onDrop={(e) => {
        e.preventDefault();
        setDragOver(false);
        void handleImportFiles(e.dataTransfer.files);
      }}
    >
      {/* Delicate Single Brass Inner Frame (Grimoire / Parchment unmaximized only) */}
      {!isModernTavernSurface && !isWindowMaximized && (
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-[5px] rounded-[12px] border border-[#C5A265]/28"
        />
      )}

      {/* Compact Book / Adaptive Stage Header */}
      <TheaterTopBar
        activeSession={activeSession}
        activeCard={activeCard}
        activePreset={activePreset}
        sessionsCount={sessions.length}
        cardGalleryCount={cardGalleryCount}
        storyNodesCount={storyNodes.length}
        totalPages={totalPages}
        effectiveRenderPipeline={effectiveRenderPipeline}
        activeStageTheme={activeStageTheme}
        cardAccentPalette={cardAccentPalette}
        isModernTavernSurface={isModernTavernSurface}
        isDarkResolvedSurface={isDarkResolvedSurface}
        effectiveProvider={effectiveProvider}
        effectiveModel={effectiveModel}
        isCustomModelOverride={isCustomModelOverride}
        activeModelProfile={activeModelProfile}
        globalReasonModel={runtimeConfig?.reason_primary?.model}
        availableModelGroups={availableModelGroups}
        typography={typography}
        cardRenderModePref={cardRenderModePref}
        autoDetectedTavernFrontend={autoDetectedTavernFrontend}
        presetHasHtmlSkinRegexes={presetHasHtmlSkinRegexes}
        effectiveHidePresetHtmlSkins={effectiveHidePresetHtmlSkins}
        tavernShowLeftFolio={tavernShowLeftFolio}
        tavernStreamMode={tavernStreamMode}
        effectiveStatusDockOpen={effectiveStatusDockOpen}
        modelMenuOpen={modelMenuOpen}
        setModelMenuOpen={setModelMenuOpen}
        viewMenuOpen={viewMenuOpen}
        setViewMenuOpen={setViewMenuOpen}
        drawerOpen={drawerOpen}
        notesOpen={notesOpen}
        galleryOpen={galleryOpen}
        codexOpen={codexOpen}
        workshopOpen={workshopOpen}
        backlogOpen={backlogOpen}
        presetTuningOpen={presetTuningOpen}
        shortcutsHelpOpen={shortcutsHelpOpen}
        isWindowMaximized={isWindowMaximized}
        archiveRecommended={branchChronicleStats.archiveRecommended}
        hasSessionNotesIndicator={Boolean(
          activeSession?.authorNote?.trim() ||
            activeSession?.storySummary?.trim() ||
            branchChronicleStats.onBranch.length > 0,
        )}
        personaAnalyzerRunning={personaAnalyzerRunning}
        onToggleMaximizeWindow={handleToggleMaximizeWindow}
        onSelectSessionModel={(provider, model) => void handleSelectSessionModel(provider, model)}
        onOpenCodexModelConfig={(provider, model) => {
          if (!closeAllSubPanels("codex")) return;
          setCodexInitialModelTarget({ provider, model });
          setCodexInitialSection("models");
          setCodexOpen(true);
        }}
        onSetCardRenderMode={(mode) => void handleSetCardRenderMode(mode)}
        onSetCardStageTheme={handleSetCardStageTheme}
        onSetPresetHtmlSkinMode={(mode) => {
          setPresetHtmlSkinMode(mode);
          try {
            localStorage.setItem("elaina_theater_preset_html_skin_mode", mode);
          } catch {
            // ignore
          }
        }}
        onPatchTypography={patchTypography}
        onAdjustFontSize={handleAdjustFontSize}
        onToggleTavernShowLeftFolio={() => {
          setTavernShowLeftFolio((prev) => {
            const next = !prev;
            try {
              localStorage.setItem("elaina_theater_tavern_show_left_folio", next ? "1" : "0");
            } catch {
              // ignore
            }
            return next;
          });
        }}
        onToggleTavernStreamMode={() => {
          setTavernStreamMode((prev) => {
            const next = !prev;
            try {
              localStorage.setItem("elaina_theater_tavern_stream_mode", next ? "1" : "0");
            } catch {
              // ignore
            }
            return next;
          });
        }}
        onToggleStatusDock={handleToggleStatusDock}
        onOpenPresetTuning={() => toggleSubPanel("presetTuning")}
        onOpenSPresetCodex={() => {
          if (!closeAllSubPanels("codex")) return;
          setCodexInitialSection("presets");
          setCodexInitialPresetSubTab("spreset");
          setCodexOpen(true);
        }}
        onToggleDrawer={() => toggleSubPanel("drawer")}
        onToggleNotes={() => toggleSubPanel("notes")}
        onToggleGallery={() => toggleSubPanel("gallery")}
        onToggleCodex={(sec) => {
          theaterFoley.playDrawerRustle();
          toggleSubPanel("codex", { codexSection: sec });
        }}
        onToggleWorkshop={() => {
          theaterFoley.playDrawerRustle();
          toggleSubPanel("workshop");
        }}
        onToggleBacklog={() => toggleSubPanel("branchTree")}
        onToggleShortcutsHelp={() => toggleSubPanel("shortcutHelp")}
        onCloseWindow={handleCloseWindow}
        onShowNotice={showNotice}
      />

      {/* Editorial Toast Notice */}
      {notice && (
        <div
          role="status"
          className="absolute top-14 left-1/2 -translate-x-1/2 z-50 px-4 py-1.5 rounded-full bg-[#FBF7EE] border border-[#C5A265]/75 text-xs font-medium text-[#2F231D] shadow-[0_8px_22px_rgba(68,50,30,0.18)]"
        >
          {notice}
        </div>
      )}

      {/* Drag-and-Drop Overlay for SillyTavern PNG / JPG / WebP / JSON / CHARX */}
      {dragOver && (
        <div className="absolute inset-0 z-50 bg-[#F9F4E8]/96 border-2 border-dashed border-[#B08A4E] m-4 rounded-2xl flex flex-col items-center justify-center gap-2 text-[#2F231D]">
          <div style={{ fontFamily: "var(--font-display)" }} className="text-lg font-semibold text-[#7A5628]">
            松开即可导入酒馆角色卡 (PNG / CHARX / JPEG / WebP / JSON)
          </div>
          <div className="text-xs text-[#6B5D51]">
            自动解压多表情差分立绘、CBS 宏与内置 Lorebook 世界书，默认开启严格记忆隔离
          </div>
        </div>
      )}

      {/* Open Double-Page (or Full-Width Tavern Stage / 3-Column Dock) Book Spread */}
      {(() => {
        const showLeftFolio =
          effectiveRenderPipeline !== "tavern_compat" || tavernShowLeftFolio;
        const isZeroChromeCanvas =
          effectiveRenderPipeline === "tavern_compat" && !showLeftFolio;
        return (
      <div
        className={`theater-book-spread relative z-10 flex-1 min-h-0 overflow-hidden ${
          effectiveStatusDockOpen ? "has-status-dock" : ""
        } ${!showLeftFolio ? "no-left-folio" : ""} ${
          isZeroChromeCanvas ? "tavern-canvas-stage" : ""
        }`}
      >
        {/* LEFT FOLIO PAGE: Shown in Grimoire mode (and optionally in Tavern Compat via View menu) */}
        {showLeftFolio && (
          <TheaterLeftFolio
            activeCard={activeCard}
            activeSession={activeSession}
            theaterSnapshot={theaterSnapshot}
            currentBeat={currentBeat}
            backgroundSrc={backgroundSrc}
            washGradient={washGradient}
            effectiveWeather={effectiveWeather}
            spriteSrc={spriteSrc}
            avatarSrc={avatarSrc}
            isNarrator={isNarrator}
            audioPlaying={audioPlaying}
            mouthSignal={mouthSignalRef.current}
            onCardContextMenu={handleCardContextMenu}
            onOpenWorldbookInspector={() => {
              if (!closeAllSubPanels("codex")) return;
              setCodexInitialSection("inspector");
              setCodexOpen(true);
            }}
          />
        )}

        {/* RIGHT FOLIO PAGE: Expanded Reading Surface + Compact Single-Line Rubric + End-of-Page Choices */}
        <section
          className={`group/page theater-folio-right flex flex-col min-h-0 ${
            effectiveRenderPipeline === "tavern_compat"
              ? "tavern-compat-surface pt-1.5 pb-1.5 px-2.5 gap-1"
              : "pt-2 pb-2 pl-5 pr-4 gap-1.5"
          }`}
        >
          {/* Translucent Parchment Sheen Sweep During Page Turn (clipped strictly to right page) */}
          {pageFlipMode === "chapter" || pageFlipMode === "chapter-back" ? (
            <div aria-hidden="true" className="pointer-events-none absolute inset-0 overflow-hidden z-[18]">
              <div
                className={`theater-page-sheen ${
                  pageFlipMode === "chapter-back" ? "sweep-back" : "sweep-forward"
                }`}
              />
            </div>
          ) : null}

          {/* Center-Spine Linear Silk-Thread Bookmark Rail Scrubber (Grimoire spread only; hidden on zero-chrome/modern tavern stages) */}
          {!isZeroChromeCanvas && !isModernTavernSurface && (
            <TheaterBookmarkRail
              entries={chapterIndexEntries}
              activeIndex={activePageIndex}
              onSelectPage={jumpToPage}
              onOpenChapterJump={() => setChapterJumpOpen(true)}
            />
          )}

          {/* Compact Single-Line Literary Rubric Header */}
          <TheaterChapterBar
            isZeroChromeCanvas={isZeroChromeCanvas}
            isModernTavernSurface={isModernTavernSurface}
            isDarkResolvedSurface={isDarkResolvedSurface}
            showLeftFolio={showLeftFolio}
            sending={sending}
            activePageIndex={activePageIndex}
            totalPages={totalPages}
            displayedPageNumber={displayedPageNumber}
            displayedTotalPages={displayedTotalPages}
            classifiedActiveOpenings={classifiedActiveOpenings}
            currentOpeningGreetingIndex={currentOpeningGreetingIndex}
            switchingGreeting={switchingGreeting}
            activeSession={activeSession}
            activeCard={activeCard}
            avatarSrc={avatarSrc}
            spriteSrc={spriteSrc}
            currentBeat={currentBeat}
            currentStoryNode={currentStoryNode}
            currentNodeSiblings={currentNodeSiblings}
            currentSiblingIdx={currentSiblingIdx}
            editingNodeId={editingNodeId}
            storyNodesCount={storyNodes.length}
            chapterIndexEntries={chapterIndexEntries}
            isViewingHistory={isViewingHistory}
            onFlipToPreviousPage={flipToPreviousPage}
            onFlipToNextPage={flipToNextPage}
            onOpenChapterJump={() => {
              if (!closeAllSubPanels("chapterJump")) return;
              setChapterJumpOpen(true);
            }}
            onSwitchOpeningGreeting={(idx) => void handleSwitchOpeningGreeting(idx)}
            onOpenOpeningPicker={(card) => {
              if (!closeAllSubPanels("openingPicker")) return;
              setOpeningPickerState({ card, mode: "switch_current" });
            }}
            onOpenWorldbookInspector={() => {
              if (!closeAllSubPanels("codex")) return;
              setCodexInitialSection("inspector");
              setCodexOpen(true);
            }}
            onSelectTreeNode={(nodeId, keepPage) => void handleSelectTreeNode(nodeId, keepPage)}
            onStartEditCurrentPage={handleStartEditCurrentPage}
            onContinueCurrentPage={() => void handleContinueCurrentPage()}
            onRegenerateCurrentPage={() => void handleRegenerateCurrentPage()}
            onRequestDeleteChapter={requestDeleteChapter}
            readerStatus={theaterReader.status}
            onToggleReadPage={theaterReader.startPage}
          />

          {/* Compact Full-Session Search Strip (`Ctrl+F`) */}
          <TheaterSessionSearchBar
            open={searchOpen}
            query={searchQuery}
            matches={searchMatches}
            activeMatchIndex={searchMatchIdx}
            onQueryChange={setSearchQuery}
            onPrev={() => jumpToSearchMatch(searchMatchIdx - 1)}
            onNext={() => jumpToSearchMatch(searchMatchIdx + 1)}
            onJumpToMatch={(idx) => jumpToSearchMatch(idx)}
            onClose={() => setSearchOpen(false)}
          />

          {/* Manuscript Reading Surface: Expanded Scroll Area with End-of-Page Choices */}
          <div
            ref={manuscriptScrollRef}
            onPointerDown={handleManuscriptPointerDown}
            onClick={handleManuscriptClick}
            onContextMenu={handleManuscriptContextMenu}
            onWheel={handleManuscriptWheel}
            onScroll={(e) => {
              const el = e.currentTarget;
              lastKnownScrollTopRef.current = el.scrollTop;
              isUserNearBottomRef.current =
                el.scrollHeight - el.scrollTop - el.clientHeight < 96;
              if (selectionAnchor) clearSelectionPopover();
            }}
            className={`theater-manuscript-leaf flex-1 min-h-0 overflow-y-auto overflow-x-hidden pr-1.5 select-text cursor-text flex flex-col justify-between ${
              pageFlipMode === "chapter"
                ? "turn-forward"
                : pageFlipMode === "chapter-back"
                  ? "turn-back"
                  : pageFlipMode === "leaf"
                    ? "turn-soft"
                    : ""
            }`}
          >
            <TheaterManuscriptStage
              effectiveRenderPipeline={effectiveRenderPipeline}
              isModernTavernSurface={isModernTavernSurface}
              isDarkResolvedSurface={isDarkResolvedSurface}
              activeStageTheme={activeStageTheme}
              cardAccentPalette={cardAccentPalette}
              typography={typography}
              activeSession={activeSession}
              activeCard={activeCard}
              activePersonaName={activePersonaName}
              displayedStageTurn={displayedStageTurn}
              currentStoryNode={currentStoryNode}
              editingNodeId={editingNodeId}
              editUserDraft={editUserDraft}
              setEditUserDraft={setEditUserDraft}
              editProseDraft={editProseDraft}
              setEditProseDraft={setEditProseDraft}
              savingEdit={savingEdit}
              onCancelEdit={() => setEditingNodeId(null)}
              onSaveEditCurrentPage={() => void handleSaveEditCurrentPage()}
              sessionHelperScripts={sessionHelperScripts}
              widgetSeedContext={widgetSeedContext}
              tavernStreamMode={tavernStreamMode}
              isViewingHistory={isViewingHistory}
              activePageIndex={activePageIndex}
              displayedPageNumber={displayedPageNumber}
              streamHistoryPages={streamHistoryPages}
              tavernDisplayRegexScripts={tavernDisplayRegexScripts}
              activeWorldbookGlossTerms={activeWorldbookGlossTerms}
              displayedUserPrompt={displayedUserPrompt}
              effectiveThinkingText={effectiveThinkingText}
              isWaitingFirstStreamBeat={isWaitingFirstStreamBeat}
              hasPresetManagedThinkingUi={hasPresetManagedThinkingUi}
              thinkingExpanded={thinkingExpanded}
              setThinkingExpanded={setThinkingExpanded}
              stopping={stopping}
              spresetPhase={spresetPhase}
              onStopGeneration={() => void handleStopGeneration()}
              parsedRevealedBeats={parsedRevealedBeats}
              clampedBeatIndex={clampedBeatIndex}
              currentBeat={currentBeat}
              currentBeatsLength={currentBeats.length}
              activeTurnRawSource={activeTurnRawSource}
              activeTurnDisplayText={activeTurnDisplayText}
              isLiveStreamingTurn={isLiveStreamingTurn}
              revealNonce={revealNonce}
              onBeatRevealDone={setBeatRevealDone}
              onStartEditCurrentPage={handleStartEditCurrentPage}
              activeNodeStatData={activeNodeStatData}
              frontispieceStatusBlocks={frontispieceStatusBlocks}
              totalFrontispieceStatusFields={totalFrontispieceStatusFields}
              showWideFooterStatusBar={showWideFooterStatusBar}
              leftStatusExpanded={leftStatusExpanded}
              onToggleStatusExpanded={() => setLeftStatusExpanded((v) => !v)}
              leftDossierView={leftDossierView}
              onChangeDossierView={setLeftDossierView}
              wideWidgetModalOpen={wideWidgetModalOpen}
              onOpenWideStatusModal={() => {
                if (!closeAllSubPanels("wideStatus")) return;
                setWideWidgetModalOpen(true);
              }}
              activeFloorDepth={activeFloorDepth}
              preparedActiveTavernPage={preparedActiveTavernPage}
              dockedStatusIframeActive={dockedStatusIframeActive}
              currentClassifiedOpening={currentClassifiedOpening}
              classifiedActiveOpeningsCount={classifiedActiveOpenings.length}
              onOpenOpeningPicker={(card) => {
                if (!closeAllSubPanels("openingPicker")) return;
                setOpeningPickerState({ card, mode: "switch_current" });
              }}
              onSetCardRenderMode={(mode) => void handleSetCardRenderMode(mode)}
              onUpdateStatData={handleWidgetUpdateStatDataStable}
              onSetMessage={handleWidgetSetMessageStable}
              onCreateMessages={handleWidgetCreateMessages}
              onSendText={handleWidgetSendText}
              onSetInput={handleWidgetSetInputStable}
              onNotice={handleWidgetNoticeStable}
              onSessionUpdated={handleWidgetSessionUpdatedStable}
              onWorldbooksUpdated={handleWidgetWorldbooksUpdatedStable}
              onGlobalVarsUpdated={handleWidgetGlobalVarsUpdatedStable}
              onPresetUpdated={handleWidgetPresetUpdatedStable}
              onCardUpdated={handleWidgetCardUpdatedStable}
              onGlobalRegexUpdated={handleWidgetGlobalRegexUpdatedStable}
              onTriggerContinue={handleWidgetTriggerContinueStable}
              onStreamJumpToPage={handleStreamJumpToPageStable}
              cgGenerating={cgGenerating}
              drawingDraft={drawingDraft}
              onOpenCgOverlay={(path) => setCgOverlayPath(path)}
              onOpenCgStudio={() => void handleOpenCgStudio()}
              onGenerateCg={(opts) => void handleGenerateCg(opts)}
              activeReaderParagraphIndex={theaterReader.activeParagraphIndex}
              readerPlaying={theaterReader.status === "playing"}
              onStartReadFromParagraph={theaterReader.startFromParagraph}
            />
          </div>

          {/* Floating Narrative Reader Bar (rendered only while reading is active) */}
          <TheaterReaderBar
            reader={theaterReader}
            isModernTavernSurface={isModernTavernSurface}
            isDarkResolvedSurface={isDarkResolvedSurface}
          />

          {/* Isolated Composer (Tilted Quill in Grimoire / Clean Modern Composer in Adaptive Tavern Compat) */}
          <TheaterQuillComposer
            disabled={!activeSession}
            sending={sending}
            stopping={stopping}
            compact={effectiveRenderPipeline === "tavern_compat"}
            cleanModern={isZeroChromeCanvas}
            modernStage={isModernTavernSurface}
            collapsed={composerCollapsed}
            onToggleCollapsed={() => setComposerCollapsed((v) => !v)}
            restoreDraft={restoreComposerDraft}
            focusNonce={composerFocusNonce}
            placeholder={
              isModernTavernSurface
                ? isViewingHistory
                  ? `从第 ${displayedPageNumber} 幕分岔续写……`
                  : "输入对话或行动……"
                : isViewingHistory
                  ? `从第 ${displayedPageNumber} 页分岔续写新的走向……`
                  : "蘸墨写下你的话语或行动……"
            }
            footerLeft={composerFooterLeft}
            onSubmitText={handleComposerSubmit}
            onStop={() => void handleStopGeneration()}
          />
        </section>

        {/* Layer 3: Right Dockable World Ledger / Card HUD / Status Wing */}
        {effectiveStatusDockOpen && (
          <TheaterStatusDockWing
            activeSession={activeSession}
            displayedStageTurn={displayedStageTurn}
            resolvedDockTab={resolvedDockTab}
            hasMemoryLedgerContent={hasMemoryLedgerContent}
            frontispieceStatusBlocks={frontispieceStatusBlocks}
            statusWidgets={cardHtmlWidgets.statusWidgets}
            dockedStatusIframeActive={dockedStatusIframeActive}
            hasStatusDossierContent={hasStatusDossierContent}
            dockReloadCount={dockReloadCount}
            savingMemoryTables={savingMemoryTables}
            refreshingMemoryTables={refreshingMemoryTables}
            widgetSeedContext={widgetSeedContext}
            onSelectDockTab={setDockPanelTab}
            onSetLeftDossierView={setLeftDossierView}
            onIncrementDockReload={() => setDockReloadCount((c) => c + 1)}
            onOpenWideWidgetModal={() => setWideWidgetModalOpen(true)}
            onToggleStatusDock={handleToggleStatusDock}
            onUpdateMemoryTables={handleUpdateMemoryTables}
            onRefreshMemoryTables={handleRefreshMemoryTables}
            onOpenFullLedgerEditor={() => {
              setNotesTab("tables");
              setNotesOpen(true);
            }}
            onUpdateStatData={handleWidgetUpdateStatDataStable}
            onSetMessage={handleWidgetSetMessageStable}
            onCreateMessages={handleWidgetCreateMessages}
            onSendText={handleWidgetSendText}
            onSetInput={handleWidgetSetInputStable}
            onNotice={handleWidgetNoticeStable}
            onFallbackToGrimoire={() => void handleSetCardRenderMode("grimoire")}
            onSessionUpdated={handleWidgetSessionUpdatedStable}
            onWorldbooksUpdated={handleWidgetWorldbooksUpdatedStable}
            onGlobalVarsUpdated={handleWidgetGlobalVarsUpdatedStable}
            onTriggerContinue={handleWidgetTriggerContinueStable}
          />
        )}
      </div>
        );
      })()}

      <TheaterStageOverlays
        theaterSnapshot={theaterSnapshot}
        setTheaterSnapshot={setTheaterSnapshot}
        cards={cards}
        sessions={sessions}
        activeSession={activeSession}
        setActiveSession={setActiveSession}
        activeCard={activeCard}
        activePreset={activePreset}
        displayedStageTurn={displayedStageTurn}
        currentStoryNode={currentStoryNode}
        storyNodes={storyNodes}
        totalPages={totalPages}
        activePageIndex={activePageIndex}
        displayedPageNumber={displayedPageNumber}
        sending={sending}
        effectiveProvider={effectiveProvider}
        effectiveModel={effectiveModel}
        availableModelGroups={availableModelGroups}
        effectiveRenderPipeline={effectiveRenderPipeline}
        drawerOpen={drawerOpen}
        setDrawerOpen={setDrawerOpen}
        fileInputRef={fileInputRef}
        drawerSearch={drawerSearch}
        setDrawerSearch={setDrawerSearch}
        bookcaseData={bookcaseData}
        expandedCardIds={expandedCardIds}
        setExpandedCardIds={setExpandedCardIds}
        greetingSelections={greetingSelections}
        setGreetingSelections={setGreetingSelections}
        editingVoiceCardId={editingVoiceCardId}
        setEditingVoiceCardId={setEditingVoiceCardId}
        voiceDraftMode={voiceDraftMode}
        setVoiceDraftMode={setVoiceDraftMode}
        voiceDraftModel={voiceDraftModel}
        setVoiceDraftModel={setVoiceDraftModel}
        voiceDraftLang={voiceDraftLang}
        setVoiceDraftLang={setVoiceDraftLang}
        voiceDraftRefAudio={voiceDraftRefAudio}
        setVoiceDraftRefAudio={setVoiceDraftRefAudio}
        confirmDeleteSessionId={confirmDeleteSessionId}
        setConfirmDeleteSessionId={setConfirmDeleteSessionId}
        renamingSessionId={renamingSessionId}
        setRenamingSessionId={setRenamingSessionId}
        renameSessionDraft={renameSessionDraft}
        setRenameSessionDraft={setRenameSessionDraft}
        confirmDeleteCardId={confirmDeleteCardId}
        setConfirmDeleteCardId={setConfirmDeleteCardId}
        onImportFiles={handleImportFiles}
        onToggleMemoryScope={handleToggleMemoryScope}
        onToggleFlowback={handleToggleFlowback}
        onRefreshCatalog={refreshTheaterCatalog}
        onSelectSession={handleSelectSession}
        onCreateSessionForCard={handleCreateSessionForCard}
        onEnsureFullCard={ensureFullCard}
        onRenameSession={handleRenameSession}
        onDeleteSession={handleDeleteSession}
        onDeleteCard={handleDeleteCard}
        onSaveCardVoice={handleSaveCardVoice}
        backlogOpen={backlogOpen}
        setBacklogOpen={setBacklogOpen}
        onBranchTreeSelect={handleBranchTreeSelect}
        onBranchTreeDelete={handleBranchTreeDelete}
        notesOpen={notesOpen}
        setNotesOpen={setNotesOpen}
        notesTab={notesTab}
        setNotesTab={setNotesTab}
        branchChronicleStats={branchChronicleStats}
        compactionDraft={compactionDraft}
        setCompactionDraft={setCompactionDraft}
        archivingBatch={archivingBatch}
        consolidatingChronicles={consolidatingChronicles}
        editingChronicleId={editingChronicleId}
        setEditingChronicleId={setEditingChronicleId}
        editingChronicleTitle={editingChronicleTitle}
        setEditingChronicleTitle={setEditingChronicleTitle}
        editingChronicleContent={editingChronicleContent}
        setEditingChronicleContent={setEditingChronicleContent}
        savingMemoryTables={savingMemoryTables}
        refreshingMemoryTables={refreshingMemoryTables}
        savingNotes={savingNotes}
        summarizingSession={summarizingSession}
        notePersonaDraft={notePersonaDraft}
        setNotePersonaDraft={setNotePersonaDraft}
        noteUserNameOverrideDraft={noteUserNameOverrideDraft}
        setNoteUserNameOverrideDraft={setNoteUserNameOverrideDraft}
        noteDepthDraft={noteDepthDraft}
        setNoteDepthDraft={setNoteDepthDraft}
        noteRoleDraft={noteRoleDraft}
        setNoteRoleDraft={setNoteRoleDraft}
        noteAuthorDraft={noteAuthorDraft}
        setNoteAuthorDraft={setNoteAuthorDraft}
        noteSummaryDraft={noteSummaryDraft}
        setNoteSummaryDraft={setNoteSummaryDraft}
        onUpdateMemoryTables={handleUpdateMemoryTables}
        onRefreshMemoryTables={handleRefreshMemoryTables}
        onArchiveBatch={handleArchiveBatch}
        onConsolidateChronicles={handleConsolidateChronicles}
        onToggleChronicleHide={handleToggleChronicleHide}
        onSaveChronicleEdit={handleSaveChronicleEdit}
        onPromoteChronicle={handlePromoteChronicle}
        onDeleteChronicle={handleDeleteChronicle}
        onSummarizeCurrentSession={handleSummarizeCurrentSession}
        onSaveStoryNotes={handleSaveStoryNotes}
        personaAnalyzerRunning={personaAnalyzerRunning}
        personaAnalyzerSaving={personaAnalyzerSaving}
        onUpdatePersonaAnalyzer={handleUpdatePersonaAnalyzer}
        onRunPersonaAnalyzer={handleRunPersonaAnalyzer}
        onUpdatePersonaDossierEntry={handleUpdatePersonaDossierEntry}
        workshopOpen={workshopOpen}
        setWorkshopOpen={setWorkshopOpen}
        workshopDirtyRef={workshopDirtyRef}
        setStreamingTurn={setStreamingTurn}
        setLiveAtmosphere={setLiveAtmosphere}
        setViewingPageIndex={setViewingPageIndex}
        setBeatIndex={setBeatIndex}
        triggerPageFlip={triggerPageFlip}
        codexOpen={codexOpen}
        setCodexOpen={setCodexOpen}
        codexInitialSection={codexInitialSection}
        setCodexInitialSection={setCodexInitialSection}
        codexInitialPresetSubTab={codexInitialPresetSubTab}
        setCodexInitialPresetSubTab={setCodexInitialPresetSubTab}
        codexInitialWorldbookSeed={codexInitialWorldbookSeed}
        setCodexInitialWorldbookSeed={setCodexInitialWorldbookSeed}
        codexInitialModelTarget={codexInitialModelTarget}
        setCodexInitialModelTarget={setCodexInitialModelTarget}
        cgStudioOpen={cgStudioOpen}
        setCgStudioOpen={setCgStudioOpen}
        drawingDraft={drawingDraft}
        setDrawingDraft={setDrawingDraft}
        compatibleDrawingProviders={compatibleDrawingProviders}
        globalImagePrimary={runtimeConfig?.image_primary}
        cgPromptDraft={cgPromptDraft}
        setCgPromptDraft={setCgPromptDraft}
        cgPromptUsedLlm={cgPromptUsedLlm}
        cgDraftingPrompt={cgDraftingPrompt}
        cgGenerating={cgGenerating}
        savingDrawingCfg={savingDrawingCfg}
        onDraftCgPrompt={handleDraftCgPrompt}
        onSaveDrawingConfig={handleSaveDrawingConfig}
        onGenerateCg={handleGenerateCg}
        wideWidgetModalOpen={wideWidgetModalOpen}
        setWideWidgetModalOpen={setWideWidgetModalOpen}
        hasStatusDossierContent={hasStatusDossierContent}
        leftDossierView={leftDossierView}
        setLeftDossierView={setLeftDossierView}
        totalFrontispieceStatusFields={totalFrontispieceStatusFields}
        frontispieceStatusBlocks={frontispieceStatusBlocks}
        statusWidgets={cardHtmlWidgets.statusWidgets}
        widgetSeedContext={widgetSeedContext}
        onUpdateStatData={handleWidgetUpdateStatDataStable}
        onSetMessage={handleWidgetSetMessageStable}
        onCreateMessages={handleWidgetCreateMessages}
        onSendText={handleWidgetSendText}
        onSetInput={handleWidgetSetInputStable}
        onNotice={handleWidgetNoticeStable}
        onFallbackToGrimoire={() => void handleSetCardRenderMode("grimoire")}
        onSessionUpdated={handleWidgetSessionUpdatedStable}
        onWorldbooksUpdated={handleWidgetWorldbooksUpdatedStable}
        onGlobalVarsUpdated={handleWidgetGlobalVarsUpdatedStable}
        onTriggerContinue={handleWidgetTriggerContinueStable}
        selectionAnchor={selectionAnchor}
        setSelectionAnchor={setSelectionAnchor}
        snippetSpeaking={isSelectionReaderActive}
        onCopyText={copyTextToClipboard}
        onQuoteSelectionToComposer={handleQuoteSelectionToComposer}
        onRewriteSelectionWithDirector={handleRewriteSelectionWithDirector}
        onAppendSelectionToNotes={handleAppendSelectionToNotes}
        onAddSelectionToWorldbook={handleAddSelectionToWorldbook}
        onSpeakSelectionSnippet={handleSpeakSelectionSnippet}
        contextMenu={contextMenu}
        setContextMenu={setContextMenu}
        chapterJumpOpen={chapterJumpOpen}
        setChapterJumpOpen={setChapterJumpOpen}
        chapterIndexEntries={chapterIndexEntries}
        deletingChapter={deletingChapter}
        onJumpToPage={jumpToPage}
        onRequestDeleteChapter={requestDeleteChapter}
        pendingDeleteChapter={pendingDeleteChapter}
        setPendingDeleteChapter={setPendingDeleteChapter}
        onDeleteTreeNode={handleDeleteTreeNode}
        shortcutsHelpOpen={shortcutsHelpOpen}
        setShortcutsHelpOpen={setShortcutsHelpOpen}
        openingPickerState={openingPickerState}
        setOpeningPickerState={setOpeningPickerState}
        classifiedActiveOpenings={classifiedActiveOpenings}
        currentOpeningGreetingIndex={currentOpeningGreetingIndex}
        switchingGreeting={switchingGreeting}
        onSwitchOpeningGreeting={handleSwitchOpeningGreeting}
        galleryOpen={galleryOpen}
        setGalleryOpen={setGalleryOpen}
        cardGalleryItems={cardGalleryItems}
        localGalleryScan={localGalleryScan}
        setLocalGalleryScan={setLocalGalleryScan}
        loadingLocalGallery={loadingLocalGallery}
        galleryAutoCacheOn={galleryAutoCacheOn}
        setGalleryAutoCacheOn={setGalleryAutoCacheOn}
        galleryDownloadProgress={galleryDownloadProgress}
        galleryDownloadCancelRef={galleryDownloadCancelRef}
        onDownloadGalleryUrls={handleDownloadGalleryUrls}
        onRefreshLocalGallery={refreshLocalGallery}
        lightboxState={lightboxState}
        setLightboxState={setLightboxState}
        presetTuningOpen={presetTuningOpen}
        setPresetTuningOpen={setPresetTuningOpen}
        savingPresetTuning={savingPresetTuning}
        setSavingPresetTuning={setSavingPresetTuning}
        cgOverlayPath={cgOverlayPath}
        setCgOverlayPath={setCgOverlayPath}
        showNotice={showNotice}
      />
    </div>
  );
}
