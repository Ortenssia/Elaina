import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { commandBus } from "../../Service/commandBus";
import {
  broadcastTheaterHostEvent,
  purgeSandboxProxyCache,
  subscribeTheaterHostEvents,
} from "../../Service/theaterBridgeHost";
import { createMouthSignal } from "../../Service/mouthSignal";
import { filterEnabledProviderModels } from "../../Service/settings/modelCatalogState";
import {
  detectCardHasTavernFrontend,
  findMatchingModelProfile,
  inferTheaterWeather,
  inferUniversalStatusTheme,
  isTheaterNarratorSpeaker,
  resolveActiveBranchUniversalState,
  resolveCardExpressionSprite,
  resolveTheaterRenderPipeline,
  theaterApi,
  type TheaterCharacterCard,
  type TheaterChronicleEntry,
  type TheaterCompactionSettings,
  type TheaterMemoryTable,
  type TheaterNarrativePerspectiveMode,
  type TheaterPersonaAnalyzerConfig,
  type TheaterPreset,
  type TheaterRenderMode,
  type TheaterSession,
  type TheaterSessionSummary,
  type TheaterStageBeat,
  type TheaterStateSnapshot,
  type TheaterStoryNode,
  type TheaterTurnMetrics,
  type TheaterUniversalResolvedTheme,
  type TheaterUniversalStatusConfig,
  type TheaterUniversalStatusUpdateMode,
  type TheaterUniversalTheme,
  type TheaterUniversalWorldState,
  type TheaterVoiceBinding,
  type TheaterWeatherKind,
  type TheaterWorldbook,
} from "../../Service/theaterApi";
import { theaterPresetRuntimeHost } from "../../Service/theaterPresetRuntimeHost";
import { confirmTheaterAction } from "./theaterConfirmStore";
import { TheaterConfirmDialogHost } from "./overlays/TheaterConfirmDialogHost";
import {
  THEATER_OPEN_GLOSS_TARGET_EVENT,
  type TheaterOpenGlossTargetDetail,
} from "./TheaterStyledRun";
import type { CodexSection } from "./TheaterCodexView";
import {
  classifyCardOpenings,
  findMatchingHostOpeningScript,
  findMatchingHostStatusScript,
} from "./openingGreetings";
import { getActiveLocalGallerySandboxMap } from "./cardGallery";
import { theaterAmbientAudio } from "./theaterAmbientAudio";
import { theaterFoley } from "./theaterFoley";
import {
  extractSessionEntityGlossTerms,
  extractTheaterNativeSparks,
  extractTheaterStatusBlocks,
  type TheaterStatusBlock,
  type TheaterStatusDisplayPlacement,
  type TheaterStatusExtractMode,
  type TheaterWorldbookGlossTerm,
} from "./theaterRichText";
import {
  buildWidgetSeedChatMessages,
  buildWidgetSeedContext,
} from "./TheaterHtmlWidget";
import {
  buildHostMountSlotWidgetHtml,
  findMatchingInteractiveMountScripts,
} from "./renderers/hostMountRouter";
import { isStaticCssOnlyHtmlMarkup } from "./renderers/theaterDisplayRegex";
import {
  scriptProducesHtmlSkinWidget,
  type TavernCompatPreparedPage,
} from "./renderers/tavernCompatPipeline";
import type { GrimoireParsedBeat } from "./renderers/GrimoirePageRenderer";
import {
  buildCanonicalTheaterTurn,
  type CanonicalTheaterTurn,
} from "./renderers/theaterTurnPipeline";
import type { TheaterUniversalStatusBarHostProps } from "./renderers/TheaterUniversalStatusBar";
import type {
  SandboxSessionHydrationCapability,
} from "../../Sandbox/types";
import type { TheaterStageSurfaceTheme } from "../../Sandbox/themeTokens";
import { useTheaterCardAccent } from "./hooks/useTheaterCardAccent";
import {
  parchmentWashForMood,
  upsertSessionSummaryLocal,
  type StagePageEntry,
} from "./theaterReadingHelpers";
import { buildTheaterResumeSnapshot } from "./theaterResumeSnapshot";
import { TheaterQuillComposer } from "./TheaterQuillComposer";
import { TheaterBookmarkRail } from "./TheaterBookmarkRail";
import { TheaterTopBar } from "./TheaterTopBar";
import { TheaterChapterBar } from "./TheaterChapterBar";
import { worldbookMatchesCardLinks } from "./theaterAssetBadges";
import { TheaterComposerToolbar } from "./TheaterComposerToolbar";
import {
  loadQuickReplySets,
  subscribeQuickReplySets,
  TheaterQuickReplyBar,
  type QuickReplyEntry,
} from "./TheaterQuickReplyBar";
import { TheaterManuscriptStage } from "./TheaterManuscriptStage";
import {
  buildHostOpeningScriptWidgetHtml,
  buildHostStatusScriptWidgetHtml,
  type TheaterFragmentHydrator,
  type TheaterScriptShortcutItem,
} from "./TheaterSessionScriptHost";
import type { TheaterReaderBarProps } from "./TheaterReaderBar";
import { TheaterStageOverlays } from "./TheaterStageOverlays";
import { TheaterSharedStylesContext } from "./TheaterSharedStylesContext";

const TheaterLeftFolio = React.lazy(() =>
  import("./TheaterLeftFolio").then((m) => ({ default: m.TheaterLeftFolio })),
);
const TheaterStatusDockWing = React.lazy(() =>
  import("./TheaterStatusDockWing").then((m) => ({ default: m.TheaterStatusDockWing })),
);
const TheaterReaderBarLazy = React.lazy(() =>
  import("./TheaterReaderBar").then((m) => ({ default: m.TheaterReaderBar })),
);
const TheaterReaderBar: React.FC<TheaterReaderBarProps> = (props) =>
  props.reader.status === "idle" ? null : (
    <React.Suspense fallback={null}>
      <TheaterReaderBarLazy {...props} />
    </React.Suspense>
  );
import { useTheaterEventStream } from "./hooks/useTheaterEventStream";
import { theaterStreamStore } from "./hooks/theaterStreamStore";
import { useTheaterGalleryCache } from "./hooks/useTheaterGalleryCache";
import { useTheaterPersonaState } from "./hooks/useTheaterPersonaState";
import {
  createTheaterWarmCache,
  useTheaterSessionController,
  type TheaterWarmModuleCache,
} from "./hooks/useTheaterSessionController";
import {
  resolveActiveLeafStoryNode,
  useTheaterTurnRunner,
} from "./hooks/useTheaterTurnRunner";
import { useTheaterDrawingController } from "./hooks/useTheaterDrawingController";
import { resolveAudioSrc, useTheaterReader } from "./hooks/useTheaterReader";
import { useTheaterContextMenus } from "./hooks/useTheaterContextMenus";
import { useTheaterEditContextMenu } from "./hooks/useTheaterEditContextMenu";
import { useTheaterKeyboardShortcuts } from "./hooks/useTheaterKeyboardShortcuts";
import {
  TheaterSessionSearchBar,
  type TheaterChapterIndexEntry,
  type TheaterSearchMatch,
  type TheaterSelectionAnchor,
} from "./TheaterInteractionOverlays";
import {
  resolveTurnCostUsd,
  saveTheaterTypographyConfig,
  subscribeTheaterTypography,
  type TheaterTypographyConfig,
} from "./theaterTypography";
import {
  shallowEqual,
  theaterCatalogStore,
  theaterMemoryStore,
  theaterOverlayStore,
  theaterReaderStore,
  theaterSessionStore,
  theaterVisualStore,
  useSyncTheaterCatalogBridge,
  useSyncTheaterMemoryBridge,
  useSyncTheaterReaderDossier,
  useSyncTheaterSessionBridge,
  useSyncTheaterVisualBridge,
  useTheaterCatalogStore,
  useTheaterMemoryStore,
  useTheaterOverlayWindowState,
  useTheaterReaderWindowState,
  useTheaterSessionWindowState,
} from "./stores";
import {
  isTheaterMobileRuntime,
  useIsCompactViewport,
} from "./utils/mobileRuntime";
import "./TheaterFolio.css";

type TheaterSubPanelId =
  | "drawer"
  | "consciousness"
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
  | "cgStudio"
  | "sync";

const theaterWarmCache: TheaterWarmModuleCache = createTheaterWarmCache();

const EMPTY_HYDRATION_CAPABILITY: SandboxSessionHydrationCapability = {
  hasDomObserver: false,
  hasRenderListener: false,
  injectedStyleCount: 0,
};

const EMPTY_WORLDBOOK_GLOSS_TERMS: TheaterWorldbookGlossTerm[] = [];

