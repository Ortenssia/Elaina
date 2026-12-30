import { useLayoutEffect } from "react";
import type React from "react";
import type { ModelCatalogSnapshot } from "../../../Service/commandBus";
import type {
  TheaterCharacterCard,
  TheaterPreset,
  TheaterRegexScript,
  TheaterSession,
  TheaterSessionSummary,
  TheaterStateSnapshot,
  TheaterStoryNode,
  TheaterTurn,
  TheaterWeatherKind,
  TheaterWorldbook,
} from "../../../Service/theaterApi";
import type { RuntimeConfigSnapshot } from "../hooks/useTheaterDrawingController";
import type { TheaterSpresetPhase } from "../hooks/useTheaterTurnRunner";
import {
  createTheaterStore,
  createTheaterStoreHook,
  makeStoreFieldSetter,
  shallowEqual,
} from "./createTheaterStore";

export type TheaterPcPeerStatus = "unpaired" | "online" | "offline";

export interface TheaterLiveAtmosphere {
  lighting?: string | null;
  bgmMood?: string | null;
  weather?: TheaterWeatherKind;
}

export interface TheaterSessionState {
  // Owned runtime & turn-lifecycle states
  streamingTurn: TheaterTurn | null;
  liveAtmosphere: TheaterLiveAtmosphere | null;
  sending: boolean;
  stopping: boolean;
  spresetPhase: TheaterSpresetPhase;
  universalStatusRunning: boolean;
  universalStatusSaving: boolean;
  runtimeConfig: RuntimeConfigSnapshot | null;
  modelCatalog: ModelCatalogSnapshot | null;
  isWindowMaximized: boolean;
  pcPeerStatus: TheaterPcPeerStatus;
  pcRemoteTtsReady: boolean;
  // Synced core session/stage read-model for overlays & stage consumers
  theaterSnapshot: TheaterStateSnapshot | null;
  cards: TheaterCharacterCard[];
  sessions: TheaterSessionSummary[];
  activeSession: TheaterSession | null;
  activeCard: TheaterCharacterCard | null;
  activePreset: TheaterPreset | null;
  displayedStageTurn: TheaterTurn | null;
  currentStoryNode: TheaterStoryNode | null;
  storyNodes: TheaterStoryNode[];
  totalPages: number;
  activePageIndex: number;
  displayedPageNumber: number;
  effectiveProvider: string;
  effectiveModel: string;
  availableModelGroups: Array<{ provider: string; models: string[] }>;
  effectiveRenderPipeline: "grimoire" | "tavern_compat";
  isMobileRuntime: boolean;
}

export interface TheaterSessionHandlers {
  setTheaterSnapshot: React.Dispatch<React.SetStateAction<TheaterStateSnapshot | null>>;
  setActiveSession: React.Dispatch<React.SetStateAction<TheaterSession | null>>;
  // Widget/sandbox bridge callbacks used by WideStatusModal & stage overlays
  onUpdateStatData: (nextStat: Record<string, unknown>, merge: boolean) => void;
  onSetMessage: (mid: number, msg: string, sid?: number) => void;
  onCreateMessages: (messages: Array<{ role: "user" | "assistant"; message: string }>) => void;
  onSendText: (text: string) => void;
  onSetInput: (txt: string) => void;
  onNotice: (msg: string) => void;
  onFallbackToGrimoire: () => void;
  onSessionUpdated: (nextSession: TheaterSession) => void;
  onWorldbooksUpdated: (nextWorldbooks: TheaterWorldbook[]) => void;
  onGlobalVarsUpdated: (nextGlobalVars: Record<string, string>) => void;
  onPresetUpdated?: (nextPreset: TheaterPreset) => void;
  onCardUpdated?: (nextCard: TheaterCharacterCard) => void;
  onGlobalRegexUpdated?: (nextGlobalRegexes: TheaterRegexScript[]) => void;
  onTriggerContinue: (overrideSession?: TheaterSession) => void;
}

const NOOP_VOID = () => {};

const DEFAULT_HANDLERS: TheaterSessionHandlers = {
  setTheaterSnapshot: NOOP_VOID,
  setActiveSession: NOOP_VOID,
  onUpdateStatData: NOOP_VOID,
  onSetMessage: NOOP_VOID,
  onCreateMessages: NOOP_VOID,
  onSendText: NOOP_VOID,
  onSetInput: NOOP_VOID,
  onNotice: NOOP_VOID,
  onFallbackToGrimoire: NOOP_VOID,
  onSessionUpdated: NOOP_VOID,
  onWorldbooksUpdated: NOOP_VOID,
  onGlobalVarsUpdated: NOOP_VOID,
  onPresetUpdated: NOOP_VOID,
  onCardUpdated: NOOP_VOID,
  onGlobalRegexUpdated: NOOP_VOID,
  onTriggerContinue: NOOP_VOID,
};

let boundHandlers: TheaterSessionHandlers = DEFAULT_HANDLERS;

