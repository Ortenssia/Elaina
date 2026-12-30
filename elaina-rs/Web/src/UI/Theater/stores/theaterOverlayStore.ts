import type { TheaterCharacterCard } from "../../../Service/theaterApi";
import type { CodexSection, TheaterCodexWorldbookJump } from "../TheaterCodexView";
import type {
  TheaterContextMenuState,
  TheaterSelectionAnchor,
} from "../TheaterInteractionOverlays";
import {
  createTheaterStore,
  createTheaterStoreHook,
  makeStoreFieldSetter,
  shallowEqual,
} from "./createTheaterStore";

export type TheaterNotesTab = "persona" | "chronicles" | "tables";
export type TheaterCodexPresetSubTab = "basic" | "tuning" | "spreset" | undefined;

export interface TheaterOpeningPickerState {
  card: TheaterCharacterCard;
  mode: "switch_current" | "pick_for_new";
}

export interface TheaterOverlayState {
  // Primary drawers & modals
  drawerOpen: boolean;
  backlogOpen: boolean;
  consciousnessOpen: boolean;
  notesOpen: boolean;
  notesTab: TheaterNotesTab;
  workshopOpen: boolean;
  codexOpen: boolean;
  codexInitialSection: CodexSection;
  codexInitialPresetSubTab: TheaterCodexPresetSubTab;
  codexInitialWorldbookSeed: { id: number; name: string; content: string } | null;
  codexInitialWorldbookJump: TheaterCodexWorldbookJump | null;
  codexInitialModelTarget: { provider: string; model: string } | null;
  wideWidgetModalOpen: boolean;
  chapterJumpOpen: boolean;
  shortcutsHelpOpen: boolean;
  presetTuningOpen: boolean;
  savingPresetTuning: boolean;
  syncOpen: boolean;
  syncAutoStartScanner: boolean;
  openingPickerState: TheaterOpeningPickerState | null;
  // Floating popovers & menus
  selectionAnchor: TheaterSelectionAnchor | null;
  contextMenu: TheaterContextMenuState | null;
  modelMenuOpen: boolean;
  viewMenuOpen: boolean;
  directorPopoverOpen: boolean;
  sparksPopoverOpen: boolean;
  toolkitMenuOpen: boolean;
  metricsPopoverOpen: boolean;
  closeLocalPopoversNonce: number;
  localPopoverCount: number;
  // In-session search overlay
  searchOpen: boolean;
  searchQuery: string;
  searchMatchIdx: number;
  // Stage-level toast & drag-import curtain
  notice: string | null;
  dragOver: boolean;
}

function createInitialOverlayState(): TheaterOverlayState {
  return {
    drawerOpen: false,
    backlogOpen: false,
    consciousnessOpen: false,
    notesOpen: false,
    notesTab: "chronicles",
    workshopOpen: false,
    codexOpen: false,
    codexInitialSection: "presets",
    codexInitialPresetSubTab: undefined,
    codexInitialWorldbookSeed: null,
    codexInitialWorldbookJump: null,
    codexInitialModelTarget: null,
    wideWidgetModalOpen: false,
    chapterJumpOpen: false,
    shortcutsHelpOpen: false,
    presetTuningOpen: false,
    savingPresetTuning: false,
    syncOpen: false,
    syncAutoStartScanner: false,
    openingPickerState: null,
    selectionAnchor: null,
    contextMenu: null,
    modelMenuOpen: false,
    viewMenuOpen: false,
    directorPopoverOpen: false,
    sparksPopoverOpen: false,
    toolkitMenuOpen: false,
    metricsPopoverOpen: false,
    closeLocalPopoversNonce: 0,
    localPopoverCount: 0,
    searchOpen: false,
    searchQuery: "",
    searchMatchIdx: 0,
    notice: null,
    dragOver: false,
  };
}

const baseStore = createTheaterStore<TheaterOverlayState>(createInitialOverlayState);

let noticeTimerId: number | null = null;

function clearNoticeTimer(): void {
  if (noticeTimerId !== null && typeof window !== "undefined") {
    window.clearTimeout(noticeTimerId);
    noticeTimerId = null;
  }
}

