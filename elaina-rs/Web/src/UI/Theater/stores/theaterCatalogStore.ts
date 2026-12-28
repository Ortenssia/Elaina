import { useLayoutEffect } from "react";
import type React from "react";
import type { TheaterCharacterCard } from "../../../Service/theaterApi";
import type { TheaterCatalogDrawer } from "../overlays/TheaterCatalogDrawer";
import {
  createTheaterStore,
  createTheaterStoreHook,
  makeStoreFieldSetter,
} from "./createTheaterStore";

export type TheaterBookcaseData = React.ComponentProps<typeof TheaterCatalogDrawer>["bookcaseData"];

const EMPTY_BOOKCASE_DATA: TheaterBookcaseData = {
  entries: [],
  orphanedSessions: [],
};

export interface TheaterCatalogState {
  // Owned catalog drawer search state
  drawerSearch: string;
  // Synced bookcase & inline editor state from session controller
  bookcaseData: TheaterBookcaseData;
  expandedCardIds: Record<string, boolean>;
  greetingSelections: Record<string, number>;
  editingVoiceCardId: string | null;
  voiceDraftMode: "default" | "gpt-sovits-v5turbo";
  voiceDraftModel: string;
  voiceDraftLang: string;
  voiceDraftRefAudio: string;
  confirmDeleteSessionId: string | null;
  renamingSessionId: string | null;
  renameSessionDraft: string;
  confirmDeleteCardId: string | null;
}

export interface TheaterCatalogHandlers {
  fileInputRef: React.RefObject<HTMLInputElement | null>;
  setExpandedCardIds: React.Dispatch<React.SetStateAction<Record<string, boolean>>>;
  setGreetingSelections: React.Dispatch<React.SetStateAction<Record<string, number>>>;
  setEditingVoiceCardId: React.Dispatch<React.SetStateAction<string | null>>;
  setVoiceDraftMode: React.Dispatch<React.SetStateAction<"default" | "gpt-sovits-v5turbo">>;
  setVoiceDraftModel: React.Dispatch<React.SetStateAction<string>>;
  setVoiceDraftLang: React.Dispatch<React.SetStateAction<string>>;
  setVoiceDraftRefAudio: React.Dispatch<React.SetStateAction<string>>;
  setConfirmDeleteSessionId: React.Dispatch<React.SetStateAction<string | null>>;
  setRenamingSessionId: React.Dispatch<React.SetStateAction<string | null>>;
  setRenameSessionDraft: React.Dispatch<React.SetStateAction<string>>;
  setConfirmDeleteCardId: React.Dispatch<React.SetStateAction<string | null>>;
  onImportFiles: (files: FileList | null) => Promise<void>;
  onToggleMemoryScope: () => Promise<void>;
  onToggleFlowback: () => Promise<void>;
  onRefreshCatalog: () => Promise<void>;
  onSelectSession: (sessionId: string) => Promise<void>;
  onCreateSessionForCard: (cardId: string, greetingIdx?: number) => Promise<void>;
  onHotPlaytestCard: (card: TheaterCharacterCard) => Promise<boolean>;
  onEnsureFullCard?: (cardId: string) => Promise<TheaterCharacterCard | null>;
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
}

const NOOP_ASYNC = async () => {};
const NOOP_ASYNC_BOOL = async () => false;
const NOOP_VOID = () => {};
const FALLBACK_FILE_INPUT_REF: React.RefObject<HTMLInputElement | null> = { current: null };

const DEFAULT_HANDLERS: TheaterCatalogHandlers = {
  fileInputRef: FALLBACK_FILE_INPUT_REF,
  setExpandedCardIds: NOOP_VOID,
  setGreetingSelections: NOOP_VOID,
  setEditingVoiceCardId: NOOP_VOID,
  setVoiceDraftMode: NOOP_VOID,
  setVoiceDraftModel: NOOP_VOID,
  setVoiceDraftLang: NOOP_VOID,
  setVoiceDraftRefAudio: NOOP_VOID,
  setConfirmDeleteSessionId: NOOP_VOID,
  setRenamingSessionId: NOOP_VOID,
  setRenameSessionDraft: NOOP_VOID,
  setConfirmDeleteCardId: NOOP_VOID,
  onImportFiles: NOOP_ASYNC,
  onToggleMemoryScope: NOOP_ASYNC,
  onToggleFlowback: NOOP_ASYNC,
  onRefreshCatalog: NOOP_ASYNC,
  onSelectSession: NOOP_ASYNC,
  onCreateSessionForCard: NOOP_ASYNC,
  onHotPlaytestCard: NOOP_ASYNC_BOOL,
  onRenameSession: NOOP_ASYNC,
  onDeleteSession: NOOP_ASYNC,
  onDeleteCard: NOOP_ASYNC,
  onSaveCardVoice: NOOP_ASYNC,
};

let boundHandlers: TheaterCatalogHandlers = DEFAULT_HANDLERS;

function createInitialCatalogState(): TheaterCatalogState {
  return {
    drawerSearch: "",
    bookcaseData: EMPTY_BOOKCASE_DATA,
    expandedCardIds: {},
    greetingSelections: {},
    editingVoiceCardId: null,
    voiceDraftMode: "default",
    voiceDraftModel: "",
    voiceDraftLang: "ja",
    voiceDraftRefAudio: "",
    confirmDeleteSessionId: null,
    renamingSessionId: null,
    renameSessionDraft: "",
    confirmDeleteCardId: null,
  };
}

const baseStore = createTheaterStore<TheaterCatalogState>(createInitialCatalogState);

const theaterCatalogSetters = {
  setDrawerSearch: makeStoreFieldSetter(baseStore, "drawerSearch"),
};

export const theaterCatalogStore = {
  ...baseStore,
  ...theaterCatalogSetters,

  bindHandlers(handlers: TheaterCatalogHandlers): void {
    boundHandlers = handlers;
  },

  getHandlers(): TheaterCatalogHandlers {
    return boundHandlers;
  },

  reset(): void {
    boundHandlers = DEFAULT_HANDLERS;
    baseStore.reset();
  },
};

export const useTheaterCatalogStore = createTheaterStoreHook(baseStore);

export function useSyncTheaterCatalogBridge(
  projection: Omit<TheaterCatalogState, "drawerSearch">,
  handlers: TheaterCatalogHandlers,
): void {
  useLayoutEffect(() => {
    theaterCatalogStore.bindHandlers(handlers);
  });
  useLayoutEffect(() => {
    theaterCatalogStore.setState(projection);
  }, [
    projection.bookcaseData,
    projection.expandedCardIds,
    projection.greetingSelections,
    projection.editingVoiceCardId,
    projection.voiceDraftMode,
    projection.voiceDraftModel,
    projection.voiceDraftLang,
    projection.voiceDraftRefAudio,
    projection.confirmDeleteSessionId,
    projection.renamingSessionId,
    projection.renameSessionDraft,
    projection.confirmDeleteCardId,
  ]);
}