export default function TheaterWindow() {
  const isMobileRuntime = useMemo(() => isTheaterMobileRuntime(), []);
  const isCompactViewport = useIsCompactViewport();

  // Domain 1: Session & turn-lifecycle external store
  const {
    streamingTurn,
    liveAtmosphere,
    sending,
    stopping,
    spresetPhase,
    universalStatusRunning,
    universalStatusSaving,
    runtimeConfig,
    modelCatalog,
    isWindowMaximized,
    pcPeerStatus,
    pcRemoteTtsReady,
  } = useTheaterSessionWindowState();
  const {
    setStreamingTurn,
    setLiveAtmosphere,
    setSending,
    setStopping,
    setSpresetPhase,
    setUniversalStatusRunning,
    setUniversalStatusSaving,
    setRuntimeConfig,
    setModelCatalog,
    setIsWindowMaximized,
    setPcPeerStatus,
    setPcRemoteTtsReady,
  } = theaterSessionStore;
  const canUseTts = !isMobileRuntime || (pcPeerStatus === "online" && pcRemoteTtsReady);
  const [mobileOnboardingDismissed, setMobileOnboardingDismissed] = useState(false);

  // Domain 2: Overlay/drawer/modal visibility, popovers, search & toast store
  const {
    drawerOpen,
    backlogOpen,
    consciousnessOpen,
    notesOpen,
    notesTab,
    workshopOpen,
    codexOpen,
    codexInitialSection,
    codexInitialPresetSubTab,
    wideWidgetModalOpen,
    chapterJumpOpen,
    shortcutsHelpOpen,
    presetTuningOpen,
    syncOpen,
    openingPickerState,
    selectionAnchor,
    contextMenu,
    modelMenuOpen,
    viewMenuOpen,
    directorPopoverOpen,
    sparksPopoverOpen,
    toolkitMenuOpen,
    metricsPopoverOpen,
    closeLocalPopoversNonce,
    localPopoverCount,
    searchOpen,
    searchQuery,
    searchMatchIdx,
    notice,
    dragOver,
  } = useTheaterOverlayWindowState();
  const {
    setDrawerOpen,
    setBacklogOpen,
    setConsciousnessOpen,
    setNotesOpen,
    setNotesTab,
    setWorkshopOpen,
    setCodexOpen,
    setCodexInitialSection,
    setCodexInitialPresetSubTab,
    setCodexInitialWorldbookSeed,
    setCodexInitialWorldbookJump,
    setCodexInitialModelTarget,
    setWideWidgetModalOpen,
    setChapterJumpOpen,
    setShortcutsHelpOpen,
    setPresetTuningOpen,
    setSyncOpen,
    setSyncAutoStartScanner,
    setOpeningPickerState,
    setSelectionAnchor,
    setContextMenu,
    setModelMenuOpen,
    setViewMenuOpen,
    setDirectorPopoverOpen,
    setSparksPopoverOpen,
    setToolkitMenuOpen,
    setMetricsPopoverOpen,
    setCloseLocalPopoversNonce,
    setSearchOpen,
    setSearchQuery,
    setSearchMatchIdx,
    setDragOver,
  } = theaterOverlayStore;

  // Domain 3: Memory / Notes / Chronicles / Consciousness store
  // (Draft inputs stay isolated in NotesDrawerSlot so typing never re-renders TheaterWindow.)
  const {
    consciousnessSavingLocal,
    savingMemoryTables,
    refreshingMemoryTables,
    compactionKeepRecent,
    compactionBatchSize,
  } = useTheaterMemoryStore(
    (s) => ({
      consciousnessSavingLocal: s.consciousnessSavingLocal,
      savingMemoryTables: s.savingMemoryTables,
      refreshingMemoryTables: s.refreshingMemoryTables,
      compactionKeepRecent: s.compactionDraft.keepRecentRawChapters,
      compactionBatchSize: s.compactionDraft.archiveBatchSize,
    }),
    shallowEqual,
  );
  const {
    setConsciousnessSavingLocal,
    setSavingMemoryTables,
    setRefreshingMemoryTables,
    setNoteAuthorDraft,
    setNoteDepthDraft,
    setNoteRoleDraft,
    setNoteSummaryDraft,
    setCompactionDraft,
    setArchivingBatch,
    setConsolidatingChronicles,
    setEditingChronicleId,
    setSavingNotes,
    setSummarizingSession,
  } = theaterMemoryStore;

  // Domain 4: Reader pagination, audio/foley, typography & stage layout preferences store
  const {
    typography,
    tavernStreamMode,
    tavernShowLeftFolio,
    grimoireLeftFolioCollapsed,
    composerCollapsed,
    presetHtmlSkinMode,
    cardStageThemes,
    statusDockOpenByCard,
    dockWidthByCard,
    multiSpeakerEnabled,
    quickReplySets,
    quickReplyBarOpen,
    viewingPageIndex,
    continueAnchor,
    beatIndex,
    beatRevealDone,
    revealNonce,
    pageFlipMode,
    autoPlay,
    voiceOn,
    audioPlaying,
    zenMode,
    zenComposerExpanded,
    dockPanelTab,
    dockReloadCount,
    leftStatusExpanded,
    dossierViewOverride,
    thinkingExpanded,
  } = useTheaterReaderWindowState();
  const {
    setTypography,
    setTavernStreamMode,
    setTavernShowLeftFolio,
    setGrimoireLeftFolioCollapsed,
    setComposerCollapsed,
    setMultiSpeakerEnabled,
    setQuickReplySets,
    setQuickReplyBarOpen,
    setViewingPageIndex,
    setContinueAnchor,
    setBeatIndex,
    setBeatRevealDone,
    setRevealNonce,
    setPageFlipMode,
    setAutoPlay,
    setVoiceOn,
    setAudioPlaying,
    setZenMode,
    setZenComposerExpanded,
    setDockPanelTab,
    setDockReloadCount,
    setLeftStatusExpanded,
    setDossierViewOverride,
    setThinkingExpanded,
    setLeftDossierView,
  } = theaterReaderStore;

  // Domain 5: Catalog Bookcase Drawer search slice
  const drawerSearch = useTheaterCatalogStore((s) => s.drawerSearch);

  // Local DOM/composer/sparks/sandbox micro-states scoped strictly to TheaterWindow
  const [restoreComposerDraft, setRestoreComposerDraft] = useState<{
    id: number;
    text: string;
    mode?: "replace_empty" | "replace" | "append";
  } | null>(null);
  const composerDraftSeqRef = useRef(0);
  const [composerFocusNonce, setComposerFocusNonce] = useState(0);
  const [charVarsOverridesByCardId, setCharVarsOverridesByCardId] = useState<
    Record<string, Record<string, string>>
  >({});
  const workshopDirtyRef = useRef(false);

  // Sync persisted tactile foley profile & master volume into the acoustic engine live
  useEffect(() => {
    theaterFoley.setConfig({
      profile: typography.foleyProfile,
      volume: typography.foleyVolume,
    });
  }, [typography.foleyProfile, typography.foleyVolume]);

  const activeCardIdRef = useRef<string | null>(null);
  const [switchingGreeting, setSwitchingGreeting] = useState(false);
  const [sparksStyleHint, setSparksStyleHint] = useState<string>("综合");
  const [generatingSparksKey, setGeneratingSparksKey] = useState<string | null>(null);
  const [expandingSparkIdx, setExpandingSparkIdx] = useState<number | null>(null);
  const [sparksCacheByKey, setSparksCacheByKey] = useState<
    Record<string, { sparks: string[]; modelUsed?: string }>
  >({});
  const [sparksErrorByKey, setSparksErrorByKey] = useState<Record<string, string>>({});
  const sparksReqSeqRef = useRef<number>(0);
  const sparksInFlightRef = useRef<Set<string>>(new Set());
  const latestStageTurnIdRef = useRef<string | null>(null);
  const sparksCacheRef = useRef(sparksCacheByKey);
  sparksCacheRef.current = sparksCacheByKey;

  const handleChangeLeftDossierView = useCallback(
    (view: "grimoire" | "card_html") => {
      setLeftDossierView(view);
      if (view === "grimoire") {
        setLeftStatusExpanded(true);
      }
    },
    [setLeftDossierView, setLeftStatusExpanded],
  );

  const [spreadWidthPx, setSpreadWidthPx] = useState<number>(0);
  const spreadContainerRef = useRef<HTMLDivElement | null>(null);
  useEffect(() => {
    try {
      localStorage.setItem("elaina_theater_composer_collapsed", composerCollapsed ? "1" : "0");
    } catch {
      // ignore storage errors
    }
  }, [composerCollapsed]);
  useEffect(() => {
    if (restoreComposerDraft) {
      setComposerCollapsed(false);
      setZenComposerExpanded(true);
    }
  }, [restoreComposerDraft, setComposerCollapsed, setZenComposerExpanded]);
  useEffect(() => {
    if (composerFocusNonce > 0 && zenMode) {
      setZenComposerExpanded(true);
    }
  }, [composerFocusNonce, zenMode, setZenComposerExpanded]);

  const [scriptShortcutsState, setScriptShortcutsState] = useState<{
    buttons: TheaterScriptShortcutItem[];
    hasHostWidget: boolean;
  }>({ buttons: [], hasHostWidget: false });
  const [scriptViewportExpanded, setScriptViewportExpanded] = useState(false);
  const [sessionInjectedStyles, setSessionInjectedStyles] = useState<string[]>([]);
  const sessionInjectedStylesRef = useRef<string[]>([]);
  const [sessionHydrationCapability, setSessionHydrationCapability] =
    useState<SandboxSessionHydrationCapability>(EMPTY_HYDRATION_CAPABILITY);
  const sessionHydrationCapabilityRef = useRef<SandboxSessionHydrationCapability>(
    EMPTY_HYDRATION_CAPABILITY,
  );
  const [sessionHydrationRevision, setSessionHydrationRevision] = useState<number>(0);
  const sessionFragmentHydratorRef = useRef<TheaterFragmentHydrator | null>(null);
  const [hasSessionFragmentHydrator, setHasSessionFragmentHydrator] = useState<boolean>(false);

  const handleSessionInjectedStylesChange = useCallback((styles: string[]) => {
    const normalized = Array.isArray(styles)
      ? styles.filter((css): css is string => typeof css === "string" && css.trim().length > 0)
      : [];
    const prev = sessionInjectedStylesRef.current;
    if (
      prev.length === normalized.length &&
      prev.every((item, idx) => item === normalized[idx])
    ) {
      return;
    }
    sessionInjectedStylesRef.current = normalized;
    setSessionInjectedStyles(normalized);
    if (normalized.length > 0) {
      setSessionHydrationRevision((r) => r + 1);
    }
  }, []);

  const handleSessionHydrationCapabilityChange = useCallback(
    (cap: SandboxSessionHydrationCapability) => {
      const prev = sessionHydrationCapabilityRef.current;
      if (
        prev.hasDomObserver === cap.hasDomObserver &&
        prev.hasRenderListener === cap.hasRenderListener &&
        prev.injectedStyleCount === cap.injectedStyleCount
      ) {
        return;
      }
      sessionHydrationCapabilityRef.current = cap;
      setSessionHydrationCapability(cap);
      if (cap.hasDomObserver || cap.hasRenderListener || cap.injectedStyleCount > 0) {
        setSessionHydrationRevision((r) => r + 1);
      }
    },
    [],
  );

  const handleSessionFragmentHydratorReady = useCallback(
    (hydrator: TheaterFragmentHydrator | null) => {
      if (sessionFragmentHydratorRef.current === hydrator) return;
      sessionFragmentHydratorRef.current = hydrator;
      setHasSessionFragmentHydrator(Boolean(hydrator));
      if (hydrator) {
        setSessionHydrationRevision((r) => r + 1);
      }
    },
    [],
  );

  const handleHydrateLightHtmlFragments = useCallback<TheaterFragmentHydrator>(
    (fragments, messageId) => {
      const hydrator = sessionFragmentHydratorRef.current;
      if (!hydrator) return Promise.resolve(fragments);
      return hydrator(fragments, messageId);
    },
    [],
  );

  const handleTriggerScriptShortcut = useCallback((btn: TheaterScriptShortcutItem) => {
    const payload = { scriptId: btn.scriptId, button: btn.buttonName };
    const sid = activeSessionIdRef.current;
    broadcastTheaterHostEvent(btn.buttonName, payload, undefined, { sessionId: sid });
    broadcastTheaterHostEvent(`button_clicked_${btn.buttonName}`, payload, undefined, {
      sessionId: sid,
    });
  }, []);
  const handleToggleScriptViewport = useCallback(() => {
    setScriptViewportExpanded((v) => !v);
  }, []);

  const lastNonSilentFoleyProfileRef = useRef<string>(
    typography.foleyProfile !== "silent" ? typography.foleyProfile : "study",
  );
  if (typography.foleyProfile !== "silent") {
    lastNonSilentFoleyProfileRef.current = typography.foleyProfile;
  }
  const foleyOn = typography.foleyProfile !== "silent";
  const setFoleyOn: React.Dispatch<React.SetStateAction<boolean>> = useCallback(
    (action) => {
      setTypography((prev) => {
        const curOn = prev.foleyProfile !== "silent";
        const nextOn = typeof action === "function" ? action(curOn) : action;
        const nextProfile = nextOn
          ? lastNonSilentFoleyProfileRef.current || "study"
          : "silent";
        const next = { ...prev, foleyProfile: nextProfile };
        saveTheaterTypographyConfig(next);
        return next;
      });
    },
    [setTypography],
  );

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
  const scrollTopByNodeIdRef = useRef<Map<string, number>>(new Map());
  const pendingScrollRestoreRef = useRef<{
    nodeId: string;
    targetTop: number;
    expiresAt: number;
  } | null>(null);
  const displayedStageTurnIdRef = useRef<string | null>(null);
  const stopReaderRef = useRef<() => void>(() => {});
  const chapterPreviewCacheRef = useRef<Map<string, string>>(new Map());
  const [streamingScrollDetached, setStreamingScrollDetached] = useState(false);
  const wasLiveStreamingRef = useRef(false);
  const streamFinalizedAtRef = useRef(0);
  const streamedTurnIdRef = useRef<string | null>(null);
  const sendingRef = useRef(false);
  const stoppingRef = useRef(false);
  const activeStreamTurnIdRef = useRef<string | null>(null);
  const turnRunnerSlashRunningRef = useRef<React.MutableRefObject<boolean> | null>(null);
  const sharedSlashRunningRef = useMemo<React.MutableRefObject<boolean>>(
    () =>
      Object.defineProperty({ current: false }, "current", {
        enumerable: true,
        get() {
          return Boolean(turnRunnerSlashRunningRef.current?.current);
        },
        set(val: boolean) {
          if (turnRunnerSlashRunningRef.current) {
            turnRunnerSlashRunningRef.current.current = val;
          }
        },
      }),
    [],
  );
  const turnRunnerResetRef = useRef<() => void>(() => {});
  const closeAllSubPanelsRef = useRef<
    (except?: TheaterSubPanelId, onAfterConfirmed?: () => void) => boolean
  >(() => true);
  const lastScrolledPageKeyRef = useRef<string>("");
  const lastScrolledBeatRef = useRef<number>(0);
  const pageFlipTimerRef = useRef<number | null>(null);
  const searchAutoJumpTimerRef = useRef<number | null>(null);
  const wheelAccumRef = useRef(0);
  const wheelResetTimerRef = useRef<number | null>(null);
  const lastWheelFlipAtRef = useRef(0);
  const lastInnerScrollAtRef = useRef(0);

  useEffect(() => {
    if (!sending && !streamingTurn) {
      theaterStreamStore.reset(activeSessionIdRef.current);
    }
  }, [sending, streamingTurn]);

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
    if (searchAutoJumpTimerRef.current !== null) window.clearTimeout(searchAutoJumpTimerRef.current);
    if (wheelResetTimerRef.current !== null) window.clearTimeout(wheelResetTimerRef.current);
    theaterOverlayStore.reset();
    theaterMemoryStore.reset();
    theaterVisualStore.reset();
    theaterCatalogStore.reset();
    theaterReaderStore.resetVolatile();
    theaterSessionStore.resetVolatile();
  }, [stopAudioAndLease]);

  const showNotice = useCallback((msg: string) => {
    theaterOverlayStore.showNotice(msg);
  }, []);

  const handleBeforeSessionSwitch = useCallback(() => {
    turnRunnerResetRef.current();
    setSelectionAnchor(null);
    setContextMenu(null);
    setSparksPopoverOpen(false);
    sparksReqSeqRef.current += 1;
    sparksInFlightRef.current.clear();
    setGeneratingSparksKey(null);
    setSparksStyleHint("综合");
    setSparksCacheByKey({});
  }, []);

  const fetchInitialBundle = useCallback(
    (speculativeCardId: string | null, speculativeSessionId?: string) =>
      Promise.all([
        theaterApi.getState({ slim: true, activeCardId: speculativeCardId }),
        speculativeSessionId
          ? theaterApi.getSession(speculativeSessionId).catch(() => null)
          : Promise.resolve(null),
      ]),
    [],
  );

  const sessionController = useTheaterSessionController({
    warmCache: theaterWarmCache,
    fetchInitialBundle,
    activeCardIdRef,
    activeSessionIdRef,
    prefetchCacheRef,
    sendingRef,
    slashRunningRef: sharedSlashRunningRef,
    sending,
    drawerOpen,
    viewingPageIndex,
    setDrawerOpen,
    setStreamingTurn,
    setLiveAtmosphere,
    setViewingPageIndex,
    setBeatIndex,
    onBeforeSessionSwitch: handleBeforeSessionSwitch,
    stopAudioAndLease,
    triggerPageFlip,
    showNotice,
  });

  const {
    theaterSnapshot,
    setTheaterSnapshot,
    cards,
    sessions,
    setSessions,
    activeSession,
    setActiveSession,
    activeCard,
    missingActiveCard,
    sessionLoadSeqRef,
    loadState,
    refreshTheaterCatalog,
    handleSelectSession,
    handleRenameSession,
    handleCreateSessionForCard,
    handleHotPlaytestCard,
    deleteSession,
    handleDeleteCard,
    handleImportFiles,
    handleToggleMemoryScope,
    handleToggleFlowback,
    handleSaveCardVoice,
    handleCardUpdated,
    editingVoiceCardId,
    setEditingVoiceCardId,
    confirmDeleteSessionId,
    setConfirmDeleteSessionId,
    confirmDeleteCardId,
    setConfirmDeleteCardId,
    expandedCardIds,
    setExpandedCardIds,
    renamingSessionId,
    setRenamingSessionId,
    renameSessionDraft,
    setRenameSessionDraft,
    voiceDraftMode,
    setVoiceDraftMode,
    voiceDraftModel,
    setVoiceDraftModel,
    voiceDraftLang,
    setVoiceDraftLang,
    voiceDraftRefAudio,
    setVoiceDraftRefAudio,
    greetingSelections,
    setGreetingSelections,
  } = sessionController;

  const ensureFullCard = useCallback(
    (cardId: string, force = false) => sessionController.ensureFullCard(cardId, force),
    [sessionController.ensureFullCard],
  );

  const {
    activePersonaName,
    notePersonaDraft,
    setNotePersonaDraft,
    noteUserNameOverrideDraft,
    setNoteUserNameOverrideDraft,
    personaAnalyzerRunning,
    personaAnalyzerCancelling,
    setPersonaAnalyzerRunning,
    markPersonaAnalyzerRunning,
    personaAnalyzerSaving,
    handleUpdatePersonaAnalyzer,
    handleRunPersonaAnalyzer,
    handleCancelPersonaAnalyzer,
    handleUpdatePersonaDossierEntry,
  } = useTheaterPersonaState({
    theaterSnapshot,
    activeSession,
    activeSessionIdRef,
    activeCard,
    setActiveSession,
    refreshTheaterCatalog,
    showNotice,
  });

  useEffect(() => {
    setUniversalStatusRunning(false);
    setSparksErrorByKey({});
    setScriptShortcutsState({ buttons: [], hasHostWidget: false });
    setScriptViewportExpanded(false);
    sessionInjectedStylesRef.current = [];
    setSessionInjectedStyles([]);
    sessionHydrationCapabilityRef.current = EMPTY_HYDRATION_CAPABILITY;
    setSessionHydrationCapability(EMPTY_HYDRATION_CAPABILITY);
    sessionFragmentHydratorRef.current = null;
    setHasSessionFragmentHydrator(false);
    setSessionHydrationRevision((r) => r + 1);
    scrollTopByNodeIdRef.current.clear();
    pendingScrollRestoreRef.current = null;
    setContinueAnchor(null);
    setStreamingScrollDetached(false);
  }, [activeSession?.id, setContinueAnchor]);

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

  const probePcPeerStatus = useCallback(async () => {
    if (!isMobileRuntime) return;
    const res = await theaterApi.pingSyncPeer();
    if (!res.paired) {
      setPcPeerStatus("unpaired");
      setPcRemoteTtsReady(false);
      return;
    }
    if (res.online) {
      setPcPeerStatus("online");
      setPcRemoteTtsReady(Boolean(res.remoteTts));
    } else {
      setPcPeerStatus("offline");
      setPcRemoteTtsReady(false);
    }
  }, [isMobileRuntime, setPcPeerStatus, setPcRemoteTtsReady]);

  useEffect(() => {
    if (!isMobileRuntime) return;
    void probePcPeerStatus();
    const onVisibilityChange = () => {
      if (document.visibilityState === "visible") {
        void probePcPeerStatus();
      }
    };
    document.addEventListener("visibilitychange", onVisibilityChange);
    return () => {
      document.removeEventListener("visibilitychange", onVisibilityChange);
    };
  }, [isMobileRuntime, probePcPeerStatus]);

  const handleRemoteTtsUnavailable = useCallback(() => {
    if (!isMobileRuntime) return;
    const wasOnline = theaterSessionStore.getState().pcPeerStatus === "online";
    setPcPeerStatus("offline");
    setPcRemoteTtsReady(false);
    stopAudioAndLease();
    if (wasOnline) {
      showNotice("PC 语音服务已离线，已切换为纯文本云端游玩");
    }
  }, [isMobileRuntime, setPcPeerStatus, setPcRemoteTtsReady, stopAudioAndLease, showNotice]);

  // Subscribe to incremental Theater StageBeat & async Backdrop events
  useTheaterEventStream({
    activeSessionIdRef,
    sessionLoadSeqRef,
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
    onPersonaAnalyzerStatusChange: markPersonaAnalyzerRunning,
    onUniversalStatusStateChange: setUniversalStatusRunning,
    showNotice,
  });

  // Collect active Worldbook primary keywords (merged with session entities below once `activeNodeStatData` resolves)
  const worldbookOnlyGlossTerms = useMemo<TheaterWorldbookGlossTerm[]>(() => {
    if (!typography.worldbookGlossEnabled) return EMPTY_WORLDBOOK_GLOSS_TERMS;
    const terms: TheaterWorldbookGlossTerm[] = [];
    const pushEntries = (
      wbId: string,
      wbName: string,
      entries: Array<{ id?: string; name?: string; keys: string[]; content: string; enabled?: boolean }>,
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
              worldbookId: wbId,
              ...(e.id ? { entryId: e.id } : {}),
            });
          }
        }
      }
    };
    if (activeCard?.lorebook?.length) {
      pushEntries(`card:${activeCard.id}`, `${activeCard.name} · 内嵌世界书`, activeCard.lorebook);
    }
    const mountedIds = new Set(activeSession?.worldbookIds ?? []);
    for (const wb of theaterSnapshot?.worldbooks ?? []) {
      if (
        wb.enabledGlobally ||
        mountedIds.has(wb.id) ||
        worldbookMatchesCardLinks(wb, activeCard)
      ) {
        pushEntries(wb.id, wb.name, wb.entries);
      }
    }
    return terms;
  }, [
    typography.worldbookGlossEnabled,
    activeCard,
    activeSession?.worldbookIds,
    theaterSnapshot?.worldbooks,
  ]);

  // Handle click-to-jump from inline Worldbook / Session Entity gloss popovers
  useEffect(() => {
    const onOpenGlossTarget = (evt: Event) => {
      const detail = (evt as CustomEvent<TheaterOpenGlossTargetDetail>).detail;
      if (!detail) return;
      theaterFoley.playDrawerRustle();
      if (detail.category === "worldbook" || detail.worldbookId) {
        closeAllSubPanelsRef.current("codex");
        setCodexInitialSection("worldbooks");
        setCodexInitialWorldbookSeed(null);
        setCodexInitialWorldbookJump({
          nonce: Date.now(),
          worldbookKey: detail.worldbookId,
          entryId: detail.entryId,
          entryName: detail.entryName,
        });
        setCodexOpen(true);
      } else {
        closeAllSubPanelsRef.current("notes");
        setNotesTab("tables");
        setNotesOpen(true);
      }
    };
    window.addEventListener(THEATER_OPEN_GLOSS_TARGET_EVENT, onOpenGlossTarget);
    return () => window.removeEventListener(THEATER_OPEN_GLOSS_TARGET_EVENT, onOpenGlossTarget);
  }, []);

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

  const latestStageTurn = useMemo(() => {
    if (streamingTurn && streamingTurn.beats.length > 0) return streamingTurn;
    return stagePages[stagePages.length - 1]?.stageTurn ?? null;
  }, [streamingTurn, stagePages]);

  const handleBeforeOpenCgStudio = useCallback(
    () => closeAllSubPanelsRef.current("cgStudio"),
    [],
  );

  const {
    cgOverlayPath,
    setCgOverlayPath,
    cgGenerating,
    inlineCgPlanning,
    inlineCgBusyId,
    cgStudioOpen,
    setCgStudioOpen,
    cgDraftingPrompt,
    cgPromptDraft,
    setCgPromptDraft,
    cgPromptUsedLlm,
    cgPromptWarning,
    savingDrawingCfg,
    extractingVisualDna,
    drawingDraft,
    setDrawingDraft,
    compatibleDrawingProviders,
    handleDraftCgPrompt,
    handleOpenCgStudio,
    handleSaveDrawingConfig,
    handleExtractVisualDna,
    handleGenerateCg,
    handlePlanInlineIllustrations,
    handleRenderInlineIllustration,
    handleRenderAllInlineIllustrations,
    handleDeleteInlineIllustration,
  } = useTheaterDrawingController({
    activeSession,
    activeSessionIdRef,
    setActiveSession,
    displayedStageTurn,
    latestStageTurn,
    runtimeConfig,
    setRuntimeConfig,
    modelCatalog,
    setModelCatalog,
    setToolkitMenuOpen,
    onBeforeOpenStudio: handleBeforeOpenCgStudio,
    showNotice,
  });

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

  // Exit quick popovers cleanly when switching pages/sessions
  useEffect(() => {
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

  const isWindowMountedRef = useRef(true);
  useEffect(() => {
    isWindowMountedRef.current = true;
    return () => {
      isWindowMountedRef.current = false;
    };
  }, []);

  // Transparent on-demand hydration for active slim preset (deduped via ref; preserves unchanged references).
  const presetHydratingIdsRef = useRef<Set<string>>(new Set());
  useEffect(() => {
    const pid = activePreset?.id;
    if (!pid || !activePreset?.slim) return;
    if (presetHydratingIdsRef.current.has(pid)) return;
    presetHydratingIdsRef.current.add(pid);
    theaterApi
      .getPreset(pid)
      .then((fullPreset) => {
        if (!isWindowMountedRef.current) return;
        const normalized: TheaterPreset = {
          ...fullPreset,
          slim: false,
          promptCount: fullPreset.promptCount ?? fullPreset.prompts?.length ?? 0,
          regexCount: fullPreset.regexCount ?? fullPreset.regexScripts?.length ?? 0,
          helperScriptCount:
            fullPreset.helperScriptCount ?? fullPreset.tavernHelperScripts?.length ?? 0,
        };
        setTheaterSnapshot((prev) => {
          if (!prev?.presets) return prev;
          const idx = prev.presets.findIndex((p) => p.id === normalized.id);
          if (idx < 0) return prev;
          const nextPresets = prev.presets.slice();
          nextPresets[idx] = normalized;
          const nextSnap: TheaterStateSnapshot = { ...prev, presets: nextPresets };
          theaterWarmCache.snapshot = nextSnap;
          return nextSnap;
        });
      })
      .catch((err) => {
        console.warn("[theater] failed to hydrate active slim preset:", pid, err);
      })
      .finally(() => {
        presetHydratingIdsRef.current.delete(pid);
      });
  }, [activePreset?.id, activePreset?.slim, setTheaterSnapshot]);

  const sessionHelperScripts = useMemo(
    () => [
      ...(activePreset?.tavernHelperScripts ?? []),
      ...(activeCard?.tavernHelperScripts ?? []),
    ],
    [activePreset?.tavernHelperScripts, activeCard?.tavernHelperScripts],
  );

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

  const {
    pendingUserPrompt,
    pendingNewPage,
    pendingRollBadge,
    clearPendingRollBadge,
    guidedNote,
    setGuidedNote,
    impersonating,
    editingNodeId,
    setEditingNodeId,
    editUserDraft,
    setEditUserDraft,
    editProseDraft,
    setEditProseDraft,
    savingEdit,
    pendingDeleteChapter,
    setPendingDeleteChapter,
    deletingChapter,
    slashRunningRef: turnRunnerSlashRunning,
    resetForSessionSwitch: resetTurnRunnerForSessionSwitch,
    handleStopGeneration,
    handleSend,
    handleImpersonate,
    handleWidgetSetMessage,
    handleWidgetCreateMessages,
    handleWidgetSendText,
    handleStartEditCurrentPage,
    handleSaveEditCurrentPage,
    handleRegenerateCurrentPage,
    handleContinueCurrentPage,
    requestDeleteChapter,
    handleSelectTreeNode,
    handleDeleteTreeNode,
    handleBranchTreeSelect,
    handleBranchTreeDelete,
  } = useTheaterTurnRunner({
    activeSession,
    setActiveSession,
    setSessions,
    activeCard,
    activePresetRef,
    activeSessionIdRef,
    effectiveRenderPipeline,
    isViewingHistory,
    currentStoryNode,
    displayedStageTurnId: displayedStageTurn?.id ?? null,
    stagePages,
    storyNodes,
    activePageIndex,
    viewingPageIndex,
    sending,
    setSending,
    sendingRef,
    setStopping,
    stoppingRef,
    setSpresetPhase,
    activeStreamTurnIdRef,
    setStreamingTurn,
    setViewingPageIndex,
    setBeatIndex,
    setThinkingExpanded,
    setDirectorPopoverOpen,
    setBacklogOpen,
    setRestoreComposerDraft,
    editDirtyEscConfirmRef,
    stopAudioAndLease,
    triggerPageFlip,
    showNotice,
  });
  turnRunnerSlashRunningRef.current = turnRunnerSlashRunning;
  turnRunnerResetRef.current = resetTurnRunnerForSessionSwitch;

  const displayedUserPrompt = useMemo(() => {
    if (!isViewingHistory && (sending || Boolean(streamingTurn)) && pendingUserPrompt !== null) {
      return pendingUserPrompt;
    }
    return stagePages[activePageIndex]?.userPrompt ?? null;
  }, [isViewingHistory, sending, streamingTurn, pendingUserPrompt, stagePages, activePageIndex]);

  const presetHasHtmlSkinRegexes = useMemo(
    () => (activePreset?.regexScripts ?? []).some((s) => scriptProducesHtmlSkinWidget(s)),
    [activePreset?.regexScripts],
  );

  // By default (`auto` / `hide`), uniformly suppress preset-level HTML skin widgets (e.g.
  // Meowssiah pink cards, TRANS-AM fold panels, Hemini option panels) across ALL cards—pure-text,
  // regex-frontend, and `tavernHelperScripts`-mounted 5.0 cards alike—so preset `<summary>` /
  // `<comment>` route cleanly into the top-bar `附注` popover and `<options>` into `续写灵感`.
  // Users can still explicitly opt in to raw preset HTML skins via `show` ("含预设皮肤").
  const effectiveHidePresetHtmlSkins = presetHtmlSkinMode !== "show";

  // Run character card scoped regexes BEFORE preset regexes so card-owned HTML widgets
  // (e.g. `<StatusBlock>` containing `<small>` or `■` glyphs) are extracted into protected
  // widget sentinels before third-party preset cleanup regexes (like Ny-Gemini's
  // `<small>[\s\S]*?</small>` or `■` stripper) run on remaining prose.
  const mergedDisplayRegexScripts = useMemo(
    () => [
      ...(theaterSnapshot?.regexScripts ?? []),
      ...(activeCard?.regexScripts ?? []),
      ...(activePreset?.regexScripts ?? []),
    ],
    [theaterSnapshot?.regexScripts, activeCard?.regexScripts, activePreset?.regexScripts],
  );

  const tavernDisplayRegexScripts = useMemo(() => {
    if (!effectiveHidePresetHtmlSkins) return mergedDisplayRegexScripts;
    const hidePureStylesheets = presetHtmlSkinMode === "hide";
    const presetScripts = (activePreset?.regexScripts ?? []).filter(
      (s) => !scriptProducesHtmlSkinWidget(s, hidePureStylesheets),
    );
    return [
      ...(theaterSnapshot?.regexScripts ?? []),
      ...(activeCard?.regexScripts ?? []),
      ...presetScripts,
    ];
  }, [
    effectiveHidePresetHtmlSkins,
    presetHtmlSkinMode,
    mergedDisplayRegexScripts,
    theaterSnapshot?.regexScripts,
    activeCard?.regexScripts,
    activePreset?.regexScripts,
  ]);

  const activeFloorDepth = Math.max(0, totalPages - 1 - activePageIndex);

  const isWaitingFirstStreamBeat =
    !isViewingHistory && sending && (!streamingTurn || streamingTurn.beats.length === 0);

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

  const previousNodeStatData = useMemo<Record<string, unknown> | null>(() => {
    for (let i = activePageIndex - 1; i >= 0; i--) {
      const sd = stagePages[i]?.stageTurn?.statData;
      if (sd && typeof sd === "object" && Object.keys(sd).length > 0) {
        return sd;
      }
    }
    return null;
  }, [stagePages, activePageIndex]);

  useEffect(
    () =>
      subscribeQuickReplySets(() => {
        const next = loadQuickReplySets();
        setQuickReplySets(next);
        if (next.length > 0) setQuickReplyBarOpen(true);
      }),
    [],
  );

  useEffect(() => {
    const sid = activeSession?.id;
    if (!sid) return;
    return subscribeTheaterHostEvents((eventName, payload) => {
      if (eventName !== "elaina_char_vars_updated") return;
      const data = payload as {
        cardId?: string;
        charVars?: Record<string, string>;
      } | null;
      const targetCardId = data?.cardId || activeCardIdRef.current;
      if (!targetCardId || !data?.charVars || typeof data.charVars !== "object") return;
      setCharVarsOverridesByCardId((prev) => ({
        ...prev,
        [targetCardId]: { ...data.charVars },
      }));
    }, sid);
  }, [activeSession?.id]);

  const cardHasMvu = useMemo(
    () =>
      (activeCard?.lorebook ?? []).some(
        (e) => e.enabled && /<UpdateVariable/i.test(e.content ?? ""),
      ),
    [activeCard?.lorebook],
  );

  const activeDisplayRegexScripts =
    effectiveRenderPipeline === "tavern_compat"
      ? tavernDisplayRegexScripts
      : mergedDisplayRegexScripts;

  // Single headless CanonicalTheaterTurn pass for the active page: computes thinking,
  // display-regex transforms, nativeSparks, status blocks, readableParagraphs, and
  // preset-managed thinking UI detection ONCE instead of 4-5 redundant passes.
  const canonicalActiveTurn = useMemo<CanonicalTheaterTurn>(
    () =>
      buildCanonicalTheaterTurn({
        pipeline: effectiveRenderPipeline,
        rawSource: isWaitingFirstStreamBeat
          ? ""
          : effectiveRenderPipeline === "tavern_compat"
            ? activeTurnRawSource
            : (displayedStageTurn?.rawOutput ?? ""),
        beats: isWaitingFirstStreamBeat ? [] : revealedBeats,
        externalThinkingText:
          !isViewingHistory && streamingTurn?.thinkingText?.trim()
            ? streamingTurn.thinkingText
            : isWaitingFirstStreamBeat
              ? null
              : (displayedStageTurn?.thinkingText ?? null),
        scripts: activeDisplayRegexScripts,
        statData: activeNodeStatData,
        statusExtractMode,
        floorDepth: activeFloorDepth,
        isStreaming: isLiveStreamingTurn || isWaitingFirstStreamBeat,
        macroNames: { userName: activePersonaName, charName: activeCard?.name },
        currentMessageId: activePageIndex,
        displaySourceForEdit: activeTurnDisplayText,
      }),
    [
      effectiveRenderPipeline,
      isWaitingFirstStreamBeat,
      activeTurnRawSource,
      displayedStageTurn?.rawOutput,
      revealedBeats,
      isViewingHistory,
      streamingTurn?.thinkingText,
      displayedStageTurn?.thinkingText,
      activeDisplayRegexScripts,
      activeNodeStatData,
      statusExtractMode,
      activeFloorDepth,
      isLiveStreamingTurn,
      activePersonaName,
      activeCard?.name,
      activePageIndex,
      activeTurnDisplayText,
    ],
  );

  const parsedRevealedBeats = useMemo<GrimoireParsedBeat[]>(() => {
    if (revealedBeats.length === 0) return [];
    if (effectiveRenderPipeline === "tavern_compat") {
      // TavernCompat skips Grimoire heuristic status-panel disassembly completely;
      // reuse canonical prose & thinking without re-running extractTheaterThinkingBlocks.
      return revealedBeats.map((beat, idx) => ({
        beat,
        extracted: {
          prose: idx === 0 ? canonicalActiveTurn.prose : beat.displayText,
          statusBlocks: [],
          thinkingText: idx === 0 ? canonicalActiveTurn.thinkingText : undefined,
        },
      }));
    }
    const grimoireBeats = canonicalActiveTurn.grimoireBeats ?? [];
    return revealedBeats.map((beat, idx) => ({
      beat,
      extracted: grimoireBeats[idx]?.extracted ?? {
        prose: beat.displayText,
        statusBlocks: [],
      },
    }));
  }, [revealedBeats, effectiveRenderPipeline, canonicalActiveTurn]);

  const effectiveThinkingText = canonicalActiveTurn.thinkingText ?? "";

  const sparksSourceInfo = useMemo<{
    sparks: string[];
    source: "sidecar" | "native" | "saved" | "generic" | "empty";
    modelUsed: string | null;
  }>(() => {
    if (sending || !latestStageTurn) return { sparks: [], source: "empty", modelUsed: null };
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
    let nativeSparks: string[];
    if (
      displayedStageTurn?.id === latestStageTurn.id &&
      !isLiveStreamingTurn &&
      !isWaitingFirstStreamBeat
    ) {
      nativeSparks = canonicalActiveTurn.nativeSparks;
    } else {
      const rawOutputText = latestStageTurn.rawOutput?.trim() ?? "";
      const beatsDisplayText = latestStageTurn.beats.map((b) => b.displayText).join("\n");
      const fromRaw = rawOutputText ? extractTheaterNativeSparks(rawOutputText) : [];
      nativeSparks = fromRaw.length > 0 ? fromRaw : extractTheaterNativeSparks(beatsDisplayText);
    }
    const normalizedNative = nativeSparks.map((s) => s.trim()).filter((s) => s.length > 0);
    const saved = (latestStageTurn.suggestedActions ?? [])
      .map((s) => s.trim())
      .filter((s) => s.length > 0);
    const genericFallbackSet = new Set([
      "继续追问细节",
      "轻轻回应她的情绪",
      "推进到下一个场景",
      "顺着刚才的话继续聊下去",
      "打量一下周围的环境",
      "先表达自己的来意",
    ]);
    const isGeneric = saved.length > 0 && saved.every((item) => genericFallbackSet.has(item));
    const savedMatchesNative =
      saved.length > 0 &&
      saved.length === normalizedNative.length &&
      saved.every((item, idx) => item === normalizedNative[idx]);

    // When `suggestedActions` contains valid non-generic entries that differ from `nativeSparks`
    // (e.g. user regenerated `综合` sparks via `换一批` and reloaded the session), prefer `saved`.
    if (saved.length > 0 && !isGeneric && (normalizedNative.length === 0 || !savedMatchesNative)) {
      return {
        sparks: saved,
        source: "saved",
        modelUsed: null,
      };
    }
    if (normalizedNative.length > 0) {
      return { sparks: normalizedNative, source: "native", modelUsed: null };
    }
    if (saved.length === 0) {
      return { sparks: [], source: "empty", modelUsed: null };
    }
    return {
      sparks: saved,
      source: isGeneric ? "generic" : "saved",
      modelUsed: null,
    };
  }, [
    sending,
    latestStageTurn,
    sparksStyleHint,
    sparksCacheByKey,
    displayedStageTurn?.id,
    isLiveStreamingTurn,
    isWaitingFirstStreamBeat,
    canonicalActiveTurn.nativeSparks,
  ]);

  const effectiveSuggestedActions = sparksSourceInfo.sparks;

  // Merge session structured entities (Memory Tables items/locations/characters + MVU statData items/locations)
  // ahead of Worldbook keywords so tracked items & locations receive distinct category tinting + hover cards.
  // Stabilize array identity via signature comparison so MVU page flips with unchanged gloss terms
  // do not bust downstream `WeakMap` / `React.memo` caches.
  const prevWorldbookGlossRef = useRef<{
    worldbookOnly: TheaterWorldbookGlossTerm[];
    sessionSig: string;
    terms: TheaterWorldbookGlossTerm[];
  }>({
    worldbookOnly: EMPTY_WORLDBOOK_GLOSS_TERMS,
    sessionSig: "",
    terms: EMPTY_WORLDBOOK_GLOSS_TERMS,
  });

  const activeWorldbookGlossTerms = useMemo<TheaterWorldbookGlossTerm[]>(() => {
    if (!typography.worldbookGlossEnabled) {
      prevWorldbookGlossRef.current = {
        worldbookOnly: EMPTY_WORLDBOOK_GLOSS_TERMS,
        sessionSig: "",
        terms: EMPTY_WORLDBOOK_GLOSS_TERMS,
      };
      return EMPTY_WORLDBOOK_GLOSS_TERMS;
    }
    const sessionEntities = extractSessionEntityGlossTerms({
      memoryTables: activeSession?.memoryTables,
      statData: activeNodeStatData,
    });
    const prev = prevWorldbookGlossRef.current;
    if (sessionEntities.length === 0) {
      if (prev.worldbookOnly === worldbookOnlyGlossTerms && prev.sessionSig === "") {
        return prev.terms;
      }
      const nextTerms =
        worldbookOnlyGlossTerms.length === 0
          ? EMPTY_WORLDBOOK_GLOSS_TERMS
          : worldbookOnlyGlossTerms;
      prevWorldbookGlossRef.current = {
        worldbookOnly: worldbookOnlyGlossTerms,
        sessionSig: "",
        terms: nextTerms,
      };
      return nextTerms;
    }
    const sessionSig = sessionEntities
      .map(
        (t) =>
          `${t.category ?? ""}\u0001${t.term}\u0001${t.entryName}\u0001${t.worldbookName}\u0001${t.content}\u0001${t.worldbookId ?? ""}\u0001${t.entryId ?? ""}`,
      )
      .join("\u0002");
    if (prev.worldbookOnly === worldbookOnlyGlossTerms && prev.sessionSig === sessionSig) {
      return prev.terms;
    }
    const merged = [...sessionEntities, ...worldbookOnlyGlossTerms];
    prevWorldbookGlossRef.current = {
      worldbookOnly: worldbookOnlyGlossTerms,
      sessionSig,
      terms: merged,
    };
    return merged;
  }, [
    typography.worldbookGlossEnabled,
    activeSession?.memoryTables,
    activeNodeStatData,
    worldbookOnlyGlossTerms,
  ]);

  // Fallback to the most recent status block along the active timeline so the dossier
  // stays alive even on turns where the model didn't repeat a status block.
  // Short-circuits immediately in O(1) when the active turn already has status blocks.
  const hasActiveTurnStatusBlocks = canonicalActiveTurn.status.effectiveBlocks.length > 0;
  const historicalFallbackStatusBlocks = useMemo<TheaterStatusBlock[]>(() => {
    if (effectiveRenderPipeline === "tavern_compat" || hasActiveTurnStatusBlocks) return [];
    const macroNames = { userName: activePersonaName, charName: activeCard?.name };
    for (let i = activePageIndex; i >= 0; i--) {
      const turn = stagePages[i]?.stageTurn;
      if (!turn) continue;
      const floorDepth = Math.max(0, totalPages - 1 - i);
      const useRaw =
        turn.beats.length === 1 && Boolean(turn.rawOutput && turn.rawOutput.trim());
      for (let b = turn.beats.length - 1; b >= 0; b--) {
        const sourceText = useRaw && b === 0 ? turn.rawOutput! : turn.beats[b].displayText;
        const res = extractTheaterStatusBlocks(
          sourceText,
          statusExtractMode,
          false,
          mergedDisplayRegexScripts,
          macroNames,
          { floorDepth },
        );
        if (res.statusBlocks.length > 0) return res.statusBlocks;
      }
    }
    return [];
  }, [
    effectiveRenderPipeline,
    hasActiveTurnStatusBlocks,
    stagePages,
    activePageIndex,
    totalPages,
    statusExtractMode,
    mergedDisplayRegexScripts,
    activePersonaName,
    activeCard?.name,
  ]);

  const frontispieceStatusBlocks = useMemo<TheaterStatusBlock[]>(() => {
    if (canonicalActiveTurn.status.effectiveBlocks.length > 0) {
      return canonicalActiveTurn.status.effectiveBlocks;
    }
    if (effectiveRenderPipeline === "tavern_compat") return [];
    return historicalFallbackStatusBlocks;
  }, [
    canonicalActiveTurn.status.effectiveBlocks,
    effectiveRenderPipeline,
    historicalFallbackStatusBlocks,
  ]);

  const preparedActiveTavernPage = useMemo<TavernCompatPreparedPage | null>(() => {
    if (
      effectiveRenderPipeline !== "tavern_compat" ||
      isLiveStreamingTurn ||
      isWaitingFirstStreamBeat
    ) {
      return null;
    }
    const base = canonicalActiveTurn.tavernCompatPage ?? null;
    if (!base) return null;
    let nextPage: TavernCompatPreparedPage = base;
    const hostOpening = findMatchingHostOpeningScript(
      activeTurnRawSource,
      activeCard?.tavernHelperScripts,
    );
    if (hostOpening) {
      const openingWidget = {
        id: `host_opening_${hostOpening.script.id}`,
        name: hostOpening.script.name || "卡内交互开局页",
        html: buildHostOpeningScriptWidgetHtml(hostOpening.marker, hostOpening.script),
        isStatusWidget: false,
        isStaticLightHtml: false,
        placement: "before_prose" as const,
      };
      const cleanedBlocks = base.blocks
        .map((blk) => {
          if (blk.kind !== "prose") return blk;
          const stripped = blk.text.split(hostOpening.marker).join("").trim();
          return stripped ? { ...blk, text: stripped } : null;
        })
        .filter((blk): blk is NonNullable<typeof blk> => blk !== null);
      const cleanedProse = base.prose.split(hostOpening.marker).join("").trim();
      nextPage = {
        ...nextPage,
        prose: cleanedProse,
        blocks: [{ kind: "widget" as const, widget: openingWidget }, ...cleanedBlocks],
        inlineWidgets: [openingWidget, ...base.inlineWidgets],
      };
    }
    if (nextPage.statusWidgets.length > 0 && sessionHelperScripts.length > 0) {
      const mountedStatusScriptIds = new Set<string>();
      if (hostOpening?.script.id) mountedStatusScriptIds.add(hostOpening.script.id);
      let anyStatusPromoted = false;
      const promotedStatusWidgets = nextPage.statusWidgets.map((sw) => {
        if (!(sw.isStaticCssOnlyHtml || isStaticCssOnlyHtmlMarkup(sw.html))) {
          return sw;
        }
        const matched = findMatchingInteractiveMountScripts(
          sw.html,
          sessionHelperScripts,
        ).filter((sc) => !mountedStatusScriptIds.has(sc.id));
        if (matched.length === 0) return sw;
        for (const sc of matched) mountedStatusScriptIds.add(sc.id);
        anyStatusPromoted = true;
        return {
          ...sw,
          html: buildHostMountSlotWidgetHtml(sw.html, matched, {
            messageId: activePageIndex,
            title: sw.name,
          }),
          isStaticLightHtml: false,
          isStaticCssOnlyHtml: false,
        };
      });
      if (anyStatusPromoted) {
        nextPage = {
          ...nextPage,
          statusWidgets: promotedStatusWidgets,
        };
      }
    }
    if (nextPage.statusWidgets.length === 0) {
      const hostStatus = findMatchingHostStatusScript(activeCard?.tavernHelperScripts);
      if (hostStatus && (!hostOpening || hostOpening.script.id !== hostStatus.id)) {
        const statusWidget = {
          id: `host_status_${hostStatus.id}`,
          name: hostStatus.name || "卡内状态面板",
          html: buildHostStatusScriptWidgetHtml(hostStatus),
          isStatusWidget: true,
          isStaticLightHtml: false,
        };
        nextPage = {
          ...nextPage,
          statusWidgets: [statusWidget],
        };
      }
    }
    return nextPage;
  }, [
    effectiveRenderPipeline,
    isLiveStreamingTurn,
    isWaitingFirstStreamBeat,
    canonicalActiveTurn.tavernCompatPage,
    activeTurnRawSource,
    activeCard?.tavernHelperScripts,
    sessionHelperScripts,
    activePageIndex,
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

  // Sync dark-mode marker onto `document.body` so Portal tooltips (`WorldbookGlossSpan`) match stage theme.
  useEffect(() => {
    if (typeof document === "undefined") return;
    document.body.dataset.theaterStageDark = isDarkResolvedSurface ? "1" : "0";
    document.body.dataset.theaterStageTheme = activeStageTheme;
    return () => {
      delete document.body.dataset.theaterStageDark;
      delete document.body.dataset.theaterStageTheme;
    };
  }, [isDarkResolvedSurface, activeStageTheme]);

  const safeStageAccentInkHex = useMemo(() => {
    const hex = cardAccentPalette.accentInkHex;
    if (!isDarkResolvedSurface || !hex) return hex;
    const m = hex.trim().match(/^#([0-9a-f]{6})$/i);
    if (!m) return hex;
    const n = parseInt(m[1], 16);
    const lum =
      (0.2126 * ((n >> 16) & 255) + 0.7152 * ((n >> 8) & 255) + 0.0722 * (n & 255)) / 255;
    return lum < 0.42 ? "#F3F4F6" : hex;
  }, [cardAccentPalette.accentInkHex, isDarkResolvedSurface]);

  const handleSetCardStageTheme = useCallback(
    (nextTheme: TheaterStageSurfaceTheme) => {
      if (!activeCard?.id) return;
      theaterFoley.playClick("soft");
      theaterReaderStore.persistCardStageTheme(activeCard.id, nextTheme);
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

  const statusDockOpen = activeCard?.id ? Boolean(statusDockOpenByCard[activeCard.id]) : false;

  const setStatusDockOpenForActiveCard = useCallback(
    (nextOrUpdater: boolean | ((prev: boolean) => boolean)) => {
      const cardId = activeCard?.id;
      if (!cardId) return;
      theaterReaderStore.persistStatusDockOpenForCard(cardId, nextOrUpdater);
    },
    [activeCard?.id],
  );

  const handleToggleStatusDock = useCallback(() => {
    theaterFoley.playDrawerRustle();
    setStatusDockOpenForActiveCard((prev) => !prev);
  }, [setStatusDockOpenForActiveCard]);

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

  const closeAllSubPanelsImmediate = useCallback(
    (except?: TheaterSubPanelId) => {
      if (except !== "workshop") {
        workshopDirtyRef.current = false;
        setWorkshopOpen(false);
      }
      if (except !== "drawer") setDrawerOpen(false);
      if (except !== "consciousness") setConsciousnessOpen(false);
      if (except !== "notes") setNotesOpen(false);
      if (except !== "gallery") setGalleryOpen(false);
      if (except !== "codex") {
        setCodexOpen(false);
        setCodexInitialPresetSubTab(undefined);
        setCodexInitialWorldbookSeed(null);
        setCodexInitialWorldbookJump(null);
        setCodexInitialModelTarget(null);
      }
      if (except !== "branchTree") setBacklogOpen(false);
      if (except !== "presetTuning") setPresetTuningOpen(false);
      if (except !== "shortcutHelp") setShortcutsHelpOpen(false);
      if (except !== "wideStatus") setWideWidgetModalOpen(false);
      if (except !== "chapterJump") setChapterJumpOpen(false);
      if (except !== "openingPicker") setOpeningPickerState(null);
      if (except !== "cgStudio") setCgStudioOpen(false);
      if (except !== "sync") {
        setSyncAutoStartScanner(false);
        setSyncOpen(false);
      }
      setModelMenuOpen(false);
      setViewMenuOpen(false);
      setDirectorPopoverOpen(false);
      setSparksPopoverOpen(false);
      setToolkitMenuOpen(false);
      setMetricsPopoverOpen(false);
      setCloseLocalPopoversNonce((n) => n + 1);
      setContextMenu(null);
      setSelectionAnchor(null);
    },
    [setGalleryOpen, setCgStudioOpen],
  );

  const closeAllSubPanels = useCallback(
    (except?: TheaterSubPanelId, onAfterConfirmed?: () => void): boolean => {
      if (workshopOpen && except !== "workshop" && workshopDirtyRef.current) {
        void confirmTheaterAction({
          title: "离开写卡工坊？",
          message: "写卡工坊有尚未保存的修改，确定放弃修改并切换面板吗？",
          confirmLabel: "放弃并切换",
          cancelLabel: "继续编辑",
        }).then((ok) => {
          if (!ok) return;
          closeAllSubPanelsImmediate(except);
          onAfterConfirmed?.();
        });
        return false;
      }
      closeAllSubPanelsImmediate(except);
      return true;
    },
    [workshopOpen, closeAllSubPanelsImmediate],
  );
  closeAllSubPanelsRef.current = closeAllSubPanels;

  const handleCloseTopBarPopovers = useCallback(() => {
    setModelMenuOpen(false);
    setViewMenuOpen(false);
  }, []);

  const handleCloseComposerPopovers = useCallback(() => {
    setToolkitMenuOpen(false);
    setDirectorPopoverOpen(false);
    setSparksPopoverOpen(false);
    setMetricsPopoverOpen(false);
    setCloseLocalPopoversNonce((n) => n + 1);
  }, []);

  const activeCardCharVars = useMemo<Record<string, string>>(() => {
    const cardId = activeCard?.id;
    if (!cardId) return {};
    const fromSnapshot = theaterSnapshot?.cardVars?.[cardId];
    const fromOverride = charVarsOverridesByCardId[cardId];
    if (!fromSnapshot && !fromOverride) return {};
    return {
      ...(fromSnapshot ?? {}),
      ...(fromOverride ?? {}),
    };
  }, [activeCard?.id, theaterSnapshot?.cardVars, charVarsOverridesByCardId]);

  const latestBranchStatData = useMemo(
    () => stagePages[stagePages.length - 1]?.stageTurn.statData ?? activeNodeStatData,
    [stagePages, activeNodeStatData],
  );

  const widgetSeedChatMessages = useMemo(
    () =>
      buildWidgetSeedChatMessages({
        turns: activeSession?.turns ?? [],
        storyNodes: activeSession?.storyNodes,
        personaName: activePersonaName,
        card: activeCard,
        fallbackStatData: latestBranchStatData,
      }),
    [
      activeSession?.turns,
      activeSession?.storyNodes,
      activePersonaName,
      activeCard,
      latestBranchStatData,
    ],
  );

  const widgetSeedContext = useMemo(
    () =>
      buildWidgetSeedContext({
        statData: activeNodeStatData,
        previousStatData: previousNodeStatData,
        variables: activeSession?.variables,
        globalVars: theaterSnapshot?.globalVars,
        charVars: activeCardCharVars,
        turns: activeSession?.turns ?? [],
        storyNodes: activeSession?.storyNodes,
        precomputedChatMessages: widgetSeedChatMessages,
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
        memoryTables: activeSession?.memoryTables,
        quickReplySets,
      }),
    [
      activeNodeStatData,
      previousNodeStatData,
      activeSession?.variables,
      theaterSnapshot?.globalVars,
      activeCardCharVars,
      activeSession?.turns,
      activeSession?.storyNodes,
      widgetSeedChatMessages,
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
      activeSession?.memoryTables,
      quickReplySets,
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
      const capturedSessionId = activeSession.id;
      setSwitchingGreeting(true);
      setOpeningPickerState(null);
      try {
        const res = await theaterApi.bridgeMessagesBatch(capturedSessionId, [
          { op: "set", messageId: 0, swipeId: targetIdx },
        ]);
        if (res.session) {
          setSessions((prev) => upsertSessionSummaryLocal(prev, res.session));
          if (activeSessionIdRef.current !== capturedSessionId) return;
          setActiveSession(res.session);
          setBeatIndex(0);
          theaterFoley.playPageTurn("forward");
          showNotice(
            `已切换至 #${target.ordinal}「${target.title}」（${target.badgeLabel}）`,
          );
        }
      } catch (err) {
        if (activeSessionIdRef.current === capturedSessionId) {
          showNotice(`切换开场白失败：${String(err)}`);
        }
      } finally {
        setSwitchingGreeting(false);
      }
    },
    [activeSession, sending, switchingGreeting, classifiedActiveOpenings, showNotice],
  );

  const handleUpdateWidgetStatData = useCallback(
    async (nextStat: Record<string, unknown>, merge: boolean) => {
      if (!activeSession?.id) return;
      const capturedSessionId = activeSession.id;
      try {
        const updated = await theaterApi.updateStatData(capturedSessionId, nextStat, {
          nodeId: displayedStageTurn?.id ?? null,
          merge,
        });
        if (activeSessionIdRef.current !== capturedSessionId) return;
        setActiveSession(updated);
      } catch (err) {
        if (activeSessionIdRef.current === capturedSessionId) {
          showNotice(`状态变量写回失败：${String(err)}`);
        }
      }
    },
    [activeSession?.id, displayedStageTurn?.id, showNotice],
  );

  const totalFrontispieceStatusFields = useMemo(
    () => frontispieceStatusBlocks.reduce((acc, b) => acc + b.fields.length, 0),
    [frontispieceStatusBlocks],
  );
  const activeDockWidthPx = activeCard?.id ? (dockWidthByCard[activeCard.id] ?? null) : null;
  const handleResizeDockWidth = useCallback(
    (nextWidthPx: number | null) => {
      const cardId = activeCard?.id;
      if (!cardId) return;
      theaterReaderStore.persistDockWidthForCard(cardId, nextWidthPx);
    },
    [activeCard?.id],
  );
  const mvuStaleOnCurrentTurn = useMemo(() => {
    if (!displayedStageTurn || !cardHasMvu) return false;
    const firstNodeId = activeSession?.storyNodes?.[0]?.id ?? activeSession?.turns?.[0]?.id;
    if (firstNodeId && displayedStageTurn.id === firstNodeId) return false;
    const hasOwnStatData = Boolean(
      displayedStageTurn.statData && Object.keys(displayedStageTurn.statData).length > 0,
    );
    return hasOwnStatData && canonicalActiveTurn.status.staleMvu;
  }, [
    displayedStageTurn,
    cardHasMvu,
    activeSession?.storyNodes,
    activeSession?.turns,
    canonicalActiveTurn.status.staleMvu,
  ]);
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
  const isPureInteractiveWidgetPage =
    effectiveRenderPipeline === "tavern_compat" &&
    Boolean(preparedActiveTavernPage) &&
    preparedActiveTavernPage!.prose.trim().length === 0 &&
    preparedActiveTavernPage!.inlineWidgets.length > 0;
  const cardRendersInlineStatus =
    effectiveRenderPipeline === "tavern_compat" &&
    Boolean(preparedActiveTavernPage) &&
    cardHtmlWidgets.statusWidgets.length === 0 &&
    (/<details\b[^>]*>[\s\S]*?<summary\b[^>]*>[^<]*(?:状态|档案|属性|status|hud)/i.test(
      preparedActiveTavernPage!.prose,
    ) ||
      preparedActiveTavernPage!.inlineWidgets.some((w) =>
        /状态栏|状态面板|status/i.test(w.name),
      ));
  // Render at most ONE status entry on screen:
  // - Normal prose turns with status data show the inline `本幕状态档案` footer strip (and suppress the duplicate toolbar pill).
  // - Pure interactive card UIs (e.g. galleries/openers) or cards already rendering an inline status block suppress the footer strip
  //   and expose only the single quiet `状态档案` pill in the bottom toolbar.
  const showInlineFooterStatusBar =
    showWideFooterStatusBar && !isPureInteractiveWidgetPage && !cardRendersInlineStatus;
  const showToolbarStatusButton = showWideFooterStatusBar && !showInlineFooterStatusBar;
  const handleOpenStatusDockFromNotes = useCallback(() => {
    setNotesOpen(false);
    setDockPanelTab(cardHtmlWidgets.statusWidgets.length > 0 ? "card_html" : "grimoire");
    setStatusDockOpenForActiveCard(true);
  }, [cardHtmlWidgets.statusWidgets.length, setStatusDockOpenForActiveCard]);

  const hasDedicatedTheaterDefault = Boolean(runtimeConfig?.narrative_primary?.model?.trim());
  const theaterDefaultProvider = hasDedicatedTheaterDefault
    ? runtimeConfig?.narrative_primary?.provider?.trim() ||
      runtimeConfig?.reason_primary?.provider ||
      ""
    : runtimeConfig?.reason_primary?.provider || "";
  const theaterDefaultModel = hasDedicatedTheaterDefault
    ? runtimeConfig?.narrative_primary?.model?.trim() || ""
    : runtimeConfig?.reason_primary?.model || "";
  const effectiveProvider = activeSession?.providerOverride || theaterDefaultProvider;
  const effectiveModel = activeSession?.modelOverride || theaterDefaultModel;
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

  // Refresh runtimeConfig & modelCatalog when opening the model switcher or closing Codex
  // so any selective `enabled_models` or default-model edits take effect immediately.
  useEffect(() => {
    if (!modelMenuOpen && codexOpen) return;
    void Promise.all([
      commandBus.getRuntimeConfig().catch(() => null),
      commandBus.getModelCatalog().catch(() => null),
    ]).then(([cfg, cat]) => {
      if (cfg) setRuntimeConfig(cfg);
      if (cat) setModelCatalog(cat);
    });
  }, [modelMenuOpen, codexOpen]);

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
      if (runtimeConfig?.narrative_primary?.provider === prov && runtimeConfig.narrative_primary.model) {
        keepActive.push(runtimeConfig.narrative_primary.model);
      }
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
    let cacheReportedTurns = 0;
    let cacheReportedPromptTokens = 0;
    let totalCostUsd = 0;
    let hasKnownCost = false;
    for (const page of stagePages) {
      const m = page.stageTurn.metrics;
      if (!m) continue;
      turns += 1;
      promptTokens += m.promptTokens;
      completionTokens += m.completionTokens;
      if (typeof m.cachedTokens === "number" && Number.isFinite(m.cachedTokens)) {
        cacheReportedTurns += 1;
        cachedTokens += m.cachedTokens;
        cacheReportedPromptTokens += m.promptTokens;
      }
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
      totalTurnsWithMetrics: turns,
      promptTokens,
      completionTokens,
      cachedTokens,
      cacheReportedTurns,
      cacheReportedPromptTokens,
      cacheRatio:
        cacheReportedTurns > 0
          ? cacheReportedPromptTokens > 0
            ? cachedTokens / cacheReportedPromptTokens
            : 0
          : null,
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
            : hasDedicatedTheaterDefault
              ? `本篇已恢复跟随剧场默认（${theaterDefaultModel}）`
              : "本篇已恢复跟随全局主推理模型",
        );
      } catch (err) {
        showNotice(`切换模型失败：${String(err)}`);
      }
    },
    [
      activeSession,
      hasDedicatedTheaterDefault,
      refreshTheaterCatalog,
      showNotice,
      theaterDefaultModel,
    ],
  );

  const handleSetTheaterDefaultModel = useCallback(
    async (provider: string, model: string) => {
      const trimmedModel = model.trim();
      const trimmedProvider = provider.trim();
      if (!trimmedModel) return;
      try {
        theaterFoley.playClick("soft");
        const freshCfg = (await commandBus.getRuntimeConfig().catch(() => null)) ?? runtimeConfig;
        if (!freshCfg) {
          showNotice("无法读取运行配置，暂不能设置剧场默认模型");
          return;
        }
        const nextCfg = {
          ...freshCfg,
          narrative_primary: {
            ...(freshCfg.narrative_primary ?? {}),
            provider: trimmedProvider,
            model: trimmedModel,
          },
        };
        await commandBus.saveRuntimeConfig(nextCfg);
        setRuntimeConfig(nextCfg);
        if (activeSession && (activeSession.providerOverride || activeSession.modelOverride)) {
          const updated = await theaterApi.updateSettings(activeSession.id, {
            providerOverride: null,
            modelOverride: null,
          });
          setActiveSession(updated);
          await refreshTheaterCatalog();
        }
        setModelMenuOpen(false);
        showNotice(`已将「${trimmedModel}」设为剧场默认主模型（不影响桌宠与副模型）`);
      } catch (err) {
        showNotice(`设置剧场默认模型失败：${String(err)}`);
      }
    },
    [activeSession, refreshTheaterCatalog, runtimeConfig, showNotice],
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

  displayedStageTurnIdRef.current = displayedStageTurn?.id ?? null;

  useEffect(() => {
    if (!isLiveStreamingTurn && !sending) {
      setStreamingScrollDetached(false);
    }
  }, [isLiveStreamingTurn, sending]);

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
      streamFinalizedAtRef.current = Date.now();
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

    if (pageChanged && !justFinishedThisStream) {
      const targetNodeId = displayedStageTurn?.id ?? null;
      const pending = pendingScrollRestoreRef.current;
      const pendingTop =
        pending &&
        targetNodeId &&
        pending.nodeId === targetNodeId &&
        Date.now() <= pending.expiresAt
          ? pending.targetTop
          : null;
      const savedTop =
        pendingTop ??
        (targetNodeId ? (scrollTopByNodeIdRef.current.get(targetNodeId) ?? null) : null);

      if (savedTop !== null && savedTop > 0 && targetNodeId) {
        el.scrollTop = savedTop;
        lastKnownScrollTopRef.current = el.scrollTop;
        pendingScrollRestoreRef.current = {
          nodeId: targetNodeId,
          targetTop: savedTop,
          expiresAt: Date.now() + 850,
        };
        isUserNearBottomRef.current = el.scrollHeight - el.scrollTop - el.clientHeight < 64;
      } else if (isViewingHistory || clampedBeatIndex === 0) {
        pendingScrollRestoreRef.current = null;
        el.scrollTop = 0;
        lastKnownScrollTopRef.current = 0;
        isUserNearBottomRef.current = el.scrollHeight - el.clientHeight < 64;
      }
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

  // Keep viewport anchored to the bottom right after streaming ends, re-apply saved scrollTop
  // within the 850ms iframe/ResizeObserver growth grace window when returning to a page, and
  // follow positive interactive iframe growth (`delta > 0`) when the user is already near bottom
  // or the visible iframe overflows past the bottom edge of `.theater-manuscript-leaf`.
  useEffect(() => {
    const reapplyGraceScroll = (ev?: Event) => {
      const node = manuscriptScrollRef.current;
      if (!node) return;
      const pending = pendingScrollRestoreRef.current;
      if (pending) {
        if (Date.now() > pending.expiresAt || displayedStageTurnIdRef.current !== pending.nodeId) {
          pendingScrollRestoreRef.current = null;
        } else {
          node.scrollTop = pending.targetTop;
          lastKnownScrollTopRef.current = node.scrollTop;
          return;
        }
      }
      if (Date.now() - streamFinalizedAtRef.current <= 850) {
        if (isUserNearBottomRef.current) {
          node.scrollTop = node.scrollHeight;
          lastKnownScrollTopRef.current = node.scrollTop;
        }
        return;
      }

      const detail =
        ev instanceof CustomEvent
          ? (ev.detail as { delta?: number; height?: number; iframeEl?: HTMLIFrameElement | null } | null | undefined)
          : undefined;
      const delta =
        typeof detail?.delta === "number" && Number.isFinite(detail.delta) ? detail.delta : 0;
      if (delta <= 0) return;

      const iframeEl = detail?.iframeEl ?? null;
      if (iframeEl && !node.contains(iframeEl)) return;

      const prevDistanceFromBottom =
        node.scrollHeight - delta - node.scrollTop - node.clientHeight;
      const wasNearBottom = prevDistanceFromBottom <= 64;

      const leafRect = node.getBoundingClientRect();
      const iframeRect = iframeEl ? iframeEl.getBoundingClientRect() : null;
      const iframeVisibleAndOverflowingBottom = Boolean(
        iframeRect &&
          iframeRect.height > 0 &&
          iframeRect.top < leafRect.bottom &&
          iframeRect.bottom > leafRect.bottom,
      );

      if (!wasNearBottom && !iframeVisibleAndOverflowingBottom) return;

      let scrollByPx = delta;
      if (iframeRect) {
        const overflowBelowLeaf = Math.ceil(iframeRect.bottom - leafRect.bottom) + 8;
        if (overflowBelowLeaf <= 0) return;
        scrollByPx = Math.min(delta, overflowBelowLeaf);
        const maxScrollKeepingTopVisible = Math.max(
          0,
          Math.floor(iframeRect.top - leafRect.top),
        );
        scrollByPx = Math.min(scrollByPx, maxScrollKeepingTopVisible);
      }
      if (scrollByPx <= 0) return;

      const maxScrollTop = Math.max(0, node.scrollHeight - node.clientHeight);
      const nextScrollTop = Math.min(maxScrollTop, node.scrollTop + scrollByPx);
      if (nextScrollTop > node.scrollTop) {
        node.scrollTop = nextScrollTop;
        lastKnownScrollTopRef.current = node.scrollTop;
        isUserNearBottomRef.current =
          node.scrollHeight - node.scrollTop - node.clientHeight < 64;
      }
    };
    window.addEventListener("elaina:theater-iframe-resized", reapplyGraceScroll);
    let ro: ResizeObserver | null = null;
    const scroller = manuscriptScrollRef.current;
    const contentChild = scroller?.firstElementChild ?? null;
    if (typeof ResizeObserver !== "undefined" && contentChild) {
      ro = new ResizeObserver(() => {
        reapplyGraceScroll();
      });
      ro.observe(contentChild);
    }
    return () => {
      window.removeEventListener("elaina:theater-iframe-resized", reapplyGraceScroll);
      ro?.disconnect();
    };
  }, [displayedStageTurn?.id]);

  const handleStreamAutoScroll = useCallback(() => {
    const node = manuscriptScrollRef.current;
    if (node && isUserNearBottomRef.current) {
      node.scrollTop = node.scrollHeight;
      lastKnownScrollTopRef.current = node.scrollTop;
    }
  }, []);

  const handleSnapToStreamingBottom = useCallback(() => {
    theaterFoley.playClick("soft");
    pendingScrollRestoreRef.current = null;
    isUserNearBottomRef.current = true;
    setStreamingScrollDetached(false);
    const node = manuscriptScrollRef.current;
    if (node) {
      node.scrollTop = node.scrollHeight;
      lastKnownScrollTopRef.current = node.scrollTop;
    }
  }, []);

  const captureCurrentScrollPosition = useCallback(() => {
    const top = manuscriptScrollRef.current?.scrollTop ?? lastKnownScrollTopRef.current ?? 0;
    const nodeId = displayedStageTurn?.id ?? currentStoryNode?.id ?? null;
    if (nodeId) {
      scrollTopByNodeIdRef.current.set(nodeId, top);
    }
    if (!isViewingHistory && activeSession && totalPages > 0) {
      setContinueAnchor({
        sessionId: activeSession.id,
        leafNodeId: activeSession.activeLeafId ?? nodeId,
        pageIndex: totalPages - 1,
        scrollTop: top,
      });
    }
  }, [
    displayedStageTurn?.id,
    currentStoryNode?.id,
    isViewingHistory,
    activeSession,
    totalPages,
    setContinueAnchor,
  ]);

  const armPendingScrollRestore = useCallback(
    (targetNodeId: string | null | undefined, explicitTop?: number) => {
      if (!targetNodeId) {
        pendingScrollRestoreRef.current = null;
        return;
      }
      const targetTop =
        explicitTop !== undefined
          ? explicitTop
          : (scrollTopByNodeIdRef.current.get(targetNodeId) ?? 0);
      if (targetTop > 0) {
        pendingScrollRestoreRef.current = {
          nodeId: targetNodeId,
          targetTop,
          expiresAt: Date.now() + 850,
        };
      } else {
        pendingScrollRestoreRef.current = null;
      }
    },
    [],
  );

  const flipToPreviousPage = useCallback(() => {
    if (totalPages <= 1 || activePageIndex <= 0) return;
    captureCurrentScrollPosition();
    stopAudioAndLease();
    const prevIdx = activePageIndex - 1;
    armPendingScrollRestore(stagePages[prevIdx]?.stageTurn?.id);
    setViewingPageIndex(prevIdx);
    triggerPageFlip("chapter-back", true);
  }, [
    totalPages,
    activePageIndex,
    captureCurrentScrollPosition,
    stopAudioAndLease,
    armPendingScrollRestore,
    stagePages,
    triggerPageFlip,
  ]);

  const flipToNextPage = useCallback(() => {
    if (totalPages <= 1 || activePageIndex >= totalPages - 1) return;
    captureCurrentScrollPosition();
    const nextIdx = activePageIndex + 1;
    armPendingScrollRestore(stagePages[nextIdx]?.stageTurn?.id);
    setViewingPageIndex(nextIdx >= totalPages - 1 ? null : nextIdx);
    if (nextIdx < totalPages - 1) {
      setBeatIndex(0);
    }
    triggerPageFlip("chapter", true);
  }, [
    totalPages,
    activePageIndex,
    captureCurrentScrollPosition,
    armPendingScrollRestore,
    stagePages,
    triggerPageFlip,
  ]);

  const jumpToPage = useCallback(
    (targetIdx: number) => {
      if (totalPages <= 1 || targetIdx < 0 || targetIdx >= totalPages) return;
      if (targetIdx === activePageIndex) return;
      captureCurrentScrollPosition();
      const goingBack = targetIdx < activePageIndex;
      if (goingBack) stopAudioAndLease();
      armPendingScrollRestore(stagePages[targetIdx]?.stageTurn?.id);
      setViewingPageIndex(targetIdx >= totalPages - 1 ? null : targetIdx);
      if (targetIdx < totalPages - 1) {
        setBeatIndex(0);
      }
      triggerPageFlip(goingBack ? "chapter-back" : "chapter", true);
    },
    [
      totalPages,
      activePageIndex,
      captureCurrentScrollPosition,
      stopAudioAndLease,
      armPendingScrollRestore,
      stagePages,
      triggerPageFlip,
    ],
  );

  const handleReturnToContinuePoint = useCallback(() => {
    if (!activeSession || totalPages === 0) return;
    captureCurrentScrollPosition();
    const savedAnchor =
      continueAnchor && continueAnchor.sessionId === activeSession.id ? continueAnchor : null;
    const leafNodeId =
      savedAnchor?.leafNodeId ??
      stagePages[totalPages - 1]?.stageTurn?.id ??
      activeSession.activeLeafId ??
      null;
    const savedScrollTop =
      (leafNodeId ? scrollTopByNodeIdRef.current.get(leafNodeId) : undefined) ??
      savedAnchor?.scrollTop ??
      0;
    armPendingScrollRestore(leafNodeId, savedScrollTop);
    if (
      savedAnchor?.leafNodeId &&
      activeSession.activeLeafId &&
      savedAnchor.leafNodeId !== activeSession.activeLeafId
    ) {
      void handleSelectTreeNode(savedAnchor.leafNodeId, false);
      return;
    }
    setViewingPageIndex(null);
    triggerPageFlip("chapter", true);
  }, [
    activeSession,
    totalPages,
    captureCurrentScrollPosition,
    continueAnchor,
    stagePages,
    armPendingScrollRestore,
    handleSelectTreeNode,
    triggerPageFlip,
  ]);

  const handleManuscriptWheel = useCallback(
    (e: React.WheelEvent<HTMLDivElement>) => {
      pendingScrollRestoreRef.current = null;
      if ((isLiveStreamingTurn || sending) && !isViewingHistory && e.deltaY < 0) {
        isUserNearBottomRef.current = false;
        setStreamingScrollDetached(true);
      }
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
    [
      isLiveStreamingTurn,
      isViewingHistory,
      totalPages,
      sending,
      activePageIndex,
      typography.wheelPageFlip,
      flipToPreviousPage,
      flipToNextPage,
    ],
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
    if (!canUseTts || isLiveStreamingTurn) {
      stopAudioAndLease();
      return;
    }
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
      let audio: HTMLAudioElement | null = null;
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

        audio = new Audio(resolveAudioSrc(wavPath));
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

        const activeBeatAudio = audio;
        const driveLipSync = () => {
          if (cancelled || audioRef.current !== activeBeatAudio || activeBeatAudio.paused || activeBeatAudio.ended) {
            if (!cancelled && audioRef.current === activeBeatAudio) {
              mouthSignalRef.current.reset();
            }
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
          activeBeatAudio.onended = null;
          activeBeatAudio.onpause = null;
          if (typeof activeBeatAudio.removeAttribute === "function") {
            activeBeatAudio.removeAttribute("src");
          } else {
            activeBeatAudio.src = "";
          }
          if (typeof activeBeatAudio.load === "function") {
            activeBeatAudio.load();
          }
          if (cancelled || audioRef.current !== activeBeatAudio) {
            return;
          }
          setAudioPlaying(false);
          mouthSignalRef.current.reset();
          if (lipSyncRafRef.current !== null) {
            cancelAnimationFrame(lipSyncRafRef.current);
            lipSyncRafRef.current = null;
          }
          audioRef.current = null;
          const token = leaseTokenRef.current;
          if (token !== null) {
            leaseTokenRef.current = null;
            void theaterApi.releaseAudioLease(token).catch(() => {});
          }
          closeActiveAudioContext();
        };

        activeBeatAudio.onended = cleanupPlayback;
        activeBeatAudio.onpause = cleanupPlayback;
        setAudioPlaying(true);
        lipSyncRafRef.current = requestAnimationFrame(driveLipSync);
        await activeBeatAudio.play();
      } catch {
        if (!cancelled && (!audio || audioRef.current === audio)) {
          stopAudioAndLease();
        }
      }
    });

    return () => {
      cancelled = true;
    };
  }, [canUseTts, voiceOn, isViewingHistory, isLiveStreamingTurn, currentBeat, clampedBeatIndex, currentBeats, synthesizeBeat, stopAudioAndLease, closeActiveAudioContext]);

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
      if (sendingRef.current && activeSessionIdRef.current === sessionId) {
        setConfirmDeleteSessionId(null);
        showNotice("当前篇章正在生成中，请先停笔再删除");
        return;
      }
      await deleteSession(sessionId);
    },
    [setConfirmDeleteSessionId, showNotice, deleteSession],
  );

  const handleGenerateSparks = useCallback(
    async (styleOverride?: string) => {
      if (!activeSession || !latestStageTurn || sending) return;
      const capturedSessionId = activeSession.id;
      const turnId = latestStageTurn.id;
      const chosenStyle = (styleOverride ?? sparksStyleHint).trim() || "综合";
      const cacheKey = `${turnId}::${chosenStyle}`;
      const reqSeq = ++sparksReqSeqRef.current;
      sparksInFlightRef.current.add(cacheKey);
      setGeneratingSparksKey(cacheKey);
      setSparksErrorByKey((prev) => {
        if (!(cacheKey in prev)) return prev;
        const next = { ...prev };
        delete next[cacheKey];
        return next;
      });
      theaterFoley.playClick("soft");
      try {
        const res = await theaterApi.generateSparks(capturedSessionId, {
          nodeId: turnId,
          styleHint: chosenStyle !== "综合" ? chosenStyle : null,
        });
        if (
          activeSessionIdRef.current === capturedSessionId &&
          latestStageTurnIdRef.current === turnId
        ) {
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
        if (
          activeSessionIdRef.current === capturedSessionId &&
          sparksReqSeqRef.current === reqSeq
        ) {
          theaterFoley.playClick("brass");
        }
      } catch (err) {
        const errMsg = String(err instanceof Error ? err.message : err || "未知错误").trim();
        if (
          activeSessionIdRef.current === capturedSessionId &&
          latestStageTurnIdRef.current === turnId
        ) {
          setSparksErrorByKey((prev) => ({
            ...prev,
            [cacheKey]: errMsg,
          }));
        }
        if (
          activeSessionIdRef.current === capturedSessionId &&
          sparksReqSeqRef.current === reqSeq
        ) {
          showNotice(`生成「${chosenStyle}」续写灵感失败：${errMsg}`);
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
      const capturedSessionId = activeSession.id;
      setExpandingSparkIdx(idx);
      theaterFoley.playClick("soft");
      try {
        const res = await theaterApi.impersonate(capturedSessionId, spark);
        if (activeSessionIdRef.current !== capturedSessionId) return;
        setRestoreComposerDraft({ id: Date.now(), text: res.draft, mode: "replace" });
        setSparksPopoverOpen(false);
        theaterFoley.playClick("brass");
        showNotice("已将灵感扩写为完整台词并填入输入框");
      } catch (err) {
        if (activeSessionIdRef.current === capturedSessionId) {
          showNotice(`灵感扩写失败：${String(err)}`);
        }
      } finally {
        setExpandingSparkIdx(null);
      }
    },
    [activeSession, sending, impersonating, expandingSparkIdx, showNotice],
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
      const capturedSessionId = activeSession.id;
      setSavingMemoryTables(true);
      try {
        const updated = await theaterApi.updateMemoryTables(capturedSessionId, opts);
        if (activeSessionIdRef.current !== capturedSessionId) return;
        setActiveSession(updated);
      } catch (err) {
        if (activeSessionIdRef.current === capturedSessionId) {
          showNotice(`更新记忆表册失败：${String(err)}`);
        }
      } finally {
        setSavingMemoryTables(false);
      }
    },
    [activeSession, showNotice],
  );

  const handleRefreshMemoryTables = useCallback(async () => {
    if (!activeSession || refreshingMemoryTables) return;
    const capturedSessionId = activeSession.id;
    setRefreshingMemoryTables(true);
    try {
      const res = await theaterApi.refreshMemoryTables(capturedSessionId);
      if (activeSessionIdRef.current !== capturedSessionId) return;
      setActiveSession(res.session);
      theaterFoley.playWaxSeal();
      showNotice(
        res.appliedOps > 0
          ? `AI 已梳理近期剧情并更新 ${res.appliedOps} 条记忆表项`
          : "AI 已核对近期剧情，当前记忆表册无需改动",
      );
    } catch (err) {
      if (activeSessionIdRef.current === capturedSessionId) {
        showNotice(`AI 梳理填表失败：${String(err)}`);
      }
    } finally {
      setRefreshingMemoryTables(false);
    }
  }, [activeSession, refreshingMemoryTables, showNotice]);

  const lastSyncedNotesSigRef = useRef<{
    sessionId: string | null;
    authorNote: string;
    authorNoteDepth: number;
    authorNoteRole: "system" | "user" | "assistant";
    storySummary: string;
    compactionJson: string;
  } | null>(null);

  useEffect(() => {
    if (!activeSession) {
      lastSyncedNotesSigRef.current = null;
      return;
    }
    const nextAuthorNote = activeSession.authorNote ?? "";
    const nextDepth =
      typeof activeSession.authorNoteDepth === "number" ? activeSession.authorNoteDepth : 4;
    const nextRole: "system" | "user" | "assistant" = activeSession.authorNoteRole ?? "system";
    const nextSummary = activeSession.storySummary ?? "";
    const nextCompaction: TheaterCompactionSettings = {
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
    };
    const nextCompactionJson = JSON.stringify(nextCompaction);
    const prev = lastSyncedNotesSigRef.current;
    const sessionChanged = !prev || prev.sessionId !== activeSession.id;

    if (sessionChanged || prev.authorNote !== nextAuthorNote) {
      setNoteAuthorDraft(nextAuthorNote);
    }
    if (sessionChanged || prev.authorNoteDepth !== nextDepth) {
      setNoteDepthDraft(nextDepth);
    }
    if (sessionChanged || prev.authorNoteRole !== nextRole) {
      setNoteRoleDraft(nextRole);
    }
    if (sessionChanged || prev.storySummary !== nextSummary) {
      setNoteSummaryDraft(nextSummary);
    }
    if (sessionChanged || prev.compactionJson !== nextCompactionJson) {
      setCompactionDraft(nextCompaction);
    }
    if (sessionChanged) {
      setEditingChronicleId(null);
    }
    lastSyncedNotesSigRef.current = {
      sessionId: activeSession.id,
      authorNote: nextAuthorNote,
      authorNoteDepth: nextDepth,
      authorNoteRole: nextRole,
      storySummary: nextSummary,
      compactionJson: nextCompactionJson,
    };
  }, [
    activeSession?.id,
    activeSession?.authorNote,
    activeSession?.authorNoteDepth,
    activeSession?.authorNoteRole,
    activeSession?.storySummary,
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
    const keepRecent = Math.max(1, compactionKeepRecent || 6);
    const batchSize = Math.max(2, compactionBatchSize || 10);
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
  }, [stagePages, activeSession?.chronicles, compactionKeepRecent, compactionBatchSize]);

  const bookmarkRailHidden =
    effectiveRenderPipeline === "tavern_compat" && (!tavernShowLeftFolio || isModernTavernSurface);

  const chapterIndexRegexSig = useMemo(
    () =>
      mergedDisplayRegexScripts
        .map((s) => `${s.id}:${s.enabled ? 1 : 0}:${s.findRegex.length}:${s.replaceString.length}`)
        .join("|"),
    [mergedDisplayRegexScripts],
  );

  const chapterIndexMaxRegexDepth = useMemo(() => {
    let maxDepth: number | null = null;
    for (const s of mergedDisplayRegexScripts) {
      if (!s || s.enabled === false) continue;
      if (typeof s.minDepth === "number" && Number.isFinite(s.minDepth) && s.minDepth >= 0) {
        maxDepth = maxDepth === null ? s.minDepth : Math.max(maxDepth, s.minDepth);
      }
      if (typeof s.maxDepth === "number" && Number.isFinite(s.maxDepth) && s.maxDepth >= 0) {
        maxDepth = maxDepth === null ? s.maxDepth : Math.max(maxDepth, s.maxDepth);
      }
    }
    return maxDepth;
  }, [mergedDisplayRegexScripts]);

  const buildChapterIndexEntry = useMemo(() => {
    const byParent = new Map<string, TheaterStoryNode[]>();
    const nodeById = new Map<string, TheaterStoryNode>();
    for (const n of storyNodes) {
      nodeById.set(n.id, n);
      const pk = n.parentId ?? "__root__";
      const list = byParent.get(pk) ?? [];
      list.push(n);
      byParent.set(pk, list);
    }
    const macroNames = { userName: activePersonaName, charName: activeCard?.name };
    const cache = chapterPreviewCacheRef.current;
    return (page: StagePageEntry, idx: number): TheaterChapterIndexEntry => {
      const nodeId = page.stageTurn.id;
      const node = nodeById.get(nodeId);
      const siblings = node ? (byParent.get(node.parentId ?? "__root__") ?? [node]) : [];
      const siblingIndex = Math.max(0, siblings.findIndex((s) => s.id === nodeId));
      const firstBeat = page.stageTurn.beats[0];
      const sourceText =
        page.stageTurn.beats.length === 1 && page.stageTurn.rawOutput?.trim()
          ? page.stageTurn.rawOutput
          : (firstBeat?.displayText ?? "");
      const rawFloorDepth = Math.max(0, stagePages.length - 1 - idx);
      const effectiveFloorDepth =
        chapterIndexMaxRegexDepth === null
          ? 0
          : Math.min(rawFloorDepth, chapterIndexMaxRegexDepth + 1);
      const cacheKey = `${nodeId}|${sourceText.length}|${sourceText.slice(0, 24)}|${chapterIndexRegexSig}|${activePersonaName}|${activeCard?.name ?? ""}|${effectiveFloorDepth}`;
      let preview = cache.get(cacheKey);
      if (preview === undefined) {
        preview =
          extractTheaterStatusBlocks(
            sourceText,
            "auto",
            false,
            mergedDisplayRegexScripts,
            macroNames,
            { floorDepth: effectiveFloorDepth },
          )
            .prose.replace(/@@ELAINA_(?:HTML|FOLD|BANNER)_BLOCK_\d+@@/g, " ")
            .replace(/\s+/g, " ")
            .trim() || "（空白篇章）";
        if (cache.size > 600) {
          cache.clear();
        }
        cache.set(cacheKey, preview);
      }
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
    };
  }, [
    storyNodes,
    stagePages.length,
    chapterIndexMaxRegexDepth,
    chapterIndexRegexSig,
    mergedDisplayRegexScripts,
    activePersonaName,
    activeCard?.name,
    branchChronicleStats.hiddenNodeIds,
  ]);

  // Full list is derived per `stagePages` (NOT `activePageIndex`) so Grimoire page-flips stay O(1)
  // and preserve array reference stability for React.memo children.
  const fullChapterIndexEntries = useMemo<TheaterChapterIndexEntry[]>(() => {
    if (!chapterJumpOpen && bookmarkRailHidden) return [];
    return stagePages.map((page, idx) => buildChapterIndexEntry(page, idx));
  }, [chapterJumpOpen, bookmarkRailHidden, stagePages, buildChapterIndexEntry]);

  const chapterIndexEntries = useMemo<TheaterChapterIndexEntry[]>(() => {
    const buildEntry = buildChapterIndexEntry;
    if (!chapterJumpOpen && bookmarkRailHidden) {
      const activePage = stagePages[activePageIndex];
      if (!activePage) return [];
      const onDemand: TheaterChapterIndexEntry[] = [];
      onDemand[activePageIndex] = buildEntry(activePage, activePageIndex);
      return onDemand;
    }
    return fullChapterIndexEntries;
  }, [
    activePageIndex,
    chapterJumpOpen,
    bookmarkRailHidden,
    stagePages,
    buildChapterIndexEntry,
    fullChapterIndexEntries,
  ]);

  const handleSaveStoryNotes = useCallback(async () => {
    const mem = theaterMemoryStore.getState();
    if (!activeSession || mem.savingNotes) return;
    const capturedSessionId = activeSession.id;
    setSavingNotes(true);
    try {
      const updated = await theaterApi.updateSettings(capturedSessionId, {
        personaId: notePersonaDraft.trim() ? notePersonaDraft.trim() : null,
        userNameOverride: noteUserNameOverrideDraft.trim()
          ? noteUserNameOverrideDraft.trim()
          : null,
        authorNote: mem.noteAuthorDraft,
        authorNoteDepth: Math.max(0, Math.min(24, Math.round(mem.noteDepthDraft || 0))),
        authorNoteRole: mem.noteRoleDraft,
        storySummary: mem.noteSummaryDraft,
        compaction: mem.compactionDraft,
      });
      if (activeSessionIdRef.current === capturedSessionId) {
        theaterFoley.playWaxSeal();
        setActiveSession(updated);
      }
      await refreshTheaterCatalog();
      if (activeSessionIdRef.current === capturedSessionId) {
        showNotice("已保存本篇人设、作者注与压缩策略");
      }
    } catch (err) {
      if (activeSessionIdRef.current === capturedSessionId) {
        showNotice(`保存剧情备忘失败：${String(err)}`);
      }
    } finally {
      setSavingNotes(false);
    }
  }, [
    activeSession,
    notePersonaDraft,
    noteUserNameOverrideDraft,
    refreshTheaterCatalog,
    setActiveSession,
    setSavingNotes,
    showNotice,
  ]);

  const handleArchiveBatch = useCallback(async () => {
    const mem = theaterMemoryStore.getState();
    if (!activeSession || mem.archivingBatch || sending) return;
    const capturedSessionId = activeSession.id;
    setArchivingBatch(true);
    try {
      // Persist any edited compaction strategy (e.g. dedicated summary model) first
      await theaterApi.updateSettings(capturedSessionId, { compaction: mem.compactionDraft });
      if (activeSessionIdRef.current !== capturedSessionId) return;
      const res = await theaterApi.archiveBatch(capturedSessionId, {
        batchSize: mem.compactionDraft.archiveBatchSize,
        keepRecent: mem.compactionDraft.keepRecentRawChapters,
      });
      if (activeSessionIdRef.current !== capturedSessionId) return;
      theaterFoley.playWaxSeal();
      setActiveSession(res.session);
      showNotice(`已归档「${res.entry.title}」并隐藏对应旧幕原文`);
    } catch (err) {
      if (activeSessionIdRef.current === capturedSessionId) {
        showNotice(`批量归档失败：${String(err)}`);
      }
    } finally {
      setArchivingBatch(false);
    }
  }, [activeSession, sending, setActiveSession, setArchivingBatch, showNotice]);

  const handleConsolidateChronicles = useCallback(async () => {
    const mem = theaterMemoryStore.getState();
    if (!activeSession || mem.consolidatingChronicles || sending) return;
    const capturedSessionId = activeSession.id;
    setConsolidatingChronicles(true);
    try {
      await theaterApi.updateSettings(capturedSessionId, { compaction: mem.compactionDraft });
      if (activeSessionIdRef.current !== capturedSessionId) return;
      const res = await theaterApi.consolidateChronicles(capturedSessionId);
      if (activeSessionIdRef.current !== capturedSessionId) return;
      theaterFoley.playWaxSeal();
      setActiveSession(res.session);
      showNotice(`已将 ${res.replacedCount} 条小总结合成为「${res.entry.title}」`);
    } catch (err) {
      if (activeSessionIdRef.current === capturedSessionId) {
        showNotice(`合并大总结失败：${String(err)}`);
      }
    } finally {
      setConsolidatingChronicles(false);
    }
  }, [activeSession, sending, setActiveSession, setConsolidatingChronicles, showNotice]);

  const handleToggleChronicleHide = useCallback(
    async (entry: TheaterChronicleEntry) => {
      if (!activeSession) return;
      const capturedSessionId = activeSession.id;
      try {
        const updated = await theaterApi.updateChronicle(capturedSessionId, entry.id, {
          hideCoveredTurns: !entry.hideCoveredTurns,
        });
        if (activeSessionIdRef.current !== capturedSessionId) return;
        setActiveSession(updated);
        showNotice(
          !entry.hideCoveredTurns
            ? `已隐藏「${entry.title}」覆盖的旧幕原文`
            : `已恢复「${entry.title}」覆盖的旧幕原文进入上下文`,
        );
      } catch (err) {
        if (activeSessionIdRef.current === capturedSessionId) {
          showNotice(`更新卷宗状态失败：${String(err)}`);
        }
      }
    },
    [activeSession, setActiveSession, showNotice],
  );

  const handleSaveChronicleEdit = useCallback(async () => {
    const mem = theaterMemoryStore.getState();
    if (!activeSession || !mem.editingChronicleId) return;
    const capturedSessionId = activeSession.id;
    try {
      const updated = await theaterApi.updateChronicle(capturedSessionId, mem.editingChronicleId, {
        title: mem.editingChronicleTitle,
        content: mem.editingChronicleContent,
      });
      if (activeSessionIdRef.current !== capturedSessionId) return;
      theaterFoley.playWaxSeal();
      setActiveSession(updated);
      setEditingChronicleId(null);
      showNotice("已保存卷宗修订");
    } catch (err) {
      if (activeSessionIdRef.current === capturedSessionId) {
        showNotice(`保存卷宗失败：${String(err)}`);
      }
    }
  }, [activeSession, setActiveSession, setEditingChronicleId, showNotice]);

  const handleDeleteChronicle = useCallback(
    async (entry: TheaterChronicleEntry) => {
      if (!activeSession) return;
      const capturedSessionId = activeSession.id;
      try {
        const updated = await theaterApi.deleteChronicle(capturedSessionId, entry.id);
        if (activeSessionIdRef.current !== capturedSessionId) return;
        setActiveSession(updated);
        if (theaterMemoryStore.getState().editingChronicleId === entry.id) {
          setEditingChronicleId(null);
        }
        showNotice(`已移除「${entry.title}」（对应旧幕原文已恢复可见）`);
      } catch (err) {
        if (activeSessionIdRef.current === capturedSessionId) {
          showNotice(`移除卷宗失败：${String(err)}`);
        }
      }
    },
    [activeSession, setActiveSession, setEditingChronicleId, showNotice],
  );

  const handlePromoteChronicle = useCallback(
    async (entry: TheaterChronicleEntry) => {
      if (!activeSession) return;
      const capturedSessionId = activeSession.id;
      try {
        const res = await theaterApi.promoteChronicleToWorldbook(capturedSessionId, entry.id);
        if (activeSessionIdRef.current === capturedSessionId) {
          theaterFoley.playWaxSeal();
          setActiveSession(res.session);
        }
        await refreshTheaterCatalog();
        if (activeSessionIdRef.current === capturedSessionId) {
          showNotice(`已将「${entry.title}」固化至世界书《${res.worldbook.name}》`);
        }
      } catch (err) {
        if (activeSessionIdRef.current === capturedSessionId) {
          showNotice(`固化至世界书失败：${String(err)}`);
        }
      }
    },
    [activeSession, refreshTheaterCatalog, setActiveSession, showNotice],
  );

  const handleSummarizeCurrentSession = useCallback(async () => {
    if (!activeSession || theaterMemoryStore.getState().summarizingSession || sending) return;
    const capturedSessionId = activeSession.id;
    theaterFoley.playClick("brass");
    setSummarizingSession(true);
    try {
      const res = await theaterApi.summarizeSession(capturedSessionId);
      if (activeSessionIdRef.current !== capturedSessionId) return;
      setActiveSession(res.session);
      setNoteSummaryDraft(res.summary);
      showNotice("已由 AI 提炼并更新本篇前情提要");
    } catch (err) {
      if (activeSessionIdRef.current === capturedSessionId) {
        showNotice(`提炼前情提要失败：${String(err)}`);
      }
    } finally {
      setSummarizingSession(false);
    }
  }, [activeSession, sending, setActiveSession, setNoteSummaryDraft, setSummarizingSession, showNotice]);

  // ── Stable memoized collections & callbacks so 31 FPS streaming never breaks React.memo ──
  const streamHistoryPages = useMemo(
    () =>
      stagePages.slice(0, activePageIndex).map((p, idx) => ({
        index: idx,
        userPrompt: p.userPrompt,
        stageTurn: p.stageTurn,
      })),
    [stagePages, activePageIndex],
  );

  const hasPresetManagedThinkingUi = canonicalActiveTurn.hasPresetManagedThinkingUi;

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
  const handleWidgetNoticeStable = useCallback(
    (msg: string) => {
      showNotice(msg);
    },
    [showNotice],
  );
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
  const handleWidgetCardUpdatedStable = useCallback(
    (nextCard: TheaterCharacterCard) => {
      handleCardUpdated(nextCard);
    },
    [handleCardUpdated],
  );
  const handleWidgetGlobalRegexUpdatedStable = useCallback(
    (nextGlobalRegexes: TheaterStateSnapshot["regexScripts"]) => {
      setTheaterSnapshot((prev) =>
        prev ? { ...prev, regexScripts: nextGlobalRegexes } : prev,
      );
    },
    [],
  );
  const handleWidgetTriggerContinueStable = useCallback(
    (overrideSession?: TheaterSession) => {
      const effectiveSession = overrideSession ?? activeSession;
      if (!effectiveSession) {
        void handleContinueCurrentPage();
        return;
      }
      const leafNode = resolveActiveLeafStoryNode(effectiveSession);
      const targetNode =
        leafNode && (leafNode.stageTurn.beats?.length ?? 0) === 0
          ? leafNode
          : overrideSession
            ? leafNode
            : undefined;
      void handleContinueCurrentPage({
        session: effectiveSession,
        ...(targetNode ? { nodeId: targetNode.id, storyNode: targetNode } : {}),
      });
    },
    [activeSession, handleContinueCurrentPage],
  );
  const handleStreamJumpToPageStable = useCallback(
    (idx: number) => {
      if (totalPages <= 1 || idx < 0 || idx >= totalPages) return;
      captureCurrentScrollPosition();
      const goingBack = idx < activePageIndex;
      if (goingBack) stopAudioAndLease();
      armPendingScrollRestore(stagePages[idx]?.stageTurn?.id);
      theaterFoley.playPageTurn(goingBack ? "back" : "forward");
      setViewingPageIndex(idx >= totalPages - 1 ? null : idx);
    },
    [
      totalPages,
      activePageIndex,
      captureCurrentScrollPosition,
      stopAudioAndLease,
      armPendingScrollRestore,
      stagePages,
    ],
  );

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
      const capturedSessionId = activeSession.id;
      setSelectionAnchor(null);
      window.getSelection()?.removeAllRanges();
      const base = (activeSession.storySummary ?? "").trim();
      const nextSummary = base ? `${base}\n\n· 摘录：${clean}` : `· 摘录：${clean}`;
      try {
        const updated = await theaterApi.updateSettings(capturedSessionId, {
          storySummary: nextSummary,
        });
        if (activeSessionIdRef.current !== capturedSessionId) return;
        setActiveSession(updated);
        setNoteSummaryDraft(nextSummary);
        theaterFoley.playWaxSeal();
        showNotice("已将选中片段追加至「备忘 · 自由手记」");
      } catch (err) {
        if (activeSessionIdRef.current === capturedSessionId) {
          showNotice(`记入备忘失败：${String(err)}`);
        }
      }
    },
    [activeSession, showNotice],
  );

  const handleAddSelectionToWorldbook = useCallback((text: string) => {
    const clean = text.trim();
    if (!clean) return;
    setSelectionAnchor(null);
    window.getSelection()?.removeAllRanges();
    if (!closeAllSubPanelsRef.current("codex")) return;
    const firstSentence = clean.split(/[。！？!?\n]/)[0]?.trim() || clean;
    const name = firstSentence.replace(/^[「“"『【《]+|[」”"』】》]+$/g, "").slice(0, 18) || "摘录词条";
    setCodexInitialSection("worldbooks");
    setCodexInitialPresetSubTab(undefined);
    setCodexInitialWorldbookSeed({ id: Date.now(), name, content: clean });
    setCodexOpen(true);
  }, []);

  const currentPageReadableParagraphs = useMemo(() => {
    if (isWaitingFirstStreamBeat || revealedBeats.length === 0) return [];
    return canonicalActiveTurn.readableParagraphs;
  }, [isWaitingFirstStreamBeat, revealedBeats.length, canonicalActiveTurn.readableParagraphs]);

  const guestCardVoices = useMemo<Record<string, TheaterVoiceBinding | null>>(() => {
    const map: Record<string, TheaterVoiceBinding | null> = {};
    const guestIds = activeSession?.guestCardIds ?? [];
    if (guestIds.length === 0) return map;
    const byId = new Map(cards.map((c) => [c.id, c]));
    for (const gid of guestIds) {
      const card = byId.get(gid);
      if (card && card.name.trim()) {
        map[card.name.trim()] = card.voiceBinding ?? null;
      }
    }
    return map;
  }, [activeSession?.guestCardIds, cards]);

  const availableGuestCards = useMemo(
    () => cards.filter((c) => c.id !== (activeSession?.cardId ?? activeCard?.id)),
    [cards, activeSession?.cardId, activeCard?.id],
  );

  const theaterReader = useTheaterReader({
    pageParagraphs: currentPageReadableParagraphs,
    activeCard,
    pageIdentityKey: `${activeSession?.id ?? ""}::${activeCard?.id ?? ""}::${displayedStageTurn?.id ?? ""}::${activePageIndex}`,
    sending,
    isLiveStreamingTurn,
    manuscriptScrollRef,
    onBeforeStartPlayback: stopAudioAndLease,
    onNotice: showNotice,
    onRemoteTtsUnavailable: isMobileRuntime ? handleRemoteTtsUnavailable : undefined,
    speakerVoiceMap: activeSession?.speakerVoiceMap,
    userName: activePersonaName,
    charName: activeCard?.name,
    multiSpeakerEnabled,
    guestCardVoices,
  });
  stopReaderRef.current = theaterReader.stop;

  const isSelectionReaderActive =
    theaterReader.isSelectionMode && theaterReader.status !== "idle";

  const handleSpeakSelectionSnippet = useCallback(
    async (text: string) => {
      if (!canUseTts) return;
      const clean = text.trim();
      if (!clean) return;
      if (isSelectionReaderActive) {
        theaterReader.stop();
        return;
      }
      setSelectionAnchor(null);
      theaterReader.speakSelection(clean);
    },
    [canUseTts, isSelectionReaderActive, theaterReader],
  );

  const readActiveManuscriptSelection = useCallback((): TheaterSelectionAnchor | null => {
    if (
      editingNodeId ||
      codexOpen ||
      consciousnessOpen ||
      notesOpen ||
      backlogOpen ||
      drawerOpen ||
      cgStudioOpen
    ) {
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
  }, [editingNodeId, codexOpen, consciousnessOpen, notesOpen, backlogOpen, drawerOpen, cgStudioOpen]);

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

  const searchMatchesRef = useRef(searchMatches);
  searchMatchesRef.current = searchMatches;
  const jumpToPageRef = useRef(jumpToPage);
  jumpToPageRef.current = jumpToPage;
  const lastSearchSessionIdRef = useRef<string | null>(activeSession?.id ?? null);

  const clearPendingSearchAutoJump = useCallback(() => {
    if (searchAutoJumpTimerRef.current !== null) {
      window.clearTimeout(searchAutoJumpTimerRef.current);
      searchAutoJumpTimerRef.current = null;
    }
  }, []);

  useEffect(() => {
    const nextSessionId = activeSession?.id ?? null;
    if (lastSearchSessionIdRef.current !== nextSessionId) {
      lastSearchSessionIdRef.current = nextSessionId;
      clearPendingSearchAutoJump();
      setSearchQuery("");
      setSearchMatchIdx(0);
    }
  }, [activeSession?.id, clearPendingSearchAutoJump]);

  const jumpToSearchMatch = useCallback(
    (rawIdx: number) => {
      clearPendingSearchAutoJump();
      if (searchMatches.length === 0) return;
      const idx = ((rawIdx % searchMatches.length) + searchMatches.length) % searchMatches.length;
      setSearchMatchIdx(idx);
      const hit = searchMatches[idx];
      if (hit) {
        jumpToPage(hit.pageIndex);
      }
    },
    [searchMatches, jumpToPage, clearPendingSearchAutoJump],
  );

  useEffect(() => {
    clearPendingSearchAutoJump();
    setSearchMatchIdx(0);
    if (!searchOpen || !searchQuery.trim()) return;
    searchAutoJumpTimerRef.current = window.setTimeout(() => {
      searchAutoJumpTimerRef.current = null;
      const hits = searchMatchesRef.current;
      if (hits.length > 0) {
        jumpToPageRef.current(hits[0].pageIndex);
      }
    }, 180);
    return clearPendingSearchAutoJump;
  }, [searchQuery, searchOpen, clearPendingSearchAutoJump]);

  const activeStageSearchQuery =
    searchOpen && searchQuery.trim().length >= 1 ? searchQuery.trim() : undefined;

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

  useTheaterEditContextMenu(setContextMenu, showNotice);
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
    closeAllSubPanels,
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

  const toggleSubPanel = useCallback(
    (panel: TheaterSubPanelId, opts?: { codexSection?: CodexSection }) => {
      const isCurrentlyOpen =
        panel === "drawer"
          ? drawerOpen
          : panel === "consciousness"
            ? consciousnessOpen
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
                                : panel === "sync"
                                  ? syncOpen
                                  : Boolean(openingPickerState);

      if (isCurrentlyOpen) {
        if (panel === "workshop" && workshopDirtyRef.current) {
          void confirmTheaterAction({
            title: "离开写卡工坊？",
            message: "写卡工坊有尚未保存的修改，确定放弃修改并返回正页吗？",
            confirmLabel: "放弃并返回",
            cancelLabel: "继续编辑",
          }).then((ok) => {
            if (!ok) return;
            workshopDirtyRef.current = false;
            closeAllSubPanelsImmediate();
          });
          return;
        }
        if (panel === "workshop") workshopDirtyRef.current = false;
        closeAllSubPanelsImmediate();
        return;
      }

      const openTargetPanel = () => {
        if (panel === "drawer") setDrawerOpen(true);
        else if (panel === "consciousness") setConsciousnessOpen(true);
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
        else if (panel === "sync") setSyncOpen(true);
      };

      if (!closeAllSubPanels(panel, openTargetPanel)) return;
      openTargetPanel();
    },
    [
      backlogOpen,
      branchChronicleStats.archiveRecommended,
      cgStudioOpen,
      chapterJumpOpen,
      closeAllSubPanels,
      closeAllSubPanelsImmediate,
      codexOpen,
      consciousnessOpen,
      drawerOpen,
      galleryOpen,
      notesOpen,
      openingPickerState,
      presetTuningOpen,
      setGalleryOpen,
      shortcutsHelpOpen,
      syncOpen,
      wideWidgetModalOpen,
      workshopOpen,
    ],
  );

  const showLeftFolio =
    !zenMode &&
    !isMobileRuntime &&
    !isCompactViewport &&
    (effectiveRenderPipeline === "tavern_compat"
      ? tavernShowLeftFolio
      : !grimoireLeftFolioCollapsed);
  const isZeroChromeCanvas = effectiveRenderPipeline === "tavern_compat" && !showLeftFolio;
  const estimatedSpreadWidth =
    spreadWidthPx > 0
      ? spreadWidthPx
      : typeof window !== "undefined"
        ? Math.max(0, window.innerWidth - 24)
        : 1416;
  const estimatedLeftWidth = showLeftFolio
    ? Math.min(252, Math.max(200, estimatedSpreadWidth * 0.2))
    : 0;
  const estimatedDockWidth =
    activeDockWidthPx ?? Math.min(420, Math.max(310, estimatedSpreadWidth * 0.31));
  const dockOverlayMode =
    effectiveStatusDockOpen &&
    (zenMode || estimatedSpreadWidth - estimatedLeftWidth - estimatedDockWidth < 880);
  const handleCloseOverlayStatusDock = useCallback(() => {
    setStatusDockOpenForActiveCard(false);
  }, [setStatusDockOpenForActiveCard]);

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
    consciousnessOpen,
    contextMenu,
    currentBeat,
    currentBeatsLength: currentBeats.length,
    currentNodeHasChildren: currentStoryNode
      ? storyNodes.some((n) => n.parentId === currentStoryNode.id)
      : false,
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
    handleQuickDeleteCurrentPage: handleDeleteTreeNode,
    handleRegenerateCurrentPage,
    handleSaveEditCurrentPage,
    handleStartEditCurrentPage,
    handleStopGeneration,
    handleSwitchSiblingDraft,
    toggleSubPanel,
    isViewingHistory,
    jumpToPage,
    lightboxState,
    localPopoverBlocking: localPopoverCount > 0,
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
    syncOpen,
    quickReplyBarOpen,
    dockOverlayOpen: dockOverlayMode,
    onCloseStatusDock: handleCloseOverlayStatusDock,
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
    setCodexInitialWorldbookJump,
    setCodexOpen,
    setConsciousnessOpen,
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
    setSyncOpen,
    setQuickReplyBarOpen,
    setSparksPopoverOpen,
    setStopping,
    setToolkitMenuOpen,
    setViewMenuOpen,
    setViewingPageIndex,
    setVoiceOn,
    setWideWidgetModalOpen,
    setWorkshopOpen,
  });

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

  const handleToggleZenMode = useCallback(() => {
    setZenMode((prev) => {
      const next = !prev;
      if (next) {
        setZenComposerExpanded(false);
      }
      return next;
    });
  }, []);

  // F11 toggles Zen full-canvas mode; unconsumed Esc exits Zen mode cleanly.
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "F11") {
        e.preventDefault();
        handleToggleZenMode();
        return;
      }
      if (
        e.key === "Escape" &&
        zenMode &&
        !consciousnessOpen &&
        !e.defaultPrevented &&
        !sending &&
        !editingNodeId
      ) {
        const target = e.target as HTMLElement | null;
        const inEditable = Boolean(
          target &&
            (target.tagName === "INPUT" ||
              target.tagName === "TEXTAREA" ||
              target.tagName === "SELECT" ||
              target.isContentEditable),
        );
        if (inEditable) return;
        e.preventDefault();
        setZenMode(false);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [zenMode, consciousnessOpen, sending, editingNodeId, handleToggleZenMode]);

  // Publish live stage viewport height (`--elaina-stage-vh`) on `.theater-manuscript-leaf`
  // for Shadow DOM light-frontend widgets and observe `.theater-book-spread` width for
  // dynamic StatusDock overlay switching.
  useEffect(() => {
    if (typeof ResizeObserver === "undefined") return;
    const leafEl = manuscriptScrollRef.current;
    const spreadEl = spreadContainerRef.current;
    let lastVh = -1;
    let lastSpreadW = -1;
    const syncLeaf = () => {
      if (!leafEl) return;
      const nextVh = Math.max(460, Math.round(leafEl.clientHeight - 16));
      if (nextVh !== lastVh) {
        lastVh = nextVh;
        leafEl.style.setProperty("--elaina-stage-vh", `${nextVh}px`);
      }
    };
    const syncSpread = () => {
      if (!spreadEl) return;
      const nextW = Math.round(spreadEl.clientWidth);
      if (nextW > 0 && nextW !== lastSpreadW) {
        lastSpreadW = nextW;
        setSpreadWidthPx(nextW);
      }
    };
    syncLeaf();
    syncSpread();
    const ro = new ResizeObserver(() => {
      syncLeaf();
      syncSpread();
    });
    if (leafEl) ro.observe(leafEl);
    if (spreadEl) ro.observe(spreadEl);
    return () => ro.disconnect();
  }, [activeSession?.id, effectiveRenderPipeline, zenMode, isWindowMaximized]);

  const handleCloseWindow = useCallback(() => {
    theaterFoley.playClick("soft");
    stopReaderRef.current();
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

  // Sync procedural ambient soundscape with active scene mood & lighting
  useEffect(() => {
    theaterAmbientAudio.setSceneMood(
      effectiveBgmMood,
      activeSession?.currentSceneTag,
      effectiveLighting,
    );
  }, [effectiveBgmMood, activeSession?.currentSceneTag, effectiveLighting]);

  // Unlock ambient audio on user interaction & dispose cleanly on Theater unmount
  useEffect(() => {
    const unlockAmbient = () => {
      const snap = theaterAmbientAudio.getSnapshot();
      if (snap.enabled && (!snap.isPlaying || snap.awaitingGesture)) {
        theaterAmbientAudio.unlockFromUserGesture();
      }
    };
    window.addEventListener("pointerdown", unlockAmbient, { passive: true, capture: true });
    window.addEventListener("keydown", unlockAmbient, { passive: true, capture: true });
    return () => {
      window.removeEventListener("pointerdown", unlockAmbient, { capture: true });
      window.removeEventListener("keydown", unlockAmbient, { capture: true });
      theaterAmbientAudio.dispose();
    };
  }, []);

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

  const handleToggleMultiSpeaker = useCallback(() => {
    theaterFoley.playClick("soft");
    setMultiSpeakerEnabled((prev) => {
      const next = !prev;
      try {
        localStorage.setItem("elaina:theater:multi-speaker", next ? "1" : "0");
      } catch {
        // ignore storage errors
      }
      showNotice(
        next
          ? "已开启多角色自动声线分配（主角 / 客串 / NPC 差异化配音）"
          : "已关闭多角色配音（恢复统一角色对话声线）",
      );
      return next;
    });
  }, [showNotice]);

  const effectiveContextBudgetTokens = useMemo<number | null>(() => {
    const candidates = [
      activeSession?.lastPromptTrace?.contextBudgetTokens,
      currentTurnModelProfile?.contextBudgetTokens,
      activeModelProfile?.contextBudgetTokens,
      activePreset?.sampling?.contextBudgetTokens,
    ];
    for (const val of candidates) {
      if (typeof val === "number" && Number.isFinite(val) && val > 0) {
        return val;
      }
    }
    const chars =
      currentTurnModelProfile?.contextBudgetChars ??
      activeModelProfile?.contextBudgetChars ??
      activePreset?.sampling?.contextBudgetChars;
    if (typeof chars === "number" && Number.isFinite(chars) && chars > 0) {
      return Math.max(1024, Math.round(chars / 2.2));
    }
    return null;
  }, [
    activeSession?.lastPromptTrace?.contextBudgetTokens,
    currentTurnModelProfile?.contextBudgetTokens,
    currentTurnModelProfile?.contextBudgetChars,
    activeModelProfile?.contextBudgetTokens,
    activeModelProfile?.contextBudgetChars,
    activePreset?.sampling?.contextBudgetTokens,
    activePreset?.sampling?.contextBudgetChars,
  ]);

  const triggerTextBlobDownload = useCallback(
    (filename: string, content: string, mimeType: string) => {
      const blob = new Blob([content], { type: mimeType });
      const url = URL.createObjectURL(blob);
      try {
        const a = document.createElement("a");
        a.href = url;
        a.download = filename;
        a.style.display = "none";
        document.body.appendChild(a);
        a.click();
        document.body.removeChild(a);
      } finally {
        window.setTimeout(() => URL.revokeObjectURL(url), 1000);
      }
    },
    [],
  );

  const handleForkNode = useCallback(
    async (nodeId: string) => {
      if (!activeSession || sendingRef.current || sending) return;
      const sourceSessionId = activeSession.id;
      try {
        theaterFoley.playPageTurn("forward");
        const forked = await theaterApi.forkSession(sourceSessionId, nodeId);
        setSessions((prev) => upsertSessionSummaryLocal(prev, forked));
        await refreshTheaterCatalog();
        setBacklogOpen(false);
        await handleSelectSession(forked.id);
        showNotice(`已分叉建档为独立新篇章「${forked.title}」`);
      } catch (err) {
        showNotice(`分叉建档失败：${String(err)}`);
      }
    },
    [activeSession, sending, setSessions, refreshTheaterCatalog, handleSelectSession, showNotice],
  );

  const handleImportJsonlForCard = useCallback(
    async (cardId: string, jsonlContent: string, title?: string) => {
      if (!cardId || !jsonlContent.trim()) return;
      try {
        theaterFoley.playClick("brass");
        const imported = await theaterApi.importSessionJsonl(cardId, jsonlContent, title);
        setSessions((prev) => upsertSessionSummaryLocal(prev, imported));
        await refreshTheaterCatalog();
        setDrawerOpen(false);
        await handleSelectSession(imported.id);
        showNotice(`已导入 .jsonl 存档「${imported.title}」（${imported.turns.length} 条记录）`);
      } catch (err) {
        showNotice(`导入 .jsonl 存档失败：${String(err)}`);
      }
    },
    [setSessions, refreshTheaterCatalog, handleSelectSession, showNotice],
  );

  const handleExportSessionJsonl = useCallback(
    async (sessionId: string) => {
      if (!sessionId) return;
      try {
        theaterFoley.playClick("soft");
        const res = await theaterApi.exportSessionJsonl(sessionId);
        const filename = res.filename || `theater_${sessionId}.jsonl`;
        triggerTextBlobDownload(filename, res.content, "application/x-ndjson;charset=utf-8");
        showNotice(`已导出酒馆存档 ${filename}（${res.turnCount} 条消息）`);
      } catch (err) {
        showNotice(`导出 .jsonl 存档失败：${String(err)}`);
      }
    },
    [triggerTextBlobDownload, showNotice],
  );

  const handleExportSessionLightNovel = useCallback(
    async (sessionId: string, format: "markdown" | "html") => {
      if (!sessionId) return;
      try {
        theaterFoley.playClick("soft");
        const res = await theaterApi.exportSessionLightNovel(sessionId, format);
        const fallbackExt = format === "html" ? "html" : "md";
        const filename = res.filename || `theater_${sessionId}.${fallbackExt}`;
        const mime =
          format === "html"
            ? "text/html;charset=utf-8"
            : "text/markdown;charset=utf-8";
        triggerTextBlobDownload(filename, res.content, mime);
        showNotice(
          format === "html"
            ? `已导出典藏 HTML 轻小说 ${filename}`
            : `已导出 Markdown 轻小说 ${filename}`,
        );
      } catch (err) {
        showNotice(`导出轻小说失败：${String(err)}`);
      }
    },
    [triggerTextBlobDownload, showNotice],
  );

  const handleUpdateSessionCast = useCallback(
    async (payload: { guestCardIds?: string[]; speakerVoiceMap?: Record<string, string> }) => {
      if (!activeSession) return;
      const capturedSessionId = activeSession.id;
      try {
        const updated = await theaterApi.updateSessionCast(capturedSessionId, payload);
        setSessions((prev) => upsertSessionSummaryLocal(prev, updated));
        if (activeSessionIdRef.current !== capturedSessionId) return;
        setActiveSession(updated);
        theaterFoley.playWaxSeal();
        showNotice("已保存同场客串与声线分配");
      } catch (err) {
        if (activeSessionIdRef.current === capturedSessionId) {
          showNotice(`保存客串与声线配置失败：${String(err)}`);
        }
      }
    },
    [activeSession, setSessions, setActiveSession, showNotice],
  );

  const handleComposerSubmit = useCallback(
    (content: string, attachments?: string[]) => {
      void handleSend(content, attachments);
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
      if (!closeAllSubPanels("codex")) return;
      setCodexInitialModelTarget(modelTarget ?? null);
      setCodexInitialSection(section);
      setCodexOpen(true);
    },
    [closeAllSubPanels],
  );

  const handleOpenWideStatusFromToolbar = useCallback(() => {
    if (!wideWidgetModalOpen) {
      if (
        cardHtmlWidgets.statusWidgets.length > 0 &&
        (frontispieceStatusBlocks.length === 0 ||
          (effectiveRenderPipeline === "tavern_compat" && dossierViewOverride === null))
      ) {
        setLeftDossierView("card_html");
      }
    }
    toggleSubPanel("wideStatus");
  }, [
    wideWidgetModalOpen,
    cardHtmlWidgets.statusWidgets.length,
    frontispieceStatusBlocks.length,
    effectiveRenderPipeline,
    dossierViewOverride,
    setLeftDossierView,
    toggleSubPanel,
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

  const handleToggleQuickReplyBar = useCallback(() => {
    setQuickReplyBarOpen((v) => !v);
  }, []);

  const handleExecuteQuickReply = useCallback(
    (entry: QuickReplyEntry) => {
      const msg = entry.message.trim();
      if (!msg) return;
      if (entry.preventAutoExecute) {
        composerDraftSeqRef.current += 1;
        setRestoreComposerDraft({
          id: composerDraftSeqRef.current,
          text: msg,
          mode: "replace",
        });
        setComposerFocusNonce((n) => n + 1);
      } else {
        void handleSend(msg);
      }
    },
    [handleSend],
  );

  const quickReplyTotalCount = useMemo(
    () => quickReplySets.reduce((acc, s) => acc + s.entries.length, 0),
    [quickReplySets],
  );

  const consciousnessEnabled = Boolean(activeSession?.personaAnalyzerEnabled);
  const worldInferenceEnabled = Boolean(activeSession?.worldInferenceEnabled);
  const [worldInferenceSaving, setWorldInferenceSaving] = useState(false);
  const effectiveConsciousnessSaving = personaAnalyzerSaving || consciousnessSavingLocal;
  const consciousnessModeLabel = useMemo(() => {
    const cfg = activeSession?.personaAnalyzerConfig;
    const tid = (cfg as { templateId?: string | null } | null | undefined)?.templateId;
    const src = cfg?.sourceLabel?.toLowerCase() ?? "";
    if (tid === "living_mind_four" || src.includes("living-mind-four")) return "四元意识";
    if (tid === "living_mind_lite" || src.includes("living-mind-lite")) return "日常松弛";
    if (tid === "living_mind_deep" || src.includes("living-mind-deep")) return "深度博弈";
    if (tid === "ruby" || src.includes("ruby")) return "RUBY";
    if (tid === "universal" || cfg) return "通用";
    return undefined;
  }, [activeSession?.personaAnalyzerConfig]);

  const handleQuickToggleWorldInference = useCallback(async () => {
    if (!activeSession || worldInferenceSaving) return;
    const capturedSessionId = activeSession.id;
    const nextEnabled = !activeSession.worldInferenceEnabled;
    setWorldInferenceSaving(true);
    try {
      const res = await theaterApi.updateWorldInference({
        sessionId: capturedSessionId,
        enabled: nextEnabled,
      });
      if (activeSessionIdRef.current !== capturedSessionId) return;
      const resolved = Boolean(res.worldInferenceEnabled);
      if (res.session) {
        setActiveSession(res.session);
      } else {
        setActiveSession((prev) =>
          prev && prev.id === capturedSessionId
            ? { ...prev, worldInferenceEnabled: resolved }
            : prev,
        );
      }
      showNotice(
        resolved
          ? "已开启「世界细节」（本地推演 · 0 额外调用）"
          : "已关闭「世界细节」",
      );
    } catch (err) {
      if (activeSessionIdRef.current === capturedSessionId) {
        showNotice(`更新世界细节开关失败：${String(err)}`);
      }
    } finally {
      setWorldInferenceSaving(false);
    }
  }, [activeSession, activeSessionIdRef, setActiveSession, showNotice, worldInferenceSaving]);

  const handleUpdateConsciousnessAnalyzer = useCallback(
    async (payload: {
      enabled?: boolean;
      config?: TheaterPersonaAnalyzerConfig;
      initDefault?: boolean;
      templateId?: string;
      importRubyJson?: string;
    }) => {
      if (!activeSession) return;
      if (!payload.templateId) {
        await handleUpdatePersonaAnalyzer(payload);
        return;
      }
      const capturedSessionId = activeSession.id;
      setConsciousnessSavingLocal(true);
      try {
        const res = await theaterApi.updatePersonaAnalyzer({
          sessionId: capturedSessionId,
          ...payload,
        });
        if (activeSessionIdRef.current !== capturedSessionId) return;
        if (res?.session) {
          setActiveSession(res.session);
        }
        const label =
          payload.templateId === "living_mind_four"
            ? "四元意识"
            : payload.templateId === "living_mind_lite"
              ? "日常松弛"
              : payload.templateId === "living_mind_deep"
                ? "深度博弈"
                : payload.templateId === "universal"
                  ? "通用模板"
                  : payload.templateId;
        showNotice(
          payload.enabled === true && !activeSession.personaAnalyzerEnabled
            ? `已开启意识引擎（${label}）`
            : `已切换意识模式为「${label}」`,
        );
      } catch (err) {
        if (activeSessionIdRef.current === capturedSessionId) {
          showNotice(`更新意识引擎配置失败：${String(err)}`);
        }
      } finally {
        setConsciousnessSavingLocal(false);
      }
    },
    [activeSession, activeSessionIdRef, handleUpdatePersonaAnalyzer, setActiveSession, showNotice],
  );

  const handleQuickToggleConsciousness = useCallback(() => {
    if (!activeSession || effectiveConsciousnessSaving) return;
    const nextEnabled = !activeSession.personaAnalyzerEnabled;
    if (nextEnabled && !activeSession.personaAnalyzerConfig) {
      void handleUpdateConsciousnessAnalyzer({
        enabled: true,
        templateId: "living_mind_lite",
      });
      return;
    }
    void handleUpdateConsciousnessAnalyzer({ enabled: nextEnabled }).then(() => {
      showNotice(nextEnabled ? "已开启意识引擎" : "已关闭意识引擎（零缓存损耗）");
    });
  }, [
    activeSession,
    effectiveConsciousnessSaving,
    handleUpdateConsciousnessAnalyzer,
    showNotice,
  ]);

  const handleOpenConsciousnessFromToolbar = useCallback(() => {
    if (!closeAllSubPanels("consciousness")) return;
    setConsciousnessOpen(true);
  }, [closeAllSubPanels]);

  const currentPagePresetMetaNotes = useMemo(() => {
    if (isLiveStreamingTurn || isWaitingFirstStreamBeat) return [];
    if (preparedActiveTavernPage?.presetMetaNotes?.length) {
      return preparedActiveTavernPage.presetMetaNotes;
    }
    return canonicalActiveTurn.presetMetaNotes ?? [];
  }, [
    isLiveStreamingTurn,
    isWaitingFirstStreamBeat,
    preparedActiveTavernPage?.presetMetaNotes,
    canonicalActiveTurn.presetMetaNotes,
  ]);

  const activeWorldbooks = useMemo(() => {
    const mountedIds = new Set(activeSession?.worldbookIds ?? []);
    return (theaterSnapshot?.worldbooks ?? []).filter(
      (wb) =>
        wb.enabledGlobally ||
        mountedIds.has(wb.id) ||
        worldbookMatchesCardLinks(wb, activeCard),
    );
  }, [theaterSnapshot?.worldbooks, activeSession?.worldbookIds, activeCard]);

  // Transparent on-demand hydration for active/mounted slim worldbooks (deduped via ref; preserves unchanged references).
  const worldbookHydratingIdsRef = useRef<Set<string>>(new Set());
  useEffect(() => {
    const slimTargets = activeWorldbooks.filter(
      (wb) => wb.slim && !worldbookHydratingIdsRef.current.has(wb.id),
    );
    if (slimTargets.length === 0) return;
    for (const target of slimTargets) {
      const wbId = target.id;
      worldbookHydratingIdsRef.current.add(wbId);
      theaterApi
        .getWorldbook(wbId)
        .then((fullWb) => {
          if (!isWindowMountedRef.current) return;
          const normalized: TheaterWorldbook = {
            ...fullWb,
            slim: false,
            entryCount: fullWb.entryCount ?? fullWb.entries?.length ?? 0,
          };
          setTheaterSnapshot((prev) => {
            if (!prev?.worldbooks) return prev;
            const idx = prev.worldbooks.findIndex((w) => w.id === normalized.id);
            if (idx < 0) return prev;
            const nextWorldbooks = prev.worldbooks.slice();
            nextWorldbooks[idx] = normalized;
            const nextSnap: TheaterStateSnapshot = { ...prev, worldbooks: nextWorldbooks };
            theaterWarmCache.snapshot = nextSnap;
            return nextSnap;
          });
        })
        .catch((err) => {
          console.warn("[theater] failed to hydrate active slim worldbook:", wbId, err);
        })
        .finally(() => {
          worldbookHydratingIdsRef.current.delete(wbId);
        });
    }
  }, [activeWorldbooks, setTheaterSnapshot]);

  const cardHasOwnStatusRegex = useMemo(
    () =>
      (activeCard?.regexScripts ?? []).some(
        (s) =>
          s.enabled &&
          scriptProducesHtmlSkinWidget(s) &&
          /状态|status|hud|档案|属性|好感|面板|panel/i.test(
            `${s.name ?? ""} ${s.findRegex ?? ""} ${s.replaceString ?? ""}`,
          ),
      ) || Boolean(findMatchingHostStatusScript(activeCard?.tavernHelperScripts)),
    [activeCard?.regexScripts, activeCard?.tavernHelperScripts],
  );

  const hasNativeCardStatusBar = useMemo(
    () =>
      cardHtmlWidgets.statusWidgets.length > 0 ||
      hasStatusDossierContent ||
      cardRendersInlineStatus ||
      cardHasMvu ||
      cardHasOwnStatusRegex ||
      Boolean(activeNodeStatData && Object.keys(activeNodeStatData).length > 0),
    [
      cardHtmlWidgets.statusWidgets.length,
      hasStatusDossierContent,
      cardRendersInlineStatus,
      cardHasMvu,
      cardHasOwnStatusRegex,
      activeNodeStatData,
    ],
  );

  // Do not synthesize `enabled: true` when backend `universalStatusConfig` is unset (`None`),
  // since the backend sidecar & `@D2` projection only run once explicitly enabled.
  const effectiveUniversalStatusConfig = useMemo<TheaterUniversalStatusConfig>(() => {
    if (activeSession?.universalStatusConfig) {
      return activeSession.universalStatusConfig;
    }
    return {
      enabled: false,
      theme: "auto",
      updateMode: "sidecar",
      injectD2Projection: true,
    };
  }, [activeSession?.universalStatusConfig]);

  const resolvedUniversalTheme = useMemo<TheaterUniversalResolvedTheme>(() => {
    if (effectiveUniversalStatusConfig.theme !== "auto") {
      return effectiveUniversalStatusConfig.theme;
    }
    return inferUniversalStatusTheme(activeCard, activeWorldbooks);
  }, [effectiveUniversalStatusConfig.theme, activeCard, activeWorldbooks]);

  const universalStatusThemeLabel = useMemo(() => {
    if (!effectiveUniversalStatusConfig.enabled) return "未开启";
    if (resolvedUniversalTheme === "xianxia") return "古风";
    if (resolvedUniversalTheme === "fantasy") return "西幻";
    return "都市";
  }, [effectiveUniversalStatusConfig.enabled, resolvedUniversalTheme]);

  const activeUniversalWorldState = useMemo<TheaterUniversalWorldState | null>(
    () => resolveActiveBranchUniversalState(activeSession, currentStoryNode?.id),
    [activeSession, currentStoryNode?.id],
  );

  const resumeSnapshot = useMemo(
    () =>
      buildTheaterResumeSnapshot(activeSession, stagePages, activePageIndex, {
        isViewingHistory,
        hasNativeCardStatusBar,
        universalStatusEnabled: effectiveUniversalStatusConfig.enabled,
        charName: activeCard?.name,
        personaName: activePersonaName,
        chapterIndexEntries,
      }),
    [
      activeSession,
      stagePages,
      activePageIndex,
      isViewingHistory,
      hasNativeCardStatusBar,
      effectiveUniversalStatusConfig.enabled,
      activeCard?.name,
      activePersonaName,
      chapterIndexEntries,
    ],
  );

  const handleUpdateUniversalStatus = useCallback(
    async (patch: {
      enabled?: boolean;
      theme?: TheaterUniversalTheme;
      updateMode?: TheaterUniversalStatusUpdateMode;
      providerOverride?: string | null;
      modelOverride?: string | null;
      injectD2Projection?: boolean;
      customMapImagePath?: string | null;
      perspectiveMode?: TheaterNarrativePerspectiveMode;
      stateOverride?: TheaterUniversalWorldState;
      nodeId?: string | null;
    }) => {
      if (!activeSession) return;
      const capturedSessionId = activeSession.id;
      const isInitialMaterialize = !activeSession.universalStatusConfig;
      const payload = {
        sessionId: capturedSessionId,
        ...(isInitialMaterialize && patch.enabled === undefined
          ? { enabled: effectiveUniversalStatusConfig.enabled }
          : {}),
        ...patch,
      };
      setUniversalStatusSaving(true);
      try {
        const res = await theaterApi.updateUniversalStatus(payload);
        if (activeSessionIdRef.current !== capturedSessionId) return;
        if (res?.session) {
          setActiveSession(res.session);
        }
        if (patch.stateOverride) {
          showNotice("已保存通用状态栏修改");
        } else if (patch.perspectiveMode !== undefined) {
          showNotice(
            patch.perspectiveMode === "restricted_present"
              ? "叙事视角已切换为「在场视角」"
              : "叙事视角已切换为「全知视角」",
          );
        } else if (patch.theme !== undefined) {
          const themeLabel =
            patch.theme === "xianxia"
              ? "古代修仙"
              : patch.theme === "fantasy"
                ? "西幻奇幻"
                : patch.theme === "modern"
                  ? "近现代都市"
                  : "自动识别";
          showNotice(`通用状态栏风格已切换为「${themeLabel}」`);
        } else if (patch.enabled !== undefined) {
          showNotice(
            patch.enabled
              ? "已开启通用状态栏"
              : "已关闭通用状态栏（零 @D2 投影与后台推演损耗）",
          );
        }
      } catch (err) {
        if (activeSessionIdRef.current === capturedSessionId) {
          showNotice(`更新通用状态栏配置失败：${String(err)}`);
        }
      } finally {
        setUniversalStatusSaving(false);
      }
    },
    [
      activeSession,
      activeSessionIdRef,
      effectiveUniversalStatusConfig.enabled,
      setActiveSession,
      showNotice,
    ],
  );

  const handleRunUniversalStatus = useCallback(async () => {
    if (!activeSession || universalStatusRunning) return;
    const capturedSessionId = activeSession.id;
    const capturedNodeId = currentStoryNode?.id ?? null;
    setUniversalStatusRunning(true);
    try {
      const res = await theaterApi.runUniversalStatus({
        sessionId: capturedSessionId,
        nodeId: capturedNodeId,
      });
      if (activeSessionIdRef.current !== capturedSessionId) return;
      if (res?.session) {
        setActiveSession(res.session);
      } else {
        const fresh = await theaterApi.getSession(capturedSessionId).catch(() => null);
        if (fresh && activeSessionIdRef.current === capturedSessionId) {
          setActiveSession(fresh);
        }
      }
      if (res?.ok === false && res.error) {
        showNotice(`更新通用状态栏未完成：${res.error}`);
      } else {
        showNotice("已更新本幕通用状态档案");
      }
    } catch (err) {
      if (activeSessionIdRef.current === capturedSessionId) {
        showNotice(`更新通用状态栏失败：${String(err)}`);
      }
    } finally {
      if (activeSessionIdRef.current === capturedSessionId) {
        setUniversalStatusRunning(false);
      }
    }
  }, [
    activeSession,
    activeSessionIdRef,
    currentStoryNode?.id,
    setActiveSession,
    showNotice,
    universalStatusRunning,
  ]);

  const handleToggleUniversalStatus = useCallback(() => {
    if (!activeSession || universalStatusSaving) return;
    void handleUpdateUniversalStatus({
      enabled: !effectiveUniversalStatusConfig.enabled,
    });
  }, [
    activeSession,
    effectiveUniversalStatusConfig.enabled,
    handleUpdateUniversalStatus,
    universalStatusSaving,
  ]);

  const handleChangeUniversalTheme = useCallback(
    (theme: TheaterUniversalTheme) => {
      void handleUpdateUniversalStatus({ theme });
    },
    [handleUpdateUniversalStatus],
  );

  const handleChangeUniversalPerspectiveMode = useCallback(
    (perspectiveMode: TheaterNarrativePerspectiveMode) => {
      void handleUpdateUniversalStatus({ perspectiveMode });
    },
    [handleUpdateUniversalStatus],
  );

  const handleSaveUniversalWorldState = useCallback(
    (nextState: TheaterUniversalWorldState) => {
      void handleUpdateUniversalStatus({
        stateOverride: nextState,
        nodeId: currentStoryNode?.id ?? null,
      });
    },
    [currentStoryNode?.id, handleUpdateUniversalStatus],
  );

  const handleSetUniversalEnabled = useCallback(
    (enabled: boolean) => {
      void handleUpdateUniversalStatus({ enabled });
    },
    [handleUpdateUniversalStatus],
  );

  const universalStatusBarHostProps = useMemo<TheaterUniversalStatusBarHostProps | null>(() => {
    if (!activeSession) return null;
    return {
      config: effectiveUniversalStatusConfig,
      resolvedTheme: resolvedUniversalTheme,
      worldState: activeUniversalWorldState,
      running: universalStatusRunning,
      saving: universalStatusSaving,
      onRefreshNow: () => void handleRunUniversalStatus(),
      onChangeTheme: handleChangeUniversalTheme,
      onChangePerspectiveMode: handleChangeUniversalPerspectiveMode,
      onSaveWorldState: handleSaveUniversalWorldState,
      onToggleEnabled: handleSetUniversalEnabled,
    };
  }, [
    activeSession,
    effectiveUniversalStatusConfig,
    resolvedUniversalTheme,
    activeUniversalWorldState,
    universalStatusRunning,
    universalStatusSaving,
    handleRunUniversalStatus,
    handleChangeUniversalTheme,
    handleChangeUniversalPerspectiveMode,
    handleSaveUniversalWorldState,
    handleSetUniversalEnabled,
  ]);

  const currentSparksError = useMemo(() => {
    if (!latestStageTurnId) return null;
    const key = `${latestStageTurnId}::${sparksStyleHint}`;
    return sparksErrorByKey[key] ?? null;
  }, [latestStageTurnId, sparksStyleHint, sparksErrorByKey]);

  const composerSentHistory = useMemo(() => {
    const out: string[] = [];
    for (const turn of activeSession?.turns ?? []) {
      if (turn.role !== "user") continue;
      const text = turn.userInput?.trim();
      if (!text) continue;
      if (out.length === 0 || out[out.length - 1] !== text) {
        out.push(text);
      }
    }
    return out;
  }, [activeSession?.turns]);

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
        showWideFooterStatusBar={showToolbarStatusButton}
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
        sparksError={currentSparksError}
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
        scriptShortcuts={scriptShortcutsState.buttons}
        hasScriptHostWidget={scriptShortcutsState.hasHostWidget}
        scriptViewportExpanded={scriptViewportExpanded}
        onTriggerScriptButton={handleTriggerScriptShortcut}
        onToggleScriptViewport={handleToggleScriptViewport}
        contextBudgetTokens={effectiveContextBudgetTokens}
        multiSpeakerEnabled={multiSpeakerEnabled}
        onToggleMultiSpeaker={handleToggleMultiSpeaker}
        quickReplyCount={quickReplyTotalCount}
        quickReplyBarOpen={quickReplyBarOpen}
        onToggleQuickReplyBar={handleToggleQuickReplyBar}
        consciousnessEnabled={consciousnessEnabled}
        consciousnessRunning={personaAnalyzerRunning}
        consciousnessModeLabel={consciousnessModeLabel}
        onToggleConsciousnessEnabled={handleQuickToggleConsciousness}
        onOpenConsciousnessDrawer={handleOpenConsciousnessFromToolbar}
        worldInferenceEnabled={worldInferenceEnabled}
        worldInferenceSaving={worldInferenceSaving}
        onToggleWorldInference={handleQuickToggleWorldInference}
        universalStatusEnabled={effectiveUniversalStatusConfig.enabled}
        universalStatusRunning={universalStatusRunning}
        universalStatusThemeLabel={universalStatusThemeLabel}
        hasCardNativeStatusBar={hasNativeCardStatusBar}
        onToggleUniversalStatus={handleToggleUniversalStatus}
        onCloseTopBarPopovers={handleCloseTopBarPopovers}
        closeLocalPopoversNonce={closeLocalPopoversNonce}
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
      showToolbarStatusButton,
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
      currentSparksError,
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
      scriptShortcutsState.buttons,
      scriptShortcutsState.hasHostWidget,
      scriptViewportExpanded,
      handleTriggerScriptShortcut,
      handleToggleScriptViewport,
      effectiveContextBudgetTokens,
      multiSpeakerEnabled,
      handleToggleMultiSpeaker,
      quickReplyTotalCount,
      quickReplyBarOpen,
      handleToggleQuickReplyBar,
      consciousnessEnabled,
      personaAnalyzerRunning,
      consciousnessModeLabel,
      handleQuickToggleConsciousness,
      handleOpenConsciousnessFromToolbar,
      worldInferenceEnabled,
      worldInferenceSaving,
      handleQuickToggleWorldInference,
      effectiveUniversalStatusConfig.enabled,
      universalStatusRunning,
      universalStatusThemeLabel,
      hasNativeCardStatusBar,
      handleToggleUniversalStatus,
      handleCloseTopBarPopovers,
      closeLocalPopoversNonce,
      handleSelectSparksChip,
      handleExpandSparkFromToolbar,
      handleSendFromToolbar,
      patchTypography,
    ],
  );

  const handleFallbackToGrimoire = useCallback(() => {
    void handleSetCardRenderMode("grimoire");
  }, [handleSetCardRenderMode]);

  const handleSyncCompleted = useCallback(() => {
    const isEmptyStarter =
      Boolean(activeSession) &&
      activeSession?.cardId === "companion.elaina" &&
      !activeSession.turns.some((t) => t.role === "user");
    void loadState({ clearCardCache: true, preferSyncedNonEmpty: isEmptyStarter });
    void Promise.all([
      commandBus.getRuntimeConfig().catch(() => null),
      commandBus.getModelCatalog().catch(() => null),
    ]).then(([cfg, cat]) => {
      if (cfg) setRuntimeConfig(cfg);
      if (cat) setModelCatalog(cat);
    });
    theaterReader.resetVoicesCache();
    if (isMobileRuntime) {
      void probePcPeerStatus();
    }
  }, [
    activeSession,
    isMobileRuntime,
    loadState,
    probePcPeerStatus,
    setModelCatalog,
    setRuntimeConfig,
    theaterReader,
  ]);

  const inlineIllustrationCount = displayedStageTurn?.inlineIllustrations?.length ?? 0;
  const inlinePendingCount = useMemo(
    () =>
      (displayedStageTurn?.inlineIllustrations ?? []).filter(
        (i) => i.status !== "ready" || !i.imagePath,
      ).length,
    [displayedStageTurn?.inlineIllustrations],
  );

  // Publish hook-managed projections & latest handlers into each domain-scoped external store.
  useSyncTheaterSessionBridge(
    {
      theaterSnapshot,
      cards,
      sessions,
      activeSession,
      activeCard,
      activePreset,
      displayedStageTurn,
      currentStoryNode,
      storyNodes,
      totalPages,
      activePageIndex,
      displayedPageNumber,
      effectiveProvider,
      effectiveModel,
      availableModelGroups,
      effectiveRenderPipeline,
      isMobileRuntime,
    },
    {
      setTheaterSnapshot,
      setActiveSession,
      onUpdateStatData: handleWidgetUpdateStatDataStable,
      onSetMessage: handleWidgetSetMessageStable,
      onCreateMessages: handleWidgetCreateMessages,
      onSendText: handleWidgetSendText,
      onSetInput: handleWidgetSetInputStable,
      onNotice: handleWidgetNoticeStable,
      onFallbackToGrimoire: handleFallbackToGrimoire,
      onSessionUpdated: handleWidgetSessionUpdatedStable,
      onWorldbooksUpdated: handleWidgetWorldbooksUpdatedStable,
      onGlobalVarsUpdated: handleWidgetGlobalVarsUpdatedStable,
      onPresetUpdated: handleWidgetPresetUpdatedStable,
      onCardUpdated: handleWidgetCardUpdatedStable,
      onGlobalRegexUpdated: handleWidgetGlobalRegexUpdatedStable,
      onTriggerContinue: handleWidgetTriggerContinueStable,
    },
  );

  useSyncTheaterCatalogBridge(
    {
      bookcaseData,
      expandedCardIds,
      greetingSelections,
      editingVoiceCardId,
      voiceDraftMode,
      voiceDraftModel,
      voiceDraftLang,
      voiceDraftRefAudio,
      confirmDeleteSessionId,
      renamingSessionId,
      renameSessionDraft,
      confirmDeleteCardId,
    },
    {
      fileInputRef,
      setExpandedCardIds,
      setGreetingSelections,
      setEditingVoiceCardId,
      setVoiceDraftMode,
      setVoiceDraftModel,
      setVoiceDraftLang,
      setVoiceDraftRefAudio,
      setConfirmDeleteSessionId,
      setRenamingSessionId,
      setRenameSessionDraft,
      setConfirmDeleteCardId,
      onImportFiles: handleImportFiles,
      onToggleMemoryScope: handleToggleMemoryScope,
      onToggleFlowback: handleToggleFlowback,
      onRefreshCatalog: refreshTheaterCatalog,
      onSelectSession: handleSelectSession,
      onCreateSessionForCard: handleCreateSessionForCard,
      onHotPlaytestCard: handleHotPlaytestCard,
      onEnsureFullCard: ensureFullCard,
      onRenameSession: handleRenameSession,
      onDeleteSession: handleDeleteSession,
      onDeleteCard: handleDeleteCard,
      onSaveCardVoice: handleSaveCardVoice,
      onImportJsonlForCard: handleImportJsonlForCard,
      onExportSessionJsonl: handleExportSessionJsonl,
      onExportSessionLightNovel: handleExportSessionLightNovel,
    },
  );

  useSyncTheaterMemoryBridge(
    {
      notePersonaDraft,
      noteUserNameOverrideDraft,
      personaAnalyzerRunning,
      personaAnalyzerCancelling,
      personaAnalyzerSaving: effectiveConsciousnessSaving,
      branchChronicleStats,
      availableGuestCards,
      guestCardIds: activeSession?.guestCardIds,
      speakerVoiceMap: activeSession?.speakerVoiceMap,
    },
    {
      setNotePersonaDraft,
      setNoteUserNameOverrideDraft,
      onUpdateMemoryTables: handleUpdateMemoryTables,
      onRefreshMemoryTables: handleRefreshMemoryTables,
      onArchiveBatch: handleArchiveBatch,
      onConsolidateChronicles: handleConsolidateChronicles,
      onToggleChronicleHide: handleToggleChronicleHide,
      onSaveChronicleEdit: handleSaveChronicleEdit,
      onPromoteChronicle: handlePromoteChronicle,
      onDeleteChronicle: handleDeleteChronicle,
      onSummarizeCurrentSession: handleSummarizeCurrentSession,
      onSaveStoryNotes: handleSaveStoryNotes,
      onUpdatePersonaAnalyzer: handleUpdateConsciousnessAnalyzer,
      onRunPersonaAnalyzer: handleRunPersonaAnalyzer,
      onCancelPersonaAnalyzer: handleCancelPersonaAnalyzer,
      onUpdatePersonaDossierEntry: handleUpdatePersonaDossierEntry,
      onUpdateSessionCast: handleUpdateSessionCast,
      onOpenStatusDockFromNotes: handleOpenStatusDockFromNotes,
    },
  );

  useSyncTheaterVisualBridge(
    {
      cgStudioOpen,
      cgOverlayPath,
      drawingDraft,
      compatibleDrawingProviders,
      globalImagePrimary: runtimeConfig?.image_primary,
      cgPromptDraft,
      cgPromptUsedLlm,
      cgPromptWarning: cgPromptWarning ?? null,
      cgDraftingPrompt,
      cgGenerating,
      savingDrawingCfg,
      extractingVisualDna: Boolean(extractingVisualDna),
      inlinePlanning: inlineCgPlanning,
      inlineRenderingAll: inlineCgBusyId === "*",
      inlineIllustrationCount,
      inlinePendingCount,
      galleryOpen,
      cardGalleryItems,
      localGalleryScan,
      loadingLocalGallery,
      galleryAutoCacheOn,
      galleryDownloadProgress,
      lightboxState,
    },
    {
      setCgStudioOpen,
      setCgOverlayPath,
      setDrawingDraft,
      setCgPromptDraft,
      onDraftCgPrompt: handleDraftCgPrompt,
      onSaveDrawingConfig: handleSaveDrawingConfig,
      onExtractVisualDna: handleExtractVisualDna,
      onGenerateCg: handleGenerateCg,
      onPlanInlineIllustrations: handlePlanInlineIllustrations,
      onRenderAllInlineIllustrations: handleRenderAllInlineIllustrations,
      setGalleryOpen,
      setLocalGalleryScan,
      setGalleryAutoCacheOn,
      galleryDownloadCancelRef,
      onDownloadGalleryUrls: handleDownloadGalleryUrls,
      onRefreshLocalGallery: refreshLocalGallery,
      setLightboxState,
    },
  );

  useSyncTheaterReaderDossier({
    hasStatusDossierContent,
    leftDossierView,
    totalFrontispieceStatusFields,
    frontispieceStatusBlocks,
    statusWidgets: cardHtmlWidgets.statusWidgets,
    widgetSeedContext,
  });

  return (
    <div
      data-stage-theme={activeStageTheme}
      data-render-pipeline={effectiveRenderPipeline}
      data-adaptive-dark={isDarkResolvedSurface ? "1" : "0"}
      data-modern-chrome={isModernTavernSurface ? "1" : "0"}
      data-window-maximized={isWindowMaximized || isMobileRuntime ? "1" : "0"}
      data-zen-mode={zenMode ? "1" : "0"}
      data-mobile-runtime={isMobileRuntime ? "1" : "0"}
      data-compact-viewport={isCompactViewport ? "1" : "0"}
      style={
        isModernTavernSurface
          ? ({
              "--card-accent": cardAccentPalette.accentHex,
              "--card-accent-ink": safeStageAccentInkHex,
              "--card-tint": cardAccentPalette.tintRgba,
              "--card-border": cardAccentPalette.borderRgba,
              "--card-is-dark": isDarkResolvedSurface ? "1" : "0",
            } as React.CSSProperties)
          : undefined
      }
      className={
        isModernTavernSurface
          ? `theater-stage-root theater-modern-stage relative w-full h-full overflow-hidden select-none flex flex-col font-sans ${
              isWindowMaximized || isMobileRuntime ? "rounded-none border-0" : "rounded-2xl border"
            }`
          : `theater-stage-root parchment-page relative w-full h-full overflow-hidden select-none text-[#2F2722] flex flex-col font-sans ${
              isWindowMaximized || isMobileRuntime
                ? "rounded-none border-0"
                : "rounded-2xl border border-[#C5A265]/58 shadow-[inset_0_0_0_1px_rgba(255,253,246,0.75),0_20px_48px_rgba(52,38,24,0.22)]"
            }`
      }
      onDragOver={(e) => {
        if ((e.target as HTMLElement | null)?.closest(".theater-quill-desk")) {
          if (dragOver) setDragOver(false);
          return;
        }
        e.preventDefault();
        setDragOver(true);
      }}
      onDragLeave={() => setDragOver(false)}
      onDrop={(e) => {
        setDragOver(false);
        if ((e.target as HTMLElement | null)?.closest(".theater-quill-desk")) {
          return;
        }
        e.preventDefault();
        void handleImportFiles(e.dataTransfer.files);
      }}
    >
      {/* Delicate Single Brass Inner Frame (Grimoire / Parchment unmaximized desktop only) */}
      {!isModernTavernSurface && !isWindowMaximized && !isMobileRuntime && (
        <div
          aria-hidden="true"
          className="pointer-events-none absolute inset-[5px] rounded-[12px] border border-[#C5A265]/28"
        />
      )}

      {/* Compact Book / Adaptive Stage Header (hidden in Zen Immersive Mode) */}
      {!zenMode && (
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
        modelProfiles={theaterSnapshot?.modelProfiles}
        globalReasonModel={theaterDefaultModel}
        theaterDefaultProvider={theaterDefaultProvider}
        hasDedicatedTheaterDefault={hasDedicatedTheaterDefault}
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
        consciousnessOpen={consciousnessOpen}
        consciousnessEnabled={consciousnessEnabled}
        notesOpen={notesOpen}
        galleryOpen={galleryOpen}
        codexOpen={codexOpen}
        spresetCodexOpen={
          codexOpen && codexInitialSection === "presets" && codexInitialPresetSubTab === "spreset"
        }
        workshopOpen={workshopOpen}
        backlogOpen={backlogOpen}
        presetTuningOpen={presetTuningOpen}
        shortcutsHelpOpen={shortcutsHelpOpen}
        syncOpen={syncOpen}
        isWindowMaximized={isWindowMaximized}
        zenMode={zenMode}
        isMobileRuntime={isMobileRuntime}
        isCompactViewport={isCompactViewport}
        pcPeerStatus={pcPeerStatus}
        pcRemoteTtsReady={pcRemoteTtsReady}
        archiveRecommended={branchChronicleStats.archiveRecommended}
        hasSessionNotesIndicator={Boolean(
          activeSession?.authorNote?.trim() ||
            activeSession?.storySummary?.trim() ||
            branchChronicleStats.onBranch.length > 0,
        )}
        personaAnalyzerRunning={personaAnalyzerRunning}
        onToggleMaximizeWindow={handleToggleMaximizeWindow}
        onToggleZenMode={handleToggleZenMode}
        onSelectSessionModel={(provider, model) => void handleSelectSessionModel(provider, model)}
        onSetTheaterDefaultModel={(provider, model) => void handleSetTheaterDefaultModel(provider, model)}
        onOpenCodexModelConfig={(provider, model) => {
          if (!closeAllSubPanels("codex")) return;
          setCodexInitialModelTarget({ provider, model });
          setCodexInitialSection("models");
          setCodexOpen(true);
        }}
        onSetCardRenderMode={(mode) => void handleSetCardRenderMode(mode)}
        onSetCardStageTheme={handleSetCardStageTheme}
        onSetPresetHtmlSkinMode={(mode) => {
          theaterReaderStore.persistPresetHtmlSkinMode(mode);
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
          if (
            codexOpen &&
            codexInitialSection === "presets" &&
            codexInitialPresetSubTab === "spreset"
          ) {
            closeAllSubPanels();
            return;
          }
          if (!closeAllSubPanels("codex")) return;
          setCodexInitialSection("presets");
          setCodexInitialPresetSubTab("spreset");
          setCodexOpen(true);
        }}
        onToggleDrawer={() => toggleSubPanel("drawer")}
        onToggleConsciousness={() => toggleSubPanel("consciousness")}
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
        onToggleSync={() => toggleSubPanel("sync")}
        onToggleShortcutsHelp={() => toggleSubPanel("shortcutHelp")}
        onCloseComposerPopovers={handleCloseComposerPopovers}
        onCloseWindow={handleCloseWindow}
        onShowNotice={showNotice}
      />
      )}

      {/* Minimal Floating Corner Pill while Zen Immersive Mode is Active */}
      {zenMode && (
        <div
          data-testid="theater-zen-corner-bar"
          className="theater-zen-corner-bar text-[11.5px]"
        >
          {displayedTotalPages > 1 && (
            <div className="inline-flex items-center gap-0.5 pr-1 border-r border-current/15 tabular-nums">
              <button
                type="button"
                disabled={sending || activePageIndex <= 0}
                onClick={flipToPreviousPage}
                className="px-1 leading-none opacity-80 hover:opacity-100 disabled:opacity-30 cursor-pointer"
                title="上一页"
              >
                ‹
              </button>
              <span className="text-[11px] font-medium">
                {displayedPageNumber}/{displayedTotalPages}
              </span>
              <button
                type="button"
                disabled={sending || activePageIndex >= totalPages - 1}
                onClick={flipToNextPage}
                className="px-1 leading-none opacity-80 hover:opacity-100 disabled:opacity-30 cursor-pointer"
                title="下一页"
              >
                ›
              </button>
            </div>
          )}
          {isViewingHistory && (
            <button
              type="button"
              data-testid="zen-return-continue-btn"
              onClick={() => {
                theaterFoley.playClick("soft");
                handleReturnToContinuePoint();
              }}
              className="rounded-full bg-current/12 px-2 py-0.5 text-[11px] font-medium hover:bg-current/20 cursor-pointer"
              title={`返回第 ${totalPages} 幕继续`}
            >
              ↩ 返回第 {totalPages} 幕
            </button>
          )}
          {hasStatusDossierContent && (
            <button
              type="button"
              onClick={handleToggleStatusDock}
              className={`rounded-full px-2 py-0.5 text-[11px] transition-colors cursor-pointer ${
                effectiveStatusDockOpen ? "bg-current/15 font-medium" : "hover:bg-current/10"
              }`}
              title="展开/收起状态栏"
            >
              状态栏
            </button>
          )}
          {!sending && (
            <button
              type="button"
              onClick={() => {
                theaterFoley.playClick("soft");
                setZenComposerExpanded((v) => !v);
              }}
              className={`rounded-full px-2 py-0.5 text-[11px] transition-colors cursor-pointer ${
                zenComposerExpanded ? "bg-current/15 font-medium" : "hover:bg-current/10"
              }`}
              title="展开/收起底部输入栏"
            >
              {zenComposerExpanded ? "收起输入" : "✎ 输入"}
            </button>
          )}
          <button
            type="button"
            onClick={() => {
              theaterFoley.playClick("soft");
              setZenMode(false);
            }}
            className="rounded-full px-2 py-0.5 text-[11px] font-medium hover:bg-current/10 cursor-pointer"
            title="退出沉浸画布 (F11 / Esc)"
          >
            退出沉浸 ✕
          </button>
        </div>
      )}

      {/* Theme-Adaptive Toast Notice (top-center below TheaterTopBar, shifts left when a right drawer is open) */}
      {notice &&
        (() => {
          const isErrorNotice = /失败|错误|异常|无法|超时|未完成|不可达|error|failed/i.test(
            notice,
          );
          const anchorToastLeftForRightDrawer =
            (consciousnessOpen || notesOpen || presetTuningOpen) &&
            !isMobileRuntime &&
            !isCompactViewport;
          return (
            <div
              role={isErrorNotice ? "alert" : "status"}
              aria-live={isErrorNotice ? "assertive" : "polite"}
              data-testid="theater-stage-toast"
              className={`pointer-events-auto absolute top-[56px] z-[var(--th-z-toast,105)] flex items-start gap-2.5 rounded-[12px] border px-3.5 py-2 text-xs font-medium leading-[1.45] shadow-[0_10px_26px_rgba(32,22,12,0.22)] backdrop-blur-md ${
                anchorToastLeftForRightDrawer
                  ? "left-4 max-w-[min(420px,calc(100vw-32px))]"
                  : "left-1/2 -translate-x-1/2 max-w-[min(560px,calc(100vw-32px))]"
              } ${
                isErrorNotice
                  ? isDarkResolvedSurface
                    ? "bg-[#2A1B1E]/96 border-[#E07A86]/55 text-[#FDE8EA]"
                    : "bg-[#FDF2F0]/98 border-[#C8646E]/65 text-[#6E1F29]"
                  : "bg-[var(--th-bg-surface)] border-[var(--th-border-strong)] text-[var(--th-ink-primary)]"
              }`}
            >
              <span
                className={
                  isErrorNotice
                    ? "min-w-0 flex-1 max-h-[42vh] overflow-y-auto whitespace-pre-wrap break-words select-text"
                    : "min-w-0 flex-1 line-clamp-2 break-words"
                }
              >
                {notice}
              </span>
              {isErrorNotice && (
                <button
                  type="button"
                  onClick={() => {
                    void navigator.clipboard?.writeText(notice).catch(() => {});
                  }}
                  aria-label="复制完整报错"
                  title="复制完整报错"
                  className={`-mt-0.5 inline-flex h-5 shrink-0 items-center justify-center rounded-md px-1.5 text-[11px] leading-none transition-colors cursor-pointer ${
                    isDarkResolvedSurface
                      ? "text-[#FDE8EA]/80 hover:bg-white/12 hover:text-white"
                      : "text-[#8B3A42] hover:bg-[#9E3B49]/12 hover:text-[#5B1820]"
                  }`}
                >
                  复制
                </button>
              )}
              <button
                type="button"
                onClick={() => theaterOverlayStore.dismissNotice()}
                aria-label="关闭提示"
                title="关闭提示"
                className={`-mr-1 -mt-0.5 inline-flex h-5 w-5 shrink-0 items-center justify-center rounded-md text-[13px] leading-none transition-colors cursor-pointer ${
                  isDarkResolvedSurface
                    ? "text-white/65 hover:bg-white/12 hover:text-white"
                    : isErrorNotice
                      ? "text-[#8B3A42] hover:bg-[#9E3B49]/12 hover:text-[#5B1820]"
                      : "text-[#7D6A50] hover:bg-black/8 hover:text-[#2F231D]"
                }`}
              >
                ×
              </button>
            </div>
          );
        })()}

      {/* Drag-and-Drop Overlay for SillyTavern PNG / JPG / WebP / JSON / CHARX */}
      {dragOver && (
        <div
          style={{ boxShadow: "var(--th-shadow-popover)" }}
          className="absolute inset-0 z-[var(--th-z-popover,60)] bg-[var(--th-bg-surface)] border-2 border-dashed border-[var(--th-border-strong)] m-4 rounded-2xl flex flex-col items-center justify-center gap-2 text-[var(--th-ink-primary)] backdrop-blur-sm"
        >
          <div style={{ fontFamily: "var(--font-display)" }} className="text-lg font-semibold text-[var(--th-accent)]">
            松开即可导入酒馆角色卡 (PNG / CHARX / JPEG / WebP / JSON)
          </div>
          <div className="text-xs text-[var(--th-ink-muted)]">
            自动解压多表情差分立绘、CBS 宏与内置 Lorebook 世界书，默认开启严格记忆隔离
          </div>
        </div>
      )}

      {/* Stage Body: starts flush below TheaterTopBar (zero gap for inset-0 overlays) */}
      <div
        data-testid="theater-stage-body"
        className="relative flex-1 min-h-0 flex flex-col"
      >
        <div
          className={`flex-1 min-h-0 flex flex-col ${
            zenMode
              ? "gap-0.5 p-1"
              : isMobileRuntime
                ? "gap-1.5 pt-1.5"
                : isWindowMaximized
                  ? "gap-1 p-1"
                  : "gap-1.5 px-2.5 pb-2.5 pt-1.5"
          }`}
        >
      {/* Fresh Android Install 1-Tap PC QR Pairing Onboarding Banner */}
      {isMobileRuntime &&
        !mobileOnboardingDismissed &&
        pcPeerStatus === "unpaired" &&
        !activeSession?.turns?.some((t) => t.role === "user") &&
        cards.every((c) => c.id === "companion.elaina") && (
          <div
            data-testid="mobile-onboarding-banner"
            className={`relative z-20 mx-2 flex flex-wrap items-center justify-between gap-2.5 rounded-xl border px-3.5 py-2.5 text-xs shadow-xs ${
              isDarkResolvedSurface
                ? "border-[#D8B986]/35 bg-[#1D2028]/95 text-[#F3F4F6]"
                : "border-[#C5A265]/65 bg-[#FBF6EA]/95 text-[#312418]"
            }`}
          >
            <div className="min-w-0 flex-1 space-y-0.5">
              <div className="font-semibold text-[13px]">扫码连接电脑 · 一键同步全部数据</div>
              <div className="text-[11.5px] opacity-80 leading-snug">
                导入全部角色卡、存档、预设、世界书与模型密钥，在线自动启用 PC 语音朗读，离线可直连云端模型游玩
              </div>
            </div>
            <div className="flex items-center gap-1.5 shrink-0">
              <button
                type="button"
                data-testid="mobile-onboarding-scan-btn"
                onClick={() => {
                  theaterFoley.playClick("soft");
                  if (!closeAllSubPanels("sync")) return;
                  setSyncAutoStartScanner(true);
                  setSyncOpen(true);
                }}
                className="rounded-lg bg-[#8E3535] px-3 py-1.5 text-[12px] font-medium text-[#FFF8EC] hover:bg-[#7A2A34] transition-colors cursor-pointer"
              >
                扫码连接电脑 · 导入全部数据
              </button>
              <button
                type="button"
                aria-label="暂不连接"
                title="暂不连接"
                onClick={() => setMobileOnboardingDismissed(true)}
                className="inline-flex h-7 w-7 items-center justify-center rounded-lg opacity-65 hover:opacity-100 hover:bg-black/5 cursor-pointer"
              >
                ×
              </button>
            </div>
          </div>
        )}

      {/* Missing Card Warning Banner when activeSession references a removed card */}
      {missingActiveCard && (
        <div
          role="alert"
          className="relative z-20 flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--th-border-strong)] bg-[var(--th-bg-surface)] px-3.5 py-2 text-xs text-[var(--th-ink-primary)] shadow-xs"
        >
          <span className="font-medium">
            ⚠ 关联角色卡已缺失，可重新导入或切换存档
          </span>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => toggleSubPanel("drawer")}
              className="rounded-lg border border-[var(--th-border-strong)] bg-[var(--th-bg-elevated)] px-2.5 py-1 text-[11px] font-medium text-[var(--th-ink-primary)] hover:bg-[var(--th-bg-hover)] transition-colors cursor-pointer"
            >
              切换存档 / 重新导入
            </button>
          </div>
        </div>
      )}

      {/* Open Double-Page (or Full-Width Tavern Stage / 3-Column Dock) Book Spread */}
      {(() => {
        const activeGuestCards = (activeSession?.guestCardIds ?? [])
          .map((gid) => cards.find((c) => c.id === gid))
          .filter((c): c is TheaterCharacterCard => Boolean(c));
        return (
      <div
        ref={spreadContainerRef}
        className={`theater-book-spread relative z-10 flex-1 min-h-0 overflow-hidden ${
          effectiveStatusDockOpen ? "has-status-dock" : ""
        } ${dockOverlayMode ? "dock-overlay-mode" : ""} ${
          !showLeftFolio ? "no-left-folio" : ""
        } ${isZeroChromeCanvas ? "tavern-canvas-stage" : ""} ${
          isWindowMaximized && (isZeroChromeCanvas || zenMode) ? "is-maximized-stage" : ""
        }`}
        style={
          effectiveStatusDockOpen && activeDockWidthPx
            ? ({ "--theater-dock-width": `${activeDockWidthPx}px` } as React.CSSProperties)
            : undefined
        }
      >
        {/* LEFT FOLIO PAGE: Shown in Grimoire mode (collapsible) and optionally in Tavern Compat via View menu */}
        {showLeftFolio && (
          <React.Suspense fallback={null}>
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
            isDarkSurface={isDarkResolvedSurface}
            isModernTavernSurface={isModernTavernSurface}
            frontispieceStatusBlocks={frontispieceStatusBlocks}
            chapterIndexEntries={chapterIndexEntries}
            activePageIndex={activePageIndex}
            guestCards={activeGuestCards}
            onSelectPage={jumpToPage}
            onCardContextMenu={handleCardContextMenu}
            onOpenWorldbookInspector={() => {
              if (codexOpen && codexInitialSection === "inspector") {
                closeAllSubPanels();
                return;
              }
              if (!closeAllSubPanels("codex")) return;
              setCodexInitialSection("inspector");
              setCodexOpen(true);
            }}
            onOpenStatusDock={handleToggleStatusDock}
            onOpenMemoryLedger={() => {
              if (notesOpen && notesTab === "tables") {
                closeAllSubPanels();
                return;
              }
              if (!closeAllSubPanels("notes")) return;
              setNotesTab("tables");
              setNotesOpen(true);
            }}
            onOpenCastSettings={() => {
              if (notesOpen && notesTab === "persona") {
                closeAllSubPanels();
                return;
              }
              if (!closeAllSubPanels("notes")) return;
              setNotesTab("persona");
              setNotesOpen(true);
            }}
            onCollapseLeftFolio={() => {
              if (effectiveRenderPipeline === "tavern_compat") {
                setTavernShowLeftFolio(false);
                try {
                  localStorage.setItem("elaina_theater_tavern_show_left_folio", "0");
                } catch {
                  // ignore
                }
              } else {
                setGrimoireLeftFolioCollapsed(true);
                try {
                  localStorage.setItem("elaina_theater_grimoire_left_folio_collapsed", "1");
                } catch {
                  // ignore
                }
              }
            }}
          />
          </React.Suspense>
        )}

        {/* RIGHT FOLIO PAGE: Expanded Reading Surface + Compact Single-Line Rubric + End-of-Page Choices */}
        <section
          className={`group/page theater-folio-right flex flex-col min-h-0 ${
            zenMode
              ? `${effectiveRenderPipeline === "tavern_compat" ? "tavern-compat-surface " : ""}pt-1 pb-1 px-1.5 gap-1`
              : effectiveRenderPipeline === "tavern_compat"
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
              onOpenChapterJump={() => toggleSubPanel("chapterJump")}
            />
          )}

          {/* Compact Single-Line Literary Rubric Header (hidden in Zen Immersive Mode) */}
          {!zenMode && (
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
            activeWorldbookEntryCount={
              (activeCard?.isSummary
                ? (activeCard.lorebookCount ?? activeCard.lorebook?.length ?? 0)
                : (activeCard?.lorebook?.length ?? 0)) +
              (theaterSnapshot?.worldbooks ?? [])
                .filter(
                  (wb) =>
                    wb.enabledGlobally ||
                    (activeSession?.worldbookIds ?? []).includes(wb.id) ||
                    worldbookMatchesCardLinks(wb, activeCard),
                )
                .reduce((acc, wb) => acc + (wb.entryCount ?? wb.entries?.length ?? 0), 0)
            }
            linkedWorldbookCount={
              (theaterSnapshot?.worldbooks ?? []).filter((wb) =>
                worldbookMatchesCardLinks(wb, activeCard),
              ).length
            }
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
            onOpenChapterJump={() => toggleSubPanel("chapterJump")}
            onSwitchOpeningGreeting={(idx) => void handleSwitchOpeningGreeting(idx)}
            onOpenOpeningPicker={(card) => {
              if (
                openingPickerState?.card.id === card.id &&
                openingPickerState.mode === "switch_current"
              ) {
                closeAllSubPanels();
                return;
              }
              if (!closeAllSubPanels("openingPicker")) return;
              setOpeningPickerState({ card, mode: "switch_current" });
            }}
            onOpenWorldbookInspector={() => {
              if (codexOpen && codexInitialSection === "inspector") {
                closeAllSubPanels();
                return;
              }
              if (!closeAllSubPanels("codex")) return;
              setCodexInitialSection("inspector");
              setCodexOpen(true);
            }}
            onSelectTreeNode={(nodeId, keepPage) => void handleSelectTreeNode(nodeId, keepPage)}
            onStartEditCurrentPage={handleStartEditCurrentPage}
            onContinueCurrentPage={() => void handleContinueCurrentPage()}
            onRegenerateCurrentPage={() => void handleRegenerateCurrentPage()}
            onRequestDeleteChapter={requestDeleteChapter}
            readerStatus={!canUseTts ? "idle" : theaterReader.status}
            onToggleReadPage={!canUseTts ? undefined : theaterReader.startPage}
            statusDockOpen={effectiveStatusDockOpen}
            hasCardStatusBar={hasStatusDossierContent}
            onToggleStatusDock={handleToggleStatusDock}
            presetMetaNotes={isLiveStreamingTurn ? [] : currentPagePresetMetaNotes}
            showExpandLeftFolio={
              !isMobileRuntime &&
              !isCompactViewport &&
              effectiveRenderPipeline !== "tavern_compat" &&
              grimoireLeftFolioCollapsed
            }
            onExpandLeftFolio={() => {
              setGrimoireLeftFolioCollapsed(false);
              try {
                localStorage.setItem("elaina_theater_grimoire_left_folio_collapsed", "0");
              } catch {
                // ignore
              }
            }}
            isCompactViewport={isCompactViewport}
            resumeSnapshot={resumeSnapshot}
            continuePageNumber={totalPages}
            onReturnToContinuePoint={handleReturnToContinuePoint}
            onOpenStatusDockFromResume={() => setStatusDockOpenForActiveCard(true)}
          />
          )}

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
          <div className="relative flex-1 min-h-0 flex flex-col">
          <div
            ref={manuscriptScrollRef}
            onPointerDown={(e) => {
              pendingScrollRestoreRef.current = null;
              handleManuscriptPointerDown(e);
            }}
            onTouchStart={() => {
              pendingScrollRestoreRef.current = null;
            }}
            onClick={handleManuscriptClick}
            onContextMenu={handleManuscriptContextMenu}
            onWheel={handleManuscriptWheel}
            onScroll={(e) => {
              const el = e.currentTarget;
              const prevTop = lastKnownScrollTopRef.current;
              const nextTop = el.scrollTop;
              lastKnownScrollTopRef.current = nextTop;
              const distanceFromBottom = el.scrollHeight - nextTop - el.clientHeight;
              if ((isLiveStreamingTurn || sending) && !isViewingHistory) {
                if (nextTop < prevTop - 4 && distanceFromBottom > 64) {
                  isUserNearBottomRef.current = false;
                  setStreamingScrollDetached(true);
                } else if (distanceFromBottom <= 24) {
                  isUserNearBottomRef.current = true;
                  setStreamingScrollDetached(false);
                } else if (distanceFromBottom > 64 && isUserNearBottomRef.current) {
                  isUserNearBottomRef.current = false;
                  setStreamingScrollDetached(true);
                }
              } else {
                isUserNearBottomRef.current = distanceFromBottom < 64;
              }
              if (selectionAnchor) clearSelectionPopover();
            }}
            className={`theater-manuscript-leaf flex-1 min-h-0 overflow-y-auto overflow-x-auto pr-1.5 select-text cursor-text flex flex-col justify-between ${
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
              scriptViewportExpanded={scriptViewportExpanded}
              onSetScriptViewportExpanded={setScriptViewportExpanded}
              onScriptShortcutsChange={setScriptShortcutsState}
              sessionInjectedStyles={sessionInjectedStyles}
              sessionHydrationCapability={sessionHydrationCapability}
              sessionHydrationRevision={sessionHydrationRevision}
              onSessionInjectedStylesChange={handleSessionInjectedStylesChange}
              onSessionHydrationCapabilityChange={handleSessionHydrationCapabilityChange}
              onSessionFragmentHydratorReady={handleSessionFragmentHydratorReady}
              onHydrateLightHtmlFragments={
                hasSessionFragmentHydrator ? handleHydrateLightHtmlFragments : null
              }
              widgetSeedContext={widgetSeedContext}
              tavernStreamMode={tavernStreamMode}
              isViewingHistory={isViewingHistory}
              activePageIndex={activePageIndex}
              displayedPageNumber={displayedPageNumber}
              streamHistoryPages={streamHistoryPages}
              tavernDisplayRegexScripts={tavernDisplayRegexScripts}
              mergedDisplayRegexScripts={mergedDisplayRegexScripts}
              statusExtractMode={statusExtractMode}
              activeWorldbookGlossTerms={activeWorldbookGlossTerms}
              searchQuery={activeStageSearchQuery}
              displayedUserPrompt={displayedUserPrompt}
              effectiveThinkingText={effectiveThinkingText}
              sending={sending}
              isWaitingFirstStreamBeat={isWaitingFirstStreamBeat}
              hasPresetManagedThinkingUi={hasPresetManagedThinkingUi}
              thinkingExpanded={thinkingExpanded}
              setThinkingExpanded={setThinkingExpanded}
              stopping={stopping}
              spresetPhase={spresetPhase}
              onStopGeneration={() => void handleStopGeneration()}
              onStreamAutoScroll={handleStreamAutoScroll}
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
              showWideFooterStatusBar={showInlineFooterStatusBar}
              leftStatusExpanded={leftStatusExpanded}
              onToggleStatusExpanded={() => setLeftStatusExpanded((v) => !v)}
              leftDossierView={leftDossierView}
              onChangeDossierView={handleChangeLeftDossierView}
              wideWidgetModalOpen={wideWidgetModalOpen}
              onOpenWideStatusModal={() => toggleSubPanel("wideStatus")}
              activeFloorDepth={activeFloorDepth}
              preparedActiveTavernPage={preparedActiveTavernPage}
              canonicalNativeSparks={canonicalActiveTurn.nativeSparks}
              dockedStatusIframeActive={dockedStatusIframeActive}
              currentClassifiedOpening={currentClassifiedOpening}
              classifiedActiveOpeningsCount={classifiedActiveOpenings.length}
              onOpenOpeningPicker={(card) => {
                if (
                  openingPickerState?.card.id === card.id &&
                  openingPickerState.mode === "switch_current"
                ) {
                  closeAllSubPanels();
                  return;
                }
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
              inlineCgBusyId={inlineCgBusyId}
              drawingDraft={drawingDraft}
              onOpenCgOverlay={(path) => setCgOverlayPath(path)}
              onOpenCgStudio={() => void handleOpenCgStudio()}
              onGenerateCg={(opts) => void handleGenerateCg(opts)}
              onRenderInlineIllustration={(id, force) => void handleRenderInlineIllustration(id, force)}
              onDeleteInlineIllustration={(id) => void handleDeleteInlineIllustration(id)}
              activeReaderParagraphIndex={!canUseTts ? null : theaterReader.activeParagraphIndex}
              readerPlaying={!canUseTts ? false : theaterReader.status === "playing"}
              onStartReadFromParagraph={!canUseTts ? undefined : theaterReader.startFromParagraph}
              universalStatusBar={universalStatusBarHostProps}
              showUniversalStatusBar={Boolean(
                activeSession && effectiveUniversalStatusConfig.enabled,
              )}
            />
          </div>

          {/* Floating `↓ 回到最新` pill when user scrolls up to detach streaming auto-scroll */}
          {(isLiveStreamingTurn || (sending && !isViewingHistory)) && streamingScrollDetached && (
            <button
              type="button"
              data-testid="stream-scroll-latest-btn"
              onClick={handleSnapToStreamingBottom}
              className={`absolute right-4 bottom-3 z-30 inline-flex items-center gap-1 rounded-full border px-3 py-1 font-sans text-[12px] font-medium shadow-md backdrop-blur-md transition-colors cursor-pointer ${
                isDarkResolvedSurface
                  ? "border-white/20 bg-[#1D2028]/92 text-[#F3F4F6] hover:bg-[#2A2E39]"
                  : isModernTavernSurface
                    ? "border-black/12 bg-white/95 text-[#1F2328] hover:bg-[#F3F4F6]"
                    : "border-[#C5A265]/75 bg-[#FBF6EA]/95 text-[#6E481B] hover:bg-[#F3E7CE]"
              }`}
              title="滚动至最新生成内容并恢复自动跟随"
            >
              <span>↓ 回到最新</span>
            </button>
          )}
          </div>

          {/* Floating Narrative Reader Bar (desktop always; mobile when paired with online PC TTS) */}
          {canUseTts && (
            <TheaterReaderBar
              reader={theaterReader}
              isModernTavernSurface={isModernTavernSurface}
              isDarkResolvedSurface={isDarkResolvedSurface}
            />
          )}

          {/* SillyTavern Quick Reply (.json) Bar above Composer */}
          {(!zenMode || zenComposerExpanded) && (
            <TheaterQuickReplyBar
              sets={quickReplySets}
              open={quickReplyBarOpen}
              disabled={!activeSession || sending}
              isModernTavernSurface={isModernTavernSurface}
              isDarkResolvedSurface={isDarkResolvedSurface}
              onSetsChange={setQuickReplySets}
              onClose={() => setQuickReplyBarOpen(false)}
              onExecuteEntry={handleExecuteQuickReply}
              onNotice={showNotice}
            />
          )}

          {/* Isolated Composer (Tilted Quill in Grimoire / Clean Modern Composer in Adaptive Tavern Compat) */}
          {(!zenMode || zenComposerExpanded || sending) && (
          <TheaterQuillComposer
            sessionId={activeSession?.id ?? null}
            disabled={!activeSession}
            sending={sending}
            stopping={stopping}
            compact={effectiveRenderPipeline === "tavern_compat"}
            cleanModern={isZeroChromeCanvas}
            modernStage={isModernTavernSurface}
            collapsed={zenMode ? !zenComposerExpanded : composerCollapsed}
            onToggleCollapsed={() => {
              if (zenMode) {
                setZenComposerExpanded((v) => !v);
              } else {
                setComposerCollapsed((v) => !v);
              }
            }}
            restoreDraft={restoreComposerDraft}
            focusNonce={composerFocusNonce}
            pendingRollBadge={pendingRollBadge}
            onClearRollBadge={clearPendingRollBadge}
            isViewingHistory={isViewingHistory}
            displayedPageNumber={displayedPageNumber}
            totalPages={totalPages}
            onReturnToContinuePoint={handleReturnToContinuePoint}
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
            sentHistory={composerSentHistory}
            onSubmitText={handleComposerSubmit}
            onStop={() => void handleStopGeneration()}
          />
          )}
        </section>

        {/* Layer 3: Right Dockable World Ledger / Card HUD / Status Wing */}
        {effectiveStatusDockOpen && (
          <React.Suspense fallback={null}>
            <TheaterStatusDockWing
            activeSession={activeSession}
            displayedStageTurn={displayedStageTurn}
            resolvedDockTab={resolvedDockTab}
            hasMemoryLedgerContent={hasMemoryLedgerContent}
            frontispieceStatusBlocks={frontispieceStatusBlocks}
            statusWidgets={cardHtmlWidgets.statusWidgets}
            sharedStyles={preparedActiveTavernPage?.sharedStyles}
            dockedStatusIframeActive={dockedStatusIframeActive}
            hasStatusDossierContent={hasStatusDossierContent}
            dockReloadCount={dockReloadCount}
            dockWidthPx={activeDockWidthPx}
            mvuStaleOnCurrentTurn={mvuStaleOnCurrentTurn}
            onResizeDockWidth={handleResizeDockWidth}
            savingMemoryTables={savingMemoryTables}
            refreshingMemoryTables={refreshingMemoryTables}
            widgetSeedContext={widgetSeedContext}
            onSelectDockTab={setDockPanelTab}
            onSetLeftDossierView={setLeftDossierView}
            onIncrementDockReload={() => setDockReloadCount((c) => c + 1)}
            onOpenWideWidgetModal={() => toggleSubPanel("wideStatus")}
            onToggleStatusDock={handleToggleStatusDock}
            onUpdateMemoryTables={handleUpdateMemoryTables}
            onRefreshMemoryTables={handleRefreshMemoryTables}
            onOpenFullLedgerEditor={() => {
              if (!closeAllSubPanels("notes")) return;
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
          </React.Suspense>
        )}
      </div>
        );
      })()}
        </div>

      <TheaterSharedStylesContext.Provider value={preparedActiveTavernPage?.sharedStyles}>
      <TheaterStageOverlays
        workshopDirtyRef={workshopDirtyRef}
        onBranchTreeSelect={handleBranchTreeSelect}
        onBranchTreeDelete={handleBranchTreeDelete}
        onForkNode={handleForkNode}
        chapterIndexEntries={chapterIndexEntries}
        deletingChapter={deletingChapter}
        onJumpToPage={jumpToPage}
        onRequestDeleteChapter={requestDeleteChapter}
        pendingDeleteChapter={pendingDeleteChapter}
        setPendingDeleteChapter={setPendingDeleteChapter}
        onDeleteTreeNode={handleDeleteTreeNode}
        classifiedActiveOpenings={classifiedActiveOpenings}
        currentOpeningGreetingIndex={currentOpeningGreetingIndex}
        switchingGreeting={switchingGreeting}
        onSwitchOpeningGreeting={handleSwitchOpeningGreeting}
        snippetSpeaking={isSelectionReaderActive}
        onCopyText={copyTextToClipboard}
        onQuoteSelectionToComposer={handleQuoteSelectionToComposer}
        onRewriteSelectionWithDirector={handleRewriteSelectionWithDirector}
        onAppendSelectionToNotes={handleAppendSelectionToNotes}
        onAddSelectionToWorldbook={handleAddSelectionToWorldbook}
        onSpeakSelectionSnippet={handleSpeakSelectionSnippet}
        onSyncCompleted={handleSyncCompleted}
      />
      </TheaterSharedStylesContext.Provider>
      <TheaterConfirmDialogHost />
      </div>
      {/* Plain zero-layout portal host inside .theater-stage-root (no stacking context) */}
      <div
        data-theater-portal-root=""
        data-stage-theme={activeStageTheme}
        data-adaptive-dark={isDarkResolvedSurface ? "1" : "0"}
        data-modern-chrome={isModernTavernSurface ? "1" : "0"}
      />
    </div>
  );
}