const theaterOverlaySetters = {
  setDrawerOpen: makeStoreFieldSetter(baseStore, "drawerOpen"),
  setBacklogOpen: makeStoreFieldSetter(baseStore, "backlogOpen"),
  setConsciousnessOpen: makeStoreFieldSetter(baseStore, "consciousnessOpen"),
  setNotesOpen: makeStoreFieldSetter(baseStore, "notesOpen"),
  setNotesTab: makeStoreFieldSetter(baseStore, "notesTab"),
  setWorkshopOpen: makeStoreFieldSetter(baseStore, "workshopOpen"),
  setCodexOpen: makeStoreFieldSetter(baseStore, "codexOpen"),
  setCodexInitialSection: makeStoreFieldSetter(baseStore, "codexInitialSection"),
  setCodexInitialPresetSubTab: makeStoreFieldSetter(baseStore, "codexInitialPresetSubTab"),
  setCodexInitialWorldbookSeed: makeStoreFieldSetter(baseStore, "codexInitialWorldbookSeed"),
  setCodexInitialWorldbookJump: makeStoreFieldSetter(baseStore, "codexInitialWorldbookJump"),
  setCodexInitialModelTarget: makeStoreFieldSetter(baseStore, "codexInitialModelTarget"),
  setWideWidgetModalOpen: makeStoreFieldSetter(baseStore, "wideWidgetModalOpen"),
  setChapterJumpOpen: makeStoreFieldSetter(baseStore, "chapterJumpOpen"),
  setShortcutsHelpOpen: makeStoreFieldSetter(baseStore, "shortcutsHelpOpen"),
  setPresetTuningOpen: makeStoreFieldSetter(baseStore, "presetTuningOpen"),
  setSavingPresetTuning: makeStoreFieldSetter(baseStore, "savingPresetTuning"),
  setSyncOpen: makeStoreFieldSetter(baseStore, "syncOpen"),
  setSyncAutoStartScanner: makeStoreFieldSetter(baseStore, "syncAutoStartScanner"),
  setOpeningPickerState: makeStoreFieldSetter(baseStore, "openingPickerState"),
  setSelectionAnchor: makeStoreFieldSetter(baseStore, "selectionAnchor"),
  setContextMenu: makeStoreFieldSetter(baseStore, "contextMenu"),
  setModelMenuOpen: makeStoreFieldSetter(baseStore, "modelMenuOpen"),
  setViewMenuOpen: makeStoreFieldSetter(baseStore, "viewMenuOpen"),
  setDirectorPopoverOpen: makeStoreFieldSetter(baseStore, "directorPopoverOpen"),
  setSparksPopoverOpen: makeStoreFieldSetter(baseStore, "sparksPopoverOpen"),
  setToolkitMenuOpen: makeStoreFieldSetter(baseStore, "toolkitMenuOpen"),
  setMetricsPopoverOpen: makeStoreFieldSetter(baseStore, "metricsPopoverOpen"),
  setCloseLocalPopoversNonce: makeStoreFieldSetter(baseStore, "closeLocalPopoversNonce"),
  setSearchOpen: makeStoreFieldSetter(baseStore, "searchOpen"),
  setSearchQuery: makeStoreFieldSetter(baseStore, "searchQuery"),
  setSearchMatchIdx: makeStoreFieldSetter(baseStore, "searchMatchIdx"),
  setNotice: makeStoreFieldSetter(baseStore, "notice"),
  setDragOver: makeStoreFieldSetter(baseStore, "dragOver"),
};

