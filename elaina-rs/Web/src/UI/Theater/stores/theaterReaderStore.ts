import { useLayoutEffect } from "react";
import type { TheaterStageSurfaceTheme } from "../../../Sandbox/themeTokens";
import type { TheaterStatusBlock } from "../theaterRichText";
import type {
  ExtractedCardHtmlWidget,
  TheaterHtmlWidgetSeedContext,
} from "../TheaterHtmlWidget";
import { loadQuickReplySets, type QuickReplySet } from "../TheaterQuickReplyBar";
import {
  loadTheaterTypographyConfig,
  type TheaterTypographyConfig,
} from "../theaterTypography";
import { isTheaterMobileRuntime } from "../utils/mobileRuntime";
import {
  createTheaterStore,
  createTheaterStoreHook,
  makeStoreFieldSetter,
  shallowEqual,
} from "./createTheaterStore";

export type TheaterDockPanelTab = "auto" | "ledger" | "grimoire" | "card_html";
export type TheaterPageFlipMode = "none" | "chapter" | "chapter-back" | "leaf";
export type TheaterPresetHtmlSkinMode = "auto" | "show" | "hide";

export interface TheaterContinueAnchor {
  sessionId: string;
  leafNodeId: string | null;
  pageIndex: number;
  scrollTop: number;
}

function readBoolStorage(key: string): boolean {
  try {
    return typeof localStorage !== "undefined" && localStorage.getItem(key) === "1";
  } catch {
    return false;
  }
}

function readJsonRecordStorage<T>(key: string): Record<string, T> {
  try {
    if (typeof localStorage === "undefined") return {};
    const raw = localStorage.getItem(key);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === "object" ? (parsed as Record<string, T>) : {};
  } catch {
    return {};
  }
}

function readPresetHtmlSkinMode(): TheaterPresetHtmlSkinMode {
  try {
    if (typeof localStorage === "undefined") return "auto";
    const saved = localStorage.getItem("elaina_theater_preset_html_skin_mode");
    if (saved === "show" || saved === "hide" || saved === "auto") return saved;
  } catch {
    // ignore storage errors
  }
  return "auto";
}

export interface TheaterReaderState {
  // Persisted reading & stage appearance prefs
  typography: TheaterTypographyConfig;
  tavernStreamMode: boolean;
  tavernShowLeftFolio: boolean;
  grimoireLeftFolioCollapsed: boolean;
  composerCollapsed: boolean;
  presetHtmlSkinMode: TheaterPresetHtmlSkinMode;
  cardStageThemes: Record<string, TheaterStageSurfaceTheme>;
  statusDockOpenByCard: Record<string, boolean>;
  dockWidthByCard: Record<string, number>;
  multiSpeakerEnabled: boolean;
  quickReplySets: QuickReplySet[];
  quickReplyBarOpen: boolean;
  // Session/page reading navigation & playback state
  viewingPageIndex: number | null;
  continueAnchor: TheaterContinueAnchor | null;
  beatIndex: number;
  beatRevealDone: boolean;
  revealNonce: number;
  pageFlipMode: TheaterPageFlipMode;
  autoPlay: boolean;
  voiceOn: boolean;
  audioPlaying: boolean;
  zenMode: boolean;
  zenComposerExpanded: boolean;
  dockPanelTab: TheaterDockPanelTab;
  dockReloadCount: number;
  leftStatusExpanded: boolean;
  dossierViewOverride: "grimoire" | "card_html" | null;
  thinkingExpanded: boolean | null;
  // Derived wide-status dossier projection (consumed by TheaterWideStatusModal slot)
  hasStatusDossierContent: boolean;
  leftDossierView: "grimoire" | "card_html";
  totalFrontispieceStatusFields: number;
  frontispieceStatusBlocks: TheaterStatusBlock[];
  statusWidgets: ExtractedCardHtmlWidget[];
  widgetSeedContext: TheaterHtmlWidgetSeedContext | null;
}