function createInitialSessionState(): TheaterSessionState {
  return {
    streamingTurn: null,
    liveAtmosphere: null,
    sending: false,
    stopping: false,
    spresetPhase: "idle",
    universalStatusRunning: false,
    universalStatusSaving: false,
    runtimeConfig: null,
    modelCatalog: null,
    isWindowMaximized: false,
    pcPeerStatus: "unpaired",
    pcRemoteTtsReady: false,
    theaterSnapshot: null,
    cards: [],
    sessions: [],
    activeSession: null,
    activeCard: null,
    activePreset: null,
    displayedStageTurn: null,
    currentStoryNode: null,
    storyNodes: [],
    totalPages: 0,
    activePageIndex: 0,
    displayedPageNumber: 1,
    effectiveProvider: "",
    effectiveModel: "",
    availableModelGroups: [],
    effectiveRenderPipeline: "grimoire",
    isMobileRuntime: false,
  };
}

const baseStore = createTheaterStore<TheaterSessionState>(createInitialSessionState);

const theaterSessionSetters = {
  setStreamingTurn: makeStoreFieldSetter(baseStore, "streamingTurn"),
  setLiveAtmosphere: makeStoreFieldSetter(baseStore, "liveAtmosphere"),
  setSending: makeStoreFieldSetter(baseStore, "sending"),
  setStopping: makeStoreFieldSetter(baseStore, "stopping"),
  setSpresetPhase: makeStoreFieldSetter(baseStore, "spresetPhase"),
  setUniversalStatusRunning: makeStoreFieldSetter(baseStore, "universalStatusRunning"),
  setUniversalStatusSaving: makeStoreFieldSetter(baseStore, "universalStatusSaving"),
  setRuntimeConfig: makeStoreFieldSetter(baseStore, "runtimeConfig"),
  setModelCatalog: makeStoreFieldSetter(baseStore, "modelCatalog"),
  setIsWindowMaximized: makeStoreFieldSetter(baseStore, "isWindowMaximized"),
  setPcPeerStatus: makeStoreFieldSetter(baseStore, "pcPeerStatus"),
  setPcRemoteTtsReady: makeStoreFieldSetter(baseStore, "pcRemoteTtsReady"),
};

export function selectCanUseTts(
  s: Pick<TheaterSessionState, "isMobileRuntime" | "pcPeerStatus" | "pcRemoteTtsReady">,
): boolean {
  return !s.isMobileRuntime || (s.pcPeerStatus === "online" && s.pcRemoteTtsReady);
}

export const theaterSessionStore = {
  ...baseStore,
  ...theaterSessionSetters,

  bindHandlers(handlers: TheaterSessionHandlers): void {
    boundHandlers = handlers;
  },

  getHandlers(): TheaterSessionHandlers {
    return boundHandlers;
  },

  resetVolatile(): void {
    boundHandlers = DEFAULT_HANDLERS;
    baseStore.reset();
  },
};

export const useTheaterSessionStore = createTheaterStoreHook(baseStore);

export function useTheaterSessionWindowState() {
  return useTheaterSessionStore(
    (s) => ({
      streamingTurn: s.streamingTurn,
      liveAtmosphere: s.liveAtmosphere,
      sending: s.sending,
      stopping: s.stopping,
      spresetPhase: s.spresetPhase,
      universalStatusRunning: s.universalStatusRunning,
      universalStatusSaving: s.universalStatusSaving,
      runtimeConfig: s.runtimeConfig,
      modelCatalog: s.modelCatalog,
      isWindowMaximized: s.isWindowMaximized,
      pcPeerStatus: s.pcPeerStatus,
      pcRemoteTtsReady: s.pcRemoteTtsReady,
    }),
    shallowEqual,
  );
}

export function useSyncTheaterSessionBridge(
  projection: Pick<
    TheaterSessionState,
    | "theaterSnapshot"
    | "cards"
    | "sessions"
    | "activeSession"
    | "activeCard"
    | "activePreset"
    | "displayedStageTurn"
    | "currentStoryNode"
    | "storyNodes"
    | "totalPages"
    | "activePageIndex"
    | "displayedPageNumber"
    | "effectiveProvider"
    | "effectiveModel"
    | "availableModelGroups"
    | "effectiveRenderPipeline"
    | "isMobileRuntime"
  >,
  handlers: TheaterSessionHandlers,
): void {
  useLayoutEffect(() => {
    theaterSessionStore.bindHandlers(handlers);
  });
  useLayoutEffect(() => {
    theaterSessionStore.setState(projection);
  }, [
    projection.theaterSnapshot,
    projection.cards,
    projection.sessions,
    projection.activeSession,
    projection.activeCard,
    projection.activePreset,
    projection.displayedStageTurn,
    projection.currentStoryNode,
    projection.storyNodes,
    projection.totalPages,
    projection.activePageIndex,
    projection.displayedPageNumber,
    projection.effectiveProvider,
    projection.effectiveModel,
    projection.availableModelGroups,
    projection.effectiveRenderPipeline,
    projection.isMobileRuntime,
  ]);
}