export const theaterOverlayStore = {
  ...baseStore,
  ...theaterOverlaySetters,

  showNotice(msg: string): void {
    clearNoticeTimer();
    baseStore.setState({ notice: msg });
    if (typeof window !== "undefined") {
      const isErrorLike = /失败|错误|异常|无法|超时|未完成|不可达|error|failed/i.test(msg);
      const durationMs = isErrorLike ? 6500 : 3800;
      noticeTimerId = window.setTimeout(() => {
        noticeTimerId = null;
        if (baseStore.getState().notice === msg) {
          baseStore.setState({ notice: null });
        }
      }, durationMs);
    }
  },

  dismissNotice(): void {
    clearNoticeTimer();
    if (baseStore.getState().notice !== null) {
      baseStore.setState({ notice: null });
    }
  },

  adjustLocalPopoverCount(delta: 1 | -1): void {
    baseStore.setState((prev) => ({
      localPopoverCount: Math.max(0, prev.localPopoverCount + delta),
    }));
  },

  closeCodex(): void {
    baseStore.setState({
      codexOpen: false,
      codexInitialPresetSubTab: undefined,
      codexInitialWorldbookSeed: null,
      codexInitialWorldbookJump: null,
      codexInitialModelTarget: null,
    });
  },

  openCodexSection(
    section: CodexSection,
    opts?: {
      presetSubTab?: TheaterCodexPresetSubTab;
      worldbookSeed?: { id: number; name: string; content: string } | null;
      worldbookJump?: TheaterCodexWorldbookJump | null;
      modelTarget?: { provider: string; model: string } | null;
    },
  ): void {
    baseStore.setState({
      codexOpen: true,
      codexInitialSection: section,
      ...(opts && "presetSubTab" in opts ? { codexInitialPresetSubTab: opts.presetSubTab } : {}),
      ...(opts && "worldbookSeed" in opts
        ? { codexInitialWorldbookSeed: opts.worldbookSeed ?? null }
        : {}),
      ...(opts && "worldbookJump" in opts
        ? { codexInitialWorldbookJump: opts.worldbookJump ?? null }
        : {}),
      ...(opts && "modelTarget" in opts
        ? { codexInitialModelTarget: opts.modelTarget ?? null }
        : {}),
    });
  },

  closeTopBarPopovers(): void {
    baseStore.setState({
      modelMenuOpen: false,
      viewMenuOpen: false,
    });
  },

  closeComposerPopovers(): void {
    baseStore.setState((prev) => ({
      toolkitMenuOpen: false,
      directorPopoverOpen: false,
      sparksPopoverOpen: false,
      metricsPopoverOpen: false,
      closeLocalPopoversNonce: prev.closeLocalPopoversNonce + 1,
    }));
  },

  closeAllPopoversAndMenus(): void {
    baseStore.setState((prev) => ({
      modelMenuOpen: false,
      viewMenuOpen: false,
      directorPopoverOpen: false,
      sparksPopoverOpen: false,
      toolkitMenuOpen: false,
      metricsPopoverOpen: false,
      closeLocalPopoversNonce: prev.closeLocalPopoversNonce + 1,
      contextMenu: null,
      selectionAnchor: null,
    }));
  },

  reset(): void {
    clearNoticeTimer();
    baseStore.reset();
  },
};

export const useTheaterOverlayStore = createTheaterStoreHook(baseStore);

export function useTheaterOverlayWindowState() {
  return useTheaterOverlayStore(
    (s) => ({
      drawerOpen: s.drawerOpen,
      backlogOpen: s.backlogOpen,
      consciousnessOpen: s.consciousnessOpen,
      notesOpen: s.notesOpen,
      notesTab: s.notesTab,
      workshopOpen: s.workshopOpen,
      codexOpen: s.codexOpen,
      codexInitialSection: s.codexInitialSection,
      codexInitialPresetSubTab: s.codexInitialPresetSubTab,
      wideWidgetModalOpen: s.wideWidgetModalOpen,
      chapterJumpOpen: s.chapterJumpOpen,
      shortcutsHelpOpen: s.shortcutsHelpOpen,
      presetTuningOpen: s.presetTuningOpen,
      syncOpen: s.syncOpen,
      openingPickerState: s.openingPickerState,
      selectionAnchor: s.selectionAnchor,
      contextMenu: s.contextMenu,
      modelMenuOpen: s.modelMenuOpen,
      viewMenuOpen: s.viewMenuOpen,
      directorPopoverOpen: s.directorPopoverOpen,
      sparksPopoverOpen: s.sparksPopoverOpen,
      toolkitMenuOpen: s.toolkitMenuOpen,
      metricsPopoverOpen: s.metricsPopoverOpen,
      closeLocalPopoversNonce: s.closeLocalPopoversNonce,
      localPopoverCount: s.localPopoverCount,
      searchOpen: s.searchOpen,
      searchQuery: s.searchQuery,
      searchMatchIdx: s.searchMatchIdx,
      notice: s.notice,
      dragOver: s.dragOver,
    }),
    shallowEqual,
  );
}