function createInitialReaderState(): TheaterReaderState {
  const initialQuickReplySets = loadQuickReplySets();
  return {
    typography: loadTheaterTypographyConfig(),
    tavernStreamMode: readBoolStorage("elaina_theater_tavern_stream_mode"),
    tavernShowLeftFolio: readBoolStorage("elaina_theater_tavern_show_left_folio"),
    grimoireLeftFolioCollapsed: readBoolStorage("elaina_theater_grimoire_left_folio_collapsed"),
    composerCollapsed: readBoolStorage("elaina_theater_composer_collapsed"),
    presetHtmlSkinMode: readPresetHtmlSkinMode(),
    cardStageThemes: readJsonRecordStorage<TheaterStageSurfaceTheme>(
      "elaina_theater_card_stage_themes",
    ),
    statusDockOpenByCard: readJsonRecordStorage<boolean>(
      "elaina_theater_status_dock_open_by_card",
    ),
    dockWidthByCard: readJsonRecordStorage<number>("elaina.theater.dockWidthByCard"),
    multiSpeakerEnabled: readBoolStorage("elaina:theater:multi-speaker"),
    quickReplySets: initialQuickReplySets,
    quickReplyBarOpen: initialQuickReplySets.length > 0,
    viewingPageIndex: null,
    continueAnchor: null,
    beatIndex: 0,
    beatRevealDone: true,
    revealNonce: 0,
    pageFlipMode: "none",
    autoPlay: false,
    voiceOn: !isTheaterMobileRuntime(),
    audioPlaying: false,
    zenMode: false,
    zenComposerExpanded: false,
    dockPanelTab: "auto",
    dockReloadCount: 0,
    leftStatusExpanded: false,
    dossierViewOverride: null,
    thinkingExpanded: null,
    hasStatusDossierContent: false,
    leftDossierView: "grimoire",
    totalFrontispieceStatusFields: 0,
    frontispieceStatusBlocks: [],
    statusWidgets: [],
    widgetSeedContext: null,
  };
}

const baseStore = createTheaterStore<TheaterReaderState>(createInitialReaderState);

export const theaterReaderSetters = {
  setTypography: makeStoreFieldSetter(baseStore, "typography"),
  setTavernStreamMode: makeStoreFieldSetter(baseStore, "tavernStreamMode"),
  setTavernShowLeftFolio: makeStoreFieldSetter(baseStore, "tavernShowLeftFolio"),
  setGrimoireLeftFolioCollapsed: makeStoreFieldSetter(baseStore, "grimoireLeftFolioCollapsed"),
  setComposerCollapsed: makeStoreFieldSetter(baseStore, "composerCollapsed"),
  setPresetHtmlSkinMode: makeStoreFieldSetter(baseStore, "presetHtmlSkinMode"),
  setCardStageThemes: makeStoreFieldSetter(baseStore, "cardStageThemes"),
  setStatusDockOpenByCard: makeStoreFieldSetter(baseStore, "statusDockOpenByCard"),
  setDockWidthByCard: makeStoreFieldSetter(baseStore, "dockWidthByCard"),
  setMultiSpeakerEnabled: makeStoreFieldSetter(baseStore, "multiSpeakerEnabled"),
  setQuickReplySets: makeStoreFieldSetter(baseStore, "quickReplySets"),
  setQuickReplyBarOpen: makeStoreFieldSetter(baseStore, "quickReplyBarOpen"),
  setViewingPageIndex: makeStoreFieldSetter(baseStore, "viewingPageIndex"),
  setContinueAnchor: makeStoreFieldSetter(baseStore, "continueAnchor"),
  setBeatIndex: makeStoreFieldSetter(baseStore, "beatIndex"),
  setBeatRevealDone: makeStoreFieldSetter(baseStore, "beatRevealDone"),
  setRevealNonce: makeStoreFieldSetter(baseStore, "revealNonce"),
  setPageFlipMode: makeStoreFieldSetter(baseStore, "pageFlipMode"),
  setAutoPlay: makeStoreFieldSetter(baseStore, "autoPlay"),
  setVoiceOn: makeStoreFieldSetter(baseStore, "voiceOn"),
  setAudioPlaying: makeStoreFieldSetter(baseStore, "audioPlaying"),
  setZenMode: makeStoreFieldSetter(baseStore, "zenMode"),
  setZenComposerExpanded: makeStoreFieldSetter(baseStore, "zenComposerExpanded"),
  setDockPanelTab: makeStoreFieldSetter(baseStore, "dockPanelTab"),
  setDockReloadCount: makeStoreFieldSetter(baseStore, "dockReloadCount"),
  setLeftStatusExpanded: makeStoreFieldSetter(baseStore, "leftStatusExpanded"),
  setDossierViewOverride: makeStoreFieldSetter(baseStore, "dossierViewOverride"),
  setThinkingExpanded: makeStoreFieldSetter(baseStore, "thinkingExpanded"),
};

export const theaterReaderStore = {
  ...baseStore,
  ...theaterReaderSetters,

  setLeftDossierView(action: React.SetStateAction<"grimoire" | "card_html">): void {
    baseStore.setState((prev) => {
      const next =
        typeof action === "function" ? action(prev.dossierViewOverride ?? "grimoire") : action;
      if (prev.dossierViewOverride === next) return prev;
      return { dossierViewOverride: next };
    });
  },

  persistPresetHtmlSkinMode(mode: TheaterPresetHtmlSkinMode): void {
    baseStore.setState({ presetHtmlSkinMode: mode });
    try {
      localStorage.setItem("elaina_theater_preset_html_skin_mode", mode);
    } catch {
      // ignore storage errors
    }
  },

  persistCardStageTheme(cardId: string, nextTheme: TheaterStageSurfaceTheme): void {
    baseStore.setState((prev) => {
      const updated = { ...prev.cardStageThemes, [cardId]: nextTheme };
      try {
        localStorage.setItem("elaina_theater_card_stage_themes", JSON.stringify(updated));
      } catch {
        // ignore storage errors
      }
      return { cardStageThemes: updated };
    });
  },

  persistStatusDockOpenForCard(
    cardId: string,
    nextOrUpdater: boolean | ((prev: boolean) => boolean),
  ): void {
    baseStore.setState((prev) => {
      const cur = Boolean(prev.statusDockOpenByCard[cardId]);
      const nextVal = typeof nextOrUpdater === "function" ? nextOrUpdater(cur) : nextOrUpdater;
      const updated = { ...prev.statusDockOpenByCard, [cardId]: nextVal };
      try {
        localStorage.setItem(
          "elaina_theater_status_dock_open_by_card",
          JSON.stringify(updated),
        );
      } catch {
        // ignore storage errors
      }
      return { statusDockOpenByCard: updated };
    });
  },

  persistDockWidthForCard(cardId: string, nextWidthPx: number | null): void {
    baseStore.setState((prev) => {
      const next = { ...prev.dockWidthByCard };
      if (nextWidthPx === null) {
        delete next[cardId];
      } else {
        next[cardId] = nextWidthPx;
      }
      try {
        window.localStorage.setItem("elaina.theater.dockWidthByCard", JSON.stringify(next));
      } catch {
        // ignore storage quota errors
      }
      return { dockWidthByCard: next };
    });
  },

  resetVolatile(): void {
    baseStore.setState({
      viewingPageIndex: null,
      continueAnchor: null,
      beatIndex: 0,
      beatRevealDone: true,
      revealNonce: 0,
      pageFlipMode: "none",
      autoPlay: false,
      audioPlaying: false,
      zenMode: false,
      zenComposerExpanded: false,
      dockPanelTab: "auto",
      dockReloadCount: 0,
      leftStatusExpanded: false,
      dossierViewOverride: null,
      thinkingExpanded: null,
      hasStatusDossierContent: false,
      leftDossierView: "grimoire",
      totalFrontispieceStatusFields: 0,
      frontispieceStatusBlocks: [],
      statusWidgets: [],
      widgetSeedContext: null,
    });
  },
};

export const useTheaterReaderStore = createTheaterStoreHook(baseStore);

export function useTheaterReaderWindowState() {
  return useTheaterReaderStore(
    (s) => ({
      typography: s.typography,
      tavernStreamMode: s.tavernStreamMode,
      tavernShowLeftFolio: s.tavernShowLeftFolio,
      grimoireLeftFolioCollapsed: s.grimoireLeftFolioCollapsed,
      composerCollapsed: s.composerCollapsed,
      presetHtmlSkinMode: s.presetHtmlSkinMode,
      cardStageThemes: s.cardStageThemes,
      statusDockOpenByCard: s.statusDockOpenByCard,
      dockWidthByCard: s.dockWidthByCard,
      multiSpeakerEnabled: s.multiSpeakerEnabled,
      quickReplySets: s.quickReplySets,
      quickReplyBarOpen: s.quickReplyBarOpen,
      viewingPageIndex: s.viewingPageIndex,
      continueAnchor: s.continueAnchor,
      beatIndex: s.beatIndex,
      beatRevealDone: s.beatRevealDone,
      revealNonce: s.revealNonce,
      pageFlipMode: s.pageFlipMode,
      autoPlay: s.autoPlay,
      voiceOn: s.voiceOn,
      audioPlaying: s.audioPlaying,
      zenMode: s.zenMode,
      zenComposerExpanded: s.zenComposerExpanded,
      dockPanelTab: s.dockPanelTab,
      dockReloadCount: s.dockReloadCount,
      leftStatusExpanded: s.leftStatusExpanded,
      dossierViewOverride: s.dossierViewOverride,
      thinkingExpanded: s.thinkingExpanded,
    }),
    shallowEqual,
  );
}

export function useSyncTheaterReaderDossier(
  patch: Pick<
    TheaterReaderState,
    | "hasStatusDossierContent"
    | "leftDossierView"
    | "totalFrontispieceStatusFields"
    | "frontispieceStatusBlocks"
    | "statusWidgets"
    | "widgetSeedContext"
  >,
): void {
  useLayoutEffect(() => {
    theaterReaderStore.setState(patch);
  }, [
    patch.hasStatusDossierContent,
    patch.leftDossierView,
    patch.totalFrontispieceStatusFields,
    patch.frontispieceStatusBlocks,
    patch.statusWidgets,
    patch.widgetSeedContext,
  ]);
}
